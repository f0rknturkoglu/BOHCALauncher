use super::*;
pub(super) fn key_id(slot: &str) -> &str {
    if slot.starts_with("igdb_") {
        "igdb"
    } else {
        slot
    }
}
pub(super) fn source_id(source: Source) -> &'static str {
    match source {
        Source::Steam => "steam_key",
        Source::Itch => "itch_key",
        _ => source.key(),
    }
}
fn freshness(id: &str) -> i64 {
    if id == "hltb" { 6 * 60 * 60 } else { 15 * 60 }
}
fn checked_ago(time: i64) -> String {
    let age = (now() - time).max(0);
    match age {
        0..60 => "Checked just now".into(),
        60..3600 => format!("Checked {} min ago", age / 60),
        _ => format!("Checked {} h ago", age / 3600),
    }
}
impl App {
    fn current_connection_status(&self, id: &str) -> ConnectionStatus {
        if self.settings.offline {
            return ConnectionStatus::Offline;
        }
        self.connection_health
            .get(id)
            .map_or(ConnectionStatus::Unchecked, |h| {
                if h.status == ConnectionStatus::Active && now() - h.checked_at > freshness(id) {
                    ConnectionStatus::Unchecked
                } else {
                    h.status
                }
            })
    }
    pub(super) fn connection_active(&self, id: &str) -> bool {
        self.current_connection_status(id) == ConnectionStatus::Active
    }
    pub(super) fn connection_status(&self, ui: &mut egui::Ui, id: &str) {
        let status = self.current_connection_status(id);
        let dark = ui.visuals().dark_mode;
        let (label, color) = match status {
            ConnectionStatus::Active => (
                "Active",
                if dark {
                    Color32::from_rgb(113, 211, 157)
                } else {
                    Color32::from_rgb(27, 123, 78)
                },
            ),
            ConnectionStatus::NeedsLogin => (
                "Reconnect required",
                if dark {
                    Color32::from_rgb(243, 149, 137)
                } else {
                    Color32::from_rgb(175, 64, 53)
                },
            ),
            ConnectionStatus::Unavailable => (
                "Retry scheduled",
                if dark {
                    Color32::from_rgb(228, 191, 121)
                } else {
                    Color32::from_rgb(137, 96, 28)
                },
            ),
            ConnectionStatus::Checking => ("Checking…", ui.visuals().weak_text_color()),
            ConnectionStatus::Offline => ("Offline", ui.visuals().weak_text_color()),
            ConnectionStatus::Unchecked => ("Not verified", ui.visuals().weak_text_color()),
        };
        let response = egui::Frame::NONE
            .fill(color.gamma_multiply(if dark { 0.10 } else { 0.07 }))
            .corner_radius(6)
            .inner_margin(egui::Margin::symmetric(7, 3))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.;
                    if status == ConnectionStatus::Checking {
                        ui.add(egui::Spinner::new().size(11.));
                    } else {
                        let (dot, _) =
                            ui.allocate_exact_size(egui::vec2(5., 5.), egui::Sense::hover());
                        ui.painter().circle_filled(dot.center(), 2.5, color);
                    }
                    ui.label(RichText::new(label).size(12.).color(color));
                });
            })
            .response;
        response.on_hover_text(self.connection_health.get(id).map_or_else(
            || "Save your credentials to check access automatically. Refresh checks the connection again.".into(),
            |h| format!("{}\n{}", h.message, checked_ago(h.checked_at)),
        ));
    }
    pub(super) fn connection_repair(&mut self, id: &str, source: Option<Source>) {
        if matches!(id, "steamgriddb" | "igdb" | "steam_key" | "itch_key") {
            self.surface = Surface::Settings;
            self.settings_section = 3;
            self.notifications_open = false;
        } else if let Some(source) = source {
            self.send(Command::ConnectAccount {
                source,
                interactive: true,
            });
        }
    }
    pub(super) fn connection_overview(&mut self, ui: &mut egui::Ui, all: bool) {
        let checking = self
            .connection_health
            .values()
            .any(|h| h.status == ConnectionStatus::Checking);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Connection health").strong().size(18.));
            if ui
                .add_enabled(
                    !self.settings.offline && !checking,
                    egui::Button::new("Check now"),
                )
                .clicked()
            {
                self.send(Command::CheckConnections(None));
            }
        });
        let active = self
            .connection_health
            .keys()
            .filter(|id| self.connection_active(id))
            .count();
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
        ui.weak(if self.settings.offline {
            "Offline mode · checks will resume when you go online".into()
        } else if self.connection_health.is_empty() {
            "Saved connections are verified in the background".into()
        } else {
            format!(
                "{active} active · {issues} need attention{}",
                if checking {
                    " · checking access…"
                } else {
                    ""
                }
            )
        });
        ui.add_space(10.);
        let mut checks: Vec<_> = self
            .connection_health
            .values()
            .filter(|h| {
                all || matches!(
                    h.status,
                    ConnectionStatus::NeedsLogin | ConnectionStatus::Unavailable
                )
            })
            .cloned()
            .collect();
        checks.sort_by(|a, b| {
            let priority = |h: &ConnectionHealth| match h.status {
                ConnectionStatus::NeedsLogin => 0,
                ConnectionStatus::Unavailable => 1,
                ConnectionStatus::Unchecked => 2,
                ConnectionStatus::Checking => 3,
                _ => 4,
            };
            priority(a)
                .cmp(&priority(b))
                .then_with(|| a.label.cmp(&b.label))
        });
        if checks.is_empty() && !all && !self.connection_health.is_empty() {
            ui.weak("Your connections have no reported issues.");
        }
        for check in checks {
            ui.push_id(("connection-health", &check.id), |ui| {
                egui::Frame::NONE
                    .fill(ui.visuals().faint_bg_color)
                    .corner_radius(10)
                    .inner_margin(12)
                    .show(ui, |ui| {
                        ui.set_min_width((ui.available_width()).max(0.));
                        ui.horizontal_wrapped(|ui| {
                            if let Some(source) = check.source {
                                branding::source_logo(ui, source, 22.);
                            }
                            ui.label(RichText::new(&check.label).strong());
                            self.connection_status(ui, &check.id);
                            ui.small(checked_ago(check.checked_at));
                        });
                        let status = self.current_connection_status(&check.id);
                        if !matches!(
                            status,
                            ConnectionStatus::Active | ConnectionStatus::Checking
                        ) {
                            ui.add_space(5.);
                            ui.label(
                                RichText::new(&check.message)
                                    .small()
                                    .color(ui.visuals().weak_text_color()),
                            );
                        }
                        if status != ConnectionStatus::Active {
                            ui.add_space(8.);
                            ui.horizontal_wrapped(|ui| {
                                let busy = status == ConnectionStatus::Checking;
                                if ui
                                    .add_enabled(
                                        !busy && !self.settings.offline,
                                        egui::Button::new("Retry check"),
                                    )
                                    .clicked()
                                {
                                    self.send(Command::CheckConnections(Some(check.id.clone())));
                                }
                                // A transient service error is not evidence the user must log in again.
                                if check.id != "hltb"
                                    && matches!(
                                        status,
                                        ConnectionStatus::NeedsLogin | ConnectionStatus::Unchecked
                                    )
                                    && ui
                                        .add_enabled(
                                            !busy && !self.settings.offline,
                                            egui::Button::new(
                                                if check.source.is_some()
                                                    && !matches!(
                                                        check.id.as_str(),
                                                        "steam_key" | "itch_key"
                                                    )
                                                {
                                                    "Reconnect"
                                                } else {
                                                    "Update key"
                                                },
                                            ),
                                        )
                                        .clicked()
                                {
                                    self.connection_repair(&check.id, check.source);
                                }
                            });
                        }
                    });
                ui.add_space(8.);
            });
        }
    }
}
