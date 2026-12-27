use super::{
    DetailMediaItem, format_compact_count, install_supported, open_store_action, provenance,
};
use crate::{
    ui::{
        BohcaApp,
        assets::Icon,
        cards::{format_playtime, title_tint},
        components::{btn_hero, btn_on_art, display_text, icon_svg, provider_mark, tip},
        home::{STAGE_GAP_LIGHT, fit_box, stage_floor},
        state::{format_relative_time, game_main_hltb_secs, game_playtime},
        theme::{
            GUTTER, RADIUS_CARD, RADIUS_PILL, SPACE_2, SPACE_3, SPACE_8, TEXT_BASE, TEXT_MD,
            TEXT_SM, ThemeTokens, rgb_u8, rgba_u8,
        },
    },
    worker::Command,
};
use bohca_core::{ArtworkKind, Game, Source};
use bohca_metadata::GameMediaBundle;
use gpui::{
    AnyElement, Context, FontWeight, ObjectFit, SharedString, div, img, linear_color_stop,
    linear_gradient, prelude::*, px,
};
use std::collections::HashSet;

fn metadata_or(game: &Game, key: &str, fallback: Option<String>) -> Option<String> {
    game.metadata
        .get(key)
        .filter(|v| !v.trim().is_empty())
        .cloned()
        .or(fallback)
}

impl BohcaApp {
    /// The one action that makes sense for this game right now: play, repair, install or configure.
    pub(in crate::ui) fn primary_cta(
        &self,
        id: &'static str,
        game: &Game,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let game_id = game.id.clone();
        if self.preferred_ready(game) {
            return btn_hero(id, theme, "Play", Some(Icon::Play))
                .min_w(px(148.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.launch_game(&game_id);
                    cx.notify();
                }))
                .into_any_element();
        }
        if game.installed() {
            return btn_hero(id, theme, "Repair launch", Some(Icon::Repair))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select_game(game_id.clone());
                    this.open_edit_game(cx);
                }))
                .into_any_element();
        }
        if let Some(record) = game
            .records
            .iter()
            .find(|r| !r.installed && install_supported(r))
        {
            let (source, source_id) = (record.source, record.source_id.clone());
            return btn_hero(
                id,
                theme,
                format!("Install on {}", source.name()),
                Some(Icon::Download),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.send(Command::InstallGame {
                    source,
                    source_id: source_id.clone(),
                });
                cx.notify();
            }))
            .into_any_element();
        }
        if let Some(record) = game.records.iter().find(|r| open_store_action(r).is_some()) {
            let source = record.source;
            return btn_hero(
                id,
                theme,
                format!("Open {}", source.name()),
                Some(Icon::External),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.send(Command::OpenStore(source));
                cx.notify();
            }))
            .into_any_element();
        }
        btn_hero(id, theme, "Configure launch", Some(Icon::Edit))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.select_game(game_id.clone());
                this.open_edit_game(cx);
            }))
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_cinematic_hero(
        &mut self,
        game: &Game,
        media: Option<&GameMediaBundle>,
        media_items: &[DetailMediaItem],
        theme: &ThemeTokens,
        left: f32,
        content_w: f32,
        height: f32,
        nav: gpui::Div,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let header_url = media.and_then(|m| m.header_image.clone());
        let first_shot = media
            .and_then(|m| m.screenshots.first())
            .map(|s| s.full_url.clone());
        let backdrop = self
            .detail_asset(game, ArtworkKind::Hero)
            .or_else(|| {
                first_shot
                    .as_deref()
                    .and_then(|u| self.remote_media_image("hero-ss", u, 1920, 1080))
            })
            .or_else(|| {
                header_url
                    .as_deref()
                    .and_then(|u| self.remote_media_image("hero", u, 1280, 720))
            });
        // Without a wide backdrop the cover becomes the visual anchor instead.
        let cover = if backdrop.is_none() && content_w >= 620.0 {
            self.detail_asset(game, ArtworkKind::Grid)
        } else {
            None
        };
        let light = rgba_u8(255, 255, 255, 245);
        let soft = rgba_u8(255, 255, 255, 190);

        let title = match self.detail_asset(game, ArtworkKind::Logo) {
            Some(logo) => {
                let (w, h) = fit_box(&logo, content_w.min(500.0), 160.0);
                img(logo).w(px(w)).h(px(h)).into_any_element()
            }
            None => display_text(
                if content_w < 720.0 { 38.0 } else { 54.0 },
                light,
                game.title.clone(),
            )
            .max_w(px(820.0))
            .line_clamp(3)
            .into_any_element(),
        };

        let facts = [
            metadata_or(
                game,
                "release_date",
                media.and_then(|m| m.release_date.clone()),
            ),
            metadata_or(
                game,
                "developers",
                media
                    .filter(|m| !m.developers.is_empty())
                    .map(|m| m.developers.join(", ")),
            ),
            metadata_or(
                game,
                "genres",
                media
                    .filter(|m| !m.genres.is_empty())
                    .map(|m| m.genres.join(", ")),
            ),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("   ·   ");

        let identity = div()
            .flex()
            .flex_col()
            .items_start()
            .min_w_0()
            .gap(px(16.0))
            .child(title)
            .when(!facts.is_empty(), |d| {
                d.child(
                    div()
                        .max_w_full()
                        .truncate()
                        .text_size(TEXT_MD)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(soft)
                        .child(facts),
                )
            })
            .child(self.render_store_pills(game, theme, cx))
            .child(self.render_hero_actions(game, media_items, theme, cx));

        let ink = theme.cinema_bg;
        let wash = if backdrop.is_some() {
            theme.accent.opacity(0.22)
        } else {
            title_tint(&game.title).opacity(0.75)
        };
        div()
            .relative()
            .flex_shrink_0()
            .w_full()
            .h(px(height))
            .when(!theme.dark, |d| d.mb(px(STAGE_GAP_LIGHT)))
            .overflow_hidden()
            .bg(linear_gradient(
                120.0,
                linear_color_stop(ink, 0.0),
                linear_color_stop(ink.blend(wash), 1.0),
            ))
            .when_some(backdrop, |d, image| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(img(image).size_full().object_fit(ObjectFit::Cover)),
                )
            })
            .child(div().absolute().inset_0().bg(linear_gradient(
                90.0,
                linear_color_stop(ink.opacity(0.86), 0.0),
                linear_color_stop(ink.opacity(0.0), 0.75),
            )))
            .child(stage_floor(theme, height * 0.45))
            .child(
                div()
                    .absolute()
                    .top(px(66.0))
                    .left(px(left))
                    .right(px(GUTTER))
                    .child(nav),
            )
            .child(
                div()
                    .absolute()
                    .left(px(left))
                    .right(px(GUTTER))
                    .bottom(px(30.0))
                    .flex()
                    .flex_row()
                    .items_end()
                    .gap(SPACE_8)
                    .when_some(cover, |d, image| {
                        d.child(
                            img(image)
                                .w(px(190.0))
                                .h(px(285.0))
                                .flex_shrink_0()
                                .rounded(RADIUS_CARD)
                                .object_fit(ObjectFit::Cover),
                        )
                    })
                    .child(identity),
            )
    }

    fn render_store_pills(
        &self,
        game: &Game,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let mut seen = HashSet::new();
        let sources: Vec<Source> = game
            .records
            .iter()
            .map(|r| r.source)
            .filter(|s| seen.insert(*s))
            .collect();
        let mut row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(SPACE_2);
        for source in sources {
            let record_id = game
                .records
                .iter()
                .find(|r| r.source == source)
                .map(|r| r.id.clone());
            row = row.child(
                div()
                    .id(SharedString::from(format!("hero-store-{}", source.name())))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(7.0))
                    .h(px(30.0))
                    .px(px(12.0))
                    .rounded(RADIUS_PILL)
                    .bg(rgba_u8(255, 255, 255, 26))
                    .text_size(TEXT_SM)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgba_u8(255, 255, 255, 225))
                    .child(provider_mark(source, 15.0, theme.cinema_muted))
                    .child(provenance(game, source))
                    .when_some(record_id, |d, id| {
                        d.cursor_pointer()
                            .hover(|s| s.bg(rgba_u8(255, 255, 255, 48)))
                            .tooltip(tip("Where this information comes from"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.copy_info = Some(id.clone());
                                cx.notify();
                            }))
                    }),
            );
        }
        let usability = self.usability(game);
        row.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .pl(px(4.0))
                .text_size(TEXT_BASE)
                .text_color(rgba_u8(255, 255, 255, 190))
                .when(usability == "Not installed", |d| {
                    d.child(icon_svg(Icon::SlashedController, 14.0, theme.slash_red))
                })
                .child(usability),
        )
    }

    fn render_hero_actions(
        &self,
        game: &Game,
        media_items: &[DetailMediaItem],
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let light = rgba_u8(255, 255, 255, 245);
        let trailer = media_items
            .iter()
            .enumerate()
            .find_map(|(index, item)| match item {
                DetailMediaItem::Trailer(t) => Some((index, t.clone())),
                DetailMediaItem::Screenshot { .. } => None,
            });
        let favorite = game.favorite;
        let fav_id = game.id.clone();
        let title = game.title.clone();
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(SPACE_3)
            .pt(px(4.0))
            .child(self.primary_cta("hero-cta", game, theme, cx))
            .when_some(trailer, |d, (index, trailer)| {
                d.child(
                    btn_on_art("hero-watch-trailer", "Trailer", Icon::Play, light).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.detail_media_index = index;
                            if let Some(url) = trailer.video_url.as_deref() {
                                this.start_inline_video(url, false);
                            } else if trailer.youtube_id.is_some() {
                                this.send(Command::OpenTrailer {
                                    title: title.clone(),
                                    video_url: None,
                                    youtube_id: trailer.youtube_id.clone(),
                                    poster_url: Some(trailer.thumbnail_url.clone()),
                                });
                            } else {
                                cx.open_url(&trailer.web_url);
                            }
                            cx.notify();
                        }),
                    ),
                )
            })
            .child(
                btn_on_art(
                    "hero-fav",
                    "",
                    if favorite {
                        Icon::HeartFilled
                    } else {
                        Icon::Heart
                    },
                    if favorite { theme.heart_pink } else { light },
                )
                .tooltip(tip(if favorite {
                    "Remove favorite"
                } else {
                    "Favorite"
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_favorite(&fav_id, favorite);
                    cx.notify();
                })),
            )
            .child(
                btn_on_art("hero-edit", "", Icon::Edit, light)
                    .tooltip(tip("Edit game"))
                    .on_click(cx.listener(|this, _, _, cx| this.open_edit_game(cx))),
            )
    }

    /// Headline numbers right under the hero. Unknown values are left out, never faked.
    pub(super) fn render_fact_strip(
        &self,
        game: &Game,
        media: Option<&GameMediaBundle>,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let mut facts: Vec<(&'static str, String)> = vec![(
            "Played",
            format_playtime(game_playtime(game) / 60).unwrap_or_else(|| "Not yet".into()),
        )];
        if let Some(ts) = game.last_played {
            facts.push(("Last session", format_relative_time(ts)));
        }
        let story = game_main_hltb_secs(game);
        if story > 0 {
            facts.push(("Main story", format!("{:.0} h", story as f64 / 3600.0)));
        }
        if let Some(count) = media.and_then(|m| m.recommendations).filter(|&c| c > 0) {
            facts.push(("Steam reviews", format_compact_count(count)));
        }

        let score = media.and_then(|m| m.metacritic_score).or_else(|| {
            game.metadata
                .get("rating")
                .and_then(|v| v.trim().parse::<u32>().ok())
                .filter(|&n| n > 0 && n <= 100)
        });
        let score_url = media.and_then(|m| m.metacritic_url.clone());

        let cell = |label: &'static str, value: AnyElement| {
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .text_size(TEXT_BASE)
                        .text_color(theme.text_muted)
                        .child(label),
                )
                .child(value)
        };
        let mut strip = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_start()
            .gap_x(px(52.0))
            .gap_y(px(18.0))
            .w_full();
        for (label, value) in facts {
            strip = strip.child(cell(
                label,
                display_text(24.0, theme.text, value).into_any_element(),
            ));
        }
        strip.when_some(score, |d, score| {
            let tone = match score {
                75.. => rgb_u8(34, 160, 84),
                50..=74 => rgb_u8(201, 122, 16),
                _ => rgb_u8(205, 48, 48),
            };
            let badge = div()
                .id("fact-metacritic")
                .px(px(9.0))
                .rounded(px(8.0))
                .bg(tone)
                .child(display_text(20.0, rgb_u8(255, 255, 255), score.to_string()))
                .when_some(score_url, |d, url| {
                    d.cursor_pointer()
                        .tooltip(tip("Open on Metacritic"))
                        .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url)))
                });
            d.child(cell(
                "Metacritic",
                div().flex().child(badge).into_any_element(),
            ))
        })
    }
}
