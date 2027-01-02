//! On which days of the week and at which hours the person plays, as two small bar charts.
use super::{
    calendar::long_time,
    components::{section_title, tip},
    theme::{TEXT_BASE, TEXT_XS, ThemeTokens},
};
use bohca_core::{activity::Rhythm, t};
use gpui::{div, prelude::*, px};

const HEIGHT: f32 = 110.0;
/// A bar that stands for anything at all can be seen.
const SMALLEST: f32 = 3.0;

fn weekdays() -> [&'static str; 7] {
    [
        t!("calendar.mon"),
        t!("calendar.tue"),
        t!("calendar.wed"),
        t!("calendar.thu"),
        t!("calendar.fri"),
        t!("calendar.sat"),
        t!("calendar.sun"),
    ]
}

/// "20:00–21:00"
fn hour(of: usize) -> String {
    format!("{of:02}:00–{:02}:00", (of + 1) % 24)
}

struct Bar {
    /// Below the bar; empty where there is no room.
    sign: String,
    /// What it says when it is pointed at, without the time.
    name: String,
    seconds: i64,
}

pub(super) fn render_rhythm(rhythm: &Rhythm, wide: bool, theme: &ThemeTokens) -> gpui::Div {
    let days = (weekdays().into_iter().zip(rhythm.weekdays)).map(|(name, seconds)| Bar {
        sign: name.into(),
        name: name.into(),
        seconds,
    });
    let hours = rhythm
        .hours
        .into_iter()
        .enumerate()
        .map(|(of, seconds)| Bar {
            sign: if of % 6 == 0 {
                format!("{of:02}:00")
            } else {
                String::new()
            },
            name: hour(of),
            seconds,
        });
    div()
        .flex()
        .when(wide, |d| d.flex_row())
        .when(!wide, |d| d.flex_col())
        .w_full()
        .gap(px(56.0))
        .child(chart(
            "weekday",
            t!("rhythm.days"),
            days.collect(),
            8.0,
            wide,
            theme,
        ))
        .child(chart(
            "hour",
            t!("rhythm.hours"),
            hours.collect(),
            2.0,
            wide,
            theme,
        ))
}

fn chart(
    id: &'static str,
    title: &'static str,
    bars: Vec<Bar>,
    gap: f32,
    wide: bool,
    theme: &ThemeTokens,
) -> gpui::Div {
    let most = bars.iter().map(|bar| bar.seconds).max().unwrap_or(0).max(1);
    let best = bars.iter().find(|bar| bar.seconds == most);
    let note = best.map(|bar| {
        t!(
            "rhythm.most",
            when = bar.name,
            time = long_time(bar.seconds)
        )
    });
    let mut row = div().flex().flex_row().w_full().gap(px(gap));
    for (place, bar) in bars.iter().enumerate() {
        let height = match bar.seconds {
            0 => 0.0,
            seconds => (HEIGHT * seconds as f32 / most as f32).max(SMALLEST),
        };
        let hover = theme.glass;
        let time = match bar.seconds {
            0 => t!("calendar.nothing_played").to_owned(),
            seconds => long_time(seconds),
        };
        row = row.child(
            div()
                // The whole column can be pointed at, not only a low bar.
                .id((id, place))
                .tooltip(tip(format!("{} · {time}", bar.name)))
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(6.0))
                .rounded(px(4.0))
                .hover(move |s| s.bg(hover))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .justify_end()
                        .h(px(HEIGHT))
                        .border_b_1()
                        .border_color(theme.border_subtle)
                        .child(
                            div()
                                .w_full()
                                .max_w(px(40.0))
                                .h(px(height))
                                .rounded_t(px(4.0))
                                .bg(if bar.seconds == most {
                                    theme.accent
                                } else {
                                    theme.accent.opacity(0.5)
                                }),
                        ),
                )
                .child(
                    div()
                        .h(px(16.0))
                        // Hours are narrower than what they are called.
                        .whitespace_nowrap()
                        .text_size(TEXT_XS)
                        .text_color(theme.text_muted)
                        .child(bar.sign.clone()),
                ),
        );
    }
    div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .when(wide, |d| d.flex_1().min_w_0())
        .when(!wide, |d| d.w_full())
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(section_title(theme, title))
                .children(note.map(|note| {
                    div()
                        .text_size(TEXT_BASE)
                        .text_color(theme.text_muted)
                        .child(note)
                })),
        )
        .child(row)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_hour_of_the_day_ends_at_midnight() {
        assert_eq!(hour(8), "08:00–09:00");
        assert_eq!(hour(23), "23:00–00:00");
        assert_eq!(weekdays().len(), Rhythm::default().weekdays.len());
    }
}
