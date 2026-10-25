//! Lucide paths rasterized once at 4x. No SVG parsing, disk IO or uploads in widgets.
use super::*;
use std::sync::Arc;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Icon {
    Play,
    Pause,
    Heart,
    HeartFilled,
    Edit,
    Back,
    Forward,
    Collapse,
    Expand,
    Search,
    Filter,
    Settings,
    Library,
    Collections,
    External,
    More,
    ChevronRight,
    ChevronDown,
    Refresh,
    Download,
    Installed,
    Unknown,
    Connections,
    Health,
    Grid,
    List,
    Clock,
    Repair,
    Bell,
    Info,
    Stats,
}
impl Icon {
    fn accessible_name(self) -> &'static str {
        match self {
            Self::Play => "Play",
            Self::Pause => "Pause",
            Self::Heart => "Add to favorites",
            Self::HeartFilled => "Remove from favorites",
            Self::Edit => "Edit game",
            Self::Back => "Back",
            Self::Forward => "Next",
            Self::Collapse => "Collapse sidebar",
            Self::Expand => "Expand sidebar",
            Self::Search => "Search",
            Self::Filter => "Filters",
            Self::Settings => "Settings",
            Self::Library => "Library",
            Self::Collections => "Collections",
            Self::External => "Open external link",
            Self::More => "More options",
            Self::ChevronRight => "Expand section",
            Self::ChevronDown => "Collapse section",
            Self::Refresh => "Refresh",
            Self::Download => "Download",
            Self::Installed => "Installed",
            Self::Unknown => "Unknown status",
            Self::Connections => "Connections",
            Self::Health => "Library health",
            Self::Grid => "Cover grid",
            Self::List => "List view",
            Self::Clock => "Playtime",
            Self::Repair => "Repair launch target",
            Self::Bell => "Notifications and downloads",
            Self::Info => "Copy information",
            Self::Stats => "Library statistics",
        }
    }
    fn key(self) -> &'static str {
        match self {
            Self::Play => "play",
            Self::Pause => "pause",
            Self::Heart => "heart",
            Self::HeartFilled => "heart-filled",
            Self::Edit => "pencil",
            Self::Back => "arrow-left",
            Self::Forward => "arrow-right",
            Self::Collapse => "panel-left-close",
            Self::Expand => "panel-left-open",
            Self::Search => "search",
            Self::Filter => "sliders-horizontal",
            Self::Settings => "settings",
            Self::Library => "library",
            Self::Collections => "layers",
            Self::External => "external-link",
            Self::More => "ellipsis",
            Self::ChevronRight => "chevron-right",
            Self::ChevronDown => "chevron-down",
            Self::Refresh => "refresh-cw",
            Self::Download => "download",
            Self::Installed => "circle-check",
            Self::Unknown => "circle-question-mark",
            Self::Connections => "plug",
            Self::Health => "activity",
            Self::Grid => "grid-2x2",
            Self::List => "list",
            Self::Clock => "clock",
            Self::Repair => "wrench",
            Self::Bell => "bell",
            Self::Info => "info",
            Self::Stats => "stats",
        }
    }
}
#[derive(Clone, Default)]
struct Assets {
    icons: HashMap<String, egui::TextureHandle>,
    providers: HashMap<(Source, u16), egui::TextureHandle>,
}
const PROVIDER_PIXELS: &[u16] = &[24, 28, 32, 36, 40, 48, 56, 64, 72, 84, 96, 128];
fn registry_id() -> egui::Id {
    egui::Id::unique("bohca-interface-assets-v1-96px")
}
pub(super) fn install(ctx: &egui::Context) {
    let ctx = ctx.clone();
    let _ = std::thread::Builder::new()
        .name("bohca-interface-assets".into())
        .spawn(move || {
            let mut assets = Assets::default();
            let icons: &[(Icon, &[u8])] = &[
                (Icon::Bell, include_bytes!("../../assets/icons/bell.png")),
                (Icon::Info, include_bytes!("../../assets/icons/info.png")),
                (Icon::Play, include_bytes!("../../assets/icons/play.png")),
                (Icon::Pause, include_bytes!("../../assets/icons/pause.png")),
                (Icon::Heart, include_bytes!("../../assets/icons/heart.png")),
                (
                    Icon::HeartFilled,
                    include_bytes!("../../assets/icons/heart-filled.png"),
                ),
                (Icon::Edit, include_bytes!("../../assets/icons/pencil.png")),
                (
                    Icon::Back,
                    include_bytes!("../../assets/icons/arrow-left.png"),
                ),
                (
                    Icon::Forward,
                    include_bytes!("../../assets/icons/arrow-right.png"),
                ),
                (
                    Icon::Collapse,
                    include_bytes!("../../assets/icons/panel-left-close.png"),
                ),
                (
                    Icon::Expand,
                    include_bytes!("../../assets/icons/panel-left-open.png"),
                ),
                (
                    Icon::Search,
                    include_bytes!("../../assets/icons/search.png"),
                ),
                (
                    Icon::Filter,
                    include_bytes!("../../assets/icons/sliders-horizontal.png"),
                ),
                (
                    Icon::Settings,
                    include_bytes!("../../assets/icons/settings.png"),
                ),
                (
                    Icon::Library,
                    include_bytes!("../../assets/icons/library.png"),
                ),
                (
                    Icon::Collections,
                    include_bytes!("../../assets/icons/layers.png"),
                ),
                (
                    Icon::External,
                    include_bytes!("../../assets/icons/external-link.png"),
                ),
                (
                    Icon::More,
                    include_bytes!("../../assets/icons/ellipsis.png"),
                ),
                (
                    Icon::ChevronRight,
                    include_bytes!("../../assets/icons/chevron-right.png"),
                ),
                (
                    Icon::ChevronDown,
                    include_bytes!("../../assets/icons/chevron-down.png"),
                ),
                (
                    Icon::Refresh,
                    include_bytes!("../../assets/icons/refresh-cw.png"),
                ),
                (
                    Icon::Download,
                    include_bytes!("../../assets/icons/download.png"),
                ),
                (
                    Icon::Installed,
                    include_bytes!("../../assets/icons/circle-check.png"),
                ),
                (
                    Icon::Unknown,
                    include_bytes!("../../assets/icons/circle-question-mark.png"),
                ),
                (
                    Icon::Connections,
                    include_bytes!("../../assets/icons/plug.png"),
                ),
                (
                    Icon::Health,
                    include_bytes!("../../assets/icons/activity.png"),
                ),
                (
                    Icon::Grid,
                    include_bytes!("../../assets/icons/grid-2x2.png"),
                ),
                (Icon::List, include_bytes!("../../assets/icons/list.png")),
                (Icon::Clock, include_bytes!("../../assets/icons/clock.png")),
                (
                    Icon::Repair,
                    include_bytes!("../../assets/icons/wrench.png"),
                ),
            ];
            for &(icon, bytes) in icons {
                load(&ctx, &mut assets, icon.key(), bytes);
            }
            // Publish UI icons immediately so navigation/sidebar never renders blank while provider logos resize
            ctx.data_mut(|d| d.insert_temp(registry_id(), Arc::new(assets.clone())));
            ctx.request_repaint();

            for source in Source::ALL {
                if let Some(bytes) = super::branding::provider_bytes(source)
                    && let Ok(image) = image::load_from_memory(bytes)
                {
                    for &pixels in PROVIDER_PIXELS {
                        let rgba = image
                            .resize(
                                u32::from(pixels),
                                u32::from(pixels),
                                image::imageops::FilterType::Lanczos3,
                            )
                            .to_rgba8();
                        let color = egui::ColorImage::from_rgba_unmultiplied(
                            [rgba.width() as usize, rgba.height() as usize],
                            rgba.as_raw(),
                        );
                        assets.providers.insert(
                            (source, pixels),
                            ctx.load_texture(
                                format!("{}-{pixels}px", provider_key(source)),
                                color,
                                SMOOTH_TEXTURE,
                            ),
                        );
                    }
                }
            }
            ctx.data_mut(|d| d.insert_temp(registry_id(), Arc::new(assets)));
            ctx.request_repaint();
        });
}
pub const SMOOTH_TEXTURE: egui::TextureOptions = egui::TextureOptions {
    magnification: egui::TextureFilter::Linear,
    minification: egui::TextureFilter::Linear,
    wrap_mode: egui::TextureWrapMode::ClampToEdge,
    mipmap_mode: Some(egui::TextureFilter::Linear),
};

fn load(ctx: &egui::Context, assets: &mut Assets, key: &str, bytes: &[u8]) {
    if let Ok(image) = image::load_from_memory(bytes) {
        let rgba = image.to_rgba8();
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [rgba.width() as usize, rgba.height() as usize],
            rgba.as_raw(),
        );
        assets.icons.insert(
            key.into(),
            ctx.load_texture(format!("bohca-ui-{key}"), image, SMOOTH_TEXTURE),
        );
    }
}
pub(super) fn provider_key(source: Source) -> &'static str {
    match source {
        Source::Steam => "provider-steam",
        Source::Epic => "provider-epic",
        Source::Gog => "provider-gog",
        Source::Amazon => "provider-amazon",
        Source::Xbox => "provider-xbox",
        Source::Ubisoft => "provider-ubisoft",
        Source::BattleNet => "provider-battlenet",
        Source::Itch => "provider-itch",
        Source::Ea => "provider-ea",
        Source::Rockstar => "provider-rockstar",
        Source::Manual => "provider-manual",
    }
}
pub(super) fn texture(ctx: &egui::Context, key: &str) -> Option<egui::TextureId> {
    ctx.data(|d| d.get_temp::<Arc<Assets>>(registry_id()))
        .and_then(|a| a.icons.get(key).map(|t| t.id()))
}
pub(super) fn provider_texture(
    ctx: &egui::Context,
    source: Source,
    size: f32,
) -> Option<egui::TextureId> {
    let requested = (size * ctx.pixels_per_point()).ceil() as u16;
    let pixels = PROVIDER_PIXELS
        .iter()
        .copied()
        .find(|&p| p >= requested)
        .unwrap_or(128);
    ctx.data(|d| d.get_temp::<Arc<Assets>>(registry_id()))
        .and_then(|a| a.providers.get(&(source, pixels)).map(|t| t.id()))
}
pub(super) fn paint(ui: &egui::Ui, icon: Icon, rect: egui::Rect, color: Color32) {
    if let Some(id) = texture(ui.ctx(), icon.key()) {
        ui.painter().image(
            id,
            rect,
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
            color,
        );
        return;
    }
    // High-fidelity vector fallbacks so no icon ever appears blank or missing
    let stroke = egui::Stroke::new(1.8, color);
    let c = rect.center();
    let s = rect.height() / 16.0;
    match icon {
        Icon::Stats => {
            let b1 = egui::Rect::from_min_max(
                c + egui::vec2(-6.0 * s, 1.0 * s),
                c + egui::vec2(-2.5 * s, 6.5 * s),
            );
            let b2 = egui::Rect::from_min_max(
                c + egui::vec2(-1.5 * s, -3.5 * s),
                c + egui::vec2(2.0 * s, 6.5 * s),
            );
            let b3 = egui::Rect::from_min_max(
                c + egui::vec2(3.0 * s, -6.5 * s),
                c + egui::vec2(6.5 * s, 6.5 * s),
            );
            ui.painter().rect_filled(b1, 1.0 * s, color);
            ui.painter().rect_filled(b2, 1.0 * s, color);
            ui.painter().rect_filled(b3, 1.0 * s, color);
        }
        Icon::Library => {
            let r1 = egui::Rect::from_min_max(
                c + egui::vec2(-6.0 * s, -6.0 * s),
                c + egui::vec2(-2.0 * s, 6.0 * s),
            );
            let r2 = egui::Rect::from_min_max(
                c + egui::vec2(-s, -6.0 * s),
                c + egui::vec2(2.5 * s, 6.0 * s),
            );
            let r3 = egui::Rect::from_min_max(
                c + egui::vec2(3.5 * s, -6.0 * s),
                c + egui::vec2(6.5 * s, 6.0 * s),
            );
            ui.painter()
                .rect_stroke(r1, 1.0, stroke, egui::StrokeKind::Inside);
            ui.painter()
                .rect_stroke(r2, 1.0, stroke, egui::StrokeKind::Inside);
            ui.painter()
                .rect_stroke(r3, 1.0, stroke, egui::StrokeKind::Inside);
        }
        Icon::Play => {
            let p1 = c + egui::vec2(-4.0 * s, -5.5 * s);
            let p2 = c + egui::vec2(5.5 * s, 0.0);
            let p3 = c + egui::vec2(-4.0 * s, 5.5 * s);
            ui.painter().add(egui::Shape::convex_polygon(
                vec![p1, p2, p3],
                color,
                egui::Stroke::NONE,
            ));
        }
        Icon::Clock => {
            ui.painter().circle_stroke(c, 6.5 * s, stroke);
            ui.painter()
                .line_segment([c, c + egui::vec2(0.0, -3.5 * s)], stroke);
            ui.painter()
                .line_segment([c, c + egui::vec2(3.0 * s, 0.0)], stroke);
        }
        Icon::Installed => {
            ui.painter().circle_stroke(c, 6.5 * s, stroke);
            let p1 = c + egui::vec2(-3.5 * s, 0.0);
            let p2 = c + egui::vec2(-s, 2.5 * s);
            let p3 = c + egui::vec2(4.0 * s, -2.5 * s);
            ui.painter().line_segment([p1, p2], stroke);
            ui.painter().line_segment([p2, p3], stroke);
        }
        Icon::Heart | Icon::HeartFilled => {
            let top_left = c + egui::vec2(-2.5 * s, -2.5 * s);
            let top_right = c + egui::vec2(2.5 * s, -2.5 * s);
            ui.painter().circle_filled(top_left, 3.2 * s, color);
            ui.painter().circle_filled(top_right, 3.2 * s, color);
            let p1 = c + egui::vec2(-5.5 * s, -s);
            let p2 = c + egui::vec2(5.5 * s, -s);
            let p3 = c + egui::vec2(0.0, 5.5 * s);
            ui.painter().add(egui::Shape::convex_polygon(
                vec![p1, p2, p3],
                color,
                egui::Stroke::NONE,
            ));
        }
        Icon::Collections => {
            let r1 = egui::Rect::from_min_max(
                c + egui::vec2(-6.0 * s, -5.5 * s),
                c + egui::vec2(6.0 * s, -s),
            );
            let r2 = egui::Rect::from_min_max(
                c + egui::vec2(-6.0 * s, s),
                c + egui::vec2(6.0 * s, 5.5 * s),
            );
            ui.painter()
                .rect_stroke(r1, 1.5, stroke, egui::StrokeKind::Inside);
            ui.painter()
                .rect_stroke(r2, 1.5, stroke, egui::StrokeKind::Inside);
        }
        Icon::Connections => {
            ui.painter()
                .circle_stroke(c + egui::vec2(-4.0 * s, 0.0), 3.0 * s, stroke);
            ui.painter()
                .circle_stroke(c + egui::vec2(4.0 * s, 0.0), 3.0 * s, stroke);
            ui.painter()
                .line_segment([c + egui::vec2(-s, 0.0), c + egui::vec2(s, 0.0)], stroke);
        }
        Icon::Health => {
            let p1 = c + egui::vec2(-6.0 * s, 0.0);
            let p2 = c + egui::vec2(-2.0 * s, 0.0);
            let p3 = c + egui::vec2(-0.5 * s, -5.0 * s);
            let p4 = c + egui::vec2(1.0 * s, 5.0 * s);
            let p5 = c + egui::vec2(2.5 * s, 0.0);
            let p6 = c + egui::vec2(6.0 * s, 0.0);
            ui.painter().line_segment([p1, p2], stroke);
            ui.painter().line_segment([p2, p3], stroke);
            ui.painter().line_segment([p3, p4], stroke);
            ui.painter().line_segment([p4, p5], stroke);
            ui.painter().line_segment([p5, p6], stroke);
        }
        Icon::Settings => {
            ui.painter().circle_stroke(c, 5.5 * s, stroke);
            ui.painter().circle_filled(c, 2.2 * s, color);
        }
        _ => {
            ui.painter().circle_stroke(c, 5.0 * s, stroke);
        }
    }
}
pub(super) fn button(ui: &mut egui::Ui, icon: Icon, label: &str, selected: bool) -> egui::Response {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(label.into(), font, ui.visuals().text_color());
    let width = if label.is_empty() {
        36.
    } else {
        (galley.size().x + 56.).max(if icon == Icon::Play { 132. } else { 0. })
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 36.), egui::Sense::click());
    paint_control(ui, &response, selected, false);
    let color = if selected {
        if ui.visuals().dark_mode {
            ui.visuals().selection.stroke.color
        } else {
            ui.visuals().text_color()
        }
    } else {
        ui.style().interact(&response).fg_stroke.color
    };
    let center = egui::pos2(
        if label.is_empty() {
            rect.center().x
        } else {
            rect.left() + 18.
        },
        rect.center().y,
    );
    paint(
        ui,
        icon,
        egui::Rect::from_center_size(center, Vec2::splat(19.)),
        color,
    );
    if !label.is_empty() {
        ui.painter().galley(
            egui::pos2(rect.left() + 36., rect.center().y - galley.size().y / 2.),
            galley,
            color,
        );
    }
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            ui.is_enabled(),
            if label.is_empty() {
                icon.accessible_name()
            } else {
                label
            },
        )
    });
    response
}
pub(super) fn nav(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    selected: bool,
    compact: bool,
) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 42.), egui::Sense::click());
    paint_control(ui, &response, selected, false);
    let color = if selected {
        if ui.visuals().dark_mode {
            ui.visuals().selection.stroke.color
        } else {
            ui.visuals().text_color()
        }
    } else {
        ui.style().interact(&response).fg_stroke.color
    };
    let x = if compact {
        rect.center().x
    } else {
        rect.left() + 22.
    };
    paint(
        ui,
        icon,
        egui::Rect::from_center_size(egui::pos2(x, rect.center().y), Vec2::splat(21.)),
        color,
    );
    if !compact {
        ui.painter().text(
            egui::pos2(rect.left() + 45., rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::TextStyle::Button.resolve(ui.style()),
            color,
        );
    }
    if selected {
        ui.painter().rect_filled(
            egui::Rect::from_min_size(rect.left_top() + egui::vec2(0., 10.), egui::vec2(3., 22.)),
            2,
            color,
        );
    }
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            ui.is_enabled(),
            if label.is_empty() {
                icon.accessible_name()
            } else {
                label
            },
        )
    });
    response.on_hover_text(label)
}
fn paint_control(ui: &egui::Ui, response: &egui::Response, selected: bool, circle: bool) {
    let visuals = ui.style().interact(response);
    if selected || response.hovered() || response.has_focus() {
        let fill = if selected {
            ui.visuals().selection.bg_fill
        } else {
            visuals.weak_bg_fill
        };
        if circle {
            ui.painter()
                .circle_filled(response.rect.center(), response.rect.height() / 2., fill);
        } else {
            ui.painter().rect_filled(response.rect, 8, fill);
        }
    }
    if response.has_focus() {
        if circle {
            ui.painter().circle_stroke(
                response.rect.center(),
                response.rect.height() / 2. - 1.,
                egui::Stroke::new(1.5, ui.visuals().selection.stroke.color),
            );
        } else {
            ui.painter().rect_stroke(
                response.rect.shrink(1.),
                8,
                egui::Stroke::new(1.5, ui.visuals().selection.stroke.color),
                egui::StrokeKind::Inside,
            );
        }
    }
}
pub(super) fn heart(ui: &mut egui::Ui, active: bool) -> egui::Response {
    let (_, response) = ui.allocate_exact_size(Vec2::splat(36.), egui::Sense::click());
    paint_control(ui, &response, false, true);
    paint(
        ui,
        if active {
            Icon::HeartFilled
        } else {
            Icon::Heart
        },
        egui::Rect::from_center_size(response.rect.center(), Vec2::splat(23.)),
        if active {
            Color32::from_rgb(232, 105, 125)
        } else {
            ui.style().interact(&response).fg_stroke.color
        },
    );
    let label = if active {
        "Remove from favorites"
    } else {
        "Add to favorites"
    };
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    response.on_hover_text(label)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deterministic_asset_keys_and_valid_icons() -> anyhow::Result<()> {
        let keys: HashSet<_> = Source::ALL.into_iter().map(provider_key).collect();
        assert_eq!(keys.len(), Source::ALL.len());
        for bytes in [
            include_bytes!("../../assets/icons/heart.png").as_slice(),
            include_bytes!("../../assets/icons/heart-filled.png").as_slice(),
            include_bytes!("../../assets/icons/panel-left-close.png").as_slice(),
        ] {
            let im = image::load_from_memory(bytes)?;
            assert_eq!((im.width(), im.height()), (96, 96));
        }
        Ok(())
    }
}
