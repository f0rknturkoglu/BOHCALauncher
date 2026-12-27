pub mod text_input;

use crate::ui::{
    assets::{Icon, provider_logo_path},
    theme::{
        RADIUS_GROUP, RADIUS_MD, RADIUS_PILL, RADIUS_SM, RADIUS_SURFACE, SPACE_2, SPACE_3, SPACE_4,
        TEXT_BASE, TEXT_MD, TEXT_SM, ThemeTokens,
    },
};
use bohca_core::Source;
use gpui::{
    AnyElement, Div, ElementId, FontWeight, Hsla, ObjectFit, SharedString, Stateful, Svg, div, img,
    prelude::*, px, relative, svg,
};

pub fn icon_svg(icon: Icon, size_px: f32, color: Hsla) -> Svg {
    svg()
        .path(icon.path())
        .size(px(size_px))
        .text_color(color)
        .flex_shrink_0()
}

pub fn provider_mark(source: Source, size_px: f32, fallback_color: Hsla) -> AnyElement {
    if let Some(path) = provider_logo_path(source) {
        img(SharedString::from(path))
            .size(px(size_px.round()))
            .object_fit(ObjectFit::Contain)
            .flex_shrink_0()
            .into_any_element()
    } else {
        icon_svg(Icon::Library, size_px.round(), fallback_color).into_any_element()
    }
}

pub fn pill(label: impl Into<SharedString>, fg: Hsla, bg: Hsla) -> Div {
    div()
        .flex()
        .items_center()
        .px(px(8.0))
        .py(px(3.0))
        .rounded(RADIUS_PILL)
        .bg(bg)
        .text_size(px(12.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(fg)
        .child(label.into())
}

pub fn surface_card(theme: &ThemeTokens) -> Div {
    div()
        .flex()
        .flex_col()
        .bg(theme.faint_bg)
        .border_1()
        .border_color(theme.border_subtle)
        .rounded(RADIUS_SURFACE)
        .p(SPACE_4)
}

pub fn surface_elevated(theme: &ThemeTokens) -> Div {
    div()
        .flex()
        .flex_col()
        .bg(theme.elevated_bg)
        .border_1()
        .border_color(theme.border_hover)
        .rounded(RADIUS_SURFACE)
        .shadow_xl()
        .p(SPACE_4)
}

pub fn section_group(
    theme: &ThemeTokens,
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
) -> Div {
    let subtitle_str: SharedString = subtitle.into();
    let mut header = div().flex().flex_col().gap(px(4.0)).child(
        div()
            .text_size(px(18.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.text)
            .child(title.into()),
    );
    if !subtitle_str.is_empty() {
        header = header.child(
            div()
                .text_size(px(13.0))
                .text_color(theme.text_muted)
                .child(subtitle_str),
        );
    }
    div()
        .flex()
        .flex_col()
        .w_full()
        .bg(theme.faint_bg)
        .border_1()
        .border_color(theme.border_subtle)
        .rounded(RADIUS_GROUP)
        .p(px(18.0))
        .gap(SPACE_3)
        .child(header)
}

pub fn btn_primary(
    id: impl Into<ElementId>,
    theme: &ThemeTokens,
    label: impl Into<SharedString>,
    icon: Option<Icon>,
) -> Stateful<Div> {
    let fg = theme.accent_contrast;
    let bg = theme.accent;
    let hover_bg = theme.accent_hover;
    let active_bg = theme.accent_active;
    let mut el = div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(SPACE_2)
        .h(px(40.0))
        .px(SPACE_4)
        .rounded(RADIUS_MD)
        .bg(bg)
        .text_color(fg)
        .text_size(TEXT_MD)
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .active(move |s| s.bg(active_bg));
    if let Some(icon) = icon {
        el = el.child(icon_svg(icon, 16.0, fg));
    }
    el.child(label.into())
}

pub fn btn_primary_md(
    id: impl Into<ElementId>,
    theme: &ThemeTokens,
    label: impl Into<SharedString>,
    icon: Option<Icon>,
) -> Stateful<Div> {
    let fg = theme.accent_contrast;
    let bg = theme.accent;
    let hover_bg = theme.accent_hover;
    let active_bg = theme.accent_active;
    let mut el = div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .h(px(32.0))
        .px(SPACE_3)
        .rounded(RADIUS_MD)
        .bg(bg)
        .text_color(fg)
        .text_size(TEXT_BASE)
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .active(move |s| s.bg(active_bg));
    if let Some(icon) = icon {
        el = el.child(icon_svg(icon, 14.0, fg));
    }
    el.child(label.into())
}

pub fn btn_standard(
    id: impl Into<ElementId>,
    theme: &ThemeTokens,
    label: impl Into<SharedString>,
    icon: Option<Icon>,
    selected: bool,
) -> Stateful<Div> {
    let bg = if selected {
        theme.selection_bg
    } else {
        theme.widget_bg
    };
    let border = if selected {
        theme.accent
    } else {
        theme.border_subtle
    };
    let fg = if selected {
        theme.accent_text
    } else {
        theme.text
    };
    let hover_bg = theme.widget_hover_bg;
    let hover_border = if selected {
        theme.accent_hover
    } else {
        theme.border_hover
    };
    let active_bg = theme.widget_active_bg;
    let mut el = div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .h(px(32.0))
        .px(SPACE_3)
        .rounded(RADIUS_MD)
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_color(fg)
        .text_size(TEXT_BASE)
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg).border_color(hover_border))
        .active(move |s| s.bg(active_bg));
    if let Some(icon) = icon {
        el = el.child(icon_svg(icon, 14.0, fg));
    }
    el.child(label.into())
}

pub fn btn_compact(
    id: impl Into<ElementId>,
    theme: &ThemeTokens,
    label: impl Into<SharedString>,
    icon: Option<Icon>,
    selected: bool,
) -> Stateful<Div> {
    let bg = if selected {
        theme.selection_bg
    } else {
        theme.widget_weak_bg
    };
    let border = if selected {
        theme.accent
    } else {
        theme.border_subtle
    };
    let fg = if selected {
        theme.accent_text
    } else {
        theme.text
    };
    let hover_bg = theme.widget_hover_weak_bg;
    let hover_border = if selected {
        theme.accent_hover
    } else {
        theme.border_hover
    };
    let active_bg = theme.widget_active_bg;
    let mut el = div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(5.0))
        .h(px(28.0))
        .px(SPACE_2)
        .rounded(RADIUS_SM)
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_color(fg)
        .text_size(TEXT_SM)
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg).border_color(hover_border))
        .active(move |s| s.bg(active_bg));
    if let Some(icon) = icon {
        el = el.child(icon_svg(icon, 14.0, fg));
    }
    el.child(label.into())
}

pub fn btn_danger(
    id: impl Into<ElementId>,
    theme: &ThemeTokens,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    let fg = theme.error_text;
    let bg = theme.error_bg;
    let border = fg.opacity(0.45);
    let hover_bg = fg.opacity(0.22);
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .h(px(32.0))
        .px(SPACE_3)
        .rounded(RADIUS_MD)
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_color(fg)
        .text_size(px(13.0))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .child(label.into())
}

pub fn btn_icon(
    id: impl Into<ElementId>,
    theme: &ThemeTokens,
    icon: Icon,
    size_px: f32,
    selected: bool,
) -> Stateful<Div> {
    let bg = if selected {
        theme.selection_bg
    } else {
        theme.widget_weak_bg
    };
    let fg = if selected {
        theme.accent_text
    } else {
        theme.text_muted
    };
    let hover_bg = theme.widget_hover_bg;
    let hover_border = if selected {
        theme.accent_hover
    } else {
        theme.border_hover
    };
    let active_bg = theme.widget_active_bg;
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(size_px))
        .rounded(RADIUS_MD)
        .bg(bg)
        .border_1()
        .border_color(if selected { theme.accent } else { theme.border })
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg).border_color(hover_border))
        .active(move |s| s.bg(active_bg))
        .child(icon_svg(icon, (size_px * 0.5).round(), fg))
}

pub fn checkbox(
    id: impl Into<ElementId>,
    theme: &ThemeTokens,
    label: impl Into<SharedString>,
    checked: bool,
) -> Stateful<Div> {
    let box_bg = if checked {
        theme.accent
    } else {
        theme.extreme_bg
    };
    let box_border = if checked { theme.accent } else { theme.border };
    let hover_bg = theme.widget_hover_weak_bg;
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .gap(SPACE_2)
        .px(px(6.0))
        .py(px(4.0))
        .rounded(RADIUS_SM)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(16.0))
                .rounded(px(4.0))
                .bg(box_bg)
                .border_1()
                .border_color(box_border)
                .when(checked, |this| {
                    this.child(icon_svg(Icon::Check, 11.0, theme.accent_contrast))
                }),
        )
        .child(
            div()
                .text_size(TEXT_BASE)
                .text_color(theme.text)
                .child(label.into()),
        )
}

pub fn accordion_header(
    id: impl Into<ElementId>,
    theme: &ThemeTokens,
    title: impl Into<SharedString>,
    open: bool,
) -> Stateful<Div> {
    let hover_bg = theme.widget_hover_weak_bg;
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .gap(SPACE_2)
        .w_full()
        .px(SPACE_2)
        .py(px(6.0))
        .rounded(RADIUS_SM)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .child(icon_svg(
            if open {
                Icon::ChevronDown
            } else {
                Icon::ChevronRight
            },
            14.0,
            theme.text_muted,
        ))
        .child(
            div()
                .text_size(px(13.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text)
                .child(title.into()),
        )
}

pub fn progress_bar(theme: &ThemeTokens, fraction: f32, height_px: f32) -> Div {
    let clamped = fraction.clamp(0.0, 1.0);
    div()
        .w_full()
        .h(px(height_px))
        .rounded(px(height_px / 2.0))
        .bg(theme.extreme_bg)
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(relative(clamped))
                .rounded(px(height_px / 2.0))
                .bg(theme.accent),
        )
}

pub fn modal_backdrop(id: impl Into<ElementId>) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(gpui::rgba(0x00000088))
        .p(SPACE_4)
}
