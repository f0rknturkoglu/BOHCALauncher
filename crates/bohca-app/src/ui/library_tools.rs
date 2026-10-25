use super::*;

#[derive(Default)]
pub(super) struct LibraryFilters {
    source: Option<Source>,
    installed: u8,
    pub(super) tag: String,
    favorite: bool,
    minimum_rating: u8,
}
impl LibraryFilters {
    pub(super) fn source(&self) -> Option<Source> {
        self.source
    }
    pub(super) fn is_active(&self) -> bool {
        self.source.is_some()
            || self.installed != 0
            || !self.tag.is_empty()
            || self.favorite
            || self.minimum_rating > 0
    }
    pub(super) fn accepts(&self, g: &Game) -> bool {
        source_install_matches(g, self.source, self.installed)
            && (self.tag.is_empty() || g.tags.contains(&self.tag))
            && (!self.favorite || g.favorite)
            && (self.minimum_rating == 0
                || g.metadata
                    .get("user_rating")
                    .and_then(|v| v.parse::<u8>().ok())
                    .is_some_and(|v| v >= self.minimum_rating))
    }
}

pub(super) fn source_install_matches(game: &Game, source: Option<Source>, installed: u8) -> bool {
    if let Some(source) = source {
        if !game.records.iter().any(|r| r.source == source) {
            return false;
        }
        let any_installed = game
            .records
            .iter()
            .any(|r| r.source == source && r.installed);
        installed == 0 || any_installed == (installed == 1)
    } else {
        installed == 0 || game.installed() == (installed == 1)
    }
}

impl App {
    pub(super) fn library_filter_bar(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(18.), egui::Sense::hover());
            icons::paint(
                ui,
                icons::Icon::Filter,
                rect,
                ui.visuals().weak_text_color(),
            );
            ui.label(RichText::new("Services:").strong());
            let all_selected = self.library_filters.source.is_none();
            if ui.selectable_label(all_selected, "All").clicked() {
                self.library_filters.source = None;
                changed = true;
            }
            for source in [
                Source::Steam,
                Source::Epic,
                Source::Gog,
                Source::Amazon,
                Source::Xbox,
                Source::Ubisoft,
                Source::BattleNet,
                Source::Itch,
                Source::Ea,
                Source::Rockstar,
                Source::Manual,
            ] {
                let selected = self.library_filters.source == Some(source);
                if ui.selectable_label(selected, source.name()).clicked() {
                    self.library_filters.source = if selected { None } else { Some(source) };
                    if matches!(
                        self.preset,
                        Preset::SteamOwned
                            | Preset::EpicOwned
                            | Preset::GogOwned
                            | Preset::AmazonOwned
                            | Preset::XboxOwned
                            | Preset::UbisoftLibrary
                            | Preset::BattleNetLibrary
                            | Preset::ItchOwned
                            | Preset::EaLibrary
                            | Preset::RockstarLibrary
                    ) {
                        self.preset = Preset::All;
                    }
                    changed = true;
                }
            }
        });
        ui.add_space(6.);
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt(ui.scope_id().with("library-install"))
                .selected_text(
                    ["Any installation", "Installed", "Not installed"]
                        [self.library_filters.installed as usize],
                )
                .show_ui(ui, |ui| {
                    for (i, label) in ["Any installation", "Installed", "Not installed"]
                        .into_iter()
                        .enumerate()
                    {
                        changed |= ui
                            .selectable_value(&mut self.library_filters.installed, i as u8, label)
                            .changed();
                    }
                });
            egui::ComboBox::from_id_salt(ui.scope_id().with("library-tag"))
                .selected_text(if self.library_filters.tag.is_empty() {
                    "All tags"
                } else {
                    &self.library_filters.tag
                })
                .show_ui(ui, |ui| {
                    changed |= ui
                        .selectable_value(&mut self.library_filters.tag, String::new(), "All tags")
                        .changed();
                    for tag in &self.known_tags {
                        changed |= ui
                            .selectable_value(&mut self.library_filters.tag, tag.clone(), tag)
                            .changed();
                    }
                });
            changed |= ui
                .checkbox(&mut self.library_filters.favorite, "Favorites only")
                .changed();
            changed |= ui
                .add(
                    egui::DragValue::new(&mut self.library_filters.minimum_rating)
                        .range(0..=10)
                        .prefix("My rating ≥ "),
                )
                .on_hover_text("0 includes unrated games")
                .changed();
            if ui
                .button(RichText::new("✕ Reset all").small())
                .on_hover_text("Reset all filters and presets to All")
                .clicked()
            {
                self.library_filters = Default::default();
                self.preset = Preset::All;
                self.query.clear();
                changed = true;
            }
        });
        accordion(if self.tag_selection_mode { format!("Tags · {} selected", self.tag_selection.len()) } else { "Tags".into() }).show(ui, |ui| {
            ui.label("Open a game → Edit game to edit its tags. To tag several games, select them first.");
            ui.horizontal_wrapped(|ui| {
                if ui.selectable_label(self.tag_selection_mode, if self.tag_selection_mode { "Finish selecting" } else { "Select games" }).clicked() {
                    self.tag_selection_mode = !self.tag_selection_mode;
                    if !self.tag_selection_mode { self.tag_selection.clear(); }
                }
                ui.label(format!("{} selected", self.tag_selection.len()));
                if !self.tag_selection.is_empty() && ui.small_button("Clear selection").clicked() { self.tag_selection.clear(); }
            });
            if self.tag_selection_mode {
                ui.weak("Click covers or checkboxes. Only explicitly selected, visible games will receive the tag.");
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.tag_new).hint_text("Tag name").desired_width(180.));
                    if ui.add_enabled(!self.tag_new.trim().is_empty() && !self.tag_selection.is_empty(),
                        egui::Button::new(format!("Apply to {} selected games", self.tag_selection.len()))).clicked() {
                        self.send(Command::TagView { games: self.tag_selection.iter().cloned().collect(), tag: self.tag_new.trim().into() });
                    }
                });
            }
            accordion("Rename or remove a library tag").show(ui, |ui| {
                ui.weak("These actions change the tag definition throughout your library.");
                egui::ComboBox::from_id_salt("manage-tag")
                    .selected_text(if self.tag_old.is_empty() { "Choose existing tag" } else { &self.tag_old })
                    .show_ui(ui, |ui| {
                        for tag in &self.known_tags {
                            if ui.selectable_value(&mut self.tag_old, tag.clone(), tag).changed() { self.tag_confirm = false; }
                        }
                    });
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.tag_new).hint_text("New tag name").desired_width(180.));
                    if ui.add_enabled(!self.tag_old.is_empty() && !self.tag_new.trim().is_empty(), egui::Button::new("Rename / merge tag")).clicked() {
                        self.send(Command::RenameTag { old: self.tag_old.clone(), new: Some(self.tag_new.trim().into()) });
                        self.tag_old.clear();
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut self.tag_confirm, "Remove this tag from every game that has it");
                    if ui.add_enabled(self.tag_confirm && !self.tag_old.is_empty(), egui::Button::new("Remove tag")).clicked() {
                        self.send(Command::RenameTag { old: self.tag_old.clone(), new: None });
                        self.tag_old.clear();
                        self.tag_confirm = false;
                    }
                });
            });
        });
        if changed {
            self.refilter();
            self.library_scroll_offset = 0.;
            self.restore_library_scroll = true;
        }
    }

    pub(super) fn personal_rating(&mut self, ui: &mut egui::Ui, game: &Game) {
        ui.label(RichText::new("My rating").strong());
        ui.small(
            "Your score is separate from the community rating and survives metadata refreshes.",
        );
        let current = game
            .metadata
            .get("user_rating")
            .and_then(|v| v.parse::<u8>().ok());
        ui.horizontal_wrapped(|ui| {
            for score in 1..=10 {
                if ui
                    .selectable_label(current == Some(score), score.to_string())
                    .clicked()
                {
                    self.send(Command::Rate {
                        game: game.id.clone(),
                        score: Some(score),
                    });
                }
            }
            if current.is_some() && ui.small_button("Clear rating").clicked() {
                self.send(Command::Rate {
                    game: game.id.clone(),
                    score: None,
                });
            }
        });
    }

    pub(super) fn metadata_jobs(&mut self, ui: &mut egui::Ui, compact: bool) {
        let failed = self
            .data
            .jobs
            .iter()
            .filter(|j| j.state == "failed")
            .count();
        ui.label(format!("{} tasks · {failed} failed", self.data.jobs.len()));
        ui.horizontal_wrapped(|ui| {
            for (state, label) in [
                ("failed", "Failed"),
                ("pending", "Queued"),
                ("running", "Downloading"),
                ("completed", "Completed"),
                ("cancelled", "Cancelled / resolved"),
                ("all", "All tasks"),
            ] {
                ui.selectable_value(&mut self.job_filter, state.into(), label);
            }
        });
        ui.add(
            egui::TextEdit::singleline(&mut self.job_query)
                .hint_text("Search game, provider or error…")
                .desired_width(ui.available_width()),
        );
        ui.horizontal_wrapped(|ui| {
            if icons::button(
                ui,
                if self.settings.jobs_paused {
                    icons::Icon::Download
                } else {
                    icons::Icon::Pause
                },
                if self.settings.jobs_paused {
                    "Resume downloads"
                } else {
                    "Pause downloads"
                },
                false,
            )
            .clicked()
            {
                self.send(Command::PauseJobs(!self.settings.jobs_paused));
            }
            if ui
                .add_enabled(failed > 0, egui::Button::new("Retry all failed"))
                .clicked()
            {
                self.send(Command::RetryFailed);
            }
            if ui.button("Full download log").clicked() {
                self.notifications_open = false;
                self.surface = Surface::Settings;
                self.settings_section = 5;
            }
        });
        let titles: HashMap<_, _> = self
            .card_meta
            .iter()
            .map(|g| (g.id.as_str(), g.title.as_str()))
            .collect();
        let query = self.job_query.to_lowercase();
        let rows: Vec<_> = self
            .data
            .jobs
            .iter()
            .enumerate()
            .filter(|(_, j)| {
                (self.job_filter == "all" || j.state == self.job_filter)
                    && (query.is_empty()
                        || titles
                            .get(j.game_id.as_str())
                            .copied()
                            .unwrap_or("")
                            .to_lowercase()
                            .contains(&query)
                        || j.provider.contains(&query)
                        || j.error
                            .as_deref()
                            .unwrap_or("")
                            .to_lowercase()
                            .contains(&query))
            })
            .map(|(i, _)| i)
            .collect();
        ui.weak(format!("{} matching tasks · newest first", rows.len()));
        if rows.is_empty() {
            ui.label("No tasks match this filter.");
            return;
        }
        let mut selected = None;
        egui::ScrollArea::vertical()
            .id_salt(("download-log", compact))
            .max_height(if compact { 230. } else { 600. })
            .show_rows(ui, 124., rows.len(), |ui, range| {
                for row in range {
                    let job = &self.data.jobs[rows[row]];
                    let title = titles
                        .get(job.game_id.as_str())
                        .copied()
                        .unwrap_or("Unavailable game");
                    ui.push_id(job.id, |ui| {
                        ui.horizontal(|ui| {
                            if ui.small_button(title).clicked() {
                                selected = Some(job.game_id.clone());
                            }
                            ui.weak(format!(
                                "{} · {} · {} · attempt {}",
                                job.provider,
                                job_kind(job),
                                job.state,
                                job.attempts
                            ));
                        });
                        let error = job.error.as_deref().unwrap_or("No error reported");
                        ui.add(egui::Label::new(error).truncate())
                            .on_hover_text(error);
                        if ui.small_button("Full details").clicked() {
                            self.job_details = Some(job.id);
                        }
                        if ui.small_button("Copy task details").clicked() {
                            ui.ctx().copy_text(format!(
                                "{title}\n{} / {} / {} / attempt {}\n{error}",
                                job.provider,
                                job_kind(job),
                                job.state,
                                job.attempts
                            ));
                        }
                    });
                }
            });
        if let Some(job) = self
            .job_details
            .and_then(|id| self.data.jobs.iter().find(|j| j.id == id))
            .cloned()
        {
            let mut open = true;
            egui::Window::new("Download task details")
                .open(&mut open)
                .default_width(620.)
                .show(ui.ctx(), |ui| {
                    ui.heading(
                        titles
                            .get(job.game_id.as_str())
                            .copied()
                            .unwrap_or("Unavailable game"),
                    );
                    ui.label(format!(
                        "Task #{} · {} · {} · {} · attempt {}",
                        job.id,
                        job.provider,
                        job_kind(&job),
                        job.state,
                        job.attempts
                    ));
                    let mut details = job
                        .error
                        .clone()
                        .unwrap_or_else(|| "No error reported".into());
                    egui::ScrollArea::vertical()
                        .max_height(360.)
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::multiline(&mut details)
                                    .interactive(false)
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(6),
                            );
                        });
                    if ui.button("Copy full details").clicked() {
                        ui.ctx().copy_text(details);
                    }
                });
            if !open {
                self.job_details = None;
            }
        }
        if let Some(game) = selected {
            self.notifications_open = false;
            self.open_game_details(game);
        }
    }
}

pub(super) fn chevron(ui: &mut egui::Ui, openness: f32, response: &egui::Response) {
    let color = ui.style().interact(response).fg_stroke.color;
    let center = response.rect.center();
    let size = 4.2;
    let angle = openness * std::f32::consts::FRAC_PI_2;
    let cos = angle.cos();
    let sin = angle.sin();
    let rotate = |x: f32, y: f32| -> egui::Pos2 {
        egui::pos2(center.x + x * cos - y * sin, center.y + x * sin + y * cos)
    };
    let p1 = rotate(-size * 0.6, -size);
    let p2 = rotate(size * 0.6, 0.0);
    let p3 = rotate(-size * 0.6, size);
    let stroke = egui::Stroke::new(2.0, color);
    ui.painter().line_segment([p1, p2], stroke);
    ui.painter().line_segment([p2, p3], stroke);
}
pub(super) fn accordion(text: impl Into<egui::WidgetText>) -> egui::CollapsingHeader {
    egui::CollapsingHeader::new(text).icon(chevron)
}

fn job_kind(job: &Job) -> &str {
    match job.provider.as_str() {
        "information" | "igdb" => "description & information",
        "hltb" => "completion times",
        _ => {
            if job.asset_kind == ArtworkKind::Grid {
                "cover"
            } else {
                job.asset_kind.key()
            }
        }
    }
}
