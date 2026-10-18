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
const MAX_GRID_TEXTURES: usize = 512;
const MAX_TEXTURE_BYTES: usize = 160 * 1024 * 1024;
const MAX_UPLOADS_PER_FRAME: usize = 2;

mod branding;
mod identity;
mod library_tools;
mod settings;
mod setup;
mod sources;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Surface {
    Library,
    GameDetails,
    Sources,
    Health,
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
    badges: String,
    installed: bool,
    favorite: bool,
    has_launch_profile: bool,
    thumbnail: Option<PathBuf>,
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
    data: LibraryData,
    settings: Settings,
    loaded: bool,
    surface: Surface,
    settings_section: usize,
    metadata_busy: bool,
    query: String,
    library_filters: library_tools::LibraryFilters,
    known_tags: Vec<String>,
    tag_old: String,
    tag_new: String,
    tag_confirm: bool,
    job_filter: String,
    job_query: String,
    preset: Preset,
    filtered: Vec<usize>,
    search_text: Vec<String>,
    card_meta: Vec<CardMeta>,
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
        branding::apply_theme(&cc.egui_ctx, true);
        Ok(Self {
            worker: Worker::start(paths.clone(), cc.egui_ctx.clone())?,
            paths,
            data: LibraryData {
                games: vec![],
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
            known_tags: vec![],
            tag_old: String::new(),
            tag_new: String::new(),
            tag_confirm: false,
            job_filter: "failed".into(),
            job_query: String::new(),
            preset: Preset::All,
            filtered: vec![],
            search_text: vec![],
            card_meta: vec![],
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
        let handle = ctx.load_texture(
            path.display().to_string(),
            image,
            egui::TextureOptions::LINEAR,
        );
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
                            badges: badges(g),
                            installed: g.installed(),
                            favorite: g.favorite,
                            has_launch_profile: g.has_launch_profile(),
                            thumbnail: g.thumbnail.clone(),
                        })
                        .collect();
                    self.missing_artwork_count =
                        data.games.iter().filter(|g| g.thumbnail.is_none()).count();
                    self.need_information_count = data
                        .games
                        .iter()
                        .filter(|g| g.description.is_empty() && !g.has_structured_information())
                        .count();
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
                    self.loaded = true;
                    self.refilter();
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
                    branding::apply_theme(ctx, self.settings.dark_mode);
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
    }
    fn select(&mut self, id: String) {
        if let Some(game) = self.data.games.iter().find(|g| g.id == id) {
            self.title_edit = game.title.clone();
            self.description_edit = game.description.clone();
            self.tags_edit = game.tags.join(", ");
            self.selected = Some(id);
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
        egui::Panel::left("navigation")
            .resizable(false)
            .exact_size(if collapsed { 64. } else { 216. })
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(12.);
                    if !collapsed {
                        ui.label(
                            RichText::new("BOHCA")
                                .font(egui::FontId::new(
                                    30.,
                                    egui::FontFamily::Name("BOHCA Strong".into()),
                                ))
                                .color(GOLD),
                        );
                    }
                    if library_tools::sidebar_toggle(ui, collapsed).clicked() {
                        self.settings.sidebar_collapsed = !collapsed;
                        self.send(Command::Settings(self.settings.clone()));
                    }
                });
                ui.add_space(12.);
                for (surface, label, short) in [
                    (Surface::Library, "Library", "L"),
                    (Surface::Sources, "Connections", "C"),
                    (Surface::Health, "Library health", "H"),
                    (Surface::Settings, "Settings", "S"),
                ] {
                    let selected = self.surface == surface
                        || (surface == Surface::Library && self.surface == Surface::GameDetails);
                    if ui
                        .add_sized(
                            [ui.available_width(), 40.],
                            egui::Button::new(if collapsed { short } else { label })
                                .selected(selected),
                        )
                        .on_hover_text(label)
                        .clicked()
                    {
                        if surface == Surface::Library && self.surface == Surface::GameDetails {
                            self.close_game_details();
                        } else {
                            self.surface = surface;
                        }
                    }
                }
                if collapsed {
                    return;
                }
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt("collection-navigation")
                    .show(ui, |ui| {
                        ui.weak("YOUR LIBRARY");
                        for preset in [
                            Preset::All,
                            Preset::Installed,
                            Preset::Favorites,
                            Preset::Recent,
                            Preset::Unplayed,
                        ] {
                            if ui
                                .add_sized(
                                    [ui.available_width(), 34.],
                                    egui::Button::new(preset.label())
                                        .frame(false)
                                        .selected(self.preset == preset),
                                )
                                .clicked()
                            {
                                self.preset = preset;
                                self.surface = Surface::Library;
                                self.library_scroll_offset = 0.;
                                self.restore_library_scroll = true;
                                self.refilter();
                            }
                        }
                        library_tools::accordion("More collections").show(ui, |ui| {
                            for preset in Preset::ALL {
                                if [
                                    Preset::All,
                                    Preset::Installed,
                                    Preset::Favorites,
                                    Preset::Recent,
                                    Preset::Unplayed,
                                ]
                                .contains(&preset)
                                {
                                    continue;
                                }
                                if ui
                                    .selectable_label(self.preset == preset, preset.label())
                                    .clicked()
                                {
                                    self.preset = preset;
                                    self.surface = Surface::Library;
                                    self.refilter();
                                }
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
    fn library(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading(self.preset.label());
                ui.label(RichText::new(format!("{} games", self.filtered.len())).weak());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(RichText::new("+ Add game").color(GOLD)).clicked() {
                        self.send(Command::PickExecutable(None));
                    }
                    if ui.button("Scan Steam").clicked() {
                        self.send(Command::Scan(Source::Steam));
                    }
                    ui.menu_button("Metadata", |ui| {
                        for (label, provider, kinds, missing_only) in [
                            (
                                "Queue missing covers in this view",
                                "steamgriddb",
                                vec![ArtworkKind::Grid],
                                true,
                            ),
                            (
                                "Queue all missing artwork kinds in this view",
                                "steamgriddb",
                                ArtworkKind::ALL.to_vec(),
                                true,
                            ),
                            (
                                "Refresh confirmed IGDB matches in this view",
                                "igdb",
                                vec![ArtworkKind::Grid],
                                false,
                            ),
                        ] {
                            if ui.button(label).clicked() {
                                self.send(Command::Batch {
                                    games: self
                                        .filtered
                                        .iter()
                                        .map(|&i| self.data.games[i].id.clone())
                                        .collect(),
                                    provider: provider.into(),
                                    kinds,
                                    missing_only,
                                });
                                ui.close();
                            }
                        }
                        ui.separator();
                        if ui
                            .button(if self.settings.jobs_paused {
                                "Resume queue"
                            } else {
                                "Pause queue"
                            })
                            .clicked()
                        {
                            self.send(Command::PauseJobs(!self.settings.jobs_paused));
                            ui.close();
                        }
                        if ui.button("Retry failed tasks").clicked() {
                            self.send(Command::RetryFailed);
                            ui.close();
                        }
                    });
                });
            });
            ui.add_space(12.);
            library_tools::accordion(format!(
                "Metadata downloads · {} failed",
                self.data
                    .jobs
                    .iter()
                    .filter(|j| j.state == "failed")
                    .count()
            ))
            .id_salt("home-metadata")
            .default_open(false)
            .show(ui, |ui| {
                self.metadata_action(ui);
                self.metadata_jobs(ui, true);
            });
            ui.add_space(12.);
            ui.horizontal_wrapped(|ui| {
                let search = ui.add(
                    egui::TextEdit::singleline(&mut self.query)
                        .hint_text("Search titles and tags…   Ctrl+F")
                        .desired_width((ui.available_width() - 320.).max(100.)),
                );
                if ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::F)) {
                    search.request_focus();
                }
                let mut changed = search.changed();
                changed |= ui.checkbox(&mut self.sort_recent, "Recent first").changed();
                if ui.selectable_label(self.settings.grid, "Grid").clicked() {
                    self.settings.grid = true;
                    self.send(Command::Settings(self.settings.clone()));
                }
                if ui.selectable_label(!self.settings.grid, "List").clicked() {
                    self.settings.grid = false;
                    self.send(Command::Settings(self.settings.clone()));
                }
                if changed {
                    self.library_scroll_offset = 0.0;
                    self.refilter();
                }
            });
            self.library_filter_bar(ui);
            ui.add_space(14.);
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
                let row_height = (self.card_width - 16.) * 1.5 + 125.;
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
        // Rows are horizontal, but each card must stack its content vertically.
        ui.allocate_ui_with_layout(
            Vec2::new(self.card_width, (self.card_width - 16.) * 1.5 + 125.),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::Frame::new()
                    .fill(if selected {
                        Color32::from_rgb(58, 51, 34)
                    } else {
                        ui.visuals().faint_bg_color
                    })
                    .corner_radius(7)
                    .inner_margin(8)
                    .show(ui, |ui| {
                        let (rect, response) = ui.allocate_exact_size(
                            Vec2::new(self.card_width - 16., (self.card_width - 16.) * 1.5),
                            egui::Sense::click(),
                        );
                        if let Some(texture) = texture {
                            self.paint_texture(ui, texture, rect);
                        } else {
                            ui.painter()
                                .rect_filled(rect, 5., Color32::from_rgb(35, 40, 47));
                            ui.painter().text(
                                rect.center(),
                                egui::Align2::CENTER_CENTER,
                                &meta.initials,
                                egui::FontId::proportional(34.),
                                Color32::from_rgb(115, 123, 130),
                            );
                        }
                        if response.double_clicked() {
                            launch = true;
                        } else if response.clicked() {
                            open_details = true;
                        }
                        response.context_menu(|ui| {
                            if ui.button("Open details").clicked() {
                                open_details = true;
                                ui.close();
                            }
                            if meta.has_launch_profile
                                && ui.button("Launch preferred copy").clicked()
                            {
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
                        let title_resp = ui
                            .add_sized(
                                [self.card_width - 16., 24.],
                                egui::Label::new(RichText::new(&meta.title).strong())
                                    .truncate()
                                    .sense(egui::Sense::click()),
                            )
                            .on_hover_text(&meta.title);
                        if title_resp.clicked() {
                            open_details = true;
                        }
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(if meta.installed {
                                    "Installed"
                                } else {
                                    "Not installed"
                                })
                                .size(13.)
                                .color(if meta.installed {
                                    Color32::from_rgb(133, 185, 153)
                                } else {
                                    ui.visuals().weak_text_color()
                                }),
                            );
                            if favorite_button(ui, meta.favorite).clicked() {
                                toggle_fav = true;
                            }
                        });
                        ui.add_sized(
                            [148., 18.],
                            egui::Label::new(RichText::new(&meta.badges).size(13.).weak())
                                .truncate(),
                        );
                    });
            },
        );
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
            self.send(Command::Favorite {
                game: id,
                value: !fav,
            });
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
                        ui.small(&meta.badges);
                        ui.weak(if meta.installed {
                            "Installed"
                        } else {
                            "Not installed"
                        });
                    });
                    if available > 650. {
                        let game = &self.data.games[index];
                        ui.allocate_ui(Vec2::new((available - 80.) * 0.16, 50.), |ui| {
                            ui.small(format!("{} h played", game.observed_seconds / 3600));
                            ui.weak(
                                game.metadata
                                    .get("user_rating")
                                    .map(|v| format!("My rating {v}/10"))
                                    .unwrap_or_else(|| "Unrated".into()),
                            );
                        });
                    }
                    favorite = favorite_button(ui, meta.favorite).clicked();
                });
            });
        if launch {
            if let Some(game) = self.data.games.get(index).cloned() {
                self.launch_game(&game);
            }
        } else if open {
            self.open_game_details(meta.id.clone());
        }
        if favorite {
            self.send(Command::Favorite {
                game: meta.id,
                value: !meta.favorite,
            });
        }
    }
    fn launch_game(&mut self, game: &Game) {
        if let Some(profile) = game
            .profiles
            .iter()
            .find(|p| p.preferred && game.launchable(p))
            .or_else(|| game.profiles.iter().find(|p| game.launchable(p)))
        {
            self.send(Command::Launch {
                game: game.id.clone(),
                profile: profile.id.clone(),
            });
        } else {
            self.error = Some("No launch target. Add a custom executable in game details.".into());
        }
    }
    fn game_details_page(&mut self, ui: &mut egui::Ui) {
        let modal_open = self.details_edit_open
            || self.metadata_editor.is_some()
            || self.completion_edit.is_some()
            || self.manual.is_some()
            || self.matches.is_some()
            || self.artwork.is_some();
        if !modal_open
            && ui.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
                    || i.pointer.button_clicked(egui::PointerButton::Extra1)
            })
        {
            self.close_game_details();
            return;
        }
        let Some(game) = self
            .selected
            .as_ref()
            .and_then(|id| self.data.games.iter().find(|g| &g.id == id))
            .cloned()
        else {
            self.close_game_details();
            return;
        };
        let current_pos = self
            .filtered
            .iter()
            .position(|&idx| self.data.games.get(idx).is_some_and(|g| g.id == game.id));
        let prev_id = current_pos
            .and_then(|pos| pos.checked_sub(1))
            .and_then(|p| self.filtered.get(p))
            .and_then(|&idx| self.data.games.get(idx))
            .map(|g| g.id.clone());
        let next_id = current_pos
            .and_then(|pos| self.filtered.get(pos + 1))
            .and_then(|&idx| self.data.games.get(idx))
            .map(|g| g.id.clone());

        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .add_sized(
                        [148., 34.],
                        egui::Button::new(RichText::new("← Back to library").strong()),
                    )
                    .on_hover_text("Return to library (Esc or Mouse Back)")
                    .clicked()
                {
                    self.close_game_details();
                    return;
                }
                ui.add_space(8.);
                ui.label(
                    RichText::new(format!("{}  /  {}", self.preset.label(), game.title)).weak(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(next_id.is_some(), egui::Button::new("Next →"))
                        .clicked()
                        && let Some(id) = next_id
                    {
                        self.open_game_details(id);
                    }
                    if ui
                        .add_enabled(prev_id.is_some(), egui::Button::new("← Previous"))
                        .clicked()
                        && let Some(id) = prev_id
                    {
                        self.open_game_details(id);
                    }
                });
            });
            ui.horizontal_wrapped(|ui| {
                if ui.button("Edit game").clicked() {
                    self.details_edit_open = true;
                }
                ui.weak("Description · media · playtime · completion estimates");
            });
            ui.add_space(10.);
            egui::ScrollArea::vertical()
                .id_salt(("game-details-page", &game.id))
                .show(ui, |ui| {
                    self.game_hero(ui, &game);
                    ui.add_space(16.);
                    let total_width = ui.available_width();
                    if total_width >= 820.0 {
                        let left_w = (total_width * 0.56).floor();
                        let right_w = (total_width - left_w - 18.0).max(280.0);
                        ui.horizontal_top(|ui| {
                            ui.allocate_ui_with_layout(
                                Vec2::new(left_w, ui.available_height()),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    self.game_details_left_column(ui, &game);
                                },
                            );
                            ui.add_space(14.0);
                            ui.allocate_ui_with_layout(
                                Vec2::new(right_w, ui.available_height()),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    self.game_details_right_column(ui, &game);
                                },
                            );
                        });
                    } else {
                        self.game_details_left_column(ui, &game);
                        ui.add_space(14.0);
                        self.game_details_right_column(ui, &game);
                    }
                });
        });
        if self.details_edit_open {
            let mut open = true;
            egui::Window::new("Edit game")
                .id(egui::Id::unique("game-management"))
                .open(&mut open)
                .default_width(680.)
                .default_height(620.)
                .show(ui.ctx(), |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| self.game_management(ui, &game));
                });
            self.details_edit_open = open;
        }
    }
    fn game_details_left_column(&mut self, ui: &mut egui::Ui, game: &Game) {
        egui::Frame::group(ui.style())
            .corner_radius(12)
            .inner_margin(16)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Overview").heading().size(18.));
                ui.add_space(6.);
                if !game.description.trim().is_empty() {
                    ui.label(&game.description);
                    ui.add_space(10.);
                } else {
                    ui.label(
                        RichText::new(
                            "No game description stored yet. Match with IGDB or add a custom summary using Edit game.",
                        )
                        .small()
                        .weak(),
                    );
                    ui.add_space(8.);
                }
                if !game.tags.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        for tag in &game.tags {
                            egui::Frame::new()
                                .fill(Color32::from_rgb(38, 44, 54))
                                .corner_radius(6)
                                .inner_margin(egui::Margin::symmetric(8, 4))
                                .show(ui, |ui| {
                                    ui.label(RichText::new(tag).small());
                                });
                        }
                    });
                    ui.add_space(10.);
                }
                self.game_overview(ui, game);
            });
        ui.add_space(14.);
        egui::Frame::group(ui.style())
            .corner_radius(12)
            .inner_margin(16)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                self.game_completion(ui, game);
            });
        ui.add_space(14.);
        egui::Frame::group(ui.style())
            .corner_radius(12)
            .inner_margin(16)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new("Store copies & installations")
                        .heading()
                        .size(18.),
                );
                ui.add_space(8.);
                for (idx, record) in game.records.iter().enumerate() {
                    if idx > 0 {
                        ui.add_space(6.);
                        ui.separator();
                        ui.add_space(6.);
                    }
                    ui.horizontal_wrapped(|ui| {
                        branding::source_badge(ui, record.source);
                        ui.label(RichText::new(&record.source_id).small().weak());
                        if let Some(action) = open_store_action(record)
                            && ui.small_button(action).clicked()
                        {
                            self.send(Command::OpenStore(record.source));
                        }
                        if game.records.len() > 1
                            && ui
                                .small_button(format!("Split {} copy", record.source.name()))
                                .clicked()
                        {
                            self.send(Command::Split(record.id.clone()));
                        }
                    });
                    ui.label(RichText::new(record_status(record)).small().color(GOLD));
                    if let Some(seconds) = record.imported_playtime_seconds {
                        ui.label(
                            RichText::new(format!(
                                "{} reported playtime: {} h {} min",
                                record.source.name(),
                                seconds / 3600,
                                (seconds % 3600) / 60
                            ))
                            .small(),
                        );
                    }
                    for observation in &record.observations {
                        ui.label(
                            RichText::new(format!(
                                "{} / {} · {} · {}",
                                observation.kind,
                                observation.account_key,
                                observation.label(),
                                sources::ago(Some(observation.last_observed))
                            ))
                            .small()
                            .weak(),
                        );
                    }
                    if !record.identities.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            for (key, value) in &record.identities {
                                ui.label(RichText::new(format!("{key}: {value}")).small().weak());
                            }
                        });
                    }
                    for path in &record.installations {
                        ui.label(
                            RichText::new(format!("Install path: {}", path.display()))
                                .small()
                                .weak(),
                        );
                    }
                }
            });
    }
    fn game_management(&mut self, ui: &mut egui::Ui, game: &Game) {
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
                        if game.launchable(profile) && ui.small_button("Launch").clicked() {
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
                if let Some(asset) = game.assets.iter().find(|a| a.kind == self.asset_kind) {
                    if asset.locked {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new("User-selected artwork (locked)")
                                    .small()
                                    .color(GOLD),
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
    fn game_hero(&mut self, ui: &mut egui::Ui, game: &Game) {
        let hero = game
            .assets
            .iter()
            .find(|a| a.kind == ArtworkKind::Hero)
            .map(|a| a.thumbnail.clone());
        let cover = game
            .assets
            .iter()
            .find(|a| a.kind == ArtworkKind::Grid)
            .map(|a| a.thumbnail.clone())
            .or_else(|| game.thumbnail.clone());
        let logo = game
            .assets
            .iter()
            .find(|a| a.kind == ArtworkKind::Logo)
            .map(|a| a.thumbnail.clone());

        egui::Frame::group(ui.style())
            .corner_radius(14)
            .inner_margin(0)
            .fill(Color32::from_rgb(24, 28, 35))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let banner_height = 200.0;
                let (banner_rect, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), banner_height),
                    egui::Sense::hover(),
                );
                if let Some(texture) = hero.as_ref().and_then(|path| self.thumbnail(Some(path))) {
                    let size = self
                        .texture_sizes
                        .get(&texture)
                        .copied()
                        .unwrap_or(banner_rect.size());
                    let scale = (banner_rect.width() / size.x.max(1.))
                        .max(banner_rect.height() / size.y.max(1.));
                    let scaled = size * scale;
                    let u_span = (banner_rect.width() / scaled.x.max(1.)).clamp(0.0, 1.0);
                    let v_span = (banner_rect.height() / scaled.y.max(1.)).clamp(0.0, 1.0);
                    let uv = egui::Rect::from_min_max(
                        egui::pos2((1.0 - u_span) * 0.5, (1.0 - v_span) * 0.5),
                        egui::pos2((1.0 + u_span) * 0.5, (1.0 + v_span) * 0.5),
                    );
                    ui.painter().image(
                        texture,
                        banner_rect,
                        uv,
                        Color32::from_rgba_unmultiplied(210, 210, 210, 255),
                    );
                } else {
                    ui.painter().rect_filled(
                        banner_rect,
                        egui::CornerRadius {
                            nw: 14,
                            ne: 14,
                            sw: 0,
                            se: 0,
                        },
                        Color32::from_rgb(31, 37, 47),
                    );
                    let stripe = egui::Rect::from_min_size(
                        banner_rect.min,
                        Vec2::new(banner_rect.width(), 4.0),
                    );
                    ui.painter()
                        .rect_filled(stripe, 0.0, Color32::from_rgba_unmultiplied(225, 184, 95, 90));
                }
                if let Some(logo_tex) = logo.as_ref().and_then(|path| self.thumbnail(Some(path))) {
                    let logo_rect = egui::Rect::from_min_size(
                        banner_rect.min + egui::vec2(24.0, 24.0),
                        Vec2::new(260.0, 96.0),
                    );
                    self.paint_texture(ui, logo_tex, logo_rect);
                }
                egui::Frame::new()
                    .inner_margin(18)
                    .show(ui, |ui| {
                        ui.horizontal_top(|ui| {
                            let (cover_rect, _) = ui.allocate_exact_size(
                                Vec2::new(136., 204.),
                                egui::Sense::hover(),
                            );
                            match cover.as_ref().and_then(|path| self.thumbnail(Some(path))) {
                                Some(texture) => self.paint_texture(ui, texture, cover_rect),
                                None => {
                                    ui.painter().rect_filled(
                                        cover_rect,
                                        8.,
                                        Color32::from_rgb(35, 40, 47),
                                    );
                                    let initials = game
                                        .title
                                        .split_whitespace()
                                        .take(2)
                                        .filter_map(|word| word.chars().next())
                                        .collect::<String>();
                                    ui.painter().text(
                                        cover_rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        initials,
                                        egui::FontId::proportional(34.),
                                        Color32::from_rgb(115, 123, 130),
                                    );
                                }
                            }
                            ui.add_space(16.);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&game.title).heading().size(28.).strong());
                                ui.add_space(4.);
                                ui.horizontal_wrapped(|ui| {
                                    let mut seen = Vec::new();
                                    for record in &game.records {
                                        if !seen.contains(&record.source) {
                                            seen.push(record.source);
                                            branding::source_badge(ui, record.source);
                                        }
                                    }
                                    if game.records.iter().any(|r| r.subscription) {
                                        ui.label(RichText::new("Game Pass").small().color(GOLD));
                                    }
                                });
                                ui.add_space(4.);
                                ui.label(
                                    RichText::new(game_state_line(game)).size(15.).color(
                                        if game.installed() {
                                            Color32::from_rgb(133, 185, 153)
                                        } else {
                                            ui.visuals().text_color()
                                        },
                                    ),
                                );
                                let store_seconds = game
                                    .records
                                    .iter()
                                    .filter_map(|r| r.imported_playtime_seconds)
                                    .max()
                                    .unwrap_or(0);
                                let last_played = game
                                    .last_played
                                    .map(|t| sources::ago(Some(t)))
                                    .unwrap_or_else(|| "Never".into());
                                ui.label(
                                    RichText::new(format!(
                                        "BOHCA playtime: {} min  ·  Store playtime: {}  ·  Last played: {}",
                                        game.observed_seconds / 60,
                                        if store_seconds > 0 {
                                            format!(
                                                "{} h {} min",
                                                store_seconds / 3600,
                                                (store_seconds % 3600) / 60
                                            )
                                        } else {
                                            "Not reported".into()
                                        },
                                        last_played
                                    ))
                                    .small()
                                    .weak(),
                                );
                                ui.add_space(12.);
                                ui.horizontal_wrapped(|ui| {
                                    if game.has_launch_profile() {
                                        if ui
                                            .add_sized(
                                                [132., 40.],
                                                egui::Button::new(
                                                    RichText::new("▶  Play")
                                                        .size(16.)
                                                        .strong()
                                                        .color(GOLD),
                                                ),
                                            )
                                            .clicked()
                                        {
                                            self.launch_game(game);
                                        }
                                    } else {
                                        for record in &game.records {
                                            if let Some(action) = open_store_action(record)
                                                && ui
                                                    .add_sized([150., 36.], egui::Button::new(action))
                                                    .clicked()
                                            {
                                                self.send(Command::OpenStore(record.source));
                                            }
                                        }
                                    }
                                    if favorite_button(ui, game.favorite).clicked() {
                                        self.send(Command::Favorite {
                                            game: game.id.clone(),
                                            value: !game.favorite,
                                        });
                                    }
                                    if self.details_edit_open && ui.button("Add / repair executable").clicked() {
                                        self.send(Command::PickExecutable(Some(game.id.clone())));
                                    }
                                    if self.details_edit_open && ui.button("Choose cover").clicked() {
                                        self.asset_kind = ArtworkKind::Grid;
                                        self.send(Command::Search {
                                            game: game.id.clone(),
                                            provider: "steamgriddb".into(),
                                            kind: ArtworkKind::Grid,
                                        });
                                    }
                                });
                            });
                        });
                    });
            });
    }
    fn game_overview(&mut self, ui: &mut egui::Ui, game: &Game) {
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

        egui::Grid::new("game-overview")
            .num_columns(2)
            .spacing([22., 6.])
            .show(ui, |ui| {
                for (label, key, value) in &metadata_rows {
                    ui.label(RichText::new(*label).small().weak());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(value);
                        if game.metadata_locked.iter().any(|k| k == *key) {
                            ui.label(RichText::new("locked").small().color(GOLD));
                        }
                    });
                    ui.end_row();
                }
                ui.label(RichText::new("BOHCA playtime").small().weak());
                ui.label(format!("{} min", game.observed_seconds / 60));
                ui.end_row();
                if let Some(seconds) = game
                    .records
                    .iter()
                    .filter_map(|r| r.imported_playtime_seconds)
                    .max()
                {
                    ui.label(RichText::new("Store-reported playtime").small().weak());
                    ui.label(format!(
                        "{} h {} min",
                        seconds / 3600,
                        (seconds % 3600) / 60
                    ));
                    ui.end_row();
                }
                ui.label(RichText::new("Last played").small().weak());
                ui.label(
                    game.last_played
                        .map(|t| sources::ago(Some(t)))
                        .unwrap_or_else(|| "Never".into()),
                );
                ui.end_row();
            });
        if metadata_rows.is_empty() {
            ui.add_space(4.);
            ui.label(
                RichText::new(
                    "Structured details (genres, developer, release date, rating) are not stored yet.",
                )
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
        ui.label(RichText::new("Completion estimates").heading().size(18.));
        ui.add_space(4.);
        if game.completion_times.is_empty() {
            ui.label(
                RichText::new(
                    "No community completion time is stored. Add your own estimate or open HowLongToBeat; BOHCA never fabricates values.",
                )
                .small()
                .weak(),
            );
        } else {
            for style in CompletionStyle::ALL {
                if let Some(time) = game.completion_times.iter().find(|t| t.style == style) {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(format!("{} —", style.label())).strong());
                        ui.label(format!("{:.1} h", time.hours()));
                        ui.label(RichText::new(time.origin_label()).small().weak());
                        if self.details_edit_open && ui.small_button("Clear").clicked() {
                            self.send(Command::ClearCompletion {
                                game: game.id.clone(),
                                style,
                            });
                        }
                    });
                    if let Some(url) = &time.source_url {
                        ui.hyperlink_to("Source", url);
                    }
                }
            }
        }
        ui.add_space(6.);
        ui.horizontal_wrapped(|ui| {
            for style in CompletionStyle::ALL {
                if self.details_edit_open
                    && ui.small_button(format!("Set {}", style.label())).clicked()
                {
                    self.completion_edit = Some((game.id.clone(), style, String::new()));
                }
            }
            if ui
                .button("Open HowLongToBeat")
                .on_hover_text("Opens a title search in your browser")
                .clicked()
            {
                let url = howlongtobeat_url(&game.title);
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
            }
        });
    }
    fn health(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Library health");
                if ui.button("Recheck").clicked() {
                    self.failed_images.clear();
                    self.send(Command::Reload);
                }
                if ui.button("Retry failed metadata").clicked() {
                    self.send(Command::RetryFailed);
                }
            });
            ui.label(format!(
                "{} findings · based on your actual library",
                self.data.findings.len()
            ));
            ui.add_space(12.);
            if ui
                .button("Review cross-store identity suggestions")
                .clicked()
            {
                self.identity_open = !self.identity_open;
            }
            if self.identity_open {
                self.identity_review(ui);
                ui.separator();
            }
            if self.data.findings.is_empty() {
                ui.label("No current findings.");
            }
            egui::ScrollArea::vertical().show_rows(
                ui,
                116.,
                self.data.findings.len(),
                |ui, range| {
                    for i in range {
                        let finding = self.data.findings[i].clone();
                        ui.allocate_ui(Vec2::new(ui.available_width(), 116.), |ui| {
                            egui::Frame::group(ui.style()).show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(&finding.category).color(GOLD));
                                    ui.label(&finding.severity);
                                    if let Some(id) = &finding.game_id
                                        && let Some(game) =
                                            self.data.games.iter().find(|g| &g.id == id)
                                    {
                                        ui.add_sized(
                                            [ui.available_width(), 18.],
                                            egui::Label::new(&game.title).truncate(),
                                        );
                                    }
                                });
                                ui.add_sized(
                                    [ui.available_width(), 18.],
                                    egui::Label::new(&finding.reason).truncate(),
                                )
                                .on_hover_text(&finding.reason);
                                if let Some(source) = &finding.source
                                    && ui.small_button("Inspect last changes").clicked()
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
                                if ui.small_button(&finding.repair).clicked() {
                                    if finding.category == "identity" {
                                        self.identity_open = true;
                                        return;
                                    }
                                    if let Some(id) = finding.game_id {
                                        match finding.category.as_str() {
                                            "artwork" => self.send(Command::Search {
                                                game: id,
                                                provider: "steamgriddb".into(),
                                                kind: ArtworkKind::Grid,
                                            }),
                                            "metadata" => {
                                                for job in self
                                                    .data
                                                    .jobs
                                                    .iter()
                                                    .filter(|j| {
                                                        j.game_id == id && j.state == "failed"
                                                    })
                                                    .cloned()
                                                    .collect::<Vec<_>>()
                                                {
                                                    self.send(Command::Enqueue {
                                                        game: id.clone(),
                                                        provider: job.provider,
                                                        kind: job.asset_kind,
                                                    });
                                                }
                                            }
                                            _ => {
                                                self.open_game_details(id);
                                            }
                                        }
                                    } else if let Some(source) = finding.source
                                        && let Ok(source) = Source::parse(&source)
                                    {
                                        match (source, finding.repair.as_str()) {
                                            (_, "Import updated snapshot") => {
                                                self.surface = Surface::Sources
                                            }
                                            (Source::Steam, "Retry account sync") => {
                                                self.send(Command::SteamOwned)
                                            }
                                            (Source::Amazon, "Retry cached library import") => {
                                                self.send(Command::AmazonCached)
                                            }
                                            (Source::Itch, "Retry account sync") => {
                                                self.send(Command::ConnectAccount {
                                                    source: Source::Itch,
                                                    interactive: false,
                                                })
                                            }
                                            _ => self.send(Command::Scan(source)),
                                        }
                                    }
                                }
                            });
                        });
                    }
                },
            );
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
        let ctx = ui.ctx().clone();
        self.clock += 1;
        self.events(&ctx);
        egui::Panel::bottom("status")
            .resizable(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if self.data.sources.iter().any(|s| s.state == "running")
                        || self.data.jobs.iter().any(|j| j.state == "running")
                    {
                        ui.spinner();
                        if ui.small_button("Cancel").clicked() {
                            self.send(Command::Cancel);
                        }
                    }
                    ui.label(RichText::new(&self.status).small().weak());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new("All your games. One bundle.").small().weak());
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
        match self.surface {
            Surface::Library => self.library(ui),
            Surface::GameDetails => self.game_details_page(ui),
            Surface::Sources => self.sources(ui),
            Surface::Health => self.health(ui),
            Surface::Settings => self.settings(ui),
        }
        self.dialogs(&ctx);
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
    let action = if active {
        "Remove favorite"
    } else {
        "Add to favorites"
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(30.), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), action));
    if ui.is_rect_visible(rect) {
        let color = if active {
            Color32::from_rgb(243, 105, 137)
        } else {
            ui.style().interact(&response).fg_stroke.color
        };
        let points: Vec<_> = (0..48)
            .map(|i| {
                let t = i as f32 * std::f32::consts::TAU / 48.;
                let x = 16. * t.sin().powi(3);
                let y = 13. * t.cos() - 5. * (2. * t).cos() - 2. * (3. * t).cos() - (4. * t).cos();
                rect.center() + egui::vec2(x, -y) * 0.65
            })
            .collect();
        if active {
            // Triangle fan fills the concave heart without a square button background.
            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(rect.center(), color);
            for point in &points {
                mesh.colored_vertex(*point, color);
            }
            for i in 0..points.len() {
                mesh.add_triangle(0, (i + 1) as u32, ((i + 1) % points.len() + 1) as u32);
            }
            ui.painter().add(egui::Shape::mesh(mesh));
        }
        ui.painter().add(egui::Shape::closed_line(
            points,
            egui::Stroke::new(if response.hovered() { 2.2 } else { 1.5 }, color),
        ));
        if response.has_focus() {
            ui.painter()
                .circle_stroke(rect.center(), 14., egui::Stroke::new(1., GOLD));
        }
    }
    response.on_hover_text(action)
}

fn badges(game: &Game) -> String {
    let mut sources = game
        .records
        .iter()
        .map(|r| r.source.name())
        .collect::<Vec<_>>();
    sources.sort_unstable();
    sources.dedup();
    if game.records.iter().any(|r| r.subscription) {
        sources.push("Game Pass");
    }
    sources.join(" · ")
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
fn howlongtobeat_url(title: &str) -> String {
    format!("https://howlongtobeat.com/?q={}", encode_query(title))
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
}
