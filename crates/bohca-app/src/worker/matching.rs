//! Which of the games that a provider found is the one in the library. Stores write names in many
//! ways: with the year, the edition, trademarks or a longer title. A wrong picture or time is worse
//! than none, so two that fit equally well are told apart by their year or not at all.
use bohca_core::{Game, search::plain_words};
use bohca_metadata::{ProviderMatch, hltb::HltbMatch};
use std::collections::HashSet;

/// How editions are called at the end of a name.
const EDITIONS: [&str; 27] = [
    "complete pack",
    "game of the year edition",
    "game of the year",
    "definitive edition",
    "digital deluxe edition",
    "deluxe edition",
    "ultimate edition",
    "enhanced edition",
    "special edition",
    "anniversary edition",
    "director's cut",
    "directors cut",
    "gold edition",
    "standard edition",
    "complete edition",
    "digital deluxe",
    "goty edition",
    "goty",
    "deluxe",
    "enhanced",
    "complete",
    "classic",
    "- ce",
    "for windows 10",
    "for windows",
    "for pc",
    "pc edition",
];

/// The game that is looked for.
pub(super) struct Wanted {
    title: String,
    year: Option<u16>,
}

/// One that a provider found.
pub(super) struct Found {
    pub id: u64,
    title: String,
    aliases: Vec<String>,
    year: Option<u16>,
}

impl From<ProviderMatch> for Found {
    fn from(row: ProviderMatch) -> Self {
        Self {
            id: row.id,
            title: row.title,
            aliases: Vec::new(),
            year: row.year,
        }
    }
}

impl From<&HltbMatch> for Found {
    fn from(row: &HltbMatch) -> Self {
        Self {
            id: row.id,
            title: row.title.clone(),
            aliases: row.aliases.clone(),
            year: row.year,
        }
    }
}

/// The marks that keep a name from being found, and the many kinds of apostrophes and dashes.
fn tidy(title: &str) -> String {
    let mut tidy = String::with_capacity(title.len());
    for c in title.chars() {
        match c {
            '™' | '®' | '©' => tidy.push(' '),
            '’' | '‘' | '`' | '´' | 'ʻ' | 'ʼ' => tidy.push('\''),
            '–' | '—' => tidy.push('-'),
            c if c.is_ascii() || c.is_alphanumeric() => tidy.push(c),
            _ => tidy.push(' '),
        }
    }
    joined(tidy.split_whitespace())
}

fn joined<'a>(words: impl Iterator<Item = &'a str>) -> String {
    words.collect::<Vec<_>>().join(" ")
}

/// The name without what is in brackets, and that alone.
fn brackets(title: &str) -> (String, String) {
    let (mut outside, mut inside) = (String::new(), String::new());
    let mut depth = 0_usize;
    for c in title.chars() {
        match c {
            '(' | '[' | '{' => {
                depth += 1;
                inside.push(' ');
                outside.push(' ');
            }
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ if depth == 0 => outside.push(c),
            _ => inside.push(c),
        }
    }
    (
        joined(outside.split_whitespace()),
        joined(inside.split_whitespace()),
    )
}

fn as_year(word: &str) -> Option<u16> {
    let year = word.parse().ok()?;
    (word.len() == 4 && (1970..2050).contains(&year)).then_some(year)
}

pub(super) fn clean_title(title: &str) -> String {
    brackets(&tidy(title)).0
}

/// The name without its edition and without what comes along with it.
pub(super) fn strip_edition(title: &str) -> String {
    let clean = clean_title(title);
    let mut short = clean.clone();
    // "Monkey Island 2 Special Edition: LeChuck's Revenge"
    for edition in EDITIONS.iter().filter(|name| name.ends_with(" edition")) {
        let at = short.to_ascii_lowercase().find(&format!(" {edition}:"));
        if let Some(at) = at {
            short.replace_range(at..=at + edition.len(), "");
        }
    }
    if let Some((game, _)) = short.split_once(" + ") {
        short = game.to_owned();
    }
    // There may be more than one: "GOTY Deluxe".
    while let Some(end) = edition_start(&short) {
        short.truncate(end);
        let kept = short.trim_end_matches([' ', '-', ':']).len();
        short.truncate(kept);
    }
    if short.is_empty() { clean } else { short }
}

/// Where the edition at the end of a name starts. Never at the very start.
fn edition_start(title: &str) -> Option<usize> {
    let lower = title.to_ascii_lowercase();
    let mut end = EDITIONS.iter().find_map(|edition| {
        let rest = lower.strip_suffix(edition)?;
        (rest.ends_with(|c: char| !c.is_alphanumeric()) && !rest.trim().is_empty())
            .then_some(rest.len())
    });
    if end.is_none()
        && let Some(rest) = lower.strip_suffix(" edition")
    {
        // "Bulletstorm: Full Clip Edition", or "Jotun Valhalla Edition" with one word for it.
        end = [rest.rfind(": "), rest.rfind(" - ")]
            .into_iter()
            .flatten()
            .max()
            .or_else(|| rest.rfind(' '));
    }
    let end = end?;
    // "20th Anniversary Edition"
    let rest = lower[..end].trim_end();
    let last = rest.rsplit(' ').next().unwrap_or_default();
    let counted = ["st", "nd", "rd", "th"]
        .iter()
        .filter_map(|ending| last.strip_suffix(ending))
        .any(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()));
    let end = if counted {
        rest.len() - last.len()
    } else {
        end
    };
    (!lower[..end].trim_matches([' ', '-', ':']).is_empty()).then_some(end)
}

/// A name in front of its subtitle, and the subtitle.
fn subtitle(title: &str) -> Option<(&str, &str)> {
    let at = [title.find(": "), title.find(" : "), title.find(" - ")]
        .into_iter()
        .flatten()
        .min()?;
    let (game, rest) = title.split_at(at);
    Some((
        game.trim_end(),
        rest.trim_start_matches([' ', ':', '-']).trim_start(),
    ))
}

fn words(text: &str) -> Vec<String> {
    plain_words(&tidy(text))
        .split_whitespace()
        .map(|word| {
            match word {
                "i" => "1",
                "ii" => "2",
                "iii" => "3",
                "iv" => "4",
                "v" => "5",
                "vi" => "6",
                "vii" => "7",
                "viii" => "8",
                "ix" => "9",
                "x" => "10",
                "remaster" => "remastered",
                other => other,
            }
            .to_owned()
        })
        .collect()
}

/// The first part is only called that once there is a second: "Gothic 1".
fn without_first(mut words: Vec<String>) -> Vec<String> {
    if words.len() > 1 && words.last().is_some_and(|word| word == "1") {
        words.pop();
    }
    words
}

/// What makes it another game although the rest of the name is the same.
fn telling(words: &[String]) -> HashSet<&str> {
    words
        .iter()
        .map(String::as_str)
        .filter(|word| {
            word.contains(|c: char| c.is_ascii_digit())
                || matches!(
                    *word,
                    "remastered" | "remake" | "remix" | "collection" | "vr"
                )
        })
        .collect()
}

/// A name, looked at in all the ways that are compared.
struct Name {
    /// With what is in brackets, but not the year.
    whole: Vec<String>,
    plain: Vec<String>,
    short: Vec<String>,
    /// The part in front of the subtitle, if the rest does not make it another game.
    front: Option<Vec<String>>,
}

impl Name {
    fn new(title: &str) -> Self {
        let (outside, inside) = brackets(&tidy(title));
        let short = strip_edition(&outside);
        let front = subtitle(&short)
            .filter(|(_, rest)| telling(&words(rest)).is_empty())
            .map(|(front, _)| without_first(words(front)));
        let mut whole = words(&outside);
        whole.extend(words(&inside).into_iter().filter(|w| as_year(w).is_none()));
        Self {
            whole,
            plain: words(&outside),
            short: without_first(words(&short)),
            front,
        }
    }

    /// How well the two fit; the more, the better.
    fn fits(&self, other: &Self, same_year: bool) -> Option<(u8, f32)> {
        // Spaces are set differently: "Steel'n'Wood".
        let same = |a: &[String], b: &[String]| !a.is_empty() && a.concat() == b.concat();
        if same(&self.whole, &other.whole) {
            return Some((5, 1.0));
        }
        let short_and_brackets = |name: &Self| -> Vec<String> {
            let extra = name.whole.iter().skip(name.plain.len());
            name.short.iter().chain(extra).cloned().collect()
        };
        let (own, theirs) = (short_and_brackets(self), short_and_brackets(other));
        if telling(&own) == telling(&theirs) {
            if same(&self.plain, &other.plain) {
                return Some((4, 1.0));
            }
            if same(&self.short, &other.plain) {
                return Some((3, 1.0));
            }
            if same(&self.short, &other.short) {
                return Some((2, 1.0));
            }
            let share = |a: &[String], b: &[String]| {
                let (a, b): (HashSet<_>, HashSet<_>) = (a.iter().collect(), b.iter().collect());
                2.0 * a.intersection(&b).count() as f32 / (a.len() + b.len()).max(1) as f32
            };
            let share = share(&self.plain, &other.plain).max(share(&self.short, &other.plain));
            if share >= 0.85 {
                return Some((0, share));
            }
        }
        // One of them has a longer name. Many games start alike, so the year has to agree.
        let longer = [(&self.front, &other.short), (&other.front, &self.short)];
        (same_year
            && longer.iter().any(|(front, short)| {
                front
                    .as_ref()
                    .is_some_and(|front| front == *short && front.concat().chars().count() > 2)
            }))
        .then_some((1, 1.0))
    }
}

impl Wanted {
    pub fn new(game: &Game) -> Self {
        Self::named(&game.title, game.released().map(|(year, _, _)| year))
    }

    /// A year in the name says more than what a store says about its own release.
    fn named(title: &str, released: Option<u16>) -> Self {
        let (_, inside) = brackets(title);
        let year = inside
            .split(|c: char| !c.is_ascii_digit())
            .find_map(as_year);
        Self {
            title: title.to_owned(),
            year: year.or(released),
        }
    }

    /// What to ask a provider for, one after the other until something fits.
    pub fn searches(&self) -> Vec<String> {
        let clean = clean_title(&self.title);
        let short = strip_edition(&self.title);
        let mut titles = Vec::new();
        let first = short
            .strip_suffix(" 1")
            .or_else(|| short.strip_suffix(" I"))
            .map(str::to_owned);
        let front = subtitle(&short).map(|(front, _)| front.to_owned());
        for title in [Some(clean), Some(short), first, front]
            .into_iter()
            .flatten()
        {
            if title.chars().count() > 2 && !titles.contains(&title) {
                titles.push(title);
            }
        }
        if titles.is_empty() {
            titles.push(self.title.clone());
        }
        titles
    }

    pub fn pick(&self, rows: &[Found]) -> Option<u64> {
        let own = Name::new(&self.title);
        if own.plain.is_empty() {
            return None;
        }
        let apart = |row: &Found| Some(self.year?.abs_diff(row.year?));
        let mut fitting: Vec<(&Found, (u8, f32))> = rows
            .iter()
            .filter_map(|row| {
                let same_year = apart(row) == Some(0);
                let title = own
                    .fits(&Name::new(&row.title), same_year)
                    .map(|(rank, share)| (rank * 2 + 1, share));
                let aliases = row.aliases.iter().filter_map(|alias| {
                    let (rank, share) = own.fits(&Name::new(alias), false)?;
                    (rank >= 2).then_some((rank * 2, share))
                });
                let best = title.into_iter().chain(aliases);
                let best = best.max_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))?;
                Some((row, best))
            })
            .collect();
        let best = fitting.iter().map(|(_, fit)| fit.0).max()?;
        fitting.retain(|(_, fit)| fit.0 == best);
        let share = fitting.iter().map(|(_, fit)| fit.1).fold(0.0, f32::max);
        fitting.retain(|(_, fit)| share - fit.1 < 0.035);
        let one = |rows: &[(&Found, (u8, f32))]| {
            let ids: HashSet<u64> = rows.iter().map(|(row, _)| row.id).collect();
            (ids.len() == 1).then(|| ids.into_iter().next()).flatten()
        };
        one(&fitting).or_else(|| {
            let nearest = fitting.iter().filter_map(|(row, _)| apart(row)).min()?;
            fitting.retain(|(row, _)| apart(row) == Some(nearest));
            (nearest <= 1).then(|| one(&fitting)).flatten()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: u64, title: &str, aliases: &[&str], year: u16) -> Found {
        Found {
            id,
            title: title.into(),
            aliases: aliases.iter().map(|&alias| alias.into()).collect(),
            year: (year > 0).then_some(year),
        }
    }
    fn best(title: &str, rows: &[Found]) -> Option<u64> {
        Wanted::named(title, None).pick(rows)
    }
    fn only(title: &str) -> Vec<Found> {
        vec![row(1, title, &[], 0)]
    }

    #[test]
    fn unrelated_games_sequels_and_remakes_are_not_taken() {
        let portals = [row(1, "Portal", &[], 0), row(2, "Portal 2", &[], 0)];
        assert_eq!(best("Portal 2", &portals), Some(2));
        assert_eq!(best("Portal", &portals), Some(1));
        assert_eq!(best("An unrelated racing game", &portals), None);
        for (title, found) in [
            ("Portal", "Portal 2"),
            ("Portal 2", "Portal"),
            ("Tomb Raider Remastered", "Tomb Raider"),
            ("Tomb Raider (Remastered)", "Tomb Raider"),
            ("Savant - Ascent", "Savant: Ascent REMIX"),
            ("Halo Collection", "Halo"),
            ("Fallout New Vegas®: Dead Money", "Fallout: New Vegas"),
        ] {
            assert_eq!(best(title, &only(found)), None, "{title}");
        }
        let same = [row(1, "Portal", &[], 0), row(2, "Portal", &[], 0)];
        assert_eq!(best("Portal", &same), None);
    }

    #[test]
    fn stores_write_the_same_game_in_many_ways() {
        for (title, found) in [
            ("DOOM Eternal - Deluxe Edition", "DOOM Eternal"),
            ("Grand Theft Auto IV", "Grand Theft Auto 4"),
            ("Assassins Creed Syndicate", "Assassin's Creed: Syndicate"),
            ("Dark City: Kyiv - CE", "Dark City: Kyiv"),
            (
                "Goblin Defenders: Steel‘n’ Wood",
                "Goblin Defenders: Steel 'n' Wood",
            ),
            ("System Shock® 2 (1999)", "System Shock 2"),
            ("Gothic 1 Classic", "Gothic"),
            ("Yakuza 0 for Windows 10", "Yakuza 0"),
            ("XCOM: Enemy Unknown Complete Pack", "XCOM: Enemy Unknown"),
            ("DOOM II + Master Levels", "Doom II"),
            ("Another World: 20th Anniversary Edition", "Another World"),
            (
                "Monkey Island 2 Special Edition: LeChuck’s Revenge",
                "Monkey Island 2: LeChuck's Revenge",
            ),
            (
                "Wolfenstein® II: The New Colossus™ Digital Deluxe Edition",
                "Wolfenstein II: The New Colossus",
            ),
        ] {
            assert_eq!(best(title, &only(found)), Some(1), "{title}");
        }
        assert_eq!(strip_edition("Jotun Valhalla Edition"), "Jotun");
        assert_eq!(
            strip_edition("Bulletstorm: Full Clip Edition"),
            "Bulletstorm"
        );
        for whole in ["Deluxe", "Megagoty", "Edition", "Classic Edition"] {
            assert_eq!(strip_edition(whole), whole);
        }
        assert_eq!(Wanted::named("Portal 2", None).searches(), ["Portal 2"]);
        assert_eq!(
            Wanted::named("Gothic 1 Classic", None).searches(),
            ["Gothic 1 Classic", "Gothic 1", "Gothic"]
        );
    }

    #[test]
    fn the_same_edition_comes_before_the_game_itself() {
        let oblivion = "The Elder Scrolls IV: Oblivion";
        for edition in ["GOTY Deluxe", "- Game of the Year Edition", "GOTY Edition"] {
            let title = format!("{oblivion} {edition}");
            assert_eq!(strip_edition(&title), oblivion);
            assert_eq!(best(&title, &only(oblivion)), Some(1), "{title}");
        }
        let both = [
            row(1, oblivion, &[], 0),
            row(2, &format!("{oblivion} - Game of the Year Edition"), &[], 0),
        ];
        assert_eq!(best(&format!("{oblivion} GOTY Deluxe"), &both), Some(1));
        let whole = format!("{oblivion}: Game of the Year Edition");
        assert_eq!(best(&whole, &both), Some(2));
        assert_eq!(best(oblivion, &both), Some(1));
    }

    #[test]
    fn the_year_tells_games_of_one_name_apart() {
        let prey = [
            row(1, "Prey", &[], 2017),
            row(2, "Prey", &[], 2006),
            row(3, "Prey: Mooncrash", &[], 2018),
        ];
        assert_eq!(best("PREY", &prey), None);
        assert_eq!(best("Prey (2006)", &prey), Some(2));
        assert_eq!(Wanted::named("PREY", Some(2017)).pick(&prey), Some(1));
        assert_eq!(Wanted::named("PREY", Some(2012)).pick(&prey), None);
        let seven = [
            row(1, "Final Fantasy VII", &[], 1997),
            row(2, "Final Fantasy VII (NES)", &[], 2005),
            row(3, "Final Fantasy VII Remake", &[], 2020),
        ];
        assert_eq!(best("FINAL FANTASY VII (2013)", &seven), Some(1));
    }

    #[test]
    fn a_longer_name_needs_the_same_year() {
        let figment = [
            row(1, "Figment: Journey Into the Mind", &[], 2017),
            row(2, "Figment 2: Creed Valley", &[], 2023),
        ];
        assert_eq!(best("Figment", &figment), None);
        assert_eq!(Wanted::named("Figment", Some(2017)).pick(&figment), Some(1));
        assert_eq!(Wanted::named("Figment", Some(2010)).pick(&figment), None);
        let arcania = [row(1, "ArcaniA: Fall of Setarrif", &[], 2011)];
        assert_eq!(Wanted::named("ArcaniA", Some(2010)).pick(&arcania), None);
        let duty = [row(1, "Call of Duty", &[], 2003)];
        let modern = Wanted::named("Call of Duty: Modern Warfare", Some(2019));
        assert_eq!(modern.pick(&duty), None);
    }

    #[test]
    fn other_names_count_too() {
        let rows = [
            row(1, "BioShock", &["BioShock: Remastered"], 2007),
            row(2, "BioShock 2", &["BioShock 2: Remastered"], 2010),
        ];
        assert_eq!(best("BioShock™ Remastered", &rows), Some(1));
        assert_eq!(best("BioShock 2 Remastered", &rows), Some(2));
    }

    /// Asks HowLongToBeat for the names in a file, a name and a year in each line.
    #[tokio::test]
    #[ignore = "asks HowLongToBeat"]
    async fn names_from_a_file_are_found() -> anyhow::Result<()> {
        let file = std::fs::read_to_string(std::env::var("BOHCA_NAMES")?)?;
        let providers = bohca_metadata::Providers::new()?;
        for line in file.lines() {
            let (title, year) = line.split_once('\t').unwrap_or((line, ""));
            let wanted = Wanted::named(title, year.parse().ok());
            let mut answer = "-".to_owned();
            for search in wanted.searches() {
                let mut rows = providers.search_hltb(&search).await?;
                rows.retain(|row| !row.times.is_empty());
                let found: Vec<Found> = rows.iter().map(Found::from).collect();
                if let Some(id) = wanted.pick(&found) {
                    let row = rows.iter().find(|row| row.id == id);
                    answer = row.map_or_else(String::new, |row| {
                        format!("{} ({:?}) by {search:?}", row.title, row.year)
                    });
                    break;
                }
                let few = rows.iter().take(4);
                answer = format!(
                    "- {:?}",
                    few.map(|r| (&r.title, r.year)).collect::<Vec<_>>()
                );
            }
            println!("{title} [{year}] => {answer}");
        }
        Ok(())
    }
}
