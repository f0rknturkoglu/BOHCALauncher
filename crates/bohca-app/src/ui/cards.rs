//! Artwork-first game cards shared by the home stage, its shelves and the library.

use crate::ui::edits::{status_color, status_icon};
use crate::ui::reach::Reach;
use crate::ui::{
    BohcaApp,
    assets::Icon,
    components::{icon_svg, provider_mark},
    state::{CardMeta, Surface, format_relative_time},
    theme::{
        RADIUS_CARD, RADIUS_CONTROL, RADIUS_SM, SPACE_2, SPACE_3, TEXT_BASE, TEXT_LG, TEXT_SM,
        ThemeTokens, font_family, rgb_u8, rgba_u8,
    },
};
use bohca_core::Source;
use bohca_core::t;
use gpui::{
    AnyElement, BoxShadow, Context, FontWeight, Hsla, MouseButton, MouseDownEvent, ObjectFit,
    RenderImage, Role, SharedString, div, hsla, img, linear_color_stop, linear_gradient,
    prelude::*, px,
};
use std::sync::Arc;

/// Title and metadata lines under a portrait cover.
pub(super) const COVER_CAPTION_HEIGHT: f32 = 52.0;

pub(super) fn format_playtime(minutes: i64) -> Option<String> {
    match minutes {
        m if m >= 60 => Some(t!("cards.m_h", m = m / 60)),
        m if m > 0 => Some(t!("cards.m_min", m = m)),
        _ => None,
    }
}

/// Solid colour that stands in for a game without artwork.
pub(super) fn title_tint(title: &str) -> Hsla {
    hsla(title_hue(title), 0.40, 0.34, 1.0)
}

/// Stable per-game hue so games without artwork still look distinct from each other.
fn title_hue(title: &str) -> f32 {
    let hash = title.bytes().fold(0x811c_9dc5_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    (hash % 360) as f32 / 360.0
}

pub(super) struct CoverSlot {
    /// Distinguishes the same game appearing in several shelves at once.
    pub group: &'static str,
    pub position: usize,
    pub width: f32,
    pub source: Option<Source>,
    pub gamepad_focused: bool,
}

impl BohcaApp {
    fn card_glow(&self, meta: &CardMeta, theme: &ThemeTokens) -> Hsla {
        meta.thumbnail
            .as_deref()
            .or(meta.hero.as_deref())
            .and_then(|p| self.images.get_ambient(p))
            .map_or(theme.accent, |c| {
                let raw = rgb_u8(c.accent[0], c.accent[1], c.accent[2]);
                hsla(raw.h, raw.s, raw.l.clamp(0.45, 0.72), 1.0)
            })
    }

    /// Cover art, falling back to cropped hero art and finally to a typographic cover.
    /// Small square picture of a game, or its initials.
    pub(super) fn game_icon(&mut self, meta: &CardMeta, size: f32) -> AnyElement {
        let art = self
            .images
            .get_or_request(meta.icon.as_deref(), &self.worker.thumbnails, 0);
        let frame = |d: gpui::Div| d.size(px(size)).rounded(RADIUS_SM).flex_shrink_0();
        match art {
            Some(image) => img(image)
                .size(px(size))
                .rounded(RADIUS_SM)
                .object_fit(ObjectFit::Cover)
                .flex_shrink_0()
                .into_any_element(),
            None => frame(div())
                .flex()
                .items_center()
                .justify_center()
                .bg(title_tint(&meta.title))
                .text_size(TEXT_SM)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(gpui::white())
                .child(meta.initials.clone())
                .into_any_element(),
        }
    }

    pub(super) fn cover_art(
        &mut self,
        meta: &CardMeta,
        height: f32,
        theme: &ThemeTokens,
    ) -> AnyElement {
        if let Some(cover) =
            self.images
                .get_or_request(meta.thumbnail.as_deref(), &self.worker.thumbnails, 0)
        {
            return img(cover)
                .size_full()
                .rounded(RADIUS_CARD)
                .object_fit(ObjectFit::Cover)
                .into_any_element();
        }
        let hero = self
            .images
            .get_or_request(meta.hero.as_deref(), &self.worker.thumbnails, 0);
        let logo = self
            .images
            .get_or_request(meta.logo.as_deref(), &self.worker.thumbnails, 0);
        let hue = title_hue(&meta.title);
        let (top, bottom) = if theme.dark {
            (hsla(hue, 0.42, 0.30, 1.0), hsla(hue, 0.50, 0.11, 1.0))
        } else {
            (hsla(hue, 0.42, 0.42, 1.0), hsla(hue, 0.48, 0.24, 1.0))
        };
        let has_hero = hero.is_some();
        div()
            .relative()
            .size_full()
            .rounded(RADIUS_CARD)
            .bg(linear_gradient(
                160.0,
                linear_color_stop(top, 0.0),
                linear_color_stop(bottom, 1.0),
            ))
            .when_some(hero, |d, hero| {
                d.child(
                    img(hero)
                        .absolute()
                        .inset_0()
                        .size_full()
                        .rounded(RADIUS_CARD)
                        .object_fit(ObjectFit::Cover),
                )
            })
            .when(has_hero, |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(RADIUS_CARD)
                        .bg(rgba_u8(6, 8, 12, 110)),
                )
            })
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .p(px(14.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .map(|d| match logo {
                        Some(logo) => d.child(
                            img(logo)
                                .w_full()
                                .max_h(px(height * 0.34))
                                .object_fit(ObjectFit::Contain),
                        ),
                        None => d.child(
                            div()
                                .w_full()
                                .text_center()
                                .font_family(font_family())
                                .text_size(TEXT_LG)
                                .line_height(px(21.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgba_u8(255, 255, 255, 235))
                                .line_clamp(4)
                                .child(meta.title.clone()),
                        ),
                    }),
            )
            .into_any_element()
    }

    pub(super) fn card_click(
        &mut self,
        id: &str,
        event: &gpui::ClickEvent,
        cx: &mut Context<Self>,
    ) {
        let clicks = event.click_count();
        self.context_menu = None;
        if self.select_click(id, event.modifiers(), cx) {
            return;
        }
        if self.surface == Surface::Library && self.quick_view_fits {
            // The first click of a pair can reflow the grid and put another card under the
            // pointer, so only a card whose panel is already open launches.
            let open = self.quick_view.as_deref() == Some(id);
            if clicks >= 2 && open {
                self.launch_game(id);
            } else if clicks < 2 && !open {
                self.images.drop_prefix("detail-media-", None);
                self.quick_view = Some(id.to_owned());
            }
        } else if clicks >= 2 {
            self.launch_game(id);
        } else {
            self.open_game_details(id.to_owned(), cx);
        }
        cx.notify();
    }

    pub(super) fn render_cover_card(
        &mut self,
        game_index: usize,
        slot: CoverSlot,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let meta = self.card_meta.get(game_index)?.clone();
        let CoverSlot {
            group,
            position,
            width,
            source,
            gamepad_focused,
        } = slot;
        let height = (width * 1.5).round();
        let installed = meta.installed_for(source);
        let launchable = installed && meta.launchable;
        let selecting = self.selection.on;
        let selected = self.selection.contains(&meta.id);
        let shown = group == "library-card"
            && self.quick_view_fits
            && self.quick_view.as_deref() == Some(meta.id.as_str());
        let ring = gamepad_focused || selected || shown;
        let glow = self.card_glow(&meta, theme);
        let art = self.cover_art(&meta, height, theme);
        let hover_group: SharedString = format!("{group}-{position}").into();
        let favorite = meta.favorite;
        let (click_id, menu_id, fav_id, play_id, more_id) = (
            meta.id.clone(),
            meta.id.clone(),
            meta.id.clone(),
            meta.id.clone(),
            meta.id.clone(),
        );
        let accent_hover = theme.accent_hover;

        let mut stores = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(5.0))
            .min_w_0();
        for (store, _) in meta.source_marks.iter().take(4) {
            stores = stores.child(provider_mark(*store, 13.0, theme.text_muted));
        }

        let cover = div()
            .relative()
            .w_full()
            .h(px(height))
            .rounded(RADIUS_CARD)
            .bg(theme.faint_bg)
            .when(ring, |d| {
                d.shadow(vec![
                    BoxShadow::new(px(0.0), px(0.0), theme.accent).spread_radius(px(3.0)),
                ])
            })
            .when(!ring, |d| {
                d.group_hover(hover_group.clone(), move |s| {
                    s.shadow(vec![
                        BoxShadow::new(px(0.0), px(0.0), glow).spread_radius(px(2.0)),
                        BoxShadow::new(px(0.0), px(10.0), glow.opacity(0.38)).blur_radius(px(30.0)),
                    ])
                })
            })
            .child(
                div()
                    .size_full()
                    .when(!installed, |d| {
                        d.opacity(if theme.dark { 0.72 } else { 0.82 })
                            .group_hover(hover_group.clone(), |s| s.opacity(1.0))
                    })
                    .child(art),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(px(96.0))
                    .rounded_b(RADIUS_CARD)
                    .bg(linear_gradient(
                        180.0,
                        linear_color_stop(rgba_u8(0, 0, 0, 0), 0.0),
                        linear_color_stop(rgba_u8(0, 0, 0, 190), 1.0),
                    ))
                    .opacity(0.0)
                    .group_hover(hover_group.clone(), |s| s.opacity(1.0)),
            )
            .when_some(
                // The hover actions take the same place.
                format_playtime(meta.playtime_minutes).filter(|_| !shown),
                |d, played| {
                    d.child(
                        div()
                            .absolute()
                            .right(px(8.0))
                            .bottom(px(8.0))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(5.0))
                            .h(px(24.0))
                            .px(px(8.0))
                            .rounded(RADIUS_SM)
                            .bg(rgba_u8(8, 10, 14, 205))
                            .text_size(TEXT_SM)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgba_u8(255, 255, 255, 240))
                            .group_hover(hover_group.clone(), |s| s.opacity(0.0))
                            .child(icon_svg(Icon::Clock, 12.0, rgba_u8(255, 255, 255, 210)))
                            .child(played),
                    )
                },
            )
            .when(!selecting, |d| {
                d.child(
                    div()
                        .id((SharedString::from(format!("{group}-fav")), position))
                        .absolute()
                        .top(SPACE_2)
                        .right(SPACE_2)
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(32.0))
                        .rounded(RADIUS_CONTROL)
                        .bg(rgba_u8(8, 10, 14, 150))
                        .opacity(if favorite { 1.0 } else { 0.0 })
                        .group_hover(hover_group.clone(), |s| s.opacity(1.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgba_u8(8, 10, 14, 225)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.toggle_favorite(&fav_id, favorite, cx);
                            cx.notify();
                        }))
                        .child(icon_svg(
                            if favorite {
                                Icon::HeartFilled
                            } else {
                                Icon::Heart
                            },
                            15.0,
                            if favorite {
                                theme.heart_pink
                            } else {
                                rgba_u8(255, 255, 255, 235)
                            },
                        )),
                )
            })
            .when(!selecting, |d| {
                d.child(
                    div()
                        .absolute()
                        .left(px(10.0))
                        .right(px(10.0))
                        .bottom(px(10.0))
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_end()
                        .gap(px(6.0))
                        .opacity(if shown { 1.0 } else { 0.0 })
                        .group_hover(hover_group.clone(), |s| s.opacity(1.0))
                        .when(launchable, |d| {
                            d.child(
                                div()
                                    .id((SharedString::from(format!("{group}-play")), position))
                                    .flex()
                                    .flex_1()
                                    .items_center()
                                    .justify_center()
                                    .gap(px(6.0))
                                    .h(px(36.0))
                                    .rounded(RADIUS_CONTROL)
                                    .bg(theme.accent)
                                    .text_size(TEXT_BASE)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.accent_contrast)
                                    .hover(move |s| s.bg(accent_hover))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.launch_game(&play_id);
                                        cx.notify();
                                    }))
                                    .child(icon_svg(Icon::Play, 13.0, theme.accent_contrast))
                                    .child(t!("common.play")),
                            )
                        })
                        .child(
                            div()
                                .id((SharedString::from(format!("{group}-more")), position))
                                .flex()
                                .flex_shrink_0()
                                .items_center()
                                .justify_center()
                                .size(px(36.0))
                                .rounded(RADIUS_CONTROL)
                                .bg(rgba_u8(8, 10, 14, 175))
                                .hover(|s| s.bg(rgba_u8(8, 10, 14, 235)))
                                .cursor_pointer()
                                .on_click(cx.listener(
                                    move |this, event: &gpui::ClickEvent, _, cx| {
                                        cx.stop_propagation();
                                        this.context_menu =
                                            Some((more_id.clone(), event.position()));
                                        cx.notify();
                                    },
                                ))
                                .child(icon_svg(Icon::More, 16.0, rgba_u8(255, 255, 255, 235))),
                        ),
                )
            })
            .when(selecting, |d| {
                d.child(
                    div()
                        .absolute()
                        .top(px(10.0))
                        .left(px(10.0))
                        .size(px(24.0))
                        .rounded(RADIUS_SM)
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(if selected {
                            theme.accent
                        } else {
                            rgba_u8(0, 0, 0, 170)
                        })
                        .border_1()
                        .border_color(rgba_u8(255, 255, 255, 140))
                        .when(selected, |b| {
                            b.child(icon_svg(Icon::Check, 13.0, theme.accent_contrast))
                        }),
                )
            });

        let caption = div()
            .flex()
            .flex_col()
            .h(px(COVER_CAPTION_HEIGHT))
            .pt(px(10.0))
            .px(px(2.0))
            .gap(px(4.0))
            .min_w_0()
            .child(
                div()
                    .w_full()
                    .truncate()
                    .text_size(TEXT_BASE)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child(meta.title.clone()),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_2)
                    .child(stores)
                    .children(meta.console.map(|console| {
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(TEXT_SM)
                            .text_color(theme.text_muted)
                            .child(console.name())
                    }))
                    .children(meta.status.map(|status| {
                        div()
                            .id((SharedString::from(format!("{group}-status")), position))
                            .flex_shrink_0()
                            .named(status.label())
                            .child(icon_svg(
                                status_icon(status),
                                14.0,
                                status_color(status, theme),
                            ))
                    }))
                    .when_some(meta.last_played.map(format_relative_time), |d, played| {
                        d.child(
                            div()
                                .flex_shrink_0()
                                .text_size(TEXT_SM)
                                .text_color(theme.text_muted)
                                .child(played),
                        )
                    }),
            );

        Some(
            div()
                .id((group, position))
                .role(Role::ListItem)
                .aria_label(meta.title.clone())
                .when(gamepad_focused, |d| d.aria_active_descendant())
                .group(hover_group)
                .flex()
                .flex_col()
                .flex_shrink_0()
                .w(px(width))
                .cursor_pointer()
                .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                    this.card_click(&click_id, event, cx);
                }))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        this.context_menu = Some((menu_id.clone(), event.position));
                        cx.notify();
                    }),
                )
                .child(cover)
                .child(caption)
                .into_any_element(),
        )
    }

    /// Landscape card used by the leading home shelf. Hovering it moves the stage spotlight.
    pub(super) fn render_wide_card(
        &mut self,
        game_index: usize,
        position: usize,
        width: f32,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let meta = self.card_meta.get(game_index)?.clone();
        let height = (width * 0.5).round();
        let active = self.spotlight.as_deref() == Some(meta.id.as_str());
        let glow = self.card_glow(&meta, theme);
        let backdrop: Option<Arc<RenderImage>> = self
            .images
            .get_or_request(meta.hero.as_deref(), &self.worker.thumbnails, 0)
            .or_else(|| {
                self.images
                    .get_or_request(meta.thumbnail.as_deref(), &self.worker.thumbnails, 0)
            });
        let hue = title_hue(&meta.title);
        let hover_group: SharedString = format!("wide-{position}").into();
        let accent_hover = theme.accent_hover;
        let (hover_id, click_id, menu_id, play_id) = (
            meta.id.clone(),
            meta.id.clone(),
            meta.id.clone(),
            meta.id.clone(),
        );
        let detail = format_playtime(meta.playtime_minutes)
            .map(|t| t!("cards.t_played", t = t))
            .or_else(|| meta.installed.then(|| t!("common.installed").to_owned()));

        Some(
            div()
                .id(("home-wide", position))
                .reach(Role::Button, meta.title.clone())
                .group(hover_group.clone())
                .relative()
                .flex_shrink_0()
                .w(px(width))
                .h(px(height))
                .rounded(RADIUS_CARD)
                .bg(linear_gradient(
                    150.0,
                    linear_color_stop(hsla(hue, 0.42, 0.30, 1.0), 0.0),
                    linear_color_stop(hsla(hue, 0.50, 0.11, 1.0), 1.0),
                ))
                .cursor_pointer()
                .when(active, |d| {
                    d.shadow(vec![
                        BoxShadow::new(px(0.0), px(0.0), theme.panel_fill).spread_radius(px(2.0)),
                        BoxShadow::new(px(0.0), px(0.0), theme.text).spread_radius(px(4.0)),
                    ])
                })
                .when(!active, |d| {
                    d.hover(move |s| {
                        s.shadow(vec![
                            BoxShadow::new(px(0.0), px(8.0), glow.opacity(0.4))
                                .blur_radius(px(28.0)),
                        ])
                    })
                })
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    if *hovered {
                        this.set_spotlight(hover_id.clone(), cx);
                    }
                }))
                .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                    this.card_click(&click_id, event, cx);
                }))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        this.context_menu = Some((menu_id.clone(), event.position));
                        cx.notify();
                    }),
                )
                .when_some(backdrop, |d, image| {
                    d.child(
                        img(image)
                            .absolute()
                            .inset_0()
                            .size_full()
                            .rounded(RADIUS_CARD)
                            .object_fit(ObjectFit::Cover),
                    )
                })
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(RADIUS_CARD)
                        .bg(linear_gradient(
                            180.0,
                            linear_color_stop(rgba_u8(0, 0, 0, 10), 0.25),
                            linear_color_stop(rgba_u8(0, 0, 0, 205), 1.0),
                        )),
                )
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .p(px(14.0))
                        .flex()
                        .flex_row()
                        .items_end()
                        .justify_between()
                        .gap(SPACE_3)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(15.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb_u8(255, 255, 255))
                                        .child(meta.title.clone()),
                                )
                                .when_some(detail, |d, text| {
                                    d.child(
                                        div()
                                            .text_size(TEXT_SM)
                                            .text_color(rgba_u8(255, 255, 255, 190))
                                            .child(text),
                                    )
                                }),
                        )
                        .when(meta.launchable, |d| {
                            d.child(
                                div()
                                    .id(("home-wide-play", position))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .flex_shrink_0()
                                    .size(px(40.0))
                                    .rounded(RADIUS_CONTROL)
                                    .bg(theme.accent)
                                    .opacity(0.0)
                                    .group_hover(hover_group, |s| s.opacity(1.0))
                                    .hover(move |s| s.bg(accent_hover))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.launch_game(&play_id);
                                        cx.notify();
                                    }))
                                    .child(icon_svg(Icon::Play, 16.0, theme.accent_contrast)),
                            )
                        }),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playtime_labels_skip_unplayed_games() {
        assert_eq!(format_playtime(0), None);
        assert_eq!(format_playtime(42).as_deref(), Some("42 min"));
        assert_eq!(format_playtime(125).as_deref(), Some("2 h"));
    }

    #[test]
    fn fallback_hue_is_stable_and_in_range() {
        assert_eq!(title_hue("Deadlock"), title_hue("Deadlock"));
        assert!((0.0..1.0).contains(&title_hue("Half-Life")));
    }
}
