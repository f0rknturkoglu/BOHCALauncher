use crate::ui::{
    BohcaApp,
    assets::Icon,
    components::{
        btn_primary, btn_standard, display_text, page_header, progress_bar, provider_mark,
        section_title,
    },
    state::StatsSnapshot,
    theme::{
        GUTTER, RADIUS_PILL, SPACE_2, SPACE_3, SPACE_4, TEXT_BASE, TEXT_MD, TITLEBAR_HEIGHT,
        ThemeTokens,
    },
};
use bohca_core::t;
use gpui::{Context, FontWeight, Hsla, Window, div, prelude::*, px, relative};

impl BohcaApp {
    pub(super) fn render_stats(
        &mut self,
        theme: &ThemeTokens,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let viewport_w: f32 = window.viewport_size().width.into();
        let content_w = (viewport_w - self.rail_width()).min(1280.0) - 2.0 * GUTTER;
        let calendar = self.render_calendar(content_w, theme, cx);
        let stats = &self.summary.stats;
        let wide = viewport_w - self.rail_width() >= 1000.0;

        let body = if stats.total_games == 0 {
            div()
                .text_size(px(15.0))
                .text_color(theme.text_muted)
                .child(t!("stats.add_some_games_first_playtime_store"))
        } else {
            let columns = div()
                .flex()
                .when(wide, |d| d.flex_row().items_start())
                .when(!wide, |d| d.flex_col())
                .w_full()
                .gap(px(56.0))
                .child(half(wide, store_section(theme, stats)))
                .child(half(wide, backlog_section(theme, stats)));
            div()
                .flex()
                .flex_col()
                .w_full()
                .gap(px(52.0))
                .child(headline(theme, stats))
                .child(calendar)
                .child(columns)
                .child(self.coverage_section(theme, stats, cx))
        };

        div()
            .id("stats-scroll")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .max_w(px(1280.0))
                    .pt(px(TITLEBAR_HEIGHT + 12.0))
                    .px(px(GUTTER))
                    .pb(px(64.0))
                    .gap(px(40.0))
                    .child(
                        page_header(theme, t!("common.stats"), "").child(
                            btn_standard(
                                "stats-review",
                                theme,
                                t!("review.look_back"),
                                Some(Icon::Star),
                                false,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.open_review(None, cx))),
                        ),
                    )
                    .child(body),
            )
    }

    fn coverage_section(
        &self,
        theme: &ThemeTokens,
        stats: &StatsSnapshot,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let total = stats.total_games;
        let complete = [stats.grids, stats.heroes, stats.logos, stats.descriptions]
            .iter()
            .all(|&have| have >= total);
        let mut row = div().flex().flex_row().flex_wrap().w_full().gap(px(36.0));
        for (label, have) in [
            (t!("common.covers"), stats.grids),
            (t!("stats.backdrops"), stats.heroes),
            (t!("stats.logos"), stats.logos),
            (t!("common.descriptions"), stats.descriptions),
        ] {
            row = row.child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(170.0))
                    .gap(px(10.0))
                    .child(label_value(
                        theme,
                        label,
                        t!("stats.have_of_total", have = have, total = total),
                    ))
                    .child(progress_bar(theme, have as f32 / total as f32, 6.0)),
            );
        }
        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(20.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(SPACE_3)
                    .child(section_title(theme, t!("stats.artwork_and_descriptions")))
                    .when(!complete && !self.settings.offline, |d| {
                        d.child(
                            btn_primary(
                                "stats-fill-missing",
                                theme,
                                t!("common.fill_in_whats_missing"),
                                Some(Icon::Download),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                let ids = this.data.games.iter().map(|g| g.id.clone()).collect();
                                this.fill_missing(ids, true);
                                cx.notify();
                            })),
                        )
                    }),
            )
            .child(row)
    }
}

fn half(wide: bool, section: gpui::Div) -> gpui::Div {
    if wide {
        section.flex_1().min_w_0()
    } else {
        section.w_full()
    }
}

fn label_value(theme: &ThemeTokens, label: &'static str, value: String) -> gpui::Div {
    div()
        .flex()
        .flex_row()
        .items_baseline()
        .justify_between()
        .gap(SPACE_3)
        .child(div().text_size(TEXT_MD).text_color(theme.text).child(label))
        .child(
            div()
                .text_size(TEXT_BASE)
                .text_color(theme.text_muted)
                .child(value),
        )
}

fn hours(seconds: i64) -> String {
    let digits = (seconds / 3600).to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    t!("stats.hours_total", hours = out)
}

fn headline(theme: &ThemeTokens, stats: &StatsSnapshot) -> gpui::Div {
    let installed_pct =
        (stats.installed_games as f32 / stats.total_games.max(1) as f32 * 100.0).round() as u32;
    let figures_of_library: [Figure; 4] = [
        (
            t!("common.games"),
            stats.total_games.to_string(),
            t!("stats.across_stores", stores = stats.store_counts.len()),
        ),
        (
            t!("common.installed"),
            stats.installed_games.to_string(),
            t!("stats.of_your_library", percent = installed_pct),
        ),
        (
            t!("stats.played"),
            hours(stats.total_playtime_secs),
            match stats.total_playtime_secs / 86_400 {
                0 => t!("stats.less_than_a_full_day").into(),
                1 => t!("stats.one_full_day").into(),
                days => t!("stats.full_days", days = days),
            },
        ),
        (
            t!("stats.backlog"),
            hours(stats.backlog_main_secs),
            t!(
                "stats.main_stories_games_timed",
                games = stats.games_with_hltb
            ),
        ),
    ];
    figures(theme, LARGE_FIGURES, figures_of_library)
}

pub(super) const LARGE_FIGURES: f32 = 46.0;

/// A label, the number and what it means.
pub(super) type Figure = (&'static str, String, String);

/// Numbers set large, straight on the canvas.
pub(super) fn figures<const N: usize>(
    theme: &ThemeTokens,
    size: f32,
    figures: [Figure; N],
) -> gpui::Div {
    let mut row = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .w_full()
        .gap_x(px(36.0))
        .gap_y(px(28.0));
    for (label, value, note) in figures {
        row = row.child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(180.0))
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(TEXT_MD)
                        .text_color(theme.text_muted)
                        .child(label),
                )
                .child(display_text(size, theme.text, value))
                .child(
                    div()
                        .text_size(TEXT_BASE)
                        .text_color(theme.text_muted)
                        .child(note),
                ),
        );
    }
    row
}

fn bar(theme: &ThemeTokens, fraction: f32, color: Hsla) -> gpui::Div {
    div()
        .flex_1()
        .h(px(8.0))
        .rounded(RADIUS_PILL)
        .bg(theme.glass)
        .when(fraction > 0.0, |d| {
            d.child(
                div()
                    .h_full()
                    .w(relative(fraction.clamp(0.02, 1.0)))
                    .rounded(RADIUS_PILL)
                    .bg(color),
            )
        })
}

fn store_section(theme: &ThemeTokens, stats: &StatsSnapshot) -> gpui::Div {
    let largest = stats
        .store_counts
        .iter()
        .map(|(_, total, _)| *total)
        .max()
        .unwrap_or(1)
        .max(1);
    let mut section = div()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(section_title(theme, t!("stats.where_your_games_live")));
    for &(source, total, installed) in &stats.store_counts {
        section = section.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(SPACE_4)
                .child(provider_mark(source, 20.0, theme.text_muted))
                .child(
                    div()
                        .w(px(132.0))
                        .flex_shrink_0()
                        .truncate()
                        .text_size(TEXT_MD)
                        .text_color(theme.text)
                        .child(source.name()),
                )
                .child(bar(
                    theme,
                    total as f32 / largest as f32,
                    ThemeTokens::store_color(source),
                ))
                .child(
                    div()
                        .w(px(118.0))
                        .flex_shrink_0()
                        .flex()
                        .flex_row()
                        .items_baseline()
                        .justify_end()
                        .gap(SPACE_2)
                        .child(
                            div()
                                .text_size(TEXT_BASE)
                                .text_color(theme.text_muted)
                                .child(t!("common.installed_2", installed = installed)),
                        )
                        .child(
                            div()
                                .text_size(TEXT_MD)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                .child(total.to_string()),
                        ),
                ),
        );
    }
    section
}

fn backlog_section(theme: &ThemeTokens, stats: &StatsSnapshot) -> gpui::Div {
    let buckets = [
        (t!("stats.under_5_h"), stats.quick_bites),
        (t!("stats.5_to_15_h"), stats.short_games),
        (t!("stats.15_to_40_h"), stats.medium_games),
        (t!("stats.40_to_100_h"), stats.long_games),
        (t!("stats.over_100_h"), stats.epic_games),
    ];
    let section = div()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(section_title(theme, t!("stats.how_long_they_take")));
    if stats.games_with_hltb == 0 {
        return section.child(
            div()
                .text_size(TEXT_MD)
                .line_height(px(22.0))
                .text_color(theme.text_muted)
                .child(t!("stats.no_completion_times_yet_they_come")),
        );
    }
    let largest = buckets.iter().map(|(_, n)| *n).max().unwrap_or(1).max(1);
    let mut section = section;
    for (label, count) in buckets {
        section = section.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .h(px(20.0))
                .gap(SPACE_4)
                .child(
                    div()
                        .w(px(92.0))
                        .flex_shrink_0()
                        .text_size(TEXT_MD)
                        .text_color(theme.text)
                        .child(label),
                )
                .child(bar(theme, count as f32 / largest as f32, theme.accent))
                .child(
                    div()
                        .w(px(34.0))
                        .flex_shrink_0()
                        .text_right()
                        .text_size(TEXT_MD)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text)
                        .child(count.to_string()),
                ),
        );
    }
    section.child(
        div()
            .pt(px(4.0))
            .text_size(TEXT_BASE)
            .text_color(theme.text_muted)
            .child(t!(
                "stats.with_extras_to_finish_everything",
                extras = hours(stats.backlog_extra_secs),
                everything = hours(stats.backlog_comp_secs)
            )),
    )
}

#[cfg(test)]
mod tests {
    use super::hours;

    #[test]
    fn hours_group_thousands() {
        assert_eq!(hours(0), "0 h");
        assert_eq!(hours(999 * 3600), "999 h");
        assert_eq!(hours(1_234_567 * 3600), "1,234,567 h");
    }
}
