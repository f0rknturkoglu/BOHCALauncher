//! Draws couch mode. Sizes are for a screen 1080 high and grow with it.
use super::{
    Couch, FOUND_COLUMNS, GameButton, GameScreen, HOLD, Hands, MenuItem, Screen, Section,
    keyboard::{self, Key},
    motion::first_shown,
};
use crate::ui::{
    BohcaApp,
    assets::Icon,
    cards::{format_playtime, title_tint},
    components::{icon_svg, provider_mark, spinner},
    home::{excerpt, fit_box},
    state::{format_relative_time, game_playtime},
    theme::{ThemeTokens, font_family, rgba_u8},
};
use bohca_core::{ArtworkKind, Game, ThemeMode, i18n, t};
use bohca_platform_windows::{
    GamepadAction, PadFamily,
    gamepad::{Charge, PadButton},
};
use gpui::{
    Animation, AnimationExt, AnyElement, BoxShadow, Context, Div, FontWeight, Hsla, KeyDownEvent,
    KeyUpEvent, MouseButton, ObjectFit, Pixels, RenderImage, Role, ScrollDelta, ScrollEvent,
    SharedString, Stateful, Window, div, ease_out_quint, img, linear_color_stop, linear_gradient,
    point, prelude::*, px, relative, white,
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

const COVER: (f32, f32) = (212.0, 318.0);
const GRID_COVER: (f32, f32) = (190.0, 285.0);
const GAP: f32 = 26.0;
/// How much larger the chosen cover of a row is.
const GROWN: f32 = 0.16;
const SIDE: f32 = 88.0;
const HINTS: f32 = 84.0;

/// The size of the screen, and how large everything on it is.
#[derive(Clone, Copy)]
struct Stage {
    width: f32,
    height: f32,
    unit: f32,
    now: Instant,
}

impl Stage {
    fn px(&self, size: f32) -> Pixels {
        px(size * self.unit)
    }

    fn text(&self, size: f32, weight: FontWeight, color: Hsla) -> Div {
        div()
            .text_size(self.px(size))
            .line_height(self.px(size * 1.3))
            .font_weight(weight)
            .text_color(color)
    }
}

fn light() -> Hsla {
    rgba_u8(255, 255, 255, 245)
}

fn soft() -> Hsla {
    rgba_u8(255, 255, 255, 184)
}

fn glass() -> Hsla {
    rgba_u8(255, 255, 255, 26)
}

impl BohcaApp {
    pub(in crate::ui) fn render_couch(
        &mut self,
        root: Stateful<Div>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let view = window.viewport_size();
        let (width, height): (f32, f32) = (view.width.into(), view.height.into());
        let stage = Stage {
            width,
            height,
            unit: (height / 1080.0).min(width / 1640.0).clamp(0.5, 3.0),
            now: Instant::now(),
        };
        let in_front = window.is_window_active();
        let waiting = self.follow_choice(stage.now, cx);
        self.poll_inline_video(Some(window));
        let game =
            (self.couch_game()).and_then(|id| self.data.games.iter().find(|g| g.id == id).cloned());
        self.follow_media(
            game.as_ref().map(|g| g.id.clone()),
            stage.now,
            in_front,
            window,
        );
        // Always dark: this is for a screen across the room, and the artwork lights it.
        let contrast = cx.try_global::<ThemeTokens>().is_some_and(|t| t.contrast);
        let base = ThemeTokens::resolve(
            ThemeMode::Dark,
            self.settings.theme_palette,
            window.appearance(),
        );
        // The colours belong to the picture, which follows a little later.
        let pictured = (self.couch.as_ref())
            .and_then(|c| c.art.shown.as_ref())
            .and_then(|id| self.data.games.iter().find(|g| &g.id == id));
        let theme = match pictured {
            Some(game) if !contrast => self.game_theme(game, &base),
            _ => base,
        };
        // Drawing needs the rest of the app, so the state steps aside meanwhile.
        let Some(mut couch) = self.couch.take() else {
            return root;
        };
        if !in_front {
            couch.hold = None;
            couch.launching = None;
        }
        if !couch.focus.is_focused(window) {
            window.focus(&couch.focus, cx);
        }

        let backdrop = self.couch_backdrop(&couch, &stage, &theme);
        let body = if !self.loaded {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(spinner("couch-loading", 40.0 * stage.unit, light()))
                .into_any_element()
        } else if self.data.games.is_empty() {
            self.couch_welcome(&stage, &theme, cx)
        } else {
            match couch.screen.clone() {
                Screen::Browse if couch.section == Section::All => {
                    self.couch_grid(&mut couch, game.as_ref(), &stage, &theme, cx)
                }
                Screen::Browse => self.couch_row(&mut couch, game.as_ref(), &stage, &theme, cx),
                Screen::Search => self.couch_search_view(&couch, &stage, &theme, cx),
                Screen::Game(screen) => match &game {
                    Some(game) => self.couch_game_view(&screen, game, &stage, &theme, cx),
                    None => div().into_any_element(),
                },
            }
        };
        let viewing = matches!(&couch.screen, Screen::Game(s) if s.viewing);
        let tabs = (couch.screen == Screen::Browse && !self.data.games.is_empty())
            .then(|| self.couch_tabs(&couch, &stage, cx));
        let clock = (!viewing).then(|| couch_clock(&couch, &stage));
        let hints = (!viewing).then(|| self.couch_hints(&couch, &stage));
        let trouble = self.error.clone().map(|text| {
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(stage.px(HINTS + 16.0))
                .flex()
                .justify_center()
                .child(
                    stage
                        .text(20.0, FontWeight::MEDIUM, theme.error_text)
                        .max_w(stage.px(1100.0))
                        .px(stage.px(26.0))
                        .py(stage.px(16.0))
                        .rounded(stage.px(12.0))
                        .bg(theme.elevated_bg)
                        .border_1()
                        .border_color(theme.error_text.opacity(0.5))
                        .child(text),
                )
        });
        let menu = couch
            .menu
            .map(|at| self.couch_menu(&couch, at, &stage, &theme, cx));
        let launching = (couch.launching.as_ref())
            .and_then(|(id, _)| self.data.games.iter().find(|g| &g.id == id).cloned())
            .map(|game| self.couch_launching(&game, &stage, &theme));

        let moves = waiting
            || couch.hold.is_some()
            || couch.scroll.moves(stage.now)
            || couch.ring.moves(stage.now);
        if moves && in_front {
            window.request_animation_frame();
        }
        let covers_shown = !matches!(couch.screen, Screen::Game(_)) && couch.launching.is_none();
        if in_front
            && covers_shown
            && let Some(moving) = &mut couch.moving
        {
            moving.go_on(cx);
        }
        let focus = couch.focus.clone();
        self.couch = Some(couch);

        root.relative()
            .key_context("Couch")
            .track_focus(&focus)
            .overflow_hidden()
            .font_family(font_family())
            .bg(theme.cinema_bg)
            .text_color(light())
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                this.couch_key(event, window, cx);
            }))
            .on_key_up(cx.listener(|this, event: &KeyUpEvent, _, cx| this.couch_key_up(event, cx)))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                let down = match event.delta {
                    ScrollDelta::Lines(by) => by.y < 0.0,
                    ScrollDelta::Pixels(by) => by.y < px(0.0),
                };
                this.couch_wheel(down, window, cx);
            }))
            .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
                let moved = this.last_pointer_pos.is_some_and(|p| p != event.position);
                this.last_pointer_pos = Some(event.position);
                if moved && this.gamepad_active {
                    this.gamepad_active = false;
                    cx.notify();
                }
            }))
            .child(backdrop)
            .child(div().absolute().inset_0().child(body))
            .children(tabs)
            .children(clock)
            .children(hints)
            .children(trouble)
            .children(menu)
            .children(launching)
    }

    fn couch_wheel(&mut self, down: bool, window: &mut Window, cx: &mut Context<Self>) {
        use bohca_platform_windows::NavDirection::{Down, Left, Right, Up};
        let Some(couch) = &self.couch else {
            return;
        };
        let vertical = couch.menu.is_some()
            || (couch.screen == Screen::Browse && couch.section == Section::All);
        // The wheel never leaves the covers for the names above them.
        if !down && vertical && couch.menu.is_none() && couch.position() < couch.columns {
            return;
        }
        let way = match (vertical, down) {
            (true, true) => Down,
            (true, false) => Up,
            (false, true) => Right,
            (false, false) => Left,
        };
        self.couch_input(GamepadAction::Navigate(way), window, cx);
    }

    fn couch_picture(&mut self, id: Option<&String>) -> Option<Arc<RenderImage>> {
        let game = self.data.games.iter().find(|g| Some(&g.id) == id)?.clone();
        self.detail_asset(&game, ArtworkKind::Hero)
    }

    fn couch_backdrop(&mut self, couch: &Couch, stage: &Stage, theme: &ThemeTokens) -> AnyElement {
        let ink = theme.cinema_bg;
        let before = self.couch_picture(couch.art.before.as_ref());
        let shown = self.couch_picture(couch.art.shown.as_ref());
        let title = (self.data.games.iter())
            .find(|g| Some(&g.id) == couch.art.shown.as_ref())
            .map(|g| g.title.clone());
        let wash = match &title {
            Some(title) if shown.is_none() => title_tint(title).opacity(0.55),
            _ => theme.accent.opacity(0.16),
        };
        // Text and rows of covers lie on it there.
        let dim = match &couch.screen {
            Screen::Game(_) => 0.0,
            Screen::Search => 0.72,
            Screen::Browse if couch.section == Section::All => 0.66,
            Screen::Browse => 0.0,
        };
        let art = |image: Arc<RenderImage>| {
            div()
                .absolute()
                .inset_0()
                .child(img(image).size_full().object_fit(ObjectFit::Cover))
        };
        let has_picture = shown.is_some();
        let trailer_frame = if self.settings.couch_trailers
            && couch.trailer_game.is_some()
            && couch.trailer_game == couch.art.shown
        {
            self.inline_video_frame.clone()
        } else {
            None
        };
        let fade = SharedString::from(format!(
            "couch-art-{}",
            couch.art.shown.as_deref().unwrap_or_default()
        ));
        div()
            .absolute()
            .inset_0()
            .bg(linear_gradient(
                120.0,
                linear_color_stop(ink, 0.0),
                linear_color_stop(ink.blend(wash), 1.0),
            ))
            .when_some(before.filter(|_| has_picture), |d, image| {
                d.child(art(image))
            })
            .when_some(shown, |d, image| {
                d.child(art(image).with_animation(
                    fade,
                    Animation::new(Duration::from_millis(460)).with_easing(ease_out_quint()),
                    |el, delta| el.opacity(delta),
                ))
            })
            .when_some(trailer_frame.filter(|_| !theme.contrast), |d, frame| {
                d.child(art(frame))
            })
            .when(dim > 0.0, |d| {
                d.child(div().absolute().inset_0().bg(ink.opacity(dim)))
            })
            .child(div().absolute().inset_0().bg(linear_gradient(
                90.0,
                linear_color_stop(ink.opacity(0.90), 0.0),
                linear_color_stop(ink.opacity(0.0), 0.70),
            )))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(px(stage.height * 0.62))
                    .bg(linear_gradient(
                        180.0,
                        linear_color_stop(ink.opacity(0.0), 0.0),
                        linear_color_stop(ink.opacity(0.96), 0.88),
                    )),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top_0()
                    .h(stage.px(170.0))
                    .bg(linear_gradient(
                        180.0,
                        linear_color_stop(ink.opacity(0.72), 0.0),
                        linear_color_stop(ink.opacity(0.0), 1.0),
                    )),
            )
            .into_any_element()
    }

    fn couch_tabs(&self, couch: &Couch, stage: &Stage, cx: &mut Context<Self>) -> AnyElement {
        let mut row = div()
            .absolute()
            .left(stage.px(SIDE))
            .top(stage.px(44.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(stage.px(10.0))
            .child(glyph(couch.hands, PadButton::LeftShoulder, stage));
        for section in couch.tabs() {
            let here = couch.section == section;
            let chosen = here && couch.on_tabs;
            row = row.child(
                stage
                    .text(
                        25.0,
                        if here {
                            FontWeight::BOLD
                        } else {
                            FontWeight::MEDIUM
                        },
                        if chosen {
                            gpui::black()
                        } else if here {
                            light()
                        } else {
                            soft()
                        },
                    )
                    .id(("couch-tab", section as usize))
                    .role(Role::Tab)
                    .aria_label(section.label())
                    .aria_selected(here)
                    .relative()
                    .px(stage.px(20.0))
                    .py(stage.px(9.0))
                    .rounded(stage.px(10.0))
                    .cursor_pointer()
                    .when(chosen, |d| d.bg(white()))
                    .when(here && !chosen, |d| d.bg(glass()))
                    .child(section.label())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(couch) = &mut this.couch {
                            couch.on_tabs = false;
                            couch.show(section);
                        }
                        cx.notify();
                    })),
            );
        }
        row.child(glyph(couch.hands, PadButton::RightShoulder, stage))
            .into_any_element()
    }

    /// Name, facts and the state of a game.
    fn couch_facts(&self, game: &Game) -> String {
        let mut facts: Vec<String> = Vec::new();
        if self.playing.contains(&game.id) {
            facts.push(t!("couch.running_now").into());
        }
        if let Some(time) = format_playtime(game_playtime(game) / 60) {
            facts.push(t!("common.time_played", time = time));
        }
        if let Some(at) = game.last_played {
            facts.push(t!("home.last_played", when = format_relative_time(at)));
        }
        facts.extend(self.last_time_line(game));
        if let Some(genres) = game.metadata.get("genres").filter(|v| !v.trim().is_empty()) {
            facts.push(genres.clone());
        }
        if !self.preferred_ready(game) || facts.is_empty() {
            facts.push(self.usability(game));
        }
        facts.join("   ·   ")
    }

    fn couch_heading(&mut self, game: &Game, stage: &Stage, size: f32) -> Div {
        let title = match self.detail_asset(game, ArtworkKind::Logo) {
            Some(logo) => {
                let (width, height) = fit_box(
                    &logo,
                    (560.0 * stage.unit).min(stage.width * 0.5),
                    size * 2.4 * stage.unit,
                );
                img(logo).w(px(width)).h(px(height)).into_any_element()
            }
            None => stage
                .text(size, FontWeight::BOLD, light())
                .line_height(stage.px(size * 1.12))
                .max_w(stage.px(1150.0))
                .line_clamp(2)
                .text_ellipsis()
                .child(game.title.clone())
                .into_any_element(),
        };
        let mut marks = div().flex().flex_row().items_center().gap(stage.px(12.0));
        let mut seen = Vec::new();
        for record in &game.records {
            if !seen.contains(&record.source) {
                seen.push(record.source);
                marks = marks.child(provider_mark(record.source, 24.0 * stage.unit, soft()));
            }
        }
        let facts = stage
            .text(21.0, FontWeight::MEDIUM, soft())
            .min_w_0()
            .truncate()
            .child(self.couch_facts(game));
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(stage.px(20.0))
            .child(title)
            .child(
                marks
                    .max_w(px(stage.width - 2.0 * SIDE * stage.unit))
                    .child(facts),
            )
    }

    fn couch_row(
        &mut self,
        couch: &mut Couch,
        game: Option<&Game>,
        stage: &Stage,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let unit = stage.unit;
        let (width, height) = (COVER.0 * unit, COVER.1 * unit);
        let pitch = width + GAP * unit;
        let left = SIDE * unit;
        let grown = width * GROWN;
        let fitting = ((stage.width - left - grown) / pitch).floor().max(1.0) as usize;
        let (scroll, ring) = self.glide(couch, fitting, 1, stage.now);
        let floor = stage.height - (HINTS + 22.0) * unit;
        let list = couch.list().to_vec();
        let from = (scroll - 1.0).floor().max(0.0) as usize;
        let mut covers = div().absolute().inset_0();
        for (place, &index) in list.iter().enumerate().skip(from).take(fitting + 4) {
            // From 0 to 1 the closer the ring is.
            let near = (1.0 - (place as f32 - ring).abs()).clamp(0.0, 1.0);
            let size = 1.0 + GROWN * near;
            let x = left
                + (place as f32 - scroll) * pitch
                + grown * (place as f32 - ring).clamp(0.0, 1.0);
            let chosen = place == couch.position() && !couch.on_tabs;
            let cover = self.couch_cover(
                couch,
                index,
                place,
                chosen,
                (width * size, height * size),
                stage,
                theme,
                cx,
            );
            covers = covers.child(
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(floor - height * size))
                    .when(x < left - 2.0, |d| {
                        d.opacity((1.0 - (left - x) / pitch).clamp(0.0, 1.0))
                    })
                    .child(cover),
            );
        }
        let heading = game.map(|game| {
            let lines = excerpt(&game.description, 170);
            self.couch_heading(game, stage, 62.0)
                .absolute()
                .left(px(left))
                .bottom(px(stage.height - floor
                    + height * (1.0 + GROWN)
                    + 42.0 * unit))
                .when(!lines.is_empty(), |d| {
                    d.child(
                        stage
                            .text(21.0, FontWeight::NORMAL, soft())
                            .max_w(stage.px(820.0))
                            .line_clamp(2)
                            .text_ellipsis()
                            .child(lines),
                    )
                })
        });
        div()
            .absolute()
            .inset_0()
            .child(covers)
            .children(heading)
            .into_any_element()
    }

    /// Where the view and the ring are now, in rows; both follow the chosen game.
    fn glide(&self, couch: &mut Couch, fitting: usize, columns: usize, now: Instant) -> (f32, f32) {
        let columns = columns.max(1);
        let count = couch.list().len().div_ceil(columns);
        let at = couch.position() / columns;
        // Another section, another window size: no movement from the old place.
        let fresh =
            couch.first == usize::MAX || couch.columns != columns || couch.fitting != fitting;
        couch.columns = columns;
        couch.fitting = fitting;
        couch.first = first_shown(if fresh { 0 } else { couch.first }, at, fitting, count);
        if fresh || self.less_motion() {
            couch.scroll.jump(couch.first as f32);
            couch.ring.jump(at as f32);
        } else {
            couch.scroll.aim(couch.first as f32, now);
            couch.ring.aim(at as f32, now);
        }
        (couch.scroll.at(now), couch.ring.at(now))
    }

    fn couch_grid(
        &mut self,
        couch: &mut Couch,
        game: Option<&Game>,
        stage: &Stage,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let unit = stage.unit;
        let gap = GAP * unit;
        let left = SIDE * unit;
        let room = stage.width - 2.0 * left;
        let columns = (((room + gap) / (GRID_COVER.0 * unit + gap)).floor() as usize).max(2);
        let width = (room - gap * (columns - 1) as f32) / columns as f32;
        let height = width * GRID_COVER.1 / GRID_COVER.0;
        let pitch = height + gap;
        // Above lie the sections, below the name of the chosen game and the hints.
        let (top, bottom) = (122.0 * unit, (HINTS + 92.0) * unit);
        let margin = 14.0 * unit;
        let space = stage.height - top - bottom;
        let fitting = ((space + gap - 2.0 * margin) / pitch).floor().max(1.0) as usize;
        let (scroll, _) = self.glide(couch, fitting, columns, stage.now);
        let list = couch.list().to_vec();
        let from = scroll.floor().max(0.0) as usize;
        let rows = (space / pitch).ceil() as usize + 1;
        let mut covers = div()
            .absolute()
            .left_0()
            .right_0()
            .top(px(top))
            .h(px(space))
            .overflow_hidden();
        for (place, &index) in (list.iter().enumerate().skip(from * columns)).take(rows * columns) {
            let (row, column) = (place / columns, place % columns);
            let chosen = place == couch.position() && !couch.on_tabs;
            let cover = self.couch_cover(
                couch,
                index,
                place,
                chosen,
                (width, height),
                stage,
                theme,
                cx,
            );
            covers = covers.child(
                div()
                    .absolute()
                    .left(px(left + column as f32 * (width + gap)))
                    .top(px(margin + (row as f32 - scroll) * pitch))
                    .child(cover),
            );
        }
        let below = game.map(|game| {
            div()
                .absolute()
                .left(px(left))
                .right(px(left))
                .bottom(stage.px(HINTS + 8.0))
                .flex()
                .flex_col()
                .gap(stage.px(4.0))
                .child(
                    stage
                        .text(28.0, FontWeight::BOLD, light())
                        .truncate()
                        .child(game.title.clone()),
                )
                .child(
                    stage
                        .text(19.0, FontWeight::MEDIUM, soft())
                        .truncate()
                        .child(self.couch_facts(game)),
                )
        });
        div()
            .absolute()
            .inset_0()
            .child(covers)
            .children(below)
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn couch_cover(
        &mut self,
        couch: &Couch,
        index: usize,
        place: usize,
        chosen: bool,
        (width, height): (f32, f32),
        stage: &Stage,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(meta) = self.card_meta.get(index).cloned() else {
            return div().into_any_element();
        };
        let moving = (couch.moving.as_ref())
            .filter(|moving| chosen && moving.id == meta.id)
            .and_then(|moving| moving.frames.get(moving.at))
            .map(|(image, _)| image.clone());
        let art = match moving {
            Some(image) => img(image)
                .id("couch-moving-cover")
                .absolute()
                .inset_0()
                .size_full()
                .rounded(stage.px(10.0))
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            None => self.cover_art(&meta, height, theme),
        };
        let running = self.playing.contains(&meta.id);
        div()
            .id(("couch-cover", place))
            .role(Role::Button)
            .aria_label(meta.title.clone())
            .aria_selected(chosen)
            .relative()
            .w(px(width))
            .h(px(height))
            .rounded(stage.px(10.0))
            .cursor_pointer()
            .shadow(vec![BoxShadow {
                color: gpui::black().opacity(0.45),
                offset: point(px(0.0), stage.px(10.0)),
                blur_radius: stage.px(26.0),
                spread_radius: px(0.0),
                inset: false,
            }])
            .child(art)
            .when(meta.favorite, |d| {
                d.child(
                    div()
                        .absolute()
                        .top(stage.px(10.0))
                        .right(stage.px(10.0))
                        .child(icon_svg(
                            Icon::HeartFilled,
                            22.0 * stage.unit,
                            theme.heart_pink,
                        )),
                )
            })
            .when(running, |d| {
                d.child(
                    stage
                        .text(16.0, FontWeight::BOLD, gpui::black())
                        .absolute()
                        .left(stage.px(10.0))
                        .bottom(stage.px(10.0))
                        .px(stage.px(10.0))
                        .py(stage.px(3.0))
                        .rounded(stage.px(6.0))
                        .bg(theme.installed_green)
                        .child(t!("couch.running_now")),
                )
            })
            .when(chosen, |d| d.child(frame(stage, 14.0)))
            .on_click(cx.listener(move |this, _, window, cx| {
                let Some(couch) = &mut this.couch else {
                    return;
                };
                couch.on_tabs = false;
                match couch.screen {
                    Screen::Search => {
                        couch.search.on_found = true;
                        couch.search.at = place;
                    }
                    _ => couch.at[couch.section as usize] = place,
                }
                this.couch_input(GamepadAction::Select, window, cx);
            }))
            .into_any_element()
    }

    fn couch_search_view(
        &mut self,
        couch: &Couch,
        stage: &Stage,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let unit = stage.unit;
        let left = SIDE * unit;
        let keys_width = (stage.width * 0.42).min(760.0 * unit);
        let search = &couch.search;
        let typed = !search.text.is_empty();
        let field = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(stage.px(16.0))
            .h(stage.px(72.0))
            .px(stage.px(22.0))
            .rounded(stage.px(12.0))
            .bg(glass())
            .border_1()
            .border_color(rgba_u8(255, 255, 255, 60))
            .child(icon_svg(Icon::Search, 28.0 * unit, soft()))
            .child(
                stage
                    .text(
                        28.0,
                        FontWeight::MEDIUM,
                        if typed { light() } else { soft() },
                    )
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(if typed {
                        SharedString::from(format!("{}▏", search.text))
                    } else {
                        t!("couch.type_a_name").into()
                    }),
            );
        let rows = keyboard::rows(i18n::language());
        let gap = 10.0 * unit;
        let mut keys = div().flex().flex_col().gap(px(gap));
        for (row, line) in rows.iter().enumerate() {
            let mut buttons = div().flex().flex_row().w_full().gap(px(gap));
            for (column, &key) in line.iter().enumerate() {
                let chosen = !search.on_found && search.key == (row, column);
                let color = if chosen { gpui::black() } else { light() };
                let (label, face) = match key {
                    Key::Letter(letter) => {
                        let letter = SharedString::from(letter.to_string());
                        (
                            letter.clone(),
                            stage.text(25.0, FontWeight::SEMIBOLD, color).child(letter),
                        )
                    }
                    other => {
                        let label = match other {
                            Key::Space => t!("couch.space"),
                            Key::Delete => t!("tabs.delete"),
                            _ => t!("couch.clear"),
                        };
                        (
                            label.into(),
                            stage.text(20.0, FontWeight::MEDIUM, color).child(label),
                        )
                    }
                };
                buttons = buttons.child(
                    div()
                        .id(("couch-key", row * 20 + column))
                        .role(Role::Button)
                        .aria_label(label)
                        .aria_selected(chosen)
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_basis(px(0.0))
                        .flex_grow(key.width())
                        .min_w_0()
                        .h(stage.px(62.0))
                        .rounded(stage.px(9.0))
                        .cursor_pointer()
                        .bg(if chosen { white() } else { glass() })
                        .child(face)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if let Some(couch) = &mut this.couch {
                                couch.search.on_found = false;
                                couch.search.key = (row, column);
                            }
                            this.couch_input(GamepadAction::Select, window, cx);
                        })),
                );
            }
            keys = keys.child(buttons);
        }

        let from = left + keys_width + 70.0 * unit;
        let room = stage.width - from - left;
        let space = 22.0 * unit;
        let width = ((room - space * (FOUND_COLUMNS - 1) as f32) / FOUND_COLUMNS as f32)
            .min((stage.height - (HINTS + 260.0) * unit) / 2.0 / 1.5);
        let found = couch.search.found.clone();
        let mut results =
            div().flex().flex_row().flex_wrap().gap(px(space)).w(px(
                width * FOUND_COLUMNS as f32 + space * FOUND_COLUMNS as f32
            ));
        for (place, &index) in found.iter().enumerate() {
            let chosen = search.on_found && search.at == place;
            results = results.child(self.couch_cover(
                couch,
                index,
                place,
                chosen,
                (width, width * 1.5),
                stage,
                theme,
                cx,
            ));
        }
        let name = (found.get(search.at))
            .and_then(|&i| self.card_meta.get(i))
            .map(|m| m.title.clone());
        let nothing = typed && found.is_empty();
        div()
            .absolute()
            .inset_0()
            .child(
                div()
                    .absolute()
                    .left(px(left))
                    .top(stage.px(150.0))
                    .w(px(keys_width))
                    .flex()
                    .flex_col()
                    .gap(stage.px(24.0))
                    .child(field)
                    .child(keys),
            )
            .child(
                div()
                    .absolute()
                    .left(px(from))
                    .top(stage.px(150.0))
                    .w(px(room))
                    .flex()
                    .flex_col()
                    .gap(stage.px(20.0))
                    .child(results)
                    .when(nothing, |d| {
                        d.child(
                            stage
                                .text(24.0, FontWeight::MEDIUM, soft())
                                .child(t!("couch.nothing_found")),
                        )
                    })
                    .when_some(name, |d, name| {
                        d.child(
                            stage
                                .text(26.0, FontWeight::BOLD, light())
                                .truncate()
                                .child(name),
                        )
                    }),
            )
            .into_any_element()
    }

    fn couch_game_view(
        &mut self,
        screen: &GameScreen,
        game: &Game,
        stage: &Stage,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let unit = stage.unit;
        let left = SIDE * unit;
        let shots = (self.game_media.get(&game.id))
            .map(|m| m.screenshots.clone())
            .unwrap_or_default();
        if screen.viewing
            && let Some(shot) = shots.get(screen.shot)
        {
            let picture = self
                .remote_media_image("stage-ss-hi", &shot.full_url, 1920, 1080)
                .or_else(|| self.remote_media_image("stage-ss", &shot.full_url, 1280, 720))
                .or_else(|| self.remote_media_image("thumb", &shot.thumbnail_url, 320, 180));
            let place = format!("{} / {}", screen.shot + 1, shots.len());
            return div()
                .id("couch-viewer")
                .absolute()
                .inset_0()
                .bg(gpui::black())
                .on_click(cx.listener(|this, _, window, cx| {
                    this.couch_input(GamepadAction::Back, window, cx);
                }))
                .when_some(picture, |d, image| {
                    d.child(img(image).size_full().object_fit(ObjectFit::Contain))
                })
                .child(
                    stage
                        .text(20.0, FontWeight::MEDIUM, light())
                        .absolute()
                        .right(stage.px(34.0))
                        .bottom(stage.px(26.0))
                        .px(stage.px(14.0))
                        .py(stage.px(6.0))
                        .rounded(stage.px(8.0))
                        .bg(gpui::black().opacity(0.6))
                        .child(place),
                )
                .into_any_element();
        }

        let mut buttons = div()
            .flex()
            .flex_row()
            .gap(stage.px(18.0))
            .pt(stage.px(8.0));
        for (place, button) in self.couch_buttons(game).into_iter().enumerate() {
            let chosen = !screen.on_shots && screen.button == place;
            let (label, icon): (SharedString, Icon) = match &button {
                GameButton::Play => (t!("common.play").into(), Icon::Play),
                GameButton::Close => (self.close_label(&game.id).into(), Icon::Close),
                GameButton::Pause => {
                    let (label, icon) = self.pause_label(&game.id);
                    (label.into(), icon)
                }
                GameButton::Install { source, .. } => (
                    match self.download_of(&game.id) {
                        Some(download) => self.download_label(download).into(),
                        None => Self::install_label(*source).into(),
                    },
                    Icon::Download,
                ),
                GameButton::OpenStore(source) => (
                    t!("hero.open_source", source = source.name()).into(),
                    Icon::External,
                ),
                GameButton::Favorite if game.favorite => {
                    (t!("couch.remove_favorite").into(), Icon::HeartFilled)
                }
                GameButton::Favorite => (t!("couch.add_favorite").into(), Icon::Heart),
            };
            let main = !matches!(button, GameButton::Favorite | GameButton::Pause);
            let (back, ink) = match (chosen, main) {
                (true, _) => (white(), gpui::black()),
                (false, true) => (theme.accent, theme.accent_contrast),
                (false, false) => (glass(), light()),
            };
            buttons = buttons.child(
                div()
                    .id(("couch-button", place))
                    .role(Role::Button)
                    .aria_label(label.clone())
                    .aria_selected(chosen)
                    .relative()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(stage.px(14.0))
                    .h(stage.px(72.0))
                    .px(stage.px(if main { 40.0 } else { 28.0 }))
                    .rounded(stage.px(12.0))
                    .cursor_pointer()
                    .bg(back)
                    .child(icon_svg(icon, 28.0 * unit, ink))
                    .child(stage.text(25.0, FontWeight::BOLD, ink).child(label))
                    .when(chosen, |d| d.child(frame(stage, 16.0)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(couch) = &mut this.couch
                            && let Screen::Game(screen) = &mut couch.screen
                        {
                            screen.on_shots = false;
                            screen.button = place;
                        }
                        this.couch_input(GamepadAction::Select, window, cx);
                    })),
            );
        }

        let progress = self.achievement_progress(&game.id).map(|progress| {
            let share = progress.share().clamp(0.0, 1.0);
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(stage.px(14.0))
                .child(icon_svg(Icon::Trophy, 24.0 * unit, light()))
                .child(
                    stage
                        .text(21.0, FontWeight::MEDIUM, light())
                        .child(crate::ui::achievements::count(progress)),
                )
                .child(
                    div()
                        .w(stage.px(260.0))
                        .h(stage.px(8.0))
                        .rounded(stage.px(4.0))
                        .bg(glass())
                        .child(
                            div()
                                .h_full()
                                .w(relative(share))
                                .rounded(stage.px(4.0))
                                .bg(theme.accent),
                        ),
                )
        });

        let (shot_width, shot_height) = (300.0 * unit, 169.0 * unit);
        let pitch = shot_width + 20.0 * unit;
        let fitting = ((stage.width - 2.0 * left) / pitch).floor().max(1.0) as usize;
        let first = first_shown(
            screen.shot.saturating_sub(fitting / 2),
            screen.shot,
            fitting,
            shots.len(),
        );
        let mut strip = div().flex().flex_row().gap(stage.px(20.0));
        for (place, shot) in shots.iter().enumerate().skip(first).take(fitting + 1) {
            let chosen = screen.on_shots && screen.shot == place;
            let picture = self.remote_media_image("thumb", &shot.thumbnail_url, 320, 180);
            strip = strip.child(
                div()
                    .id(("couch-shot", place))
                    .role(Role::Button)
                    .aria_label(t!("reach.screenshot", number = place + 1))
                    .aria_selected(chosen)
                    .relative()
                    .flex_shrink_0()
                    .w(px(shot_width))
                    .h(px(shot_height))
                    .rounded(stage.px(10.0))
                    .bg(glass())
                    .cursor_pointer()
                    .when_some(picture, |d, image| {
                        d.child(
                            img(image)
                                .absolute()
                                .inset_0()
                                .size_full()
                                .rounded(stage.px(10.0))
                                .object_fit(ObjectFit::Cover),
                        )
                    })
                    .when(chosen, |d| d.child(frame(stage, 14.0)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(couch) = &mut this.couch
                            && let Screen::Game(screen) = &mut couch.screen
                        {
                            screen.on_shots = true;
                            screen.shot = place;
                        }
                        this.couch_input(GamepadAction::Select, window, cx);
                    })),
            );
        }
        let lines = excerpt(&game.description, 320);
        div()
            .absolute()
            .left(px(left))
            .right_0()
            .bottom(stage.px(HINTS + 30.0))
            .flex()
            .flex_col()
            .gap(stage.px(26.0))
            .child(self.couch_heading(game, stage, 72.0))
            .when(!lines.is_empty(), |d| {
                d.child(
                    stage
                        .text(22.0, FontWeight::NORMAL, soft())
                        .line_height(stage.px(33.0))
                        .max_w(stage.px(900.0))
                        .line_clamp(4)
                        .text_ellipsis()
                        .child(lines),
                )
            })
            .children(progress)
            .child(buttons)
            .when(!shots.is_empty(), |d| d.child(strip.pt(stage.px(14.0))))
            .into_any_element()
    }

    fn couch_welcome(
        &self,
        stage: &Stage,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(stage.px(28.0))
            .child(
                img(SharedString::from("brand/bohca-logo.svg"))
                    .size(stage.px(120.0))
                    .object_fit(ObjectFit::Contain),
            )
            .child(
                stage
                    .text(52.0, FontWeight::BOLD, light())
                    .child(t!("library.bring_your_games_together")),
            )
            .child(
                stage
                    .text(23.0, FontWeight::NORMAL, soft())
                    .line_height(stage.px(35.0))
                    .max_w(stage.px(860.0))
                    .text_center()
                    .child(t!("couch.find_installed_note")),
            )
            .child(
                div()
                    .id("couch-find")
                    .role(Role::Button)
                    .aria_label(t!("couch.find_installed_games"))
                    .relative()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(stage.px(14.0))
                    .h(stage.px(76.0))
                    .px(stage.px(40.0))
                    .rounded(stage.px(12.0))
                    .bg(white())
                    .cursor_pointer()
                    .child(icon_svg(Icon::Search, 28.0 * stage.unit, gpui::black()))
                    .child(
                        stage
                            .text(25.0, FontWeight::BOLD, gpui::black())
                            .child(t!("couch.find_installed_games")),
                    )
                    .child(frame(stage, 16.0))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.couch_input(GamepadAction::Select, window, cx);
                    })),
            )
            .child(
                stage
                    .text(19.0, FontWeight::MEDIUM, theme.cinema_muted)
                    .child(self.status.clone()),
            )
            .into_any_element()
    }

    fn couch_launching(&mut self, game: &Game, stage: &Stage, theme: &ThemeTokens) -> AnyElement {
        let heading = self.couch_heading(game, stage, 72.0).items_center();
        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(theme.cinema_bg.opacity(0.86))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(stage.px(44.0))
            .child(heading)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(stage.px(16.0))
                    .child(spinner("couch-starting", 28.0 * stage.unit, light()))
                    .child(
                        stage
                            .text(25.0, FontWeight::MEDIUM, light())
                            .child(t!("couch.starting")),
                    ),
            )
            .into_any_element()
    }

    fn couch_menu(
        &self,
        couch: &Couch,
        at: usize,
        stage: &Stage,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let unit = stage.unit;
        let mut rows = div().flex().flex_col().gap(stage.px(8.0));
        for (place, item) in MenuItem::ORDER.into_iter().enumerate() {
            let chosen = at == place;
            let ink = if chosen { gpui::black() } else { light() };
            let faint = if chosen {
                gpui::black().opacity(0.65)
            } else {
                soft()
            };
            let (icon, label) = match item {
                MenuItem::Volume => (Icon::Volume, t!("couch.volume")),
                MenuItem::Sounds => (Icon::Bell, t!("couch.sounds")),
                MenuItem::Trailers => (Icon::Play, t!("couch.trailers")),
                MenuItem::Music => (Icon::Volume, t!("couch.music")),
                MenuItem::Sleep => (Icon::Moon, t!("couch.sleep")),
                MenuItem::Restart => (Icon::Refresh, t!("couch.restart")),
                MenuItem::ShutDown => (Icon::Power, t!("couch.shut_down")),
                MenuItem::Leave => (Icon::Television, t!("couch.leave")),
                MenuItem::Quit => (Icon::Close, t!("couch.quit")),
            };
            let note: Option<SharedString> = match item {
                MenuItem::Volume => Some(match couch.volume {
                    Some(v) if v.muted => t!("couch.muted").into(),
                    Some(v) => t!("couch.percent", percent = v.percent).into(),
                    None => t!("couch.no_sound_device").into(),
                }),
                MenuItem::Sounds => Some(if self.settings.couch_sounds {
                    t!("couch.on").into()
                } else {
                    t!("couch.off").into()
                }),
                MenuItem::Trailers => Some(if self.settings.couch_trailers {
                    t!("couch.on").into()
                } else {
                    t!("couch.off").into()
                }),
                MenuItem::Music => Some(if self.settings.couch_music {
                    t!("couch.on").into()
                } else {
                    t!("couch.off").into()
                }),
                _ if item.held().is_some() => Some(t!("couch.hold").into()),
                _ => None,
            };
            let level = (item == MenuItem::Volume)
                .then_some(couch.volume)
                .flatten()
                .map(|v| {
                    if v.muted {
                        0.0
                    } else {
                        f32::from(v.percent) / 100.0
                    }
                });
            // Fills while the button is held.
            let filled = (couch.hold)
                .filter(|(power, _)| item.held() == Some(*power))
                .map(|(_, since)| {
                    (stage.now.duration_since(since).as_secs_f32() / HOLD.as_secs_f32()).min(1.0)
                });
            rows = rows.child(
                div()
                    .id(("couch-menu", place))
                    .role(Role::Button)
                    .aria_label(label)
                    .aria_selected(chosen)
                    .relative()
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .gap(stage.px(12.0))
                    .h(stage.px(if level.is_some() { 98.0 } else { 74.0 }))
                    .px(stage.px(24.0))
                    .rounded(stage.px(12.0))
                    .cursor_pointer()
                    .when(chosen, |d| d.bg(white()))
                    .when_some(filled, |d, share| {
                        d.child(
                            div()
                                .absolute()
                                .left_0()
                                .top_0()
                                .bottom_0()
                                .w(relative(share))
                                .bg(theme.error_text.opacity(0.65)),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(stage.px(18.0))
                            .child(icon_svg(icon, 26.0 * unit, ink))
                            .child(
                                stage
                                    .text(23.0, FontWeight::SEMIBOLD, ink)
                                    .flex_1()
                                    .child(label),
                            )
                            .when_some(note, |d, note| {
                                d.child(stage.text(19.0, FontWeight::MEDIUM, faint).child(note))
                            }),
                    )
                    .when_some(level, |d, level| {
                        d.child(
                            div()
                                .h(stage.px(8.0))
                                .rounded(stage.px(4.0))
                                .bg(ink.opacity(0.18))
                                .child(
                                    div()
                                        .h_full()
                                        .w(relative(level))
                                        .rounded(stage.px(4.0))
                                        .bg(ink),
                                ),
                        )
                    })
                    // Held with the mouse as well.
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            if let Some(couch) = &mut this.couch {
                                couch.menu = Some(place);
                            }
                            if item.held().is_some() {
                                this.couch_input(GamepadAction::Select, window, cx);
                            }
                            cx.notify();
                        }),
                    )
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::let_go))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(Self::let_go))
                    .when(item.held().is_none(), |d| {
                        d.on_click(cx.listener(move |this, _, window, cx| {
                            this.couch_input(GamepadAction::Select, window, cx);
                        }))
                    }),
            );
        }
        div()
            .id("couch-menu-back")
            .absolute()
            .inset_0()
            .occlude()
            .bg(gpui::black().opacity(0.5))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.toggle_couch_menu();
                    cx.notify();
                }),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .right_0()
                    .bottom_0()
                    .w(stage.px(560.0))
                    .p(stage.px(34.0))
                    .flex()
                    .flex_col()
                    .gap(stage.px(22.0))
                    .bg(theme.elevated_bg)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        stage
                            .text(32.0, FontWeight::BOLD, light())
                            .child(t!("couch.menu")),
                    )
                    .child(rows),
            )
            .into_any_element()
    }

    fn let_go(&mut self, _: &gpui::MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(couch) = &mut self.couch
            && couch.hold.take().is_some()
        {
            cx.notify();
        }
    }

    fn couch_hints(&self, couch: &Couch, stage: &Stage) -> AnyElement {
        let mut hints: Vec<(PadButton, &'static str)> = Vec::new();
        if couch.menu.is_some() {
            hints.push((PadButton::Confirm, t!("couch.choose")));
            hints.push((PadButton::Back, t!("common.close")));
        } else {
            match &couch.screen {
                _ if self.data.games.is_empty() => {
                    hints.push((PadButton::Confirm, t!("couch.choose")));
                }
                Screen::Browse => {
                    hints.push((PadButton::Confirm, t!("couch.open")));
                    hints.push((PadButton::Left, t!("common.favorite")));
                    hints.push((PadButton::Top, t!("modals.search")));
                    if couch.section == Section::All {
                        hints.push((PadButton::RightTrigger, t!("couch.next_letter")));
                    }
                }
                Screen::Search => {
                    hints.push((PadButton::Confirm, t!("couch.choose")));
                    hints.push((PadButton::Left, t!("tabs.delete")));
                    hints.push((PadButton::Top, t!("couch.space")));
                    if !couch.search.found.is_empty() {
                        hints.push((PadButton::RightShoulder, t!("couch.results")));
                    }
                    hints.push((PadButton::Back, t!("reach.back")));
                }
                Screen::Game(_) => {
                    hints.push((PadButton::Confirm, t!("couch.choose")));
                    hints.push((PadButton::Left, t!("common.favorite")));
                    hints.push((PadButton::Back, t!("reach.back")));
                }
            }
            hints.push((PadButton::Menu, t!("couch.menu")));
        }
        let mut row = div()
            .absolute()
            .left(stage.px(SIDE))
            .right(stage.px(SIDE))
            .bottom_0()
            .h(stage.px(HINTS))
            .flex()
            .flex_row()
            .items_center()
            .justify_end()
            .gap(stage.px(30.0));
        for (button, label) in hints {
            row = row.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(stage.px(11.0))
                    .child(glyph(couch.hands, button, stage))
                    .child(stage.text(19.0, FontWeight::MEDIUM, soft()).child(label)),
            );
        }
        row.into_any_element()
    }
}

/// The clock, and before it what Windows tells about the batteries and the Wi-Fi.
fn couch_clock(couch: &Couch, stage: &Stage) -> AnyElement {
    let (hour, minute) = couch.time;
    let around = &couch.around;
    let group = || div().flex().flex_row().items_center().gap(stage.px(9.0));
    let icon = |icon: Icon, size: f32, color| icon_svg(icon, size * stage.unit, color);
    let pads = around.pads.iter().map(|charge| {
        let (full, low) = match charge {
            Charge::Empty => (0.06, true),
            Charge::Low => (0.28, true),
            Charge::Medium => (0.62, false),
            Charge::Full => (1.0, false),
        };
        group()
            .child(icon(Icon::Library, 25.0, soft()))
            .child(battery_sign(stage, full, low))
    });
    let wifi = around.wifi.map(|bars| {
        let strong = match bars {
            1 => Icon::Wifi1,
            2 => Icon::Wifi2,
            _ => Icon::Wifi3,
        };
        // The bars that are missing stay visible behind it.
        div()
            .relative()
            .child(icon(Icon::Wifi3, 27.0, light().opacity(0.28)))
            .child(div().absolute().inset_0().child(icon(strong, 27.0, soft())))
    });
    let battery = around.battery.map(|battery| {
        let low = battery.percent <= 20 && !battery.charging;
        group()
            .when(battery.charging, |d| {
                d.child(icon(Icon::Bolt, 19.0, soft()))
            })
            .child(battery_sign(stage, f32::from(battery.percent) / 100.0, low))
            .child(
                stage
                    .text(20.0, FontWeight::MEDIUM, soft())
                    .child(format!("{}%", battery.percent)),
            )
    });
    div()
        .absolute()
        .right(stage.px(SIDE))
        .top(stage.px(52.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(stage.px(24.0))
        .children(pads)
        .children(wifi)
        .children(battery)
        .child(
            stage
                .text(27.0, FontWeight::SEMIBOLD, light())
                .child(format!("{hour:02}:{minute:02}")),
        )
        .into_any_element()
}

/// A battery that is so full. One that is nearly empty is red.
fn battery_sign(stage: &Stage, full: f32, low: bool) -> Div {
    let color = if low {
        rgba_u8(255, 120, 110, 255)
    } else {
        soft()
    };
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(stage.px(1.5))
        .child(
            div()
                .w(stage.px(33.0))
                .h(stage.px(17.0))
                .p(stage.px(2.5))
                .rounded(stage.px(5.0))
                .border(stage.px(2.0))
                .border_color(color)
                .child(
                    div()
                        .h_full()
                        .w(relative(full.clamp(0.06, 1.0)))
                        .rounded(stage.px(1.5))
                        .bg(color),
                ),
        )
        .child(
            div()
                .w(stage.px(2.5))
                .h(stage.px(7.0))
                .rounded(stage.px(1.0))
                .bg(color),
        )
}

/// The white line around what is chosen, with a dark one so that it shows on bright art.
fn frame(stage: &Stage, radius: f32) -> Div {
    let gap = stage.px(-6.0);
    div()
        .absolute()
        .top(gap)
        .left(gap)
        .right(gap)
        .bottom(gap)
        .rounded(stage.px(radius))
        .border(stage.px(3.5))
        .border_color(white())
}

/// The button as it looks on what the person holds.
fn glyph(hands: Hands, button: PadButton, stage: &Stage) -> AnyElement {
    let face = |text: &'static str| {
        stage
            .text(17.0, FontWeight::BOLD, light())
            .child(text)
            .into_any_element()
    };
    let icon = |icon: Icon| icon_svg(icon, 19.0 * stage.unit, light()).into_any_element();
    let round = matches!(
        button,
        PadButton::Confirm | PadButton::Back | PadButton::Left | PadButton::Top | PadButton::Menu
    );
    let (child, round) = match hands {
        Hands::Keys => (
            face(match button {
                PadButton::Confirm => "Enter",
                PadButton::Back => "Esc",
                PadButton::Left => "F2",
                PadButton::Top => "F3",
                PadButton::LeftShoulder => "⇧ Tab",
                PadButton::RightShoulder => "Tab",
                PadButton::LeftTrigger => "PgUp",
                PadButton::RightTrigger => "PgDn",
                PadButton::Menu => "F10",
                PadButton::View => "F11",
            }),
            false,
        ),
        Hands::Pad(PadFamily::PlayStation) => (
            match button {
                PadButton::Confirm => icon(Icon::PadCross),
                PadButton::Back => icon(Icon::PadCircle),
                PadButton::Left => icon(Icon::PadSquare),
                PadButton::Top => icon(Icon::PadTriangle),
                PadButton::LeftShoulder => face("L1"),
                PadButton::RightShoulder => face("R1"),
                PadButton::LeftTrigger => face("L2"),
                PadButton::RightTrigger => face("R2"),
                PadButton::Menu | PadButton::View => icon(Icon::List),
            },
            round,
        ),
        Hands::Pad(PadFamily::Nintendo) => (
            face(match button {
                PadButton::Confirm => "A",
                PadButton::Back => "B",
                PadButton::Left => "Y",
                PadButton::Top => "X",
                PadButton::LeftShoulder => "L",
                PadButton::RightShoulder => "R",
                PadButton::LeftTrigger => "ZL",
                PadButton::RightTrigger => "ZR",
                PadButton::Menu => "+",
                PadButton::View => "−",
            }),
            round,
        ),
        Hands::Pad(PadFamily::Xbox) => (
            match button {
                PadButton::Confirm => face("A"),
                PadButton::Back => face("B"),
                PadButton::Left => face("X"),
                PadButton::Top => face("Y"),
                PadButton::LeftShoulder => face("LB"),
                PadButton::RightShoulder => face("RB"),
                PadButton::LeftTrigger => face("LT"),
                PadButton::RightTrigger => face("RT"),
                PadButton::Menu | PadButton::View => icon(Icon::List),
            },
            round,
        ),
    };
    div()
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .h(stage.px(34.0))
        .map(|d| {
            if round {
                d.w(stage.px(34.0)).rounded(stage.px(17.0))
            } else {
                d.px(stage.px(10.0)).rounded(stage.px(7.0))
            }
        })
        .bg(rgba_u8(255, 255, 255, 34))
        .border_1()
        .border_color(rgba_u8(255, 255, 255, 80))
        .child(child)
        .into_any_element()
}
