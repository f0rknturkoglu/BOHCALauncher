//! Sums up a game that is over: how long it was, what was unlocked and how it ran.
use super::{
    BohcaApp,
    assets::Icon,
    cards::format_playtime,
    components::{btn_compact, btn_icon, surface_elevated},
    reach::Reach,
    theme::{SPACE_2, SPACE_3, TEXT_BASE, TEXT_LG, TEXT_SM, ThemeTokens},
};
use crate::worker::{Command, GameOver};
use bohca_core::{
    achievements::{Achievement, AchievementSet},
    t,
};
use gpui::{AnyElement, Context, FontWeight, MouseButton, div, prelude::*, px};

/// More would make the card larger than what was played.
const MOST_SHOWN: usize = 4;

pub(super) struct AfterGame {
    over: GameOver,
    title: String,
    unlocked: Vec<Achievement>,
}

impl AfterGame {
    pub(super) fn is_of(&self, game: &str) -> bool {
        self.over.game == game
    }
}

/// What was unlocked since then, newest first. The same game in two stores counts once.
fn unlocked_since(sets: &[AchievementSet], started: i64) -> Vec<Achievement> {
    let mut fresh: Vec<Achievement> = (sets.iter())
        .map(|set| {
            (set.items.iter())
                .filter(|item| item.unlocked && item.unlocked_at.is_some_and(|at| at >= started))
                .cloned()
                .collect::<Vec<_>>()
        })
        .max_by_key(Vec::len)
        .unwrap_or_default();
    fresh.sort_by_key(|item| std::cmp::Reverse(item.unlocked_at));
    fresh
}

pub(super) fn played(seconds: i64) -> String {
    let (hours, minutes) = (seconds / 3600, seconds % 3600 / 60);
    if hours > 0 {
        t!("after.hours_and_minutes", hours = hours, minutes = minutes)
    } else {
        format_playtime(minutes.max(1)).unwrap_or_default()
    }
}

impl BohcaApp {
    /// A game that was started here was closed. Whatever fills the screen now is left alone.
    pub(super) fn on_game_gone(&mut self, game: &str) {
        if self.settings.front_after_game
            && !self.smoke.enabled
            && self.playing.iter().all(|other| other == game)
            && !bohca_platform_windows::overlay::screen_is_taken()
        {
            self.in_tray = false;
            self.hiding = false;
            bohca_platform_windows::bring_to_front(self.native_window);
        }
    }

    pub(super) fn on_game_over(&mut self, over: GameOver, cx: &mut Context<Self>) {
        if !self.settings.sum_up_after_game {
            return;
        }
        let Some(title) = (self.data.games.iter())
            .find(|game| game.id == over.game)
            .map(|game| game.title.clone())
        else {
            return;
        };
        if self.couch.is_some() {
            let text = t!(
                "after.in_a_line",
                title = title,
                time = played(over.seconds),
                total = played(over.total)
            );
            return self.show_toast(text, None, cx);
        }
        self.send(Command::Achievements(Some(over.game.clone())));
        self.after_game = Some(AfterGame {
            over,
            title,
            unlocked: Vec::new(),
        });
        cx.notify();
    }

    /// The stores tell about achievements a while after the game.
    pub(super) fn ask_what_was_unlocked(&mut self) {
        if let Some(after) = &self.after_game {
            let game = after.over.game.clone();
            self.send(Command::Achievements(Some(game)));
        }
    }

    pub(super) fn sum_up_achievements(&mut self, game: &str, sets: &[AchievementSet]) {
        if let Some(after) = &mut self.after_game
            && after.is_of(game)
        {
            after.unlocked = unlocked_since(sets, after.over.started);
        }
    }

    pub(super) fn render_after_game(
        &mut self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let after = self.after_game.as_ref()?;
        let (over, title) = (after.over.clone(), after.title.clone());
        let unlocked = after.unlocked.clone();
        let muted = |text: String| {
            div()
                .text_size(TEXT_SM)
                .text_color(theme.text_muted)
                .child(text)
        };
        let count = unlocked.len();
        let mut list = div().flex().flex_col().gap(px(6.0));
        for achievement in unlocked.iter().take(MOST_SHOWN) {
            list = list.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_2)
                    .child(self.achievement_icon(achievement, theme, 30.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(TEXT_SM)
                            .text_color(theme.text)
                            .child(achievement.name.clone()),
                    ),
            );
        }
        let busy = self.is_busy() && !self.notifications_open;
        Some(
            surface_elevated(theme)
                .id("after-game")
                .occlude()
                .absolute()
                .right(px(20.0))
                .bottom(px(if busy { 76.0 } else { 20.0 }))
                .w(px(340.0))
                .gap(SPACE_3)
                .p(px(16.0))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_start()
                        .gap(SPACE_2)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(TEXT_SM)
                                        .text_color(theme.text_muted)
                                        .child(title),
                                )
                                .child(
                                    div()
                                        .text_size(TEXT_LG)
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(theme.text)
                                        .child(t!("after.played", time = played(over.seconds))),
                                )
                                .when(over.total > over.seconds, |d| {
                                    d.child(muted(t!("after.in_total", time = played(over.total))))
                                }),
                        )
                        .child(
                            btn_icon("after-close", theme, Icon::Close, 28.0, false)
                                .named(t!("common.close"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.after_game = None;
                                    cx.notify();
                                })),
                        ),
                )
                .children(over.rate.map(|rate| {
                    muted(t!(
                        "frames.figures",
                        average = format!("{:.0}", rate.average),
                        low = format!("{:.0}", rate.low)
                    ))
                }))
                .when(count > 0, |d| {
                    d.child(
                        div()
                            .text_size(TEXT_BASE)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(t!("after.unlocked", count = count)),
                    )
                    .child(list)
                    .when(count > MOST_SHOWN, |d| {
                        d.child(muted(t!("after.and_more", count = count - MOST_SHOWN)))
                    })
                })
                .child(
                    div().flex().flex_row().child(
                        btn_compact(
                            "after-open",
                            theme,
                            t!("common.open_game_page"),
                            Some(Icon::Info),
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.after_game = None;
                            this.open_game_details(over.game.clone(), cx);
                        })),
                    ),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bohca_core::{Source, achievements::Origin};

    fn item(key: &str, unlocked: bool, at: Option<i64>) -> Achievement {
        Achievement {
            key: key.into(),
            name: key.into(),
            description: String::new(),
            hidden: false,
            icon: String::new(),
            icon_locked: String::new(),
            unlocked,
            unlocked_at: at,
            rarity: None,
            mark: None,
        }
    }

    #[test]
    fn only_what_was_unlocked_in_this_session_is_told_and_only_once() {
        let set = |source: Source, items: Vec<Achievement>| AchievementSet {
            source,
            source_id: "1".into(),
            origin: Origin::SteamClient,
            read_at: 0,
            items,
        };
        let sets = [
            set(Source::Gog, vec![item("new", true, Some(120))]),
            set(
                Source::Steam,
                vec![
                    item("old", true, Some(50)),
                    item("first", true, Some(110)),
                    item("locked", false, None),
                    item("nobody knows when", true, None),
                    item("last", true, Some(130)),
                ],
            ),
        ];
        let names: Vec<_> = (unlocked_since(&sets, 100).iter())
            .map(|item| item.key.clone())
            .collect();
        assert_eq!(names, ["last", "first"]);
        assert!(unlocked_since(&[], 100).is_empty());
    }
}
