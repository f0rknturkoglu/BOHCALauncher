use super::*;

impl App {
    pub(super) fn notification_bell(&mut self, ui: &mut egui::Ui) {
        let failed = self
            .data
            .jobs
            .iter()
            .filter(|j| j.state == "failed")
            .count();
        let active = self
            .data
            .jobs
            .iter()
            .filter(|j| matches!(j.state.as_str(), "running" | "pending"))
            .count();
        let response = icons::button(ui, icons::Icon::Bell, "", self.notifications_open)
            .on_hover_text(format!(
                "Notifications & downloads · {active} active · {failed} failed"
            ));
        let issues = self
            .connection_health
            .values()
            .filter(|h| {
                matches!(
                    h.status,
                    ConnectionStatus::NeedsLogin | ConnectionStatus::Unavailable
                )
            })
            .count();
        let count = if failed + issues > 0 {
            failed + issues
        } else {
            active
        };
        if count > 0 {
            let center = response.rect.right_top() + egui::vec2(-5., 6.);
            ui.painter().circle_filled(
                center,
                9.,
                if failed + issues > 0 {
                    Color32::from_rgb(188, 67, 72)
                } else {
                    Color32::from_rgb(125, 91, 29)
                },
            );
            ui.painter().text(
                center,
                egui::Align2::CENTER_CENTER,
                if count > 99 {
                    "99+".into()
                } else {
                    count.to_string()
                },
                egui::FontId::proportional(10.),
                Color32::WHITE,
            );
        }
        if response.clicked() {
            self.notifications_open = !self.notifications_open;
            if self.notifications_open {
                self.job_filter = if failed > 0 { "failed" } else { "all" }.into();
                self.notification_pos = Some(response.rect.right_top());
            }
        }
    }

    pub(super) fn notification_center(&mut self, ctx: &egui::Context) {
        if !self.notifications_open {
            return;
        }
        if self.copy_info.is_none()
            && self.job_details.is_none()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.notifications_open = false;
            return;
        }
        let mut open = true;
        let default_w = 390_f32.min((ctx.content_rect().width() - 32.).max(260.));
        let default_h = 420_f32.min((ctx.content_rect().height() - 60.).max(240.));
        let mut window = egui::Window::new("Notifications & Tasks")
            .id(egui::Id::unique("notifications-center"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(default_w)
            .max_width(default_w + 20.);
        if let Some(pos) = self.notification_pos {
            let target_x = (pos.x - default_w)
                .clamp(16., (ctx.content_rect().width() - default_w - 16.).max(16.));
            let target_y = if pos.y > ctx.content_rect().center().y {
                (pos.y - default_h - 10.).clamp(
                    16.,
                    (ctx.content_rect().height() - default_h - 16.).max(16.),
                )
            } else {
                (pos.y + 6.).clamp(16., (ctx.content_rect().height() - default_h).max(16.))
            };
            window = window.current_pos(egui::pos2(target_x, target_y));
        }
        window.show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("notifications-scroll")
                .max_height(default_h - 40.)
                .show(ui, |ui| {
                    egui::Frame::new()
                        .fill(ui.visuals().faint_bg_color)
                        .corner_radius(8)
                        .inner_margin(10)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Activity").strong());
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if self.error.is_some()
                                            && ui.small_button("✕ Clear error").clicked()
                                        {
                                            self.error = None;
                                        }
                                    },
                                );
                            });
                            ui.label(RichText::new(&self.status).small().weak());
                            if let Some(error) = &self.error {
                                ui.colored_label(Color32::from_rgb(235, 146, 130), error);
                            }
                        });
                    ui.add_space(8.);
                    library_tools::accordion("Connection alerts")
                        .id_salt("notification-connections")
                        .default_open(true)
                        .show(ui, |ui| self.connection_overview(ui, false));
                    ui.add_space(8.);
                    branding::surface(ui).show(ui, |ui| self.metadata_action(ui));
                    ui.menu_button("Artwork for current library view", |ui| {
                        ui.weak(format!(
                            "{} games in the current filtered view",
                            self.filtered.len()
                        ));
                        for (label, provider, kinds, missing_only) in [
                            (
                                "Queue missing covers",
                                "steamgriddb",
                                vec![ArtworkKind::Grid],
                                true,
                            ),
                            (
                                "Queue all missing artwork kinds",
                                "steamgriddb",
                                ArtworkKind::ALL.to_vec(),
                                true,
                            ),
                            (
                                "Refresh confirmed IGDB matches",
                                "igdb",
                                vec![ArtworkKind::Grid],
                                false,
                            ),
                        ] {
                            if ui
                                .add_enabled(!self.filtered.is_empty(), egui::Button::new(label))
                                .clicked()
                            {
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
                    });
                    library_tools::accordion("Advanced: exact title matching").show(ui, |ui| {
                        if ui
                            .add_enabled(
                                !self.settings.offline && !self.metadata_busy,
                                egui::Button::new("Match exact titles using configured providers"),
                            )
                            .clicked()
                        {
                            self.send(Command::AutoMetadata);
                        }
                    });
                    ui.separator();
                    self.metadata_jobs(ui, true);
                });
        });
        self.notifications_open &= open;
    }
}
