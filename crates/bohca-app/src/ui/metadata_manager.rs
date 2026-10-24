use super::*;
pub(super) struct HltbDialog {
    pub game: String,
    pub query: String,
    pub matches: Vec<bohca_metadata::hltb::HltbMatch>,
    pub loading: bool,
    pub error: Option<String>,
}
impl App {
    pub(super) fn fill_missing(&mut self, games: Vec<String>, all_artwork: bool) {
        self.send(Command::QueueMissing {
            games,
            kinds: if all_artwork {
                ArtworkKind::ALL.to_vec()
            } else {
                ArtworkKind::ALL
                    .into_iter()
                    .zip(self.metadata_kinds)
                    .filter_map(|(k, on)| on.then_some(k))
                    .collect()
            },
            information: all_artwork || self.metadata_information,
            hltb: all_artwork || self.metadata_hltb,
        });
    }
    pub(super) fn metadata_manager(&mut self, ui: &mut egui::Ui) {
        ui.label(
            RichText::new("Metadata & completion times")
                .strong()
                .size(19.),
        );
        ui.weak("Fill gaps in covers, game information and completion estimates.");
        if self.settings.automatic_metadata || self.settings.automatic_hltb {
            ui.label(
                RichText::new(if self.settings.offline {
                    "Automatic downloads will continue when you go online."
                } else if self.settings.jobs_paused {
                    "Automatic downloads are paused."
                } else {
                    "Automatic downloads are enabled. You can also check this view now."
                })
                .small(),
            );
        }
        ui.add_space(6.);
        ui.label(RichText::new("Check this view now").small().strong());
        ui.horizontal_wrapped(|ui| {
            for (i, label) in ["Covers", "Backgrounds", "Logos", "Icons"]
                .into_iter()
                .enumerate()
            {
                ui.checkbox(&mut self.metadata_kinds[i], label);
            }
            ui.checkbox(&mut self.metadata_information, "Descriptions & information");
            ui.checkbox(&mut self.metadata_hltb, "HowLongToBeat");
            if self.metadata_hltb {
                self.connection_status(ui, "hltb");
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    self.loaded
                        && !self.settings.offline
                        && (self.metadata_information
                            || self.metadata_hltb
                            || self.metadata_kinds.contains(&true)),
                    egui::Button::new(format!(
                        "Check missing · {} games in this view",
                        self.filtered.len()
                    )),
                )
                .clicked()
            {
                self.fill_missing(
                    self.filtered
                        .iter()
                        .map(|&i| self.data.games[i].id.clone())
                        .collect(),
                    false,
                );
            }
            if ui.button("Keys & connection status").clicked() {
                self.surface = Surface::Settings;
                self.settings_section = 3;
                self.notifications_open = false;
            }
        });
        if self.settings.offline {
            ui.weak("Offline mode: queue downloads after reconnecting.");
        }
        library_tools::accordion("Missing items by game")
            .id_salt("metadata-gap-browser")
            .show(ui, |ui| {
                let labels = [
                    "All missing",
                    "Covers",
                    "Descriptions",
                    "Icons",
                    "Backgrounds",
                    "Logos",
                    "Completion times",
                ];
                egui::ComboBox::from_id_salt("metadata-gap-filter")
                    .selected_text(labels[self.metadata_gap_filter])
                    .show_ui(ui, |ui| {
                        for (i, label) in labels.into_iter().enumerate() {
                            ui.selectable_value(&mut self.metadata_gap_filter, i, label);
                        }
                    });
                let rows: Vec<_> = self
                    .filtered
                    .iter()
                    .copied()
                    .filter(|&i| {
                        let g = &self.data.games[i];
                        let kinds = self.data.metadata_missing.get(&g.id);
                        let missing = |kind| kinds.is_some_and(|ks| ks.contains(&kind));
                        match self.metadata_gap_filter {
                            1 => missing(ArtworkKind::Grid),
                            2 => g.description.trim().is_empty(),
                            3 => missing(ArtworkKind::Icon),
                            4 => missing(ArtworkKind::Hero),
                            5 => missing(ArtworkKind::Logo),
                            6 => g.completion_times.is_empty(),
                            _ => {
                                kinds.is_some_and(|ks| !ks.is_empty())
                                    || g.needs_information()
                                    || g.completion_times.is_empty()
                            }
                        }
                    })
                    .collect();
                ui.weak(format!("{} games with missing items", rows.len()));
                egui::ScrollArea::vertical()
                    .id_salt("metadata-gap-rows")
                    .max_height(250.)
                    .show_rows(ui, 64., rows.len(), |ui, range| {
                        for row in range {
                            let g = &self.data.games[rows[row]];
                            let id = g.id.clone();
                            let title = g.title.clone();
                            let mut gaps = self
                                .data
                                .metadata_missing
                                .get(&id)
                                .map(|ks| {
                                    ks.iter()
                                        .map(|k| {
                                            if *k == ArtworkKind::Grid {
                                                "cover"
                                            } else {
                                                k.key()
                                            }
                                        })
                                        .collect::<Vec<_>>()
                                })
                                .unwrap_or_default();
                            if g.description.trim().is_empty() {
                                gaps.push("description");
                            } else if g.needs_information() {
                                gaps.push("game information");
                            }
                            if g.completion_times.is_empty() {
                                gaps.push("completion times");
                            }
                            ui.push_id((&id, "metadata-gaps"), |ui| {
                                ui.horizontal(|ui| {
                                    ui.add_sized(
                                        [ui.available_width().max(200.) * 0.48, 22.],
                                        egui::Label::new(&title).truncate(),
                                    )
                                    .on_hover_text(&title);
                                    if ui
                                        .add_enabled(
                                            !self.settings.offline,
                                            egui::Button::new("Fill missing"),
                                        )
                                        .clicked()
                                    {
                                        self.fill_missing(vec![id.clone()], true);
                                    }
                                    if ui.small_button("Edit match").clicked() {
                                        self.notifications_open = false;
                                        self.open_game_details(id.clone());
                                        self.details_edit_open = true;
                                    }
                                });
                                ui.small(gaps.join(" · "));
                            });
                        }
                    });
            });
    }
    pub(super) fn search_completion(&mut self, game: &Game) {
        self.hltb_dialog = Some(HltbDialog {
            game: game.id.clone(),
            query: game.title.clone(),
            matches: vec![],
            loading: true,
            error: None,
        });
        self.send(Command::SearchHltb {
            game: game.id.clone(),
            title: game.title.clone(),
        });
    }
    pub(super) fn hltb_window(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.hltb_dialog.take() else {
            return;
        };
        let mut open = true;
        let mut applied = false;
        egui::Window::new("HowLongToBeat · Choose a game").id(egui::Id::unique("hltb-search"))
            .open(&mut open).default_width(620.).show(ctx,|ui| {
                ui.small("Community completion estimates, separate from your playtime. Manual/imported estimates are preserved.");
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(&mut dialog.query);
                    if ui.add_enabled(!dialog.loading&&!self.settings.offline,egui::Button::new("Search")).clicked(){dialog.loading=true;dialog.error=None;self.send(Command::SearchHltb{game:dialog.game.clone(),title:dialog.query.clone()});}
                });
                if dialog.loading {ui.spinner();}
                if let Some(error)=&dialog.error {ui.colored_label(GOLD,error);}
                egui::ScrollArea::vertical().max_height(400.).show(ui,|ui| {
                    for row in &dialog.matches {
                        ui.push_id(row.id,|ui| {
                            ui.add_space(8.);ui.label(RichText::new(&row.title).strong());
                            ui.small(row.times.iter().map(|t|format!("{} {:.1} h",t.style.label(),t.hours())).collect::<Vec<_>>().join(" · "));
                            ui.horizontal(|ui| {
                                if ui.add_enabled(!row.times.is_empty(),egui::Button::new("Use these estimates")).clicked(){self.send(Command::ApplyHltb{game:dialog.game.clone(),times:row.times.clone()});applied=true;}
                                ui.label(RichText::new(format!("HLTB #{}", row.id)).weak().small());
                            });
                        });
                    }
                    if !dialog.loading&&dialog.error.is_none()&&dialog.matches.is_empty(){ui.weak("No matching game found. Try another title.");}
                });
            });
        if open && !applied {
            self.hltb_dialog = Some(dialog);
        }
    }
}
