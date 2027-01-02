use super::{
    DetailTab, format_compact_count, install_supported, open_store_action, page_card, provenance,
    without_emulator,
};
use crate::ui::edits::status_icon;
use crate::ui::reach::Reach;
use crate::{
    ui::{
        BohcaApp,
        assets::Icon,
        cards::{format_playtime, title_tint},
        components::{
            btn_compact, btn_hero, btn_on_art, display_text, icon_svg, progress_bar, provider_mark,
        },
        home::{STAGE_GAP_LIGHT, fit_box, stage_floor},
        settings::EMULATORS_TAB,
        state::{format_relative_time, game_playtime},
        theme::{
            GUTTER, RADIUS_CARD, RADIUS_PILL, RADIUS_SM, SPACE_2, SPACE_3, SPACE_6, TEXT_BASE,
            TEXT_SM, ThemeTokens, rgb_u8, rgba_u8,
        },
    },
    worker::Command,
};
use bohca_core::edits::Edit;
use bohca_core::t;
use bohca_core::{ArtworkKind, CompletionStyle, Game, LaunchAvailability, Source};
use bohca_metadata::GameMediaBundle;
use gpui::{
    AnyElement, Context, FontWeight, ObjectFit, Role, SharedString, div, img, linear_color_stop,
    linear_gradient, prelude::*, px,
};
use std::collections::HashSet;

/// Space the floating title bar needs above the header content.
const HEADER_TOP: f32 = 64.0;
const NAV_HEIGHT: f32 = 34.0;
const COVER_WIDTH: f32 = 142.0;

/// Header height for a window; taller windows show a little more of the artwork.
pub(super) fn header_height(viewport_h: f32) -> f32 {
    let air = ((viewport_h - 820.0) * 0.22).clamp(0.0, 120.0);
    HEADER_TOP + NAV_HEIGHT + 14.0 + air + COVER_WIDTH * 1.5 + 22.0
}

pub(super) fn metadata_or(game: &Game, key: &str, fallback: Option<String>) -> Option<String> {
    game.metadata
        .get(key)
        .filter(|v| !v.trim().is_empty())
        .cloned()
        .or(fallback)
}

impl BohcaApp {
    pub(super) fn play_label(&self, game: &Game) -> &'static str {
        if self.mods.is_modded(game) {
            t!("mods.play_modded")
        } else {
            t!("common.play")
        }
    }

    /// The one action that makes sense for this game right now: play, repair, install or configure.
    pub(in crate::ui) fn primary_cta(
        &self,
        id: &'static str,
        game: &Game,
        height: f32,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let height = px(height);
        let game_id = game.id.clone();
        if self.playing.contains(&game.id) {
            return btn_hero(id, theme, self.close_label(&game.id), Some(Icon::Close))
                .h(height)
                .min_w(px(132.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.close_running_game(&game_id, cx);
                }))
                .into_any_element();
        }
        if self.preferred_ready(game) {
            return btn_hero(id, theme, self.play_label(game), Some(Icon::Play))
                .h(height)
                .min_w(px(132.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.launch_game(&game_id);
                    cx.notify();
                }))
                .into_any_element();
        }
        let gone = (self.preferred_profile(game))
            .and_then(|profile| self.data.launch_states.get(&profile.id))
            == Some(&LaunchAvailability::MissingEmulator);
        if gone || without_emulator(game).is_some() {
            return btn_hero(
                id,
                theme,
                t!("emulators.set_up_an_emulator"),
                Some(Icon::Joystick),
            )
            .h(height)
            .on_click(cx.listener(|this, _, _, cx| {
                this.open_settings_tab(EMULATORS_TAB, cx);
            }))
            .into_any_element();
        }
        let state = (self.preferred_profile(game))
            .and_then(|profile| self.data.launch_states.get(&profile.id));
        if let Some(LaunchAvailability::DriveAway(_)) = state {
            return btn_hero(id, theme, t!("drives.look_again"), Some(Icon::Refresh))
                .h(height)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.send(Command::Reload);
                    cx.notify();
                }))
                .into_any_element();
        }
        if game.installed() {
            return btn_hero(id, theme, t!("hero.repair_launch"), Some(Icon::Repair))
                .h(height)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select_game(game_id.clone());
                    this.open_edit_game(cx);
                }))
                .into_any_element();
        }
        if let Some(download) = self.download_of(&game.id) {
            return btn_hero(
                id,
                theme,
                self.download_label(download),
                Some(Icon::Download),
            )
            .h(height)
            .on_click(cx.listener(|this, _, _, cx| this.go_to(crate::ui::Surface::Downloads, cx)))
            .into_any_element();
        }
        if let Some(record) = game
            .records
            .iter()
            .find(|r| !r.installed && install_supported(r))
        {
            let (source, source_id) = (record.source, record.source_id.clone());
            return btn_hero(id, theme, Self::install_label(source), Some(Icon::Download))
                .h(height)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.install(&game_id, source, source_id.clone(), cx);
                }))
                .into_any_element();
        }
        if let Some(record) = game.records.iter().find(|r| open_store_action(r).is_some()) {
            let source = record.source;
            return btn_hero(
                id,
                theme,
                t!("hero.open_source", source = source.name()),
                Some(Icon::External),
            )
            .h(height)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.send(Command::OpenStore(source));
                cx.notify();
            }))
            .into_any_element();
        }
        btn_hero(id, theme, t!("hero.configure_launch"), Some(Icon::Edit))
            .h(height)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.select_game(game_id.clone());
                this.open_edit_game(cx);
            }))
            .into_any_element()
    }

    /// Compact artwork header: navigation, cover, title and the actions that matter.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_game_header(
        &mut self,
        game: &Game,
        media: Option<&GameMediaBundle>,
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
        let light = rgba_u8(255, 255, 255, 245);
        let soft = rgba_u8(255, 255, 255, 200);

        let cover_w = if content_w >= 620.0 {
            COVER_WIDTH
        } else {
            104.0
        };
        let cover_h = cover_w * 1.5;
        let meta = self.card_meta.iter().find(|m| m.id == game.id).cloned();
        let cover = meta.map(|meta| {
            div()
                .w(px(cover_w))
                .h(px(cover_h))
                .flex_shrink_0()
                .rounded(RADIUS_CARD)
                .shadow_xl()
                .child(self.cover_art(&meta, cover_h, theme))
        });

        let title_w = (content_w - cover_w - 24.0).max(200.0);
        let title = match self.detail_asset(game, ArtworkKind::Logo) {
            Some(logo) => {
                let (w, h) = fit_box(&logo, title_w.min(340.0), 96.0);
                img(logo).w(px(w)).h(px(h)).into_any_element()
            }
            None => display_text(
                if content_w < 720.0 { 28.0 } else { 38.0 },
                light,
                game.title.clone(),
            )
            .max_w(px(title_w.min(820.0)))
            .line_clamp(2)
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
                "genres",
                media
                    .filter(|m| !m.genres.is_empty())
                    .map(|m| m.genres.join(", ")),
            ),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("  ·  ");
        let state = self.usability(game);
        let installed = game.installed();
        let ready = game.profiles.iter().any(|profile| {
            self.data.launch_states.get(&profile.id) == Some(&LaunchAvailability::Ready)
        });

        let identity = div()
            .flex()
            .flex_col()
            .flex_1()
            .items_start()
            .min_w_0()
            .gap(px(14.0))
            .child(title)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .max_w_full()
                    .gap(SPACE_3)
                    .text_size(TEXT_BASE)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(soft)
                    .when(!facts.is_empty(), |d| {
                        d.child(div().min_w_0().truncate().child(facts))
                    })
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_shrink_0()
                            .items_center()
                            .gap(px(6.0))
                            .h(px(24.0))
                            .px(px(10.0))
                            .rounded(px(5.0))
                            .bg(rgba_u8(8, 10, 14, 150))
                            .border_1()
                            .border_color(rgba_u8(255, 255, 255, 30))
                            .text_size(TEXT_SM)
                            .child(div().size(px(6.0)).rounded(RADIUS_PILL).bg(if ready {
                                rgb_u8(74, 211, 125)
                            } else if installed {
                                rgb_u8(245, 184, 74)
                            } else {
                                rgba_u8(255, 255, 255, 130)
                            }))
                            .child(state),
                    )
                    .children(game.status.map(|status| {
                        div()
                            .flex()
                            .flex_row()
                            .flex_shrink_0()
                            .items_center()
                            .gap(px(6.0))
                            .h(px(24.0))
                            .px(px(10.0))
                            .rounded(px(5.0))
                            .bg(rgba_u8(8, 10, 14, 150))
                            .border_1()
                            .border_color(rgba_u8(255, 255, 255, 30))
                            .text_size(TEXT_SM)
                            .child(icon_svg(status_icon(status), 13.0, light))
                            .child(status.label())
                    }))
                    .children(self.friends.who_plays(&game.id).map(|told| {
                        div()
                            .flex()
                            .flex_row()
                            .flex_shrink_0()
                            .items_center()
                            .gap(px(6.0))
                            .h(px(24.0))
                            .px(px(10.0))
                            .rounded(px(5.0))
                            .bg(rgba_u8(8, 10, 14, 150))
                            .border_1()
                            .border_color(rgba_u8(255, 255, 255, 30))
                            .text_size(TEXT_SM)
                            .child(icon_svg(Icon::Library, 13.0, light))
                            .child(told)
                    })),
            )
            .child(self.render_header_actions(game, theme, cx));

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
                linear_color_stop(ink.opacity(0.10), 0.80),
            )))
            .child(stage_floor(theme, height * 0.55))
            .child(
                div()
                    .absolute()
                    .top(px(HEADER_TOP))
                    .left(px(left))
                    .right(px(GUTTER))
                    .child(nav),
            )
            .child(
                div()
                    .absolute()
                    .left(px(left))
                    .right(px(GUTTER))
                    .bottom(px(22.0))
                    .flex()
                    .flex_row()
                    .items_end()
                    .gap(SPACE_6)
                    .children(cover)
                    .child(identity),
            )
    }

    fn render_header_actions(
        &self,
        game: &Game,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let light = rgba_u8(255, 255, 255, 245);
        let favorite = game.favorite;
        let (fav_id, menu_id) = (game.id.clone(), game.id.clone());
        let round = |id: &'static str, icon: Icon, tint: gpui::Hsla, label: &'static str| {
            btn_on_art(id, "", icon, tint)
                .h(px(40.0))
                .w(px(40.0))
                .named(label)
        };
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(SPACE_2)
            .child(self.primary_cta("hero-cta", game, 44.0, theme, cx))
            .when(self.playing.contains(&game.id), |d| {
                let (label, icon) = self.pause_label(&game.id);
                let id = game.id.clone();
                d.child(
                    btn_on_art("hero-pause", label, icon, light)
                        .h(px(40.0))
                        .on_click(cx.listener(move |this, _, _, _| this.pause_count(&id))),
                )
            })
            .children(self.render_newer_version(game, theme, cx))
            .child(
                round(
                    "hero-fav",
                    if favorite {
                        Icon::HeartFilled
                    } else {
                        Icon::Heart
                    },
                    if favorite { theme.heart_pink } else { light },
                    if favorite {
                        t!("common.remove_favorite")
                    } else {
                        t!("common.favorite")
                    },
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_favorite(&fav_id, favorite, cx);
                    cx.notify();
                })),
            )
            // Leaves its place to the pause while the game runs; its tab is right below.
            .when(!self.playing.contains(&game.id), |d| {
                d.child(
                    round(
                        "hero-launch",
                        Icon::Filter,
                        light,
                        t!("common.install_launch_options"),
                    )
                    .on_click(
                        cx.listener(|this, _, _, cx| this.show_detail_tab(DetailTab::Launch, cx)),
                    ),
                )
            })
            .child(
                round("hero-saves", Icon::Save, light, t!("common.save_backups")).on_click(
                    cx.listener(|this, _, _, cx| this.show_detail_tab(DetailTab::Saves, cx)),
                ),
            )
            .child(
                round("hero-edit", Icon::Edit, light, t!("hero.edit_game"))
                    .on_click(cx.listener(|this, _, _, cx| this.open_edit_game(cx))),
            )
            .child(
                round("hero-more", Icon::More, light, t!("common.more")).on_click(cx.listener(
                    move |this, event: &gpui::ClickEvent, _, cx| {
                        this.context_menu = Some((menu_id.clone(), event.position()));
                        cx.notify();
                    },
                )),
            )
    }

    /// Five stars covering the 1-10 rating; each half star is its own click target.
    pub(in crate::ui) fn render_rating_stars(
        &self,
        game: &Game,
        size: f32,
        outline: gpui::Hsla,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let current = game
            .metadata
            .get("user_rating")
            .and_then(|v| v.parse::<u8>().ok())
            .filter(|r| (1..=10).contains(r));
        let mut row = div().flex().flex_row().items_center().gap(px(3.0));
        for star in 0u8..5 {
            let filled = star_fill(current.unwrap_or(0), star);
            let mut cell = div()
                .relative()
                .size(px(size))
                .flex_shrink_0()
                .child(icon_svg(Icon::Star, size, outline));
            if filled > 0.0 {
                cell = cell.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .h_full()
                        .w(px(size * filled))
                        .overflow_hidden()
                        .child(icon_svg(Icon::StarFilled, size, theme.accent)),
                );
            }
            for half in 0u8..2 {
                let score = star * 2 + half + 1;
                let id = game.id.clone();
                cell = cell.child(
                    div()
                        .id(("rate-half", usize::from(score)))
                        // Tab stops at whole stars only.
                        .when(half == 1, |d| {
                            d.reach(Role::Button, t!("hero.rate_score_10", score = score))
                        })
                        .absolute()
                        .top_0()
                        .left(px(size * 0.5 * f32::from(half)))
                        .w(px(size * 0.5))
                        .h_full()
                        .cursor_pointer()
                        .named(if current == Some(score) {
                            t!("hero.10_click_to_clear", score = score)
                        } else {
                            t!("hero.rate_score_10", score = score)
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.edit_game(
                                &id,
                                Edit::Rating((current != Some(score)).then_some(score)),
                                cx,
                            );
                            cx.notify();
                        })),
                );
            }
            row = row.child(cell);
        }
        row
    }

    /// One badge per store that holds a copy; opens where that information comes from.
    pub(super) fn render_store_badges(
        &self,
        game: &Game,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let mut seen = HashSet::new();
        let sources: Vec<(Source, String)> = game
            .records
            .iter()
            .filter(|r| seen.insert(r.source))
            .map(|r| (r.source, r.id.clone()))
            .collect();
        let labelled = sources.len() <= 2;
        let mut row = div().flex().flex_row().items_center().gap(px(6.0));
        for (source, record_id) in sources {
            let console = game.console().filter(|_| source == Source::Emulated);
            let name = console.map_or(source.name(), |console| console.name());
            row = row.child(
                div()
                    .id(SharedString::from(format!("hero-store-{}", source.name())))
                    .reach(Role::Button, name)
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(7.0))
                    .h(px(30.0))
                    .px(px(if labelled { 12.0 } else { 9.0 }))
                    .rounded(RADIUS_SM)
                    .bg(rgba_u8(10, 12, 16, 150))
                    .text_size(TEXT_SM)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgba_u8(255, 255, 255, 235))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgba_u8(10, 12, 16, 220)))
                    .named(provenance(game, source))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.copy_info = Some(record_id.clone());
                        cx.notify();
                    }))
                    .child(provider_mark(source, 15.0, theme.cinema_muted))
                    .when(labelled, |d| d.child(name)),
            );
        }
        row
    }

    /// One slim row with the numbers people look for first.
    pub(super) fn render_stat_strip(
        &self,
        game: &Game,
        media: Option<&GameMediaBundle>,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let played = game_playtime(game);
        let playtime = stat_cell(theme, Icon::Clock, t!("common.playtime"), None)
            .child(stat_value(
                theme,
                format_playtime(played / 60).unwrap_or_else(|| {
                    if game.last_played.is_some() {
                        t!("hero.no_time_recorded").into()
                    } else {
                        t!("hero.not_played_yet").into()
                    }
                }),
                played > 0,
            ))
            .when_some(game.last_played, |d, ts| {
                let when = format_relative_time(ts).to_lowercase();
                let note = match format_playtime(game.idle_seconds / 60) {
                    Some(idle) => t!("hero.last_played_idle", when = when, idle = idle),
                    None => t!("hero.last_played", when = when),
                };
                d.child(stat_note(theme, note))
            });

        let (match_id, match_title) = (game.id.clone(), game.title.clone());
        let known: Vec<_> = CompletionStyle::ALL
            .into_iter()
            .filter_map(|style| {
                game.completion_times
                    .iter()
                    .find(|t| t.style == style && t.seconds > 0)
            })
            .collect();
        let target = known.first().map(|t| t.seconds);
        let change = btn_compact(
            "hltb-change",
            theme,
            if target.is_some() {
                t!("hero.change")
            } else {
                t!("hero.find_match")
            },
            None,
            false,
        )
        .h(px(24.0))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.open_hltb_dialog(match_id.clone(), match_title.clone(), cx);
        }));
        let value = target.map(|seconds| {
            let hours = seconds as f64 / 3600.0;
            // Rounded down like the playtime beside it.
            let played_hours = played / 3600;
            match progress_percent(played, seconds) {
                Some(percent) => t!(
                    "hero.hours_of_percent",
                    played = played_hours,
                    hours = format_args!("{hours:.0}"),
                    percent = percent
                ),
                None if played > 0 => t!(
                    "hero.hours_of",
                    played = played_hours,
                    hours = format_args!("{hours:.0}")
                ),
                None => t!("common.hours_h", hours = format_args!("{:.0}", hours)),
            }
        });
        let others = known
            .iter()
            .skip(1)
            .map(|time| {
                let label = match time.style {
                    CompletionStyle::MainStory => t!("hero.story"),
                    CompletionStyle::MainExtra => t!("hero.extras"),
                    CompletionStyle::Completionist => t!("hero.full"),
                    CompletionStyle::AllStyles => t!("hero.average"),
                };
                t!(
                    "hero.label_hours_h",
                    label = label,
                    hours = format_args!("{:.0}", time.hours())
                )
            })
            .collect::<Vec<_>>()
            .join(" · ");
        let origin = known.first().map(|t| t.origin_label());
        let hltb = stat_cell(
            theme,
            Icon::Goal,
            t!("hero.how_long_to_beat"),
            Some(change.into_any_element()),
        )
        .child(
            stat_value(
                theme,
                value.unwrap_or_else(|| t!("hero.no_times_yet").into()),
                target.is_some(),
            )
            .id("hltb-value")
            .when_some(origin, |d, origin| d.named(origin.to_string())),
        )
        .when_some(target.filter(|_| played > 0), |d, seconds| {
            d.child(progress_bar(theme, played as f32 / seconds as f32, 4.0))
        })
        .when(!others.is_empty(), |d| d.child(stat_note(theme, others)));

        let score = media.and_then(|m| m.metacritic_score).or_else(|| {
            game.metadata
                .get("rating")
                .and_then(|v| v.trim().parse::<u32>().ok())
                .filter(|&n| n > 0 && n <= 100)
        });
        let reviews = media.and_then(|m| m.recommendations).filter(|&c| c > 0);
        let critics = (score.is_some() || reviews.is_some()).then(|| {
            let link = media.and_then(|m| m.metacritic_url.clone()).map(|url| {
                btn_compact(
                    "stat-metacritic",
                    theme,
                    "Metacritic",
                    Some(Icon::External),
                    false,
                )
                .h(px(24.0))
                .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url)))
                .into_any_element()
            });
            stat_cell(theme, Icon::Star, t!("hero.critics"), link)
                .child(stat_value(
                    theme,
                    score.map_or_else(|| t!("hero.no_score").to_owned(), |s| format!("{s} / 100")),
                    score.is_some(),
                ))
                .when_some(reviews, |d, count| {
                    d.child(stat_note(
                        theme,
                        t!("hero.steam_reviews", count = format_compact_count(count)),
                    ))
                })
        });

        let rating = stat_cell(theme, Icon::Heart, t!("hero.your_rating"), None).child(
            div()
                .flex()
                .items_center()
                .h(px(24.0))
                .child(self.render_rating_stars(game, 18.0, theme.text_muted, theme, cx)),
        );

        let line = || div().w(px(1.0)).flex_shrink_0().bg(theme.border_subtle);
        page_card(theme)
            .p(px(0.0))
            .flex_row()
            .w_full()
            .child(playtime)
            .child(line())
            .child(hltb)
            .when_some(critics, |d, critics| d.child(line()).child(critics))
            .child(line())
            .child(rating)
    }
}

/// How much of one star a 0-10 score fills: nothing, half or all of it.
fn star_fill(score: u8, star: u8) -> f32 {
    f32::from(score.saturating_sub(star * 2).min(2)) / 2.0
}

/// Share of the main story, while playtime can still say something about it.
fn progress_percent(played_seconds: i64, target_seconds: i64) -> Option<i64> {
    (played_seconds > 0 && target_seconds > 0 && played_seconds <= target_seconds)
        .then(|| played_seconds.saturating_mul(100) / target_seconds)
}

fn stat_cell(
    theme: &ThemeTokens,
    icon: Icon,
    label: &'static str,
    action: Option<AnyElement>,
) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .px(px(18.0))
        .py(px(13.0))
        .gap(px(5.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .h(px(24.0))
                .gap(px(7.0))
                .child(icon_svg(icon, 14.0, theme.accent_text))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(TEXT_SM)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text_muted)
                        .child(label),
                )
                .children(action),
        )
}

fn stat_value(theme: &ThemeTokens, text: String, known: bool) -> gpui::Div {
    div()
        .truncate()
        .text_size(px(18.0))
        .line_height(px(24.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if known { theme.text } else { theme.text_muted })
        .child(text)
}

fn stat_note(theme: &ThemeTokens, text: String) -> gpui::Div {
    div()
        .truncate()
        .text_size(TEXT_SM)
        .text_color(theme.text_muted)
        .child(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stars_fill_in_half_steps() {
        assert_eq!(
            (0..5).map(|s| star_fill(7, s)).collect::<Vec<_>>(),
            [1.0, 1.0, 1.0, 0.5, 0.0]
        );
        assert!((0..5).all(|s| star_fill(0, s) == 0.0));
        assert!((0..5).all(|s| star_fill(10, s) == 1.0));
    }

    #[test]
    fn completion_percentage_stops_at_the_end_of_the_story() {
        assert_eq!(progress_percent(3_600, 0), None);
        assert_eq!(progress_percent(0, 3_600), None);
        assert_eq!(progress_percent(3_600, 14_400), Some(25));
        assert_eq!(progress_percent(14_400, 14_400), Some(100));
        assert_eq!(progress_percent(i64::MAX, 60), None);
    }

    #[test]
    fn header_grows_with_the_window_but_stays_compact() {
        assert_eq!(header_height(640.0), header_height(820.0));
        assert!(header_height(1080.0) > header_height(820.0));
        assert!(header_height(4000.0) < 480.0);
    }
}
