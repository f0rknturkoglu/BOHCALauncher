//! Finds a game's saves on this PC, from known locations or, failing that, by folder name.
use bohca_core::{
    Game, Source,
    saves::{GameSaves, SaveRule},
};
use glob::{MatchOptions, Pattern};
use std::path::{Path, PathBuf};

/// Wildcards in odd places could otherwise walk through a whole game or drive.
const MAX_MATCHES: usize = 2_000;
const MAX_FILES: usize = 100_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FoundBy {
    /// The game is in the list of known save locations.
    KnownLocation,
    /// The user picked this folder.
    Chosen,
    /// An emulator keeps them there.
    Emulator,
    /// Only a folder with the game's name was found.
    FolderName,
    #[default]
    Nothing,
}

/// A folder with saves: all of it, or only the named files in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavePlace {
    pub folder: PathBuf,
    pub only: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FoundSaves {
    pub by: FoundBy,
    pub places: Vec<SavePlace>,
    pub files: usize,
    pub bytes: u64,
    /// Some saves lie in the Windows registry.
    pub registry: bool,
    /// Existing `HKEY_CURRENT_USER\Software\...` save keys found on this PC.
    pub registry_keys: Vec<String>,
    /// Number of registry values under `registry_keys`.
    pub registry_entries: usize,
    /// A memory card that holds saves of other games as well.
    pub with_others: bool,
}

/// Folders that placeholders stand for.
#[derive(Clone, Debug, Default)]
pub(crate) struct Folders {
    pub(crate) home: PathBuf,
    pub(crate) documents: PathBuf,
    pub(crate) roaming: PathBuf,
    pub(crate) local: PathBuf,
    pub(crate) public: PathBuf,
    pub(crate) program_data: PathBuf,
    windows: PathBuf,
    user_name: String,
    pub(crate) steam: Vec<PathBuf>,
}

impl Folders {
    pub(crate) fn of_this_pc() -> Option<Self> {
        let user = directories::UserDirs::new()?;
        let base = directories::BaseDirs::new()?;
        let home = base.home_dir().to_path_buf();
        let variable = |name| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .unwrap_or_default()
        };
        #[cfg(windows)]
        let steam = crate::steam_roots();
        #[cfg(not(windows))]
        let steam = Vec::new();
        Some(Self {
            // Asks Windows, because Documents is often moved into OneDrive.
            documents: user
                .document_dir()
                .map_or_else(|| home.join("Documents"), Path::to_path_buf),
            roaming: base.config_dir().to_path_buf(),
            local: base.data_local_dir().to_path_buf(),
            public: variable("PUBLIC"),
            program_data: variable("PROGRAMDATA"),
            windows: variable("WINDIR"),
            user_name: std::env::var("USERNAME").unwrap_or_default(),
            home,
            steam,
        })
    }

    /// Folders shared by many programs. None of them can be one game's saves.
    fn shared(&self) -> Vec<PathBuf> {
        let mut shared = vec![
            self.documents.join("My Games"),
            self.home.join("Saved Games"),
            self.home.join("Documents"),
            self.home.join("AppData").join("LocalLow"),
            self.home.join("AppData"),
            self.local.join("Packages"),
            self.home.clone(),
            self.documents.clone(),
            self.roaming.clone(),
            self.local.clone(),
            self.public.clone(),
            self.program_data.clone(),
            self.windows.clone(),
        ];
        shared.extend(self.steam.iter().cloned());
        shared.extend(self.steam.iter().map(|root| root.join("userdata")));
        shared.retain(|path| !path.as_os_str().is_empty());
        shared
    }
}

/// Where one installed copy lies.
struct Copy<'a> {
    source: Source,
    id: &'a str,
    folder: &'a Path,
}

/// Looks for the saves of `game`. Reads the disk, so never call it on the UI thread.
pub fn find_saves(game: &Game, known: Option<&GameSaves>) -> FoundSaves {
    let Some(folders) = Folders::of_this_pc() else {
        return FoundSaves::default();
    };
    find_in(game, known, &folders)
}

/// A folder the user picked, with all its files.
pub fn chosen_saves(folder: PathBuf) -> FoundSaves {
    let places = vec![SavePlace {
        folder,
        only: vec![],
    }];
    let (files, bytes) = measure(&places);
    FoundSaves {
        by: FoundBy::Chosen,
        places,
        files,
        bytes,
        registry: false,
        registry_keys: Vec::new(),
        registry_entries: 0,
        with_others: false,
    }
}

fn find_in(game: &Game, known: Option<&GameSaves>, folders: &Folders) -> FoundSaves {
    let copies: Vec<Copy> = game
        .records
        .iter()
        .flat_map(|record| {
            record.installations.iter().map(|folder| Copy {
                source: record.source,
                id: &record.source_id,
                folder,
            })
        })
        .collect();
    let mut found = FoundSaves::default();
    if let Some(known) = known {
        found.registry = known.registry;
        let stores: Vec<&str> = game.records.iter().map(|r| store_name(r.source)).collect();
        let fits = |rule: &&SaveRule| {
            rule.store
                .as_deref()
                .is_none_or(|store| stores.contains(&store))
        };
        let search = |rules: &mut dyn Iterator<Item = &SaveRule>| -> Vec<PathBuf> {
            rules
                .flat_map(|rule| resolve(rule, game, &copies, folders))
                .collect()
        };
        let mut paths = search(&mut known.rules.iter().filter(fits));
        if paths.is_empty() {
            // The store in the list is often just the one somebody happened to look at.
            paths = search(&mut known.rules.iter().filter(|rule| !fits(rule)));
        }
        let mut protected = folders.shared();
        protected.extend(copies.iter().map(|copy| copy.folder.to_path_buf()));
        found.places = places(paths, &protected);
        if !found.places.is_empty() {
            found.by = FoundBy::KnownLocation;
        }
        found.registry_keys = crate::save_registry::existing_keys(&known.registry_keys);
        if !found.registry_keys.is_empty() {
            let mut reg_entries = 0usize;
            let mut reg_bytes = 0u64;
            for key in &found.registry_keys {
                if let Ok(Some(tree)) = crate::save_registry::export_key(key) {
                    let (entries, bytes) =
                        crate::save_registry::count_entries(std::slice::from_ref(&tree));
                    reg_entries += entries;
                    reg_bytes += bytes;
                }
            }
            found.registry_entries = reg_entries;
            found.bytes += reg_bytes;
            if found.places.is_empty() {
                found.by = FoundBy::KnownLocation;
            }
        }
    }
    if found.places.is_empty()
        && !found.registry
        && let Some(folder) = named_folder(&game.title, folders)
    {
        found.places.push(SavePlace {
            folder,
            only: vec![],
        });
        found.by = FoundBy::FolderName;
    }
    let (file_count, file_bytes) = measure(&found.places);
    found.files = file_count;
    found.bytes += file_bytes;
    found
}

/// Names of stores in the list of known locations.
fn store_name(source: Source) -> &'static str {
    match source {
        Source::Xbox => "microsoft",
        Source::Ubisoft => "uplay",
        Source::Ea => "origin",
        other => other.key(),
    }
}

/// Everything on this PC that matches a rule.
fn resolve(rule: &SaveRule, game: &Game, copies: &[Copy], folders: &Folders) -> Vec<PathBuf> {
    let path = &rule.path;
    let mut patterns = Vec::new();
    if path.contains("<base>") || path.contains("<game>") || path.contains("<root>") {
        for copy in copies {
            let library = copy.folder.parent().unwrap_or(copy.folder);
            let roots = if copy.source == Source::Steam {
                folders.steam.clone()
            } else {
                vec![library.to_path_buf()]
            };
            for root in if path.contains("<root>") {
                roots
            } else {
                vec![PathBuf::new()]
            } {
                let name = copy.folder.file_name().unwrap_or_default();
                let text = path
                    .replace("<base>", &literal(copy.folder))
                    .replace("<root>", &literal(&root))
                    .replace("<game>", &literal(Path::new(name)))
                    .replace("<storeGameId>", &Pattern::escape(copy.id));
                patterns.push(text);
            }
        }
        // Steam keeps its own copy of saves even when the game is not installed.
        if copies.is_empty() && path.starts_with("<root>/userdata/") {
            for record in game.records.iter().filter(|r| r.source == Source::Steam) {
                patterns.extend(folders.steam.iter().map(|root| {
                    path.replace("<root>", &literal(root))
                        .replace("<storeGameId>", &Pattern::escape(&record.source_id))
                }));
            }
        }
    } else {
        patterns.push(path.clone());
    }
    patterns.sort();
    patterns.dedup();
    patterns
        .iter()
        .flat_map(|pattern| expand(pattern, folders))
        .collect()
}

fn literal(path: &Path) -> String {
    Pattern::escape(
        path.to_string_lossy()
            .replace('\\', "/")
            .trim_end_matches('/'),
    )
}

fn expand(pattern: &str, folders: &Folders) -> Vec<PathBuf> {
    let mut text = pattern.replace('\\', "/");
    for (name, folder) in [
        ("<home>", &folders.home),
        ("<winDocuments>", &folders.documents),
        ("<winAppData>", &folders.roaming),
        ("<winLocalAppData>", &folders.local),
        ("<winPublic>", &folders.public),
        ("<winProgramData>", &folders.program_data),
        ("<winDir>", &folders.windows),
    ] {
        if text.contains(name) {
            if folder.as_os_str().is_empty() {
                return vec![];
            }
            text = text.replace(name, &literal(folder));
        }
    }
    text = text
        .replace(
            "<winLocalAppDataLow>",
            &literal(&folders.home.join("AppData").join("LocalLow")),
        )
        .replace("<osUserName>", &Pattern::escape(&folders.user_name));
    // The manifest is written by many people: only full paths without tricks are used.
    let relative = !Path::new(&text).is_absolute() || text.split('/').any(|part| part == "..");
    let parts: Vec<&str> = text.split('/').collect();
    let account = parts.iter().position(|part| *part == "<storeUserId>");
    let deep = parts.contains(&"**");
    let text = text
        .replace("<storeUserId>", "*")
        .replace("<storeGameId>", "*");
    if relative || text.contains('<') {
        return vec![];
    }
    let options = MatchOptions {
        case_sensitive: false,
        require_literal_separator: true,
        require_literal_leading_dot: false,
    };
    let Ok(matches) = glob::glob_with(&text, options) else {
        return vec![];
    };
    matches
        .take(MAX_MATCHES)
        .flatten()
        .filter(|path| {
            // An unknown account matches any name, but only names that look like one count.
            // Otherwise "<base>/<account>" would mean every folder of the game.
            account.is_none_or(|index| {
                let name = path
                    .to_string_lossy()
                    .replace('\\', "/")
                    .split('/')
                    .nth(index)
                    .map(str::to_owned);
                deep || name.is_some_and(|name| looks_like_account(&name))
            })
        })
        // Patterns use "/"; people and Windows expect "\".
        .map(|path| path.components().collect())
        .collect()
}

/// Store accounts are numbers or long codes, such as 76561198000000000 or a UUID.
fn looks_like_account(name: &str) -> bool {
    let name = name.split('.').next().unwrap_or(name);
    name.chars().any(|c| c.is_ascii_digit())
        && name
            .chars()
            .all(|c| c.is_ascii_hexdigit() || c == '-' || c == '_')
}

/// Turns matches into folders, without shared folders and without anything twice.
fn places(paths: Vec<PathBuf>, protected: &[PathBuf]) -> Vec<SavePlace> {
    let key = |path: &Path| path.to_string_lossy().replace('\\', "/").to_lowercase();
    let protected: Vec<PathBuf> = protected.iter().map(|p| key(p).into()).collect();
    let mut whole: Vec<PathBuf> = paths
        .iter()
        .filter(|path| path.is_dir())
        .filter(|path| {
            let path = PathBuf::from(key(path));
            // Neither a shared folder nor anything above one.
            !protected.iter().any(|shared| shared.starts_with(&path))
        })
        .cloned()
        .collect();
    whole.sort_by_key(|path| key(path));
    let mut kept: Vec<PathBuf> = Vec::new();
    for path in whole {
        let inside = PathBuf::from(key(&path));
        if !kept.iter().any(|k| inside.starts_with(key(k))) {
            kept.push(path);
        }
    }
    let mut places: Vec<SavePlace> = kept
        .iter()
        .map(|folder| SavePlace {
            folder: folder.clone(),
            only: vec![],
        })
        .collect();
    let whole = places.len();
    for file in paths.iter().filter(|path| path.is_file()) {
        let (Some(folder), Some(name)) = (file.parent(), file.file_name()) else {
            continue;
        };
        let inside = PathBuf::from(key(folder));
        if kept.iter().any(|k| inside.starts_with(key(k))) {
            continue;
        }
        let name = name.to_string_lossy().into_owned();
        let same = |place: &&mut SavePlace| key(&place.folder) == key(folder);
        match places[whole..].iter_mut().find(same) {
            Some(place) if place.only.contains(&name) => {}
            Some(place) => place.only.push(name),
            None => places.push(SavePlace {
                folder: folder.to_path_buf(),
                only: vec![name],
            }),
        }
    }
    places
}

/// A folder named exactly like the game, in the usual places.
fn named_folder(title: &str, folders: &Folders) -> Option<PathBuf> {
    let title = title.trim();
    let plain: String = title
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ')
        .collect();
    let plain = plain.trim();
    // A title such as "..\Other" must not lead out of these folders.
    let usable = |name: &&str| {
        !name.is_empty() && !name.contains(['/', '\\', ':']) && !name.chars().all(|c| c == '.')
    };
    let names: Vec<&str> = [title, plain].into_iter().filter(usable).collect();
    [
        folders.home.join("Saved Games"),
        folders.documents.join("My Games"),
        folders.documents.clone(),
        folders.local.clone(),
        folders.roaming.clone(),
        folders.home.join("AppData").join("LocalLow"),
    ]
    .iter()
    .flat_map(|root| names.iter().map(|name| root.join(name)))
    .find(|candidate| candidate.is_dir())
}

pub(crate) fn measure(places: &[SavePlace]) -> (usize, u64) {
    let mut total = (0, 0);
    for place in places {
        // What cannot be read now is reported when it is backed up.
        let _ = visit(place, &mut |_, size| {
            total.0 += 1;
            total.1 += size;
            Ok(total.0 < MAX_FILES)
        });
    }
    total
}

/// Calls `each` with the path inside the place and the size of every file, until it returns
/// false. Links are left alone: they may lead anywhere, even back into the same folder.
pub fn visit(
    place: &SavePlace,
    each: &mut dyn FnMut(&Path, u64) -> anyhow::Result<bool>,
) -> anyhow::Result<()> {
    if !place.only.is_empty() {
        for name in &place.only {
            let size = std::fs::metadata(place.folder.join(name))?.len();
            if !each(Path::new(name), size)? {
                break;
            }
        }
        return Ok(());
    }
    let mut pending = vec![PathBuf::new()];
    while let Some(folder) = pending.pop() {
        for entry in std::fs::read_dir(place.folder.join(&folder))? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let inside = folder.join(entry.file_name());
            if kind.is_dir() {
                pending.push(inside);
            } else if kind.is_file() && !each(&inside, entry.metadata()?.len())? {
                return Ok(());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[cfg(windows)]
mod tests {
    use super::*;
    use anyhow::Result;

    struct Pc {
        root: tempfile::TempDir,
        folders: Folders,
    }

    impl Pc {
        fn new() -> Result<Self> {
            let root = tempfile::tempdir()?;
            // Brackets are wildcards in patterns, so a real folder with them must still work.
            let home = root.path().join("Us[e]r");
            let folders = Folders {
                documents: home.join("OneDrive").join("Belgeler"),
                roaming: home.join("AppData").join("Roaming"),
                local: home.join("AppData").join("Local"),
                public: root.path().join("Public"),
                program_data: root.path().join("ProgramData"),
                windows: root.path().join("Windows"),
                user_name: "Us[e]r".into(),
                steam: vec![root.path().join("Steam")],
                home,
            };
            Ok(Self { root, folders })
        }
        fn file(&self, path: &str) -> Result<()> {
            let path = self.root.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap_or(self.root.path()))?;
            Ok(std::fs::write(path, b"12345")?)
        }
        fn find(&self, game: &Game, rules: &[(&str, Option<&str>)]) -> FoundSaves {
            let known = GameSaves {
                rules: rules
                    .iter()
                    .map(|(path, store)| SaveRule {
                        path: (*path).into(),
                        store: store.map(str::to_owned),
                    })
                    .collect(),
                ..GameSaves::default()
            };
            find_in(game, Some(&known), &self.folders)
        }
        /// Folders relative to the test PC, with the files named one by one.
        fn list(&self, found: &FoundSaves) -> Vec<String> {
            found
                .places
                .iter()
                .map(|place| {
                    let folder = place.folder.strip_prefix(self.root.path());
                    let folder = folder.unwrap_or(&place.folder).to_string_lossy();
                    format!("{}{}", folder.replace('\\', "/"), place.only.concat())
                })
                .collect()
        }
    }

    fn game(title: &str, install: &Path) -> Result<Game> {
        Ok(serde_json::from_value(serde_json::json!({
            "id": "g", "title": title, "sort_title": title, "favorite": false, "tags": [],
            "profiles": [], "description": "", "artwork": null, "thumbnail": null,
            "observed_seconds": 0, "last_played": null, "title_locked": false,
            "records": [{
                "id": "c", "source": "steam", "source_id": "620", "title": title,
                "installed": true, "owned": true, "subscription": false,
                "installations": [install],
            }],
        }))?)
    }

    #[test]
    fn known_locations_are_found() -> Result<()> {
        let pc = Pc::new()?;
        pc.file("Us[e]r/OneDrive/Belgeler/My Games/Portal/a.sav")?;
        pc.file("Us[e]r/OneDrive/Belgeler/My Games/Portal/deep/b.sav")?;
        pc.file("Steam/userdata/123/620/remote/c.sav")?;
        pc.file("Steam/userdata/123/999/remote/other.sav")?;
        pc.file("Steam/steamapps/common/Portal/slots/1.sav")?;
        pc.file("Steam/steamapps/common/Portal/slots/2.SAV")?;
        pc.file("Steam/steamapps/common/Portal/slots/readme.txt")?;
        let install = pc.root.path().join("Steam/steamapps/common/Portal");
        let found = pc.find(
            &game("Portal", &install)?,
            &[
                ("<winDocuments>/My Games/portal", None),
                ("<winDocuments>/My Games/Portal/deep", None),
                (
                    "<root>/userdata/<storeUserId>/<storeGameId>/remote",
                    Some("steam"),
                ),
                ("<base>/slots/*.sav", None),
                ("<winAppData>/Elsewhere", Some("gog")),
            ],
        );
        assert_eq!(found.by, FoundBy::KnownLocation);
        assert_eq!((found.files, found.bytes), (5, 25));
        assert_eq!(
            pc.list(&found),
            [
                "Steam/userdata/123/620/remote",
                "Us[e]r/OneDrive/Belgeler/My Games/portal",
                "Steam/steamapps/common/Portal/slots1.sav2.SAV",
            ]
        );
        Ok(())
    }

    #[test]
    fn shared_folders_and_whole_games_are_never_saves() -> Result<()> {
        let pc = Pc::new()?;
        pc.file("Us[e]r/OneDrive/Belgeler/letter.txt")?;
        pc.file("Steam/steamapps/common/Portal/data/level.pak")?;
        pc.file("Steam/steamapps/common/Portal/76561198000000000/a.sav")?;
        let install = pc.root.path().join("Steam/steamapps/common/Portal");
        let game = game("Portal", &install)?;
        for rule in [
            "<base>",
            "<winDocuments>",
            "<home>",
            "<home>/OneDrive",
            "<root>",
            "<base>/../..",
            "Windows",
            "No save function available",
            "<unknown>/saves",
        ] {
            let found = pc.find(&game, &[(rule, None)]);
            assert_eq!(pc.list(&found), Vec::<String>::new(), "{rule}");
        }
        // Only the folder that can be an account, not every folder of the game.
        assert_eq!(
            pc.list(&pc.find(&game, &[("<base>/<storeUserId>", None)])),
            ["Steam/steamapps/common/Portal/76561198000000000"]
        );
        Ok(())
    }

    #[test]
    fn another_store_and_the_folder_name_are_only_a_fallback() -> Result<()> {
        let pc = Pc::new()?;
        pc.file("Us[e]r/AppData/Roaming/PortalGog/a.sav")?;
        pc.file("Us[e]r/Saved Games/Portal/b.sav")?;
        let game = game("Portal™", Path::new("D:/nowhere/Portal"))?;
        let found = pc.find(&game, &[("<winAppData>/PortalGog", Some("gog"))]);
        assert_eq!(pc.list(&found), ["Us[e]r/AppData/Roaming/PortalGog"]);

        let found = find_in(&game, None, &pc.folders);
        assert_eq!(found.by, FoundBy::FolderName);
        assert_eq!(pc.list(&found), ["Us[e]r/Saved Games/Portal"]);

        let known = GameSaves {
            registry: true,
            ..GameSaves::default()
        };
        let found = find_in(&game, Some(&known), &pc.folders);
        assert!(found.registry && found.places.is_empty(), "no guess then");
        Ok(())
    }
}
