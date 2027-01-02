//! Achievements of one game on its page, and of the whole library on a page of their own.
use super::{
    BohcaApp,
    assets::Icon,
    components::{
        btn_compact, btn_icon, gilded, icon_svg, page_header, progress_bar, provider_mark,
        section_title, segment, segmented,
    },
    details::{DetailTab, page_card},
    reach::Reach,
    state::{Surface, format_relative_time},
    stats::{LARGE_FIGURES, figures},
    theme::{
        GUTTER, RADIUS_CARD, RADIUS_SM, SPACE_2, SPACE_3, SPACE_4, TEXT_BASE, TEXT_MD, TEXT_SM,
        TITLEBAR_HEIGHT, ThemeTokens,
    },
};
use crate::worker::Command;
use bohca_core::{
    Game,
    achievements::{Achievement, AchievementSet, MOST_PINNED, Mark, Overview, Progress, Unlocked},
    i18n::{decimal, text},
    t,
};
use gpui::{AnyElement, Context, FontWeight, Role, SharedString, Window, div, img, prelude::*, px};
use std::collections::HashSet;

/// The page itself is not a list of its own, so long lists come in parts.
const STEP: usize = 60;
const ICON: f32 = 52.0;
/// How far a game has to be to count as nearly complete.
const NEARLY: f32 = 0.5;
const MOST_GAMES: usize = 12;
/// Buttons on a row that is not pointed at.
const FAINT: f32 = 0.35;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Shown {
    #[default]
    All,
    Unlocked,
    Locked,
}

#[derive(Default)]
pub(super) struct AchievementState {
    game: Option<(String, Vec<AchievementSet>)>,
    pub(super) overview: Option<Overview>,
    /// For the overview.
    asked: bool,
    shown: Shown,
    /// Which copy of the game, when it is in several stores.
    copy: usize,
    limit: usize,
    /// Secret ones the person chose to see.
    revealed: HashSet<String>,
}

impl AchievementState {
    /// Another game's page opens.
    fn start(&mut self, game: &str) {
        if self.game.as_ref().is_none_or(|(id, _)| id != game) {
            *self = Self {
                overview: self.overview.take(),
                asked: self.asked,
                game: Some((game.to_owned(), Vec::new())),
                ..Self::default()
            };
        }
    }
}

pub(super) fn count(progress: Progress) -> String {
    t!(
        "achievements.unlocked_of_total",
        unlocked = progress.unlocked,
        total = progress.total
    )
}

fn share_of_players(share: f32) -> String {
    let places = usize::from(share < 10.0);
    t!(
        "achievements.share_of_players",
        percent = decimal(f64::from(share), places)
    )
}

pub(super) fn when(achievement: &Achievement) -> SharedString {
    if achievement.is_by_hand() {
        return t!("achievements.by_hand").into();
    }
    match (achievement.unlocked, achievement.unlocked_at) {
        (true, Some(at)) => format_relative_time(at).into(),
        (true, None) => t!("achievements.unlocked").into(),
        (false, _) => t!("achievements.locked").into(),
    }
}

impl BohcaApp {
    /// New lists were read. What is on screen stays until they arrive.
    pub(super) fn on_achievements_changed(&mut self) {
        match self.selected.clone() {
            Some(game) if self.surface == Surface::GameDetails => {
                self.send(Command::Achievements(Some(game)));
            }
            _ => self.achievements.game = None,
        }
        if self.surface == Surface::Achievements {
            self.send(Command::Achievements(None));
        } else {
            self.achievements.overview = None;
            self.achievements.asked = false;
        }
    }

    pub(super) fn on_achievements(&mut self, game: String, sets: Vec<AchievementSet>) {
        // The number beside the game counts what was marked by hand too.
        let furthest = (sets.iter().map(AchievementSet::progress))
            .max_by(|a, b| a.share().total_cmp(&b.share()));
        if let Some(known) = self.data.games.iter_mut().find(|g| g.id == game)
            && known.achievements != furthest
        {
            known.achievements = furthest;
            self.refresh_summary();
        }
        if self.selected.as_ref() == Some(&game) {
            self.achievements.start(&game);
            self.achievements.game = Some((game, sets));
        }
    }

    /// How far a game is, for its first copy. Asks for it when it is not known yet.
    pub(super) fn achievement_progress(&mut self, game: &str) -> Option<Progress> {
        match &self.achievements.game {
            Some((id, sets)) if id == game => (sets.first())
                .map(AchievementSet::progress)
                .filter(|progress| progress.total > 0),
            _ => {
                self.achievements.start(game);
                self.send(Command::Achievements(Some(game.to_owned())));
                None
            }
        }
    }

    pub(super) fn achievement_icon(
        &mut self,
        achievement: &Achievement,
        theme: &ThemeTokens,
        size: f32,
    ) -> AnyElement {
        let secret =
            achievement.is_secret() && !self.achievements.revealed.contains(&achievement.key);
        let (url, faded) = match achievement {
            _ if secret => ("", false),
            a if a.unlocked => (a.icon.as_str(), false),
            a if a.icon_locked.is_empty() => (a.icon.as_str(), true),
            a => (a.icon_locked.as_str(), false),
        };
        let picture = self.remote_image("achievement-", url, 64, 64);
        let golden = achievement.unlocked && achievement.is_rare();
        let full = size;
        let size = if golden { full - 5.0 } else { full };
        let frame = div()
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .size(px(size))
            .rounded(RADIUS_SM)
            .overflow_hidden()
            .bg(if golden {
                theme.panel_fill
            } else {
                theme.glass
            });
        let frame = match picture {
            Some(picture) => frame
                .when(faded, |d| d.opacity(0.45))
                .child(img(picture).size_full().rounded(RADIUS_SM)),
            None => {
                let (icon, color) = if achievement.unlocked {
                    (Icon::Trophy, theme.accent_text)
                } else {
                    (Icon::Lock, theme.text_muted)
                };
                frame.child(icon_svg(icon, size * 0.46, color))
            }
        };
        if golden {
            return gilded(theme, full).child(frame).into_any_element();
        }
        frame.into_any_element()
    }

    pub(super) fn render_achievements_card(
        &mut self,
        game: &Game,
        theme: &ThemeTokens,
        width: f32,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let sets = match self.achievements.game.take() {
            Some((id, sets)) if id == game.id => sets,
            _ => {
                self.achievements.start(&game.id);
                self.send(Command::Achievements(Some(game.id.clone())));
                return page_card(theme);
            }
        };
        let card = match sets.get(self.achievements.copy).or(sets.first()) {
            Some(set) => self.achievement_list(set, &sets, theme, width, cx),
            None => page_card(theme),
        };
        self.achievements.game = Some((game.id.clone(), sets));
        card
    }

    fn achievement_list(
        &mut self,
        set: &AchievementSet,
        sets: &[AchievementSet],
        theme: &ThemeTokens,
        width: f32,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let progress = set.progress();
        let mut tools = div().flex().flex_row().flex_wrap().gap(SPACE_3);
        if sets.len() > 1 {
            let mut copies = segmented(theme);
            for (place, copy) in sets.iter().enumerate() {
                let label = copy.source.name();
                let selected = place == self.achievements.copy;
                copies = copies.child(
                    segment(("achievement-copy", place), theme, label, None, selected).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.achievements.copy = place;
                            this.achievements.limit = 0;
                            cx.notify();
                        }),
                    ),
                );
            }
            tools = tools.child(copies);
        }
        let mut filter = segmented(theme);
        for (shown, label) in [
            (Shown::All, "common.all"),
            (Shown::Unlocked, "achievements.unlocked"),
            (Shown::Locked, "achievements.locked"),
        ] {
            let selected = shown == self.achievements.shown;
            let id = ("achievement-filter", shown as usize);
            filter = filter.child(segment(id, theme, text(label), None, selected).on_click(
                cx.listener(move |this, _, _, cx| {
                    this.achievements.shown = shown;
                    this.achievements.limit = 0;
                    cx.notify();
                }),
            ));
        }
        let head = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(SPACE_4)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(section_title(theme, count(progress)))
                    .child(
                        div()
                            .text_size(TEXT_SM)
                            .text_color(theme.text_muted)
                            // Everyone may know where it comes from, as with metadata.
                            .child(format!(
                                "{} · {}",
                                set.origin.label(),
                                format_relative_time(set.read_at)
                            )),
                    ),
            )
            .child(tools.child(filter));

        let chosen: Vec<&Achievement> = (set.items.iter())
            .filter(|a| match self.achievements.shown {
                Shown::All => true,
                Shown::Unlocked => a.unlocked,
                Shown::Locked => !a.unlocked,
            })
            .collect();
        let limit = STEP + self.achievements.limit;
        let columns = if width >= 860.0 { 2 } else { 1 };
        let mut grid = div()
            .grid()
            .grid_cols(columns)
            .w_full()
            .gap_x(px(36.0))
            .gap_y(px(4.0));
        for (place, achievement) in chosen.iter().take(limit).enumerate() {
            grid = grid.child(self.achievement_row(place, achievement, set, theme, cx));
        }
        page_card(theme)
            .gap(SPACE_4)
            .child(head)
            .child(progress_bar(theme, progress.share(), 6.0))
            .map(|card| {
                if chosen.is_empty() {
                    let label = match self.achievements.shown {
                        Shown::Locked => t!("achievements.everything_is_unlocked"),
                        _ => t!("achievements.nothing_unlocked_yet"),
                    };
                    card.child(
                        div()
                            .py(SPACE_4)
                            .text_size(TEXT_MD)
                            .text_color(theme.text_muted)
                            .child(label),
                    )
                } else {
                    card.child(grid)
                }
            })
            .when(chosen.len() > limit, |card| {
                card.child(
                    div().flex().child(
                        btn_compact(
                            "achievements-more",
                            theme,
                            t!("achievements.show_more", count = chosen.len() - limit),
                            Some(Icon::ArrowDown),
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.achievements.limit += 4 * STEP;
                            cx.notify();
                        })),
                    ),
                )
            })
    }

    fn achievement_row(
        &mut self,
        place: usize,
        achievement: &Achievement,
        set: &AchievementSet,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let group = SharedString::from(format!("achievement-{place}"));
        let marks = self.mark_buttons(place, achievement, set, &group, theme, cx);
        let secret =
            achievement.is_secret() && !self.achievements.revealed.contains(&achievement.key);
        let (name, description): (SharedString, SharedString) = if secret {
            (
                t!("achievements.secret").into(),
                t!("achievements.click_to_reveal").into(),
            )
        } else {
            (
                achievement.name.clone().into(),
                achievement.description.clone().into(),
            )
        };
        let rarity = achievement.rarity.map(|share| {
            div()
                .text_size(TEXT_SM)
                .text_color(if achievement.is_rare() {
                    theme.accent_text
                } else {
                    theme.text_muted
                })
                .child(share_of_players(share))
        });
        let row = div()
            .group(group)
            .flex()
            .flex_row()
            .items_center()
            .min_w_0()
            .gap(px(14.0))
            .py(px(8.0))
            .child(self.achievement_icon(achievement, theme, ICON))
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
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if achievement.unlocked {
                                theme.text
                            } else {
                                theme.text_muted
                            })
                            .child(name.clone()),
                    )
                    .when(!description.is_empty(), |d| {
                        d.child(
                            div()
                                .line_clamp(2)
                                .text_size(TEXT_BASE)
                                .line_height(px(18.0))
                                .text_color(theme.text_muted)
                                .child(description),
                        )
                    }),
            )
            .child(marks)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_end()
                    .flex_shrink_0()
                    .gap(px(2.0))
                    .when(achievement.unlocked, |d| {
                        d.child(
                            div()
                                .text_size(TEXT_SM)
                                .text_color(theme.text)
                                .child(when(achievement)),
                        )
                    })
                    .children(rarity),
            );
        if !secret {
            return row.into_any_element();
        }
        let key = achievement.key.clone();
        let hover = theme.glass;
        row.id(("achievement-secret", place))
            .reach(Role::Button, t!("achievements.click_to_reveal"))
            .rounded(RADIUS_SM)
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.achievements.revealed.insert(key.clone());
                cx.notify();
            }))
            .into_any_element()
    }

    /// To go after a locked one, and to note what a store does not tell.
    fn mark_buttons(
        &self,
        place: usize,
        achievement: &Achievement,
        set: &AchievementSet,
        group: &SharedString,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let row = div().flex().flex_row().flex_shrink_0().gap(px(4.0));
        let full = set.items.iter().filter(|a| a.is_pinned()).count() >= MOST_PINNED;
        let button = |id: &'static str, icon, label: &'static str, to: Option<Mark>, seen: f32| {
            let (source, source_id) = (set.source, set.source_id.clone());
            let key = achievement.key.clone();
            btn_icon((id, place), theme, icon, 28.0, seen == 1.0)
                .named(label)
                .opacity(seen)
                .group_hover(group.clone(), |s| s.opacity(1.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    // A click on the row would show what a secret one is.
                    cx.stop_propagation();
                    if full && to == Some(Mark::Pinned) {
                        let why = t!("achievements.three_at_most").to_owned();
                        return this.show_toast(why, None, cx);
                    }
                    this.send(Command::MarkAchievement {
                        source,
                        source_id: source_id.clone(),
                        key: key.clone(),
                        mark: to,
                    });
                    cx.notify();
                }))
        };
        if achievement.is_by_hand() {
            let label = t!("achievements.take_mark_back");
            return row.child(button("unmark", Icon::Close, label, None, FAINT));
        }
        if achievement.unlocked {
            return row;
        }
        let pin = if achievement.is_pinned() {
            let label = t!("achievements.unpin");
            button("pin", Icon::PinFilled, label, None, 1.0)
        } else {
            let label = t!("achievements.pin");
            button("pin", Icon::Pin, label, Some(Mark::Pinned), FAINT)
        };
        let label = t!("achievements.mark_by_hand");
        let by_hand = Some(Mark::ByHand);
        row.child(pin)
            .child(button("mark", Icon::Check, label, by_hand, FAINT))
    }

    pub(super) fn render_achievement_hub(
        &mut self,
        theme: &ThemeTokens,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let width: f32 = window.viewport_size().width.into();
        let columns = match width - self.rail_width() {
            w if w >= 1180.0 => 3,
            w if w >= 760.0 => 2,
            _ => 1,
        };
        let overview = self.achievements.overview.take();
        if overview.is_none() && !std::mem::replace(&mut self.achievements.asked, true) {
            self.send(Command::Achievements(None));
        }
        let body = match &overview {
            Some(overview) if overview.unlocked > 0 => div()
                .flex()
                .flex_col()
                .w_full()
                .gap(px(48.0))
                .child(headline(theme, overview))
                .children(self.unlocked_section(
                    t!("achievements.after_these"),
                    &overview.pinned,
                    usize::MAX,
                    columns,
                    theme,
                    cx,
                ))
                .children(self.unlocked_section(
                    t!("achievements.recently_unlocked"),
                    &overview.recent,
                    if columns == 1 { 6 } else { 4 * columns },
                    columns,
                    theme,
                    cx,
                ))
                .children(self.games_section(
                    t!("achievements.nearly_complete"),
                    |p| !p.is_complete() && p.share() >= NEARLY,
                    overview,
                    columns,
                    theme,
                    cx,
                ))
                .children(self.unlocked_section(
                    t!("achievements.your_rarest"),
                    &overview.rarest,
                    if columns == 1 { 6 } else { 3 * columns },
                    columns,
                    theme,
                    cx,
                ))
                .children(self.games_section(
                    t!("achievements.everything_unlocked"),
                    Progress::is_complete,
                    overview,
                    columns,
                    theme,
                    cx,
                )),
            Some(_) => div()
                .max_w(px(620.0))
                .text_size(px(15.0))
                .line_height(px(24.0))
                .text_color(theme.text_muted)
                .child(t!("achievements.none_found_yet")),
            None => div(),
        };
        self.achievements.overview = overview;
        div()
            .id("achievements-scroll")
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
                        page_header(theme, t!("achievements.achievements"), "").child(
                            btn_compact(
                                "achievements-more-stores",
                                theme,
                                t!("achievements.connect_more_stores"),
                                Some(Icon::Connections),
                                false,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.surface = Surface::Sources;
                                // The sign-ins for achievements are at the end.
                                this.sources_scroll.scroll_to_bottom();
                                cx.notify();
                            })),
                        ),
                    )
                    .child(body),
            )
            .into_any_element()
    }

    /// Tiles with the achievement and the game it belongs to.
    fn unlocked_section(
        &mut self,
        title: &'static str,
        items: &[Unlocked],
        limit: usize,
        columns: usize,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Div> {
        let mut grid = section_grid(columns);
        let mut any = false;
        for item in items.iter().take(limit) {
            let Some(game) = self.data.games.iter().find(|g| g.id == item.game) else {
                // Hidden games stay hidden here too.
                continue;
            };
            any = true;
            let title = game.title.clone();
            let a = &item.achievement;
            let secret = a.is_secret() && !self.achievements.revealed.contains(&a.key);
            let name = if secret {
                t!("achievements.secret").to_owned()
            } else {
                a.name.clone()
            };
            let note = match a.rarity {
                Some(share) => format!("{} · {}", when(a), share_of_players(share)),
                None => when(a).to_string(),
            };
            let icon = self.achievement_icon(a, theme, ICON);
            let id = SharedString::from(format!("unlocked-{}-{}", item.game, a.key));
            grid = grid.child(
                self.hub_tile(id, format!("{name}, {title}").into(), &item.game, theme, cx)
                    .child(icon)
                    .child(three_lines(theme, name, title, note)),
            );
        }
        any.then(|| hub_section(theme, title).child(grid))
    }

    fn games_section(
        &mut self,
        title: &'static str,
        belongs: impl Fn(Progress) -> bool,
        overview: &Overview,
        columns: usize,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Div> {
        let mut grid = section_grid(columns);
        let mut shown = 0;
        for (id, progress) in overview.games.iter().filter(|(_, p)| belongs(*p)) {
            if shown == MOST_GAMES {
                break;
            }
            let Some(index) = self.data.games.iter().position(|g| &g.id == id) else {
                continue;
            };
            let Some(meta) = self.card_meta.get(index).cloned() else {
                continue;
            };
            shown += 1;
            let source = self.data.games[index].records.first().map(|r| r.source);
            let cover = self.small_cover(&meta);
            let title: SharedString = meta.title.clone().into();
            let tile_id = SharedString::from(format!("progress-{id}"));
            grid = grid.child(
                self.hub_tile(tile_id, title.clone(), id, theme, cx)
                    .child(div().flex_shrink_0().w(px(44.0)).h(px(62.0)).child(cover))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(SPACE_2)
                                    .children(
                                        source.map(|s| provider_mark(s, 14.0, theme.text_muted)),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(TEXT_MD)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme.text)
                                            .child(title),
                                    ),
                            )
                            .child(progress_bar(theme, progress.share(), 5.0))
                            .child(
                                div()
                                    .text_size(TEXT_SM)
                                    .text_color(theme.text_muted)
                                    .child(count(*progress)),
                            ),
                    ),
            );
        }
        (shown > 0).then(|| hub_section(theme, title).child(grid))
    }

    fn hub_tile(
        &self,
        id: SharedString,
        label: SharedString,
        game: &str,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let game = game.to_owned();
        let hover = theme.glass_hover;
        div()
            .id(id)
            .reach(Role::Button, label)
            .flex()
            .flex_row()
            .items_center()
            .min_w_0()
            .gap(px(14.0))
            .p(px(12.0))
            .rounded(RADIUS_CARD)
            .bg(theme.glass)
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_game_details(game.clone(), cx);
                this.show_detail_tab(DetailTab::Achievements, cx);
            }))
    }
}

fn hub_section(theme: &ThemeTokens, title: &'static str) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .w_full()
        .gap(SPACE_4)
        .child(section_title(theme, title))
}

fn section_grid(columns: usize) -> gpui::Div {
    div().grid().grid_cols(columns as u16).w_full().gap(SPACE_3)
}

fn three_lines(theme: &ThemeTokens, name: String, game: String, note: String) -> gpui::Div {
    let line = |text: String| {
        div()
            .truncate()
            .text_size(TEXT_SM)
            .text_color(theme.text_muted)
            .child(text)
    };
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
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text)
                .child(name),
        )
        .child(line(game))
        .child(line(note))
}

fn headline(theme: &ThemeTokens, overview: &Overview) -> gpui::Div {
    let complete = overview.games.iter().filter(|(_, p)| p.is_complete());
    let share = overview.games.iter().map(|(_, p)| p.share()).sum::<f32>()
        / overview.games.len().max(1) as f32;
    let average = if share > 0.0 {
        ((share * 100.0).round() as u32).max(1)
    } else {
        0
    };
    figures(
        theme,
        LARGE_FIGURES,
        [
            (
                t!("achievements.unlocked"),
                overview.unlocked.to_string(),
                t!("achievements.in_games", games = overview.games.len()),
            ),
            (
                t!("achievements.complete_games"),
                complete.count().to_string(),
                t!("achievements.with_every_achievement").into(),
            ),
            (
                t!("achievements.average"),
                t!("achievements.percent", percent = average),
                t!("achievements.of_games_you_started").into(),
            ),
            (
                t!("achievements.rare"),
                (overview.rare).map_or_else(|| "–".into(), |rare| rare.to_string()),
                t!("achievements.fewer_than_one_in_ten").into(),
            ),
        ],
    )
}
