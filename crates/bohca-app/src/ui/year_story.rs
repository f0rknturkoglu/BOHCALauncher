//! The year as a story in full screen, one thing on each page. It goes on by itself, unless the
//! person wants little motion. Behind it waits the dialog with the picture to share.
use super::{
    BohcaApp,
    assets::Icon,
    components::btn_icon,
    reach::Reach,
    theme::{GUTTER, RADIUS_SM, SPACE_2, SPACE_3, SPACE_4, TEXT_LG, TEXT_MD, ThemeTokens, rgba_u8},
};
use crate::worker::review::Slide;
use bohca_core::{ArtworkKind, t};
use gpui::{
    Animation, AnimationExt, Context, FontWeight, MouseButton, ObjectFit, SharedString, Stateful,
    Task, Window, div, ease_out_quint, img, linear_color_stop, linear_gradient, prelude::*, px,
    relative,
};
use std::time::Duration;

const A_PAGE: Duration = Duration::from_secs(7);

pub(super) struct YearStory {
    at: usize,
    next: Option<Task<()>>,
}

impl BohcaApp {
    fn slides(&self) -> &[Slide] {
        (self.review.as_ref()).map_or(&[], |dialog| dialog.story.as_slice())
    }

    pub(super) fn open_year_story(&mut self, cx: &mut Context<Self>) {
        if !self.slides().is_empty() {
            self.story = Some(YearStory { at: 0, next: None });
            self.wait_for_page(cx);
        }
        cx.notify();
    }

    pub(super) fn close_year_story(&mut self, cx: &mut Context<Self>) {
        self.story = None;
        cx.notify();
    }

    /// Turns the page; after the last one comes the picture.
    pub(super) fn turn_story(&mut self, forward: bool, cx: &mut Context<Self>) {
        let count = self.slides().len();
        let Some(story) = &mut self.story else {
            return;
        };
        if forward && story.at + 1 >= count {
            return self.close_year_story(cx);
        }
        story.at = if forward {
            story.at + 1
        } else {
            story.at.saturating_sub(1)
        };
        self.wait_for_page(cx);
        cx.notify();
    }

    fn wait_for_page(&mut self, cx: &mut Context<Self>) {
        let still = self.less_motion();
        if let Some(story) = &mut self.story {
            story.next = (!still).then(|| {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(A_PAGE).await;
                    let _ = this.update(cx, |app, cx| {
                        // The picture is only shown when the person goes on to it.
                        let last = app
                            .story
                            .as_ref()
                            .is_none_or(|s| s.at + 1 >= app.slides().len());
                        if !last {
                            app.turn_story(true, cx);
                        }
                    });
                })
            });
        }
    }

    pub(super) fn render_year_story(
        &mut self,
        theme: &ThemeTokens,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<gpui::Div>> {
        let at = self.story.as_ref()?.at;
        let count = self.slides().len();
        let slide = self.slides().get(at)?.clone();
        let game = (slide.game.as_ref())
            .and_then(|id| self.data.games.iter().find(|game| game.id == *id))
            .cloned();
        let hero = (game.as_ref()).and_then(|game| self.detail_asset(game, ArtworkKind::Hero));
        let cover = (game.as_ref()).and_then(|game| self.detail_asset(game, ArtworkKind::Grid));
        let height: f32 = window.viewport_size().height.into();
        let width: f32 = window.viewport_size().width.into();
        // Long titles are smaller, so that they do not fill the page.
        let most = (height * 0.17).clamp(44.0, 132.0);
        let letters = slide.big.chars().count().max(1) as f32;
        let big = (width * 0.8 / (letters * 0.56)).clamp(34.0, most);
        let light = rgba_u8(255, 255, 255, 250);
        let soft = rgba_u8(255, 255, 255, 190);
        let gold = rgba_u8(247, 190, 78, 255);
        let ink = theme.cinema_bg;

        let mut steps = div().flex().flex_row().gap(px(6.0)).w_full();
        for page in 0..count {
            steps = steps.child(div().flex_1().h(px(4.0)).rounded_full().bg(if page <= at {
                light
            } else {
                rgba_u8(255, 255, 255, 60)
            }));
        }
        let mut told = div()
            .flex()
            .flex_col()
            .gap(SPACE_3)
            .max_w(px(1100.0))
            .child(
                div()
                    .text_size(px(20.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(gold)
                    .child(slide.kicker.clone()),
            )
            .child(
                div()
                    .text_size(px(big))
                    .line_height(relative(1.05))
                    .font_weight(FontWeight::BOLD)
                    .text_color(light)
                    .child(slide.big.clone()),
            );
        if !slide.line.is_empty() {
            told = told.child(
                div()
                    .text_size(px(22.0))
                    .text_color(soft)
                    .child(slide.line.clone()),
            );
        }
        if !slide.bars.is_empty() {
            let mut bars = div()
                .flex()
                .flex_col()
                .gap(SPACE_2)
                .w(px(760.0))
                .max_w_full();
            for (name, amount, share) in &slide.bars {
                bars = bars.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(SPACE_3)
                        .child(
                            div()
                                .w(px(260.0))
                                .flex_shrink_0()
                                .truncate()
                                .text_size(TEXT_LG)
                                .text_color(light)
                                .child(name.clone()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .h(px(10.0))
                                .rounded_full()
                                .bg(rgba_u8(255, 255, 255, 30))
                                .child(
                                    div()
                                        .h_full()
                                        .rounded_full()
                                        .w(relative(share.clamp(0.02, 1.0)))
                                        .bg(gold),
                                ),
                        )
                        .child(
                            div()
                                .w(px(80.0))
                                .flex_shrink_0()
                                .text_right()
                                .text_size(TEXT_MD)
                                .text_color(soft)
                                .child(amount.clone()),
                        ),
                );
            }
            told = told.child(bars);
        }
        let page = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(48.0))
            .when_some(cover.filter(|_| width > 900.0), |d, cover| {
                let tall = (height * 0.44).min(420.0);
                d.child(
                    div()
                        .flex_shrink_0()
                        .w(px(tall * 2.0 / 3.0))
                        .h(px(tall))
                        .rounded(RADIUS_SM)
                        .overflow_hidden()
                        .child(img(cover).size_full().object_fit(ObjectFit::Cover)),
                )
            })
            .child(told.min_w_0())
            .with_animation(
                SharedString::from(format!("story-{at}")),
                Animation::new(Duration::from_millis(520)).with_easing(ease_out_quint()),
                |page, delta| page.opacity(delta).mt(px(24.0 * (1.0 - delta))),
            );
        let turn = |id: &'static str, icon, label: &'static str, forward: bool| {
            btn_icon(id, theme, icon, 44.0, false)
                .named(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.turn_story(forward, cx);
                }))
        };
        Some(
            div()
                .id("story")
                .absolute()
                .inset_0()
                .occlude()
                .overflow_hidden()
                .bg(linear_gradient(
                    120.0,
                    linear_color_stop(ink, 0.0),
                    linear_color_stop(ink.blend(theme.accent.opacity(0.35)), 1.0),
                ))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| this.turn_story(true, cx)),
                )
                .when_some(hero, |d, hero| {
                    d.child(
                        div()
                            .absolute()
                            .inset_0()
                            .child(img(hero).size_full().object_fit(ObjectFit::Cover)),
                    )
                    .child(div().absolute().inset_0().bg(ink.opacity(0.66)))
                })
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .flex_col()
                        .px(px(GUTTER * 1.5))
                        .pt(px(56.0))
                        .pb(SPACE_4)
                        .child(steps)
                        .child(
                            div()
                                .flex_1()
                                .min_h_0()
                                .flex()
                                .flex_col()
                                .justify_center()
                                .child(page),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .justify_end()
                                .gap(SPACE_2)
                                // A click on a button turns no page.
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .when(at > 0, |d| {
                                    d.child(turn(
                                        "story-back",
                                        Icon::Back,
                                        t!("modals.prev"),
                                        false,
                                    ))
                                })
                                .child(turn("story-on", Icon::Forward, t!("modals.next"), true))
                                .child(
                                    btn_icon("story-close", theme, Icon::Close, 44.0, false)
                                        .named(t!("common.close"))
                                        .on_click(
                                            cx.listener(|this, _, _, cx| this.close_year_story(cx)),
                                        ),
                                ),
                        ),
                ),
        )
    }
}
