//! The calendar of the past year on the statistics page, with the sessions behind it.
use super::{
    BohcaApp,
    assets::Icon,
    components::{btn_compact, section_title, segment, segmented, tip},
    reach::Reach,
    rhythm::render_rhythm,
    state::format_relative_time,
    stats::{Figure, figures},
    theme::{
        RADIUS_SM, SPACE_2, SPACE_3, SPACE_4, TEXT_BASE, TEXT_MD, TEXT_SM, TEXT_XS, ThemeTokens,
    },
};
use crate::worker::{Command, noticing::some_of};
use bohca_core::{
    Game,
    activity::{Activity, Day, DayTotal, Span, date, day_of, level, short_month, weekday, written},
    t,
};
use gpui::{AnyElement, Context, FontWeight, Role, SharedString, div, prelude::*, px};

const WEEKS: i32 = 53;
/// Every day that can appear, as the calendar begins with a whole week.
const DAYS: i32 = WEEKS * 7;
const GAP: f32 = 3.0;
const LABELS: f32 = 34.0;
const SMALLEST: f32 = 9.0;
const LARGEST: f32 = 18.0;
const FEW_SESSIONS: usize = 6;

#[derive(Default)]
pub(super) struct CalendarState {
    pub(super) activity: Option<Activity>,
    /// Whether what is shown may be outdated.
    pub(super) asked: bool,
    chosen: Option<Day>,
    span: Span,
    sessions: usize,
}

/// "3 h 20 min", "45 min".
pub(crate) fn long_time(seconds: i64) -> String {
    let (hours, minutes) = (seconds / 3_600, seconds % 3_600 / 60);
    match (hours, minutes) {
        (0, 0) if seconds > 0 => t!("calendar.under_a_minute").into(),
        (0, minutes) => t!("cards.m_min", m = minutes),
        (hours, _) if hours >= 24 => t!("common.hours_h", hours = hours),
        (hours, 0) => t!("common.hours_h", hours = hours),
        (hours, minutes) => t!("calendar.h_min", hours = hours, minutes = minutes),
    }
}

/// What a day says when it is pointed at.
fn told(day: Day, total: DayTotal) -> String {
    let mut text = written(day);
    if total.seconds > 0 {
        text = format!("{text} · {}", long_time(total.seconds));
    }
    if total.unlocked > 0 {
        let unlocked = t!("calendar.achievements", count = total.unlocked);
        text = format!("{text} · {unlocked}");
    }
    if total == DayTotal::default() {
        text = format!("{text} · {}", t!("calendar.nothing_played"));
    }
    text
}

/// How many weeks fit, and how large a day is then.
fn fitting(width: f32) -> (i32, f32) {
    let room = width - LABELS;
    let cell = (room / WEEKS as f32 - GAP).floor().min(LARGEST);
    if cell >= SMALLEST {
        (WEEKS, cell)
    } else {
        let weeks = (room / (SMALLEST + GAP)).floor() as i32;
        (weeks.clamp(8, WEEKS), SMALLEST)
    }
}

impl BohcaApp {
    /// What was played lately, if it is not known yet or has changed.
    pub(super) fn ask_for_activity(&mut self) {
        if !std::mem::replace(&mut self.calendar.asked, true) {
            self.send(Command::Activity);
        }
    }

    /// Where the person was in a game, in one line: for how long it was played the last time,
    /// and what was unlocked then.
    pub(super) fn last_time_line(&self, game: &Game) -> Option<String> {
        if self.playing.contains(&game.id) {
            return None;
        }
        let last = self.calendar.activity.as_ref()?.last_time(&game.id)?;
        let mut line = t!("recap.last_time", time = long_time(last.seconds));
        if !last.unlocked.is_empty() {
            line += &format!(
                "   ·   {}",
                t!("recap.unlocked", names = some_of(&last.unlocked))
            );
        }
        Some(line)
    }

    /// The same as a card.
    pub(super) fn render_where_you_were(
        &self,
        card: gpui::Div,
        game: &Game,
        theme: &ThemeTokens,
    ) -> Option<gpui::Div> {
        let last = (self.calendar.activity.as_ref())
            .filter(|_| !self.playing.contains(&game.id))?
            .last_time(&game.id)?;
        let line = |text: String| {
            div()
                .text_size(TEXT_BASE)
                .line_height(px(20.0))
                .text_color(theme.text)
                .child(text)
        };
        Some(
            card.gap(SPACE_2)
                .child(section_title(theme, t!("recap.where_you_were")))
                .child(line(format!(
                    "{} · {}",
                    format_relative_time(last.ended_at),
                    long_time(last.seconds)
                )))
                .children((!last.unlocked.is_empty()).then(|| {
                    line(t!("recap.unlocked", names = some_of(&last.unlocked)))
                        .text_color(theme.text_muted)
                })),
        )
    }

    /// This week or month against the one before.
    fn render_recap(
        &self,
        activity: &Activity,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let span = self.calendar.span;
        let recap = activity.recap(span);
        let mut choice = segmented(theme);
        for which in Span::ALL {
            let label = match which {
                Span::ThisWeek => t!("recap.this_week"),
                Span::LastWeek => t!("recap.last_week"),
                Span::ThisMonth => t!("recap.this_month"),
                Span::LastMonth => t!("recap.last_month"),
            };
            choice = choice.child(
                segment(
                    ("recap-span", which as usize),
                    theme,
                    label,
                    None,
                    which == span,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.calendar.span = which;
                    cx.notify();
                })),
            );
        }
        let title = |id: &str| {
            (self.data.games.iter().find(|g| g.id == id)).map_or("–".into(), |g| g.title.clone())
        };
        let most = match recap.games.first() {
            Some((game, seconds)) => (title(game), long_time(*seconds)),
            None => ("–".into(), String::new()),
        };
        let before = match recap.seconds_before {
            0 => t!("recap.nothing_before").into(),
            seconds => t!("recap.before", time = long_time(seconds)),
        };
        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(20.0))
            .child(div().flex().flex_row().child(choice))
            .child(figures(
                theme,
                28.0,
                [
                    (t!("calendar.playtime"), long_time(recap.seconds), before),
                    (t!("recap.played_most"), most.0, most.1),
                    (
                        t!("calendar.days_played"),
                        recap.days.to_string(),
                        t!("recap.games", count = recap.games.len()),
                    ),
                    (
                        t!("achievements.achievements"),
                        recap.unlocked.to_string(),
                        String::new(),
                    ),
                ],
            ))
    }

    pub(super) fn render_calendar(
        &mut self,
        width: f32,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        self.ask_for_activity();
        let title = section_title(theme, t!("calendar.past_year"));
        let section = div().flex().flex_col().w_full().gap(px(24.0));
        let Some(activity) = self.calendar.activity.take() else {
            return section.child(title);
        };
        let section = if activity.days.is_empty() {
            section.child(title).child(
                div()
                    .max_w(px(620.0))
                    .text_size(TEXT_MD)
                    .line_height(px(22.0))
                    .text_color(theme.text_muted)
                    .child(t!("calendar.fills_up_as_you_play")),
            )
        } else {
            section
                .child(self.render_recap(&activity, theme, cx).pb(px(16.0)))
                .child(title)
                .child(figures(theme, 28.0, summary(&activity)))
                .child(self.render_days(&activity, width, theme, cx))
                .when(!activity.sessions.is_empty(), |d| {
                    let wide = width >= 860.0;
                    d.child(render_rhythm(&activity.rhythm(), wide, theme).py(px(16.0)))
                })
                .child(self.render_sessions(&activity, theme, cx))
        };
        self.calendar.activity = Some(activity);
        section
    }

    fn render_days(
        &self,
        activity: &Activity,
        width: f32,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let (weeks, cell) = fitting(width);
        let last_monday = activity.today - weekday(activity.today);
        let first_monday = last_monday - (weeks - 1) * 7;
        let label = |text: SharedString| {
            div()
                .text_size(TEXT_XS)
                .text_color(theme.text_muted)
                .whitespace_nowrap()
                .child(text)
        };
        let shades = |level: usize| match level {
            0 => theme.glass,
            1 => theme.accent.opacity(0.28),
            2 => theme.accent.opacity(0.5),
            3 => theme.accent.opacity(0.75),
            _ => theme.accent,
        };

        // Which days the rows stand for.
        let mut names = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(px(LABELS))
            .pt(px(18.0))
            .gap(px(GAP));
        for row in 0..7 {
            let name = match row {
                0 => t!("calendar.mon"),
                2 => t!("calendar.wed"),
                4 => t!("calendar.fri"),
                _ => "",
            };
            names = names.child(
                div()
                    .h(px(cell))
                    .flex()
                    .items_center()
                    .child(label(name.into())),
            );
        }

        let mut columns = div().flex().flex_row().gap(px(GAP));
        for week in 0..weeks {
            let monday = first_monday + week * 7;
            // The month is named above the first week that begins in it.
            let (_, month, of_month) = date(monday);
            let month = (of_month <= 7 && week < weeks - 1).then(|| short_month(month));
            let mut column = div().flex().flex_col().w(px(cell)).gap(px(GAP)).child(
                div()
                    .h(px(15.0))
                    .w(px(0.0))
                    .children(month.map(|m| label(m.into()))),
            );
            for day in monday..monday + 7 {
                if day > activity.today {
                    continue;
                }
                let total = activity.days.get(&day).copied().unwrap_or_default();
                let chosen = self.calendar.chosen == Some(day);
                let edge = theme.text;
                column = column.child(
                    div()
                        .id(("day", day as usize))
                        .size(px(cell))
                        .rounded(px(3.0))
                        .bg(shades(level(total)))
                        .when(chosen, |d| d.border_2().border_color(edge))
                        .tooltip(tip(told(day, total)))
                        .when(total.seconds > 0, |d| {
                            d.cursor_pointer()
                                .hover(move |s| s.border_1().border_color(edge))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let same = this.calendar.chosen == Some(day);
                                    this.calendar.chosen = (!same).then_some(day);
                                    this.calendar.sessions = 0;
                                    cx.notify();
                                }))
                        }),
                );
            }
            columns = columns.child(column);
        }

        let mut scale = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(GAP))
            .child(label(t!("calendar.less").into()));
        for level in 0..=4 {
            scale = scale.child(div().size(px(11.0)).rounded(px(3.0)).bg(shades(level)));
        }
        let scale = scale.child(label(t!("calendar.more").into()));
        div()
            .flex()
            .flex_col()
            .gap(SPACE_3)
            .child(div().flex().flex_row().child(names).child(columns))
            .child(div().pl(px(LABELS)).child(scale))
    }

    fn render_sessions(
        &mut self,
        activity: &Activity,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let chosen = self.calendar.chosen;
        let ends =
            |s: &bohca_core::activity::Played| day_of(s.started_local + s.seconds.max(1) - 1);
        let sessions: Vec<_> = (activity.sessions.iter())
            .filter(|s| chosen.is_none_or(|day| (day_of(s.started_local)..=ends(s)).contains(&day)))
            .collect();
        let limit = FEW_SESSIONS + self.calendar.sessions;
        let title = match chosen {
            Some(day) => written(day),
            None => t!("calendar.recent_sessions").into(),
        };
        let mut list = div().flex().flex_col().w_full().gap(px(4.0)).child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(SPACE_3)
                .h(px(34.0))
                .child(
                    div()
                        .text_size(TEXT_MD)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text)
                        .child(title),
                )
                .when(chosen.is_some(), |d| {
                    d.child(
                        btn_compact(
                            "calendar-all-days",
                            theme,
                            t!("calendar.all_days"),
                            Some(Icon::Close),
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.calendar.chosen = None;
                            this.calendar.sessions = 0;
                            cx.notify();
                        })),
                    )
                }),
        );
        for (place, session) in sessions.iter().take(limit).enumerate() {
            let Some(index) = (self.data.games.iter()).position(|g| g.id == session.game) else {
                continue;
            };
            let Some(meta) = self.card_meta.get(index).cloned() else {
                continue;
            };
            let clock = |local: i64| {
                let minutes = local.rem_euclid(86_400) / 60;
                format!("{:02}:{:02}", minutes / 60, minutes % 60)
            };
            let when = format!(
                "{} – {}",
                clock(session.started_local),
                clock(session.started_local + session.seconds)
            );
            let when = if chosen.is_some() {
                when
            } else {
                format!("{} · {when}", written(day_of(session.started_local)))
            };
            list = list.child(session_row(
                self.small_cover(&meta),
                (place, &session.game),
                [meta.title.clone(), when, long_time(session.seconds)],
                theme,
                cx,
            ));
        }
        list.when(sessions.len() > limit, |d| {
            d.child(
                div().flex().pt(SPACE_2).child(
                    btn_compact(
                        "calendar-more",
                        theme,
                        t!("achievements.show_more", count = sessions.len() - limit),
                        Some(Icon::ArrowDown),
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.calendar.sessions += 30;
                        cx.notify();
                    })),
                ),
            )
        })
    }
}

fn session_row(
    cover: AnyElement,
    (place, game): (usize, &str),
    [title, when, long]: [String; 3],
    theme: &ThemeTokens,
    cx: &mut Context<BohcaApp>,
) -> AnyElement {
    let hover = theme.glass;
    let game = game.to_owned();
    div()
        .id(("session", place))
        .reach(Role::Button, format!("{title}, {when}, {long}"))
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .gap(SPACE_4)
        .px(SPACE_2)
        .py(px(6.0))
        .rounded(RADIUS_SM)
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .on_click(cx.listener(move |this, _, _, cx| this.open_game_details(game.clone(), cx)))
        .child(div().w(px(32.0)).h(px(44.0)).flex_shrink_0().child(cover))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(2.0))
                .child(
                    div()
                        .truncate()
                        .text_size(TEXT_MD)
                        .text_color(theme.text)
                        .child(title),
                )
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(theme.text_muted)
                        .child(when),
                ),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_size(TEXT_BASE)
                .text_color(theme.text_muted)
                .child(long),
        )
        .into_any_element()
}

fn summary(activity: &Activity) -> [Figure; 4] {
    let seconds = activity.seconds(Day::MIN..=Day::MAX);
    let played = activity.days.values().filter(|d| d.seconds > 0).count();
    let (longest, current) = activity.streaks();
    let best = activity.days.iter().max_by_key(|(_, total)| total.seconds);
    [
        (
            t!("calendar.playtime"),
            long_time(seconds),
            t!("calendar.sessions", count = activity.sessions.len()),
        ),
        (
            t!("calendar.days_played"),
            played.to_string(),
            t!(
                "calendar.a_day_on_average",
                time = long_time(seconds / played.max(1) as i64)
            ),
        ),
        (
            t!("calendar.longest_streak"),
            t!("calendar.days", days = longest),
            match current {
                0 => t!("calendar.none_right_now").into(),
                days => t!("calendar.now", days = days),
            },
        ),
        match best {
            Some((day, total)) if total.seconds > 0 => (
                t!("calendar.longest_day"),
                long_time(total.seconds),
                written(*day),
            ),
            _ => (t!("calendar.longest_day"), "–".into(), String::new()),
        },
    ]
}

/// The days the calendar can show.
pub(crate) fn calendar_days(today: Day) -> (Day, Day) {
    (today - weekday(today) + 7 - DAYS, today)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_calendar_fits_the_window() {
        for width in [300.0, 500.0, 700.0, 860.0, 1_224.0, 3_000.0] {
            let (weeks, cell) = fitting(width);
            assert!((SMALLEST..=LARGEST).contains(&cell));
            assert!(LABELS + weeks as f32 * (cell + GAP) <= width, "{width}");
        }
        assert_eq!(fitting(1_224.0).0, WEEKS);
        let (first, last) = calendar_days(20_815);
        assert_eq!((weekday(first), last), (0, 20_815));
        assert_eq!(last - first, 364);
    }

    #[test]
    fn times_are_told_in_hours_and_minutes() {
        assert_eq!(long_time(20), "under a minute");
        assert_eq!(long_time(2_700), "45 min");
        assert_eq!(long_time(7_200), "2 h");
        assert_eq!(long_time(12_000), "3 h 20 min");
        assert_eq!(long_time(100 * 3_600 + 60), "100 h");
    }
}
