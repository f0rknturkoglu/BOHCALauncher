//! Understands a sentence such as "installed racing games under 20 GB". It knows a list of words
//! in every language and nothing else: what it did not understand, it leaves out and never guesses.
use crate::{
    Source,
    collections::Rule,
    edits::Status,
    emulation::Platform,
    facts::{LANGUAGES, PlayMode, Voice},
    i18n::{Language, language, text_in},
    search::plain_words,
};

/// Shorter and longer than most people mean with "short" and "long".
const SHORT: u32 = 8;
const LONG: u32 = 30;

/// Kinds of games: the words for each, and what stores write for it.
const KINDS: [(&str, &str); 14] = [
    ("ask.action", "action"),
    ("ask.adventure", "adventure"),
    ("ask.rpg", "rpg"),
    ("ask.strategy", "strategy"),
    ("ask.racing", "racing"),
    ("ask.sports", "sport"),
    ("ask.simulation", "simulat"),
    ("ask.puzzle", "puzzle"),
    ("ask.horror", "horror"),
    ("ask.shooter", "shooter"),
    ("ask.platformer", "platform"),
    ("ask.fighting", "fighting"),
    ("ask.indie", "indie"),
    ("ask.arcade", "arcade"),
];

/// A sentence in plain words, where one can look for others.
struct Sentence(String, Language);

impl Sentence {
    /// Where one of the words begins. A word may go on, as many languages add endings to it;
    /// those written without spaces may have it anywhere.
    fn find(&self, words: &str) -> Option<usize> {
        words.split(',').find_map(|word| {
            let word = plain_words(word.trim());
            let word = word.trim();
            if word.is_empty() {
                return None;
            }
            let is_apart = word.chars().next().is_some_and(|c| (c as u32) < 0x2e80);
            (self.0.match_indices(word)).map(|(at, _)| at).find(|at| {
                let before = self.0[..*at].chars().next_back();
                !is_apart || before.is_none_or(|c| !c.is_alphanumeric())
            })
        })
    }

    /// The same, with the word as the whole word.
    fn has_word(&self, word: &str) -> bool {
        let word = plain_words(word);
        let word = word.trim();
        !word.is_empty() && format!(" {} ", self.0).contains(&format!(" {word} "))
    }

    /// In the language of the person or in English, which many use for games.
    fn says(&self, key: &'static str) -> Option<usize> {
        [self.1, Language::English]
            .into_iter()
            .find_map(|language| self.find(text_in(language, key)))
    }

    /// A number with one of these units after it, and where it stands.
    fn amount(&self, units: &str) -> Option<(u32, usize)> {
        let mut at = 0;
        let mut number: Option<(u32, usize)> = None;
        for word in self.0.split(' ') {
            let digits = word.len() - word.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            let (figure, rest) = word.split_at(digits);
            if let Ok(figure) = figure.parse() {
                number = Some((figure, at));
            }
            let unit = if digits > 0 { rest } else { word };
            let fits = |known: &str| {
                let known = plain_words(known.trim());
                !known.trim().is_empty() && unit.starts_with(known.trim())
            };
            if !unit.is_empty() {
                if units.split(',').any(fits) && number.is_some() {
                    return number;
                }
                number = None;
            }
            at += word.len() + 1;
        }
        None
    }

    /// Whether at least or at most is asked for, by the nearer of the two words.
    fn is_over(&self, at: usize) -> bool {
        let distance = |key: &'static str| self.says(key).map(|found| found.abs_diff(at));
        match (distance("ask.over"), distance("ask.under")) {
            (Some(over), Some(under)) => over < under,
            (over, _) => over.is_some(),
        }
    }
}

/// What a sentence asks for. Empty if it is not a question for several games.
pub fn understand(typed: &str) -> Vec<Rule> {
    understand_in(typed, language())
}

fn understand_in(typed: &str, language: Language) -> Vec<Rule> {
    let sentence = Sentence(
        (plain_words(typed).split_whitespace())
            .collect::<Vec<_>>()
            .join(" "),
        language,
    );
    let mut rules = Vec::new();
    // "Not installed" holds the word for "installed" in many languages.
    if sentence.says("ask.not_installed").is_some() {
        rules.push(Rule::Installed { is: false });
    } else if sentence.says("ask.installed").is_some() {
        rules.push(Rule::Installed { is: true });
    }
    if sentence.says("ask.unplayed").is_some() {
        rules.push(Rule::Played { is: false });
    }
    if sentence.says("ask.favorite").is_some() {
        rules.push(Rule::Favorite { is: true });
    }
    if sentence.says("ask.finished").is_some() {
        rules.push(Rule::Status {
            status: Some(Status::Completed),
            is: true,
        });
    }
    if sentence.says("ask.online").is_some() {
        rules.push(Rule::Mode {
            mode: PlayMode::Online,
            is: true,
        });
    }
    if sentence.says("ask.coop").is_some() {
        rules.push(Rule::Mode {
            mode: PlayMode::Coop,
            is: true,
        });
    }
    for (key, part) in KINDS {
        if sentence.says(key).is_some() {
            rules.push(Rule::Kind {
                part: part.into(),
                is: true,
            });
        }
    }
    for store in Source::ALL {
        // Names of several words are for lists, not for sentences.
        if !store.name().contains([' ', ',']) && sentence.has_word(store.name()) {
            rules.push(Rule::Store { store, is: true });
        }
    }
    for console in Platform::ALL {
        if sentence.has_word(console.name()) {
            rules.push(Rule::Console {
                console: *console,
                is: true,
            });
        }
    }
    for (code, _, name) in LANGUAGES {
        if !name.contains('(') && sentence.find(name).is_some() {
            rules.push(Rule::Language {
                language: code.into(),
                voice: Voice::Interface,
                is: true,
            });
        }
    }
    let gigabytes = sentence.amount("gb,gigabyte,go,гб,гигабайт,гігабайт,ギガ,기가");
    if let Some((gb, at)) = gigabytes {
        rules.push(Rule::Size {
            over: sentence.is_over(at),
            gb,
        });
    }
    let hours = [language, Language::English]
        .into_iter()
        .find_map(|language| sentence.amount(text_in(language, "ask.hours")));
    match hours {
        Some((hours, at)) => rules.push(Rule::TimeToBeat {
            over: sentence.is_over(at),
            hours,
        }),
        None if sentence.says("ask.short").is_some() => rules.push(Rule::TimeToBeat {
            over: false,
            hours: SHORT,
        }),
        None if sentence.says("ask.long").is_some() => rules.push(Rule::TimeToBeat {
            over: true,
            hours: LONG,
        }),
        None => {}
    }
    // One word alone is the name of a game or of a page.
    let is_question = rules.len() > 1 || gigabytes.is_some() || hours.is_some();
    if is_question { rules } else { Vec::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn understand(typed: &str) -> Vec<Rule> {
        understand_in(typed, Language::English)
    }

    #[test]
    fn sentences_are_understood_in_english_and_ones_own_language() {
        let wanted = |gb| {
            vec![
                Rule::Installed { is: true },
                Rule::Kind {
                    part: "racing".into(),
                    is: true,
                },
                Rule::Size { over: false, gb },
            ]
        };
        assert_eq!(understand("Installed racing games under 20 GB"), wanted(20));
        assert_eq!(
            understand("installed racing games smaller than 20gb"),
            wanted(20)
        );
        let turkish = |typed| understand_in(typed, Language::Turkish);
        let more = turkish("50 GB'tan büyük oyunlar");
        let not = turkish("kurulu olmayan kısa Steam oyunları");
        assert_eq!(turkish("20 GB'tan küçük kurulu yarış oyunları"), wanted(20));
        assert_eq!(more, [Rule::Size { over: true, gb: 50 }]);
        assert_eq!(
            not,
            [
                Rule::Installed { is: false },
                Rule::Store {
                    store: Source::Steam,
                    is: true
                },
                Rule::TimeToBeat {
                    over: false,
                    hours: SHORT
                }
            ]
        );
    }

    #[test]
    fn hours_and_what_is_no_question() {
        assert_eq!(
            understand("unplayed rpg over 40 hours"),
            [
                Rule::Played { is: false },
                Rule::Kind {
                    part: "rpg".into(),
                    is: true
                },
                Rule::TimeToBeat {
                    over: true,
                    hours: 40
                }
            ]
        );
        for name in [
            "",
            "Portal 2",
            "Racing",
            "Half-Life 2",
            "Age of Empires II",
            "7 Days to Die",
        ] {
            assert_eq!(understand(name), [], "{name}");
        }
    }

    #[test]
    fn every_language_has_its_words() {
        for language in Language::ALL {
            for key in ["ask.installed", "ask.under", "ask.over", "ask.hours"] {
                let words = text_in(language, key);
                let plain = plain_words(words);
                assert!(!plain.trim().is_empty(), "{key} in {}", language.code());
            }
            let first = text_in(language, "ask.racing").split(',').next();
            let words = plain_words(first.unwrap_or_default());
            let sentence = Sentence(words.trim().to_owned(), language);
            assert!(sentence.find(text_in(language, "ask.racing")).is_some());
        }
    }
}
