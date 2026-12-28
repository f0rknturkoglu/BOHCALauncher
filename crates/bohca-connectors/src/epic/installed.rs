//! The games that Epic's launcher of October 2026 has installed. It keeps them in one file, to
//! which it only ever adds lines; the older launcher wrote one file for each game.
use crate::check_cancel;
use anyhow::{Context, Result, ensure};
use bohca_core::t;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;
use std::{
    collections::HashMap,
    io::Read,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

const LIST: &str = "installations.jsonl";
/// The shape of the list that is known here.
const KNOWN: u64 = 1;
const LARGEST_LIST: u64 = 64 * 1024 * 1024;
const LARGEST_CACHE: u64 = 256 * 1024 * 1024;

#[derive(Default)]
pub(crate) struct Installed {
    pub games: Vec<Game>,
    /// Numbers of all installations in the list, also of those that were removed.
    pub known: Vec<String>,
    pub warnings: Vec<String>,
}

pub(crate) struct Game {
    pub app: String,
    pub namespace: String,
    pub item: String,
    /// Nothing if the launcher has not written a name down yet.
    pub title: Option<String>,
    pub folder: PathBuf,
    pub program: String,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Line {
    installation_id: Option<String>,
    complete: Option<bool>,
    deleted: Value,
    dir: Option<PathBuf>,
    namespace: Option<String>,
    item_id: Option<String>,
    artifact_id: Option<String>,
    main_artifact_id: Option<String>,
    parent_installation_id: Option<String>,
    version: Value,
    is_fab: Option<bool>,
    launch_executable: Option<String>,
}

impl Line {
    fn is_removed(&self) -> bool {
        !matches!(self.deleted, Value::Null | Value::Bool(false))
    }

    /// Neither an add-on nor something for Unreal Engine.
    fn is_main(&self) -> bool {
        let named = |text: &Option<String>| text.as_deref().is_some_and(|text| !text.is_empty());
        let part_of = named(&self.main_artifact_id) && self.main_artifact_id != self.artifact_id;
        !named(&self.parent_installation_id) && !part_of && self.is_fab != Some(true)
    }

    /// While a game is updated its line is not complete, but the version of before is there.
    fn is_there(&self) -> bool {
        self.complete == Some(true) || self.version.as_str().is_some_and(|v| !v.is_empty())
    }
}

#[derive(Deserialize)]
struct Cache {
    items: HashMap<String, Cached>,
}

#[derive(Deserialize)]
struct Cached {
    item: Option<Item>,
}

#[derive(Deserialize)]
struct Item {
    title: Option<String>,
    categories: Option<Vec<Category>>,
}

#[derive(Deserialize)]
struct Category {
    path: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Earlier {
    display_name: String,
    catalog_item_id: String,
}

/// Reads the list in the data folder of the launcher. Without a list nothing is installed.
pub(crate) fn read(data: &Path, cancel: &AtomicBool) -> Result<Installed> {
    let mut found = Installed::default();
    let list = data.join(LIST);
    if !list.exists() {
        return Ok(found);
    }
    let text = text_of(&list, LARGEST_LIST)?;
    let mut newest: HashMap<String, (usize, Line)> = HashMap::new();
    let count = text.lines().count();
    for (index, line) in text.lines().enumerate() {
        if index % 256 == 0 {
            check_cancel(cancel)?;
        }
        if line.trim().is_empty() {
            continue;
        }
        if index == 0
            && let Ok(head) = serde_json::from_str::<Value>(line)
            && let Some(version) = head.get("version").and_then(Value::as_u64)
            && head.get("installationId").is_none()
        {
            if version != KNOWN {
                found
                    .warnings
                    .push(t!("connectors.epic_list_is_newer", version = version));
            }
            continue;
        }
        match serde_json::from_str::<Line>(line) {
            Ok(mut line) => {
                if let Some(id) = line.installation_id.take() {
                    newest.insert(id, (index, line));
                }
            }
            // The launcher may be writing the last line right now.
            Err(_) if index + 1 == count && !text.ends_with('\n') => {}
            Err(_) => found
                .warnings
                .push(t!("connectors.epic_list_line_unreadable", line = index + 1)),
        }
    }
    let mut lines: Vec<_> = newest.into_iter().collect();
    // The newest first, for a game that is there twice.
    lines.sort_by_key(|(_, (index, _))| std::cmp::Reverse(*index));
    let names = Names::read(data);
    for (id, (_, line)) in lines {
        found.known.push(id);
        if line.is_removed() || !line.is_main() || !line.is_there() {
            continue;
        }
        let (Some(app), Some(folder)) = (line.artifact_id, line.dir) else {
            continue;
        };
        let item = line.item_id.unwrap_or_default();
        if names.is_no_game(&item) || app.is_empty() {
            continue;
        }
        let game = Game {
            title: names.title(&item),
            app,
            namespace: line.namespace.unwrap_or_default(),
            item,
            folder,
            program: line.launch_executable.unwrap_or_default(),
        };
        match found.games.iter_mut().find(|known| known.app == game.app) {
            Some(known) if !known.folder.is_dir() && game.folder.is_dir() => *known = game,
            Some(_) => {}
            None => found.games.push(game),
        }
    }
    found.games.sort_by(|a, b| a.app.cmp(&b.app));
    Ok(found)
}

/// What the launcher has written down about the things in its store.
struct Names {
    items: HashMap<String, Item>,
    earlier: HashMap<String, String>,
}

impl Names {
    /// Names are not worth failing for: a scan without them still finds the games.
    fn read(data: &Path) -> Self {
        let mut names = Self {
            items: HashMap::new(),
            earlier: HashMap::new(),
        };
        // One folder for each of Epic's environments; people have only `prod`.
        for folder in entries(&data.join("cache")) {
            if let Ok(cache) = json_of::<Cache>(&folder.join("catalog-cache.json")) {
                let items = cache.items.into_iter();
                names
                    .items
                    .extend(items.filter_map(|(id, cached)| Some((id, cached.item?))));
            }
        }
        // Taken over from the older launcher.
        for file in entries(&data.join("import-scan").join("v1-items")) {
            if file.extension().is_some_and(|end| end == "item")
                && let Ok(item) = json_of::<Earlier>(&file)
            {
                names
                    .earlier
                    .insert(item.catalog_item_id, item.display_name);
            }
        }
        names
    }

    fn title(&self, item: &str) -> Option<String> {
        (self.items.get(item).and_then(|item| item.title.as_ref()))
            .or_else(|| self.earlier.get(item))
            .map(|title| title.trim().to_owned())
            .filter(|title| !title.is_empty())
    }

    /// An engine or another tool. What is not known is taken for a game.
    fn is_no_game(&self, item: &str) -> bool {
        let Some(categories) = (self.items.get(item)).and_then(|item| item.categories.as_ref())
        else {
            return false;
        };
        let paths: Vec<_> = (categories.iter())
            .filter_map(|category| category.path.as_deref())
            .collect();
        !paths.is_empty()
            && !(paths.iter()).any(|path| *path == "games" || path.starts_with("games/"))
    }
}

fn entries(folder: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(folder)
        .map(|all| all.flatten().map(|entry| entry.path()).collect())
        .unwrap_or_default()
}

fn json_of<T: DeserializeOwned>(path: &Path) -> Result<T> {
    Ok(serde_json::from_str(&text_of(path, LARGEST_CACHE)?)?)
}

fn text_of(path: &Path, largest: u64) -> Result<String> {
    let reading = || t!("connectors.read_manifest", path = path.display());
    let mut text = String::new();
    std::fs::File::open(path)
        .with_context(reading)?
        .take(largest + 1)
        .read_to_string(&mut text)
        .with_context(reading)?;
    ensure!(text.len() as u64 <= largest, reading());
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Connector, Epic};
    use bohca_core::LaunchTarget;
    use serde_json::json;

    struct Place {
        root: tempfile::TempDir,
        lines: Vec<String>,
    }

    impl Place {
        fn new() -> Result<Self> {
            let root = tempfile::tempdir()?;
            std::fs::create_dir_all(root.path().join("data"))?;
            let head = json!({"version":1,"writtenAt":"2026-12-03T16:56:12Z","entries":12});
            Ok(Self {
                root,
                lines: vec![head.to_string()],
            })
        }

        fn data(&self) -> PathBuf {
            self.root.path().join("data")
        }

        fn folder(&self, name: &str) -> Result<PathBuf> {
            let folder = self.root.path().join(name);
            std::fs::create_dir_all(&folder)?;
            Ok(folder)
        }

        /// Writes a line as the launcher does; `more` replaces fields.
        fn line(&mut self, id: &str, app: &str, folder: &Path, more: Value) {
            let mut line = json!({"installationId":id,"complete":true,"dir":folder,"platform":"Windows",
                "namespace":"space","itemId":format!("item-{app}"),"artifactId":app,"version":"1.0","tags":[""],
                "sidecar":{"revision":0},"launchCommand":"","launchExecutable":"bin/Game.exe",
                "writtenAt":"2026-12-03T16:55:46Z"});
            if let (Some(line), Value::Object(more)) = (line.as_object_mut(), more) {
                line.extend(more);
            }
            self.lines.push(line.to_string());
        }

        fn scan(&self) -> Result<bohca_core::Snapshot> {
            std::fs::write(self.data().join(LIST), self.lines.join("\n") + "\n")?;
            Epic {
                manifests: self.root.path().join("manifests"),
                launcher: Some(self.data()),
            }
            .discover(&AtomicBool::new(false))
        }
    }

    fn apps(snapshot: &bohca_core::Snapshot) -> Vec<&str> {
        (snapshot.games.iter())
            .map(|game| game.source_id.as_str())
            .collect()
    }

    #[test]
    fn the_newest_line_of_an_installation_counts() -> Result<()> {
        let mut place = Place::new()?;
        let (here, moved) = (place.folder("Old")?, place.folder("Ağrı Dağı")?);
        place.line("A", "Moved", &here, json!({}));
        place.line("B", "Removed", &here, json!({}));
        place.line(
            "C",
            "Arriving",
            &here,
            json!({"complete":false,"version":null,"pendingVersion":"1"}),
        );
        place.line(
            "D",
            "Updating",
            &here,
            json!({"complete":false,"pendingVersion":"2"}),
        );
        place.line("E", "Addon", &here, json!({"parentInstallationId":"A"}));
        place.line("F", "Asset", &here, json!({"isFab":true}));
        place.line("G", "Part", &here, json!({"mainArtifactId":"Moved"}));
        place.line("A", "Moved", &moved, json!({}));
        let gone = json!({"installationId":"B","writtenAt":"2026-12-04T00:00:00Z","deleted":true});
        place.lines.push(gone.to_string());
        let snapshot = place.scan()?;
        assert_eq!(apps(&snapshot), ["Moved", "Updating"]);
        assert!(snapshot.complete, "{:?}", snapshot.warnings);
        let game = &snapshot.games[0];
        assert_eq!(game.install_path.as_ref(), Some(&moved));
        assert_eq!(game.executable, Some(moved.join("bin/Game.exe")));
        assert_eq!(game.identities["catalog_id"], "item-Moved");
        assert!(!game.owned);
        assert!(
            matches!(&game.launch, Some(LaunchTarget::Epic { app_name }) if app_name == "Moved")
        );
        Ok(())
    }

    #[test]
    fn names_come_from_what_the_launcher_knows() -> Result<()> {
        let mut place = Place::new()?;
        let folder = place.folder("BuildName")?;
        for (id, app) in [
            ("A", "Named"),
            ("B", "Earlier"),
            ("C", "Unknown"),
            ("D", "Engine"),
        ] {
            place.line(id, app, &folder, json!({}));
        }
        let (cache, old) = (
            place.data().join("cache/prod"),
            place.data().join("import-scan/v1-items"),
        );
        std::fs::create_dir_all(&cache)?;
        std::fs::create_dir_all(&old)?;
        let item = |title: &str, path: &str| json!({"item":{"title":title,"categories":[{"path":path}]},"cachedAt":1});
        std::fs::write(
            cache.join("catalog-cache.json"),
            json!({"schemaVersion":1,"locale":"en-US","items":{
                "item-Named":item("Örnek Oyun","games"),"item-Engine":item("Engine","engines/ue5"),"other":{"item":null}}})
            .to_string(),
        )?;
        std::fs::write(
            old.join("x.item"),
            json!({"DisplayName":"From Before","CatalogItemId":"item-Earlier","AppName":"Earlier"})
                .to_string(),
        )?;
        let snapshot = place.scan()?;
        let titles: Vec<_> = (snapshot.games.iter())
            .map(|game| (game.source_id.as_str(), game.title.as_str()))
            .collect();
        assert_eq!(
            titles,
            [
                ("Earlier", "From Before"),
                ("Named", "Örnek Oyun"),
                ("Unknown", "BuildName")
            ]
        );
        Ok(())
    }

    #[test]
    fn a_damaged_list_removes_nothing() -> Result<()> {
        let mut place = Place::new()?;
        let folder = place.folder("Game")?;
        place.line("A", "Here", &folder, json!({}));
        place.line("B", "Away", &place.root.path().join("no drive"), json!({}));
        let snapshot = place.scan()?;
        assert_eq!(apps(&snapshot), ["Away", "Here"]);
        assert!(!snapshot.complete && snapshot.games[0].install_path.is_none());

        place.lines.truncate(2);
        place.lines.push("{\"installationId\":".into());
        place.line("C", "../../bad", &folder, json!({}));
        let snapshot = place.scan()?;
        assert_eq!(apps(&snapshot), ["Here"]);
        assert!(!snapshot.complete);
        assert_eq!(snapshot.warnings.len(), 2);

        // A line that is only half written yet is no damage.
        let half = format!("{}\n{}\n{{\"instal", place.lines[0], place.lines[1]);
        std::fs::write(place.data().join(LIST), half)?;
        let found = read(&place.data(), &AtomicBool::new(false))?;
        assert!(found.games.len() == 1 && found.warnings.is_empty());

        place.lines.truncate(2);
        place.lines[0] = json!({"version":2,"entries":1}).to_string();
        let snapshot = place.scan()?;
        assert!(!snapshot.complete && snapshot.games.len() == 1);
        Ok(())
    }

    #[test]
    fn both_launchers_can_be_there() -> Result<()> {
        let mut place = Place::new()?;
        let (new, old) = (place.folder("New")?, place.folder("Old")?);
        let manifests = place.folder("manifests")?;
        for (app, id) in [("Both", "X1"), ("TakenOver", "AB"), ("OnlyOld", "X2")] {
            let manifest = json!({"AppName":app,"DisplayName":app,"InstallLocation":old,"InstallationGuid":id});
            std::fs::write(manifests.join(format!("{app}.item")), manifest.to_string())?;
        }
        place.line("C", "Both", &new, json!({}));
        let gone = json!({"installationId":"ab","writtenAt":"x","deleted":true});
        place.lines.push(gone.to_string());
        let snapshot = place.scan()?;
        assert_eq!(apps(&snapshot), ["Both", "OnlyOld"]);
        assert_eq!(snapshot.games[0].install_path.as_ref(), Some(&new));
        assert!(snapshot.complete);
        Ok(())
    }

    #[test]
    fn the_new_launcher_without_games_is_no_mistake() -> Result<()> {
        let place = Place::new()?;
        let mut epic = Epic {
            manifests: place.root.path().join("manifests"),
            launcher: Some(place.data()),
        };
        let snapshot = epic.discover(&AtomicBool::new(false))?;
        assert!(snapshot.games.is_empty() && snapshot.complete);
        epic.launcher = Some(place.root.path().join("not there"));
        assert!(epic.discover(&AtomicBool::new(false)).is_err());
        Ok(())
    }
}
