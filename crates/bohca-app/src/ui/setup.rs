use super::branding::{group, provider_heading};
use super::*;

const STEPS: [&str; 11] = [
    "Welcome",
    "Steam",
    "Epic Games",
    "GOG",
    "Xbox & Game Pass",
    "Amazon Games",
    "Cover artwork",
    "Game information",
    "Steam inventory",
    "Discover games",
    "Finish",
];

impl App {
    pub(super) fn setup_page(&mut self, ui: &mut egui::Ui) {
        let step = self.settings.setup_step.min(STEPS.len() - 1);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("SET UP YOUR LIBRARY").small().color(GOLD));
            ui.weak("Optional integrations · saved as you go");
        });
        ui.label(
            RichText::new(format!(
                "Step {} of {} · {}",
                step + 1,
                STEPS.len(),
                STEPS[step]
            ))
            .heading(),
        );
        ui.add(egui::ProgressBar::new((step + 1) as f32 / STEPS.len() as f32).show_percentage());
        ui.label("Connect only the services you use. Every integration and API key is optional; you can return to any step later.");
        ui.add_space(12.);
        match step {
            0 => group(
                ui,
                "Make yourself at home",
                "Your library works locally, with or without accounts.",
                |ui| {
                    ui.label("1. Connect your game accounts.\n2. Add your own metadata keys.\n3. Discover games and download missing artwork.");
                    ui.add_space(12.);
                    ui.checkbox(&mut self.settings.offline, "Offline mode");
                    ui.checkbox(&mut self.settings.dark_mode, "Dark appearance");
                    super::branding::apply_theme(ui.ctx(), self.settings.dark_mode);
                    store_market(ui, &mut self.settings.store_market);
                    ui.small("Use the region of your Microsoft Store account. It determines the catalog and Game Pass availability.");
                },
            ),
            1..=5 => {
                let source = [
                    Source::Steam,
                    Source::Epic,
                    Source::Gog,
                    Source::Xbox,
                    Source::Amazon,
                ][step - 1];
                group(
                    ui,
                    "Connect your account",
                    "Complete sign-in in the official provider page, then return here.",
                    |ui| {
                        provider_heading(ui, source, "BOHCA native connection");
                        ui.add_space(12.);
                        self.account_access(ui, source);
                    },
                );
            }
            6 => self.setup_key(
                ui,
                "steamgriddb",
                "Cover artwork",
                "A SteamGridDB key enables covers, backgrounds, banners and logos.",
                "https://www.steamgriddb.com/profile/preferences/api",
            ),
            7 => {
                self.setup_key(ui,"igdb_client_id","Game information · Client ID","IGDB uses your own Twitch application. Register an application, then save its Client ID.","https://dev.twitch.tv/console/apps");
                self.setup_key(ui,"igdb_token","Game information · Access token","Save your Twitch app access token. If it expires, replace it here. Keep the application secret out of BOHCA.","https://api-docs.igdb.com/#account-creation");
            }
            8 => {
                self.setup_key(ui,"steam_key","Steam account inventory","Steam OpenID identifies your account. Listing owned games also needs your API key and public game details.","https://steamcommunity.com/dev/apikey");
                ui.label("SteamID64");
                ui.add(
                    egui::TextEdit::singleline(&mut self.settings.steam_id)
                        .hint_text("Your 17-digit Steam ID")
                        .desired_width(320.),
                );
                if ui.button("Save Steam ID").clicked() {
                    self.send(Command::Settings(self.settings.clone()));
                }
                if ui
                    .add_enabled(
                        !self.settings.offline
                            && !self.settings.steam_id.is_empty()
                            && self.credentials.get("steam_key") == Some(&true),
                        egui::Button::new("Sync owned Steam games"),
                    )
                    .clicked()
                {
                    self.send(Command::SteamOwned);
                }
            }
            9 => {
                group(
                    ui,
                    "Discover your installed games",
                    "Scan one source at a time. Existing accounts and manual edits stay intact.",
                    |ui| {
                        for source in [
                            Source::Steam,
                            Source::Epic,
                            Source::Gog,
                            Source::Amazon,
                            Source::Ubisoft,
                            Source::BattleNet,
                            Source::Itch,
                        ] {
                            let busy = self
                                .data
                                .sources
                                .iter()
                                .any(|s| s.source == source.key() && s.state == "running");
                            if ui
                                .add_enabled(
                                    !busy,
                                    egui::Button::new(format!(
                                        "Scan {} installations",
                                        source.name()
                                    )),
                                )
                                .clicked()
                            {
                                self.send(Command::Scan(source));
                            }
                        }
                        if ui.button("Choose Xbox / Windows applications").clicked() {
                            self.send(Command::Packages);
                        }
                        ui.label(format!("{} games in your library", self.data.games.len()));
                        egui::CollapsingHeader::new("itch.io · optional account key").show(ui,|ui| {
                        self.setup_key(ui,"itch_key","itch.io inventory","Add your own key only if you use itch.io account synchronization.","https://itch.io/user/settings/api-keys");
                        ui.label("Your itch.io OAuth Client ID (optional alternative to an API key)");
                        ui.text_edit_singleline(&mut self.settings.itch_client_id);
                        ui.hyperlink_to("Register your own OAuth application", "https://itch.io/user/settings/applications");
                    });
                        ui.checkbox(
                            &mut self.settings.sync_on_start,
                            "Discover Steam installations when BOHCA starts",
                        );
                    },
                )
            }
            _ => group(
                ui,
                "Your library is ready",
                "Complete missing metadata for the entire library with one action.",
                |ui| {
                    ui.label("BOHCA uses existing provider IDs and unique exact title matches. Ambiguous games remain available for manual review. Locked artwork and your edits are protected.");
                    self.metadata_action(ui);
                    if ui.button("Finish setup & open library").clicked() {
                        self.settings.setup_complete = true;
                        self.send(Command::Settings(self.settings.clone()));
                        self.surface = Surface::Library;
                    }
                },
            ),
        }
    }
    pub(super) fn setup_navigation(&mut self, ui: &mut egui::Ui) {
        let step = self.settings.setup_step.min(STEPS.len() - 1);
        ui.add_space(8.);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(step > 0, egui::Button::new("Back"))
                .clicked()
            {
                self.advance_setup(step.saturating_sub(1));
            }
            if step + 1 < STEPS.len() {
                if ui.button("Save & continue").clicked() {
                    self.advance_setup(step + 1);
                }
                if ui.button("Skip this step").clicked() {
                    self.advance_setup(step + 1);
                }
            }
            egui::ComboBox::from_id_salt("setup-jump")
                .selected_text("Go to step…")
                .show_ui(ui, |ui| {
                    for (i, title) in STEPS.iter().enumerate() {
                        if ui.selectable_label(i == step, *title).clicked() {
                            self.advance_setup(i);
                        }
                    }
                });
        });
    }
    fn advance_setup(&mut self, step: usize) {
        self.settings.setup_step = step;
        self.secret_value.clear();

        self.send(Command::Settings(self.settings.clone()));
    }
    fn setup_key(&mut self, ui: &mut egui::Ui, slot: &str, title: &str, help: &str, url: &str) {
        group(ui, title, help, |ui| {
            credential_heading(ui, slot);
            ui.add_space(8.);
            let configured = self.credentials.get(slot) == Some(&true);
            ui.label(if configured {
                "Status: configured in Windows Credential Manager"
            } else {
                "Status: not configured"
            });
            // One explicit slot per input prevents a token being saved under a
            // different integration when moving between setup steps.
            let id = egui::Id::unique(("setup-secret", slot));
            let mut value = ui
                .ctx()
                .data_mut(|d| d.remove_temp::<String>(id))
                .unwrap_or_default();
            ui.add(
                egui::TextEdit::singleline(&mut value)
                    .password(true)
                    .hint_text("Paste your own key or token")
                    .desired_width(ui.available_width()),
            );
            if ui
                .add_enabled(!value.trim().is_empty(), egui::Button::new("Save securely"))
                .clicked()
            {
                self.send(Command::Secret {
                    slot: slot.into(),
                    value: std::mem::take(&mut value),
                });
            }
            ui.ctx().data_mut(|d| d.insert_temp(id, value));
            key_instructions(ui, slot, url);
        });
    }
    pub(super) fn metadata_action(&mut self, ui: &mut egui::Ui) {
        let configured = self.credentials.get("steamgriddb") == Some(&true)
            || (self.credentials.get("igdb_client_id") == Some(&true)
                && self.credentials.get("igdb_token") == Some(&true));
        if ui
            .add_enabled(
                self.loaded
                    && !self.settings.offline
                    && configured
                    && !self.data.games.is_empty()
                    && !self.metadata_busy,
                egui::Button::new("Download missing metadata").fill(if self.settings.dark_mode {
                    Color32::from_rgb(76, 59, 32)
                } else {
                    Color32::from_rgb(247, 226, 186)
                }),
            )
            .clicked()
        {
            self.send(Command::AutoMetadata);
        }
        if !configured {
            ui.label("Add a SteamGridDB or IGDB key in Setup to enable metadata downloads.");
        }
        ui.small(format!(
            "{} of {} games miss at least one artwork kind · {} have no structured information",
            self.missing_artwork_count,
            self.data.games.len(),
            self.need_information_count
        ));
        let count = |state: &str| self.data.jobs.iter().filter(|j| j.state == state).count();
        let pending = count("pending") + count("running");
        let failed = count("failed");
        let cancelled = count("cancelled");
        if self.metadata_busy || pending > 0 || failed > 0 {
            ui.horizontal_wrapped(|ui| {
                ui.spinner();
                ui.label(format!(
                    "{pending} queued or running · {} completed · {failed} failed · {cancelled} cancelled",
                    count("completed")
                ));
                if ui.button("View progress").clicked() {
                    self.surface = Surface::Settings;
                    self.settings_section = 5;
                }
            });
        }
        if self.settings.jobs_paused {
            ui.label("The download queue is paused.");
            if ui.button("Resume downloads").clicked() {
                self.send(Command::PauseJobs(false));
            }
        }
    }
}

pub(super) fn key_instructions(ui: &mut egui::Ui, slot: &str, url: &str) {
    let (action, steps): (&str, &[&str]) = match slot {
        "steamgriddb" => (
            "Open SteamGridDB API keys",
            &[
                "Sign in to SteamGridDB with your Steam account.",
                "Open Profile → Preferences → API. Copy your API key (generate one if needed).",
                "Paste the key into the field above and choose Save securely. Covers and other artwork are now available.",
            ],
        ),
        "igdb_client_id" => (
            "Open Twitch developer applications",
            &[
                "Sign in to Twitch and enable two-factor authentication on your account.",
                "Choose Register Your Application. Give it a name, use http://localhost as the redirect URL, choose a category, and set Client Type to Confidential.",
                "Open Manage for the application. Copy its Client ID into the field above and save it. Keep the Client Secret for the next step.",
            ],
        ),
        "igdb_token" => (
            "Open IGDB account & token guide",
            &[
                "Use the same Twitch application's Client ID and Client Secret from Manage → New Secret.",
                "Follow the official token guide below: send a POST to https://id.twitch.tv/oauth2/token with client_id, client_secret and grant_type=client_credentials.",
                "Copy only access_token from the response into the field above and save it. Replace it here when it expires; BOHCA does not need your Client Secret.",
            ],
        ),
        "steam_key" => (
            "Open Steam Web API keys",
            &[
                "Sign in to Steam on the official key page. Copy the existing key, or complete the registration form if offered.",
                "Paste the Key value below and save it. Steam sign-in alone does not supply an API key.",
                "In Steam → Edit Profile → Privacy Settings, make Game details Public. Then check your SteamID64 below and sync owned games.",
            ],
        ),
        "itch_key" => (
            "Open itch.io API keys",
            &[
                "Sign in to itch.io and open User Settings → API keys.",
                "Click Generate new API key, then copy the generated key string.",
                "Paste the key above and save it in Windows Credential Manager. Then use Sync itch.io owned library in Accounts or Sources.",
            ],
        ),
        _ => return,
    };
    ui.add_space(8.);
    ui.horizontal_wrapped(|ui| {
        if ui.button(action).on_hover_text(url).clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(url));
        }
        if ui.small_button("Copy link").clicked() {
            ui.ctx().copy_text(url.into());
        }
        ui.weak("Opens in your browser");
    });
    ui.add(egui::Hyperlink::from_label_and_url(url, url));
    ui.add_space(8.);
    ui.label(RichText::new("How to get it").strong());
    for (index, step) in steps.iter().enumerate() {
        ui.label(format!("{}. {step}", index + 1));
    }
    if slot == "igdb_token" {
        ui.hyperlink_to("Twitch · Create an app access token", "https://dev.twitch.tv/docs/authentication/getting-tokens-oauth/#client-credentials-grant-flow");
    }
    ui.add_space(12.);
}
pub(super) fn store_market(ui: &mut egui::Ui, market: &mut String) {
    ui.horizontal_wrapped(|ui| {
        ui.label("Microsoft Store region");
        egui::ComboBox::from_id_salt("store-market")
            .selected_text(market.as_str())
            .show_ui(ui, |ui| {
                for (code, label) in [
                    ("TR", "Türkiye"),
                    ("US", "United States"),
                    ("GB", "United Kingdom"),
                    ("DE", "Germany"),
                    ("FR", "France"),
                    ("CA", "Canada"),
                    ("AU", "Australia"),
                    ("BR", "Brazil"),
                    ("JP", "Japan"),
                    ("IN", "India"),
                ] {
                    ui.selectable_value(market, code.into(), format!("{label} ({code})"));
                }
            });
        ui.add(
            egui::TextEdit::singleline(market)
                .char_limit(2)
                .desired_width(45.)
                .hint_text("US"),
        );
        *market = market.to_ascii_uppercase();
    });
}

fn credential_heading(ui: &mut egui::Ui, slot: &str) {
    let (name, bytes): (&str, &[u8]) = match slot {
        "steamgriddb" => (
            "SteamGridDB",
            include_bytes!("../../assets/providers/steamgriddb.png"),
        ),
        "igdb_client_id" | "igdb_token" => (
            "IGDB · Twitch",
            include_bytes!("../../assets/providers/twitch.png"),
        ),
        "steam_key" => ("Steam", include_bytes!("../../assets/providers/steam.png")),
        "itch_key" => ("itch.io", include_bytes!("../../assets/providers/itch.png")),
        _ => return,
    };
    let id = egui::Id::unique(("credential-logo", name));
    let mut texture = ui.ctx().data(|d| d.get_temp::<egui::TextureHandle>(id));
    if texture.is_none()
        && let Ok(decoded) = image::load_from_memory(bytes)
    {
        let rgba = decoded
            .resize(64, 64, image::imageops::FilterType::Triangle)
            .to_rgba8();
        let handle = ui.ctx().load_texture(
            name,
            egui::ColorImage::from_rgba_unmultiplied(
                [rgba.width() as usize, rgba.height() as usize],
                rgba.as_raw(),
            ),
            egui::TextureOptions::LINEAR,
        );
        ui.ctx().data_mut(|d| d.insert_temp(id, handle.clone()));
        texture = Some(handle);
    }
    ui.horizontal(|ui| {
        if let Some(texture) = texture {
            ui.add(
                egui::Image::new(&texture)
                    .fit_to_exact_size(Vec2::splat(32.))
                    .alt_text(format!("{name} logo")),
            );
        }
        ui.label(RichText::new(name).size(22.).strong());
    });
}
