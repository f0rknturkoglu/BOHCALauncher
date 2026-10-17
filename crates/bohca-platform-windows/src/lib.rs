//! Native Windows integration boundary. All functions run on background workers.
use anyhow::{Context, Result, ensure};
use bohca_core::LaunchTarget;
use std::{
    path::PathBuf,
    process::{Child, Command},
};
#[cfg(windows)]
mod auth_window;
#[cfg(windows)]
mod credentials;
#[cfg(windows)]
mod entitlement_data;
#[cfg(windows)]
pub mod epic_auth;
#[cfg(windows)]
pub mod gog_browser;
#[cfg(windows)]
pub mod gog_navigation;
#[cfg(windows)]
mod gog_webview;
#[cfg(windows)]
pub mod native_auth;
#[cfg(windows)]
pub use entitlement_data::unprotect_amazon_entitlement;
#[cfg(not(windows))]
pub fn unprotect_amazon_entitlement(_: &[u8]) -> Result<Vec<u8>> {
    anyhow::bail!("Amazon cached entitlement observations require the current Windows user")
}

#[derive(Clone, Debug)]
pub struct DataPaths {
    pub root: PathBuf,
    pub database: PathBuf,
    pub artwork: PathBuf,
    pub logs: PathBuf,
    pub backups: PathBuf,
}
impl DataPaths {
    pub fn resolve(explicit: Option<PathBuf>) -> Result<Self> {
        let root = match explicit {
            Some(path) => path,
            None => directories::ProjectDirs::from("org", "BOHCA", "BOHCA")
                .context("Cannot resolve Windows user data directory")?
                .data_local_dir()
                .to_path_buf(),
        };
        ensure!(root.is_absolute(), "Data directory must be absolute");
        Ok(Self {
            database: root.join("library.sqlite3"),
            artwork: root.join("artwork"),
            logs: root.join("logs"),
            backups: root.join("backups"),
            root,
        })
    }
    pub fn create(&self) -> Result<()> {
        for dir in [&self.root, &self.artwork, &self.logs, &self.backups] {
            std::fs::create_dir_all(dir).with_context(|| format!("Create {}", dir.display()))?;
        }
        Ok(())
    }
}

pub fn launch(target: &LaunchTarget) -> Result<Option<Child>> {
    target.validate()?;
    match target {
        LaunchTarget::Executable {
            path,
            args,
            working_dir,
        } => {
            ensure!(path.is_file(), "Executable is missing: {}", path.display());
            let mut command = Command::new(path);
            command.args(args);
            if let Some(dir) = working_dir.as_deref().or_else(|| path.parent()) {
                ensure!(
                    dir.is_dir(),
                    "Working directory is missing: {}",
                    dir.display()
                );
                command.current_dir(dir);
            }
            Ok(Some(
                command
                    .spawn()
                    .context("Windows could not start the executable")?,
            ))
        }
        LaunchTarget::Steam { app_id } => {
            launch_uri(&format!("steam://rungameid/{app_id}"))?;
            Ok(None)
        }
        LaunchTarget::Epic { app_name } => {
            launch_uri(&format!(
                "com.epicgames.launcher://apps/{app_name}?action=launch&silent=true"
            ))?;
            Ok(None)
        }
        LaunchTarget::WindowsApp { aumid } => {
            launch_packaged(aumid)?;
            Ok(None)
        }
    }
}
/// Fixed provider home pages only; this is a browser handoff, never a game install/launch.
pub fn open_store(source: bohca_core::Source) -> Result<()> {
    let url = match source {
        bohca_core::Source::Steam => "https://store.steampowered.com/",
        bohca_core::Source::Epic => "https://store.epicgames.com/",
        bohca_core::Source::Gog => "https://www.gog.com/",
        _ => anyhow::bail!("No verified store destination for this source"),
    };
    launch_uri(url)
}

pub fn amazon_database_path() -> Result<PathBuf> {
    Ok(directories::BaseDirs::new()
        .context("Cannot resolve current-user local app data")?
        .data_local_dir()
        .join("Amazon Games/Data/Games/Sql/GameInstallInfo.sqlite"))
}

#[derive(Clone, Debug)]
pub struct PackagedApp {
    pub title: String,
    pub aumid: String,
    pub path: PathBuf,
}

#[cfg(windows)]
fn launch_uri(uri: &str) -> Result<()> {
    use windows::{Foundation::Uri, System::Launcher, core::HSTRING};
    let accepted = Launcher::LaunchUriAsync(&Uri::CreateUri(&HSTRING::from(uri))?)?.join()?;
    ensure!(
        accepted,
        "No installed store client accepted the launch protocol"
    );
    Ok(())
}
#[cfg(not(windows))]
fn launch_uri(_: &str) -> Result<()> {
    anyhow::bail!("Store protocol launching requires Windows")
}

#[cfg(windows)]
pub fn packaged_apps() -> Result<Vec<PackagedApp>> {
    use windows::{Management::Deployment::PackageManager, core::HSTRING};
    let manager = PackageManager::new()?;
    let mut apps = vec![];
    for package in manager.FindPackagesByUserSecurityId(&HSTRING::new())? {
        let Ok(path) = package.InstalledLocation().and_then(|p| p.Path()) else {
            continue;
        };
        let Ok(entries) = package.GetAppListEntriesAsync().and_then(|a| a.join()) else {
            continue;
        };
        for entry in entries {
            if let (Ok(aumid), Ok(info)) = (entry.AppUserModelId(), entry.DisplayInfo())
                && let Ok(title) = info.DisplayName()
            {
                apps.push(PackagedApp {
                    title: title.to_string(),
                    aumid: aumid.to_string(),
                    path: PathBuf::from(path.to_string()),
                });
            }
        }
    }
    apps.sort_by_key(|a| a.title.to_lowercase());
    Ok(apps)
}
#[cfg(not(windows))]
pub fn packaged_apps() -> Result<Vec<PackagedApp>> {
    anyhow::bail!("Package discovery requires Windows")
}

#[cfg(windows)]
fn launch_packaged(aumid: &str) -> Result<()> {
    use windows::{Management::Deployment::PackageManager, core::HSTRING};
    for package in PackageManager::new()?.FindPackagesByUserSecurityId(&HSTRING::new())? {
        let Ok(entries) = package.GetAppListEntriesAsync().and_then(|a| a.join()) else {
            continue;
        };
        for entry in entries {
            if entry.AppUserModelId()? == aumid {
                ensure!(
                    entry.LaunchAsync()?.join()?,
                    "Windows rejected app activation"
                );
                return Ok(());
            }
        }
    }
    anyhow::bail!("Packaged application is no longer installed")
}
#[cfg(not(windows))]
fn launch_packaged(_: &str) -> Result<()> {
    anyhow::bail!("Package activation requires Windows")
}

#[cfg(windows)]
pub fn save_secret(name: &str, value: &str) -> Result<()> {
    credentials::save(name, value)
}
#[cfg(windows)]
pub fn read_secret(name: &str) -> Result<Option<String>> {
    if let Some(value) = credentials::read(name)? {
        return Ok(Some(value));
    }
    // Preserve access to credentials saved by the first alpha; new writes use WinCred.
    use windows::{Security::Credentials::PasswordVault, core::HSTRING};
    match PasswordVault::new()?.Retrieve(&HSTRING::from("BOHCA Launcher"), &HSTRING::from(name)) {
        Ok(credential) => {
            credential.RetrievePassword()?;
            Ok(Some(credential.Password()?.to_string()))
        }
        Err(error) if error.code().0 as u32 == 0x80070490 => Ok(None),
        Err(_) => {
            anyhow::bail!("Windows PasswordVault is unavailable; configure the provider again")
        }
    }
}
#[cfg(windows)]
pub fn remove_secret(name: &str) -> Result<()> {
    credentials::remove(name)?;
    use windows::{Security::Credentials::PasswordVault, core::HSTRING};
    let vault = PasswordVault::new()?;
    if let Ok(credential) = vault.Retrieve(&HSTRING::from("BOHCA Launcher"), &HSTRING::from(name)) {
        vault.Remove(&credential)?;
    }
    Ok(())
}
#[cfg(not(windows))]
pub fn save_secret(_: &str, _: &str) -> Result<()> {
    anyhow::bail!("Protected credentials require Windows")
}
#[cfg(not(windows))]
pub fn read_secret(_: &str) -> Result<Option<String>> {
    Ok(None)
}
#[cfg(not(windows))]
pub fn remove_secret(_: &str) -> Result<()> {
    anyhow::bail!("Protected credentials require Windows")
}

#[cfg(windows)]
pub fn steam_roots() -> Vec<PathBuf> {
    use winreg::{RegKey, enums::*};
    let mut roots = vec![];
    if let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey("Software\\Valve\\Steam")
        && let Ok(path) = key.get_value::<String, _>("SteamPath")
    {
        roots.push(path.into());
    }
    for flag in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
        if let Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags("SOFTWARE\\Valve\\Steam", KEY_READ | flag)
            && let Ok(path) = key.get_value::<String, _>("InstallPath")
        {
            roots.push(path.into());
        }
    }
    roots.sort();
    roots.dedup();
    roots
}
#[cfg(not(windows))]
pub fn steam_roots() -> Vec<PathBuf> {
    vec![]
}

#[derive(Clone, Debug)]
pub struct GogInstall {
    pub id: String,
    pub title: String,
    pub path: PathBuf,
    pub executable: Option<PathBuf>,
}
#[cfg(windows)]
pub fn gog_installs() -> Result<Vec<GogInstall>> {
    use winreg::{RegKey, enums::*};
    let mut games = vec![];
    for hive in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        for flag in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
            let key = match RegKey::predef(hive)
                .open_subkey_with_flags("SOFTWARE\\GOG.com\\Games", KEY_READ | flag)
            {
                Ok(k) => k,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e).context("Read GOG installed-game registry"),
            };
            for id in key.enum_keys() {
                let id = id?;
                let game = key.open_subkey(&id)?;
                let path: PathBuf = game
                    .get_value::<String, _>("path")
                    .with_context(|| format!("GOG {id} has no installation path"))?
                    .into();
                let title = game
                    .get_value::<String, _>("gameName")
                    .or_else(|_| game.get_value("GAMENAME"))
                    .unwrap_or_else(|_| format!("GOG {id}"));
                let executable = game
                    .get_value::<String, _>("exe")
                    .ok()
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
                    .map(|p| if p.is_absolute() { p } else { path.join(p) });
                games.push(GogInstall {
                    id,
                    title,
                    path,
                    executable,
                });
            }
        }
    }
    games.sort_by(|a, b| a.id.cmp(&b.id));
    games.dedup_by(|a, b| a.id == b.id);
    Ok(games)
}
#[cfg(not(windows))]
pub fn gog_installs() -> Result<Vec<GogInstall>> {
    anyhow::bail!("GOG registry discovery requires Windows")
}
