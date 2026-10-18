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
impl App {
    pub(super) fn connection_active(&self, id: &str) -> bool {
        !self.settings.offline
            && self.connection_health.get(id).is_some_and(|h| {
                h.status == ConnectionStatus::Active && now() - h.checked_at <= 900
            })
    }
    pub(super) fn connection_status(&self, ui: &mut egui::Ui, id: &str) {
        let check = self.connection_health.get(id);
        let status = if self.settings.offline {
            ConnectionStatus::Offline
        } else {
            check.map_or(ConnectionStatus::Unchecked, |h| {
                if h.status == ConnectionStatus::Active && now() - h.checked_at > 900 {
                    ConnectionStatus::Unchecked
                } else {
                    h.status
                }
            })
        };
        let (label, color) = match status {
            ConnectionStatus::Active => ("Active", Color32::from_rgb(52, 151, 104)),
            ConnectionStatus::NeedsLogin => ("Reconnect required", Color32::from_rgb(205, 90, 77)),
            ConnectionStatus::Unavailable => ("Could not verify", Color32::from_rgb(169, 123, 48)),
            ConnectionStatus::Checking => ("Checking…", ui.visuals().weak_text_color()),
            ConnectionStatus::Offline => ("Offline", ui.visuals().weak_text_color()),
            ConnectionStatus::Unchecked => ("Not verified", ui.visuals().weak_text_color()),
        };
        ui.colored_label(color, label)
            .on_hover_text(check.map_or_else(
            || {
                "A saved credential is not proof of a working connection. Refresh to check online."
                    .into()
            },
            |h| {
                format!(
                    "{}\nChecked {}",
                    h.message,
                    sources::ago(Some(h.checked_at))
                )
            },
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
        ui.horizontal(|ui| {
            ui.label(RichText::new("Connection health").strong().size(18.));
            if ui
                .add_enabled(!self.settings.offline, egui::Button::new("Refresh checks"))
                .clicked()
            {
                self.send(Command::CheckConnections(None));
            }
        });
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
        checks.sort_by(|a, b| a.label.cmp(&b.label));
        if checks.is_empty() {
            ui.weak(if all {"Saved connections will be checked automatically at startup. A green Active status requires an online verification."}else{"No connection issues reported in this session."});
        }
        for check in checks {
            ui.push_id(("connection-health", &check.id), |ui| {
                ui.horizontal_wrapped(|ui| {
                    if let Some(source) = check.source {
                        branding::source_logo(ui, source, 24.);
                    }
                    ui.label(RichText::new(&check.label).strong());
                    self.connection_status(ui, &check.id);
                    let busy = check.status == ConnectionStatus::Checking;
                    if ui
                        .add_enabled(
                            !busy && !self.settings.offline,
                            egui::Button::new("Retry check"),
                        )
                        .clicked()
                    {
                        self.send(Command::CheckConnections(Some(check.id.clone())));
                    }
                    if check.id != "hltb"
                        && matches!(
                            check.status,
                            ConnectionStatus::NeedsLogin | ConnectionStatus::Unavailable
                        )
                        && ui
                            .add_enabled(
                                !busy && !self.settings.offline,
                                egui::Button::new(
                                    if check.source.is_some()
                                        && !matches!(check.id.as_str(), "steam_key" | "itch_key")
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
                if check.status != ConnectionStatus::Active {
                    ui.small(&check.message);
                }
                ui.add_space(8.);
            });
        }
    }
}
