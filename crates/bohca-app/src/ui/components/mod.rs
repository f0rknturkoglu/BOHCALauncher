pub mod text_input;

use crate::ui::{
    assets::{Icon, provider_logo_path},
    reach::Reach,
    theme::{
        RADIUS_CONTROL, RADIUS_MD, RADIUS_PILL, RADIUS_SM, RADIUS_SURFACE, SPACE_2, SPACE_3,
        SPACE_4, SPACE_5, TEXT_BASE, TEXT_LG, TEXT_MD, TEXT_SM, ThemeTokens, font_family, rgba_u8,
    },
};
use bohca_core::Source;
use gpui::{
    Animation, AnimationExt, AnyElement, AnyView, App, BoxShadow, Context, Div, ElementId,
    FontWeight, Hsla, ObjectFit, Render, Role, ScrollAnchor, SharedString, Stateful, Svg, Toggled,
    Transformation, Window, div, img, linear_color_stop, linear_gradient, percentage, prelude::*,
    px, relative, svg,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

/// The group of settings that somebody is being led to, and the setting in it.
#[derive(Clone)]
pub struct Sought {
    pub group: SharedString,
    pub setting: Option<SharedString>,
    pub anchor: ScrollAnchor,
    /// Set once it is on the page; true if that is the setting itself.
    pub drawn: Rc<Cell<Option<bool>>>,
}

thread_local! {
    /// Groups and switches are built in many places; this spares handing it to all of them.
    static SOUGHT: RefCell<Option<Sought>> = const { RefCell::new(None) };
}

/// Marks what is sought among the elements that `build` makes.
pub fn marking<T>(sought: Option<Sought>, build: impl FnOnce() -> T) -> T {
    SOUGHT.replace(sought);
    let built = build();
    SOUGHT.take();
    built
}

fn sought_group(title: &SharedString) -> Option<Sought> {
    SOUGHT
        .with_borrow(Clone::clone)
        .filter(|sought| sought.group == *title)
}

fn sought_switch(label: &SharedString) -> Option<Sought> {
    SOUGHT
        .with_borrow(Clone::clone)
        .filter(|sought| sought.setting.as_ref() == Some(label))
}

pub fn icon_svg(icon: Icon, size_px: f32, color: Hsla) -> Svg {
    svg()
        .path(icon.path(size_px))
        .size(px(size_px))
        .text_color(color)
        .flex_shrink_0()
}

/// Rotating refresh glyph. Only render it while work is actually running.
pub fn spinner(id: impl Into<ElementId>, size_px: f32, color: Hsla) -> AnyElement {
    icon_svg(Icon::Refresh, size_px, color)
        .with_animation(
            id,
            Animation::new(Duration::from_millis(1100))
                .repeat()
                .with_max_fps(30.0),
            |glyph, delta| glyph.with_transformation(Transformation::rotate(percentage(delta))),
        )
        .into_any_element()
}

pub fn provider_mark(source: Source, size_px: f32, fallback_color: Hsla) -> AnyElement {
    if let Some(path) = provider_logo_path(source) {
        img(SharedString::from(path))
            .size(px(size_px.round()))
            .object_fit(ObjectFit::Contain)
            .flex_shrink_0()
            .into_any_element()
    } else {
        let icon = match source {
            Source::Emulated => Icon::Joystick,
            _ => Icon::Library,
        };
        icon_svg(icon, size_px.round(), fallback_color).into_any_element()
    }
}

/// Large display text used by page titles and the cinematic stage.
pub fn display_text(size: f32, color: Hsla, text: impl Into<SharedString>) -> Div {
    div()
        .font_family(font_family())
        .text_size(px(size))
        .line_height(px((size * 1.12).round()))
        .font_weight(FontWeight::BOLD)
        .text_color(color)
        .child(text.into())
}

/// Page title with an optional one-line explanation. Actions go to the right as children.
pub fn page_header(
    theme: &ThemeTokens,
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
) -> Div {
    let subtitle: SharedString = subtitle.into();
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_end()
        .justify_between()
        .flex_shrink_0()
        .w_full()
        .gap(SPACE_4)
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .gap(px(6.0))
                .child(display_text(34.0, theme.text, title))
                .when(!subtitle.is_empty(), |d| {
                    d.child(
                        div()
                            .text_size(TEXT_MD)
                            .text_color(theme.text_muted)
                            .child(subtitle),
                    )
                }),
        )
}

pub fn section_title(theme: &ThemeTokens, title: impl Into<SharedString>) -> Div {
    div()
        .font_family(font_family())
        .text_size(px(19.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text)
        .child(title.into())
}

pub fn pill(label: impl Into<SharedString>, fg: Hsla, bg: Hsla) -> Div {
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .px(px(10.0))
        .py(px(3.0))
        .rounded(RADIUS_SM)
        .bg(bg)
        .text_size(TEXT_SM)
        .font_weight(FontWeight::MEDIUM)
        .text_color(fg)
        .child(label.into())
}

pub fn surface_card(theme: &ThemeTokens) -> Div {
    div()
        .flex()
        .flex_col()
        .bg(theme.faint_bg)
        .when(theme.contrast, |d| d.border_1().border_color(theme.border))
        .rounded(RADIUS_SURFACE)
        .p(SPACE_5)
}

pub fn surface_elevated(theme: &ThemeTokens) -> Div {
    div()
        .flex()
        .flex_col()
        .bg(theme.elevated_bg)
        .border_1()
        .border_color(theme.border)
        .rounded(RADIUS_SURFACE)
        .shadow_2xl()
        .p(SPACE_5)
}

pub fn section_group(
    theme: &ThemeTokens,
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
) -> Div {
    let subtitle: SharedString = subtitle.into();
    let title = title.into();
    let card = match sought_group(&title) {
        Some(sought) => {
            sought.drawn.set(sought.drawn.get().or(Some(false)));
            surface_card(theme)
                .border_1()
                .border_color(theme.accent)
                .relative()
                // Only an element with a name can be scrolled to.
                .child(
                    div()
                        .id("sought-group")
                        .absolute()
                        .top_0()
                        .anchor_scroll(Some(sought.anchor)),
                )
        }
        None => surface_card(theme),
    };
    card.w_full().gap(SPACE_4).child(
        div()
            .flex()
            .flex_col()
            .gap(px(3.0))
            .child(section_title(theme, title))
            .when(!subtitle.is_empty(), |d| {
                d.child(
                    div()
                        .text_size(TEXT_BASE)
                        .text_color(theme.text_muted)
                        .child(subtitle),
                )
            }),
    )
}

fn button_base(
    id: impl Into<ElementId>,
    label: &SharedString,
    height: f32,
    pad: f32,
) -> Stateful<Div> {
    div()
        .id(id)
        .reach(Role::Button, label.clone())
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .h(px(height))
        .px(px(pad))
        .rounded(RADIUS_CONTROL)
        .whitespace_nowrap()
        .cursor_pointer()
}

fn primary(
    id: impl Into<ElementId>,
    theme: &ThemeTokens,
    label: SharedString,
    icon: Option<Icon>,
    height: f32,
) -> Stateful<Div> {
    let (hover_bg, active_bg, ink) = (
        theme.accent_hover,
        theme.accent_active,
        theme.accent_contrast,
    );
    button_base(id, &label, height, (height * 0.5).round())
        .gap(SPACE_2)
        .bg(theme.accent)
        .text_color(ink)
        .text_size(if height >= 44.0 { px(15.0) } else { TEXT_BASE })
        .font_weight(FontWeight::SEMIBOLD)
        .hover(move |s| s.bg(hover_bg))
        .active(move |s| s.bg(active_bg))
        .when_some(icon, |d, icon| {
            d.child(icon_svg(icon, (height * 0.36).round(), ink))
        })
        .child(label)
}

/// The one dominant action on a screen.
pub fn btn_hero(
    id: impl Into<ElementId>,
    theme: &ThemeTokens,
    label: impl Into<SharedString>,
    icon: Option<Icon>,
) -> Stateful<Div> {
    primary(id, theme, label.into(), icon, 50.0)
}

pub fn btn_primary(
    id: impl Into<ElementId>,
    theme: &ThemeTokens,
    label: impl Into<SharedString>,
    icon: Option<Icon>,
) -> Stateful<Div> {
    primary(id, theme, label.into(), icon, 38.0)
}

pub fn btn_primary_md(
    id: impl Into<ElementId>,
    theme: &ThemeTokens,
    label: impl Into<SharedString>,
    icon: Option<Icon>,
) -> Stateful<Div> {
    primary(id, theme, label.into(), icon, 34.0)
}

fn neutral(
    id: impl Into<ElementId>,
    theme: &ThemeTokens,
    label: SharedString,
    icon: Option<Icon>,
    selected: bool,
    height: f32,
) -> Stateful<Div> {
    let fg = if selected {
        theme.accent_text
    } else {
        theme.text
    };
    let hover_bg = if selected {
        theme.selection_bg
    } else {
        theme.glass_hover
    };
    let active_bg = theme.widget_active_bg;
    button_base(id, &label, height, if height >= 34.0 { 15.0 } else { 12.0 })
        .gap(px(6.0))
        .bg(if selected {
            theme.selection_bg
        } else {
            theme.glass
        })
        .text_color(fg)
        .text_size(if height >= 34.0 { TEXT_BASE } else { TEXT_SM })
        .font_weight(FontWeight::MEDIUM)
        .hover(move |s| s.bg(hover_bg))
        .active(move |s| s.bg(active_bg))
        .when(theme.contrast, |d| {
            d.border_1().border_color(if selected {
                theme.accent_text
            } else {
                theme.border
            })
        })
        .aria_selected(selected)
        .when_some(icon, |d, icon| d.child(icon_svg(icon, 14.0, fg)))
        .child(label)
}

pub fn btn_standard(
    id: impl Into<ElementId>,
    theme: &ThemeTokens,
    label: impl Into<SharedString>,
    icon: Option<Icon>,
    selected: bool,
) -> Stateful<Div> {
    neutral(id, theme, label.into(), icon, selected, 36.0)
}

pub fn btn_compact(
    id: impl Into<ElementId>,
    theme: &ThemeTokens,
    label: impl Into<SharedString>,
    icon: Option<Icon>,
    selected: bool,
) -> Stateful<Div> {
    neutral(id, theme, label.into(), icon, selected, 28.0)
}

pub fn btn_danger(
    id: impl Into<ElementId>,
    theme: &ThemeTokens,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    let fg = theme.error_text;
    let hover_bg = fg.opacity(0.24);
    let label = label.into();
    button_base(id, &label, 34.0, 15.0)
        .bg(theme.error_bg)
        .text_color(fg)
        .text_size(TEXT_BASE)
        .font_weight(FontWeight::MEDIUM)
        .hover(move |s| s.bg(hover_bg))
        .child(label)
}

/// Round icon-only button.
pub fn btn_icon(
    id: impl Into<ElementId>,
    theme: &ThemeTokens,
    icon: Icon,
    size_px: f32,
    selected: bool,
) -> Stateful<Div> {
    let fg = if matches!(icon, Icon::HeartFilled) {
        theme.heart_pink
    } else if selected {
        theme.accent_text
    } else {
        theme.text
    };
    let hover_bg = theme.glass_hover;
    let active_bg = theme.widget_active_bg;
    div()
        .id(id)
        .reach(Role::Button, "")
        .when(theme.contrast, |d| d.border_1().border_color(theme.border))
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .size(px(size_px))
        .rounded(RADIUS_CONTROL)
        .bg(if selected {
            theme.selection_bg
        } else {
            theme.glass
        })
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .active(move |s| s.bg(active_bg))
        .child(icon_svg(icon, (size_px * 0.44).round(), fg))
}

/// Button that sits directly on artwork: always light ink over a dark translucent fill.
pub fn btn_on_art(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    icon: Icon,
    icon_color: Hsla,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    let icon_only = label.is_empty();
    div()
        .id(id)
        .reach(Role::Button, label.clone())
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .gap(SPACE_2)
        .h(px(50.0))
        .when(icon_only, |d| d.w(px(50.0)))
        .when(!icon_only, |d| d.px(px(22.0)))
        .rounded(RADIUS_CONTROL)
        .bg(rgba_u8(255, 255, 255, 34))
        .text_size(px(15.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgba_u8(255, 255, 255, 242))
        .cursor_pointer()
        .hover(|s| s.bg(rgba_u8(255, 255, 255, 58)))
        .active(|s| s.bg(rgba_u8(255, 255, 255, 80)))
        .child(icon_svg(icon, 18.0, icon_color))
        .when(!icon_only, |d| d.child(label))
}

/// Container for mutually exclusive choices; put `segment` items inside it.
pub fn segmented(theme: &ThemeTokens) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .flex_shrink_0()
        .h(px(36.0))
        .p(px(3.0))
        .gap(px(2.0))
        .rounded(RADIUS_CONTROL)
        .bg(theme.glass)
}

pub fn segment(
    id: impl Into<ElementId>,
    theme: &ThemeTokens,
    label: impl Into<SharedString>,
    icon: Option<Icon>,
    selected: bool,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    let hover_fg = theme.text;
    let fg = if selected {
        theme.text
    } else {
        theme.text_muted
    };
    div()
        .id(id)
        .reach(Role::RadioButton, label.clone())
        .aria_selected(selected)
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .h_full()
        .min_w(px(34.0))
        .px(px(10.0))
        .rounded(RADIUS_SM)
        .whitespace_nowrap()
        .text_size(TEXT_SM)
        .font_weight(FontWeight::MEDIUM)
        .text_color(fg)
        .cursor_pointer()
        .when(selected, |d| d.bg(theme.glass_hover))
        .hover(move |s| s.text_color(hover_fg))
        .when_some(icon, |d, icon| d.child(icon_svg(icon, 15.0, fg)))
        .when(!label.is_empty(), |d| d.child(label))
}

/// On/off setting rendered as a switch; the whole row is the hit target.
pub fn checkbox(
    id: impl Into<ElementId>,
    theme: &ThemeTokens,
    label: impl Into<SharedString>,
    checked: bool,
) -> Stateful<Div> {
    let hover_bg = theme.glass;
    let label = label.into();
    let sought = sought_switch(&label);
    div()
        .id(id)
        .when_some(sought, |d, sought| {
            sought.drawn.set(Some(true));
            d.bg(theme.selection_bg).anchor_scroll(Some(sought.anchor))
        })
        .reach(Role::Switch, label.clone())
        .aria_toggled(if checked {
            Toggled::True
        } else {
            Toggled::False
        })
        .flex()
        .flex_row()
        .items_center()
        .gap(SPACE_3)
        .px(SPACE_2)
        .py(px(6.0))
        .rounded(RADIUS_SM)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .child(
            div()
                .flex()
                .items_center()
                .flex_shrink_0()
                .w(px(34.0))
                .h(px(20.0))
                .p(px(2.0))
                .rounded(RADIUS_PILL)
                .bg(if checked {
                    theme.accent
                } else {
                    theme.widget_active_bg
                })
                .when(checked, |d| d.justify_end())
                .child(div().size(px(16.0)).rounded(RADIUS_PILL).bg(if checked {
                    theme.accent_contrast
                } else {
                    theme.text_muted
                })),
        )
        .child(
            div()
                .min_w_0()
                .text_size(TEXT_BASE)
                .text_color(theme.text)
                .child(label),
        )
}

pub fn accordion_header(
    id: impl Into<ElementId>,
    theme: &ThemeTokens,
    title: impl Into<SharedString>,
    open: bool,
) -> Stateful<Div> {
    let title = title.into();
    div()
        .id(id)
        .reach(Role::Button, title.clone())
        .aria_expanded(open)
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(SPACE_2)
        .w_full()
        .py(px(6.0))
        .cursor_pointer()
        .hover(|s| s.opacity(0.78))
        .child(
            div()
                .text_size(TEXT_LG)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text)
                .child(title),
        )
        .child(icon_svg(
            if open {
                Icon::ChevronDown
            } else {
                Icon::ChevronRight
            },
            16.0,
            theme.text_muted,
        ))
}

/// The frame around the picture of a rare achievement. What goes inside is 5 px smaller.
pub fn gilded(theme: &ThemeTokens, size: f32) -> Div {
    let glow = rgba_u8(232, 184, 75, if theme.dark { 90 } else { 120 });
    div()
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .size(px(size))
        .rounded(px(8.0))
        .bg(linear_gradient(
            145.0,
            linear_color_stop(rgba_u8(255, 226, 138, 255), 0.0),
            linear_color_stop(rgba_u8(178, 118, 28, 255), 1.0),
        ))
        .shadow(vec![
            BoxShadow::new(px(0.0), px(0.0), glow).blur_radius(px(8.0)),
        ])
}

pub fn progress_bar(theme: &ThemeTokens, fraction: f32, height_px: f32) -> Div {
    div()
        .w_full()
        .h(px(height_px))
        .rounded(RADIUS_PILL)
        .bg(theme.glass_hover)
        .child(
            div()
                .h_full()
                .w(relative(fraction.clamp(0.0, 1.0)))
                .rounded(RADIUS_PILL)
                .bg(theme.accent),
        )
}

pub fn modal_backdrop(id: impl Into<ElementId>) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .inset_0()
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba_u8(4, 5, 8, 190))
        .p(SPACE_4)
}

struct Tooltip {
    label: SharedString,
}

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.try_global::<ThemeTokens>().copied();
        div()
            .px(px(10.0))
            .py(px(5.0))
            .rounded(RADIUS_MD)
            .shadow_lg()
            .text_size(TEXT_SM)
            .font_weight(FontWeight::MEDIUM)
            .when_some(theme, |d, theme| {
                d.bg(theme.widget_active_bg).text_color(theme.text)
            })
            .child(self.label.clone())
    }
}

pub fn tip(label: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let label: SharedString = label.into();
    move |_, cx| {
        cx.new(|_| Tooltip {
            label: label.clone(),
        })
        .into()
    }
}
