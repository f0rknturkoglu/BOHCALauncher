//! Native Windows integration boundary. All functions run on background workers.
use anyhow::{Context, Result, ensure};
use bohca_core::t;
use bohca_core::{CatalogRecord, LaunchTarget};
mod language;
mod launch_state;
pub mod storage;
mod storage_context;
pub use launch_state::{cached_launch_availability, clear_launch_cache, launch_availability};
use std::{
    path::{Path, PathBuf},
    process::{Child, Command},
};
pub mod activity;
pub mod autostart;
pub mod butler;
pub mod captures;
pub mod couch;
pub mod emulators;
pub mod game_setup;
pub mod game_watcher;
pub mod gamepad;
pub mod launch_screen;
pub mod music;
pub mod overlay;
pub mod process_monitor;
pub mod retroarch;
pub mod save_backup;
pub mod save_places;
pub mod save_registry;
pub mod save_travel;
mod setup;
pub mod single_instance;
pub mod tray;

pub use activity::{awake_ms, return_unused_memory};
pub use autostart::{set_start_with_windows, starts_with_windows};
pub use game_watcher::GameWatcher;
pub use gamepad::{GamepadAction, GamepadNavigator, NavDirection, PadFamily};
pub use language::{system_country, system_language};
pub use launch_screen::{LaunchScreen, wake_graphics};
pub use process_monitor::{PlayProgress, observe_game, place_of_executable, runs_since};
pub use save_backup::{
    Received, SaveSnapshot, create_backup, delete_backup, format_size, list_backups,
    receive_backup, restore_backup,
};
pub use save_places::{FoundBy, FoundSaves, SavePlace, chosen_saves, find_saves};
pub use setup::{is_installed_by_setup, start_setup};
pub use single_instance::{
    SingleInstanceGuard, SingleInstanceStatus, acquire_single_instance, activate_existing_window,
    bring_to_front, hide_window, park_pointer, quit_running_copies, show_error, show_window,
    window_is_visible,
};
pub use storage_context::{
    StorageContext, inspect_storage_context, open_desktop_library, open_folder,
};
pub use tray::{TrayEvent, TrayIcon};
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
pub mod gog_files;
#[cfg(windows)]
pub mod gog_navigation;
#[cfg(windows)]
#[cfg(windows)]
mod gog_webview;
#[cfg(windows)]
pub mod inline_video;
#[cfg(windows)]
mod media_player;
#[cfg(windows)]
pub mod native_auth;
#[cfg(windows)]
pub mod page_session;
#[cfg(windows)]
pub use entitlement_data::unprotect_amazon_entitlement;
#[cfg(windows)]
pub use inline_video::{InlineVideoPlayer, InlineVideoSnapshot, InlineVideoState, VideoFrame};
#[cfg(windows)]
pub use media_player::open_trailer_player;
#[cfg(not(windows))]
pub fn unprotect_amazon_entitlement(_: &[u8]) -> Result<Vec<u8>> {
    anyhow::bail!(t!("windows.amazon_cached_entitlement_observations"))
}
#[cfg(not(windows))]
pub fn open_trailer_player(
    _: PathBuf,
    _: String,
    _: Option<String>,
    _: Option<String>,
    _: Option<String>,
) -> Result<()> {
    anyhow::bail!(t!("windows.in_app_trailer_player_is_supported"))
}

/// A file of this name beside `bohca.exe` makes that copy portable.
const PORTABLE_MARK: &str = "portable.txt";

/// Where a portable copy keeps its library: in `data`, beside the program.
fn portable_root(program_folder: &Path) -> Option<PathBuf> {
    program_folder
        .join(PORTABLE_MARK)
        .is_file()
        .then(|| program_folder.join("data"))
}

#[derive(Clone, Debug)]
pub struct DataPaths {
    pub root: PathBuf,
    pub database: PathBuf,
    pub artwork: PathBuf,
    pub captures: PathBuf,
    pub logs: PathBuf,
    pub backups: PathBuf,
}
impl DataPaths {
    /// The folder named by the user, else the one of a portable copy, else the Windows profile.
    pub fn resolve(explicit: Option<PathBuf>) -> Result<Self> {
        let portable = || portable_root(std::env::current_exe().ok()?.parent()?);
        let root = match explicit.or_else(portable) {
            Some(path) => path,
            None => directories::ProjectDirs::from("org", "BOHCA", "BOHCA")
                .context(t!("windows.cannot_resolve_windows_user_data"))?
                .data_local_dir()
                .to_path_buf(),
        };
        ensure!(
            root.is_absolute(),
            t!("windows.data_directory_must_be_absolute")
        );
        Ok(Self {
            database: root.join("library.sqlite3"),
            artwork: root.join("artwork"),
            captures: root.join("captures"),
            logs: root.join("logs"),
            backups: root.join("backups"),
            root,
        })
    }
    pub fn create(&self) -> Result<()> {
        for dir in [
            &self.root,
            &self.artwork,
            &self.captures,
            &self.logs,
            &self.backups,
        ] {
            std::fs::create_dir_all(dir)
                .with_context(|| t!("windows.create_dir", dir = dir.display()))?;
        }
        Ok(())
    }
}

/// `records` are those of the game in the library; Epic's launcher is told more with them.
pub fn launch(target: &LaunchTarget, records: &[CatalogRecord]) -> Result<Option<Child>> {
    target.validate()?;
    match target {
        LaunchTarget::Executable {
            path,
            args,
            working_dir,
        } => {
            ensure!(
                path.is_file(),
                t!("windows.executable_is_missing", path = path.display())
            );
            let mut command = Command::new(path);
            command.args(args);
            if let Some(dir) = working_dir.as_deref().or_else(|| path.parent()) {
                ensure!(
                    dir.is_dir(),
                    t!("windows.working_directory_is_missing", dir = dir.display())
                );
                command.current_dir(dir);
            }
            Ok(Some(command.spawn().context(t!(
                "windows.windows_could_not_start_the_executable"
            ))?))
        }
        LaunchTarget::Steam { app_id } => {
            launch_uri(&format!("steam://rungameid/{app_id}"))?;
            Ok(None)
        }
        LaunchTarget::Epic { app_name } => {
            launch_uri(&epic_link(app_name, records, "launch&silent=true")?)?;
            Ok(None)
        }
        LaunchTarget::WindowsApp { aumid } => {
            launch_packaged(aumid)?;
            Ok(None)
        }
        LaunchTarget::Ubisoft { game_id } => {
            launch_uri(&format!("uplay://launch/{game_id}/0"))?;
            Ok(None)
        }
        LaunchTarget::BattleNet { product } => {
            let product = bohca_core::battlenet_uri_product(product);
            launch_uri(&format!("battlenet://{product}"))?;
            Ok(None)
        }
        LaunchTarget::Ea { content_id } => {
            launch_uri(&format!("origin2://game/launch?offerIds={content_id}"))?;
            Ok(None)
        }
        LaunchTarget::Rockstar { title_id } => {
            launch_uri(&format!("rockstar://launch/{title_id}"))?;
            Ok(None)
        }
        LaunchTarget::Amazon { product_id } => {
            launch_uri(&format!("amazon-games://play/{product_id}"))?;
            Ok(None)
        }
        LaunchTarget::Emulated {
            emulator,
            program,
            core,
            file,
        } => {
            ensure!(
                program.is_file() && core.as_ref().is_none_or(|core| core.is_file()),
                t!("core.the_emulator_is_gone")
            );
            ensure!(file.is_file(), t!("core.the_game_file_is_gone"));
            let mut command = Command::new(program);
            command.args(emulator.arguments(core.as_deref(), file));
            if let Some(dir) = program.parent() {
                command.current_dir(dir);
            }
            Ok(Some(command.spawn().context(t!(
                "windows.windows_could_not_start_the_executable"
            ))?))
        }
    }
}
/// The same with more for the command of the game. Only Steam and programs take that.
pub fn launch_with(
    target: &LaunchTarget,
    records: &[CatalogRecord],
    more: &[String],
) -> Result<Option<Child>> {
    match target {
        _ if more.is_empty() => launch(target, records),
        LaunchTarget::Executable {
            path,
            args,
            working_dir,
        } => {
            let target = LaunchTarget::Executable {
                path: path.clone(),
                args: args.iter().chain(more).cloned().collect(),
                working_dir: working_dir.clone(),
            };
            launch(&target, records)
        }
        LaunchTarget::Steam { app_id } => {
            // With a link, Steam would ask about the command each time.
            let steam = (steam_roots().into_iter().map(|root| root.join("steam.exe")))
                .find(|path| path.is_file())
                .context(t!("windows.steam_not_found"))?;
            let mut command = Command::new(steam);
            command.arg("-applaunch").arg(app_id.to_string()).args(more);
            command
                .spawn()
                .context(t!("windows.windows_could_not_start_the_executable"))?;
            Ok(None)
        }
        _ => anyhow::bail!(t!("mods.not_from_this_store")),
    }
}
/// Both of Epic's launchers take the short name of an app, but have to look it up. The full one,
/// which their own shortcuts have, also works for games that they have not listed yet.
fn epic_link(app_name: &str, records: &[CatalogRecord], action: &str) -> Result<String> {
    LaunchTarget::Epic {
        app_name: app_name.into(),
    }
    .validate()?;
    let record =
        (records.iter()).find(|r| r.source == bohca_core::Source::Epic && r.source_id == app_name);
    let part = |name: &str| {
        (record.and_then(|record| record.identities.get(name))).filter(|text| {
            !text.is_empty()
                && (text.bytes()).all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
        })
    };
    let app = match (part("namespace"), part("catalog_id")) {
        (Some(namespace), Some(item)) if !app_name.contains(':') => {
            format!("{namespace}%3A{item}%3A{app_name}")
        }
        _ => app_name.into(),
    };
    Ok(format!(
        "com.epicgames.launcher://apps/{app}?action={action}"
    ))
}
/// Fixed provider home pages only; this is a browser handoff, never a game install/launch.
pub fn open_store(source: bohca_core::Source) -> Result<()> {
    let url = match source {
        bohca_core::Source::Steam => "https://store.steampowered.com/",
        bohca_core::Source::Epic => "https://store.epicgames.com/",
        bohca_core::Source::Gog => "https://www.gog.com/",
        bohca_core::Source::Ubisoft => "https://store.ubisoft.com/",
        bohca_core::Source::BattleNet => "https://shop.battle.net/",
        bohca_core::Source::Itch => "https://itch.io/",
        bohca_core::Source::Ea => "https://www.ea.com/",
        bohca_core::Source::Rockstar => "https://store.rockstargames.com/",
        _ => anyhow::bail!(t!("windows.no_verified_store_destination_for_this")),
    };
    launch_uri(url)
}

/// Triggers the native store launcher/protocol to install an uninstalled game.
pub fn open_install_target(
    source: bohca_core::Source,
    source_id: &str,
    records: &[CatalogRecord],
) -> Result<()> {
    match source {
        bohca_core::Source::Steam => launch_uri(&format!("steam://install/{source_id}")),
        bohca_core::Source::Epic => launch_uri(&epic_link(source_id, records, "install")?),
        bohca_core::Source::Ubisoft => launch_uri(&format!("uplay://install/{source_id}")),
        bohca_core::Source::Xbox => {
            launch_uri(&format!("ms-windows-store://pdp/?ProductId={source_id}"))
        }
        bohca_core::Source::BattleNet => {
            let product = bohca_core::battlenet_uri_product(source_id);
            launch_uri(&format!("battlenet://{product}"))
        }
        bohca_core::Source::Ea => {
            launch_uri(&format!("origin2://game/launch?offerIds={source_id}"))
        }
        bohca_core::Source::Gog => launch_uri("https://www.gog.com/account"),
        bohca_core::Source::Itch => launch_uri("https://itch.io/my-collections"),
        bohca_core::Source::Rockstar => launch_uri("https://store.rockstargames.com/"),
        bohca_core::Source::Amazon => install_with_amazon(source_id),
        bohca_core::Source::Manual | bohca_core::Source::Emulated => {
            anyhow::bail!(t!("windows.manual_games_cannot_be_installed_via"))
        }
    }
}

/// Opens what uninstalls a game: Steam asks by itself, others are in Windows' list of apps.
pub fn open_uninstall_target(source: bohca_core::Source, source_id: &str) -> Result<()> {
    use bohca_core::Source;
    match source {
        Source::Steam => {
            let app_id: u32 = source_id.parse()?;
            launch_uri(&format!("steam://uninstall/{app_id}"))
        }
        Source::Gog
        | Source::Ubisoft
        | Source::Ea
        | Source::Rockstar
        | Source::BattleNet
        | Source::Amazon
        | Source::Xbox => launch_uri("ms-settings:appsfeatures"),
        Source::Epic | Source::Itch | Source::Manual | Source::Emulated => anyhow::bail!(t!(
            "windows.cannot_be_uninstalled_from_here",
            store = source.name()
        )),
    }
}

/// The launcher drops an install link that comes before it is quite there; it only opens then.
/// So the link is sent again when all of its processes run.
fn install_with_amazon(product_id: &str) -> Result<()> {
    LaunchTarget::Amazon {
        product_id: product_id.into(),
    }
    .validate()?;
    if !launch_state::protocol_registered("amazon-games") {
        return launch_uri("https://gaming.amazon.com/");
    }
    let link = format!("amazon-games://install/{product_id}");
    let ready = amazon_is_ready();
    launch_uri(&link)?;
    if !ready {
        std::thread::Builder::new()
            .name("bohca-amazon-install".into())
            .spawn(move || {
                for _ in 0..90 {
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    if amazon_is_ready() {
                        // The launcher is open by now; nobody waits for this result.
                        let _ = launch_uri(&link);
                        return;
                    }
                }
            })
            .context(t!("windows.no_installed_store_client_accepted_the"))?;
    }
    Ok(())
}

fn amazon_is_ready() -> bool {
    let paths: Vec<_> = (process_monitor::process_ids().into_iter())
        .filter_map(process_monitor::process_path)
        .collect();
    amazon_runs(&paths)
}

fn amazon_runs(paths: &[String]) -> bool {
    let count = |name: &str| {
        (paths.iter())
            .filter(|path| {
                Path::new(path)
                    .file_name()
                    .is_some_and(|file| file.eq_ignore_ascii_case(name))
            })
            .count()
    };
    count("Amazon Games Services.exe") > 0 && count("Amazon Games UI.exe") >= 4
}

pub fn open_itch_api_keys_page() -> Result<()> {
    launch_uri("https://itch.io/user/settings/api-keys")
}

pub fn open_https_url(url: &str) -> Result<()> {
    ensure!(
        url.starts_with("https://"),
        t!("windows.only_https_urls_may_be_opened")
    );
    launch_uri(url)
}

pub fn amazon_database_path() -> Result<PathBuf> {
    Ok(directories::BaseDirs::new()
        .context(t!("windows.cannot_resolve_current_user_local_app"))?
        .data_local_dir()
        .join("Amazon Games/Data/Games/Sql/GameInstallInfo.sqlite"))
}

pub fn ubisoft_configurations_path() -> Option<PathBuf> {
    directories::BaseDirs::new().map(|d| {
        d.data_local_dir()
            .join("Ubisoft Game Launcher/cache/configuration/configurations")
    })
}

pub fn battlenet_product_db_path() -> PathBuf {
    std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"))
        .join(r"Battle.net\Agent\product.db")
}

pub fn itch_appdata_path() -> Option<PathBuf> {
    directories::BaseDirs::new().map(|d| d.config_dir().join("itch"))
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
        t!("windows.no_installed_store_client_accepted_the")
    );
    Ok(())
}
#[cfg(not(windows))]
fn launch_uri(_: &str) -> Result<()> {
    anyhow::bail!(t!("windows.store_protocol_launching_requires"))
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
    anyhow::bail!(t!("windows.package_discovery_requires_windows"))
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
                    t!("windows.windows_rejected_app_activation")
                );
                return Ok(());
            }
        }
    }
    anyhow::bail!(t!("windows.packaged_application_is_no_longer"))
}
#[cfg(not(windows))]
fn launch_packaged(_: &str) -> Result<()> {
    anyhow::bail!(t!("windows.package_activation_requires_windows"))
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
            anyhow::bail!(t!("windows.windows_passwordvault_is_unavailable"))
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
    anyhow::bail!(t!("windows.protected_credentials_require_windows"))
}
#[cfg(not(windows))]
pub fn read_secret(_: &str) -> Result<Option<String>> {
    Ok(None)
}
#[cfg(not(windows))]
pub fn remove_secret(_: &str) -> Result<()> {
    anyhow::bail!(t!("windows.protected_credentials_require_windows"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemThemeInfo {
    pub dark_mode: bool,
    pub accent_rgb: Option<[u8; 3]>,
    /// A contrast theme is on.
    pub high_contrast: bool,
    /// "Animation effects" are off.
    pub reduce_motion: bool,
    /// "Text size" in percent, 100 to 225.
    pub text_percent: u32,
}

#[cfg(windows)]
pub fn query_system_theme() -> SystemThemeInfo {
    use winreg::{RegKey, enums::*};
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let dark_mode = hkcu
        .open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize")
        .and_then(|key| key.get_value::<u32, _>("AppsUseLightTheme"))
        .map(|val| val == 0)
        .unwrap_or(true);
    let accent_rgb = hkcu
        .open_subkey("Software\\Microsoft\\Windows\\DWM")
        .and_then(|key| key.get_value::<u32, _>("ColorizationColor"))
        .ok()
        .map(|val| {
            let r = ((val >> 16) & 0xFF) as u8;
            let g = ((val >> 8) & 0xFF) as u8;
            let b = (val & 0xFF) as u8;
            [r, g, b]
        });
    let text_percent = hkcu
        .open_subkey("Software\\Microsoft\\Accessibility")
        .and_then(|key| key.get_value::<u32, _>("TextScaleFactor"))
        .unwrap_or(100)
        .clamp(100, 225);
    SystemThemeInfo {
        dark_mode,
        accent_rgb,
        high_contrast: contrast_theme_on(),
        reduce_motion: animations_off(),
        text_percent,
    }
}

#[cfg(windows)]
fn contrast_theme_on() -> bool {
    use windows::Win32::UI::{
        Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
        WindowsAndMessaging::{
            SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
        },
    };
    let size = size_of::<HIGHCONTRASTW>() as u32;
    let mut info = HIGHCONTRASTW {
        cbSize: size,
        ..Default::default()
    };
    // SAFETY: Windows writes one HIGHCONTRASTW, whose size it is told, into `info`.
    unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            size,
            Some((&raw mut info).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .is_ok()
        && info.dwFlags.contains(HCF_HIGHCONTRASTON)
}

#[cfg(windows)]
fn animations_off() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };
    let mut on: i32 = 1;
    // SAFETY: Windows writes one BOOL, which is an i32, into `on`.
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut on).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .is_ok()
        && on == 0
}

#[cfg(not(windows))]
pub fn query_system_theme() -> SystemThemeInfo {
    SystemThemeInfo {
        dark_mode: true,
        accent_rgb: None,
        high_contrast: false,
        reduce_motion: false,
        text_percent: 100,
    }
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
                Err(e) => return Err(e).context(t!("windows.read_gog_installed_game_registry")),
            };
            for id in key.enum_keys() {
                let id = id?;
                let game = key.open_subkey(&id)?;
                let path: PathBuf = game
                    .get_value::<String, _>("path")
                    .with_context(|| t!("windows.gog_has_no_installation_path", id = id))?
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
    anyhow::bail!(t!("windows.gog_registry_discovery_requires"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UbisoftInstall {
    pub id: String,
    pub title: Option<String>,
    pub path: PathBuf,
    pub executable: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EaInstall {
    pub id: String,
    pub title: Option<String>,
    pub path: PathBuf,
    pub executable: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RockstarInstall {
    pub id: String,
    pub title: Option<String>,
    pub path: PathBuf,
    pub executable: Option<PathBuf>,
}

fn find_candidate_exe(dir: &std::path::Path, title: &str) -> Option<PathBuf> {
    if !dir.is_dir() {
        return None;
    }
    let entries = std::fs::read_dir(dir).ok()?;
    let mut exes = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file()
            && path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        {
            let name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if name.starts_with("unins")
                || name.starts_with("crash")
                || name.starts_with("setup")
                || name.contains("helper")
                || name.contains("redist")
            {
                continue;
            }
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            exes.push((path, name, size));
        }
    }
    let title_clean = title.to_ascii_lowercase().replace(' ', "");
    if let Some((p, _, _)) = exes.iter().find(|(_, name, _)| {
        !title_clean.is_empty() && (name.contains(&title_clean) || title_clean.contains(name))
    }) {
        return Some(p.clone());
    }
    exes.sort_by_key(|(_, _, size)| *size);
    exes.last().map(|(p, _, _)| p.clone())
}

fn clean_icon_exe(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim().trim_matches('"');
    let without_index = trimmed
        .rsplit_once(',')
        .map_or(trimmed, |(prefix, suffix)| {
            if suffix
                .trim()
                .bytes()
                .all(|b| b.is_ascii_digit() || b == b'-')
            {
                prefix.trim().trim_matches('"')
            } else {
                trimmed
            }
        });
    let candidate = PathBuf::from(without_index.replace('/', "\\"));
    (candidate.is_absolute()
        && candidate
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exe")))
    .then_some(candidate)
}

#[cfg(windows)]
pub fn ubisoft_installs() -> Result<Vec<UbisoftInstall>> {
    use std::collections::BTreeMap;
    use winreg::{RegKey, enums::*};

    type UbisoftUninstallMeta = (Option<String>, Option<PathBuf>, Option<PathBuf>);
    let mut uninstall_meta: BTreeMap<String, UbisoftUninstallMeta> = BTreeMap::new();
    for hive in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        for flag in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
            let Ok(uninstall) = RegKey::predef(hive).open_subkey_with_flags(
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
                KEY_READ | flag,
            ) else {
                continue;
            };
            for sub in uninstall.enum_keys().flatten() {
                let Some(id) = sub
                    .strip_prefix("Uplay Install ")
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
                else {
                    continue;
                };
                let Ok(entry) = uninstall.open_subkey(&sub) else {
                    continue;
                };
                let title = entry
                    .get_value::<String, _>("DisplayName")
                    .ok()
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty());
                let location = entry
                    .get_value::<String, _>("InstallLocation")
                    .ok()
                    .map(|s| s.replace('/', "\\").trim_end_matches('\\').to_owned())
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute());
                let exe = entry
                    .get_value::<String, _>("DisplayIcon")
                    .ok()
                    .and_then(|s| clean_icon_exe(&s));
                let slot = uninstall_meta.entry(id.to_owned()).or_default();
                if slot.0.is_none() {
                    slot.0 = title;
                }
                if slot.1.is_none() {
                    slot.1 = location;
                }
                if slot.2.is_none() {
                    slot.2 = exe;
                }
            }
        }
    }

    let mut games: BTreeMap<String, UbisoftInstall> = BTreeMap::new();
    for hive in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        for flag in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
            let key = match RegKey::predef(hive)
                .open_subkey_with_flags("SOFTWARE\\Ubisoft\\Launcher\\Installs", KEY_READ | flag)
            {
                Ok(k) => k,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e).context(t!("windows.read_ubisoft_connect_installed_game")),
            };
            for id in key.enum_keys() {
                let id = id?;
                let id_trimmed = id.trim();
                if id_trimmed.is_empty() || !id_trimmed.bytes().all(|b| b.is_ascii_digit()) {
                    continue;
                }
                let Ok(game) = key.open_subkey(&id) else {
                    continue;
                };
                let Ok(raw_dir) = game.get_value::<String, _>("InstallDir") else {
                    continue;
                };
                let cleaned = raw_dir.replace('/', "\\").trim_end_matches('\\').to_owned();
                if cleaned.is_empty() {
                    continue;
                }
                let path = PathBuf::from(cleaned);
                if !path.is_absolute() {
                    continue;
                }
                let meta = uninstall_meta.get(id_trimmed);
                games
                    .entry(id_trimmed.to_owned())
                    .or_insert_with(|| UbisoftInstall {
                        id: id_trimmed.to_owned(),
                        title: meta.and_then(|m| m.0.clone()),
                        path,
                        executable: meta.and_then(|m| m.2.clone()),
                    });
            }
        }
    }
    for (id, (title, maybe_path, executable)) in uninstall_meta {
        if let Some(path) = maybe_path {
            games.entry(id.clone()).or_insert(UbisoftInstall {
                id,
                title,
                path,
                executable,
            });
        }
    }
    Ok(games.into_values().collect())
}
#[cfg(not(windows))]
pub fn ubisoft_installs() -> Result<Vec<UbisoftInstall>> {
    anyhow::bail!(t!("windows.ubisoft_registry_discovery_requires"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BattleNetUninstallEntry {
    pub key_name: String,
    pub title: String,
    pub install_location: Option<PathBuf>,
    pub executable: Option<PathBuf>,
    pub product_uid: Option<String>,
}

#[cfg(windows)]
pub fn battlenet_uninstall_entries() -> Result<Vec<BattleNetUninstallEntry>> {
    use winreg::{RegKey, enums::*};
    let mut entries = Vec::new();
    for hive in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        for flag in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
            let Ok(uninstall) = RegKey::predef(hive).open_subkey_with_flags(
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
                KEY_READ | flag,
            ) else {
                continue;
            };
            for sub in uninstall.enum_keys().flatten() {
                let Ok(entry) = uninstall.open_subkey(&sub) else {
                    continue;
                };
                let uninstall_str = entry
                    .get_value::<String, _>("UninstallString")
                    .unwrap_or_default();
                let publisher = entry
                    .get_value::<String, _>("Publisher")
                    .unwrap_or_default();
                let is_bnet = uninstall_str.contains("Battle.net")
                    || uninstall_str.contains("Blizzard Uninstaller")
                    || publisher.contains("Blizzard Entertainment");
                if !is_bnet {
                    continue;
                }
                let Ok(title) = entry.get_value::<String, _>("DisplayName") else {
                    continue;
                };
                let title = title.trim().to_owned();
                if title.is_empty() || title.eq_ignore_ascii_case("Battle.net") {
                    continue;
                }
                let install_location = entry
                    .get_value::<String, _>("InstallLocation")
                    .ok()
                    .map(|s| s.replace('/', "\\").trim_end_matches('\\').to_owned())
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute());
                let executable = entry
                    .get_value::<String, _>("DisplayIcon")
                    .ok()
                    .and_then(|s| clean_icon_exe(&s));
                let product_uid = uninstall_str
                    .split("--uid=")
                    .nth(1)
                    .and_then(|s| s.split_whitespace().next())
                    .map(|s| s.trim_matches('"').to_owned())
                    .filter(|s| !s.is_empty());
                entries.push(BattleNetUninstallEntry {
                    key_name: sub,
                    title,
                    install_location,
                    executable,
                    product_uid,
                });
            }
        }
    }
    entries.sort_by(|a, b| a.key_name.cmp(&b.key_name));
    entries.dedup_by(|a, b| a.key_name == b.key_name && a.install_location == b.install_location);
    Ok(entries)
}
#[cfg(not(windows))]
pub fn battlenet_uninstall_entries() -> Result<Vec<BattleNetUninstallEntry>> {
    anyhow::bail!(t!("windows.battle_net_registry_discovery_requires"))
}

/// Whether the publisher of an installed program is Electronic Arts. Others have these letters
/// in their names too, like REALiX.
#[cfg(windows)]
fn is_ea(publisher: &str) -> bool {
    publisher.contains("Electronic Arts")
        || publisher
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| word == "EA")
}

#[cfg(windows)]
pub fn ea_installs() -> Result<Vec<EaInstall>> {
    use std::collections::BTreeMap;
    use winreg::{RegKey, enums::*};

    let mut games: BTreeMap<String, EaInstall> = BTreeMap::new();
    for hive in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        for flag in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
            for subpath in ["SOFTWARE\\Electronic Arts\\EA Games", "SOFTWARE\\EA Games"] {
                let key =
                    match RegKey::predef(hive).open_subkey_with_flags(subpath, KEY_READ | flag) {
                        Ok(k) => k,
                        Err(_) => continue,
                    };
                for title_key in key.enum_keys().flatten() {
                    let Ok(entry) = key.open_subkey(&title_key) else {
                        continue;
                    };
                    let dir = entry
                        .get_value::<String, _>("Install Dir")
                        .or_else(|_| entry.get_value::<String, _>("InstallDir"))
                        .ok()
                        .map(|s| s.replace('/', "\\").trim_end_matches('\\').to_owned())
                        .filter(|s| !s.is_empty())
                        .map(PathBuf::from);
                    let Some(path) = dir.filter(|p| p.is_dir()) else {
                        continue;
                    };

                    let title = entry
                        .get_value::<String, _>("DisplayName")
                        .or_else(|_| entry.get_value::<String, _>("Title"))
                        .ok()
                        .map(|s| s.trim().to_owned())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| title_key.clone());

                    let id = entry
                        .get_value::<String, _>("OriginOfferId")
                        .or_else(|_| entry.get_value::<String, _>("ContentID"))
                        .ok()
                        .map(|s| s.trim().to_owned())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| title_key.clone());

                    let exe = find_candidate_exe(&path, &title);

                    games.entry(id.clone()).or_insert(EaInstall {
                        id,
                        title: Some(title),
                        path,
                        executable: exe,
                    });
                }
            }
        }
    }
    for hive in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        for flag in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
            let Ok(uninstall) = RegKey::predef(hive).open_subkey_with_flags(
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
                KEY_READ | flag,
            ) else {
                continue;
            };
            for sub in uninstall.enum_keys().flatten() {
                let Ok(entry) = uninstall.open_subkey(&sub) else {
                    continue;
                };
                let publisher = entry
                    .get_value::<String, _>("Publisher")
                    .unwrap_or_default();
                if !is_ea(&publisher) {
                    continue;
                }
                let Some(title) = entry
                    .get_value::<String, _>("DisplayName")
                    .ok()
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
                else {
                    continue;
                };
                let Some(path) = entry
                    .get_value::<String, _>("InstallLocation")
                    .ok()
                    .map(|s| s.replace('/', "\\").trim_end_matches('\\').to_owned())
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
                    .filter(|p| p.is_dir())
                else {
                    continue;
                };

                let exe = entry
                    .get_value::<String, _>("DisplayIcon")
                    .ok()
                    .and_then(|s| clean_icon_exe(&s))
                    .or_else(|| find_candidate_exe(&path, &title));

                let id = sub.trim().to_owned();
                games.entry(id.clone()).or_insert(EaInstall {
                    id,
                    title: Some(title),
                    path,
                    executable: exe,
                });
            }
        }
    }
    Ok(games.into_values().collect())
}
#[cfg(not(windows))]
pub fn ea_installs() -> Result<Vec<EaInstall>> {
    anyhow::bail!(t!("windows.ea_app_registry_discovery_requires"))
}

#[cfg(windows)]
pub fn rockstar_installs() -> Result<Vec<RockstarInstall>> {
    use std::collections::BTreeMap;
    use winreg::{RegKey, enums::*};

    let mut games: BTreeMap<String, RockstarInstall> = BTreeMap::new();
    for hive in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        for flag in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
            let key = match RegKey::predef(hive)
                .open_subkey_with_flags("SOFTWARE\\Rockstar Games", KEY_READ | flag)
            {
                Ok(k) => k,
                Err(_) => continue,
            };
            for title_key in key.enum_keys().flatten() {
                if title_key.eq_ignore_ascii_case("Launcher")
                    || title_key.eq_ignore_ascii_case("Social Club")
                {
                    continue;
                }
                let Ok(entry) = key.open_subkey(&title_key) else {
                    continue;
                };
                let dir = entry
                    .get_value::<String, _>("InstallFolder")
                    .or_else(|_| entry.get_value::<String, _>("InstallFolderLocation"))
                    .or_else(|_| entry.get_value::<String, _>("InstallDir"))
                    .ok()
                    .map(|s| s.replace('/', "\\").trim_end_matches('\\').to_owned())
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from);
                let Some(path) = dir.filter(|p| p.is_dir()) else {
                    continue;
                };

                let title = entry
                    .get_value::<String, _>("DisplayName")
                    .or_else(|_| entry.get_value::<String, _>("Title"))
                    .ok()
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| title_key.clone());

                let id = title_key.clone();
                let exe = find_candidate_exe(&path, &title);

                games.entry(id.clone()).or_insert(RockstarInstall {
                    id,
                    title: Some(title),
                    path,
                    executable: exe,
                });
            }
        }
    }
    for hive in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        for flag in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
            let Ok(uninstall) = RegKey::predef(hive).open_subkey_with_flags(
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
                KEY_READ | flag,
            ) else {
                continue;
            };
            for sub in uninstall.enum_keys().flatten() {
                let Ok(entry) = uninstall.open_subkey(&sub) else {
                    continue;
                };
                let publisher = entry
                    .get_value::<String, _>("Publisher")
                    .unwrap_or_default();
                if !publisher.contains("Rockstar") {
                    continue;
                }
                let Some(title) = entry
                    .get_value::<String, _>("DisplayName")
                    .ok()
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
                else {
                    continue;
                };
                if title.contains("Social Club") || title.contains("Rockstar Games Launcher") {
                    continue;
                }
                let Some(path) = entry
                    .get_value::<String, _>("InstallLocation")
                    .ok()
                    .map(|s| s.replace('/', "\\").trim_end_matches('\\').to_owned())
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
                    .filter(|p| p.is_dir())
                else {
                    continue;
                };

                let exe = entry
                    .get_value::<String, _>("DisplayIcon")
                    .ok()
                    .and_then(|s| clean_icon_exe(&s))
                    .or_else(|| find_candidate_exe(&path, &title));

                let id = sub.trim().to_owned();
                games.entry(id.clone()).or_insert(RockstarInstall {
                    id,
                    title: Some(title),
                    path,
                    executable: exe,
                });
            }
        }
    }
    Ok(games.into_values().collect())
}
#[cfg(not(windows))]
pub fn rockstar_installs() -> Result<Vec<RockstarInstall>> {
    anyhow::bail!(t!("windows.rockstar_games_registry_discovery"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amazon_is_ready_when_all_its_processes_run() {
        let ui = r"C:\Amazon Games\App\Amazon Games UI\Amazon Games UI.exe".to_owned();
        let mut paths = vec![ui.clone(), ui.clone(), ui.clone()];
        paths.push(r"C:\Amazon Games\App\Services\amazon games services.exe".into());
        assert!(!amazon_runs(&paths));
        paths.push(ui);
        assert!(amazon_runs(&paths));
        paths.remove(3);
        assert!(!amazon_runs(&paths));
        assert!(install_with_amazon("a?b=c").is_err());
    }

    #[test]
    fn epic_is_told_the_full_name_if_it_is_known() -> Result<()> {
        let mut record: CatalogRecord = serde_json::from_value(serde_json::json!({
            "id":"1","source":"epic","source_id":"Sugar","title":"Example",
            "installed":false,"owned":true,"subscription":false
        }))?;
        let short = "com.epicgames.launcher://apps/Sugar?action=install";
        assert_eq!(epic_link("Sugar", &[], "install")?, short);
        let mut records = [record.clone()];
        assert_eq!(epic_link("Sugar", &records, "install")?, short);
        for (key, value) in [("namespace", "space"), ("catalog_id", "item1")] {
            record.identities.insert(key.into(), value.into());
        }
        records[0] = record.clone();
        assert_eq!(
            epic_link("Sugar", &records, "launch&silent=true")?,
            "com.epicgames.launcher://apps/space%3Aitem1%3ASugar?action=launch&silent=true"
        );
        assert_eq!(
            epic_link("Other", &records, "install")?,
            "com.epicgames.launcher://apps/Other?action=install"
        );
        records[0]
            .identities
            .insert("namespace".into(), "a?action=uninstall&".into());
        assert_eq!(epic_link("Sugar", &records, "install")?, short);
        assert!(epic_link("a?action=uninstall", &[], "install").is_err());
        Ok(())
    }

    #[test]
    fn only_a_marked_folder_is_portable() -> Result<()> {
        let folder = tempfile::tempdir()?;
        assert_eq!(portable_root(folder.path()), None);
        std::fs::write(folder.path().join(PORTABLE_MARK), "")?;
        assert_eq!(
            portable_root(folder.path()),
            Some(folder.path().join("data"))
        );
        Ok(())
    }

    #[test]
    fn a_named_folder_wins() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let paths = DataPaths::resolve(Some(folder.path().into()))?;
        assert_eq!(paths.root, folder.path());
        Ok(())
    }
}

#[cfg(all(test, windows))]
mod ea_tests {
    #[test]
    fn only_electronic_arts_is_taken_for_ea() {
        for name in ["Electronic Arts, Inc.", "EA", "EA Swiss Sarl", "DICE / EA"] {
            assert!(super::is_ea(name), "{name}");
        }
        for name in ["Martin Malik, REALiX s.r.o.", "TEAC", "Team", ""] {
            assert!(!super::is_ea(name), "{name}");
        }
    }
}
