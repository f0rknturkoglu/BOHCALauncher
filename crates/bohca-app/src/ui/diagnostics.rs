use super::*;
impl App {
    pub(super) fn storage_diagnostics(&mut self, ui: &mut egui::Ui) {
        library_tools::accordion("Active library & storage")
            .default_open(true)
            .show(ui, |ui| {
                let actual = self.storage_context.as_ref()
                    .map(|s| s.actual_database.display().to_string())
                    .unwrap_or_else(|| "Checking active database…".into());
                ui.small("Actual database in use");
                ui.label(RichText::new(&actual).monospace().size(12.));
                if ui.small_button("Copy active database path").clicked() {
                    ui.ctx().copy_text(actual);
                }
                if let Some(storage) = &self.storage_context {
                    if !storage.resolved {
                        ui.weak("Windows did not resolve the final path; the configured path is shown.");
                    }
                    if storage.virtualized {
                        ui.colored_label(GOLD, "A separate package-virtualized BOHCA library is open.");
                        ui.label("This can happen when a development host starts BOHCA. Your normal desktop library may contain different games and artwork. No database will be moved or merged.");
                        if icons::button(ui, icons::Icon::External, "Open normal desktop library", false).clicked() {
                            self.send(Command::OpenDesktopLibrary);
                        }
                    }
                }
            });
    }
}
