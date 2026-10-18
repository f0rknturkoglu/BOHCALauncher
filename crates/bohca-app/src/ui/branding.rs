use super::*;

pub(super) fn install_fonts(ctx: &egui::Context) {
    let mut fallback = egui::FontDefinitions::default();
    fallback.families.insert(
        egui::FontFamily::Name("BOHCA Strong".into()),
        fallback.families[&egui::FontFamily::Proportional].clone(),
    );
    ctx.set_fonts(fallback);
    let ctx = ctx.clone();
    // Font disk access happens before installation, on a background thread.
    // Failure leaves the bundled, readable fallback active.
    let _ = std::thread::Builder::new()
        .name("bohca-fonts".into())
        .spawn(move || load_system_fonts(&ctx));
}
fn load_system_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:\\Windows"));
    // Use the installed Windows UI family; no redistribution of Apple's fonts.
    for (name, file) in [
        ("bohca-body", "segoeui.ttf"),
        ("bohca-bold", "segoeuib.ttf"),
    ] {
        if let Ok(bytes) = std::fs::read(root.join("Fonts").join(file)) {
            fonts
                .font_data
                .insert(name.into(), egui::FontData::from_owned(bytes).into());
        }
    }
    if fonts.font_data.contains_key("bohca-body") {
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .insert(0, "bohca-body".into());
    }
    let mut bold = fonts.families[&egui::FontFamily::Proportional].clone();
    if fonts.font_data.contains_key("bohca-bold") {
        bold.insert(0, "bohca-bold".into());
    }
    fonts
        .families
        .insert(egui::FontFamily::Name("BOHCA Strong".into()), bold);
    ctx.set_fonts(fonts);
    ctx.request_repaint();
}

pub(super) fn apply_theme(ctx: &egui::Context, dark: bool) {
    let mut style = (*ctx.global_style()).clone();
    style.visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    style.spacing.item_spacing = Vec2::new(12., 10.);
    style.spacing.button_padding = Vec2::new(14., 10.);
    style.spacing.interact_size.y = 40.;
    for (text, size, family) in [
        (
            egui::TextStyle::Heading,
            28.,
            egui::FontFamily::Name("BOHCA Strong".into()),
        ),
        (
            egui::TextStyle::Button,
            16.,
            egui::FontFamily::Name("BOHCA Strong".into()),
        ),
        (egui::TextStyle::Body, 17., egui::FontFamily::Proportional),
        (egui::TextStyle::Small, 14., egui::FontFamily::Proportional),
        (egui::TextStyle::Monospace, 15., egui::FontFamily::Monospace),
    ] {
        style
            .text_styles
            .insert(text, egui::FontId::new(size, family));
    }
    let accent = if dark {
        GOLD
    } else {
        Color32::from_rgb(125, 83, 19)
    };
    style.visuals.selection.bg_fill = if dark {
        Color32::from_rgb(76, 59, 32)
    } else {
        Color32::from_rgb(247, 226, 186)
    };
    style.visuals.selection.stroke = egui::Stroke::new(1., accent);
    style.visuals.hyperlink_color = accent;
    if dark {
        style.visuals.weak_text_color = Some(Color32::from_rgb(164, 174, 192));
        style.visuals.override_text_color = Some(Color32::from_rgb(232, 236, 242));
        style.visuals.panel_fill = Color32::from_rgb(19, 23, 30);
        style.visuals.window_fill = Color32::from_rgb(24, 29, 38);
        style.visuals.extreme_bg_color = Color32::from_rgb(12, 16, 22);
        style.visuals.faint_bg_color = Color32::from_rgb(28, 33, 43);
        style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(35, 41, 52);
        style.visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(35, 41, 52);
        style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(48, 54, 66);
        style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(48, 54, 66);
    }
    style.visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1., accent);
    style.visuals.widgets.active.bg_stroke = egui::Stroke::new(1., accent);
    ctx.set_global_style(style);
}

pub(super) fn provider_heading(ui: &mut egui::Ui, source: Source, subtitle: &str) {
    let bytes: Option<&'static [u8]> = match source {
        Source::Steam => Some(include_bytes!("../../assets/providers/steam.png")),
        Source::Epic => Some(include_bytes!("../../assets/providers/epic.png")),
        Source::Gog => Some(include_bytes!("../../assets/providers/gog.png")),
        Source::Amazon => Some(include_bytes!("../../assets/providers/amazon.png")),
        Source::Xbox => Some(include_bytes!("../../assets/providers/xbox.png")),
        Source::Ubisoft => Some(include_bytes!("../../assets/providers/ubisoft.png")),
        Source::BattleNet => Some(include_bytes!("../../assets/providers/battlenet.png")),
        Source::Itch => Some(include_bytes!("../../assets/providers/itch.png")),
        Source::Manual => None,
    };
    ui.horizontal(|ui| {
        if let Some(bytes) = bytes {
            let id = egui::Id::unique(("provider-logo", source));
            let mut texture = ui.ctx().data(|d| d.get_temp::<egui::TextureHandle>(id));
            if texture.is_none()
                && let Ok(image) = image::load_from_memory(bytes)
            {
                let rgba = image.to_rgba8();
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [rgba.width() as usize, rgba.height() as usize],
                    rgba.as_raw(),
                );
                texture = Some(ui.ctx().load_texture(
                    format!("{}-logo", source.key()),
                    image,
                    egui::TextureOptions::LINEAR,
                ));
                if let Some(texture) = &texture {
                    ui.ctx().data_mut(|d| d.insert_temp(id, texture.clone()));
                }
            }
            // Logos keep their own colours against a consistent dark badge,
            // including when the rest of the application uses light appearance.
            egui::Frame::new()
                .fill(Color32::from_rgb(27, 31, 40))
                .corner_radius(12)
                .inner_margin(10)
                .show(ui, |ui| {
                    if let Some(texture) = texture {
                        ui.add(
                            egui::Image::new(&texture)
                                .fit_to_exact_size(Vec2::splat(32.))
                                .alt_text(format!("{} logo", source.name())),
                        );
                    } else {
                        ui.allocate_space(Vec2::splat(32.));
                    }
                });
        }
        ui.vertical(|ui| {
            ui.label(RichText::new(source.name()).heading().size(21.));
            ui.label(RichText::new(subtitle).small().weak());
        });
    });
}

pub(super) fn source_badge(ui: &mut egui::Ui, source: Source) {
    let bytes: Option<&'static [u8]> = match source {
        Source::Steam => Some(include_bytes!("../../assets/providers/steam.png")),
        Source::Epic => Some(include_bytes!("../../assets/providers/epic.png")),
        Source::Gog => Some(include_bytes!("../../assets/providers/gog.png")),
        Source::Amazon => Some(include_bytes!("../../assets/providers/amazon.png")),
        Source::Xbox => Some(include_bytes!("../../assets/providers/xbox.png")),
        Source::Ubisoft => Some(include_bytes!("../../assets/providers/ubisoft.png")),
        Source::BattleNet => Some(include_bytes!("../../assets/providers/battlenet.png")),
        Source::Itch => Some(include_bytes!("../../assets/providers/itch.png")),
        Source::Manual => None,
    };
    egui::Frame::new()
        .fill(Color32::from_rgb(31, 36, 46))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if let Some(bytes) = bytes {
                    let id = egui::Id::unique(("provider-logo", source));
                    let mut texture = ui.ctx().data(|d| d.get_temp::<egui::TextureHandle>(id));
                    if texture.is_none()
                        && let Ok(image) = image::load_from_memory(bytes)
                    {
                        let rgba = image.to_rgba8();
                        let image = egui::ColorImage::from_rgba_unmultiplied(
                            [rgba.width() as usize, rgba.height() as usize],
                            rgba.as_raw(),
                        );
                        texture = Some(ui.ctx().load_texture(
                            format!("{}-logo", source.key()),
                            image,
                            egui::TextureOptions::LINEAR,
                        ));
                        if let Some(texture) = &texture {
                            ui.ctx().data_mut(|d| d.insert_temp(id, texture.clone()));
                        }
                    }
                    if let Some(texture) = texture {
                        ui.add(
                            egui::Image::new(&texture)
                                .fit_to_exact_size(Vec2::splat(16.))
                                .alt_text(format!("{} logo", source.name())),
                        );
                    }
                }
                ui.label(RichText::new(source.name()).small().strong());
            });
        });
}

pub(super) fn group<R>(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let result = egui::Frame::group(ui.style())
        .corner_radius(14)
        .inner_margin(18)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).heading().size(20.));
            if !subtitle.is_empty() {
                ui.label(RichText::new(subtitle).weak());
            }
            ui.add_space(12.);
            contents(ui)
        })
        .inner;
    ui.add_space(14.);
    result
}

impl App {
    pub(super) fn account_access(&mut self, ui: &mut egui::Ui, source: Source) {
        let native = source == Source::Steam;
        let busy = self.account_busy.contains(&source);
        let source_busy = self
            .data
            .sources
            .iter()
            .any(|s| s.source == source.key() && s.state == "running");
        let status = self.account_progress.get(&source);
        let state = status
            .map(|p| p.state)
            .or_else(|| {
                self.data
                    .accounts
                    .iter()
                    .find(|a| a.source == source)
                    .map(|a| a.state)
            })
            .unwrap_or_default();
        let (label, color) = match state {
            AccountState::Connected | AccountState::AuthenticatedLimited => {
                ("Identity verified", Color32::from_rgb(64, 176, 125))
            }
            AccountState::Connecting | AccountState::Refreshing => ("Connecting…", GOLD),
            AccountState::Expired => ("Sign in again", Color32::from_rgb(220, 133, 80)),
            _ => (
                "Not verified in this session",
                ui.visuals().weak_text_color(),
            ),
        };
        ui.horizontal(|ui| {
            if busy {
                ui.spinner();
            }
            ui.colored_label(color, label);
        });
        if let Some(status) = status {
            ui.label(&status.message);
        }
        if source == Source::Itch {
            let has_key = self.credentials.get("itch_key") == Some(&true);
            let has_oauth = !self.settings.itch_client_id.trim().is_empty();
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        !busy && !source_busy && !self.settings.offline && has_key,
                        egui::Button::new("Sync itch.io owned library"),
                    )
                    .clicked()
                {
                    self.send(Command::ConnectAccount {
                        source: Source::Itch,
                        interactive: false,
                    });
                }
                if has_oauth
                    && ui
                        .add_enabled(
                            !busy && !source_busy && !self.settings.offline,
                            egui::Button::new("Sign in with OAuth PKCE & sync"),
                        )
                        .clicked()
                {
                    self.send(Command::ConnectAccount {
                        source: Source::Itch,
                        interactive: true,
                    });
                }
                if ui.button("Open itch.io API keys page").clicked() {
                    self.send(Command::OpenItchApiKeys);
                }
                if ui.add_enabled(busy, egui::Button::new("Cancel")).clicked() {
                    self.send(Command::CancelSource(source));
                }
                if ui
                    .add_enabled(!busy && !source_busy, egui::Button::new("Disconnect"))
                    .clicked()
                {
                    self.send(Command::DisconnectAccount(source));
                }
            });
            ui.small(if has_key {
                "itch.io token or personal API key is saved in Windows Credential Manager (slot: itch_key). Sync verifies your profile and fetches all owned download keys."
            } else {
                "Configure your itch.io OAuth Client ID (OAuth 2.0 Authorization Code + PKCE S256) in Settings → General, or save a personal API key under Settings → Metadata & keys → itch.io API key."
            });
            return;
        }
        ui.horizontal_wrapped(|ui| {
            for (text, interactive) in [
                (if native { "Sign in" } else { "Sign in & sync" }, true),
                (
                    if native {
                        "Verify saved session"
                    } else {
                        "Sync library"
                    },
                    false,
                ),
            ] {
                if ui
                    .add_enabled(
                        !busy && !source_busy && !self.settings.offline,
                        egui::Button::new(text),
                    )
                    .clicked()
                {
                    self.send(if native {
                        Command::NativeAccount {
                            source,
                            interactive: Some(interactive),
                        }
                    } else {
                        Command::ConnectAccount {
                            source,
                            interactive,
                        }
                    });
                }
            }
            if source == Source::Gog && busy && ui.button("Signed in — verify").clicked() {
                self.send(Command::VerifyGog);
            }
            if ui.add_enabled(busy, egui::Button::new("Cancel")).clicked() {
                self.send(Command::CancelSource(source));
            }
            if ui
                .add_enabled(!busy && !source_busy, egui::Button::new("Disconnect"))
                .clicked()
            {
                self.send(if native {
                    Command::NativeAccount {
                        source,
                        interactive: None,
                    }
                } else {
                    Command::DisconnectAccount(source)
                });
            }
        });
        if native {
            ui.small(match source {
                Source::Steam => "OpenID verifies your SteamID. Owned-library sync still uses your Steam API key and privacy settings. Verification can reopen Steam's sign-in window.",
                Source::Amazon => "Sign-in verifies your Amazon identity. Import cached games separately in Sources; live Amazon inventory sync is not implemented.",
                _ => "Sign-in verifies your Xbox profile. Game ownership, Game Pass and subscriptions are not inferred from profile or play history.",
            });
        }
        if source == Source::Amazon {
            ui.small("Live Amazon game library. A first-time connection may require signing in again to register BOHCA's device session.");
        }
        if source == Source::Xbox {
            ui.small("Microsoft Store licenses and PC Game Pass / Ultimate access are synchronized separately. Microsoft may reopen sign-in when synchronizing. Subscription access expires locally after 24 hours without a new verification.");
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn bundled_logos_decode() -> anyhow::Result<()> {
        for bytes in [
            include_bytes!("../../assets/providers/steam.png").as_slice(),
            include_bytes!("../../assets/providers/epic.png"),
            include_bytes!("../../assets/providers/gog.png"),
            include_bytes!("../../assets/providers/amazon.png"),
            include_bytes!("../../assets/providers/xbox.png"),
            include_bytes!("../../assets/providers/ubisoft.png"),
            include_bytes!("../../assets/providers/battlenet.png"),
            include_bytes!("../../assets/providers/itch.png"),
            include_bytes!("../../assets/providers/steamgriddb.png"),
            include_bytes!("../../assets/providers/twitch.png"),
        ] {
            let image = image::load_from_memory(bytes)?;
            assert!(image.width() > 0 && image.height() > 0);
        }
        Ok(())
    }
}
