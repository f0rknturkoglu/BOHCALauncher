//! One database owner, bounded UI channels, cancellable scans and at most two metadata jobs.
use anyhow::{Context, Result, ensure};
use bohca_core::achievements::Mark;
use bohca_core::downloads::Why;
use bohca_core::edits::{Change, Edit, Picture, UserProfile};
use bohca_core::emulation::{Emulator, Installed, RomFolder};
use bohca_core::i18n::{Language, language};
use bohca_core::notices::{NewNotice, Notice, NoticeKind};
use bohca_core::t;
use bohca_core::*;
use bohca_database::{Database, health};
use bohca_metadata::{
    ProviderMatch, Providers,
    news::{Archive, Story},
};
use bohca_platform_windows::{self as platform, DataPaths, PackagedApp};
use downloads::Then;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    time::{Duration, Instant},
};
use tokio::{
    sync::{Semaphore, mpsc as async_mpsc},
    task::{AbortHandle, JoinSet},
};
pub mod achievements;
mod auto_metadata;
mod automatic_metadata;
pub mod before_start;
mod captures;
pub mod care;
mod clips;
mod companions;
mod connection_health;
pub mod discord;
pub mod downloads;
pub mod emulators;
mod facts;
mod frames;
pub mod friends;
mod galaxy_library;
pub mod library_backups;
mod matching;
pub mod mods;
mod moments;
pub mod moving;
pub mod noticing;
mod outside_play;
pub mod packages;
pub mod pc_sync;
mod report;
pub mod review;
pub mod saves;
mod screens;
mod sessions;
mod smart_metadata;
pub mod steam_family;
pub mod updates;
mod ways_in;
pub mod wishes;

pub struct LibraryData {
    #[allow(dead_code)]
    pub metadata_missing: HashMap<String, Vec<ArtworkKind>>,
    pub games: Vec<Game>,
    pub launch_states: HashMap<String, LaunchAvailability>,
    pub sources: Vec<SourceState>,
    pub findings: Vec<Finding>,
    pub jobs: Vec<Job>,
    pub history: Vec<SyncRun>,
    pub identity: bohca_core::identity::CandidateReport,
    pub accounts: Vec<StoreAccount>,
    pub counts: HashMap<String, (usize, usize, usize)>,
}
#[derive(Clone, Debug)]
pub struct OverlayPrepared {
    pub game: String,
    pub preview: bool,
    pub session_seconds: i64,
    pub idle_seconds: i64,
    pub achievements: Vec<bohca_core::achievements::AchievementSet>,
    pub target: platform::overlay::ForegroundTarget,
    /// The file of the program in front, as the volume mixer knows it.
    pub program: Option<String>,
    /// How smoothly this session runs so far.
    pub rate: Option<bohca_core::frames::GameRate>,
    /// How warm the graphics card is, in degrees.
    pub heat: Option<f32>,
}

/// How a session went.
#[derive(Clone, Debug)]
pub struct GameOver {
    pub game: String,
    /// Unix seconds.
    pub started: i64,
    pub seconds: i64,
    /// Of all sessions together.
    pub total: i64,
    pub rate: Option<bohca_core::frames::GameRate>,
}

pub enum Event {
    OverlayPrepared(OverlayPrepared),
    OverlayBlocked {
        preview: bool,
        reason: String,
    },
    /// Whether this PC can record a game without slowing it down much.
    ClipsPossible(bool),
    /// Whether Windows lets frame rates be measured.
    FramesAllowed(bool),
    FrameRates {
        game: String,
        rates: Vec<bohca_core::frames::Measured>,
    },
    ClipSaved,
    OverlayScreenshot(Result<PathBuf, String>),
    GameMusic {
        game: String,
        path: PathBuf,
    },
    ConnectionHealth(ConnectionHealth),
    Hltb {
        game: String,
        matches: Vec<bohca_metadata::hltb::HltbMatch>,
        error: Option<String>,
    },
    Storage(platform::StorageContext),
    /// How sharing with the other PCs goes.
    PcSync(pc_sync::State),
    /// The games that run now, by their ids.
    Playing(Vec<String>),
    /// The games whose time is not counted for now.
    Paused(Vec<String>),
    /// A game that was started from BOHCA was closed.
    GameGone(String),
    /// A game was played and is over.
    GameOver(GameOver),
    /// A program to open together with games, and the game it was chosen for.
    CompanionPicked {
        game: Option<String>,
        path: PathBuf,
    },
    /// What came of closing a game.
    GameClose {
        game: String,
        closed: platform::close_game::Closed,
    },
    /// Whether Windows starts this copy of BOHCA at sign-in.
    StartsWithWindows(bool),
    Update(updates::State),
    /// What a store offers for a game.
    Offer {
        source_id: String,
        result: Result<bohca_core::downloads::Offer, String>,
    },
    Downloads(Vec<bohca_core::downloads::Download>),
    /// What holds the queue back, and what comes after it.
    DownloadRules(bohca_core::downloads::Rules),
    /// How far the running download is; nothing when none runs.
    DownloadProgress(Option<bohca_core::downloads::Progress>),
    /// The games that BOHCA installed.
    Placed(Vec<bohca_core::downloads::Placed>),
    Emulators(Vec<Installed>),
    /// Those that BOHCA installed, and what is being done with them.
    OwnEmulators(emulators::State),
    Mods(Box<mods::State>),
    Wishes(Box<wishes::State>),
    Friends(friends::State),
    /// A start that waits, as something would spoil it.
    /// What would spoil a start. Nothing means that the game may start.
    BeforeStart {
        game: String,
        profile: String,
        concerns: Vec<before_start::Concern>,
    },
    /// A game did not open, and there is something to say about it.
    WhyNot {
        game: String,
        profile: String,
        reasons: Vec<platform::why_not::Reason>,
    },
    /// What a friend has at Steam; nothing if nobody may see it.
    GamesOfFriend {
        friend: String,
        games: Result<Option<Vec<String>>, String>,
    },
    /// All mods of the game that is open.
    ModShelf(Arc<bohca_core::mods::Shelf>, Arc<bohca_core::mods::ModList>),
    /// What is being done with one of them.
    /// What is being done with a game, and the games that wait.
    Care(Option<care::Work>, care::Line),
    MoveFolder(PathBuf),
    MetadataActivity(bool),
    AccountProgress(AccountProgress),
    AccountActivity {
        source: Source,
        busy: bool,
    },
    SyncFields {
        run: i64,
        after: i64,
        fields: Vec<(i64, SyncFieldChange)>,
    },
    Library(LibraryData),
    /// Changes were stored. `back` takes them back.
    Edited {
        step: EditStep,
        made: Vec<Change>,
        back: Vec<Change>,
    },
    /// Taking something back or doing it again did not work this time.
    NotEdited {
        step: EditStep,
        changes: Vec<Change>,
    },
    /// Another library took the place of this one.
    LibraryReplaced,
    Settings(Settings),
    Credentials(Vec<(String, bool)>),
    Cache(bohca_metadata::cache::CacheReport),
    Error(String),
    Notice(String),
    /// How something the person waited for has ended.
    Told(String),
    /// What a backup would change.
    LookedInto(Box<moving::Seen>),
    MissingPackages(Vec<packages::MissingPackage>),
    Report(String),
    /// The same, and the bell keeps it.
    Happened(NewNotice),
    /// Everything the bell keeps.
    Notices(Vec<Notice>),
    Executable {
        editing: Option<String>,
        path: PathBuf,
    },
    Matches {
        game: String,
        provider: String,
        kind: ArtworkKind,
        matches: Vec<ProviderMatch>,
    },
    Artwork {
        game: String,
        kind: ArtworkKind,
        choices: Vec<ArtworkCandidate>,
    },
    Packages(Vec<PackagedApp>),
    PlaynitePreview(bohca_core::playnite::PlaynitePreview),
    Thumbnail {
        path: PathBuf,
        result: Result<DecodedImage, String>,
    },
    Saves {
        game: String,
        view: saves::SavesView,
    },
    /// The lists of a game, one for each copy that has any.
    Achievements {
        game: String,
        sets: Vec<bohca_core::achievements::AchievementSet>,
    },
    AchievementOverview(bohca_core::achievements::Overview),
    /// The sign-ins for achievements, and why Epic or GOG does not answer.
    AchievementAccounts(Vec<achievements::Account>),
    SteamFamily(steam_family::Account),
    /// Every screenshot and clip there is.
    Captures(Vec<bohca_core::captures::Capture>),
    /// The picture of a year, or nothing if it could not be made.
    Review(Option<review::Picture>),
    /// The past year.
    Activity(bohca_core::activity::Activity),
    /// Something was unlocked, or lists were read for the first time.
    AchievementsChanged,
    /// The list of save locations arrived; saves may be found now that were not before.
    SaveLocationsUpdated,
    GameMedia {
        game: String,
        media: Result<bohca_metadata::GameMediaBundle, String>,
    },
    /// What is known about a game by now; more may come when BOHCA is still looking.
    News {
        app: u32,
        stories: Vec<Story>,
        looking: bool,
        trouble: Option<String>,
    },
}
/// Which way an edit goes. Taking back and doing again bring along what they are called.
#[derive(Clone, Debug)]
pub enum EditStep {
    New,
    Undo(String),
    Redo(String),
}

pub enum Command {
    /// What is done with the entries of the bell.
    Notices(noticing::Act),
    PrepareOverlay {
        game: String,
        preview: bool,
    },
    /// The last half minute of the game that runs.
    SaveClip,
    TakeOverlayScreenshot {
        title: String,
        rect: (i32, i32, i32, i32),
    },
    /// Takes a picture of the game that is in front.
    PictureOfGame,
    PickGameMusic(String),
    StartWithWindows(bool),
    /// Asks Windows to let frame rates be measured.
    AllowFrames,
    /// Asks a game that runs to close, or ends it.
    CloseGame {
        game: String,
        force: bool,
    },
    /// Counts the time of a running game no longer, or again.
    PauseCount {
        game: String,
        paused: bool,
    },
    PickCompanion(Option<String>),
    Shortcut {
        game: String,
        place: platform::shortcuts::Place,
    },
    /// The games for the list on the taskbar icon.
    ShowRecent(Vec<String>),
    CheckForUpdates,
    InstallUpdate,
    Saves {
        game: Box<Game>,
        work: saves::Work,
    },
    /// The lists of one game, or what the whole library has.
    Achievements(Option<String>),
    /// What the person notes about an achievement of a store copy.
    MarkAchievement {
        source: Source,
        source_id: String,
        key: String,
        mark: Option<Mark>,
    },
    /// How the last sessions of this game ran.
    FrameRates(String),
    /// Looks for screenshots and clips.
    Captures,
    OpenCapture(PathBuf),
    ShowCapture(PathBuf),
    /// The picture of this year, or of a chosen one.
    Review(Option<i32>),
    SaveReview {
        year: i32,
        png: Arc<Vec<u8>>,
    },
    /// What was played in the past year.
    Activity,
    /// The folder in which an emulator looks for the program of a console.
    OpenFirmwareFolder(PathBuf),
    /// Helps a game that did not open.
    Fix(platform::why_not::Fix),
    /// How much games take, as the page about storage added them up.
    Sizes(Vec<(String, u64)>),
    /// What a friend at Steam has, by their number there.
    GamesOfFriend(String),
    CheckConnections(Option<String>),
    OpenDesktopLibrary,
    AutoMetadata,
    QueueMissing {
        games: Vec<String>,
        kinds: Vec<ArtworkKind>,
        information: bool,
        hltb: bool,
    },
    SearchHltb {
        game: String,
        title: String,
    },
    NativeAccount {
        source: Source,
        interactive: Option<bool>,
    },
    ConnectAccount {
        source: Source,
        interactive: bool,
    },
    AchievementAccount {
        source: Source,
        action: achievements::Action,
    },
    VerifyGog,
    ImportAccount {
        source: Source,
        label: String,
    },
    DisconnectAccount(Source),
    CancelSource(Source),
    OpenStore(Source),
    InstallGame {
        source: Source,
        source_id: String,
    },
    /// Hands over to the program that installed it.
    UninstallGame {
        source: Source,
        source_id: String,
    },
    /// Asks the store what can be installed. With `take`, the usual choice is made at once.
    Offer {
        game: String,
        source: Source,
        source_id: String,
        take: bool,
    },
    Download(downloads::Order),
    DownloadRule(downloads::Rule),
    DownloadAct {
        id: String,
        act: downloads::Act,
    },
    /// Takes care of a game that BOHCA installed.
    Care {
        source: Source,
        source_id: String,
        act: care::Act,
    },
    /// The same for several games, one after the other.
    CareForAll {
        games: care::Line,
        act: care::Act,
    },
    SkipTheRest,
    /// Asks where a game shall be moved to.
    PickMoveFolder,
    PickGamesFolder,
    /// Asks for a folder with the person's own console games.
    PickRomFolder,
    /// Asks for the program of an emulator that was not found.
    PickEmulator,
    LookForEmulators,
    /// Asks their makers for newer versions.
    AskForNewerEmulators,
    Emulator(Emulator, emulators::Act),
    StopEmulator,
    Mods(mods::Ask),
    Wishes(wishes::Ask),
    UploadArtwork {
        game: String,
        kind: ArtworkKind,
    },
    SyncFields {
        run: i64,
        after: i64,
    },
    IdentityDecision {
        left: String,
        right: String,
        decision: Option<String>,
    },
    PauseJobs(bool),
    ResumeJobs(Option<String>),
    CancelGame(String),
    CleanCache,
    #[allow(dead_code)]
    Batch {
        games: Vec<String>,
        provider: String,
        kinds: Vec<ArtworkKind>,
        missing_only: bool,
    },
    Preview {
        key: PathBuf,
        url: String,
    },
    PreviewSized {
        key: PathBuf,
        url: String,
        max_w: u32,
        max_h: u32,
    },
    /// Games by their number in Steam's shop. Those asked for within this time are not asked again.
    PcSync(pc_sync::Act),
    LookForNews {
        apps: Vec<u32>,
        every: Duration,
    },
    LoadGameMedia {
        game: String,
        steam_app_id: Option<String>,
        title: String,
        trailer_url: Option<String>,
    },
    OpenTrailer {
        title: String,
        video_url: Option<String>,
        youtube_id: Option<String>,
        poster_url: Option<String>,
    },
    RestoreHidden,
    Reload,
    Scan(Source),
    ScanConfirmed(Source),
    Cancel,
    PickExecutable(Option<String>),
    AddManual {
        title: String,
        target: LaunchTarget,
    },
    RenameTag {
        old: String,
        new: Option<String>,
    },
    /// Everything a person decides about games, in a way that can be taken back.
    Edit {
        changes: Vec<Change>,
        step: EditStep,
    },
    Profile {
        game: String,
        target: LaunchTarget,
        /// An own one that it takes the place of.
        replaces: Option<String>,
    },
    Launch {
        game: String,
        profile: String,
        /// The person was told what stands against it.
        anyway: bool,
    },
    Settings(Box<Settings>),
    Secret {
        slot: String,
        value: String,
    },
    RemoveSecret(String),
    Search {
        game: String,
        provider: String,
        kind: ArtworkKind,
    },
    ApproveMatch {
        game: String,
        provider: String,
        id: u64,
        kind: ArtworkKind,
    },
    ChooseArtwork {
        game: String,
        url: String,
        kind: ArtworkKind,
    },
    Enqueue {
        game: String,
        provider: String,
        kind: ArtworkKind,
    },
    RetryFailed,
    Packages,
    ImportPackage(PackagedApp),
    SteamOwned,
    AmazonCached,
    ExportJson,
    ImportJson,
    Backup,
    /// Lets the person choose a backup or a file from another PC and looks into it.
    Restore,
    LookInto(PathBuf),
    /// Puts what was looked at in the place of the library.
    RestoreNow(PathBuf),
    /// Writes the library into one file for another PC, with or without the pictures.
    PackForAnotherPc(bool),
    SteamFamily(steam_family::Action),
    /// Looks which packages of Microsoft and others the installed games lack.
    CheckPackages,
    /// Facts that the window knows, and names to take out.
    WriteReport(Vec<String>, Vec<String>),
    SaveReport(String),
    ImportPlayniteFile,
    ImportPlayniteFolder,
    ApplyPlaynite(bohca_core::playnite::PlayniteImportOptions),
    OpenItchApiKeys,
}

#[derive(Clone, Debug)]
pub struct ThumbnailRequest {
    pub path: PathBuf,
    pub generation: u64,
    pub priority: u8,
    pub requested_at: Instant,
}

pub type Wakeup = Arc<dyn Fn() + Send + Sync>;

pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
    pub ambient: Option<crate::ui::ambience::AmbientColors>,
}

pub fn decode_with_ambient(
    width: usize,
    height: usize,
    rgba: Vec<u8>,
    is_logo: bool,
) -> DecodedImage {
    let bgra = rgba_to_bgra(rgba);
    let ambient =
        crate::ui::ambience::extract_ambient_colors(width as u32, height as u32, &bgra, is_logo);
    DecodedImage {
        width: width as u32,
        height: height as u32,
        bgra,
        ambient,
    }
}

pub fn rgba_to_bgra(mut rgba: Vec<u8>) -> Vec<u8> {
    for px in rgba.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    rgba
}

pub struct ThumbnailEvent {
    pub path: PathBuf,
    pub decode_ms: f64,
    pub wait_ms: f64,
    pub result: Result<DecodedImage, String>,
}

struct ThumbnailQueueState {
    requests: Vec<ThumbnailRequest>,
    in_flight: HashSet<PathBuf>,
    current_generation: u64,
    dropped_stale: u64,
    shutdown: bool,
}

pub struct ThumbnailQueue {
    state: std::sync::Mutex<ThumbnailQueueState>,
    cvar: std::sync::Condvar,
}

impl ThumbnailQueue {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            state: std::sync::Mutex::new(ThumbnailQueueState {
                requests: Vec::with_capacity(64),
                in_flight: HashSet::new(),
                current_generation: 0,
                dropped_stale: 0,
                shutdown: false,
            }),
            cvar: std::sync::Condvar::new(),
        })
    }

    /// Prune queued (not yet started) thumbnail requests that are more than 2
    /// frames behind the current viewport generation and return their paths so
    /// the UI can clear them from its pending set.
    pub fn begin_frame(&self, generation: u64, evicted: &mut Vec<PathBuf>) -> u64 {
        let Ok(mut guard) = self.state.lock() else {
            return 0;
        };
        guard.current_generation = generation;
        let mut idx = 0;
        while idx < guard.requests.len() {
            if guard.requests[idx].generation + 2 < generation {
                let stale = guard.requests.swap_remove(idx);
                guard.dropped_stale += 1;
                evicted.push(stale.path);
            } else {
                idx += 1;
            }
        }
        guard.dropped_stale
    }

    pub fn refresh(&self, path: &Path, generation: u64, priority: u8) {
        let Ok(mut guard) = self.state.lock() else {
            return;
        };
        if let Some(existing) = guard.requests.iter_mut().find(|r| r.path == path) {
            existing.generation = generation;
            existing.priority = existing.priority.min(priority);
        }
    }

    pub fn request(&self, path: PathBuf, generation: u64, priority: u8) -> Option<PathBuf> {
        let Ok(mut guard) = self.state.lock() else {
            return None;
        };
        if guard.in_flight.contains(&path) {
            return None;
        }
        if let Some(existing) = guard.requests.iter_mut().find(|r| r.path == path) {
            existing.generation = generation;
            existing.priority = existing.priority.min(priority);
            self.cvar.notify_one();
            return None;
        }
        let mut dropped = None;
        if guard.requests.len() >= 96
            && let Some((worst_idx, _)) = guard
                .requests
                .iter()
                .enumerate()
                .min_by_key(|(_, r)| (r.generation, std::cmp::Reverse(r.priority)))
        {
            let evicted = guard.requests.swap_remove(worst_idx);
            guard.dropped_stale += 1;
            dropped = Some(evicted.path);
        }
        guard.requests.push(ThumbnailRequest {
            path,
            generation,
            priority,
            requested_at: Instant::now(),
        });
        self.cvar.notify_one();
        dropped
    }

    pub fn counts(&self) -> (usize, usize, u64) {
        let Ok(guard) = self.state.lock() else {
            return (0, 0, 0);
        };
        (
            guard.requests.len(),
            guard.in_flight.len(),
            guard.dropped_stale,
        )
    }

    fn pop_next(&self) -> Option<ThumbnailRequest> {
        let mut guard = self.state.lock().ok()?;
        loop {
            if guard.shutdown {
                return None;
            }
            if let Some((best_idx, _)) = guard
                .requests
                .iter()
                .enumerate()
                .max_by_key(|(_, r)| (r.generation, std::cmp::Reverse(r.priority)))
            {
                let req = guard.requests.swap_remove(best_idx);
                guard.in_flight.insert(req.path.clone());
                return Some(req);
            }
            guard = self.cvar.wait(guard).ok()?;
        }
    }

    pub fn finish(&self, path: &Path) {
        if let Ok(mut guard) = self.state.lock() {
            guard.in_flight.remove(path);
        }
    }

    fn shutdown(&self) {
        if let Ok(mut guard) = self.state.lock() {
            guard.shutdown = true;
            self.cvar.notify_all();
        }
    }
}

pub struct Worker {
    pub sender: async_mpsc::Sender<Command>,
    pub events: Receiver<Event>,
    pub thumbnails: Arc<ThumbnailQueue>,
    pub thumbnail_events: Receiver<ThumbnailEvent>,
    shutdown: Arc<AtomicBool>,
}
impl Worker {
    pub fn start(paths: DataPaths, ctx: Wakeup) -> Result<Self> {
        let (sender, commands) = async_mpsc::channel(64);
        let (events_tx, events) = mpsc::sync_channel(64);
        let (thumb_tx, thumbnail_events) = mpsc::sync_channel(128);
        let thumbnails = ThumbnailQueue::new();
        for i in 0..4 {
            let queue = thumbnails.clone();
            let tx = thumb_tx.clone();
            let repaint = ctx.clone();
            let _ = std::thread::Builder::new()
                .name(format!("bohca-thumb-{i}"))
                .spawn(move || {
                    while let Some(req) = queue.pop_next() {
                        let decode_start = Instant::now();
                        let result = if let Some(decoded) = captures::picture(&req.path) {
                            decoded
                        } else if req.path.extension().is_some_and(|e| e == "original") {
                            bohca_metadata::decode_detail_bounded(&req.path)
                        } else if req
                            .path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| n.contains("-icon-"))
                        {
                            bohca_metadata::decode_thumbnail_bounded(&req.path, 96, 96)
                        } else if req
                            .path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| n.contains("-hero-") || n.contains("-logo-"))
                        {
                            // Landscape shelf cards are wider than a cover thumbnail.
                            bohca_metadata::decode_thumbnail_bounded(&req.path, 960, 480)
                        } else {
                            bohca_metadata::decode_thumbnail_bounded(&req.path, 320, 480)
                        }
                        .map(|(w, h, rgba)| {
                            let is_logo = req
                                .path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .is_some_and(|n| n.contains("-logo-"));
                            decode_with_ambient(w, h, rgba, is_logo)
                        })
                        .map_err(|e| format!("{e:#}"));
                        let decode_ms = decode_start.elapsed().as_secs_f64() * 1000.0;
                        let wait_ms = req.requested_at.elapsed().as_secs_f64() * 1000.0;
                        let path = req.path.clone();
                        if tx
                            .send(ThumbnailEvent {
                                path: req.path,
                                decode_ms,
                                wait_ms,
                                result,
                            })
                            .is_err()
                        {
                            queue.finish(&path);
                            break;
                        }
                        repaint();
                    }
                });
        }
        let shutdown = Arc::new(AtomicBool::new(false));
        let stop = shutdown.clone();
        std::thread::Builder::new()
            .name("bohca-worker".into())
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .max_blocking_threads(8)
                    .build();
                match runtime {
                    Ok(runtime) => {
                        let result = runtime.block_on(run(
                            paths,
                            commands,
                            events_tx.clone(),
                            ctx.clone(),
                            stop,
                        ));
                        if let Err(error) = result {
                            emit(&events_tx, &ctx, Event::Error(format!("{error:#}")));
                        }
                        runtime.shutdown_timeout(Duration::from_secs(2));
                    }
                    Err(e) => emit(
                        &events_tx,
                        &ctx,
                        Event::Error(t!("worker.cannot_start_background_runtime", e = e)),
                    ),
                }
            })
            .context(t!("worker.start_bohca_background_worker"))?;
        Ok(Self {
            sender,
            events,
            thumbnails,
            thumbnail_events,
            shutdown,
        })
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        self.thumbnails.shutdown();
    }
}
fn emit(events: &SyncSender<Event>, ctx: &Wakeup, event: Event) {
    let _ = events.send(event);
    ctx();
}
/// What downloads bring within this time is shown at once.
/// Seconds after which a game that closed is taken for one that did not open.
const SOON_OVER: i64 = if cfg!(test) { 3 } else { 45 };
const TOGETHER: Duration = Duration::from_secs(2);
/// Reading a large library again takes longer. It rests this many times as long in between.
const REST: u32 = 20;
/// Downloads change no installed game, so what the drives told this long ago still counts.
const KNOWN: Duration = Duration::from_secs(600);

fn refresh(
    db: &Database,
    events: &SyncSender<Event>,
    ctx: &Wakeup,
    cached_identity: &mut Option<bohca_core::identity::CandidateReport>,
) -> Result<()> {
    refresh_knowing(db, events, ctx, cached_identity, platform::FRESH)
}
/// Answers of the drives that are not older than `known` are used again.
fn refresh_knowing(
    db: &Database,
    events: &SyncSender<Event>,
    ctx: &Wakeup,
    cached_identity: &mut Option<bohca_core::identity::CandidateReport>,
    known: Duration,
) -> Result<()> {
    let games = db.library()?;
    let mut counts: HashMap<String, (usize, usize, usize)> = HashMap::new();
    for record in games.iter().flat_map(|g| &g.records) {
        let count = counts.entry(record.source.key().into()).or_default();
        count.0 += usize::from(record.active_owned);
        count.1 += usize::from(record.installed);
        count.2 += usize::from(record.active_owned && !record.installed);
    }
    let launch_states: HashMap<String, LaunchAvailability> = games
        .iter()
        .flat_map(|g| {
            g.profiles.iter().map(move |p| {
                (
                    p.id.clone(),
                    platform::cached_launch_availability(g, p, known),
                )
            })
        })
        .collect();
    let mut sources = db.source_states()?;
    let mut jobs = db.jobs()?;
    let mut history = db.sync_history()?;
    let mut accounts = db.store_accounts()?;
    // The messages may have been kept while another language was chosen. Many
    // tasks fail for the same reason, so each message is looked up once.
    let mut told: HashMap<String, String> = HashMap::new();
    for error in (sources.iter_mut().map(|s| &mut s.error))
        .chain(jobs.iter_mut().map(|j| &mut j.error))
        .chain(history.iter_mut().map(|h| &mut h.error))
        .chain(accounts.iter_mut().map(|a| &mut a.error))
        .flatten()
    {
        *error = match told.get(error.as_str()) {
            Some(text) => text.clone(),
            None => {
                let text = bohca_core::i18n::retell(error);
                told.insert(std::mem::replace(error, text.clone()), text.clone());
                text
            }
        };
    }
    let mut findings = health(&games, &sources, &jobs);
    for game in &games {
        for profile in &game.profiles {
            if let Some(state) = launch_states.get(&profile.id)
                && !matches!(
                    state,
                    // A drive that is away is told once for all its games.
                    LaunchAvailability::Ready
                        | LaunchAvailability::NotInstalled
                        | LaunchAvailability::DriveAway(_)
                )
            {
                findings.push(Finding {
                    id: format!("launch:{}", profile.id),
                    game_id: Some(game.id.clone()),
                    source: None,
                    category: "launch".into(),
                    severity: "warning".into(),
                    reason: state.label(),
                    repair: "worker.edit_game_repair_launch_target_then",
                });
            }
        }
    }

    for game in &games {
        if game.needs_information() {
            findings.push(Finding {
                id: format!("description:{}", game.id),
                game_id: Some(game.id.clone()),
                source: None,
                category: "metadata".into(),
                severity: "info".into(),
                reason: t!("worker.description_or_game_information_is").into(),
                repair: "common.retry_fill_missing",
            });
        }
    }
    let identity = if let Some(existing) = cached_identity.as_ref() {
        existing.clone()
    } else {
        let computed = db.identity_candidates_for(&games, true)?;
        *cached_identity = Some(computed.clone());
        computed
    };
    let suggested = identity
        .candidates
        .iter()
        .filter(|c| c.decision.is_none())
        .count();
    if suggested > 0 {
        findings.push(Finding {
            id: "identity:review".into(),
            game_id: None,
            source: None,
            category: "identity".into(),
            severity: "info".into(),
            reason: t!(
                "worker.possible_cross_store_matches_require",
                suggested = suggested
            ),
            repair: "worker.review_suggestions",
        });
    }
    findings
        .extend(db.installation_findings(&sources, |path| platform::cached_exists(path, known))?);
    for finding in findings.iter_mut().filter(|f| f.category == "source") {
        if let Some(run) = history
            .iter()
            .find(|r| Some(&r.source) == finding.source.as_ref())
            && matches!(run.state.as_str(), "failed" | "partial")
        {
            if run.scope == "Account" {
                finding.repair = "common.retry_account_sync";
            }
            if run.scope == "CachedAccount" {
                finding.repair = "common.retry_cached_library_import";
            }
            if run.scope == "ImportedAccount" {
                finding.repair = "common.import_updated_snapshot";
            }
        }
    }
    emit(
        events,
        ctx,
        Event::Library(LibraryData {
            metadata_missing: games
                .iter()
                .map(|g| {
                    (
                        g.id.clone(),
                        ArtworkKind::ALL
                            .into_iter()
                            .filter(|kind| !g.assets.iter().any(|a| a.kind == *kind))
                            .collect(),
                    )
                })
                .collect(),
            launch_states,
            accounts,
            counts,
            games,
            sources,
            jobs,
            findings,
            history,
            identity,
        }),
    );
    Ok(())
}
/// Makes the changes and tells what takes them back.
fn make_edits(
    db: &mut Database,
    events: &SyncSender<Event>,
    ctx: &Wakeup,
    changes: Vec<Change>,
    step: EditStep,
) -> Result<()> {
    match db.edit_games(&changes) {
        Ok(back) => {
            let made = changes;
            emit(events, ctx, Event::Edited { step, made, back });
            Ok(())
        }
        Err(error) => {
            give_back(events, ctx, step, changes);
            Err(error)
        }
    }
}
/// A step that could not be taken back stays there for another try.
fn give_back(events: &SyncSender<Event>, ctx: &Wakeup, step: EditStep, changes: Vec<Change>) {
    if !matches!(step, EditStep::New) {
        emit(events, ctx, Event::NotEdited { step, changes });
    }
}
/// Stores a picture the person chose, which can be taken back like any other edit.
fn choose_picture(
    db: &mut Database,
    events: &SyncSender<Event>,
    ctx: &Wakeup,
    game: &str,
    mut result: MetadataResult,
    kind: ArtworkKind,
) -> Result<()> {
    let picture = result.artwork.take();
    let provider = result.provider.clone();
    db.apply_metadata_kind(game, &result, false, kind)?;
    let Some((path, thumbnail, source_url)) = picture else {
        return Ok(());
    };
    let edit = Edit::Artwork {
        kind,
        picture: Some(Picture {
            provider,
            path: path.to_string_lossy().into_owned(),
            thumbnail: thumbnail.to_string_lossy().into_owned(),
            source_url,
        }),
        locked: true,
    };
    let games = vec![game.to_owned()];
    make_edits(db, events, ctx, vec![Change { games, edit }], EditStep::New)
}
fn credentials(events: &SyncSender<Event>, ctx: &Wakeup) {
    emit(
        events,
        ctx,
        Event::Credentials(
            [
                "steamgriddb",
                "igdb_client_id",
                "igdb_token",
                "steam_key",
                "itch_key",
                "retro_key",
                "itad_key",
            ]
            .into_iter()
            .map(|slot| {
                (
                    slot.into(),
                    platform::read_secret(slot).ok().flatten().is_some(),
                )
            })
            .collect(),
        ),
    );
}
fn tell_discord(discord: &mut discord::Discord, db: &Database, settings: &Settings) {
    // The library is only read if someone wants to know.
    let games = if settings.discord && discord::is_possible() {
        db.library().unwrap_or_default()
    } else {
        Vec::new()
    };
    discord.show(settings.discord, &games);
}
fn secret(slot: &str) -> Result<String> {
    platform::read_secret(slot)?
        .with_context(|| t!("worker.configure_in_settings_first", slot = slot))
}
fn find_game(db: &Database, id: &str) -> Result<Game> {
    db.game(id)?.context(t!("common.game_no_longer_exists"))
}

/// The game with this store copy.
fn game_of(db: &Database, source: Source, source_id: &str) -> Result<Game> {
    db.game_of(source, source_id)?
        .context(t!("common.game_no_longer_exists"))
}

enum Task {
    PastPrices {
        wish: String,
        result: Result<Vec<bohca_core::wishes::PricePoint>>,
    },
    WhyNot {
        game: String,
        profile: String,
        never_seen: bool,
        reasons: Vec<platform::why_not::Reason>,
    },
    Facts(facts::Answer),
    GamesOfFriend {
        friend: String,
        games: Result<Option<Vec<String>>>,
    },
    OverlayCheck {
        game: String,
        preview: bool,
        session_seconds: i64,
        idle_seconds: i64,
        achievements: Vec<bohca_core::achievements::AchievementSet>,
        target: platform::overlay::ForegroundTarget,
        anticheat: Option<&'static str>,
        program: Option<String>,
        rate: Option<bohca_core::frames::GameRate>,
        heat: Option<f32>,
    },
    FramesAsked(Result<()>),
    Moments(moments::Looked),
    MomentKept {
        title: String,
        name: String,
        saved: Result<PathBuf>,
    },
    GameClose {
        game: String,
        closed: platform::close_game::Closed,
    },
    /// Whether Windows let the PC sleep or shut down.
    Power(Result<()>),
    Shortcut(Result<PathBuf>),
    RecentShown(Result<()>),
    LibraryCopied(Result<()>),
    OverlayScreenshot(Result<PathBuf, String>),
    /// The title of the game, if it was in front.
    GamePicture(Result<String>),
    GameMusic {
        game: String,
        path: Option<PathBuf>,
    },
    Companion(companions::Opened),
    CompanionPicked {
        game: Option<String>,
        path: Option<PathBuf>,
    },
    PcSync(pc_sync::Done),
    UpdateChecked(Result<Option<bohca_metadata::updates::Update>>),
    Offer {
        game: String,
        source: Source,
        source_id: String,
        then: downloads::Then,
        result: Result<bohca_core::downloads::Offer>,
    },
    Downloaded {
        id: String,
        result: Result<downloads::Ended>,
    },
    GameInstalled {
        id: String,
        result: Result<bohca_core::downloads::Placed>,
    },
    Cared(Result<care::Ended>),
    Tidied(Result<()>),
    GamesFolder(Option<PathBuf>),
    RomFolder(Option<PathBuf>),
    Emulator(Option<PathBuf>),
    Emulators(Vec<Installed>, BTreeMap<Emulator, emulators::Own>),
    EmulatorsTidied(Result<()>),
    ModList(Result<bohca_core::mods::ModList>),
    WishesRead {
        round: usize,
        answers: Box<wishes::Answers>,
    },
    WishesMatched {
        round: usize,
        matches: Vec<wishes::Match>,
        trouble: Option<anyhow::Error>,
    },
    Friends {
        round: usize,
        source: Source,
        /// It used the sign-in of the library.
        guarded: bool,
        result: Result<friends::Answer>,
    },
    WishesOnSale {
        round: usize,
        shop: bohca_core::wishes::Shop,
        page: usize,
        result: Result<Vec<bohca_core::wishes::Item>>,
    },
    WishesFound {
        number: usize,
        result: Result<Vec<Vec<bohca_core::wishes::Item>>>,
    },
    ModShelf {
        game: String,
        result: Result<Option<(i64, Arc<bohca_core::mods::Shelf>)>>,
    },
    ModsDone {
        game: String,
        result: Result<mods::Ended>,
        mods: Result<bohca_connectors::mod_files::State>,
    },
    ModsFile {
        game: String,
        path: Option<PathBuf>,
    },
    EmulatorsLooked {
        asked: bool,
        found: Vec<(Emulator, Result<bohca_core::emulation::Version>)>,
    },
    EmulatorDone {
        emulator: Emulator,
        result: Result<emulators::Ended>,
    },
    MoveFolder(Option<PathBuf>),
    /// Setup closes BOHCA, so this only arrives when it did not get that far.
    UpdateStopped(anyhow::Error),
    Connection {
        health: ConnectionHealth,
        guarded: bool,
        generation: u64,
    },
    Hltb {
        game: String,
        result: Result<Vec<bohca_metadata::hltb::HltbMatch>>,
    },
    AutoMatch {
        generation: String,
        request: auto_metadata::MatchRequest,
        result: Result<Vec<ProviderMatch>>,
    },
    NativeAccount {
        source: Source,
        result: Result<Option<NativeAccountIdentity>>,
    },
    AccountSync {
        run: i64,
        source: Source,
        result: Result<ConnectedInventory>,
    },
    AccountDisconnected {
        source: Source,
        result: Result<()>,
    },
    AccountImport {
        run: i64,
        source: Source,
        label: String,
        result: Result<Option<ManualAccountInventory>>,
    },
    GalaxyLibrary(Result<galaxy_library::Found>),
    SteamFamily(Result<steam_family::Visited>),
    Scan {
        run: i64,
        source: Source,
        allow_large_removals: bool,
        steam_id: Option<String>,
        result: Result<Snapshot>,
    },
    Job {
        job: Box<Job>,
        result: Result<smart_metadata::Output>,
        credential_revision: u64,
    },
    Search {
        game: String,
        provider: String,
        kind: ArtworkKind,
        result: Result<Vec<ProviderMatch>>,
    },
    Artwork {
        game: String,
        kind: ArtworkKind,
        result: Result<Vec<ArtworkCandidate>>,
    },
    Packages(Result<Vec<PackagedApp>>),
    Playnite(Result<Option<bohca_core::playnite::PlayniteLibrary>>),
    PickExecutable {
        editing: Option<String>,
        path: Option<PathBuf>,
    },
    File {
        action: FileAction,
        path: Option<PathBuf>,
    },
    LookedInto(Result<moving::Seen>),
    RestoreReady(Result<moving::Ready>),
    Packed(Result<PathBuf>),
    MissingPackages(Vec<packages::MissingPackage>),
    Report(String),
    Session {
        game: String,
        session: String,
        /// Not started from BOHCA.
        outside: bool,
        result: Result<Option<i64>>,
    },
    Thumbnail {
        path: PathBuf,
        result: Result<(usize, usize, Vec<u8>)>,
    },
    GameMedia {
        game: String,
        result: Result<bohca_metadata::GameMediaBundle>,
    },
    News {
        app: u32,
        language: Language,
        result: Result<Vec<Story>>,
    },
    Cache(Result<bohca_metadata::cache::CacheReport>),
    Saves {
        game: String,
        exclusive: bool,
        /// The profile that the game is then started with.
        play: Option<String>,
        result: Result<saves::Outcome>,
    },
    MayStart {
        game: String,
        profile: String,
        concerns: Vec<before_start::Concern>,
    },
    SaveLocations(Result<()>),
    Achievements(achievements::Looked),
    Captures(Vec<bohca_core::captures::Capture>),
    CaptureOpened(Result<()>),
    Review(Result<review::Picture>),
    ReviewSaved(Result<Option<PathBuf>>),
    AchievementAnswer(achievements::Asked),
    AchievementAccount {
        source: Source,
        result: Result<achievements::Visited>,
    },
    UploadArtwork {
        game: String,
        kind: ArtworkKind,
        result: Result<Option<MetadataResult>>,
    },
}
#[derive(Clone, Copy)]
enum FileAction {
    Export,
    Import,
    Backup,
    /// A file to look into, before it takes the place of the library.
    Restore,
    /// For another PC, with or without the pictures.
    Pack(bool),
    SaveReport,
}

async fn run(
    paths: DataPaths,
    mut commands: async_mpsc::Receiver<Command>,
    events: SyncSender<Event>,
    ctx: Wakeup,
    shutdown: Arc<AtomicBool>,
) -> Result<()> {
    paths.create()?;
    let mut db = Database::open(&paths.database)?;
    emit(
        &events,
        &ctx,
        Event::Storage(platform::inspect_storage_context(&paths)),
    );
    // A library in another folder has to be named again when Windows starts BOHCA.
    let default_root = DataPaths::resolve(None).map(|default| default.root).ok();
    let custom_data_dir =
        (default_root.as_ref() != Some(&paths.root)).then_some(paths.root.as_path());
    match platform::starts_with_windows(custom_data_dir) {
        Ok(enabled) => emit(&events, &ctx, Event::StartsWithWindows(enabled)),
        Err(error) => tracing::warn!(error = %error, "Windows startup list is not readable"),
    }
    let mut settings = db.settings()?;
    let mut report_text = String::new();
    bohca_core::i18n::set_language(settings.language);
    let providers = Providers::new()?;
    let mut sessions = sessions::Sessions::default();
    let mut saves = saves::Saves::new(&paths.root, &paths.backups);
    let mut outside = outside_play::Watch::default();
    let mut pcs = pc_sync::PcSync::new(&paths.root);
    let mut achievements = achievements::Achievements::new(paths.root.join("retro-achievements"));
    let mut achievement_accounts = achievements::Accounts::new(paths.root.join("auth"));
    emit(
        &events,
        &ctx,
        Event::AchievementAccounts(achievement_accounts.list()),
    );
    let mut family = steam_family::SteamFamily::new(paths.root.join("auth"), &db)?;
    emit(&events, &ctx, family.event());
    let mut downloads = downloads::Downloads::load(&db, &paths.root)?;
    emit(&events, &ctx, Event::Downloads(downloads.list()));
    let mut updates = updates::Watch::new(&paths.root, custom_data_dir)?;
    let mut tasks = JoinSet::new();
    let mut health_pending = connection_health::State::default();
    let mut last_health = Instant::now();
    // Since when the page lacks what a download in the background has brought.
    let mut behind_since: Option<Instant> = None;
    let mut together = TOGETHER;
    let mut last_look_back: Option<Instant> = None;
    let mut last_automatic = Instant::now()
        .checked_sub(Duration::from_secs(20))
        .unwrap_or_else(Instant::now);
    let mut metadata_turn = 0usize;
    let mut credential_revision = 0u64;
    let mut retry_failed_before = None;
    let mut metadata_plan: Option<auto_metadata::Plan> = None;
    let mut pending_playnite: Option<bohca_core::playnite::PlayniteLibrary> = None;
    let mut scans: HashMap<Source, Arc<AtomicBool>> = HashMap::new();
    let mut gog_verify: Option<Arc<AtomicBool>> = None;
    let mut active_accounts = HashSet::new();
    let mut disconnect_after_cancel = HashSet::new();
    let mut jobs: HashMap<i64, (Job, AbortHandle)> = HashMap::new();
    let mut cache_running = false;
    let mut last_cache = Instant::now();
    let mut emulated_again = false;
    let mut own_emulators = emulators::Emulators::new(&paths.root, &mut tasks);
    let mut known_emulators: Option<Vec<Installed>> = None;
    let mut own_mods = mods::Mods::new(&paths.root);
    let mut wished = wishes::Wishes::load(&db, &settings);
    let mut friends = friends::Friends::default();
    let mut known_facts = facts::Facts::default();
    let mut starts = HashMap::new();
    let mut discord = discord::Discord::default();
    let mut clips = clips::Clips::new(&paths, &events, &ctx);
    let mut frames = frames::Frames::default();
    let mut moments = moments::Moments::new();
    emit(
        &events,
        &ctx,
        Event::FramesAllowed(platform::frames::allowed()),
    );
    let mut library_backups = library_backups::Backups::new(&paths.database, &paths.backups);
    let mut mods_game = String::new();
    let mut told_mods = mods::State::default();
    let mut told_emulators = emulators::State::default();
    let mut last_access_refresh = Instant::now();
    let mut cached_identity: Option<bohca_core::identity::CandidateReport> = None;
    let mut news = Archive::open(&paths.root.join("news.json"));
    let mut media_cache: HashMap<String, bohca_metadata::GameMediaBundle> = HashMap::new();
    let network = Arc::new(Semaphore::new(6));
    emit(&events, &ctx, Event::Settings(settings.clone()));
    credentials(&events, &ctx);
    noticing::show(&db, &events, &ctx);
    let mut unlocked = noticing::Unlocked::known(&db);
    let mut search = noticing::Search::default();
    if let Err(error) = sessions.resume(&db, &mut tasks) {
        tracing::warn!(error=%error, "Playtime from before the restart could not be continued");
    }
    if !sessions.any() {
        own_mods.tidy();
    }
    if let Err(error) = db.forget_deleted() {
        tracing::warn!(error=%error, "Deleted itch.io games could not be looked for");
    }
    let mut care = care::Care::new(&paths.root, &db, &mut tasks);
    emit(&events, &ctx, Event::Placed(care::shown(&db)?));
    refresh(&db, &events, &ctx, &mut cached_identity)?;
    // Reads one file that is there already, so it does not wait for a scan.
    galaxy_library::look(&mut tasks);
    if settings.sync_on_start {
        start_scan(
            Source::Steam,
            &settings,
            &mut db,
            &mut scans,
            &mut tasks,
            false,
        )?;
        if !settings.rom_folders.is_empty() {
            let console_games = Source::Emulated;
            start_scan(
                console_games,
                &settings,
                &mut db,
                &mut scans,
                &mut tasks,
                false,
            )?;
        }
    }
    // Unit worker tests never probe the signed-in user's real credentials.
    #[cfg(not(test))]
    if settings.check_connections_on_start
        && let Err(error) = connection_health::start(
            (&paths, &settings),
            &db,
            &mut tasks,
            &mut scans,
            (&providers, &events, &ctx),
            &mut health_pending,
            connection_health::Request::Automatic,
        )
    {
        emit(
            &events,
            &ctx,
            Event::Error(t!(
                "worker.connection_checks_unavailable_library",
                error = format_args!("{:#}", error)
            )),
        );
    }
    let running = sessions.running().into_iter().map(|(game, _)| game);
    let mut companions = companions::Companions::new(running);
    let mut screens = screens::Screens::new(&paths.root);
    let mut drives = platform::storage::drive_letters();
    let mut interval = tokio::time::interval(Duration::from_millis(500));
    loop {
        if shutdown.load(Ordering::Relaxed) {
            break;
        }
        for game in sessions.just_gone() {
            emit(&events, &ctx, Event::GameGone(game));
        }
        if let Some(playing) = sessions.news() {
            companions.follow(&settings, &playing, &mut tasks);
            discord.playing(&playing, now());
            tell_discord(&mut discord, &db, &settings);
            clips.follow(&settings, &sessions, &db);
            frames.follow(&settings, &sessions);
            moments.follow(&settings, &sessions, &db);
            emit(&events, &ctx, Event::Playing(playing));
        }
        clips.tell(&mut db, &events, &ctx);
        // A game that waited its turn is treated as if it had been asked for now.
        let in_line = (care.next_in_line()).map(|(source, source_id, act)| Command::Care {
            source,
            source_id,
            act,
        });
        tokio::select! {
                    command=async {match in_line {Some(command)=>Some(command),None=>commands.recv().await}}=>{
                        let Some(command)=command else {break};
                        let result=(||->Result<bool>{
                            if settings.offline && matches!(&command, Command::QueueMissing{..} | Command::SearchHltb{..} | Command::Offer{..} | Command::AutoMetadata | Command::ConnectAccount{..} | Command::SteamOwned | Command::Search{..} | Command::ApproveMatch{..} | Command::Preview{..} | Command::OpenTrailer{..}) { anyhow::bail!(t!("worker.offline_mode_disable_it_in_settings")); }
                            match command {
                                Command::FrameRates(game)=>{emit(&events,&ctx,Event::FrameRates{rates:db.frame_rates(&game)?,game});return Ok(false);},
                                Command::Achievements(game)=>{
                                    emit(&events,&ctx,match game {
                                        Some(game)=>Event::Achievements{sets:db.achievements(&game)?,game},
                                        None=>Event::AchievementOverview(db.achievement_overview()?),
                                    });
                                    return Ok(false);
                                },
                                Command::MarkAchievement{source,source_id,key,mark}=>{
                                    if db.mark_achievement((source,&source_id),&key,mark)? {emit(&events,&ctx,Event::AchievementsChanged);}
                                    return Ok(false);
                                },
                                Command::Notices(act)=>{noticing::act(&mut db,&act,&events,&ctx);return Ok(false);},
                                Command::PcSync(act)=>{pcs.act(act,&mut tasks)?;return Ok(false);},
                                Command::PrepareOverlay{game,preview}=>{
                                    let (session_seconds,idle_seconds,folders)=sessions.live_info(&game).unwrap_or_else(||(0,0,sessions.all_folders()));
                                    let achievements=db.achievements(&game)?;
                                    let rate=frames.so_far(&game);
                                    tasks.spawn_blocking(move||{
                                        let target=platform::overlay::inspect_foreground();
                                        let anticheat=platform::overlay::active_anticheat(&folders);
                                        let program=platform::process_monitor::program_file(target.pid);
                                        let heat=platform::frames::heat();
                                        Task::OverlayCheck{game,preview,session_seconds,idle_seconds,achievements,target,anticheat,program,rate,heat}
                                    });
                                    return Ok(false);
                                },
                                Command::AllowFrames=>{
                                    tasks.spawn_blocking(||Task::FramesAsked(platform::frames::ask()));
                                    return Ok(false);
                                },
                                Command::SaveClip=>{clips.save();return Ok(false);},
                                Command::CloseGame{game,force}=>{
                                    let Some(programs)=sessions.programs(&game) else {return Ok(false)};
                                    tasks.spawn_blocking(move||{
                                        use platform::close_game::{ask_to_close,end_programs};
                                        let closed=if force {end_programs(&programs)} else {ask_to_close(&programs)};
                                        Task::GameClose{game,closed}
                                    });
                                    return Ok(false);
                                },
                                Command::PauseCount{game,paused}=>{
                                    sessions.pause(&game,paused);
                                    sessions.save(&db)?;
                                    emit(&events,&ctx,Event::Paused(sessions.paused()));
                                    return Ok(false);
                                },
                                Command::PickCompanion(game)=>{
                                    tasks.spawn_blocking(move||Task::CompanionPicked{
                                        game,
                                        path:rfd::FileDialog::new()
                                            .set_title(t!("companions.choose"))
                                            .add_filter(t!("worker.windows_executable"),&["exe"])
                                            .pick_file(),
                                    });
                                    return Ok(false);
                                },
                                Command::Shortcut{game,place}=>{
                                    let game=find_game(&db,&game)?;
                                    let (root,library)=(paths.root.clone(),custom_data_dir.map(Path::to_owned));
                                    tasks.spawn_blocking(move||Task::Shortcut(ways_in::create(&root,library.as_deref(),&game,place)));
                                    return Ok(false);
                                },
                                Command::ShowRecent(ids)=>{
                                    let games=ids.iter().filter_map(|id|db.game(id).transpose()).collect::<Result<Vec<_>>>()?;
                                    let (root,library)=(paths.root.clone(),custom_data_dir.map(Path::to_owned));
                                    tasks.spawn_blocking(move||Task::RecentShown(ways_in::show(&root,library.as_deref(),&games)));
                                    return Ok(false);
                                },
                                Command::TakeOverlayScreenshot{title,rect}=>{
                                    let dir=paths.captures.clone();
                                    tasks.spawn_blocking(move||{
                                        let result=moments::save_picture(&title,rect,&dir).map_err(|error|format!("{error:#}"));
                                        Task::OverlayScreenshot(result)
                                    });
                                    return Ok(false);
                                },
                                Command::PictureOfGame=>{
                                    let running:Vec<_>=sessions.running().into_iter()
                                        .filter_map(|(game,folders)|Some((find_game(&db,&game).ok()?.title,folders)))
                                        .collect();
                                    let dir=paths.captures.clone();
                                    tasks.spawn_blocking(move||{
                                        let taken=moments::picture_of_any(&running,&dir);
                                        // Heard at once, while the game covers everything else.
                                        platform::overlay::tone(taken.is_ok());
                                        Task::GamePicture(taken)
                                    });
                                    return Ok(false);
                                },
                                Command::PickGameMusic(game)=>{
                                    tasks.spawn_blocking(move||Task::GameMusic{
                                        game,
                                        path:rfd::FileDialog::new()
                                            .set_title(t!("modals.choose_game_music"))
                                            .add_filter(t!("modals.audio_files"),&["mp3","wav","flac","m4a","aac","wma","ogg"])
                                            .pick_file(),
                                    });
                                    return Ok(false);
                                },
                                Command::Captures=>{
                                    let owners=bohca_core::captures::Owners::new(&db.library()?,&db.hidden_copies()?);
                                    let dir=paths.captures.clone();
                                    tasks.spawn_blocking(move||Task::Captures(captures::find(&owners,&dir)));
                                    return Ok(false);
                                },
                                Command::OpenCapture(path)=>{
                                    tasks.spawn_blocking(move||Task::CaptureOpened(bohca_platform_windows::captures::open(&path)));
                                    return Ok(false);
                                },
                                Command::ShowCapture(path)=>{
                                    tasks.spawn_blocking(move||Task::CaptureOpened(bohca_platform_windows::captures::show_in_folder(&path)));
                                    return Ok(false);
                                },
                                Command::Review(year)=>{
                                    let facts=review::facts(&db,year)?;
                                    tasks.spawn_blocking(move||Task::Review(review::draw(&facts)));
                                    return Ok(false);
                                },
                                Command::SaveReview{year,png}=>{
                                    tasks.spawn_blocking(move||Task::ReviewSaved(review::save(year,&png)));
                                    return Ok(false);
                                },
                                Command::Activity=>{
                                    let (first,last)=crate::ui::calendar::calendar_days(db.today()?);
                                    emit(&events,&ctx,Event::Activity(db.activity(first,last)?));
                                    return Ok(false);
                                },
                                Command::OpenFirmwareFolder(folder)=>{
                                    tasks.spawn_blocking(move||Task::CaptureOpened(platform::firmware::open_folder(&folder)));
                                    return Ok(false);
                                },
                                Command::Fix(fix)=>{
                                    tasks.spawn_blocking(move||Task::CaptureOpened(fix.run()));
                                    return Ok(false);
                                },
                                Command::Sizes(sizes)=>{
                                    db.store_sizes(&sizes)?;
                                    behind_since.get_or_insert_with(Instant::now);
                                    return Ok(false);
                                },
                                Command::GamesOfFriend(friend)=>{
                                    friends::ask_for_games(friend,&settings,&mut tasks);
                                    return Ok(false);
                                },
                                Command::CheckConnections(only)=>{
                                    connection_health::start((&paths,&settings),&db,&mut tasks,&mut scans,(&providers,&events,&ctx),&mut health_pending,connection_health::Request::Manual(only.as_deref()))?;
                                    last_health=Instant::now();return Ok(false);
                                },
                                Command::NativeAccount{source,interactive}=>{
                                    ensure!(matches!(source,Source::Steam|Source::Xbox|Source::Amazon),t!("common.unsupported_native_account"));
                                    ensure!(interactive.is_none()||!settings.offline,t!("worker.offline_mode_disable_it_to_sign"));
                                    ensure!(!scans.contains_key(&source),t!("worker.a_source_operation_is_already_running"));
                                    let cancel=Arc::new(AtomicBool::new(false)); scans.insert(source,cancel.clone());
                                    emit(&events,&ctx,Event::AccountActivity{source,busy:true});
                                    emit(&events,&ctx,Event::AccountProgress(AccountProgress{source,state:AccountState::Connecting,message:if interactive.is_none(){t!("worker.clearing_only_bohcas_provider_session").into()}else{t!("worker.verifying_provider_identity_sign_in_on").into()}}));
                                    let profile=paths.root.join("auth").join(source.key());
                                    tasks.spawn_blocking(move||{
                                        #[cfg(windows)]
                                        let result=if let Some(interactive)=interactive {bohca_connectors::native_accounts::connect(source,profile,interactive,cancel).map(Some)}else{bohca_connectors::native_accounts::disconnect(source,profile,cancel).map(|()|None)};
                                        #[cfg(not(windows))]
                                        let result=Err(anyhow::anyhow!(t!("worker.windows_required")));
                                        Task::NativeAccount{source,result}
                                    });
                                },
                                Command::OpenStore(source)=>platform::open_store(source)?,
                                Command::InstallGame{source,source_id}=>{
                                    let games=db.library()?;
                                    let game=games.iter().find(|g|g.records.iter().any(|r|r.source==source&&r.source_id==source_id));
                                    platform::open_install_target(source,&source_id,game.map_or(&[],|g|&g.records))?;
                                },
                                Command::UninstallGame{source,source_id}=>platform::open_uninstall_target(source,&source_id)?,
                                Command::Offer{game,source,source_id,take}=>{let then=if take {Then::Take} else {Then::Show};downloads.ask(game,source,source_id,then,&mut tasks);return Ok(false);},
                                Command::Download(order)=>{
                                    let title=find_game(&db,&order.game)?.title;
                                    downloads.add(order,title)?;
                                    downloads.save(&mut db)?;
                                    emit(&events,&ctx,Event::Downloads(downloads.list()));
                                    return Ok(false);
                                },
                                Command::DownloadRule(rule)=>{downloads.rule(rule);return Ok(false);},
                                Command::DownloadAct{id,act}=>{
                                    downloads.act(&id,act)?;
                                    downloads.save(&mut db)?;
                                    emit(&events,&ctx,Event::Downloads(downloads.list()));
                                    return Ok(false);
                                },
                                Command::Care{source,source_id,act:care::Act::Stop}=>{care.stop(source,&source_id);return Ok(false);},
                                Command::CareForAll{games,act}=>{care.line_up(games,&act);return Ok(false);},
                                Command::SkipTheRest=>{care.skip_the_rest();return Ok(false);},
                                Command::Care{source,source_id,act}=>{
                                    // Among several, it has to be said which one is meant.
                                    let waited=care.leave_line(source,&source_id).then(||game_of(&db,source,&source_id).map(|game|game.title).unwrap_or_default());
                                    (||->Result<()>{
                                    db.forget_deleted()?;
                                    let placed=db.placed()?.into_iter().find(|p|p.is(source,&source_id)).context(t!("care.no_game_folder"))?;
                                    let game=game_of(&db,source,&source_id)?;
                                    ensure!(!sessions.is_followed(&game.id),t!("care.close_the_game_first"));
                                    ensure!(!downloads.is_open_for(&game.records),t!("downloads.already_in_the_list",title=game.title));
                                    care.ensure_free()?;
                                    if !matches!(act,care::Act::LookForUpdate) {own_mods.leave(&game)?;}
                                    let mut ask=|then|{
                                        ensure!(!settings.offline,t!("downloads.bohca_is_offline"));
                                        downloads.ask(game.id.clone(),source,source_id.clone(),then,&mut tasks);
                                        Ok(())
                                    };
                                    match act {
                                        care::Act::LookForUpdate=>ask(Then::Compare{quietly:false})?,
                                        care::Act::Update=>ask(Then::Fetch(Why::Update))?,
                                        care::Act::Repair=>if !care.check(&placed,&mut tasks)? {
                                            // Installers bring their own checks.
                                            ensure!(!settings.offline,t!("downloads.bohca_is_offline"));
                                            downloads.ask(game.id.clone(),source,source_id,Then::Fetch(Why::Repair),&mut tasks);
                                        },
                                        care::Act::Move(library)=>{
                                            let by_path=game.profiles.iter().any(|profile|matches!(&profile.target,LaunchTarget::Executable{path,..} if path.starts_with(&placed.folder)&&*path!=placed.program));
                                            care.relocate(&placed,library,by_path,&mut tasks)?;
                                        },
                                        care::Act::Uninstall{everything}=>care.uninstall(&placed,everything,&mut tasks)?,
                                        care::Act::Stop=>{},
                                    }
                                    Ok(())})().map_err(|error|match waited {Some(title)=>error.context(title),None=>error})?;
                                    return Ok(false);
                                },
                                Command::PickMoveFolder=>{
                                    let now=downloads::library(&settings);
                                    tasks.spawn_blocking(move||{
                                        let dialog=rfd::FileDialog::new().set_title(t!("care.choose_where_to_move"));
                                        Task::MoveFolder(if now.is_dir() {dialog.set_directory(now)} else {dialog}.pick_folder())
                                    });
                                    return Ok(false);
                                },
                                Command::PickGamesFolder=>{
                                    let now=downloads::library(&settings);
                                    tasks.spawn_blocking(move||{
                                        let dialog=rfd::FileDialog::new().set_title(t!("downloads.choose_the_folder_for_games"));
                                        Task::GamesFolder(if now.is_dir() {dialog.set_directory(now)} else {dialog}.pick_folder())
                                    });
                                    return Ok(false);
                                },
                                Command::PickRomFolder=>{
                                    tasks.spawn_blocking(||Task::RomFolder(rfd::FileDialog::new().set_title(t!("emulators.choose_a_folder_with_games")).pick_folder()));
                                    return Ok(false);
                                },
                                Command::PickEmulator=>{
                                    tasks.spawn_blocking(||Task::Emulator(rfd::FileDialog::new().set_title(t!("emulators.choose_the_program")).add_filter(t!("worker.windows_executable"),&["exe"]).pick_file()));
                                    return Ok(false);
                                },
                                Command::LookForEmulators=>{
                                    own_emulators.find(settings.emulator_programs.clone(),&mut tasks);
                                    if !settings.offline {own_emulators.look(false,&mut tasks);}
                                    return Ok(false);
                                },
                                Command::AskForNewerEmulators=>{
                                    ensure!(!settings.offline,t!("emulators.offline"));
                                    own_emulators.look(true,&mut tasks);
                                    return Ok(false);
                                },
                                Command::Emulator(emulator,act)=>{
                                    own_emulators.act(emulator,act,settings.offline,known_emulators.as_deref().unwrap_or_default(),&mut tasks)?;
                                    return Ok(false);
                                },
                                Command::StopEmulator=>{own_emulators.stop();return Ok(false);},
                                Command::Wishes(ask)=>{wished.ask(ask,&settings,&mut db,&mut tasks)?;return Ok(false);},
                                Command::Mods(ask)=>{
                                    if let mods::Ask::Open(game)=&ask {mods_game.clone_from(&game.id);}
                                    let runs=sessions.is_followed(&mods_game);
                                    if let Some(text)=own_mods.ask(ask,settings.offline,runs,&mut tasks)? {
                                        emit(&events,&ctx,Event::Notice(text));
                                    }
                                    return Ok(false);
                                },
                                Command::OpenItchApiKeys=>{platform::open_itch_api_keys_page()?;return Ok(false);},
                                Command::CancelSource(source)=>{if let Some(cancel)=scans.get(&source){cancel.store(true,Ordering::Relaxed);}},
                                Command::AchievementAccount{source,action}=>{
                                    ensure!(!settings.offline||action==achievements::Action::SignOut,t!("worker.offline_mode_disable_it_to_sign"));
                                    ensure!(!scans.contains_key(&source),t!("worker.a_source_operation_is_already_running"));
                                    let cancel=Arc::new(AtomicBool::new(false));
                                    if achievement_accounts.visit(source,action,(&db,&settings),cancel.clone(),&mut tasks)? {scans.insert(source,cancel);}
                                    emit(&events,&ctx,Event::AchievementAccounts(achievements.with_trouble(&achievement_accounts)));
                                    return Ok(false);
                                },
                                Command::SteamFamily(action)=>{
                                    ensure!(!settings.offline||action==steam_family::Action::SignOut,t!("worker.offline_mode_disable_it_to_sign"));
                                    family.visit(action,&mut tasks);
                                    emit(&events,&ctx,family.event());
                                    return Ok(false);
                                },
                                Command::VerifyGog=>{gog_verify.as_ref().context(t!("worker.start_gog_sign_in_first"))?.store(true,Ordering::Relaxed);return Ok(false);},
                                Command::ConnectAccount{source,interactive}=>{
                                    ensure!(matches!(source,Source::Epic|Source::Gog|Source::Amazon|Source::Xbox|Source::Itch),t!("worker.account_connection_unavailable"));
                                    ensure!(!scans.contains_key(&source),t!("worker.a_source_operation_is_already_running"));
                                    let cancel=Arc::new(AtomicBool::new(false));
                                    let verify=Arc::new(AtomicBool::new(false));
                                    if source==Source::Gog {gog_verify=Some(verify.clone());}
                                    let run=db.begin_sync(source,SnapshotScope::Account)?;
                                    scans.insert(source,cancel.clone());
                                    active_accounts.insert(source);
                                    emit(&events,&ctx,Event::AccountProgress(AccountProgress{source,state:if interactive{AccountState::Connecting}else{AccountState::Refreshing},message:t!("worker.opening_requested_account_connection").into()}));
                                    emit(&events,&ctx,Event::AccountActivity{source,busy:true});
                                    let tx=events.clone();let repaint=ctx.clone();
                                    let progress:bohca_connectors::accounts::Progress=Arc::new(move|p|{let _=tx.try_send(Event::AccountProgress(p));repaint();});
                                    if source==Source::Itch {
                                        let client_id=settings.itch_client_id.trim().to_string();
                                        let events_cred=events.clone();
                                        let ctx_cred=ctx.clone();
                                        tasks.spawn(async move {
                                            let result=async {
                                                let (mut token,from_oauth)=match platform::read_secret("itch_key")? {
                                                    Some(token) if !token.trim().is_empty() => (token,false),
                                                    _ if interactive && !client_id.is_empty() => {
                                                        let token=bohca_connectors::itch::oauth_pkce_login("https://api.itch.io",&client_id,&cancel).await?;
                                                        (token,true)
                                                    }
                                                    _ => {
                                                        anyhow::bail!(t!("worker.save_an_itch_io_personal_api"));
                                                    }
                                                };
                                                let inv_res=bohca_connectors::itch::fetch_owned_inventory("https://api.itch.io",&token,&cancel,Some(&progress)).await;
                                                if from_oauth && inv_res.is_ok() {
                                                    platform::save_secret("itch_key",&token)?;
                                                    credentials(&events_cred,&ctx_cred);
                                                }
                                                token.clear();
                                                inv_res
                                            }.await;
                                            Task::AccountSync{run,source,result}
                                        });
                                    } else {
                                        let profile=paths.root.join("auth").join(source.key());
                                        let market=settings.store_market.clone();
                                        tasks.spawn_blocking(move||{
                                            let result=if source==Source::Epic {bohca_connectors::epic::connect(profile,interactive,cancel,progress)}
                                            else if source==Source::Gog {bohca_connectors::accounts::gog(profile,interactive,verify,cancel,progress)}
                                            else {
                                                #[cfg(windows)]
                                                {bohca_connectors::native_accounts::sync(source,profile,interactive,market,cancel)}
                                                #[cfg(not(windows))]
                                                {Err(anyhow::anyhow!(t!("worker.windows_required")))}
                                            };
                                            Task::AccountSync{run,source,result}
                                        });
                                    }
                                },
                                Command::DisconnectAccount(source)=>{
                                    if let Some(cancel)=scans.get(&source) {
                                        ensure!(active_accounts.contains(&source),t!("worker.wait_for_the_local_scan_or"));
                                        disconnect_after_cancel.insert(source);
                                        cancel.store(true,Ordering::Relaxed);
                                        emit(&events,&ctx,Event::AccountProgress(AccountProgress{source,state:AccountState::NeedsUserAction,message:t!("worker.cancelling_account_operation_before").into()}));
                                        return Ok(false);
                                    }
                                    disconnect_account(source,&paths,&db,&mut scans,&mut tasks,&events,&ctx)?;
                                },
                                Command::ImportAccount{source,label}=>{
                                    ensure!(bohca_connectors::account_capabilities(source).manual_import,t!("worker.manual_inventory_import_unavailable"));
                                    ensure!(!label.is_empty() && label.len()<=64 && label.chars().all(|c|c.is_ascii_alphanumeric()||matches!(c,'_'|'-')),t!("worker.enter_an_account_label_using_1"));
                                    ensure!(!scans.contains_key(&source),t!("worker.a_source_operation_is_already_running"));
                                    let cancel=Arc::new(AtomicBool::new(false));scans.insert(source,cancel.clone());
                                    let run=db.begin_sync(source,SnapshotScope::ImportedAccount)?;
                                    tasks.spawn_blocking(move||{
                                        let result=(||->Result<Option<ManualAccountInventory>>{
                                            let Some(path)=rfd::FileDialog::new().set_title(t!("worker.choose_exported_library_json_not_a")).add_filter(t!("worker.library_inventory_json"),&["json"]).pick_file() else{return Ok(None);};
                                            Ok(Some(bohca_connectors::account_import::read(source,&path,&cancel)?))
                                        })();Task::AccountImport{run,source,label,result}
                                    });
                                },
                                Command::SyncFields{run,after}=>{emit(&events,&ctx,Event::SyncFields{run,after,fields:db.sync_fields(run,after)?});return Ok(false);},
                                Command::IdentityDecision{left,right,decision}=>db.decide_identity(&left,&right,decision.as_deref())?,
                                Command::Preview{key,url}=>{let client=providers.clone();let permit=network.clone();tasks.spawn(async move{let _permit=permit.acquire_owned().await;Task::Thumbnail{path:key,result:client.preview(&url).await}});return Ok(false);},
                                Command::PreviewSized{key,url,max_w,max_h}=>{
                                    if settings.offline {
                                        emit(&events,&ctx,Event::Thumbnail{path:key,result:Err(t!("worker.offline_mode").into())});
                                        return Ok(false);
                                    }
                                    let client=providers.clone();
                                    let permit=network.clone();
                                    tasks.spawn(async move{let _permit=permit.acquire_owned().await;Task::Thumbnail{path:key,result:client.preview_bounded(&url,max_w,max_h).await}});
                                    return Ok(false);
                                },
                                Command::LookForNews{apps,every}=>{
                                    let language=language();
                                    for app in apps {
                                        let looking=!settings.offline && !news.is_fresh(app,language,now(),every);
                                        emit(&events,&ctx,Event::News{app,stories:news.stories(app,language).to_vec(),looking,trouble:None});
                                        if looking {
                                            let client=providers.clone();
                                            let permit=network.clone();
                                            tasks.spawn(async move{let _permit=permit.acquire_owned().await;Task::News{app,language,result:client.news(app,language).await}});
                                        }
                                    }
                                    return Ok(false);
                                },
                                Command::LoadGameMedia{game,steam_app_id,title,trailer_url}=>{
                                    if let Some(bundle)=media_cache.get(&game).cloned(){
                                        emit(&events,&ctx,Event::GameMedia{game,media:Ok(bundle)});
                                        return Ok(false);
                                    }
                                    if settings.offline {
                                        emit(&events,&ctx,Event::GameMedia{game,media:Err(t!("worker.offline_mode").into())});
                                        return Ok(false);
                                    }
                                    let client=providers.clone();
                                    let permit=network.clone();
                                    tasks.spawn(async move{let _permit=permit.acquire_owned().await;Task::GameMedia{game,result:client.fetch_game_media(steam_app_id.as_deref(),&title,trailer_url.as_deref()).await}});
                                    return Ok(false);
                                },
                                Command::OpenTrailer{title,video_url,youtube_id,poster_url}=>{platform::open_trailer_player(paths.root.join("media_webview"),title,video_url,youtube_id,poster_url)?;return Ok(false);},
                                Command::RestoreHidden=>db.restore_hidden_games()?,
                                Command::OpenDesktopLibrary=>{platform::open_desktop_library()?;return Ok(false);},
                                Command::Reload=>{platform::clear_launch_cache();},
                                Command::Scan(source)=>start_scan(source,&settings,&mut db,&mut scans,&mut tasks,false)?,
                                Command::ScanConfirmed(source)=>start_scan(source,&settings,&mut db,&mut scans,&mut tasks,true)?,
                                Command::Cancel=>{metadata_plan=None;emit(&events,&ctx,Event::MetadataActivity(false));for cancel in scans.values(){cancel.store(true,Ordering::Relaxed);}abort_jobs(&mut jobs,None);db.cancel_jobs(None)?;settings.jobs_paused=true;db.save_settings(&settings)?;emit(&events,&ctx,Event::Settings(settings.clone()));emit(&events,&ctx,Event::Notice(t!("worker.cancellation_requested_automatic").into()));},
                                Command::CancelGame(game)=>{abort_jobs(&mut jobs,Some(&game));db.cancel_jobs(Some(&game))?;},
                                Command::PauseJobs(paused)=>{if paused{metadata_plan=None;emit(&events,&ctx,Event::MetadataActivity(false));}settings.jobs_paused=paused;if paused{abort_jobs(&mut jobs,None);db.pause_jobs()?;}db.save_settings(&settings)?;emit(&events,&ctx,Event::Settings(settings.clone()));},
                                Command::ResumeJobs(game)=>db.resume_cancelled(game.as_deref())?,
                                Command::CleanCache=>{ensure!(!cache_running,t!("worker.cache_maintenance_is_already_running"));start_cache(&paths,&db,settings.cache_limit_mib,true,&mut tasks)?;cache_running=true;last_cache=Instant::now();},
                                Command::QueueMissing{games,kinds,information,hltb}=>{
                                    let queued=smart_metadata::queue(&mut db,&games,&kinds,information,hltb)?;
                                    emit(&events,&ctx,Event::Notice(t!("worker.queued_missing_field_tasks_available", queued = queued)));
                                },
                                Command::SearchHltb{game,title}=>{
                                    let client=providers.clone();let permit=network.clone();
                                    tasks.spawn(async move {let _permit=permit.acquire_owned().await;Task::Hltb{game,result:client.search_hltb(&title).await}});
                                    return Ok(false);
                                },
                                Command::AutoMetadata=>{
                                    ensure!(metadata_plan.is_none(),t!("worker.metadata_matching_is_already_running"));
                                    let artwork=platform::read_secret("steamgriddb")?.is_some();
                                    let information=platform::read_secret("igdb_client_id")?.is_some()&&platform::read_secret("igdb_token")?.is_some();
                                    ensure!(artwork||information,t!("worker.add_metadata_keys_in_setup_first"));
                                    let (plan,queued)=auto_metadata::prepare(&mut db,artwork,information)?;
                                    emit(&events,&ctx,Event::Notice(t!("worker.queued_missing_metadata_tasks_checking", queued = queued, pending = plan.pending.len())));
                                    emit(&events,&ctx,Event::MetadataActivity(true));metadata_plan=Some(plan);
                                },
                                Command::Batch{games,provider,kinds,missing_only}=>{
                                    ensure!(games.len()<=100000 && kinds.len()<=4,t!("worker.batch_is_too_large"));
                                    let existing_jobs=db.jobs()?;let existing:std::collections::HashSet<_>=existing_jobs.iter().filter(|j|matches!(j.state.as_str(),"pending"|"running")).map(|j|(j.game_id.as_str(),j.provider.as_str(),j.asset_kind)).collect();let library:HashMap<_,_>=db.library()?.into_iter().map(|g|(g.id.clone(),g)).collect();
                                    let mut requests=vec![];let mut skipped=0;
                                    for id in games {let Some(game)=library.get(&id) else {continue;};
                                        if provider=="igdb" && db.external_id(&id,"igdb")?.is_none(){skipped+=1;continue;}
                                        if provider=="steamgriddb" && db.external_id(&id,"steamgriddb")?.is_none() && !game.records.iter().any(|r|r.source==Source::Steam){skipped+=1;continue;}
                                        for &kind in &kinds {
                                            if provider=="igdb" && kind!=ArtworkKind::Grid {continue;}
                                            if provider=="steamgriddb" && (db.artwork_locked(&id,kind)? || (missing_only && game.assets.iter().any(|a|a.kind==kind && a.path.is_file() && a.thumbnail.is_file()))){continue;}
                                            if existing.contains(&(id.as_str(),provider.as_str(),kind)){continue;}
                                            requests.push((id.clone(),kind));
                                        }
                                    }
                                    let queued=db.enqueue_assets(&provider,&requests)?;emit(&events,&ctx,Event::Notice(t!("worker.queued_tasks_games_need_a_confirmed", queued = queued, skipped = skipped)));
                                },
                                Command::PickExecutable(editing)=>{tasks.spawn_blocking(move||Task::PickExecutable{editing,path:rfd::FileDialog::new().add_filter(t!("worker.windows_executable"),&["exe"]).pick_file()});return Ok(false);},
                                Command::UploadArtwork{game,kind}=>{
                                    let root=paths.artwork.clone();
                                    let game_id=game.clone();
                                    tasks.spawn_blocking(move||{
                                        let Some(file_path)=rfd::FileDialog::new()
                                            .set_title(t!("worker.choose_custom_artwork_image"))
                                            .add_filter(t!("worker.images_png_jpg_jpeg_webp"),&["png","jpg","jpeg","webp"])
                                            .pick_file()
                                        else {
                                            return Task::UploadArtwork{game:game_id,kind,result:Ok(None)};
                                        };
                                        let res=(|| -> Result<Option<MetadataResult>> {
                                            let metadata=std::fs::metadata(&file_path)?;
                                            ensure!(metadata.len()<=30*1024*1024,t!("worker.artwork_file_exceeds_30_mib_limit"));
                                            let bytes=std::fs::read(&file_path)?;
                                            let (path,thumbnail)=bohca_metadata::store_local_asset(&bytes,&root,&game_id,kind)?;
                                            Ok(Some(MetadataResult{
                                                provider:"custom".into(),
                                                title:None,
                                                description:None,
                                                external_id:None,
                                                artwork:Some((path,thumbnail,file_path.to_string_lossy().into_owned())),
                                                fields:Default::default(),
                                            }))
                                        })();
                                        Task::UploadArtwork{game:game_id,kind,result:res}
                                    });
                                    return Ok(false);
                                },
                                Command::AddManual{title,target}=>{db.add_manual(&title,target)?;emit(&events,&ctx,Event::Notice(t!("worker.game_added_to_your_local_library").into()));},
                                Command::Edit{changes,step}=>{
                                    let regroups=changes.iter().any(|c|matches!(c.edit,Edit::Merge(_)|Edit::Unmerge(_)|Edit::Split(_)));
                                    if regroups && !jobs.is_empty() {
                                        give_back(&events,&ctx,step,changes);
                                        anyhow::bail!(t!("worker.wait_for_metadata_work_or_cancel"));
                                    }
                                    make_edits(&mut db,&events,&ctx,changes,step)?;
                                    // It may have been hidden or renamed.
                                    if sessions.any() {tell_discord(&mut discord,&db,&settings);}
                                },
                                Command::CheckForUpdates=>{
                                    ensure!(!settings.offline,t!("worker.offline_mode_disable_it_to_look"));
                                    if let Some(state)=updates.check(&mut tasks){emit(&events,&ctx,Event::Update(state));}
                                    return Ok(false);
                                },
                                Command::InstallUpdate=>{
                                    ensure!(!settings.offline,t!("worker.offline_mode_disable_it_to_download"));
                                    if let Some(state)=updates.install(&mut tasks){emit(&events,&ctx,Event::Update(state));}
                                    return Ok(false);
                                },
                                Command::StartWithWindows(enabled)=>{
                                    let changed=platform::set_start_with_windows(enabled,custom_data_dir);
                                    // Show what Windows really has, also after a failure.
                                    emit(&events,&ctx,Event::StartsWithWindows(platform::starts_with_windows(custom_data_dir)?));
                                    changed?;
                                    return Ok(false);
                                },
                                Command::RenameTag{old,new}=>db.rename_tag(&old,new.as_deref())?,
                                Command::Profile{game,target,replaces}=>{
                                    target.validate()?;
                                    let id=Uuid::new_v4().to_string();
                                    let old=match &replaces {
                                        Some(old)=>find_game(&db,&game)?.profiles.into_iter().find(|p|p.own && p.id==*old),
                                        None=>None,
                                    };
                                    let label=old.as_ref().map_or_else(||t!("worker.custom_executable").into(),|old|old.label.clone());
                                    let mut edits=vec![Edit::AddProfile(UserProfile{id:id.clone(),label,target})];
                                    if old.as_ref().is_none_or(|old|old.preferred) {edits.push(Edit::Prefer(Some(id)));}
                                    edits.extend(old.map(|old|Edit::RemoveProfile(old.id)));
                                    let changes=edits.into_iter().map(|edit|Change{games:vec![game.clone()],edit}).collect();
                                    make_edits(&mut db,&events,&ctx,changes,EditStep::New)?;
                                    // It may have been hidden or renamed.
                                    if sessions.any() {tell_discord(&mut discord,&db,&settings);}
                                },
                                Command::Launch{game,profile,anyway}=>{
                                    let game=find_game(&db,&game)?;let profile=game.profiles.iter().find(|p|p.id==profile).context(t!("worker.launch_profile_not_found"))?;ensure!(game.launchable(profile),t!("worker.store_copy_is_not_observed_installed"));
                                    let availability=platform::launch_availability(&game,profile); ensure!(availability==LaunchAvailability::Ready,"{}",availability.label());
                                    ensure!(!care.is_busy_with(&game.records)&&!downloads.installs_over(&game.records),t!("care.wait_for_the_work"));
                                    if !anyway && settings.look_before_start && !sessions.is_followed(&game.id) {
                                        let concerns=before_start::look(&game,profile,&db.placed()?);
                                        // Reading saves takes a moment, which nothing else waits for.
                                        if pcs.folder().is_some() {
                                            let others=saves::FromOthers{folder:pcs.folder(),saves:pcs.saves_elsewhere(&db.shared_names(&game.id)?)};
                                            if !others.saves.is_empty() {
                                                saves.look_elsewhere(Box::new(game.clone()),profile.id.clone(),concerns,others,&mut tasks);
                                                return Ok(false);
                                            }
                                        }
                                        if !concerns.is_empty() {
                                            emit(&events,&ctx,Event::BeforeStart{game:game.id.clone(),profile:profile.id.clone(),concerns});
                                            return Ok(false);
                                        }
                                    }
                                    let more=own_mods.ready(&game,&profile.target)?;
                                    if sessions.is_followed(&game.id) { platform::launch_with(&profile.target,&game.records,&more)?; return Ok(false); }
                                    let mut folders: Vec<PathBuf> = game
                                        .records
                                        .iter()
                                        // For added programs this is whatever folder they lie in, and
                                        // console games are files.
                                        .filter(|r| !matches!(r.source, Source::Manual | Source::Emulated))
                                        .flat_map(|r| r.installations.clone())
                                        .collect();
                                    if let LaunchTarget::Executable { path, .. } = &profile.target {
                                        folders.push(platform::place_of_executable(path));
                                    }
                                    let emulated = matches!(profile.target, LaunchTarget::Emulated { .. });
                                    if emulated {
                                        // Only this run of the emulator is for this game.
                                        folders.clear();
                                    }
                                    let session = db.start_session(&game.id, Some(&profile.id), emulated || !folders.is_empty())?;
                                    // Without folders nobody would know when the game is over.
                                    if let Some(screen)=screens.wanted(&settings,&game.id).filter(|_|emulated||!folders.is_empty())
                                        && let Err(error)=screens.change(screen,&session)
                                    {
                                        emit(&events,&ctx,Event::Error(format!("{error:#}")));
                                    }
                                    match platform::launch_with(&profile.target, &game.records, &more) {
                                        Ok(child) if child.is_none() && folders.is_empty() => {
                                            emit(&events, &ctx, Event::Notice(t!("worker.launched_bohca_does_not_know_this").into()));
                                        }
                                        Ok(child) => {
                                            emit(&events, &ctx, Event::Notice(t!("worker.launched_playtime_is_counted_while_the").into()));
                                            starts.insert(session.clone(), (profile.id.clone(), profile.target.clone(), folders.clone(), Instant::now()));
                                            sessions.follow(sessions::Start { game: game.id.clone(), session, outside: false, child, folders }, &mut tasks);
                                        }
                                        Err(error) => { screens.over(&session); db.end_session(&session, None, 0)?; return Err(error); }
                                    }
                                    if settings.look_before_start && !cfg!(test) && platform::gamepad::is_battery_low() {
                                        emit(&events, &ctx, Event::Notice(t!("before.controller_is_low").into()));
                                    }
                                },
                                Command::Saves { game, work } => {
                                    if matches!(work, saves::Work::Restore(_) | saves::Work::Bring { .. }) {
                                        ensure!(!sessions.is_followed(&game.id), t!("worker.close_the_game_before_restoring_its"));
                                    }
                                    if !cfg!(test) && !settings.offline {
                                        saves.refresh_list(&providers, &mut tasks);
                                    }
                                    let mut others = saves::FromOthers { folder: pcs.folder(), saves: Vec::new() };
                                    if others.folder.is_some() {
                                        others.saves = pcs.saves_elsewhere(&db.shared_names(&game.id)?);
                                    }
                                    let made = matches!(work, saves::Work::Back { .. });
                                    let shared = made.then(|| game.clone());
                                    saves.start(game, work, others, &mut tasks)?;
                                    if let Some(game) = shared {
                                        pcs.share_saves(*game.clone(), db.shared_names(&game.id)?, saves.places(), &mut tasks);
                                    }
                                    return Ok(false);
                                },
                                Command::Settings(value)=>{let value=*value;
                                    if value.steam_id!=settings.steam_id{
                                        health_pending.invalidate("steam_key");
                                        // Another person's achievements are not kept as this one's.
                                        if !settings.steam_id.is_empty() {db.forget_achievements(Source::Steam)?;}
                                    }
                                    if value.retro_name!=settings.retro_name {
                                        health_pending.invalidate("retro_key");
                                        // As above.
                                        if !settings.retro_name.is_empty() {db.forget_achievements(Source::Emulated)?;}
                                    }
                                    if (value.language,&value.steam_id,&value.steam_roots,&value.retro_name)!=(settings.language,&settings.steam_id,&settings.steam_roots,&settings.retro_name) {achievements.start_over();achievement_accounts.start_over();}
                                    if value.offline {metadata_plan=None;health_pending.suspend();emit(&events,&ctx,Event::MetadataActivity(false));}
                                    if value.offline && !settings.offline {for source in [Source::Steam,Source::Epic,Source::Gog,Source::Amazon,Source::Xbox,Source::Itch] {if let Some(cancel)=scans.get(&source){cancel.store(true,Ordering::Relaxed);}}}db.save_settings(&value)?;if (value.jobs_paused && !settings.jobs_paused) || (value.offline && !settings.offline){abort_jobs(&mut jobs,None);db.pause_jobs()?;}let emulation_changed=(&value.rom_folders,&value.emulator_programs,&value.emulator_ways)!=(&settings.rom_folders,&settings.emulator_programs,&settings.emulator_ways);
                                    let before=std::mem::replace(&mut settings,value);bohca_core::i18n::set_language(settings.language);wished.settings_changed(&before,&settings,&mut db,&mut tasks)?;friends.settings_changed(&before,&settings);
                                    if before.discord!=settings.discord {tell_discord(&mut discord,&db,&settings);}
                                    if (before.measure_frames,before.achievement_moment)!=(settings.measure_frames,settings.achievement_moment) {frames.follow(&settings,&sessions);moments.follow(&settings,&sessions,&db);}
                                    if (before.game_clips,before.clip_seconds)!=(settings.game_clips,settings.clip_seconds) {clips.follow(&settings,&sessions,&db);}emit(&events,&ctx,Event::Notice(t!("worker.settings_saved").into()));
                                    if emulation_changed {scan_emulated(&settings,&mut db,&mut scans,&mut tasks,&mut emulated_again)?;}
                                },
                                Command::Secret{slot,value}=>{
                                    platform::save_secret(&slot,&value)?;credentials(&events,&ctx);
                                    if slot=="steam_key" {friends.start_over(Source::Steam);}
                                    credential_revision=credential_revision.wrapping_add(1);
                                    if matches!(slot.as_str(),"steamgriddb"|"igdb_client_id"|"igdb_token"){retry_failed_before=Some(now());}
                                    let id=if slot.starts_with("igdb_"){"igdb"}else{slot.as_str()};
                                    health_pending.invalidate(id);
                                    if matches!(id,"steam_key"|"retro_key") {achievements.start_over();}
                                    emit(&events,&ctx,Event::ConnectionHealth(ConnectionHealth{id:id.into(),source:None,label:id.into(),status:ConnectionStatus::Unchecked,message:t!("worker.saved_online_verification_pending").into(),checked_at:now()}));
                                    connection_health::start((&paths,&settings),&db,&mut tasks,&mut scans,(&providers,&events,&ctx),&mut health_pending,connection_health::Request::Manual(Some(id)))?;
                                    emit(&events,&ctx,Event::Notice(t!("worker.credential_saved_verifying_provider").into()));return Ok(false);
                                },
                                Command::RemoveSecret(slot)=>{
                                    platform::remove_secret(&slot)?;credentials(&events,&ctx);
                                    credential_revision=credential_revision.wrapping_add(1);
                                    let id=if slot.starts_with("igdb_"){"igdb"}else{slot.as_str()};health_pending.invalidate(id);
                                    emit(&events,&ctx,Event::ConnectionHealth(ConnectionHealth{id:id.into(),source:None,label:id.into(),status:ConnectionStatus::Unchecked,message:t!("worker.key_removed_add_credentials_to_verify").into(),checked_at:now()}));return Ok(false);
                                },
                                Command::Search{game,provider,kind}=>{
                                    let title=find_game(&db,&game)?.title;let client=providers.clone();let permit=network.clone();
                                    if provider=="steamgriddb" {let key=secret("steamgriddb")?;tasks.spawn(async move {let _permit=permit.acquire_owned().await;Task::Search{game,provider,kind,result:client.search_sgdb(&key,&title).await}});}
                                    else if provider=="igdb" {let id=secret("igdb_client_id")?;let token=secret("igdb_token")?;tasks.spawn(async move {let _permit=permit.acquire_owned().await;Task::Search{game,provider,kind,result:client.search_igdb(&id,&token,&title).await}});}
                                    return Ok(false);
                                },
                                Command::ApproveMatch{game,provider,id,kind}=>{
                                    db.approve_identity(&game,&provider,&id.to_string())?;
                                    if provider=="steamgriddb" {let key=secret("steamgriddb")?;let client=providers.clone();let permit=network.clone();tasks.spawn(async move{let _permit=permit.acquire_owned().await;Task::Artwork{game,kind,result:client.sgdb_choices(&key,&id.to_string(),kind).await}});}
                                    else {db.enqueue(&game,&provider)?;}
                                },
                                Command::ChooseArtwork{game,url,kind}=>{for job in db.jobs()?.into_iter().filter(|j|j.game_id==game && j.asset_kind==kind && j.provider=="steamgriddb"){if let Some((_,handle))=jobs.remove(&job.id){handle.abort();}db.cancel_job(job.id)?;}db.enqueue_asset(&game,"steamgriddb",kind,Some(&url))?;},
                                Command::Enqueue{game,provider,kind}=>db.enqueue_asset(&game,&provider,kind,None)?,
                                Command::RetryFailed=>{for job in db.jobs()?.into_iter().filter(|j|j.state=="failed"){db.enqueue_asset(&job.game_id,&job.provider,job.asset_kind,job.selected_url.as_deref())?;}},
                                Command::Packages=>{tasks.spawn_blocking(||Task::Packages(platform::packaged_apps()));return Ok(false);},
                                Command::ImportPackage(app)=>{
                                    let run=db.begin_sync(Source::Xbox,SnapshotScope::Local)?;
                                    db.apply_snapshot(run,&Snapshot{source:Source::Xbox,scope:SnapshotScope::Local,complete:false,warnings:vec![t!("worker.user_selected_installed_application").into()],games:vec![DiscoveredGame { identities: Default::default(),source_id:app.aumid.clone(),title:app.title,install_path:Some(app.path),executable:None,launch:Some(LaunchTarget::WindowsApp{aumid:app.aumid}),owned:false,subscription:false,imported_playtime_seconds:None}]})?;
                                },
                                Command::SteamOwned=>{
                                    ensure!(!scans.contains_key(&Source::Steam),t!("worker.a_steam_operation_is_already_running"));let key=secret("steam_key")?;let id=settings.steam_id.clone();let run=db.begin_sync(Source::Steam,SnapshotScope::Account)?;let client=providers.clone();let permit=network.clone();
                                    scans.insert(Source::Steam,Arc::new(AtomicBool::new(false)));
                                    tasks.spawn(async move{let _permit=permit.acquire_owned().await;Task::Scan{run,source:Source::Steam,allow_large_removals:false,steam_id:Some(id.clone()),result:client.steam_owned(&key,&id).await}});
                                },
                                Command::AmazonCached=>{
                                    ensure!(!scans.contains_key(&Source::Amazon),t!("worker.an_amazon_operation_is_already_running"));
                                    let amazon=bohca_connectors::Amazon{database:platform::amazon_database_path()?};
                                    let run=db.begin_sync(Source::Amazon,SnapshotScope::CachedAccount)?;let cancel=Arc::new(AtomicBool::new(false));scans.insert(Source::Amazon,cancel.clone());
                                    tasks.spawn_blocking(move||Task::Scan{run,source:Source::Amazon,allow_large_removals:false,steam_id:None,result:amazon.cached_library(&cancel)});
                                },
                                Command::ImportPlayniteFile=>{
                                    ensure!(!scans.contains_key(&Source::Manual),t!("worker.wait_for_the_local_scan_before"));
                                    tasks.spawn_blocking(move||Task::Playnite((||->Result<Option<bohca_core::playnite::PlayniteLibrary>>{
                                        let Some(path)=rfd::FileDialog::new().set_title(t!("worker.choose_a_playnite_json_export_file")).add_filter("JSON",&["json"]).pick_file() else{return Ok(None);};
                                        Ok(Some(bohca_connectors::playnite::read(&path,&AtomicBool::new(false))?))
                                    })()));
                                    return Ok(false);
                                },
                                Command::ImportPlayniteFolder=>{
                                    ensure!(!scans.contains_key(&Source::Manual),t!("worker.wait_for_the_local_scan_before"));
                                    tasks.spawn_blocking(move||Task::Playnite((||->Result<Option<bohca_core::playnite::PlayniteLibrary>>{
                                        let mut dialog=rfd::FileDialog::new().set_title(t!("worker.choose_your_playnite_library_folder"));
                                        // Only to begin there; the person chooses.
                                        if let Some(folder)=bohca_connectors::playnite::installed_library() {dialog=dialog.set_directory(folder);}
                                        let Some(path)=dialog.pick_folder() else{return Ok(None);};
                                        Ok(Some(bohca_connectors::playnite::read(&path,&AtomicBool::new(false))?))
                                    })()));
                                    return Ok(false);
                                },
                                Command::ApplyPlaynite(options)=>{
                                    let library=pending_playnite.take().context(t!("worker.choose_a_playnite_export_first"))?;
                                    let recovery=paths.backups.join(format!("before-playnite-{}-{}.sqlite3",now(),Uuid::new_v4()));
                                    db.backup(&recovery)?;
                                    let report=db.apply_playnite(&library,options)?;
                                    let mut artwork_errors=0;
                                    if options.artwork {
                                        for game in &library.games {
                                            let Some(game_id)=report.games.get(&game.playnite_id) else{continue;};
                                            for (path,kind) in [(&game.cover,ArtworkKind::Grid),(&game.background,ArtworkKind::Hero),(&game.icon,ArtworkKind::Icon)] {
                                                let Some(path)=path else{continue;};
                                                if db.artwork_locked(game_id,kind)?{continue;}
                                                match import_artwork(&paths.artwork,path,game_id,kind) {
                                                    Ok(result)=>db.apply_metadata_kind(game_id,&result,false,kind)?,
                                                    Err(_)=>{artwork_errors+=1;}
                                                }
                                            }
                                        }
                                    }
                                    emit(&events,&ctx,Event::Notice(t!("worker.playnite_import_new_updated_linked", created = report.created, updated = report.updated, linked = report.linked, artwork_errors = artwork_errors, recovery = recovery.display())));
                                },
                                Command::LookInto(path)=>{let (paths,games)=(paths.clone(),db.library()?);tasks.spawn_blocking(move||Task::LookedInto(moving::look(path,&paths,&games)));return Ok(false);},
                                Command::RestoreNow(path)=>{
                                    ensure!(jobs.is_empty()&&scans.is_empty(),t!("worker.cancel_active_operations_before"));
                                    let paths=paths.clone();
                                    tasks.spawn_blocking(move||Task::RestoreReady(moving::ready(path,&paths)));
                                    return Ok(false);
                                },
                                Command::CheckPackages=>{let games=db.library()?;tasks.spawn_blocking(move||Task::MissingPackages(packages::missing(&games)));return Ok(false);},
                                Command::WriteReport(facts,names)=>{let logs=paths.logs.clone();tasks.spawn_blocking(move||Task::Report(report::write(&logs,&facts,names)));return Ok(false);},
                                Command::SaveReport(text)=>{report_text=text;let name=format!("bohca-report-{}.txt",now());tasks.spawn_blocking(move||Task::File{action:FileAction::SaveReport,path:rfd::FileDialog::new().add_filter("TXT",&["txt"]).set_file_name(name).save_file()});return Ok(false);},
                                Command::PackForAnotherPc(pictures)=>{tasks.spawn_blocking(move||Task::File{action:FileAction::Pack(pictures),path:rfd::FileDialog::new().add_filter("BOHCA",&[moving::ENDING]).set_file_name(format!("bohca-library.{}",moving::ENDING)).save_file()});return Ok(false);},
                                Command::ExportJson|Command::ImportJson|Command::Backup|Command::Restore=>{
                                    let action=match command{Command::ExportJson=>FileAction::Export,Command::ImportJson=>FileAction::Import,Command::Backup=>FileAction::Backup,_=>FileAction::Restore};
                                    let backups=paths.backups.clone();
                                    tasks.spawn_blocking(move||{
                                        let dialog=rfd::FileDialog::new();let path=match action {FileAction::Export=>dialog.add_filter("BOHCA JSON",&["json"]).set_file_name(format!("bohca-{}.json",now())).save_file(),FileAction::Import=>dialog.add_filter("BOHCA JSON",&["json"]).pick_file(),FileAction::Backup=>dialog.add_filter(t!("worker.sqlite_backup"),&["sqlite3"]).set_file_name(format!("bohca-{}.sqlite3",now())).save_file(),FileAction::Restore=>dialog.add_filter(t!("worker.sqlite_backup"),&["sqlite3","db",moving::ENDING]).set_directory(backups).pick_file(),FileAction::Pack(_)|FileAction::SaveReport=>None};Task::File{action,path}
                                    });return Ok(false);
                                },
                            }Ok(true)
                        })();
                        match result{Ok(true)=>{cached_identity = None; if let Err(e)=refresh(&db,&events,&ctx,&mut cached_identity){emit(&events,&ctx,Event::Error(format!("{e:#}")));}},Ok(false)=>{},Err(e)=>emit(&events,&ctx,Event::Error(format!("{e:#}")))}
                    },
                    task=tasks.join_next(),if !tasks.is_empty()=>{
                        let Some(Ok(task))=task else {continue};
                        let result=(||->Result<bool>{match task {
                            Task::NativeAccount{source,result}=>{
                                let cancelled=scans.remove(&source).is_some_and(|c|c.load(Ordering::Relaxed));
                                emit(&events,&ctx,Event::AccountActivity{source,busy:false});
                                let result=if cancelled{Err(AccountFailure::Cancelled.into())}else{result};
                                let (state,message)=match result {
                                    Ok(Some(identity))=>{
                                        friends.signed_in(source);
                                        if source==Source::Steam && settings.steam_id.is_empty(){settings.steam_id=identity.id.clone();db.save_settings(&settings)?;health_pending.invalidate("steam_key");emit(&events,&ctx,Event::Settings(settings.clone()));}
                                        (AccountState::AuthenticatedLimited,t!("worker.signed_in_as_verified_provider_id", label = identity.label, id = identity.id))},
                                    Ok(None)=>{
                                        friends.start_over(source);
                                        (AccountState::NotConnected,t!("worker.bohca_session_cleared_other").into())},
                                    Err(error)=>(match error.downcast_ref::<AccountFailure>(){Some(AccountFailure::Expired)=>AccountState::Expired,Some(AccountFailure::Cancelled)=>AccountState::NeedsUserAction,_=>AccountState::TemporarilyUnavailable},format!("{error:#}")),
                                };
                                emit(&events,&ctx,Event::AccountProgress(AccountProgress{source,state,message}));
                                return Ok(false);
                            },
                            Task::AccountDisconnected{source,result}=>{
                                scans.remove(&source);emit(&events,&ctx,Event::AccountActivity{source,busy:false});
                                friends.start_over(source);
                                db.disconnect_snapshot(source)?;
                                let health=ConnectionHealth{id:source.key().into(),source:Some(source),label:source.name().into(),status:ConnectionStatus::Unchecked,message:t!("worker.disconnected_from_bohca_historical").into(),checked_at:now()};
                                health_pending.observe(health.clone());emit(&events,&ctx,Event::ConnectionHealth(health));
                                if let Err(error)=result {
                                    emit(&events,&ctx,Event::AccountProgress(AccountProgress{source,state:AccountState::NotConnected,message:t!("worker.bohca_association_removed_but_local").into()}));
                                    return Err(error);
                                }
                                emit(&events,&ctx,Event::AccountProgress(AccountProgress{source,state:AccountState::NotConnected,message:t!("worker.bohca_account_session_cleared_games").into()}));
                            },
                            Task::AccountSync{run,source,result}=>{
                                cached_identity = None;
                                if result.is_ok() {friends.signed_in(source);}
                                active_accounts.remove(&source);
                                let cancelled=scans.remove(&source).is_some_and(|c|c.load(Ordering::Relaxed));
                                if source==Source::Gog {gog_verify=None;}
                                emit(&events,&ctx,Event::AccountActivity{source,busy:false});
                                let result=if cancelled {Err(AccountFailure::Cancelled.into())} else {result};
                                let applied=result.and_then(|inventory| {
                                    db.apply_connected_inventory(run,&inventory)?;
                                    Ok((inventory.inventory.snapshot.games.len(),inventory.pages,inventory.complete,inventory.inventory.snapshot.warnings.iter().find(|w|w.starts_with(bohca_core::i18n::text_start("connectors.xbox_catalog_coverage_is_partial"))).cloned()))
                                });
                                match applied {
                                    Ok((count,pages,complete,coverage))=>{
                                        let health=ConnectionHealth{id:match source{Source::Itch=>"itch_key",Source::Steam=>"steam_key",_=>source.key()}.into(),source:Some(source),label:source.name().into(),status:ConnectionStatus::Active,message:t!("worker.active_account_identity_and_requested").into(),checked_at:now()};
                                        health_pending.observe(health.clone());emit(&events,&ctx,Event::ConnectionHealth(health));
                                        emit(&events,&ctx,Event::AccountProgress(AccountProgress{source,state:if source==Source::Xbox&&!complete{AccountState::AuthenticatedLimited}else{AccountState::Connected},message:t!("worker.verified_and_reconciled_positive", count = count, pages = pages, complete = if complete {t!("worker.requested_provider_inventory")}else{t!("worker.partial_query_coverage_previous")}, coverage = coverage.as_deref().unwrap_or(t!("worker.missing_metadata_is_handled_by_your")))}));
                                    },
                                    Err(e)=>{
                                        let state=match e.downcast_ref::<AccountFailure>() {Some(AccountFailure::Expired)=>AccountState::Expired,Some(AccountFailure::Cancelled)=>AccountState::NeedsUserAction,Some(AccountFailure::LibraryUnavailable)=>AccountState::AuthenticatedLimited,_=>AccountState::TemporarilyUnavailable};
                                        let message=format!("{e:#}");
                                        db.fail_sync(run,source,&message)?;db.account_failure(source,state,&message)?;
                                        emit(&events,&ctx,Event::AccountProgress(AccountProgress{source,state,message:message.clone()}));
                                        if !e.downcast_ref::<AccountFailure>().is_some_and(|failure|matches!(failure,AccountFailure::Cancelled)) {emit(&events,&ctx,Event::Error(message));}
                                    }
                                }
                                if disconnect_after_cancel.remove(&source) {
                                    disconnect_account(source,&paths,&db,&mut scans,&mut tasks,&events,&ctx)?;
                                }
                            },
                            Task::AccountImport{run,source,label,result}=>{
                                cached_identity = None;
                                let cancelled=scans.remove(&source).is_some_and(|c|c.load(Ordering::Relaxed));
                                let result=if cancelled{Err(anyhow::anyhow!(t!("worker.import_cancelled_previous_library")))}else{result};
                                match result {
                                    Ok(Some(inventory))=>{if let Err(e)=db.apply_imported_inventory(run,&inventory,&label){db.fail_sync(run,source,&format!("{e:#}"))?;return Err(e);}emit(&events,&ctx,Event::Notice(t!("worker.imported_snapshot_observations_account", source = source.name(), games = inventory.snapshot.games.len())));},
                                    Ok(None)=>db.fail_sync(run,source,t!("worker.file_selection_cancelled_previous"))?,
                                    Err(e)=>{db.fail_sync(run,source,&format!("{e:#}"))?;return Err(e);}
                                }
                            },
                            Task::Offer{game,source,source_id,then:then@(Then::Fetch(_)|Then::Compare{..}),result}=>{
                                let Some(placed)=db.placed()?.into_iter().find(|p|p.is(source,&source_id)) else {return Ok(false);};
                                let quietly=then==Then::Compare{quietly:true};
                                let is_news=care.compared(&placed,&result,&mut db)?;
                                let title=placed.title.clone();
                                emit(&events,&ctx,Event::Placed(care::shown(&db)?));
                                let failed=|error:&anyhow::Error|if matches!(error.downcast_ref::<AccountFailure>(),Some(AccountFailure::Expired)) {downloads::sign_in_text(source,false)} else {format!("{error:#}")};
                                let newer=db.placed()?.into_iter().any(|p|p.is(source,&source_id)&&p.newer.is_some());
                                match (then,result) {
                                    (_,Err(error)) if quietly=>tracing::info!(error=%format!("{error:#}"),"Looking for a newer version of a game failed"),
                                    (_,Err(error))=>emit(&events,&ctx,Event::Error(format!("{title}: {}",failed(&error)))),
                                    (Then::Fetch(why),Ok(offer)) if why==Why::Repair||newer=>{
                                        care.ensure_free()?;
                                        downloads.add(care::order(&placed,game,&offer,why)?,title)?;
                                        downloads.save(&mut db)?;
                                        emit(&events,&ctx,Event::Downloads(downloads.list()));
                                    },
                                    (_,Ok(_)) if newer=>if !quietly||is_news {emit(&events,&ctx,Event::Happened(NewNotice::new(NoticeKind::Game,t!("care.newer_version",title=title)).about(Some(game))));},
                                    (_,Ok(_))=>if !quietly {emit(&events,&ctx,Event::Told(t!("care.is_newest",title=title)));},
                                }
                                return Ok(false);
                            },
                            Task::Tidied(result)=>{care.tidied(result);return Ok(false);},
                            Task::Cared(result)=>{
                                let (source,source_id)=care.at().unwrap_or((Source::Manual,String::new()));
                                let news=care.ended(result,&mut db,&mut tasks)?;
                                emit(&events,&ctx,Event::Placed(care::shown(&db)?));
                                match news {
                                    care::News::Nothing=>return Ok(false),
                                    care::News::Tell(text)=>{emit(&events,&ctx,Event::Happened(NewNotice::new(NoticeKind::Game,text).about(game_of(&db,source,&source_id).ok().map(|game|game.id))));return Ok(false);},
                                    care::News::Fail(text)=>{emit(&events,&ctx,Event::Error(text));return Ok(false);},
                                    care::News::Fetch(text)=>{
                                        if settings.offline {emit(&events,&ctx,Event::Error(format!("{text} {}",t!("downloads.bohca_is_offline"))));return Ok(false);}
                                        emit(&events,&ctx,Event::Told(text));
                                        let game=game_of(&db,source,&source_id)?;
                                        downloads.ask(game.id,source,source_id,Then::Fetch(Why::Repair),&mut tasks);
                                        return Ok(false);
                                    },
                                    care::News::Rescan(text)=>{
                                        emit(&events,&ctx,Event::Happened(NewNotice::new(NoticeKind::Game,text).about(game_of(&db,source,&source_id).ok().map(|game|game.id))));
                                        downloads.forget_finished(source,&source_id);
                                        downloads.save(&mut db)?;
                                        emit(&events,&ctx,Event::Downloads(downloads.list()));
                                        platform::clear_launch_cache();
                                        care.read_later(source);
                                        if let Some(source)=care.next_to_read(|source|scans.contains_key(&source)) {start_scan(source,&settings,&mut db,&mut scans,&mut tasks,false)?;}
                                    },
                                }
                            },
                            Task::MoveFolder(path)=>{if let Some(path)=path {emit(&events,&ctx,Event::MoveFolder(path));}return Ok(false);},
                            Task::Offer{game,source,source_id,then,result}=>{
                                if then==Then::Take {
                                    let title=find_game(&db,&game)?.title;
                                    let order=result.and_then(|offer|downloads::Downloads::usual_order(game,source,source_id,&offer,&settings));
                                    match order.and_then(|order|downloads.add(order,title.clone())) {
                                        Ok(())=>{downloads.save(&mut db)?;emit(&events,&ctx,Event::Downloads(downloads.list()));},
                                        Err(error)=>emit(&events,&ctx,Event::Error(format!("{title}: {error:#}"))),
                                    }
                                } else {
                                    emit(&events,&ctx,Event::Offer{source_id,result:result.map_err(|error|if matches!(error.downcast_ref::<AccountFailure>(),Some(AccountFailure::Expired)) {downloads::sign_in_text(source,false)} else {format!("{error:#}")})});
                                }
                                return Ok(false);
                            },
                            Task::Downloaded{id,result}=>{
                                if let Some(Err(error))=downloads.downloaded(&id,result) {emit(&events,&ctx,Event::Error(format!("{error:#}")));}
                                downloads.save(&mut db)?;
                                emit(&events,&ctx,Event::Downloads(downloads.list()));
                                return Ok(false);
                            },
                            Task::GameInstalled{id,result}=>{
                                let source=downloads.source_of(&id);
                                let mut game=None;
                                let result=match result {
                                    Ok(mut placed)=>{
                                        let before=db.placed()?.into_iter().find(|p|p.is(placed.source,&placed.source_id));
                                        care::keep_link(&mut placed,before.as_ref());
                                        game=game_of(&db,placed.source,&placed.source_id).ok().map(|game|game.id);
                                        db.place(placed)?;
                                        emit(&events,&ctx,Event::Placed(care::shown(&db)?));
                                        Ok(())
                                    },
                                    Err(error)=>Err(error),
                                };
                                let told=downloads.installed(&id,result,settings.keep_installers);
                                downloads.save(&mut db)?;
                                emit(&events,&ctx,Event::Downloads(downloads.list()));
                                match told {
                                    Some(Ok(message))=>{
                                        emit(&events,&ctx,Event::Happened(NewNotice::new(NoticeKind::Game,message).about(game)));
                                        // Its installer told Windows about the game, or it was noted above; now the library learns of it.
                                        platform::clear_launch_cache();
                                        if let Some(source)=source.filter(|source|!scans.contains_key(source)) {start_scan(source,&settings,&mut db,&mut scans,&mut tasks,false)?;}
                                    },
                                    Some(Err(error))=>emit(&events,&ctx,Event::Error(format!("{error:#}"))),
                                    None=>{},
                                }
                            },
                            Task::GamesFolder(path)=>{
                                if let Some(path)=path {
                                    ensure!(bohca_core::downloads::is_usable_library(&path),t!("downloads.choose_another_folder"));
                                    settings.games_folder=Some(path);
                                    db.save_settings(&settings)?;
                                    emit(&events,&ctx,Event::Settings(settings.clone()));
                                }
                                return Ok(false);
                            },
                            Task::Emulators(found,own)=>{
                                let first=own_emulators.found(own);
                                let before=known_emulators.replace(found.clone());
                                emit(&events,&ctx,Event::Emulators(found.clone()));
                                if own_emulators.name_in(&mut settings.emulator_programs) {
                                    db.save_settings(&settings)?;
                                    emit(&events,&ctx,Event::Settings(settings.clone()));
                                }
                                // How games are started depends on what is there.
                                if before.is_some_and(|before|before!=found) && !settings.rom_folders.is_empty() {
                                    scan_emulated(&settings,&mut db,&mut scans,&mut tasks,&mut emulated_again)?;
                                }
                                // Only now is it known whose makers to ask.
                                if first && !settings.offline {own_emulators.look(false,&mut tasks);}
                                return Ok(false);
                            },
                            Task::PastPrices{wish,result}=>{wished.past_read(&wish,result);return Ok(false);},
                            Task::WishesRead{round,answers}=>{
                                let deals=wished.answered(round,*answers,&mut db)?;
                                if let Some(text)=wished.tell_out() {emit(&events,&ctx,Event::Happened(NewNotice::new(NoticeKind::Deal,text)));}
                                if let Some(text)=wished.tell_ending(&db.library()?) {emit(&events,&ctx,Event::Happened(NewNotice::new(NoticeKind::Deal,text)));}
                                if !deals.is_empty() && let Some(text)=wishes::tell(&deals,&db.library()?) {emit(&events,&ctx,Event::Happened(NewNotice::new(NoticeKind::Deal,text)));}
                                return Ok(false);
                            },
                            Task::WishesMatched{round,matches,trouble}=>{wished.matched(round,matches,trouble,&mut db)?;return Ok(false);},
                            Task::Facts(answer)=>{
                                if known_facts.answered(answer,&mut db)? {behind_since.get_or_insert_with(Instant::now);}
                                return Ok(false);
                            },
                            Task::GamesOfFriend{friend,games}=>{
                                let games=games.map_err(|error|format!("{error:#}"));
                                emit(&events,&ctx,Event::GamesOfFriend{friend,games});
                                return Ok(false);
                            },
                            Task::Friends{source,round,guarded,result}=>{
                                if guarded {scans.remove(&source);emit(&events,&ctx,Event::AccountActivity{source,busy:false});}
                                friends.answered(source,round,result);return Ok(false);
                            },
                            Task::WishesOnSale{round,shop,page,result}=>{wished.on_sale(round,shop,page,result);return Ok(false);},
                            Task::WishesFound{number,result}=>{wished.found(number,result);return Ok(false);},
                            Task::ModList(list)=>{
                                own_mods.listed(list,settings.offline,&mut tasks)?;
                                return Ok(false);
                            },
                            Task::ModShelf{game,result}=>{own_mods.shelved(&game,result,settings.offline,&mut tasks);return Ok(false);},
                            Task::ModsDone{game,result,mods}=>{
                                if let Some(text)=own_mods.done(&game,result,mods) {emit(&events,&ctx,Event::Notice(text));}
                                return Ok(false);
                            },
                            Task::ModsFile{game,path}=>{
                                let runs=sessions.is_followed(&mods_game);
                                own_mods.picked_file(&game,path,runs,&mut tasks)?;
                                return Ok(false);
                            },
                            Task::EmulatorsTidied(result)=>{own_emulators.tidied(result);own_emulators.find(settings.emulator_programs.clone(),&mut tasks);return Ok(false);},
                            Task::EmulatorsLooked{asked,found}=>{own_emulators.looked(asked,found);return Ok(false);},
                            Task::EmulatorDone{emulator,result}=>{
                                if let Some(text)=own_emulators.done(emulator,result) {emit(&events,&ctx,Event::Notice(text));}
                                own_emulators.find(settings.emulator_programs.clone(),&mut tasks);
                                return Ok(false);
                            },
                            Task::RomFolder(path)=>{
                                let Some(path)=path else {return Ok(false);};
                                let known=settings.rom_folders.iter().any(|known|known.path==path);
                                ensure!(!known,t!("emulators.this_folder_is_already_looked_through"));
                                // A folder within the new one is looked through with it, unless it is for one console.
                                settings.rom_folders.retain(|known|known.platform.is_some()||!known.path.starts_with(&path));
                                settings.rom_folders.push(RomFolder{path,platform:None});
                                db.save_settings(&settings)?;
                                emit(&events,&ctx,Event::Settings(settings.clone()));
                                scan_emulated(&settings,&mut db,&mut scans,&mut tasks,&mut emulated_again)?;
                            },
                            Task::Emulator(path)=>{
                                let Some(path)=path else {return Ok(false);};
                                let emulator=platform::emulators::recognise(&path).context(t!("emulators.this_is_none_of_the_known_emulators"))?;
                                settings.emulator_programs.retain(|known|bohca_core::emulation::Emulator::of_program(known)!=Some(emulator));
                                settings.emulator_programs.push(path);
                                db.save_settings(&settings)?;
                                emit(&events,&ctx,Event::Settings(settings.clone()));
                                own_emulators.find(settings.emulator_programs.clone(),&mut tasks);
                                scan_emulated(&settings,&mut db,&mut scans,&mut tasks,&mut emulated_again)?;
                            },
                            Task::Scan{run,source,allow_large_removals,steam_id,result}=>{
                                cached_identity = None;
                                let cancelled=scans.remove(&source).is_some_and(|c|c.load(Ordering::Relaxed));
                                if source==Source::Emulated && std::mem::take(&mut emulated_again) {
                                    // The folders have changed meanwhile, so this result is already old.
                                    db.fail_sync(run,source,t!("worker.scan_cancelled_previous_records"))?;
                                    scan_emulated(&settings,&mut db,&mut scans,&mut tasks,&mut emulated_again)?;
                                    return Ok(true);
                                }
                                let result=if cancelled{Err(anyhow::anyhow!(t!("worker.scan_cancelled_previous_records")))}else{result};
                                let result=nothing_there(&db,source,result)?;
                                match result {Ok(snapshot)=>{
                                    let applied=if let Some(id)=steam_id {db.apply_steam_inventory(run,&snapshot,&id)}else{db.apply_snapshot_reviewed(run,&snapshot,allow_large_removals)}; if let Err(e)=applied{db.fail_sync(run,source,&format!("{e:#}"))?;return Err(e);}
                                    if let Some(summary)=db.sync_history()?.into_iter().find(|s|s.id==run){if summary.added>0 {noticing::keep(&mut db,&NewNotice::new(NoticeKind::Library,t!("notifications.new_games",store=source.name(),count=summary.added)),&events,&ctx);}emit(&events,&ctx,Event::Notice(t!("worker.added_updated_unchanged_unavailable", source = source.name(), state = crate::ui::names::state_name(&summary.state), added = summary.added, changed = summary.changed, unchanged = summary.unchanged, unavailable = summary.unavailable)));}
                                },Err(e)=>{db.fail_sync(run,source,&format!("{e:#}"))?;emit(&events,&ctx,Event::Error(format!("{}: {e:#}",source.name())));}}
                                if bohca_connectors::galaxy_library::SOURCES.contains(&source) {galaxy_library::look(&mut tasks);}
                            },
                            Task::SteamFamily(result)=>{
                                let done=family.visited(&mut db,result);
                                emit(&events,&ctx,family.event());
                                let (added,changed)=done?;
                                if changed {cached_identity=None;}
                                if added>0 {noticing::keep(&mut db,&NewNotice::new(NoticeKind::Library,t!("notifications.new_games",store=t!("family.title"),count=added)),&events,&ctx);}
                                return Ok(changed);
                            },
                            Task::GalaxyLibrary(found)=>{
                                // The person did not ask for it, and most have no Galaxy.
                                let found=match found{Ok(found)=>found,Err(error)=>{tracing::warn!(error=%format!("{error:#}"),"The library of GOG Galaxy could not be read");return Ok(false);}};
                                let mut changed=false;
                                for (source,games) in found {
                                    let added=db.apply_galaxy_library(source,games)?;
                                    if added>0 {changed=true;cached_identity=None;noticing::keep(&mut db,&NewNotice::new(NoticeKind::Library,t!("notifications.new_games",store=source.name(),count=added)),&events,&ctx);}
                                }
                                return Ok(changed);
                            },
                            Task::Connection{mut health,guarded,generation}=>{
                                if guarded && health_pending.owns(&health.id,generation) && let Some(source)=health.source {scans.remove(&source);emit(&events,&ctx,Event::AccountActivity{source,busy:false});}
                                if !health_pending.finish(&mut health,generation){return Ok(false);}
                                tracing::info!(connection=%health.id,status=?health.status,"Connection health check completed");
                                emit(&events,&ctx,Event::ConnectionHealth(health));return Ok(false);
                            },
                            Task::Hltb{game,result}=>{emit(&events,&ctx,Event::Hltb{game,matches:result.as_ref().ok().cloned().unwrap_or_default(),error:result.err().map(|e|format!("{e:#}"))});return Ok(false);},
                            Task::Job{job,result,credential_revision:job_credentials}=>{if jobs.get(&job.id).is_some_and(|(active,_)|active.generation==job.generation){jobs.remove(&job.id);}
        if !settings.offline && job_credentials==credential_revision && job.selected_url.is_none() && let Ok(output)=&result {
            for provider in verified_metadata_providers(output) {
                let health=ConnectionHealth{id:provider.into(),source:None,label:match provider{"hltb"=>"HowLongToBeat","igdb"=>"IGDB",_=>"SteamGridDB"}.into(),status:ConnectionStatus::Active,message:t!("worker.verified_by_a_successful_metadata").into(),checked_at:now()};
                health_pending.observe(health.clone());emit(&events,&ctx,Event::ConnectionHealth(health));
            }
        }
        if !db.job_current(&job)?{return Ok(false);}let result=result.and_then(|result|match result {
            smart_metadata::Output::Metadata(result)=>{
                let has_artwork=result.artwork.is_some();
                let has_description=result.description.is_some();
                let provider=result.provider.clone();
                if job.selected_url.is_some() {choose_picture(&mut db,&events,&ctx,&job.game_id,result,job.asset_kind)?;}
                else {db.apply_metadata_kind(&job.game_id,&result,false,job.asset_kind)?;}
                if has_artwork{db.resolve_metadata_failures(&job.game_id,"artwork",job.asset_kind,&provider)?;}
                if has_description{db.resolve_metadata_failures(&job.game_id,"information",ArtworkKind::Grid,&provider)?;}
                Ok(())
            },
            smart_metadata::Output::MetadataBatch(results)=>{
                for result in results {
                    db.apply_metadata_kind(&job.game_id,&result,false,job.asset_kind)?;
                    db.resolve_metadata_failures(&job.game_id,"information",ArtworkKind::Grid,&result.provider)?;
                }
                Ok(())
            },
            smart_metadata::Output::Completion(times)=>{db.apply_hltb_times(&job.game_id,&times,false)?;db.resolve_metadata_failures(&job.game_id,"hltb",ArtworkKind::Grid,"HowLongToBeat")},
        });match result{Ok(())=>db.finish_job(&job,None)?,Err(e)=>{
            let unauthorized=e.downcast_ref::<bohca_metadata::AuthorizationError>().is_some();
            if unauthorized && job_credentials!=credential_revision {
                db.requeue_stale_credential_job(&job)?;
            } else if unauthorized || e.downcast_ref::<smart_metadata::MissingMetadata>().is_some() {
                db.fail_job_permanently(&job,&format!("{e:#}"))?;
            } else {
                db.finish_job(&job,Some(&format!("{e:#}")))?;
            }
            if unauthorized && job_credentials==credential_revision {
                let health=ConnectionHealth{id:job.provider.clone(),source:None,label:job.provider.clone(),status:ConnectionStatus::NeedsLogin,message:t!("worker.authorization_was_rejected_update_this").into(),checked_at:now()};
                health_pending.observe(health.clone());emit(&events,&ctx,Event::ConnectionHealth(health));
            }
        }}
        // Many end shortly after each other, and showing one reads the whole library again.
        if job.selected_url.is_none() {behind_since.get_or_insert_with(Instant::now);return Ok(false);}},
                            Task::AutoMatch{generation,request,result}=>{
                                let Some(plan)=metadata_plan.as_mut().filter(|p|p.generation==generation) else{return Ok(false);};
                                plan.active=false;plan.handle=None;
                                match result {
                                    Ok(matches)=>if let Some(id)=auto_metadata::unique_exact(&request.title,&matches)
                                        && let Ok(game)=find_game(&db,&request.game) && game.title==request.title {
                                            db.save_automatic_identity(&game.id,&request.provider,id)?;
                                            auto_metadata::enqueue_missing(&mut db,&game,&request.provider)?;
                                    },
                                    Err(error)=>{plan.pending.retain(|r|r.provider!=request.provider);emit(&events,&ctx,Event::Error(t!("worker.matching_paused_update_the_key_or", provider = request.provider, error = format_args!("{:#}", error))));}
                                }
                            },
                            Task::Search{game,provider,kind,result}=>{emit(&events,&ctx,Event::Matches{game,provider,kind,matches:result?});return Ok(false);},
                            Task::Artwork{game,kind,result}=>{emit(&events,&ctx,Event::Artwork{game,kind,choices:result?});return Ok(false);},
                            Task::Cache(result)=>{cache_running=false;let report=result?;emit(&events,&ctx,Event::Cache(report));return Ok(false);},
                            Task::Packages(result)=>{emit(&events,&ctx,Event::Packages(result?));return Ok(false);},
                            Task::Playnite(result)=>{
                                let result=result?;
                                if let Some(library)=result {
                                    let preview=db.playnite_preview(&library)?;
                                    emit(&events,&ctx,Event::Notice(t!("worker.playnite_preview_ready_games_new", total = preview.total, new_games = preview.new_games, linked = preview.linked, already_imported = preview.already_imported, with_playtime = preview.with_playtime, with_artwork = preview.with_artwork)));
                                    emit(&events,&ctx,Event::PlaynitePreview(preview));
                                    pending_playnite=Some(library);
                                } else {
                                    emit(&events,&ctx,Event::Notice(t!("worker.no_playnite_input_selected_your").into()));
                                }
                                return Ok(false);
                            },
                            Task::PickExecutable{editing,path}=>{if let Some(path)=path{emit(&events,&ctx,Event::Executable{editing,path});}return Ok(false);},
                            Task::UploadArtwork{game,kind,result}=>{
                                match result {
                                    Ok(Some(meta))=>{
                                        choose_picture(&mut db,&events,&ctx,&game,meta,kind)?;
                                    }
                                    Ok(None)=>return Ok(false),
                                    Err(e)=>{
                                        emit(&events,&ctx,Event::Notice(t!("worker.artwork_upload_cancelled_failed", e = e)));
                                        return Ok(false);
                                    }
                                }
                            },
                            Task::MayStart{game,profile,concerns}=>{
                                emit(&events,&ctx,Event::BeforeStart{game,profile,concerns});
                                return Ok(false);
                            },
                            Task::Saves{game,exclusive,play,result}=>{
                                if exclusive {saves.finished(&game);}
                                let saves::Outcome{notice,later,view}=result?;
                                if later {saves.try_soon(&game);}
                                if let Some(notice)=notice {emit(&events,&ctx,Event::Notice(notice));}
                                if let Some(profile)=play {
                                    emit(&events,&ctx,Event::BeforeStart{game:game.clone(),profile,concerns:Vec::new()});
                                }
                                emit(&events,&ctx,Event::Saves{game,view});
                                return Ok(false);
                            },
                            Task::PcSync(done)=>{
                                let effect=pcs.done(done,&mut db,&mut tasks)?;
                                if let Some(notice)=effect.notice {emit(&events,&ctx,Event::Notice(notice));}
                                if effect.settings_changed {
                                    settings=db.settings()?;
                                    emit(&events,&ctx,Event::Settings(settings.clone()));
                                }
                                if effect.wishes_changed {wished.load_again(&db,&settings);}
                                if !effect.games_changed {return Ok(false);}
                                cached_identity=None;
                            },
                            Task::UpdateChecked(result)=>{emit(&events,&ctx,Event::Update(updates.checked(result)));return Ok(false);},
                            Task::UpdateStopped(error)=>{emit(&events,&ctx,Event::Update(updates.stopped(&error)));return Ok(false);},
                            Task::Achievements(looked)=>{
                                let changed=achievements.looked(&mut db,looked)?;
                                if changed {unlocked.changed(&mut db,&events,&ctx);emit(&events,&ctx,Event::AchievementsChanged);}
                                return Ok(changed);
                            },
                            Task::Power(done)=>{done?;return Ok(false);},
                            Task::Companion(opened)=>{companions.opened(opened,&settings)?;return Ok(false);},
                            Task::CompanionPicked{game,path}=>{
                                if let Some(path)=path {emit(&events,&ctx,Event::CompanionPicked{game,path});}
                                return Ok(false);
                            },
                            Task::GameClose{game,closed}=>{
                                if closed==platform::close_game::Closed::Gone {sessions.closed(&game);}
                                emit(&events,&ctx,Event::GameClose{game,closed});
                                return Ok(false);
                            },
                            Task::Shortcut(made)=>{
                                let link=made?;
                                let name=link.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                                emit(&events,&ctx,Event::Told(t!("shortcuts.created",name=name)));
                                return Ok(false);
                            },
                            Task::RecentShown(shown)=>{
                                if let Err(error)=shown {tracing::warn!(error=%format!("{error:#}"),"The list on the taskbar icon could not be changed");}
                                return Ok(false);
                            },
                            Task::LibraryCopied(copied)=>{
                                match copied {
                                    Ok(())=>tracing::info!("The library was backed up"),
                                    Err(error)=>noticing::keep(&mut db,&NewNotice::problem(t!("backups.library_failed",error=format_args!("{error:#}"))),&events,&ctx),
                                }
                                return Ok(false);
                            },
                            Task::OverlayCheck{game,preview,session_seconds,idle_seconds,achievements,target,anticheat,program,rate,heat}=>{
                                if !preview && target.exclusive_fullscreen {
                                    tracing::info!("In-game panel skipped: exclusive full screen");
                                    emit(&events,&ctx,Event::OverlayBlocked{preview,reason:t!("overlay.blocked_fullscreen").into()});
                                } else if let Some(name)=anticheat.filter(|_|!preview) {
                                    tracing::info!(anticheat=name,"In-game panel skipped: anti-cheat detected");
                                    emit(&events,&ctx,Event::OverlayBlocked{preview,reason:t!("overlay.blocked_anticheat",name=name)});
                                } else {
                                    emit(&events,&ctx,Event::OverlayPrepared(OverlayPrepared{game,preview,session_seconds,idle_seconds,achievements,target,program,rate,heat}));
                                }
                                return Ok(false);
                            },
                            Task::FramesAsked(answer)=>{
                                answer?;
                                emit(&events,&ctx,Event::Notice(t!("frames.asked").into()));
                                return Ok(false);
                            },
                            Task::Moments(looked)=>{
                                let fresh=moments.looked(looked,&settings);
                                if fresh.is_empty() {return Ok(false);}
                                achievements.look_now();
                                if settings.achievement_moment==bohca_core::Moment::Clip && settings.game_clips {
                                    clips.save();
                                } else if let Some(fresh)=fresh.into_iter().next() {
                                    let folder=paths.captures.clone();
                                    tasks.spawn_blocking(move||Task::MomentKept{saved:moments::picture(&fresh.title,&fresh.folders,&folder),title:fresh.title,name:fresh.name});
                                }
                                return Ok(false);
                            },
                            Task::MomentKept{title,name,saved}=>{
                                match saved {
                                    Ok(_)=>{
                                        emit(&events,&ctx,Event::ClipSaved);
                                        noticing::keep(&mut db,&NewNotice::new(NoticeKind::Clip,t!("moments.saved",title=title,name=name)),&events,&ctx);
                                    },
                                    Err(error)=>tracing::info!(error=%format!("{error:#}"),"No picture of an achievement was taken"),
                                }
                                return Ok(false);
                            },
                            Task::OverlayScreenshot(result)=>{
                                emit(&events,&ctx,Event::OverlayScreenshot(result));
                                return Ok(false);
                            },
                            Task::GamePicture(taken)=>{
                                let notice=match taken {
                                    Ok(title)=>{
                                        emit(&events,&ctx,Event::ClipSaved);
                                        NewNotice::new(NoticeKind::Clip,t!("pad_keys.picture_saved",title=title))
                                    },
                                    Err(error)=>{
                                        let error=format!("{error:#}");
                                        tracing::info!(%error,"No picture of the game was taken");
                                        NewNotice::problem(t!("overlay.screenshot_failed",error=error))
                                    },
                                };
                                noticing::keep(&mut db,&notice,&events,&ctx);
                                return Ok(false);
                            },
                            Task::GameMusic{game,path}=>{
                                if let Some(path)=path.filter(|p|bohca_core::is_supported_music_file(p)&&p.is_file()) {
                                    emit(&events,&ctx,Event::GameMusic{game,path});
                                }
                                return Ok(false);
                            },
                            Task::Captures(mut found)=>{
                                let times:Vec<_>=found.iter().map(|capture|Some(capture.taken_at)).collect();
                                for (capture,local) in found.iter_mut().zip(db.on_the_clock(&times)?) {capture.taken_local=local;}
                                emit(&events,&ctx,Event::Captures(found));
                                return Ok(false);
                            },
                            Task::CaptureOpened(done)=>return done.map(|()|false),
                            Task::Review(picture)=>{
                                let (picture,error)=match picture {Ok(picture)=>(Some(picture),None),Err(error)=>(None,Some(error))};
                                emit(&events,&ctx,Event::Review(picture));
                                return error.map_or(Ok(false),Err);
                            },
                            Task::ReviewSaved(path)=>{
                                if let Some(path)=path? {emit(&events,&ctx,Event::Notice(t!("worker.picture_saved", path = path.display())));}
                                return Ok(false);
                            },
                            Task::AchievementAnswer(answer)=>{
                                let changed=achievements.answered(&mut db,answer)?;
                                emit(&events,&ctx,Event::AchievementAccounts(achievements.with_trouble(&achievement_accounts)));
                                if changed {unlocked.changed(&mut db,&events,&ctx);emit(&events,&ctx,Event::AchievementsChanged);}
                                return Ok(changed);
                            },
                            Task::AchievementAccount{source,result}=>{
                                scans.remove(&source);
                                let changed=achievement_accounts.visited(&mut db,source,result);
                                emit(&events,&ctx,Event::AchievementAccounts(achievements.with_trouble(&achievement_accounts)));
                                let changed=changed?;
                                if changed.person {achievements.start_over();}
                                if changed.lists {unlocked.changed(&mut db,&events,&ctx);emit(&events,&ctx,Event::AchievementsChanged);}
                                return Ok(changed.lists);
                            },
                            Task::SaveLocations(result)=>{
                                match result {
                                    Ok(())=>emit(&events,&ctx,Event::SaveLocationsUpdated),
                                    // Not worth a message: saves are still found by folder name.
                                    Err(error)=>tracing::warn!(error=%format!("{error:#}"),"Save locations could not be updated"),
                                }
                                return Ok(false);
                            },
                            Task::Session{game,session,outside,result}=>{screens.over(&session);let copies=db.copies_of(&game)?;achievements.soon(&copies);achievement_accounts.soon(&copies);
                            let soon_over=matches!(&result,Ok(None)) || matches!(&result,Ok(Some(seconds)) if *seconds<SOON_OVER);
                            let started=starts.remove(&session);
                            let rate=frames.finish(&game);
                            let played=result.as_ref().ok().copied().flatten().filter(|seconds|*seconds>=SOON_OVER);
                            let since=sessions.since(&game);
                            if let Some(rate)=rate {db.save_frame_rate(&session,rate)?;emit(&events,&ctx,Event::FrameRates{rates:db.frame_rates(&game)?,game:game.clone()});}
                            let never_seen=sessions.finish(&db,&game,&session,outside,result)?;
                            if !never_seen && !outside && since.is_some_and(|(_,told)|!told) {
                                emit(&events,&ctx,Event::GameGone(game.clone()));
                            }
                            if let (Some(seconds),Some((started,_)),Some(known))=(played,since,db.game(&game)?) {
                                emit(&events,&ctx,Event::GameOver(GameOver{game:game.clone(),started,seconds,total:known.playtime_seconds(),rate}));
                            }
                            if soon_over && let Some((profile,target,folders,at))=started {
                                let game=game.clone();
                                tasks.spawn_blocking(move||{
                                    let reasons=platform::why_not::look(&target,&folders,at.elapsed().as_secs()+2);
                                    Task::WhyNot{game,profile,never_seen,reasons}
                                });
                            } else if never_seen {
                                emit(&events,&ctx,Event::Notice(t!("worker.the_game_was_not_seen_running").into()));
                            }
                            if !never_seen && let Ok(game)=find_game(&db,&game) {
                                if let Err(error)=own_mods.played(&game) {
                                    tracing::warn!(error=%format!("{error:#}"),"What loads mods could not be taken out of the game");
                                }
                                if pcs.folder().is_some() {
                                    pcs.share_saves(game.clone(),db.shared_names(&game.id)?,saves.places(),&mut tasks);
                                }
                                if settings.auto_save_backups
                                    && let Err(error)=saves.start(Box::new(game),saves::Work::AutoBack{keep:settings.max_auto_save_backups},saves::FromOthers::default(),&mut tasks)
                                {
                                    tracing::warn!(error=%format!("{error:#}"),"Automatic save backup skipped");
                                }
                            }},
                            Task::WhyNot{game,profile,never_seen,reasons}=>{
                                if !reasons.is_empty() {emit(&events,&ctx,Event::WhyNot{game,profile,reasons});}
                                else if never_seen {emit(&events,&ctx,Event::Notice(t!("worker.the_game_was_not_seen_running").into()));}
                                return Ok(false);
                            }
                            Task::Thumbnail{path,result}=>{emit(&events,&ctx,Event::Thumbnail{path,result:result.map(|(w,h,rgba)|decode_with_ambient(w,h,rgba,false)).map_err(|e|format!("{e:#}"))});return Ok(false);},
                            Task::News{app,language,result}=>{
                                let trouble=match result {
                                    Ok(stories)=>{
                                        if let Err(error)=news.keep(app,language,now(),stories) {tracing::warn!(error=%format!("{error:#}"),"News could not be kept");}
                                        None
                                    }
                                    Err(error)=>Some(t!("news.could_not_look",error=format!("{error:#}"))),
                                };
                                emit(&events,&ctx,Event::News{app,stories:news.stories(app,language).to_vec(),looking:false,trouble});
                                return Ok(false);
                            }
                            Task::GameMedia{game,result}=>{if let Ok(bundle)=&result{media_cache.insert(game.clone(),bundle.clone());}emit(&events,&ctx,Event::GameMedia{game,media:result.map_err(|e|format!("{e:#}"))});return Ok(false);},
                            Task::File{action,path}=>{cached_identity = None; if let Some(path)=path {if matches!(action,FileAction::Import){metadata_plan=None;emit(&events,&ctx,Event::MetadataActivity(false));ensure!(!cache_running,t!("worker.wait_for_cache_maintenance_before"));}match action{FileAction::Export=>db.export_json(&path)?,FileAction::Import=>{db.import_json(&path)?;wished.load_again(&db,&settings);unlocked=noticing::Unlocked::known(&db);noticing::show(&db,&events,&ctx);emit(&events,&ctx,Event::LibraryReplaced);},FileAction::Backup=>db.backup(&path)?,FileAction::Restore=>{let (paths,games)=(paths.clone(),db.library()?);tasks.spawn_blocking(move||Task::LookedInto(moving::look(path,&paths,&games)));return Ok(false);},
                                FileAction::SaveReport=>std::fs::write(&path,std::mem::take(&mut report_text).replace('\n',"\r\n"))?,
                                FileAction::Pack(pictures)=>{
                                    let pictures=if pictures {db.pictures()?} else {Vec::new()};
                                    let paths=paths.clone();
                                    emit(&events,&ctx,Event::Told(t!("moving.is_written").into()));
                                    tasks.spawn_blocking(move||Task::Packed(moving::pack(&paths,&pictures,&path).map(|()|path)));
                                    return Ok(false);
                                }}emit(&events,&ctx,Event::Notice(t!("worker.completed", path = path.display())));}},
                            Task::LookedInto(seen)=>{emit(&events,&ctx,Event::LookedInto(Box::new(seen?)));return Ok(false);},
                            Task::MissingPackages(all)=>{emit(&events,&ctx,Event::MissingPackages(all));return Ok(false);},
                            Task::Report(text)=>{emit(&events,&ctx,Event::Report(text));return Ok(false);},
                            Task::Packed(path)=>{emit(&events,&ctx,Event::Told(t!("moving.is_ready",file=path?.display())));return Ok(false);},
                            Task::RestoreReady(ready)=>{
                                let ready=ready?;
                                cached_identity=None;metadata_plan=None;
                                emit(&events,&ctx,Event::MetadataActivity(false));
                                ensure!(!cache_running,t!("worker.wait_for_cache_maintenance_before"));
                                ensure!(jobs.is_empty()&&scans.is_empty(),t!("worker.cancel_active_operations_before"));let recovery=paths.backups.join(format!("before-restore-{}-{}.sqlite3",now(),Uuid::new_v4()));db.restore(&ready.file,&recovery)?;drop(ready);downloads.save(&mut db)?;settings=db.settings()?;bohca_core::i18n::set_language(settings.language);wished.load_again(&db,&settings);achievements.start_over();achievement_accounts.start_over();unlocked=noticing::Unlocked::known(&db);noticing::show(&db,&events,&ctx);emit(&events,&ctx,Event::LibraryReplaced);emit(&events,&ctx,Event::Settings(settings.clone()));
                                emit(&events,&ctx,Event::Told(t!("restoring.done").into()));
                            },
                        }Ok(true)})();
                        match result {Ok(true)=>{if let Err(e)=refresh(&db,&events,&ctx,&mut cached_identity){emit(&events,&ctx,Event::Error(format!("{e:#}")));}},Ok(false)=>{},Err(e)=>emit(&events,&ctx,Event::Error(format!("{e:#}")))}
                    },
                    _=interval.tick()=>{
                        if behind_since.is_some_and(|since|since.elapsed()>=together) {
                            behind_since=None;
                            let began=Instant::now();
                            refresh_knowing(&db,&events,&ctx,&mut cached_identity,KNOWN)?;
                            together=(began.elapsed()*REST).clamp(TOGETHER,TOGETHER*10);
                        }
                        if !cfg!(test) && (settings.check_connections_on_start || health_pending.has_requested()) && last_health.elapsed()>=Duration::from_secs(5) {
                            if let Err(error)=connection_health::start((&paths,&settings),&db,&mut tasks,&mut scans,(&providers,&events,&ctx),&mut health_pending,connection_health::Request::Automatic) {
                                emit(&events,&ctx,Event::Error(t!("worker.connection_checks_unavailable", error = format_args!("{:#}", error))));
                            }
                            last_health=Instant::now();
                        }
                        if !cfg!(test) && last_automatic.elapsed()>=Duration::from_secs(30) {
                            let options=automatic_metadata::Options{enabled:settings.automatic_metadata,hltb:settings.automatic_hltb,offline:settings.offline,paused:settings.jobs_paused,retry_failed_before,rules_since:automatic_metadata::RULES_SINCE};
                            match automatic_metadata::queue(&mut db,options,health_pending.results(),now()) {
                                Ok(queued) if queued>0=>{
                                    tracing::info!(queued,"Automatic library care queued missing fields");
                                    search.goes_on(now());
                                    refresh(&db,&events,&ctx,&mut cached_identity)?;
                                },
                                Ok(_)=>if !settings.offline && !settings.jobs_paused {search.rests(&mut db,&events,&ctx);},
                                Err(error)=>tracing::warn!(error=%error,"Automatic metadata planning deferred"),
                            }
                            last_automatic=Instant::now();
                        }
                        if !care.is_tidying() && downloads.turn(&settings,sessions.any(),&mut tasks) {
                            emit(&events,&ctx,Event::Downloads(downloads.list()));
                        }
                        if let Some(power)=downloads.power(sessions.any() || care.is_busy(),Instant::now()) {
                            downloads.save(&mut db)?;
                            tasks.spawn_blocking(move||Task::Power(platform::couch::power(power)));
                        }
                        if let Some(rules)=downloads.rules(&settings) {
                            emit(&events,&ctx,Event::DownloadRules(rules));
                        }
                        if settings.auto_save_backups {
                            let running:Vec<String>=sessions.running().into_iter().map(|(game,_)|game).collect();
                            for id in saves.due(&running,settings.save_backup_minutes,Instant::now()) {
                                let Ok(game)=find_game(&db,&id) else {continue};
                                let work=saves::Work::PlayBack{keep:settings.max_auto_save_backups};
                                if let Err(error)=saves.start(Box::new(game),work,saves::FromOthers::default(),&mut tasks) {
                                    tracing::warn!(error=%format!("{error:#}"),"Save backup while playing skipped");
                                }
                            }
                        }
                        if let Some(progress)=downloads.progress(&mut db) {
                            emit(&events,&ctx,Event::DownloadProgress(progress));
                        }
                        if let Some(state)=own_emulators.news(&mut told_emulators) {
                            emit(&events,&ctx,Event::OwnEmulators(state));
                        }
                        if let Some((shelf,list))=own_mods.new_shelf() {
                            emit(&events,&ctx,Event::ModShelf(shelf,list));
                        }
                        if let Some(state)=own_mods.news(&mut told_mods) {
                            emit(&events,&ctx,Event::Mods(Box::new(state)));
                        }
                        wished.turn(&settings,&mut tasks);
                        if let Some(state)=wished.news() {
                            emit(&events,&ctx,Event::Wishes(Box::new(state)));
                        }
                        match friends.turn(&settings,&db,&paths.root.join("auth"),|source|scans.contains_key(&source),&mut tasks) {
                            Ok(used)=>for (source,cancel) in used {
                                scans.insert(source,cancel);
                                emit(&events,&ctx,Event::AccountActivity{source,busy:true});
                            },
                            Err(error)=>tracing::warn!(error=%error,"Asking for friends failed"),
                        }
                        if let Some(state)=friends.news() {
                            emit(&events,&ctx,Event::Friends(state));
                        }
                        pcs.turn(db.writes(),sessions.any(),&mut tasks);
                        if let Some(state)=pcs.news() {
                            emit(&events,&ctx,Event::PcSync(state));
                        }
                        if let Some((work,line))=care.progress() {
                            emit(&events,&ctx,Event::Care(work,line));
                        }
                        // One that could not be read when its game had been moved or removed.
                        if let Some(source)=care.next_to_read(|source|scans.contains_key(&source))
                            && let Err(error)=start_scan(source,&settings,&mut db,&mut scans,&mut tasks,false)
                        {
                            tracing::warn!(error=%format!("{error:#}"),"Reading a store again failed");
                        }
                        if !cfg!(test) && care::may_look(&settings,&downloads,sessions.any())
                            && let Some(placed)=care.due(&db)
                        {
                            let game=game_of(&db,placed.source,&placed.source_id).map(|game|game.id).unwrap_or_default();
                            downloads.ask(game,placed.source,placed.source_id,Then::Compare{quietly:true},&mut tasks);
                        }
                        if !cfg!(test) && let Err(error)=known_facts.turn(&settings,&db,&providers,&mut tasks) {
                            tracing::warn!(error=%error,"Asking for languages failed");
                        }
                        if last_look_back.is_none_or(|at|at.elapsed()>=Duration::from_secs(3600)) {
                            last_look_back=Some(Instant::now());
                            noticing::look_back(&mut db,&events,&ctx);
                        }
                        if !cfg!(test) && settings.library_backups && let Some(copy)=library_backups.due(now()) {
                            tasks.spawn_blocking(move||Task::LibraryCopied(copy()));
                        }
                        if let Err(error)=sessions.save_if_due(&db) {
                            tracing::warn!(error=%error,"Saving playtime so far failed");
                        }
                        if !cfg!(test) && settings.check_for_updates && !settings.offline && updates.is_due()
                            && let Some(state)=updates.check(&mut tasks) {
                                emit(&events,&ctx,Event::Update(state));
                        }
                        frames.look(&sessions);
                        moments.look_if_due(&settings,&mut tasks);
                        // Tests never read the files of the person's own launchers.
                        if !cfg!(test) {
                            if let Err(error)=achievements.look_if_due(&db,&settings,&mut tasks) {
                                tracing::warn!(error=%error,"Looking for achievements failed");
                            }
                            if settings.automatic_metadata && !settings.offline && !settings.jobs_paused
                                && let Err(error)=achievements.ask_if_due(&mut db,&settings,&providers,&mut tasks) {
                                tracing::warn!(error=%error,"Asking about achievements failed");
                            }
                            if family.is_due() && !settings.offline {
                                family.visit(steam_family::Action::Read,&mut tasks);
                                emit(&events,&ctx,family.event());
                            }
                            if settings.automatic_metadata && !settings.offline && !settings.jobs_paused
                                && let Some(source)=achievement_accounts.due() && !scans.contains_key(&source) {
                                let cancel=Arc::new(AtomicBool::new(false));
                                match achievement_accounts.visit(source,achievements::Action::ReadNew,(&db,&settings),cancel.clone(),&mut tasks) {
                                    Ok(true)=>{
                                        scans.insert(source,cancel);
                                        emit(&events,&ctx,Event::AchievementAccounts(achievements.with_trouble(&achievement_accounts)));
                                    },
                                    Ok(false)=>{},
                                    Err(error)=>tracing::warn!(error=%error,"Asking a store for achievements failed"),
                                }
                            }
                        }
                        if settings.track_outside_games {
                            match outside.start_sessions(&db,&mut sessions,&mut tasks) {
                                Ok(true)=>refresh(&db,&events,&ctx,&mut cached_identity)?,
                                Ok(false)=>{},
                                Err(error)=>tracing::warn!(error=%error,"Looking for games started outside BOHCA failed"),
                            }
                        }
                        // A drive was connected or taken away, and with it what can be played.
                        let drives_now=platform::storage::drive_letters();
                        if drives_now!=drives {
                            drives=drives_now;
                            platform::clear_launch_cache();
                            refresh(&db,&events,&ctx,&mut cached_identity)?;
                        }
                        if last_access_refresh.elapsed()>=Duration::from_secs(60) {
                            // Re-evaluate local Game Pass expiry even if the user
                            // leaves the same library view open overnight.
                            if db.store_accounts()?.iter().any(|a|a.source==Source::Xbox){refresh(&db,&events,&ctx,&mut cached_identity)?;}
                            last_access_refresh=Instant::now();
                        }
                        if !settings.offline && !settings.jobs_paused
                            && let Some(plan)=metadata_plan.as_mut() && !plan.active {
                                if let Some(request)=plan.pending.pop_front() {
                                    plan.active=true;let generation=plan.generation.clone();
                                    let client=providers.clone();let permit=network.clone();
                                    let keys=if request.provider=="steamgriddb" {secret("steamgriddb").map(|key|(key,String::new()))}else{secret("igdb_client_id").and_then(|id|secret("igdb_token").map(|token|(id,token)))};
                                    plan.handle=Some(tasks.spawn(async move {
                                        let result=async {
                                            let (first,second)=keys?;let _permit=permit.acquire_owned().await;
                                            if request.provider=="steamgriddb"{smart_metadata::search_sgdb(&client,&first,&request.title,request.console).await}else{smart_metadata::search_igdb(&client,&first,&second,&request.title,request.console).await}
                                        }.await;
                                        Task::AutoMatch{generation,request,result}
                                    }));
                                } else {
                                    metadata_plan=None;emit(&events,&ctx,Event::MetadataActivity(false));
                                    emit(&events,&ctx,Event::Notice(t!("worker.automatic_matching_finished_downloads").into()));
                                }
                        }

                        if last_cache.elapsed()>=Duration::from_secs(60) && !cache_running {
                            start_cache(&paths,&db,settings.cache_limit_mib,false,&mut tasks)?;cache_running=true;last_cache=Instant::now();
                        }
                        let metadata_fields=["hltb","information","grid","icon","hero","logo"];
                        if !settings.offline && !settings.jobs_paused && jobs.len()<4 && let Some(job)=db.claim_job_preferred(Some(metadata_fields[metadata_turn%metadata_fields.len()]))? {
                            metadata_turn=metadata_turn.wrapping_add(1);
                            if matches!(job.provider.as_str(),"igdb"|"steamgriddb")
                                && health_pending.results().get(&job.provider).is_some_and(|h|h.status==ConnectionStatus::NeedsLogin) {
                                db.fail_job_permanently(&job,t!("worker.provider_authorization_needs_updating"))?;
                                refresh(&db,&events,&ctx,&mut cached_identity)?;continue;
                            }
                            if matches!(job.provider.as_str(),"steamgriddb"|"artwork") && job.selected_url.is_none() && db.artwork_locked(&job.game_id,job.asset_kind)? {db.finish_job(&job,None)?;refresh(&db,&events,&ctx,&mut cached_identity)?;continue;}
                            let client=providers.clone();let root=paths.artwork.clone();let permit=network.clone();
                            let current=match find_game(&db,&job.game_id){Ok(game)=>game,Err(_)=>{db.cancel_jobs(Some(&job.game_id))?;continue;}};
                            let external=db.external_id(&job.game_id,&job.provider)?;
                            let key=if job.provider=="igdb"{secret("igdb_token")}else{secret("steamgriddb")};
                            let client_id=if job.provider=="igdb"{secret("igdb_client_id")}else{Ok(String::new())};
                    if matches!(job.provider.as_str(),"igdb"|"steamgriddb") && let Some(error)=key.as_ref().err().or(client_id.as_ref().err()) {
                        let message=t!("worker.add_this_providers_credentials_or_use", error = format_args!("{:#}", error));
                        db.fail_job_permanently(&job,&message)?;
                        let health=ConnectionHealth{id:job.provider.clone(),source:None,label:job.provider.clone(),status:ConnectionStatus::Unchecked,message:t!("worker.add_this_providers_credentials_in").into(),checked_at:now()};
                        health_pending.observe(health.clone());emit(&events,&ctx,Event::ConnectionHealth(health));refresh(&db,&events,&ctx,&mut cached_identity)?;continue;
                    }
                            let smart_inputs=smart_metadata::Inputs::read(&db,&current)?.with_health(health_pending.results());
                            let task_job=job.clone();
                            let handle=tasks.spawn(async move {let _permit=permit.acquire_owned().await;
                                 let result=if matches!(task_job.provider.as_str(),"artwork"|"information"|"hltb") {
                                    smart_metadata::process(&client,&task_job,&current,smart_inputs,&root).await
                                } else {process_job(&client,&task_job,&current,external,key,client_id,&root).await.map(smart_metadata::Output::Metadata)};
                                Task::Job{job:Box::new(task_job),result,credential_revision}
                            });
                            jobs.insert(job.id,(job,handle));
                        }
                    }
                }
    }
    for cancel in scans.values() {
        cancel.store(true, Ordering::Relaxed);
    }
    // Open games keep running; the next start continues their sessions from here.
    sessions.save(&db)?;
    clips.end().await;
    pcs.last_write(&mut db).await;
    db.pause_jobs()?;
    tasks.abort_all();
    Ok(())
}
fn verified_metadata_providers(output: &smart_metadata::Output) -> Vec<&'static str> {
    fn provider(result: &MetadataResult) -> Option<&'static str> {
        if result.artwork.is_none() && result.description.is_none() && result.fields.is_empty() {
            return None;
        }
        match result.provider.as_str() {
            "igdb" => Some("igdb"),
            "steamgriddb" => Some("steamgriddb"),
            _ => None,
        }
    }
    match output {
        smart_metadata::Output::Metadata(result) => provider(result).into_iter().collect(),
        smart_metadata::Output::MetadataBatch(results) => {
            let mut verified: Vec<_> = results.iter().filter_map(provider).collect();
            verified.sort_unstable();
            verified.dedup();
            verified
        }
        smart_metadata::Output::Completion(times) if !times.is_empty() => vec!["hltb"],
        _ => Vec::new(),
    }
}
fn disconnect_account(
    source: Source,
    paths: &DataPaths,
    db: &Database,
    scans: &mut HashMap<Source, Arc<AtomicBool>>,
    tasks: &mut JoinSet<Task>,
    events: &SyncSender<Event>,
    ctx: &Wakeup,
) -> Result<()> {
    if matches!(
        source,
        Source::Epic | Source::Gog | Source::Amazon | Source::Xbox
    ) {
        let profile = paths.root.join("auth").join(source.key());
        let cancel = Arc::new(AtomicBool::new(false));
        scans.insert(source, cancel.clone());
        emit(events, ctx, Event::AccountActivity { source, busy: true });
        tasks.spawn_blocking(move || {
            #[cfg(windows)]
            let result = if source == Source::Epic {
                platform::epic_auth::clear(profile, cancel)
            } else if matches!(source, Source::Amazon | Source::Xbox) {
                bohca_connectors::native_accounts::disconnect(source, profile, cancel)
            } else if profile.exists() {
                platform::gog_browser::run(
                    profile,
                    false,
                    true,
                    Arc::new(AtomicBool::new(false)),
                    cancel,
                    Arc::new(|_| {}),
                    |_, _| Ok(None),
                )
            } else {
                Ok(())
            };
            #[cfg(not(windows))]
            let result = Err(anyhow::anyhow!(t!("worker.windows_required")));
            Task::AccountDisconnected { source, result }
        });
    } else {
        if source == Source::Itch {
            let _ = platform::remove_secret("itch_key");
            credentials(events, ctx);
        }
        db.disconnect_snapshot(source)?;
        emit(
            events,
            ctx,
            Event::AccountProgress(AccountProgress {
                source,
                state: AccountState::NotConnected,
                message: t!("worker.disconnected_from_bohca_historical_2").into(),
            }),
        );
    }
    Ok(())
}
fn abort_jobs(jobs: &mut HashMap<i64, (Job, AbortHandle)>, game: Option<&str>) {
    let ids: Vec<_> = jobs
        .iter()
        .filter(|(_, (j, _))| game.is_none_or(|id| j.game_id == id))
        .map(|(&id, _)| id)
        .collect();
    for id in ids {
        if let Some((_, handle)) = jobs.remove(&id) {
            handle.abort();
        }
    }
}
fn start_cache(
    paths: &DataPaths,
    db: &Database,
    limit: u64,
    all_unused: bool,
    tasks: &mut JoinSet<Task>,
) -> Result<()> {
    let references = db.artwork_references()?;
    let root = paths.artwork.clone();
    tasks.spawn_blocking(move || {
        Task::Cache(bohca_metadata::cache::clean(
            &root,
            &references,
            limit.saturating_mul(1024 * 1024),
            all_unused,
        ))
    });
    Ok(())
}
async fn process_job(
    client: &Providers,
    job: &Job,
    game: &Game,
    external: Option<String>,
    key: Result<String>,
    client_id: Result<String>,
    root: &std::path::Path,
) -> Result<MetadataResult> {
    if job.provider == "steamgriddb"
        && let Some(asset) = game
            .assets
            .iter()
            .find(|a| a.kind == job.asset_kind && a.path.is_file() && job.selected_url.is_none())
    {
        if !asset.thumbnail.is_file() {
            bohca_metadata::repair_thumbnail(&asset.thumbnail)?;
        }
        return Ok(MetadataResult {
            provider: "steamgriddb".into(),
            title: None,
            description: None,
            external_id: None,
            artwork: None,
            fields: Default::default(),
        });
    }
    let key = key?;
    if job.provider == "igdb" {
        return client
            .igdb_game(
                &client_id?,
                &key,
                &external.context(t!("common.choose_an_igdb_match_first"))?,
            )
            .await;
    }
    if let Some(url) = &job.selected_url {
        return client
            .download_asset(url, root, &game.id, job.asset_kind)
            .await;
    }
    let (id, steam) = if let Some(id) = external {
        (id, false)
    } else {
        (
            game.records
                .iter()
                .find(|r| r.source == Source::Steam)
                .map(|r| r.source_id.clone())
                .context(t!("worker.choose_a_steamgriddb_match_first"))?,
            true,
        )
    };
    let choices = client.sgdb_assets(&key, &id, steam, job.asset_kind).await?;
    let mut error = anyhow::anyhow!(t!("worker.no_artwork_found", key = job.asset_kind.label()));
    for choice in choices.into_iter().take(3) {
        match client
            .download_asset(&choice.url, root, &game.id, job.asset_kind)
            .await
        {
            Ok(result) => return Ok(result),
            Err(e) => error = e,
        }
    }
    Err(error)
}
/// Copy a user-selected Playnite artwork file into BOHCA's own cache and
/// produce a bounded thumbnail. Playnite's own files are only ever read.
fn import_artwork(
    root: &Path,
    source: &Path,
    game: &str,
    kind: ArtworkKind,
) -> Result<MetadataResult> {
    let metadata = std::fs::metadata(source)?;
    ensure!(
        metadata.len() <= 20 * 1024 * 1024,
        t!("worker.playnite_artwork_exceeds_the_20_mib")
    );
    let bytes = std::fs::read(source)?;
    let (path, thumbnail) = bohca_metadata::store_local_asset(&bytes, root, game, kind)?;
    Ok(MetadataResult {
        provider: "playnite".into(),
        title: None,
        description: None,
        external_id: None,
        artwork: Some((path, thumbnail, source.to_string_lossy().into_owned())),
        fields: Default::default(),
    })
}
/// Looks through the folders of console games after the person changed something about them.
/// What is no longer there leaves the library, because that is what they wanted.
fn scan_emulated(
    settings: &Settings,
    db: &mut Database,
    scans: &mut HashMap<Source, Arc<AtomicBool>>,
    tasks: &mut JoinSet<Task>,
    again: &mut bool,
) -> Result<()> {
    if let Some(cancel) = scans.get(&Source::Emulated) {
        cancel.store(true, Ordering::Relaxed);
        *again = true;
        return Ok(());
    }
    start_scan(Source::Emulated, settings, db, scans, tasks, true)
}

/// Hardly anyone has every launcher. One that is missing has no games, and only if the library
/// knows some that are installed is something wrong.
fn nothing_there(
    db: &Database,
    source: Source,
    result: Result<Snapshot>,
) -> Result<Result<Snapshot>> {
    match result {
        Err(error)
            if error.is::<bohca_connectors::StoreAbsent>() && !db.has_installed(source)? =>
        {
            Ok(Ok(Snapshot {
                source,
                scope: SnapshotScope::Local,
                games: vec![],
                complete: true,
                warnings: vec![],
            }))
        }
        result => Ok(result),
    }
}
fn start_scan(
    source: Source,
    settings: &Settings,
    db: &mut Database,
    scans: &mut HashMap<Source, Arc<AtomicBool>>,
    tasks: &mut JoinSet<Task>,
    allow_large_removals: bool,
) -> Result<()> {
    ensure!(
        !scans.contains_key(&source),
        t!("worker.is_already_being_scanned", source = source.name())
    );
    let run = db.begin_sync(source, SnapshotScope::Local)?;
    let cancel = Arc::new(AtomicBool::new(false));
    scans.insert(source, cancel.clone());
    if matches!(source, Source::Itch | Source::Gog) {
        db.forget_deleted()?;
    }
    let (settings, placed) = (settings.clone(), db.placed()?);
    tasks.spawn_blocking(move || Task::Scan {
        run,
        source,
        allow_large_removals,
        steam_id: None,
        result: bohca_connectors::scan(source, &settings, &placed, &cancel),
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_launcher_that_is_not_there_is_only_a_problem_for_installed_games() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut db = Database::open(&dir.path().join("library.sqlite3"))?;
        let absent = || Err(bohca_connectors::StoreAbsent("no launcher".into()).into());
        let nothing = nothing_there(&db, Source::Amazon, absent())??;
        assert!(nothing.complete && nothing.games.is_empty());
        let broken = nothing_there(&db, Source::Amazon, Err(anyhow::anyhow!("broken")))?;
        assert!(broken.is_err());
        let run = db.begin_sync(Source::Amazon, SnapshotScope::Local)?;
        let game = DiscoveredGame {
            identities: Default::default(),
            source_id: "one".into(),
            title: "One".into(),
            install_path: Some(dir.path().into()),
            executable: None,
            launch: None,
            owned: false,
            subscription: false,
            imported_playtime_seconds: None,
        };
        let games = vec![game];
        db.apply_snapshot(run, &Snapshot { games, ..nothing })?;
        assert!(nothing_there(&db, Source::Amazon, absent())?.is_err());
        assert!(nothing_there(&db, Source::Epic, absent())?.is_ok());
        Ok(())
    }
    #[test]
    fn identity_and_history_commands_use_the_existing_worker_and_merge_flow() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let paths = DataPaths::resolve(Some(dir.path().to_path_buf()))?;
        paths.create()?;
        let mut db = Database::open(&paths.database)?;
        let mut last = 0;
        for source in [Source::Steam, Source::Gog] {
            let snapshot = Snapshot {
                source,
                scope: SnapshotScope::Local,
                complete: true,
                warnings: vec![],
                games: vec![DiscoveredGame {
                    identities: Default::default(),
                    source_id: "fixture-product".into(),
                    title: "Shared fixture".into(),
                    install_path: None,
                    executable: None,
                    launch: None,
                    owned: false,
                    subscription: false,
                    imported_playtime_seconds: None,
                }],
            };
            last = db.begin_sync(source, snapshot.scope)?;
            db.apply_snapshot(last, &snapshot)?;
        }
        drop(db);
        let worker = Worker::start(paths.clone(), Arc::new(|| {}))?;
        let library = library_state_until(&worker, |d| d.identity.candidates.len() == 1)?;
        let c = library.identity.candidates[0].clone();
        worker.sender.blocking_send(Command::SyncFields {
            run: last,
            after: 0,
        })?;
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut detail = false;
        while Instant::now() < deadline {
            if let Ok(Event::SyncFields { run, fields, .. }) =
                worker.events.recv_timeout(Duration::from_millis(100))
            {
                assert_eq!(run, last);
                assert!(fields.iter().any(|(_, f)| f.field == "catalog_title"));
                detail = true;
                break;
            }
        }
        ensure!(detail, "No sync details emitted by worker");
        worker.sender.blocking_send(Command::IdentityDecision {
            left: c.left.catalog_id.clone(),
            right: c.right.catalog_id.clone(),
            decision: Some("rejected".into()),
        })?;
        library_until(&worker, |d| {
            d.identity
                .candidates
                .first()
                .is_some_and(|c| c.decision.as_deref() == Some("rejected"))
        })?;
        worker.sender.blocking_send(Command::IdentityDecision {
            left: c.left.catalog_id.clone(),
            right: c.right.catalog_id.clone(),
            decision: None,
        })?;
        library_until(&worker, |d| {
            d.identity
                .candidates
                .first()
                .is_some_and(|c| c.decision.is_none())
        })?;
        let edit = |game: &str, edit| Command::Edit {
            changes: vec![Change {
                games: vec![game.to_owned()],
                edit,
            }],
            step: EditStep::New,
        };
        let merge = Edit::Merge(c.right.game_id.clone());
        worker.sender.blocking_send(edit(&c.left.game_id, merge))?;
        library_until(&worker, |d| {
            d.games.len() == 1 && d.identity.candidates.is_empty()
        })?;
        worker
            .sender
            .blocking_send(edit(&c.left.game_id, Edit::Split(c.right.catalog_id)))?;
        library_until(&worker, |d| d.games.len() == 2)?;
        drop(worker);
        let db = wait_closed(&paths.database)?;
        assert_eq!(db.library()?.len(), 2);
        Ok(())
    }
    #[test]
    fn offline_startup_preserves_queue_and_rejects_provider_work_before_credentials() -> Result<()>
    {
        let dir = tempfile::tempdir()?;
        let paths = DataPaths::resolve(Some(dir.path().to_path_buf()))?;
        paths.create()?;
        let mut db = Database::open(&paths.database)?;
        db.save_settings(&Settings {
            offline: true,
            jobs_paused: false,
            ..Default::default()
        })?;
        let game = db.add_manual("Offline fixture", LaunchTarget::Steam { app_id: 620 })?;
        db.enqueue(&game, "igdb")?;
        drop(db);
        let worker = Worker::start(paths.clone(), Arc::new(|| {}))?;
        let state = library_state_until(&worker, |d| d.games.len() == 1)?;
        assert_eq!(state.jobs[0].state, "pending");
        worker.sender.blocking_send(Command::Search {
            game,
            provider: "igdb".into(),
            kind: ArtworkKind::Grid,
        })?;
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut rejected = false;
        while Instant::now() < deadline {
            if let Ok(Event::Error(message)) =
                worker.events.recv_timeout(Duration::from_millis(100))
            {
                assert!(message.contains("Offline mode"));
                rejected = true;
                break;
            }
        }
        assert!(rejected);
        std::thread::sleep(Duration::from_millis(600));
        worker.sender.blocking_send(Command::Reload)?;
        let state = library_state_until(&worker, |d| !d.jobs.is_empty())?;
        assert_eq!(state.jobs[0].attempts, 0);
        assert_eq!(state.jobs[0].state, "pending");
        drop(worker);
        let db = wait_closed(&paths.database)?;
        assert!(db.settings()?.offline);
        Ok(())
    }
    /// The real path from Play to a stored playtime, with a harmless system tool.
    #[test]
    fn launching_twice_counts_one_continuous_session() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let folder = dir.path().join("Some Game");
        std::fs::create_dir(&folder)?;
        let executable = folder.join("game.exe");
        let system = PathBuf::from(std::env::var("SystemRoot")?).join("System32");
        std::fs::copy(system.join("PING.EXE"), &executable)?;
        let paths = DataPaths::resolve(Some(dir.path().join("data")))?;
        paths.create()?;
        let mut db = Database::open(&paths.database)?;
        let game = db.add_manual(
            "Some Game",
            LaunchTarget::Executable {
                path: executable,
                args: ["-n", "4", "127.0.0.1"].map(String::from).to_vec(),
                working_dir: None,
                env: vec![],
            },
        )?;
        let profile = db.library()?.remove(0).profiles.remove(0).id;
        drop(db);

        let worker = Worker::start(paths.clone(), Arc::new(|| {}))?;
        let launch = || {
            worker.sender.blocking_send(Command::Launch {
                game: game.clone(),
                profile: profile.clone(),
                anyway: true,
            })?;
            anyhow::Ok(())
        };
        launch()?;
        // The first run lasts about 3 s; start again while its session still waits.
        std::thread::sleep(Duration::from_secs(5));
        launch()?;
        let library = library_state_until(&worker, |d| d.games[0].observed_seconds > 0)?;
        let played = library.games[0].observed_seconds;
        assert!((4..=9).contains(&played), "counted {played} s");
        Ok(())
    }
    /// What is told about a game from its start to its end, and a pause in between.
    #[test]
    fn a_paused_game_is_summed_up_without_the_pause() -> Result<()> {
        let (_dir, paths, mut game) = game_running_elsewhere(16)?;
        let worker = Worker::start(paths, Arc::new(|| {}))?;
        let library = library_state_until(&worker, |d| d.games[0].last_played.is_some())?;
        let id = library.games[0].id.clone();
        std::thread::sleep(Duration::from_secs(4));
        let pause = |paused| {
            let game = id.clone();
            let command = Command::PauseCount { game, paused };
            (worker.sender.blocking_send(command)).map_err(anyhow::Error::from)
        };
        pause(true)?;
        std::thread::sleep(Duration::from_secs(5));
        pause(false)?;
        let (mut told, until) = (Vec::new(), Instant::now() + Duration::from_secs(60));
        let over = loop {
            ensure!(Instant::now() < until, "the end was not told");
            match worker.events.recv_timeout(Duration::from_millis(500)) {
                Ok(Event::Paused(paused)) => told.push(paused),
                Ok(Event::GameGone(_)) => anyhow::bail!("it was not started from BOHCA"),
                Ok(Event::GameOver(over)) => break over,
                _ => {}
            }
        };
        game.wait()?;
        assert_eq!(told, [vec![id.clone()], vec![]]);
        assert_eq!(
            (over.game.as_str(), over.total),
            (id.as_str(), over.seconds)
        );
        // 16 s of game, noticed after at most 3 s, of which 5 s were paused.
        assert!(
            (6..=12).contains(&over.seconds),
            "counted {} s",
            over.seconds
        );
        assert!((0..60).contains(&(now() - over.started)));
        Ok(())
    }

    #[test]
    fn a_changed_profile_takes_the_place_of_the_old_one() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let paths = DataPaths::resolve(Some(dir.path().join("data")))?;
        paths.create()?;
        let target = |env: &[(&str, &str)]| -> Result<LaunchTarget> {
            Ok(LaunchTarget::Executable {
                path: std::env::current_exe()?,
                args: vec![],
                working_dir: None,
                env: (env.iter())
                    .map(|&(name, value)| (name.to_owned(), value.to_owned()))
                    .collect(),
            })
        };
        let game = Database::open(&paths.database)?.add_manual("Some Game", target(&[])?)?;
        let worker = Worker::start(paths, Arc::new(|| {}))?;
        let change = |target, replaces| {
            let game = game.clone();
            let command = Command::Profile {
                game,
                target,
                replaces,
            };
            (worker.sender.blocking_send(command)).map_err(anyhow::Error::from)
        };
        change(target(&[("A", "1")])?, None)?;
        let library = library_state_until(&worker, |d| d.games[0].profiles.len() == 2)?;
        let own = |data: &LibraryData| data.games[0].profiles.iter().find(|p| p.own).cloned();
        let first = own(&library).context("no profile")?;
        assert!(first.preferred);
        change(target(&[("A", "2")])?, Some(first.id.clone()))?;
        let library = library_state_until(&worker, |d| {
            own(d).is_some_and(|profile| profile.id != first.id) && d.games[0].profiles.len() == 2
        })?;
        let second = own(&library).context("no profile")?;
        assert!(second.preferred);
        assert_eq!(second.target, target(&[("A", "2")])?);
        Ok(())
    }

    /// A game made of the command line of Windows, which writes down how it was started.
    struct ModdedGame {
        dir: tempfile::TempDir,
        paths: DataPaths,
        home: bohca_connectors::mod_files::Home,
        mods: bohca_connectors::mod_files::State,
    }

    impl ModdedGame {
        fn folder(&self) -> PathBuf {
            self.dir.path().join("game")
        }

        fn start(&self, worker: &Worker, game: &Game) -> Result<String> {
            let said = self.folder().join("said.txt");
            let _ = std::fs::remove_file(&said);
            worker.sender.blocking_send(Command::Launch {
                game: game.id.clone(),
                profile: game.profiles[0].id.clone(),
                anyway: true,
            })?;
            let until = Instant::now() + Duration::from_secs(20);
            while Instant::now() < until {
                // It is there before it is written.
                if let Ok(text) = std::fs::read_to_string(&said)
                    && text.ends_with('\n')
                {
                    return Ok(text);
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            anyhow::bail!("the game did not start")
        }
    }

    fn modded_game(
        loader: bohca_core::mods::LoaderKind,
        core: &str,
        proxy: &str,
    ) -> Result<ModdedGame> {
        use bohca_connectors::mod_files::{Home, Layout};
        use bohca_core::mods::{Get, ModGame, ModList, Rule};
        let dir = tempfile::tempdir()?;
        let game_folder = dir.path().join("game");
        std::fs::create_dir_all(game_folder.join("Some Game_Data"))?;
        let program = game_folder.join("Some Game.exe");
        let system = PathBuf::from(std::env::var("SystemRoot")?).join("System32");
        std::fs::copy(system.join("cmd.exe"), &program)?;
        let paths = DataPaths::resolve(Some(dir.path().join("data")))?;
        paths.create()?;

        let mods = paths.root.join("mods");
        let list = ModList {
            games: vec![ModGame {
                key: "some-game".into(),
                name: "Some Game".into(),
                steam: Vec::new(),
                loader,
                rules: vec![Rule {
                    folder: "BepInEx/plugins".into(),
                    apart: true,
                    rest: true,
                    ..Default::default()
                }],
            }],
            loaders: [("a-Loader".to_owned(), String::new())].into(),
            loader_kinds: [("a-Loader".to_owned(), loader)].into(),
        };
        bohca_metadata::thunderstore::save_games(&mods.join("games.json"), &list)?;
        let home = Home::of(&mods, "some-game");
        let mut state = home.load()?;
        let profile = home.add_profile(&mut state, "One")?;
        let archive = dir.path().join("a.zip");
        for (name, file) in [("a-Loader", core), ("b-Mod", "Mod.dll")] {
            let mut files = vec![(file.to_owned(), b"code".to_vec())];
            if name == "a-Loader" {
                files.push((proxy.into(), b"proxy".to_vec()));
            }
            std::fs::write(&archive, bohca_connectors::zip_of(&files)?)?;
            let get = Get {
                name: name.into(),
                version: "1.0.0".into(),
                size: 0,
                about: String::new(),
                needs: Vec::new(),
                chosen: true,
            };
            let layout = Layout {
                rules: &list.games[0].rules,
                loaders: &list.loaders,
            };
            let pace = bohca_connectors::game_files::Pace::default();
            home.put(&mut state, &profile, &get, &archive, &layout, &pace)?;
        }

        let mut db = Database::open(&paths.database)?;
        db.add_manual(
            "Some Game",
            LaunchTarget::Executable {
                path: program,
                args: ["/d", "/c", "echo", ">said.txt"].map(str::to_owned).into(),
                working_dir: None,
                env: vec![],
            },
        )?;
        drop(db);
        Ok(ModdedGame {
            dir,
            paths,
            home,
            mods: state,
        })
    }

    #[test]
    fn games_start_with_their_mods_only_when_wanted() -> Result<()> {
        let mut modded = modded_game(
            bohca_core::mods::LoaderKind::BepInEx,
            "BepInEx/core/BepInEx.Preloader.dll",
            "winhttp.dll",
        )?;
        let game_folder = modded.folder();
        let worker = Worker::start(modded.paths.clone(), Arc::new(|| {}))?;
        let library = library_state_until(&worker, |d| d.games.len() == 1)?;
        let game = &library.games[0];
        assert!(!modded.start(&worker, game)?.contains("doorstop"));
        assert!(!game_folder.join("winhttp.dll").exists());
        modded.home.turn(&mut modded.mods, true)?;
        let text = modded.start(&worker, game)?;
        assert!(
            text.contains("--doorstop-enable true --doorstop-target"),
            "{text}"
        );
        assert!(text.contains("BepInEx.Preloader.dll"), "{text}");
        assert_eq!(std::fs::read(game_folder.join("winhttp.dll"))?, b"proxy");
        let config = std::fs::read_to_string(game_folder.join("doorstop_config.ini"))?;
        assert!(config.contains("enabled=false"));
        Ok(())
    }

    /// Such a loader has no switch, so it may only lie there while the game runs with mods.
    #[test]
    fn loaders_that_always_load_leave_the_game_again() -> Result<()> {
        let mut modded = modded_game(
            bohca_core::mods::LoaderKind::MelonLoader,
            "MelonLoader/net6/MelonLoader.dll",
            "version.dll",
        )?;
        let proxy = modded.folder().join("version.dll");
        let at_home = modded.home.clone();
        let is_gone = |seconds| {
            let until = Instant::now() + Duration::from_secs(seconds);
            // BOHCA writes down that it is out after it took the file away.
            let is_out = || !proxy.exists() && at_home.load().is_ok_and(|mods| !mods.is_in_game());
            while !is_out() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(50));
            }
            is_out()
        };
        // BOHCA was closed before the game was.
        let (home, folder) = (modded.home.clone(), modded.folder());
        let loader = bohca_core::mods::LoaderKind::MelonLoader;
        home.turn(&mut modded.mods, true)?;
        home.ready(&mut modded.mods, loader, &folder)?;
        assert!(proxy.exists());
        let worker = Worker::start(modded.paths.clone(), Arc::new(|| {}))?;
        let library = library_state_until(&worker, |d| d.games.len() == 1)?;
        let game = &library.games[0];
        assert!(is_gone(10), "still there after the start of BOHCA");

        let text = modded.start(&worker, game)?;
        assert!(text.contains("--melonloader.basedir"), "{text}");
        assert!(proxy.exists());
        assert!(is_gone(40), "still there after the game");

        // Mods were switched off while the loader was still there.
        modded.mods = home.load()?;
        home.ready(&mut modded.mods, loader, &folder)?;
        home.turn(&mut modded.mods, false)?;
        assert!(!modded.start(&worker, game)?.contains("melonloader"));
        assert!(!proxy.exists());
        Ok(())
    }

    /// From choosing a folder to playing, with a system tool in the place of the emulator.
    #[test]
    fn console_games_are_added_played_and_taken_out_again() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let roms = dir.path().join("PSP");
        std::fs::create_dir(&roms)?;
        for name in ["One (Europe).iso", "Two.iso"] {
            std::fs::write(roms.join(name), "")?;
        }
        let program = dir.path().join("PPSSPPWindows64.exe");
        let system = PathBuf::from(std::env::var("SystemRoot")?).join("System32");
        // It reads the file that it is given and ends.
        std::fs::copy(system.join("sort.exe"), &program)?;
        let paths = DataPaths::resolve(Some(dir.path().join("data")))?;
        paths.create()?;
        drop(Database::open(&paths.database)?);
        let worker = Worker::start(paths, Arc::new(|| {}))?;
        let mut settings = Settings {
            offline: true,
            rom_folders: vec![RomFolder {
                path: roms,
                platform: None,
            }],
            emulator_programs: vec![program],
            ..Default::default()
        };
        let change = |settings: &Settings| -> Result<()> {
            let command = Command::Settings(Box::new(settings.clone()));
            Ok(worker.sender.blocking_send(command)?)
        };
        change(&settings)?;
        let library = library_state_until(&worker, |d| d.games.len() == 2)?;
        let game = &library.games[0];
        assert_eq!(game.title, "One");
        worker.sender.blocking_send(Command::Launch {
            game: game.id.clone(),
            profile: game.profiles[0].id.clone(),
            anyway: true,
        })?;
        let library = library_state_until(&worker, |d| d.games[0].observed_seconds > 0)?;
        assert_eq!(library.games[1].observed_seconds, 0);
        settings.rom_folders.clear();
        change(&settings)?;
        // The one that was played stays, so that its time is not lost.
        let library = library_state_until(&worker, |d| d.games.len() == 1)?;
        assert!(library.games[0].title == "One" && !library.games[0].installed());
        Ok(())
    }
    /// A game started by something else is noticed, counted and shown without any command.
    #[test]
    fn a_game_started_elsewhere_is_counted() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let folder = dir.path().join("Some Game");
        std::fs::create_dir(&folder)?;
        let executable = folder.join("game.exe");
        let system = PathBuf::from(std::env::var("SystemRoot")?).join("System32");
        std::fs::copy(system.join("PING.EXE"), &executable)?;
        let paths = DataPaths::resolve(Some(dir.path().join("data")))?;
        paths.create()?;
        let mut db = Database::open(&paths.database)?;
        db.add_manual(
            "Some Game",
            LaunchTarget::Executable {
                path: executable.clone(),
                args: vec![],
                working_dir: None,
                env: vec![],
            },
        )?;
        drop(db);

        let worker = Worker::start(paths, Arc::new(|| {}))?;
        let mut game = std::process::Command::new(&executable)
            .args(["-n", "11", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()?;
        library_until(&worker, |d| d.games[0].last_played.is_some())?;
        let library = library_state_until(&worker, |d| d.games[0].observed_seconds > 0)?;
        game.wait()?;
        // It runs for about 10 s and is noticed after at most 3 s.
        let played = library.games[0].observed_seconds;
        assert!((5..=11).contains(&played), "counted {played} s");
        Ok(())
    }
    /// A library with one game, and that game started by something other than BOHCA.
    fn game_running_elsewhere(
        seconds: u32,
    ) -> Result<(tempfile::TempDir, DataPaths, std::process::Child)> {
        let dir = tempfile::tempdir()?;
        let folder = dir.path().join("Some Game");
        std::fs::create_dir(&folder)?;
        let executable = folder.join("game.exe");
        let system = PathBuf::from(std::env::var("SystemRoot")?).join("System32");
        std::fs::copy(system.join("PING.EXE"), &executable)?;
        let paths = DataPaths::resolve(Some(dir.path().join("data")))?;
        paths.create()?;
        Database::open(&paths.database)?.add_manual(
            "Some Game",
            LaunchTarget::Executable {
                path: executable.clone(),
                args: vec![],
                working_dir: None,
                env: vec![],
            },
        )?;
        let game = std::process::Command::new(&executable)
            .args(["-n", &(seconds + 1).to_string(), "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()?;
        Ok((dir, paths, game))
    }
    /// Follows the game for a few seconds, then closes BOHCA while it still runs.
    fn play_then_close_bohca(paths: &DataPaths) -> Result<i64> {
        let worker = Worker::start(paths.clone(), Arc::new(|| {}))?;
        library_until(&worker, |d| d.games[0].last_played.is_some())?;
        std::thread::sleep(Duration::from_secs(5));
        drop(worker);
        let open = wait_closed(&paths.database)?.open_sessions()?;
        assert_eq!(open.len(), 1, "the session must stay open");
        Ok(open[0].played)
    }
    #[test]
    fn a_game_that_outlives_bohca_keeps_its_session() -> Result<()> {
        let (_dir, paths, mut game) = game_running_elsewhere(20)?;
        let before = play_then_close_bohca(&paths)?;
        assert!((3..=8).contains(&before), "saved {before} s");
        std::thread::sleep(Duration::from_secs(5));
        let worker = Worker::start(paths, Arc::new(|| {}))?;
        let library = library_state_until(&worker, |d| d.games[0].observed_seconds > 0)?;
        game.wait()?;
        // 20 s of game, noticed after at most 3 s; the time without BOHCA is included.
        let played = library.games[0].observed_seconds;
        assert!((15..=21).contains(&played), "counted {played} s");
        Ok(())
    }
    #[test]
    fn a_game_closed_while_bohca_was_away_keeps_the_saved_time() -> Result<()> {
        let (_dir, paths, mut game) = game_running_elsewhere(60)?;
        let before = play_then_close_bohca(&paths)?;
        game.kill()?;
        game.wait()?;
        std::thread::sleep(Duration::from_secs(3));
        let worker = Worker::start(paths, Arc::new(|| {}))?;
        let library = library_state_until(&worker, |_| true)?;
        assert_eq!(library.games[0].observed_seconds, before);
        Ok(())
    }
    #[test]
    fn a_chosen_save_folder_is_backed_up_and_remembered() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let folder = dir.path().join("My saves");
        std::fs::create_dir(&folder)?;
        std::fs::write(folder.join("a.sav"), "one")?;
        let paths = DataPaths::resolve(Some(dir.path().join("data")))?;
        paths.create()?;
        let mut db = Database::open(&paths.database)?;
        db.add_manual(
            "A game no save list knows 7391",
            LaunchTarget::Executable {
                path: std::env::current_exe()?,
                args: vec![],
                working_dir: None,
                env: vec![],
            },
        )?;
        let game = db.library()?.remove(0);
        drop(db);
        let worker = Worker::start(paths, Arc::new(|| {}))?;
        let ask = |work| -> Result<saves::SavesView> {
            let game = Box::new(game.clone());
            worker.sender.blocking_send(Command::Saves { game, work })?;
            let deadline = Instant::now() + Duration::from_secs(20);
            while Instant::now() < deadline {
                match worker.events.recv_timeout(Duration::from_millis(500)) {
                    Ok(Event::Saves { view, .. }) => return Ok(view),
                    Ok(Event::Error(error)) => anyhow::bail!("{error}"),
                    _ => {}
                }
            }
            anyhow::bail!("No answer about saves")
        };
        assert!(ask(saves::Work::Look)?.found.places.is_empty());
        assert!(ask(saves::Work::Back { folder: None }).is_err());
        let view = ask(saves::Work::Back {
            folder: Some(folder.clone()),
        })?;
        assert_eq!(view.found.by, platform::FoundBy::Chosen);
        // The next backup uses that folder without asking.
        std::fs::write(folder.join("a.sav"), "two")?;
        let view = ask(saves::Work::Back { folder: None })?;
        assert_eq!(view.backups.len(), 2);

        let first = Box::new(view.backups[1].clone());
        let view = ask(saves::Work::Restore(first.clone()))?;
        assert_eq!(std::fs::read_to_string(folder.join("a.sav"))?, "one");
        assert!(view.backups[0].before_restore);
        assert_eq!(ask(saves::Work::Delete(first))?.backups.len(), 2);
        Ok(())
    }
    fn library_until(worker: &Worker, predicate: impl Fn(&LibraryData) -> bool) -> Result<()> {
        library_state_until(worker, predicate).map(|_| ())
    }
    fn library_state_until(
        worker: &Worker,
        predicate: impl Fn(&LibraryData) -> bool,
    ) -> Result<LibraryData> {
        let deadline = Instant::now() + Duration::from_secs(90);
        while Instant::now() < deadline {
            match worker.events.recv_timeout(Duration::from_millis(500)) {
                Ok(Event::Library(data)) if predicate(&data) => return Ok(data),
                Ok(Event::Error(error)) => anyhow::bail!("Worker command failed: {error}"),
                _ => {}
            }
        }
        anyhow::bail!("Worker library update timed out")
    }
    fn wait_closed(path: &std::path::Path) -> Result<Database> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match Database::open(path) {
                Ok(db) => return Ok(db),
                Err(error) => {
                    if Instant::now() >= deadline {
                        return Err(error);
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
        }
    }
    #[test]
    #[ignore = "Opt-in live SGDB/IGDB test; requires user-configured credentials and network"]
    fn live_metadata_worker_preserves_completed_assets_across_pause_and_restart() -> Result<()> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let igdb_id = runtime.block_on(async {
            let client = Providers::new()?;
            let id = secret("igdb_client_id")?;
            let token = secret("igdb_token")?;
            client
                .search_igdb(&id, &token, "Portal 2")
                .await?
                .into_iter()
                .find(|g| g.title == "Portal 2")
                .map(|g| g.id)
                .context("IGDB Portal 2 fixture identity missing")
        })?;
        let dir = tempfile::tempdir()?;
        let paths = DataPaths::resolve(Some(dir.path().into()))?;
        paths.create()?;
        let mut db = Database::open(&paths.database)?;
        db.save_settings(&Settings {
            jobs_paused: true,
            ..Default::default()
        })?;
        let snapshot = Snapshot {
            source: Source::Steam,
            scope: SnapshotScope::Account,
            complete: true,
            warnings: vec![],
            games: vec![DiscoveredGame {
                identities: Default::default(),
                source_id: "620".into(),
                title: "Portal 2".into(),
                install_path: None,
                executable: None,
                launch: Some(LaunchTarget::Steam { app_id: 620 }),
                owned: true,
                subscription: false,
                imported_playtime_seconds: Some(600),
            }],
        };
        let run = db.begin_sync(snapshot.source, snapshot.scope)?;
        db.apply_snapshot(run, &snapshot)?;
        let game = db.library()?.remove(0);
        db.set_override(&game.id, "title", Some("My Portal 2"))?;
        db.set_metadata_overrides(
            &game.id,
            Some(&std::collections::BTreeMap::from([(
                "genres".into(),
                "User genre".into(),
            )])),
        )?;
        db.approve_identity(&game.id, "igdb", &igdb_id.to_string())?;
        db.enqueue_assets(
            "steamgriddb",
            &ArtworkKind::ALL.map(|kind| (game.id.clone(), kind)),
        )?;
        db.enqueue(&game.id, "igdb")?;
        drop(db);
        let worker = Worker::start(paths.clone(), Arc::new(|| {}))?;
        library_until(&worker, |d| d.jobs.len() == 5)?;
        worker.sender.blocking_send(Command::PauseJobs(false))?;
        let checkpoint = library_state_until(&worker, |d| {
            d.jobs.iter().any(|j| j.state == "completed") && !d.games[0].assets.is_empty()
        })?
        .games
        .remove(0)
        .assets;
        worker.sender.blocking_send(Command::PauseJobs(true))?;
        library_until(&worker, |d| {
            d.jobs.iter().all(|j| j.state != "running")
                && d.jobs.iter().any(|j| j.state == "pending")
        })?;
        drop(worker);
        let db = wait_closed(&paths.database)?;
        assert!(db.settings()?.jobs_paused);
        drop(db);
        let worker = Worker::start(paths.clone(), Arc::new(|| {}))?;
        library_until(&worker, |d| d.jobs.len() == 5)?;
        worker.sender.blocking_send(Command::PauseJobs(false))?;
        let final_state = library_state_until(&worker, |d| {
            d.jobs.len() == 5 && d.jobs.iter().all(|j| j.state == "completed")
        })?;
        assert_eq!(final_state.games[0].assets.len(), 4);
        assert_eq!(final_state.games[0].metadata.len(), 6);
        assert_eq!(final_state.games[0].title, "My Portal 2");
        assert_eq!(final_state.games[0].metadata["genres"], "User genre");
        for asset in checkpoint {
            assert!(
                final_state.games[0]
                    .assets
                    .iter()
                    .any(|a| a.kind == asset.kind && a.path == asset.path)
            );
        }
        drop(worker);
        drop(wait_closed(&paths.database)?);
        Ok(())
    }
    #[test]
    fn cancel_all_persists_pause_so_automatic_care_cannot_restart() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let paths = DataPaths::resolve(Some(dir.path().into()))?;
        paths.create()?;
        let db = Database::open(&paths.database)?;
        db.save_settings(&Settings {
            offline: true,
            jobs_paused: false,
            ..Default::default()
        })?;
        drop(db);
        let worker = Worker::start(paths.clone(), Arc::new(|| {}))?;
        library_until(&worker, |data| data.games.is_empty())?;
        worker.sender.blocking_send(Command::Cancel)?;
        library_until(&worker, |data| data.games.is_empty())?;
        drop(worker);
        let db = wait_closed(&paths.database)?;
        assert!(db.settings()?.jobs_paused);
        assert!(db.settings()?.automatic_metadata);
        assert!(db.settings()?.automatic_hltb);
        Ok(())
    }
    #[test]
    fn paused_worker_batches_deduplicate_and_cancel_only_the_selected_game() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let paths = DataPaths::resolve(Some(dir.path().into()))?;
        paths.create()?;
        let mut db = Database::open(&paths.database)?;
        let settings = Settings {
            jobs_paused: true,
            ..Default::default()
        };
        db.save_settings(&settings)?;
        let snapshot = Snapshot {
            source: Source::Steam,
            scope: SnapshotScope::Account,
            complete: true,
            warnings: vec![],
            games: (0..20)
                .map(|i| DiscoveredGame {
                    identities: Default::default(),
                    source_id: (10000 + i).to_string(),
                    title: format!("Queue fixture {i}"),
                    install_path: None,
                    executable: None,
                    launch: Some(LaunchTarget::Steam { app_id: 10000 + i }),
                    owned: true,
                    subscription: false,
                    imported_playtime_seconds: None,
                })
                .collect(),
        };
        let run = db.begin_sync(snapshot.source, snapshot.scope)?;
        db.apply_snapshot(run, &snapshot)?;
        let ids: Vec<_> = db.library()?.into_iter().map(|g| g.id).collect();
        drop(db);
        let worker = Worker::start(paths.clone(), Arc::new(|| {}))?;
        library_until(&worker, |data| data.games.len() == 20)?;
        worker.sender.blocking_send(Command::Batch {
            games: ids.clone(),
            provider: "steamgriddb".into(),
            kinds: ArtworkKind::ALL.to_vec(),
            missing_only: true,
        })?;
        library_until(&worker, |data| {
            data.jobs.len() == 80 && data.jobs.iter().all(|j| j.state == "pending")
        })?;
        worker.sender.blocking_send(Command::Batch {
            games: ids.clone(),
            provider: "steamgriddb".into(),
            kinds: ArtworkKind::ALL.to_vec(),
            missing_only: true,
        })?;
        library_until(&worker, |data| data.jobs.len() == 80)?;
        worker
            .sender
            .blocking_send(Command::CancelGame(ids[0].clone()))?;
        library_until(&worker, |data| {
            data.jobs.iter().filter(|j| j.state == "cancelled").count() == 4
                && data.jobs.iter().filter(|j| j.state == "pending").count() == 76
        })?;
        worker
            .sender
            .blocking_send(Command::ResumeJobs(Some(ids[0].clone())))?;
        library_until(&worker, |data| {
            data.jobs.len() == 80 && data.jobs.iter().all(|j| j.state == "pending")
        })?;
        drop(worker);
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match Database::open(&paths.database) {
                Ok(db) => {
                    assert!(db.settings()?.jobs_paused);
                    assert_eq!(db.jobs()?.len(), 80);
                    break;
                }
                Err(error) => {
                    if Instant::now() >= deadline {
                        return Err(error);
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
        }
        Ok(())
    }
}
