mod hero;
mod media;
mod modals;
mod sidebar;

use crate::{
    ui::{
        BohcaApp,
        ambience::AmbientColors,
        assets::Icon,
        components::{btn_compact, btn_primary_md, btn_standard, icon_svg, surface_card},
        state::Surface,
        theme::{
            RADIUS_MD, RADIUS_SM, SIDEBAR_WIDTH_COLLAPSED, SIDEBAR_WIDTH_EXPANDED, SPACE_1,
            SPACE_2, SPACE_3, SPACE_4, SPACE_5, SPACE_6, TEXT_LG, TEXT_SM, TEXT_XS, ThemeTokens,
            rgba_u8,
        },
    },
    worker::Command,
};
use bohca_core::{
    ArtworkKind, CatalogRecord, CompletionStyle, Game, LaunchAvailability, LaunchProfile, Source,
    ThemePalette,
};
use bohca_metadata::{GameMediaBundle, GameScreenshot, GameTrailer};
use gpui::{
    Context, FontWeight, ObjectFit, RenderImage, SharedString, Window, div, img,
    linear_color_stop, linear_gradient, prelude::*, px, relative,
};
use std::{path::PathBuf, sync::Arc};

#[derive(Clone)]
pub(super) enum DetailMediaItem {
    Trailer(GameTrailer),
    Screenshot {
        ss_index: usize,
        shot: GameScreenshot,
    },
}

pub(super) fn fnv1a_64(text: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

pub(super) fn format_compact_count(count: u64) -> String {
    if count >= 1_000_000 {
        format!("{:.1}M", count as f64 / 1_000_000.0)
    } else if count >= 1_000 {
        format!("{:.1}K", count as f64 / 1_000.0)
    } else {
        count.to_string()
    }
}

pub(super) fn format_duration(seconds: f64) -> String {
    let secs = seconds.max(0.0).round() as u64;
    format!("{}:{:02}", secs / 60, secs % 60)
}

pub(super) fn youtube_id_from_metadata(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let candidate = if let Some((_, rest)) = trimmed.split_once("v=") {
        rest.split(['&', '#', '/']).next()?
    } else if let Some((_, rest)) = trimmed.split_once("youtu.be/") {
        rest.split(['?', '#', '/']).next()?
    } else {
        return None;
    };
    if candidate.len() == 11
        && candidate
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        Some(candidate.to_owned())
    } else {
        None
    }
}

impl BohcaApp {
    pub(super) fn can_launch(&self, game: &Game, profile: &LaunchProfile) -> bool {
        game.launchable(profile)
            && self.data.launch_states.get(&profile.id) == Some(&LaunchAvailability::Ready)
    }

    pub(super) fn preferred_profile<'a>(&self, game: &'a Game) -> Option<&'a LaunchProfile> {
        game.profiles
            .iter()
            .find(|p| p.preferred)
            .or_else(|| game.profiles.first())
    }

    pub(super) fn preferred_ready(&self, game: &Game) -> bool {
        self.preferred_profile(game)
            .is_some_and(|p| self.can_launch(game, p))
    }

    pub(super) fn toggle_favorite(&mut self, id: &str, was_favorite: bool) {
        if let Some(g) = self.data.games.iter_mut().find(|g| g.id == id) {
            g.favorite = !was_favorite;
        }
        if let Some(m) = self.card_meta.iter_mut().find(|m| m.id == id) {
            m.favorite = !was_favorite;
        }
        self.refresh_summary();
        self.send(Command::Favorite {
            game: id.into(),
            value: !was_favorite,
        });
    }

    pub(super) fn usability(&self, game: &Game) -> String {
        if let Some(profile) = self.preferred_profile(game) {
            if let Some(state) = self.data.launch_states.get(&profile.id) {
                if *state == LaunchAvailability::Ready
                    || game.installed()
                    || matches!(
                        state,
                        LaunchAvailability::MissingExecutable
                            | LaunchAvailability::MissingWorkingDirectory
                            | LaunchAvailability::ClientUnavailable
                    )
                {
                    return state.label().into();
                }
            } else {
                return "Checking launch target…".into();
            }
        }
        if !game.installed() && game.records.iter().any(|r| r.active_owned) {
            "Not installed".into()
        } else {
            game_state_line(game).into()
        }
    }

    pub(super) fn detail_asset(&mut self, game: &Game, kind: ArtworkKind) -> Option<Arc<RenderImage>> {
        let asset = game.assets.iter().find(|a| a.kind == kind)?;
        self.images
            .get_or_request(Some(&asset.path), &self.worker.thumbnails, 0)
            .or_else(|| self.images.get_cached(&asset.thumbnail))
    }

    pub(super) fn remote_media_image(
        &mut self,
        tag: &str,
        url: &str,
        max_w: u32,
        max_h: u32,
    ) -> Option<Arc<RenderImage>> {
        if url.trim().is_empty() {
            return None;
        }
        let key = PathBuf::from(format!("detail-media-{tag}-{:016x}", fnv1a_64(url)));
        if let Some(img_arc) = self.images.get_cached(&key) {
            return Some(img_arc);
        }
        if !self.settings.offline
            && self.images.pending.len() < 32
            && !self.images.pending.contains(&key)
            && !self.images.failed.contains(&key)
            && self
                .worker
                .sender
                .try_send(Command::PreviewSized {
                    key: key.clone(),
                    url: url.to_owned(),
                    max_w,
                    max_h,
                })
                .is_ok()
        {
            self.images.pending.insert(key);
        }
        None
    }

    pub(super) fn resolve_game_ambience(
        &self,
        game: &Game,
        media: Option<&GameMediaBundle>,
    ) -> Option<AmbientColors> {
        let asset_color = |kind: ArtworkKind| -> Option<AmbientColors> {
            let asset = game.assets.iter().find(|a| a.kind == kind)?;
            self.images
                .get_ambient(&asset.path)
                .or_else(|| self.images.get_ambient(&asset.thumbnail))
        };

        let remote_color = |tag: &str, url: &str| -> Option<AmbientColors> {
            let key = PathBuf::from(format!("detail-media-{tag}-{:016x}", fnv1a_64(url)));
            self.images.get_ambient(&key)
        };

        let hero_remote = media
            .and_then(|m| m.header_image.as_deref())
            .and_then(|u| remote_color("hero", u));
        let ss_remote = media
            .and_then(|m| m.screenshots.first())
            .and_then(|s| remote_color("hero-ss", &s.full_url).or_else(|| remote_color("stage-ss", &s.full_url)));

        let bg_source = asset_color(ArtworkKind::Hero)
            .or_else(|| asset_color(ArtworkKind::Grid))
            .or(hero_remote)
            .or(ss_remote)
            .or_else(|| asset_color(ArtworkKind::Logo))?;

        // Logos often carry the sharpest brand accent color for Play CTA & active rings.
        let accent_source = asset_color(ArtworkKind::Logo)
            .or_else(|| asset_color(ArtworkKind::Grid))
            .or_else(|| asset_color(ArtworkKind::Hero))
            .unwrap_or(bg_source);

        Some(AmbientColors {
            dominant: bg_source.dominant,
            accent: accent_source.accent,
        })
    }

    pub(super) fn collect_media_items(
        game: &Game,
        media: Option<&GameMediaBundle>,
    ) -> Vec<DetailMediaItem> {
        let mut items = Vec::new();
        if let Some(bundle) = media {
            for trailer in &bundle.trailers {
                items.push(DetailMediaItem::Trailer(trailer.clone()));
            }
            for (ss_index, shot) in bundle.screenshots.iter().enumerate() {
                items.push(DetailMediaItem::Screenshot {
                    ss_index,
                    shot: shot.clone(),
                });
            }
        }
        if !items
            .iter()
            .any(|i| matches!(i, DetailMediaItem::Trailer(_)))
            && let Some(raw_url) = game.metadata.get("trailer_url")
            && let Some(yt_id) = youtube_id_from_metadata(raw_url)
        {
            items.insert(
                0,
                DetailMediaItem::Trailer(GameTrailer {
                    name: "Official Trailer (YouTube)".into(),
                    thumbnail_url: format!("https://i.ytimg.com/vi/{yt_id}/hqdefault.jpg"),
                    video_url: None,
                    web_url: format!("https://www.youtube.com/watch?v={yt_id}"),
                    youtube_id: Some(yt_id),
                }),
            );
        }
        items
    }

    pub(super) fn render_details(
        &mut self,
        base_theme: &ThemeTokens,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let Some(game) = self
            .selected
            .as_ref()
            .and_then(|id| self.data.games.iter().find(|g| &g.id == id))
            .cloned()
        else {
            self.stop_inline_video(Some(window));
            return div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    btn_standard(
                        "details-empty-back",
                        base_theme,
                        "Back to Library",
                        Some(Icon::Back),
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.close_game_details(cx);
                    })),
                )
                .into_any_element();
        };

        self.request_game_media(&game);
        self.poll_inline_video(Some(window));

        // Pause inline video automatically while a modal/lightbox is covering it.
        if self.has_open_modal()
            && let Some(player) = self.inline_video.as_ref()
            && player.snapshot().state == bohca_platform_windows::InlineVideoState::Playing
        {
            player.pause();
        }

        let media = self.game_media.get(&game.id).cloned();
        let media_loading = self.game_media_loading.contains(&game.id);
        let media_items = Self::collect_media_items(&game, media.as_ref());

        // Derive per-game ambient theme from Hero/Cover/Logo colors while keeping WCAG AA contrast.
        let ambient_colors = self.resolve_game_ambience(&game, media.as_ref());
        let ambient_intensity = self.settings.game_ambience.intensity();
        let oled_dark = base_theme.dark && self.settings.theme_palette == ThemePalette::OledBlack;
        let ambient_theme = match ambient_colors {
            Some(colors) if ambient_intensity > 0.0 => base_theme.with_game_ambience(
                colors.dominant,
                colors.accent,
                ambient_intensity,
                oled_dark,
            ),
            _ => *base_theme,
        };
        let theme = &ambient_theme;

        let pos = self
            .filtered
            .iter()
            .position(|&i| self.data.games.get(i).is_some_and(|g| g.id == game.id));
        let previous = pos
            .and_then(|p| p.checked_sub(1))
            .and_then(|p| self.filtered.get(p))
            .and_then(|&i| self.data.games.get(i))
            .map(|g| g.id.clone());
        let next = pos
            .and_then(|p| self.filtered.get(p + 1))
            .and_then(|&i| self.data.games.get(i))
            .map(|g| g.id.clone());

        let viewport_w: f32 = window.viewport_size().width.into();
        let sidebar_w = if self.settings.sidebar_collapsed {
            SIDEBAR_WIDTH_COLLAPSED
        } else {
            SIDEBAR_WIDTH_EXPANDED
        };
        let content_w = (viewport_w - sidebar_w - 48.0).max(320.0);
        let narrow = content_w < 820.0;
        let two_column = content_w >= 860.0;
        let reading_w = if two_column {
            (content_w - 24.0) * 0.64
        } else {
            content_w
        };

        let pos_label = pos
            .map(|idx| format!("{} / {}", idx + 1, self.filtered.len()))
            .unwrap_or_default();

        let nav_bg = theme.cinema_bg.opacity(0.68);
        let nav_hover = theme.cinema_bg.opacity(0.92);
        let nav_border = rgba_u8(255, 255, 255, 38);

        let floating_nav = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .child(
                div()
                    .id("details-back")
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .h(px(32.0))
                    .px(SPACE_3)
                    .rounded(RADIUS_MD)
                    .bg(nav_bg)
                    .border_1()
                    .border_color(nav_border)
                    .text_size(TEXT_SM)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.cinema_text)
                    .cursor_pointer()
                    .hover(move |s| s.bg(nav_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.close_game_details(cx);
                    }))
                    .child(icon_svg(Icon::Back, 14.0, theme.cinema_text))
                    .child("Library"),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_2)
                    .when(!pos_label.is_empty(), |d| {
                        d.child(
                            div()
                                .px(px(10.0))
                                .py(px(5.0))
                                .rounded(RADIUS_MD)
                                .bg(nav_bg)
                                .border_1()
                                .border_color(rgba_u8(255, 255, 255, 26))
                                .text_size(TEXT_SM)
                                .text_color(theme.cinema_muted)
                                .child(pos_label),
                        )
                    })
                    .child(
                        div()
                            .id("details-prev")
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(32.0))
                            .rounded(RADIUS_MD)
                            .bg(nav_bg)
                            .border_1()
                            .border_color(nav_border)
                            .when(previous.is_none(), |d| d.opacity(0.4))
                            .when(previous.is_some(), |d| {
                                d.cursor_pointer().hover(move |s| s.bg(nav_hover))
                            })
                            .when_some(previous, |btn, id| {
                                btn.on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_game_details(id.clone(), cx);
                                }))
                            })
                            .child(icon_svg(Icon::Back, 14.0, theme.cinema_text)),
                    )
                    .child(
                        div()
                            .id("details-next")
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(32.0))
                            .rounded(RADIUS_MD)
                            .bg(nav_bg)
                            .border_1()
                            .border_color(nav_border)
                            .when(next.is_none(), |d| d.opacity(0.4))
                            .when(next.is_some(), |d| {
                                d.cursor_pointer().hover(move |s| s.bg(nav_hover))
                            })
                            .when_some(next, |btn, id| {
                                btn.on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_game_details(id.clone(), cx);
                                }))
                            })
                            .child(icon_svg(Icon::Forward, 14.0, theme.cinema_text)),
                    ),
            );

        let hero = self.render_cinematic_hero(
            &game,
            media.as_ref(),
            &media_items,
            ambient_colors,
            theme,
            narrow,
            floating_nav,
            cx,
        );
        let reading = self.render_details_reading(
            &game,
            media.as_ref(),
            media_loading,
            &media_items,
            theme,
            reading_w,
            narrow,
            cx,
        );
        let secondary = self.render_details_secondary(&game, media.as_ref(), theme, cx);

        let body = if two_column {
            div()
                .flex()
                .flex_row()
                .items_start()
                .w_full()
                .gap(SPACE_6)
                .child(div().w(relative(0.64)).min_w_0().child(reading))
                .child(div().w(relative(0.36)).min_w_0().child(secondary))
        } else {
            div()
                .flex()
                .flex_col()
                .w_full()
                .gap(SPACE_4)
                .child(reading)
                .child(secondary)
        };

        // Sticky mini action bar appears cleanly once scrolled past the hero.
        let scroll_y: f32 = self.details_scroll_handle.offset().y.into();
        let show_sticky = scroll_y < -280.0;
        let sticky_bar = show_sticky.then(|| {
            let mini_cover = self
                .detail_asset(&game, ArtworkKind::Grid)
                .or_else(|| {
                    game.thumbnail
                        .as_deref()
                        .and_then(|p| self.images.get_cached(p))
                });
            let gid_play = game.id.clone();
            let gid_fav = game.id.clone();
            let was_fav = game.favorite;
            let ready = self.preferred_ready(&game);

            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(54.0))
                .px(SPACE_5)
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(SPACE_3)
                .bg(theme.cinema_bg.opacity(0.92))
                .border_b_1()
                .border_color(theme.border)
                .shadow_md()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(SPACE_3)
                        .min_w_0()
                        .child(
                            div()
                                .id("sticky-back")
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(30.0))
                                .rounded(RADIUS_SM)
                                .bg(rgba_u8(255, 255, 255, 18))
                                .cursor_pointer()
                                .hover(|s| s.bg(rgba_u8(255, 255, 255, 36)))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.close_game_details(cx);
                                }))
                                .child(icon_svg(Icon::Back, 14.0, theme.cinema_text)),
                        )
                        .when_some(mini_cover, |d, cover| {
                            d.child(
                                div()
                                    .w(px(26.0))
                                    .h(px(38.0))
                                    .rounded(px(4.0))
                                    .overflow_hidden()
                                    .flex_shrink_0()
                                    .child(img(cover).size_full().object_fit(ObjectFit::Cover)),
                            )
                        })
                        .child(
                            div()
                                .text_size(px(15.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme.cinema_text)
                                .truncate()
                                .child(game.title.clone()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(SPACE_2)
                        .flex_shrink_0()
                        .child(
                            div()
                                .id("sticky-top")
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(30.0))
                                .rounded(RADIUS_SM)
                                .bg(rgba_u8(255, 255, 255, 16))
                                .cursor_pointer()
                                .hover(|s| s.bg(rgba_u8(255, 255, 255, 32)))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.details_scroll_handle
                                        .set_offset(gpui::point(px(0.0), px(0.0)));
                                    cx.notify();
                                }))
                                .child(icon_svg(Icon::ArrowUp, 14.0, theme.cinema_text)),
                        )
                        .child(
                            div()
                                .id("sticky-fav")
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(30.0))
                                .rounded(RADIUS_SM)
                                .bg(rgba_u8(255, 255, 255, 16))
                                .cursor_pointer()
                                .hover(|s| s.bg(rgba_u8(255, 255, 255, 32)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.toggle_favorite(&gid_fav, was_fav);
                                    cx.notify();
                                }))
                                .child(icon_svg(
                                    if was_fav {
                                        Icon::HeartFilled
                                    } else {
                                        Icon::Heart
                                    },
                                    14.0,
                                    if was_fav {
                                        theme.heart_pink
                                    } else {
                                        theme.cinema_text
                                    },
                                )),
                        )
                        .when(ready, |d| {
                            d.child(
                                btn_primary_md("sticky-play", theme, "Play", Some(Icon::Play))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.launch_game(&gid_play);
                                        cx.notify();
                                    })),
                            )
                        }),
                )
        });

        // Subtle ambient wash bleeding softly from the hero edge across the whole page body.
        let top_wash = theme.accent.opacity(if theme.dark {
            0.10 * ambient_intensity
        } else {
            0.07 * ambient_intensity
        });

        div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .bg(theme.panel_fill)
            .child(
                div()
                    .id("details-scroll")
                    .track_scroll(&self.details_scroll_handle)
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .relative()
                            .flex()
                            .flex_col()
                            .flex_shrink_0()
                            .w_full()
                            .child(hero)
                            .child(
                                div()
                                    .relative()
                                    .w_full()
                                    .px(SPACE_5)
                                    .pt(SPACE_4)
                                    .pb(SPACE_6)
                                    .child(
                                        div()
                                            .absolute()
                                            .top_0()
                                            .left_0()
                                            .right_0()
                                            .h(px(280.0))
                                            .bg(linear_gradient(
                                                180.0,
                                                linear_color_stop(top_wash, 0.0),
                                                linear_color_stop(
                                                    theme.panel_fill.opacity(0.0),
                                                    1.0,
                                                ),
                                            )),
                                    )
                                    .child(div().relative().w_full().child(body)),
                            ),
                    ),
            )
            .when_some(sticky_bar, |d, bar| d.child(bar))
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_details_reading(
        &mut self,
        game: &Game,
        media: Option<&GameMediaBundle>,
        media_loading: bool,
        media_items: &[DetailMediaItem],
        theme: &ThemeTokens,
        reading_w: f32,
        narrow: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let mut col = div().flex().flex_col().w_full().gap(SPACE_4);

        // 1. Trailers & Screenshots Showcase
        col = col.child(self.render_media_showcase(
            game,
            media_loading,
            media_items,
            theme,
            reading_w,
            narrow,
            cx,
        ));

        // 2. About this game Card (collapsible for long storefront descriptions)
        let gid_info = game.id.clone();
        let short_desc = media.and_then(|m| m.short_description.as_ref());
        let mut desc_card = surface_card(theme).gap(SPACE_3).child(
            div()
                .text_size(TEXT_LG)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text)
                .child("About this game"),
        );
        if let Some(lead) = short_desc
            && lead.trim() != game.description.trim()
        {
            desc_card = desc_card.child(
                div()
                    .p(SPACE_3)
                    .rounded(RADIUS_MD)
                    .bg(theme.extreme_bg)
                    .border_1()
                    .border_color(theme.border_subtle)
                    .text_size(px(14.0))
                    .line_height(px(21.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.text)
                    .child(lead.clone()),
            );
        }
        if game.description.trim().is_empty() {
            if short_desc.is_none() {
                desc_card = desc_card
                    .child(
                        div()
                            .text_size(px(14.0))
                            .text_color(theme.text_muted)
                            .child("A description will appear when metadata is available."),
                    )
                    .child(
                        div().flex().child(
                            btn_standard(
                                "details-find-info",
                                theme,
                                "Find game information",
                                Some(Icon::Search),
                                false,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    if !this.settings.offline {
                                        this.send(Command::QueueMissing {
                                            games: vec![gid_info.clone()],
                                            kinds: vec![],
                                            information: true,
                                            hltb: false,
                                        });
                                    }
                                    cx.notify();
                                },
                            )),
                        ),
                    );
            }
        } else {
            const COLLAPSE_CHARS: usize = 680;
            let total_chars = game.description.chars().count();
            let can_collapse = total_chars > COLLAPSE_CHARS;
            let display_text = if can_collapse && !self.details_desc_expanded {
                let mut truncated: String = game.description.chars().take(COLLAPSE_CHARS).collect();
                if let Some(last_space) = truncated.rfind(' ') {
                    truncated.truncate(last_space);
                }
                truncated.push('…');
                truncated
            } else {
                game.description.clone()
            };
            desc_card = desc_card.child(
                div()
                    .text_size(px(14.0))
                    .line_height(px(22.0))
                    .text_color(theme.text)
                    .child(display_text),
            );
            if can_collapse {
                let expanded = self.details_desc_expanded;
                desc_card = desc_card.child(
                    div().flex().child(
                        btn_compact(
                            "details-desc-toggle",
                            theme,
                            if expanded {
                                "Show less"
                            } else {
                                "Show full description"
                            },
                            Some(if expanded {
                                Icon::ArrowUp
                            } else {
                                Icon::ArrowDown
                            }),
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.details_desc_expanded = !this.details_desc_expanded;
                            cx.notify();
                        })),
                    ),
                );
            }
        }

        if !game.tags.is_empty() {
            let mut tags_wrap = div().flex().flex_row().flex_wrap().gap(SPACE_2).pt(SPACE_1);
            for tag in &game.tags {
                let tag_clone = tag.clone();
                tags_wrap = tags_wrap.child(
                    btn_compact(
                        SharedString::from(format!("detail-tag-{tag}")),
                        theme,
                        tag.clone(),
                        None,
                        self.filters.tag == *tag,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.filters.tag = tag_clone.clone();
                        this.surface = Surface::Library;
                        this.refilter();
                        cx.notify();
                    })),
                );
            }
            desc_card = desc_card.child(tags_wrap);
        }
        col = col.child(desc_card);

        // 3. HowLongToBeat Card with subtle progress bar vs user's playtime
        let total_seconds = game.observed_seconds.max(
            game.records
                .iter()
                .filter_map(|r| r.imported_playtime_seconds)
                .sum(),
        );
        let played_hours = total_seconds as f64 / 3600.0;

        let mut hltb_grid = div().flex().flex_row().flex_wrap().gap(SPACE_2);
        for style in CompletionStyle::ALL {
            let entry = game.completion_times.iter().find(|t| t.style == style);
            let value_text = entry
                .map(|t| format!("{:.1} h", t.hours()))
                .unwrap_or_else(|| "—".into());
            let origin_text = entry
                .map(|t| t.origin_label().to_string())
                .unwrap_or_else(|| "Not fetched".into());
            let progress_opt = entry
                .filter(|t| t.hours() > 0.0 && played_hours > 0.0)
                .map(|t| {
                    let ratio = (played_hours / t.hours()).clamp(0.0, 1.0) as f32;
                    let pct = ((played_hours / t.hours()) * 100.0).round() as u32;
                    let label = if played_hours >= t.hours() {
                        format!("{}% · past avg", pct.min(999))
                    } else {
                        format!("{}% · {:.1} h left", pct, (t.hours() - played_hours).max(0.0))
                    };
                    (ratio, label)
                });

            hltb_grid = hltb_grid.child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(125.0))
                    .p(SPACE_3)
                    .gap(px(4.0))
                    .rounded(RADIUS_MD)
                    .bg(theme.extreme_bg)
                    .border_1()
                    .border_color(theme.border_subtle)
                    .child(
                        div()
                            .text_size(TEXT_XS)
                            .text_color(theme.text_muted)
                            .child(style.label()),
                    )
                    .child(
                        div()
                            .text_size(px(18.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if entry.is_some() {
                                theme.text
                            } else {
                                theme.text_muted
                            })
                            .child(value_text),
                    )
                    .when_some(progress_opt, |d, (ratio, label)| {
                        d.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(3.0))
                                .pt(px(2.0))
                                .child(
                                    div()
                                        .w_full()
                                        .h(px(4.0))
                                        .rounded(px(2.0))
                                        .overflow_hidden()
                                        .bg(theme.border_subtle)
                                        .child(
                                            div()
                                                .h_full()
                                                .w(relative(ratio))
                                                .rounded(px(2.0))
                                                .bg(theme.accent),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(theme.accent_text)
                                        .child(label),
                                ),
                        )
                    })
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(theme.text_muted)
                            .child(origin_text),
                    ),
            );
        }

        let gid_hltb_check = game.id.clone();
        let gid_hltb_search = game.id.clone();
        let gtitle_hltb = game.title.clone();
        let hltb_card = surface_card(theme)
            .gap(SPACE_3)
            .child(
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
                            .flex_col()
                            .child(
                                div()
                                    .text_size(TEXT_LG)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text)
                                    .child("HowLongToBeat"),
                            )
                            .child(
                                div()
                                    .text_size(TEXT_SM)
                                    .text_color(theme.text_muted)
                                    .child("Community completion estimates vs. your playtime"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(SPACE_2)
                            .child(
                                btn_compact("hltb-check", theme, "Check now", None, false)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if !this.settings.offline {
                                            this.send(Command::QueueMissing {
                                                games: vec![gid_hltb_check.clone()],
                                                kinds: vec![],
                                                information: false,
                                                hltb: true,
                                            });
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                btn_compact("hltb-change", theme, "Change match", None, false)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.open_hltb_dialog(
                                            gid_hltb_search.clone(),
                                            gtitle_hltb.clone(),
                                            cx,
                                        );
                                    })),
                            ),
                    ),
            )
            .child(hltb_grid);
        col = col.child(hltb_card);

        // 4. PC System Requirements (when provided by store data)
        if let Some(bundle) = media
            && (bundle.pc_min_requirements.is_some() || bundle.pc_rec_requirements.is_some())
        {
            let mut req_row = div()
                .flex()
                .when(narrow, |d| d.flex_col())
                .when(!narrow, |d| d.flex_row())
                .gap(SPACE_3)
                .w_full();
            if let Some(min_req) = &bundle.pc_min_requirements {
                req_row = req_row.child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(SPACE_1)
                        .p(SPACE_3)
                        .rounded(RADIUS_MD)
                        .bg(theme.extreme_bg)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .child(
                            div()
                                .text_size(TEXT_SM)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                .child("Minimum"),
                        )
                        .child(
                            div()
                                .text_size(px(12.5))
                                .line_height(px(18.0))
                                .text_color(theme.text_muted)
                                .child(min_req.clone()),
                        ),
                );
            }
            if let Some(rec_req) = &bundle.pc_rec_requirements {
                req_row = req_row.child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(SPACE_1)
                        .p(SPACE_3)
                        .rounded(RADIUS_MD)
                        .bg(theme.extreme_bg)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .child(
                            div()
                                .text_size(TEXT_SM)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.accent_text)
                                .child("Recommended"),
                        )
                        .child(
                            div()
                                .text_size(px(12.5))
                                .line_height(px(18.0))
                                .text_color(theme.text_muted)
                                .child(rec_req.clone()),
                        ),
                );
            }
            col = col.child(
                surface_card(theme)
                    .gap(SPACE_3)
                    .child(
                        div()
                            .text_size(TEXT_LG)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child("PC System Requirements"),
                    )
                    .child(req_row),
            );
        }

        col
    }
}

pub(super) fn game_state_line(game: &Game) -> &'static str {
    if game.installed() {
        if game.has_launch_profile() {
            "Installed and launchable"
        } else {
            "Installed, launch target needs repair"
        }
    } else if game.records.iter().any(|r| r.active_owned) {
        "Owned but not installed"
    } else if game.records.iter().any(|r| r.subscription) {
        "Subscription access"
    } else if game.records.iter().any(|r| r.owned) {
        "Historical ownership observation only"
    } else {
        "Not installed"
    }
}

pub(super) fn install_supported(record: &CatalogRecord) -> bool {
    !record.source_id.is_empty()
        && matches!(
            record.source,
            Source::Steam
                | Source::Epic
                | Source::Ubisoft
                | Source::Ea
                | Source::Xbox
                | Source::Rockstar
        )
}

pub(super) fn open_store_action(record: &CatalogRecord) -> Option<String> {
    matches!(
        record.source,
        Source::Steam
            | Source::Epic
            | Source::Gog
            | Source::Ubisoft
            | Source::BattleNet
            | Source::Itch
    )
    .then(|| format!("Open {} store", record.source.name()))
}

pub(super) fn encode_query(value: &str) -> String {
    let mut out = String::new();
    for byte in value.as_bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(byte) {
            out.push(*byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub(super) fn provenance(game: &Game, source: Source) -> String {
    let records: Vec<_> = game.records.iter().filter(|r| r.source == source).collect();
    let cached = records.iter().any(|r| {
        r.observations
            .iter()
            .any(|o| matches!(o.origin.as_str(), "cached" | "manual"))
    }) && !records.iter().any(|r| {
        r.observations
            .iter()
            .any(|o| matches!(o.origin.as_str(), "native" | "provider"))
    });
    let state = if records.iter().any(|r| r.installed) {
        "Installed"
    } else if cached {
        "Cached / historical"
    } else if records.iter().any(|r| r.active_owned) && records.iter().any(|r| r.subscription) {
        "Owned + subscription"
    } else if records.iter().any(|r| r.active_owned) {
        "Owned"
    } else if records.iter().any(|r| r.subscription) {
        "Subscription"
    } else if records
        .iter()
        .any(|r| r.owned || !r.observations.is_empty())
    {
        "Historical"
    } else {
        "Unknown"
    };
    format!("{} · {state}", source.name())
}
