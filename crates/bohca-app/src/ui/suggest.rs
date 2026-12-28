//! "What should I play?": one game from the library, why it fits and a few others.

use crate::ui::reach::Reach;
use crate::ui::{
    BohcaApp,
    assets::Icon,
    cards::title_tint,
    components::{
        btn_icon, btn_standard, checkbox, display_text, icon_svg, modal_backdrop, segment,
        segmented, surface_elevated,
    },
    home::excerpt,
    state::{CardMeta, unix_now},
    theme::{
        RADIUS_CARD, RADIUS_CONTROL, RADIUS_SM, SPACE_2, SPACE_3, SPACE_4, TEXT_BASE, TEXT_LG,
        TEXT_SM, ThemeTokens, rgba_u8,
    },
};
use bohca_core::{
    ArtworkKind, Game,
    suggest::{FreeTime, Pick, Reason, Wish, suggest},
    t,
};
use gpui::{
    AnyElement, Context, Div, FontWeight, MouseButton, ObjectFit, Role, Stateful, div, img,
    linear_color_stop, linear_gradient, prelude::*, px,
};

const WIDTH: f32 = 760.0;
const ART_HEIGHT: f32 = 270.0;
const OTHERS: usize = 6;
const REASONS: usize = 4;

pub(super) struct Suggestions {
    wish: Wish,
    seed: u64,
    /// The best games when the wish was made; ids, because the library may reload.
    games: Vec<(String, Vec<Reason>)>,
    at: usize,
    unknown_length: usize,
}

fn time_label(time: FreeTime) -> &'static str {
    match time {
        FreeTime::Evening => t!("suggest.an_evening"),
        FreeTime::Weekend => t!("suggest.a_weekend"),
        FreeTime::Weeks => t!("suggest.a_few_weeks"),
        FreeTime::Any => t!("suggest.any_length"),
    }
}

fn hours(seconds: i64) -> i64 {
    ((seconds + 1800) / 3600).max(1)
}

fn reason_text(reason: &Reason) -> (Icon, String) {
    match reason {
        Reason::Playing => (Icon::Library, t!("suggest.you_are_playing_it").into()),
        Reason::Backlog => (Icon::Bookmark, t!("suggest.in_your_backlog").into()),
        Reason::Left(left) => (
            Icon::Clock,
            t!("suggest.about_h_left", hours = hours(*left)),
        ),
        Reason::Length(long) => (
            Icon::Clock,
            t!("suggest.takes_about_h", hours = hours(*long)),
        ),
        Reason::YourRating(score) => (Icon::Star, t!("suggest.you_rated_it", score = score)),
        Reason::Critics(score) => (Icon::Star, t!("suggest.critics_gave_it", score = score)),
        Reason::Favorite => (Icon::Heart, t!("suggest.one_of_your_favorites").into()),
        Reason::Genre(genre) => (Icon::Stats, t!("suggest.you_play_a_lot_of", genre = genre)),
        Reason::LongAgo(days) => (
            Icon::Clock,
            t!("suggest.not_played_for_months", months = (days / 30).max(2)),
        ),
        Reason::NeverPlayed => (Icon::Play, t!("suggest.never_played").into()),
    }
}

impl BohcaApp {
    pub(super) fn open_suggestions(&mut self, cx: &mut Context<Self>) {
        self.suggestions = Some(Suggestions {
            wish: Wish::default(),
            seed: unix_now().unsigned_abs(),
            games: Vec::new(),
            at: 0,
            unknown_length: 0,
        });
        self.find_suggestions(cx);
    }

    pub(super) fn close_suggestions(&mut self, cx: &mut Context<Self>) {
        self.suggestions = None;
        self.focus_next = Some(self.focus_handle.clone());
        cx.notify();
    }

    fn find_suggestions(&mut self, cx: &mut Context<Self>) {
        let Some(suggestions) = &mut self.suggestions else {
            return;
        };
        let games = (self.home.all.iter())
            .filter_map(|&index| self.data.games.get(index).map(|game| (index, game)));
        let picks = suggest(games, suggestions.wish, unix_now(), suggestions.seed);
        suggestions.unknown_length = picks.unknown_length;
        suggestions.at = 0;
        suggestions.games = (picks.games.into_iter())
            .filter_map(|Pick { index, reasons }| {
                let game = self.data.games.get(index)?;
                Some((game.id.clone(), reasons))
            })
            .collect();
        cx.notify();
    }

    fn change_wish(&mut self, change: impl FnOnce(&mut Wish), cx: &mut Context<Self>) {
        if let Some(suggestions) = &mut self.suggestions {
            change(&mut suggestions.wish);
            self.find_suggestions(cx);
        }
    }

    pub(super) fn step_suggestion(&mut self, forward: bool, cx: &mut Context<Self>) {
        if let Some(suggestions) = &mut self.suggestions
            && !suggestions.games.is_empty()
        {
            let count = suggestions.games.len();
            let step = if forward { 1 } else { count - 1 };
            suggestions.at = (suggestions.at + step) % count;
            cx.notify();
        }
    }

    pub(super) fn render_suggestions(
        &mut self,
        base: &ThemeTokens,
        viewport_h: f32,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let suggestions = self.suggestions.as_ref()?;
        let wish = suggestions.wish;
        let unknown = suggestions.unknown_length;
        let count = suggestions.games.len();
        let at = suggestions.at;
        let others: Vec<(usize, String)> = (1..count.min(OTHERS + 1))
            .map(|step| (at + step) % count)
            .filter_map(|place| Some((place, suggestions.games.get(place)?.0.clone())))
            .collect();
        let picked = suggestions.games.get(at).cloned().and_then(|(id, why)| {
            let game = self.data.games.iter().find(|game| game.id == id)?.clone();
            Some((game, why))
        });
        let tinted = (picked.as_ref()).map_or(*base, |(game, _)| self.game_theme(game, base));
        let theme = &tinted;

        let mut times = segmented(theme);
        for time in FreeTime::ALL {
            times = times.child(
                segment(
                    ("suggest-time", time as usize),
                    theme,
                    time_label(time),
                    None,
                    wish.time == time,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change_wish(|wish| wish.time = time, cx);
                })),
            );
        }
        let head = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(TEXT_LG)
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme.text)
                    .child(t!("suggest.what_should_i_play")),
            )
            .child(
                btn_icon("suggest-close", theme, Icon::Close, 32.0, false)
                    .named(t!("common.close"))
                    .on_click(cx.listener(|this, _, _, cx| this.close_suggestions(cx))),
            );
        let wishes = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(SPACE_3)
            .child(
                div()
                    .text_size(TEXT_BASE)
                    .text_color(theme.text_muted)
                    .child(t!("suggest.i_want_to_finish_it_in")),
            )
            .child(times);
        let limits = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(SPACE_4)
            .child(
                div().child(
                    checkbox(
                        "suggest-installed",
                        theme,
                        t!("suggest.only_installed"),
                        wish.installed,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.change_wish(|wish| wish.installed = !wish.installed, cx);
                    })),
                ),
            )
            .child(
                div().child(
                    checkbox(
                        "suggest-new",
                        theme,
                        t!("suggest.only_never_played"),
                        wish.never_played,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.change_wish(|wish| wish.never_played = !wish.never_played, cx);
                    })),
                ),
            );

        let body = match picked {
            Some((game, why)) => self
                .render_suggestion(&game, &why, count > 1, theme, cx)
                .into_any_element(),
            None => div()
                .flex()
                .flex_col()
                .items_center()
                .gap(SPACE_2)
                .py(px(60.0))
                .child(icon_svg(Icon::Dice, 34.0, theme.text_muted))
                .child(
                    div()
                        .text_size(TEXT_BASE)
                        .text_color(theme.text)
                        .child(t!("suggest.nothing_fits")),
                )
                .into_any_element(),
        };

        let mut strip = div().flex().flex_row().gap(SPACE_2);
        for (place, id) in &others {
            let Some(meta) = self.card_meta.iter().find(|meta| &meta.id == id).cloned() else {
                continue;
            };
            let place = *place;
            strip = strip.child(
                div()
                    .id(("suggest-other", place))
                    .reach(Role::Button, meta.title.clone())
                    .w(px(62.0))
                    .h(px(93.0))
                    .flex_shrink_0()
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.8))
                    .named(meta.title.clone())
                    .child(self.small_cover(&meta))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(suggestions) = &mut this.suggestions {
                            suggestions.at = place;
                        }
                        cx.notify();
                    })),
            );
        }

        let card = surface_elevated(theme)
            .id("suggest-card")
            .w(px(WIDTH))
            .max_w_full()
            .max_h(px(viewport_h - 48.0))
            .overflow_y_scroll()
            .p(SPACE_4)
            .gap(SPACE_4)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(head)
            .child(wishes)
            .child(limits)
            .child(body)
            .when(!others.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(SPACE_2)
                        .child(
                            div()
                                .text_size(TEXT_SM)
                                .text_color(theme.text_muted)
                                .child(t!("suggest.or_one_of_these")),
                        )
                        .child(strip),
                )
            })
            .when(unknown > 0, |d| {
                d.child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(theme.text_muted)
                        .child(t!("suggest.games_without_length", count = unknown)),
                )
            });
        Some(
            modal_backdrop("suggest-modal")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| this.close_suggestions(cx)),
                )
                .child(card),
        )
    }

    fn render_suggestion(
        &mut self,
        game: &Game,
        why: &[Reason],
        several: bool,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let light = rgba_u8(255, 255, 255, 245);
        let hero = self.detail_asset(game, ArtworkKind::Hero);
        let has_hero = hero.is_some();
        let meta = self.card_meta.iter().find(|m| m.id == game.id).cloned();
        let cover = meta.map(|meta| {
            div()
                .w(px(112.0))
                .h(px(168.0))
                .flex_shrink_0()
                .child(self.cover_art(&meta, 168.0, theme))
        });
        let mut reasons = div().flex().flex_row().flex_wrap().gap(px(6.0));
        for reason in why.iter().take(REASONS) {
            let (icon, text) = reason_text(reason);
            reasons = reasons.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .h(px(28.0))
                    .px(px(10.0))
                    .rounded(RADIUS_CONTROL)
                    .bg(rgba_u8(8, 10, 14, 165))
                    .border_1()
                    .border_color(rgba_u8(255, 255, 255, 34))
                    .text_size(TEXT_SM)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(light)
                    .child(icon_svg(icon, 13.0, light))
                    .child(text),
            );
        }
        let shade = rgba_u8(8, 10, 14, 235);
        let picture = div()
            .relative()
            .flex_shrink_0()
            .w_full()
            .h(px(ART_HEIGHT))
            .rounded(RADIUS_CARD)
            .bg(theme.cinema_bg)
            .when_some(hero, |d, image| {
                d.child(
                    img(image)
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
                        .bg(linear_gradient(
                            0.0,
                            linear_color_stop(shade, 0.0),
                            linear_color_stop(shade.opacity(0.0), 0.9),
                        )),
                )
            })
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .flex()
                    .flex_row()
                    .items_end()
                    .gap(SPACE_4)
                    .p(SPACE_4)
                    .children(cover)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap(SPACE_3)
                            .child(
                                display_text(30.0, light, game.title.clone())
                                    .line_clamp(2)
                                    .text_ellipsis(),
                            )
                            .child(reasons),
                    ),
            );
        let open_id = game.id.clone();
        let actions = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(SPACE_2)
            .child(
                // Whatever the button does, the choice is made.
                div()
                    .id("suggest-play")
                    .child(self.primary_cta("suggest-cta", game, 42.0, theme, cx))
                    .on_click(cx.listener(|this, _, _, cx| this.close_suggestions(cx))),
            )
            .child(
                btn_standard(
                    "suggest-page",
                    theme,
                    t!("common.open_game_page"),
                    Some(Icon::Info),
                    false,
                )
                .h(px(42.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.close_suggestions(cx);
                    this.open_game_details(open_id.clone(), cx);
                })),
            )
            .when(several, |d| {
                d.child(div().flex_1()).child(
                    btn_standard(
                        "suggest-next",
                        theme,
                        t!("suggest.another_one"),
                        Some(Icon::Dice),
                        false,
                    )
                    .h(px(42.0))
                    .on_click(cx.listener(|this, _, _, cx| this.step_suggestion(true, cx))),
                )
            });
        div()
            .flex()
            .flex_col()
            .gap(SPACE_4)
            .child(picture)
            .when(!game.description.trim().is_empty(), |d| {
                d.child(
                    div()
                        .text_size(TEXT_BASE)
                        .line_height(px(21.0))
                        .line_clamp(2)
                        .text_color(theme.text_muted)
                        .child(excerpt(&game.description, 210)),
                )
            })
            .child(actions)
    }

    /// A cover too small for a title written over it.
    pub(super) fn small_cover(&mut self, meta: &CardMeta) -> AnyElement {
        let image =
            self.images
                .get_or_request(meta.thumbnail.as_deref(), &self.worker.thumbnails, 0);
        match image {
            Some(image) => img(image)
                .size_full()
                .rounded(RADIUS_SM)
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            None => div()
                .flex()
                .items_center()
                .justify_center()
                .size_full()
                .rounded(RADIUS_SM)
                .bg(title_tint(&meta.title))
                .font_weight(FontWeight::BOLD)
                .text_color(gpui::white())
                .child(meta.initials.clone())
                .into_any_element(),
        }
    }

    /// The way in on Home; the palette has one too.
    pub(super) fn suggest_button(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> AnyElement {
        btn_standard(
            "suggest-open",
            theme,
            t!("suggest.what_should_i_play"),
            Some(Icon::Dice),
            false,
        )
        .on_click(cx.listener(|this, _, _, cx| this.open_suggestions(cx)))
        .into_any_element()
    }
}
