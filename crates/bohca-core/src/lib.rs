//! UI-independent library contracts. Source identity is never inferred from title alone.
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};
pub use uuid::Uuid;
pub mod achievements;
pub mod activity;
pub mod ask;
pub mod captures;
pub mod collections;
pub mod companions;
pub mod display;
pub mod downloads;
pub mod drives;
pub mod edits;
pub mod emulation;
pub mod extras;
pub mod facts;
pub mod family;
pub mod firmware;
pub mod fits;
pub mod frames;
pub mod friends;
pub mod game_screen;
pub mod goal;
pub mod i18n;
pub mod identity;
pub mod listing;
pub mod mods;
pub mod notices;
pub mod panel;
pub mod pc_sync;
pub mod playnite;
pub mod report;
pub mod requests;
pub mod restoring;
pub mod saves;
pub mod search;
pub mod similar;
pub mod storage;
pub mod suggest;
pub mod wishes;

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Manual,
    Steam,
    Epic,
    Gog,
    Amazon,
    Xbox,
    Ubisoft,
    BattleNet,
    Itch,
    Ea,
    Rockstar,
    /// Programs with a few games of their own: Riot, HoYoPlay and Minecraft.
    Others,
    /// Game files of consoles, played with an emulator.
    Emulated,
}
impl Source {
    pub const ALL: [Self; 13] = [
        Self::Manual,
        Self::Steam,
        Self::Epic,
        Self::Gog,
        Self::Amazon,
        Self::Xbox,
        Self::Ubisoft,
        Self::BattleNet,
        Self::Itch,
        Self::Ea,
        Self::Rockstar,
        Self::Others,
        Self::Emulated,
    ];
    pub fn key(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Steam => "steam",
            Self::Epic => "epic",
            Self::Gog => "gog",
            Self::Amazon => "amazon",
            Self::Xbox => "xbox",
            Self::Ubisoft => "ubisoft",
            Self::BattleNet => "battlenet",
            Self::Itch => "itch",
            Self::Ea => "ea",
            Self::Rockstar => "rockstar",
            Self::Others => "others",
            Self::Emulated => "emulated",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Manual => t!("core.manual"),
            Self::Steam => "Steam",
            Self::Epic => "Epic Games",
            Self::Gog => "GOG",
            Self::Amazon => "Amazon Games",
            Self::Xbox => "Xbox / Microsoft Store",
            Self::Ubisoft => "Ubisoft Connect",
            Self::BattleNet => "Battle.net",
            Self::Itch => "itch.io",
            Self::Ea => "EA App",
            Self::Rockstar => "Rockstar Games",
            // Names, the same in every language.
            Self::Others => "Riot, HoYoPlay, Minecraft",
            Self::Emulated => t!("core.emulators"),
        }
    }
    pub fn parse(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "uplay" | "ubisoft_connect" => return Ok(Self::Ubisoft),
            "battle.net" | "bnet" => return Ok(Self::BattleNet),
            "itch.io" | "itchio" => return Ok(Self::Itch),
            "ea" | "ea_app" | "eaapp" | "origin" => return Ok(Self::Ea),
            "rockstar" | "rgl" | "rockstar_games" => return Ok(Self::Rockstar),
            _ => {}
        }
        Self::ALL
            .into_iter()
            .find(|s| s.key() == value)
            .ok_or_else(|| anyhow::anyhow!(t!("core.unknown_source", value = value)))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LaunchTarget {
    Executable {
        path: PathBuf,
        args: Vec<String>,
        working_dir: Option<PathBuf>,
        /// Variables that only this program sees.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        env: Vec<(String, String)>,
    },
    Steam {
        app_id: u32,
    },
    Epic {
        app_name: String,
    },
    WindowsApp {
        aumid: String,
    },
    Ubisoft {
        game_id: u32,
    },
    BattleNet {
        product: String,
    },
    Ea {
        content_id: String,
    },
    Rockstar {
        title_id: String,
    },
    Amazon {
        product_id: String,
    },
    /// A game file of the person's, started by an emulator.
    Emulated {
        emulator: emulation::Emulator,
        program: PathBuf,
        core: Option<PathBuf>,
        file: PathBuf,
    },
}
/// Keep legacy imported profile codes while handing the current product code to Battle.net.
pub fn battlenet_uri_product(product: &str) -> &str {
    if product.eq_ignore_ascii_case("D4") {
        "Fen"
    } else if product.eq_ignore_ascii_case("D2R") {
        "OSI"
    } else if battlenet_is_branch(product) {
        // The page has a choice of versions.
        if product.eq_ignore_ascii_case("d3t") {
            "D3"
        } else {
            "WoW"
        }
    } else {
        product
    }
}
/// A classic or test version. Its game has one code for all versions, so the target of such a
/// one is the name that Battle.net gives to the version itself.
pub fn battlenet_is_branch(product: &str) -> bool {
    let product = product.to_ascii_lowercase();
    product == "d3t" || product == "wowt" || product.starts_with("wow_")
}
/// Parts that Steam installs next to games: shared redistributables and SteamVR.
pub const STEAM_NO_GAMES: [u32; 3] = [228_980, 1007, 250_820];
/// What a record can say about itself besides its number. The library takes nothing else, so a
/// source that adds a field has to add it here.
pub const IDENTITY_FIELDS: [&str; 12] = [
    "namespace",
    "catalog_id",
    "product_id",
    "content_type",
    "subscription_valid_until",
    "subscription_account",
    "playnite_id",
    "itch_claim_type",
    "battlenet_region",
    "battlenet_branch",
    family::SHARED,
    "platform",
];
impl LaunchTarget {
    pub fn matches_record(&self, r: &CatalogRecord) -> bool {
        match self {
            Self::Steam { app_id } => {
                r.source == Source::Steam && r.source_id == app_id.to_string()
            }
            Self::Epic { app_name } => r.source == Source::Epic && r.source_id == *app_name,
            Self::Ubisoft { game_id } => {
                r.source == Source::Ubisoft && r.source_id == game_id.to_string()
            }
            Self::WindowsApp { aumid } => r.source == Source::Xbox && r.source_id == *aumid,
            Self::BattleNet { product } => {
                if r.source != Source::BattleNet {
                    return false;
                }
                if r.source_id.eq_ignore_ascii_case(product) {
                    return true;
                }
                // Legacy URI-only WoW profiles do not encode classic/beta branches.
                // Keep them repairable, rather than silently launching the client default.
                let uid = r.source_id.to_ascii_lowercase();
                if product.eq_ignore_ascii_case("WoW")
                    && ["classic", "beta", "ptr"].iter().any(|v| uid.contains(v))
                {
                    return false;
                }
                fn code(s: &str) -> String {
                    match s.to_ascii_lowercase().as_str() {
                        "d4" => "fen".into(),
                        "d2r" => "osi".into(),
                        other => other.into(),
                    }
                }
                code(&r.source_id) == code(product)
                    || r.identities
                        .get("product_id")
                        .is_some_and(|id| code(id) == code(product))
            }
            Self::Ea { content_id } => {
                r.source == Source::Ea && r.source_id.eq_ignore_ascii_case(content_id)
            }
            Self::Rockstar { title_id } => {
                r.source == Source::Rockstar && r.source_id.eq_ignore_ascii_case(title_id)
            }
            Self::Amazon { product_id } => r.source == Source::Amazon && r.source_id == *product_id,
            Self::Emulated { .. } => r.source == Source::Emulated,
            Self::Executable { .. } => true,
        }
    }
    /// Validate on import AND immediately before launch. No command shell is involved.
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Executable {
                path,
                args,
                working_dir,
                env,
            } => {
                ensure!(
                    path.is_absolute(),
                    t!("core.executable_path_must_be_absolute")
                );
                ensure!(
                    path.extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("exe")),
                    t!("core.choose_a_windows_exe_file")
                );
                ensure!(
                    args.len() <= 128 && args.iter().all(|a| a.len() <= 8192 && !a.contains('\0')),
                    t!("core.invalid_launch_arguments")
                );
                ensure!(
                    env.len() <= 128 && env.iter().all(|(name, value)| is_variable(name, value)),
                    t!("core.invalid_variable")
                );
                ensure!(
                    working_dir.as_ref().is_none_or(|p| p.is_absolute()),
                    t!("core.working_directory_must_be_absolute")
                );
            }
            Self::Steam { app_id } => ensure!(*app_id > 0, t!("common.invalid_steam_app_id")),
            Self::Epic { app_name } => ensure!(
                !app_name.is_empty()
                    && app_name.len() <= 256
                    && app_name
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "-_:.".contains(c)),
                t!("core.invalid_epic_application_id")
            ),
            Self::WindowsApp { aumid } => ensure!(
                aumid.len() <= 512
                    && aumid.contains('!')
                    && aumid
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "!._-".contains(c)),
                t!("core.invalid_windows_appusermodelid")
            ),
            Self::Ubisoft { game_id } => ensure!(*game_id > 0, t!("core.invalid_ubisoft_game_id")),
            Self::BattleNet { product } => ensure!(
                !product.is_empty()
                    && product.len() <= 32
                    && product
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_'),
                t!("core.invalid_battle_net_product_code")
            ),
            Self::Ea { content_id } => ensure!(
                !content_id.is_empty()
                    && content_id.len() <= 256
                    && content_id
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "-_:.".contains(c)),
                t!("core.invalid_ea_content_id")
            ),
            Self::Rockstar { title_id } => ensure!(
                !title_id.is_empty()
                    && title_id.len() <= 128
                    && title_id
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "-_ :.".contains(c)),
                t!("core.invalid_rockstar_title_id")
            ),
            Self::Amazon { product_id } => ensure!(
                !product_id.is_empty()
                    && product_id.len() <= 512
                    && product_id
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "-_.:".contains(c)),
                t!("connectors.invalid_amazon_product_id")
            ),
            Self::Emulated {
                emulator,
                program,
                core,
                file,
            } => ensure!(
                program.is_absolute()
                    && file.is_absolute()
                    && emulation::Emulator::of_program(program) == Some(*emulator)
                    && (*emulator == emulation::Emulator::RetroArch) == core.is_some()
                    && core.as_ref().is_none_or(|core| core.is_absolute()
                        && core
                            .extension()
                            .is_some_and(|e| e.eq_ignore_ascii_case("dll"))),
                t!("core.the_emulator_is_not_set_up")
            ),
        }
        Ok(())
    }
}

/// What Windows takes as a variable for a program.
fn is_variable(name: &str, value: &str) -> bool {
    !name.trim().is_empty()
        && name.len() <= 256
        && value.len() <= 8192
        && !name.contains(['=', '\0', '\n'])
        && !value.contains(['\0', '\n'])
}

/// Reads variables that were typed as `NAME=value`, one on each line. The error is the line
/// that is none.
pub fn variables_of(text: &str) -> std::result::Result<Vec<(String, String)>, String> {
    (text.lines().map(str::trim))
        .filter(|line| !line.is_empty())
        .map(|line| match line.split_once('=') {
            Some((name, value)) if is_variable(name, value) => {
                Ok((name.trim().to_owned(), value.trim().to_owned()))
            }
            _ => Err(line.to_owned()),
        })
        .collect()
}

/// Transient, worker-validated usability. Never persisted as ownership evidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchAvailability {
    Ready,
    NotInstalled,
    MissingInstallation,
    MissingExecutable,
    MissingWorkingDirectory,
    MissingEmulator,
    MissingGameFile,
    /// Nothing is wrong with the game, its drive is only not connected.
    DriveAway(drives::Away),
    ClientUnavailable,
    Invalid,
}
impl LaunchAvailability {
    pub fn label(self) -> String {
        match self {
            Self::DriveAway(away) => return away.label(),
            Self::Ready => t!("common.installed_and_launchable"),
            Self::NotInstalled => t!("core.selected_store_copy_is_not_installed"),
            Self::MissingInstallation => t!("core.installation_folder_missing_repair"),
            Self::MissingExecutable => t!("core.manual_path_missing_repair_executable"),
            Self::MissingWorkingDirectory => t!("core.working_directory_missing_repair"),
            Self::MissingEmulator => t!("core.the_emulator_is_gone"),
            Self::MissingGameFile => t!("core.the_game_file_is_gone"),
            Self::ClientUnavailable => t!("core.provider_client_unavailable"),
            Self::Invalid => t!("core.launch_target_needs_repair"),
        }
        .into()
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LaunchProfile {
    pub id: String,
    pub label: String,
    pub target: LaunchTarget,
    pub preferred: bool,
    /// The person added it, so it can be changed and removed.
    #[serde(default)]
    pub own: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CatalogRecord {
    pub id: String,
    pub source: Source,
    pub source_id: String,
    pub title: String,
    pub installed: bool,
    pub owned: bool,
    pub subscription: bool,
    #[serde(default)]
    pub imported_playtime_seconds: Option<i64>,
    #[serde(default)]
    pub observations: Vec<EntitlementObservation>,
    #[serde(default)]
    pub active_owned: bool,
    #[serde(default)]
    pub installations: Vec<PathBuf>,
    #[serde(default)]
    pub identities: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EntitlementObservation {
    pub kind: String,
    pub origin: String,
    pub account_key: String,
    pub first_observed: i64,
    pub last_observed: i64,
}
impl EntitlementObservation {
    pub fn label(&self) -> &'static str {
        match self.origin.as_str() {
            "native" => t!("core.authenticated_bohca_provider"),
            "helper" => t!("core.authenticated_external_helper"),
            "provider" => t!("core.provider_observation_not_account_login"),
            "cached" => t!("core.cached_positive_unverified_may_be"),
            "manual" => t!("core.imported_snapshot_unverified_may_be"),
            _ => t!("core.historical_observation_origin"),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Game {
    pub id: String,
    pub title: String,
    pub sort_title: String,
    pub favorite: bool,
    pub tags: Vec<String>,
    pub records: Vec<CatalogRecord>,
    pub profiles: Vec<LaunchProfile>,
    pub description: String,
    pub artwork: Option<PathBuf>,
    pub thumbnail: Option<PathBuf>,
    pub observed_seconds: i64,
    /// The part of `observed_seconds` without any input.
    #[serde(default)]
    pub idle_seconds: i64,
    pub last_played: Option<i64>,
    pub title_locked: bool,
    #[serde(default)]
    pub status: Option<edits::Status>,
    /// The day the person finished it.
    #[serde(default)]
    pub finished_on: Option<activity::Day>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub assets: Vec<ArtworkAsset>,
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
    #[serde(default)]
    pub metadata_locked: Vec<String>,
    #[serde(default)]
    pub completion_times: Vec<CompletionTime>,
    /// Of the copy that is furthest.
    #[serde(default)]
    pub achievements: Option<achievements::Progress>,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum ArtworkKind {
    #[default]
    Grid,
    Hero,
    Logo,
    Icon,
}
impl ArtworkKind {
    pub const ALL: [Self; 4] = [Self::Grid, Self::Hero, Self::Logo, Self::Icon];
    pub fn key(self) -> &'static str {
        match self {
            Self::Grid => "grid",
            Self::Hero => "hero",
            Self::Logo => "logo",
            Self::Icon => "icon",
        }
    }
    /// The word for it inside a sentence.
    pub fn label(self) -> &'static str {
        match self {
            Self::Grid => t!("core.kind_cover"),
            Self::Hero => t!("core.kind_background"),
            Self::Logo => t!("core.kind_logo"),
            Self::Icon => t!("core.kind_icon"),
        }
    }
    pub fn endpoint(self) -> &'static str {
        match self {
            Self::Grid => "grids",
            Self::Hero => "heroes",
            Self::Logo => "logos",
            Self::Icon => "icons",
        }
    }
    pub fn thumbnail_size(self) -> (u32, u32) {
        match self {
            Self::Grid => (320, 480),
            Self::Hero => (960, 320),
            Self::Logo => (512, 256),
            Self::Icon => (256, 256),
        }
    }
    pub fn parse(value: &str) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|k| k.key() == value)
            .ok_or_else(|| anyhow::anyhow!(t!("core.unknown_artwork_kind")))
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ArtworkAsset {
    pub kind: ArtworkKind,
    pub path: PathBuf,
    pub thumbnail: PathBuf,
    #[serde(default)]
    pub locked: bool,
}

/// Community completion estimates. These are never BOHCA-tracked playtime and
/// are always presented with their provenance and confirmation state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompletionStyle {
    MainStory,
    MainExtra,
    Completionist,
    AllStyles,
}
impl CompletionStyle {
    pub const ALL: [Self; 4] = [
        Self::MainStory,
        Self::MainExtra,
        Self::Completionist,
        Self::AllStyles,
    ];
    pub fn key(self) -> &'static str {
        match self {
            Self::MainStory => "main_story",
            Self::MainExtra => "main_extra",
            Self::Completionist => "completionist",
            Self::AllStyles => "all_styles",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::MainStory => t!("core.main_story"),
            Self::MainExtra => t!("core.main_extras"),
            Self::Completionist => t!("core.completionist"),
            Self::AllStyles => t!("core.all_styles"),
        }
    }
    pub fn parse(value: &str) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|s| s.key() == value)
            .ok_or_else(|| anyhow::anyhow!(t!("core.unknown_completion_style")))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompletionTime {
    pub style: CompletionStyle,
    pub seconds: i64,
    /// `hltb` (downloaded community estimate), `manual` (user entry) or
    /// `import` (carried from another library). Never fabricated.
    pub source: String,
    #[serde(default)]
    pub source_url: Option<String>,
    /// `confirmed`, `manual` or `unverified`.
    pub confidence: String,
    pub provided_by: String,
    pub updated_at: i64,
}
impl CompletionTime {
    pub fn hours(&self) -> f64 {
        self.seconds as f64 / 3600.
    }
    pub fn origin_label(&self) -> &'static str {
        match self.source.as_str() {
            "hltb" if self.confidence == "confirmed" => t!("core.howlongtobeat_selected_match"),
            "hltb" => t!("core.howlongtobeat_suggested_match"),
            "import" => t!("core.imported_estimate"),
            _ => t!("core.your_manual_estimate"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum FrameRate {
    Fps60,
    #[default]
    Fps120,
    Fps144,
    Fps240,
}
impl FrameRate {
    pub const ALL: [Self; 4] = [Self::Fps60, Self::Fps120, Self::Fps144, Self::Fps240];
    pub fn fps(self) -> u32 {
        match self {
            Self::Fps60 => 60,
            Self::Fps120 => 120,
            Self::Fps144 => 144,
            Self::Fps240 => 240,
        }
    }
    pub fn parse(value: &str) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|v| v.fps().to_string() == value)
            .ok_or_else(|| anyhow::anyhow!(t!("core.choose_60_120_144_or_240")))
    }
    pub fn interval(self) -> std::time::Duration {
        std::time::Duration::from_secs_f64(1.0 / self.fps() as f64)
    }
}
impl Game {
    pub fn needs_information(&self) -> bool {
        (self.description.trim().is_empty()
            && !self
                .metadata_locked
                .iter()
                .any(|field| field == "description"))
            || ["genres", "developers", "publishers", "release_date"]
                .into_iter()
                .any(|key| {
                    !self.metadata_locked.iter().any(|locked| locked == key)
                        && self
                            .metadata
                            .get(key)
                            .is_none_or(|value| value.trim().is_empty())
                })
    }
    /// User scores and media links do not substitute for provider game details.
    pub fn has_structured_information(&self) -> bool {
        self.metadata.iter().any(|(key, value)| {
            !matches!(key.as_str(), "user_rating" | "trailer_url")
                && !facts::FACT_FIELDS.contains(&key.as_str())
                && !value.trim().is_empty()
        })
    }

    pub fn launchable(&self, profile: &LaunchProfile) -> bool {
        if profile.target.validate().is_err() {
            return false;
        }
        if matches!(profile.target, LaunchTarget::BattleNet { .. })
            && self
                .records
                .iter()
                .filter(|r| r.installed && profile.target.matches_record(r))
                .count()
                > 1
        {
            return false;
        }
        matches!(profile.target, LaunchTarget::Executable { .. })
            || self
                .records
                .iter()
                .any(|r| r.installed && profile.target.matches_record(r))
    }

    pub fn has_launch_profile(&self) -> bool {
        self.profiles.iter().any(|p| self.launchable(p))
    }
    pub fn installed(&self) -> bool {
        self.records.iter().any(|r| r.installed)
    }
    /// Title and tags, for searching the library.
    pub fn search_key(&self) -> search::SearchKey {
        search::SearchKey::new(&format!("{} {}", self.title, self.tags.join(" ")))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiscoveredGame {
    #[serde(default)]
    pub identities: BTreeMap<String, String>,
    pub source_id: String,
    pub title: String,
    pub install_path: Option<PathBuf>,
    pub executable: Option<PathBuf>,
    pub launch: Option<LaunchTarget>,
    pub owned: bool,
    pub subscription: bool,
    pub imported_playtime_seconds: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub source: Source,
    pub scope: SnapshotScope,
    pub games: Vec<DiscoveredGame>,
    pub complete: bool,
    pub warnings: Vec<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnapshotScope {
    Local,
    Account,
    CachedAccount,
    ImportedAccount,
}

#[derive(Clone, Debug)]
pub struct ManualAccountInventory {
    pub snapshot: Snapshot,
    pub identities: BTreeMap<String, BTreeMap<String, String>>,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum AccountState {
    #[default]
    NotConnected,
    Connecting,
    Connected,
    Refreshing,
    Expired,
    #[serde(alias = "HelperMissing")]
    NeedsUserAction,
    TemporarilyUnavailable,
    AuthenticatedLimited,
    Unsupported,
}
#[derive(Clone, Debug)]
pub struct StoreAccount {
    pub source: Source,
    pub account_key: String,
    pub label: String,
    pub state: AccountState,
    pub last_sync: Option<i64>,
    pub mode: ConnectionMode,
    pub identity_kind: String,
    pub verified_at: Option<i64>,
    pub complete: bool,
    pub error: Option<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionStatus {
    Checking,
    Active,
    NeedsLogin,
    Unavailable,
    Unchecked,
    Offline,
}
#[derive(Clone, Debug)]
pub struct ConnectionHealth {
    pub id: String,
    pub source: Option<Source>,
    pub label: String,
    pub status: ConnectionStatus,
    pub message: String,
    pub checked_at: i64,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionMode {
    #[default]
    Manual,
    SteamApi,
    Legendary,
    GogWeb,
    EpicNative,
    AmazonNative,
    XboxStore,
    ItchApi,
}
impl ConnectionMode {
    pub fn key(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::SteamApi => "steam_api",
            Self::Legendary => "legendary",
            Self::GogWeb => "gog_web",
            Self::EpicNative => "epic_native",
            Self::AmazonNative => "amazon_native",
            Self::XboxStore => "xbox_store",
            Self::ItchApi => "itch_api",
        }
    }
    pub fn valid_inventory_key(self, source: Source, key: &str) -> bool {
        let expected = match self {
            Self::AmazonNative => Source::Amazon,
            Self::XboxStore => Source::Xbox,
            Self::ItchApi => Source::Itch,
            _ => return false,
        };
        source == expected
            && key
                .strip_prefix(&format!("{}:", source.key()))
                .is_some_and(|id| {
                    !id.is_empty()
                        && id.len() <= 128
                        && id
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
                })
    }
}
#[derive(Clone, Debug)]
pub struct ConnectedInventory {
    pub inventory: ManualAccountInventory,
    pub account_key: String,
    pub label: String,
    pub mode: ConnectionMode,
    pub identity_kind: String,
    pub pages: usize,
    pub complete: bool,
}
#[derive(Clone, Debug)]
pub struct AccountProgress {
    pub source: Source,
    pub state: AccountState,
    pub message: String,
}
/// Verified provider identity, deliberately carrying no ownership or token data.
pub struct NativeAccountIdentity {
    pub id: String,
    pub label: String,
}
#[derive(Debug, Clone, Copy)]
pub enum AccountFailure {
    Cancelled,
    Expired,
    Unavailable,
    InvalidData,
    LibraryUnavailable,
}
impl std::fmt::Display for AccountFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Cancelled => t!("core.account_operation_cancelled_previous"),
            Self::Expired => t!("core.account_session_is_not_verified_or"),
            Self::Unavailable => t!("core.account_service_unavailable_or_timed"),
            Self::InvalidData => {
                t!("core.account_inventory_schema_completeness")
            }
            Self::LibraryUnavailable => {
                t!("core.authenticated_but_library_access")
            }
        })
    }
}
impl std::error::Error for AccountFailure {}

#[derive(Clone, Copy, Debug)]
pub struct AccountCapabilities {
    pub live_owned: bool,
    pub cached: bool,
    pub manual_import: bool,
    pub login: bool,
    pub limitation: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct Capabilities {
    pub local: bool,
    pub owned: bool,
    pub subscription: bool,
    pub launch: bool,
    pub metadata: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct SourceState {
    pub source: String,
    pub last_success: Option<i64>,
    pub state: String,
    pub error: Option<String>,
    pub records: usize,
    pub last_local: Option<i64>,
    pub last_account: Option<i64>,
    pub last_cached_account: Option<i64>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum Preset {
    #[default]
    All,
    Installed,
    NotInstalled,
    Unplayed,
    Recent,
    Favorites,
    Duplicates,
    MissingArtwork,
    SteamOwned,
    EpicOwned,
    GogOwned,
    AmazonOwned,
    XboxOwned,
    UbisoftLibrary,
    BattleNetLibrary,
    ItchOwned,
    EaLibrary,
    RockstarLibrary,
    AmazonCached,
    OwnedUninstalled,
    Subscription,
    FamilyShared,
    DuplicateCandidates,
    ReadyToPlay,
    QuickBites,
    EpicJourneys,
    Playing,
    Backlog,
    Completed,
    Dropped,
    /// Kept apart from the games, so no other view shows them.
    Extras,
}
impl Preset {
    pub const ALL: [Self; 31] = [
        Self::All,
        Self::Installed,
        Self::NotInstalled,
        Self::Unplayed,
        Self::Recent,
        Self::Favorites,
        Self::Duplicates,
        Self::MissingArtwork,
        Self::SteamOwned,
        Self::EpicOwned,
        Self::GogOwned,
        Self::AmazonOwned,
        Self::XboxOwned,
        Self::UbisoftLibrary,
        Self::BattleNetLibrary,
        Self::ItchOwned,
        Self::EaLibrary,
        Self::RockstarLibrary,
        Self::AmazonCached,
        Self::OwnedUninstalled,
        Self::Subscription,
        Self::FamilyShared,
        Self::DuplicateCandidates,
        Self::ReadyToPlay,
        Self::QuickBites,
        Self::EpicJourneys,
        Self::Playing,
        Self::Backlog,
        Self::Completed,
        Self::Dropped,
        Self::Extras,
    ];
    /// The games with this status.
    pub fn of_status(status: edits::Status) -> Self {
        match status {
            edits::Status::Playing => Self::Playing,
            edits::Status::Backlog => Self::Backlog,
            edits::Status::Completed => Self::Completed,
            edits::Status::Dropped => Self::Dropped,
        }
    }
    pub fn status(self) -> Option<edits::Status> {
        edits::Status::ALL
            .into_iter()
            .find(|status| Self::of_status(*status) == self)
    }
    pub fn label(self) -> &'static str {
        i18n::text(self.label_key())
    }
    /// The name of its text; a store's own name stands for itself.
    pub fn label_key(self) -> &'static str {
        match self {
            Self::All => "core.all_games",
            Self::Installed => "common.installed",
            Self::NotInstalled => "common.not_installed",
            Self::Unplayed => "common.unplayed",
            Self::Recent => "common.recently_played",
            Self::Favorites => "common.favorites",
            Self::Duplicates => "core.multiple_copies",
            Self::MissingArtwork => "common.missing_artwork",
            Self::SteamOwned => "core.steam_library",
            Self::EpicOwned => "core.epic_library",
            Self::GogOwned => "core.gog_library",
            Self::AmazonOwned => "core.amazon_library",
            Self::XboxOwned => "core.xbox_owned_games",
            Self::UbisoftLibrary => "Ubisoft Connect",
            Self::BattleNetLibrary => "Battle.net",
            Self::ItchOwned => "core.itch_io_library",
            Self::EaLibrary => "EA App",
            Self::RockstarLibrary => "Rockstar Games",
            Self::AmazonCached => "core.amazon_cached_games",
            Self::OwnedUninstalled => "common.owned_but_not_installed",
            Self::Subscription => "core.game_pass_access",
            Self::FamilyShared => "family.title",
            Self::DuplicateCandidates => "core.duplicate_candidates",
            Self::ReadyToPlay => "core.ready_to_play_installed_backlog",
            Self::QuickBites => "core.quick_bites_5_hours",
            Self::EpicJourneys => "core.epic_journeys_30_hours",
            Self::Playing => edits::Status::Playing.label_key(),
            Self::Backlog => edits::Status::Backlog.label_key(),
            Self::Completed => edits::Status::Completed.label_key(),
            Self::Dropped => edits::Status::Dropped.label_key(),
            Self::Extras => "core.not_games",
        }
    }
    pub fn accepts(self, g: &Game) -> bool {
        match self {
            Self::All => true,
            Self::Installed => g.installed(),
            Self::NotInstalled => !g.installed(),
            Self::Unplayed => {
                g.last_played.is_none()
                    && !g
                        .records
                        .iter()
                        .any(|r| r.imported_playtime_seconds.is_some_and(|v| v > 0))
            }
            Self::ReadyToPlay => {
                g.installed()
                    && !g.status.is_some_and(edits::Status::is_over)
                    && g.last_played.is_none()
                    && !g
                        .records
                        .iter()
                        .any(|r| r.imported_playtime_seconds.is_some_and(|v| v > 0))
            }
            Self::QuickBites => g.completion_times.iter().any(|t| {
                t.style == CompletionStyle::MainStory && t.seconds > 0 && t.seconds <= 5 * 3600
            }),
            Self::EpicJourneys => g
                .completion_times
                .iter()
                .any(|t| t.style == CompletionStyle::MainStory && t.seconds >= 30 * 3600),
            Self::Recent => g.last_played.is_some(),
            Self::Favorites => g.favorite,
            Self::Duplicates => g.records.len() > 1,
            Self::MissingArtwork => g.artwork.is_none(),
            Self::SteamOwned => g
                .records
                .iter()
                .any(|r| r.source == Source::Steam && r.active_owned),
            Self::EpicOwned => g
                .records
                .iter()
                .any(|r| r.source == Source::Epic && r.active_owned),
            Self::GogOwned => g
                .records
                .iter()
                .any(|r| r.source == Source::Gog && r.active_owned),
            Self::AmazonCached => g.records.iter().any(|r| {
                r.source == Source::Amazon && r.observations.iter().any(|o| o.origin == "cached")
            }),
            Self::AmazonOwned => g
                .records
                .iter()
                .any(|r| r.source == Source::Amazon && r.active_owned),
            Self::XboxOwned => g
                .records
                .iter()
                .any(|r| r.source == Source::Xbox && r.active_owned),
            Self::UbisoftLibrary => g.records.iter().any(|r| r.source == Source::Ubisoft),
            Self::BattleNetLibrary => g.records.iter().any(|r| r.source == Source::BattleNet),
            Self::ItchOwned => g
                .records
                .iter()
                .any(|r| r.source == Source::Itch && (r.active_owned || r.installed)),
            Self::EaLibrary => g.records.iter().any(|r| r.source == Source::Ea),
            Self::RockstarLibrary => g.records.iter().any(|r| r.source == Source::Rockstar),
            Self::OwnedUninstalled => !g.installed() && g.records.iter().any(|r| r.active_owned),
            Self::Subscription => g.records.iter().any(|r| r.subscription),
            Self::FamilyShared => g.records.iter().any(CatalogRecord::is_shared),
            Self::Playing | Self::Backlog | Self::Completed | Self::Dropped => {
                g.status == self.status()
            }
            // UI intersects with its already computed indexed candidate set.
            Self::DuplicateCandidates => true,
            Self::Extras => g.is_extra(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct SavedFilter {
    pub name: String,
    pub query: String,
    pub preset: Preset,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
    System,
}
impl ThemeMode {
    pub const ALL: [Self; 3] = [Self::Dark, Self::Light, Self::System];
    pub fn label(self) -> &'static str {
        match self {
            Self::Dark => t!("core.dark"),
            Self::Light => t!("core.light"),
            Self::System => t!("core.system"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemePalette {
    #[default]
    Default,
    OledBlack,
    Emerald,
    Crimson,
    Amethyst,
    NordicFrost,
    CleanPorcelain,
    WarmSepia,
    SystemAdaptive,
}
impl ThemePalette {
    pub const ALL: [Self; 9] = [
        Self::Default,
        Self::OledBlack,
        Self::Emerald,
        Self::Crimson,
        Self::Amethyst,
        Self::NordicFrost,
        Self::CleanPorcelain,
        Self::WarmSepia,
        Self::SystemAdaptive,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Default => t!("core.midnight_slate_default"),
            Self::OledBlack => t!("core.oled_pure_black"),
            Self::Emerald => t!("core.cyberpunk_emerald"),
            Self::Crimson => t!("core.ruby_crimson"),
            Self::Amethyst => t!("core.amethyst_violet"),
            Self::NordicFrost => t!("core.nordic_frost"),
            Self::CleanPorcelain => t!("core.clean_porcelain"),
            Self::WarmSepia => t!("core.warm_parchment"),
            Self::SystemAdaptive => t!("core.system_harmonized"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum GameAmbienceMode {
    Off,
    #[default]
    Subtle,
    Vibrant,
}
impl GameAmbienceMode {
    pub const ALL: [Self; 3] = [Self::Off, Self::Subtle, Self::Vibrant];
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => t!("core.off"),
            Self::Subtle => t!("core.subtle"),
            Self::Vibrant => t!("core.vibrant"),
        }
    }
    pub fn intensity(self) -> f32 {
        match self {
            Self::Off => 0.0,
            Self::Subtle => 0.55,
            Self::Vibrant => 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TrailerAutoplayMode {
    #[default]
    Off,
    Hover,
    MutedAutoplay,
}
impl TrailerAutoplayMode {
    pub const ALL: [Self; 3] = [Self::Off, Self::Hover, Self::MutedAutoplay];
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => t!("core.off"),
            Self::Hover => t!("core.on_hover"),
            Self::MutedAutoplay => t!("core.muted_autoplay"),
        }
    }
}

/// What BOHCA keeps of the moment in which an achievement is unlocked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Moment {
    #[default]
    Nothing,
    Picture,
    /// A picture where no clips are recorded.
    Clip,
}
impl Moment {
    pub const ALL: [Self; 3] = [Self::Nothing, Self::Picture, Self::Clip];
    pub fn label(self) -> &'static str {
        match self {
            Self::Nothing => t!("core.off"),
            Self::Picture => t!("moments.picture"),
            Self::Clip => t!("moments.clip"),
        }
    }
}

/// What BOHCA does when a controller is switched on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum OnController {
    Nothing,
    /// Offers couch mode, if BOHCA is in front.
    #[default]
    Offer,
    Open,
}
impl OnController {
    pub const ALL: [Self; 3] = [Self::Nothing, Self::Offer, Self::Open];
    pub fn label(self) -> &'static str {
        match self {
            Self::Nothing => t!("core.off"),
            Self::Offer => t!("couch.offer_it"),
            Self::Open => t!("couch.open_it"),
        }
    }
}

/// For what Windows also has a switch: follow that one, or decide for BOHCA alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Assist {
    #[default]
    System,
    On,
    Off,
}
impl Assist {
    pub const ALL: [Self; 3] = [Self::System, Self::On, Self::Off];
    pub fn label(self) -> &'static str {
        match self {
            Self::System => t!("core.same_as_windows"),
            Self::On => t!("core.on"),
            Self::Off => t!("core.off"),
        }
    }
    pub fn resolve(self, windows: bool) -> bool {
        match self {
            Self::System => windows,
            Self::On => true,
            Self::Off => false,
        }
    }
}

/// How large everything in the window is drawn, on top of the monitor's own scaling.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum InterfaceSize {
    #[default]
    System,
    Normal,
    Large,
    Larger,
    Largest,
}
impl InterfaceSize {
    pub const ALL: [Self; 5] = [
        Self::System,
        Self::Normal,
        Self::Large,
        Self::Larger,
        Self::Largest,
    ];
    /// `windows` is the text size set in Windows, in percent.
    pub fn percent(self, windows: u32) -> u32 {
        match self {
            Self::System => windows.clamp(100, 150),
            Self::Normal => 100,
            Self::Large => 115,
            Self::Larger => 130,
            Self::Largest => 150,
        }
    }
}

/// Shortcut that opens the panel over a running game.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum OverlayHotkey {
    #[default]
    ShiftF9,
    AltShiftB,
    CtrlShiftB,
    ShiftF8,
    ShiftF7,
    ShiftF6,
    AltShiftC,
    CtrlShiftC,
}
impl OverlayHotkey {
    /// For the in-game panel.
    pub const PANEL: [Self; 4] = [
        Self::ShiftF9,
        Self::AltShiftB,
        Self::CtrlShiftB,
        Self::ShiftF8,
    ];
    /// For clips. None of them is one of the panel's.
    pub const CLIP: [Self; 4] = [
        Self::ShiftF7,
        Self::ShiftF6,
        Self::AltShiftC,
        Self::CtrlShiftC,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::ShiftF9 => "Shift+F9",
            Self::AltShiftB => "Alt+Shift+B",
            Self::CtrlShiftB => "Ctrl+Shift+B",
            Self::ShiftF8 => "Shift+F8",
            Self::ShiftF7 => "Shift+F7",
            Self::ShiftF6 => "Shift+F6",
            Self::AltShiftC => "Alt+Shift+C",
            Self::CtrlShiftC => "Ctrl+Shift+C",
        }
    }
}

/// Supported local audio formats for per-game couch mode music.
pub const MUSIC_EXTENSIONS: &[&str] = &["mp3", "wav", "flac", "m4a", "aac", "wma", "ogg"];

/// Checks whether a path is an absolute path with a supported local audio extension.
pub fn is_supported_music_file(path: &std::path::Path) -> bool {
    path.is_absolute()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| {
                MUSIC_EXTENSIONS
                    .iter()
                    .any(|allowed| ext.eq_ignore_ascii_case(allowed))
            })
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub sidebar_collapsed: bool,
    pub setup_step: usize,
    pub setup_complete: bool,
    pub store_market: String,
    pub language: i18n::LanguageChoice,
    pub dark_mode: bool,
    pub theme_mode: ThemeMode,
    pub theme_palette: ThemePalette,
    pub game_ambience: GameAmbienceMode,
    pub trailer_autoplay: TrailerAutoplayMode,
    pub interface_size: InterfaceSize,
    pub high_contrast: Assist,
    pub reduce_motion: Assist,
    /// Open couch mode when BOHCA starts.
    pub couch_at_start: bool,
    /// What a controller that is switched on does.
    pub couch_on_controller: OnController,
    /// The Xbox or PlayStation button brings up couch mode, also from beside the clock.
    pub couch_button: bool,
    pub couch_sounds: bool,
    /// Covers that move, in couch mode and never on battery.
    pub animated_covers: bool,
    /// Play muted trailers behind the chosen game in couch mode.
    pub couch_trailers: bool,
    /// Play custom per-game music in couch mode.
    pub couch_music: bool,
    /// Local audio file path chosen per game id for couch mode.
    pub game_music: BTreeMap<String, PathBuf>,
    /// Custom fields defined by the user for games in the library.
    pub custom_fields: Vec<CustomFieldDef>,
    /// Open BOHCA's own panel over windowed or borderless games.
    pub game_overlay: bool,
    pub overlay_hotkey: OverlayHotkey,
    /// What the panel leaves out.
    pub panel_hides: Vec<panel::PanelPart>,
    /// What a controller does while a game runs.
    pub pad_keys: panel::PadKeys,
    /// How many games the person wants to finish every year; 0 for no goal.
    pub games_a_year: u32,
    /// Keep the newest moments of a running game for clips.
    pub game_clips: bool,
    /// How long a clip is.
    pub clip_seconds: u32,
    pub clip_hotkey: OverlayHotkey,
    pub achievement_moment: Moment,
    /// Measure how smoothly games run.
    pub measure_frames: bool,
    pub grid: bool,
    pub library_sort: listing::SortBy,
    pub library_sort_ascending: bool,
    /// Tabs and collections with an order of their own, by [`listing::view`].
    pub library_sorts: BTreeMap<String, listing::Order>,
    /// The columns of the list view, in their order.
    pub list_columns: Vec<listing::Column>,
    pub steam_roots: Vec<PathBuf>,
    /// Folders with the person's own console games.
    pub rom_folders: Vec<emulation::RomFolder>,
    /// Emulators that BOHCA does not find by itself.
    pub emulator_programs: Vec<PathBuf>,
    /// How to play a platform, if not in the usual way: its key and that of the way.
    pub emulator_ways: BTreeMap<String, String>,
    /// Where BOHCA installs games; nothing means its suggestion.
    pub games_folder: Option<PathBuf>,
    /// At most this many MB a second; 0 is as fast as possible.
    pub download_limit: u32,
    /// Fetch games only from one hour of the day to another.
    pub download_hours: Option<(u8, u8)>,
    /// Keep the installers of a store after installing.
    pub keep_installers: bool,
    pub sync_on_start: bool,
    /// Count playtime of library games that were not started from BOHCA.
    pub track_outside_games: bool,
    /// Closing the window keeps BOHCA running beside the clock.
    pub close_to_tray: bool,
    pub check_connections_on_start: bool,
    /// Look for a newer BOHCA once a day.
    pub check_for_updates: bool,
    /// Look for newer versions of the games that BOHCA installed, once a day.
    pub check_game_updates: bool,
    /// A short look at the drive, updates and the controller before a game starts.
    pub look_before_start: bool,
    /// Programs that are opened together with games.
    pub companions: Vec<companions::Companion>,
    /// Tell how long it was and what was unlocked once a game is over.
    pub sum_up_after_game: bool,
    /// Come to the front when a game that was started here is closed.
    pub front_after_game: bool,
    /// Back up a game's saves automatically after playing.
    pub auto_save_backups: bool,
    /// Also while a game runs, after so many minutes; 0 is never.
    pub save_backup_minutes: u32,
    /// Maximum number of automatic save backups kept per game.
    pub max_auto_save_backups: usize,
    /// Copy the library itself once a day and keep the last ones.
    pub library_backups: bool,
    pub automatic_metadata: bool,
    pub automatic_hltb: bool,
    /// Show news of the games on the home page.
    pub news: bool,
    /// Ask Steam who of the friends is there, and show it on the home page.
    pub friends: bool,
    /// The same at the others, through the sign-in of the library.
    pub xbox_friends: bool,
    pub epic_friends: bool,
    pub gog_friends: bool,
    /// Tell the Discord program on this PC which game runs.
    pub discord: bool,
    /// Bring the wish list at Steam into the one here.
    pub steam_wishes: bool,
    /// Show what Amazon Prime gives its members.
    pub prime_gifts: bool,
    /// Two letters, for prices. Empty means the country that Windows is set to.
    pub price_country: String,
    pub hide_lower_priority_duplicates: bool,
    pub steam_id: String,
    /// The name at RetroAchievements.
    pub retro_name: String,
    pub itch_client_id: String,
    pub saved_filters: Vec<SavedFilter>,
    pub smart_collections: Vec<collections::SmartCollection>,
    pub frame_rate: FrameRate,
    pub jobs_paused: bool,
    pub cache_limit_mib: u64,
    pub offline: bool,
    /// What the bell leaves out.
    pub muted: Vec<notices::NoticeKind>,
    /// What the screen is like while a game runs, by the game's id.
    pub game_screens: BTreeMap<String, game_screen::GameScreen>,
    /// Keep news for the end while a game runs.
    pub quiet_in_game: bool,
    /// How the games of a library are put together.
    pub library_group: listing::GroupBy,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            sidebar_collapsed: false,
            setup_step: 0,
            setup_complete: false,
            store_market: "US".into(),
            language: i18n::LanguageChoice::System,
            dark_mode: true,
            theme_mode: ThemeMode::Dark,
            theme_palette: ThemePalette::Default,
            game_ambience: GameAmbienceMode::default(),
            trailer_autoplay: TrailerAutoplayMode::default(),
            interface_size: InterfaceSize::default(),
            high_contrast: Assist::default(),
            reduce_motion: Assist::default(),
            couch_at_start: false,
            couch_on_controller: OnController::default(),
            couch_button: false,
            couch_sounds: true,
            animated_covers: true,
            couch_trailers: true,
            couch_music: true,
            game_music: BTreeMap::new(),
            custom_fields: vec![],
            game_overlay: true,
            overlay_hotkey: OverlayHotkey::default(),
            panel_hides: vec![],
            pad_keys: panel::PadKeys::default(),
            games_a_year: 0,
            game_clips: false,
            clip_seconds: 30,
            achievement_moment: Moment::Nothing,
            measure_frames: false,
            clip_hotkey: OverlayHotkey::ShiftF7,
            grid: true,
            library_sort: listing::SortBy::Title,
            library_sort_ascending: true,
            library_sorts: BTreeMap::new(),
            list_columns: listing::Column::USUAL.to_vec(),
            steam_roots: vec![],
            rom_folders: vec![],
            emulator_programs: vec![],
            emulator_ways: BTreeMap::new(),
            games_folder: None,
            download_limit: 0,
            download_hours: None,
            keep_installers: false,
            sync_on_start: false,
            track_outside_games: true,
            close_to_tray: true,
            check_connections_on_start: true,
            check_for_updates: true,
            check_game_updates: true,
            look_before_start: true,
            companions: vec![],
            sum_up_after_game: true,
            front_after_game: false,
            auto_save_backups: true,
            save_backup_minutes: 0,
            max_auto_save_backups: 5,
            library_backups: true,
            automatic_metadata: true,
            automatic_hltb: true,
            news: true,
            friends: false,
            xbox_friends: false,
            epic_friends: false,
            gog_friends: false,
            discord: false,
            hide_lower_priority_duplicates: true,
            steam_wishes: false,
            prime_gifts: false,
            price_country: String::new(),
            steam_id: String::new(),
            retro_name: String::new(),
            itch_client_id: String::new(),
            saved_filters: vec![],
            smart_collections: vec![],
            frame_rate: FrameRate::default(),
            jobs_paused: false,
            cache_limit_mib: 1024,
            offline: false,
            muted: vec![],
            game_screens: BTreeMap::new(),
            quiet_in_game: true,
            library_group: listing::GroupBy::default(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Finding {
    pub id: String,
    pub game_id: Option<String>,
    pub source: Option<String>,
    pub category: String,
    pub severity: String,
    pub reason: String,
    /// The name of the text that says how to repair it.
    pub repair: &'static str,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Job {
    pub id: i64,
    pub game_id: String,
    pub provider: String,
    pub state: String,
    pub attempts: i64,
    pub error: Option<String>,
    pub available_at: i64,
    pub asset_kind: ArtworkKind,
    pub generation: i64,
    pub selected_url: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SyncRun {
    pub id: i64,
    pub source: String,
    pub started: i64,
    pub finished: Option<i64>,
    pub state: String,
    pub added: i64,
    pub changed: i64,
    pub unavailable: i64,
    pub error: Option<String>,
    pub scope: String,
    pub unchanged: i64,
    pub count_version: i64,
}

#[derive(Clone, Debug)]
pub struct SyncFieldChange {
    pub catalog_id: String,
    pub source_id: String,
    pub title: String,
    pub kind: String,
    pub field: String,
    pub previous: Option<String>,
    pub current: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ArtworkCandidate {
    pub id: i64,
    pub url: String,
    pub thumbnail: String,
    pub label: String,
    pub kind: String,
}

#[derive(Clone, Debug, Default)]
pub struct MetadataResult {
    pub provider: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub external_id: Option<String>,
    pub artwork: Option<(PathBuf, PathBuf, String)>,
    pub fields: BTreeMap<String, String>,
}

pub const CUSTOM_FIELD_PREFIX: &str = "custom.";

/// A user-defined metadata field shown on games and usable in filters and smart collections.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomFieldDef {
    pub key: String,
    pub label: String,
}

/// Validates a stored override key for a custom field (`custom.<slug>`).
pub fn is_custom_field(field: &str) -> bool {
    let Some(slug) = field.strip_prefix(CUSTOM_FIELD_PREFIX) else {
        return false;
    };
    !slug.is_empty()
        && slug.len() <= 64
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// Builds a normalized ASCII slug from a user-entered custom field label.
pub fn custom_field_slug(label: &str) -> String {
    let mut out = String::new();
    let mut prev_underscore = true;
    for ch in label.chars().flat_map(char::to_lowercase) {
        let mapped = match ch {
            'ç' => Some('c'),
            'ğ' => Some('g'),
            'ı' => Some('i'),
            'ö' => Some('o'),
            'ş' => Some('s'),
            'ü' => Some('u'),
            c if c.is_ascii_lowercase() || c.is_ascii_digit() => Some(c),
            _ => None,
        };
        if let Some(c) = mapped {
            out.push(c);
            prev_underscore = false;
        } else if !prev_underscore {
            out.push('_');
            prev_underscore = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    if out.len() > 48 {
        out[..48].trim_end_matches('_').to_owned()
    } else {
        out
    }
}

pub fn custom_field_storage_key(key: &str) -> String {
    format!("{CUSTOM_FIELD_PREFIX}{key}")
}

impl Game {
    /// Returns the non-empty value of a user-defined custom field, if set.
    pub fn custom_field(&self, key: &str) -> Option<&str> {
        let storage_key = custom_field_storage_key(key);
        self.metadata
            .get(&storage_key)
            .map(String::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
    }
}

pub const METADATA_FIELDS: [&str; 8] = [
    "genres",
    "platforms",
    "developers",
    "publishers",
    "release_date",
    "rating",
    "user_rating",
    "trailer_url",
];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn variables_are_read_from_lines_and_old_profiles_have_none() -> Result<()> {
        assert_eq!(
            variables_of(" A=1\n\nPATH_TO = C:\\x=y \r\nEMPTY="),
            Ok(vec![
                ("A".into(), "1".into()),
                ("PATH_TO".into(), "C:\\x=y".into()),
                ("EMPTY".into(), String::new()),
            ])
        );
        assert_eq!(variables_of("A=1\nnothing"), Err("nothing".into()));
        assert_eq!(variables_of("=1"), Err("=1".into()));
        let old = r#"{"kind":"executable","path":"C:\\a.exe","args":[],"working_dir":null}"#;
        let mut target: LaunchTarget = serde_json::from_str(old)?;
        assert_eq!(serde_json::to_string(&target)?, old);
        target.validate()?;
        if let LaunchTarget::Executable { env, .. } = &mut target {
            env.push(("A=B".into(), "1".into()));
        }
        assert!(target.validate().is_err());
        Ok(())
    }
    #[test]
    fn untrusted_protocol_ids_are_rejected() {
        assert!(
            LaunchTarget::Epic {
                app_name: "id?exec=bad".into()
            }
            .validate()
            .is_err()
        );
        assert!(
            LaunchTarget::WindowsApp {
                aumid: "bad !app".into()
            }
            .validate()
            .is_err()
        );
        assert!(LaunchTarget::Steam { app_id: 0 }.validate().is_err());
        assert!(LaunchTarget::Ubisoft { game_id: 0 }.validate().is_err());
        assert!(LaunchTarget::Ubisoft { game_id: 5172 }.validate().is_ok());
        assert!(
            LaunchTarget::BattleNet {
                product: "Pro;bad".into()
            }
            .validate()
            .is_err()
        );
        assert!(
            LaunchTarget::BattleNet {
                product: "Fen".into()
            }
            .validate()
            .is_ok()
        );
    }

    #[test]
    fn clips_are_off_until_wanted_and_have_keys_of_their_own() -> Result<(), serde_json::Error> {
        // Settings from before there were clips.
        let settings: Settings = serde_json::from_str("{}")?;
        assert!(!settings.game_clips);
        assert!(OverlayHotkey::CLIP.contains(&settings.clip_hotkey));
        assert!(OverlayHotkey::PANEL.contains(&settings.overlay_hotkey));
        assert!(
            OverlayHotkey::CLIP
                .iter()
                .all(|key| !OverlayHotkey::PANEL.contains(key))
        );
        Ok(())
    }

    #[test]
    fn music_file_validation_accepts_absolute_audio_only() {
        assert!(is_supported_music_file(std::path::Path::new(
            r"C:\Music\theme.mp3"
        )));
        assert!(is_supported_music_file(std::path::Path::new(
            r"D:\OST\Track.FLAC"
        )));
        assert!(is_supported_music_file(std::path::Path::new(
            r"D:\OST\Loop.ogg"
        )));
        assert!(!is_supported_music_file(std::path::Path::new("theme.mp3")));
        assert!(!is_supported_music_file(std::path::Path::new(
            r"C:\Music\run.exe"
        )));
        assert!(!is_supported_music_file(std::path::Path::new(
            r"C:\Music\notes.txt"
        )));
    }

    #[test]
    fn custom_field_slug_and_validation_work() {
        assert_eq!(custom_field_slug("Price Paid"), "price_paid");
        assert_eq!(custom_field_slug("Ödenen fiyat"), "odenen_fiyat");
        assert_eq!(custom_field_slug("Sürüm"), "surum");
        assert_eq!(custom_field_slug("  Engine / API! "), "engine_api");
        assert_eq!(custom_field_slug("!!!"), "");
        let key = custom_field_storage_key("price_paid");
        assert_eq!(key, "custom.price_paid");
        assert!(is_custom_field(&key));
        assert!(!is_custom_field("custom."));
        assert!(!is_custom_field("custom.Bad-Key"));
        assert!(!is_custom_field("genres"));

        let mut game = Game::default();
        game.metadata
            .insert("custom.engine".into(), " Unreal 5 ".into());
        game.metadata.insert("custom.edition".into(), "   ".into());
        assert_eq!(game.custom_field("engine"), Some("Unreal 5"));
        assert_eq!(game.custom_field("edition"), None);
        assert_eq!(game.custom_field("missing"), None);
    }
}
