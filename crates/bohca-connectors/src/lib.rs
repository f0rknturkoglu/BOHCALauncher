//! Local discovery never executes imported targets or establishes account ownership.
pub mod account_import;
pub mod accounts;
mod amazon;
pub mod battlenet;
pub mod ea;
pub mod epic;
pub mod itch;
#[cfg(windows)]
pub mod native_accounts;
pub mod playnite;
pub mod rockstar;
pub mod ubisoft;
pub mod vdf;
pub use amazon::Amazon;
use anyhow::{Context, Result, bail, ensure};
pub use battlenet::BattleNet;
use bohca_core::*;
pub use ea::Ea;
pub use itch::Itch;
pub use rockstar::Rockstar;
use serde::Deserialize;
use std::{
    collections::HashSet,
    io::Read,
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
pub use ubisoft::Ubisoft;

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
        launch: source != Source::Amazon,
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
                "BOHCA sign-in window; session protected by Windows Credential Manager. Native account ID and paginated game inventory; unofficial service compatibility may change."
            }
            Source::Gog => {
                "BOHCA-owned GOG WebView2 session; official login, verified account ID and paginated owned-product query."
            }
            Source::Amazon => {
                "Native Amazon sign-in and paginated live game library. Cached import remains a separate historical observation."
            }
            Source::Steam => {
                "Native Steam OpenID sign-in verifies SteamID; library sync uses the user's Steam Web API key separately."
            }
            Source::Xbox => {
                "Native Microsoft Store license collection. Direct perpetual Full licenses and verified PC Game Pass / Ultimate catalog access are separate; access expires locally after 24 hours without refresh."
            }
            Source::Itch => {
                "Official itch.io HTTP API sync via OAuth 2.0 Authorization Code + PKCE S256 (with a configured Client ID) or personal API key (protected in Windows Credential Manager), plus local butler.db cave discovery."
            }
            Source::Ubisoft => {
                "Local installation discovery via Ubisoft Connect registry keys and read-only configuration cache enrichment. Uninstalled account ownership requires private Ubisoft services and is not claimed."
            }
            Source::BattleNet => {
                "Local installation discovery via Battle.net Agent product.db (Protobuf) and Windows registry Uninstall entries. Uninstalled Battle.net account inventory is not exposed publicly."
            }
            Source::Ea => {
                "Local installation discovery via EA App / Origin registry keys. Uninstalled EA account inventory requires private EA services and is not claimed."
            }
            Source::Rockstar => {
                "Local installation discovery via Rockstar Games Launcher registry keys. Uninstalled Rockstar account inventory is not exposed publicly."
            }
            _ => "Account ownership/subscription service unavailable.",
        },
    }
}
fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    ensure!(
        !cancel.load(Ordering::Relaxed),
        "Scan cancelled; previous library preserved"
    );
    Ok(())
}
fn read_bounded(path: &Path) -> Result<String> {
    ensure!(
        std::fs::metadata(path)?.len() <= 4 * 1024 * 1024,
        "Manifest exceeds 4 MiB: {}",
        path.display()
    );
    let mut text = String::new();
    std::fs::File::open(path)?
        .take(4 * 1024 * 1024 + 1)
        .read_to_string(&mut text)
        .with_context(|| format!("Read manifest {}", path.display()))?;
    ensure!(
        text.len() <= 4 * 1024 * 1024,
        "Manifest grew beyond the 4 MiB limit"
    );
    Ok(text)
}
fn child_path(root: &Path, relative: &str) -> Result<PathBuf> {
    let path = Path::new(relative);
    ensure!(
        !path.is_absolute() && path.components().all(|c| matches!(c, Component::Normal(_))),
        "Manifest contains an unsafe relative path"
    );
    Ok(root.join(path))
}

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
            "Steam installation not detected; choose a Steam root in Settings"
        );
        let mut snapshot = Snapshot {
            source: Source::Steam,
            scope: SnapshotScope::Local,
            games: vec![],
            complete: true,
            warnings: vec![],
        };
        let mut libraries = HashSet::new();
        for root in roots {
            check_cancel(cancel)?;
            if !root.join("steamapps").is_dir() {
                snapshot.complete = false;
                snapshot
                    .warnings
                    .push(format!("Steam library unavailable: {}", root.display()));
                continue;
            }
            libraries.insert(root.clone());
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
                                        libraries.insert(PathBuf::from(path));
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
        let mut seen = HashSet::new();
        for library in libraries {
            check_cancel(cancel)?;
            let steamapps = library.join("steamapps");
            let entries = match std::fs::read_dir(&steamapps) {
                Ok(e) => e,
                Err(e) => {
                    snapshot.complete = false;
                    snapshot
                        .warnings
                        .push(format!("Cannot scan {}: {e}", steamapps.display()));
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
                match steam_manifest(&path, &steamapps) {
                    Ok(game) => {
                        if seen.insert(game.source_id.clone()) {
                            snapshot.games.push(game);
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
fn steam_manifest(path: &Path, steamapps: &Path) -> Result<DiscoveredGame> {
    let vdf = vdf::parse(&read_bounded(path)?)?;
    let state = vdf.get("AppState").context("Missing AppState")?;
    let get = |key: &str| {
        state
            .get(key)
            .and_then(vdf::Value::text)
            .with_context(|| format!("Missing {key}"))
    };
    let app_id: u32 = get("appid")?.parse().context("Invalid Steam App ID")?;
    ensure!(app_id > 0, "Invalid Steam App ID");
    let title = get("name")?.to_owned();
    let dir = child_path(&steamapps.join("common"), get("installdir")?)?;
    let flags: u64 = get("StateFlags")?.parse()?;
    ensure!(
        flags & 4 == 0 || dir.is_dir(),
        "Steam reports an installed game but its directory is unavailable: {}",
        dir.display()
    );
    let installed = flags & 4 != 0 && dir.is_dir();
    Ok(DiscoveredGame {
        identities: Default::default(),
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
    pub manifests: PathBuf,
}
impl Epic {
    pub fn installed() -> Self {
        Self {
            manifests: PathBuf::from(
                std::env::var_os("PROGRAMDATA").unwrap_or_else(|| "C:\\ProgramData".into()),
            )
            .join("Epic/EpicGamesLauncher/Data/Manifests"),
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
}
impl Connector for Epic {
    fn source(&self) -> Source {
        Source::Epic
    }
    fn capabilities(&self) -> Capabilities {
        capabilities(self.source())
    }
    fn discover(&self, cancel: &AtomicBool) -> Result<Snapshot> {
        ensure!(
            self.manifests.is_dir(),
            "Epic manifests not found at {}",
            self.manifests.display()
        );
        let mut snapshot = Snapshot {
            source: Source::Epic,
            scope: SnapshotScope::Local,
            games: vec![],
            complete: true,
            warnings: vec![],
        };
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
                        snapshot.warnings.push(format!(
                            "Epic installation unavailable or incomplete: {}",
                            game.source_id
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
                    args: vec![],
                    working_dir: Some(game.path.clone()),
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
                snapshot.warnings.push(format!(
                    "GOG installation directory unavailable: {}",
                    game.path.display()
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

pub fn scan(source: Source, settings: &Settings, cancel: &AtomicBool) -> Result<Snapshot> {
    match source {
        Source::Steam => Steam {
            roots: settings.steam_roots.clone(),
        }
        .discover(cancel),
        Source::Epic => Epic::installed().discover(cancel),
        Source::Gog => Gog.discover(cancel),
        Source::Xbox => bail!(
            "Use the Windows application picker; packages are not automatically classified as owned games"
        ),
        Source::Amazon => Amazon {
            database: bohca_platform_windows::amazon_database_path()?,
        }
        .discover(cancel),
        Source::Ubisoft => Ubisoft::system().discover(cancel),
        Source::BattleNet => BattleNet::system().discover(cancel),
        Source::Itch => Itch::system().discover(cancel),
        Source::Ea => Ea::system().discover(cancel),
        Source::Rockstar => Rockstar::system().discover(cancel),
        Source::Manual => bail!("Use Add game to choose a manual executable"),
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
        }
        .discover(&AtomicBool::new(false))?;
        assert_eq!(snapshot.games.len(), 1);
        assert!(!snapshot.games[0].owned);
        assert!(snapshot.complete);
        assert!(child_path(temp.path(), "../escape.exe").is_err());
        Ok(())
    }
}
