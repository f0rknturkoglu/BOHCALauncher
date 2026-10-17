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
                    let account_caps=bohca_connectors::account_capabilities(source);
                    let account=self.data.accounts.iter().find(|a|a.source==source).cloned();
                    let state=self.data.sources.iter().find(|s|s.source==source.key()).cloned();
                    let last=self.data.history.iter().find(|r|r.source==source.key()).cloned();
                    egui::Frame::group(ui.style()).inner_margin(12).show(ui,|ui|{
                        super::branding::provider_heading(ui,source,state.as_ref().map_or("Not scanned",|s|s.state.as_str())); ui.add_space(10.);
                        ui.label(format!("Local: {} · Account: {} · Subscription: {} · Launch: {}",if caps.local{"available"}else{"unsupported"},if source==Source::Amazon{"live Amazon game library"}else if source==Source::Epic{"BOHCA native sign-in"}else if source==Source::Gog{"isolated GOG web session"}else if source==Source::Xbox{"Store licenses + PC Game Pass"}else if source==Source::Itch{"official itch.io API"}else if caps.owned{"Steam Web API"}else{"unsupported"},if caps.subscription{"available"}else{"unsupported"},if caps.launch{"available"}else{"manual EXE profile required"}));
                        let (owned,installed,uninstalled)=self.data.counts.get(source.key()).copied().unwrap_or_default();
                        ui.label(format!("{owned} positive ownership observations in active scope · {installed} installed · {uninstalled} observed owned/uninstalled"));
                        ui.small(account_caps.limitation);
                        if matches!(source,Source::Steam|Source::Amazon|Source::Xbox|Source::Itch) { self.account_access(ui,source); ui.add_space(8.); }
                        if account_caps.manual_import {
                            let busy=self.account_busy.contains(&source)||state.as_ref().is_some_and(|s|s.state=="running");
                            let current=self.account_progress.get(&source).cloned();
                            let auth_state=current.as_ref().map(|p|p.state).or_else(||account.as_ref().map(|a|a.state)).unwrap_or(AccountState::NotConnected);
                            ui.label(format!("Authentication: {auth_state:?}")); if self.settings.offline {ui.small("Offline: saved observations remain available; account verification is paused.");}
                            if let Some(p)=current {ui.label(p.message);}
                            if let Some(a)=&account {
                                ui.label(format!("{}: {}",if a.mode==ConnectionMode::Legendary{"Previous account (historical)"}else{"Account"},a.label));
                                ui.small(format!("Last verification: {} · Last inventory: {} · Complete requested query: {}",ago(a.verified_at),ago(a.last_sync),a.complete));
                                ui.collapsing("Connection details",|ui|{ui.small(format!("Stored scope: {} · {:?} · Identity: {}",a.account_key,a.mode,a.identity_kind));});
                                if let Some(error)=&a.error {ui.label(error);}
                            }
                            ui.horizontal_wrapped(|ui|{
                                if ui.add_enabled(!busy && !self.settings.offline,egui::Button::new(if source==Source::Epic{"Connect Epic Account"}else{"Connect GOG Account"})).clicked(){self.send(Command::ConnectAccount{source,interactive:true});}
                                if ui.add_enabled(!busy && !self.settings.offline,egui::Button::new("Verify & sync saved session")).clicked(){self.send(Command::ConnectAccount{source,interactive:false});}
                                if source==Source::Gog && busy && ui.button("Signed in — verify & sync").clicked(){self.send(Command::VerifyGog);}
                                if ui.add_enabled(busy,egui::Button::new("Cancel operation")).clicked(){self.send(Command::CancelSource(source));}
                                if ui.add_enabled((!busy||self.account_busy.contains(&source)) && (account.is_some()||source==Source::Gog),egui::Button::new("Disconnect from BOHCA")).clicked(){self.send(Command::DisconnectAccount(source));}
                            });
                            if source==Source::Gog {
                                ui.small("Sign in in BOHCA's GOG window. BOHCA checks its session automatically without navigating away from login/MFA. The window closes after identity verification; inventory sync continues in the background. Signed in — verify & sync remains a fallback. Closing cancels. The session belongs only to BOHCA. Google redirects have protocol checks; live Google/MFA acceptance is pending. Apple and other unverified providers are unavailable.");
                                if let Some(coverage)=self.data.history.iter().find(|r|r.source==source.key() && r.scope=="Account" && r.error.as_ref().is_some_and(|s|s.starts_with("GOG coverage:"))) {
                                    ui.label(format!("Last verified query coverage ({})",ago(coverage.finished)));
                                    if let Some(text)=&coverage.error {ui.small(text);}
                                }
                            }
                            ui.collapsing("Advanced: import an existing JSON snapshot (unverified)",|ui|{
                            ui.horizontal_wrapped(|ui|{
                                ui.label("Snapshot account label:");let label=self.account_labels.entry(source).or_default();ui.add(egui::TextEdit::singleline(label).desired_width(160.).char_limit(64));
                                let label=label.clone();
                                if ui.add_enabled(state.as_ref().is_none_or(|s|s.state!="running"),egui::Button::new("Import / retry exported JSON")).clicked(){self.send(Command::ImportAccount{source,label});}
                                if ui.add_enabled(account.is_some() && state.as_ref().is_none_or(|s|s.state!="running"),egui::Button::new("Disconnect snapshot")).clicked(){self.send(Command::DisconnectAccount(source));}
                            });
                            ui.small(if source==Source::Epic {"Compatibility: an existing Legendary JSON export is readable. BOHCA does not run or require Legendary. File imports do not verify an account."}else{"Format: LGOGDownloader --list=json. Choose an existing export; BOHCA does not run LGOGDownloader."});
                            });
                            ui.small("Snapshots retain historical positives. Changing labels requires disconnect; filters/counts follow the selected scope. Reuse the same label for the same account. Labels cannot verify real account identity.");
                        }
                        if let Some(s)=&state {
                            ui.label(format!("{} source records · Last completed local scan: {} · Last successful account sync: {}",s.records,ago(s.last_local),ago(s.last_account)));
                            if source==Source::Amazon {ui.label(format!("Last cached account observation: {}",ago(s.last_cached_account)));}
                            if let Some(error)=&s.error {if error.starts_with("GOG coverage:")||error.starts_with("Epic coverage:"){ui.small(error);}else{ui.colored_label(Color32::from_rgb(232,143,130),error);}}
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
                            if source==Source::Amazon {ui.label("Live sync is available above. Legacy cache imports may be stale; add an EXE profile to launch installed Amazon games.");if ui.button("Import Amazon cached account library").clicked(){self.send(Command::AmazonCached);}}
                            if source==Source::Steam {if ui.button("Sync Steam account library").clicked(){self.send(Command::SteamOwned);}
                            if let Some(account)=&account {ui.label(format!("Steam inventory scope: {} · API observation: {} · API inventory",account.label,ago(account.last_sync))); if ui.add_enabled(state.as_ref().is_none_or(|s|s.state!="running"),egui::Button::new("Forget Steam inventory scope")).clicked(){self.send(Command::DisconnectAccount(source));}}}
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
