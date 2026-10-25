use crate::worker::{Command, Event, LibraryData, Worker};
use bohca_core::*;
use bohca_metadata::ProviderMatch;
use bohca_platform_windows::{DataPaths, PackagedApp};
use eframe::egui::{self, Color32, RichText, Vec2};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    time::{Duration, Instant},
};

const GOLD: Color32 = Color32::from_rgb(225, 184, 95);
const MAX_GRID_TEXTURES: usize = 768;
const MAX_TEXTURE_BYTES: usize = 384 * 1024 * 1024;
const MAX_UPLOADS_PER_FRAME: usize = 6;

mod branding;
mod connection_health;
mod details;
mod diagnostics;
mod icons;
mod identity;
mod library_tools;
mod metadata_manager;
mod notifications;
mod settings;
mod setup;
mod sidebar_games;
mod sources;
mod stats;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Surface {
    Library,
    GameDetails,
    Sources,
    Health,
    Stats,
    Settings,
}

struct CachedTexture {
    handle: egui::TextureHandle,
    last_used_frame: u64,
    bytes: usize,
}

#[derive(Clone)]
struct CardMeta {
    id: String,
    title: String,
    initials: String,
    source_marks: Vec<(Source, String)>,
    installed: bool,
    installed_sources: Vec<Source>,
    favorite: bool,
    has_launch_profile: bool,
    thumbnail: Option<PathBuf>,
    icon: Option<PathBuf>,
}

impl CardMeta {
    fn installed_for(&self, source: Option<Source>) -> bool {
        source.map_or(self.installed, |s| self.installed_sources.contains(&s))
    }
}

#[derive(Default)]
struct PerfStats {
    visible_cards_max: usize,
    texture_hits: u64,
    texture_misses: u64,
    texture_evictions: u64,
    texture_uploads: u64,
    decode_count: u64,
    decode_ms_total: f64,
    decode_ms_max: f64,
    wait_ms_total: f64,
    wait_ms_max: f64,
    stale_dropped: u64,
}

pub struct App {
    worker: Worker,
    paths: DataPaths,
    storage_context: Option<bohca_platform_windows::StorageContext>,
    data: LibraryData,
    settings: Settings,
    loaded: bool,
    surface: Surface,
    settings_section: usize,
    metadata_busy: bool,
    query: String,
    library_filters: library_tools::LibraryFilters,
    pub(super) sidebar_filter_open: bool,
    pub(super) library_filter_open: bool,
    known_tags: Vec<String>,
    tag_old: String,
    tag_new: String,
    tag_confirm: bool,
    tag_selection_mode: bool,
    tag_selection: HashSet<String>,
    notifications_open: bool,
    notification_pos: Option<egui::Pos2>,
    copy_info: Option<String>,
    metadata_kinds: [bool; 4],
    metadata_information: bool,
    metadata_hltb: bool,
    metadata_gap_filter: usize,
    hltb_dialog: Option<metadata_manager::HltbDialog>,
    source_details: Option<Source>,
    connection_health: HashMap<String, ConnectionHealth>,
    job_filter: String,
    job_query: String,
    preset: Preset,
    filtered: Vec<usize>,
    search_text: Vec<String>,
    card_meta: Vec<CardMeta>,
    hidden_duplicate_ids: HashSet<String>,
    card_width: f32,
    job_details: Option<i64>,
    details_edit_open: bool,
    missing_artwork_count: usize,
    need_information_count: usize,
    sort_recent: bool,
    selected: Option<String>,
    library_scroll_offset: f32,
    restore_library_scroll: bool,
    last_scroll_row: usize,
    scroll_direction_down: bool,
    title_edit: String,
    description_edit: String,
    tags_edit: String,
    filter_name: String,
    status: String,
    error: Option<String>,
    gamepad_navigator: bohca_platform_windows::GamepadNavigator,
    gamepad_active: bool,
    gamepad_focus_index: Option<usize>,
    tray: bohca_platform_windows::TrayIcon,
    minimize_to_tray: bool,
    new_collection_input: String,
    show_new_collection: bool,
    save_backups: Option<(
        String,
        Option<PathBuf>,
        Vec<bohca_platform_windows::SaveSnapshot>,
    )>,
    custom_save_dir_input: String,
    custom_save_dir_editing: bool,
    credentials: HashMap<String, bool>,
    secret_slot: String,
    secret_value: String,
    manual: Option<ManualForm>,
    matches: Option<(String, String, ArtworkKind, Vec<ProviderMatch>)>,
    artwork: Option<(String, ArtworkKind, Vec<ArtworkCandidate>)>,
    asset_kind: ArtworkKind,
    cache_report: Option<bohca_metadata::cache::CacheReport>,
    pacer: crate::frame_pacing::FramePacer,
    fps_override: Option<FrameRate>,
    cadence: Vec<f64>,
    metadata_editor: Option<(String, std::collections::BTreeMap<String, String>)>,
    completion_edit: Option<(String, CompletionStyle, String)>,
    playnite_preview: Option<bohca_core::playnite::PlaynitePreview>,
    playnite_open: bool,
    playnite_options: bohca_core::playnite::PlayniteImportOptions,
    packages: Option<Vec<PackagedApp>>,
    package_query: String,
    merge_target: String,
    merge_confirm: bool,
    history_run: Option<i64>,
    history_after: i64,
    history_fields: Vec<(i64, SyncFieldChange)>,
    identity_open: bool,
    identity_rejected: bool,
    identity_selected: Option<(String, String)>,
    identity_confirm: bool,
    identity_keep_left: bool,
    removal_confirm: Option<Source>,
    restore_confirm: bool,
    account_labels: HashMap<Source, String>,
    account_progress: HashMap<Source, AccountProgress>,
    account_busy: HashSet<Source>,
    candidate_games: HashSet<String>,
    steam_roots_edit: String,
    textures: HashMap<PathBuf, CachedTexture>,
    texture_sizes: HashMap<egui::TextureId, Vec2>,
    texture_bytes: usize,
    pending: HashSet<PathBuf>,
    failed_images: HashSet<PathBuf>,
    perf: PerfStats,
    clock: u64,
    first_frame: bool,
    started: Instant,
    smoke: bool,
    smoke_scroll: bool,
    smoke_review: bool,
    review_step: Option<u64>,
    frame_times: Vec<f64>,
}
struct ManualForm {
    editing: Option<String>,
    title: String,
    path: String,
    working_dir: String,
    args: String,
}
#[derive(Default)]
pub struct SmokeOptions {
    pub enabled: bool,
    pub scroll: bool,
    pub review: bool,
}
impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        paths: DataPaths,
        smoke_options: SmokeOptions,
        launch_started: Instant,
        fps_override: Option<FrameRate>,
    ) -> anyhow::Result<Self> {
        let SmokeOptions {
            enabled: smoke,
            scroll: smoke_scroll,
            review: smoke_review,
        } = smoke_options;
        if let Some(render) = &cc.wgpu_render_state {
            let adapter = render.adapter.get_info();
            tracing::info!(adapter=%adapter.name,backend=?adapter.backend,device_type=?adapter.device_type,"Native graphics adapter");
        }
        branding::install_fonts(&cc.egui_ctx);
        icons::install(&cc.egui_ctx);
        branding::apply_theme_quick(&cc.egui_ctx, true);
        cc.egui_ctx.tessellation_options_mut(|to| {
            to.feathering = true;
            to.feathering_size_in_pixels = 1.0;
            to.bezier_tolerance = 0.02;
            to.prerasterized_discs = true;
        });
        Ok(Self {
            worker: Worker::start(paths.clone(), cc.egui_ctx.clone())?,
            paths,
            storage_context: None,
            data: LibraryData {
                metadata_missing: HashMap::new(),
                games: vec![],
                launch_states: HashMap::new(),
                sources: vec![],
                findings: vec![],
                jobs: vec![],
                history: vec![],
                identity: Default::default(),
                accounts: vec![],
                counts: HashMap::new(),
            },
            settings: Settings::default(),
            loaded: false,
            surface: Surface::Library,
            settings_section: 0,
            metadata_busy: false,
            query: String::new(),
            library_filters: Default::default(),
            sidebar_filter_open: false,
            library_filter_open: false,
            known_tags: vec![],
            tag_old: String::new(),
            tag_new: String::new(),
            tag_confirm: false,
            tag_selection_mode: false,
            tag_selection: HashSet::new(),
            notifications_open: false,
            notification_pos: None,
            copy_info: None,
            metadata_kinds: [true, false, false, true],
            metadata_information: true,
            metadata_hltb: true,
            metadata_gap_filter: 0,
            hltb_dialog: None,
            source_details: None,
            connection_health: HashMap::new(),
            job_filter: "failed".into(),
            job_query: String::new(),
            preset: Preset::All,
            filtered: vec![],
            search_text: vec![],
            card_meta: vec![],
            hidden_duplicate_ids: HashSet::new(),
            card_width: 206.,
            job_details: None,
            details_edit_open: false,
            missing_artwork_count: 0,
            need_information_count: 0,
            sort_recent: false,
            selected: None,
            library_scroll_offset: 0.0,
            restore_library_scroll: false,
            last_scroll_row: 0,
            scroll_direction_down: true,
            title_edit: String::new(),
            description_edit: String::new(),
            tags_edit: String::new(),
            filter_name: String::new(),
            status: "Opening your local library…".into(),
            error: None,
            gamepad_navigator: bohca_platform_windows::GamepadNavigator::new(),
            gamepad_active: false,
            gamepad_focus_index: None,
            tray: bohca_platform_windows::TrayIcon::new(),
            minimize_to_tray: true,
            new_collection_input: String::new(),
            show_new_collection: false,
            save_backups: None,
            custom_save_dir_input: String::new(),
            custom_save_dir_editing: false,
            credentials: HashMap::new(),
            secret_slot: "steamgriddb".into(),
            secret_value: String::new(),
            manual: None,
            matches: None,
            artwork: None,
            asset_kind: ArtworkKind::Grid,
            cache_report: None,
            pacer: Default::default(),
            fps_override,
            cadence: vec![],
            metadata_editor: None,
            completion_edit: None,
            playnite_preview: None,
            playnite_open: false,
            playnite_options: Default::default(),
            packages: None,
            package_query: String::new(),
            merge_target: String::new(),
            merge_confirm: false,
            history_run: None,
            history_after: 0,
            history_fields: vec![],
            identity_open: false,
            identity_rejected: false,
            identity_selected: None,
            identity_confirm: false,
            identity_keep_left: true,
            removal_confirm: None,
            restore_confirm: false,
            account_labels: HashMap::new(),
            account_progress: HashMap::new(),
            account_busy: HashSet::new(),
            candidate_games: HashSet::new(),
            steam_roots_edit: String::new(),
            textures: HashMap::new(),
            texture_sizes: HashMap::new(),
            texture_bytes: 0,
            pending: HashSet::new(),
            failed_images: HashSet::new(),
            perf: PerfStats::default(),
            clock: 0,
            first_frame: true,
            started: launch_started,
            smoke,
            smoke_scroll,
            smoke_review,
            review_step: None,
            frame_times: vec![],
        })
    }
    fn send(&mut self, command: Command) {
        if self.worker.sender.try_send(command).is_err() {
            self.error = Some("Background queue is busy or unavailable. Please retry.".into());
        }
    }
    fn upload_texture(
        &mut self,
        ctx: &egui::Context,
        path: PathBuf,
        w: usize,
        h: usize,
        rgba: &[u8],
    ) {
        self.upload_color_image(
            ctx,
            path,
            egui::ColorImage::from_rgba_unmultiplied([w, h], rgba),
        );
    }
    fn upload_color_image(&mut self, ctx: &egui::Context, path: PathBuf, image: egui::ColorImage) {
        let bytes = image
            .width()
            .saturating_mul(image.height())
            .saturating_mul(4);
        if let Some(old) = self.textures.remove(&path) {
            self.texture_sizes.remove(&old.handle.id());
            self.texture_bytes = self.texture_bytes.saturating_sub(old.bytes);
        }
        while self.textures.len() >= MAX_GRID_TEXTURES
            || (self.texture_bytes + bytes > MAX_TEXTURE_BYTES && !self.textures.is_empty())
        {
            let evict_key = self
                .textures
                .iter()
                .filter(|(_, entry)| entry.last_used_frame.saturating_add(1) < self.clock)
                .min_by_key(|(_, entry)| entry.last_used_frame)
                .map(|(k, _)| k.clone());
            if let Some(old_path) = evict_key {
                if let Some(removed) = self.textures.remove(&old_path) {
                    self.texture_sizes.remove(&removed.handle.id());
                    self.texture_bytes = self.texture_bytes.saturating_sub(removed.bytes);
                    self.perf.texture_evictions += 1;
                }
            } else {
                break;
            }
        }
        let handle = ctx.load_texture(path.display().to_string(), image, icons::SMOOTH_TEXTURE);
        let size = handle.size_vec2();
        let id = handle.id();
        self.texture_sizes.insert(id, size);
        self.texture_bytes = self.texture_bytes.saturating_add(bytes);
        self.textures.insert(
            path,
            CachedTexture {
                handle,
                last_used_frame: self.clock,
                bytes,
            },
        );
        self.perf.texture_uploads += 1;
    }
    fn events(&mut self, ctx: &egui::Context) {
        let mut stale = Vec::new();
        self.worker.thumbnails.begin_frame(self.clock, &mut stale);
        if !stale.is_empty() {
            self.perf.stale_dropped += stale.len() as u64;
            for path in stale {
                self.pending.remove(&path);
            }
        }
        let mut uploaded_this_frame = 0usize;
        for _ in 0..MAX_UPLOADS_PER_FRAME {
            let Ok(thumb) = self.worker.thumbnail_events.try_recv() else {
                break;
            };
            uploaded_this_frame += 1;
            self.worker.thumbnails.finish(&thumb.path);
            self.pending.remove(&thumb.path);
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
                Ok(image) => {
                    self.upload_color_image(ctx, thumb.path, image);
                }
                Err(_) => {
                    if self.failed_images.len() >= 1024 {
                        self.failed_images.clear();
                    }
                    self.failed_images.insert(thumb.path);
                }
            }
        }
        if uploaded_this_frame >= MAX_UPLOADS_PER_FRAME {
            ctx.request_repaint();
        }
        for _ in 0..64 {
            let Ok(event) = self.worker.events.try_recv() else {
                break;
            };
            match event {
                Event::ConnectionHealth(health) => {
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
                Event::Storage(storage) => self.storage_context = Some(storage),
                Event::MetadataActivity(busy) => self.metadata_busy = busy,
                Event::AccountProgress(p) => {
                    self.status = p.message.clone();
                    self.account_progress.insert(p.source, p);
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
                    self.search_text = data.games.iter().map(Game::search_text).collect();
                    self.card_meta = data
                        .games
                        .iter()
                        .map(|g| CardMeta {
                            id: g.id.clone(),
                            title: g.title.clone(),
                            initials: g
                                .title
                                .split_whitespace()
                                .take(2)
                                .filter_map(|w| w.chars().next())
                                .collect(),
                            source_marks: {
                                let mut seen = HashSet::new();
                                g.records
                                    .iter()
                                    .filter(|r| seen.insert(r.source))
                                    .map(|r| {
                                        (
                                            r.source,
                                            format!("{} · {}", r.source.name(), record_status(r)),
                                        )
                                    })
                                    .collect()
                            },
                            installed: g.installed(),
                            installed_sources: g
                                .records
                                .iter()
                                .filter(|r| r.installed)
                                .map(|r| r.source)
                                .collect(),
                            favorite: g.favorite,
                            has_launch_profile: g
                                .profiles
                                .iter()
                                .find(|p| p.preferred)
                                .or_else(|| g.profiles.first())
                                .is_some_and(|p| {
                                    data.launch_states.get(&p.id)
                                        == Some(&LaunchAvailability::Ready)
                                }),
                            thumbnail: g.thumbnail.clone(),
                            icon: g
                                .assets
                                .iter()
                                .find(|a| a.kind == ArtworkKind::Icon)
                                .map(|a| a.thumbnail.clone())
                                .or_else(|| g.thumbnail.clone()),
                        })
                        .collect();
                    self.missing_artwork_count =
                        data.games.iter().filter(|g| g.thumbnail.is_none()).count();
                    self.need_information_count =
                        data.games.iter().filter(|g| g.needs_information()).count();
                    self.failed_images.clear();
                    // Preserve in-flight decoding when metadata jobs refresh the library.
                    // Clearing it here continually restarted visible artwork while scrolling.
                    self.data = data;
                    if self
                        .selected
                        .as_ref()
                        .is_some_and(|id| !self.data.games.iter().any(|g| &g.id == id))
                    {
                        self.selected = None;
                        if self.surface == Surface::GameDetails {
                            self.surface = Surface::Library;
                        }
                    }
                    let initial = !self.loaded;
                    self.loaded = true;
                    self.refilter();
                    if initial {
                        tracing::info!(
                            games = self.data.games.len(),
                            hidden_duplicate_entries = self.hidden_duplicate_ids.len(),
                            "Library presentation loaded"
                        );
                    }
                    if self.status.starts_with("Opening") {
                        self.status = "Library ready · offline first".into();
                    }
                    ctx.request_repaint();
                    break;
                }
                Event::Settings(settings) => {
                    self.steam_roots_edit = settings
                        .steam_roots
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect::<Vec<_>>()
                        .join("\n");
                    self.settings = settings;
                    branding::apply_theme(ctx, &self.settings);
                }
                Event::Credentials(values) => self.credentials = values.into_iter().collect(),
                Event::Cache(report) => self.cache_report = Some(report),
                Event::Error(error) => {
                    tracing::warn!(message=%error,"operation failed");
                    self.error = Some(error);
                }
                Event::Notice(message) => self.status = message,
                Event::Executable { editing, path } => {
                    self.manual = Some(ManualForm {
                        title: path
                            .file_stem()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                        working_dir: path
                            .parent()
                            .map(|p| p.display().to_string())
                            .unwrap_or_default(),
                        path: path.display().to_string(),
                        args: String::new(),
                        editing,
                    });
                }
                Event::Matches {
                    game,
                    provider,
                    kind,
                    matches,
                } => {
                    self.matches = Some((game, provider, kind, matches));
                }
                Event::Artwork {
                    game,
                    kind,
                    choices,
                } => self.artwork = Some((game, kind, choices)),
                Event::Packages(apps) => self.packages = Some(apps),
                Event::PlaynitePreview(preview) => {
                    self.playnite_preview = Some(preview);
                    self.playnite_open = true;
                }
                Event::SaveBackups {
                    game,
                    detected_path,
                    backups,
                } => {
                    self.save_backups = Some((game, detected_path, backups));
                }
                Event::Thumbnail { path, result } => {
                    self.pending.remove(&path);
                    match result {
                        Ok((w, h, rgba)) => {
                            self.upload_texture(ctx, path, w, h, &rgba);
                        }
                        Err(_) => {
                            if self.failed_images.len() >= 1024 {
                                self.failed_images.clear();
                            }
                            self.failed_images.insert(path);
                        }
                    }
                }
            }
        }
    }
    fn refilter(&mut self) {
        let query = self.query.to_lowercase();
        self.filtered = self
            .data
            .games
            .iter()
            .enumerate()
            .filter(|(i, g)| {
                self.preset.accepts(g)
                    && self.library_filters.accepts(g)
                    && (self.preset != Preset::DuplicateCandidates
                        || self.candidate_games.contains(&g.id))
                    && self
                        .search_text
                        .get(*i)
                        .is_some_and(|text| text.contains(&query))
            })
            .map(|(i, _)| i)
            .collect();
        if self.sort_recent || self.preset == Preset::Recent {
            self.filtered
                .sort_by_key(|i| std::cmp::Reverse(self.data.games[*i].last_played));
        } else {
            self.filtered.sort_by(|a, b| {
                self.data.games[*a]
                    .sort_title
                    .cmp(&self.data.games[*b].sort_title)
            });
        }
        self.hidden_duplicate_ids.clear();
        if self.settings.hide_lower_priority_duplicates
            && self.preset != Preset::DuplicateCandidates
        {
            self.hidden_duplicate_ids = bohca_core::display::hidden_lower_priority_duplicates(
                self.filtered.iter().map(|&i| &self.data.games[i]),
            );
            for candidate in self
                .data
                .identity
                .candidates
                .iter()
                .filter(|c| c.decision.as_deref() == Some("rejected"))
            {
                self.hidden_duplicate_ids.remove(&candidate.left.game_id);
                self.hidden_duplicate_ids.remove(&candidate.right.game_id);
            }
            self.filtered
                .retain(|&i| !self.hidden_duplicate_ids.contains(&self.data.games[i].id));
        }
        let visible: HashSet<_> = self
            .filtered
            .iter()
            .map(|&i| self.data.games[i].id.as_str())
            .collect();
        self.tag_selection
            .retain(|id| visible.contains(id.as_str()));
    }
    fn select(&mut self, id: String) {
        if let Some(game) = self.data.games.iter().find(|g| g.id == id) {
            self.title_edit = game.title.clone();
            self.description_edit = game.description.clone();
            self.tags_edit = game.tags.join(", ");
            self.selected = Some(id.clone());
            self.send(Command::LoadSaveBackups {
                game: id,
                title: game.title.clone(),
            });
            self.merge_confirm = false;
        }
    }
    fn open_game_details(&mut self, id: String) {
        self.select(id);
        if self.selected.is_some() {
            self.surface = Surface::GameDetails;
        }
    }
    fn close_game_details(&mut self) {
        if !self.settings.grid {
            self.settings.grid = true;
            self.send(Command::Settings(self.settings.clone()));
        }
        self.surface = Surface::Library;
        self.restore_library_scroll = true;
    }
    fn paint_texture(&self, ui: &egui::Ui, texture: egui::TextureId, bounds: egui::Rect) {
        let size = self
            .texture_sizes
            .get(&texture)
            .copied()
            .unwrap_or(bounds.size());
        let scale = (bounds.width() / size.x.max(1.)).min(bounds.height() / size.y.max(1.));
        let rect = egui::Rect::from_center_size(bounds.center(), size * scale);
        ui.painter().image(
            texture,
            rect,
            egui::Rect::from_min_max(egui::pos2(0., 0.), egui::pos2(1., 1.)),
            Color32::WHITE,
        );
    }
    fn paint_cover(&self, ui: &egui::Ui, texture: egui::TextureId, bounds: egui::Rect) {
        let size = self
            .texture_sizes
            .get(&texture)
            .copied()
            .unwrap_or(bounds.size());
        let scale = (bounds.width() / size.x.max(1.)).max(bounds.height() / size.y.max(1.));
        let span = bounds.size() / (size * scale);
        let uv = egui::Rect::from_center_size(egui::pos2(0.5, 0.5), span);
        ui.painter().image(texture, bounds, uv, Color32::WHITE);
    }
    fn thumbnail(&mut self, path: Option<&PathBuf>) -> Option<egui::TextureId> {
        self.thumbnail_with_priority(path, 0)
    }
    fn thumbnail_with_priority(
        &mut self,
        path: Option<&PathBuf>,
        priority: u8,
    ) -> Option<egui::TextureId> {
        let path = path?;
        if let Some(entry) = self.textures.get_mut(path) {
            entry.last_used_frame = self.clock;
            if priority == 0 {
                self.perf.texture_hits += 1;
            }
            return Some(entry.handle.id());
        }
        if priority == 0 {
            self.perf.texture_misses += 1;
        }
        if !self.failed_images.contains(path) {
            if self.pending.contains(path) {
                self.worker.thumbnails.refresh(path, self.clock, priority);
            } else {
                if let Some(evicted) =
                    self.worker
                        .thumbnails
                        .request(path.clone(), self.clock, priority)
                {
                    self.pending.remove(&evicted);
                }
                self.pending.insert(path.clone());
            }
        }
        None
    }
    fn preview(&mut self, choice: &ArtworkCandidate) -> Option<egui::TextureId> {
        let key = PathBuf::from(format!("sgdb-preview-{}", choice.id));
        if let Some(entry) = self.textures.get_mut(&key) {
            entry.last_used_frame = self.clock;
            return Some(entry.handle.id());
        }
        if self.pending.len() < 24
            && !self.pending.contains(&key)
            && !self.failed_images.contains(&key)
        {
            let url = if choice.thumbnail.is_empty() {
                choice.url.clone()
            } else {
                choice.thumbnail.clone()
            };
            if self
                .worker
                .sender
                .try_send(Command::Preview {
                    key: key.clone(),
                    url,
                })
                .is_ok()
            {
                self.pending.insert(key);
            }
        }
        None
    }
    fn navigation(&mut self, ui: &mut egui::Ui) {
        let collapsed = self.settings.sidebar_collapsed;
        let duration = if ui.style().animation_time <= 0. {
            0.
        } else {
            0.16
        };
        let expanded = ui.ctx().animate_bool_with_time(
            egui::Id::unique("sidebar-width"),
            !collapsed,
            duration,
        );
        let width = egui::lerp(64.0..=260.0, expanded);
        let compact = width < 170.;
        let brand_color = ui.visuals().selection.stroke.color;
        egui::Panel::left("navigation")
            .resizable(false)
            .exact_size(width)
            .show(ui, |ui| {
                let (header, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 56.),
                    egui::Sense::hover(),
                );
                if !compact {
                    ui.painter().text(
                        header.left_center() + egui::vec2(16., 0.),
                        egui::Align2::LEFT_CENTER,
                        "BOHCA",
                        egui::FontId::new(22., egui::FontFamily::Name("BOHCA Strong".into())),
                        brand_color,
                    );
                }
                let toggle_rect = egui::Rect::from_center_size(
                    if compact {
                        header.center()
                    } else {
                        egui::pos2(header.right() - 22., header.center().y)
                    },
                    Vec2::splat(32.),
                );
                {
                    let mut toggle_ui = ui.new_child(egui::UiBuilder::new().max_rect(toggle_rect));
                    let ui = &mut toggle_ui;
                    if icons::button(
                        ui,
                        if collapsed {
                            icons::Icon::Expand
                        } else {
                            icons::Icon::Collapse
                        },
                        "",
                        false,
                    )
                    .on_hover_text(if collapsed {
                        "Expand sidebar"
                    } else {
                        "Collapse sidebar"
                    })
                    .clicked()
                    {
                        self.settings.sidebar_collapsed = !collapsed;
                        self.restore_library_scroll = true;
                        self.send(Command::Settings(self.settings.clone()));
                    }
                }
                ui.add_space(4.);
                for (surface, label, icon) in [
                    (Surface::Library, "Library", icons::Icon::Library),
                    (Surface::Stats, "Library stats", icons::Icon::Stats),
                    (Surface::Sources, "Connections", icons::Icon::Connections),
                    (Surface::Health, "Library health", icons::Icon::Health),
                    (Surface::Settings, "Settings", icons::Icon::Settings),
                ] {
                    let selected = self.surface == surface
                        || (surface == Surface::Library && self.surface == Surface::GameDetails);
                    if icons::nav(ui, icon, label, selected, compact).clicked() {
                        if surface == Surface::Library && self.surface == Surface::GameDetails {
                            self.close_game_details();
                        } else {
                            self.surface = surface;
                        }
                    }
                }
                if width < 180. {
                    return;
                }
                if !self.settings.grid
                    && matches!(self.surface, Surface::Library | Surface::GameDetails)
                {
                    self.sidebar_games(ui);
                    return;
                }
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt("collection-navigation")
                    .show(ui, |ui| {
                        ui.label(RichText::new("COLLECTIONS").small().weak());
                        ui.add_space(4.);
                        self.sidebar_preset_row(ui, Preset::All, icons::Icon::Library);
                        self.sidebar_preset_row(ui, Preset::Installed, icons::Icon::Installed);
                        self.sidebar_preset_row(ui, Preset::Favorites, icons::Icon::HeartFilled);
                        self.sidebar_preset_row(ui, Preset::Recent, icons::Icon::Clock);
                        self.sidebar_preset_row(ui, Preset::Unplayed, icons::Icon::Play);
                        ui.add_space(8.);
                        ui.label(RichText::new("SMART PLAYLISTS").small().weak());
                        ui.add_space(4.);
                        self.sidebar_preset_row(ui, Preset::ReadyToPlay, icons::Icon::Play);
                        self.sidebar_preset_row(ui, Preset::QuickBites, icons::Icon::Clock);
                        self.sidebar_preset_row(ui, Preset::EpicJourneys, icons::Icon::Stats);
                        ui.add_space(8.);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("MY COLLECTIONS").small().weak());
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .small_button(if self.show_new_collection {
                                            "Cancel"
                                        } else {
                                            "+ New"
                                        })
                                        .clicked()
                                    {
                                        self.show_new_collection = !self.show_new_collection;
                                    }
                                },
                            );
                        });
                        if self.show_new_collection {
                            ui.add_space(2.);
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.new_collection_input)
                                        .hint_text("Collection name…")
                                        .desired_width((ui.available_width() - 56.).max(80.)),
                                );
                                if ui.button("Add").clicked()
                                    && !self.new_collection_input.trim().is_empty()
                                {
                                    let name = self.new_collection_input.trim().to_string();
                                    if !self.known_tags.contains(&name) {
                                        self.known_tags.push(name.clone());
                                        self.known_tags.sort();
                                    }
                                    self.library_filters.tag = name;
                                    self.new_collection_input.clear();
                                    self.show_new_collection = false;
                                    self.surface = Surface::Library;
                                    self.refilter();
                                }
                            });
                        }
                        ui.add_space(4.);
                        for tag in &self.known_tags.clone() {
                            let count = self
                                .data
                                .games
                                .iter()
                                .filter(|g| g.tags.contains(tag))
                                .count();
                            let is_selected = self.library_filters.tag == *tag
                                && self.surface == Surface::Library;
                            self.sidebar_tag_row(ui, tag, count, is_selected);
                        }
                        ui.add_space(8.);
                        library_tools::accordion("More collections").show(ui, |ui| {
                            for preset in Preset::ALL {
                                if [
                                    Preset::All,
                                    Preset::Installed,
                                    Preset::Favorites,
                                    Preset::Recent,
                                    Preset::Unplayed,
                                    Preset::ReadyToPlay,
                                    Preset::QuickBites,
                                    Preset::EpicJourneys,
                                ]
                                .contains(&preset)
                                {
                                    continue;
                                }
                                self.sidebar_preset_row(ui, preset, icons::Icon::Library);
                            }
                        });
                        if !self.settings.saved_filters.is_empty() {
                            library_tools::accordion("Saved views").show(ui, |ui| {
                                for saved in self.settings.saved_filters.clone() {
                                    if ui.button(&saved.name).clicked() {
                                        self.query = saved.query;
                                        self.preset = saved.preset;
                                        self.surface = Surface::Library;
                                        self.refilter();
                                    }
                                }
                            });
                        }
                        ui.separator();
                        if ui
                            .button(if self.settings.setup_complete {
                                "Setup guide"
                            } else {
                                "Continue setup"
                            })
                            .clicked()
                        {
                            self.surface = Surface::Settings;
                            self.settings_section = 0;
                        }
                    });
            });
    }
    fn preset_count(&self, preset: Preset) -> usize {
        match preset {
            Preset::All => self.data.games.len(),
            Preset::Installed => self.data.games.iter().filter(|g| g.installed()).count(),
            Preset::Favorites => self.data.games.iter().filter(|g| g.favorite).count(),
            Preset::Recent => self
                .data
                .games
                .iter()
                .filter(|g| g.last_played.is_some())
                .count(),
            Preset::Unplayed => self
                .data
                .games
                .iter()
                .filter(|g| g.observed_seconds == 0)
                .count(),
            Preset::NotInstalled => self.data.games.iter().filter(|g| !g.installed()).count(),
            Preset::ReadyToPlay => self
                .data
                .games
                .iter()
                .filter(|g| g.installed() && g.observed_seconds == 0 && g.last_played.is_none())
                .count(),
            Preset::QuickBites => self
                .data
                .games
                .iter()
                .filter(|g| {
                    g.completion_times.iter().any(|t| {
                        t.style == CompletionStyle::MainStory
                            && t.seconds > 0
                            && t.seconds <= 5 * 3600
                    })
                })
                .count(),
            Preset::EpicJourneys => self
                .data
                .games
                .iter()
                .filter(|g| {
                    g.completion_times
                        .iter()
                        .any(|t| t.style == CompletionStyle::MainStory && t.seconds >= 30 * 3600)
                })
                .count(),
            _ => self.data.games.len(),
        }
    }
    fn sidebar_row_layout(
        ui: &mut egui::Ui,
        icon: icons::Icon,
        label: &str,
        count: usize,
        is_selected: bool,
    ) -> egui::Response {
        let width = ui.available_width();
        let height = 32.;
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());

        if is_selected {
            ui.painter()
                .rect_filled(rect, 6.0, ui.visuals().faint_bg_color);
            ui.painter().rect_filled(
                egui::Rect::from_min_size(
                    rect.left_top() + egui::vec2(2., 5.),
                    egui::vec2(3., 22.),
                ),
                1.5,
                ui.visuals().selection.stroke.color,
            );
        } else if response.hovered() {
            ui.painter()
                .rect_filled(rect, 6.0, ui.visuals().widgets.hovered.weak_bg_fill);
        }

        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(rect.left() + 18., rect.center().y),
            egui::Vec2::splat(16.),
        );
        let icon_color = if is_selected {
            ui.visuals().selection.stroke.color
        } else if response.hovered() {
            ui.visuals().text_color()
        } else {
            ui.visuals().weak_text_color()
        };
        icons::paint(ui, icon, icon_rect, icon_color);

        // Safe right-aligned count pill badge: clamped and buffered so it never overflows or clips
        let count_str = count.to_string();
        let badge_font = egui::FontId::proportional(11.0);
        let count_galley =
            ui.painter()
                .layout_no_wrap(count_str, badge_font, ui.visuals().weak_text_color());
        let pill_w = (count_galley.size().x + 12.).max(22.);
        let pill_rect = egui::Rect::from_center_size(
            egui::pos2(rect.right() - (pill_w / 2. + 6.), rect.center().y),
            egui::vec2(pill_w, 18.),
        );
        let pill_bg = if is_selected {
            ui.visuals().widgets.active.bg_fill
        } else {
            ui.visuals().extreme_bg_color
        };
        ui.painter().rect_filled(pill_rect, 9.0, pill_bg);
        ui.painter().galley(
            egui::pos2(
                pill_rect.center().x - count_galley.size().x / 2.,
                pill_rect.center().y - count_galley.size().y / 2.,
            ),
            count_galley,
            if is_selected {
                ui.visuals().text_color()
            } else {
                ui.visuals().weak_text_color()
            },
        );

        // Text label layout bounded to prevent any overlap with the count badge
        let text_color = if is_selected {
            if ui.visuals().dark_mode {
                ui.visuals().selection.stroke.color
            } else {
                ui.visuals().text_color()
            }
        } else {
            ui.visuals().text_color()
        };
        let label_font = egui::FontId::new(13.5, egui::FontFamily::Name("BOHCA Strong".into()));
        let max_text_w = (pill_rect.left() - (rect.left() + 36.) - 6.).max(40.);
        let label_galley =
            ui.painter()
                .layout(label.to_string(), label_font, text_color, max_text_w);
        ui.painter().galley(
            egui::pos2(
                rect.left() + 36.,
                rect.center().y - label_galley.size().y / 2.,
            ),
            label_galley,
            text_color,
        );

        response
    }

    fn sidebar_preset_row(&mut self, ui: &mut egui::Ui, preset: Preset, icon: icons::Icon) {
        let count = self.preset_count(preset);
        let is_selected = self.preset == preset && self.surface == Surface::Library;
        let response = Self::sidebar_row_layout(ui, icon, preset.label(), count, is_selected);
        if response.clicked() {
            self.preset = preset;
            self.surface = Surface::Library;
            self.library_scroll_offset = 0.;
            self.restore_library_scroll = true;
            self.refilter();
        }
    }

    fn sidebar_tag_row(&mut self, ui: &mut egui::Ui, tag: &str, count: usize, is_selected: bool) {
        let response =
            Self::sidebar_row_layout(ui, icons::Icon::Collections, tag, count, is_selected);
        if response.clicked() {
            if is_selected {
                self.library_filters.tag.clear();
            } else {
                self.library_filters.tag = tag.to_string();
            }
            self.surface = Surface::Library;
            self.library_scroll_offset = 0.;
            self.restore_library_scroll = true;
            self.refilter();
        }
    }
    fn library(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().frame(branding::page_frame(ui)).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(self.preset.label()).heading().size(22.));
                egui::Frame::new()
                    .fill(ui.visuals().extreme_bg_color)
                    .corner_radius(10)
                    .inner_margin(egui::Margin::symmetric(8, 3))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!("{} titles", self.filtered.len()))
                                .small()
                                .color(ui.visuals().selection.stroke.color),
                        );
                    });
                if self.settings.hide_lower_priority_duplicates && !self.hidden_duplicate_ids.is_empty() {
                    ui.small(format!("{} duplicates hidden", self.hidden_duplicate_ids.len()))
                        .on_hover_text("Steam → Xbox → Epic → GOG. Show every entry from Settings → General; all records are preserved.");
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new(RichText::new("+ Add game").strong().color(ui.visuals().selection.stroke.color)).min_size(Vec2::new(100., 32.))).clicked() {
                        self.send(Command::PickExecutable(None));
                    }
                    if ui.add(egui::Button::new("Stats").min_size(Vec2::new(76., 32.))).on_hover_text("View library analytics, backlog hours and storefront breakdown").clicked() {
                        self.surface = Surface::Stats;
                    }
                    if ui.add(egui::Button::new("Scan Steam").min_size(Vec2::new(92., 32.))).clicked() {
                        self.send(Command::Scan(Source::Steam));
                    }
                });
            });
            ui.add_space(10.);
            ui.horizontal_wrapped(|ui| {
                let (search_icon, _) =
                    ui.allocate_exact_size(Vec2::splat(19.), egui::Sense::hover());
                icons::paint(
                    ui,
                    icons::Icon::Search,
                    search_icon,
                    ui.visuals().weak_text_color(),
                );
                let search_width = (ui.available_width() - 360.).clamp(140., 360.);
                let search = ui.add(
                    egui::TextEdit::singleline(&mut self.query)
                        .hint_text("Search titles and tags…   Ctrl+F")
                        .desired_width(search_width),
                );
                if ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::F)) {
                    search.request_focus();
                }
                if !self.query.is_empty() && ui.small_button("Clear").on_hover_text("Clear search query").clicked() {
                    self.query.clear();
                    self.refilter();
                }
                let mut changed = search.changed();
                let is_filter_active = self.library_filters.is_active();
                let filter_label = if is_filter_active { "Filters (Active)" } else { "Filters" };
                if ui.selectable_label(self.library_filter_open || is_filter_active, filter_label).clicked() {
                    self.library_filter_open = !self.library_filter_open;
                }
                if ui.selectable_label(self.preset == Preset::Installed, "Installed").clicked() {
                    self.preset = if self.preset == Preset::Installed { Preset::All } else { Preset::Installed };
                    changed = true;
                }
                if ui.selectable_label(self.preset == Preset::Favorites, "Favorites").clicked() {
                    self.preset = if self.preset == Preset::Favorites { Preset::All } else { Preset::Favorites };
                    changed = true;
                }
                changed |= ui.checkbox(&mut self.sort_recent, "Recent first").changed();
                if icons::button(ui, icons::Icon::Grid, "", self.settings.grid)
                    .on_hover_text("Cover grid view")
                    .clicked()
                {
                    self.set_library_view(true);
                }
                if icons::button(ui, icons::Icon::List, "", !self.settings.grid)
                    .on_hover_text("Details list view")
                    .clicked()
                {
                    self.set_library_view(false);
                }
                if changed {
                    self.library_scroll_offset = 0.0;
                    self.refilter();
                }
            });
            if self.library_filter_open || self.library_filters.is_active() {
                ui.add_space(6.);
                egui::Frame::group(ui.style())
                    .corner_radius(8)
                    .inner_margin(10)
                    .fill(ui.visuals().faint_bg_color)
                    .show(ui, |ui| {
                        self.library_filter_bar(ui);
                    });
            }
            ui.add_space(10.);
            if !self.loaded {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Opening the local library…");
                });
                return;
            }
            if self.data.games.is_empty() {
                ui.add_space(20.);
                ui.vertical_centered(|ui| {
                    ui.heading("Your collection starts here");
                    ui.label("Add an executable or scan an installed game library.");
                    ui.label(RichText::new("No account or network connection required.").weak());
                    ui.add_space(16.);
                    if ui.button("Choose a Windows executable").clicked() {
                        self.send(Command::PickExecutable(None));
                    }
                    if ui.button("Discover Steam games").clicked() {
                        self.send(Command::Scan(Source::Steam));
                    }
                });
                return;
            }
            if self.filtered.is_empty() {
                ui.label("No games match this view.");
                return;
            }
            if self.settings.grid {
                let columns = ((ui.available_width() + 10.) / 216.).floor().max(1.) as usize;
                self.card_width = (ui.available_width()
                    - ui.spacing().item_spacing.x * (columns.saturating_sub(1)) as f32)
                    / columns as f32;
                let row_height = (self.card_width - 16.) * 1.5 + 120.;
                let rows = self.filtered.len().div_ceil(columns);
                let mut scroll = egui::ScrollArea::vertical().id_salt("library-grid");
                if self.smoke_scroll {
                    let t = self.started.elapsed().as_secs_f32();
                    let offset = if t < 2.5 {
                        t * 600.
                    } else if t < 4.5 {
                        1500. + (t - 2.5) * 2400.
                    } else {
                        (6300. - (t - 4.5) * 2520.).max(0.)
                    };
                    scroll = scroll.vertical_scroll_offset(offset);
                } else if self.restore_library_scroll {
                    scroll = scroll.vertical_scroll_offset(self.library_scroll_offset);
                    self.restore_library_scroll = false;
                }
                let output = scroll.show_rows(ui, row_height, rows, |ui, range| {
                    if let Some(first) = range.clone().next()
                        && first != self.last_scroll_row
                    {
                        self.scroll_direction_down = first >= self.last_scroll_row;
                        self.last_scroll_row = first;
                    }
                    let visible_cards = range.len().saturating_mul(columns);
                    if visible_cards > self.perf.visible_cards_max {
                        self.perf.visible_cards_max = visible_cards;
                    }
                    for row in range.clone() {
                        ui.horizontal(|ui| {
                            for col in 0..columns {
                                let index = row * columns + col;
                                if let Some(&game_index) = self.filtered.get(index) {
                                    self.card(ui, game_index);
                                }
                            }
                        });
                    }
                    let prefetch_rows = if self.scroll_direction_down {
                        [
                            range.end,
                            range.end.saturating_add(1),
                            range.start.saturating_sub(1),
                        ]
                    } else {
                        [
                            range.start.saturating_sub(1),
                            range.start.saturating_sub(2),
                            range.end,
                        ]
                    };
                    for pf_row in prefetch_rows {
                        if pf_row < rows && !range.contains(&pf_row) {
                            for col in 0..columns {
                                if let Some(&game_index) = self.filtered.get(pf_row * columns + col)
                                {
                                    let thumb = self
                                        .card_meta
                                        .get(game_index)
                                        .and_then(|m| m.thumbnail.clone());
                                    let _ = self.thumbnail_with_priority(thumb.as_ref(), 1);
                                }
                            }
                        }
                    }
                });
                self.library_scroll_offset = output.state.clamped_offset().y;
            } else {
                let mut scroll = egui::ScrollArea::vertical().id_salt("library-list");
                if self.restore_library_scroll {
                    scroll = scroll.vertical_scroll_offset(self.library_scroll_offset);
                    self.restore_library_scroll = false;
                }
                let output = scroll.show_rows(ui, 64., self.filtered.len(), |ui, range| {
                    for row in range {
                        if let Some(&index) = self.filtered.get(row) {
                            self.list_row(ui, index);
                        }
                    }
                });
                self.library_scroll_offset = output.state.clamped_offset().y;
            }
        });
    }
    fn card(&mut self, ui: &mut egui::Ui, index: usize) {
        let Some(thumb_path) = self.card_meta.get(index).map(|m| m.thumbnail.clone()) else {
            return;
        };
        let texture = self.thumbnail(thumb_path.as_ref());
        let Some(meta) = self.card_meta.get(index) else {
            return;
        };
        let selected = self.selected.as_deref() == Some(meta.id.as_str());
        let mut open_details = false;
        let mut launch = false;
        let mut toggle_fav = false;
        let mut search_art = false;
        let tag_selected = self.tag_selection.contains(&meta.id);
        let mut toggle_tag = false;
        let cover_size = Vec2::new(self.card_width - 16., (self.card_width - 16.) * 1.5);
        let (card_rect, card_response) = ui.allocate_exact_size(
            Vec2::new(self.card_width, cover_size.y + 120.),
            egui::Sense::hover(),
        );
        ui.painter().rect_filled(
            card_rect,
            10,
            if tag_selected || selected {
                ui.visuals().selection.bg_fill
            } else {
                ui.visuals().faint_bg_color
            },
        );
        let is_gamepad_focused = self.gamepad_active && self.gamepad_focus_index == Some(index);
        if is_gamepad_focused {
            ui.scroll_to_rect(card_rect, Some(egui::Align::Center));
            ui.painter().rect_stroke(
                card_rect.expand(3.),
                12,
                egui::Stroke::new(3.0, ui.visuals().selection.stroke.color),
                egui::StrokeKind::Outside,
            );
        } else if tag_selected || selected || card_response.hovered() {
            ui.painter().rect_stroke(
                card_rect,
                10,
                egui::Stroke::new(
                    if tag_selected || selected { 1.5 } else { 1. },
                    if tag_selected || selected {
                        ui.visuals().selection.stroke.color
                    } else {
                        ui.visuals().widgets.noninteractive.bg_stroke.color
                    },
                ),
                egui::StrokeKind::Inside,
            );
        }
        let cover = egui::Rect::from_min_size(card_rect.min + Vec2::splat(8.), cover_size);
        ui.painter()
            .rect_filled(cover, 4, Color32::from_rgb(35, 40, 47));
        if let Some(texture) = texture {
            self.paint_cover(ui, texture, cover);
        } else {
            ui.painter().text(
                cover.center(),
                egui::Align2::CENTER_CENTER,
                &meta.initials,
                egui::FontId::proportional(34.),
                Color32::from_rgb(115, 123, 130),
            );
        }
        let response = ui.interact(
            cover,
            ui.make_persistent_id(("game-cover", &meta.id)),
            egui::Sense::click(),
        );
        if self.tag_selection_mode {
            let mut checked = tag_selected;
            let checkbox_rect = egui::Rect::from_min_size(
                cover.right_top() + egui::vec2(-30., 6.),
                Vec2::splat(24.),
            );
            ui.painter()
                .rect_filled(checkbox_rect.expand(3.), 5, Color32::from_black_alpha(210));
            if ui
                .place(checkbox_rect, egui::Checkbox::without_text(&mut checked))
                .on_hover_text(format!("Select {} for tagging", meta.title))
                .changed()
            {
                toggle_tag = true;
            }
            if response.clicked() {
                toggle_tag = true;
            }
        } else if response.double_clicked() {
            launch = true;
        } else if response.clicked() {
            open_details = true;
        }
        response.context_menu(|ui| {
            if ui.button("Open details").clicked() {
                open_details = true;
                ui.close();
            }
            if meta.has_launch_profile && ui.button("Launch preferred copy").clicked() {
                launch = true;
                ui.close();
            }
            if ui
                .button(if meta.favorite {
                    "Remove favorite"
                } else {
                    "Favorite"
                })
                .clicked()
            {
                toggle_fav = true;
                ui.close();
            }
            if ui.button("Search artwork").clicked() {
                search_art = true;
                ui.close();
            }
        });
        let title_rect = egui::Rect::from_min_size(
            cover.left_bottom() + egui::vec2(0., 8.),
            egui::vec2(cover.width(), 24.),
        );
        if ui
            .place(
                title_rect,
                egui::Label::new(
                    RichText::new(&meta.title).font(egui::TextStyle::Button.resolve(ui.style())),
                )
                .truncate()
                .sense(egui::Sense::click()),
            )
            .on_hover_text(&meta.title)
            .clicked()
        {
            if self.tag_selection_mode {
                toggle_tag = true;
            } else {
                open_details = true;
            }
        }
        let is_installed = meta.installed_for(self.library_filters.source());
        if is_installed {
            ui.painter().text(
                cover.left_bottom() + egui::vec2(0., 54.),
                egui::Align2::LEFT_CENTER,
                "Installed",
                egui::FontId::proportional(13.),
                Color32::from_rgb(133, 185, 153),
            );
        } else {
            let center = cover.left_bottom() + egui::vec2(7., 54.);
            branding::paint_slashed_controller(
                ui.painter(),
                center,
                14.,
                ui.visuals().weak_text_color(),
                Color32::from_rgb(235, 95, 80),
            );
            ui.painter().text(
                cover.left_bottom() + egui::vec2(18., 54.),
                egui::Align2::LEFT_CENTER,
                "Not installed",
                egui::FontId::proportional(13.),
                ui.visuals().weak_text_color(),
            );
        }
        let heart_rect = egui::Rect::from_min_size(
            cover.right_bottom() + egui::vec2(-36., 36.),
            Vec2::splat(36.),
        );
        let mut heart_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(heart_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        if favorite_button(&mut heart_ui, meta.favorite).clicked() {
            toggle_fav = true;
        }
        let logos = egui::Rect::from_min_size(
            cover.left_bottom() + egui::vec2(0., 80.),
            egui::vec2(cover.width(), 24.),
        );
        let mut logos_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(logos)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        logos_ui.set_clip_rect(logos_ui.clip_rect().intersect(logos));
        let capacity = ((logos.width() + 8.) / 32.).floor() as usize;
        let shown = if meta.source_marks.len() > capacity {
            capacity.saturating_sub(1)
        } else {
            meta.source_marks.len()
        };
        for (source, label) in meta.source_marks.iter().take(shown) {
            branding::source_logo(&mut logos_ui, *source, 24.).on_hover_text(label);
        }
        if shown < meta.source_marks.len() {
            logos_ui
                .small(format!("+{}", meta.source_marks.len() - shown))
                .on_hover_text(
                    meta.source_marks
                        .iter()
                        .skip(shown)
                        .map(|(_, label)| label.as_str())
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
        }
        if toggle_tag {
            let id = meta.id.clone();
            if !self.tag_selection.remove(&id) {
                self.tag_selection.insert(id);
            }
        }
        if launch {
            if let Some(game) = self.data.games.get(index).cloned() {
                self.launch_game(&game);
            }
        } else if open_details {
            let id = self.card_meta[index].id.clone();
            self.open_game_details(id);
        }
        if toggle_fav {
            let id = self.card_meta[index].id.clone();
            let fav = self.card_meta[index].favorite;
            self.toggle_favorite(&id, fav);
        }
        if search_art {
            let id = self.card_meta[index].id.clone();
            self.send(Command::Search {
                game: id,
                provider: "steamgriddb".into(),
                kind: ArtworkKind::Grid,
            });
        }
    }
    fn list_row(&mut self, ui: &mut egui::Ui, index: usize) {
        let Some(meta) = self.card_meta.get(index).cloned() else {
            return;
        };
        let texture = self.thumbnail(meta.thumbnail.as_ref());
        let mut open = false;
        let mut launch = false;
        let mut favorite = false;
        let mut tag_checked = self.tag_selection.contains(&meta.id);
        let mut toggle_tag = false;
        let available = ui.available_width();
        let selected = self.selected.as_deref() == Some(&meta.id);
        egui::Frame::new()
            .fill(if selected {
                ui.visuals().selection.bg_fill
            } else if index.is_multiple_of(2) {
                ui.visuals().faint_bg_color
            } else {
                Color32::TRANSPARENT
            })
            .inner_margin(4)
            .show(ui, |ui| {
                ui.set_min_size(Vec2::new((available - 8.).max(0.), 56.));
                ui.horizontal(|ui| {
                    if self.tag_selection_mode {
                        toggle_tag = ui
                            .checkbox(&mut tag_checked, "")
                            .on_hover_text(format!("Select {} for tagging", meta.title))
                            .changed();
                    }
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::new(34., 50.), egui::Sense::click());
                    if let Some(texture) = texture {
                        self.paint_texture(ui, texture, rect);
                    } else {
                        ui.painter()
                            .rect_filled(rect, 3, ui.visuals().extreme_bg_color);
                    }
                    open |= response.clicked();
                    let response = ui.add_sized(
                        [((available - 80.) * 0.48).max(90.), 50.],
                        egui::Button::new(RichText::new(&meta.title).strong())
                            .frame(false)
                            .truncate(),
                    );
                    launch |= response.double_clicked();
                    open |= response.clicked();
                    ui.allocate_ui(Vec2::new(((available - 80.) * 0.25).max(60.), 50.), |ui| {
                        ui.horizontal(|ui| {
                            for (source, label) in &meta.source_marks {
                                branding::source_logo(ui, *source, 24.).on_hover_text(label);
                            }
                        });
                        if meta.installed_for(self.library_filters.source()) {
                            ui.colored_label(Color32::from_rgb(133, 185, 153), "Installed");
                        } else {
                            ui.horizontal(|ui| {
                                let (rect, _) = ui.allocate_exact_size(
                                    egui::vec2(14., 14.),
                                    egui::Sense::hover(),
                                );
                                branding::paint_slashed_controller(
                                    ui.painter(),
                                    rect.center(),
                                    13.,
                                    ui.visuals().weak_text_color(),
                                    Color32::from_rgb(235, 95, 80),
                                );
                                ui.weak("Not installed");
                            });
                        }
                    });
                    if available > 650. {
                        let game = &self.data.games[index];
                        ui.allocate_ui(Vec2::new((available - 80.) * 0.16, 50.), |ui| {
                            ui.small(format!("{} h played", game.observed_seconds / 3600));
                            if let Some(hltb) = game
                                .completion_times
                                .iter()
                                .find(|t| t.style == CompletionStyle::MainStory)
                            {
                                ui.weak(format!("~{:.1}h story", hltb.hours()));
                            } else {
                                ui.weak(
                                    game.metadata
                                        .get("user_rating")
                                        .map(|v| format!("My rating {v}/10"))
                                        .unwrap_or_else(|| "Unrated".into()),
                                );
                            }
                        });
                    }
                    favorite = favorite_button(ui, meta.favorite).clicked();
                });
            });
        if self.tag_selection_mode {
            toggle_tag |= open || launch;
            open = false;
            launch = false;
        }
        if toggle_tag && !self.tag_selection.remove(&meta.id) {
            self.tag_selection.insert(meta.id.clone());
        }
        if launch {
            if let Some(game) = self.data.games.get(index).cloned() {
                self.launch_game(&game);
            }
        } else if open {
            self.open_game_details(meta.id.clone());
        }
        if favorite {
            self.toggle_favorite(&meta.id, meta.favorite);
        }
    }
    fn launch_game(&mut self, game: &Game) {
        if let Some(profile) = game
            .profiles
            .iter()
            .find(|p| p.preferred)
            .or_else(|| game.profiles.first())
            .filter(|p| self.can_launch(game, p))
        {
            self.send(Command::Launch {
                game: game.id.clone(),
                profile: profile.id.clone(),
            });
        } else {
            self.error = Some("No launch target. Add a custom executable in game details.".into());
        }
    }
    fn game_management(&mut self, ui: &mut egui::Ui, game: &Game) {
        library_tools::accordion("Copies & identity").show(ui, |ui| {
            for record in &game.records {
                ui.horizontal_wrapped(|ui| {
                    branding::source_badge(ui, record.source);
                    ui.small(&record.source_id);
                    if game.records.len() > 1 && ui.small_button("Split this copy").clicked() {
                        self.send(Command::Split(record.id.clone()));
                    }
                });
            }
        });
        self.personal_rating(ui, game);
        self.game_completion(ui, game);
        egui::Frame::group(ui.style())
            .corner_radius(12)
            .inner_margin(16)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Launch options").heading().size(18.));
                ui.label(
                    RichText::new(format!(
                        "BOHCA observed: {} min · store-reported playtime is shown separately",
                        game.observed_seconds / 60
                    ))
                    .small()
                    .weak(),
                );
                ui.label(
                    RichText::new("Store URI launches hand off to the store client and have untracked playtime.")
                        .small()
                        .weak(),
                );
                ui.add_space(6.);
                if game.profiles.is_empty() {
                    ui.label(
                        RichText::new("No launch profiles registered yet for this entry.")
                            .small()
                            .weak(),
                    );
                }
                for profile in &game.profiles {
                    ui.horizontal(|ui| {
                        if ui.radio(profile.preferred, &profile.label).clicked() {
                            self.send(Command::Prefer {
                                game: game.id.clone(),
                                profile: profile.id.clone(),
                            });
                        }
                        if self.can_launch(game,profile) && ui.small_button("Launch").clicked() {
                            self.send(Command::Launch {
                                game: game.id.clone(),
                                profile: profile.id.clone(),
                            });
                        }
                    });
                    ui.label(
                        RichText::new(format!("{:?}", profile.target))
                            .small()
                            .weak(),
                    );
                }
                ui.add_space(6.);
                if ui.button("Add / repair executable profile").clicked() {
                    self.send(Command::PickExecutable(Some(game.id.clone())));
                }
            });
        ui.add_space(14.);
        egui::Frame::group(ui.style())
            .corner_radius(12)
            .inner_margin(16)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Metadata & artwork").heading().size(18.));
                ui.add_space(6.);
                ui.horizontal(|ui| {
                    ui.label("Artwork kind:");
                    egui::ComboBox::from_id_salt("artwork-kind")
                        .selected_text(self.asset_kind.key())
                        .show_ui(ui, |ui| {
                            for kind in ArtworkKind::ALL {
                                ui.selectable_value(&mut self.asset_kind, kind, kind.key());
                            }
                        });
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Upload local file:");
                    for kind in ArtworkKind::ALL {
                        let label = match kind {
                            ArtworkKind::Grid => "Cover",
                            ArtworkKind::Hero => "Background",
                            ArtworkKind::Logo => "Logo",
                            ArtworkKind::Icon => "Icon",
                        };
                        if ui
                            .small_button(format!("Upload {label}…"))
                            .on_hover_text(format!("Choose local image for {} and lock it", kind.key()))
                            .clicked()
                        {
                            self.asset_kind = kind;
                            self.send(Command::UploadArtwork {
                                game: game.id.clone(),
                                kind,
                            });
                        }
                    }
                });
                ui.add_space(4.);
                if let Some(asset) = game.assets.iter().find(|a| a.kind == self.asset_kind) {
                    if asset.locked {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new("User-selected artwork (locked)")
                                    .small()
                                    .color(ui.visuals().selection.stroke.color),
                            );
                            if ui.small_button("Allow automatic artwork updates").clicked() {
                                self.send(Command::UnlockArtwork {
                                    game: game.id.clone(),
                                    kind: self.asset_kind,
                                });
                            }
                        });
                    }
                    let (width, height) = self.asset_kind.thumbnail_size();
                    let w = ui.available_width().min(288.);
                    let h = (w * height as f32 / width as f32).min(220.);
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover());
                    if let Some(texture) = self.thumbnail(Some(&asset.thumbnail)) {
                        self.paint_texture(ui, texture, rect);
                    }
                } else {
                    ui.label(
                        RichText::new(format!("No {} artwork cached yet.", self.asset_kind.key()))
                            .small()
                            .weak(),
                    );
                }
                ui.add_space(6.);
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Upload local image…").on_hover_text("Choose a local PNG/JPG/WEBP file to set as artwork and lock it against automatic overwrites").clicked() {
                        self.send(Command::UploadArtwork {
                            game: game.id.clone(),
                            kind: self.asset_kind,
                        });
                    }
                    if ui.button("Choose artwork").clicked() {
                        self.send(Command::Search {
                            game: game.id.clone(),
                            provider: "steamgriddb".into(),
                            kind: self.asset_kind,
                        });
                    }
                    if ui.button("Queue artwork").clicked() {
                        self.send(Command::Enqueue {
                            game: game.id.clone(),
                            provider: "steamgriddb".into(),
                            kind: self.asset_kind,
                        });
                    }
                    if ui
                        .button("Restore provider artwork")
                        .on_hover_text("Unlock this artwork kind and download it again")
                        .clicked()
                    {
                        self.send(Command::UnlockArtwork {
                            game: game.id.clone(),
                            kind: self.asset_kind,
                        });
                        self.send(Command::Enqueue {
                            game: game.id.clone(),
                            provider: "steamgriddb".into(),
                            kind: self.asset_kind,
                        });
                    }
                    if ui.button("Match IGDB").clicked() {
                        self.send(Command::Search {
                            game: game.id.clone(),
                            provider: "igdb".into(),
                            kind: ArtworkKind::Grid,
                        });
                    }
                });
                ui.add_space(6.);
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button("Edit structured metadata").clicked() {
                        let values = METADATA_FIELDS
                            .into_iter()
                            .filter(|key| *key != "user_rating")
                            .map(|key| {
                                (
                                    key.into(),
                                    game.metadata.get(key).cloned().unwrap_or_default(),
                                )
                            })
                            .collect();
                        self.metadata_editor = Some((game.id.clone(), values));
                    }
                    if !game.metadata_locked.is_empty()
                        && ui.small_button("Use provider fields").clicked()
                    {
                        self.send(Command::MetadataOverrides {
                            game: game.id.clone(),
                            values: None,
                        });
                    }
                    if ui.small_button("Cancel this game's tasks").clicked() {
                        self.send(Command::CancelGame(game.id.clone()));
                    }
                    if ui.small_button("Resume cancelled tasks").clicked() {
                        self.send(Command::ResumeJobs(Some(game.id.clone())));
                    }
                });
            });
        ui.add_space(14.);
        egui::Frame::group(ui.style())
            .corner_radius(12)
            .inner_margin(16)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new("Personal collection & overrides")
                        .heading()
                        .size(18.),
                );
                ui.add_space(6.);
                ui.label("Title override");
                ui.text_edit_singleline(&mut self.title_edit);
                if game.title_locked && ui.small_button("Unlock title").clicked() {
                    self.send(Command::UnlockTitle(game.id.clone()));
                }
                ui.add_space(4.);
                ui.label("Tags (comma separated)");
                ui.text_edit_singleline(&mut self.tags_edit);
                if ui.small_button("Save tags only").clicked() {
                    self.send(Command::SetTags {
                        game: game.id.clone(),
                        tags: self
                            .tags_edit
                            .split(',')
                            .map(str::trim)
                            .filter(|t| !t.is_empty())
                            .map(str::to_owned)
                            .collect(),
                    });
                }
                ui.add_space(4.);
                ui.label("Description override");
                ui.add(
                    egui::TextEdit::multiline(&mut self.description_edit)
                        .desired_rows(4)
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(6.);
                if ui.button("Save & lock fields").clicked() {
                    self.send(Command::SaveDetails {
                        game: game.id.clone(),
                        title: self.title_edit.clone(),
                        description: self.description_edit.clone(),
                        tags: self
                            .tags_edit
                            .split(',')
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned)
                            .collect(),
                    });
                }
                ui.add_space(8.);
                ui.separator();
                ui.add_space(6.);
                if ui
                    .small_button("Hide from library (keep files & history)")
                    .clicked()
                {
                    self.send(Command::Hide(game.id.clone()));
                    self.selected = None;
                    self.close_game_details();
                }
                ui.add_space(4.);
                library_tools::accordion("Merge another canonical game").show(ui, |ui| {
                    egui::ComboBox::from_id_salt("merge-target")
                        .selected_text(
                            self.data
                                .games
                                .iter()
                                .find(|g| g.id == self.merge_target)
                                .map(|g| g.title.as_str())
                                .unwrap_or("Choose a game"),
                        )
                        .show_ui(ui, |ui| {
                            for other in &self.data.games {
                                if other.id != game.id {
                                    ui.selectable_value(
                                        &mut self.merge_target,
                                        other.id.clone(),
                                        &other.title,
                                    );
                                }
                            }
                        });
                    ui.checkbox(
                        &mut self.merge_confirm,
                        "I verified these are the same game / edition",
                    );
                    if ui
                        .add_enabled(
                            self.merge_confirm && !self.merge_target.is_empty(),
                            egui::Button::new("Merge into this game"),
                        )
                        .clicked()
                    {
                        self.send(Command::Merge {
                            into: game.id.clone(),
                            other: self.merge_target.clone(),
                        });
                        self.merge_confirm = false;
                    }
                });
            });
    }
    fn game_overview(&mut self, ui: &mut egui::Ui, game: &Game) {
        let total_seconds = game.observed_seconds.max(
            game.records
                .iter()
                .filter_map(|r| r.imported_playtime_seconds)
                .sum(),
        );
        if total_seconds > 0 || game.last_played.is_some() {
            ui.horizontal(|ui| {
                if total_seconds > 0 {
                    let hours = total_seconds as f64 / 3600.0;
                    ui.label(RichText::new(format!("Playtime: {:.1} hrs", hours)).strong());
                }
                if let Some(ts) = game.last_played {
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::SystemTime::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs() as i64;
                    let diff = (now - ts).max(0);
                    let rel = if diff < 3600 {
                        "Just now".to_string()
                    } else if diff < 86400 {
                        format!("{}h ago", diff / 3600)
                    } else {
                        format!("{}d ago", diff / 86400)
                    };
                    ui.label(RichText::new(format!("· Last played: {}", rel)).weak());
                }
            });
            ui.add_space(8.);
        }
        let metadata_rows: Vec<(&str, &str, String)> = [
            ("Release date", "release_date"),
            ("Genres", "genres"),
            ("Developer", "developers"),
            ("Publisher", "publishers"),
            ("Platforms", "platforms"),
            ("Rating", "rating"),
        ]
        .into_iter()
        .filter_map(|(label, key)| {
            let val = game.metadata.get(key)?.trim();
            (!val.is_empty()).then(|| (label, key, val.to_owned()))
        })
        .collect();

        for (label, key, value) in &metadata_rows {
            ui.label(RichText::new(*label).small().weak());
            ui.horizontal_wrapped(|ui| {
                ui.label(value);
                if game.metadata_locked.iter().any(|k| k == *key) {
                    ui.small("Locked");
                }
            });
            ui.add_space(4.);
        }
        if metadata_rows.is_empty() {
            ui.add_space(4.);
            ui.label(
                RichText::new("More game facts can be added from Edit game.")
                    .small()
                    .weak(),
            );
        }
        if !self.details_edit_open {
            return;
        }
        ui.add_space(8.);
        ui.horizontal_wrapped(|ui| {
            if ui.small_button("Find missing artwork").clicked() {
                self.send(Command::Enqueue {
                    game: game.id.clone(),
                    provider: "steamgriddb".into(),
                    kind: self.asset_kind,
                });
            }
            if ui.small_button("Refresh IGDB information").clicked() {
                self.send(Command::Enqueue {
                    game: game.id.clone(),
                    provider: "igdb".into(),
                    kind: ArtworkKind::Grid,
                });
            }
            if ui.small_button("Inspect / correct IGDB match").clicked() {
                self.send(Command::Search {
                    game: game.id.clone(),
                    provider: "igdb".into(),
                    kind: ArtworkKind::Grid,
                });
            }
        });
    }
    fn game_completion(&mut self, ui: &mut egui::Ui, game: &Game) {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("HowLongToBeat").heading().size(18.));
            ui.label(
                RichText::new("Community completion estimates")
                    .small()
                    .weak(),
            );
        });
        ui.add_space(8.);
        let available_width = ui.available_width();
        let columns = if available_width >= 640. {
            4
        } else if available_width >= 270. {
            2
        } else {
            1
        };
        let card_width = (available_width - (columns - 1) as f32 * 10.) / columns as f32;
        for styles in CompletionStyle::ALL.chunks(columns) {
            ui.horizontal_top(|ui| {
                for &style in styles {
                    let maybe_time = game.completion_times.iter().find(|t| t.style == style);
                    let card = egui::Frame::new()
                        .corner_radius(8)
                        .inner_margin(12)
                        .fill(ui.visuals().extreme_bg_color)
                        .show(ui, |ui| {
                            ui.set_width((card_width - 24.).max(40.));
                            ui.set_min_height(64.);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(style.label()).small().weak());
                                ui.add_space(4.);
                                if let Some(time) = maybe_time {
                                    ui.label(
                                        RichText::new(format!("{:.1} h", time.hours()))
                                            .font(egui::FontId::new(
                                                26.,
                                                egui::FontFamily::Name("BOHCA Strong".into()),
                                            ))
                                            .color(ui.visuals().selection.stroke.color),
                                    );
                                    if self.details_edit_open && ui.small_button("Clear").clicked()
                                    {
                                        self.send(Command::ClearCompletion {
                                            game: game.id.clone(),
                                            style,
                                        });
                                    }
                                } else {
                                    ui.label(RichText::new("—").size(26.).weak());
                                }
                            });
                        });
                    card.response.on_hover_text(
                        maybe_time.map_or("No community estimate available yet", |time| {
                            time.origin_label()
                        }),
                    );
                }
            });
        }
        ui.add_space(10.);
        if game.completion_times.is_empty() && self.settings.automatic_hltb {
            ui.weak(if self.settings.jobs_paused {
                "Automatic lookup is enabled. Resume downloads to fetch estimates."
            } else if self.settings.offline {
                "Estimates will download automatically when you go online."
            } else {
                "Completion estimates download automatically in the background."
            });
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(!self.settings.offline, egui::Button::new("Check now"))
                .clicked()
            {
                self.send(Command::QueueMissing {
                    games: vec![game.id.clone()],
                    kinds: vec![],
                    information: false,
                    hltb: true,
                });
            }
            if ui
                .add_enabled(!self.settings.offline, egui::Button::new("Change match"))
                .on_hover_text("Search and select completion times in-app from HowLongToBeat")
                .clicked()
            {
                self.search_completion(game);
            }
            for style in CompletionStyle::ALL {
                if self.details_edit_open
                    && ui.small_button(format!("Set {}", style.label())).clicked()
                {
                    self.completion_edit = Some((game.id.clone(), style, String::new()));
                }
            }
        });
    }
    fn health(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().frame(branding::page_frame(ui)).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Library Health & Diagnostics").heading().size(22.));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new("Retry failed downloads").min_size(Vec2::new(140., 32.))).clicked() {
                        self.send(Command::RetryFailed);
                    }
                    if ui
                        .add_enabled(
                            !self.settings.offline,
                            egui::Button::new(RichText::new("Fill missing metadata").strong().color(ui.visuals().selection.stroke.color))
                                .min_size(Vec2::new(140., 32.)),
                        )
                        .clicked()
                    {
                        self.fill_missing(self.data.games.iter().map(|g| g.id.clone()).collect(), true);
                    }
                    if icons::button(ui, icons::Icon::Refresh, "Recheck", false).clicked() {
                        self.failed_images.clear();
                        self.send(Command::Reload);
                        self.send(Command::CheckConnections(None));
                    }
                });
            });
            ui.label(RichText::new("Automated health checks, metadata gap detection, and cross-store duplicate reviews.").weak());
            ui.add_space(8.);
            egui::ScrollArea::vertical()
                .id_salt("health-sections")
                .show(ui, |ui| {
                    self.storage_diagnostics(ui);
                    library_tools::accordion("Connections")
                        .id_salt("health-connections")
                        .show(ui, |ui| self.connection_overview(ui, true));
                    ui.label(format!(
                        "{} findings · based on your actual library",
                        self.data.findings.len()
                    ));
                    if ui
                        .button("Review cross-store identity suggestions")
                        .clicked()
                    {
                        self.identity_open = !self.identity_open;
                    }
                    if self.identity_open {
                        self.identity_review(ui);
                    }
                    let mut groups = std::collections::BTreeMap::<String, Vec<usize>>::new();
                    for (index, finding) in self.data.findings.iter().enumerate() {
                        groups
                            .entry(finding.category.clone())
                            .or_default()
                            .push(index);
                    }
                    if groups.is_empty() {
                        ui.weak("No current findings.");
                    }
                    for (category, indices) in groups {
                        library_tools::accordion(format!(
                            "{} · {}",
                            if category == "artwork" {
                                "Missing artwork"
                            } else {
                                &category
                            },
                            indices.len()
                        ))
                        .id_salt(("health-category", &category))
                        .default_open(false)
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt(("health-rows", &category))
                                .max_height(460.)
                                .show_rows(ui, 116., indices.len(), |ui, range| {
                                    for i in range {
                                        let finding = self.data.findings[indices[i]].clone();
                                        ui.allocate_ui(
                                            Vec2::new(ui.available_width(), 116.),
                                            |ui| {
                                                egui::Frame::group(ui.style()).show(ui, |ui| {
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            RichText::new(&finding.category)
                                                                .color(ui.visuals().selection.stroke.color),
                                                        );
                                                        ui.label(&finding.severity);
                                                        if let Some(id) = &finding.game_id
                                                            && let Some(game) = self
                                                                .data
                                                                .games
                                                                .iter()
                                                                .find(|g| &g.id == id)
                                                        {
                                                            ui.add_sized(
                                                                [ui.available_width(), 18.],
                                                                egui::Label::new(&game.title)
                                                                    .truncate(),
                                                            );
                                                        }
                                                    });
                                                    ui.add_sized(
                                                        [ui.available_width(), 18.],
                                                        egui::Label::new(&finding.reason)
                                                            .truncate(),
                                                    )
                                                    .on_hover_text(&finding.reason);
                                                    if let Some(source) = &finding.source
                                                        && ui
                                                            .small_button("Inspect last changes")
                                                            .clicked()
                                                    {
                                                        if let Some(id) = self
                                                            .data
                                                            .history
                                                            .iter()
                                                            .find(|r| &r.source == source)
                                                            .map(|r| r.id)
                                                        {
                                                            self.select_sync(id);
                                                        }
                                                        self.surface = Surface::Sources;
                                                    }
                                                    if ui
                                                        .small_button(
                                                            if matches!(
                                                                finding.category.as_str(),
                                                                "artwork" | "metadata"
                                                            ) {
                                                                "Retry / Fill missing"
                                                            } else {
                                                                &finding.repair
                                                            },
                                                        )
                                                        .clicked()
                                                    {
                                                        if finding.category == "identity" {
                                                            self.identity_open = true;
                                                            return;
                                                        }
                                                        if let Some(id) = finding.game_id {
                                                            match finding.category.as_str() {
                                                                "artwork" | "metadata" => self
                                                                    .fill_missing(vec![id], true),
                                                                _ => {
                                                                    self.open_game_details(id);
                                                                }
                                                            }
                                                        } else if let Some(source) = finding.source
                                                            && let Ok(source) =
                                                                Source::parse(&source)
                                                        {
                                                            match (source, finding.repair.as_str())
                                                            {
                                                                (_, "Import updated snapshot") => {
                                                                    self.surface = Surface::Sources
                                                                }
                                                                (
                                                                    Source::Steam,
                                                                    "Retry account sync",
                                                                ) => self.send(Command::SteamOwned),
                                                                (
                                                                    Source::Amazon,
                                                                    "Retry cached library import",
                                                                ) => {
                                                                    self.send(Command::AmazonCached)
                                                                }
                                                                (
                                                                    Source::Itch,
                                                                    "Retry account sync",
                                                                ) => self.send(
                                                                    Command::ConnectAccount {
                                                                        source: Source::Itch,
                                                                        interactive: false,
                                                                    },
                                                                ),
                                                                _ => {
                                                                    self.send(Command::Scan(source))
                                                                }
                                                            }
                                                        }
                                                    }
                                                });
                                            },
                                        );
                                    }
                                });
                        });
                    }
                });
        });
    }
    fn settings(&mut self, ui: &mut egui::Ui) {
        self.settings_page(ui);
    }
    fn dialogs(&mut self, ctx: &egui::Context) {
        if let Some((game, mut values)) = self.metadata_editor.take() {
            let mut open = true;
            let mut save = false;
            egui::Window::new("Structured metadata overrides")
                .open(&mut open)
                .default_width(460.)
                .show(ctx, |ui| {
                    ui.label("Saving locks these fields against automatic provider updates.");
                    for (key, value) in &mut values {
                        ui.label(key.replace('_', " "));
                        ui.text_edit_singleline(value);
                    }
                    save = ui.button("Save & lock fields").clicked();
                });
            if save {
                self.send(Command::MetadataOverrides {
                    game,
                    values: Some(values),
                });
            } else if open {
                self.metadata_editor = Some((game, values));
            }
        }
        if let Some((game, style, mut hours)) = self.completion_edit.take() {
            let mut open = true;
            let mut save = false;
            egui::Window::new(format!("{} estimate", style.label()))
                .open(&mut open)
                .default_width(360.)
                .show(ctx, |ui| {
                    ui.label("Enter hours. This estimate is stored separately from BOHCA-tracked playtime and is never presented as own play data.");
                    ui.add(
                        egui::TextEdit::singleline(&mut hours)
                            .hint_text("e.g. 12.5")
                            .desired_width(160.),
                    );
                    save = ui.button("Save estimate").clicked();
                });
            if save {
                match hours.trim().parse::<f64>() {
                    Ok(value) if value.is_finite() && (0.0..=100_000.0).contains(&value) => {
                        self.send(Command::SetCompletion {
                            game,
                            style,
                            seconds: (value * 3600.0).round() as i64,
                            source: "manual".into(),
                            url: None,
                            confidence: "manual".into(),
                        });
                    }
                    _ => self.error = Some("Enter a valid number of hours".into()),
                }
            } else if open {
                self.completion_edit = Some((game, style, hours));
            }
        }
        if self.playnite_open {
            if let Some(preview) = self.playnite_preview.clone() {
                let mut open = true;
                let mut apply = false;
                egui::Window::new("Playnite library import")
                    .open(&mut open)
                    .default_width(520.)
                    .show(ctx, |ui| {
                        ui.label(format!("{} records found in the selected Playnite input.", preview.total));
                        ui.label(format!(
                            "{} new · {} linked to an existing store copy · {} already imported",
                            preview.new_games, preview.linked, preview.already_imported
                        ));
                        ui.label(format!(
                            "{} with playtime · {} with artwork · {} with custom executables",
                            preview.with_playtime, preview.with_artwork, preview.custom_executables
                        ));
                        for warning in preview.warnings.iter().take(5) {
                            ui.label(RichText::new(warning).small().weak());
                        }
                        ui.separator();
                        ui.label(RichText::new("Import options").strong());
                        ui.checkbox(&mut self.playnite_options.favorites, "Favorites (never removes existing)");
                        ui.checkbox(&mut self.playnite_options.playtime, "Imported playtime (only when empty)");
                        ui.checkbox(&mut self.playnite_options.last_played, "Last played (stored as untracked history)");
                        ui.checkbox(&mut self.playnite_options.artwork, "Copy cover, background and icon artwork");
                        ui.checkbox(&mut self.playnite_options.description, "Descriptions");
                        ui.checkbox(&mut self.playnite_options.tags, "Tags and categories");
                        ui.checkbox(&mut self.playnite_options.custom_executables, "Custom executables when none exist");
                        ui.checkbox(&mut self.playnite_options.hidden, "Hidden status");
                        ui.small("A recovery backup is created before applying. Existing canonical games, locks and history are never deleted.");
                        apply = ui
                            .add_enabled(preview.total > 0, egui::Button::new("Apply import"))
                            .clicked();
                    });
                if apply {
                    let options = self.playnite_options;
                    self.send(Command::ApplyPlaynite(options));
                    self.playnite_open = false;
                    self.playnite_preview = None;
                } else if !open {
                    self.playnite_open = false;
                    self.playnite_preview = None;
                }
            } else {
                self.playnite_open = false;
            }
        }
        if let Some(mut form) = self.manual.take() {
            let mut open = true;
            let mut submit = false;
            egui::Window::new(if form.editing.is_some() {
                "Custom launch profile"
            } else {
                "Add a game"
            })
            .open(&mut open)
            .resizable(true)
            .show(ctx, |ui| {
                ui.label("Title");
                ui.text_edit_singleline(&mut form.title);
                ui.label("Executable");
                ui.text_edit_singleline(&mut form.path);
                ui.label("Working directory");
                ui.text_edit_singleline(&mut form.working_dir);
                ui.label("Arguments: one argument per line (no shell expansion)");
                ui.add(egui::TextEdit::multiline(&mut form.args).desired_rows(3));
                if ui.button("Save").clicked() {
                    submit = true;
                }
            });
            if submit {
                let target = LaunchTarget::Executable {
                    path: form.path.into(),
                    args: form.args.lines().map(str::to_owned).collect(),
                    working_dir: (!form.working_dir.trim().is_empty())
                        .then(|| PathBuf::from(form.working_dir)),
                };
                if let Some(game) = form.editing {
                    self.send(Command::Profile { game, target });
                } else {
                    self.send(Command::AddManual {
                        title: form.title,
                        target,
                    });
                }
            } else if open {
                self.manual = Some(form);
            }
        }
        if let Some((game, provider, kind, matches)) = self.matches.take() {
            let mut open = true;
            let mut chosen = None;
            egui::Window::new(format!("Confirm {provider} identity")).open(&mut open).default_width(520.).show(ctx,|ui|{
            ui.label("Verify the exact game and edition. A name match is never accepted silently.");if matches.is_empty(){ui.label("No matches returned.");}egui::ScrollArea::vertical().max_height(420.).show(ui,|ui|{for candidate in &matches{if ui.button(format!("{} · #{}",candidate.title,candidate.id)).clicked(){chosen=Some(candidate.id);}}});
        });
            if let Some(id) = chosen {
                self.send(Command::ApproveMatch {
                    game,
                    provider,
                    id,
                    kind,
                });
            } else if open {
                self.matches = Some((game, provider, kind, matches));
            }
        }
        if let Some((game, kind, choices)) = self.artwork.take() {
            let mut open = true;
            let mut chosen = None;
            egui::Window::new("Choose SteamGridDB artwork")
                .open(&mut open)
                .default_width(600.)
                .show(ctx, |ui| {
                    ui.label("Choose the grid artwork for your library.");
                    if choices.is_empty() {
                        ui.label("No static portrait grids available.");
                    }
                    egui::ScrollArea::vertical().max_height(480.).show_rows(
                        ui,
                        268.,
                        choices.len().div_ceil(3),
                        |ui, range| {
                            for row in range {
                                ui.horizontal(|ui| {
                                    for col in 0..3 {
                                        if let Some(choice) = choices.get(row * 3 + col) {
                                            let texture = self.preview(choice);
                                            ui.allocate_ui(Vec2::new(170., 268.), |ui| {
                                                let (rect, response) = ui.allocate_exact_size(
                                                    Vec2::new(160., 232.),
                                                    egui::Sense::click(),
                                                );
                                                if let Some(texture) = texture {
                                                    self.paint_texture(ui, texture, rect);
                                                } else {
                                                    ui.painter().rect_filled(
                                                        rect,
                                                        4.,
                                                        Color32::from_gray(40),
                                                    );
                                                }
                                                if response.clicked()
                                                    || ui.small_button(&choice.label).clicked()
                                                {
                                                    chosen = Some(choice.url.clone());
                                                }
                                            });
                                        }
                                    }
                                });
                            }
                        },
                    );
                });
            if let Some(url) = chosen {
                self.send(Command::ChooseArtwork { game, url, kind });
            } else if open {
                self.artwork = Some((game, kind, choices));
            }
        }
        if let Some(apps) = self.packages.take() {
            let mut open = true;
            let mut chosen = None;
            egui::Window::new("Installed Windows applications").open(&mut open).default_width(620.).show(ctx,|ui|{
            ui.label("Choose applications that are games. This list does not establish purchase or Game Pass ownership.");ui.text_edit_singleline(&mut self.package_query);let query=self.package_query.to_lowercase();let filtered:Vec<_>=apps.iter().filter(|a|a.title.to_lowercase().contains(&query)).collect();egui::ScrollArea::vertical().max_height(460.).show_rows(ui,34.,filtered.len(),|ui,range|{for i in range{let app=filtered[i];if ui.button(&app.title).on_hover_text(&app.aumid).clicked(){chosen=Some(app.clone());}}});
        });
            if let Some(app) = chosen {
                self.send(Command::ImportPackage(app));
            }
            if open {
                self.packages = Some(apps);
            }
        }
    }

    fn handle_gamepad_action(
        &mut self,
        ui: &mut egui::Ui,
        action: bohca_platform_windows::GamepadAction,
    ) {
        use bohca_platform_windows::{GamepadAction, NavDirection};
        match action {
            GamepadAction::PrevTab => {
                self.surface = match self.surface {
                    Surface::Library => Surface::Settings,
                    Surface::Stats => Surface::Library,
                    Surface::Sources => Surface::Stats,
                    Surface::Health => Surface::Sources,
                    Surface::Settings => Surface::Health,
                    Surface::GameDetails => Surface::Library,
                };
            }
            GamepadAction::NextTab => {
                self.surface = match self.surface {
                    Surface::Library => Surface::Stats,
                    Surface::Stats => Surface::Sources,
                    Surface::Sources => Surface::Health,
                    Surface::Health => Surface::Settings,
                    Surface::Settings => Surface::Library,
                    Surface::GameDetails => Surface::Library,
                };
            }
            GamepadAction::Back => {
                if self.surface == Surface::GameDetails {
                    self.close_game_details();
                } else if !self.query.is_empty() {
                    self.query.clear();
                    self.refilter();
                } else if !self.library_filters.tag.is_empty() {
                    self.library_filters.tag.clear();
                    self.refilter();
                }
            }
            GamepadAction::Search => {
                self.surface = Surface::Library;
            }
            GamepadAction::ToggleFav => {
                if let Some(pos) = self.gamepad_focus_index
                    && let Some(&game_idx) = self.filtered.get(pos)
                    && let Some(meta) = self.card_meta.get(game_idx)
                {
                    let id = meta.id.clone();
                    let fav = meta.favorite;
                    self.toggle_favorite(&id, fav);
                }
            }
            GamepadAction::Select => {
                if self.surface == Surface::GameDetails
                    && let Some(selected_id) = self.selected.clone()
                    && let Some(game) = self.data.games.iter().find(|g| g.id == selected_id)
                    && let Some(profile) = game
                        .profiles
                        .iter()
                        .find(|p| p.preferred)
                        .or_else(|| game.profiles.first())
                {
                    self.send(Command::Launch {
                        game: game.id.clone(),
                        profile: profile.id.clone(),
                    });
                } else if self.surface == Surface::Library
                    && let Some(pos) = self.gamepad_focus_index
                    && let Some(&game_idx) = self.filtered.get(pos)
                    && let Some(meta) = self.card_meta.get(game_idx)
                {
                    self.open_game_details(meta.id.clone());
                }
            }
            GamepadAction::Navigate(dir) => {
                if self.surface == Surface::Library && !self.filtered.is_empty() {
                    let cols =
                        ((ui.available_width() / (self.card_width + 12.0)).floor() as usize).max(1);
                    let mut pos = self.gamepad_focus_index.unwrap_or(0);
                    match dir {
                        NavDirection::Left => {
                            pos = pos.saturating_sub(1);
                        }
                        NavDirection::Right => {
                            pos = (pos + 1).min(self.filtered.len().saturating_sub(1));
                        }
                        NavDirection::Up => {
                            pos = pos.saturating_sub(cols);
                        }
                        NavDirection::Down => {
                            pos = (pos + cols).min(self.filtered.len().saturating_sub(1));
                        }
                    }
                    self.gamepad_focus_index = Some(pos);
                }
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if let Some(interval) = self.pacer.begin(
            ui.ctx().cumulative_frame_nr(),
            self.fps_override.unwrap_or(self.settings.frame_rate),
        ) && self.smoke_scroll
            && self.started.elapsed() > Duration::from_secs(2)
        {
            self.cadence.push(interval);
        }
        let frame_started = Instant::now();
        if ui.ctx().input(|i| i.viewport().close_requested()) && self.minimize_to_tray {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Visible(false));
            self.tray.show_notification(
                "BOHCA Launcher",
                "BOHCA is running in the background. Click tray icon to restore.",
            );
        }
        if let Some(action) = self.gamepad_navigator.update() {
            self.gamepad_active = true;
            self.handle_gamepad_action(ui, action);
        }
        if ui
            .ctx()
            .input(|i| i.pointer.has_pointer() && i.pointer.delta().length() > 2.0)
        {
            self.gamepad_active = false;
        }
        let ctx = ui.ctx().clone();
        self.clock += 1;
        self.events(&ctx);
        egui::Panel::bottom("status")
            .resizable(false)
            .show(ui, |ui| {
                ui.add_space(2.);
                ui.horizontal(|ui| {
                    let is_active = self.data.sources.iter().any(|s| s.state == "running")
                        || self.data.jobs.iter().any(|j| j.state == "running");
                    if is_active {
                        ui.spinner();
                        let status_width = (ui.available_width() - 440.).max(80.);
                        ui.add_sized(
                            [status_width, 24.],
                            egui::Label::new(RichText::new(&self.status).small().strong())
                                .truncate()
                                .selectable(false),
                        )
                        .on_hover_text(&self.status);
                        if ui.small_button("Cancel").clicked() {
                            self.send(Command::Cancel);
                        }
                    } else {
                        let installed = self.data.games.iter().filter(|g| g.installed()).count();
                        ui.label(
                            RichText::new(format!(
                                "{} games · {} installed",
                                self.data.games.len(),
                                installed
                            ))
                            .small()
                            .weak(),
                        );
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        self.notification_bell(ui);
                        if ui.available_width() > 260. {
                            if icons::button(ui, icons::Icon::Connections, "Connections", false)
                                .on_hover_text("Connection health and store accounts")
                                .clicked()
                            {
                                self.surface = Surface::Sources;
                            }
                            if self.settings.offline {
                                ui.label(RichText::new("Offline mode").small().weak());
                            } else if self.settings.jobs_paused {
                                ui.label(RichText::new("Downloads paused").small().weak());
                            }
                        }
                    });
                });
                if let Some(error) = self.error.clone() {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(Color32::from_rgb(235, 146, 130), error);
                        if ui.small_button("Dismiss").clicked() {
                            self.error = None;
                        }
                    });
                }
            });
        if self.smoke_review && self.loaded {
            let step = self.started.elapsed().as_secs();
            if self.review_step != Some(step) {
                self.review_step = Some(step);
                self.identity_open = false;
                self.selected = None;
                self.query.clear();
                match step {
                    0 | 1 => {
                        self.surface = Surface::Library;
                        self.settings.grid = true;
                    }
                    2 | 3 => {
                        self.surface = Surface::Library;
                        self.settings.grid = false;
                    }
                    4 => {
                        self.surface = Surface::Library;
                        if let Some(game) = self.data.games.first() {
                            self.query = game.title.chars().take(5).collect();
                        }
                    }
                    5 => self.surface = Surface::Sources,
                    6 => {
                        self.surface = Surface::Health;
                        self.identity_open = true;
                    }
                    _ => {
                        self.surface = Surface::Library;
                        if let Some(game) = self.data.games.first() {
                            self.open_game_details(game.id.clone());
                        }
                    }
                }
                self.refilter();
                tracing::info!(
                    phase = step,
                    games = self.data.games.len(),
                    filtered = self.filtered.len(),
                    offline = self.settings.offline,
                    "Offline native review phase"
                );
            }
        }
        self.navigation(ui);
        if self.loaded
            && !self.settings.grid
            && self.surface == Surface::Library
            && let Some(id) = self
                .filtered
                .first()
                .map(|&i| self.data.games[i].id.clone())
        {
            self.open_game_details(id);
        }
        match self.surface {
            Surface::Library => self.library(ui),
            Surface::GameDetails => self.game_details_page(ui),
            Surface::Sources => self.sources(ui),
            Surface::Health => self.health(ui),
            Surface::Stats => self.stats(ui),
            Surface::Settings => self.settings(ui),
        }
        self.dialogs(&ctx);
        self.notification_center(&ctx);
        self.copy_information(&ctx);
        self.hltb_window(&ctx);
        self.source_details_window(&ctx);
        if self.first_frame {
            self.first_frame = false;
            tracing::info!(
                elapsed_ms = self.started.elapsed().as_millis(),
                renderer = "wgpu",
                "first native UI frame"
            );
        }
        if self.smoke {
            self.frame_times
                .push(frame_started.elapsed().as_secs_f64() * 1000.);
            ctx.request_repaint_after(if self.smoke_scroll {
                Duration::ZERO
            } else {
                Duration::from_secs(8).saturating_sub(self.started.elapsed())
            });
            if self.started.elapsed() > Duration::from_secs(8) {
                let len = self.frame_times.len().max(1);
                let mean = self.frame_times.iter().sum::<f64>() / len as f64;
                self.frame_times.sort_by(f64::total_cmp);
                let p50 = self
                    .frame_times
                    .get((len * 50 / 100).min(len.saturating_sub(1)))
                    .copied()
                    .unwrap_or(0.);
                let p95 = self
                    .frame_times
                    .get((len * 95 / 100).min(len.saturating_sub(1)))
                    .copied()
                    .unwrap_or(0.);
                let p99 = self
                    .frame_times
                    .get((len * 99 / 100).min(len.saturating_sub(1)))
                    .copied()
                    .unwrap_or(0.);
                let decode_mean_ms = if self.perf.decode_count > 0 {
                    self.perf.decode_ms_total / self.perf.decode_count as f64
                } else {
                    0.0
                };
                let wait_mean_ms = if self.perf.decode_count > 0 {
                    self.perf.wait_ms_total / self.perf.decode_count as f64
                } else {
                    0.0
                };
                let (pending_q, active_q, _) = self.worker.thumbnails.counts();
                tracing::info!(
                    mean_ui_ms = mean,
                    p50_ui_ms = p50,
                    p95_ui_ms = p95,
                    p99_ui_ms = p99,
                    frames = self.frame_times.len(),
                    visible_cards_max = self.perf.visible_cards_max,
                    tex_hits = self.perf.texture_hits,
                    tex_misses = self.perf.texture_misses,
                    tex_evictions = self.perf.texture_evictions,
                    tex_uploads = self.perf.texture_uploads,
                    tex_cached = self.textures.len(),
                    tex_mib = self.texture_bytes as f64 / (1024.0 * 1024.0),
                    decodes = self.perf.decode_count,
                    decode_mean_ms = decode_mean_ms,
                    decode_max_ms = self.perf.decode_ms_max,
                    request_to_decode_mean_ms = wait_mean_ms,
                    request_to_decode_max_ms = self.perf.wait_ms_max,
                    stale_dropped = self.perf.stale_dropped,
                    pending_queue = pending_q,
                    active_decodes = active_q,
                    "UI smoke completed; CPU UI time excludes GPU presentation"
                );
                if !self.cadence.is_empty() {
                    self.cadence.sort_by(f64::total_cmp);
                    let mean = self.cadence.iter().sum::<f64>() / self.cadence.len() as f64;
                    let p95 = self.cadence[self.cadence.len() * 95 / 100];
                    tracing::info!(
                        target_fps = self.fps_override.unwrap_or(self.settings.frame_rate).fps(),
                        mean_interval_ms = mean,
                        p95_interval_ms = p95,
                        observed_ui_fps = 1000. / mean,
                        "Native UI frame-start cadence; not a presentation measurement"
                    );
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}
fn favorite_button(ui: &mut egui::Ui, active: bool) -> egui::Response {
    icons::heart(ui, active)
}

/// Accurate per-copy ownership and installation status with provenance.
fn record_status(record: &CatalogRecord) -> String {
    let mut parts = Vec::new();
    if record.installed {
        parts.push("Installed locally".to_owned());
    }
    if record.active_owned {
        if record.source == Source::Amazon {
            parts.push("Owned — live Amazon entitlement".to_owned());
        } else if record.source == Source::Itch {
            match record.identities.get("itch_claim_type").map(String::as_str) {
                Some("purchase") => parts.push("Purchased on itch.io".to_owned()),
                Some("claimed_or_bundle" | "claimed") => {
                    parts.push("Claimed / bundle / gift access".to_owned())
                }
                _ => parts.push("Owned, acquisition type unknown".to_owned()),
            }
        } else {
            parts.push("Owned — verified observation".to_owned());
        }
    } else if record.owned {
        if record.source == Source::Itch {
            parts.push("Historical observation".to_owned());
        } else {
            parts.push("Ownership observed historically".to_owned());
        }
    }
    if record.source == Source::Amazon && record.observations.iter().any(|o| o.origin == "cached") {
        parts.push("Cached historical observation (may be stale)".to_owned());
    }
    if record.subscription {
        parts.push("Game Pass access (subscription, not ownership)".to_owned());
    }
    if parts.is_empty() {
        parts.push("Ownership unknown".to_owned());
    }
    parts.join(" · ")
}
fn game_state_line(game: &Game) -> &'static str {
    if game.installed() {
        if game.has_launch_profile() {
            "Installed and launchable"
        } else {
            "Installed, launch target needs repair"
        }
    } else if game.records.iter().any(|r| r.active_owned) {
        "Owned but not installed"
    } else if game.records.iter().any(|r| r.subscription) {
        "Subscription access"
    } else if game.records.iter().any(|r| r.owned) {
        "Historical ownership observation only"
    } else {
        "Not installed"
    }
}
fn open_store_action(record: &CatalogRecord) -> Option<String> {
    matches!(
        record.source,
        Source::Steam
            | Source::Epic
            | Source::Gog
            | Source::Ubisoft
            | Source::BattleNet
            | Source::Itch
    )
    .then(|| format!("Open {} store", record.source.name()))
}
fn encode_query(value: &str) -> String {
    let mut out = String::new();
    for byte in value.as_bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(byte) {
            out.push(*byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn sample_record(source: Source) -> CatalogRecord {
        CatalogRecord {
            id: "rec-1".into(),
            source,
            source_id: "400".into(),
            title: "Sample".into(),
            installed: false,
            owned: false,
            subscription: false,
            imported_playtime_seconds: None,
            observations: vec![],
            active_owned: false,
            installations: vec![],
            identities: BTreeMap::new(),
        }
    }

    fn sample_game(records: Vec<CatalogRecord>, profiles: Vec<LaunchProfile>) -> Game {
        Game {
            id: "g-1".into(),
            title: "Sample".into(),
            sort_title: "sample".into(),
            favorite: false,
            tags: vec![],
            records,
            profiles,
            description: String::new(),
            artwork: None,
            thumbnail: None,
            observed_seconds: 0,
            last_played: None,
            title_locked: false,
            assets: vec![],
            metadata: BTreeMap::new(),
            metadata_locked: vec![],
            completion_times: vec![],
        }
    }

    #[test]
    fn itch_record_status_displays_exact_acquisition_states() {
        let mut purchased = sample_record(Source::Itch);
        purchased.owned = true;
        purchased.active_owned = true;
        purchased
            .identities
            .insert("itch_claim_type".into(), "purchase".into());
        assert_eq!(record_status(&purchased), "Purchased on itch.io");

        let mut claimed = sample_record(Source::Itch);
        claimed.owned = true;
        claimed.active_owned = true;
        claimed
            .identities
            .insert("itch_claim_type".into(), "claimed_or_bundle".into());
        assert_eq!(record_status(&claimed), "Claimed / bundle / gift access");

        let mut unknown = sample_record(Source::Itch);
        unknown.owned = true;
        unknown.active_owned = true;
        assert_eq!(record_status(&unknown), "Owned, acquisition type unknown");

        let mut installed_and_purchased = purchased.clone();
        installed_and_purchased.installed = true;
        assert_eq!(
            record_status(&installed_and_purchased),
            "Installed locally · Purchased on itch.io"
        );

        let mut historical = sample_record(Source::Itch);
        historical.owned = true;
        historical.active_owned = false;
        assert_eq!(record_status(&historical), "Historical observation");
    }
    #[test]
    fn duplicate_display_preference_keeps_source_priority_and_distinct_releases() {
        let mut steam = sample_game(vec![sample_record(Source::Steam)], vec![]);
        steam.id = "steam".into();
        let mut xbox = sample_game(vec![sample_record(Source::Xbox)], vec![]);
        xbox.id = "xbox".into();
        let mut gog = sample_game(vec![sample_record(Source::Gog)], vec![]);
        gog.id = "gog".into();
        assert!(bohca_core::display::hidden_lower_priority_duplicates([&gog]).is_empty());
        let hidden = bohca_core::display::hidden_lower_priority_duplicates(&[
            gog.clone(),
            xbox.clone(),
            steam.clone(),
        ]);
        assert_eq!(hidden, HashSet::from(["gog".into(), "xbox".into()]));
        let hidden = bohca_core::display::hidden_lower_priority_duplicates(&[gog.clone(), xbox]);
        assert_eq!(hidden, HashSet::from(["gog".into()]));
        gog.metadata
            .insert("release_date".into(), "2006-01-01".into());
        steam
            .metadata
            .insert("release_date".into(), "2017-01-01".into());
        assert!(
            bohca_core::display::hidden_lower_priority_duplicates(&[gog.clone(), steam.clone()])
                .is_empty()
        );
        gog.title = "Sample Deluxe".into();
        assert!(bohca_core::display::hidden_lower_priority_duplicates(&[gog, steam]).is_empty());
    }
    #[test]
    fn a_description_and_one_field_do_not_hide_other_missing_information() {
        let mut game = sample_game(vec![], vec![]);
        game.description = "A real description".into();
        game.metadata.insert("genres".into(), "Adventure".into());
        assert!(game.needs_information());
        for key in ["developers", "publishers", "release_date"] {
            game.metadata.insert(key.into(), "Known".into());
        }
        assert!(!game.needs_information());
        game.metadata.remove("publishers");
        game.metadata_locked.push("publishers".into());
        assert!(!game.needs_information());
    }

    #[test]
    fn game_state_line_distinguishes_launchable_from_broken_launch_target() {
        let mut installed_rec = sample_record(Source::Steam);
        installed_rec.installed = true;

        let launchable_game = sample_game(
            vec![installed_rec.clone()],
            vec![LaunchProfile {
                id: "p1".into(),
                label: "Steam".into(),
                preferred: true,
                target: LaunchTarget::Steam { app_id: 400 },
            }],
        );
        assert_eq!(
            game_state_line(&launchable_game),
            "Installed and launchable"
        );

        let broken_game = sample_game(vec![installed_rec], vec![]);
        assert_eq!(
            game_state_line(&broken_game),
            "Installed, launch target needs repair"
        );

        let mut owned_rec = sample_record(Source::Gog);
        owned_rec.owned = true;
        owned_rec.active_owned = true;
        assert_eq!(
            game_state_line(&sample_game(vec![owned_rec], vec![])),
            "Owned but not installed"
        );

        let mut sub_rec = sample_record(Source::Xbox);
        sub_rec.subscription = true;
        assert_eq!(
            game_state_line(&sample_game(vec![sub_rec], vec![])),
            "Subscription access"
        );

        let mut hist_rec = sample_record(Source::Epic);
        hist_rec.owned = true;
        hist_rec.active_owned = false;
        assert_eq!(
            game_state_line(&sample_game(vec![hist_rec], vec![])),
            "Historical ownership observation only"
        );
    }
    #[test]
    fn selected_source_installation_filter_does_not_borrow_another_copy() {
        let mut steam = sample_record(Source::Steam);
        steam.installed = true;
        let mut gog = sample_record(Source::Gog);
        gog.active_owned = true;
        gog.owned = true;
        let game = sample_game(vec![steam, gog], vec![]);
        assert!(!library_tools::source_install_matches(
            &game,
            Some(Source::Gog),
            1
        ));
        assert!(library_tools::source_install_matches(
            &game,
            Some(Source::Gog),
            2
        ));
        assert!(library_tools::source_install_matches(
            &game,
            Some(Source::Steam),
            1
        ));
        assert!(library_tools::source_install_matches(&game, None, 1));
        assert!(!library_tools::source_install_matches(&game, None, 2));
        let mut with_second_gog = game.clone();
        let mut gog_installed = sample_record(Source::Gog);
        gog_installed.installed = true;
        with_second_gog.records.push(gog_installed);
        assert!(!library_tools::source_install_matches(
            &with_second_gog,
            Some(Source::Gog),
            2
        ));
    }
    #[test]
    fn battlenet_profile_matches_product_and_preserves_branch_distinctions() {
        let mut record = sample_record(Source::BattleNet);
        record.installed = true;
        record.source_id = "wow_classic_era".into();
        record.identities.insert("product_id".into(), "WoW".into());
        let mut profile = LaunchProfile {
            id: "p".into(),
            label: "Battle.net".into(),
            preferred: true,
            target: LaunchTarget::BattleNet {
                product: "Fen".into(),
            },
        };
        let game = sample_game(vec![record], vec![]);
        assert!(!game.launchable(&profile));
        profile.target = LaunchTarget::BattleNet {
            product: "WoW".into(),
        };
        assert!(!game.launchable(&profile));
        profile.target = LaunchTarget::BattleNet {
            product: "wow_classic_era".into(),
        };
        assert!(game.launchable(&profile));
        let mut diablo = sample_record(Source::BattleNet);
        diablo.installed = true;
        diablo.source_id = "fenris".into();
        diablo.identities.insert("product_id".into(), "Fen".into());
        profile.target = LaunchTarget::BattleNet {
            product: "D4".into(),
        };
        assert!(sample_game(vec![diablo], vec![]).launchable(&profile));
        assert_eq!(battlenet_uri_product("D4"), "Fen");
        assert_eq!(battlenet_uri_product("D2R"), "OSI");
        let mut eu = sample_record(Source::BattleNet);
        eu.installed = true;
        eu.source_id = "wow_eu".into();
        eu.identities.insert("product_id".into(), "WoW".into());
        eu.identities.insert("play_region".into(), "eu".into());
        let mut us = eu.clone();
        us.source_id = "wow_us".into();
        us.identities.insert("play_region".into(), "us".into());
        profile.target = LaunchTarget::BattleNet {
            product: "WoW".into(),
        };
        let regions = sample_game(vec![eu, us], vec![]);
        assert!(!regions.launchable(&profile));
        profile.target = LaunchTarget::BattleNet {
            product: "wow_eu".into(),
        };
        assert!(regions.launchable(&profile));
    }
}
