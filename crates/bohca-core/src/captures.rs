//! Screenshots and clips that Steam and Windows' Game Bar made on this PC.
use crate::{Game, Source, saves::title_key};
use std::{collections::HashMap, path::PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Origin {
    Steam,
    GameBar,
    Bohca,
}

impl Origin {
    /// All go by their own names in every language.
    pub fn label(self) -> &'static str {
        match self {
            Self::Steam => "Steam",
            Self::GameBar => "Game Bar",
            Self::Bohca => "BOHCA",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Capture {
    pub path: PathBuf,
    /// The game in the library, when it is known.
    pub game: Option<String>,
    /// What it was called when it was made, empty when unknown.
    pub title: String,
    pub origin: Origin,
    pub video: bool,
    pub taken_at: i64,
    /// The same on the clock on the wall.
    pub taken_local: i64,
}

/// Finds the game that a capture belongs to.
#[derive(Clone, Debug, Default)]
pub struct Owners {
    /// Nothing for a game that is hidden.
    steam: HashMap<String, Option<usize>>,
    titles: HashMap<String, Option<usize>>,
    games: Vec<(String, String)>,
}

impl Owners {
    /// `hidden` has the source, its number and the title of every hidden copy.
    pub fn new(games: &[Game], hidden: &[(Source, String, String)]) -> Self {
        let mut owners = Self::default();
        for (at, game) in games.iter().enumerate() {
            owners.games.push((game.id.clone(), game.title.clone()));
            let titles = game.records.iter().map(|record| &record.title);
            for title in std::iter::once(&game.title).chain(titles) {
                owners.titles.entry(title_key(title)).or_insert(Some(at));
            }
            for record in game.records.iter().filter(|r| r.source == Source::Steam) {
                owners.steam.insert(record.source_id.clone(), Some(at));
            }
        }
        for (source, number, title) in hidden {
            owners.titles.entry(title_key(title)).or_insert(None);
            if *source == Source::Steam {
                owners.steam.entry(number.clone()).or_insert(None);
            }
        }
        owners.titles.remove("");
        owners
    }

    /// The game and its title, or nothing at all for a game that is hidden.
    fn found(
        &self,
        owner: Option<&Option<usize>>,
        title: &str,
    ) -> Option<(Option<String>, String)> {
        match owner {
            Some(None) => None,
            Some(Some(at)) => self
                .games
                .get(*at)
                .map(|(id, title)| (Some(id.clone()), title.clone())),
            None => Some((None, title.to_owned())),
        }
    }

    pub fn of_steam(&self, app: &str) -> Option<(Option<String>, String)> {
        self.found(self.steam.get(app), "")
    }

    /// `name` is the name of the file, which starts with the title of the window.
    pub fn of_file(&self, name: &str) -> Option<(Option<String>, String)> {
        let title = window_title(name);
        self.found(self.titles.get(&title_key(title)), title)
    }
}

/// Filename for a screenshot saved by BOHCA's in-game panel.
pub fn screenshot_filename(title: &str, taken: LocalTime) -> String {
    filename(title, taken, "png")
}

/// Filename for a clip of the last half minute.
pub fn clip_filename(title: &str, taken: LocalTime) -> String {
    filename(title, taken, "mp4")
}

/// Year, month, day, hour, minute and second.
pub type LocalTime = (i32, u32, u32, u32, u32, u32);

/// Format matches `window_title` so the gallery always attributes it back to the game.
fn filename(title: &str, taken: LocalTime, kind: &str) -> String {
    let (year, month, day, hour, minute, second) = taken;
    let clean: String = title
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
        })
        .collect();
    let clean = clean.trim().trim_end_matches(['.', ' ']);
    let base = if clean.is_empty() { "BOHCA" } else { clean };
    format!("{base} {year:04}-{month:02}-{day:02} {hour:02}-{minute:02}-{second:02}.{kind}")
}

/// "Halo Infinite 2026-01-05 20-11-05" is "Halo Infinite"; how the date is
/// written depends on the settings of Windows.
fn window_title(name: &str) -> &str {
    let is_date = |word: &str| {
        word.contains(|c: char| c.is_ascii_digit())
            && word.contains(['-', '_', '.', '/'])
            && word
                .chars()
                .all(|c| c.is_ascii_digit() || "-_./".contains(c))
    };
    let mut title = name.trim();
    // A part that was cut out of a clip has its seconds behind the date, such as "4-13".
    if let Some((whole, part)) = title.rsplit_once(' ')
        && is_date(part)
        && (whole.rsplit(' ').take(2))
            .filter(|word| is_date(word))
            .count()
            == 2
    {
        title = whole;
    }
    let mut dates = 0;
    while let Some((before, last)) = title.rsplit_once(char::is_whitespace) {
        if is_date(last) {
            dates += 1;
        } else if dates > 0 || last.chars().count() > 4 || last.contains(|c: char| c.is_numeric()) {
            // Only "PM" and the like may follow the time.
            break;
        } else if !before
            .rsplit(char::is_whitespace)
            .next()
            .is_some_and(is_date)
        {
            break;
        }
        title = before.trim_end();
        if dates == 2 {
            break;
        }
    }
    title
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_date_is_taken_off_the_title() {
        for (name, title) in [
            ("Halo Infinite 2026-01-05 20-11-05", "Halo Infinite"),
            ("Portal 2 2026-01-05 20-11-05 4-13", "Portal 2"),
            ("Portal 2 5.12.2026 21_03_11", "Portal 2"),
            ("Portal 2 1_5_2026 8_11_05 PM", "Portal 2"),
            (
                "Sid Meier’s Civilization® VI 12.01.2026 09_05_00",
                "Sid Meier’s Civilization® VI",
            ),
            ("FIFA 23", "FIFA 23"),
            ("Fall Guys", "Fall Guys"),
            ("v1.0 game", "v1.0 game"),
            ("2026-01-05", "2026-01-05"),
        ] {
            assert_eq!(window_title(name), title, "{name}");
        }
    }

    #[test]
    fn captures_find_their_game() {
        let game = Game {
            id: "one".into(),
            title: "Portal 2".into(),
            ..Game::default()
        };
        let hidden = (Source::Steam, "440".into(), "Secret™".into());
        let owners = Owners::new(&[game], &[hidden]);
        assert_eq!(owners.of_steam("440"), None);
        assert_eq!(
            owners.of_file("PORTAL 2™ 2026-01-05 20-11-05"),
            Some((Some("one".into()), "Portal 2".into()))
        );
        assert_eq!(owners.of_file("Secret 2026-01-05 20-11-05"), None);
        assert_eq!(
            owners.of_file("Desktop 2026-01-05 20-11-05"),
            Some((None, "Desktop".into()))
        );
        assert_eq!(owners.of_steam("620"), Some((None, String::new())));
    }

    #[test]
    fn screenshot_filename_sanitizes_and_round_trips_owner() {
        let name = screenshot_filename("DOOM: Eternal / DLC?", (2026, 12, 29, 23, 5, 9));
        assert_eq!(name, "DOOM Eternal  DLC 2026-12-29 23-05-09.png");
        assert_eq!(
            screenshot_filename("...:***", (2026, 12, 29, 23, 5, 9)),
            "BOHCA 2026-12-29 23-05-09.png"
        );
        assert_eq!(
            clip_filename("Portal 2", (2026, 1, 2, 3, 4, 5)),
            "Portal 2 2026-01-02 03-04-05.mp4"
        );
        let game = Game {
            id: "portal".into(),
            title: "Portal 2".into(),
            ..Game::default()
        };
        let owners = Owners::new(&[game], &[]);
        let file = screenshot_filename("Portal 2", (2026, 12, 29, 23, 5, 9));
        let stem = file.strip_suffix(".png").unwrap_or(&file);
        assert_eq!(
            owners.of_file(stem),
            Some((Some("portal".into()), "Portal 2".into()))
        );
    }
}
