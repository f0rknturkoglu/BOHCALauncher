//! Games that BOHCA downloads from the store they were bought in, and installs.
use crate::Source;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Everything BOHCA fetches lies here, beside the games.
pub const FOLDER: &str = "BOHCA downloads";

/// One file, as the store lists it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Part {
    pub label: String,
    /// Where the store's own site hands it out. Not an address that opens the file.
    pub page: String,
    /// The store rounds this.
    pub about: u64,
    /// What to call the file, when its address does not tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Of the whole file, if the store's list has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub md5: Option<String>,
}

/// What can be installed in one language: the game, then its owned add-ons.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edition {
    pub language: String,
    pub parts: Vec<Part>,
    pub add_ons: Vec<String>,
}

impl Edition {
    pub fn about(&self) -> u64 {
        self.parts.iter().map(|part| part.about).sum()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offer {
    pub editions: Vec<Edition>,
}

impl Offer {
    /// The edition in the language of the person, else the English one, else the first.
    pub fn best(&self, language: crate::i18n::Language) -> usize {
        let find = |names: &[&str]| {
            self.editions
                .iter()
                .position(|e| names.contains(&e.language.to_lowercase().as_str()))
        };
        let own = match language {
            crate::i18n::Language::Turkish => find(&["türkçe", "turkish"]),
            crate::i18n::Language::English => None,
        };
        own.or_else(|| find(&["english"])).unwrap_or(0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum State {
    /// In the queue, or being fetched right now.
    Waiting,
    Paused,
    Failed,
    /// All files are here and checked.
    Ready,
    Installing,
    Done,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Download {
    pub id: String,
    pub source: Source,
    pub source_id: String,
    pub game: String,
    pub title: String,
    pub language: String,
    /// The folder that holds the games.
    pub library: PathBuf,
    pub parts: Vec<Part>,
    /// The names of the fetched files in the order to install them; empty until all are here.
    #[serde(default)]
    pub files: Vec<String>,
    /// Without the windows of the store's installer.
    pub quiet: bool,
    /// Install as soon as the files are here.
    pub install: bool,
    pub state: State,
    #[serde(default)]
    pub problem: Option<String>,
    /// The store wants the person to sign in again.
    #[serde(default)]
    pub sign_in: bool,
    pub size: u64,
    pub done: u64,
    pub added_at: i64,
}

impl Download {
    /// Where the installers go.
    pub fn files(&self) -> PathBuf {
        let name = format!("{} [{}]", folder_name(&self.title), self.source_id);
        self.library.join(FOLDER).join(name)
    }

    /// Where the game goes.
    pub fn target(&self) -> PathBuf {
        self.library.join(folder_name(&self.title))
    }

    pub fn is_over(&self) -> bool {
        self.state == State::Done
    }
}

/// A game that BOHCA put somewhere by itself. Unlike an installer, that leaves no trace in
/// Windows, so BOHCA has to remember it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placed {
    pub source: Source,
    pub source_id: String,
    pub title: String,
    pub folder: PathBuf,
    pub program: PathBuf,
    pub arguments: Vec<String>,
    /// The page of what was installed.
    pub page: String,
    pub placed_at: i64,
}

impl Placed {
    /// Whether the person deleted it. A drive that is not connected proves nothing, so the
    /// folder around it has to be there.
    pub fn is_gone(&self) -> bool {
        !self.folder.exists() && self.folder.parent().is_some_and(|around| around.is_dir())
    }
}

/// How far the download that runs now has come.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    pub id: String,
    pub phase: Phase,
    pub done: u64,
    pub size: u64,
    /// Bytes per second.
    pub speed: u64,
}

impl Progress {
    pub fn seconds_left(&self) -> Option<u64> {
        (self.speed > 0 && self.phase == Phase::Fetching)
            .then(|| self.size.saturating_sub(self.done) / self.speed)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Fetches what is needed to unpack the game.
    Tool,
    /// Asks the store for the files.
    Asking,
    /// Reads what was there before an interruption.
    Checking,
    Fetching,
}

/// Turns a title into a name that Windows accepts for a folder.
pub fn folder_name(title: &str) -> String {
    let mut name = String::new();
    for c in title.chars() {
        let c = match c {
            ':' => {
                name.push_str(" -");
                continue;
            }
            '™' | '®' | '©' => continue,
            '<' | '>' | '"' | '/' | '\\' | '|' | '?' | '*' => ' ',
            c if c.is_control() => ' ',
            c => c,
        };
        name.push(c);
    }
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = name.chars().take(80).collect();
    let short = short.trim_matches(['.', ' ']);
    let stem = short.split('.').next().unwrap_or_default();
    let taken = matches!(
        stem.trim().to_ascii_uppercase().as_str(),
        "" | "CON" | "PRN" | "AUX" | "NUL"
    ) || (stem.len() == 4
        && ["COM", "LPT"].iter().any(|p| {
            stem.get(..3)
                .is_some_and(|start| start.eq_ignore_ascii_case(p))
        })
        && stem.ends_with(|c: char| c.is_ascii_digit()));
    if taken {
        format!("Game {short}").trim().to_owned()
    } else {
        short.to_owned()
    }
}

/// Whether games and downloads may go there.
pub fn is_usable_library(path: &Path) -> bool {
    path.is_absolute()
        && path
            .to_str()
            .is_some_and(|text| text.len() < 160 && !text.contains('"'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Language;

    #[test]
    fn titles_become_folders_that_windows_accepts() {
        for (title, name) in [
            ("Half-Life", "Half-Life"),
            ("Mount & Blade: Warband", "Mount & Blade - Warband"),
            ("What?  A/B \\ \"C\"...", "What A B C"),
            ("The Witcher® 3", "The Witcher 3"),
            ("..\\..\\Windows", "Windows"),
            ("CON", "Game CON"),
            ("com1.txt", "Game com1.txt"),
            ("???", "Game"),
            ("Kar Küresi Ağrı", "Kar Küresi Ağrı"),
        ] {
            assert_eq!(folder_name(title), name, "{title}");
        }
        assert!(folder_name(&"a ".repeat(200)).len() <= 80);
    }

    #[test]
    fn the_language_of_the_person_comes_first() {
        let edition = |language: &str| Edition {
            language: language.into(),
            parts: vec![],
            add_ons: vec![],
        };
        let offer = Offer {
            editions: vec![edition("Deutsch"), edition("English"), edition("Türkçe")],
        };
        assert_eq!(offer.best(Language::Turkish), 2);
        assert_eq!(offer.best(Language::English), 1);
        let one = Offer {
            editions: vec![edition("Deutsch")],
        };
        assert_eq!(one.best(Language::Turkish), 0);
    }

    #[test]
    fn a_games_folder_is_a_full_path() {
        assert!(is_usable_library(Path::new(r"D:\Games")));
        assert!(!is_usable_library(Path::new("Games")));
        assert!(!is_usable_library(Path::new("D:\\Ga\"mes")));
    }
}
