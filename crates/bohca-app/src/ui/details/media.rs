use super::{DetailMediaItem, encode_query, format_duration};
use crate::{
    ui::{
        BohcaApp,
        assets::Icon,
        components::{btn_compact, btn_icon, icon_svg, pill, section_title},
        theme::{
            RADIUS_MD, RADIUS_SM, SPACE_1, SPACE_2, SPACE_3, SPACE_4, TEXT_SM, TEXT_XS,
            ThemeTokens, rgba_u8,
        },
    },
    worker::Command,
};
use bohca_core::{Game, TrailerAutoplayMode};
use bohca_platform_windows::InlineVideoState;
use gpui::{
    Context, FontWeight, ObjectFit, div, img, linear_color_stop, linear_gradient, prelude::*, px,
    relative,
};

impl BohcaApp {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_media_showcase(
        &mut self,
        game: &Game,
        media_loading: bool,
        media_items: &[DetailMediaItem],
        theme: &ThemeTokens,
        reading_w: f32,
        narrow: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let fallback_search = format!(
            "https://www.youtube.com/results?search_query={}",
            encode_query(&format!("{} official trailer", game.title))
        );

        // Dynamic 16:9 stage height eliminates vertical cropping on standard 16:9 store media.
        let stage_inner_w = reading_w.max(280.0);
        let stage_h = (stage_inner_w * 9.0 / 16.0).clamp(240.0, if narrow { 300.0 } else { 520.0 });
        let trailer_count = media_items
            .iter()
            .filter(|i| matches!(i, DetailMediaItem::Trailer(_)))
            .count();
        let shot_count = media_items.len().saturating_sub(trailer_count);

        let mut card = div().flex().flex_col().w_full().gap(SPACE_4).child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap(SPACE_2)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(SPACE_2)
                        .child(section_title(theme, "Trailers and screenshots"))
                        .when(trailer_count > 0 || shot_count > 0, |d| {
                            d.child(pill(
                                format!("{trailer_count} trailers · {shot_count} screenshots"),
                                theme.text_muted,
                                theme.extreme_bg,
                            ))
                        }),
                )
                .child(
                    btn_compact(
                        "details-yt-search",
                        theme,
                        "YouTube search",
                        Some(Icon::External),
                        false,
                    )
                    .on_click(cx.listener(move |_, _, _, cx| {
                        let url = fallback_search.clone();
                        cx.open_url(&url);
                    })),
                ),
        );

        if media_items.is_empty() {
            let gid_art = game.id.clone();
            let message = if self.settings.offline {
                "Offline mode is enabled. Disable offline mode in Settings to stream trailers and store screenshots."
            } else if media_loading {
                "Loading trailers and screenshots from storefront…"
            } else {
                "No storefront trailers or screenshots found for this title."
            };
            card = card.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(SPACE_2)
                    .p(SPACE_3)
                    .rounded(RADIUS_MD)
                    .bg(theme.extreme_bg)
                    .border_1()
                    .border_color(theme.border_subtle)
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(theme.text_muted)
                            .child(message),
                    )
                    .when(!self.settings.offline && !media_loading, |d| {
                        d.child(
                            div().flex().flex_row().gap(SPACE_2).child(
                                btn_compact(
                                    "details-fetch-missing-art",
                                    theme,
                                    "Fetch metadata & artwork",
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
                        d.child(img(render_img).size_full().object_fit(ObjectFit::Contain))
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
                                    "Buffering trailer…"
                                } else if is_paused {
                                    "Paused — click to resume"
                                } else if is_ended {
                                    "Replay trailer"
                                } else if has_error {
                                    "Inline codec unavailable — open theater window"
                                } else if video_url.is_some() {
                                    "Play trailer inline"
                                } else if has_youtube {
                                    "Play YouTube trailer in theater window"
                                } else {
                                    "Open trailer in browser"
                                };
                                d.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .size(px(64.0))
                                        .rounded(px(32.0))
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
                                                    .child(if muted { "Unmute" } else { "Mute" }),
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
                                                    .child("Theater"),
                                            )
                                            .child(
                                                div()
                                                    .id("stage-trailer-ext")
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
                                                    .child("Browser"),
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
                                    .items_center()
                                    .gap(SPACE_1)
                                    .when(
                                        video_url_theater.is_some() || yt_theater.is_some(),
                                        |d| {
                                            d.child(
                                                div()
                                                    .id("stage-trailer-theater")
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
                                                    .child("Pop-out theater"),
                                            )
                                        },
                                    )
                                    .child(
                                        div()
                                            .id("stage-trailer-ext")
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
                                            .child("Open in browser"),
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
                            div()
                                .absolute()
                                .inset_0()
                                .opacity(0.22)
                                .child(img(bg_img).size_full().object_fit(ObjectFit::Cover)),
                        )
                    })
                    .child(if let Some(render_img) = stage_img {
                        div()
                            .relative()
                            .size_full()
                            .child(img(render_img).size_full().object_fit(ObjectFit::Contain))
                            .into_any_element()
                    } else {
                        div()
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(TEXT_SM)
                            .text_color(theme.cinema_muted)
                            .child("Loading screenshot…")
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
                            .child("Click to expand (←/→)"),
                    )
            }
        };

        // Single-row horizontally scrollable filmstrip with left/right quick step buttons.
        let mut filmstrip_items = div().flex().flex_row().flex_shrink_0().gap(SPACE_2);
        for (idx, item) in media_items.iter().enumerate() {
            let selected = idx == active_idx;
            let (thumb_url, is_trailer) = match item {
                DetailMediaItem::Trailer(t) => (t.thumbnail_url.as_str(), true),
                DetailMediaItem::Screenshot { shot, .. } => (shot.thumbnail_url.as_str(), false),
            };
            let thumb_img = self.remote_media_image("thumb", thumb_url, 320, 180);

            filmstrip_items = filmstrip_items.child(
                div()
                    .id(("media-thumb", idx))
                    .relative()
                    .flex_shrink_0()
                    .w(px(136.0))
                    .h(px(76.0))
                    .rounded(RADIUS_SM)
                    .overflow_hidden()
                    .bg(theme.cinema_bg)
                    .border_2()
                    .border_color(if selected {
                        theme.accent
                    } else {
                        theme.border_subtle
                    })
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.detail_media_index != idx {
                            this.stop_inline_video(None);
                        }
                        this.detail_media_index = idx;
                        cx.notify();
                    }))
                    .child(if let Some(img_arc) = thumb_img {
                        img(img_arc)
                            .size_full()
                            .object_fit(ObjectFit::Contain)
                            .into_any_element()
                    } else {
                        div()
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(TEXT_XS)
                            .text_color(theme.cinema_muted)
                            .child(if is_trailer { "Trailer" } else { "Shot" })
                            .into_any_element()
                    })
                    .when(is_trailer, |d| {
                        d.child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(rgba_u8(0, 0, 0, 72))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .size(px(28.0))
                                        .rounded(px(14.0))
                                        .bg(rgba_u8(12, 16, 22, 215))
                                        .border_1()
                                        .border_color(rgba_u8(255, 255, 255, 96))
                                        .child(icon_svg(Icon::Play, 12.0, theme.cinema_text)),
                                ),
                        )
                        .child(
                            div()
                                .absolute()
                                .top(px(4.0))
                                .left(px(4.0))
                                .px(px(5.0))
                                .py(px(1.0))
                                .rounded(px(3.0))
                                .bg(theme.accent)
                                .text_size(px(9.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme.accent_contrast)
                                .child("TRAILER"),
                        )
                    }),
            );
        }

        let prev_media = active_idx.checked_sub(1);
        let next_media = (active_idx + 1 < media_items.len()).then_some(active_idx + 1);
        let filmstrip_row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(SPACE_2)
            .w_full()
            .when(media_items.len() > 1, |d| {
                d.child(
                    btn_icon("media-prev-btn", theme, Icon::Back, 30.0, false)
                        .when(prev_media.is_none(), |b| b.opacity(0.35))
                        .when_some(prev_media, |b, i| {
                            b.on_click(cx.listener(move |this, _, _, cx| {
                                this.stop_inline_video(None);
                                this.detail_media_index = i;
                                cx.notify();
                            }))
                        }),
                )
            })
            .child(
                div()
                    .id("media-filmstrip-scroll")
                    .track_scroll(&self.filmstrip_scroll_handle)
                    .flex_1()
                    .min_w_0()
                    .overflow_x_scroll()
                    .pb(px(4.0))
                    .child(filmstrip_items),
            )
            .when(media_items.len() > 1, |d| {
                d.child(
                    btn_icon("media-next-btn", theme, Icon::Forward, 30.0, false)
                        .when(next_media.is_none(), |b| b.opacity(0.35))
                        .when_some(next_media, |b, i| {
                            b.on_click(cx.listener(move |this, _, _, cx| {
                                this.stop_inline_video(None);
                                this.detail_media_index = i;
                                cx.notify();
                            }))
                        }),
                )
            });

        card.child(stage).child(filmstrip_row)
    }
}
