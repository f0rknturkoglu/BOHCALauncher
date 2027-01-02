//! The library as a table: a row for each game, columns to choose and to sort by.

use crate::ui::reach::Reach;
use crate::ui::{
    BohcaApp,
    assets::Icon,
    cards::{format_playtime, title_tint},
    components::{btn_icon, icon_svg, provider_mark, surface_elevated},
    edits::status_mark,
    state::{CardMeta, format_relative_time},
    theme::{RADIUS_MD, RADIUS_SM, SPACE_2, SPACE_3, TEXT_BASE, TEXT_SM, TEXT_XS, ThemeTokens},
};
use crate::worker::Command;
use bohca_core::{
    listing::{Column, SortBy},
    t,
};
use gpui::{
    AnyElement, Context, Div, FontWeight, MouseButton, MouseDownEvent, ObjectFit, Render, Role,
    SharedString, Stateful, Window, deferred, div, img, prelude::*, px, uniform_list,
};
use std::cmp::Ordering;

pub(super) const ROW_HEIGHT: f32 = 60.0;
const COVER_WIDTH: f32 = 34.0;
const BUTTON: f32 = 34.0;
const GAP: f32 = 14.0;
/// The title keeps at least this much; columns that do not fit any more are left out.
const TITLE_MIN: f32 = 230.0;

const fn width(column: Column) -> f32 {
    match column {
        Column::Status => 112.0,
        Column::Playtime => 104.0,
        Column::LastPlayed => 124.0,
        Column::Length => 112.0,
        Column::Rating => 92.0,
        Column::Release => 72.0,
        Column::Store => 104.0,
        Column::Genres | Column::Series => 150.0,
    }
}

/// A heading on its way to another place.
#[derive(Clone, Copy)]
struct DraggedColumn {
    column: Column,
    theme: ThemeTokens,
}

impl Render for DraggedColumn {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(SPACE_3)
            .py(px(6.0))
            .rounded(RADIUS_SM)
            .bg(self.theme.elevated_bg)
            .border_1()
            .border_color(self.theme.accent)
            .text_size(TEXT_SM)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(self.theme.text)
            .child(self.column.label())
    }
}

/// The chosen columns that fit into `space`, in their order.
fn fitting(chosen: &[Column], space: f32) -> Vec<Column> {
    let mut left = space - 2.0 * 12.0 - COVER_WIDTH - 2.0 * BUTTON - 3.0 * GAP - TITLE_MIN;
    (chosen.iter().copied())
        .take_while(|column| {
            left -= width(*column) + GAP;
            left >= 0.0
        })
        .collect()
}

impl BohcaApp {
    pub(super) fn render_list(
        &mut self,
        theme: &ThemeTokens,
        avail: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let columns = fitting(&self.settings.list_columns, avail);
        let header = self.list_header(&columns, theme, cx);
        let tokens = *theme;
        let page = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .gap(px(4.0))
            .child(header);
        if self.is_grouped() {
            return page.child(self.render_grouped_rows(columns, theme, cx));
        }
        page.child(
            uniform_list(
                "library-list",
                self.filtered.len(),
                cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                    range
                        .filter_map(|row| this.list_row(row, &columns, &tokens, cx))
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.library_list_scroll)
            .flex_1()
            .min_h_0()
            .w_full(),
        )
    }

    fn list_header(&self, columns: &[Column], theme: &ThemeTokens, cx: &mut Context<Self>) -> Div {
        let (sorted, ascending) = self.order();
        let title = |label: &'static str, sort: Option<SortBy>| -> Stateful<Div> {
            let active = sort == Some(sorted);
            let hover = theme.text;
            div()
                .id(label)
                .when(sort.is_some(), |d| d.reach(Role::ColumnHeader, label))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(5.0))
                .h_full()
                .text_size(TEXT_SM)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if active {
                    theme.accent_text
                } else {
                    theme.text_muted
                })
                .child(div().min_w_0().truncate().child(label))
                .when(active, |d| {
                    d.child(icon_svg(
                        if ascending {
                            Icon::ArrowUp
                        } else {
                            Icon::ArrowDown
                        },
                        12.0,
                        theme.accent_text,
                    ))
                })
                .when_some(sort, |d, sort| {
                    d.cursor_pointer()
                        .hover(move |s| s.text_color(hover))
                        .on_click(cx.listener(move |this, _, _, cx| this.sort_library(sort, cx)))
                })
        };
        let mut row = div()
            .flex()
            .flex_row()
            .items_center()
            .flex_shrink_0()
            .w_full()
            .h(px(34.0))
            .px(SPACE_3)
            .gap(px(GAP))
            .border_b_1()
            .border_color(theme.border_subtle)
            .child(div().w(px(COVER_WIDTH)).flex_shrink_0())
            .child(
                title(SortBy::Title.label(), Some(SortBy::Title))
                    .flex_1()
                    .min_w_0(),
            );
        for (place, &column) in columns.iter().enumerate() {
            let dragged = DraggedColumn {
                column,
                theme: *theme,
            };
            let (order, accent) = (columns.to_vec(), theme.accent);
            row = row.child(
                title(column.label(), column.sort())
                    .w(px(width(column)))
                    .flex_shrink_0()
                    .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| *dragged))
                    .drag_over::<DraggedColumn>(move |style, dragged, _, _| {
                        // The line shows on which side it will land.
                        let from = order.iter().position(|c| *c == dragged.column);
                        match from.map(|from| from.cmp(&place)) {
                            Some(Ordering::Less) => style.border_r_2().border_color(accent),
                            Some(Ordering::Greater) => style.border_l_2().border_color(accent),
                            _ => style,
                        }
                    })
                    .on_drop(cx.listener(move |this, dragged: &DraggedColumn, _, cx| {
                        this.change_columns(cx, |c| Column::move_to(c, dragged.column, column));
                    })),
            );
        }
        let menu = self
            .columns_menu_open
            .then(|| deferred(self.columns_menu(theme, cx)).with_priority(1));
        row.child(
            div()
                .relative()
                .flex()
                .justify_end()
                .w(px(2.0 * BUTTON + GAP))
                .flex_shrink_0()
                .child(
                    btn_icon(
                        "list-columns",
                        theme,
                        Icon::Filter,
                        28.0,
                        self.columns_menu_open,
                    )
                    .named(t!("listing.choose_columns"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.columns_menu_open = !this.columns_menu_open;
                        cx.notify();
                    })),
                )
                .children(menu),
        )
    }

    fn change_columns(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Vec<Column>)) {
        change(&mut self.settings.list_columns);
        self.send(Command::Settings(Box::new(self.settings.clone())));
        cx.notify();
    }

    fn columns_menu(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> Stateful<Div> {
        let hover = theme.glass;
        let mut menu = surface_elevated(theme)
            .id("columns-menu")
            .occlude()
            .absolute()
            .top(px(34.0))
            .right_0()
            .w(px(260.0))
            .p(px(8.0))
            .gap(px(2.0))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.columns_menu_open = false;
                cx.notify();
            }))
            .child(
                div()
                    .px(SPACE_3)
                    .py(px(4.0))
                    .text_size(TEXT_XS)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_muted)
                    .child(t!("listing.columns")),
            );
        let shown = &self.settings.list_columns;
        let hidden = Column::ALL.into_iter().filter(|c| !shown.contains(c));
        for (place, column) in shown.iter().copied().chain(hidden).enumerate() {
            let is_shown = place < shown.len();
            // Where the arrows bring it.
            let up = (is_shown && place > 0).then(|| shown[place - 1]);
            let down = shown.get(place + 1).copied().filter(|_| is_shown);
            let arrow = |id: &'static str, icon, name: &'static str, to: Option<Column>| {
                btn_icon((id, column as usize), theme, icon, 26.0, false)
                    .named(name)
                    .when(to.is_none(), |d| d.invisible())
                    .when_some(to, |d, to| {
                        d.on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.change_columns(cx, |c| Column::move_to(c, column, to));
                        }))
                    })
            };
            let arrows = is_shown.then(|| {
                div()
                    .flex()
                    .flex_row()
                    .child(arrow(
                        "column-up",
                        Icon::ArrowUp,
                        t!("listing.move_left"),
                        up,
                    ))
                    .child(arrow(
                        "column-down",
                        Icon::ArrowDown,
                        t!("listing.move_right"),
                        down,
                    ))
            });
            menu = menu.child(
                div()
                    .id(("column", column as usize))
                    .reach(Role::MenuItem, column.label())
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .h(px(34.0))
                    .pl(SPACE_3)
                    .pr(px(4.0))
                    .rounded(RADIUS_SM)
                    .text_size(TEXT_BASE)
                    .text_color(theme.text)
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .child(div().w(px(16.0)).flex_shrink_0().when(is_shown, |d| {
                        d.child(icon_svg(Icon::Check, 14.0, theme.accent_text))
                    }))
                    .child(div().flex_1().min_w_0().truncate().child(column.label()))
                    .children(arrows)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change_columns(cx, |c| Column::toggle(c, column));
                    })),
            );
        }
        menu
    }

    pub(super) fn list_row(
        &mut self,
        row: usize,
        columns: &[Column],
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let game = *self.filtered.get(row)?;
        let meta = self.card_meta.get(game)?.clone();
        let cover =
            self.images
                .get_or_request(meta.thumbnail.as_deref(), &self.worker.thumbnails, 0);
        let installed = meta.installed_for(self.filters.source);
        let launchable = installed && meta.launchable;
        let selected = if self.selection.on {
            self.selection.contains(&meta.id)
        } else {
            self.quick_view.as_deref() == Some(meta.id.as_str())
        };
        let ringed = self.gamepad_active && self.gamepad_focus_index == Some(row);
        let ring = theme.focus_ring;
        let favorite = meta.favorite;
        let hover_bg = theme.glass;
        let (click_id, menu_id, play_id, fav_id) = (
            meta.id.clone(),
            meta.id.clone(),
            meta.id.clone(),
            meta.id.clone(),
        );
        let mut stores = div().flex().flex_row().items_center().gap(px(5.0));
        for (source, _) in meta.source_marks.iter().take(4) {
            stores = stores.child(provider_mark(*source, 13.0, theme.text_muted));
        }

        let mut line = div()
            .id(("lib-list-row", row))
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .h(px(ROW_HEIGHT))
            .px(SPACE_3)
            .gap(px(GAP))
            .rounded(RADIUS_MD)
            .cursor_pointer()
            .border_2()
            .border_color(gpui::transparent_black())
            .when(ringed, |d| d.border_color(ring))
            .when(selected, |d| d.bg(theme.selection_bg))
            .hover(move |s| s.bg(hover_bg))
            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                this.card_click(&click_id, event, cx);
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    this.context_menu = Some((menu_id.clone(), event.position));
                    cx.notify();
                }),
            )
            .child(match cover {
                Some(image) => img(image)
                    .w(px(COVER_WIDTH))
                    .h(px(48.0))
                    .rounded(px(4.0))
                    .object_fit(ObjectFit::Cover)
                    .flex_shrink_0()
                    .into_any_element(),
                None => div()
                    .w(px(COVER_WIDTH))
                    .h(px(48.0))
                    .rounded(px(4.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(title_tint(&meta.title))
                    .text_size(TEXT_XS)
                    .font_weight(FontWeight::BOLD)
                    .text_color(gpui::white())
                    .child(meta.initials.clone())
                    .into_any_element(),
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(3.0))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(meta.title.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(SPACE_2)
                            .child(stores)
                            .children(meta.console.map(|console| {
                                (div().text_size(TEXT_SM).text_color(theme.text_muted))
                                    .child(console.name())
                            }))
                            .child(div().text_size(TEXT_SM).text_color(theme.text_muted).child(
                                if installed {
                                    t!("common.installed")
                                } else {
                                    t!("common.not_installed")
                                },
                            )),
                    ),
            );
        for &column in columns {
            line = line.child(
                div()
                    .w(px(width(column)))
                    .flex_shrink_0()
                    .min_w_0()
                    .text_size(TEXT_BASE)
                    .text_color(theme.text)
                    .child(cell(&meta, column, theme)),
            );
        }
        Some(
            line.child(div().w(px(BUTTON)).flex_shrink_0().when(launchable, |d| {
                d.child(
                    btn_icon(("list-play", row), theme, Icon::Play, BUTTON, false)
                        .named(t!("common.play"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.launch_game(&play_id);
                            cx.notify();
                        })),
                )
            }))
            .child(
                btn_icon(
                    ("list-fav", row),
                    theme,
                    if favorite {
                        Icon::HeartFilled
                    } else {
                        Icon::Heart
                    },
                    BUTTON,
                    false,
                )
                .named(if favorite {
                    t!("common.remove_favorite")
                } else {
                    t!("common.favorite")
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.toggle_favorite(&fav_id, favorite, cx);
                })),
            ),
        )
    }
}

fn cell(meta: &CardMeta, column: Column, theme: &ThemeTokens) -> AnyElement {
    let text: Option<SharedString> = match column {
        Column::Status => {
            if let Some(status) = meta.status {
                return status_mark(status, theme).into_any_element();
            }
            None
        }
        Column::Playtime => format_playtime(meta.playtime_minutes).map(Into::into),
        Column::LastPlayed => meta.last_played.map(|ts| format_relative_time(ts).into()),
        Column::Length => (meta.length)
            .map(|seconds| t!("listing.n_hours", hours = ((seconds + 1800) / 3600).max(1)).into()),
        Column::Rating => {
            if let Some(rating) = meta.rating {
                return div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(5.0))
                    .child(icon_svg(Icon::StarFilled, 13.0, theme.accent_text))
                    .child(format!("{rating}/10"))
                    .into_any_element();
            }
            None
        }
        Column::Release => meta.released.map(|year| year.to_string().into()),
        Column::Store => meta.store_name().map(Into::into),
        Column::Series => meta.series.clone().map(Into::into),
        Column::Genres => {
            (!meta.genres.is_empty()).then(|| SharedString::from(meta.genres.clone()))
        }
    };
    match text {
        Some(text) => div().truncate().child(text),
        None => div().text_color(theme.text_muted.opacity(0.5)).child("–"),
    }
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_lists_leave_out_the_last_columns() {
        let all = Column::USUAL;
        assert_eq!(fitting(&all, 1300.0), all);
        let some = fitting(&all, 760.0);
        assert!(!some.is_empty() && some.len() < all.len());
        assert_eq!(some, all[..some.len()]);
        assert!(fitting(&all, 380.0).is_empty());
    }
}
