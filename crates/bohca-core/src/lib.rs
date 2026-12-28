//! UI-independent library contracts. Source identity is never inferred from title alone.
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};
pub use uuid::Uuid;
pub mod display;
pub mod identity;
pub mod playnite;
pub mod saves;
pub mod search;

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
}
impl Source {
    pub const ALL: [Self; 11] = [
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
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Manual => "Manual",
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
            .ok_or_else(|| anyhow::anyhow!("Unknown source: {value}"))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LaunchTarget {
    Executable {
        path: PathBuf,
        args: Vec<String>,
        working_dir: Option<PathBuf>,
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
}
/// Keep legacy imported profile codes while handing the current product code to Battle.net.
pub fn battlenet_uri_product(product: &str) -> &str {
    if product.eq_ignore_ascii_case("D4") {
        "Fen"
    } else if product.eq_ignore_ascii_case("D2R") {
        "OSI"
    } else {
        product
    }
}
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
            } => {
                ensure!(path.is_absolute(), "Executable path must be absolute");
                ensure!(
                    path.extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("exe")),
                    "Choose a Windows .exe file"
                );
                ensure!(
                    args.len() <= 128 && args.iter().all(|a| a.len() <= 8192 && !a.contains('\0')),
                    "Invalid launch arguments"
                );
                ensure!(
                    working_dir.as_ref().is_none_or(|p| p.is_absolute()),
                    "Working directory must be absolute"
                );
            }
            Self::Steam { app_id } => ensure!(*app_id > 0, "Invalid Steam App ID"),
            Self::Epic { app_name } => ensure!(
                !app_name.is_empty()
                    && app_name.len() <= 256
                    && app_name
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "-_:.".contains(c)),
                "Invalid Epic application ID"
            ),
            Self::WindowsApp { aumid } => ensure!(
                aumid.len() <= 512
                    && aumid.contains('!')
                    && aumid
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "!._-".contains(c)),
                "Invalid Windows AppUserModelID"
            ),
            Self::Ubisoft { game_id } => ensure!(*game_id > 0, "Invalid Ubisoft game ID"),
            Self::BattleNet { product } => ensure!(
                !product.is_empty()
                    && product.len() <= 32
                    && product
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_'),
                "Invalid Battle.net product code"
            ),
            Self::Ea { content_id } => ensure!(
                !content_id.is_empty()
                    && content_id.len() <= 256
                    && content_id
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "-_:.".contains(c)),
                "Invalid EA content ID"
            ),
            Self::Rockstar { title_id } => ensure!(
                !title_id.is_empty()
                    && title_id.len() <= 128
                    && title_id
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "-_ :.".contains(c)),
                "Invalid Rockstar title ID"
            ),
        }
        Ok(())
    }
}

/// Transient, worker-validated usability. Never persisted as ownership evidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchAvailability {
    Ready,
    NotInstalled,
    MissingInstallation,
    MissingExecutable,
    MissingWorkingDirectory,
    ClientUnavailable,
    Invalid,
}
impl LaunchAvailability {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ready => "Installed and launchable",
            Self::NotInstalled => "Selected store copy is not installed",
            Self::MissingInstallation => "Installation folder missing — repair launch target",
            Self::MissingExecutable => "Manual path missing — repair executable",
            Self::MissingWorkingDirectory => "Working directory missing — repair launch target",
            Self::ClientUnavailable => "Provider/client unavailable",
            Self::Invalid => "Launch target needs repair",
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LaunchProfile {
    pub id: String,
    pub label: String,
    pub target: LaunchTarget,
    pub preferred: bool,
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
            "native" => "Authenticated BOHCA provider observation; last verified sync",
            "helper" => "Authenticated external helper observation; completeness limited",
            "provider" => "Provider observation (not account login)",
            "cached" => "Cached positive; unverified, may be stale",
            "manual" => "Imported snapshot; unverified, may be stale",
            _ => "Historical observation; origin unverified",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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
    pub assets: Vec<ArtworkAsset>,
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
    #[serde(default)]
    pub metadata_locked: Vec<String>,
    #[serde(default)]
    pub completion_times: Vec<CompletionTime>,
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
            .ok_or_else(|| anyhow::anyhow!("Unknown artwork kind"))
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
            Self::MainStory => "Main Story",
            Self::MainExtra => "Main + Extras",
            Self::Completionist => "Completionist",
            Self::AllStyles => "All Styles",
        }
    }
    pub fn parse(value: &str) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|s| s.key() == value)
            .ok_or_else(|| anyhow::anyhow!("Unknown completion style"))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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
            "hltb" if self.confidence == "confirmed" => "HowLongToBeat · selected match",
            "hltb" => "HowLongToBeat · suggested match",
            "import" => "Imported estimate",
            _ => "Your manual estimate",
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
            .ok_or_else(|| anyhow::anyhow!("Choose 60, 120, 144 or 240 FPS"))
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
            !matches!(key.as_str(), "user_rating" | "trailer_url") && !value.trim().is_empty()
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
            Self::Cancelled => "Account operation cancelled; previous library retained",
            Self::Expired => "Account session is not verified or has expired; connect again",
            Self::Unavailable => "Account service unavailable or timed out; retry later",
            Self::InvalidData => {
                "Account inventory schema/completeness validation failed; previous library retained"
            }
            Self::LibraryUnavailable => {
                "Authenticated, but library access unavailable. Previous library retained"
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
    DuplicateCandidates,
    ReadyToPlay,
    QuickBites,
    EpicJourneys,
}
impl Preset {
    pub const ALL: [Self; 25] = [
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
        Self::DuplicateCandidates,
        Self::ReadyToPlay,
        Self::QuickBites,
        Self::EpicJourneys,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All games",
            Self::Installed => "Installed",
            Self::NotInstalled => "Not installed",
            Self::Unplayed => "Unplayed",
            Self::Recent => "Recently played",
            Self::Favorites => "Favorites",
            Self::Duplicates => "Multiple copies",
            Self::MissingArtwork => "Missing artwork",
            Self::SteamOwned => "Steam library",
            Self::EpicOwned => "Epic library",
            Self::GogOwned => "GOG library",
            Self::AmazonOwned => "Amazon library",
            Self::XboxOwned => "Xbox owned games",
            Self::UbisoftLibrary => "Ubisoft Connect",
            Self::BattleNetLibrary => "Battle.net",
            Self::ItchOwned => "itch.io library",
            Self::EaLibrary => "EA App",
            Self::RockstarLibrary => "Rockstar Games",
            Self::AmazonCached => "Amazon cached games",
            Self::OwnedUninstalled => "Owned but not installed",
            Self::Subscription => "Game Pass access",
            Self::DuplicateCandidates => "Duplicate candidates",
            Self::ReadyToPlay => "Ready to play (installed backlog)",
            Self::QuickBites => "Quick bites (< 5 hours)",
            Self::EpicJourneys => "Epic journeys (> 30 hours)",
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
            // UI intersects with its already computed indexed candidate set.
            Self::DuplicateCandidates => true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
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
            Self::Dark => "Dark",
            Self::Light => "Light",
            Self::System => "System",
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
            Self::Default => "Midnight Slate (Default)",
            Self::OledBlack => "OLED Pure Black",
            Self::Emerald => "Cyberpunk Emerald",
            Self::Crimson => "Ruby Crimson",
            Self::Amethyst => "Amethyst Violet",
            Self::NordicFrost => "Nordic Frost",
            Self::CleanPorcelain => "Clean Porcelain",
            Self::WarmSepia => "Warm Parchment",
            Self::SystemAdaptive => "System Harmonized",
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
            Self::Off => "Off",
            Self::Subtle => "Subtle",
            Self::Vibrant => "Vibrant",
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
            Self::Off => "Off",
            Self::Hover => "On hover",
            Self::MutedAutoplay => "Muted autoplay",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub sidebar_collapsed: bool,
    pub setup_step: usize,
    pub setup_complete: bool,
    pub store_market: String,
    pub dark_mode: bool,
    pub theme_mode: ThemeMode,
    pub theme_palette: ThemePalette,
    pub game_ambience: GameAmbienceMode,
    pub trailer_autoplay: TrailerAutoplayMode,
    pub grid: bool,
    pub steam_roots: Vec<PathBuf>,
    pub sync_on_start: bool,
    /// Count playtime of library games that were not started from BOHCA.
    pub track_outside_games: bool,
    /// Closing the window keeps BOHCA running beside the clock.
    pub close_to_tray: bool,
    pub check_connections_on_start: bool,
    /// Look for a newer BOHCA once a day.
    pub check_for_updates: bool,
    pub automatic_metadata: bool,
    pub automatic_hltb: bool,
    pub hide_lower_priority_duplicates: bool,
    pub steam_id: String,
    pub itch_client_id: String,
    pub saved_filters: Vec<SavedFilter>,
    pub frame_rate: FrameRate,
    pub jobs_paused: bool,
    pub cache_limit_mib: u64,
    pub offline: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            sidebar_collapsed: false,
            setup_step: 0,
            setup_complete: false,
            store_market: "US".into(),
            dark_mode: true,
            theme_mode: ThemeMode::Dark,
            theme_palette: ThemePalette::Default,
            game_ambience: GameAmbienceMode::default(),
            trailer_autoplay: TrailerAutoplayMode::default(),
            grid: true,
            steam_roots: vec![],
            sync_on_start: false,
            track_outside_games: true,
            close_to_tray: true,
            check_connections_on_start: true,
            check_for_updates: true,
            automatic_metadata: true,
            automatic_hltb: true,
            hide_lower_priority_duplicates: true,
            steam_id: String::new(),
            itch_client_id: String::new(),
            saved_filters: vec![],
            frame_rate: FrameRate::default(),
            jobs_paused: false,
            cache_limit_mib: 1024,
            offline: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Finding {
    pub id: String,
    pub game_id: Option<String>,
    pub source: Option<String>,
    pub category: String,
    pub severity: String,
    pub reason: String,
    pub repair: String,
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
}
