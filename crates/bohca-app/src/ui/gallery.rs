//! Screenshots and clips from Steam and the Game Bar, on a page and on each game's page.
use super::{
    BohcaApp,
    assets::Icon,
    components::{
        btn_compact, btn_icon, btn_primary_md, icon_svg, modal_backdrop, page_header,
        section_title, segment, segmented,
    },
    details::page_card,
    reach::Reach,
    state::{Surface, format_relative_time},
    theme::{
        GUTTER, RADIUS_MD, RADIUS_SM, SPACE_2, SPACE_3, SPACE_4, TEXT_BASE, TEXT_LG, TEXT_MD,
        TEXT_SM, TITLEBAR_HEIGHT, ThemeTokens, rgba_u8,
    },
};
use crate::worker::Command;
use bohca_core::{
    Game,
    activity::{date, day_of, month_name},
    captures::Capture,
    i18n::text,
    t,
};
use gpui::{
    AnyElement, Context, Div, FontWeight, MouseButton, ObjectFit, RenderImage, Role, ScrollHandle,
    SharedString, Window, div, img, prelude::*, px,
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

/// Kept and freed with the other large pictures.
pub(crate) const SMALL: &str = "capture-small|";
pub(crate) const LARGE: &str = "detail-media-capture|";
const GAP: f32 = 14.0;
const TILE: f32 = 300.0;
const HEADING: f32 = 58.0;
/// The folders are not read again sooner than this while the library changes.
const REST: Duration = Duration::from_secs(10);
const ON_GAME_PAGE: usize = 12;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Kind {
    #[default]
    Everything,
    Pictures,
    Videos,
}

#[derive(Default)]
pub(super) struct GalleryState {
    pub(super) all: Arc<Vec<Capture>>,
    pub(super) outdated: bool,
    asked_at: Option<Instant>,
    known: bool,
    kind: Kind,
    /// Only of this game.
    game: Option<String>,
    /// The one that is shown large, by its place in `shown`.
    open: Option<usize>,
    /// What can be stepped through while one is shown large.
    shown: Vec<usize>,
    scroll: ScrollHandle,
}

/// Something in the list that takes a known height, so that the rest need not be drawn.
enum Row {
    Month(i32, u32),
    Tiles(std::ops::Range<usize>),
}

/// `days` is the day that each picture was taken on.
fn rows(days: &[(i32, u32)], columns: usize) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut from = 0;
    for month in days.chunk_by(|a, b| a == b) {
        if let Some(&(year, number)) = month.first() {
            rows.push(Row::Month(year, number));
        }
        for start in (from..from + month.len()).step_by(columns.max(1)) {
            rows.push(Row::Tiles(start..(start + columns).min(from + month.len())));
        }
        from += month.len();
    }
    rows
}

fn month_of(capture: &Capture) -> (i32, u32) {
    let (year, month, _) = date(day_of(capture.taken_local));
    (year, month)
}

impl BohcaApp {
    pub(super) fn has_open_capture(&self) -> bool {
        self.gallery.open.is_some()
    }

    pub(super) fn close_capture(&mut self, cx: &mut Context<Self>) {
        self.close_cutting(cx);
        if self.gallery.open.take().is_some() {
            self.images.drop_prefix(LARGE, None);
            self.focus_next = Some(self.focus_handle.clone());
        }
        cx.notify();
    }

    pub(super) fn step_capture(&mut self, forward: bool, cx: &mut Context<Self>) {
        if self.cutting.is_some() {
            return;
        }
        if let Some(at) = self.gallery.open {
            let next = if forward {
                Some(at + 1)
            } else {
                at.checked_sub(1)
            };
            if let Some(next) = next.filter(|next| *next < self.gallery.shown.len()) {
                self.gallery.open = Some(next);
                cx.notify();
            }
        }
    }

    /// Reads the folders when what is known may be outdated.
    pub(super) fn look_for_captures(&mut self) {
        let state = &mut self.gallery;
        let rested = state.asked_at.is_none_or(|at| at.elapsed() >= REST);
        if (state.asked_at.is_none() || state.outdated) && rested {
            state.asked_at = Some(Instant::now());
            state.outdated = false;
            self.send(Command::Captures);
        }
    }

    /// There is a new one, so the folders are read right away.
    pub(super) fn captures_changed(&mut self) {
        self.gallery.outdated = true;
        self.gallery.asked_at = None;
        self.look_for_captures();
    }

    pub(super) fn on_captures(&mut self, all: Vec<Capture>) {
        let state = &mut self.gallery;
        state.known = true;
        if *state.all != all {
            state.open = None;
            state.shown.clear();
            state.all = Arc::new(all);
        }
    }

    pub(super) fn capture_count(&self, game: &str) -> usize {
        let of_game = |c: &&Capture| c.game.as_deref() == Some(game);
        self.gallery.all.iter().filter(of_game).count()
    }

    pub(super) fn open_gallery(&mut self, game: Option<String>, cx: &mut Context<Self>) {
        self.gallery.game = game;
        self.gallery.kind = Kind::Everything;
        self.gallery.outdated = true;
        self.gallery.scroll = ScrollHandle::new();
        self.surface = Surface::Gallery;
        cx.notify();
    }

    fn capture_picture(
        &mut self,
        prefix: &str,
        path: &Path,
        priority: u8,
    ) -> Option<Arc<RenderImage>> {
        let mut key = std::ffi::OsString::from(prefix);
        key.push(path);
        let key = PathBuf::from(key);
        self.images
            .get_or_request(Some(&key), &self.worker.thumbnails, priority)
    }

    /// One picture of the grid. `among` is what can be stepped through from it.
    fn capture_tile(
        &mut self,
        place: usize,
        among: &Arc<Vec<usize>>,
        (width, named): (f32, bool),
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let all = self.gallery.all.clone();
        let capture = all.get(*among.get(place)?)?;
        let picture = self.capture_picture(SMALL, &capture.path, 1);
        let height = (width * 9.0 / 16.0).round();
        let when = format_relative_time(capture.taken_at);
        let title: SharedString = match (named, capture.title.is_empty()) {
            (true, false) => capture.title.clone().into(),
            _ => capture.origin.label().into(),
        };
        let among = among.clone();
        let light = rgba_u8(255, 255, 255, 235);
        let tile = div()
            .id(("capture", place))
            .reach(Role::Button, format!("{title}, {when}"))
            .group("capture")
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .w(px(width))
            .h(px(height))
            .flex_shrink_0()
            .rounded(RADIUS_SM)
            .overflow_hidden()
            .bg(theme.glass)
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.gallery.shown = among.to_vec();
                this.gallery.open = Some(place);
                cx.notify();
            }))
            .child(match picture {
                Some(picture) => img(picture)
                    .size_full()
                    .rounded(RADIUS_SM)
                    .object_fit(ObjectFit::Cover)
                    .into_any_element(),
                None => icon_svg(Icon::Picture, 24.0, theme.text_muted).into_any_element(),
            })
            .when(capture.video, |d| {
                d.child(
                    div()
                        .absolute()
                        .top(px(8.0))
                        .right(px(8.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(28.0))
                        .rounded(RADIUS_SM)
                        .bg(rgba_u8(8, 10, 14, 190))
                        .child(icon_svg(Icon::Play, 13.0, light)),
                )
            })
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .flex()
                    .flex_row()
                    .justify_between()
                    .gap(SPACE_2)
                    .px(px(10.0))
                    .py(px(7.0))
                    .rounded_b(RADIUS_SM)
                    .bg(rgba_u8(8, 10, 14, 200))
                    .opacity(0.0)
                    .group_hover("capture", |s| s.opacity(1.0))
                    .text_size(TEXT_SM)
                    .text_color(light)
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(div().flex_shrink_0().child(when)),
            );
        Some(tile.into_any_element())
    }

    pub(super) fn render_gallery(
        &mut self,
        theme: &ThemeTokens,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.look_for_captures();
        let viewport = window.viewport_size();
        let width: f32 = viewport.width.into();
        let height: f32 = viewport.height.into();
        let width = (width - self.rail_width() - 2.0 * GUTTER).clamp(240.0, 1_600.0);
        let columns = ((width + GAP) / (TILE + GAP)).floor().max(1.0);
        let tile = ((width + GAP) / columns - GAP).floor();

        let all = self.gallery.all.clone();
        let (kind, game) = (self.gallery.kind, self.gallery.game.clone());
        let among: Vec<usize> = (all.iter().enumerate())
            .filter(|(_, c)| game.is_none() || c.game == game)
            .filter(|(_, c)| match kind {
                Kind::Everything => true,
                Kind::Pictures => !c.video,
                Kind::Videos => c.video,
            })
            .map(|(at, _)| at)
            .collect();
        let among = Arc::new(among);

        let head = page_header(
            theme,
            t!("gallery.gallery"),
            if all.is_empty() {
                String::new()
            } else {
                t!("gallery.count", count = among.len())
            },
        );
        let mut body = div().flex().flex_col().w_full();
        if all.is_empty() || among.is_empty() {
            let told = if all.is_empty() {
                t!("gallery.nothing_yet")
            } else {
                t!("gallery.nothing_like_this")
            };
            // Nothing is said until it is known.
            body = body.when(self.gallery.known, |d| {
                d.child(
                    div()
                        .max_w(px(620.0))
                        .text_size(px(15.0))
                        .line_height(px(24.0))
                        .text_color(theme.text_muted)
                        .child(told),
                )
            });
        } else {
            // Only what is near the window is drawn; the rest is empty space of the same height.
            let scrolled: f32 = self.gallery.scroll.offset().y.into();
            let (from, to) = (-scrolled - height, -scrolled + 2.0 * height);
            let months: Vec<_> = (among.iter())
                .filter_map(|at| all.get(*at))
                .map(month_of)
                .collect();
            let tall = (tile * 9.0 / 16.0).round() + GAP;
            let (mut y, mut skipped) = (0.0, 0.0);
            for row in rows(&months, columns as usize) {
                let row_height = match row {
                    Row::Month(..) => HEADING,
                    Row::Tiles(_) => tall,
                };
                y += row_height;
                if y < from || y - row_height > to {
                    skipped += row_height;
                    continue;
                }
                if skipped > 0.0 {
                    body = body.child(div().flex_shrink_0().h(px(skipped)));
                    skipped = 0.0;
                }
                body = body.child(match row {
                    Row::Month(year, month) => div()
                        .flex_shrink_0()
                        .h(px(HEADING))
                        .flex()
                        .items_center()
                        .child(section_title(
                            theme,
                            format!("{} {year}", month_name(month)),
                        )),
                    Row::Tiles(places) => div()
                        .flex_shrink_0()
                        .h(px(tall))
                        .flex()
                        .flex_row()
                        .gap(px(GAP))
                        .children(places.filter_map(|place| {
                            self.capture_tile(place, &among, (tile, true), theme, cx)
                        })),
                });
            }
            body = body.child(div().flex_shrink_0().h(px(skipped)));
        }

        let filters = (!all.is_empty()).then(|| self.gallery_filters(&all, theme, cx));
        div()
            .id("gallery-scroll")
            .track_scroll(&self.gallery.scroll)
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .pt(px(TITLEBAR_HEIGHT + 12.0))
                    .px(px(GUTTER))
                    .pb(px(64.0))
                    .gap(SPACE_4)
                    .child(head)
                    .children(filters)
                    .child(body),
            )
            .into_any_element()
    }

    fn gallery_filters(&self, all: &[Capture], theme: &ThemeTokens, cx: &mut Context<Self>) -> Div {
        let mut kinds = segmented(theme);
        for (kind, label) in [
            (Kind::Everything, "gallery.everything"),
            (Kind::Pictures, "gallery.pictures"),
            (Kind::Videos, "gallery.videos"),
        ] {
            let selected = self.gallery.kind == kind;
            kinds = kinds.child(
                segment(
                    ("gallery-kind", kind as usize),
                    theme,
                    text(label),
                    None,
                    selected,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.gallery.kind = kind;
                    this.gallery.scroll = ScrollHandle::new();
                    cx.notify();
                })),
            );
        }
        let title = (self.gallery.game.as_deref()).and_then(|id| {
            let found = all.iter().find(|c| c.game.as_deref() == Some(id));
            found.map(|c| c.title.clone())
        });
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(SPACE_3)
            .child(kinds)
            .when(self.gallery.game.is_some(), |d| {
                d.child(
                    btn_compact(
                        "gallery-game",
                        theme,
                        title.unwrap_or_else(|| t!("gallery.other").into()),
                        Some(Icon::Close),
                        true,
                    )
                    .named(t!("gallery.all_games"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.gallery.game = None;
                        this.gallery.scroll = ScrollHandle::new();
                        cx.notify();
                    })),
                )
            })
    }

    /// On the page of a game, the newest ones.
    pub(super) fn render_captures_card(
        &mut self,
        game: &Game,
        theme: &ThemeTokens,
        width: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let all = self.gallery.all.clone();
        let among: Vec<usize> = (all.iter().enumerate())
            .filter(|(_, c)| c.game.as_ref() == Some(&game.id))
            .map(|(at, _)| at)
            .collect();
        let among = Arc::new(among);
        // The card has a border and room inside.
        let width = width - 44.0;
        let columns = ((width + GAP) / (TILE + GAP)).floor().max(1.0);
        let tile = ((width + GAP) / columns - GAP).floor();
        let mut grid = div().flex().flex_row().flex_wrap().gap(px(GAP));
        for place in 0..among.len().min(ON_GAME_PAGE) {
            grid = grid.children(self.capture_tile(place, &among, (tile, false), theme, cx));
        }
        let id = game.id.clone();
        page_card(theme)
            .child(grid)
            .when(among.len() > ON_GAME_PAGE, |d| {
                d.child(
                    div().flex().child(
                        btn_compact(
                            "captures-all",
                            theme,
                            t!("gallery.show_all", count = among.len()),
                            Some(Icon::Picture),
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_gallery(Some(id.clone()), cx);
                        })),
                    ),
                )
            })
    }

    pub(super) fn render_capture_viewer(
        &mut self,
        theme: &ThemeTokens,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let at = self.gallery.open?;
        let all = self.gallery.all.clone();
        let capture = all.get(*self.gallery.shown.get(at)?)?;
        let count = self.gallery.shown.len();
        let picture = self
            .capture_picture(LARGE, &capture.path, 0)
            .or_else(|| self.capture_picture(SMALL, &capture.path, 1));
        // The next one is ready by the time it is asked for.
        if let Some(next) = (self.gallery.shown.get(at + 1)).and_then(|next| all.get(*next)) {
            self.capture_picture(LARGE, &next.path, 2);
        }

        let viewport = window.viewport_size();
        let (width, height): (f32, f32) = (viewport.width.into(), viewport.height.into());
        let light = rgba_u8(244, 245, 248, 255);
        let dim = rgba_u8(190, 196, 208, 255);
        let title: SharedString = if capture.title.is_empty() {
            capture.origin.label().into()
        } else {
            capture.title.clone().into()
        };
        let (open, folder) = (capture.path.clone(), capture.path.clone());
        let game = capture
            .game
            .clone()
            .filter(|_| self.surface == Surface::Gallery);

        let is_cutting = self.is_cutting(&capture.path);
        let cut = (capture.video && !is_cutting && Self::can_cut(&capture.path))
            .then(|| capture.path.clone());
        let cutting = is_cutting
            .then(|| self.render_cutting(theme, (height - 170.0).max(320.0), cx))
            .flatten();

        let bar = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(SPACE_3)
            .w_full()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(TEXT_LG)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(light)
                            .child(title),
                    )
                    .child(div().text_size(TEXT_BASE).text_color(dim).child(format!(
                        "{} · {} · {} / {count}",
                        capture.origin.label(),
                        format_relative_time(capture.taken_at),
                        at + 1
                    ))),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(SPACE_2)
                    .child(
                        btn_primary_md(
                            "capture-open",
                            theme,
                            if capture.video {
                                t!("gallery.play")
                            } else {
                                t!("gallery.open")
                            },
                            Some(if capture.video {
                                Icon::Play
                            } else {
                                Icon::External
                            }),
                        )
                        .on_click(cx.listener(move |this, _, _, _| {
                            this.send(Command::OpenCapture(open.clone()));
                        })),
                    )
                    .child(
                        btn_compact(
                            "capture-folder",
                            theme,
                            t!("gallery.show_in_folder"),
                            Some(Icon::Folder),
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, _| {
                            this.send(Command::ShowCapture(folder.clone()));
                        })),
                    )
                    .children(cut.map(|path| {
                        btn_compact(
                            "capture-cut",
                            theme,
                            t!("cutting.cut"),
                            Some(Icon::Edit),
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_cutting(path.clone(), cx);
                        }))
                    }))
                    .children(game.map(|id| {
                        btn_compact(
                            "capture-game",
                            theme,
                            t!("gallery.go_to_game"),
                            Some(Icon::Library),
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.gallery.open = None;
                            this.open_game_details(id.clone(), cx);
                        }))
                    }))
                    .child(
                        btn_icon("capture-close", theme, Icon::Close, 34.0, false)
                            .named(t!("common.close"))
                            .on_click(cx.listener(|this, _, _, cx| this.close_capture(cx))),
                    ),
            );

        let step = |id: &'static str, icon, label: &'static str, on: bool, forward: bool| {
            btn_icon(id, theme, icon, 40.0, false)
                .named(text(label))
                .when(!on, |d| d.opacity(0.25))
                .on_click(cx.listener(move |this, _, _, cx| this.step_capture(forward, cx)))
        };
        let shown = match picture {
            Some(picture) => img(picture)
                .size_full()
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            None => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(TEXT_MD)
                .text_color(dim)
                .child(icon_svg(Icon::Picture, 32.0, dim))
                .into_any_element(),
        };
        let stage = div()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .gap(SPACE_3)
            .child(step(
                "capture-previous",
                Icon::Back,
                "modals.prev",
                at > 0,
                false,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h(px((height - 170.0).max(200.0)))
                    .rounded(RADIUS_MD)
                    .overflow_hidden()
                    .child(shown),
            )
            .child(step(
                "capture-next",
                Icon::Forward,
                "modals.next",
                at + 1 < count,
                true,
            ));
        Some(
            modal_backdrop("capture-viewer")
                .bg(rgba_u8(5, 6, 9, 242))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| this.close_capture(cx)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .w(px((width - 48.0).max(300.0)))
                        .gap(SPACE_4)
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(bar)
                        .map(|d| match cutting {
                            Some(cutting) => d.child(cutting),
                            None => d.child(stage),
                        }),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_begin_a_new_row() {
        let days = [(2026, 5), (2026, 5), (2026, 5), (2026, 4), (2025, 4)];
        let told: Vec<_> = rows(&days, 2)
            .into_iter()
            .map(|row| match row {
                Row::Month(year, month) => format!("{year}-{month}"),
                Row::Tiles(places) => format!("{places:?}"),
            })
            .collect();
        assert_eq!(
            told,
            ["2026-5", "0..2", "2..3", "2026-4", "3..4", "2025-4", "4..5"]
        );
        assert!(rows(&[], 3).is_empty());
    }
}
