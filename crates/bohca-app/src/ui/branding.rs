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
        ("bohca-semibold", "seguisb.ttf"),
        ("bohca-bold", "segoeuib.ttf"),
        ("bohca-symbols", "seguisym.ttf"),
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
    if fonts.font_data.contains_key("bohca-symbols") {
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .push("bohca-symbols".into());
    }
    let mut bold = fonts.families[&egui::FontFamily::Proportional].clone();
    if fonts.font_data.contains_key("bohca-bold") {
        bold.insert(0, "bohca-bold".into());
    }
    if fonts.font_data.contains_key("bohca-semibold") {
        bold.insert(0, "bohca-semibold".into());
    }
    fonts
        .families
        .insert(egui::FontFamily::Name("BOHCA Strong".into()), bold);
    ctx.set_fonts(fonts);
    ctx.request_repaint();
}

pub(super) fn apply_theme_quick(ctx: &egui::Context, dark: bool) {
    let settings = Settings {
        dark_mode: dark,
        theme_mode: if dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        },
        ..Default::default()
    };
    apply_theme(ctx, &settings);
}

pub(super) fn apply_theme(ctx: &egui::Context, settings: &Settings) {
    let sys_theme = bohca_platform_windows::query_system_theme();
    let dark = match settings.theme_mode {
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
        ThemeMode::System => sys_theme.dark_mode,
    };
    let mut style = (*ctx.global_style()).clone();
    style.visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };

    // A shared spacing and surface rhythm keeps every native screen consistent.
    style.spacing.item_spacing = Vec2::new(10., 8.);
    style.spacing.button_padding = Vec2::new(12., 7.);
    style.spacing.interact_size.y = 34.;
    style.spacing.window_margin = egui::Margin::same(16);

    for (text, size, family) in [
        (
            egui::TextStyle::Heading,
            26.,
            egui::FontFamily::Name("BOHCA Strong".into()),
        ),
        (
            egui::TextStyle::Button,
            15.,
            egui::FontFamily::Name("BOHCA Strong".into()),
        ),
        (egui::TextStyle::Body, 15.5, egui::FontFamily::Proportional),
        (egui::TextStyle::Small, 13., egui::FontFamily::Proportional),
        (egui::TextStyle::Monospace, 14., egui::FontFamily::Monospace),
    ] {
        style
            .text_styles
            .insert(text, egui::FontId::new(size, family));
    }

    let (accent, bg_tint) = match settings.theme_palette {
        ThemePalette::Default => {
            if dark {
                (GOLD, Color32::from_rgb(19, 23, 30))
            } else {
                (
                    Color32::from_rgb(125, 83, 19),
                    Color32::from_rgb(244, 246, 249),
                )
            }
        }
        ThemePalette::OledBlack => {
            if dark {
                (Color32::from_rgb(88, 166, 255), Color32::from_rgb(0, 0, 0))
            } else {
                (
                    Color32::from_rgb(37, 99, 235),
                    Color32::from_rgb(255, 255, 255),
                )
            }
        }
        ThemePalette::Emerald => {
            if dark {
                (
                    Color32::from_rgb(16, 185, 129),
                    Color32::from_rgb(13, 23, 20),
                )
            } else {
                (
                    Color32::from_rgb(5, 150, 105),
                    Color32::from_rgb(240, 253, 244),
                )
            }
        }
        ThemePalette::Crimson => {
            if dark {
                (
                    Color32::from_rgb(244, 63, 94),
                    Color32::from_rgb(24, 13, 17),
                )
            } else {
                (
                    Color32::from_rgb(225, 29, 72),
                    Color32::from_rgb(255, 241, 242),
                )
            }
        }
        ThemePalette::Amethyst => {
            if dark {
                (
                    Color32::from_rgb(168, 85, 247),
                    Color32::from_rgb(20, 14, 30),
                )
            } else {
                (
                    Color32::from_rgb(147, 51, 234),
                    Color32::from_rgb(250, 245, 255),
                )
            }
        }
        ThemePalette::NordicFrost => {
            if dark {
                (
                    Color32::from_rgb(6, 182, 212),
                    Color32::from_rgb(11, 22, 27),
                )
            } else {
                (
                    Color32::from_rgb(8, 145, 178),
                    Color32::from_rgb(236, 254, 255),
                )
            }
        }
        ThemePalette::CleanPorcelain => {
            if dark {
                (
                    Color32::from_rgb(59, 130, 246),
                    Color32::from_rgb(17, 24, 39),
                )
            } else {
                (
                    Color32::from_rgb(37, 99, 235),
                    Color32::from_rgb(248, 250, 252),
                )
            }
        }
        ThemePalette::WarmSepia => {
            if dark {
                (
                    Color32::from_rgb(245, 158, 11),
                    Color32::from_rgb(28, 25, 23),
                )
            } else {
                (
                    Color32::from_rgb(180, 83, 9),
                    Color32::from_rgb(251, 248, 243),
                )
            }
        }
        ThemePalette::SystemAdaptive => {
            let [r, g, b] = sys_theme.accent_rgb.unwrap_or([216, 169, 72]);
            let sys_accent = Color32::from_rgb(r, g, b);
            if dark {
                let tint_r = ((16.0 * 0.90) + (r as f32 * 0.10)) as u8;
                let tint_g = ((20.0 * 0.90) + (g as f32 * 0.10)) as u8;
                let tint_b = ((26.0 * 0.90) + (b as f32 * 0.10)) as u8;
                (sys_accent, Color32::from_rgb(tint_r, tint_g, tint_b))
            } else {
                let tint_r = ((245.0 * 0.94) + (r as f32 * 0.06)) as u8;
                let tint_g = ((246.0 * 0.94) + (g as f32 * 0.06)) as u8;
                let tint_b = ((248.0 * 0.94) + (b as f32 * 0.06)) as u8;
                (sys_accent, Color32::from_rgb(tint_r, tint_g, tint_b))
            }
        }
    };

    style.visuals.selection.bg_fill = if dark {
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 32)
    } else {
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 24)
    };
    style.visuals.selection.stroke = egui::Stroke::new(1., accent);
    style.visuals.hyperlink_color = accent;

    if dark {
        style.visuals.weak_text_color = Some(Color32::from_rgb(164, 174, 192));
        style.visuals.override_text_color = Some(Color32::from_rgb(232, 236, 242));
        style.visuals.panel_fill = bg_tint;
        style.visuals.window_fill = Color32::from_rgb(
            bg_tint.r().saturating_add(6),
            bg_tint.g().saturating_add(6),
            bg_tint.b().saturating_add(8),
        );
        style.visuals.extreme_bg_color = Color32::from_rgb(
            bg_tint.r().saturating_sub(6),
            bg_tint.g().saturating_sub(6),
            bg_tint.b().saturating_sub(6),
        );
        style.visuals.faint_bg_color = Color32::from_rgb(
            bg_tint.r().saturating_add(10),
            bg_tint.g().saturating_add(10),
            bg_tint.b().saturating_add(14),
        );
        style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(
            bg_tint.r().saturating_add(16),
            bg_tint.g().saturating_add(16),
            bg_tint.b().saturating_add(22),
        );
        style.visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(
            bg_tint.r().saturating_add(14),
            bg_tint.g().saturating_add(14),
            bg_tint.b().saturating_add(18),
        );
        style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(
            bg_tint.r().saturating_add(26),
            bg_tint.g().saturating_add(26),
            bg_tint.b().saturating_add(34),
        );
        style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(
            bg_tint.r().saturating_add(24),
            bg_tint.g().saturating_add(24),
            bg_tint.b().saturating_add(30),
        );
    } else {
        style.visuals.weak_text_color = Some(Color32::from_rgb(91, 101, 117));
        style.visuals.override_text_color = Some(Color32::from_rgb(30, 38, 50));
        style.visuals.panel_fill = bg_tint;
        style.visuals.window_fill = Color32::WHITE;
        style.visuals.faint_bg_color = Color32::from_rgb(
            bg_tint.r().saturating_sub(8),
            bg_tint.g().saturating_sub(8),
            bg_tint.b().saturating_sub(8),
        );
        style.visuals.extreme_bg_color = Color32::from_rgb(238, 240, 243);
    }
    let border = if dark {
        Color32::from_white_alpha(18)
    } else {
        Color32::from_black_alpha(22)
    };
    style.visuals.window_corner_radius = egui::CornerRadius::same(12);
    style.visuals.menu_corner_radius = egui::CornerRadius::same(10);
    style.visuals.window_stroke = egui::Stroke::new(1., border);
    for widget in [
        &mut style.visuals.widgets.noninteractive,
        &mut style.visuals.widgets.inactive,
        &mut style.visuals.widgets.hovered,
        &mut style.visuals.widgets.active,
        &mut style.visuals.widgets.open,
    ] {
        widget.corner_radius = egui::CornerRadius::same(8);
    }
    style.visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1., border);
    style.visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1., border);
    style.visuals.widgets.hovered.bg_stroke = egui::Stroke::NONE;
    style.visuals.widgets.active.bg_stroke = egui::Stroke::new(1., accent);
    ctx.set_global_style(style);
}

pub(super) fn surface(ui: &egui::Ui) -> egui::Frame {
    egui::Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .corner_radius(12)
        .inner_margin(16)
}

pub(super) fn page_frame(ui: &egui::Ui) -> egui::Frame {
    egui::Frame::new()
        .fill(ui.visuals().panel_fill)
        .inner_margin(20)
}

pub(super) fn provider_bytes(source: Source) -> Option<&'static [u8]> {
    match source {
        Source::Steam => Some(include_bytes!("../../assets/providers/steam.png")),
        Source::Epic => Some(include_bytes!("../../assets/providers/epic.png")),
        Source::Gog => Some(include_bytes!("../../assets/providers/gog.png")),
        Source::Amazon => Some(include_bytes!("../../assets/providers/amazon.png")),
        Source::Xbox => Some(include_bytes!("../../assets/providers/xbox.png")),
        Source::Ubisoft => Some(include_bytes!("../../assets/providers/ubisoft.png")),
        Source::BattleNet => Some(include_bytes!("../../assets/providers/battlenet.png")),
        Source::Itch => Some(include_bytes!("../../assets/providers/itch.png")),
        Source::Ea => Some(include_bytes!("../../assets/providers/ea.png")),
        Source::Rockstar => Some(include_bytes!("../../assets/providers/rockstar.png")),
        Source::Manual => None,
    }
}
pub(super) fn provider_heading(ui: &mut egui::Ui, source: Source, subtitle: &str) {
    ui.horizontal(|ui| {
        source_logo(ui, source, 32.);
        ui.vertical(|ui| {
            ui.label(RichText::new(source.name()).strong().size(22.));
            ui.weak(subtitle);
        });
    });
}
pub(super) fn source_logo(ui: &mut egui::Ui, source: Source, size: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    if let Some(id) = super::icons::provider_texture(ui.ctx(), source, size) {
        ui.painter().image(
            id,
            rect,
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
            Color32::WHITE,
        );
    } else {
        super::icons::paint(
            ui,
            super::icons::Icon::Library,
            rect,
            ui.visuals().weak_text_color(),
        );
    }
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Image, ui.is_enabled(), source.name())
    });
    response.on_hover_text(source.name())
}
pub(super) fn source_badge(ui: &mut egui::Ui, source: Source) {
    source_pill(ui, source, source.name(), 20.);
}
pub(super) fn source_pill(ui: &mut egui::Ui, source: Source, label: &str, size: f32) {
    egui::Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(9, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 7.;
                source_logo(ui, source, size);
                ui.label(RichText::new(label).small());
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
                if self.connection_active(super::connection_health::source_id(source)) {
                    ("Active", Color32::from_rgb(64, 176, 125))
                } else {
                    (
                        "Saved connection · online check pending",
                        ui.visuals().weak_text_color(),
                    )
                }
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

pub(super) fn paint_slashed_controller(
    painter: &egui::Painter,
    center: egui::Pos2,
    size: f32,
    body_color: Color32,
    slash_color: Color32,
) {
    let s = size / 16.0;
    // 1. Controller body - rounded rectangle
    let body_rect = egui::Rect::from_center_size(
        center + egui::vec2(0., 1.0 * s),
        egui::vec2(13.0 * s, 8.0 * s),
    );
    painter.rect_stroke(
        body_rect,
        2.5 * s,
        egui::Stroke::new(1.2 * s, body_color),
        egui::StrokeKind::Inside,
    );

    // 2. Controller grips (left/right bottom flare)
    painter.line_segment(
        [
            center + egui::vec2(-4.5 * s, 4.5 * s),
            center + egui::vec2(-3.5 * s, 6.5 * s),
        ],
        egui::Stroke::new(1.2 * s, body_color),
    );
    painter.line_segment(
        [
            center + egui::vec2(4.5 * s, 4.5 * s),
            center + egui::vec2(3.5 * s, 6.5 * s),
        ],
        egui::Stroke::new(1.2 * s, body_color),
    );

    // 3. Left D-pad (+)
    painter.line_segment(
        [
            center + egui::vec2(-4.5 * s, 1.0 * s),
            center + egui::vec2(-2.2 * s, 1.0 * s),
        ],
        egui::Stroke::new(1.0 * s, body_color),
    );
    painter.line_segment(
        [
            center + egui::vec2(-3.35 * s, -0.15 * s),
            center + egui::vec2(-3.35 * s, 2.15 * s),
        ],
        egui::Stroke::new(1.0 * s, body_color),
    );

    // 4. Right action buttons (dots)
    painter.circle_filled(center + egui::vec2(2.5 * s, 1.0 * s), 0.85 * s, body_color);
    painter.circle_filled(center + egui::vec2(4.2 * s, 1.0 * s), 0.85 * s, body_color);

    // 5. Diagonal strike-through slash across controller
    let p_start = center + egui::vec2(-7.0 * s, 6.5 * s);
    let p_end = center + egui::vec2(7.0 * s, -6.5 * s);
    // Dark cutout backdrop for clean slash separation
    painter.line_segment(
        [p_start, p_end],
        egui::Stroke::new(2.8 * s, Color32::from_black_alpha(180)),
    );
    // Sharp colored slash
    painter.line_segment([p_start, p_end], egui::Stroke::new(1.5 * s, slash_color));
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
            include_bytes!("../../assets/providers/ea.png"),
            include_bytes!("../../assets/providers/rockstar.png"),
            include_bytes!("../../assets/providers/steamgriddb.png"),
            include_bytes!("../../assets/providers/twitch.png"),
        ] {
            let image = image::load_from_memory(bytes)?;
            assert!(image.width() > 0 && image.height() > 0);
        }
        Ok(())
    }
}
