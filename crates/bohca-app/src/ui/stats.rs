use crate::ui::{
    BohcaApp,
    assets::Icon,
    components::{
        btn_primary, btn_standard, progress_bar, provider_mark, section_group, surface_card,
    },
    state::Surface,
    theme::{
        RADIUS_MD, RADIUS_SM, RADIUS_SURFACE, SPACE_1, SPACE_2, SPACE_3, SPACE_4, SPACE_5,
        ThemeTokens,
    },
};
use gpui::{Context, FontWeight, Hsla, SharedString, Window, div, prelude::*, px, relative};

impl BohcaApp {
    pub(super) fn render_stats(
        &self,
        theme: &ThemeTokens,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut root = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .p(SPACE_5)
            .gap(SPACE_3)
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap(SPACE_3)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(22.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme.text)
                                    .child("Library Statistics & Analytics"),
                            )
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(theme.text_muted)
                                    .child("Comprehensive breakdown of your unified multi-store catalog, backlog hours, and storefront distribution."),
                            ),
                    )
                    .child(
                        btn_standard("stats-back", theme, "Library", Some(Icon::Back), false)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.surface = Surface::Library;
                                cx.notify();
                            })),
                    ),
            );

        let stats = &self.summary.stats;
        let total_games = stats.total_games;
        if total_games == 0 {
            return root.child(
                surface_card(theme).child(
                    div()
                        .text_size(px(14.0))
                        .text_color(theme.text_muted)
                        .child("Your library is currently empty. Connect your storefront accounts or scan local games to see analytics."),
                ),
            );
        }

        let installed_games = stats.installed_games;
        let installed_pct = (installed_games as f32 / total_games as f32 * 100.0).round() as u32;
        let total_playtime_hours = stats.total_playtime_secs / 3600;
        let total_playtime_days = total_playtime_hours / 24;
        let backlog_hours = stats.backlog_main_secs / 3600;
        let backlog_days = backlog_hours / 24;

        // 1. KPI Cards Row
        let kpi_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(SPACE_3)
            .w_full()
            .child(kpi_card(
                theme,
                "TOTAL GAMES",
                total_games.to_string(),
                format!(
                    "{} uninstalled",
                    total_games.saturating_sub(installed_games)
                ),
                theme.accent,
            ))
            .child(kpi_card(
                theme,
                "INSTALLED",
                installed_games.to_string(),
                format!("{installed_pct}% of library"),
                theme.installed_green,
            ))
            .child(kpi_card(
                theme,
                "PLAYTIME LOGGED",
                format!("{total_playtime_hours} hrs"),
                format!("~{total_playtime_days} days total"),
                theme.accent_text,
            ))
            .child(kpi_card(
                theme,
                "BACKLOG ESTIMATE",
                format!("{backlog_hours} hrs"),
                format!("{backlog_days} days · {} HLTB games", stats.games_with_hltb),
                theme.warning_text,
            ));

        // 2. Storefront Distribution
        let total_records: usize = stats
            .store_counts
            .iter()
            .map(|(_, t, _)| *t)
            .sum::<usize>()
            .max(1);
        let mut seg_bar = div()
            .flex()
            .flex_row()
            .w_full()
            .h(px(14.0))
            .rounded(px(7.0))
            .overflow_hidden()
            .bg(theme.extreme_bg);
        for &(source, count, _) in &stats.store_counts {
            let frac = count as f32 / total_records as f32;
            seg_bar = seg_bar.child(
                div()
                    .h_full()
                    .w(relative(frac))
                    .bg(ThemeTokens::store_color(source)),
            );
        }

        let mut store_cards = div().flex().flex_row().flex_wrap().gap(SPACE_2).w_full();
        for &(source, total, installed) in &stats.store_counts {
            let color = ThemeTokens::store_color(source);
            store_cards = store_cards.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .flex_1()
                    .min_w(px(210.0))
                    .p(SPACE_3)
                    .gap(SPACE_2)
                    .rounded(RADIUS_MD)
                    .bg(theme.extreme_bg)
                    .border_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(SPACE_2)
                            .child(provider_mark(source, 20.0, theme.text_muted))
                            .child(div().size(px(8.0)).rounded(px(4.0)).bg(color))
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text)
                                    .child(source.name()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_end()
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme.text)
                                    .child(format!("{total} titles")),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(if installed > 0 {
                                        theme.installed_green
                                    } else {
                                        theme.text_muted
                                    })
                                    .child(format!("{installed} installed")),
                            ),
                    ),
            );
        }

        let store_group = section_group(
            theme,
            "Storefront Distribution",
            "Games across each linked store and local client",
        )
        .child(seg_bar)
        .child(store_cards);

        // 3. HowLongToBeat Backlog & Time Investment
        let hltb_pills = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(SPACE_2)
            .child(kpi_pill(
                theme,
                "Main Story Total",
                format!("{} hrs", stats.backlog_main_secs / 3600),
            ))
            .child(kpi_pill(
                theme,
                "Main + Extra Total",
                format!("{} hrs", stats.backlog_extra_secs / 3600),
            ))
            .child(kpi_pill(
                theme,
                "Completionist Total",
                format!("{} hrs", stats.backlog_comp_secs / 3600),
            ));

        let buckets = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(SPACE_2)
            .child(duration_tag(
                theme,
                "Quick Bites (< 5h)",
                stats.quick_bites,
                theme.installed_green,
            ))
            .child(duration_tag(
                theme,
                "Short (5–15h)",
                stats.short_games,
                theme.accent_text,
            ))
            .child(duration_tag(
                theme,
                "Medium (15–40h)",
                stats.medium_games,
                theme.accent,
            ))
            .child(duration_tag(
                theme,
                "Long (40–100h)",
                stats.long_games,
                theme.warning_text,
            ))
            .child(duration_tag(
                theme,
                "Endless (> 100h)",
                stats.epic_games,
                theme.error_text,
            ));

        let hltb_group = section_group(
            theme,
            "HowLongToBeat Backlog & Time Investment",
            "Community completion time distribution across your catalog",
        )
        .child(hltb_pills)
        .child(buckets);

        // 4. Library Quality & Coverage
        let quality_group = section_group(
            theme,
            "Library Quality & Coverage",
            "Artwork, descriptions, and structured metadata coverage",
        )
        .child(coverage_row(
            theme,
            "Cover Artwork (Grids)",
            stats.grids,
            total_games,
        ))
        .child(coverage_row(
            theme,
            "Hero Backgrounds",
            stats.heroes,
            total_games,
        ))
        .child(coverage_row(theme, "Clear Logos", stats.logos, total_games))
        .child(coverage_row(
            theme,
            "Descriptions",
            stats.descriptions,
            total_games,
        ))
        .child(
            div().pt(SPACE_1).child(
                btn_primary(
                    "stats-fill-missing",
                    theme,
                    "Fill Missing Metadata & Artwork",
                    Some(Icon::Download),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let ids = this.data.games.iter().map(|g| g.id.clone()).collect();
                    this.fill_missing(ids, true);
                    cx.notify();
                })),
            ),
        );

        root = root.child(
            div()
                .id("stats-scroll")
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .pr(SPACE_1)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_shrink_0()
                        .w_full()
                        .gap(SPACE_4)
                        .child(kpi_row)
                        .child(store_group)
                        .child(hltb_group)
                        .child(quality_group),
                ),
        );
        root
    }
}

fn kpi_card(
    theme: &ThemeTokens,
    label: &'static str,
    value: String,
    subtitle: String,
    accent: Hsla,
) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(210.0))
        .rounded(RADIUS_SURFACE)
        .overflow_hidden()
        .bg(theme.faint_bg)
        .border_1()
        .border_color(theme.border)
        .child(div().w_full().h(px(3.0)).bg(accent))
        .child(
            div()
                .flex()
                .flex_col()
                .p(SPACE_4)
                .gap(px(4.0))
                .child(
                    div()
                        .text_size(px(11.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.text_muted)
                        .child(label),
                )
                .child(
                    div()
                        .text_size(px(24.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.text)
                        .child(value),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(theme.text_muted)
                        .child(subtitle),
                ),
        )
}

fn kpi_pill(theme: &ThemeTokens, label: &'static str, value: String) -> gpui::Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(SPACE_2)
        .px(SPACE_3)
        .py(SPACE_2)
        .rounded(RADIUS_MD)
        .bg(theme.extreme_bg)
        .border_1()
        .border_color(theme.border)
        .child(
            div()
                .text_size(px(12.5))
                .text_color(theme.text_muted)
                .child(label),
        )
        .child(
            div()
                .text_size(px(14.0))
                .font_weight(FontWeight::BOLD)
                .text_color(theme.text)
                .child(value),
        )
}

fn duration_tag(theme: &ThemeTokens, title: &'static str, count: usize, color: Hsla) -> gpui::Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(SPACE_2)
        .px(SPACE_3)
        .py(px(6.0))
        .rounded(RADIUS_SM)
        .bg(theme.extreme_bg)
        .border_1()
        .border_color(theme.border)
        .child(div().size(px(8.0)).rounded(px(4.0)).bg(color))
        .child(
            div()
                .text_size(px(12.5))
                .text_color(theme.text)
                .child(title),
        )
        .child(
            div()
                .text_size(px(12.5))
                .font_weight(FontWeight::BOLD)
                .text_color(theme.text)
                .child(count.to_string()),
        )
}

fn coverage_row(theme: &ThemeTokens, label: &'static str, have: usize, total: usize) -> gpui::Div {
    let frac = if total > 0 {
        have as f32 / total as f32
    } else {
        0.0
    };
    let pct = (frac * 100.0).round() as u32;
    div()
        .flex()
        .flex_col()
        .gap(SPACE_1)
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(theme.text)
                        .child(label),
                )
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(theme.text_muted)
                        .child(SharedString::from(format!("{have} / {total} ({pct}%)"))),
                ),
        )
        .child(progress_bar(theme, frac, 8.0))
}
