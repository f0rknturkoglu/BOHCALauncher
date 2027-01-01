//! What Steam tells of a game in fixed words: the languages it speaks and how it is played.
//! Everything here knows the answer "not known", which is neither yes nor no.
use crate::{Game, t};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// The fields in which both are kept. Nobody edits them by hand.
pub const FACT_FIELDS: [&str; 4] = [LANGUAGES_FIELD, MODES_FIELD, SERIES_FIELD, SIZE_FIELD];
pub const LANGUAGES_FIELD: &str = "languages";
pub const MODES_FIELD: &str = "play_modes";
/// The name of the series a game belongs to.
pub const SERIES_FIELD: &str = "series";
/// The bytes that an installed game took when BOHCA last added them up.
pub const SIZE_FIELD: &str = "disk_size";

impl Game {
    pub fn series(&self) -> Option<&str> {
        let name = self.metadata.get(SERIES_FIELD)?.trim();
        (!name.is_empty()).then_some(name)
    }
    /// Nothing for a game that is not installed or was never measured.
    pub fn size_on_disk(&self) -> Option<u64> {
        let size = self.metadata.get(SIZE_FIELD)?.parse().ok()?;
        (self.installed() && size > 0).then_some(size)
    }
}

/// The short name of a language, Steam's number for it, and how it calls itself.
pub const LANGUAGES: [(&str, u64, &str); 31] = [
    ("en", 0, "English"),
    ("de", 1, "Deutsch"),
    ("fr", 2, "Français"),
    ("it", 3, "Italiano"),
    ("ko", 4, "한국어"),
    ("es", 5, "Español (España)"),
    ("zh-CN", 6, "简体中文"),
    ("zh-TW", 7, "繁體中文"),
    ("ru", 8, "Русский"),
    ("th", 9, "ไทย"),
    ("ja", 10, "日本語"),
    ("pt", 11, "Português (Portugal)"),
    ("pl", 12, "Polski"),
    ("da", 13, "Dansk"),
    ("nl", 14, "Nederlands"),
    ("fi", 15, "Suomi"),
    ("no", 16, "Norsk"),
    ("sv", 17, "Svenska"),
    ("hu", 18, "Magyar"),
    ("cs", 19, "Čeština"),
    ("ro", 20, "Română"),
    ("tr", 21, "Türkçe"),
    ("pt-BR", 22, "Português (Brasil)"),
    ("bg", 23, "Български"),
    ("el", 24, "Ελληνικά"),
    ("ar", 25, "العربية"),
    ("uk", 26, "Українська"),
    ("es-419", 27, "Español (Latinoamérica)"),
    ("vi", 28, "Tiếng Việt"),
    ("id", 30, "Bahasa Indonesia"),
    ("ms", 31, "Bahasa Melayu"),
];

/// How a language calls itself. One from a newer BOHCA keeps its short name.
pub fn language_name(code: &str) -> &str {
    (LANGUAGES.iter().find(|(known, ..)| *known == code)).map_or(code, |(.., name)| name)
}

/// Where in a game a language is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Voice {
    #[default]
    Interface,
    Subtitles,
    Audio,
}
impl Voice {
    pub const ALL: [Self; 3] = [Self::Interface, Self::Subtitles, Self::Audio];
    pub fn label(self) -> &'static str {
        match self {
            Self::Interface => t!("facts.interface"),
            Self::Subtitles => t!("facts.subtitles"),
            Self::Audio => t!("facts.audio"),
        }
    }
    fn letter(self) -> char {
        match self {
            Self::Interface => 'i',
            Self::Subtitles => 's',
            Self::Audio => 'a',
        }
    }
}

/// How a game is played, and with whom.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayMode {
    Single,
    Coop,
    OnlineCoop,
    CoopOnOneScreen,
    OneScreen,
    Online,
    CrossPlay,
}
impl PlayMode {
    pub const ALL: [Self; 7] = [
        Self::Single,
        Self::Coop,
        Self::OnlineCoop,
        Self::CoopOnOneScreen,
        Self::OneScreen,
        Self::Online,
        Self::CrossPlay,
    ];
    pub fn key(self) -> &'static str {
        match self {
            Self::Single => "single",
            Self::Coop => "coop",
            Self::OnlineCoop => "online_coop",
            Self::CoopOnOneScreen => "coop_on_one_screen",
            Self::OneScreen => "one_screen",
            Self::Online => "online",
            Self::CrossPlay => "cross_play",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Single => t!("facts.single"),
            Self::Coop => t!("facts.coop"),
            Self::OnlineCoop => t!("facts.online_coop"),
            Self::CoopOnOneScreen => t!("facts.coop_on_one_screen"),
            Self::OneScreen => t!("facts.one_screen"),
            Self::Online => t!("facts.online"),
            Self::CrossPlay => t!("facts.cross_play"),
        }
    }
    /// The numbers of Steam's categories that mean this.
    fn at_steam(self) -> &'static [u64] {
        match self {
            Self::Single => &[2],
            Self::Coop => &[9, 38, 39, 48],
            Self::OnlineCoop => &[38],
            Self::CoopOnOneScreen => &[39],
            Self::OneScreen => &[24, 37, 39],
            Self::Online => &[20, 36, 38],
            Self::CrossPlay => &[27],
        }
    }
}

/// The languages as they are kept: "tr=is,en=isa". `spoken` has Steam's number of each, and
/// whether it is in the interface, the subtitles and the audio.
pub fn write_languages(spoken: impl IntoIterator<Item = (u64, [bool; 3])>) -> String {
    let mut parts = Vec::new();
    for (number, has) in spoken {
        let Some((code, ..)) = LANGUAGES.iter().find(|(_, known, _)| *known == number) else {
            continue;
        };
        let letters: String = (Voice::ALL.iter().zip(has))
            .filter(|(_, has)| *has)
            .map(|(voice, _)| voice.letter())
            .collect();
        if !letters.is_empty() {
            parts.push(format!("{code}={letters}"));
        }
    }
    parts.join(",")
}

/// The ways to play as they are kept, from the numbers of Steam's categories.
pub fn write_modes(categories: &[u64]) -> String {
    let modes = PlayMode::ALL
        .into_iter()
        .filter(|mode| mode.at_steam().iter().any(|c| categories.contains(c)));
    modes.map(PlayMode::key).collect::<Vec<_>>().join(",")
}

impl Game {
    fn fact(&self, field: &str) -> Option<&str> {
        self.metadata
            .get(field)
            .map(|text| text.trim())
            .filter(|text| !text.is_empty())
    }

    /// Every language with the places where the game has it.
    pub fn languages(&self) -> impl Iterator<Item = (&str, &str)> {
        (self.fact(LANGUAGES_FIELD).unwrap_or_default())
            .split(',')
            .filter_map(|part| part.split_once('='))
    }

    /// `None` if nobody told what the game speaks.
    pub fn speaks(&self, language: &str, voice: Voice) -> Option<bool> {
        self.fact(LANGUAGES_FIELD)?;
        let places = self.languages().find(|(code, _)| *code == language);
        Some(places.is_some_and(|(_, places)| places.contains(voice.letter())))
    }

    /// `None` if nobody told how the game is played.
    pub fn is_played(&self, mode: PlayMode) -> Option<bool> {
        let modes = self.fact(MODES_FIELD)?;
        Some(modes.split(',').any(|key| key == mode.key()))
    }
}

/// How many games speak each language and are played in each way.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FactCounts {
    /// The most frequent first.
    pub languages: Vec<(String, usize)>,
    pub modes: Vec<(PlayMode, usize)>,
}

impl FactCounts {
    pub fn of(games: &[Game]) -> Self {
        let mut languages: HashMap<&str, usize> = HashMap::new();
        for (code, _) in games.iter().flat_map(Game::languages) {
            *languages.entry(code).or_default() += 1;
        }
        let mut languages: Vec<_> = (languages.into_iter())
            .map(|(code, count)| (code.to_owned(), count))
            .collect();
        languages.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let modes = (PlayMode::ALL.into_iter())
            .map(|mode| {
                let fitting = games.iter().filter(|g| g.is_played(mode) == Some(true));
                (mode, fitting.count())
            })
            .filter(|(_, count)| *count > 0)
            .collect();
        Self { languages, modes }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collections::Rule;

    fn game(languages: &str, modes: &str) -> serde_json::Result<Game> {
        let mut game: Game = serde_json::from_str(
            r#"{"id":"a","title":"A","sort_title":"a","favorite":false,"tags":[],"records":[],
                "profiles":[],"description":"","observed_seconds":0,"title_locked":false,
                "metadata":{}}"#,
        )?;
        game.metadata
            .insert(LANGUAGES_FIELD.into(), languages.into());
        game.metadata.insert(MODES_FIELD.into(), modes.into());
        Ok(game)
    }

    #[test]
    fn what_steam_tells_is_found_again() -> serde_json::Result<()> {
        let languages = write_languages([
            (0, [true, true, true]),
            (21, [true, true, false]),
            (8, [false; 3]),
            (999, [true; 3]),
        ]);
        assert_eq!(languages, "en=isa,tr=is");
        let modes = write_modes(&[1, 9, 38, 39, 24]);
        assert_eq!(
            modes,
            "coop,online_coop,coop_on_one_screen,one_screen,online"
        );
        let game = game(&languages, &modes)?;
        assert_eq!(game.speaks("tr", Voice::Subtitles), Some(true));
        assert_eq!(game.speaks("tr", Voice::Audio), Some(false));
        assert_eq!(game.speaks("ru", Voice::Interface), Some(false));
        assert_eq!(game.is_played(PlayMode::Coop), Some(true));
        assert_eq!(game.is_played(PlayMode::Single), Some(false));
        let counts = FactCounts::of(&[game.clone(), game]);
        assert_eq!(counts.languages, [("en".into(), 2), ("tr".into(), 2)]);
        assert_eq!(counts.modes.len(), 5);
        Ok(())
    }

    #[test]
    fn what_nobody_told_fits_neither_side() -> serde_json::Result<()> {
        let game = game("", "")?;
        assert_eq!(game.speaks("tr", Voice::Interface), None);
        assert_eq!(game.is_played(PlayMode::Single), None);
        for is in [true, false] {
            let language = Rule::Language {
                language: "tr".into(),
                voice: Voice::Interface,
                is,
            };
            let mode = PlayMode::Coop;
            assert!(!language.accepts(&game, 0));
            assert!(!Rule::Mode { mode, is }.accepts(&game, 0));
        }
        Ok(())
    }
}
