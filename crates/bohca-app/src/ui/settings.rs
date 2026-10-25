use super::branding::{group, provider_heading};
use super::*;

impl App {
    pub(super) fn settings_page(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().frame(branding::page_frame(ui)).show(ui,|ui| {
            ui.add_space(8.);
            ui.label(RichText::new("Settings").heading().size(30.));
            ui.label(RichText::new("Your accounts, your library, your workspace.").weak());
            ui.add_space(16.);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.;
                for (index, (icon, label)) in [
                    ("🚀", "Setup"),
                    ("🔑", "Accounts"),
                    ("⚙", "General"),
                    ("🏷", "Metadata & Keys"),
                    ("💾", "Library & Storage"),
                    ("🔄", "Background Jobs"),
                ]
                .into_iter()
                .enumerate()
                {
                    let selected = self.settings_section == index;
                    let text = format!("{icon} {label}");
                    let response = ui.add(
                        egui::Button::new(
                            RichText::new(text)
                                .size(13.)
                                .color(if selected {
                                    ui.visuals().selection.stroke.color
                                } else {
                                    ui.visuals().text_color()
                                }),
                        )
                        .fill(if selected {
                            ui.visuals().selection.bg_fill
                        } else {
                            ui.visuals().faint_bg_color
                        })
                        .stroke(if selected {
                            egui::Stroke::new(1.0, ui.visuals().selection.stroke.color)
                        } else {
                            egui::Stroke::NONE
                        })
                        .corner_radius(8)
                        .min_size(Vec2::new(90., 32.)),
                    );
                    if response.clicked() {
                        self.settings_section = index;
                    }
                }
            });
            ui.add_space(16.);
            if self.settings_section==0 {egui::Panel::bottom("setup-actions").show(ui,|ui|self.setup_navigation(ui));}
            egui::ScrollArea::vertical().id_salt("settings-content").show(ui,|ui| {
                ui.set_max_width(960.);
                match self.settings_section {
                    0=>self.setup_page(ui),
                    1=>{
                        self.connection_overview(ui,true);
                        ui.label("Sign in on each provider's official page inside a separate BOHCA window.");
                        ui.small("Sessions are isolated from other applications. Passwords and MFA stay on the provider page. A restored library never verifies a login.");
                        if self.settings.offline {ui.colored_label(GOLD,"Offline mode is enabled. Disable it in General and save to sign in.");}
                        ui.add_space(12.);
                        for source in [Source::Steam,Source::Epic,Source::Gog,Source::Xbox,Source::Amazon,Source::Itch] {
                            egui::Frame::group(ui.style()).corner_radius(14).inner_margin(18).show(ui,|ui| {
                                ui.set_width(ui.available_width());
                                provider_heading(ui,source,match source {Source::Epic|Source::Gog|Source::Xbox|Source::Amazon|Source::Itch=>"Account connection & library sync",_=>"Native account sign-in"});
                                ui.add_space(12.);
                                self.account_access(ui,source);
                            });
                            ui.add_space(12.);
                        }
                        for source in [Source::Ubisoft,Source::BattleNet] {
                            egui::Frame::group(ui.style()).corner_radius(14).inner_margin(18).show(ui,|ui| {
                                ui.set_width(ui.available_width());
                                provider_heading(ui,source,"Local installation discovery & native launch");
                                ui.add_space(8.);
                                ui.small(bohca_connectors::account_capabilities(source).limitation);
                                if ui.button(format!("Scan {} installations",source.name())).clicked(){self.send(Command::Scan(source));}
                            });
                            ui.add_space(12.);
                        }
                        if ui.button("Open Sources & library synchronization").clicked(){self.surface=Surface::Sources;}
                    },
                    2=>{
                        group(ui,"Appearance","Tune BOHCA for your display.",|ui| {
                            ui.horizontal(|ui| {
                                ui.label("Theme appearance");
                                egui::ComboBox::from_id_salt("theme-mode")
                                    .selected_text(self.settings.theme_mode.label())
                                    .show_ui(ui, |ui| {
                                        for mode in ThemeMode::ALL {
                                            if ui.selectable_value(&mut self.settings.theme_mode, mode, mode.label()).changed() {
                                                self.settings.dark_mode = mode != ThemeMode::Light;
                                                super::branding::apply_theme(ui.ctx(), &self.settings);
                                            }
                                        }
                                    });
                            });
                            ui.horizontal(|ui| {
                                ui.label("Color palette");
                                egui::ComboBox::from_id_salt("theme-palette")
                                    .selected_text(self.settings.theme_palette.label())
                                    .show_ui(ui, |ui| {
                                        for palette in ThemePalette::ALL {
                                            if ui.selectable_value(&mut self.settings.theme_palette, palette, palette.label()).changed() {
                                                super::branding::apply_theme(ui.ctx(), &self.settings);
                                            }
                                        }
                                    });
                            });
                            ui.horizontal_wrapped(|ui| {
                                for palette in ThemePalette::ALL {
                                    let selected = self.settings.theme_palette == palette;
                                    let (c_bg, c_accent) = match palette {
                                        ThemePalette::Default => (Color32::from_rgb(22, 27, 34), Color32::from_rgb(88, 166, 255)),
                                        ThemePalette::OledBlack => (Color32::from_rgb(0, 0, 0), Color32::from_rgb(0, 200, 255)),
                                        ThemePalette::Emerald => (Color32::from_rgb(16, 30, 24), Color32::from_rgb(60, 190, 120)),
                                        ThemePalette::Crimson => (Color32::from_rgb(32, 18, 20), Color32::from_rgb(235, 80, 90)),
                                        ThemePalette::Amethyst => (Color32::from_rgb(26, 16, 36), Color32::from_rgb(190, 80, 240)),
                                        ThemePalette::NordicFrost => (Color32::from_rgb(18, 28, 38), Color32::from_rgb(100, 185, 230)),
                                        ThemePalette::CleanPorcelain => (Color32::from_rgb(240, 242, 245), Color32::from_rgb(40, 100, 200)),
                                        ThemePalette::WarmSepia => (Color32::from_rgb(36, 28, 22), Color32::from_rgb(210, 140, 60)),
                                        ThemePalette::SystemAdaptive => (Color32::from_rgb(20, 24, 30), Color32::from_rgb(0, 120, 215)),
                                    };
                                    let btn = ui.add(
                                        egui::Button::new(RichText::new(palette.label()).size(12.))
                                            .min_size(Vec2::new(96., 28.))
                                            .corner_radius(6)
                                            .stroke(if selected {
                                                egui::Stroke::new(1.5, c_accent)
                                            } else {
                                                egui::Stroke::NONE
                                            })
                                            .fill(if selected { c_bg } else { ui.visuals().extreme_bg_color }),
                                    );
                                    if btn.clicked() {
                                        self.settings.theme_palette = palette;
                                        super::branding::apply_theme(ui.ctx(), &self.settings);
                                    }
                                }
                            });
                            if self.settings.theme_palette == ThemePalette::SystemAdaptive {
                                ui.small("System Harmonized adapts dynamically to Windows accent color and DWM background tint.");
                            }
                            ui.horizontal(|ui| {
                                ui.label("Maximum frame rate");
                                egui::ComboBox::from_id_salt("frame-rate").selected_text(format!("{} FPS",self.settings.frame_rate.fps())).show_ui(ui,|ui| {for rate in FrameRate::ALL{ui.selectable_value(&mut self.settings.frame_rate,rate,format!("{} FPS",rate.fps()));}});
                            });
                            if ui.checkbox(&mut self.settings.hide_lower_priority_duplicates,"Hide duplicate entries by source priority").changed(){self.refilter();}
                            ui.small("Steam → Xbox → Epic → GOG. Disable to review every entry. No records, metadata or profiles are deleted.");
                            ui.small("VSync stays enabled; idle windows redraw only when needed. Your monitor and GPU determine the actual display rate.");
                        });
                        group(ui,"Startup & connectivity","Choose when BOHCA contacts your services.",|ui| {
                            super::setup::store_market(ui,&mut self.settings.store_market);
                            ui.checkbox(&mut self.minimize_to_tray, "Minimize to system tray on close");
                            ui.small("Keep BOHCA running quietly in the Windows notification area when closing the window.");
                            ui.checkbox(&mut self.settings.sync_on_start,"Scan local Steam installations on startup");
                            ui.checkbox(&mut self.settings.check_connections_on_start,"Automatically check connections and refresh saved sessions");
                            ui.small("Healthy connections are checked periodically. Temporary failures retry gradually; expired credentials wait for your action.");
                            ui.checkbox(&mut self.settings.offline,"Offline mode — pause provider requests");
                        });
                        group(ui,"Automatic library care","New games and missing details are completed quietly in the background.",|ui| {
                            ui.checkbox(&mut self.settings.automatic_metadata,"Automatically fill missing covers, icons and game information");
                            ui.checkbox(&mut self.settings.automatic_hltb,"Automatically download HowLongToBeat estimates");
                            ui.small("Uses the best matching available source and preserves your edits. Missing backgrounds and logos are added after essential fields.");
                            ui.small("Downloads run in small batches. Pause or review them from the notification bell.");
                            if self.settings.jobs_paused {
                                ui.colored_label(ui.visuals().warn_fg_color,"Background downloads are paused.");
                                if ui.button("Resume background downloads").clicked() {
                                    self.settings.jobs_paused=false;
                                    self.send(Command::Settings(self.settings.clone()));
                                }
                            }
                        });
                        group(ui,"Steam & itch.io options","Optional account inventory and additional installation locations.",|ui| {
                            ui.label("SteamID64");ui.add(egui::TextEdit::singleline(&mut self.settings.steam_id).hint_text("17-digit SteamID64").desired_width(320.));
                            ui.add_space(6.);ui.label("Additional Steam roots");
                            ui.add(egui::TextEdit::multiline(&mut self.steam_roots_edit).hint_text("One absolute folder path per line").desired_rows(3).desired_width(f32::INFINITY));
                            ui.add_space(6.);ui.label("Optional itch.io OAuth Client ID");
                            ui.add(egui::TextEdit::singleline(&mut self.settings.itch_client_id).hint_text("Leave blank to use your personal itch.io API key").desired_width(320.));
                        });
                        if ui.button("Save general settings").clicked(){self.save_general_settings();}
                    },
                    3=>{
                        group(ui,"Provider credentials","Saved in Windows Credential Manager, never in the library database or logs.",|ui| {
                            for slot in ["steamgriddb","igdb_client_id","igdb_token","steam_key","itch_key"] {
                                ui.push_id(("credential-status",slot),|ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.add_sized([180.,24.],egui::Label::new(credential_label(slot)));
                                        let configured=self.credentials.get(slot)==Some(&true);
                                        if configured {self.connection_status(ui,super::connection_health::key_id(slot));}else{ui.weak("Not configured");}
                                        if ui.add_enabled(configured&&!self.settings.offline,egui::Button::new("Check now")).clicked(){self.send(Command::CheckConnections(Some(super::connection_health::key_id(slot).into())));}
                                        if ui.add_enabled(configured,egui::Button::new("Remove")).clicked(){self.send(Command::RemoveSecret(slot.into()));}
                                    });
                                });
                            }
                            ui.add_space(16.);ui.separator();ui.add_space(8.);
                            egui::ComboBox::from_id_salt("credential-slot").selected_text(credential_label(&self.secret_slot)).show_ui(ui,|ui| {for slot in ["steamgriddb","igdb_client_id","igdb_token","steam_key","itch_key"]{ui.selectable_value(&mut self.secret_slot,slot.into(),credential_label(slot));}});
                            super::setup::key_instructions(ui,&self.secret_slot,match self.secret_slot.as_str(){"steamgriddb"=>"https://www.steamgriddb.com/profile/preferences/api","igdb_client_id"=>"https://dev.twitch.tv/console/apps","igdb_token"=>"https://api-docs.igdb.com/#account-creation","steam_key"=>"https://steamcommunity.com/dev/apikey","itch_key"=>"https://itch.io/user/settings/api-keys",_=>""});
                            ui.add(egui::TextEdit::singleline(&mut self.secret_value).password(true).hint_text("Paste your own key or access token").desired_width(ui.available_width()));
                            if ui.add_enabled(!self.secret_value.trim().is_empty(),egui::Button::new("Save credential")).clicked(){let value=std::mem::take(&mut self.secret_value);self.send(Command::Secret{slot:self.secret_slot.clone(),value});}
                        });
                        group(ui,"How metadata works","Your locked edits always take priority.",|ui| {
                            ui.label("Locked user fields → IGDB metadata → store title. Artwork is selected separately.");
                            ui.small("IGDB requires your Twitch Client ID and app access token. Steam owned-library access requires an API key and visible game details. itch.io owned-library access uses your personal API key.");
                        });
                    },
                    4=>{
                        self.storage_diagnostics(ui);
                        group(ui,"Library files","Your local data stays under your Windows account.",|ui| {
                            for (name,path) in [("Database",&self.paths.database),("Artwork",&self.paths.artwork),("Logs",&self.paths.logs)] {ui.label(RichText::new(name).strong());ui.label(path.display().to_string());ui.add_space(4.);}
                            ui.horizontal_wrapped(|ui| {for (label,command) in [("Export JSON",Command::ExportJson),("Import JSON",Command::ImportJson),("Create SQLite backup",Command::Backup),("Restore hidden games",Command::RestoreHidden)]{if ui.button(label).clicked(){self.send(command);}}});
                        });
                        group(ui,"Restore a library","Restoring replaces the current library. BOHCA creates a recovery backup first.",|ui| {
                            ui.checkbox(&mut self.restore_confirm,"I want to replace this library from a backup");
                            if ui.add_enabled(self.restore_confirm,egui::Button::new("Choose backup to restore")).clicked(){self.send(Command::Restore);self.restore_confirm=false;}
                        });
                        group(ui,"Saved smart views","Keep your current search and library preset together.",|ui| {
                            ui.horizontal_wrapped(|ui| {ui.add(egui::TextEdit::singleline(&mut self.filter_name).hint_text("Name this view"));if ui.add_enabled(!self.filter_name.trim().is_empty(),egui::Button::new("Save current view")).clicked(){self.settings.saved_filters.push(SavedFilter{name:std::mem::take(&mut self.filter_name),query:self.query.clone(),preset:self.preset});self.send(Command::Settings(self.settings.clone()));}});
                            let mut remove=None;
                            for (index,saved) in self.settings.saved_filters.iter().enumerate(){ui.horizontal_wrapped(|ui| {ui.label(RichText::new(&saved.name).strong());ui.label(format!("{} / {}",saved.preset.label(),saved.query));if ui.small_button("Delete view").clicked(){remove=Some(index);}});}
                            if let Some(index)=remove{self.settings.saved_filters.remove(index);self.send(Command::Settings(self.settings.clone()));}
                        });
                        group(ui,"Migrate from Playnite","Bring an existing Playnite library into BOHCA without touching Playnite's files.",|ui| {
                            ui.label("Choose a Playnite JSON export file or your Playnite library folder. BOHCA reads it read-only; credentials, cookies and authentication data are never imported.");
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Import Playnite JSON file…").clicked(){self.send(Command::ImportPlayniteFile);}
                                if ui.button("Import Playnite library folder…").clicked(){self.send(Command::ImportPlayniteFolder);}
                            });
                            ui.small("If your Playnite build stores games in an internal database, export the library to JSON first. A preview of new, linked and already-imported records is shown before anything is written.");
                        });
                        group(ui,"Artwork cache","Selected artwork is always protected.",|ui| {
                            ui.horizontal_wrapped(|ui| {ui.label("Soft disk limit");ui.add(egui::DragValue::new(&mut self.settings.cache_limit_mib).range(64..=16384).suffix(" MiB"));if ui.button("Save limit").clicked(){self.send(Command::Settings(self.settings.clone()));}
if ui.button("Clean unused artwork").clicked(){self.send(Command::CleanCache);}});
                            if let Some(report)=&self.cache_report{ui.label(format!("{:.1} MiB cached · {:.1} MiB protected · {} files removed",report.bytes as f64/1048576.,report.protected_bytes as f64/1048576.,report.removed));}
                            ui.small("Only unused BOHCA artwork older than five minutes can be removed. Selected assets stay protected above the limit.");
                        });
                    },
                    _=>{
                        group(ui,"Background jobs","Control metadata requests without blocking your library.",|ui| {
                            let count=|state:&str|self.data.jobs.iter().filter(|j|j.state==state).count();
                            let completed=count("completed");let cancelled=count("cancelled");let total=self.data.jobs.len().saturating_sub(cancelled);
                            ui.label(format!("{} pending · {} running · {completed} completed · {} failed · {cancelled} cancelled",count("pending"),count("running"),count("failed")));
                            if total>0{ui.add(egui::ProgressBar::new(completed as f32/total as f32).text(format!("{completed}/{total} tasks")));}
                            ui.horizontal_wrapped(|ui| {if ui.button(if self.settings.jobs_paused{"Resume queue"}else{"Pause queue"}).clicked(){self.send(Command::PauseJobs(!self.settings.jobs_paused));}
if ui.button("Retry failed").clicked(){self.send(Command::RetryFailed);}
if ui.button("Resume cancelled").clicked(){self.send(Command::ResumeJobs(None));}
if ui.button("Cancel scans & jobs").clicked(){self.send(Command::Cancel);}});
                            self.metadata_jobs(ui, false);
                        });
                    }
                }
            });
        });
    }

    fn save_general_settings(&mut self) {
        self.settings.steam_roots = self
            .steam_roots_edit
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .collect();
        if self.settings.steam_roots.iter().all(|p| p.is_absolute()) {
            self.send(Command::Settings(self.settings.clone()));
        } else {
            self.error = Some("Steam roots must be absolute paths".into());
        }
    }
}

fn credential_label(slot: &str) -> &str {
    match slot {
        "steamgriddb" => "SteamGridDB API key",
        "igdb_client_id" => "IGDB / Twitch Client ID",
        "igdb_token" => "IGDB access token",
        "steam_key" => "Steam Web API key",
        "itch_key" => "itch.io API key",
        _ => slot,
    }
}
