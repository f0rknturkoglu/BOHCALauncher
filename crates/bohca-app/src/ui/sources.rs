use super::*;
pub(super) fn ago(value: Option<i64>) -> String {
    value.map_or_else(
        || "Never".into(),
        |t| format!("{} minutes ago", (now() - t).max(0) / 60),
    )
}
impl App {
    pub(super) fn sources(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui,|ui|{
            ui.heading("Sources");ui.label("Local discovery, account access and subscriptions are separate capabilities.");
            egui::ScrollArea::vertical().show(ui,|ui|{
                for source in Source::ALL {
                    let caps=bohca_connectors::capabilities(source);
                    let state=self.data.sources.iter().find(|s|s.source==source.key()).cloned();
                    let last=self.data.history.iter().find(|r|r.source==source.key()).cloned();
                    egui::Frame::group(ui.style()).inner_margin(12).show(ui,|ui|{
                        ui.horizontal(|ui|{ui.heading(source.name());ui.label(RichText::new(state.as_ref().map_or("Not scanned",|s|s.state.as_str())).color(GOLD));});
                        ui.label(format!("Local: {} · Account: {} · Subscription: {} · Launch: {}",if caps.local{"available"}else{"unsupported"},if source==Source::Amazon{"cached observations; no login/live sync"}else if caps.owned{"Steam Web API"}else{"unsupported"},if caps.subscription{"available"}else{"unsupported"},if caps.launch{"available"}else{"manual EXE profile required"}));
                        if let Some(s)=&state {
                            ui.label(format!("{} source records · Last completed local scan: {} · Last successful account sync: {}",s.records,ago(s.last_local),ago(s.last_account)));
                            if source==Source::Amazon {ui.label(format!("Last cached account observation: {}",ago(s.last_cached_account)));}
                            if let Some(error)=&s.error {ui.colored_label(Color32::from_rgb(232,143,130),error);}
                        }
                        if let Some(run)=&last {ui.label(sync_summary(run));}
                        if last.as_ref().is_some_and(|r|r.scope=="Local"&&r.state=="partial"&&r.error.as_ref().is_some_and(|e|e.contains("Large removal proposal:"))) {
                            let mut confirmed=self.removal_confirm==Some(source);
                            if ui.checkbox(&mut confirmed,"I checked the source/drives and expect these installations to be unavailable").changed(){self.removal_confirm=confirmed.then_some(source);}
                            if ui.add_enabled(confirmed&&state.as_ref().is_none_or(|s|s.state!="running"),egui::Button::new("Rescan and allow large removals")).clicked(){self.send(Command::ScanConfirmed(source));self.removal_confirm=None;}
                        }
                        ui.horizontal_wrapped(|ui|{
                            match source {
                                Source::Manual=>{if ui.button("Add executable").clicked(){self.send(Command::PickExecutable(None));}},
                                Source::Xbox=>{ui.label("Select installed applications; game classification and ownership remain unknown.");if ui.button("Choose applications").clicked(){self.send(Command::Packages);}},
                                _=>{if ui.add_enabled(state.as_ref().is_none_or(|s|s.state!="running"),egui::Button::new("Scan local installations")).clicked(){self.send(Command::Scan(source));}},
                            }
                            if source==Source::Amazon {ui.label("No login/live sync or verified automatic launch. Cached ownership may be stale; add an EXE profile for installed games.");if ui.button("Import Amazon cached account library").clicked(){self.send(Command::AmazonCached);}}
                            if source==Source::Steam && ui.button("Sync Steam account library").clicked(){self.send(Command::SteamOwned);}
                            if let Some(run)=&last && ui.button("Inspect last operation").clicked(){self.select_sync(run.id);}
                        });
                    });ui.add_space(8.);
                }
                ui.separator();ui.heading("Recent synchronization history");
                ui.small("Newest 100 operations. Counts describe records; unavailable counts records that lost their last observed installation. A record can also have updated fields.");
                for run in self.data.history.clone() {
                    if ui.selectable_label(self.history_run==Some(run.id),format!("#{} {} / {} · {}",run.id,run.source,run.scope,run.state)).clicked(){self.select_sync(run.id);}
                    if self.history_run==Some(run.id) {
                        egui::Frame::group(ui.style()).show(ui,|ui|{
                            ui.label(sync_summary(&run));ui.small(format!("Started: {} · Finished: {}",ago(Some(run.started)),ago(run.finished)));
                            if let Some(error)=&run.error {ui.label(error);}
                            if run.count_version==1 {ui.label("Legacy v0.2 history: observed means existing records seen, not meaningful updates. Field-level details were not recorded.");return;}
                            if self.history_fields.is_empty(){ui.label("No field changes on this page. Unchanged observations do not produce field entries.");}
                            for (_,change) in &self.history_fields {
                                ui.collapsing(format!("{} · {} · {}",change.title,change.source_id,change.field),|ui|{
                                    ui.small(format!("{} · Catalog {}",change.kind,change.catalog_id));
                                    ui.label(format!("Previous: {}",change.previous.as_deref().unwrap_or("unknown / absent")));
                                    ui.label(format!("Current: {}",change.current.as_deref().unwrap_or("absent")));
                                });
                            }
                            ui.horizontal(|ui|{
                                if self.history_after>0&&ui.button("First page").clicked(){self.select_sync(run.id);}
                                if self.history_fields.len()==100&&ui.button("Next 100 field changes").clicked(){let after=self.history_fields.last().map_or(0,|v|v.0);self.history_after=after;self.history_fields.clear();self.send(Command::SyncFields{run:run.id,after});}
                            });
                        });
                    }
                }
            });
        });
    }
    pub(super) fn select_sync(&mut self, run: i64) {
        self.history_run = Some(run);
        self.history_after = 0;
        self.history_fields.clear();
        self.send(Command::SyncFields { run, after: 0 });
    }
}
fn sync_summary(run: &SyncRun) -> String {
    if run.count_version == 1 {
        format!(
            "Added {} · Legacy observed {} · Unavailable {}",
            run.added, run.changed, run.unavailable
        )
    } else {
        format!(
            "Added {} · Updated {} · Unchanged {} · Unavailable {}",
            run.added, run.changed, run.unchanged, run.unavailable
        )
    }
}
