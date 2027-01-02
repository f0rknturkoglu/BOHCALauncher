//! Local discovery never executes imported targets or establishes account ownership.
pub mod account_import;
pub mod accounts;
pub mod achievements;
mod amazon;
pub mod battlenet;
pub mod ea;
pub mod emulated;
pub mod emulator_files;
pub mod epic;
pub mod friends;
pub mod galaxy_library;
pub mod game_files;
pub mod gog_downloads;
pub mod itch;
pub mod itch_downloads;
mod litedb;
#[cfg(windows)]
pub mod mod_files;
pub mod native_accounts;
pub mod others;
pub mod pc_folder;
pub mod playnite;
mod rockstar;
pub mod steam_family;
pub mod ubisoft;
pub mod vdf;
mod zipped;

pub use amazon::Amazon;
use anyhow::{Context, Result, bail, ensure};
pub use battlenet::BattleNet;
use bohca_core::t;
use bohca_core::*;
pub use ea::Ea;
pub use itch::Itch;
pub use others::Others;
pub use rockstar::Rockstar;
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    io::Read,
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
pub use ubisoft::Ubisoft;
pub use zipped::pack as zip_of;

pub trait Connector: Send + Sync {
    fn source(&self) -> Source;
    fn capabilities(&self) -> Capabilities;
    fn discover(&self, cancel: &AtomicBool) -> Result<Snapshot>;
}
pub fn capabilities(source: Source) -> Capabilities {
    Capabilities {
        local: matches!(
            source,
            Source::Manual
                | Source::Steam
                | Source::Epic
                | Source::Gog
                | Source::Amazon
                | Source::Xbox
                | Source::Ubisoft
                | Source::BattleNet
                | Source::Itch
                | Source::Ea
                | Source::Rockstar
                | Source::Others
                | Source::Emulated
        ),
        owned: matches!(
            source,
            Source::Steam
                | Source::Epic
                | Source::Gog
                | Source::Amazon
                | Source::Xbox
                | Source::Itch
        ),
        subscription: source == Source::Xbox,
        launch: true,
        metadata: source == Source::Steam,
    }
}
pub fn account_capabilities(source: Source) -> AccountCapabilities {
    AccountCapabilities {
        live_owned: matches!(
            source,
            Source::Steam
                | Source::Epic
                | Source::Gog
                | Source::Amazon
                | Source::Xbox
                | Source::Itch
        ),
        cached: source == Source::Amazon,
        manual_import: matches!(source, Source::Epic | Source::Gog),
        login: matches!(
            source,
            Source::Steam
                | Source::Epic
                | Source::Gog
                | Source::Amazon
                | Source::Xbox
                | Source::Itch
        ),
        limitation: match source {
            Source::Epic => {
                t!("connectors.bohca_sign_in_window_session_protected")
            }
            Source::Gog => {
                t!("connectors.bohca_owned_gog_webview2_session")
            }
            Source::Amazon => {
                t!("connectors.native_amazon_sign_in_and_paginated")
            }
            Source::Steam => {
                t!("connectors.native_steam_openid_sign_in_verifies")
            }
            Source::Xbox => {
                t!("connectors.native_microsoft_store_license")
            }
            Source::Itch => {
                t!("connectors.official_itch_io_http_api_sync")
            }
            Source::Ea | Source::Ubisoft | Source::BattleNet => {
                t!("connectors.installed_and_from_galaxy")
            }
            Source::Others => t!("connectors.others_found_on_this_pc"),
            Source::Rockstar => {
                t!("connectors.local_installation_discovery_via_3")
            }
            _ => t!("connectors.account_ownership_subscription_service"),
        },
    }
}
fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    ensure!(
        !cancel.load(Ordering::Relaxed),
        t!("connectors.scan_cancelled_previous_library")
    );
    Ok(())
}
fn read_bounded(path: &Path) -> Result<String> {
    ensure!(
        std::fs::metadata(path)?.len() <= 4 * 1024 * 1024,
        t!("connectors.manifest_exceeds_4_mib", path = path.display())
    );
    let mut text = String::new();
    std::fs::File::open(path)?
        .take(4 * 1024 * 1024 + 1)
        .read_to_string(&mut text)
        .with_context(|| t!("connectors.read_manifest", path = path.display()))?;
    ensure!(
        text.len() <= 4 * 1024 * 1024,
        t!("connectors.manifest_grew_beyond_the_4_mib")
    );
    Ok(text)
}
fn child_path(root: &Path, relative: &str) -> Result<PathBuf> {
    let path = Path::new(relative);
    ensure!(
        !path.is_absolute() && path.components().all(|c| matches!(c, Component::Normal(_))),
        t!("connectors.manifest_contains_an_unsafe_relative")
    );
    Ok(root.join(path))
}

/// The launcher is not on this PC, or its data lies elsewhere. No problem unless the library
/// has games of it that are installed.
#[derive(Debug)]
pub struct StoreAbsent(pub String);
impl std::fmt::Display for StoreAbsent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for StoreAbsent {}

pub struct Steam {
    pub roots: Vec<PathBuf>,
}
impl Connector for Steam {
    fn source(&self) -> Source {
        Source::Steam
    }
    fn capabilities(&self) -> Capabilities {
        capabilities(self.source())
    }
    fn discover(&self, cancel: &AtomicBool) -> Result<Snapshot> {
        let mut roots = self.roots.clone();
        if roots.is_empty() {
            roots = bohca_platform_windows::steam_roots();
        }
        ensure!(
            !roots.is_empty(),
            StoreAbsent(t!("connectors.steam_installation_not_detected_choose").into())
        );
        let mut snapshot = Snapshot {
            source: Source::Steam,
            scope: SnapshotScope::Local,
            games: vec![],
            complete: true,
            warnings: vec![],
        };
        // Steam writes its own folder in more than one way.
        let mut libraries: Vec<PathBuf> = Vec::new();
        let mut known = HashSet::new();
        let mut add = |path: PathBuf| {
            let same = path.to_string_lossy().replace('/', "\\").to_lowercase();
            if known.insert(same.trim_end_matches('\\').to_owned()) {
                libraries.push(path);
            }
        };
        for root in roots {
            check_cancel(cancel)?;
            if !root.join("steamapps").is_dir() {
                snapshot.complete = false;
                snapshot.warnings.push(t!(
                    "connectors.steam_library_unavailable",
                    root = root.display()
                ));
                continue;
            }
            add(root.clone());
            let folders = root.join("steamapps/libraryfolders.vdf");
            if folders.exists() {
                match read_bounded(&folders).and_then(|s| vdf::parse(&s)) {
                    Ok(vdf) => {
                        if let Some(folders) = vdf.get("libraryfolders") {
                            for (key, value) in folders.entries() {
                                if key.parse::<u32>().is_ok() {
                                    let path = value
                                        .text()
                                        .or_else(|| value.get("path").and_then(vdf::Value::text));
                                    if let Some(path) = path {
                                        add(PathBuf::from(path));
                                    }
                                }
                            }
                        }
                    }
                    Err(e) => {
                        snapshot.complete = false;
                        snapshot.warnings.push(e.to_string());
                    }
                }
            }
        }
        let accounts: HashSet<String> = (self.roots.iter())
            .flat_map(|root| steam_family::own_accounts(root))
            .collect();
        let mut seen = HashMap::new();
        for library in libraries {
            check_cancel(cancel)?;
            let steamapps = library.join("steamapps");
            let entries = match std::fs::read_dir(&steamapps) {
                Ok(e) => e,
                Err(e) => {
                    snapshot.complete = false;
                    snapshot.warnings.push(t!(
                        "connectors.cannot_scan",
                        steamapps = steamapps.display(),
                        e = e
                    ));
                    continue;
                }
            };
            for entry in entries {
                check_cancel(cancel)?;
                let entry = entry?;
                let path = entry.path();
                if !entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("appmanifest_")
                    || path.extension().is_none_or(|e| e != "acf")
                {
                    continue;
                }
                match steam_manifest(&path, &steamapps, &accounts) {
                    Ok(game) if is_no_steam_game(&game) => {}
                    Ok(game) => {
                        // A library can keep the file of a game that has moved to another one.
                        match seen.get(&game.source_id).copied() {
                            None => {
                                seen.insert(game.source_id.clone(), snapshot.games.len());
                                snapshot.games.push(game);
                            }
                            Some(index) if snapshot.games[index].install_path.is_none() => {
                                snapshot.games[index] = game;
                            }
                            Some(_) => {}
                        }
                    }
                    Err(e) => {
                        snapshot.complete = false;
                        snapshot.warnings.push(format!("{}: {e}", path.display()));
                    }
                }
            }
        }
        Ok(snapshot)
    }
}
fn is_no_steam_game(game: &DiscoveredGame) -> bool {
    (game.source_id.parse()).is_ok_and(|id: u32| STEAM_NO_GAMES.contains(&id))
        || game.title.ends_with(" Dedicated Server")
}
fn steam_manifest(
    path: &Path,
    steamapps: &Path,
    accounts: &HashSet<String>,
) -> Result<DiscoveredGame> {
    let vdf = vdf::parse(&read_bounded(path)?)?;
    let state = vdf
        .get("AppState")
        .context(t!("connectors.missing_appstate"))?;
    let get = |key: &str| {
        state
            .get(key)
            .and_then(vdf::Value::text)
            .with_context(|| t!("connectors.missing_key", key = key))
    };
    let app_id: u32 = get("appid")?
        .parse()
        .context(t!("common.invalid_steam_app_id"))?;
    ensure!(app_id > 0, t!("common.invalid_steam_app_id"));
    let title = get("name")?.to_owned();
    let dir = child_path(&steamapps.join("common"), get("installdir")?)?;
    let flags: u64 = get("StateFlags")?.parse()?;
    ensure!(
        flags & 4 == 0 || dir.is_dir(),
        t!(
            "connectors.steam_reports_an_installed_game_but",
            dir = dir.display()
        )
    );
    let installed = flags & 4 != 0 && dir.is_dir();
    let owner = state.get("LastOwner").and_then(vdf::Value::text);
    let shared = steam_family::is_shared(owner, accounts).filter(|_| installed);
    let shared = shared.map(|shared| if shared { "yes" } else { "no" });
    Ok(DiscoveredGame {
        identities: (shared.into_iter())
            .map(|shared| (bohca_core::family::SHARED.into(), shared.into()))
            .collect(),
        source_id: app_id.to_string(),
        title,
        install_path: installed.then_some(dir),
        executable: None,
        launch: Some(LaunchTarget::Steam { app_id }),
        owned: false,
        subscription: false,
        imported_playtime_seconds: None,
    })
}

pub struct Epic {
    /// One file for each game, from the launcher before October 2026.
    pub manifests: PathBuf,
    /// The data folder of the launcher since then. Both can be on one PC.
    pub launcher: Option<PathBuf>,
}
impl Epic {
    pub fn installed() -> Self {
        Self {
            manifests: PathBuf::from(
                std::env::var_os("PROGRAMDATA").unwrap_or_else(|| "C:\\ProgramData".into()),
            )
            .join("Epic/EpicGamesLauncher/Data/Manifests"),
            launcher: std::env::var_os("LOCALAPPDATA")
                .map(|local| Path::new(&local).join("com.epicgames.eglv2")),
        }
    }

    fn add_installed(installed: Vec<epic::installed::Game>, snapshot: &mut Snapshot) {
        for game in installed {
            let read = || -> Result<DiscoveredGame> {
                let target = LaunchTarget::Epic {
                    app_name: game.app.clone(),
                };
                target.validate()?;
                let executable = if game.program.is_empty() {
                    None
                } else {
                    Some(child_path(&game.folder, &game.program)?)
                };
                let there = game.folder.is_dir();
                // The name of the folder is only for games that are not in the library yet.
                let title = game
                    .title
                    .clone()
                    .or_else(|| Some(game.folder.file_name()?.to_string_lossy().into_owned()))
                    .unwrap_or_else(|| game.app.clone());
                Ok(DiscoveredGame {
                    identities: [
                        ("namespace", game.namespace.clone()),
                        ("catalog_id", game.item.clone()),
                    ]
                    .into_iter()
                    .filter(|(_, v)| !v.is_empty())
                    .map(|(k, v)| (k.into(), v))
                    .collect(),
                    source_id: game.app.clone(),
                    title,
                    install_path: there.then(|| game.folder.clone()),
                    executable,
                    launch: Some(target),
                    owned: false,
                    subscription: false,
                    imported_playtime_seconds: None,
                })
            };
            match read() {
                Ok(game) => {
                    if game.install_path.is_none() {
                        snapshot.complete = false;
                        snapshot.warnings.push(t!(
                            "connectors.epic_installation_unavailable_or",
                            source_id = game.source_id
                        ));
                    }
                    snapshot.games.push(game);
                }
                Err(e) => {
                    snapshot.complete = false;
                    snapshot.warnings.push(format!("{}: {e}", game.app));
                }
            }
        }
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct EpicManifest {
    app_name: String,
    display_name: String,
    install_location: PathBuf,
    #[serde(default)]
    launch_executable: String,
    #[serde(default, rename = "bIsIncompleteInstall")]
    incomplete: bool,
    #[serde(default)]
    main_game_app_name: String,
    #[serde(default)]
    catalog_namespace: String,
    #[serde(default)]
    catalog_item_id: String,
    #[serde(default)]
    installation_guid: String,
    #[serde(default)]
    app_categories: Vec<String>,
}
impl EpicManifest {
    /// Unreal Engine and what belongs to it. Without categories it is taken for a game.
    fn is_no_game(&self) -> bool {
        !self.app_categories.is_empty()
            && !(self.app_categories.iter())
                .any(|path| path == "games" || path.starts_with("games/"))
    }
}
impl Connector for Epic {
    fn source(&self) -> Source {
        Source::Epic
    }
    fn capabilities(&self) -> Capabilities {
        capabilities(self.source())
    }
    fn discover(&self, cancel: &AtomicBool) -> Result<Snapshot> {
        let launcher = self.launcher.as_deref().filter(|data| data.is_dir());
        ensure!(
            launcher.is_some() || self.manifests.is_dir(),
            StoreAbsent(t!(
                "connectors.epic_manifests_not_found_at",
                manifests = self.manifests.display()
            ))
        );
        let mut snapshot = Snapshot {
            source: Source::Epic,
            scope: SnapshotScope::Local,
            games: vec![],
            complete: true,
            warnings: vec![],
        };
        let mut known = Vec::new();
        if let Some(data) = launcher {
            let mut installed = epic::installed::read(data, cancel)?;
            snapshot.complete = installed.warnings.is_empty();
            snapshot.warnings.append(&mut installed.warnings);
            known = installed.known;
            Self::add_installed(installed.games, &mut snapshot);
            if !self.manifests.is_dir() {
                return Ok(snapshot);
            }
        }
        for entry in std::fs::read_dir(&self.manifests)? {
            check_cancel(cancel)?;
            let path = entry?.path();
            if path.extension().is_none_or(|e| e != "item") {
                continue;
            }
            let read = || -> Result<Option<DiscoveredGame>> {
                let manifest: EpicManifest = serde_json::from_str(&read_bounded(&path)?)?;
                if !manifest.main_game_app_name.is_empty()
                    && manifest.main_game_app_name != manifest.app_name
                    || manifest.is_no_game()
                {
                    return Ok(None);
                }
                // The new launcher takes games over with their number and may have removed them.
                let taken_over = !manifest.installation_guid.is_empty()
                    && (known.iter())
                        .any(|id| id.eq_ignore_ascii_case(&manifest.installation_guid));
                if taken_over
                    || (snapshot.games.iter()).any(|game| game.source_id == manifest.app_name)
                {
                    return Ok(None);
                }
                let target = LaunchTarget::Epic {
                    app_name: manifest.app_name.clone(),
                };
                target.validate()?;
                let installed = !manifest.incomplete && manifest.install_location.is_dir();
                let executable = if manifest.launch_executable.is_empty() {
                    None
                } else {
                    Some(child_path(
                        &manifest.install_location,
                        &manifest.launch_executable,
                    )?)
                };
                let identities = [
                    ("namespace", manifest.catalog_namespace),
                    ("catalog_id", manifest.catalog_item_id),
                ]
                .into_iter()
                .filter(|(_, v)| !v.is_empty())
                .map(|(k, v)| (k.into(), v))
                .collect();
                Ok(Some(DiscoveredGame {
                    identities,
                    source_id: manifest.app_name,
                    title: manifest.display_name,
                    install_path: installed.then_some(manifest.install_location),
                    executable,
                    launch: Some(target),
                    owned: false,
                    subscription: false,
                    imported_playtime_seconds: None,
                }))
            };
            match read() {
                Ok(Some(game)) => {
                    if game.install_path.is_none() {
                        snapshot.complete = false;
                        snapshot.warnings.push(t!(
                            "connectors.epic_installation_unavailable_or",
                            source_id = game.source_id
                        ));
                    }
                    snapshot.games.push(game);
                }
                Ok(None) => {}
                Err(e) => {
                    snapshot.complete = false;
                    snapshot.warnings.push(format!("{}: {e}", path.display()));
                }
            }
        }
        Ok(snapshot)
    }
}

pub struct Gog;
impl Connector for Gog {
    fn source(&self) -> Source {
        Source::Gog
    }
    fn capabilities(&self) -> Capabilities {
        capabilities(self.source())
    }
    fn discover(&self, cancel: &AtomicBool) -> Result<Snapshot> {
        let installed = bohca_platform_windows::gog_installs()?;
        let mut snapshot = Snapshot {
            source: Source::Gog,
            scope: SnapshotScope::Local,
            games: vec![],
            complete: true,
            warnings: vec![],
        };
        for game in installed {
            check_cancel(cancel)?;
            let launch = game
                .executable
                .as_ref()
                .map(|path| LaunchTarget::Executable {
                    path: path.clone(),
                    args: game.arguments.clone(),
                    working_dir: (game.working_dir.clone()).or_else(|| Some(game.path.clone())),
                    env: vec![],
                });
            if let Some(target) = &launch
                && let Err(e) = target.validate()
            {
                snapshot.complete = false;
                snapshot.warnings.push(format!("GOG {}: {e}", game.id));
                continue;
            }
            let available = game.path.is_dir();
            if !available {
                snapshot.complete = false;
                snapshot.warnings.push(t!(
                    "connectors.gog_installation_directory_unavailable",
                    path = game.path.display()
                ));
            }
            snapshot.games.push(DiscoveredGame {
                identities: Default::default(),
                source_id: game.id,
                title: game.title,
                install_path: available.then_some(game.path),
                executable: game.executable,
                launch,
                owned: false,
                subscription: false,
                imported_playtime_seconds: None,
            });
        }
        Ok(snapshot)
    }
}

/// `placed` are the games that BOHCA put on this computer by itself.
pub fn scan(
    source: Source,
    settings: &Settings,
    placed: &[downloads::Placed],
    cancel: &AtomicBool,
) -> Result<Snapshot> {
    match source {
        Source::Steam => Steam {
            roots: settings.steam_roots.clone(),
        }
        .discover(cancel),
        Source::Epic => Epic::installed().discover(cancel),
        Source::Gog => Gog.discover(cancel),
        Source::Xbox => bail!(t!("connectors.use_the_windows_application_picker")),
        Source::Amazon => Amazon {
            database: bohca_platform_windows::amazon_database_path()?,
        }
        .discover(cancel),
        Source::Ubisoft => Ubisoft::system().discover(cancel),
        Source::BattleNet => BattleNet::system().discover(cancel),
        Source::Itch => {
            let mut snapshot = Itch::system().discover(cancel)?;
            itch::add_placed(&mut snapshot, placed);
            Ok(snapshot)
        }
        Source::Ea => Ea::system().discover(cancel),
        Source::Rockstar => Rockstar::system().discover(cancel),
        Source::Others => Others::system().discover(cancel),
        Source::Emulated => emulated::Emulated::of(settings).discover(cancel),
        Source::Manual => bail!(t!("connectors.use_add_game_to_choose_a")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn steam_multiple_libraries_and_partial_preservation() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let second = root.join("second");
        for lib in [root, &second] {
            std::fs::create_dir_all(lib.join("steamapps/common/Test"))?;
        }
        std::fs::write(
            root.join("steamapps/libraryfolders.vdf"),
            format!(
                "\"libraryfolders\" {{ \"1\" {{ \"path\" \"{}\" }} }}",
                second.display().to_string().replace('\\', "\\\\")
            ),
        )?;
        for (lib, id) in [(root, 10), (&second, 20)] {
            std::fs::write(
                lib.join(format!("steamapps/appmanifest_{id}.acf")),
                format!(
                    "\"AppState\" {{ \"appid\" \"{id}\" \"name\" \"Test {id}\" \"installdir\" \"Test\" \"StateFlags\" \"4\" }}"
                ),
            )?;
        }
        let connector = Steam {
            roots: vec![root.into()],
        };
        let cancel = AtomicBool::new(false);
        let snapshot = connector.discover(&cancel)?;
        assert_eq!(snapshot.games.len(), 2);
        assert!(snapshot.complete);
        assert!(
            snapshot
                .games
                .iter()
                .all(|g| !g.owned && g.install_path.is_some())
        );
        std::fs::write(
            root.join("steamapps/appmanifest_broken.acf"),
            "\"AppState\" {",
        )?;
        assert!(!connector.discover(&cancel)?.complete);
        cancel.store(true, Ordering::Relaxed);
        assert!(connector.discover(&cancel).is_err());
        Ok(())
    }
    #[test]
    fn epic_partial_and_dlc() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let manifest = serde_json::json!({"AppName":"Test","DisplayName":"Example","InstallLocation":temp.path(),"LaunchExecutable":"Game.exe","bIsIncompleteInstall":false});
        std::fs::write(
            temp.path().join("test.item"),
            serde_json::to_vec(&manifest)?,
        )?;
        let snapshot = Epic {
            manifests: temp.path().into(),
            launcher: None,
        }
        .discover(&AtomicBool::new(false))?;
        assert_eq!(snapshot.games.len(), 1);
        assert!(!snapshot.games[0].owned);
        assert!(snapshot.complete);
        assert!(child_path(temp.path(), "../escape.exe").is_err());
        Ok(())
    }
}
