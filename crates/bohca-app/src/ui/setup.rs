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
        ui.add_space(8.);
        ui.horizontal(|ui| {
            let (badge_rect, _) =
                ui.allocate_exact_size(egui::vec2(110., 22.), egui::Sense::hover());
            ui.painter()
                .rect_filled(badge_rect, 11., GOLD.linear_multiply(0.2));
            ui.painter().text(
                badge_rect.center(),
                egui::Align2::CENTER_CENTER,
                "SETUP WIZARD",
                egui::FontId::new(10.5, egui::FontFamily::Name("BOHCA Strong".into())),
                GOLD,
            );
            ui.weak("Configure accounts, metadata providers, and game scanning at your own pace.");
        });
        ui.add_space(6.);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "Step {} of {}: {}",
                    step + 1,
                    STEPS.len(),
                    STEPS[step]
                ))
                .heading()
                .size(20.),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                egui::ComboBox::from_id_salt("setup-jump-top")
                    .selected_text("Jump to stepâ€¦")
                    .show_ui(ui, |ui| {
                        for (i, title) in STEPS.iter().enumerate() {
                            if ui
                                .selectable_label(i == step, format!("{}. {title}", i + 1))
                                .clicked()
                            {
                                self.advance_setup(i);
                            }
                        }
                    });
            });
        });
        ui.add_space(6.);
        let progress = (step + 1) as f32 / STEPS.len() as f32;
        let (bar_rect, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 6.), egui::Sense::hover());
        ui.painter()
            .rect_filled(bar_rect, 3., ui.visuals().faint_bg_color);
        let filled_w = bar_rect.width() * progress;
        ui.painter().rect_filled(
            egui::Rect::from_min_size(bar_rect.min, egui::vec2(filled_w, bar_rect.height())),
            3.,
            ui.visuals().selection.stroke.color,
        );
        ui.add_space(14.);

        match step {
            0 => group(
                ui,
                "Welcome to BOHCA Launcher",
                "Your games, your saves, your artwork â€” local, private, and unified.",
                |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let card_w = ((ui.available_width() - 16.) / 3.).max(180.);
                        for (title, desc, icon) in [
                            ("Store Accounts", "Connect Steam, Epic, GOG, Xbox & Amazon to aggregate all your libraries.", icons::Icon::Connections),
                            ("Artwork & Details", "Automatic high-res covers, logos, and descriptions via IGDB & SGDB.", icons::Icon::Grid),
                            ("Local & Offline First", "Your library runs completely standalone. No cloud lock-in, zero telemetry.", icons::Icon::Library),
                        ] {
                            egui::Frame::new()
                                .fill(ui.visuals().faint_bg_color)
                                .corner_radius(10)
                                .stroke(egui::Stroke::new(1., ui.visuals().widgets.noninteractive.bg_stroke.color))
                                .inner_margin(12)
                                .show(ui, |ui| {
                                    ui.set_width(card_w);
                                    ui.horizontal(|ui| {
                                        let (r, _) = ui.allocate_exact_size(Vec2::splat(20.), egui::Sense::hover());
                                        icons::paint(ui, icon, r, ui.visuals().selection.stroke.color);
                                        ui.label(RichText::new(title).strong().size(14.));
                                    });
                                    ui.add_space(4.);
                                    ui.label(RichText::new(desc).small().weak());
                                });
                        }
                    });
                    ui.add_space(16.);
                    ui.separator();
                    ui.add_space(8.);
                    ui.label(RichText::new("Preferences & Appearance").strong());
                    ui.add_space(6.);
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.settings.dark_mode, "Dark appearance");
                        ui.add_space(16.);
                        ui.checkbox(&mut self.settings.offline, "Offline mode");
                    });
                    super::branding::apply_theme(ui.ctx(), &self.settings);
                    ui.add_space(8.);
                    store_market(ui, &mut self.settings.store_market);
                    ui.small("Microsoft Store region determines local catalog and Game Pass availability.");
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
                self.setup_key(
                    ui,
                    "igdb_client_id",
                    "Game information Â· Client ID",
                    "IGDB uses your own Twitch application. Register an application, then save its Client ID.",
                    "https://dev.twitch.tv/console/apps",
                );
                self.setup_key(
                    ui,
                    "igdb_token",
                    "Game information Â· Access token",
                    "Save your Twitch app access token. If it expires, replace it here. Keep the application secret out of BOHCA.",
                    "https://api-docs.igdb.com/#account-creation",
                );
            }
            8 => {
                self.setup_key(
                    ui,
                    "steam_key",
                    "Steam account inventory",
                    "Steam OpenID identifies your account. Listing owned games also needs your API key and public game details.",
                    "https://steamcommunity.com/dev/apikey",
                );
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
            9 => group(
                ui,
                "Discover your installed games",
                "Scan one source at a time. Existing accounts and manual edits stay intact.",
                |ui| {
                    ui.label(
                        RichText::new(format!(
                            "ðŸŽ® {} games currently discovered in your library",
                            self.data.games.len()
                        ))
                        .strong(),
                    );
                    ui.add_space(10.);
                    ui.horizontal_wrapped(|ui| {
                        for source in [
                            Source::Steam,
                            Source::Epic,
                            Source::Gog,
                            Source::Amazon,
                            Source::Ubisoft,
                            Source::BattleNet,
                            Source::Itch,
                            Source::Ea,
                            Source::Rockstar,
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
                    });
                    ui.add_space(10.);
                    if ui.button("Choose Xbox / Windows applications").clicked() {
                        self.send(Command::Packages);
                    }
                    ui.add_space(10.);
                    library_tools::accordion("itch.io Â· optional account key").show(ui, |ui| {
                        self.setup_key(
                            ui,
                            "itch_key",
                            "itch.io inventory",
                            "Add your own key only if you use itch.io account synchronization.",
                            "https://itch.io/user/settings/api-keys",
                        );
                        ui.label(
                            "Your itch.io OAuth Client ID (optional alternative to an API key)",
                        );
                        ui.text_edit_singleline(&mut self.settings.itch_client_id);
                        ui.hyperlink_to(
                            "Register your own OAuth application",
                            "https://itch.io/user/settings/applications",
                        );
                    });
                    ui.add_space(8.);
                    ui.checkbox(
                        &mut self.settings.sync_on_start,
                        "Discover Steam installations when BOHCA starts",
                    );
                },
            ),
            _ => group(
                ui,
                "Your library is ready!",
                "Complete missing metadata for the entire library with one action.",
                |ui| {
                    ui.label("BOHCA uses existing provider IDs and unique exact title matches. Ambiguous games remain available for manual review. Locked artwork and your edits are protected.");
                    ui.add_space(8.);
                    self.metadata_action(ui);
                    ui.add_space(16.);
                    let (rect, response) =
                        ui.allocate_exact_size(egui::vec2(240., 44.), egui::Sense::click());
                    let fill = if response.hovered() {
                        ui.visuals().selection.stroke.color
                    } else {
                        ui.visuals().selection.bg_fill
                    };
                    ui.painter().rect_filled(rect, 8., fill);
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "Open My Library",
                        egui::FontId::new(16., egui::FontFamily::Name("BOHCA Strong".into())),
                        Color32::WHITE,
                    );
                    if response.clicked() {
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
        ui.add_space(12.);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    step > 0,
                    egui::Button::new("← Back").min_size(egui::vec2(80., 34.)),
                )
                .clicked()
            {
                self.advance_setup(step.saturating_sub(1));
            }
            if step + 1 < STEPS.len() && ui.small_button("Skip this step").clicked() {
                self.advance_setup(step + 1);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if step + 1 < STEPS.len() {
                    let next_label = format!("Continue to {} →", STEPS[step + 1]);
                    if ui
                        .add(
                            egui::Button::new(RichText::new(next_label).strong())
                                .min_size(egui::vec2(140., 34.)),
                        )
                        .clicked()
                    {
                        self.advance_setup(step + 1);
                    }
                } else if ui
                    .add(
                        egui::Button::new(RichText::new("Finish Setup ->").strong())
                            .min_size(egui::vec2(140., 34.)),
                    )
                    .clicked()
                {
                    self.settings.setup_complete = true;
                    self.send(Command::Settings(self.settings.clone()));
                    self.surface = Surface::Library;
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
            ui.horizontal(|ui| {
                self.connection_status(ui, super::connection_health::key_id(slot));
                if ui
                    .add_enabled(
                        configured && !self.settings.offline,
                        egui::Button::new("Check now"),
                    )
                    .clicked()
                {
                    self.send(Command::CheckConnections(Some(
                        super::connection_health::key_id(slot).into(),
                    )));
                }
            });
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
        self.metadata_manager(ui);
    }
}

pub(super) fn key_instructions(ui: &mut egui::Ui, slot: &str, url: &str) {
    let (action, steps): (&str, &[&str]) = match slot {
        "steamgriddb" => (
            "Open SteamGridDB API keys",
            &[
                "Sign in to SteamGridDB with your Steam account.",
                "Open Profile â†’ Preferences â†’ API. Copy your API key (generate one if needed).",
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
                "Use the same Twitch application's Client ID and Client Secret from Manage â†’ New Secret.",
                "Follow the official token guide below: send a POST to https://id.twitch.tv/oauth2/token with client_id, client_secret and grant_type=client_credentials.",
                "Copy only access_token from the response into the field above and save it. Replace it here when it expires; BOHCA does not need your Client Secret.",
            ],
        ),
        "steam_key" => (
            "Open Steam Web API keys",
            &[
                "Sign in to Steam on the official key page. Copy the existing key, or complete the registration form if offered.",
                "Paste the Key value below and save it. Steam sign-in alone does not supply an API key.",
                "In Steam â†’ Edit Profile â†’ Privacy Settings, make Game details Public. Then check your SteamID64 below and sync owned games.",
            ],
        ),
        "itch_key" => (
            "Open itch.io API keys",
            &[
                "Sign in to itch.io and open User Settings â†’ API keys.",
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
        ui.hyperlink_to("Twitch Â· Create an app access token", "https://dev.twitch.tv/docs/authentication/getting-tokens-oauth/#client-credentials-grant-flow");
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
                    ("TR", "TÃ¼rkiye"),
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
            "IGDB Â· Twitch",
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
