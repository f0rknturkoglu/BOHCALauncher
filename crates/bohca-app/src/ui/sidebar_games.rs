use super::*;
impl App {
    pub(super) fn set_library_view(&mut self, grid: bool) {
        self.settings.grid = grid;
        if grid {
            self.surface = Surface::Library;
            self.restore_library_scroll = true;
        } else {
            self.settings.sidebar_collapsed = false;
            if let Some(id) = self
                .selected
                .clone()
                .filter(|id| self.filtered.iter().any(|&i| self.data.games[i].id == *id))
                .or_else(|| {
                    self.filtered
                        .first()
                        .map(|&i| self.data.games[i].id.clone())
                })
            {
                self.open_game_details(id);
            }
        }
        self.send(Command::Settings(self.settings.clone()));
    }
    pub(super) fn sidebar_games(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.);
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Games · {}", self.filtered.len())).strong());
            if icons::button(ui, icons::Icon::Grid, "", false)
                .on_hover_text("Return to cover grid")
                .clicked()
            {
                self.set_library_view(true);
            }
        });
        let search = ui.add(
            egui::TextEdit::singleline(&mut self.query)
                .hint_text("Search games… Ctrl+F")
                .desired_width(ui.available_width()),
        );
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::F)) {
            search.request_focus();
        }
        if search.changed() {
            self.refilter();
        }
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("sidebar-list-preset")
                .width((ui.available_width() - 90.).max(80.))
                .selected_text(self.preset.label())
                .show_ui(ui, |ui| {
                    for preset in Preset::ALL {
                        if ui
                            .selectable_value(&mut self.preset, preset, preset.label())
                            .changed()
                        {
                            self.refilter();
                        }
                    }
                });
            let is_filter_active = self.library_filters.is_active();
            let filter_text = if is_filter_active {
                "Filters (Active)"
            } else {
                "Filters"
            };
            if ui
                .selectable_label(self.sidebar_filter_open, filter_text)
                .clicked()
            {
                self.sidebar_filter_open = !self.sidebar_filter_open;
            }
        });
        if self.sidebar_filter_open {
            egui::Frame::group(ui.style())
                .corner_radius(8)
                .inner_margin(8)
                .fill(ui.visuals().faint_bg_color)
                .show(ui, |ui| {
                    self.library_filter_bar(ui);
                });
            ui.add_space(4.);
        }
        if !self.settings.saved_filters.is_empty() {
            ui.menu_button("Saved views", |ui| {
                for view in self.settings.saved_filters.clone() {
                    if ui.button(view.name).clicked() {
                        self.query = view.query;
                        self.preset = view.preset;
                        self.refilter();
                        ui.close();
                    }
                }
            });
        }
        ui.add_space(8.);
        egui::ScrollArea::vertical()
            .id_salt("steam-style-game-list")
            .auto_shrink([false, false])
            .show_rows(ui, 36., self.filtered.len(), |ui, range| {
                for row in range {
                    let index = self.filtered[row];
                    let id = self.card_meta[index].id.clone();
                    let title = self.card_meta[index].title.clone();
                    let icon = self.card_meta[index].icon.clone();
                    let texture = self.thumbnail(icon.as_ref());
                    ui.push_id((&id, "sidebar-game"), |ui| {
                        let selected = if self.tag_selection_mode {
                            self.tag_selection.contains(&id)
                        } else {
                            self.selected.as_deref() == Some(&id)
                        };
                        let (row_rect, response) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 36.),
                            egui::Sense::click(),
                        );
                        if selected || response.hovered() {
                            ui.painter().rect_filled(
                                row_rect,
                                8,
                                if selected {
                                    ui.visuals().selection.bg_fill
                                } else {
                                    ui.visuals().widgets.hovered.weak_bg_fill
                                },
                            );
                        }
                        let icon_rect = egui::Rect::from_center_size(
                            egui::pos2(row_rect.left() + 18., row_rect.center().y),
                            Vec2::splat(20.),
                        );
                        if let Some(texture) = texture {
                            self.paint_texture(ui, texture, icon_rect);
                        } else {
                            icons::paint(
                                ui,
                                icons::Icon::Library,
                                icon_rect,
                                ui.visuals().weak_text_color(),
                            );
                        }
                        let text_rect = egui::Rect::from_min_max(
                            row_rect.min + egui::vec2(36., 0.),
                            row_rect.max - egui::vec2(8., 0.),
                        );
                        let mut text_ui = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(text_rect)
                                .layout(egui::Layout::left_to_right(egui::Align::Center)),
                        );
                        text_ui.set_clip_rect(ui.clip_rect().intersect(text_rect));
                        text_ui.add(
                            egui::Label::new(RichText::new(&title).font(if selected {
                                egui::TextStyle::Button.resolve(ui.style())
                            } else {
                                egui::FontId::proportional(14.5)
                            }))
                            .truncate()
                            .selectable(false),
                        );
                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &title)
                        });
                        let response = response.on_hover_text(&title);
                        if self.tag_selection_mode && response.clicked() {
                            if !self.tag_selection.remove(&id) {
                                self.tag_selection.insert(id.clone());
                            }
                        } else if response.double_clicked() {
                            if let Some(game) = self.data.games.get(index).cloned() {
                                self.launch_game(&game);
                            }
                        } else if response.clicked() {
                            self.open_game_details(id.clone());
                        }
                    });
                }
            });
    }
}
