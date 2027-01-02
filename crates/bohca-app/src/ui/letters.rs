//! The letters beside a library in the order of its titles; a click goes to the first game there.
use super::{
    BohcaApp, list,
    theme::{RADIUS_SM, ThemeTokens},
};
use bohca_core::{listing::SortBy, t};
use gpui::{
    AnyElement, Context, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent, Role,
    ScrollStrategy, SharedString, div, prelude::*, px,
};

pub(super) const LETTERS_WIDTH: f32 = 24.0;
/// Fewer games are seen at a glance.
const FEWEST_GAMES: usize = 60;
const FEWEST_LETTERS: usize = 4;
/// Stands for all letters that come after Z, such as Ş or あ.
const OTHERS: char = '…';

/// A letter and the place of its first game.
type Stop = (char, usize);

fn sign(title: &str) -> char {
    match title.chars().next() {
        Some(first) if first.is_ascii_alphabetic() => first.to_ascii_uppercase(),
        Some(first) if first.is_alphabetic() => OTHERS,
        _ => '#',
    }
}

fn stops<'a>(titles: impl Iterator<Item = &'a str>) -> Vec<Stop> {
    let mut stops: Vec<Stop> = Vec::new();
    for (place, title) in titles.enumerate() {
        let sign = sign(title);
        if stops.iter().all(|(known, _)| *known != sign) {
            stops.push((sign, place));
        }
    }
    stops
}

/// The letter that a place belongs to.
fn letter_at(stops: &[Stop], place: usize) -> Option<char> {
    (stops.iter().rev())
        .find(|(_, first)| *first <= place)
        .map(|(sign, _)| *sign)
}

impl BohcaApp {
    /// Nothing for a short library, or one in another order.
    pub(super) fn letters(&self) -> Option<Vec<Stop>> {
        // The letters begin anew in each group.
        if self.is_grouped()
            || self.order().0 != SortBy::Title
            || self.filtered.len() < FEWEST_GAMES
        {
            return None;
        }
        let titles = (self.filtered.iter()).filter_map(|&game| self.data.games.get(game));
        let stops = stops(titles.map(|game| game.sort_title.as_str()));
        (stops.len() >= FEWEST_LETTERS).then_some(stops)
    }

    /// The last game of the first row that is visible: a letter often begins inside a row.
    fn first_shown(&self) -> usize {
        let (scroll, row, columns) = if self.settings.grid {
            let columns = self.library_grid_cols.max(1);
            (&self.library_grid_scroll, self.library_row_height, columns)
        } else {
            (&self.library_list_scroll, list::ROW_HEIGHT, 1)
        };
        let above: f32 = (-scroll.0.borrow().base_handle.offset().y).into();
        if row <= 0.0 {
            return columns - 1;
        }
        // A row that is hardly visible any more does not count.
        ((above / row + 0.25).max(0.0) as usize) * columns + columns - 1
    }

    fn go_to_place(&mut self, place: usize, cx: &mut Context<Self>) {
        if self.settings.grid {
            let row = place / self.library_grid_cols.max(1);
            (self.library_grid_scroll).scroll_to_item_strict(row, ScrollStrategy::Top);
        } else {
            (self.library_list_scroll).scroll_to_item_strict(place, ScrollStrategy::Top);
        }
        cx.notify();
    }

    pub(super) fn beside_letters(
        &self,
        games: AnyElement,
        letters: Option<Vec<Stop>>,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(letters) = letters else {
            return games;
        };
        let current = letter_at(&letters, self.first_shown());
        let hover = theme.text;
        let strip = letters.into_iter().map(|(sign, place)| {
            let here = Some(sign) == current;
            div()
                .id(SharedString::from(format!("letter-{sign}")))
                .role(Role::Button)
                .aria_label(t!("library.go_to_letter", letter = sign))
                .flex()
                .items_center()
                .justify_center()
                .flex_1()
                .min_h_0()
                .max_h(px(22.0))
                .w_full()
                .rounded(RADIUS_SM)
                .text_size(px(11.0))
                .line_height(px(11.0))
                .font_weight(if here {
                    FontWeight::BOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(if here { theme.text } else { theme.text_muted })
                .when(here, |d| d.bg(theme.selection_bg))
                .cursor_pointer()
                .hover(move |style| style.text_color(hover))
                .child(sign.to_string())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _: &MouseDownEvent, _, cx| this.go_to_place(place, cx)),
                )
                // Held down, the strip can be drawn along.
                .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                    if event.pressed_button == Some(MouseButton::Left) {
                        this.go_to_place(place, cx);
                    }
                }))
        });
        div()
            .flex()
            .flex_row()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(div().flex().flex_col().flex_1().min_w_0().child(games))
            .child(
                div()
                    .id("letters")
                    .flex()
                    .flex_col()
                    .justify_center()
                    .flex_shrink_0()
                    .w(px(LETTERS_WIDTH))
                    .h_full()
                    .pl(px(6.0))
                    .pb(px(14.0))
                    .children(strip),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_letter_leads_to_its_first_game() {
        let titles = [
            "7 days", "[proto]", "abzu", "aer", "b", "zelda", "şah", "あ",
        ];
        let stops = stops(titles.into_iter());
        assert_eq!(stops, [('#', 0), ('A', 2), ('B', 4), ('Z', 5), (OTHERS, 6)]);
        assert_eq!(letter_at(&stops, 3), Some('A'));
        assert_eq!(letter_at(&stops, 7), Some(OTHERS));
        assert_eq!(letter_at(&[], 7), None);
    }

    #[test]
    fn a_turned_order_keeps_its_letters() {
        let stops = stops(["zelda", "abzu", "7 days"].into_iter());
        assert_eq!(stops, [('Z', 0), ('A', 1), ('#', 2)]);
    }
}
