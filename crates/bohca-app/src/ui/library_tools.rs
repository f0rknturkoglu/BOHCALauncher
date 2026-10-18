use super::*;

#[derive(Default)]
pub(super) struct LibraryFilters {
    source: Option<Source>,
    installed: u8,
    tag: String,
    favorite: bool,
    minimum_rating: u8,
}
impl LibraryFilters {
    pub(super) fn accepts(&self, g: &Game) -> bool {
        self.source
            .is_none_or(|source| g.records.iter().any(|r| r.source == source))
            && (self.installed == 0 || g.installed() == (self.installed == 1))
            && (self.tag.is_empty() || g.tags.contains(&self.tag))
            && (!self.favorite || g.favorite)
            && (self.minimum_rating == 0
                || g.metadata
                    .get("user_rating")
                    .and_then(|v| v.parse::<u8>().ok())
                    .is_some_and(|v| v >= self.minimum_rating))
    }
}

impl App {
    pub(super) fn library_filter_bar(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("library-source")
                .selected_text(
                    self.library_filters
                        .source
                        .map_or("All services", Source::name),
                )
                .show_ui(ui, |ui| {
                    changed |= ui
                        .selectable_value(&mut self.library_filters.source, None, "All services")
                        .changed();
                    for source in [
                        Source::Steam,
                        Source::Epic,
                        Source::Gog,
                        Source::Amazon,
                        Source::Xbox,
                        Source::Ubisoft,
                        Source::BattleNet,
                        Source::Itch,
                        Source::Manual,
                    ] {
                        changed |= ui
                            .selectable_value(
                                &mut self.library_filters.source,
                                Some(source),
                                source.name(),
                            )
                            .changed();
                    }
                });
            egui::ComboBox::from_id_salt("library-install")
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
            egui::ComboBox::from_id_salt("library-tag")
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
            if ui.small_button("Reset filters").clicked() {
                self.library_filters = Default::default();
                self.preset = Preset::All;
                self.query.clear();
                changed = true;
            }
        });
        accordion("Manage tags").show(ui, |ui| {
            ui.label("Tag every game in the current filtered view, or rename/remove a tag across your library.");
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.tag_new).hint_text("Tag name").desired_width(180.));
                if ui.add_enabled(!self.tag_new.trim().is_empty() && !self.filtered.is_empty(),egui::Button::new(format!("Add to {} games",self.filtered.len()))).clicked() {
                    self.send(Command::TagView{games:self.filtered.iter().map(|&i|self.data.games[i].id.clone()).collect(),tag:self.tag_new.trim().into()});
                }
            });
            ui.horizontal_wrapped(|ui| {
                egui::ComboBox::from_id_salt("manage-tag").selected_text(if self.tag_old.is_empty(){"Choose existing tag"}else{&self.tag_old}).show_ui(ui,|ui| {for tag in &self.known_tags {if ui.selectable_value(&mut self.tag_old,tag.clone(),tag).changed(){self.tag_confirm=false;}}});
                if ui.add_enabled(!self.tag_old.is_empty() && !self.tag_new.trim().is_empty(),egui::Button::new("Rename / merge tag")).clicked(){self.send(Command::RenameTag{old:self.tag_old.clone(),new:Some(self.tag_new.trim().into())});self.tag_old.clear();}
                ui.checkbox(&mut self.tag_confirm,"Remove from all games");
                if ui.add_enabled(self.tag_confirm && !self.tag_old.is_empty(),egui::Button::new("Remove tag")).clicked(){self.send(Command::RenameTag{old:self.tag_old.clone(),new:None});self.tag_old.clear();self.tag_confirm=false;}
            });
        });
        if changed {
            self.refilter();
            self.library_scroll_offset = 0.;
            self.restore_library_scroll = true;
        }
    }

    pub(super) fn personal_rating(&mut self, ui: &mut egui::Ui, game: &Game) {
        ui.separator();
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
                ("cancelled", "Cancelled"),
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
            if ui
                .button(if self.settings.jobs_paused {
                    "Resume downloads"
                } else {
                    "Pause downloads"
                })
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
                                job.asset_kind.key(),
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
                                job.asset_kind.key(),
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
                        job.asset_kind.key(),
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
            self.open_game_details(game);
        }
    }
}

pub(super) fn chevron(ui: &mut egui::Ui, openness: f32, response: &egui::Response) {
    let center = response.rect.center();
    let angle = openness * std::f32::consts::FRAC_PI_2;
    let rotation = egui::emath::Rot2::from_angle(angle);
    let points = [
        egui::vec2(-3., -5.),
        egui::vec2(2., 0.),
        egui::vec2(-3., 5.),
    ]
    .into_iter()
    .map(|p| center + rotation * p)
    .collect();
    ui.painter().add(egui::Shape::line(
        points,
        egui::Stroke::new(1.8, ui.style().interact(response).fg_stroke.color),
    ));
}
pub(super) fn accordion(text: impl Into<egui::WidgetText>) -> egui::CollapsingHeader {
    egui::CollapsingHeader::new(text).icon(chevron)
}
pub(super) fn sidebar_toggle(ui: &mut egui::Ui, collapsed: bool) -> egui::Response {
    let response = ui.add_sized(
        [ui.available_width().min(184.), 34.],
        egui::Button::new(if collapsed { "" } else { "Collapse sidebar" }).frame(false),
    );
    let center = egui::pos2(response.rect.left() + 12., response.rect.center().y);
    let direction = if collapsed { 1. } else { -1. };
    ui.painter().add(egui::Shape::line(
        vec![
            center + egui::vec2(-3. * direction, -5.),
            center + egui::vec2(2. * direction, 0.),
            center + egui::vec2(-3. * direction, 5.),
        ],
        egui::Stroke::new(2., ui.visuals().text_color()),
    ));
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            ui.is_enabled(),
            if collapsed {
                "Expand sidebar"
            } else {
                "Collapse sidebar"
            },
        )
    });
    response.on_hover_text(if collapsed {
        "Expand sidebar"
    } else {
        "Collapse sidebar"
    })
}
impl App {
    pub(super) fn game_details_right_column(&mut self, ui: &mut egui::Ui, game: &Game) {
        branding::group(
            ui,
            "Videos & trailers",
            "Watch the game's media in your browser.",
            |ui| {
                if let Some(url) = game
                    .metadata
                    .get("trailer_url")
                    .filter(|u| u.starts_with("https://www.youtube.com/watch?v="))
                {
                    ui.hyperlink_to("▶ Watch trailer", url);
                } else {
                    ui.label("No verified trailer is stored yet. Refresh the game's IGDB information from Edit game to look for one.");
                    ui.hyperlink_to(
                        "Find gameplay & trailers",
                        format!(
                            "https://www.youtube.com/results?search_query={}",
                            url_title(&format!("{} official trailer", game.title))
                        ),
                    );
                }
            },
        );
        ui.add_space(12.);
        branding::group(ui, "Your activity", "Playtime observed by BOHCA.", |ui| {
            ui.label(
                RichText::new(format!(
                    "{} h {} min",
                    game.observed_seconds / 3600,
                    (game.observed_seconds % 3600) / 60
                ))
                .size(28.),
            );
            ui.label(
                game.last_played
                    .map(|t| format!("Last played {}", sources::ago(Some(t))))
                    .unwrap_or_else(|| "Not played yet".into()),
            );
            if let Some(score) = game.metadata.get("user_rating") {
                ui.label(format!("My rating · {score}/10"));
            }
        });
    }
}
fn url_title(title: &str) -> String {
    title
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}
