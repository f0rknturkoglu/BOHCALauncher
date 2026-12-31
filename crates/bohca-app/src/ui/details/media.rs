use super::{DetailMediaItem, encode_query, format_duration, page_card};
use crate::ui::reach::Reach;
use crate::{
    ui::{
        BohcaApp,
        assets::Icon,
        components::{btn_compact, btn_icon, icon_svg},
        theme::{
            RADIUS_MD, RADIUS_SM, SPACE_1, SPACE_2, SPACE_3, TEXT_BASE, TEXT_SM, TEXT_XS,
            ThemeTokens, rgba_u8,
        },
    },
    worker::Command,
};
use bohca_core::t;
use bohca_core::{Game, TrailerAutoplayMode};
use bohca_metadata::GameTrailer;
use bohca_platform_windows::InlineVideoState;
use gpui::{
    Context, FontWeight, ObjectFit, Role, div, img, linear_color_stop, linear_gradient, prelude::*,
    px, relative,
};

const MEDIA_PADDING: f32 = 12.0;
/// Card width from which trailers and screenshots move beside the player.
const RAIL_MIN_WIDTH: f32 = 600.0;
const RAIL_GAP: f32 = 14.0;
const RAIL_HEADING: f32 = 18.0;
const TRAILER_ROW: f32 = 48.0;
const THUMB_GAP: f32 = 8.0;
const FOOTER_HEIGHT: f32 = 32.0;

impl BohcaApp {
    /// Large player or screenshot with a rail of everything else beside it.
    pub(super) fn render_media_showcase(
        &mut self,
        game: &Game,
        media_loading: bool,
        media_items: &[DetailMediaItem],
        theme: &ThemeTokens,
        width: f32,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let fallback_search = format!(
            "https://www.youtube.com/results?search_query={}",
            encode_query(&t!("media.official_trailer", title = game.title))
        );
        let youtube_search = btn_compact(
            "details-yt-search",
            theme,
            "YouTube",
            Some(Icon::External),
            false,
        )
        .named(t!("media.search_youtube_for_a_trailer"))
        .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&fallback_search)));

        let inner_w = (width - 2.0 * MEDIA_PADDING - 2.0).max(240.0);
        let rail_w = (inner_w >= RAIL_MIN_WIDTH && media_items.len() > 1)
            .then(|| (inner_w * 0.30).clamp(200.0, 320.0).floor());
        let stage_w = inner_w - rail_w.map_or(0.0, |w| w + RAIL_GAP);
        // 16:9 matches store media, so nothing is cropped or letterboxed.
        let stage_h = (stage_w * 9.0 / 16.0).floor();
        let mut card = page_card(theme).w_full().p(px(MEDIA_PADDING)).gap(SPACE_3);

        if media_items.is_empty() {
            let gid_art = game.id.clone();
            let message = if self.settings.offline {
                t!("media.offline_mode_is_enabled_disable")
            } else if media_loading {
                t!("media.loading_trailers_and_screenshots_from")
            } else if game.only_console().is_some() {
                t!("media.no_trailers_for_consoles")
            } else {
                t!("media.no_storefront_trailers_or_screenshots")
            };
            card = card.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(SPACE_3)
                    .p(SPACE_2)
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(theme.text_muted)
                            .child(message),
                    )
                    .when(!self.settings.offline && !media_loading, |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_row()
                                .gap(SPACE_2)
                                .child(youtube_search)
                                .child(
                                    btn_compact(
                                        "details-fetch-missing-art",
                                        theme,
                                        t!("media.fetch_metadata_artwork"),
                                        Some(Icon::Download),
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            this.fill_missing(vec![gid_art.clone()], true);
                                            cx.notify();
                                        },
                                    )),
                                ),
                        )
                    }),
            );
            return card;
        }

        let active_idx = self.detail_media_index.min(media_items.len() - 1);
        let active_item = media_items[active_idx].clone();

        // Trigger muted inline autoplay if enabled and user is viewing a direct trailer.
        if let DetailMediaItem::Trailer(ref tr) = active_item
            && self.settings.trailer_autoplay == TrailerAutoplayMode::MutedAutoplay
            && !self.less_motion()
            && let Some(url) = tr.video_url.as_deref()
            && self.inline_video_url.as_deref() != Some(url)
            && !self.has_open_modal()
            && !self.settings.offline
        {
            self.start_inline_video(url, true);
        }

        let stage_bg = theme.cinema_bg;
        let stage = match active_item {
            DetailMediaItem::Trailer(trailer) => {
                let stage_img =
                    self.remote_media_image("stage-tr", &trailer.thumbnail_url, 1280, 720);
                let game_title = game.title.clone();
                let video_url = trailer.video_url.clone();
                let youtube_id = trailer.youtube_id.clone();
                let has_youtube = youtube_id.is_some();
                let poster_url = trailer.thumbnail_url.clone();
                let web_url = trailer.web_url.clone();
                let web_fallback = web_url.clone();
                let hover_accent = theme.accent_hover;
                let direct_url_active = video_url
                    .as_deref()
                    .is_some_and(|u| self.inline_video_url.as_deref() == Some(u));
                let video_snap = direct_url_active
                    .then(|| self.inline_video.as_ref().map(|p| p.snapshot()))
                    .flatten();
                let video_frame = if direct_url_active {
                    self.inline_video_frame.clone()
                } else {
                    None
                };

                let is_playing = video_snap
                    .as_ref()
                    .is_some_and(|s| s.state == InlineVideoState::Playing);
                let is_loading = video_snap
                    .as_ref()
                    .is_some_and(|s| s.state == InlineVideoState::Loading);
                let is_paused = video_snap
                    .as_ref()
                    .is_some_and(|s| s.state == InlineVideoState::Paused);
                let is_ended = video_snap
                    .as_ref()
                    .is_some_and(|s| s.state == InlineVideoState::Ended);
                let has_error = video_snap
                    .as_ref()
                    .is_some_and(|s| s.state == InlineVideoState::Error);
                let show_inline_controls = video_snap.is_some() && !has_error;

                let video_url_play = video_url.clone();
                let video_url_hover = video_url.clone();
                let video_url_theater = video_url.clone();
                let yt_theater = youtube_id.clone();
                let poster_theater = poster_url.clone();
                let title_theater = game_title.clone();

                let progress_ratio = video_snap
                    .as_ref()
                    .filter(|s| s.duration_secs > 0.0)
                    .map(|s| (s.position_secs / s.duration_secs).clamp(0.0, 1.0) as f32)
                    .unwrap_or(0.0);
                let pos_secs = video_snap.as_ref().map(|s| s.position_secs).unwrap_or(0.0);
                let dur_secs = video_snap.as_ref().map(|s| s.duration_secs).unwrap_or(0.0);
                let muted = video_snap
                    .as_ref()
                    .map(|s| s.muted)
                    .unwrap_or(self.inline_video_muted);

                div()
                    .id("media-stage-trailer")
                    .relative()
                    .w_full()
                    .h(px(stage_h))
                    .rounded(RADIUS_MD)
                    .overflow_hidden()
                    .bg(stage_bg)
                    .border_1()
                    .border_color(theme.border)
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        this.inline_video_hovered = *hovered;
                        if *hovered
                            && this.settings.trailer_autoplay == TrailerAutoplayMode::Hover
                            && !this.less_motion()
                            && let Some(url) = video_url_hover.as_deref()
                            && this.inline_video_url.as_deref() != Some(url)
                            && !this.has_open_modal()
                            && !this.settings.offline
                        {
                            this.start_inline_video(url, true);
                            cx.notify();
                        }
                    }))
                    .when_some(video_frame.or(stage_img), |d, render_img| {
                        // Contain prevents cropping on non-16:9 posters/trailers.
                        d.child(
                            img(render_img)
                                .size_full()
                                .rounded(RADIUS_MD)
                                .object_fit(ObjectFit::Contain),
                        )
                    })
                    .when(!is_playing, |d| {
                        d.child(div().absolute().inset_0().bg(linear_gradient(
                            180.0,
                            linear_color_stop(rgba_u8(8, 10, 14, 40), 0.0),
                            linear_color_stop(theme.cinema_bg.opacity(0.82), 1.0),
                        )))
                    })
                    // Center play/pause click target
                    .child(
                        div()
                            .id("stage-play-btn")
                            .absolute()
                            .inset_0()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap(SPACE_2)
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(url) = video_url_play.as_deref() {
                                    if this.inline_video_url.as_deref() == Some(url)
                                        && !has_error
                                        && let Some(player) = this.inline_video.as_ref()
                                    {
                                        player.toggle_pause();
                                    } else {
                                        this.start_inline_video(url, false);
                                    }
                                } else if youtube_id.is_some() {
                                    this.send(Command::OpenTrailer {
                                        title: game_title.clone(),
                                        video_url: None,
                                        youtube_id: youtube_id.clone(),
                                        poster_url: Some(poster_url.clone()),
                                    });
                                } else {
                                    cx.open_url(&web_fallback);
                                }
                                cx.notify();
                            }))
                            .when(!is_playing, |d| {
                                let label = if is_loading {
                                    t!("media.buffering_trailer")
                                } else if is_paused {
                                    t!("media.paused_click_to_resume")
                                } else if is_ended {
                                    t!("media.replay_trailer")
                                } else if has_error {
                                    t!("media.inline_codec_unavailable_open_theater")
                                } else if video_url.is_some() {
                                    t!("media.play_trailer_inline")
                                } else if has_youtube {
                                    t!("media.play_youtube_trailer_in_theater_window")
                                } else {
                                    t!("media.open_trailer_in_browser")
                                };
                                d.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .size(px(64.0))
                                        .rounded(px(14.0))
                                        .bg(theme.accent)
                                        .shadow_xl()
                                        .hover(move |s| s.bg(hover_accent))
                                        .child(icon_svg(Icon::Play, 24.0, theme.accent_contrast)),
                                )
                                .child(
                                    div()
                                        .px(px(12.0))
                                        .py(px(4.0))
                                        .rounded(RADIUS_MD)
                                        .bg(rgba_u8(10, 12, 16, 200))
                                        .border_1()
                                        .border_color(rgba_u8(255, 255, 255, 42))
                                        .text_size(TEXT_SM)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.cinema_text)
                                        .child(label),
                                )
                            }),
                    )
                    // Bottom title & inline playback controls
                    .child(if show_inline_controls {
                        div()
                            .absolute()
                            .bottom_0()
                            .left_0()
                            .right_0()
                            .px(SPACE_3)
                            .py(SPACE_2)
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .bg(linear_gradient(
                                180.0,
                                linear_color_stop(rgba_u8(8, 10, 14, 0), 0.0),
                                linear_color_stop(rgba_u8(8, 10, 14, 232), 1.0),
                            ))
                            .child(
                                // Quick jump seek bar (5 clickable segments or smooth visual track)
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(2.0))
                                    .w_full()
                                    .h(px(10.0))
                                    .child({
                                        let mut bar = div()
                                            .relative()
                                            .flex_1()
                                            .h(px(5.0))
                                            .rounded(px(3.0))
                                            .overflow_hidden()
                                            .bg(rgba_u8(255, 255, 255, 52));
                                        bar = bar.child(
                                            div()
                                                .h_full()
                                                .w(relative(progress_ratio))
                                                .bg(theme.accent),
                                        );
                                        if dur_secs > 0.0 {
                                            let mut segs =
                                                div().absolute().inset_0().flex().flex_row();
                                            for seg in 0..20usize {
                                                let target = dur_secs * (seg as f64 / 20.0);
                                                segs = segs.child(
                                                    div()
                                                        .id(("trailer-seek", seg))
                                                        .flex_1()
                                                        .h_full()
                                                        .cursor_pointer()
                                                        .on_click(cx.listener(
                                                            move |this, _, _, cx| {
                                                                cx.stop_propagation();
                                                                if let Some(p) =
                                                                    this.inline_video.as_ref()
                                                                {
                                                                    p.seek(target);
                                                                }
                                                                cx.notify();
                                                            },
                                                        )),
                                                );
                                            }
                                            bar = bar.child(segs);
                                        }
                                        bar
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .gap(SPACE_2)
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(SPACE_2)
                                            .child(
                                                div()
                                                    .id("trailer-ctrl-toggle")
                                                    .reach(Role::Button, t!("reach.play_or_pause"))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .size(px(28.0))
                                                    .rounded(RADIUS_SM)
                                                    .bg(rgba_u8(255, 255, 255, 28))
                                                    .cursor_pointer()
                                                    .hover(|s| s.bg(rgba_u8(255, 255, 255, 52)))
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        cx.stop_propagation();
                                                        if let Some(p) = this.inline_video.as_ref()
                                                        {
                                                            p.toggle_pause();
                                                        }
                                                        cx.notify();
                                                    }))
                                                    .child(icon_svg(
                                                        if is_playing {
                                                            Icon::Pause
                                                        } else {
                                                            Icon::Play
                                                        },
                                                        13.0,
                                                        theme.cinema_text,
                                                    )),
                                            )
                                            .child(
                                                div()
                                                    .id("trailer-ctrl-mute")
                                                    .reach(Role::Button, t!("reach.sound"))
                                                    .px(px(8.0))
                                                    .h(px(28.0))
                                                    .flex()
                                                    .items_center()
                                                    .rounded(RADIUS_SM)
                                                    .bg(rgba_u8(255, 255, 255, 24))
                                                    .text_size(TEXT_XS)
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(theme.cinema_text)
                                                    .cursor_pointer()
                                                    .hover(|s| s.bg(rgba_u8(255, 255, 255, 48)))
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        cx.stop_propagation();
                                                        let next = !this.inline_video_muted;
                                                        this.inline_video_muted = next;
                                                        if let Some(p) = this.inline_video.as_ref()
                                                        {
                                                            p.set_muted(next);
                                                        }
                                                        cx.notify();
                                                    }))
                                                    .child(if muted {
                                                        t!("media.unmute")
                                                    } else {
                                                        t!("media.mute")
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .text_size(TEXT_XS)
                                                    .text_color(theme.cinema_muted)
                                                    .child(if dur_secs > 0.0 {
                                                        format!(
                                                            "{} / {}",
                                                            format_duration(pos_secs),
                                                            format_duration(dur_secs)
                                                        )
                                                    } else {
                                                        format_duration(pos_secs)
                                                    }),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(SPACE_1)
                                            .child(
                                                div()
                                                    .id("trailer-popout")
                                                    .reach(Role::Button, t!("media.theater"))
                                                    .px(px(8.0))
                                                    .h(px(28.0))
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(4.0))
                                                    .rounded(RADIUS_SM)
                                                    .bg(rgba_u8(255, 255, 255, 24))
                                                    .text_size(TEXT_XS)
                                                    .text_color(theme.cinema_text)
                                                    .cursor_pointer()
                                                    .hover(|s| s.bg(rgba_u8(255, 255, 255, 48)))
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        cx.stop_propagation();
                                                        if let Some(p) = this.inline_video.as_ref()
                                                        {
                                                            p.pause();
                                                        }
                                                        this.send(Command::OpenTrailer {
                                                            title: title_theater.clone(),
                                                            video_url: video_url_theater.clone(),
                                                            youtube_id: yt_theater.clone(),
                                                            poster_url: Some(
                                                                poster_theater.clone(),
                                                            ),
                                                        });
                                                        cx.notify();
                                                    }))
                                                    .child(t!("media.theater")),
                                            )
                                            .child(
                                                div()
                                                    .id("stage-trailer-ext")
                                                    .reach(
                                                        Role::Link,
                                                        t!("reach.open_trailer_page"),
                                                    )
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .gap(px(4.0))
                                                    .px(px(8.0))
                                                    .h(px(28.0))
                                                    .rounded(RADIUS_SM)
                                                    .bg(rgba_u8(255, 255, 255, 24))
                                                    .text_size(TEXT_XS)
                                                    .text_color(theme.cinema_text)
                                                    .cursor_pointer()
                                                    .hover(|s| s.bg(rgba_u8(255, 255, 255, 48)))
                                                    .on_click(cx.listener(move |_, _, _, cx| {
                                                        cx.stop_propagation();
                                                        cx.open_url(&web_url);
                                                    }))
                                                    .child(icon_svg(
                                                        Icon::External,
                                                        11.0,
                                                        theme.cinema_text,
                                                    ))
                                                    .child(t!("media.browser")),
                                            ),
                                    ),
                            )
                            .into_any_element()
                    } else {
                        div()
                            .absolute()
                            .bottom(SPACE_3)
                            .left(SPACE_3)
                            .right(SPACE_3)
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(SPACE_2)
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .px(px(10.0))
                                    .py(px(4.0))
                                    .rounded(RADIUS_SM)
                                    .bg(rgba_u8(10, 12, 16, 195))
                                    .text_size(TEXT_SM)
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.cinema_text)
                                    .child(trailer.name),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap(SPACE_1)
                                    .when(
                                        video_url_theater.is_some() || yt_theater.is_some(),
                                        |d| {
                                            d.child(
                                                div()
                                                    .id("stage-trailer-theater")
                                                    .reach(Role::Button, t!("media.theater"))
                                                    .px(px(10.0))
                                                    .py(px(5.0))
                                                    .rounded(RADIUS_SM)
                                                    .bg(rgba_u8(12, 16, 22, 200))
                                                    .border_1()
                                                    .border_color(rgba_u8(255, 255, 255, 36))
                                                    .text_size(TEXT_XS)
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(theme.cinema_text)
                                                    .cursor_pointer()
                                                    .hover(|s| s.bg(rgba_u8(12, 16, 22, 240)))
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        cx.stop_propagation();
                                                        this.send(Command::OpenTrailer {
                                                            title: title_theater.clone(),
                                                            video_url: video_url_theater.clone(),
                                                            youtube_id: yt_theater.clone(),
                                                            poster_url: Some(
                                                                poster_theater.clone(),
                                                            ),
                                                        });
                                                        cx.notify();
                                                    }))
                                                    .child(t!("media.pop_out_theater")),
                                            )
                                        },
                                    )
                                    .child(
                                        div()
                                            .id("stage-trailer-ext")
                                            .reach(Role::Link, t!("reach.open_trailer_page"))
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(5.0))
                                            .px(px(10.0))
                                            .py(px(5.0))
                                            .rounded(RADIUS_SM)
                                            .bg(rgba_u8(12, 16, 22, 200))
                                            .border_1()
                                            .border_color(rgba_u8(255, 255, 255, 36))
                                            .text_size(TEXT_XS)
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(theme.cinema_text)
                                            .cursor_pointer()
                                            .hover(|s| s.bg(rgba_u8(12, 16, 22, 240)))
                                            .on_click(cx.listener(move |_, _, _, cx| {
                                                cx.stop_propagation();
                                                cx.open_url(&web_url);
                                            }))
                                            .child(icon_svg(
                                                Icon::External,
                                                12.0,
                                                theme.cinema_text,
                                            ))
                                            .child(t!("media.open_in_browser")),
                                    ),
                            )
                            .into_any_element()
                    })
            }
            DetailMediaItem::Screenshot { ss_index, shot } => {
                // Stop any active inline video when user switches to a screenshot.
                if self.inline_video.is_some() {
                    self.stop_inline_video(None);
                }
                let stage_img = self
                    .remote_media_image("stage-ss", &shot.full_url, 1280, 720)
                    .or_else(|| self.remote_media_image("thumb", &shot.thumbnail_url, 320, 180));
                let ambient_backdrop = stage_img.clone();

                div()
                    .id("media-stage-screenshot")
                    .reach(Role::Button, t!("reach.screenshot", number = ss_index + 1))
                    .relative()
                    .w_full()
                    .h(px(stage_h))
                    .rounded(RADIUS_MD)
                    .overflow_hidden()
                    .bg(stage_bg)
                    .border_1()
                    .border_color(theme.border)
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.detail_lightbox_index = Some(ss_index);
                        cx.notify();
                    }))
                    // Soft ambient fill behind non-16:9 images so there are no harsh black bars.
                    .when_some(ambient_backdrop, |d, bg_img| {
                        d.child(
                            div().absolute().inset_0().opacity(0.22).child(
                                img(bg_img)
                                    .size_full()
                                    .rounded(RADIUS_MD)
                                    .object_fit(ObjectFit::Cover),
                            ),
                        )
                    })
                    .child(if let Some(render_img) = stage_img {
                        div()
                            .relative()
                            .size_full()
                            .child(
                                img(render_img)
                                    .size_full()
                                    .rounded(RADIUS_MD)
                                    .object_fit(ObjectFit::Contain),
                            )
                            .into_any_element()
                    } else {
                        div()
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(TEXT_SM)
                            .text_color(theme.cinema_muted)
                            .child(t!("media.loading_screenshot"))
                            .into_any_element()
                    })
                    .child(
                        div()
                            .absolute()
                            .bottom(SPACE_3)
                            .right(SPACE_3)
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(5.0))
                            .px(px(10.0))
                            .py(px(5.0))
                            .rounded(RADIUS_SM)
                            .bg(rgba_u8(10, 12, 16, 200))
                            .border_1()
                            .border_color(rgba_u8(255, 255, 255, 36))
                            .text_size(TEXT_XS)
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.cinema_text)
                            .child(icon_svg(Icon::External, 12.0, theme.cinema_text))
                            .child(t!("media.click_to_expand")),
                    )
            }
        };

        let title = match &media_items[active_idx] {
            DetailMediaItem::Trailer(trailer) => trailer.name.clone(),
            DetailMediaItem::Screenshot { ss_index, .. } => {
                let shots = media_items
                    .iter()
                    .filter(|i| matches!(i, DetailMediaItem::Screenshot { .. }))
                    .count();
                t!("media.screenshot_of", index = ss_index + 1, total = shots)
            }
        };
        let step = |id: &'static str, icon: Icon, target: Option<usize>, cx: &mut Context<Self>| {
            btn_icon(id, theme, icon, 28.0, false)
                .named(if matches!(icon, Icon::Back) {
                    t!("reach.previous_picture")
                } else {
                    t!("reach.next_picture")
                })
                .when(target.is_none(), |b| b.opacity(0.35))
                .when_some(target, |b, index| {
                    b.on_click(cx.listener(move |this, _, _, cx| this.show_media(index, cx)))
                })
        };
        let footer = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(SPACE_2)
            .h(px(FOOTER_HEIGHT))
            .child(step(
                "media-prev-btn",
                Icon::Back,
                active_idx.checked_sub(1),
                cx,
            ))
            .child(step(
                "media-next-btn",
                Icon::Forward,
                (active_idx + 1 < media_items.len()).then_some(active_idx + 1),
                cx,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .px(SPACE_1)
                    .text_size(TEXT_BASE)
                    .text_color(theme.text_muted)
                    .child(title),
            )
            .child(youtube_search);

        let player = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(SPACE_2)
            .child(stage)
            .child(footer);
        if let Some(rail_w) = rail_w {
            let height = stage_h + FOOTER_HEIGHT + 8.0;
            let rail = self.render_media_rail(media_items, active_idx, theme, rail_w, height, cx);
            card.child(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(RAIL_GAP))
                    .child(player)
                    .child(rail),
            )
        } else {
            let strip = (media_items.len() > 1)
                .then(|| self.render_filmstrip(media_items, active_idx, theme, cx));
            card.child(player).children(strip)
        }
    }

    fn show_media(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.detail_media_index != index {
            self.stop_inline_video(None);
        }
        self.detail_media_index = index;
        cx.notify();
    }

    /// Trailers as a list, screenshots as a grid sized to end level with the player.
    fn render_media_rail(
        &mut self,
        media_items: &[DetailMediaItem],
        active_idx: usize,
        theme: &ThemeTokens,
        width: f32,
        height: f32,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let trailers: Vec<(usize, GameTrailer)> = media_items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| match item {
                DetailMediaItem::Trailer(t) => Some((index, t.clone())),
                DetailMediaItem::Screenshot { .. } => None,
            })
            .collect();
        let shots: Vec<(usize, usize, String)> = media_items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| match item {
                DetailMediaItem::Screenshot { ss_index, shot } => {
                    Some((index, *ss_index, shot.thumbnail_url.clone()))
                }
                DetailMediaItem::Trailer(_) => None,
            })
            .collect();
        let thumb_w = ((width - THUMB_GAP) / 2.0).floor();
        let plan = rail_plan(trailers.len(), shots.len(), height, thumb_w * 9.0 / 16.0);
        let heading = |label: &'static str| {
            div()
                .h(px(RAIL_HEADING))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .text_size(TEXT_XS)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_muted)
                .child(label)
        };
        let border = |selected: bool| {
            if selected {
                theme.accent
            } else {
                theme.border_subtle
            }
        };

        let mut rail = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(px(width))
            .gap(px(THUMB_GAP));
        if !trailers.is_empty() {
            // Keep the selected trailer visible when the list is longer than the rail.
            let active = trailers
                .iter()
                .position(|(index, _)| *index == active_idx)
                .unwrap_or(0);
            let first = active.saturating_sub(plan.trailers.saturating_sub(1));
            rail = rail.child(heading(t!("media.trailers")).child(trailers.len().to_string()));
            for (index, trailer) in trailers.iter().skip(first).take(plan.trailers) {
                let (index, selected) = (*index, *index == active_idx);
                let thumb = self.remote_media_image("thumb", &trailer.thumbnail_url, 320, 180);
                let hover_bg = theme.glass_hover;
                rail = rail.child(
                    div()
                        .id(("media-trailer", index))
                        .reach(Role::Button, trailer.name.clone())
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .h(px(TRAILER_ROW))
                        .p(px(5.0))
                        .rounded(RADIUS_SM)
                        .border_1()
                        .border_color(border(selected))
                        .bg(theme.extreme_bg)
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover_bg))
                        .on_click(cx.listener(move |this, _, _, cx| this.show_media(index, cx)))
                        .child(
                            div()
                                .w(px(64.0))
                                .h_full()
                                .flex_shrink_0()
                                .rounded(px(5.0))
                                .bg(theme.cinema_bg)
                                .when_some(thumb, |d, image| {
                                    d.child(
                                        img(image)
                                            .size_full()
                                            .rounded(px(5.0))
                                            .object_fit(ObjectFit::Cover),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .line_clamp(2)
                                .text_size(TEXT_SM)
                                .line_height(px(16.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.text)
                                .child(trailer.name.clone()),
                        ),
                );
            }
        }

        if plan.shots > 0 {
            let total = shots.len();
            let hidden = total - plan.shots;
            let hover_fg = theme.text;
            rail = rail.child(
                heading(t!("media.screenshots")).child(
                    div()
                        .id("media-all-shots")
                        .reach(Role::Button, t!("media.all_total", total = total))
                        .cursor_pointer()
                        .hover(move |s| s.text_color(hover_fg))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.stop_inline_video(None);
                            this.detail_lightbox_index = Some(0);
                            cx.notify();
                        }))
                        .child(t!("media.all_total", total = total)),
                ),
            );
            let mut grid = div().flex().flex_row().flex_wrap().gap(px(THUMB_GAP));
            for (slot, (index, ss_index, url)) in shots.iter().take(plan.shots).enumerate() {
                let (index, ss_index) = (*index, *ss_index);
                // The last tile stands for everything that did not fit.
                let more = (hidden > 0 && slot + 1 == plan.shots).then_some(hidden + 1);
                let thumb = self.remote_media_image("thumb", url, 320, 180);
                grid = grid.child(
                    div()
                        .id(("media-shot", index))
                        .reach(Role::Button, t!("reach.screenshot", number = ss_index + 1))
                        .relative()
                        .w(px(thumb_w))
                        .h(px((thumb_w * 9.0 / 16.0).floor()))
                        .rounded(RADIUS_SM)
                        .overflow_hidden()
                        .bg(theme.cinema_bg)
                        .border_1()
                        .border_color(border(index == active_idx && more.is_none()))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if more.is_some() {
                                this.stop_inline_video(None);
                                this.detail_lightbox_index = Some(ss_index);
                                cx.notify();
                            } else {
                                this.show_media(index, cx);
                            }
                        }))
                        .when_some(thumb, |d, image| {
                            d.child(
                                img(image)
                                    .size_full()
                                    .rounded(RADIUS_SM)
                                    .object_fit(ObjectFit::Cover),
                            )
                        })
                        .when_some(more, |d, count| {
                            d.child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .rounded(RADIUS_SM)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .bg(rgba_u8(6, 8, 12, 175))
                                    .text_size(TEXT_BASE)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.cinema_text)
                                    .child(format!("+{count}")),
                            )
                        }),
                );
            }
            rail = rail.child(grid);
        }
        rail
    }

    /// One scrollable row under the player, for pages too narrow for the rail.
    fn render_filmstrip(
        &mut self,
        media_items: &[DetailMediaItem],
        active_idx: usize,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let mut items = div().flex().flex_row().flex_shrink_0().gap(SPACE_2);
        for (index, item) in media_items.iter().enumerate() {
            let (url, is_trailer) = match item {
                DetailMediaItem::Trailer(t) => (t.thumbnail_url.as_str(), true),
                DetailMediaItem::Screenshot { shot, .. } => (shot.thumbnail_url.as_str(), false),
            };
            let thumb = self.remote_media_image("thumb", url, 320, 180);
            items = items.child(
                div()
                    .id(("media-thumb", index))
                    .reach(
                        Role::Button,
                        t!("reach.picture_or_trailer", number = index + 1),
                    )
                    .relative()
                    .flex_shrink_0()
                    .w(px(120.0))
                    .h(px(68.0))
                    .rounded(RADIUS_SM)
                    .overflow_hidden()
                    .bg(theme.cinema_bg)
                    .border_1()
                    .border_color(if index == active_idx {
                        theme.accent
                    } else {
                        theme.border_subtle
                    })
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.show_media(index, cx)))
                    .when_some(thumb, |d, image| {
                        d.child(
                            img(image)
                                .size_full()
                                .rounded(RADIUS_SM)
                                .object_fit(ObjectFit::Cover),
                        )
                    })
                    .when(is_trailer, |d| {
                        d.child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(rgba_u8(0, 0, 0, 90))
                                .child(icon_svg(Icon::Play, 18.0, theme.cinema_text)),
                        )
                    }),
            );
        }
        div()
            .id("media-filmstrip-scroll")
            .track_scroll(&self.filmstrip_scroll_handle)
            .w_full()
            .overflow_x_scroll()
            .child(items)
    }
}

#[derive(Debug, PartialEq, Eq)]
struct RailPlan {
    trailers: usize,
    shots: usize,
}

/// How many trailers and screenshot tiles fit into the rail beside the player.
fn rail_plan(trailers: usize, shots: usize, height: f32, thumb_h: f32) -> RailPlan {
    let row = |size: f32| size + THUMB_GAP;
    let shown_trailers = if shots > 0 {
        trailers.min(2)
    } else {
        let room = ((height - row(RAIL_HEADING)) / row(TRAILER_ROW)).floor();
        trailers.min(room.max(1.0) as usize)
    };
    if shots == 0 {
        return RailPlan {
            trailers: shown_trailers,
            shots: 0,
        };
    }
    let mut used = row(RAIL_HEADING);
    if shown_trailers > 0 {
        used += row(RAIL_HEADING) + shown_trailers as f32 * row(TRAILER_ROW);
    }
    let rows = ((height - used + THUMB_GAP) / row(thumb_h))
        .floor()
        .max(1.0) as usize;
    RailPlan {
        trailers: shown_trailers,
        shots: shots.min(rows * 2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rail_fills_the_player_height_without_running_past_it() {
        for height in [220.0_f32, 380.0, 520.0, 760.0] {
            let plan = rail_plan(3, 40, height, 72.0);
            let rows = plan.shots.div_ceil(2) as f32;
            let used = 2.0 * (RAIL_HEADING + THUMB_GAP)
                + plan.trailers as f32 * (TRAILER_ROW + THUMB_GAP)
                + rows * (72.0 + THUMB_GAP)
                - THUMB_GAP;
            assert!(rows == 1.0 || used <= height, "{used} > {height}");
        }
    }

    #[test]
    fn rail_never_promises_more_than_exists() {
        assert_eq!(
            rail_plan(0, 3, 900.0, 72.0),
            RailPlan {
                trailers: 0,
                shots: 3
            }
        );
        assert_eq!(rail_plan(1, 0, 40.0, 72.0).trailers, 1);
    }
}
