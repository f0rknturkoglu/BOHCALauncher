mod achievement_sources;
mod achievements;
mod after_game;
pub mod ambience;
pub mod assets;
mod backdrop;
mod before_start;
pub(crate) mod calendar;
mod cards;
mod care;
mod collections;
mod companions;
pub mod components;
mod couch;
mod cutting;
mod details;
mod downloads;
mod edits;
mod emulators;
mod facts;
mod friends;
pub(crate) mod gallery;
mod groups;
mod health;
mod home;
mod letters;
mod library;
mod list;
mod missing_packages;
mod modals;
pub(crate) mod names;
mod news;
mod notices;
mod notifications;
mod overlay;
mod palette;
mod pc_sync;
mod queue_rules;
mod quick_view;
mod reach;
mod requests;
mod resting;
mod restoring;
mod review;
mod rhythm;
mod running;
mod screens;
mod series;
mod settings;
mod settings_index;
mod shell;
mod similar;
mod smart;
mod sources;
pub mod state;
mod stats;
mod steam_family;
mod storage;
mod suggest;
pub mod theme;
mod updates;
mod welcome;
mod why_not;
mod wishes;
mod year_goal;
mod year_story;

pub use assets::BohcaAssets;
pub use state::SmokeOptions;

use crate::{
    ui::{
        assets::{Icon, ImageCache, MAX_UPLOADS_PER_FRAME},
        components::text_input::{self, TextInput},
        home::HomeLayout,
        state::{
            ArtworkModalState, CardDensity, CardMeta, CompletionEditState, FilterCriteria,
            FrameCadence, HltbDialog, HomeFeed, LibraryFilters, LibrarySummary, ManualForm,
            MatchesModalState, MetadataEditorState, PerfStats, SortBy, Surface, build_card_meta,
            compute_filtered_indices,
        },
        theme::{TITLEBAR_HEIGHT, ThemeTokens, font_family, init_fonts},
    },
    worker::{
        Command, Event, LibraryData, Worker,
        saves::{self, SavesView},
        updates::State as UpdateState,
    },
};
use bohca_core::goal::write_day;
use bohca_core::t;
use bohca_core::{
    AccountProgress, ArtworkKind, ConnectionHealth, FrameRate, Preset, Settings, Source,
    SyncFieldChange, ThemeMode, ThemePalette,
    i18n::LanguageChoice,
    identity::CandidateReport,
    playnite::{PlayniteImportOptions, PlaynitePreview},
    search::SearchKey,
};
use bohca_metadata::{GameMediaBundle, cache::CacheReport};
use bohca_platform_windows::{
    DataPaths, GamepadAction, GamepadNavigator, LaunchScreen, PackagedApp, PadFamily,
    StorageContext, SystemThemeInfo, TrayEvent, TrayIcon, query_system_theme,
};
use gpui::{
    App, Context, Entity, FocusHandle, Focusable, KeyBinding, ListAlignment, ListState,
    MouseButton, MouseDownEvent, MouseMoveEvent, NavigationDirection, Pixels, Point, Render,
    ScrollHandle, ScrollStrategy, Task, UniformListScrollHandle, Window, WindowAppearance, actions,
    div, linear_color_stop, linear_gradient, prelude::*, px,
};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use tokio::sync::Notify;

actions!(
    bohca_app,
    [
        FocusSearch,
        DismissOverlay,
        PrevMedia,
        NextMedia,
        ToggleMediaPlay,
        OpenPalette,
        PaletteUp,
        PaletteDown,
        PaletteOpenPage,
        UndoEdit,
        RedoEdit,
        SelectAllGames,
        FocusNext,
        FocusPrev,
        MoveUp,
        MoveDown,
        PageUp,
        PageDown,
        OpenRinged,
        RingedMenu,
        ToggleCouch
    ]
);

/// For plain keys, which would otherwise never reach a field that is being typed in.
const OUTSIDE_TEXT: &str = "BohcaApp && !TextInput";

pub fn bind_keys(cx: &mut App) {
    text_input::bind_keys(cx);
    cx.bind_keys([
        KeyBinding::new("ctrl-f", FocusSearch, Some("BohcaApp")),
        KeyBinding::new("ctrl-k", OpenPalette, Some("BohcaApp")),
        KeyBinding::new("escape", DismissOverlay, Some("BohcaApp")),
        KeyBinding::new("f11", ToggleCouch, None),
        KeyBinding::new("left", PrevMedia, Some("BohcaApp")),
        KeyBinding::new("right", NextMedia, Some("BohcaApp")),
        KeyBinding::new("space", ToggleMediaPlay, Some(OUTSIDE_TEXT)),
        KeyBinding::new("ctrl-z", UndoEdit, Some(OUTSIDE_TEXT)),
        KeyBinding::new("ctrl-y", RedoEdit, Some(OUTSIDE_TEXT)),
        KeyBinding::new("ctrl-shift-z", RedoEdit, Some(OUTSIDE_TEXT)),
        KeyBinding::new("ctrl-a", SelectAllGames, Some(OUTSIDE_TEXT)),
        KeyBinding::new("tab", FocusNext, Some("BohcaApp")),
        KeyBinding::new("shift-tab", FocusPrev, Some("BohcaApp")),
        KeyBinding::new("up", MoveUp, Some(OUTSIDE_TEXT)),
        KeyBinding::new("down", MoveDown, Some(OUTSIDE_TEXT)),
        KeyBinding::new("pageup", PageUp, Some(OUTSIDE_TEXT)),
        KeyBinding::new("pagedown", PageDown, Some(OUTSIDE_TEXT)),
        KeyBinding::new("enter", OpenRinged, Some(OUTSIDE_TEXT)),
        KeyBinding::new("menu", RingedMenu, Some(OUTSIDE_TEXT)),
        KeyBinding::new("shift-f10", RingedMenu, Some(OUTSIDE_TEXT)),
        KeyBinding::new("up", PaletteUp, Some("Palette > TextInput")),
        KeyBinding::new("down", PaletteDown, Some("Palette > TextInput")),
        KeyBinding::new("shift-enter", PaletteOpenPage, Some("Palette > TextInput")),
    ]);
}

const SCROLL_MEASUREMENT: Duration = Duration::from_secs(6);
/// Pixels per second; fast enough that new covers keep entering the window.
const SCROLL_SPEED: f32 = 2_400.0;

pub struct AppLaunchConfig {
    pub worker: Worker,
    pub wakeup: Arc<Notify>,
    pub paths: DataPaths,
    pub smoke: SmokeOptions,
    pub launch_started: Instant,
    pub fps_override: Option<FrameRate>,
    pub start_in_tray: bool,
    pub start_in_couch: bool,
    /// Start this game as soon as the library is there.
    pub play: Option<String>,
    pub launch_screen: Option<LaunchScreen>,
}

pub struct BohcaApp {
    focus_handle: FocusHandle,
    worker: Worker,
    paths: DataPaths,
    storage_context: Option<StorageContext>,
    data: LibraryData,
    settings: Settings,
    loaded: bool,
    surface: Surface,
    /// Surface to restore when a game page closes.
    details_return: Surface,
    settings_section: usize,
    settings_input: Entity<TextInput>,
    settings_query: String,
    settings_scroll: ScrollHandle,
    settings_goal: Option<settings_index::Goal>,

    // Home stage
    home: HomeFeed,
    home_list: ListState,
    home_layout: HomeLayout,
    spotlight: Option<String>,
    spotlight_prev: Option<String>,
    shelf_pages: HashMap<usize, usize>,
    metadata_busy: bool,

    // Library filtering & view state
    query: String,
    search_input: Entity<TextInput>,
    palette_input: Entity<TextInput>,
    palette: Option<palette::Palette>,
    /// What had the keyboard before the palette opened.
    focus_next: Option<FocusHandle>,
    keyboard: reach::Keyboard,
    /// How much larger than usual everything is drawn.
    interface_scale: f32,
    was_in_front: bool,
    /// Size, contrast and motion have to be applied again.
    assists_due: bool,
    filters: LibraryFilters,
    preset: Preset,
    columns_menu_open: bool,
    card_density: CardDensity,
    filtered: Vec<usize>,
    search_keys: Vec<SearchKey>,
    card_meta: Vec<CardMeta>,
    summary: LibrarySummary,
    hidden_duplicate_ids: HashSet<String>,
    /// The library shows names that only resemble what was typed.
    close_matches: bool,
    candidate_games: HashSet<String>,
    known_tags: Vec<String>,
    gaps: bohca_core::extras::GapCounts,
    facts: bohca_core::facts::FactCounts,
    /// Series of which the library has several games.
    series: Vec<(String, usize)>,
    more_series_open: bool,
    waiting_start: Option<before_start::Waiting>,
    why_not: Option<why_not::WhyNot>,
    after_game: Option<after_game::AfterGame>,
    companion_editor: Option<companions::CompanionEditor>,
    fact_rows: facts::FactRows,
    /// The computer whose requests are shown in the settings.
    open_host: Option<String>,
    selected: Option<String>,
    settings_initialized: bool,

    // Collections, grid virtual scroll & tagging state
    library_grid_scroll: UniformListScrollHandle,
    library_list_scroll: UniformListScrollHandle,
    groups: groups::Groups,
    docked_games_scroll: UniformListScrollHandle,
    last_scroll_row: usize,
    scroll_direction_down: bool,
    last_grid_cols: usize,
    show_new_collection: bool,
    new_collection_input: Entity<TextInput>,
    smart_name_input: Entity<TextInput>,
    custom_field_input: Entity<TextInput>,
    smart_editor: Option<smart::SmartEditor>,
    suggestions: Option<suggest::Suggestions>,
    review: Option<review::ReviewDialog>,
    story: Option<year_story::YearStory>,
    cutting: Option<cutting::Cutting>,
    /// Games in each smart collection, in the order of the settings.
    smart_counts: Vec<usize>,
    more_collections_open: bool,
    saved_views_open: bool,
    collections_open: bool,
    sort_menu_open: bool,
    library_filter_open: bool,
    tags_accordion_open: bool,
    selection: edits::Selection,
    edits: edits::Edits,
    notes_editor: Option<edits::NotesEditor>,
    bulk_tag_input: Entity<TextInput>,
    tag_old: String,
    tag_new_input: Entity<TextInput>,
    tag_confirm: bool,
    context_menu: Option<(String, Point<Pixels>)>,

    // Details view local UI state
    details_scroll_handle: ScrollHandle,
    filmstrip_scroll_handle: ScrollHandle,
    tabs_scroll: ScrollHandle,
    /// The library tab last brought into view, and whether the panel was open.
    tab_in_view: std::cell::Cell<(usize, bool)>,
    details_desc_expanded: bool,
    detail_tab: details::DetailTab,
    /// Game shown in the library side panel.
    quick_view: Option<String>,
    /// Whether the current window has room for that panel; otherwise a click opens the page.
    quick_view_fits: bool,
    library_grid_cols: usize,
    library_row_height: f32,
    similar: similar::Found,
    custom_save_dir_editing: bool,
    custom_save_dir_input: Entity<TextInput>,
    save_name_input: Entity<TextInput>,
    /// The save backup that is being named.
    save_naming: Option<String>,
    game_media: HashMap<String, GameMediaBundle>,
    game_media_loading: HashSet<String>,
    detail_media_index: usize,
    detail_lightbox_index: Option<usize>,

    // Inline native trailer playback state (Media Foundation)
    wakeup: Arc<Notify>,
    inline_video: Option<bohca_platform_windows::InlineVideoPlayer>,
    inline_video_frame: Option<Arc<gpui::RenderImage>>,
    inline_video_frame_seq: u64,
    inline_video_url: Option<String>,
    inline_video_muted: bool,
    inline_video_hovered: bool,

    // Phase 4 secondary surface state (Sources, Health, Settings, Setup, Jobs)
    sources_conn_open: bool,
    sync_history_open: bool,
    source_import_open: bool,
    health_storage_open: bool,
    health_conn_open: bool,
    finding_categories_open: HashSet<String>,
    identity_open: bool,
    identity_rejected: bool,
    identity_selected: Option<(String, String)>,
    identity_confirm: bool,
    identity_keep_left: bool,
    removal_confirm: Option<Source>,
    restoring: restoring::Restoring,
    /// The first settings asked for a welcome, once the library is there too.
    welcome_due: bool,
    welcome: Option<welcome::Welcome>,
    welcome_scroll: ScrollHandle,
    secret_slot: String,
    secret_value_input: Entity<TextInput>,
    steam_id_input: Entity<TextInput>,
    retro_name_input: Entity<TextInput>,
    steam_roots_input: Entity<TextInput>,
    itch_client_id_input: Entity<TextInput>,
    store_market_input: Entity<TextInput>,
    filter_name_input: Entity<TextInput>,
    account_label_input: Entity<TextInput>,
    job_filter: String,
    job_query: String,
    job_query_input: Entity<TextInput>,

    // Connections, credentials, accounts
    connection_health: HashMap<String, ConnectionHealth>,
    credentials: HashMap<String, bool>,
    account_labels: HashMap<Source, String>,
    account_progress: HashMap<Source, AccountProgress>,
    account_busy: HashSet<Source>,
    cache_report: Option<CacheReport>,

    // Modals & secondary dialog states
    notifications_open: bool,
    bell: notices::Bell,
    notifications_conn_open: bool,
    details_edit_open: bool,
    edit_tab: usize,
    /// What the main screen can show and how it is, once the person asked for it.
    screen: Option<(
        Vec<bohca_core::game_screen::ScreenMode>,
        bohca_core::game_screen::GameScreen,
    )>,
    missing_packages: Option<Vec<crate::worker::packages::MissingPackage>>,
    checking_packages: bool,
    asset_kind: ArtworkKind,
    edit_merge_query: String,
    edit_merge_query_input: Entity<TextInput>,
    merge_target: String,
    merge_confirm: bool,
    edit_title_input: Entity<TextInput>,
    edit_tags_input: Entity<TextInput>,
    edit_finished_input: Entity<TextInput>,
    edit_description_input: Entity<TextInput>,
    copy_info: Option<String>,
    source_details: Option<Source>,
    job_details: Option<i64>,
    manual: Option<ManualForm>,
    manual_title_input: Entity<TextInput>,
    manual_path_input: Entity<TextInput>,
    manual_workdir_input: Entity<TextInput>,
    manual_args_input: Entity<TextInput>,
    manual_env_input: Entity<TextInput>,
    hltb_dialog: Option<HltbDialog>,
    install_dialog: Option<downloads::InstallDialog>,
    care: care::Care,
    emulators: emulators::Emulators,
    pc_sync: pc_sync::PcSync,
    mods: details::ModsPage,
    wishes: wishes::WishPage,
    friends: friends::FriendsShelf,
    news: news::News,
    care_dialog: Option<care::CareDialog>,
    downloads: downloads::Downloads,
    storage: storage::Storage,
    hltb_query_input: Entity<TextInput>,
    matches: Option<MatchesModalState>,
    artwork: Option<ArtworkModalState>,
    packages: Option<Vec<PackagedApp>>,
    package_query: String,
    package_query_input: Entity<TextInput>,
    playnite_preview: Option<PlaynitePreview>,
    playnite_open: bool,
    playnite_options: PlayniteImportOptions,
    metadata_editor: Option<MetadataEditorState>,
    metadata_field_inputs: Vec<(String, Entity<TextInput>)>,
    completion_edit: Option<CompletionEditState>,
    completion_hours_input: Entity<TextInput>,
    /// The saves of one game, by its id.
    saves: Option<(String, SavesView)>,
    achievements: achievements::AchievementState,
    achievement_accounts: Vec<crate::worker::achievements::Account>,
    steam_family: crate::worker::steam_family::Account,
    sources_scroll: ScrollHandle,
    calendar: calendar::CalendarState,
    gallery: gallery::GalleryState,
    /// The save backup whose deletion was asked for once; a second click deletes it.
    save_delete_armed: Option<String>,
    history_run: Option<i64>,
    history_after: i64,
    history_fields: Vec<(i64, SyncFieldChange)>,

    // Status & error
    status: String,
    error: Option<String>,

    // Platform & visual caches
    system_theme: SystemThemeInfo,
    images: ImageCache,
    backdrop: Option<backdrop::Backdrop>,
    /// Missing in test windows, or when Windows refused it.
    tray: Option<TrayIcon>,
    tray_rx: mpsc::Receiver<TrayEvent>,
    tray_explained: bool,
    /// Covers the start until the first frame is on screen.
    launch_screen: Option<LaunchScreen>,
    /// The window is hidden, so nothing is drawn and events must be handled elsewhere.
    in_tray: bool,
    rest: resting::Rest,
    /// Windows was asked to hide the window and has not done it yet.
    hiding: bool,
    native_window: isize,
    starts_with_windows: bool,
    update: UpdateState,
    /// Controllers are only read while BOHCA is in front, never while a game is.
    window_minimized: Arc<AtomicBool>,
    gamepad_rx: mpsc::Receiver<(GamepadAction, PadFamily)>,
    /// The controller that was used last.
    pad_family: PadFamily,
    couch: Option<couch::Couch>,
    /// Couch mode opens with the next frame.
    couch_due: bool,
    pad_news: mpsc::Receiver<running::PadNews>,
    pad_wants: Arc<running::PadWants>,
    /// Games that run now, by their ids.
    playing: Vec<String>,
    closing: HashMap<String, running::Closing>,
    /// Running games whose time is not counted for now.
    paused: Vec<String>,
    /// Those in the menus of the tray and the taskbar; nothing before the first time.
    recent_games: Option<Vec<(String, String)>>,
    play_due: Option<String>,
    played_outside: Option<Instant>,
    overlay_hotkey: bohca_platform_windows::overlay::OverlayHotKey,
    clip_hotkey: bohca_platform_windows::overlay::OverlayHotKey,
    /// Unknown until the graphics cards have answered.
    clips_possible: Option<bool>,
    /// Whether Windows lets frame rates be measured.
    frames_allowed: bool,
    /// How the last sessions of a game ran.
    frame_rates: Option<(String, Vec<bohca_core::frames::Measured>)>,
    overlay_trigger_rx: mpsc::Receiver<()>,
    clip_trigger_rx: mpsc::Receiver<()>,
    overlay_window: Option<gpui::WindowHandle<overlay::GameOverlay>>,
    overlay_game_id: Option<String>,
    overlay_preview: bool,
    gamepad_stop: Arc<AtomicBool>,
    gamepad_active: bool,
    gamepad_focus_index: Option<usize>,
    last_pointer_pos: Option<Point<Pixels>>,

    // Smoke & diagnostics
    smoke: SmokeOptions,
    started: Instant,
    fps_override: Option<FrameRate>,
    perf: PerfStats,
    last_appearance: WindowAppearance,

    _wakeup_task: Task<()>,
    _smoke_task: Option<Task<()>>,
}

impl Drop for BohcaApp {
    fn drop(&mut self) {
        self.gamepad_stop.store(true, Ordering::Relaxed);
        self.disarm_hotkeys();
        if let Some(player) = self.inline_video.take() {
            player.stop();
        }
    }
}

impl BohcaApp {
    pub fn new(config: AppLaunchConfig, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let AppLaunchConfig {
            worker,
            wakeup,
            paths,
            smoke,
            launch_started,
            fps_override,
            start_in_tray,
            start_in_couch,
            play,
            launch_screen,
        } = config;

        let initial_appearance = window.appearance();
        let system_theme = query_system_theme();
        let initial_theme = ThemeTokens::resolve_with_system(
            ThemeMode::default(),
            ThemePalette::default(),
            initial_appearance,
            &system_theme,
        );
        cx.set_global(initial_theme);
        init_fonts(cx);

        let weak_self = cx.entity().downgrade();
        let search_input = cx.new(move |cx| {
            let weak = weak_self.clone();
            TextInput::new(cx, "app.search_your_games")
                .borderless(true)
                .on_change(move |text, _, cx| {
                    let next = text.to_owned();
                    let _ = weak.update(cx, |app, cx| {
                        if app.query != next {
                            app.query = next;
                            app.refilter();
                            if !app.query.is_empty() && app.surface != Surface::Library {
                                app.go_to(Surface::Library, cx);
                            }
                            cx.notify();
                        }
                    });
                })
        });

        let weak_palette = cx.entity().downgrade();
        let palette_input = cx.new(move |cx| {
            let typing = weak_palette.clone();
            let running = weak_palette;
            TextInput::new(cx, "app.jump_to_a_game_page_or")
                .borderless(true)
                .on_change(move |text, _, cx| {
                    let _ = typing.update(cx, |app, cx| app.type_in_palette(text, cx));
                })
                .on_submit(move |_, _, cx| {
                    let _ = running.update(cx, |app, cx| app.run_palette(false, cx));
                })
        });

        let weak_coll = cx.entity().downgrade();
        let new_collection_input = cx.new(move |cx| {
            let weak = weak_coll.clone();
            TextInput::new(cx, "app.collection_name").on_submit(move |_, window, cx| {
                let _ = weak.update(cx, |app, cx| {
                    app.commit_new_collection(window, cx);
                });
            })
        });

        let weak_cf = cx.entity().downgrade();
        let custom_field_input = cx.new(move |cx| {
            let weak = weak_cf.clone();
            TextInput::new(cx, "custom_fields.placeholder").on_submit(move |_, _, cx| {
                let _ = weak.update(cx, |app, cx| {
                    let label = app.custom_field_input.read(cx).text().to_owned();
                    app.add_custom_field(&label, cx);
                });
            })
        });

        let weak_smart = cx.entity().downgrade();
        let smart_name_input = cx.new(move |cx| {
            let weak = weak_smart.clone();
            TextInput::new(cx, "app.collection_name").on_submit(move |_, _, cx| {
                let _ = weak.update(cx, |app, cx| app.save_smart(cx));
            })
        });

        let weak_tag = cx.entity().downgrade();
        let bulk_tag_input = cx.new(move |cx| {
            let weak = weak_tag.clone();
            TextInput::new(cx, "app.tag_name").on_submit(move |_, _, cx| {
                let _ = weak.update(cx, |app, cx| app.add_typed_tag(cx));
            })
        });
        let tag_new_input = cx.new(|cx| TextInput::new(cx, "app.new_tag_name"));
        let custom_save_dir_input =
            cx.new(|cx| TextInput::new(cx, "app.absolute_path_to_save_folder"));
        let weak_naming = cx.entity().downgrade();
        let save_name_input = cx.new(|cx| {
            TextInput::new(cx, "tabs.backup_name_hint").on_submit(move |_, _, cx| {
                let _ = weak_naming.update(cx, |app, cx| app.name_save_backup(cx));
            })
        });

        let secret_value_input =
            cx.new(|cx| TextInput::new(cx, "app.paste_api_key_or_token").masked(true));
        let steam_id_input = cx.new(|cx| TextInput::new(cx, "app.your_17_digit_steamid64"));
        let retro_name_input =
            cx.new(|cx| TextInput::new(cx, "app.your_name_at_retro_achievements"));
        let steam_roots_input = cx.new(|cx| {
            TextInput::new(cx, "app.additional_steam_library_folders_one").multiline(true, 3)
        });
        let itch_client_id_input =
            cx.new(|cx| TextInput::new(cx, "app.optional_itch_io_oauth_client_id"));
        let store_market_input = cx.new(|cx| TextInput::new(cx, "US"));
        let filter_name_input = cx.new(|cx| TextInput::new(cx, "app.name_this_view"));
        let account_label_input = cx.new(|cx| TextInput::new(cx, "app.account_label_1_64_chars"));
        let weak_job_q = cx.entity().downgrade();
        let job_query_input = cx.new(move |cx| {
            let weak = weak_job_q.clone();
            TextInput::new(cx, "app.search_game_provider_or_error").on_change(move |text, _, cx| {
                let next = text.to_owned();
                let _ = weak.update(cx, |app, cx| {
                    if app.job_query != next {
                        app.job_query = next;
                        cx.notify();
                    }
                });
            })
        });

        let weak_merge_q = cx.entity().downgrade();
        let edit_merge_query_input = cx.new(move |cx| {
            let weak = weak_merge_q.clone();
            TextInput::new(cx, "app.filter_games_to_merge").on_change(move |text, _, cx| {
                let next = text.to_owned();
                let _ = weak.update(cx, |app, cx| {
                    if app.edit_merge_query != next {
                        app.edit_merge_query = next;
                        cx.notify();
                    }
                });
            })
        });
        let edit_title_input = cx.new(|cx| TextInput::new(cx, "app.game_title"));
        let edit_tags_input = cx.new(|cx| TextInput::new(cx, "common.tags_comma_separated"));
        let edit_finished_input = cx.new(|cx| TextInput::new(cx, "goal.date_example"));
        let edit_description_input =
            cx.new(|cx| TextInput::new(cx, "app.game_description").multiline(true, 4));
        let manual_title_input = cx.new(|cx| TextInput::new(cx, "app.game_title"));
        let manual_path_input = cx.new(|cx| TextInput::new(cx, "app.executable_path"));
        let manual_workdir_input =
            cx.new(|cx| TextInput::new(cx, "app.working_directory_optional"));
        let manual_env_input =
            cx.new(|cx| TextInput::new(cx, "app.one_variable_per_line").multiline(true, 3));
        let manual_args_input =
            cx.new(|cx| TextInput::new(cx, "app.one_argument_per_line").multiline(true, 3));
        let hltb_query_input = cx.new(|cx| TextInput::new(cx, "app.search_howlongtobeat_title"));
        let completion_hours_input = cx.new(|cx| TextInput::new(cx, "app.for_example_12_5"));
        let weak_pkg_q = cx.entity().downgrade();
        let package_query_input = cx.new(move |cx| {
            let weak = weak_pkg_q.clone();
            TextInput::new(cx, "app.filter_windows_apps").on_change(move |text, _, cx| {
                let next = text.to_owned();
                let _ = weak.update(cx, |app, cx| {
                    if app.package_query != next {
                        app.package_query = next;
                        cx.notify();
                    }
                });
            })
        });

        let main_window = window.window_handle();
        let native_window = match raw_window_handle::HasWindowHandle::window_handle(window)
            .map(|handle| handle.as_raw())
        {
            Ok(raw_window_handle::RawWindowHandle::Win32(handle)) => handle.hwnd.get(),
            _ => 0,
        };
        let (tray_tx, tray_rx) = mpsc::channel();
        let (overlay_tx, overlay_trigger_rx) = mpsc::channel();
        let (clip_tx, clip_trigger_rx) = mpsc::channel();
        let hotkey = |pressed: mpsc::Sender<()>| {
            let wakeup = wakeup.clone();
            bohca_platform_windows::overlay::OverlayHotKey::new(Arc::new(move || {
                let _ = pressed.send(());
                wakeup.notify_one();
            }))
        };
        let (overlay_hotkey, clip_hotkey) = (hotkey(overlay_tx), hotkey(clip_tx));
        // Test windows stay out of the user's tray unless one is being tested.
        let tray = (!smoke.enabled || start_in_tray)
            .then(|| {
                let wakeup = wakeup.clone();
                TrayIcon::new(move |event| {
                    let _ = tray_tx.send(event);
                    wakeup.notify_one();
                })
            })
            .and_then(|icon| {
                icon.inspect_err(|error| tracing::warn!(error = %error, "No tray icon"))
                    .ok()
            });

        let wakeup_listener = wakeup.clone();
        let wakeup_task = cx.spawn(async move |this, cx| {
            loop {
                wakeup_listener.notified().await;
                let alive = main_window
                    .update(cx, |_, window, cx| {
                        this.update(cx, |app, cx| app.wake(window, cx)).is_ok()
                    })
                    .unwrap_or(false);
                if !alive {
                    break;
                }
            }
        });

        let window_minimized = Arc::new(AtomicBool::new(false));
        let gamepad_stop = Arc::new(AtomicBool::new(false));
        let (gamepad_tx, gamepad_rx) = mpsc::channel();
        let (pad_tx, pad_news) = mpsc::channel();
        let pad_wants = Arc::new(running::PadWants::default());
        {
            let wants = pad_wants.clone();
            let minimized_flag = window_minimized.clone();
            let stop_flag = gamepad_stop.clone();
            let wakeup_gp = wakeup.clone();
            let _ = std::thread::Builder::new()
                .name("bohca-gamepad".into())
                .spawn(move || {
                    let mut nav = GamepadNavigator::new();
                    let mut away = false;
                    let tell = |news| {
                        if pad_tx.send(news).is_ok() {
                            wakeup_gp.notify_one();
                        }
                    };
                    while !stop_flag.load(Ordering::Relaxed) {
                        let home = wants.home.load(Ordering::Relaxed);
                        let keys = wants.keys.load(Ordering::Relaxed);
                        if home && nav.home_pressed() {
                            tell(running::PadNews::Home);
                        }
                        if let Some(key) = keys.then(|| nav.pressed_with_view()).flatten() {
                            tell(running::PadNews::Key(key));
                        }
                        if nav.arrived() {
                            tell(running::PadNews::Arrived);
                        }
                        if minimized_flag.load(Ordering::Relaxed)
                            && !wants.panel.load(Ordering::Relaxed)
                        {
                            away = true;
                            // A short press must not fall between two looks.
                            let watched = (home || keys) && nav.is_connected();
                            let pause = if watched { 40 } else { 300 };
                            std::thread::sleep(Duration::from_millis(pause));
                            continue;
                        }
                        if std::mem::take(&mut away) {
                            // The button that ended a game must not start the next one.
                            nav.skip_held();
                        }
                        let done = nav.update();
                        if !done.is_empty() {
                            let family = nav.family();
                            if (done.into_iter()).any(|a| gamepad_tx.send((a, family)).is_err()) {
                                break;
                            }
                            wakeup_gp.notify_one();
                        }
                        let sleep_ms = if nav.is_connected() { 24 } else { 1000 };
                        std::thread::sleep(Duration::from_millis(sleep_ms));
                    }
                });
        }

        // Needed to say whether a game runs here; asked for while nobody waits.
        cx.background_executor()
            .spawn(async {
                bohca_platform_windows::pc::this_pc();
            })
            .detach();
        let smoke_task = if smoke.enabled || smoke.scroll || smoke.review {
            Some(cx.spawn(async move |this, cx| {
                if smoke.review {
                    for phase in 0u64..=8 {
                        let _ = this.update(cx, |app, cx| {
                            if app.loaded {
                                app.run_smoke_review_phase(phase, cx);
                            }
                        });
                        cx.background_executor().timer(Duration::from_secs(1)).await;
                    }
                } else if smoke.scroll {
                    // Artwork requests made while the window opens are not part of scrolling.
                    cx.background_executor()
                        .timer(Duration::from_millis(1500))
                        .await;
                    let _ = this.update(cx, |app, cx| app.begin_scroll_measurement(cx));
                    cx.background_executor()
                        .timer(Duration::from_millis(500))
                        .await;
                    let started = Instant::now();
                    let _ = this.update(cx, |app, _| app.perf.frames = Some(Vec::new()));
                    while started.elapsed() < SCROLL_MEASUREMENT {
                        let distance = started.elapsed().as_secs_f32() * SCROLL_SPEED;
                        if this
                            .update(cx, |app, cx| {
                                let list = app.library_grid_scroll.0.borrow().base_handle.clone();
                                let end: f32 = list.max_offset().y.into();
                                list.set_offset(gpui::point(
                                    px(0.0),
                                    px(-ping_pong(distance, end.abs())),
                                ));
                                cx.notify();
                            })
                            .is_err()
                        {
                            break;
                        }
                        cx.background_executor()
                            .timer(Duration::from_millis(4))
                            .await;
                    }
                    let _ = this.update(cx, |app, _| {
                        let frames = app.perf.frames.take().unwrap_or_default();
                        if let Some(cadence) = FrameCadence::measure(&frames) {
                            tracing::info!(
                                frames = cadence.frames,
                                mean_fps = cadence.mean_fps,
                                p95_frame_ms = cadence.p95_ms,
                                worst_frame_ms = cadence.worst_ms,
                                "GPUI scroll measurement"
                            );
                        }
                    });
                } else {
                    cx.background_executor()
                        .timer(Duration::from_secs(smoke.seconds))
                        .await;
                }
                let _ = this.update(cx, |app, cx| {
                    tracing::info!(
                        elapsed_ms = app.started.elapsed().as_millis() as u64,
                        games = app.data.games.len(),
                        fps_override = ?app.fps_override,
                        thumbnail_queue = ?app.worker.thumbnails.counts(),
                        visible_cards_max = app.perf.visible_cards_max,
                        decode_count = app.perf.decode_count,
                        decode_ms_max = app.perf.decode_ms_max,
                        cache_hits = app.images.hits,
                        cache_misses = app.images.misses,
                        cache_uploads = app.images.uploads,
                        cache_evictions = app.images.evictions,
                        "GPUI smoke run completed; exiting cleanly"
                    );
                    app.close_overlay(false, cx);
                    app.disarm_hotkeys();
                    app.tray = None;
                    cx.quit();
                });
            }))
        } else {
            None
        };

        let weak_close = cx.entity().downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            weak_close
                .update(cx, |app, cx| {
                    app.keep_notes(cx);
                    let hidden = app.settings.close_to_tray && app.hide_to_tray();
                    if !hidden {
                        app.close_overlay(false, cx);
                        app.disarm_hotkeys();
                        app.tray = None;
                    }
                    !hidden
                })
                .unwrap_or(true)
        });

        let mut app = Self {
            focus_handle: cx.focus_handle(),
            worker,
            paths,
            storage_context: None,
            data: LibraryData {
                metadata_missing: HashMap::new(),
                games: Vec::new(),
                launch_states: HashMap::new(),
                sources: Vec::new(),
                findings: Vec::new(),
                jobs: Vec::new(),
                history: Vec::new(),
                identity: CandidateReport::default(),
                accounts: Vec::new(),
                counts: HashMap::new(),
            },
            settings: Settings::default(),
            loaded: false,
            surface: Surface::Home,
            details_return: Surface::Home,
            settings_section: 0,
            settings_input: Self::settings_search(cx),
            settings_query: String::new(),
            settings_scroll: ScrollHandle::new(),
            settings_goal: None,
            home: HomeFeed::default(),
            home_list: ListState::new(0, ListAlignment::Top, px(600.0)),
            home_layout: HomeLayout::default(),
            spotlight: None,
            spotlight_prev: None,
            shelf_pages: HashMap::new(),
            metadata_busy: false,
            query: String::new(),
            search_input,
            palette_input,
            palette: None,
            focus_next: None,
            keyboard: reach::Keyboard::new(cx),
            interface_scale: 1.0,
            was_in_front: false,
            assists_due: true,
            filters: LibraryFilters::default(),
            preset: Preset::All,
            columns_menu_open: false,
            card_density: CardDensity::default(),
            filtered: Vec::new(),
            search_keys: Vec::new(),
            close_matches: false,
            card_meta: Vec::new(),
            summary: LibrarySummary::default(),
            hidden_duplicate_ids: HashSet::new(),
            candidate_games: HashSet::new(),
            known_tags: Vec::new(),
            gaps: Default::default(),
            facts: Default::default(),
            series: Vec::new(),
            more_series_open: false,
            waiting_start: None,
            why_not: None,
            after_game: None,
            companion_editor: None,
            fact_rows: Default::default(),
            open_host: None,
            selected: None,
            settings_initialized: false,
            library_grid_scroll: UniformListScrollHandle::new(),
            library_list_scroll: UniformListScrollHandle::new(),
            groups: groups::Groups::default(),
            docked_games_scroll: UniformListScrollHandle::new(),
            last_scroll_row: 0,
            scroll_direction_down: true,
            last_grid_cols: 4,
            show_new_collection: false,
            new_collection_input,
            smart_name_input,
            custom_field_input,
            smart_editor: None,
            suggestions: None,
            review: None,
            story: None,
            cutting: None,
            smart_counts: Vec::new(),
            more_collections_open: false,
            saved_views_open: false,
            collections_open: false,
            sort_menu_open: false,
            library_filter_open: false,
            tags_accordion_open: false,
            selection: edits::Selection::default(),
            edits: edits::Edits::default(),
            notes_editor: None,
            bulk_tag_input,
            tag_old: String::new(),
            tag_new_input,
            tag_confirm: false,
            context_menu: None,
            details_scroll_handle: ScrollHandle::new(),
            filmstrip_scroll_handle: ScrollHandle::new(),
            tabs_scroll: ScrollHandle::new(),
            tab_in_view: std::cell::Cell::default(),
            details_desc_expanded: false,
            detail_tab: details::DetailTab::default(),
            quick_view: None,
            quick_view_fits: false,
            library_grid_cols: 0,
            library_row_height: 0.0,
            similar: similar::Found::default(),
            custom_save_dir_editing: false,
            custom_save_dir_input,
            save_name_input,
            save_naming: None,
            game_media: HashMap::new(),
            game_media_loading: HashSet::new(),
            detail_media_index: 0,
            detail_lightbox_index: None,
            wakeup,
            inline_video: None,
            inline_video_frame: None,
            inline_video_frame_seq: 0,
            inline_video_url: None,
            inline_video_muted: true,
            inline_video_hovered: false,
            sources_conn_open: true,
            sync_history_open: false,
            source_import_open: false,
            health_storage_open: false,
            health_conn_open: true,
            finding_categories_open: HashSet::new(),
            identity_open: false,
            identity_rejected: false,
            identity_selected: None,
            identity_confirm: false,
            identity_keep_left: true,
            removal_confirm: None,
            restoring: restoring::Restoring::default(),
            welcome_due: false,
            welcome: None,
            welcome_scroll: ScrollHandle::new(),
            secret_slot: "steamgriddb".into(),
            secret_value_input,
            steam_id_input,
            retro_name_input,
            steam_roots_input,
            itch_client_id_input,
            store_market_input,
            filter_name_input,
            account_label_input,
            job_filter: "all".into(),
            job_query: String::new(),
            job_query_input,
            connection_health: HashMap::new(),
            credentials: HashMap::new(),
            account_labels: HashMap::new(),
            account_progress: HashMap::new(),
            account_busy: HashSet::new(),
            cache_report: None,
            notifications_open: false,
            bell: notices::Bell::default(),
            notifications_conn_open: true,
            details_edit_open: false,
            edit_tab: 0,
            screen: None,
            missing_packages: None,
            checking_packages: false,
            asset_kind: ArtworkKind::Grid,
            edit_merge_query: String::new(),
            edit_merge_query_input,
            merge_target: String::new(),
            merge_confirm: false,
            edit_title_input,
            edit_tags_input,
            edit_finished_input,
            edit_description_input,
            copy_info: None,
            source_details: None,
            job_details: None,
            manual: None,
            manual_title_input,
            manual_path_input,
            manual_workdir_input,
            manual_args_input,
            manual_env_input,
            hltb_dialog: None,
            install_dialog: None,
            care: care::Care::default(),
            emulators: emulators::Emulators::default(),
            pc_sync: pc_sync::PcSync::new(cx),
            mods: details::ModsPage::new(cx),
            wishes: wishes::WishPage::new(cx),
            friends: friends::FriendsShelf::default(),
            news: news::News::default(),
            care_dialog: None,
            downloads: downloads::Downloads::default(),
            storage: storage::Storage::default(),
            hltb_query_input,
            matches: None,
            artwork: None,
            packages: None,
            package_query: String::new(),
            package_query_input,
            playnite_preview: None,
            playnite_open: false,
            playnite_options: PlayniteImportOptions::default(),
            metadata_editor: None,
            metadata_field_inputs: Vec::new(),
            completion_edit: None,
            completion_hours_input,
            saves: None,
            achievements: achievements::AchievementState::default(),
            achievement_accounts: Vec::new(),
            steam_family: Default::default(),
            sources_scroll: ScrollHandle::new(),
            calendar: calendar::CalendarState::default(),
            gallery: gallery::GalleryState::default(),
            save_delete_armed: None,
            history_run: None,
            history_after: 0,
            history_fields: Vec::new(),
            status: t!("app.opening_local_library").into(),
            error: None,
            system_theme,
            images: ImageCache::default(),
            backdrop: None,
            tray,
            tray_rx,
            tray_explained: false,
            launch_screen,
            in_tray: start_in_tray,
            rest: resting::Rest::default(),
            hiding: false,
            native_window,
            starts_with_windows: false,
            update: UpdateState::default(),
            window_minimized,
            gamepad_rx,
            pad_family: PadFamily::default(),
            couch: None,
            couch_due: start_in_couch && !start_in_tray,
            pad_news,
            pad_wants,
            playing: Vec::new(),
            closing: HashMap::new(),
            paused: Vec::new(),
            recent_games: None,
            play_due: play,
            played_outside: None,
            overlay_hotkey,
            clip_hotkey,
            clips_possible: None,
            frames_allowed: false,
            frame_rates: None,
            clip_trigger_rx,
            overlay_trigger_rx,
            overlay_window: None,
            overlay_game_id: None,
            overlay_preview: false,
            gamepad_stop,
            gamepad_active: false,
            gamepad_focus_index: None,
            last_pointer_pos: None,
            smoke,
            started: launch_started,
            fps_override,
            perf: PerfStats::default(),
            last_appearance: initial_appearance,
            _wakeup_task: wakeup_task,
            _smoke_task: smoke_task,
        };
        app.drain_worker_events(Some(window), cx);
        // Without anything focused, no shortcut works: from the start, and after the field
        // that was being typed in goes away.
        window.focus(&app.focus_handle, cx);
        cx.on_focus_lost(window, |app, window, cx| {
            window.focus(&app.focus_handle, cx);
        })
        .detach();
        crate::startup_step(launch_started, "interface built");
        app
    }

    /// Something happened outside the window: worker events, a controller or the tray icon.
    fn wake(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        while let Ok(event) = self.tray_rx.try_recv() {
            match event {
                TrayEvent::Open => self.leave_tray(window, cx),
                TrayEvent::Play(game) => self.play_from_outside(game, window, cx),
                TrayEvent::Couch => {
                    self.leave_tray(window, cx);
                    self.couch_due = self.couch.is_none();
                }
                TrayEvent::Quit => {
                    self.keep_notes(cx);
                    self.close_overlay(false, cx);
                    self.disarm_hotkeys();
                    self.tray = None;
                    cx.quit();
                }
            }
        }
        while let Ok(news) = self.pad_news.try_recv() {
            self.on_pad_news(news, window, cx);
        }
        if self.overlay_window.is_some() && !window.is_window_active() {
            while let Ok((action, _)) = self.gamepad_rx.try_recv() {
                self.pad_to_panel(action, cx);
            }
        }
        while self.clip_trigger_rx.try_recv().is_ok() {
            self.send(Command::SaveClip);
        }
        while self.overlay_trigger_rx.try_recv().is_ok() {
            self.toggle_overlay_from_hotkey(cx);
        }
        if self.in_tray || self.rest.now || self.couch.is_some() || self.overlay_window.is_some() {
            // Nothing is drawn now, or a game covers it, and a full queue would stop the worker.
            self.drain_worker_events(Some(window), cx);
        }
        self.play_what_is_due(window, cx);
        cx.notify();
    }

    fn play_what_is_due(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.loaded
            && let Some(game) = self.play_due.take()
        {
            self.play_from_outside(game, window, cx);
        }
    }

    /// Returns false when there is no icon to come back with.
    fn hide_to_tray(&mut self) -> bool {
        let Some(tray) = self.tray.as_ref().filter(|tray| tray.is_shown()) else {
            return false;
        };
        if !self.tray_explained {
            self.tray_explained = true;
            tray.show_notification(
                t!("common.bohca_is_still_running"),
                t!("app.it_keeps_counting_playtime_click_the"),
            );
        }
        self.in_tray = true;
        self.window_minimized.store(true, Ordering::Relaxed);
        bohca_platform_windows::hide_window(self.native_window);
        self.hiding = true;
        true
    }

    fn leave_tray(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.in_tray = false;
        self.hiding = false;
        cx.notify();
        bohca_platform_windows::show_window(self.native_window);
        window.activate_window();
    }

    pub fn send(&mut self, command: Command) {
        // Test windows run on copies of real libraries; they must not start real games.
        if self.smoke.enabled
            && matches!(
                command,
                Command::Launch { .. }
                    | Command::CloseGame { .. }
                    | Command::Shortcut { .. }
                    | Command::ShowRecent(_)
                    | Command::InstallGame { .. }
                    | Command::UninstallGame { .. }
                    | Command::OpenStore(_)
                    | Command::OpenDesktopLibrary
                    | Command::StartWithWindows(_)
                    | Command::AllowFrames
                    | Command::InstallUpdate
                    | Command::Saves {
                        work: saves::Work::Restore(_),
                        ..
                    }
            )
            || self.smoke.enabled
                && crate::worker::pc_sync::test_folder().is_none()
                && matches!(
                    command,
                    Command::Saves {
                        work: saves::Work::Bring { .. },
                        ..
                    }
                )
            || self.smoke.enabled
                && !crate::worker::downloads::is_test()
                && matches!(
                    command,
                    Command::Offer { .. }
                        | Command::Download(_)
                        | Command::DownloadAct { .. }
                        | Command::Care { .. }
                        | Command::Fix(_)
                )
        {
            self.status = t!("app.test_window_nothing_was_started_or").into();
            return;
        }
        if self.worker.sender.try_send(command).is_err() {
            self.error = Some(t!("app.background_worker_queue_is_busy_try").into());
        }
    }

    pub(super) fn refresh_summary(&mut self) {
        self.summary = LibrarySummary::compute(&self.data, &self.candidate_games);
        self.refresh_smart();
    }

    fn refresh_theme(&mut self, appearance: WindowAppearance, cx: &mut Context<Self>) {
        self.system_theme = query_system_theme();
        let tokens = ThemeTokens::resolve_with_system(
            self.settings.theme_mode,
            self.settings.theme_palette,
            appearance,
            &self.system_theme,
        );
        let contrast = self
            .settings
            .high_contrast
            .resolve(self.system_theme.high_contrast);
        cx.set_global(if contrast {
            tokens.with_high_contrast()
        } else {
            tokens
        });
    }

    fn refilter(&mut self) {
        let (sort_by, sort_ascending) = self.order();
        let result = compute_filtered_indices(
            &self.data,
            &FilterCriteria {
                search_keys: &self.search_keys,
                candidate_games: &self.candidate_games,
                query: &self.query,
                preset: self.preset,
                filters: &self.filters,
                sort_by,
                sort_ascending,
                hide_lower_priority_duplicates: self.settings.hide_lower_priority_duplicates,
            },
        );
        self.filtered = result.indices;
        self.group_games();
        self.hidden_duplicate_ids = result.hidden_duplicate_ids;
        self.close_matches = result.close_only;
        let visible: HashSet<&str> = self
            .filtered
            .iter()
            .filter_map(|&i| self.data.games.get(i).map(|g| g.id.as_str()))
            .collect();
        self.selection
            .games
            .retain(|id| visible.contains(id.as_str()));
    }

    /// Shows everything in the chosen language, also the texts kept from earlier.
    pub(super) fn show_language(&mut self) {
        bohca_core::i18n::set_language(self.settings.language);
        self.status = bohca_core::i18n::retell(&self.status);
        self.error = self.error.as_deref().map(bohca_core::i18n::retell);
        self.refresh_palette();
        if self.loaded {
            self.refresh_home();
        }
    }

    pub(super) fn choose_language(&mut self, choice: LanguageChoice, cx: &mut Context<Self>) {
        self.settings.language = choice;
        self.show_language();
        // The worker keeps the choice and writes its own findings again.
        self.send(Command::Settings(Box::new(self.settings.clone())));
        cx.notify();
    }

    fn refresh_home(&mut self) {
        let all = compute_filtered_indices(
            &self.data,
            &FilterCriteria {
                search_keys: &self.search_keys,
                candidate_games: &self.candidate_games,
                query: "",
                preset: Preset::All,
                filters: &LibraryFilters::default(),
                sort_by: SortBy::Title,
                sort_ascending: true,
                hide_lower_priority_duplicates: self.settings.hide_lower_priority_duplicates,
            },
        )
        .indices;
        self.home = HomeFeed::compute(&self.data, all);
        self.refresh_couch();
        self.shelf_pages.clear();
        let exists = |id: &Option<String>| {
            id.as_ref()
                .is_some_and(|id| self.data.games.iter().any(|g| &g.id == id))
        };
        if !exists(&self.spotlight_prev) {
            self.spotlight_prev = None;
        }
        if !exists(&self.spotlight) {
            self.spotlight = self.home.spotlight.clone();
        }
    }

    /// Games in the order the visible grid shows them.
    fn grid_games(&self) -> &[usize] {
        if self.surface == Surface::Home {
            &self.home.all
        } else {
            &self.filtered
        }
    }

    pub(super) fn select_game(&mut self, id: String) {
        if self.data.games.iter().any(|g| g.id == id) {
            self.selected = Some(id.clone());
            self.images.drop_originals_except(Some(&id), None);
            self.save_delete_armed = None;
            self.save_naming = None;
            self.look_for_saves();
            self.look_for_mods();
            self.send(Command::FrameRates(id));
        }
    }

    pub(super) fn look_for_saves(&mut self) {
        let selected = self.selected.as_deref();
        if let Some(game) = self
            .data
            .games
            .iter()
            .find(|g| Some(g.id.as_str()) == selected)
        {
            let game = Box::new(game.clone());
            self.send(Command::Saves {
                game,
                work: saves::Work::Look,
            });
        }
    }

    pub(super) fn fill_edit_dialog(&mut self, cx: &mut Context<Self>) {
        let selected = self.selected.as_deref();
        let Some(game) = (self.data.games.iter()).find(|g| Some(g.id.as_str()) == selected) else {
            return;
        };
        let texts = [
            (&self.edit_title_input, game.title.clone()),
            (&self.edit_description_input, game.description.clone()),
            (&self.edit_tags_input, game.tags.join(", ")),
            (
                &self.edit_finished_input,
                game.finished_on.map(write_day).unwrap_or_default(),
            ),
        ];
        for (input, text) in texts {
            input.update(cx, |i, cx| i.set_text(text, cx));
        }
    }

    pub(super) fn open_edit_game(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.selected.as_deref()
            && self.data.games.iter().any(|g| g.id == id)
        {
            self.fill_edit_dialog(cx);
            self.edit_merge_query.clear();
            self.edit_merge_query_input
                .update(cx, |i, cx| i.set_text(String::new(), cx));
            self.edit_tab = 0;
            self.merge_target.clear();
            self.merge_confirm = false;
            self.details_edit_open = true;
            self.look_at_the_screen(cx);
            cx.notify();
        }
    }

    pub(super) fn open_hltb_dialog(
        &mut self,
        game_id: String,
        title: String,
        cx: &mut Context<Self>,
    ) {
        let q = title.clone();
        self.hltb_query_input.update(cx, |i, cx| i.set_text(q, cx));
        self.hltb_dialog = Some(HltbDialog {
            game: game_id.clone(),
            query: title.clone(),
            matches: Vec::new(),
            error: None,
            loading: true,
        });
        self.send(Command::SearchHltb {
            game: game_id,
            title,
        });
        cx.notify();
    }

    pub(super) fn open_metadata_editor(&mut self, game: &bohca_core::Game, cx: &mut Context<Self>) {
        let mut inputs = Vec::new();
        for key in bohca_core::METADATA_FIELDS {
            if key == "user_rating" {
                continue;
            }
            let val = game.metadata.get(key).cloned().unwrap_or_default();
            let input = cx.new(|cx| TextInput::new(cx, "").with_text(val));
            inputs.push((key.to_owned(), input));
        }
        for def in &self.settings.custom_fields {
            let storage_key = bohca_core::custom_field_storage_key(&def.key);
            let val = game.metadata.get(&storage_key).cloned().unwrap_or_default();
            let input = cx.new(|cx| TextInput::new(cx, "").with_text(val));
            inputs.push((storage_key, input));
        }
        self.metadata_field_inputs = inputs;
        self.metadata_editor = Some(MetadataEditorState {
            game_id: game.id.clone(),
        });
        cx.notify();
    }

    pub(super) fn open_completion_edit(
        &mut self,
        game_id: String,
        style: bohca_core::CompletionStyle,
        cx: &mut Context<Self>,
    ) {
        self.completion_hours_input
            .update(cx, |i, cx| i.set_text(String::new(), cx));
        self.completion_edit = Some(CompletionEditState { game_id, style });
        cx.notify();
    }

    pub(super) fn request_game_media(&mut self, game: &bohca_core::Game) {
        if self.settings.offline
            || self.game_media.contains_key(&game.id)
            || self.game_media_loading.contains(&game.id)
        {
            return;
        }
        let steam_app_id = state::steam_app(game).map(|id| id.to_string());
        let trailer_url = game.metadata.get("trailer_url").cloned();
        // The shop only has the game of this name for the computer.
        let title = match game.only_console() {
            Some(_) if trailer_url.is_none() => return,
            Some(_) => String::new(),
            None => game.title.clone(),
        };
        self.game_media_loading.insert(game.id.clone());
        self.send(Command::LoadGameMedia {
            game: game.id.clone(),
            steam_app_id,
            title,
            trailer_url,
        });
    }

    pub(super) fn start_inline_video(&mut self, url: &str, muted: bool) {
        if self.settings.offline {
            return;
        }
        if self.inline_video_url.as_deref() == Some(url)
            && let Some(player) = self.inline_video.as_ref()
            && player.snapshot().state != bohca_platform_windows::InlineVideoState::Error
        {
            player.set_muted(muted);
            self.inline_video_muted = muted;
            player.play();
            return;
        }
        self.stop_inline_video(None);
        let notify = self.wakeup.clone();
        let wakeup_fn: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            notify.notify_one();
        });
        // A stream has to be put together first. The player does that on its own thread.
        let prepare = bohca_metadata::trailer::is_stream(url).then(|| {
            let (url, folder) = (url.to_owned(), self.paths.root.join("trailers"));
            Box::new(
                move |leave: &AtomicBool, ready: &dyn Fn(bohca_platform_windows::VideoFiles)| {
                    bohca_metadata::trailer::fetch(&url, &folder, leave, &|files| {
                        ready(bohca_platform_windows::VideoFiles {
                            picture: files.picture,
                            sound: files.sound,
                            whole: files.whole,
                            seconds: files.seconds,
                        });
                    })
                },
            ) as bohca_platform_windows::PrepareVideo
        });
        let player = bohca_platform_windows::InlineVideoPlayer::start(
            url.to_owned(),
            prepare,
            muted,
            wakeup_fn,
        );
        match player {
            Ok(player) => {
                self.inline_video_url = Some(url.to_owned());
                self.inline_video_muted = muted;
                self.inline_video_frame_seq = 0;
                self.inline_video = Some(player);
            }
            Err(err) => {
                self.error = Some(t!(
                    "app.inline_trailer_playback_unavailable",
                    err = format_args!("{:#}", err)
                ));
            }
        }
    }

    pub(super) fn poll_inline_video(&mut self, window: Option<&mut Window>) {
        let Some(frame) = self.inline_video.as_ref().and_then(|p| p.take_frame()) else {
            return;
        };
        if frame.seq == self.inline_video_frame_seq {
            return;
        }
        if let Some(buffer) = image::RgbaImage::from_raw(frame.width, frame.height, frame.bgra) {
            let next_img = Arc::new(gpui::RenderImage::new(smallvec::SmallVec::from_buf([
                image::Frame::new(buffer),
            ])));
            if let Some(prev) = self.inline_video_frame.replace(next_img)
                && let Some(win) = window
            {
                let _ = win.drop_image(prev);
            }
            self.inline_video_frame_seq = frame.seq;
        }
    }

    pub(super) fn stop_inline_video(&mut self, window: Option<&mut Window>) {
        if let Some(player) = self.inline_video.take() {
            player.stop();
        }
        self.inline_video_url = None;
        self.inline_video_frame_seq = 0;
        if let Some(prev) = self.inline_video_frame.take()
            && let Some(win) = window
        {
            let _ = win.drop_image(prev);
        }
    }

    pub(super) fn open_game_details(&mut self, id: String, cx: &mut Context<Self>) {
        self.keep_notes(cx);
        self.selection = edits::Selection::default();
        self.stop_inline_video(None);
        self.select_game(id);
        if self.selected.is_some() {
            self.detail_tab = details::DetailTab::default();
            self.news.close();
            // A folder typed for one game must never be backed up as another game's saves.
            self.custom_save_dir_editing = false;
            self.custom_save_dir_input
                .update(cx, |input, cx| input.set_text("", cx));
            self.detail_media_index = 0;
            self.detail_lightbox_index = None;
            self.details_desc_expanded = false;
            self.details_scroll_handle
                .set_offset(gpui::point(px(0.0), px(0.0)));
            self.filmstrip_scroll_handle
                .set_offset(gpui::point(px(0.0), px(0.0)));
            self.images.drop_prefix("detail-media-", None);
            if let Some(selected_id) = &self.selected
                && let Some(game) = self
                    .data
                    .games
                    .iter()
                    .find(|g| &g.id == selected_id)
                    .cloned()
            {
                self.request_game_media(&game);
            }
            if self.surface != Surface::GameDetails {
                self.details_return = match self.surface {
                    from @ (Surface::Home
                    | Surface::Achievements
                    | Surface::Gallery
                    | Surface::Downloads
                    | Surface::Storage
                    | Surface::Wishes) => from,
                    _ => Surface::Library,
                };
            }
            self.surface = Surface::GameDetails;
            cx.notify();
        }
    }

    pub(super) fn close_game_details(&mut self, cx: &mut Context<Self>) {
        self.keep_notes(cx);
        self.stop_inline_video(None);
        self.detail_lightbox_index = None;
        self.details_desc_expanded = false;
        self.images.drop_prefix("detail-media-", None);
        self.images.drop_originals_except(None, None);
        self.surface = self.details_return;
        cx.notify();
    }

    pub(super) fn launch_game(&mut self, game_id: &str) {
        let Some(game) = self.data.games.iter().find(|g| g.id == game_id) else {
            return;
        };
        if let Some(profile) = self.preferred_profile(game)
            && self.can_launch(game, profile)
        {
            let profile_id = profile.id.clone();
            self.send(Command::Launch {
                game: game_id.to_string(),
                profile: profile_id,
                anyway: false,
            });
        }
    }

    pub(super) fn fill_missing(&mut self, games: Vec<String>, hltb: bool) {
        if games.is_empty() || self.settings.offline {
            return;
        }
        self.send(Command::QueueMissing {
            games,
            kinds: ArtworkKind::ALL.to_vec(),
            information: true,
            hltb,
        });
    }

    /// Looks for what the whole library still lacks, and only for that.
    pub(super) fn fill_library(&mut self) {
        let games = self
            .data
            .games
            .iter()
            .filter(|game| game.gaps().any())
            .map(|game| game.id.clone())
            .collect();
        self.fill_missing(games, true);
    }

    pub(super) fn select_sync(&mut self, run: i64) {
        self.history_run = Some(run);
        self.history_after = 0;
        self.history_fields.clear();
        self.send(Command::SyncFields { run, after: 0 });
    }

    fn has_open_modal(&self) -> bool {
        self.palette.is_some()
            || self.welcome.is_some()
            || self.context_menu.is_some()
            || self.detail_lightbox_index.is_some()
            || self.copy_info.is_some()
            || self.hltb_dialog.is_some()
            || self.install_dialog.is_some()
            || self.care_dialog.is_some()
            || self.waiting_start.is_some()
            || self.why_not.is_some()
            || self.restoring.seen.is_some()
            || self.restoring.report.is_some()
            || self.companion_editor.is_some()
            || self.notifications_open
            || self.details_edit_open
            || self.metadata_editor.is_some()
            || self.completion_edit.is_some()
            || self.smart_editor.is_some()
            || self.suggestions.is_some()
            || self.review.is_some()
            || self.has_open_capture()
            || self.manual.is_some()
            || self.matches.is_some()
            || self.artwork.is_some()
            || self.packages.is_some()
            || self.playnite_open
            || self.source_details.is_some()
            || self.job_details.is_some()
    }

    fn drain_worker_events(&mut self, mut window: Option<&mut Window>, cx: &mut Context<Self>) {
        let mut uploaded = 0usize;
        while uploaded < MAX_UPLOADS_PER_FRAME {
            let Ok(thumb) = self.worker.thumbnail_events.try_recv() else {
                break;
            };
            self.worker.thumbnails.finish(&thumb.path);
            self.perf.decode_count += 1;
            self.perf.decode_ms_total += thumb.decode_ms;
            if thumb.decode_ms > self.perf.decode_ms_max {
                self.perf.decode_ms_max = thumb.decode_ms;
            }
            self.perf.wait_ms_total += thumb.wait_ms;
            if thumb.wait_ms > self.perf.wait_ms_max {
                self.perf.wait_ms_max = thumb.wait_ms;
            }
            match thumb.result {
                Ok(decoded) => {
                    self.images
                        .insert_decoded(thumb.path, decoded, window.as_deref_mut());
                    uploaded += 1;
                }
                Err(_) => self.images.mark_failed(thumb.path),
            }
        }
        if uploaded >= MAX_UPLOADS_PER_FRAME
            && let Some(win) = window.as_deref()
        {
            // Not `request_animation_frame`: that one panics outside of drawing, and `wake`
            // comes here from outside.
            let me = cx.entity_id();
            win.on_next_frame(move |_, cx| cx.notify(me));
        }
        self.images.evict_if_needed(window.as_deref_mut());

        for _ in 0..64 {
            let Ok(event) = self.worker.events.try_recv() else {
                break;
            };
            match event {
                Event::ConnectionHealth(health) => {
                    self.note_connection(&health);
                    self.connection_health.insert(health.id.clone(), health);
                }
                Event::Hltb {
                    game,
                    matches,
                    error,
                } => {
                    if let Some(dialog) = self.hltb_dialog.as_mut().filter(|d| d.game == game) {
                        dialog.matches = matches;
                        dialog.error = error;
                        dialog.loading = false;
                    }
                }
                Event::Offer { source_id, result } => self.on_offer(&source_id, result),
                Event::Downloads(list) => self.downloads.list = list,
                Event::DownloadRules(rules) => {
                    self.on_queue_rules(rules, window.as_deref_mut(), cx);
                }
                Event::DownloadProgress(progress) => self.downloads.progress = progress,
                Event::Placed(games) => self.care.placed = games,
                Event::Emulators(found) => {
                    self.emulators.found = Some(found);
                    self.look_for_firmware(cx);
                }
                Event::OwnEmulators(state) => self.emulators.own = state,
                Event::Mods(state) => self.told_mods(*state, cx),
                Event::Wishes(state) => self.wishes.told(*state),
                Event::Friends(state) => self.friends.told(state),
                Event::WhyNot {
                    game,
                    profile,
                    reasons,
                } => self.on_why_not(game, profile, reasons, cx),
                Event::BeforeStart {
                    game,
                    profile,
                    concerns,
                } => self.before_start(game, profile, concerns, cx),
                Event::GamesOfFriend { friend, games } => {
                    self.on_games_of_friend(&friend, games, cx)
                }
                Event::ModShelf(shelf, list) => self.told_all_mods(shelf, list, cx),
                Event::PcSync(state) => {
                    let wrote = state.others != self.pc_sync.state.others;
                    self.pc_sync.told(state);
                    // They may have newer saves of the game that is open.
                    if wrote {
                        self.look_for_saves();
                    }
                }
                Event::Care(work, line) => (self.care.work, self.care.line) = (work, line),
                Event::MoveFolder(folder) => self.on_move_folder(folder, cx),
                Event::Storage(storage) => self.storage_context = Some(storage),
                Event::OverlayPrepared(prepared) => self.open_overlay_window(prepared, cx),
                Event::OverlayBlocked { preview, reason } => {
                    tracing::info!(preview, reason = %reason, "In-game panel blocked");
                    if preview {
                        self.show_toast(reason, None, cx);
                    }
                }
                Event::ClipsPossible(possible) => self.clips_possible = Some(possible),
                Event::FramesAllowed(allowed) => self.frames_allowed = allowed,
                Event::FrameRates { game, rates } => {
                    if self.selected.as_ref() == Some(&game) {
                        self.frame_rates = Some((game, rates));
                    }
                }
                Event::ClipSaved => self.gallery.outdated = true,
                Event::OverlayScreenshot(result) => self.on_overlay_screenshot(result, cx),
                Event::GameMusic { game, path } => {
                    self.settings.game_music.insert(game, path);
                    self.send(Command::Settings(Box::new(self.settings.clone())));
                }
                Event::Playing(games) => self.on_playing(games, cx),
                Event::Paused(games) => self.on_paused(games, cx),
                Event::GameGone(game) => self.on_game_gone(&game),
                Event::GameOver(over) => self.on_game_over(over, cx),
                Event::CompanionPicked { game, path } => self.on_companion_picked(game, path, cx),
                Event::GameClose { game, closed } => self.on_game_close(game, closed, cx),
                Event::StartsWithWindows(enabled) => self.starts_with_windows = enabled,
                Event::Update(state) => self.update = state,
                Event::MetadataActivity(busy) => self.metadata_busy = busy,
                Event::AccountProgress(progress) => {
                    self.status = progress.message.clone();
                    self.account_progress.insert(progress.source, progress);
                }
                Event::AccountActivity { source, busy } => {
                    if busy {
                        self.account_busy.insert(source);
                    } else {
                        self.account_busy.remove(&source);
                    }
                }
                Event::SyncFields { run, after, fields } => {
                    if self.history_run == Some(run) && self.history_after == after {
                        self.history_fields = fields;
                    }
                }
                Event::Library(data) => {
                    self.candidate_games = data
                        .identity
                        .candidates
                        .iter()
                        .filter(|c| c.decision.as_deref() != Some("rejected"))
                        .flat_map(|c| [c.left.game_id.clone(), c.right.game_id.clone()])
                        .collect();
                    for account in &data.accounts {
                        self.account_labels
                            .entry(account.source)
                            .or_insert_with(|| account.label.clone());
                    }
                    self.known_tags = data
                        .games
                        .iter()
                        .flat_map(|g| g.tags.iter().cloned())
                        .collect();
                    self.known_tags.sort();
                    self.known_tags.dedup();
                    self.wishes.library_changed(&data.games);
                    self.friends.library_changed(&data.games);
                    self.search_keys = data
                        .games
                        .iter()
                        .map(bohca_core::Game::search_key)
                        .collect();
                    self.card_meta = build_card_meta(&data);
                    self.gaps = bohca_core::extras::GapCounts::of(&data.games);
                    self.facts = bohca_core::facts::FactCounts::of(&data.games);
                    self.series = series::count(&data.games);
                    self.images.clear_failed();
                    self.data = data;
                    self.calendar.asked = false;
                    self.ask_for_activity();
                    self.gallery.outdated = true;
                    self.refill_edit_dialog(cx);
                    if self
                        .selected
                        .as_ref()
                        .is_some_and(|id| !self.data.games.iter().any(|g| &g.id == id))
                    {
                        self.selected = None;
                        if self.surface == Surface::GameDetails {
                            self.surface = self.details_return;
                        }
                    }
                    let initial = !self.loaded;
                    if !self.loaded {
                        crate::startup_step(self.started, "library received");
                    }
                    self.loaded = true;
                    self.refresh_summary();
                    self.refilter();
                    self.refresh_home();
                    self.refresh_palette();
                    self.show_recent_games();
                    if self.surface == Surface::Storage {
                        self.look_at_storage(false, cx);
                    }
                    if initial {
                        tracing::info!(
                            games = self.data.games.len(),
                            hidden_duplicate_entries = self.hidden_duplicate_ids.len(),
                            "GPUI library presentation loaded"
                        );
                    }
                    // The language may have changed since the window opened.
                    let status = bohca_core::i18n::retell(&self.status);
                    if status == t!("app.opening_local_library") {
                        self.status = t!("app.library_ready_offline_first").into();
                    }
                }
                Event::Edited { step, made, back } => self.on_edited(step, &made, back, cx),
                Event::NotEdited { step, changes } => self.on_not_edited(step, changes),
                Event::LibraryReplaced => self.forget_edits(),
                Event::Settings(settings) => {
                    (self.pad_wants.home).store(settings.couch_button, Ordering::Relaxed);
                    let steam_roots = settings
                        .steam_roots
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect::<Vec<_>>()
                        .join("\n");
                    let moved = settings.games_folder != self.settings.games_folder;
                    let steam_id = settings.steam_id.clone();
                    let itch_id = settings.itch_client_id.clone();
                    let market = settings.store_market.clone();
                    self.steam_id_input
                        .update(cx, |i, cx| i.set_text(steam_id, cx));
                    let retro_name = settings.retro_name.clone();
                    self.retro_name_input
                        .update(cx, |i, cx| i.set_text(retro_name, cx));
                    self.steam_roots_input
                        .update(cx, |i, cx| i.set_text(steam_roots, cx));
                    self.itch_client_id_input
                        .update(cx, |i, cx| i.set_text(itch_id, cx));
                    let country = settings.price_country.clone();
                    (self.wishes.country).update(cx, |i, cx| i.set_text(country, cx));
                    self.store_market_input
                        .update(cx, |i, cx| i.set_text(market, cx));
                    if !self.settings_initialized {
                        self.settings_initialized = true;
                        self.welcome_due = !settings.setup_complete;
                        self.couch_due |= settings.couch_at_start && !self.in_tray;
                    }
                    let duplicates_changed = self.settings.hide_lower_priority_duplicates
                        != settings.hide_lower_priority_duplicates;
                    let language_changed = self.settings.language != settings.language;
                    let order = self.order();
                    self.settings = settings;
                    let sort_changed = self.order() != order;
                    self.sync_overlay_hotkey();
                    if moved {
                        self.look_for_free_space(cx);
                    }
                    self.assists_due = true;
                    self.refresh_smart();
                    self.refresh_palette();
                    if language_changed {
                        self.show_language();
                    }
                    if sort_changed && self.loaded {
                        self.refilter();
                    }
                    if duplicates_changed && self.loaded {
                        self.refresh_home();
                    }
                    self.refresh_theme(self.last_appearance, cx);
                }
                Event::Credentials(values) => self.credentials = values.into_iter().collect(),
                Event::Cache(report) => self.cache_report = Some(report),
                Event::Error(error) => {
                    tracing::warn!(message = %error, "operation failed");
                    self.keep_notice(bohca_core::notices::NewNotice::problem(error.clone()));
                    self.tell_outside(&error);
                    self.error = Some(error);
                }
                Event::Notice(message) => self.status = message,
                Event::Happened(notice) => {
                    self.status.clone_from(&notice.text);
                    self.tell_of(&notice, cx);
                    self.keep_notice(notice);
                }
                Event::Notices(list) => self.bell.list = list,
                Event::LookedInto(seen) => self.restoring.seen = Some(*seen),
                Event::MissingPackages(all) => {
                    self.checking_packages = false;
                    self.missing_packages = Some(all);
                }
                Event::Report(text) => self.show_report(&text),
                Event::Told(message) => {
                    self.status.clone_from(&message);
                    self.show_toast(message, None, cx);
                }
                Event::Executable { editing, path } => {
                    let title = path
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let working_dir = path
                        .parent()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default();
                    let path_str = path.display().to_string();
                    self.manual_title_input
                        .update(cx, |i, cx| i.set_text(title, cx));
                    self.manual_path_input
                        .update(cx, |i, cx| i.set_text(path_str, cx));
                    self.manual_workdir_input
                        .update(cx, |i, cx| i.set_text(working_dir, cx));
                    self.manual_args_input
                        .update(cx, |i, cx| i.set_text(String::new(), cx));
                    self.manual_env_input
                        .update(cx, |i, cx| i.set_text(String::new(), cx));
                    self.manual = Some(ManualForm {
                        editing,
                        replaces: None,
                    });
                }
                Event::Matches {
                    game,
                    provider,
                    kind,
                    matches,
                } => {
                    self.matches = Some(MatchesModalState {
                        game_id: game,
                        provider,
                        kind,
                        matches,
                    });
                }
                Event::Artwork {
                    game,
                    kind,
                    choices,
                } => {
                    self.artwork = Some(ArtworkModalState {
                        game_id: game,
                        kind,
                        choices,
                    });
                }
                Event::Packages(apps) => {
                    self.package_query.clear();
                    self.package_query_input
                        .update(cx, |i, cx| i.set_text(String::new(), cx));
                    self.packages = Some(apps);
                }
                Event::PlaynitePreview(preview) => {
                    self.playnite_preview = Some(preview);
                    self.playnite_open = true;
                }
                Event::Saves { game, view } => {
                    // Looking takes a moment; the user may have moved on to another game.
                    if self.selected.as_ref() == Some(&game) {
                        self.saves = Some((game, view));
                    }
                }
                Event::SaveLocationsUpdated => self.look_for_saves(),
                Event::Achievements { game, sets } => {
                    self.sum_up_achievements(&game, &sets);
                    self.on_achievements(game, sets);
                }
                Event::AchievementOverview(overview) => {
                    self.achievements.overview = Some(overview);
                }
                Event::SteamFamily(account) => self.steam_family = account,
                Event::AchievementAccounts(accounts) => self.achievement_accounts = accounts,
                Event::Captures(found) => self.on_captures(found),
                Event::Review(picture) => self.on_review(picture),
                Event::Activity(activity) => self.calendar.activity = Some(activity),
                Event::AchievementsChanged => {
                    self.on_achievements_changed();
                    self.ask_what_was_unlocked();
                }
                Event::Thumbnail { path, result } => {
                    self.images.pending.remove(&path);
                    match result {
                        Ok(decoded) => {
                            self.images
                                .insert_decoded(path, decoded, window.as_deref_mut());
                        }
                        Err(_) => self.images.mark_failed(path),
                    }
                }
                Event::News {
                    app,
                    stories,
                    looking,
                    trouble,
                } => {
                    let page = news::Page {
                        stories,
                        looking,
                        trouble,
                    };
                    self.news.arrived(app, page);
                }
                Event::GameMedia { game, media } => {
                    self.game_media_loading.remove(&game);
                    if let Ok(bundle) = media {
                        self.game_media.insert(game, bundle);
                    }
                }
            }
        }
    }

    fn on_focus_search(&mut self, _: &FocusSearch, window: &mut Window, cx: &mut Context<Self>) {
        let handle = self.search_input.focus_handle(cx);
        window.focus(&handle, cx);
    }

    fn previous_media(&mut self, cx: &mut Context<Self>) {
        if self.story.is_some() {
            return self.turn_story(false, cx);
        }
        if self.has_open_capture() {
            self.step_capture(false, cx);
            return;
        }
        if self.surface != Surface::GameDetails {
            return;
        }
        if let Some(idx) = self.detail_lightbox_index {
            if idx > 0 {
                self.detail_lightbox_index = Some(idx - 1);
                cx.notify();
            }
        } else if !self.has_open_modal() && self.detail_media_index > 0 {
            self.stop_inline_video(None);
            self.detail_media_index -= 1;
            cx.notify();
        }
    }

    fn next_media(&mut self, cx: &mut Context<Self>) {
        if self.story.is_some() {
            return self.turn_story(true, cx);
        }
        if self.has_open_capture() {
            self.step_capture(true, cx);
            return;
        }
        if self.surface != Surface::GameDetails {
            return;
        }
        let Some(game_id) = self.selected.as_ref() else {
            return;
        };
        let Some(media) = self.game_media.get(game_id) else {
            return;
        };
        if let Some(idx) = self.detail_lightbox_index {
            if idx + 1 < media.screenshots.len() {
                self.detail_lightbox_index = Some(idx + 1);
                cx.notify();
            }
        } else if !self.has_open_modal() {
            let total = media.trailers.len() + media.screenshots.len();
            if self.detail_media_index + 1 < total {
                self.stop_inline_video(None);
                self.detail_media_index += 1;
                cx.notify();
            }
        }
    }

    fn toggle_media_play(&mut self, cx: &mut Context<Self>) {
        if self.surface == Surface::GameDetails
            && !self.has_open_modal()
            && let Some(player) = self.inline_video.as_ref()
        {
            player.toggle_pause();
            cx.notify();
        }
    }

    fn on_dismiss_overlay(
        &mut self,
        _: &DismissOverlay,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.keep_pc_on(cx) {
            return;
        }
        if self.palette.is_some() {
            self.palette = None;
            cx.notify();
        } else if self.context_menu.is_some() {
            self.context_menu = None;
            cx.notify();
        } else if self.sort_menu_open || self.columns_menu_open {
            self.sort_menu_open = false;
            self.columns_menu_open = false;
            cx.notify();
        } else if self.detail_lightbox_index.is_some() {
            self.detail_lightbox_index = None;
            cx.notify();
        } else if self.job_details.is_some() {
            self.job_details = None;
            cx.notify();
        } else if self.suggestions.is_some() {
            self.close_suggestions(cx);
        } else if self.story.is_some() {
            self.close_year_story(cx);
        } else if self.cutting.is_some() {
            self.close_cutting(cx);
        } else if self.has_open_capture() {
            self.close_capture(cx);
        } else if self.review.is_some() {
            self.close_review(cx);
        } else if self.smart_editor.is_some() {
            self.close_smart(cx);
        } else if self.completion_edit.is_some() {
            self.completion_edit = None;
            cx.notify();
        } else if self.metadata_editor.is_some() {
            self.metadata_editor = None;
            cx.notify();
        } else if self.restoring.seen.is_some() || self.restoring.report.is_some() {
            self.close_restoring(cx);
        } else if self.why_not.is_some() {
            self.why_not = None;
        } else if self.companion_editor.is_some() {
            self.companion_editor = None;
            cx.notify();
        } else if self.waiting_start.is_some() {
            self.waiting_start = None;
            cx.notify();
        } else if self.care_dialog.is_some() {
            self.care_dialog = None;
            cx.notify();
        } else if self.install_dialog.is_some() {
            self.install_dialog = None;
            cx.notify();
        } else if self.hltb_dialog.is_some() {
            self.hltb_dialog = None;
            cx.notify();
        } else if self.artwork.is_some() {
            self.artwork = None;
            self.images.drop_prefix("sgdb-preview-", None);
            cx.notify();
        } else if self.matches.is_some() {
            self.matches = None;
            cx.notify();
        } else if self.manual.is_some() {
            self.manual = None;
            cx.notify();
        } else if self.packages.is_some() {
            self.packages = None;
            cx.notify();
        } else if self.playnite_open {
            self.playnite_open = false;
            self.playnite_preview = None;
            cx.notify();
        } else if self.source_details.is_some() {
            self.source_details = None;
            cx.notify();
        } else if self.copy_info.is_some() {
            self.copy_info = None;
            cx.notify();
        } else if self.details_edit_open {
            self.details_edit_open = false;
            cx.notify();
        } else if self.notifications_open {
            self.notifications_open = false;
            cx.notify();
        } else if self.surface == Surface::Settings && !self.settings_query.is_empty() {
            self.clear_settings_search(cx);
        } else if self.welcome.is_some() {
            self.step_welcome(false, cx);
        } else if self.notes_editor.is_some() {
            self.keep_notes(cx);
        } else if self.surface == Surface::GameDetails && self.close_story(window, cx) {
            // The list of news is back.
        } else if self.surface == Surface::GameDetails && !self.has_open_modal() {
            self.close_game_details(cx);
        } else if self.selection.on {
            self.leave_selecting(cx);
        } else if self.surface == Surface::Library && self.quick_view.is_some() {
            self.close_quick_view(cx);
        }
    }

    fn poll_gamepad(&mut self, in_front: bool, window: &mut Window, cx: &mut Context<Self>) {
        while let Ok((action, family)) = self.gamepad_rx.try_recv() {
            // Meant for the game that is being played, or for the panel above it, but not for
            // the window behind them.
            if !in_front {
                self.pad_to_panel(action, cx);
                continue;
            }
            self.gamepad_active = true;
            self.pad_family = family;
            if self.keep_pc_on(cx) {
                continue;
            }
            if let Some(couch) = &mut self.couch {
                let hands = couch::Hands::Pad(family);
                if std::mem::replace(&mut couch.hands, hands) == couch::Hands::Keys {
                    bohca_platform_windows::park_pointer(self.native_window);
                }
                self.couch_input(action, window, cx);
            } else if action == GamepadAction::View {
                self.toggle_couch(window, cx);
            } else {
                self.handle_gamepad_action(action, cx);
            }
        }
    }

    fn handle_gamepad_action(
        &mut self,
        action: bohca_platform_windows::GamepadAction,
        cx: &mut Context<Self>,
    ) {
        use bohca_platform_windows::{GamepadAction, NavDirection};
        if self.palette.is_some() {
            match action {
                GamepadAction::Back => self.palette = None,
                GamepadAction::Select => self.run_palette(false, cx),
                GamepadAction::Navigate(NavDirection::Up) => self.step_palette(false, cx),
                GamepadAction::Navigate(NavDirection::Down) => self.step_palette(true, cx),
                _ => {}
            }
            cx.notify();
            return;
        }
        if self.welcome.is_some() {
            match action {
                GamepadAction::Select | GamepadAction::NextPage => self.step_welcome(true, cx),
                GamepadAction::Back | GamepadAction::PrevPage => self.step_welcome(false, cx),
                _ => {}
            }
            return;
        }
        match action {
            GamepadAction::Selected | GamepadAction::Menu | GamepadAction::View => {}
            GamepadAction::PrevPage | GamepadAction::NextPage => {
                let way = if action == GamepadAction::NextPage {
                    NavDirection::Down
                } else {
                    NavDirection::Up
                };
                for _ in 0..3 {
                    self.handle_gamepad_action(GamepadAction::Navigate(way), cx);
                }
            }
            GamepadAction::PrevTab => {
                self.step_surface(false, cx);
            }
            GamepadAction::NextTab => {
                self.step_surface(true, cx);
            }
            GamepadAction::Back => {
                if self.has_open_modal() {
                    self.context_menu = None;
                    self.detail_lightbox_index = None;
                    self.job_details = None;
                    self.completion_edit = None;
                    self.smart_editor = None;
                    self.suggestions = None;
                    self.review = None;
                    self.close_capture(cx);
                    self.metadata_editor = None;
                    self.hltb_dialog = None;
                    self.install_dialog = None;
                    self.care_dialog = None;
                    self.artwork = None;
                    self.matches = None;
                    self.manual = None;
                    self.packages = None;
                    self.playnite_open = false;
                    self.source_details = None;
                    self.copy_info = None;
                    self.details_edit_open = false;
                    self.notifications_open = false;
                } else if self.surface == Surface::GameDetails {
                    self.close_game_details(cx);
                } else if self.selection.on {
                    self.leave_selecting(cx);
                } else if !self.query.is_empty() {
                    self.query.clear();
                    self.search_input
                        .update(cx, |i, cx| i.set_text(String::new(), cx));
                    self.refilter();
                } else if !self.filters.tag.is_empty() || self.filters.smart.is_some() {
                    self.filters.leave_collection();
                    self.refilter();
                }
            }
            GamepadAction::Search => {
                self.surface = Surface::Library;
            }
            GamepadAction::ToggleFav => {
                if let Some(pos) = self.gamepad_focus_index
                    && let Some(&game_idx) = self.grid_games().get(pos)
                    && let Some(meta) = self.card_meta.get(game_idx)
                {
                    let id = meta.id.clone();
                    let fav = meta.favorite;
                    self.toggle_favorite(&id, fav, cx);
                }
            }
            GamepadAction::Select => {
                if self.surface == Surface::GameDetails
                    && let Some(selected_id) = self.selected.clone()
                {
                    self.launch_game(&selected_id);
                } else if matches!(self.surface, Surface::Home | Surface::Library)
                    && let Some(pos) = self.gamepad_focus_index
                    && let Some(&game_idx) = self.grid_games().get(pos)
                    && let Some(meta) = self.card_meta.get(game_idx)
                {
                    let id = meta.id.clone();
                    self.open_game_details(id, cx);
                }
            }
            GamepadAction::Navigate(dir) => {
                let total = self.grid_games().len();
                if matches!(self.surface, Surface::Home | Surface::Library) && total > 0 {
                    let cols = self.last_grid_cols.max(1);
                    let mut pos = self.gamepad_focus_index.unwrap_or(0);
                    if self.surface == Surface::Library && self.is_grouped() {
                        self.gamepad_focus_index = self.step_in_groups(pos, dir);
                        cx.notify();
                        return;
                    }
                    match dir {
                        NavDirection::Left => {
                            pos = pos.saturating_sub(1);
                        }
                        NavDirection::Right => {
                            pos = (pos + 1).min(total - 1);
                        }
                        NavDirection::Up => {
                            pos = pos.saturating_sub(cols);
                        }
                        NavDirection::Down => {
                            pos = (pos + cols).min(total - 1);
                        }
                    }
                    self.gamepad_focus_index = Some(pos);
                    let row = pos / cols;
                    if self.surface == Surface::Home {
                        self.home_list
                            .scroll_to_reveal_item(self.home_layout.first_row() + row);
                    } else {
                        self.library_grid_scroll
                            .scroll_to_item(row, ScrollStrategy::Center);
                    }
                }
            }
        }
        cx.notify();
    }

    fn step_surface(&mut self, forward: bool, cx: &mut Context<Self>) {
        let order: Vec<Surface> = Surface::nav_items()
            .into_iter()
            .map(|(surface, _)| surface)
            .chain([Surface::Settings])
            .collect();
        let current = self.rail_entry();
        let index = order.iter().position(|s| *s == current).unwrap_or(0);
        let step = if forward { 1 } else { order.len() - 1 };
        self.gamepad_focus_index = None;
        self.go_to(order[(index + step) % order.len()], cx);
    }

    /// Shows the whole library as covers, whatever view the test library was saved in.
    fn begin_scroll_measurement(&mut self, cx: &mut Context<Self>) {
        self.quick_view = None;
        self.collections_open = false;
        self.settings.grid = true;
        self.settings.library_group = bohca_core::listing::GroupBy::Nothing;
        self.open_preset(bohca_core::Preset::All, cx);
    }

    fn run_smoke_review_phase(&mut self, step: u64, cx: &mut Context<Self>) {
        self.identity_open = false;
        self.selected = None;
        self.query.clear();
        self.search_input
            .update(cx, |i, cx| i.set_text(String::new(), cx));
        match step {
            0 => {
                self.surface = Surface::Home;
                self.settings.grid = true;
            }
            1 => {
                self.surface = Surface::Library;
                self.settings.grid = true;
            }
            2 => {
                self.surface = Surface::Library;
                self.settings.grid = false;
            }
            3 => {
                self.surface = Surface::Library;
                self.settings.grid = true;
                if let Some(game) = self.data.games.first() {
                    self.query = game.title.chars().take(5).collect();
                }
            }
            4 => self.surface = Surface::Stats,
            5 => self.surface = Surface::Sources,
            6 => {
                self.surface = Surface::Health;
                self.identity_open = true;
            }
            7 => self.surface = Surface::Settings,
            _ => {
                self.surface = Surface::Library;
                if let Some(id) = self.data.games.first().map(|g| g.id.clone()) {
                    self.open_game_details(id, cx);
                }
            }
        }
        self.refilter();
        tracing::info!(
            phase = step,
            surface = ?self.surface,
            games = self.data.games.len(),
            filtered = self.filtered.len(),
            offline = self.settings.offline,
            "GPUI smoke review phase"
        );
        cx.notify();
    }

    pub(super) fn surface_icon(surface: Surface) -> Icon {
        match surface {
            Surface::Home => Icon::Home,
            Surface::Library | Surface::GameDetails => Icon::Library,
            Surface::Achievements => Icon::Trophy,
            Surface::Gallery => Icon::Picture,
            Surface::Downloads => Icon::Download,
            Surface::Storage => Icon::Storage,
            Surface::Wishes => Icon::Wishes,
            Surface::Stats => Icon::Stats,
            Surface::Sources => Icon::Connections,
            Surface::Health => Icon::Health,
            Surface::Settings => Icon::Settings,
        }
    }
}

impl Focusable for BohcaApp {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// Position that travels down and back up between 0 and `end`.
fn ping_pong(distance: f32, end: f32) -> f32 {
    if end <= 0.0 {
        return 0.0;
    }
    let along = distance % (2.0 * end);
    if along > end {
        2.0 * end - along
    } else {
        along
    }
}

impl Render for BohcaApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.perf.first_frame_logged {
            self.perf.first_frame_logged = true;
            tracing::info!(
                elapsed_ms = self.started.elapsed().as_millis() as u64,
                "GPUI first frame"
            );
            if let Some(screen) = self.launch_screen.take() {
                window.on_next_frame(move |_, _| drop(screen));
            }
        }
        if let Some(frames) = &mut self.perf.frames {
            frames.push(Instant::now());
        }
        // A second start of BOHCA shows the window without asking this one.
        let hidden = self.in_tray && !bohca_platform_windows::window_is_visible(self.native_window);
        self.rest_while_playing(window, cx);
        if hidden {
            self.hiding = false;
        }
        let hidden = hidden || self.rest.now;
        if hidden {
            self.images.drop_all(Some(window));
            if let Some(backdrop) = self.backdrop.take() {
                self.images.retire(backdrop.image);
            }
        } else if !self.hiding {
            self.in_tray = false;
        }
        let in_front = window.is_window_active() && !self.in_tray;
        self.window_minimized.store(!in_front, Ordering::Relaxed);
        let appearance = window.appearance();
        if appearance != self.last_appearance {
            self.last_appearance = appearance;
            self.refresh_theme(appearance, cx);
        }
        // Windows' accessibility options may have changed while another window was in front.
        if self.assists_due || (in_front && !self.was_in_front) {
            self.assists_due = false;
            self.refresh_theme(appearance, cx);
            self.apply_assists(window, cx);
        }
        self.was_in_front = in_front;
        self.images.flush_gpu_drops(window);
        let root = div().id("bohca-root").size_full();
        if hidden {
            // GPUI draws a few frames once the window is hidden. Without artwork in them,
            // the graphics card gives that memory back.
            bohca_platform_windows::return_unused_memory();
            return root;
        }
        self.images.begin_frame(&self.worker.thumbnails);
        self.poll_gamepad(in_front, window, cx);
        self.drain_worker_events(Some(window), cx);
        self.welcome_if_due(cx);
        self.play_what_is_due(window, cx);
        if std::mem::take(&mut self.couch_due) && self.couch.is_none() {
            self.toggle_couch(window, cx);
        }
        let root = root.on_action(
            cx.listener(|this, _: &ToggleCouch, window, cx| this.toggle_couch(window, cx)),
        );
        if self.couch.is_some() {
            self.couch_replies();
            let theme = cx.try_global::<ThemeTokens>().copied();
            let warning = theme.and_then(|theme| self.render_power_warning(&theme, cx));
            let toast = theme.and_then(|theme| self.render_edit_toast(&theme, cx));
            return self
                .render_couch(root, window, cx)
                .children(toast)
                .children(warning);
        }
        let was = window.focused(cx);
        if let Some(handle) = self.take_focus_next() {
            window.focus(&handle, cx);
        }
        self.follow_layers(was, window, cx);

        let theme = cx.try_global::<ThemeTokens>().copied().unwrap_or_else(|| {
            ThemeTokens::resolve_with_system(
                self.settings.theme_mode,
                self.settings.theme_palette,
                appearance,
                &self.system_theme,
            )
        });

        // Rail and title bar follow the artwork's mood on immersive pages.
        let shell_theme = self.ambient_theme(&theme);
        // The game page places its own backdrop below the header artwork.
        let backdrop_el = (self.surface == Surface::Library)
            .then(|| self.render_backdrop(&theme))
            .flatten();
        // The welcome covers everything, so nothing is drawn below it.
        let is_welcoming = self.welcome.is_some();
        let main_el = match self.surface {
            _ if is_welcoming => div().into_any_element(),
            Surface::Home => self.render_home(&shell_theme, window, cx),
            Surface::Library => self.render_library(&theme, window, cx).into_any_element(),
            Surface::GameDetails => self.render_details(&theme, window, cx).into_any_element(),
            Surface::Achievements => self.render_achievement_hub(&theme, window, cx),
            Surface::Gallery => self.render_gallery(&theme, window, cx),
            Surface::Downloads => self.render_downloads(&theme, cx),
            Surface::Storage => self.render_storage(&theme, window, cx),
            Surface::Wishes => self.render_wishes(&theme, window, cx),
            Surface::Stats => self.render_stats(&theme, window, cx).into_any_element(),
            Surface::Sources => self.render_sources(&theme, window, cx).into_any_element(),
            Surface::Health => self.render_health(&theme, cx).into_any_element(),
            Surface::Settings => self.render_settings(&theme, window, cx).into_any_element(),
        };
        // These surfaces lay themselves out next to the rail and below the title bar.
        let main_el = match self.surface {
            Surface::Achievements
            | Surface::Gallery
            | Surface::Downloads
            | Surface::Storage
            | Surface::Wishes
            | Surface::Stats
            | Surface::Sources
            | Surface::Health
            | Surface::Settings => div()
                .flex()
                .size_full()
                .pl(px(self.rail_width()))
                .child(main_el)
                .into_any_element(),
            Surface::Home | Surface::Library | Surface::GameDetails => main_el,
        };
        let rail_el = (!is_welcoming).then(|| {
            self.render_rail(&shell_theme, window, cx)
                .into_any_element()
        });
        let titlebar_el = (!is_welcoming).then(|| {
            self.render_titlebar(&shell_theme, window, cx)
                .into_any_element()
        });
        let welcome_el = self
            .render_welcome(&theme, window, cx)
            .map(IntoElement::into_any_element);
        // On a light canvas the artwork sits inside a frame, so chrome stays legible over it.
        let frame = (self.is_immersive() && !theme.dark).then(|| {
            let side = shell_theme.panel_fill;
            let edge = div().absolute().left_0().top_0().bg(side);
            div()
                .absolute()
                .inset_0()
                .child(edge.bottom_0().w(px(self.rail_width())))
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top_0()
                        .h(px(TITLEBAR_HEIGHT))
                        .bg(side),
                )
        });
        // Elsewhere the page fades out below the title bar when it is scrolled.
        let veil = (!self.is_immersive() && self.surface != Surface::Library).then(|| {
            let page = shell_theme.panel_fill;
            div()
                .absolute()
                .left(px(self.rail_width()))
                .right_0()
                .top_0()
                .h(px(TITLEBAR_HEIGHT + 8.0))
                .bg(linear_gradient(
                    180.0,
                    linear_color_stop(page, 0.72),
                    linear_color_stop(page.opacity(0.0), 1.0),
                ))
        });
        let dock_el = self.render_activity_dock(&shell_theme, cx);
        self.leave_mods();
        if self.surface != Surface::GameDetails && self.inline_video.is_some() {
            self.stop_inline_video(Some(window));
        }
        let error_toast_el = self.render_error_toast(&theme, cx);
        let edit_toast_el = self.render_edit_toast(&theme, cx);
        let notifications_el = self
            .render_notifications_popover(&shell_theme, cx)
            .map(IntoElement::into_any_element);
        let edit_game_el = self
            .render_edit_game_modal(&theme, cx)
            .map(IntoElement::into_any_element);
        let context_menu_el = self
            .render_context_menu(&theme, window, cx)
            .map(IntoElement::into_any_element);
        let copy_info_el = self
            .render_copy_info_modal(&theme, cx)
            .map(IntoElement::into_any_element);
        let source_details_el = self
            .render_source_details_modal(&theme, cx)
            .map(IntoElement::into_any_element);
        let job_details_el = self
            .render_job_details_modal(&theme, cx)
            .map(IntoElement::into_any_element);
        let install_el = self
            .render_install_dialog(&theme, cx)
            .map(IntoElement::into_any_element);
        let care_el = self
            .render_care_dialog(&theme, cx)
            .map(IntoElement::into_any_element);
        let why_el = self
            .render_why_not(&theme, cx)
            .map(IntoElement::into_any_element);
        let restoring_el = self
            .render_restoring(&theme, cx)
            .map(IntoElement::into_any_element);
        let companion_el = self
            .render_companion_editor(&theme, cx)
            .map(IntoElement::into_any_element);
        // A message has the same corner; the card is there again when it is gone.
        let after_el = (error_toast_el.is_none() && edit_toast_el.is_none())
            .then(|| self.render_after_game(&theme, cx))
            .flatten();
        let before_el = self
            .render_before_start(&theme, cx)
            .map(IntoElement::into_any_element);
        let hltb_el = self
            .render_hltb_modal(&theme, cx)
            .map(IntoElement::into_any_element);
        let completion_edit_el = self
            .render_completion_edit_modal(&theme, cx)
            .map(IntoElement::into_any_element);
        let suggest_el = self
            .render_suggestions(&theme, window.viewport_size().height.into(), cx)
            .map(IntoElement::into_any_element);
        let review_el = self
            .render_review(&theme, window.viewport_size().height.into(), cx)
            .map(IntoElement::into_any_element);
        let story_el = self
            .render_year_story(&theme, window, cx)
            .map(IntoElement::into_any_element);
        let smart_el = self
            .render_smart_editor(&theme, cx)
            .map(IntoElement::into_any_element);
        let metadata_editor_el = self
            .render_metadata_editor_modal(&theme, cx)
            .map(IntoElement::into_any_element);
        let manual_el = self
            .render_manual_modal(&theme, cx)
            .map(IntoElement::into_any_element);
        let matches_el = self
            .render_matches_modal(&theme, cx)
            .map(IntoElement::into_any_element);
        let artwork_el = self
            .render_artwork_modal(&theme, cx)
            .map(IntoElement::into_any_element);
        let packages_el = self
            .render_packages_modal(&theme, cx)
            .map(IntoElement::into_any_element);
        let playnite_el = self
            .render_playnite_modal(&theme, cx)
            .map(IntoElement::into_any_element);
        let capture_el = self
            .render_capture_viewer(&theme, window, cx)
            .map(IntoElement::into_any_element);
        let lightbox_el = self
            .render_screenshot_lightbox(&theme, window, cx)
            .map(IntoElement::into_any_element);

        let palette_el = self.render_palette(&theme, window, cx);
        let dialogs = [
            welcome_el,
            notifications_el,
            suggest_el,
            install_el,
            care_el,
            before_el,
            why_el,
            restoring_el,
            companion_el,
            review_el,
            story_el,
            edit_game_el,
            copy_info_el,
            source_details_el,
            job_details_el,
            hltb_el,
            completion_edit_el,
            smart_el,
            metadata_editor_el,
            manual_el,
            matches_el,
            artwork_el,
            packages_el,
            playnite_el,
            lightbox_el,
            capture_el,
        ]
        .into_iter()
        .flatten()
        .collect();

        root.relative()
            .key_context("BohcaApp")
            .track_focus(&self.focus_handle(cx))
            .on_action(cx.listener(Self::on_focus_search))
            .on_action(cx.listener(Self::on_open_palette))
            .on_action(cx.listener(Self::on_dismiss_overlay))
            .on_action(cx.listener(Self::on_left))
            .on_action(cx.listener(Self::on_right))
            .on_action(cx.listener(Self::on_up))
            .on_action(cx.listener(Self::on_down))
            .on_action(cx.listener(Self::on_page_up))
            .on_action(cx.listener(Self::on_page_down))
            .on_action(cx.listener(Self::on_space))
            .on_action(cx.listener(Self::on_open_ringed))
            .on_action(cx.listener(Self::on_ringed_menu))
            .on_action(cx.listener(Self::on_focus_next))
            .on_action(cx.listener(Self::on_focus_prev))
            .on_any_mouse_down(
                cx.listener(|this, _: &MouseDownEvent, window, cx| {
                    this.after_mouse_down(window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &UndoEdit, _, cx| {
                if this.details_edit_open || !this.has_open_modal() {
                    this.undo_edit(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &RedoEdit, _, cx| {
                if this.details_edit_open || !this.has_open_modal() {
                    this.redo_edit(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SelectAllGames, _, cx| {
                if this.surface == Surface::Library && !this.has_open_modal() {
                    this.select_all_shown(cx);
                }
            }))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                let moved = this.last_pointer_pos.is_some_and(|prev| {
                    let dx: f32 = (event.position.x - prev.x).into();
                    let dy: f32 = (event.position.y - prev.y).into();
                    dx * dx + dy * dy > 4.0
                });
                this.last_pointer_pos = Some(event.position);
                if moved && this.gamepad_active {
                    this.gamepad_active = false;
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _event: &MouseDownEvent, _window, cx| {
                    if this.surface == Surface::GameDetails && !this.has_open_modal() {
                        this.close_game_details(cx);
                    }
                }),
            )
            .font_family(font_family())
            .bg(shell_theme.panel_fill)
            .text_color(theme.text)
            .children(backdrop_el)
            .child(div().absolute().inset_0().child(main_el))
            .children(frame)
            .children(veil)
            .children(rail_el)
            .children(titlebar_el)
            .children(dock_el)
            .children(after_el)
            .children(self.dialog_layer(dialogs))
            .children(error_toast_el)
            .children(edit_toast_el)
            .children(self.render_power_warning(&theme, cx))
            .children(self.menu_layer(context_menu_el))
            .children(palette_el)
            .child(self.focus_ring(theme.focus_ring, cx))
    }
}
