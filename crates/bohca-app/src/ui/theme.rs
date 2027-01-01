use bohca_core::t;
use bohca_core::{ConnectionStatus, Source, ThemeMode, ThemePalette};
use bohca_platform_windows::SystemThemeInfo;
use gpui::{Hsla, Pixels, WindowAppearance, hsla, px, rgb, rgba};
use std::sync::OnceLock;

/// Convert an `(r, g, b)` byte triple into GPUI `Hsla`.
pub fn rgb_u8(r: u8, g: u8, b: u8) -> Hsla {
    let packed = (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b);
    rgb(packed).into()
}

/// Convert `(r, g, b, a)` bytes into GPUI `Hsla`.
pub fn rgba_u8(r: u8, g: u8, b: u8, a: u8) -> Hsla {
    let packed = (u32::from(r) << 24) | (u32::from(g) << 16) | (u32::from(b) << 8) | u32::from(a);
    rgba(packed).into()
}

pub const GOLD_RGB: [u8; 3] = [247, 190, 78];

// Spacing & geometry rhythm (4px grid)
pub const SPACE_1: Pixels = px(4.0);
pub const SPACE_2: Pixels = px(8.0);
pub const SPACE_3: Pixels = px(12.0);
pub const SPACE_4: Pixels = px(16.0);
pub const SPACE_5: Pixels = px(20.0);
pub const SPACE_6: Pixels = px(24.0);

pub const RADIUS_SM: Pixels = px(6.0);
/// Buttons, tabs and the search box.
pub const RADIUS_CONTROL: Pixels = px(8.0);
pub const RADIUS_MD: Pixels = px(8.0);
/// Only for dots, switches, counters and progress bars.
pub const RADIUS_PILL: Pixels = px(999.0);
pub const RADIUS_CARD: Pixels = px(8.0);
pub const RADIUS_SURFACE: Pixels = px(12.0);

pub const TEXT_XS: Pixels = px(11.0);
pub const TEXT_SM: Pixels = px(12.0);
pub const TEXT_BASE: Pixels = px(13.0);
pub const TEXT_MD: Pixels = px(14.0);
pub const TEXT_LG: Pixels = px(17.0);

/// Height of the transparent title bar that floats above every surface.
pub const TITLEBAR_HEIGHT: f32 = 56.0;
/// Navigation rail widths (icons only / icons with labels).
pub const RAIL_WIDTH: f32 = 76.0;
pub const RAIL_WIDTH_OPEN: f32 = 208.0;
/// Horizontal gutter between the rail and page content.
pub const GUTTER: f32 = 28.0;

const SYSTEM_FAMILY: &str = "Segoe UI";
static FAMILY: OnceLock<&'static str> = OnceLock::new();

/// Registers the bundled typeface; Windows' own font stands in if that fails.
pub fn init_fonts(cx: &gpui::App) {
    FAMILY.get_or_init(|| {
        let text = cx.text_system();
        match text.add_fonts(super::assets::interface_fonts()) {
            Ok(()) if text.all_font_names().iter().any(|name| name == "Geist") => "Geist",
            Ok(()) => SYSTEM_FAMILY,
            Err(error) => {
                tracing::warn!(%error, "Bundled interface font could not be loaded");
                SYSTEM_FAMILY
            }
        }
    });
}

pub fn font_family() -> &'static str {
    FAMILY.get().copied().unwrap_or(SYSTEM_FAMILY)
}

#[derive(Clone, Copy, Debug)]
pub struct ThemeTokens {
    pub dark: bool,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_active: Hsla,
    pub accent_contrast: Hsla,
    pub accent_text: Hsla,
    pub warning_text: Hsla,
    pub warning_bg: Hsla,

    // 5-tier surface elevation hierarchy
    pub panel_fill: Hsla,
    pub faint_bg: Hsla,
    pub elevated_bg: Hsla,
    pub extreme_bg: Hsla,

    // Translucent layers for controls that sit on artwork or the bare canvas
    pub glass: Hsla,
    pub glass_hover: Hsla,
    pub glass_border: Hsla,

    // Interactive widget surfaces
    pub widget_weak_bg: Hsla,
    pub widget_hover_bg: Hsla,
    pub widget_active_bg: Hsla,

    // Multi-tier borders & focus ring
    pub border_subtle: Hsla,
    pub border: Hsla,
    pub border_hover: Hsla,
    pub focus_ring: Hsla,

    // Typography & selection
    pub text: Hsla,
    pub text_muted: Hsla,
    pub selection_bg: Hsla,

    // Semantic status colors
    pub installed_green: Hsla,
    pub heart_pink: Hsla,
    pub status_active: Hsla,
    pub status_expired: Hsla,
    pub error_text: Hsla,
    pub error_bg: Hsla,
    pub bell_error_bg: Hsla,

    // Cinema hero header (deep dark backdrop harmonious with active palette)
    pub cinema_bg: Hsla,
    pub cinema_text: Hsla,
    pub cinema_muted: Hsla,
    /// Only lines and plain surfaces: no tint and no artwork behind text.
    pub contrast: bool,
}

fn srgb_channel_linear(c: u8) -> f32 {
    let s = f32::from(c) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

/// WCAG 2.1 relative luminance in `[0.0, 1.0]`.
pub fn relative_luminance(rgb: [u8; 3]) -> f32 {
    0.2126 * srgb_channel_linear(rgb[0])
        + 0.7152 * srgb_channel_linear(rgb[1])
        + 0.0722 * srgb_channel_linear(rgb[2])
}

/// WCAG 2.1 contrast ratio in `[1.0, 21.0]`.
pub fn contrast_ratio(a: [u8; 3], b: [u8; 3]) -> f32 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

fn blend_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let mix = |x: u8, y: u8| -> u8 {
        ((f32::from(x) * (1.0 - t) + f32::from(y) * t).round()).clamp(0.0, 255.0) as u8
    };
    [mix(a[0], b[0]), mix(a[1], b[1]), mix(a[2], b[2])]
}

fn clamp_system_accent(rgb: [u8; 3], dark: bool) -> [u8; 3] {
    let lum = relative_luminance(rgb);
    if dark {
        // Keep accent bright enough on dark canvases while preserving chroma.
        if lum < 0.16 {
            blend_rgb(rgb, [235, 240, 248], 0.45)
        } else {
            rgb
        }
    } else if lum > 0.35 {
        // Darken overly pastel system accents so light-mode buttons/text stay readable.
        blend_rgb(rgb, [16, 24, 40], 0.48)
    } else {
        rgb
    }
}

fn pick_button_ink(bg: [u8; 3]) -> [u8; 3] {
    let light_ink = [255, 255, 255];
    let dark_ink = [15, 20, 28];
    if contrast_ratio(bg, light_ink) >= contrast_ratio(bg, dark_ink) {
        light_ink
    } else {
        dark_ink
    }
}

fn ensure_accent_ink_on_surface(accent: [u8; 3], surface: [u8; 3], dark: bool) -> [u8; 3] {
    let mut candidate = accent;
    let target = if dark { [248, 250, 252] } else { [15, 23, 42] };
    for _ in 0..16 {
        if contrast_ratio(candidate, surface) >= 4.55 {
            return candidate;
        }
        candidate = blend_rgb(candidate, target, 0.14);
    }
    candidate
}

fn ensure_cta_contrast(accent: [u8; 3], dark: bool) -> ([u8; 3], [u8; 3]) {
    let mut candidate = accent;
    let nudge = if dark { [248, 250, 252] } else { [15, 23, 42] };
    for _ in 0..16 {
        let ink = pick_button_ink(candidate);
        if contrast_ratio(candidate, ink) >= 4.55 {
            return (candidate, ink);
        }
        candidate = blend_rgb(candidate, nudge, 0.12);
    }
    let ink = pick_button_ink(candidate);
    (candidate, ink)
}

fn resolve_accent_and_canvas(
    palette: ThemePalette,
    dark: bool,
    sys_theme: &SystemThemeInfo,
) -> ([u8; 3], [u8; 3]) {
    match palette {
        ThemePalette::Default => {
            if dark {
                (GOLD_RGB, [9, 14, 24])
            } else {
                ([146, 91, 14], [244, 245, 248])
            }
        }
        ThemePalette::OledBlack => {
            if dark {
                ([96, 165, 250], [0, 0, 0])
            } else {
                ([29, 78, 216], [245, 246, 248])
            }
        }
        ThemePalette::Emerald => {
            if dark {
                ([16, 185, 129], [8, 14, 12])
            } else {
                ([4, 120, 87], [241, 248, 244])
            }
        }
        ThemePalette::Crimson => {
            if dark {
                // High-contrast crimson with crisp white ink (> 4.7:1)
                ([225, 29, 72], [15, 9, 11])
            } else {
                ([190, 18, 60], [250, 243, 244])
            }
        }
        ThemePalette::Amethyst => {
            if dark {
                // Vibrant amethyst passing AA 4.5:1 with white ink
                ([147, 51, 234], [13, 10, 20])
            } else {
                ([126, 34, 206], [246, 243, 251])
            }
        }
        ThemePalette::NordicFrost => {
            if dark {
                ([34, 211, 238], [8, 14, 18])
            } else {
                ([14, 116, 144], [241, 248, 250])
            }
        }
        ThemePalette::CleanPorcelain => {
            if dark {
                // Clean cobalt blue passing AA 4.5:1 with white ink
                ([37, 99, 235], [10, 14, 23])
            } else {
                ([29, 78, 216], [243, 246, 251])
            }
        }
        ThemePalette::WarmSepia => {
            if dark {
                ([245, 158, 11], [16, 14, 12])
            } else {
                ([161, 72, 10], [248, 244, 238])
            }
        }
        ThemePalette::SystemAdaptive => {
            let raw = sys_theme.accent_rgb.unwrap_or([216, 169, 72]);
            let accent = clamp_system_accent(raw, dark);
            let canvas = if dark {
                blend_rgb([11, 12, 16], accent, 0.05)
            } else {
                blend_rgb([245, 246, 248], accent, 0.04)
            };
            (accent, canvas)
        }
    }
}

impl ThemeTokens {
    pub fn resolve_with_system(
        mode: ThemeMode,
        palette: ThemePalette,
        appearance: WindowAppearance,
        sys_theme: &SystemThemeInfo,
    ) -> Self {
        let dark = match mode {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::System => {
                matches!(
                    appearance,
                    WindowAppearance::Dark | WindowAppearance::VibrantDark
                ) || sys_theme.dark_mode
            }
        };

        let (accent_rgb, canvas_rgb) = resolve_accent_and_canvas(palette, dark, sys_theme);
        let accent = rgb_u8(accent_rgb[0], accent_rgb[1], accent_rgb[2]);
        let hover_rgb = if dark {
            blend_rgb(accent_rgb, [255, 255, 255], 0.14)
        } else {
            blend_rgb(accent_rgb, [0, 0, 0], 0.12)
        };
        let active_rgb = if dark {
            blend_rgb(accent_rgb, [0, 0, 0], 0.14)
        } else {
            blend_rgb(accent_rgb, [0, 0, 0], 0.24)
        };
        let accent_hover = rgb_u8(hover_rgb[0], hover_rgb[1], hover_rgb[2]);
        let accent_active = rgb_u8(active_rgb[0], active_rgb[1], active_rgb[2]);

        let contrast_rgb = pick_button_ink(accent_rgb);
        let accent_contrast = rgb_u8(contrast_rgb[0], contrast_rgb[1], contrast_rgb[2]);

        let oled_dark = dark && palette == ThemePalette::OledBlack;
        let [br, bg, bb] = canvas_rgb;

        let (
            card_rgb,
            elevated_rgb,
            extreme_rgb,
            widget_weak_rgb,
            widget_hover_rgb,
            widget_active_rgb,
        ) = if oled_dark {
            // Pure neutral carbon elevation for true OLED displays (zero blue tint bias).
            (
                [17, 17, 21],
                [25, 25, 31],
                [24, 24, 29],
                [20, 20, 25],
                [38, 38, 46],
                [46, 46, 56],
            )
        } else if dark {
            let lift = |d: u8| -> [u8; 3] {
                [
                    br.saturating_add(d),
                    bg.saturating_add(d),
                    bb.saturating_add(d + d / 4),
                ]
            };
            (lift(10), lift(16), lift(18), lift(13), lift(28), lift(35))
        } else {
            // Modern crisp Fluent/Linear Light elevation: clean white cards over tinted canvas.
            let card = [255, 255, 255];
            let elevated = [255, 255, 255];
            let extreme = blend_rgb(canvas_rgb, [202, 208, 218], 0.42);
            let w_weak = blend_rgb(card, canvas_rgb, 0.55);
            let w_hover = blend_rgb(canvas_rgb, [186, 194, 208], 0.52);
            let w_active = blend_rgb(canvas_rgb, [168, 177, 194], 0.65);
            (card, elevated, extreme, w_weak, w_hover, w_active)
        };

        let accent_text_rgb = ensure_accent_ink_on_surface(accent_rgb, card_rgb, dark);
        let accent_text = rgb_u8(accent_text_rgb[0], accent_text_rgb[1], accent_text_rgb[2]);

        let (
            border_subtle,
            border,
            border_hover,
            text,
            text_muted,
            selection_bg,
            warning_text,
            warning_bg,
        ) = if dark {
            (
                rgba_u8(178, 200, 240, 24),
                rgba_u8(178, 200, 240, 38),
                rgba_u8(178, 200, 240, 64),
                rgb_u8(236, 240, 246),
                rgb_u8(158, 168, 186),
                rgba_u8(accent_rgb[0], accent_rgb[1], accent_rgb[2], 34),
                rgb_u8(236, 196, 112),
                rgba_u8(236, 196, 112, 24),
            )
        } else {
            (
                rgba_u8(15, 23, 42, 16),
                rgba_u8(15, 23, 42, 28),
                rgba_u8(15, 23, 42, 54),
                rgb_u8(17, 24, 39),
                rgb_u8(82, 93, 112),
                rgba_u8(accent_rgb[0], accent_rgb[1], accent_rgb[2], 24),
                rgb_u8(154, 92, 10),
                rgba_u8(217, 119, 6, 22),
            )
        };

        let focus_ring = hsla(accent.h, accent.s, accent.l, 0.65);

        let cinema_rgb = if oled_dark {
            [12, 12, 15]
        } else {
            blend_rgb([10, 11, 15], canvas_rgb, if dark { 0.6 } else { 0.06 })
        };

        let installed_rgb = if dark { [74, 212, 148] } else { [21, 128, 61] };
        let error_rgb = if dark { [244, 135, 128] } else { [185, 28, 28] };

        Self {
            dark,
            accent,
            accent_hover,
            accent_active,
            accent_contrast,
            accent_text,
            warning_text,
            warning_bg,
            panel_fill: rgb_u8(canvas_rgb[0], canvas_rgb[1], canvas_rgb[2]),
            faint_bg: rgb_u8(card_rgb[0], card_rgb[1], card_rgb[2]),
            elevated_bg: rgb_u8(elevated_rgb[0], elevated_rgb[1], elevated_rgb[2]),
            extreme_bg: rgb_u8(extreme_rgb[0], extreme_rgb[1], extreme_rgb[2]),
            glass: if dark {
                rgba_u8(255, 255, 255, 16)
            } else {
                rgba_u8(15, 23, 42, 12)
            },
            glass_hover: if dark {
                rgba_u8(255, 255, 255, 32)
            } else {
                rgba_u8(15, 23, 42, 24)
            },
            glass_border: if dark {
                rgba_u8(255, 255, 255, 22)
            } else {
                rgba_u8(15, 23, 42, 22)
            },
            widget_weak_bg: rgb_u8(widget_weak_rgb[0], widget_weak_rgb[1], widget_weak_rgb[2]),
            widget_hover_bg: rgb_u8(
                widget_hover_rgb[0],
                widget_hover_rgb[1],
                widget_hover_rgb[2],
            ),
            widget_active_bg: rgb_u8(
                widget_active_rgb[0],
                widget_active_rgb[1],
                widget_active_rgb[2],
            ),
            border_subtle,
            border,
            border_hover,
            focus_ring,
            text,
            text_muted,
            selection_bg,
            installed_green: rgb_u8(installed_rgb[0], installed_rgb[1], installed_rgb[2]),
            heart_pink: rgb_u8(244, 114, 142),
            status_active: rgb_u8(installed_rgb[0], installed_rgb[1], installed_rgb[2]),
            status_expired: if dark {
                rgb_u8(240, 152, 92)
            } else {
                rgb_u8(180, 83, 9)
            },
            error_text: rgb_u8(error_rgb[0], error_rgb[1], error_rgb[2]),
            error_bg: rgba_u8(
                error_rgb[0],
                error_rgb[1],
                error_rgb[2],
                if dark { 32 } else { 20 },
            ),
            bell_error_bg: rgb_u8(190, 56, 62),
            cinema_bg: rgb_u8(cinema_rgb[0], cinema_rgb[1], cinema_rgb[2]),
            cinema_text: rgb_u8(244, 247, 251),
            cinema_muted: rgb_u8(186, 196, 212),
            contrast: false,
        }
    }

    /// Plain surfaces, solid lines and ink that stands out as far as it can.
    pub fn with_high_contrast(self) -> Self {
        let (ink, paper) = if self.dark { (255, 0) } else { (0, 255) };
        // One step from the paper towards the ink.
        let step = |by: u8| {
            let v = if self.dark { by } else { 255 - by };
            rgb_u8(v, v, v)
        };
        let paper_rgb = [paper; 3];
        let accent = self.accent.to_rgb();
        let accent_ink = ensure_accent_ink_on_surface(
            [accent.r, accent.g, accent.b].map(|c| (c * 255.0).round() as u8),
            paper_rgb,
            self.dark,
        );
        Self {
            contrast: true,
            accent_text: rgb_u8(accent_ink[0], accent_ink[1], accent_ink[2]),
            panel_fill: rgb_u8(paper, paper, paper),
            faint_bg: step(10),
            elevated_bg: step(14),
            extreme_bg: step(20),
            glass: step(34),
            glass_hover: step(64),
            glass_border: step(150),
            widget_weak_bg: step(30),
            widget_hover_bg: step(58),
            widget_active_bg: step(78),
            border_subtle: step(120),
            border: step(150),
            border_hover: step(255),
            focus_ring: rgb_u8(accent_ink[0], accent_ink[1], accent_ink[2]),
            text: rgb_u8(ink, ink, ink),
            text_muted: step(214),
            selection_bg: self.accent.opacity(if self.dark { 0.38 } else { 0.30 }),
            cinema_bg: rgb_u8(0, 0, 0),
            cinema_text: rgb_u8(255, 255, 255),
            cinema_muted: rgb_u8(228, 232, 238),
            ..self
        }
    }

    pub fn resolve(mode: ThemeMode, palette: ThemePalette, appearance: WindowAppearance) -> Self {
        let sys_theme = bohca_platform_windows::query_system_theme();
        Self::resolve_with_system(mode, palette, appearance, &sys_theme)
    }

    /// Derive a game-specific ambient theme from extracted cover/hero/logo colors
    /// while preserving full WCAG 2.1 AA contrast for primary buttons and accent ink.
    pub fn with_game_ambience(
        &self,
        dominant_rgb: [u8; 3],
        accent_rgb: [u8; 3],
        intensity: f32,
        oled_dark: bool,
    ) -> Self {
        let amount = intensity.clamp(0.0, 1.0);
        if amount <= 0.01 || self.contrast {
            return *self;
        }
        let dark = self.dark;
        let panel = self.panel_fill.to_rgb();
        let base_canvas = if oled_dark && dark {
            [0, 0, 0]
        } else {
            [panel.r, panel.g, panel.b].map(|c| (c * 255.0).round() as u8)
        };

        let mood_rgb = if dark {
            blend_rgb(dominant_rgb, [10, 12, 16], 0.52)
        } else {
            blend_rgb(dominant_rgb, [246, 248, 252], 0.65)
        };
        let canvas_mix = if oled_dark && dark {
            0.09 * amount
        } else if dark {
            0.26 * amount
        } else {
            0.14 * amount
        };
        let canvas_rgb = blend_rgb(base_canvas, mood_rgb, canvas_mix);

        let card_rgb = if oled_dark && dark {
            blend_rgb([16, 17, 21], dominant_rgb, 0.07 * amount)
        } else if dark {
            blend_rgb(
                [
                    canvas_rgb[0].saturating_add(12),
                    canvas_rgb[1].saturating_add(12),
                    canvas_rgb[2].saturating_add(15),
                ],
                dominant_rgb,
                0.08 * amount,
            )
        } else {
            blend_rgb([255, 255, 255], dominant_rgb, 0.04 * amount)
        };

        let extreme_rgb = if oled_dark && dark {
            blend_rgb([22, 22, 27], dominant_rgb, 0.06 * amount)
        } else if dark {
            blend_rgb(
                [
                    canvas_rgb[0].saturating_add(20),
                    canvas_rgb[1].saturating_add(20),
                    canvas_rgb[2].saturating_add(24),
                ],
                dominant_rgb,
                0.09 * amount,
            )
        } else {
            blend_rgb(canvas_rgb, dominant_rgb, 0.08 * amount)
        };

        let clamped_accent = clamp_system_accent(accent_rgb, dark);
        let accent_mix = if amount >= 0.9 { 0.88 } else { 0.62 * amount };
        let base_accent = self.accent.to_rgb();
        let base_accent_rgb = [
            (base_accent.r * 255.0).round() as u8,
            (base_accent.g * 255.0).round() as u8,
            (base_accent.b * 255.0).round() as u8,
        ];
        let (final_accent_rgb, contrast_rgb) = ensure_cta_contrast(
            clamp_system_accent(blend_rgb(base_accent_rgb, clamped_accent, accent_mix), dark),
            dark,
        );
        let hover_rgb = if dark {
            blend_rgb(final_accent_rgb, [255, 255, 255], 0.14)
        } else {
            blend_rgb(final_accent_rgb, [0, 0, 0], 0.12)
        };
        let active_rgb = if dark {
            blend_rgb(final_accent_rgb, [0, 0, 0], 0.14)
        } else {
            blend_rgb(final_accent_rgb, [0, 0, 0], 0.24)
        };
        let accent_text_rgb = ensure_accent_ink_on_surface(final_accent_rgb, card_rgb, dark);
        let cinema_rgb = if oled_dark && dark {
            blend_rgb([10, 10, 14], dominant_rgb, 0.18 * amount)
        } else {
            blend_rgb([9, 10, 14], dominant_rgb, 0.22 * amount)
        };

        let mut derived = *self;
        let accent = rgb_u8(
            final_accent_rgb[0],
            final_accent_rgb[1],
            final_accent_rgb[2],
        );
        derived.accent = accent;
        derived.accent_hover = rgb_u8(hover_rgb[0], hover_rgb[1], hover_rgb[2]);
        derived.accent_active = rgb_u8(active_rgb[0], active_rgb[1], active_rgb[2]);
        derived.accent_contrast = rgb_u8(contrast_rgb[0], contrast_rgb[1], contrast_rgb[2]);
        derived.accent_text = rgb_u8(accent_text_rgb[0], accent_text_rgb[1], accent_text_rgb[2]);
        derived.focus_ring = hsla(accent.h, accent.s, accent.l, 0.65);
        derived.panel_fill = rgb_u8(canvas_rgb[0], canvas_rgb[1], canvas_rgb[2]);
        derived.faint_bg = rgb_u8(card_rgb[0], card_rgb[1], card_rgb[2]);
        derived.extreme_bg = rgb_u8(extreme_rgb[0], extreme_rgb[1], extreme_rgb[2]);
        derived.selection_bg = rgba_u8(
            final_accent_rgb[0],
            final_accent_rgb[1],
            final_accent_rgb[2],
            if dark { 40 } else { 26 },
        );
        derived.border_subtle = rgba_u8(
            final_accent_rgb[0],
            final_accent_rgb[1],
            final_accent_rgb[2],
            if dark {
                (18.0 + 18.0 * amount).round() as u8
            } else {
                (20.0 + 18.0 * amount).round() as u8
            },
        );
        derived.border = rgba_u8(
            final_accent_rgb[0],
            final_accent_rgb[1],
            final_accent_rgb[2],
            if dark {
                (30.0 + 28.0 * amount).round() as u8
            } else {
                (32.0 + 28.0 * amount).round() as u8
            },
        );
        derived.cinema_bg = rgb_u8(cinema_rgb[0], cinema_rgb[1], cinema_rgb[2]);
        // Floating surfaces share the game's tint, otherwise they read as foreign.
        derived.elevated_bg = if dark {
            derived.extreme_bg
        } else {
            derived.faint_bg
        };
        derived
    }

    pub fn connection_colors(&self, status: ConnectionStatus) -> (&'static str, Hsla, Hsla) {
        let (label, fg) = match status {
            ConnectionStatus::Active => (t!("theme.active"), self.installed_green),
            ConnectionStatus::NeedsLogin => (t!("theme.reconnect_required"), self.error_text),
            ConnectionStatus::Unavailable => (t!("theme.retry_scheduled"), self.warning_text),
            ConnectionStatus::Checking => (t!("common.checking"), self.text_muted),
            ConnectionStatus::Offline => (t!("common.offline"), self.text_muted),
            ConnectionStatus::Unchecked => (t!("theme.not_verified"), self.text_muted),
        };
        let bg = hsla(fg.h, fg.s, fg.l, if self.dark { 0.14 } else { 0.10 });
        (label, fg, bg)
    }

    pub fn store_color(source: Source) -> Hsla {
        match source {
            Source::Steam => rgb_u8(102, 192, 244),
            Source::Epic => rgb_u8(124, 134, 152),
            Source::Gog => rgb_u8(168, 85, 247),
            Source::Xbox => rgb_u8(34, 197, 94),
            Source::Ubisoft => rgb_u8(37, 130, 255),
            Source::BattleNet => rgb_u8(0, 168, 232),
            Source::Itch => rgb_u8(250, 92, 92),
            Source::Ea => rgb_u8(255, 94, 54),
            Source::Rockstar => rgb_u8(252, 163, 17),
            Source::Amazon => rgb_u8(245, 158, 11),
            Source::Others => rgb_u8(214, 90, 120),
            Source::Manual => rgb_u8(120, 136, 156),
            Source::Emulated => rgb_u8(45, 212, 191),
        }
    }
}

impl gpui::Global for ThemeTokens {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_palettes_meet_wcag_aa_contrast_in_dark_and_light() {
        let palettes = [
            ThemePalette::Default,
            ThemePalette::OledBlack,
            ThemePalette::Emerald,
            ThemePalette::Crimson,
            ThemePalette::Amethyst,
            ThemePalette::NordicFrost,
            ThemePalette::CleanPorcelain,
            ThemePalette::WarmSepia,
            ThemePalette::SystemAdaptive,
        ];
        let sys = SystemThemeInfo {
            dark_mode: true,
            accent_rgb: Some([250, 250, 250]),
            high_contrast: false,
            reduce_motion: false,
            text_percent: 100,
        };
        for palette in palettes {
            for dark in [true, false] {
                let (accent, canvas) = resolve_accent_and_canvas(palette, dark, &sys);
                let button_ink = pick_button_ink(accent);
                let button_ratio = contrast_ratio(accent, button_ink);
                assert!(
                    button_ratio >= 4.5,
                    "Palette {palette:?} dark={dark} CTA contrast {button_ratio:.2} < 4.5"
                );
                let card = if dark {
                    [
                        canvas[0].saturating_add(11),
                        canvas[1].saturating_add(11),
                        canvas[2].saturating_add(13),
                    ]
                } else {
                    [255, 255, 255]
                };
                let link_ink = ensure_accent_ink_on_surface(accent, card, dark);
                let ink_ratio = contrast_ratio(link_ink, card);
                assert!(
                    ink_ratio >= 4.5,
                    "Palette {palette:?} dark={dark} link contrast {link_ink:?} {ink_ratio:.2} < 4.5"
                );
            }
        }
    }

    #[test]
    fn high_contrast_ink_stands_out_in_every_palette() {
        let sys = SystemThemeInfo {
            dark_mode: true,
            accent_rgb: Some([250, 250, 250]),
            high_contrast: true,
            reduce_motion: false,
            text_percent: 100,
        };
        let bytes = |color: Hsla| {
            let c = color.to_rgb();
            [c.r, c.g, c.b].map(|v| (v * 255.0).round() as u8)
        };
        for palette in ThemePalette::ALL {
            for (mode, appearance) in [
                (ThemeMode::Dark, WindowAppearance::Dark),
                (ThemeMode::Light, WindowAppearance::Light),
            ] {
                let theme = ThemeTokens::resolve_with_system(mode, palette, appearance, &sys)
                    .with_high_contrast();
                for (name, ink, on, least) in [
                    ("text", theme.text, theme.elevated_bg, 12.0),
                    ("muted text", theme.text_muted, theme.extreme_bg, 7.0),
                    ("links", theme.accent_text, theme.panel_fill, 4.5),
                    ("button text", theme.accent_contrast, theme.accent, 4.5),
                    ("outlines", theme.border, theme.faint_bg, 3.0),
                    ("focus ring", theme.focus_ring, theme.panel_fill, 3.0),
                ] {
                    let ratio = contrast_ratio(bytes(ink), bytes(on));
                    assert!(ratio >= least, "{palette:?} {mode:?} {name}: {ratio:.2}");
                }
                // Artwork no longer changes it.
                let tinted = theme.with_game_ambience([200, 30, 30], [250, 80, 10], 1.0, false);
                assert_eq!(tinted.panel_fill, theme.panel_fill);
            }
        }
    }

    #[test]
    fn game_ambience_keeps_wcag_aa_contrast_across_extreme_colors() {
        let sys = SystemThemeInfo {
            dark_mode: true,
            accent_rgb: None,
            high_contrast: false,
            reduce_motion: false,
            text_percent: 100,
        };
        let samples = [
            ([250, 250, 10], [255, 255, 20]),
            ([8, 12, 60], [18, 25, 110]),
            ([220, 20, 40], [255, 35, 65]),
            ([10, 220, 180], [20, 240, 200]),
            ([240, 240, 245], [220, 225, 235]),
        ];
        for dark in [true, false] {
            let base = ThemeTokens::resolve_with_system(
                if dark {
                    ThemeMode::Dark
                } else {
                    ThemeMode::Light
                },
                ThemePalette::Default,
                if dark {
                    WindowAppearance::Dark
                } else {
                    WindowAppearance::Light
                },
                &sys,
            );
            for (dom, acc) in samples {
                let derived = base.with_game_ambience(dom, acc, 1.0, false);
                let accent_rgb = [
                    (derived.accent.to_rgb().r * 255.0).round() as u8,
                    (derived.accent.to_rgb().g * 255.0).round() as u8,
                    (derived.accent.to_rgb().b * 255.0).round() as u8,
                ];
                let contrast_rgb = [
                    (derived.accent_contrast.to_rgb().r * 255.0).round() as u8,
                    (derived.accent_contrast.to_rgb().g * 255.0).round() as u8,
                    (derived.accent_contrast.to_rgb().b * 255.0).round() as u8,
                ];
                let ratio = contrast_ratio(accent_rgb, contrast_rgb);
                assert!(
                    ratio >= 4.5,
                    "Ambient CTA contrast {ratio:.2} < 4.5 for dark={dark}, dom={dom:?}, acc={acc:?}"
                );
            }
        }
    }
}
