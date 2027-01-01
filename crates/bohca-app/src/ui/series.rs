//! Games of one series together, and collections that are shown without being kept.
use super::{
    BohcaApp,
    assets::Icon,
    components::{btn_compact, section_title},
    reach::Reach,
    state::Surface,
    theme::{RADIUS_SM, SPACE_2, TEXT_BASE, TEXT_SM, ThemeTokens},
};
use bohca_core::{
    Game, Preset,
    collections::{Rule, SmartCollection},
    listing::SortBy,
    t,
};
use gpui::{Context, Div, Role, SharedString, div, prelude::*, px};
use std::collections::HashMap;

/// The number of a collection that is only shown, never kept.
pub(super) const ASKED: u32 = u32::MAX;
/// Other games of the series on the page of a game.
const MOST: usize = 8;

/// Series of which the person has more than one game, the largest first.
pub(super) fn count(games: &[Game]) -> Vec<(String, usize)> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for game in games {
        if let Some(series) = game.series() {
            *counts.entry(series).or_default() += 1;
        }
    }
    let mut counts: Vec<_> = (counts.into_iter())
        .filter(|(_, count)| *count > 1)
        .map(|(name, count)| (name.to_owned(), count))
        .collect();
    counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    counts
}

impl BohcaApp {
    /// Shows all games that these rules fit in the library.
    pub(super) fn show_fitting(&mut self, name: String, rules: Vec<Rule>, cx: &mut Context<Self>) {
        if rules.iter().any(|rule| matches!(rule, Rule::Size { .. })) {
            // Games that were installed meanwhile have no size yet.
            self.look_at_storage(false, cx);
        }
        self.preset = Preset::All;
        self.filters.reset();
        self.filters.smart = Some(SmartCollection {
            id: ASKED,
            name,
            any: false,
            rules,
        });
        self.query.clear();
        self.search_input
            .update(cx, |input, cx| input.set_text(String::new(), cx));
        self.refilter();
        self.go_to(Surface::Library, cx);
        cx.notify();
    }

    pub(super) fn show_series(&mut self, name: &str, cx: &mut Context<Self>) {
        let rule = Rule::Series {
            name: name.to_owned(),
            is: true,
        };
        self.show_fitting(name.to_owned(), vec![rule], cx);
    }

    /// The name of the series that the library shows alone.
    pub(super) fn shown_series(&self) -> Option<&str> {
        let smart = self.filters.smart.as_ref().filter(|s| s.id == ASKED)?;
        match smart.rules.as_slice() {
            [Rule::Series { name, .. }] => Some(name),
            _ => None,
        }
    }

    /// The other games of the same series, in the order in which they came out.
    pub(super) fn render_series_card(
        &self,
        card: Div,
        game: &Game,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let series = game.series()?;
        let mut others: Vec<&Game> = (self.data.games.iter())
            .filter(|other| other.id != game.id && other.series() == Some(series))
            .filter(|other| !self.hidden_duplicate_ids.contains(&other.id))
            .collect();
        if others.is_empty() {
            return None;
        }
        others.sort_by(|a, b| SortBy::Release.compare(true, a, b));
        let mut card = card.gap(px(2.0)).child(
            div()
                .pb(px(6.0))
                .child(section_title(theme, t!("facts.in_this_series"))),
        );
        let hover = theme.glass;
        for other in others.iter().take(MOST) {
            let id = other.id.clone();
            let year = other.released().map(|(year, ..)| year.to_string());
            card = card.child(
                div()
                    .id(SharedString::from(format!("series-{id}")))
                    .reach(Role::Link, other.title.clone())
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_2)
                    .px(SPACE_2)
                    .py(px(6.0))
                    .mx(px(-8.0))
                    .rounded(RADIUS_SM)
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(TEXT_BASE)
                            .text_color(theme.text)
                            .child(other.title.clone()),
                    )
                    .children(year.map(|year| {
                        div()
                            .flex_shrink_0()
                            .text_size(TEXT_SM)
                            .text_color(theme.text_muted)
                            .child(year)
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_game_details(id.clone(), cx);
                    })),
            );
        }
        let name = series.to_owned();
        Some(
            card.child(
                div().flex().pt(SPACE_2).child(
                    btn_compact(
                        "series-all",
                        theme,
                        format!("{series} · {}", others.len() + 1),
                        Some(Icon::Library),
                        false,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.show_series(&name, cx))),
                ),
            ),
        )
    }
}
