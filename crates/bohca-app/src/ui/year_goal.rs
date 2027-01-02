//! How many games the person wants to finish this year, with those that are.
use super::{
    BohcaApp,
    assets::Icon,
    components::{btn_compact, btn_icon, display_text, progress_bar, section_title, tip},
    reach::Reach,
    theme::{RADIUS_SM, SPACE_2, SPACE_3, TEXT_BASE, TEXT_MD, ThemeTokens},
};
use crate::worker::Command;
use bohca_core::{
    activity::{Day, date, written},
    edits::Status,
    goal::{MOST_A_YEAR, Pace, pace},
    t,
};
use gpui::{Context, Role, SharedString, div, prelude::*, px};

const SUGGESTED: [u32; 4] = [6, 12, 24, 52];
const MOST_COVERS: usize = 24;

impl BohcaApp {
    fn want_games_a_year(&mut self, goal: u32, cx: &mut Context<Self>) {
        self.settings.games_a_year = goal.min(MOST_A_YEAR);
        self.send(Command::Settings(Box::new(self.settings.clone())));
        cx.notify();
    }

    /// The games finished in the year of `today`, the last one first, by their place.
    fn finished_in_year(&self, today: Day) -> Vec<(Day, usize)> {
        let year = date(today).0;
        let mut finished: Vec<_> = (self.data.games.iter().enumerate())
            .filter_map(|(place, game)| Some((game.finished_on?, place)))
            .filter(|(day, _)| date(*day).0 == year)
            .collect();
        finished.sort_by_key(|(day, _)| std::cmp::Reverse(*day));
        finished
    }

    /// Nothing until it is known which day it is.
    pub(super) fn render_year_goal(
        &mut self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Div> {
        let today = self.calendar.activity.as_ref()?.today;
        let goal = self.settings.games_a_year;
        let muted = |text: String| {
            div()
                .max_w(px(720.0))
                .text_size(TEXT_BASE)
                .line_height(px(20.0))
                .text_color(theme.text_muted)
                .child(text)
        };
        let title = section_title(theme, t!("goal.title", year = date(today).0));
        let section = div().flex().flex_col().w_full().gap(px(16.0));
        let how = muted(t!("goal.how_it_counts", status = Status::Completed.label()));
        if goal == 0 {
            let mut choices = div().flex().flex_row().flex_wrap().gap(SPACE_2);
            for games in SUGGESTED {
                choices = choices.child(
                    btn_compact(
                        ("goal", games as usize),
                        theme,
                        t!("goal.games", count = games),
                        None,
                        false,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.want_games_a_year(games, cx))),
                );
            }
            return Some(
                section
                    .child(title)
                    .child(
                        div()
                            .text_size(TEXT_MD)
                            .text_color(theme.text)
                            .child(t!("goal.question")),
                    )
                    .child(choices)
                    .child(how),
            );
        }
        let finished = self.finished_in_year(today);
        let done = finished.len() as u32;
        let going = match pace(goal, done, today) {
            Pace::Reached => t!("goal.reached").to_owned(),
            Pace::Ahead(count) => t!("goal.ahead", count = count),
            Pace::OnTrack => t!("goal.on_track").to_owned(),
            Pace::Behind(count) => t!("goal.behind", count = count),
        };
        let step = |id: &'static str, icon, label: &'static str, to: u32| {
            btn_icon(id, theme, icon, 28.0, false)
                .named(label)
                .on_click(cx.listener(move |this, _, _, cx| this.want_games_a_year(to, cx)))
        };
        let tools = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(SPACE_2)
            // The last step down would take the goal away, which has a button of its own.
            .when(goal > 1, |d| {
                d.child(step(
                    "goal-less",
                    Icon::Minus,
                    t!("goal.one_less"),
                    goal - 1,
                ))
            })
            .child(step("goal-more", Icon::Plus, t!("goal.one_more"), goal + 1))
            .child(step("goal-none", Icon::Close, t!("goal.remove"), 0));
        let mut covers = div().flex().flex_row().flex_wrap().gap(px(10.0));
        for (day, place) in finished.iter().take(MOST_COVERS) {
            let Some(meta) = self.card_meta.get(*place).cloned() else {
                continue;
            };
            let label = format!("{} · {}", meta.title, written(*day));
            let cover = self.small_cover(&meta);
            covers = covers.child(
                div()
                    .id(SharedString::from(format!("finished-{}", meta.id)))
                    .reach(Role::Button, label.clone())
                    .tooltip(tip(label))
                    .w(px(64.0))
                    .h(px(90.0))
                    .rounded(RADIUS_SM)
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.85))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_game_details(meta.id.clone(), cx);
                    }))
                    .child(cover),
            );
        }
        Some(
            section
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(SPACE_3)
                        .child(title)
                        .child(tools),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_baseline()
                        .gap(SPACE_3)
                        .child(display_text(
                            34.0,
                            theme.text,
                            t!("stats.have_of_total", have = done, total = goal),
                        ))
                        .child(muted(going)),
                )
                .child(progress_bar(theme, done as f32 / goal as f32, 8.0))
                .map(|d| {
                    if finished.is_empty() {
                        d.child(how)
                    } else {
                        d.child(covers)
                    }
                }),
        )
    }
}
