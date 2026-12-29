//! Finds games, pages and actions by what someone types, without caring about case, accents
//! or punctuation.

/// How well a name fits what was typed; the smaller, the better.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fit {
    Whole,
    Start,
    /// A later word starts the typed text: "witcher" for The Witcher 3.
    WordStart,
    /// Every typed word starts one of the words: "red red" for Red Dead Redemption.
    Words,
    /// First letters: "gta v" for Grand Theft Auto V.
    Initials,
    /// Somewhere inside.
    Inside,
}

/// Text reduced to what matters when looking for it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchKey {
    /// Lower case words separated by single spaces.
    text: String,
    /// The same without spaces, so that "halflife" finds Half-Life.
    compact: String,
    initials: String,
    letters: u64,
}

/// Lower case without accents. Turkish "ı" and "İ" both become "i", so that either
/// keyboard layout finds the name.
fn fold(c: char, out: &mut String) {
    for c in c.to_lowercase() {
        let plain = match c {
            '\u{300}'..='\u{36f}' => "",
            'à'..='å' | 'ā' | 'ă' | 'ą' => "a",
            'æ' => "ae",
            'ç' | 'ć' | 'č' => "c",
            'ď' | 'đ' | 'ð' => "d",
            'è'..='ë' | 'ē' | 'ę' | 'ě' => "e",
            'ğ' => "g",
            'ì'..='ï' | 'ı' | 'ī' => "i",
            'ł' => "l",
            'ñ' | 'ń' | 'ň' => "n",
            'ò'..='ö' | 'ø' | 'ō' | 'ő' => "o",
            'œ' => "oe",
            'ř' => "r",
            'ş' | 'ś' | 'š' => "s",
            'ß' => "ss",
            'ţ' | 'ť' => "t",
            'ù'..='ü' | 'ū' | 'ů' | 'ű' => "u",
            'ý' | 'ÿ' => "y",
            'ź' | 'ż' | 'ž' => "z",
            other => {
                out.push(other);
                continue;
            }
        };
        out.push_str(plain);
    }
}

/// Small letters without accents, and spaces instead of anything that only separates words.
pub fn plain_words(name: &str) -> String {
    let mut folded = String::with_capacity(name.len());
    for c in name.chars() {
        match c {
            // "Assassin's" is one word, and marks are not part of a name.
            '\'' | '’' | '™' | '®' | '©' => {}
            c if c.is_alphanumeric() || ('\u{300}'..='\u{36f}').contains(&c) => {
                fold(c, &mut folded);
            }
            _ => folded.push(' '),
        }
    }
    folded
}

impl SearchKey {
    pub fn new(name: &str) -> Self {
        let folded = plain_words(name);
        let words: Vec<&str> = folded.split_whitespace().collect();
        let initials = words
            .iter()
            .map(|word| {
                if word.starts_with(|c: char| c.is_ascii_digit()) {
                    (*word).to_owned()
                } else {
                    word.chars().take(1).collect()
                }
            })
            .collect();
        let compact = words.concat();
        Self {
            text: words.join(" "),
            letters: letters_in(compact.chars()),
            compact,
            initials,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.compact.is_empty()
    }

    /// How well this name fits `typed`, or `None` when it does not.
    pub fn fit(&self, typed: &Self) -> Option<Fit> {
        if typed.is_empty() || self.is_empty() {
            return None;
        }
        if self.compact == typed.compact {
            return Some(Fit::Whole);
        }
        if self.compact.starts_with(&typed.compact) {
            return Some(Fit::Start);
        }
        if self
            .starts_of_words()
            .any(|rest| rest.starts_with(&typed.compact))
        {
            return Some(Fit::WordStart);
        }
        if self.has_word_starts(typed) {
            return Some(Fit::Words);
        }
        // One letter is part of nearly every name.
        typed.compact.chars().nth(1)?;
        if self.initials.starts_with(&typed.compact) {
            return Some(Fit::Initials);
        }
        typed
            .text
            .split(' ')
            .all(|word| self.text.contains(word))
            .then_some(Fit::Inside)
    }

    /// The name without spaces, from each of its words to the end.
    fn starts_of_words(&self) -> impl Iterator<Item = &str> {
        self.text.split(' ').scan(0, |at, word| {
            let rest = self.compact.get(*at..);
            *at += word.len();
            rest
        })
    }

    /// Whether every typed word starts a word of its own.
    fn has_word_starts(&self, typed: &Self) -> bool {
        let mut words: Vec<&str> = self.text.split(' ').collect();
        let mut wanted: Vec<&str> = typed.text.split(' ').collect();
        // The longest is the hardest to place, so it chooses first.
        wanted.sort_by_key(|word| std::cmp::Reverse(word.len()));
        wanted.iter().all(|want| {
            let found = words.iter().position(|word| word.starts_with(want));
            found.map(|at| words.swap_remove(at)).is_some()
        })
    }
}

/// A letter each in a small set, where a few rare ones share a place.
fn letters_in(letters: impl Iterator<Item = char>) -> u64 {
    letters.fold(0, |set, c| set | 1 << (u32::from(c) % 64))
}

/// Longer words than this are not looked at letter by letter.
const LONGEST_WORD: usize = 24;
const MOST_MISTAKES: usize = 2;

/// One typed word, and how many mistakes it may contain.
struct Word {
    text: String,
    letters: Vec<char>,
    set: u64,
    allowed: usize,
}

impl Word {
    fn new(text: &str) -> Self {
        let letters: Vec<char> = text.chars().collect();
        // Short words and numbers have to be right.
        let allowed = match letters.len() {
            _ if text.contains(char::is_numeric) => 0,
            4..=7 => 1,
            8..=LONGEST_WORD => MOST_MISTAKES,
            _ => 0,
        };
        Self {
            text: text.to_owned(),
            set: letters_in(letters.iter().copied()),
            letters,
            allowed,
        }
    }

    fn mistakes_in(&self, name: &SearchKey) -> Option<usize> {
        // Each letter the name does not have at all is a mistake; this settles most names.
        if (self.set & !name.letters).count_ones() as usize > self.allowed {
            return None;
        }
        if self.allowed == 0 {
            return name
                .text
                .split(' ')
                .any(|own| own.starts_with(&self.text))
                .then_some(0);
        }
        name.starts_of_words()
            .filter_map(|rest| self.mistakes_at_start(rest))
            .min()
    }

    /// Letters that are wrong, missing, extra or swapped with their neighbour, compared
    /// with the closest beginning of `name`, because the end may not have been typed yet.
    fn mistakes_at_start(&self, name: &str) -> Option<usize> {
        const WIDTH: usize = LONGEST_WORD + MOST_MISTAKES;
        let mut own = ['\0'; WIDTH];
        let mut length = 0;
        let reach = self.letters.len() + self.allowed;
        for (place, letter) in own.iter_mut().zip(name.chars().take(reach)) {
            *place = letter;
            length += 1;
        }
        let own = &own[..length];
        // With few letters, a wrong first one leaves too little to go by.
        if self.letters.len() <= 5 && own.first() != self.letters.first() {
            return None;
        }

        let mut before_last = [0; WIDTH + 1];
        let mut last: [usize; WIDTH + 1] = std::array::from_fn(|at| at);
        for (i, letter) in self.letters.iter().enumerate() {
            // Places further apart than the allowed mistakes cannot belong together.
            let near = i.saturating_sub(self.allowed)..length.min(i + self.allowed + 1);
            let mut row = [MOST_MISTAKES + 1; WIDTH + 1];
            row[0] = i + 1;
            let mut fewest = i + 1;
            for j in near {
                let other = &own[j];
                let mut best = (last[j] + usize::from(letter != other))
                    .min(last[j + 1] + 1)
                    .min(row[j] + 1);
                if i > 0 && j > 0 && self.letters[i - 1] == *other && own[j - 1] == *letter {
                    best = best.min(before_last[j - 1] + 1);
                }
                row[j + 1] = best;
                fewest = fewest.min(best);
            }
            // The next row can only do better by a swap, which costs one as well.
            if fewest > self.allowed {
                return None;
            }
            before_last = last;
            last = row;
        }
        last[..=length]
            .iter()
            .copied()
            .min()
            .filter(|count| *count <= self.allowed)
    }
}

/// What was typed, when it may contain typing mistakes.
struct Mistyped {
    words: Vec<Word>,
    /// Without spaces, for one too many or a missing one: "half lfe" for Half-Life.
    joined: Option<Word>,
}

impl Mistyped {
    fn new(typed: &SearchKey) -> Self {
        let joined = typed.text.contains(' ') && !typed.compact.contains(char::is_numeric);
        Self {
            words: typed
                .text
                .split(' ')
                .flat_map(letters_and_numbers)
                .map(Word::new)
                .collect(),
            joined: joined.then(|| Word::new(&typed.compact)),
        }
    }

    /// How many mistakes separate it from `name`, or `None` when they are too many.
    fn mistakes_in(&self, name: &SearchKey) -> Option<usize> {
        if self.words.is_empty() || name.is_empty() {
            return None;
        }
        let each: Option<usize> = self.words.iter().map(|word| word.mistakes_in(name)).sum();
        let joined = self.joined.as_ref().and_then(|word| word.mistakes_in(name));
        each.into_iter().chain(joined).min()
    }
}

/// Decides which of many names to show for what was typed.
pub struct Search {
    typed: SearchKey,
    /// Nothing fits, so names with this many typing mistakes are shown instead.
    close: Option<(Mistyped, usize)>,
}

impl Search {
    pub fn new<'a>(typed: &str, names: impl Iterator<Item = &'a SearchKey> + Clone) -> Self {
        let typed = SearchKey::new(typed);
        let found = typed.is_empty() || names.clone().any(|name| name.fit(&typed).is_some());
        let close = (!found)
            .then(|| Mistyped::new(&typed))
            .and_then(|mistyped| {
                let fewest = names.filter_map(|name| mistyped.mistakes_in(name)).min()?;
                Some((mistyped, fewest))
            });
        Self { typed, close }
    }

    pub fn accepts(&self, name: &SearchKey) -> bool {
        match &self.close {
            _ if self.typed.is_empty() => true,
            Some((mistyped, fewest)) => mistyped.mistakes_in(name) == Some(*fewest),
            None => name.fit(&self.typed).is_some(),
        }
    }

    /// Whether the names shown only resemble what was typed.
    pub fn is_close_only(&self) -> bool {
        self.close.is_some()
    }
}

/// Splits "witcher3" into its word and its number.
fn letters_and_numbers(word: &str) -> impl Iterator<Item = &str> {
    let number = |c: char| c.is_numeric();
    word.split_inclusive(number).flat_map(move |part| {
        let split = part.find(number).unwrap_or(part.len());
        let (letters, digit) = part.split_at(split);
        [letters, digit].into_iter().filter(|p| !p.is_empty())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fit(name: &str, typed: &str) -> Option<Fit> {
        SearchKey::new(name).fit(&SearchKey::new(typed))
    }

    #[test]
    fn better_fits_come_first() {
        assert_eq!(fit("Portal", "portal"), Some(Fit::Whole));
        assert_eq!(fit("Portal 2", "port"), Some(Fit::Start));
        assert_eq!(fit("The Witcher 3", "witch"), Some(Fit::WordStart));
        assert_eq!(fit("Red Dead Redemption 2", "dead 2"), Some(Fit::Words));
        assert_eq!(fit("Grand Theft Auto V", "gta"), Some(Fit::Initials));
        assert_eq!(fit("Deadlock", "lock"), Some(Fit::Inside));
        assert_eq!(fit("Deadlock", "portal"), None);
        assert!(Fit::Whole < Fit::Start && Fit::Start < Fit::Inside);
    }

    #[test]
    fn punctuation_case_and_accents_do_not_matter() {
        assert_eq!(fit("Half-Life 2", "halflife"), Some(Fit::Start));
        assert_eq!(fit("Half-Life 2", "HALF LIFE 2"), Some(Fit::Whole));
        assert_eq!(
            fit("Assassin's Creed®", "assassins creed"),
            Some(Fit::Whole)
        );
        assert_eq!(fit("Pokémon", "pokemon"), Some(Fit::Whole));
        assert_eq!(fit("Pokemon", "pokémon"), Some(Fit::Whole));
        assert_eq!(fit("S.T.A.L.K.E.R. 2", "stalker"), Some(Fit::Start));
    }

    #[test]
    fn turkish_letters_match_from_any_keyboard() {
        assert_eq!(fit("INSIDE", "ınsıde"), Some(Fit::Whole));
        assert_eq!(fit("Inside", "İNSİDE"), Some(Fit::Whole));
        assert_eq!(fit("Karagöz ve Şövalye", "sovalye"), Some(Fit::WordStart));
    }

    #[test]
    fn initials_keep_whole_numbers() {
        assert_eq!(fit("The Witcher 3: Wild Hunt", "tw3"), Some(Fit::Initials));
        assert_eq!(fit("Grand Theft Auto V", "gta v"), Some(Fit::Initials));
        assert_eq!(fit("Forza Horizon 5", "fh5"), Some(Fit::Initials));
    }

    #[test]
    fn each_typed_word_needs_its_own_word() {
        assert_eq!(fit("Red Dead Redemption", "red red"), Some(Fit::Words));
        assert_eq!(fit("Redout", "re red"), Some(Fit::Inside));
        assert_eq!(fit("Portal", "p x"), None);
    }

    #[test]
    fn one_letter_only_finds_word_starts() {
        assert_eq!(fit("Portal", "p"), Some(Fit::Start));
        assert_eq!(fit("Half-Life", "l"), Some(Fit::WordStart));
        assert_eq!(fit("Portal", "o"), None);
    }

    #[test]
    fn nothing_typed_and_other_scripts() {
        assert_eq!(fit("Portal", ""), None);
        assert_eq!(fit("Portal", " -- "), None);
        assert_eq!(fit("™", "a"), None);
        assert_eq!(fit("黒神話：悟空", "悟空"), Some(Fit::WordStart));
        assert_eq!(fit("Ведьмак 3", "ВЕДЬ"), Some(Fit::Start));
    }

    fn mistakes(name: &str, typed: &str) -> Option<usize> {
        Mistyped::new(&SearchKey::new(typed)).mistakes_in(&SearchKey::new(name))
    }

    #[test]
    fn words_and_numbers_typed_together_fit() {
        assert_eq!(fit("The Witcher 3", "witcher3"), Some(Fit::WordStart));
        assert_eq!(fit("Counter-Strike 2", "strike2"), Some(Fit::WordStart));
    }

    #[test]
    fn common_typing_mistakes_are_forgiven() {
        // Missing, extra, wrong and swapped letters.
        assert_eq!(mistakes("Deadlock", "dedlock"), Some(1));
        assert_eq!(mistakes("Deadlock", "deaadlock"), Some(1));
        assert_eq!(mistakes("Oblivion", "oblibion"), Some(1));
        assert_eq!(mistakes("Skyrim", "skyirm"), Some(1));
        assert_eq!(mistakes("The Witcher 3: Wild Hunt", "wticher"), Some(1));
        assert_eq!(mistakes("Red Dead Redemption", "redepmtoin"), Some(2));
        // Still being typed.
        assert_eq!(mistakes("Cyberpunk 2077", "cybrep"), Some(1));
    }

    #[test]
    fn mistakes_add_up_over_words_and_misplaced_spaces() {
        assert_eq!(mistakes("Elder Scrolls", "edler scrols"), Some(2));
        assert_eq!(mistakes("Half-Life 2", "half lfe"), Some(1));
        assert_eq!(mistakes("BioShock", "bio shok"), Some(1));
        assert_eq!(mistakes("The Witcher 3", "wicher3"), Some(1));
    }

    #[test]
    fn mistakes_only_count_when_nothing_fits() {
        let names = ["Deadlock", "Dread", "Dead Cells", "Portal"].map(SearchKey::new);
        let shown = |typed: &str| {
            let search = Search::new(typed, names.iter());
            let shown: Vec<bool> = names.iter().map(|name| search.accepts(name)).collect();
            (shown, search.is_close_only())
        };
        assert_eq!(shown("dead"), (vec![true, false, true, false], false));
        assert_eq!(shown("dedlock"), (vec![true, false, false, false], true));
        assert_eq!(shown(" "), (vec![true; 4], false));
        assert_eq!(shown("zelda"), (vec![false; 4], false));
    }

    #[test]
    fn short_words_and_numbers_have_to_be_right() {
        assert_eq!(mistakes("Portal 2", "portl 3"), None);
        assert_eq!(mistakes("The Witcher 3", "wicher 2"), None);
        assert_eq!(mistakes("Rust", "ruz"), None);
        assert_eq!(mistakes("Dota 2", "nota"), None);
        assert_eq!(mistakes("Deadlock", "portal"), None);
        assert_eq!(mistakes("Portal", ""), None);
        assert_eq!(mistakes("™", "portal"), None);
    }

    #[test]
    fn very_long_words_are_safe() {
        let long = "a".repeat(300);
        assert_eq!(mistakes("Portal", &long), None);
        assert_eq!(mistakes(&long, &"a".repeat(LONGEST_WORD - 1)), Some(0));
        assert_eq!(mistakes(&long, "aaaabaaaaa"), Some(1));
    }

    /// The quick count agrees with the plain definition of these mistakes.
    #[test]
    fn quick_count_matches_the_plain_one() {
        fn plain(typed: &[char], name: &[char]) -> usize {
            let mut rows = vec![vec![0; name.len() + 1]; typed.len() + 1];
            for i in 0..=typed.len() {
                for j in 0..=name.len() {
                    rows[i][j] = if i == 0 || j == 0 {
                        i + j
                    } else {
                        let wrong = usize::from(typed[i - 1] != name[j - 1]);
                        let mut best = (rows[i - 1][j - 1] + wrong)
                            .min(rows[i - 1][j] + 1)
                            .min(rows[i][j - 1] + 1);
                        if i > 1
                            && j > 1
                            && typed[i - 1] == name[j - 2]
                            && typed[i - 2] == name[j - 1]
                        {
                            best = best.min(rows[i - 2][j - 2] + 1);
                        }
                        best
                    };
                }
            }
            rows[typed.len()].iter().copied().min().unwrap_or(0)
        }

        // Every kind of small change, from a fixed sequence so that a failure repeats.
        let mut seed = 7_u32;
        let mut next = |below: usize| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as usize % below
        };
        for _ in 0..20_000 {
            let name: Vec<char> = (0..8 + next(6))
                .map(|_| ['a', 'b', 'c', 'd'][next(4)])
                .collect();
            let mut typed = name[..8 + next(name.len() - 7)].to_vec();
            for _ in 0..next(5) {
                let at = next(typed.len() - 1);
                match next(4) {
                    0 => typed[at] = ['a', 'b', 'c', 'd'][next(4)],
                    1 => typed.insert(at, 'b'),
                    2 => typed.swap(at, at + 1),
                    _ => {
                        typed.remove(at);
                    }
                }
            }
            let word = Word::new(&typed.iter().collect::<String>());
            if word.allowed < MOST_MISTAKES {
                continue;
            }
            let expected = Some(plain(&typed, &name)).filter(|count| *count <= word.allowed);
            let found = word.mistakes_at_start(&name.iter().collect::<String>());
            assert_eq!(found, expected, "{typed:?} in {name:?}");
        }
    }
}
