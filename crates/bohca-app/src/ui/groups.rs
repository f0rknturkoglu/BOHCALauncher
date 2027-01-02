//! The library in groups: a heading for each state, store, genre or year, which folds its games.
use super::{
    BohcaApp,
    assets::Icon,
    cards::CoverSlot,
    components::icon_svg,
    reach::Reach,
    theme::{RADIUS_MD, SPACE_2, TEXT_BASE, TEXT_LG, ThemeTokens},
};
use bohca_core::{Game, listing::Column, t};
use bohca_platform_windows::NavDirection;
use gpui::{
    AnyElement, Context, FontWeight, ListAlignment, ListOffset, ListState, Role, SharedString, div,
    list, prelude::*, px,
};
use std::collections::HashSet;

const HEAD_HEIGHT: f32 = 52.0;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Shelf {
    name: String,
    count: usize,
    folded: bool,
}

/// What is drawn below each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    Head(usize),
    /// Places in the filtered library.
    Games {
        first: usize,
        count: usize,
    },
}

pub(super) struct Groups {
    shelves: Vec<Shelf>,
    /// Names of those that the person closed.
    folded: HashSet<String>,
    lines: Vec<Line>,
    list: ListState,
    /// Everything that the heights depend on.
    drawn: Option<(Vec<Line>, u32)>,
}

impl Default for Groups {
    fn default() -> Self {
        Self {
            shelves: Vec::new(),
            folded: HashSet::new(),
            lines: Vec::new(),
            list: ListState::new(0, ListAlignment::Top, px(600.0)),
            drawn: None,
        }
    }
}

fn lines(shelves: &[Shelf], columns: usize) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut first = 0;
    for (at, shelf) in shelves.iter().enumerate() {
        lines.push(Line::Head(at));
        let shown = if shelf.folded { 0 } else { shelf.count };
        for start in (0..shown).step_by(columns.max(1)) {
            lines.push(Line::Games {
                first: first + start,
                count: (shown - start).min(columns.max(1)),
            });
        }
        first += shown;
    }
    lines
}

/// Where the next game in a direction is, and in which line.
fn step(lines: &[Line], from: usize, to: NavDirection) -> Option<(usize, usize)> {
    let rows: Vec<(usize, usize, usize)> = (lines.iter().enumerate())
        .filter_map(|(line, part)| match *part {
            Line::Games { first, count } => Some((line, first, count)),
            Line::Head(_) => None,
        })
        .collect();
    let at = (rows.iter())
        .position(|(_, first, count)| (*first..first + count).contains(&from))
        .unwrap_or(0);
    let (_, first, _) = *rows.get(at)?;
    let column = from.saturating_sub(first);
    let last = rows.last().map(|(_, first, count)| first + count - 1)?;
    let game = match to {
        NavDirection::Left => from.saturating_sub(1),
        NavDirection::Right => (from + 1).min(last),
        NavDirection::Up | NavDirection::Down => {
            let row = if to == NavDirection::Up {
                at.saturating_sub(1)
            } else {
                (at + 1).min(rows.len() - 1)
            };
            let (_, first, count) = rows[row];
            first + column.min(count - 1)
        }
    };
    let line = (rows.iter())
        .find(|(_, first, count)| (*first..first + count).contains(&game))
        .map(|(line, ..)| *line)?;
    Some((game, line))
}

impl BohcaApp {
    pub(super) fn is_grouped(&self) -> bool {
        !self.groups.shelves.is_empty()
    }

    /// The games in the view, also those in groups that are folded.
    pub(super) fn games_in_view(&self) -> usize {
        if self.is_grouped() {
            self.groups.shelves.iter().map(|shelf| shelf.count).sum()
        } else {
            self.filtered.len()
        }
    }

    /// Puts the filtered games in groups; the order inside each stays.
    pub(super) fn group_games(&mut self) {
        let by = self.settings.library_group;
        self.groups.shelves.clear();
        if !by.is_on() {
            return;
        }
        let games = &self.data.games;
        let place = |at: &usize| games.get(*at).map(|game: &Game| by.place(game));
        let mut placed: Vec<_> = (self.filtered.iter())
            .filter_map(|at| Some((place(at)?, *at)))
            .collect();
        placed.sort_by(|a, b| a.0.cmp(&b.0));
        self.filtered.clear();
        for (place, game) in placed {
            let name = by.name(&place);
            if (self.groups.shelves.last()).is_none_or(|shelf| shelf.name != name) {
                let folded = self.groups.folded.contains(&name);
                self.groups.shelves.push(Shelf {
                    name,
                    count: 0,
                    folded,
                });
            }
            if let Some(shelf) = self.groups.shelves.last_mut() {
                shelf.count += 1;
                if !shelf.folded {
                    self.filtered.push(game);
                }
            }
        }
    }

    pub(super) fn step_in_groups(&mut self, from: usize, to: NavDirection) -> Option<usize> {
        let (game, line) = step(&self.groups.lines, from, to)?;
        self.groups.list.scroll_to_reveal_item(line);
        Some(game)
    }

    fn fold_group(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(shelf) = self.groups.shelves.get(at) else {
            return;
        };
        let name = shelf.name.clone();
        if !self.groups.folded.remove(&name) {
            self.groups.folded.insert(name);
        }
        self.gamepad_focus_index = None;
        self.refilter();
        cx.notify();
    }

    /// `height` is that of a line with games.
    fn sync_groups(&mut self, columns: usize, height: f32) {
        let next = (lines(&self.groups.shelves, columns), height.to_bits());
        if self.groups.drawn.as_ref() == Some(&next) {
            return;
        }
        let top = self.groups.list.logical_scroll_top();
        self.groups.list.reset(next.0.len());
        if top.item_ix < next.0.len() {
            self.groups.list.scroll_to(ListOffset {
                item_ix: top.item_ix,
                offset_in_item: top.offset_in_item,
            });
        }
        self.groups.lines.clone_from(&next.0);
        self.groups.drawn = Some(next);
    }

    /// Covers in groups.
    pub(super) fn render_grouped_covers(
        &mut self,
        theme: &ThemeTokens,
        (columns, width, avail): (usize, f32, f32),
        row_height: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.sync_groups(columns, row_height);
        let tokens = *theme;
        let source = self.filters.source;
        let lines = list(
            self.groups.list.clone(),
            cx.processor(
                move |this, at: usize, _, cx| match this.groups.lines.get(at) {
                    Some(&Line::Head(at)) => div()
                        .pl(px(super::library::GRID_BLEED))
                        .child(this.render_group_head(at, &tokens, cx))
                        .into_any_element(),
                    Some(&Line::Games { first, count }) => {
                        let mut line = div()
                            .flex()
                            .flex_row()
                            .w_full()
                            .h(px(row_height))
                            .pt(px(4.0))
                            .pl(px(super::library::GRID_BLEED))
                            .gap(px(super::library::GRID_GAP));
                        for position in first..first + count {
                            let Some(&game) = this.filtered.get(position) else {
                                continue;
                            };
                            let slot = CoverSlot {
                                group: "library-card",
                                position,
                                width,
                                source,
                                gamepad_focused: this.gamepad_active
                                    && this.gamepad_focus_index == Some(position),
                            };
                            line = line.children(this.render_cover_card(game, slot, &tokens, cx));
                        }
                        line.into_any_element()
                    }
                    None => div().into_any_element(),
                },
            ),
        );
        // Like the plain grid, which is a little wider than what it shows.
        let bleed = super::library::GRID_BLEED;
        lines
            .flex_1()
            .min_h_0()
            .w(px(avail + 2.0 * bleed))
            .mx(px(-bleed))
            .into_any_element()
    }

    /// Lines of the list in groups.
    pub(super) fn render_grouped_rows(
        &mut self,
        columns: Vec<Column>,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.sync_groups(1, super::list::ROW_HEIGHT);
        let tokens = *theme;
        let lines = list(
            self.groups.list.clone(),
            cx.processor(
                move |this, at: usize, _, cx| match this.groups.lines.get(at) {
                    Some(&Line::Head(at)) => this.render_group_head(at, &tokens, cx),
                    Some(&Line::Games { first, .. }) => this
                        .list_row(first, &columns, &tokens, cx)
                        .map_or_else(|| div().into_any_element(), IntoElement::into_any_element),
                    None => div().into_any_element(),
                },
            ),
        );
        lines.flex_1().min_h_0().w_full().into_any_element()
    }

    fn render_group_head(
        &self,
        at: usize,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(shelf) = self.groups.shelves.get(at) else {
            return div().into_any_element();
        };
        let hover = theme.glass;
        let icon = if shelf.folded {
            Icon::ChevronRight
        } else {
            Icon::ChevronDown
        };
        div()
            .h(px(HEAD_HEIGHT))
            .w_full()
            .flex()
            .items_center()
            .child(
                div()
                    .id(("library-group", at))
                    .reach(Role::Button, SharedString::from(shelf.name.clone()))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_2)
                    .h(px(36.0))
                    .px(SPACE_2)
                    .rounded(RADIUS_MD)
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .child(icon_svg(icon, 14.0, theme.text_muted))
                    .child(
                        div()
                            .text_size(TEXT_LG)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(shelf.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(TEXT_BASE)
                            .text_color(theme.text_muted)
                            .child(shelf.count.to_string()),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.fold_group(at, cx))),
            )
            .into_any_element()
    }
}

/// What the menu of the view says about the groups.
pub(super) fn heading() -> &'static str {
    t!("groups.group_by")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shelf(count: usize, folded: bool) -> Shelf {
        Shelf {
            name: String::new(),
            count,
            folded,
        }
    }

    #[test]
    fn a_folded_group_keeps_only_its_heading() {
        let games = |first, count| Line::Games { first, count };
        assert_eq!(
            lines(&[shelf(3, false), shelf(9, true), shelf(1, false)], 2),
            [
                Line::Head(0),
                games(0, 2),
                games(2, 1),
                Line::Head(1),
                Line::Head(2),
                games(3, 1)
            ]
        );
    }

    #[test]
    fn steps_go_over_headings() {
        let lines = lines(&[shelf(3, false), shelf(9, true), shelf(2, false)], 2);
        // 0 1 / 2 / heading / 3 4
        assert_eq!(step(&lines, 1, NavDirection::Down), Some((2, 2)));
        assert_eq!(step(&lines, 2, NavDirection::Down), Some((3, 5)));
        assert_eq!(step(&lines, 4, NavDirection::Up), Some((2, 2)));
        assert_eq!(step(&lines, 4, NavDirection::Right), Some((4, 5)));
        assert_eq!(step(&lines, 0, NavDirection::Left), Some((0, 1)));
        assert_eq!(step(&[], 0, NavDirection::Down), None);
    }
}
