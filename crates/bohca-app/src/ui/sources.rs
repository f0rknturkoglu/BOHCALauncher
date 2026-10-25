use super::*;
pub(super) fn ago(value: Option<i64>) -> String {
    value.map_or_else(
        || "Never".into(),
        |t| format!("{} minutes ago", (now() - t).max(0) / 60),
    )
}
impl App {
    pub(super) fn sources(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().frame(branding::page_frame(ui)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Connections & Store Accounts").heading().size(22.));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add_enabled(!self.settings.offline, egui::Button::new("Check all connections").min_size(Vec2::new(140., 32.))).clicked() {
                        self.send(Command::CheckConnections(None));
                    }
                });
            });
            ui.label(RichText::new("Manage your game storefront accounts, library synchronizations, and local discovery.").weak());
            ui.add_space(8.);
            library_tools::accordion("Connection health").id_salt("source-health").show(ui,|ui|self.connection_overview(ui,true));
            ui.add_space(12.);
            egui::ScrollArea::vertical().id_salt("source-cards-scroll").show(ui,|ui| {
                let columns=if ui.available_width()>=1200. {3} else if ui.available_width()>=760. {2} else {1};
                let width=(ui.available_width()-12.*(columns-1) as f32)/columns as f32;
                for sources in Source::ALL.chunks(columns) {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x=12.;
                        for &source in sources {self.source_card(ui,source,width);}
                    });
                    ui.add_space(12.);
                }
                library_tools::accordion("Recent synchronization history").id_salt("sync-history-section").show(ui,|ui| {
                ui.small("Newest 100 operations. Counts describe records; unavailable counts records that lost their last observed installation. A record can also have updated fields.");
                for run in self.data.history.clone() {
                    ui.push_id(("sync-history",run.id),|ui| {
                    if ui.selectable_label(self.history_run==Some(run.id),format!("#{} {} / {} · {}",run.id,run.source,run.scope,run.state)).clicked(){self.select_sync(run.id);}
                    if self.history_run==Some(run.id) {
                        egui::Frame::group(ui.style()).show(ui,|ui|{
                            ui.label(sync_summary(&run));ui.small(format!("Started: {} · Finished: {}",ago(Some(run.started)),ago(run.finished)));
                            if let Some(error)=&run.error {ui.label(error);}
                            if run.count_version==1 {ui.label("Legacy v0.2 history: observed means existing records seen, not meaningful updates. Field-level details were not recorded.");return;}
                            if self.history_fields.is_empty(){ui.label("No field changes on this page. Unchanged observations do not produce field entries.");}
                            for (_,change) in &self.history_fields {
                                library_tools::accordion(format!("{} · {} · {}",change.title,change.source_id,change.field)).show(ui,|ui|{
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
                    });
                }

                });
            });
        });
    }
    fn source_card(&mut self, ui: &mut egui::Ui, source: Source, width: f32) {
        let card_height = 236.;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, card_height), egui::Sense::hover());
        ui.painter()
            .rect_filled(rect, 12, ui.visuals().faint_bg_color);
        ui.painter().rect_stroke(
            rect,
            12,
            ui.visuals().widgets.noninteractive.bg_stroke,
            egui::StrokeKind::Inside,
        );
        let mut card = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("source-card", source.key()))
                .max_rect(rect.shrink(14.))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        card.set_clip_rect(card.clip_rect().intersect(rect.shrink(8.)));
        let ui = &mut card;
        ui.horizontal(|ui| {
            branding::source_logo(ui, source, 28.);
            ui.label(RichText::new(source.name()).strong().size(16.));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let account = matches!(
                    source,
                    Source::Steam
                        | Source::Epic
                        | Source::Gog
                        | Source::Amazon
                        | Source::Xbox
                        | Source::Itch
                );
                if account {
                    self.connection_status(ui, super::connection_health::source_id(source));
                } else {
                    egui::Frame::new()
                        .fill(ui.visuals().extreme_bg_color)
                        .corner_radius(6)
                        .inner_margin(egui::Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(if source == Source::Manual {
                                    "Local manual"
                                } else {
                                    "Local client"
                                })
                                .size(11.)
                                .weak(),
                            );
                        });
                }
            });
        });
        ui.add_space(8.);
        let (owned, installed, _) = self
            .data
            .counts
            .get(source.key())
            .copied()
            .unwrap_or_default();
        ui.horizontal(|ui| {
            egui::Frame::new()
                .fill(ui.visuals().extreme_bg_color)
                .corner_radius(6)
                .inner_margin(egui::Margin::symmetric(8, 3))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(format!("{owned} in library"))
                            .small()
                            .strong(),
                    );
                });
            egui::Frame::new()
                .fill(ui.visuals().extreme_bg_color)
                .corner_radius(6)
                .inner_margin(egui::Margin::symmetric(8, 3))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(format!("{installed} installed"))
                            .small()
                            .color(if installed > 0 {
                                Color32::from_rgb(133, 185, 153)
                            } else {
                                ui.visuals().weak_text_color()
                            }),
                    );
                });
        });
        ui.add_space(6.);
        ui.add(
            egui::Label::new(
                RichText::new(match source {
                    Source::Manual => "Add a Windows executable and manage launch profiles.",
                    Source::Steam => "Owned-library API, installed games and Steam launch.",
                    Source::Epic => "Epic account library and installed-game discovery.",
                    Source::Gog => "GOG account library, local games and executable launch.",
                    Source::Xbox => "Microsoft Store licenses and PC Game Pass access.",
                    Source::Amazon => "Amazon game library and installed game launch.",
                    Source::Itch => "itch.io API/OAuth and installed butler games.",
                    Source::Ubisoft | Source::BattleNet | Source::Ea | Source::Rockstar => {
                        "Local installations and client launch."
                    }
                })
                .small()
                .weak(),
            )
            .wrap(),
        );

        let account = matches!(
            source,
            Source::Steam
                | Source::Epic
                | Source::Gog
                | Source::Amazon
                | Source::Xbox
                | Source::Itch
        );
        let busy = self.account_busy.contains(&source)
            || self
                .data
                .sources
                .iter()
                .any(|s| s.source == source.key() && s.state == "running");

        let footer = egui::Rect::from_min_max(
            egui::pos2(rect.left() + 14., rect.bottom() - 44.),
            rect.right_bottom() - egui::vec2(14., 10.),
        );
        let mut actions = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("actions")
                .max_rect(footer)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        let ui = &mut actions;
        ui.spacing_mut().item_spacing.x = 6.;
        if account {
            let is_signed_in = self.data.accounts.iter().any(|a| a.source == source);
            if is_signed_in {
                if ui
                    .add_enabled(
                        !busy && !self.settings.offline,
                        egui::Button::new(RichText::new("Sync").strong())
                            .min_size(Vec2::new(56., 30.)),
                    )
                    .clicked()
                {
                    if source == Source::Steam {
                        self.send(Command::SteamOwned);
                    } else {
                        self.send(Command::ConnectAccount {
                            source,
                            interactive: false,
                        });
                    }
                }
                if ui
                    .add_enabled(
                        !busy && !self.settings.offline,
                        egui::Button::new("Reconnect").min_size(Vec2::new(76., 30.)),
                    )
                    .clicked()
                {
                    if source == Source::Steam {
                        self.send(Command::NativeAccount {
                            source,
                            interactive: Some(true),
                        });
                    } else if source == Source::Itch {
                        self.surface = Surface::Settings;
                        self.settings_section = 3;
                    } else {
                        self.send(Command::ConnectAccount {
                            source,
                            interactive: true,
                        });
                    }
                }
            } else {
                let sign_button = egui::Button::new(
                    RichText::new("Sign in")
                        .strong()
                        .color(ui.visuals().selection.stroke.color),
                )
                .min_size(Vec2::new(80., 30.));
                if ui
                    .add_enabled(!busy && !self.settings.offline, sign_button)
                    .clicked()
                {
                    if source == Source::Steam {
                        self.send(Command::NativeAccount {
                            source,
                            interactive: Some(true),
                        });
                    } else if source == Source::Itch {
                        self.surface = Surface::Settings;
                        self.settings_section = 3;
                    } else {
                        self.send(Command::ConnectAccount {
                            source,
                            interactive: true,
                        });
                    }
                }
            }
            ui.add_enabled_ui(!busy && !self.settings.offline, |ui| {
                if icons::button(ui, icons::Icon::Refresh, "", false)
                    .on_hover_text("Check saved connection")
                    .clicked()
                {
                    self.send(Command::CheckConnections(Some(
                        super::connection_health::source_id(source).into(),
                    )));
                }
            });
        } else if source == Source::Manual {
            if ui
                .add(egui::Button::new("+ Add game").min_size(Vec2::new(88., 30.)))
                .clicked()
            {
                self.send(Command::PickExecutable(None));
            }
        } else {
            if ui
                .add_enabled(
                    !busy,
                    egui::Button::new("Scan").min_size(Vec2::new(60., 30.)),
                )
                .clicked()
            {
                self.send(Command::Scan(source));
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(egui::Button::new("Details").min_size(Vec2::new(60., 30.)))
                .clicked()
            {
                self.source_details = Some(source);
            }
        });
    }
    pub(super) fn source_details_window(&mut self, ctx: &egui::Context) {
        let Some(source) = self.source_details else {
            return;
        };
        let mut open = true;
        egui::Window::new(format!("{} · Connection details", source.name()))
            .id(egui::Id::unique(("source-details-window", source.key())))
            .open(&mut open)
            .default_width(740.)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 180.).max(200.))
                    .show(ui, |ui| {
                        ui.push_id(("source-details", source.key()), |ui| {
                            self.source_details_body(ui, source)
                        });
                    });
            });
        if !open {
            self.source_details = None;
        }
    }
    fn source_details_body(&mut self, ui: &mut egui::Ui, source: Source) {
        let caps = bohca_connectors::capabilities(source);
        let account_caps = bohca_connectors::account_capabilities(source);
        let account = self
            .data
            .accounts
            .iter()
            .find(|a| a.source == source)
            .cloned();
        let state = self
            .data
            .sources
            .iter()
            .find(|s| s.source == source.key())
            .cloned();
        let last = self
            .data
            .history
            .iter()
            .find(|r| r.source == source.key())
            .cloned();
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
                                library_tools::accordion("Connection details").show(ui,|ui|{ui.small(format!("Stored scope: {} · {:?} · Identity: {}",a.account_key,a.mode,a.identity_kind));});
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
                            library_tools::accordion("Advanced: import an existing JSON snapshot (unverified)").show(ui,|ui|{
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
                    });
        ui.add_space(8.);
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
