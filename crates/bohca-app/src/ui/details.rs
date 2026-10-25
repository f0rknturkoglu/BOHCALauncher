//! Native detail composition: cinematic identity, primary actions, then reading.
use super::icons::{self, Icon};
use super::*;
impl App {
    pub(super) fn can_launch(&self, game: &Game, profile: &LaunchProfile) -> bool {
        game.launchable(profile)
            && self.data.launch_states.get(&profile.id) == Some(&LaunchAvailability::Ready)
    }
    fn preferred_profile<'a>(&self, game: &'a Game) -> Option<&'a LaunchProfile> {
        game.profiles
            .iter()
            .find(|p| p.preferred)
            .or_else(|| game.profiles.first())
    }
    fn preferred_ready(&self, game: &Game) -> bool {
        self.preferred_profile(game)
            .is_some_and(|p| self.can_launch(game, p))
    }
    fn usability(&self, game: &Game) -> String {
        if let Some(profile) = self.preferred_profile(game) {
            if let Some(state) = self.data.launch_states.get(&profile.id) {
                if *state == LaunchAvailability::Ready
                    || game.installed()
                    || matches!(
                        state,
                        LaunchAvailability::MissingExecutable
                            | LaunchAvailability::MissingWorkingDirectory
                            | LaunchAvailability::ClientUnavailable
                    )
                {
                    return state.label().into();
                }
            } else {
                return "Checking launch target…".into();
            }
        }
        if !game.installed() && game.records.iter().any(|r| r.active_owned) {
            "Not installed".into()
        } else {
            game_state_line(game).into()
        }
    }
    pub(super) fn toggle_favorite(&mut self, id: &str, was_favorite: bool) {
        if let Some(g) = self.data.games.iter_mut().find(|g| g.id == id) {
            g.favorite = !was_favorite;
        }
        if let Some(g) = self.card_meta.iter_mut().find(|g| g.id == id) {
            g.favorite = !was_favorite;
        }
        self.send(Command::Favorite {
            game: id.into(),
            value: !was_favorite,
        });
    }
    fn detail_asset(&mut self, game: &Game, kind: ArtworkKind) -> Option<egui::TextureId> {
        let asset = game.assets.iter().find(|a| a.kind == kind)?;
        self.thumbnail(Some(&asset.path))
            .or_else(|| self.thumbnail(Some(&asset.thumbnail)))
    }
    pub(super) fn game_details_page(&mut self, ui: &mut egui::Ui) {
        let modal = self.hltb_dialog.is_some()
            || self.copy_info.is_some()
            || self.notifications_open
            || self.details_edit_open
            || self.metadata_editor.is_some()
            || self.completion_edit.is_some()
            || self.manual.is_some()
            || self.matches.is_some()
            || self.artwork.is_some();
        if !modal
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
        let pos = self
            .filtered
            .iter()
            .position(|&i| self.data.games.get(i).is_some_and(|g| g.id == game.id));
        let previous = pos
            .and_then(|p| p.checked_sub(1))
            .and_then(|p| self.filtered.get(p))
            .and_then(|&i| self.data.games.get(i))
            .map(|g| g.id.clone());
        let next = pos
            .and_then(|p| self.filtered.get(p + 1))
            .and_then(|&i| self.data.games.get(i))
            .map(|g| g.id.clone());
        egui::CentralPanel::default()
            .frame(branding::page_frame(ui))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if icons::button(ui, Icon::Back, "Library", false)
                        .on_hover_text("Back to library · Esc")
                        .clicked()
                    {
                        self.close_game_details();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_enabled_ui(next.is_some(), |ui| {
                            if icons::button(ui, Icon::Forward, "", false)
                                .on_hover_text("Next game")
                                .clicked()
                                && let Some(id) = next
                            {
                                self.open_game_details(id);
                            }
                        });
                        ui.add_enabled_ui(previous.is_some(), |ui| {
                            if icons::button(ui, Icon::Back, "", false)
                                .on_hover_text("Previous game")
                                .clicked()
                                && let Some(id) = previous
                            {
                                self.open_game_details(id);
                            }
                        });
                    });
                });
                ui.add_space(10.);
                egui::ScrollArea::vertical()
                    .id_salt(("game-details-page", &game.id))
                    .show(ui, |ui| {
                        self.cinematic_header(ui, &game);
                        ui.add_space(24.);
                        let width = ui.available_width();
                        if width >= 820. {
                            let left = (width * 0.61).floor();
                            let gap = 24.;
                            let right = width - left - gap;
                            ui.horizontal_top(|ui| {
                                ui.allocate_ui_with_layout(
                                    egui::vec2(left, 0.),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        ui.set_width(left);
                                        self.details_reading(ui, &game);
                                    },
                                );
                                ui.add_space(gap - ui.spacing().item_spacing.x);
                                ui.allocate_ui_with_layout(
                                    egui::vec2(right, 0.),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        ui.set_width(right);
                                        self.details_secondary(ui, &game);
                                    },
                                );
                            });
                        } else {
                            self.details_reading(ui, &game);
                            ui.add_space(24.);
                            self.details_secondary(ui, &game);
                        }
                        ui.add_space(24.);
                    });
            });
        if self.details_edit_open {
            let mut open = true;
            egui::Window::new("Edit game")
                .id(egui::Id::unique("game-management"))
                .open(&mut open)
                .default_width(720.)
                .default_height(650.)
                .show(ui.ctx(), |ui| {
                    ui.weak(
                        "Your changes, artwork selections and launch profiles stay with this game.",
                    );
                    egui::ScrollArea::vertical()
                        .id_salt("game-management-scroll")
                        .show(ui, |ui| self.game_management(ui, &game));
                });
            self.details_edit_open = open;
        }
    }
    fn cinematic_header(&mut self, ui: &mut egui::Ui, game: &Game) {
        let width = ui.available_width();
        let narrow = width < 820.;
        let cover_w = if narrow {
            (width * 0.27).clamp(140., 195.)
        } else {
            (width * 0.23).clamp(210., 240.)
        };
        let cover_h = cover_w * 1.5;
        let title_font = egui::FontId::new(
            if narrow { 25. } else { 32. },
            egui::FontFamily::Name("BOHCA Strong".into()),
        );
        let title_width = (width - cover_w - 64.).max(100.);
        let title_height = ui
            .painter()
            .layout(
                game.title.clone(),
                title_font.clone(),
                Color32::WHITE,
                title_width,
            )
            .size()
            .y;
        let show_logo = !narrow
            && game.title.chars().count() < 60
            && game.assets.iter().any(|a| a.kind == ArtworkKind::Logo);
        let mut source_rows = 1.;
        let mut row_width = 0.;
        let mut sources = HashSet::new();
        for source in game
            .records
            .iter()
            .map(|r| r.source)
            .filter(|s| sources.insert(*s))
        {
            let name_width = ui
                .painter()
                .layout_no_wrap(
                    source.name().into(),
                    egui::TextStyle::Small.resolve(ui.style()),
                    Color32::WHITE,
                )
                .size()
                .x;
            let chip_width = name_width + 88.;
            if row_width > 0. && row_width + chip_width > title_width {
                source_rows += 1.;
                row_width = 0.;
            }
            row_width += chip_width + 8.;
        }
        let source_height = source_rows * 42.;
        let facts_height = ["release_date", "developers", "genres"]
            .iter()
            .filter(|k| game.metadata.contains_key(**k))
            .count()
            .min(2) as f32
            * 22.;
        let logo_height = if show_logo { 58. } else { 0. };
        let action_height = if title_width < 330. { 80. } else { 40. };
        let content_height = 26.
            + 52.
            + logo_height
            + title_height
            + facts_height
            + source_height
            + action_height
            + 24.
            + 42.;
        let height =
            (cover_h + 44.)
                .max(content_height + 32.)
                .max(if narrow { 300. } else { 360. });
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
        let bg = Color32::from_rgb(23, 28, 36);
        ui.painter().rect_filled(rect, 12, bg);
        let hero_rect = egui::Rect::from_min_size(
            rect.min,
            egui::vec2(width, (width * 0.30).clamp(270., 340.).min(height)),
        );
        if let Some(texture) = self.detail_asset(game, ArtworkKind::Hero) {
            let size = self
                .texture_sizes
                .get(&texture)
                .copied()
                .unwrap_or(hero_rect.size());
            let scale =
                (hero_rect.width() / size.x.max(1.)).max(hero_rect.height() / size.y.max(1.));
            let span = hero_rect.size() / (size * scale);
            let uv = egui::Rect::from_min_max(
                egui::pos2((1. - span.x) / 2., (1. - span.y) / 2.),
                egui::pos2((1. + span.x) / 2., (1. + span.y) / 2.),
            );
            ui.painter().image(texture, hero_rect, uv, Color32::WHITE);
        }
        gradient(ui, rect, Color32::from_black_alpha(85), bg, false);
        gradient(
            ui,
            rect,
            Color32::from_black_alpha(155),
            Color32::from_black_alpha(55),
            true,
        );
        let cover = egui::Rect::from_min_size(
            rect.min + egui::vec2(20., 22.),
            egui::vec2(cover_w, cover_h),
        );
        ui.painter()
            .rect_filled(cover.expand(3.), 7, Color32::from_black_alpha(85));
        if let Some(texture) = self
            .detail_asset(game, ArtworkKind::Grid)
            .or_else(|| self.thumbnail(game.thumbnail.as_ref()))
        {
            self.paint_texture(ui, texture, cover);
        } else {
            ui.painter()
                .rect_filled(cover, 6, Color32::from_rgb(42, 48, 58));
            icons::paint(
                ui,
                Icon::Library,
                egui::Rect::from_center_size(cover.center(), Vec2::splat(48.)),
                Color32::from_gray(118),
            );
        }
        let content = egui::Rect::from_min_max(
            egui::pos2(cover.right() + 24., rect.top() + 26.),
            rect.right_bottom() - egui::vec2(20., 16.),
        );
        let accent = ui.visuals().selection.stroke.color;
        {
            let mut content_ui = ui.new_child(egui::UiBuilder::new().max_rect(content));
            content_ui.set_clip_rect(ui.clip_rect().intersect(rect));
            let ui = &mut content_ui;
            ui.set_max_width(content.width());
            *ui.visuals_mut() = egui::Visuals::dark();
            ui.visuals_mut().override_text_color = Some(Color32::from_rgb(238, 240, 244));
            ui.visuals_mut().selection.stroke.color = accent;
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format!(
                        "Playtime · {} h {} min",
                        game.observed_seconds / 3600,
                        (game.observed_seconds % 3600) / 60
                    ));
                    let (clock, _) = ui.allocate_exact_size(Vec2::splat(18.), egui::Sense::hover());
                    icons::paint(ui, Icon::Clock, clock, ui.visuals().weak_text_color());
                });
            });
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.small(
                        game.last_played
                            .map(|t| format!("Last played {}", sources::ago(Some(t))))
                            .unwrap_or_else(|| "Not played yet".into()),
                    );
                });
            });
            ui.add_space(8.);
            if show_logo && let Some(texture) = self.detail_asset(game, ArtworkKind::Logo) {
                let (logo_rect, _) = ui.allocate_exact_size(
                    egui::vec2(content.width().min(300.), 52.),
                    egui::Sense::hover(),
                );
                self.paint_texture(ui, texture, logo_rect);
                ui.add_space(6.);
            }
            ui.add(egui::Label::new(RichText::new(&game.title).font(title_font)).wrap());
            let facts = ["release_date", "developers"]
                .into_iter()
                .filter_map(|k| game.metadata.get(k))
                .cloned()
                .collect::<Vec<_>>()
                .join("  ·  ");
            if !facts.is_empty() {
                ui.add(
                    egui::Label::new(RichText::new(facts).small().color(Color32::from_gray(206)))
                        .truncate(),
                );
            }
            if let Some(genres) = game.metadata.get("genres") {
                ui.add(
                    egui::Label::new(RichText::new(genres).small().color(Color32::from_gray(206)))
                        .truncate(),
                );
            }
            ui.add_space(8.);
            ui.horizontal_wrapped(|ui| {
                let mut seen = HashSet::new();
                for record in &game.records {
                    if seen.insert(record.source) {
                        let state = provenance(game, record.source);
                        egui::Frame::new()
                            .fill(ui.visuals().faint_bg_color)
                            .corner_radius(8)
                            .inner_margin(egui::Margin::symmetric(8, 3))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.;
                                    branding::source_logo(ui, record.source, 24.);
                                    ui.small(record.source.name());
                                    if self.copy_info_button(ui).on_hover_text(state).clicked() {
                                        self.copy_info = Some(record.id.clone());
                                    }
                                });
                            });
                    }
                }
            });
            ui.add_space(10.);
            ui.horizontal_wrapped(|ui| {
                if self.preferred_ready(game) {
                    let clicked = ui
                        .scope(|ui| {
                            ui.visuals_mut().dark_mode = false;
                            let brightness = (u32::from(accent.r()) * 299
                                + u32::from(accent.g()) * 587
                                + u32::from(accent.b()) * 114)
                                / 1000;
                            ui.visuals_mut().override_text_color = Some(if brightness > 150 {
                                Color32::from_rgb(22, 26, 32)
                            } else {
                                Color32::WHITE
                            });
                            ui.visuals_mut().selection.bg_fill = accent;
                            ui.add(
                                egui::Button::new(RichText::new("▶  Play").font(
                                    egui::FontId::new(
                                        15.,
                                        egui::FontFamily::Name("BOHCA Strong".into()),
                                    ),
                                ))
                                .min_size(Vec2::new(130., 40.))
                                .corner_radius(8),
                            )
                            .clicked()
                        })
                        .inner;
                    if clicked {
                        self.launch_game(game);
                    }
                } else if game.installed()
                    || self.preferred_profile(game).is_some_and(|p| {
                        matches!(
                            self.data.launch_states.get(&p.id),
                            Some(
                                LaunchAvailability::MissingExecutable
                                    | LaunchAvailability::MissingWorkingDirectory
                                    | LaunchAvailability::Invalid
                            )
                        )
                    })
                {
                    if icons::button(ui, Icon::Repair, "Repair launch", false).clicked() {
                        self.details_edit_open = true;
                    }
                } else if let Some(record) = game.records.iter().find(|r| {
                    matches!(
                        r.source,
                        Source::Steam
                            | Source::Epic
                            | Source::Ubisoft
                            | Source::Ea
                            | Source::Xbox
                            | Source::Rockstar
                    ) && !r.source_id.is_empty()
                }) {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(format!("⬇  Install on {}", record.source.name()))
                                    .font(egui::FontId::new(
                                        14.,
                                        egui::FontFamily::Name("BOHCA Strong".into()),
                                    )),
                            )
                            .min_size(Vec2::new(140., 40.))
                            .corner_radius(8),
                        )
                        .on_hover_text(format!(
                            "Launch {} installation protocol directly for this game",
                            record.source.name()
                        ))
                        .clicked()
                    {
                        self.send(Command::InstallGame {
                            source: record.source,
                            source_id: record.source_id.clone(),
                        });
                    }
                } else if let Some(record) =
                    game.records.iter().find(|r| open_store_action(r).is_some())
                    && icons::button(ui, Icon::External, "Open store", false)
                        .on_hover_text(format!(
                            "Open {} · installation and licensing handled by the provider",
                            record.source.name()
                        ))
                        .clicked()
                {
                    self.send(Command::OpenStore(record.source));
                }
                if favorite_button(ui, game.favorite).clicked() {
                    self.toggle_favorite(&game.id, game.favorite);
                }
                if icons::button(ui, Icon::Edit, "Edit game", false).clicked() {
                    self.details_edit_open = true;
                }
            });
            ui.add_space(6.);
            let usability = self.usability(game);
            ui.horizontal(|ui| {
                if usability == "Not installed" {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(15., 15.), egui::Sense::hover());
                    branding::paint_slashed_controller(
                        ui.painter(),
                        rect.center(),
                        14.,
                        ui.visuals().weak_text_color(),
                        Color32::from_rgb(235, 95, 80),
                    );
                }
                ui.label(RichText::new(&usability).small().color(
                    if usability == "Not installed" {
                        ui.visuals().weak_text_color()
                    } else {
                        Color32::from_gray(204)
                    },
                ));
            });
        }
    }
    fn copy_info_button(&self, ui: &mut egui::Ui) -> egui::Response {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(28.), egui::Sense::click());
        let color = ui.style().interact(&response).fg_stroke.color;
        if response.hovered() || response.has_focus() {
            ui.painter().circle_filled(
                rect.center(),
                13.,
                ui.visuals().widgets.hovered.weak_bg_fill,
            );
        }
        if response.has_focus() {
            ui.painter()
                .circle_stroke(rect.center(), 13., ui.visuals().selection.stroke);
        }
        icons::paint(
            ui,
            Icon::Info,
            egui::Rect::from_center_size(rect.center(), Vec2::splat(18.)),
            color,
        );
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), "Copy information")
        });
        response.on_hover_text("Copy information")
    }
    pub(super) fn copy_information(&mut self, ctx: &egui::Context) {
        let Some(record) = self
            .copy_info
            .as_ref()
            .and_then(|id| {
                self.data
                    .games
                    .iter()
                    .flat_map(|g| &g.records)
                    .find(|r| &r.id == id)
            })
            .cloned()
        else {
            self.copy_info = None;
            return;
        };
        let modal = egui::Modal::new(egui::Id::unique("source-copy-information")).show(ctx, |ui| {
            ui.set_width(420_f32.min((ctx.content_rect().width() - 64.).max(200.)));
            ui.horizontal(|ui| {
                branding::source_logo(ui, record.source, 28.);
                ui.heading(format!("{} · Copy information", record.source.name()));
            });
            ui.add_space(8.);
            egui::ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 200.).clamp(120., 360.))
                .show(ui, |ui| {
                    ui.label(record_status(&record));
                    ui.label(format!("Source ID: {}", record.source_id));
                    for (key, value) in &record.identities {
                        ui.small(format!("{key}: {value}"));
                    }
                    for observation in &record.observations {
                        ui.add_space(6.);
                        ui.small(format!(
                            "{} · {} · {}",
                            observation.kind,
                            observation.label(),
                            sources::ago(Some(observation.last_observed))
                        ));
                    }
                    for path in &record.installations {
                        ui.small(path.display().to_string());
                    }
                    if let Some(seconds) = record.imported_playtime_seconds {
                        ui.small(format!(
                            "Store-reported: {} h {} min",
                            seconds / 3600,
                            (seconds % 3600) / 60
                        ));
                    }
                });
            ui.add_space(10.);
            if ui.button("Close").clicked() {
                ui.close();
            }
        });
        if modal.should_close() {
            self.copy_info = None;
        }
    }
    fn details_reading(&mut self, ui: &mut egui::Ui, game: &Game) {
        branding::surface(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if game.description.trim().is_empty() {
                ui.weak("A description will appear when metadata is available.");
                if ui
                    .add_enabled(
                        !self.settings.offline,
                        egui::Button::new("Find game information"),
                    )
                    .clicked()
                {
                    self.send(Command::QueueMissing {
                        games: vec![game.id.clone()],
                        kinds: vec![],
                        information: true,
                        hltb: false,
                    });
                }
            } else {
                ui.label(&game.description);
            }
            if !game.tags.is_empty() {
                ui.add_space(12.);
                ui.horizontal_wrapped(|ui| {
                    for tag in &game.tags {
                        egui::Frame::new()
                            .fill(ui.visuals().faint_bg_color)
                            .corner_radius(6)
                            .inner_margin(egui::Margin::symmetric(8, 4))
                            .show(ui, |ui| {
                                ui.small(tag);
                            });
                    }
                });
            }
        });
        ui.add_space(16.);
        branding::surface(ui).show(ui, |ui| self.game_completion(ui, game));
        ui.add_space(16.);
        branding::surface(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Media").strong().size(19.));
            let url = game
                .metadata
                .get("trailer_url")
                .filter(|s| s.starts_with("https://www.youtube.com/watch?v="))
                .cloned()
                .unwrap_or_else(|| {
                    format!(
                        "https://www.youtube.com/results?search_query={}",
                        encode_query(&format!("{} official trailer", game.title))
                    )
                });
            if icons::button(
                ui,
                Icon::External,
                if game.metadata.contains_key("trailer_url") {
                    "Watch trailer"
                } else {
                    "Find trailer"
                },
                false,
            )
            .clicked()
            {
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
            }
            ui.small("Opens in your browser");
        });
    }
    fn details_secondary(&mut self, ui: &mut egui::Ui, game: &Game) {
        branding::surface(ui).show(ui, |ui| self.personal_rating(ui, game));
        ui.add_space(16.);
        branding::surface(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Store copies").strong().size(19.));
            for record in &game.records {
                ui.horizontal_wrapped(|ui| {
                    branding::source_logo(ui, record.source, 22.);
                    ui.label(RichText::new(record.source.name()).strong());
                    if self.copy_info_button(ui).clicked() {
                        self.copy_info = Some(record.id.clone());
                    }
                });
                if !record.installed
                    && matches!(
                        record.source,
                        Source::Steam
                            | Source::Epic
                            | Source::Ubisoft
                            | Source::Ea
                            | Source::Xbox
                            | Source::Rockstar
                    )
                    && !record.source_id.is_empty()
                    && ui
                        .small_button(format!("Install on {}", record.source.name()))
                        .clicked()
                {
                    self.send(Command::InstallGame {
                        source: record.source,
                        source_id: record.source_id.clone(),
                    });
                }
                if let Some(action) = open_store_action(record)
                    && ui.small_button(action).clicked()
                {
                    self.send(Command::OpenStore(record.source));
                }
                ui.add_space(8.);
            }
        });
        if !game.profiles.is_empty() {
            ui.add_space(16.);
            branding::surface(ui).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Launch profiles").strong().size(19.));
                for profile in &game.profiles {
                    ui.horizontal_wrapped(|ui| {
                        if ui.radio(profile.preferred, &profile.label).clicked() {
                            self.send(Command::Prefer {
                                game: game.id.clone(),
                                profile: profile.id.clone(),
                            });
                        }
                        if self.can_launch(game, profile)
                            && icons::button(ui, Icon::Play, "", false)
                                .on_hover_text("Launch this profile")
                                .clicked()
                        {
                            self.send(Command::Launch {
                                game: game.id.clone(),
                                profile: profile.id.clone(),
                            });
                        }
                    });
                    if let Some(state) = self.data.launch_states.get(&profile.id)
                        && *state != LaunchAvailability::Ready
                    {
                        ui.small(state.label());
                    }
                }
            });
        }
        ui.add_space(16.);
        branding::surface(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            library_tools::accordion("Game facts & activity")
                .default_open(true)
                .show(ui, |ui| self.game_overview(ui, game));
        });
        ui.add_space(16.);
        branding::surface(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("💾 Save game backups").strong().size(19.));
            ui.add_space(4.);
            let detected = self
                .save_backups
                .as_ref()
                .filter(|(id, _, _)| id == &game.id)
                .and_then(|(_, p, _)| p.clone());
            if let Some(path) = &detected {
                ui.label(RichText::new(format!("📁 Save directory: {}", path.display())).weak());
            } else {
                ui.label(
                    RichText::new("📁 Save directory: Auto-detecting in common locations…").weak(),
                );
            }
            ui.add_space(4.);
            ui.horizontal(|ui| {
                if ui.button("➕ Create backup now").clicked() {
                    let custom = if !self.custom_save_dir_input.trim().is_empty() {
                        Some(std::path::PathBuf::from(self.custom_save_dir_input.trim()))
                    } else {
                        None
                    };
                    self.send(Command::CreateSaveBackup {
                        game: game.id.clone(),
                        title: game.title.clone(),
                        source_dir: custom,
                    });
                }
                if ui.small_button("📁 Custom folder…").clicked() {
                    self.custom_save_dir_editing = !self.custom_save_dir_editing;
                }
            });
            if self.custom_save_dir_editing {
                ui.add_space(2.);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.custom_save_dir_input)
                            .hint_text("Absolute path to save folder…")
                            .desired_width(260.),
                    );
                });
            }
            ui.add_space(8.);
            let snapshots = self
                .save_backups
                .as_ref()
                .filter(|(id, _, _)| id == &game.id)
                .map(|(_, _, s)| s.clone())
                .unwrap_or_default();
            if snapshots.is_empty() {
                ui.label(
                    RichText::new("No save backups yet for this game.")
                        .small()
                        .weak()
                        .italics(),
                );
            } else {
                ui.label(
                    RichText::new(format!("Saved snapshots ({})", snapshots.len()))
                        .strong()
                        .small(),
                );
                for snap in snapshots {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&snap.id).strong());
                        ui.label(
                            RichText::new(format!(
                                "· {} · {} files",
                                snap.formatted_size(),
                                snap.file_count
                            ))
                            .weak(),
                        );
                        if ui.small_button("⟲ Restore").clicked() {
                            self.send(Command::RestoreSaveBackup {
                                game: game.id.clone(),
                                snapshot: snap.clone(),
                            });
                        }
                        if ui.small_button("🗑 Delete").clicked() {
                            self.send(Command::DeleteSaveBackup {
                                game: game.id.clone(),
                                snapshot: snap.clone(),
                            });
                        }
                    });
                }
            }
        });
    }
}
fn provenance(game: &Game, source: Source) -> String {
    let records: Vec<_> = game.records.iter().filter(|r| r.source == source).collect();
    let cached = records.iter().any(|r| {
        r.observations
            .iter()
            .any(|o| matches!(o.origin.as_str(), "cached" | "manual"))
    }) && !records.iter().any(|r| {
        r.observations
            .iter()
            .any(|o| matches!(o.origin.as_str(), "native" | "provider"))
    });
    let state = if records.iter().any(|r| r.installed) {
        "Installed"
    } else if cached {
        "Cached / historical"
    } else if records.iter().any(|r| r.active_owned) && records.iter().any(|r| r.subscription) {
        "Owned + subscription"
    } else if records.iter().any(|r| r.active_owned) {
        "Owned"
    } else if records.iter().any(|r| r.subscription) {
        "Subscription"
    } else if records
        .iter()
        .any(|r| r.owned || !r.observations.is_empty())
    {
        "Historical"
    } else {
        "Unknown"
    };

    format!("{} · {state}", source.name())
}
fn gradient(ui: &egui::Ui, rect: egui::Rect, a: Color32, b: Color32, horizontal: bool) {
    let mut mesh = egui::Mesh::default();
    for (pos, color) in [
        (rect.left_top(), a),
        (rect.right_top(), if horizontal { b } else { a }),
        (rect.left_bottom(), if horizontal { a } else { b }),
        (rect.right_bottom(), b),
    ] {
        mesh.colored_vertex(pos, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    ui.painter().add(egui::Shape::mesh(mesh));
}
