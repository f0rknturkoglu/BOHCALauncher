mod hero;
mod media;
mod modals;
mod mods;
mod sidebar;
mod tabs;

pub(super) use mods::ModsPage;
pub(super) use tabs::DetailTab;

use crate::ui::reach::Reach;
use crate::{
    ui::{
        BohcaApp,
        ambience::AmbientColors,
        assets::Icon,
        components::{btn_icon, btn_primary, btn_standard, icon_svg, surface_card},
        home::top_scrim,
        news::news_of,
        state::Surface,
        theme::{
            GUTTER, RADIUS_CARD, RADIUS_CONTROL, RADIUS_SURFACE, SPACE_2, SPACE_3, TEXT_BASE,
            TEXT_SM, ThemeTokens, rgba_u8,
        },
    },
    worker::Command,
};
use bohca_core::edits::Edit;
use bohca_core::emulation::Platform;
use bohca_core::t;
use bohca_core::{ArtworkKind, CatalogRecord, Game, LaunchAvailability, LaunchProfile, Source};
use bohca_metadata::{GameMediaBundle, GameScreenshot, GameTrailer};
use gpui::{
    Context, FontWeight, ObjectFit, RenderImage, Role, Window, div, img, linear_color_stop,
    linear_gradient, prelude::*, px,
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

/// Width of the game list docked beside the page in list mode.
const DOCKED_LIST_WIDTH: f32 = 272.0;
/// Content width from which setup and details sit beside the media.
const SIDE_COLUMN_MIN: f32 = 900.0;
const COLUMN_GAP: f32 = 18.0;

/// Bordered panel every section of the page sits on.
pub(super) fn page_card(theme: &ThemeTokens) -> gpui::Div {
    surface_card(theme)
        .bg(theme.faint_bg.opacity(if theme.dark { 0.58 } else { 0.84 }))
        .rounded(RADIUS_CARD)
        .border_1()
        .border_color(theme.border_subtle)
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
        t!(
            "details.countm",
            count = bohca_core::i18n::decimal(count as f64 / 1_000_000.0, 1)
        )
    } else if count >= 1_000 {
        t!(
            "details.countk",
            count = bohca_core::i18n::decimal(count as f64 / 1_000.0, 1)
        )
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

    pub(super) fn toggle_favorite(&mut self, id: &str, was_favorite: bool, cx: &mut Context<Self>) {
        self.edit_game(id, Edit::Favorite(!was_favorite), cx);
    }

    pub(super) fn usability(&self, game: &Game) -> String {
        if let Some(console) = without_emulator(game) {
            return t!("emulators.nothing_here_plays", platform = console.name());
        }
        if let Some(profile) = self.preferred_profile(game) {
            if let Some(state) = self.data.launch_states.get(&profile.id) {
                if *state == LaunchAvailability::Ready
                    || game.installed()
                    || matches!(
                        state,
                        LaunchAvailability::MissingExecutable
                            | LaunchAvailability::MissingWorkingDirectory
                            | LaunchAvailability::ClientUnavailable
                            | LaunchAvailability::MissingEmulator
                            | LaunchAvailability::DriveAway(_)
                    )
                {
                    return state.label();
                }
            } else {
                return t!("details.checking_launch_target").into();
            }
        }
        if !game.installed() && game.records.iter().any(|r| r.active_owned) {
            t!("common.not_installed").into()
        } else {
            game_state_line(game).into()
        }
    }

    /// Scrolls to where the content of a tab begins, below the bar that stays on top.
    pub(super) fn scroll_to_tab(&self, window: &Window) {
        let hero = hero::header_height(window.viewport_size().height.into());
        self.details_scroll_handle
            .set_offset(gpui::point(px(0.0), px(-(hero + 60.0))));
    }

    pub(super) fn detail_asset(
        &mut self,
        game: &Game,
        kind: ArtworkKind,
    ) -> Option<Arc<RenderImage>> {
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
        self.remote_image(&format!("detail-media-{tag}-"), url, max_w, max_h)
    }

    /// `prefix` says which pictures are kept and freed together.
    pub(super) fn remote_image(
        &mut self,
        prefix: &str,
        url: &str,
        max_w: u32,
        max_h: u32,
    ) -> Option<Arc<RenderImage>> {
        if url.trim().is_empty() {
            return None;
        }
        let key = PathBuf::from(format!("{prefix}{:016x}", fnv1a_64(url)));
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
        let ss_remote = media.and_then(|m| m.screenshots.first()).and_then(|s| {
            remote_color("hero-ss", &s.full_url).or_else(|| remote_color("stage-ss", &s.full_url))
        });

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
                    name: t!("common.official_trailer_youtube").into(),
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
                        t!("details.back_to_library"),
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

        // Hero, cover and logo colors tint this page while keeping WCAG AA contrast.
        let ambient_theme = self.ambient_theme(base_theme);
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

        let viewport = window.viewport_size();
        let (viewport_w, viewport_h): (f32, f32) = (viewport.width.into(), viewport.height.into());
        // List mode keeps the game list docked next to the page for quick browsing.
        let docked_list = !self.settings.grid && viewport_w >= 1040.0;
        let page_w = if docked_list {
            viewport_w - self.rail_width() - DOCKED_LIST_WIDTH
        } else {
            viewport_w
        };
        let left = if docked_list {
            GUTTER
        } else {
            self.rail_width() + GUTTER
        };
        let content_w = (page_w - left - GUTTER).max(320.0);
        let two_column = content_w >= SIDE_COLUMN_MIN;
        let side_w = (content_w * 0.29).clamp(300.0, 380.0).floor();
        let main_w = if two_column {
            content_w - side_w - COLUMN_GAP
        } else {
            content_w
        };
        let hero_h = hero::header_height(viewport_h);

        let nav = self.render_details_nav(&game, pos, previous, next, theme, content_w, cx);
        let hero = self.render_game_header(
            &game,
            media.as_ref(),
            theme,
            left,
            content_w,
            hero_h,
            nav,
            cx,
        );
        if std::mem::take(&mut self.mods.go_to_top) && self.detail_tab == DetailTab::Mods {
            self.details_scroll_handle
                .set_offset(gpui::point(px(0.0), px(50.0 - hero_h)));
        }
        // Another game may not have the tab that was open.
        self.look_for_captures();
        self.look_for_similar(&game.id, cx);
        let captures = self.capture_count(&game.id);
        let tab = if tabs::has_tab(
            self.detail_tab,
            &game,
            media.as_ref(),
            captures,
            self.mods.fits(&game),
        ) {
            self.detail_tab
        } else {
            DetailTab::Overview
        };
        let stats = self.render_stat_strip(&game, media.as_ref(), theme, cx);
        let backdrop = self.render_backdrop(theme);
        let tab_bar = self.render_detail_tabs(&game, media.as_ref(), tab, theme, cx);
        let column = || div().flex().flex_col().gap(px(COLUMN_GAP));
        let body = match tab {
            DetailTab::Overview => {
                let main = column()
                    .child(self.render_media_showcase(
                        &game,
                        media_loading,
                        &media_items,
                        theme,
                        main_w,
                        cx,
                    ))
                    .child(self.render_about_card(&game, media.as_ref(), theme, cx))
                    .children(self.render_similar(main_w, theme, cx));
                let side = column()
                    .children(self.render_where_you_were(page_card(theme), &game, theme))
                    .child(self.render_own_card(page_card(theme), &game, theme, cx))
                    .child(self.render_setup_card(&game, theme, cx))
                    .children(self.render_frames_card(&game, theme))
                    .children(self.render_series_card(page_card(theme), &game, theme, cx))
                    .child(self.render_facts_card(&game, media.as_ref(), theme, cx));
                if two_column {
                    div()
                        .flex()
                        .flex_row()
                        .items_start()
                        .gap(px(COLUMN_GAP))
                        .child(main.w(px(main_w)).flex_shrink_0())
                        .child(side.w(px(side_w)).flex_shrink_0())
                } else {
                    column().child(main).child(side)
                }
            }
            DetailTab::Requirements => match media.as_ref() {
                Some(bundle) => {
                    div().child(self.render_requirements_card(bundle, theme, content_w < 820.0))
                }
                None => div(),
            },
            DetailTab::Launch => {
                let copies = self.render_copies_card(&game, theme, cx);
                let profiles = (!game.profiles.is_empty())
                    .then(|| self.render_profiles_card(&game, theme, cx));
                let beside = self.render_companions_card(&game, theme, cx);
                let profiles = column().children(profiles).child(beside);
                if content_w >= 760.0 {
                    div()
                        .flex()
                        .flex_row()
                        .items_start()
                        .gap(px(COLUMN_GAP))
                        .child(copies.flex_1().min_w_0())
                        .child(profiles.flex_1().min_w_0())
                } else {
                    column().child(copies).child(profiles)
                }
            }
            DetailTab::Saves => div().child(self.render_saves_card(&game, theme, cx)),
            DetailTab::Mods => div().child(self.render_mods_tab(theme, cx)),
            DetailTab::Gallery => {
                div().child(self.render_captures_card(&game, theme, content_w, cx))
            }
            DetailTab::News => match news_of(&game, media.as_ref()) {
                Some(app) => div().child(self.render_news_tab(&game, app, content_w, theme, cx)),
                None => div(),
            },
            DetailTab::Achievements => {
                div().child(self.render_achievements_card(&game, theme, content_w, cx))
            }
        };

        let newer_saves = (tab != DetailTab::Saves)
            .then(|| self.render_newer_saves(&game, theme, cx))
            .flatten();
        let scroll_y: f32 = self.details_scroll_handle.offset().y.into();
        let past_hero = -scroll_y > hero_h - 120.0;
        let sticky = past_hero.then(|| self.render_sticky_actions(&game, theme, left, cx));

        let page = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .bg(theme.panel_fill)
            .child(
                div()
                    .id("details-scroll")
                    .track_scroll(&self.details_scroll_handle)
                    .size_full()
                    .overflow_y_scroll()
                    .child(
                        // Short tabs still fill the window, so the glow behind them does too.
                        div()
                            .flex()
                            .flex_col()
                            .w_full()
                            .min_h_full()
                            .child(hero)
                            .child(
                                div()
                                    .relative()
                                    .flex()
                                    .flex_col()
                                    .flex_grow(1.0)
                                    .flex_shrink_0()
                                    .w_full()
                                    .gap(px(COLUMN_GAP))
                                    .pl(px(left))
                                    .pr(px(GUTTER))
                                    .pb(px(56.0))
                                    .children(backdrop)
                                    // The header ends in the plain canvas colour.
                                    .child(
                                        div()
                                            .absolute()
                                            .top_0()
                                            .left_0()
                                            .right_0()
                                            .h(px(220.0))
                                            .bg(linear_gradient(
                                                180.0,
                                                linear_color_stop(theme.panel_fill, 0.0),
                                                linear_color_stop(
                                                    theme.panel_fill.opacity(0.0),
                                                    1.0,
                                                ),
                                            )),
                                    )
                                    .child(stats)
                                    .children(newer_saves)
                                    .child(tab_bar)
                                    .child(body),
                            ),
                    ),
            )
            .when(-scroll_y > 60.0, |d| d.child(top_scrim(theme)))
            .children(sticky);

        if docked_list {
            div()
                .flex()
                .flex_row()
                .size_full()
                .pl(px(self.rail_width()))
                .child(self.render_docked_games(theme, DOCKED_LIST_WIDTH, cx))
                .child(page)
                .into_any_element()
        } else {
            div().flex().size_full().child(page).into_any_element()
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_details_nav(
        &self,
        game: &Game,
        position: Option<usize>,
        previous: Option<String>,
        next: Option<String>,
        theme: &ThemeTokens,
        content_w: f32,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let light = rgba_u8(255, 255, 255, 240);
        let chip = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .reach(Role::Button, label)
                .flex()
                .flex_row()
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .h(px(34.0))
                .min_w(px(34.0))
                .rounded(RADIUS_CONTROL)
                .bg(rgba_u8(10, 12, 16, 120))
                .text_size(TEXT_BASE)
                .font_weight(FontWeight::MEDIUM)
                .text_color(light)
                .cursor_pointer()
                .hover(|s| s.bg(rgba_u8(10, 12, 16, 200)))
        };
        let step = |id: &'static str,
                    label: &'static str,
                    icon: Icon,
                    target: Option<String>,
                    cx: &mut Context<Self>| {
            chip(id, label)
                .when(target.is_none(), |d| d.opacity(0.4))
                .when_some(target, |d, game| {
                    d.on_click(cx.listener(move |this, _, _, cx| {
                        this.open_game_details(game.clone(), cx);
                    }))
                })
                .child(icon_svg(icon, 14.0, light))
        };
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .child(
                chip("details-back", t!("reach.back"))
                    .pl(px(12.0))
                    .pr(px(16.0))
                    .on_click(cx.listener(|this, _, _, cx| this.close_game_details(cx)))
                    .child(icon_svg(Icon::Back, 14.0, light))
                    .child(match self.details_return {
                        Surface::Home => t!("common.home"),
                        Surface::Achievements => t!("achievements.achievements"),
                        Surface::Gallery => t!("gallery.gallery"),
                        Surface::Downloads => t!("downloads.downloads"),
                        Surface::Storage => t!("storage.storage"),
                        Surface::Wishes => t!("wishes.wish_list"),
                        _ => t!("common.library"),
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_2)
                    .child(self.render_store_badges(game, theme, cx))
                    .when_some(position.filter(|_| content_w >= 820.0), |d, index| {
                        d.child(
                            div()
                                .px(SPACE_2)
                                .text_size(TEXT_SM)
                                .text_color(rgba_u8(255, 255, 255, 180))
                                .child(t!(
                                    "details.index_of_total",
                                    index = index + 1,
                                    total = self.filtered.len()
                                )),
                        )
                    })
                    .child(step(
                        "details-prev",
                        t!("reach.previous_game"),
                        Icon::Back,
                        previous,
                        cx,
                    ))
                    .child(step(
                        "details-next",
                        t!("reach.next_game"),
                        Icon::Forward,
                        next,
                        cx,
                    )),
            )
    }

    /// Title and Play stay reachable after the hero scrolls away.
    fn render_sticky_actions(
        &mut self,
        game: &Game,
        theme: &ThemeTokens,
        left: f32,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let cover = game
            .thumbnail
            .as_deref()
            .and_then(|p| self.images.get_cached(p));
        let play_id = game.id.clone();
        let ready = self.preferred_ready(game);
        let runs = self.playing.contains(&game.id);
        div()
            .absolute()
            .top(px(60.0))
            .left(px(left - 8.0))
            .right(px(GUTTER))
            .h(px(60.0))
            .pl(px(10.0))
            .pr(px(12.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(SPACE_3)
            .rounded(RADIUS_SURFACE)
            .bg(theme.elevated_bg)
            .border_1()
            .border_color(theme.border)
            .shadow_xl()
            .child(
                btn_icon("sticky-back", theme, Icon::Back, 38.0, false)
                    .named(t!("reach.back"))
                    .on_click(cx.listener(|this, _, _, cx| this.close_game_details(cx))),
            )
            .when_some(cover, |d, image| {
                d.child(
                    img(image)
                        .w(px(28.0))
                        .h(px(40.0))
                        .rounded(px(4.0))
                        .object_fit(ObjectFit::Cover)
                        .flex_shrink_0(),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(15.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child(game.title.clone()),
            )
            .child(
                btn_icon("sticky-top", theme, Icon::ArrowUp, 38.0, false)
                    .named(t!("reach.to_the_top"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.details_scroll_handle
                            .set_offset(gpui::point(px(0.0), px(0.0)));
                        cx.notify();
                    })),
            )
            .when(ready || runs, |d| {
                let (label, icon) = if runs {
                    (self.close_label(&game.id), Icon::Close)
                } else {
                    (self.play_label(game), Icon::Play)
                };
                d.child(
                    btn_primary("sticky-play", theme, label, Some(icon)).on_click(cx.listener(
                        move |this, _, _, cx| {
                            if runs {
                                this.close_running_game(&play_id, cx);
                            } else {
                                this.launch_game(&play_id);
                            }
                            cx.notify();
                        },
                    )),
                )
            })
    }
}

/// The console of a game that is there but that no emulator on this PC plays.
pub(super) fn without_emulator(game: &Game) -> Option<Platform> {
    if !game.installed() || !game.profiles.is_empty() {
        return None;
    }
    (game.records.iter())
        .find(|r| r.source == Source::Emulated)
        .and_then(|r| Platform::parse(r.identities.get("platform")?))
}

pub(super) fn game_state_line(game: &Game) -> &'static str {
    if game.installed() {
        if game.has_launch_profile() {
            t!("common.installed_and_launchable")
        } else {
            t!("details.installed_launch_target_needs_repair")
        }
    } else if game.records.iter().any(|r| r.active_owned) {
        t!("common.owned_but_not_installed")
    } else if game.records.iter().any(|r| r.subscription) {
        t!("details.subscription_access")
    } else if game
        .records
        .iter()
        .any(bohca_core::CatalogRecord::is_shared)
    {
        t!("family.shared_with_you")
    } else if game.records.iter().any(|r| r.owned) {
        t!("details.historical_ownership_observation_only")
    } else {
        t!("common.not_installed")
    }
}

pub(super) fn install_supported(record: &CatalogRecord) -> bool {
    !record.source_id.is_empty()
        && matches!(
            record.source,
            Source::Steam
                | Source::Epic
                | Source::Gog
                | Source::Amazon
                | Source::Itch
                | Source::Ubisoft
                | Source::Ea
                | Source::Xbox
                | Source::Rockstar
                | Source::Others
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
    .then(|| t!("details.open_store", source = record.source.name()))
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
    let state = if records.iter().any(|r| r.is_shared()) {
        t!("family.shared")
    } else if records.iter().any(|r| r.installed) {
        t!("common.installed")
    } else if cached {
        t!("details.cached_historical")
    } else if records.iter().any(|r| r.active_owned) && records.iter().any(|r| r.subscription) {
        t!("details.owned_subscription")
    } else if records.iter().any(|r| r.active_owned) {
        t!("details.owned")
    } else if records.iter().any(|r| r.subscription) {
        t!("details.subscription")
    } else if records
        .iter()
        .any(|r| r.owned || !r.observations.is_empty())
    {
        t!("details.historical")
    } else {
        t!("details.unknown")
    };
    format!("{} · {state}", source.name())
}
