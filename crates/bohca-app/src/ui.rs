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
const TEXTURES: usize = 48;
mod branding;
mod identity;
mod settings;
mod setup;
mod sources;
#[derive(Clone, Copy, PartialEq, Eq)]
enum Surface {
    Library,
    Sources,
    Health,
    Settings,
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
    preset: Preset,
    filtered: Vec<usize>,
    search_text: Vec<String>,
    sort_recent: bool,
    selected: Option<String>,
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
    textures: HashMap<PathBuf, (egui::TextureHandle, u64)>,
    pending: HashSet<PathBuf>,
    failed_images: HashSet<PathBuf>,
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
            preset: Preset::All,
            filtered: vec![],
            search_text: vec![],
            sort_recent: false,
            selected: None,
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
            pending: HashSet::new(),
            failed_images: HashSet::new(),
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
    fn events(&mut self, ctx: &egui::Context) {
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
                    self.search_text = data.games.iter().map(Game::search_text).collect();
                    self.data = data;
                    if self
                        .selected
                        .as_ref()
                        .is_some_and(|id| !self.data.games.iter().any(|g| &g.id == id))
                    {
                        self.selected = None;
                    }
                    self.loaded = true;
                    self.refilter();
                    if self.status.starts_with("Opening") {
                        self.status = "Library ready · offline first".into();
                    }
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
                            while self.textures.len() >= TEXTURES {
                                if let Some(old) = self
                                    .textures
                                    .iter()
                                    .min_by_key(|(_, (_, clock))| *clock)
                                    .map(|(path, _)| path.clone())
                                {
                                    self.textures.remove(&old);
                                } else {
                                    break;
                                }
                            }
                            let texture = ctx.load_texture(
                                path.display().to_string(),
                                egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba),
                                egui::TextureOptions::LINEAR,
                            );
                            self.textures.insert(path, (texture, self.clock));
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
    fn paint_texture(&self, ui: &egui::Ui, texture: egui::TextureId, bounds: egui::Rect) {
        let size = self
            .textures
            .values()
            .find(|(handle, _)| handle.id() == texture)
            .map(|(handle, _)| handle.size_vec2())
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
        let path = path?;
        if let Some((texture, used)) = self.textures.get_mut(path) {
            *used = self.clock;
            return Some(texture.id());
        }
        if self.pending.len() < 16
            && !self.pending.contains(path)
            && !self.failed_images.contains(path)
            && self
                .worker
                .sender
                .try_send(Command::Thumbnail(path.clone()))
                .is_ok()
        {
            self.pending.insert(path.clone());
        }
        None
    }
    fn preview(&mut self, choice: &ArtworkCandidate) -> Option<egui::TextureId> {
        let key = PathBuf::from(format!("sgdb-preview-{}", choice.id));
        if let Some((texture, used)) = self.textures.get_mut(&key) {
            *used = self.clock;
            return Some(texture.id());
        }
        if self.pending.len() < 16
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
        egui::Panel::left("navigation")
            .resizable(false)
            .default_size(220.)
            .show(ui, |ui| {
                ui.add_space(18.);
                ui.label(RichText::new("BOHCA").size(30.).strong().color(GOLD));
                ui.label(RichText::new("All your games, together.").small().weak());
                ui.add_space(22.);
                for (surface, label) in [
                    (Surface::Library, "Library"),
                    (Surface::Sources, "Connections"),
                    (Surface::Health, "Library health"),
                    (Surface::Settings, "Settings"),
                ] {
                    if ui
                        .add_sized(
                            [ui.available_width(), 44.],
                            egui::Button::new(label).selected(self.surface == surface),
                        )
                        .clicked()
                    {
                        self.surface = surface;
                    }
                }
                if ui
                    .add_sized(
                        [ui.available_width(), 42.],
                        egui::Button::new(if self.settings.setup_complete {
                            "Setup guide"
                        } else {
                            "Continue setup"
                        }),
                    )
                    .clicked()
                {
                    self.surface = Surface::Settings;
                    self.settings_section = 0;
                }
                ui.add_space(14.);
                ui.separator();
                let height = (ui.available_height() - 40.).max(0.);
                egui::ScrollArea::vertical()
                    .id_salt("collection-navigation")
                    .max_height(height)
                    .show(ui, |ui| {
                        ui.label(RichText::new("YOUR COLLECTION").small().weak());
                        for preset in Preset::ALL {
                            if ui
                                .add_sized(
                                    [ui.available_width(), 36.],
                                    egui::Button::new(preset.label())
                                        .selected(
                                            self.preset == preset
                                                && self.surface == Surface::Library,
                                        )
                                        .frame(false),
                                )
                                .clicked()
                            {
                                self.preset = preset;
                                self.surface = Surface::Library;
                                self.refilter();
                            }
                        }
                        if !self.settings.saved_filters.is_empty() {
                            ui.add_space(12.);
                            ui.label("Saved views");
                        }
                        for saved in self.settings.saved_filters.clone() {
                            if ui.button(&saved.name).clicked() {
                                self.query = saved.query;
                                self.preset = saved.preset;
                                self.surface = Surface::Library;
                                self.refilter();
                            }
                        }
                    });
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.label(
                        RichText::new(concat!(
                            "v",
                            env!("CARGO_PKG_VERSION"),
                            " · Your local library"
                        ))
                        .small()
                        .weak(),
                    );
                });
            });
    }
    fn library(&mut self, ui: &mut egui::Ui) {
        if self.selected.is_some() {
            egui::Panel::right("detail")
                .default_size(440.)
                .min_size(340.)
                .show(ui, |ui| self.details(ui));
        }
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
            egui::Frame::group(ui.style())
                .corner_radius(14)
                .inner_margin(14)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if !self.settings.setup_complete {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("Make this library yours").strong());
                            if ui.button("Continue setup").clicked() {
                                self.surface = Surface::Settings;
                                self.settings_section = 0;
                            }
                        });
                    }
                    self.metadata_action(ui);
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
                    self.refilter();
                }
            });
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
                let columns = ((ui.available_width() + 10.) / 174.).floor().max(1.) as usize;
                let rows = self.filtered.len().div_ceil(columns);
                let mut scroll = egui::ScrollArea::vertical().id_salt("library-grid");
                if self.smoke_scroll {
                    scroll =
                        scroll.vertical_scroll_offset(self.started.elapsed().as_secs_f32() * 600.);
                }
                scroll.show_rows(ui, 348., rows, |ui, range| {
                    for row in range {
                        ui.horizontal(|ui| {
                            for col in 0..columns {
                                let index = row * columns + col;
                                if let Some(&game_index) = self.filtered.get(index) {
                                    self.card(ui, game_index);
                                }
                            }
                        });
                    }
                });
            } else {
                egui::ScrollArea::vertical()
                    .id_salt("library-list")
                    .show_rows(ui, 42., self.filtered.len(), |ui, range| {
                        for row in range {
                            if let Some(&index) = self.filtered.get(row) {
                                self.list_row(ui, index);
                            }
                        }
                    });
            }
        });
    }
    fn card(&mut self, ui: &mut egui::Ui, index: usize) {
        let game = self.data.games[index].clone();
        let texture = self.thumbnail(game.thumbnail.as_ref());
        let selected = self.selected.as_ref() == Some(&game.id);
        // Rows are horizontal, but each card must stack its content vertically.
        ui.allocate_ui_with_layout(
            Vec2::new(164., 348.),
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
                        let (rect, response) =
                            ui.allocate_exact_size(Vec2::new(148., 222.), egui::Sense::click());
                        if let Some(texture) = texture {
                            self.paint_texture(ui, texture, rect);
                        } else {
                            ui.painter()
                                .rect_filled(rect, 5., Color32::from_rgb(35, 40, 47));
                            let initials = game
                                .title
                                .split_whitespace()
                                .take(2)
                                .filter_map(|w| w.chars().next())
                                .collect::<String>();
                            ui.painter().text(
                                rect.center(),
                                egui::Align2::CENTER_CENTER,
                                initials,
                                egui::FontId::proportional(34.),
                                Color32::from_rgb(115, 123, 130),
                            );
                        }
                        if response.clicked() {
                            self.select(game.id.clone());
                        }
                        if response.double_clicked() {
                            self.launch_game(&game);
                        }
                        response.context_menu(|ui| {
                            if ui.button("Open details").clicked() {
                                self.select(game.id.clone());
                                ui.close();
                            }
                            if game.has_launch_profile()
                                && ui.button("Launch preferred copy").clicked()
                            {
                                self.launch_game(&game);
                                ui.close();
                            }
                            if ui
                                .button(if game.favorite {
                                    "Remove favorite"
                                } else {
                                    "Favorite"
                                })
                                .clicked()
                            {
                                self.send(Command::Favorite {
                                    game: game.id.clone(),
                                    value: !game.favorite,
                                });
                                ui.close();
                            }
                            if ui.button("Search artwork").clicked() {
                                self.send(Command::Search {
                                    game: game.id.clone(),
                                    provider: "steamgriddb".into(),
                                    kind: ArtworkKind::Grid,
                                });
                                ui.close();
                            }
                        });
                        ui.add_sized(
                            [148., 24.],
                            egui::Label::new(RichText::new(&game.title).strong()).truncate(),
                        )
                        .on_hover_text(&game.title);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(if game.installed() {
                                    "Installed"
                                } else {
                                    "Not installed"
                                })
                                .size(13.)
                                .color(if game.installed() {
                                    Color32::from_rgb(133, 185, 153)
                                } else {
                                    ui.visuals().weak_text_color()
                                }),
                            );
                            if favorite_button(ui, game.favorite).clicked() {
                                self.send(Command::Favorite {
                                    game: game.id.clone(),
                                    value: !game.favorite,
                                });
                            }
                        });
                        ui.add_sized(
                            [148., 18.],
                            egui::Label::new(RichText::new(badges(&game)).size(13.).weak())
                                .truncate(),
                        );
                    });
            },
        );
    }
    fn list_row(&mut self, ui: &mut egui::Ui, index: usize) {
        let game = self.data.games[index].clone();
        ui.horizontal(|ui| {
            let response = ui.add_sized(
                [ui.available_width() * 0.55, 42.],
                egui::Button::new(&game.title)
                    .truncate()
                    .selected(self.selected.as_ref() == Some(&game.id)),
            );
            if response.clicked() {
                self.select(game.id.clone());
            }
            if response.double_clicked() {
                self.launch_game(&game);
            }
            ui.label(badges(&game));
            ui.label(if game.installed() {
                "Installed"
            } else {
                "Not installed"
            });
            if favorite_button(ui, game.favorite).clicked() {
                self.send(Command::Favorite {
                    game: game.id.clone(),
                    value: !game.favorite,
                });
            }
        });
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
    fn details(&mut self, ui: &mut egui::Ui) {
        let Some(game) = self
            .selected
            .as_ref()
            .and_then(|id| self.data.games.iter().find(|g| &g.id == id))
            .cloned()
        else {
            return;
        };
        egui::ScrollArea::vertical()
            .id_salt("game-details")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Game").heading().size(22.));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Close ×").clicked() {
                            self.selected = None;
                        }
                    });
                });
                self.game_hero(ui, &game);
                ui.add_space(10.);
                self.game_overview(ui, &game);
                ui.add_space(6.);
                self.game_completion(ui, &game);
                ui.add_space(4.);
                ui.separator();
                ui.label(RichText::new("Launch").strong());
                ui.label(
                    RichText::new(format!(
                        "BOHCA observed: {} min · store-reported playtime is shown separately",
                        game.observed_seconds / 60
                    ))
                    .small()
                    .weak(),
                );
                ui.label(
                    RichText::new("Store URI launches have unknown playtime.")
                        .small()
                        .weak(),
                );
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
                if ui.button("Add / repair executable profile").clicked() {
                    self.send(Command::PickExecutable(Some(game.id.clone())));
                }
                ui.separator();
                ui.label("Title override");
                ui.text_edit_singleline(&mut self.title_edit);
                if game.title_locked && ui.small_button("Unlock title").clicked() {
                    self.send(Command::UnlockTitle(game.id.clone()));
                }
                ui.label("Tags (comma separated)");
                ui.text_edit_singleline(&mut self.tags_edit);
                ui.label("Description override");
                ui.add(
                    egui::TextEdit::multiline(&mut self.description_edit)
                        .desired_rows(5)
                        .desired_width(f32::INFINITY),
                );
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
                ui.separator();
                ui.label("Metadata & artwork");
                egui::ComboBox::from_id_salt("artwork-kind")
                    .selected_text(self.asset_kind.key())
                    .show_ui(ui, |ui| {
                        for kind in ArtworkKind::ALL {
                            ui.selectable_value(&mut self.asset_kind, kind, kind.key());
                        }
                    });
                if let Some(asset) = game.assets.iter().find(|a| a.kind == self.asset_kind) {
                    if asset.locked {
                        ui.label(
                            RichText::new("User-selected artwork (locked)")
                                .small()
                                .weak(),
                        );
                        if ui.small_button("Allow automatic artwork updates").clicked() {
                            self.send(Command::UnlockArtwork {
                                game: game.id.clone(),
                                kind: self.asset_kind,
                            });
                        }
                    }
                    let (width, height) = self.asset_kind.thumbnail_size();
                    let w = ui.available_width().min(288.);
                    let h = (w * height as f32 / width as f32).min(220.);
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover());
                    if let Some(texture) = self.thumbnail(Some(&asset.thumbnail)) {
                        self.paint_texture(ui, texture, rect);
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Choose artwork").clicked() {
                        self.send(Command::Search {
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
                });
                for (field, value) in &game.metadata {
                    ui.label(RichText::new(field.replace('_', " ")).small().weak());
                    ui.label(value);
                    ui.label(
                        RichText::new(if game.metadata_locked.contains(field) {
                            "User override (locked)"
                        } else {
                            "IGDB"
                        })
                        .small()
                        .weak(),
                    );
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button("Edit structured metadata").clicked() {
                        let values = METADATA_FIELDS
                            .into_iter()
                            .map(|key| {
                                (
                                    key.into(),
                                    game.metadata.get(key).cloned().unwrap_or_default(),
                                )
                            })
                            .collect();
                        self.metadata_editor = Some((game.id.clone(), values));
                    }
                    if ui.small_button("Use provider fields").clicked() {
                        self.send(Command::MetadataOverrides {
                            game: game.id.clone(),
                            values: None,
                        });
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button("Cancel this game's tasks").clicked() {
                        self.send(Command::CancelGame(game.id.clone()));
                    }
                    if ui.small_button("Resume cancelled tasks").clicked() {
                        self.send(Command::ResumeJobs(Some(game.id.clone())));
                    }
                });
                ui.separator();
                ui.label(RichText::new("Store copies & installations").strong());
                for record in &game.records {
                    if let Some(seconds) = record.imported_playtime_seconds {
                        ui.label(format!(
                            "{} reported playtime: {} h {} min",
                            record.source.name(),
                            seconds / 3600,
                            (seconds % 3600) / 60
                        ));
                    }
                    ui.label(format!("{} · {}", record.source.name(), record.source_id));
                    ui.label(RichText::new(record_status(record)).small().weak());
                    if let Some(action) = open_store_action(record)
                        && ui.small_button(action).clicked()
                    {
                        self.send(Command::OpenStore(record.source));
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
                            .small(),
                        );
                    }
                    for (key, value) in &record.identities {
                        ui.label(RichText::new(format!("{key}: {value}")).small());
                    }
                    for path in &record.installations {
                        ui.label(RichText::new(path.display().to_string()).small());
                    }
                    if game.records.len() > 1
                        && ui
                            .small_button(format!("Split {} copy", record.source.name()))
                            .clicked()
                    {
                        self.send(Command::Split(record.id.clone()));
                    }
                }
                ui.separator();
                if ui
                    .small_button("Hide from library (keep files & history)")
                    .clicked()
                {
                    self.send(Command::Hide(game.id.clone()));
                    self.selected = None;
                }
                ui.add_space(4.);
                egui::CollapsingHeader::new("Merge another canonical game").show(ui, |ui| {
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
            .find(|a| a.kind == ArtworkKind::Hero && a.thumbnail.is_file())
            .map(|a| a.thumbnail.clone())
            .or_else(|| {
                game.assets
                    .iter()
                    .find(|a| a.kind == ArtworkKind::Grid && a.thumbnail.is_file())
                    .map(|a| a.thumbnail.clone())
            });
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 132.), egui::Sense::hover());
        match hero.as_ref().and_then(|path| self.thumbnail(Some(path))) {
            Some(texture) => self.paint_texture(ui, texture, rect),
            None => {
                ui.painter()
                    .rect_filled(rect, 10., Color32::from_rgb(30, 35, 44));
            }
        }
        ui.add_space(8.);
        ui.horizontal_top(|ui| {
            let cover = game
                .assets
                .iter()
                .find(|a| a.kind == ArtworkKind::Grid && a.thumbnail.is_file())
                .map(|a| a.thumbnail.clone());
            let (cover_rect, _) =
                ui.allocate_exact_size(Vec2::new(104., 156.), egui::Sense::hover());
            match cover.as_ref().and_then(|path| self.thumbnail(Some(path))) {
                Some(texture) => self.paint_texture(ui, texture, cover_rect),
                None => {
                    ui.painter()
                        .rect_filled(cover_rect, 6., Color32::from_rgb(35, 40, 47));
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
                        egui::FontId::proportional(30.),
                        Color32::from_rgb(115, 123, 130),
                    );
                }
            }
            ui.add_space(8.);
            ui.vertical(|ui| {
                ui.add_sized(
                    [ui.available_width(), 30.],
                    egui::Label::new(RichText::new(&game.title).heading().size(22.)).truncate(),
                )
                .on_hover_text(&game.title);
                ui.label(RichText::new(badges(game)).size(14.).weak());
                ui.label(RichText::new(game_state_line(game)).size(14.));
                ui.add_space(6.);
                ui.horizontal_wrapped(|ui| {
                    if game.has_launch_profile() {
                        if ui
                            .add_sized(
                                [110., 36.],
                                egui::Button::new(RichText::new("Play").color(GOLD)),
                            )
                            .clicked()
                        {
                            self.launch_game(game);
                        }
                    } else {
                        ui.label(RichText::new("Not installed").weak());
                        for record in &game.records {
                            if let Some(action) = open_store_action(record)
                                && ui.small_button(action).clicked()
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
                });
            });
        });
    }
    fn game_overview(&mut self, ui: &mut egui::Ui, game: &Game) {
        ui.label(RichText::new("Overview").strong());
        egui::Grid::new("game-overview")
            .num_columns(2)
            .spacing([18., 6.])
            .show(ui, |ui| {
                let value = |key: &str| {
                    game.metadata
                        .get(key)
                        .cloned()
                        .unwrap_or_else(|| "Unknown".into())
                };
                for (label, value) in [
                    ("Release date", value("release_date")),
                    ("Genres", value("genres")),
                    ("Developer", value("developers")),
                    ("Publisher", value("publishers")),
                    ("Platforms", value("platforms")),
                    ("Rating", value("rating")),
                    (
                        "BOHCA playtime",
                        format!("{} min", game.observed_seconds / 60),
                    ),
                    (
                        "Store-reported playtime",
                        game.records
                            .iter()
                            .filter_map(|r| r.imported_playtime_seconds)
                            .max()
                            .map_or_else(
                                || "Unknown".into(),
                                |s| format!("{} h {} min", s / 3600, (s % 3600) / 60),
                            ),
                    ),
                    (
                        "Last played",
                        game.last_played
                            .map(|t| sources::ago(Some(t)))
                            .unwrap_or_else(|| "Never".into()),
                    ),
                ] {
                    ui.label(RichText::new(label).small().weak());
                    ui.label(value);
                    ui.end_row();
                }
            });
        ui.horizontal_wrapped(|ui| {
            if ui.small_button("Find missing metadata").clicked() {
                self.send(Command::Enqueue {
                    game: game.id.clone(),
                    provider: "steamgriddb".into(),
                    kind: self.asset_kind,
                });
            }
            if ui.small_button("Refresh information").clicked() {
                self.send(Command::Enqueue {
                    game: game.id.clone(),
                    provider: "igdb".into(),
                    kind: ArtworkKind::Grid,
                });
            }
            if ui.small_button("Inspect / correct match").clicked() {
                self.send(Command::Search {
                    game: game.id.clone(),
                    provider: "igdb".into(),
                    kind: ArtworkKind::Grid,
                });
            }
        });
    }
    fn game_completion(&mut self, ui: &mut egui::Ui, game: &Game) {
        ui.label(RichText::new("Completion estimates").strong());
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
                        ui.label(format!("{:.0} h", time.hours()));
                        ui.label(RichText::new(time.origin_label()).small().weak());
                        if ui.small_button("Clear").clicked() {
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
        ui.horizontal_wrapped(|ui| {
            for style in CompletionStyle::ALL {
                if ui.small_button(format!("Set {}", style.label())).clicked() {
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
                                                self.select(id);
                                                self.surface = Surface::Library;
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
                            self.select(game.id.clone());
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
                let mean =
                    self.frame_times.iter().sum::<f64>() / self.frame_times.len().max(1) as f64;
                self.frame_times.sort_by(f64::total_cmp);
                let p95 = self
                    .frame_times
                    .get(
                        (self.frame_times.len() * 95 / 100)
                            .min(self.frame_times.len().saturating_sub(1)),
                    )
                    .copied()
                    .unwrap_or(0.);
                tracing::info!(
                    mean_ui_ms = mean,
                    p95_ui_ms = p95,
                    frames = self.frame_times.len(),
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
    let response = ui.add_sized([24., 20.], egui::Button::new("").small().selected(active));
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), action));
    if ui.is_rect_visible(response.rect) {
        let center = response.rect.center();
        let points = (0..10)
            .map(|i| {
                let angle = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::TAU / 10.;
                let radius = if i % 2 == 0 { 7. } else { 3.2 };
                center + egui::vec2(angle.cos() * radius, angle.sin() * radius)
            })
            .collect();
        let color = if active {
            GOLD
        } else {
            ui.style().interact(&response).fg_stroke.color
        };
        ui.painter().add(egui::Shape::closed_line(
            points,
            egui::Stroke::new(if active { 1.8 } else { 1.2 }, color),
        ));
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
        parts.push(if record.source == Source::Amazon {
            "Owned — live Amazon entitlement".to_owned()
        } else {
            "Owned — verified observation".to_owned()
        });
    } else if record.owned {
        parts.push("Ownership observed historically".to_owned());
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
        "Installed and launchable"
    } else if game.records.iter().any(|r| r.active_owned) {
        "Owned but not installed"
    } else if game.records.iter().any(|r| r.subscription) {
        "Available through subscription"
    } else {
        "Not installed"
    }
}
fn open_store_action(record: &CatalogRecord) -> Option<String> {
    matches!(record.source, Source::Steam | Source::Epic | Source::Gog)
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
