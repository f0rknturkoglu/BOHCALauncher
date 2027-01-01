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

impl Part {
    /// What it adds to the mark of a version whose makers do not name it.
    pub fn marked(&self) -> String {
        format!("|{} {}", self.page, self.about)
    }
}

/// Tells one edition of a game from others, and its versions from each other.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
    /// Stays the same when a newer version comes out.
    pub edition: String,
    /// Differs from version to version.
    pub mark: String,
    /// As its makers call it, if they do.
    #[serde(default)]
    pub name: Option<String>,
}

/// An add-on that the person owns, with how many of the files are its own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AddOn {
    pub title: String,
    pub parts: usize,
}

/// What can be installed in one language: the game, then its owned add-ons.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Edition {
    pub language: String,
    /// Those of the game, then those of each add-on in turn.
    pub parts: Vec<Part>,
    pub add_ons: Vec<AddOn>,
    pub version: Version,
}

impl Edition {
    pub fn about(&self) -> u64 {
        self.parts.iter().map(|part| part.about).sum()
    }

    /// The files of each add-on.
    pub fn of_add_ons(&self) -> impl Iterator<Item = (&AddOn, &[Part])> {
        let own: usize = self.add_ons.iter().map(|more| more.parts).sum();
        let mut at = self.parts.len().saturating_sub(own);
        self.add_ons.iter().map(move |more| {
            let end = (at + more.parts).min(self.parts.len());
            let parts = &self.parts[at.min(end)..end];
            at = end;
            (more, parts)
        })
    }

    /// The same without some add-ons. Its version does not change with what was left out.
    pub fn without(mut self, left_out: &[String]) -> Self {
        if left_out.is_empty() {
            return self;
        }
        let gone: Vec<Part> = (self.of_add_ons())
            .filter(|(more, _)| left_out.contains(&more.title))
            .flat_map(|(_, parts)| parts.to_vec())
            .collect();
        for part in &gone {
            self.version.mark = self.version.mark.replacen(&part.marked(), "", 1);
        }
        self.parts.retain(|part| !gone.contains(part));
        self.add_ons.retain(|more| !left_out.contains(&more.title));
        self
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
        let names = language.gog_names();
        let own = (!names.is_empty()).then(|| find(names)).flatten();
        own.or_else(|| find(&["english"])).unwrap_or(0)
    }

    /// The edition that is installed, as the store has it now. When its makers replaced it with
    /// another one, that is the usual choice.
    pub fn now(&self, installed: &Version, language: crate::i18n::Language) -> Option<&Edition> {
        (self.editions.iter())
            .find(|e| e.version.edition == installed.edition)
            .or_else(|| self.editions.get(self.best(language)))
    }
}

/// Why something is fetched.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Why {
    #[default]
    Install,
    Update,
    Repair,
}

/// What the PC shall do once nothing is left to fetch or install. Asked for anew every time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WhenDone {
    #[default]
    Nothing,
    Sleep,
    ShutDown,
}

/// What holds the queue back, and what comes after it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rules {
    /// The hour at which it goes on.
    pub waits_until: Option<u8>,
    /// Slow for a while, because the person asked for it.
    pub slow: bool,
    pub when_done: WhenDone,
    /// Seconds until the PC sleeps or shuts down.
    pub ends_in: Option<u32>,
}

/// Whether an hour lies within these, which may go past midnight. The same hour twice means
/// the whole day.
pub fn is_within((from, to): (u8, u8), hour: u8) -> bool {
    match from.cmp(&to) {
        std::cmp::Ordering::Less => (from..to).contains(&hour),
        std::cmp::Ordering::Equal => true,
        std::cmp::Ordering::Greater => hour >= from || hour < to,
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
    #[serde(default)]
    pub why: Why,
    /// Where the game is already, for an update or a repair.
    #[serde(default)]
    pub folder: Option<PathBuf>,
    #[serde(default)]
    pub version: Version,
    /// Add-ons that the person did not want.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<String>,
}

impl Download {
    /// Where the installers go.
    pub fn files(&self) -> PathBuf {
        let name = format!("{} [{}]", folder_name(&self.title), self.source_id);
        self.library.join(FOLDER).join(name)
    }

    /// Where the game goes.
    pub fn target(&self) -> PathBuf {
        (self.folder.clone()).unwrap_or_else(|| self.library.join(folder_name(&self.title)))
    }

    pub fn is_over(&self) -> bool {
        self.state == State::Done
    }
}

/// A game that BOHCA installed. Those it unpacked by itself leave no trace in Windows, so BOHCA
/// has to remember them. It takes care of these games only, not of what others installed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placed {
    pub source: Source,
    pub source_id: String,
    pub title: String,
    pub folder: PathBuf,
    /// Empty where the installer told Windows about it.
    pub program: PathBuf,
    pub arguments: Vec<String>,
    /// The page of what was installed.
    pub page: String,
    pub placed_at: i64,
    #[serde(default)]
    pub version: Version,
    /// What the store had instead when BOHCA last looked, if it was something else.
    #[serde(default)]
    pub newer: Option<Version>,
    #[serde(default)]
    pub looked_at: i64,
    /// Add-ons that the person did not want; an update does not bring them either.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<String>,
}

impl Placed {
    pub fn is(&self, source: Source, source_id: &str) -> bool {
        self.source == source && self.source_id == source_id
    }

    /// Whether a store's installer put it there, and its uninstaller has to take it away.
    pub fn has_uninstaller(&self) -> bool {
        self.source == Source::Gog || uninstallers(&self.folder).is_some_and(|all| !all.is_empty())
    }

    /// Whether the person deleted it. A drive that is not connected proves nothing, so the
    /// folder around it has to be there.
    pub fn is_gone(&self) -> bool {
        // A link counts even while the drive it leads to is away.
        let exists = |path: &Path| path.symlink_metadata().is_ok();
        if link_aside(&self.folder).is_some_and(|link| exists(&link)) {
            // It is being uninstalled.
            return false;
        }
        let there = exists(&self.folder);
        let around = self.folder.parent().is_some_and(|around| around.is_dir());
        // GOG's uninstaller deletes itself, but may leave saves behind.
        let uninstalled = self.source == Source::Gog
            && uninstallers(&self.folder).is_some_and(|all| all.is_empty());
        (!there && around) || uninstalled
    }
}

/// What the link to a game that was moved is called while its uninstaller runs.
pub fn link_aside(folder: &Path) -> Option<PathBuf> {
    let name = folder.file_name()?.to_string_lossy();
    Some(folder.with_file_name(format!("{name}.bohca-link")))
}

/// The uninstallers that lie in the folder of a game. `None` when it cannot be read.
pub fn uninstallers(folder: &Path) -> Option<Vec<PathBuf>> {
    let mut found: Vec<_> = (std::fs::read_dir(folder).ok()?.flatten())
        .filter(|file| {
            let name = file.file_name().to_string_lossy().to_lowercase();
            name.starts_with("unins") && name.ends_with(".exe")
        })
        .map(|file| file.path())
        .collect();
    found.sort();
    Some(found)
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

    #[test]
    fn hours_may_go_past_midnight() {
        assert!(is_within((2, 8), 2) && is_within((2, 8), 7) && !is_within((2, 8), 8));
        assert!(is_within((22, 6), 23) && is_within((22, 6), 0) && !is_within((22, 6), 6));
        assert!(is_within((5, 5), 17));
    }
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
            ..Edition::default()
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
    fn an_edition_is_found_again_in_its_newer_version() {
        let edition = |edition: &str, mark: &str| Edition {
            language: "English".into(),
            version: Version {
                edition: edition.into(),
                mark: mark.into(),
                name: None,
            },
            ..Edition::default()
        };
        let offer = Offer {
            editions: vec![edition("full", "2"), edition("32", "2")],
        };
        let now = |name: &str| {
            let installed = edition(name, "1").version;
            Some(
                offer
                    .now(&installed, Language::English)?
                    .version
                    .edition
                    .clone(),
            )
        };
        assert_eq!(now("32").as_deref(), Some("32"));
        // Its makers took it down.
        assert_eq!(now("old").as_deref(), Some("full"));
    }

    #[test]
    fn a_gog_game_without_its_uninstaller_is_gone() -> std::io::Result<()> {
        let place = tempfile::tempdir()?;
        let folder = place.path().join("Game");
        std::fs::create_dir(&folder)?;
        let mut game = Placed {
            source: Source::Gog,
            source_id: "1".into(),
            title: "Game".into(),
            folder: folder.clone(),
            program: PathBuf::new(),
            arguments: vec![],
            page: String::new(),
            placed_at: 0,
            version: Version::default(),
            newer: None,
            looked_at: 0,
            left_out: Vec::new(),
        };
        std::fs::write(folder.join("save.dat"), "x")?;
        assert!(game.is_gone());
        std::fs::write(folder.join("unins000.exe"), "x")?;
        assert!(!game.is_gone() && game.has_uninstaller());
        game.source = Source::Itch;
        assert!(!game.is_gone() && game.has_uninstaller());
        // The drive is away.
        game.folder = place.path().join("drive").join("Game");
        assert!(!game.is_gone());
        Ok(())
    }

    #[test]
    fn a_games_folder_is_a_full_path() {
        assert!(is_usable_library(Path::new(r"D:\Games")));
        assert!(!is_usable_library(Path::new("Games")));
        assert!(!is_usable_library(Path::new("D:\\Ga\"mes")));
    }
}
