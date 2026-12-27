use super::{DetailMediaItem, format_compact_count, install_supported, open_store_action, provenance};
use crate::{
    ui::{
        BohcaApp,
        ambience::AmbientColors,
        assets::Icon,
        components::{btn_primary, btn_standard, icon_svg, provider_mark},
        state::format_relative_time,
        theme::{
            RADIUS_MD, SPACE_1, SPACE_2, SPACE_3, SPACE_5, SPACE_6, TEXT_BASE, TEXT_LG, TEXT_SM,
            TEXT_XS, ThemeTokens, rgb_u8, rgba_u8,
        },
    },
    worker::Command,
};
use bohca_core::{ArtworkKind, Game, Source};
use bohca_metadata::GameMediaBundle;
use gpui::{
    Context, FontWeight, ObjectFit, SharedString, div, img, linear_color_stop, linear_gradient,
    prelude::*, px,
};
use std::collections::HashSet;

impl BohcaApp {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_cinematic_hero(
        &mut self,
        game: &Game,
        media: Option<&GameMediaBundle>,
        media_items: &[DetailMediaItem],
        ambient: Option<AmbientColors>,
        theme: &ThemeTokens,
        narrow: bool,
        floating_nav: gpui::Div,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let header_url = media.and_then(|m| m.header_image.clone());
        let first_ss_url = media
            .and_then(|m| m.screenshots.first())
            .map(|s| s.full_url.clone());

        let hero_img = self
            .detail_asset(game, ArtworkKind::Hero)
            .or_else(|| {
                header_url
                    .as_deref()
                    .and_then(|u| self.remote_media_image("hero", u, 1280, 720))
            })
            .or_else(|| {
                first_ss_url
                    .as_deref()
                    .and_then(|u| self.remote_media_image("hero-ss", u, 1280, 720))
            });

        let mut cover_is_landscape = false;
        let cover_img = self
            .detail_asset(game, ArtworkKind::Grid)
            .or_else(|| {
                game.thumbnail
                    .as_deref()
                    .and_then(|p| self.images.get_cached(p))
            })
            .or_else(|| {
                let img_opt = header_url
                    .as_deref()
                    .and_then(|u| self.remote_media_image("cover", u, 640, 360));
                if img_opt.is_some() {
                    cover_is_landscape = true;
                }
                img_opt
            });

        // Show artwork logo whenever available (no arbitrary title-length cutoff).
        let logo_img = self.detail_asset(game, ArtworkKind::Logo);

        let (cover_w, cover_h) = if cover_is_landscape {
            if narrow {
                (220.0_f32, 124.0_f32)
            } else {
                (276.0_f32, 155.0_f32)
            }
        } else if narrow {
            (132.0_f32, 198.0_f32)
        } else {
            (184.0_f32, 276.0_f32)
        };

        let mut sources_seen = HashSet::new();
        let unique_sources: Vec<Source> = game
            .records
            .iter()
            .map(|r| r.source)
            .filter(|s| sources_seen.insert(*s))
            .collect();

        let total_seconds = game.observed_seconds.max(
            game.records
                .iter()
                .filter_map(|r| r.imported_playtime_seconds)
                .sum(),
        );
        let playtime_text = format!(
            "Playtime · {} h {} min",
            total_seconds / 3600,
            (total_seconds % 3600) / 60
        );
        let last_played_text = game
            .last_played
            .map(|ts| format!("Last played {}", format_relative_time(ts)))
            .unwrap_or_else(|| "Never played".into());

        let rel = game
            .metadata
            .get("release_date")
            .filter(|v| !v.trim().is_empty())
            .cloned()
            .or_else(|| media.and_then(|m| m.release_date.clone()));
        let dev = game
            .metadata
            .get("developers")
            .filter(|v| !v.trim().is_empty())
            .cloned()
            .or_else(|| {
                media
                    .filter(|m| !m.developers.is_empty())
                    .map(|m| m.developers.join(", "))
            });
        let genres_fact = game
            .metadata
            .get("genres")
            .filter(|v| !v.trim().is_empty())
            .cloned()
            .or_else(|| {
                media
                    .filter(|m| !m.genres.is_empty())
                    .map(|m| m.genres.join(", "))
            });
        let facts_line = [rel, dev, genres_fact]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("  ·  ");

        let metacritic_score = media.and_then(|m| m.metacritic_score).or_else(|| {
            game.metadata
                .get("rating")
                .and_then(|v| v.trim().parse::<u32>().ok())
                .filter(|&n| n > 0 && n <= 100)
        });
        let metacritic_url = media.and_then(|m| m.metacritic_url.clone());
        let recommendations = media.and_then(|m| m.recommendations).filter(|&c| c > 0);
        let first_trailer_idx = media_items
            .iter()
            .position(|item| matches!(item, DetailMediaItem::Trailer(_)));
        let first_trailer = first_trailer_idx.and_then(|idx| match &media_items[idx] {
            DetailMediaItem::Trailer(t) => Some((idx, t.clone())),
            _ => None,
        });

        let preferred_ready = self.preferred_ready(game);
        let usability = self.usability(game);
        let install_target = game
            .records
            .iter()
            .find(|r| !r.installed && install_supported(r))
            .cloned();
        let open_store_target = game
            .records
            .iter()
            .find(|r| open_store_action(r).is_some())
            .cloned();

        let game_id = game.id.clone();
        let fav_id = game.id.clone();
        let was_fav = game.favorite;

        let primary_cta = if preferred_ready {
            let gid = game_id.clone();
            btn_primary("hero-play", theme, "Play", Some(Icon::Play))
                .min_w(px(140.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.launch_game(&gid);
                    cx.notify();
                }))
                .into_any_element()
        } else if game.installed() {
            btn_primary("hero-repair", theme, "Repair launch", Some(Icon::Repair))
                .min_w(px(148.0))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.open_edit_game(cx);
                }))
                .into_any_element()
        } else if let Some(record) = install_target {
            let src = record.source;
            let src_id = record.source_id.clone();
            btn_primary(
                "hero-install",
                theme,
                format!("Install on {}", src.name()),
                Some(Icon::Download),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.send(Command::InstallGame {
                    source: src,
                    source_id: src_id.clone(),
                });
                cx.notify();
            }))
            .into_any_element()
        } else if let Some(record) = open_store_target {
            let src = record.source;
            btn_standard(
                "hero-open-store",
                theme,
                "Open store",
                Some(Icon::External),
                false,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.send(Command::OpenStore(src));
                cx.notify();
            }))
            .into_any_element()
        } else {
            btn_standard(
                "hero-edit-fallback",
                theme,
                "Configure launch",
                Some(Icon::Edit),
                false,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.open_edit_game(cx);
            }))
            .into_any_element()
        };

        let glass_bg = theme.cinema_bg.opacity(0.62);
        let glass_hover = theme.cinema_bg.opacity(0.88);
        let glass_border = rgba_u8(255, 255, 255, 34);

        let mut source_pills = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(SPACE_2);
        for source in unique_sources {
            let info_record_id = game
                .records
                .iter()
                .find(|r| r.source == source)
                .map(|r| r.id.clone());
            source_pills = source_pills.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(10.0))
                    .py(px(4.0))
                    .rounded(RADIUS_MD)
                    .bg(glass_bg)
                    .border_1()
                    .border_color(glass_border)
                    .child(provider_mark(source, 16.0, theme.cinema_muted))
                    .child(
                        div()
                            .text_size(TEXT_SM)
                            .text_color(theme.cinema_text)
                            .child(provenance(game, source)),
                    )
                    .when_some(info_record_id, |d, rec_id| {
                        d.child(
                            div()
                                .id(SharedString::from(format!("hero-info-{rec_id}")))
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(20.0))
                                .rounded(px(10.0))
                                .cursor_pointer()
                                .hover(|s| s.bg(rgba_u8(255, 255, 255, 36)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.copy_info = Some(rec_id.clone());
                                    cx.notify();
                                }))
                                .child(icon_svg(Icon::Info, 12.0, theme.cinema_muted)),
                        )
                    }),
            );
        }

        if let Some(score) = metacritic_score {
            let badge_bg = if score >= 75 {
                rgb_u8(22, 163, 74)
            } else if score >= 50 {
                rgb_u8(217, 119, 6)
            } else {
                rgb_u8(220, 38, 38)
            };
            let white = rgb_u8(255, 255, 255);
            let url_opt = metacritic_url;
            source_pills = source_pills.child(
                div()
                    .id("hero-metacritic")
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(9.0))
                    .py(px(3.0))
                    .rounded(RADIUS_MD)
                    .bg(glass_bg)
                    .border_1()
                    .border_color(glass_border)
                    .when_some(url_opt, |d, url| {
                        d.cursor_pointer()
                            .hover(move |s| s.bg(glass_hover))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.open_url(&url);
                            }))
                    })
                    .child(
                        div()
                            .px(px(6.0))
                            .py(px(1.0))
                            .rounded(px(4.0))
                            .bg(badge_bg)
                            .text_size(TEXT_SM)
                            .font_weight(FontWeight::BOLD)
                            .text_color(white)
                            .child(score.to_string()),
                    )
                    .child(
                        div()
                            .text_size(TEXT_XS)
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.cinema_text)
                            .child("Metacritic"),
                    ),
            );
        }

        if let Some(rec) = recommendations {
            source_pills = source_pills.child(
                div()
                    .px(px(10.0))
                    .py(px(4.0))
                    .rounded(RADIUS_MD)
                    .bg(glass_bg)
                    .border_1()
                    .border_color(rgba_u8(255, 255, 255, 24))
                    .text_size(TEXT_SM)
                    .text_color(theme.cinema_muted)
                    .child(format!("{} reviews", format_compact_count(rec))),
            );
        }

        let monogram: String = game
            .title
            .split_whitespace()
            .filter_map(|w| w.chars().next())
            .take(3)
            .collect::<String>()
            .to_uppercase();

        let cover_box = div()
            .w(px(cover_w))
            .h(px(cover_h))
            .flex_shrink_0()
            .rounded(RADIUS_MD)
            .overflow_hidden()
            .bg(theme.cinema_bg)
            .border_1()
            .border_color(theme.accent.opacity(0.45))
            .shadow_xl()
            .child(if let Some(cover) = cover_img {
                img(cover)
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .into_any_element()
            } else {
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(SPACE_2)
                    .child(icon_svg(Icon::Library, 36.0, theme.cinema_muted))
                    .when(!monogram.is_empty(), |d| {
                        d.child(
                            div()
                                .text_size(TEXT_LG)
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme.cinema_muted)
                                .child(monogram),
                        )
                    })
                    .into_any_element()
            });

        let identity_col = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(SPACE_3)
            .child(if let Some(logo) = logo_img {
                div()
                    .flex()
                    .items_end()
                    .max_w(px(if narrow { 300.0 } else { 440.0 }))
                    .max_h(px(if narrow { 74.0 } else { 98.0 }))
                    .child(
                        img(logo)
                            .max_w_full()
                            .max_h(px(if narrow { 74.0 } else { 98.0 }))
                            .object_fit(ObjectFit::Contain),
                    )
                    .into_any_element()
            } else {
                div()
                    .text_size(px(if narrow { 26.0 } else { 32.0 }))
                    .line_height(px(if narrow { 30.0 } else { 36.0 }))
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .text_color(theme.cinema_text)
                    .child(game.title.clone())
                    .into_any_element()
            })
            .when(!facts_line.is_empty(), |d| {
                d.child(
                    div()
                        .text_size(px(13.5))
                        .text_color(theme.cinema_muted)
                        .child(facts_line),
                )
            })
            .child(source_pills)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(SPACE_2)
                    .pt(SPACE_1)
                    .child(primary_cta)
                    .child(
                        div()
                            .id("hero-fav")
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(40.0))
                            .rounded(RADIUS_MD)
                            .bg(glass_bg)
                            .border_1()
                            .border_color(glass_border)
                            .cursor_pointer()
                            .hover(move |s| s.bg(glass_hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_favorite(&fav_id, was_fav);
                                cx.notify();
                            }))
                            .child(icon_svg(
                                if was_fav {
                                    Icon::HeartFilled
                                } else {
                                    Icon::Heart
                                },
                                18.0,
                                if was_fav {
                                    theme.heart_pink
                                } else {
                                    theme.cinema_text
                                },
                            )),
                    )
                    .when_some(first_trailer, |d, (t_idx, trailer)| {
                        let t_title = game.title.clone();
                        let t_video = trailer.video_url.clone();
                        let t_yt = trailer.youtube_id.clone();
                        let t_poster = trailer.thumbnail_url.clone();
                        let t_web = trailer.web_url.clone();
                        d.child(
                            div()
                                .id("hero-watch-trailer")
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .h(px(40.0))
                                .px(SPACE_3)
                                .rounded(RADIUS_MD)
                                .bg(glass_bg)
                                .border_1()
                                .border_color(glass_border)
                                .text_size(TEXT_BASE)
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.cinema_text)
                                .cursor_pointer()
                                .hover(move |s| s.bg(glass_hover))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.detail_media_index = t_idx;
                                    if let Some(url) = t_video.as_deref() {
                                        this.start_inline_video(url, false);
                                    } else if t_yt.is_some() {
                                        this.send(Command::OpenTrailer {
                                            title: t_title.clone(),
                                            video_url: None,
                                            youtube_id: t_yt.clone(),
                                            poster_url: Some(t_poster.clone()),
                                        });
                                    } else {
                                        cx.open_url(&t_web);
                                    }
                                    let _ = window;
                                    cx.notify();
                                }))
                                .child(icon_svg(Icon::Play, 14.0, theme.cinema_text))
                                .child("Trailer"),
                        )
                    })
                    .child(
                        div()
                            .id("hero-edit")
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .h(px(40.0))
                            .px(SPACE_3)
                            .rounded(RADIUS_MD)
                            .bg(glass_bg)
                            .border_1()
                            .border_color(glass_border)
                            .text_size(TEXT_BASE)
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.cinema_text)
                            .cursor_pointer()
                            .hover(move |s| s.bg(glass_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_edit_game(cx);
                            }))
                            .child(icon_svg(Icon::Edit, 14.0, theme.cinema_text))
                            .child("Edit game"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .flex_wrap()
                            .gap(SPACE_3)
                            .pl(SPACE_2)
                            .text_size(TEXT_SM)
                            .text_color(theme.cinema_muted)
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(5.0))
                                    .child(icon_svg(Icon::Clock, 14.0, theme.cinema_muted))
                                    .child(playtime_text),
                            )
                            .child(last_played_text),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .when(usability == "Not installed", |d| {
                        d.child(icon_svg(Icon::SlashedController, 14.0, theme.slash_red))
                    })
                    .child(
                        div()
                            .text_size(TEXT_SM)
                            .text_color(theme.cinema_muted)
                            .child(usability),
                    )
                    .when_some(ambient, |d, colors| {
                        d.child(
                            div()
                                .ml(SPACE_2)
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .size(px(8.0))
                                        .rounded(px(4.0))
                                        .bg(rgb_u8(
                                            colors.dominant[0],
                                            colors.dominant[1],
                                            colors.dominant[2],
                                        ))
                                        .border_1()
                                        .border_color(rgba_u8(255, 255, 255, 64)),
                                )
                                .child(
                                    div()
                                        .size(px(8.0))
                                        .rounded(px(4.0))
                                        .bg(rgb_u8(
                                            colors.accent[0],
                                            colors.accent[1],
                                            colors.accent[2],
                                        ))
                                        .border_1()
                                        .border_color(rgba_u8(255, 255, 255, 64)),
                                ),
                        )
                    }),
            );

        // Seamless ambience-tinted gradients blend the hero directly into the page canvas.
        let fade_bottom = if theme.dark {
            theme.panel_fill
        } else {
            theme.cinema_bg
        };
        let side_scrim_start = theme.cinema_bg.opacity(0.84);
        let side_scrim_end = theme.cinema_bg.opacity(0.18);
        let top_scrim = theme.cinema_bg.opacity(0.32);

        div()
            .relative()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w_full()
            .min_h(px(368.0))
            .overflow_hidden()
            .bg(theme.cinema_bg)
            .border_b_1()
            .border_color(theme.border_subtle)
            .when_some(hero_img, |d, backdrop| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(img(backdrop).size_full().object_fit(ObjectFit::Cover)),
                )
            })
            .child(div().absolute().inset_0().bg(linear_gradient(
                180.0,
                linear_color_stop(top_scrim, 0.0),
                linear_color_stop(fade_bottom, 1.0),
            )))
            .child(div().absolute().inset_0().bg(linear_gradient(
                90.0,
                linear_color_stop(side_scrim_start, 0.0),
                linear_color_stop(side_scrim_end, 1.0),
            )))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .justify_between()
                    .w_full()
                    .p(SPACE_5)
                    .gap(SPACE_5)
                    .child(floating_nav)
                    .child(
                        div()
                            .flex()
                            .when(narrow, |d| d.flex_col())
                            .when(!narrow, |d| d.flex_row().items_end())
                            .gap(SPACE_6)
                            .child(cover_box)
                            .child(identity_col),
                    ),
            )
    }
}
