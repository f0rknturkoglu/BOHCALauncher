//! How much room every game takes: the drives, a map of the games and what could go.
use super::{
    BohcaApp,
    assets::Icon,
    cards::{format_playtime, title_tint},
    components::{
        btn_compact, btn_icon, btn_standard, page_header, progress_bar, segment, segmented, spinner,
    },
    reach::Reach,
    state::{CardMeta, Surface, format_relative_time},
    theme::{
        GUTTER, RADIUS_MD, RADIUS_PILL, RADIUS_SM, SPACE_2, SPACE_3, SPACE_4, SPACE_5, TEXT_BASE,
        TEXT_LG, TEXT_MD, TEXT_SM, TITLEBAR_HEIGHT, ThemeTokens, rgba_u8,
    },
};
use crate::worker::Command;
use bohca_connectors::emulated::belongings;
use bohca_core::{
    LaunchTarget, Source, now,
    storage::{map, worth_showing},
    t,
};
use bohca_platform_windows::{
    open_folder, place_of_executable,
    save_backup::format_size,
    storage::{self as disk, Drive, Lot, Place, Usage},
};
use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, Hsla, ObjectFit, Role, SharedString, Task,
    Window, div, img, linear_color_stop, linear_gradient, prelude::*, px, relative,
};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

/// What was measured is taken as it is for this long.
const FRESH: i64 = 10 * 60;
/// Places on the map; more could not be told apart.
const ON_THE_MAP: usize = 40;
const IN_THE_LIST: usize = 30;
const MAP_HEIGHT: f32 = 430.0;

#[derive(Default)]
pub(super) struct Storage {
    drives: Vec<Drive>,
    games: Vec<Measured>,
    /// Shows only this drive.
    drive: Option<PathBuf>,
    longest_unplayed: bool,
    show_all: bool,
    /// What the figures were made from.
    places: Vec<Place>,
    measured_at: Option<i64>,
    looking: bool,
    /// Games that are still being added up.
    left: usize,
    stop: Stop,
    tasks: Vec<Task<()>>,
}

struct Measured {
    lot: Lot,
    usage: Option<Usage>,
}

/// Ends the measuring with the page or window that wanted it.
#[derive(Default)]
struct Stop(Arc<AtomicBool>);
impl Drop for Stop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// One game on the page.
struct Row {
    meta: Option<CardMeta>,
    /// Other games in the same folder.
    others: usize,
    lot: Lot,
    usage: Usage,
}

impl Row {
    fn title(&self) -> String {
        match &self.meta {
            Some(meta) if self.others > 0 => {
                t!(
                    "storage.and_others",
                    title = meta.title,
                    others = self.others
                )
            }
            Some(meta) => meta.title.clone(),
            None => (self.lot.folder.file_name())
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
        }
    }

    fn last_played(&self) -> Option<i64> {
        self.meta.as_ref().and_then(|meta| meta.last_played)
    }

    /// Some stores tell how long a game was played, but not when.
    fn played(&self) -> String {
        let minutes = self.meta.as_ref().map_or(0, |meta| meta.playtime_minutes);
        match (self.last_played(), format_playtime(minutes)) {
            (Some(at), _) => t!("hero.last_played", when = format_relative_time(at)),
            (None, Some(time)) => t!("storage.played", time = time),
            (None, None) => t!("storage.never_played").into(),
        }
    }
}

/// How the games of a store are uninstalled from here.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    Bohca,
    Steam,
    /// Windows lists the game among its apps.
    Windows,
}

fn way(source: Source, by_bohca: bool) -> Option<Way> {
    match source {
        _ if by_bohca => Some(Way::Bohca),
        Source::Steam => Some(Way::Steam),
        Source::Gog
        | Source::Ubisoft
        | Source::Ea
        | Source::Rockstar
        | Source::Others
        | Source::BattleNet
        | Source::Amazon
        | Source::Xbox => Some(Way::Windows),
        Source::Epic | Source::Itch | Source::Manual | Source::Emulated => None,
    }
}

impl BohcaApp {
    /// Where the installed copies are, as the library knows it.
    fn game_places(&self) -> Vec<Place> {
        let mut places = Vec::new();
        for game in &self.data.games {
            for record in game.records.iter().filter(|record| record.installed) {
                let mut folders = record.installations.clone();
                if record.source == Source::Manual {
                    // An added program can lie anywhere; only a folder of its own counts.
                    folders = (game.profiles.iter())
                        .filter_map(|profile| match &profile.target {
                            LaunchTarget::Executable { path, .. } => Some(path),
                            _ => None,
                        })
                        .map(|program| (program, place_of_executable(program)))
                        .filter(|(program, place)| *program != place)
                        .map(|(_, place)| place)
                        .collect();
                }
                for folder in folders {
                    let place = Place {
                        game: game.id.clone(),
                        source: record.source,
                        source_id: record.source_id.clone(),
                        folder,
                    };
                    if !places.contains(&place) {
                        places.push(place);
                    }
                }
            }
        }
        places
    }

    /// Measures again if the figures are old or the games are others. Known sizes stay on
    /// the page until the new ones are there.
    pub(super) fn look_at_storage(&mut self, again: bool, cx: &mut Context<Self>) {
        let places = self.game_places();
        let fresh = places == self.storage.places
            && (self.storage.looking
                || self.storage.left > 0
                || (self.storage.measured_at).is_some_and(|at| now() - at < FRESH));
        if fresh && !again {
            return;
        }
        self.storage.places = places.clone();
        self.storage.stop = Stop::default();
        self.storage.looking = true;
        self.storage.left = 0;
        let look = cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move {
                    // Console games are single files, often many in one folder.
                    let (files, folders): (Vec<_>, Vec<_>) =
                        (places.into_iter()).partition(|place| place.source == Source::Emulated);
                    let lots = disk::lots(folders);
                    let paths: Vec<_> = files.iter().map(|place| place.folder.clone()).collect();
                    let measured: Vec<_> = (files.into_iter())
                        .zip(belongings(&paths))
                        .filter_map(|(place, files)| Lot::of_files(place, &files))
                        .collect();
                    let all: Vec<_> = (lots.iter())
                        .chain(measured.iter().map(|(lot, _)| lot))
                        .cloned()
                        .collect();
                    let drives = disk::drives(&all);
                    (lots, measured, drives)
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.measure_games(found.0, found.1, found.2, cx);
            });
        });
        self.storage.tasks = vec![look];
        cx.notify();
    }

    fn measure_games(
        &mut self,
        lots: Vec<Lot>,
        measured: Vec<(Lot, Usage)>,
        drives: Vec<Drive>,
        cx: &mut Context<Self>,
    ) {
        let known = std::mem::take(&mut self.storage.games);
        let is_new = known.is_empty();
        let started = Instant::now();
        self.storage.looking = false;
        self.storage.left = lots.len();
        if lots.is_empty() {
            self.storage.measured_at = Some(now());
        }
        let none_left = lots.is_empty();
        // One at a time on every drive: a hard disk gets slower with two.
        let tasks = drives.iter().map(|drive| {
            let mut lots: Vec<Lot> = (lots.iter())
                .filter(|lot| lot.drive == drive.root)
                .cloned()
                .collect();
            if !is_new {
                // Games without a figure come first.
                lots.sort_by_key(|lot| known.iter().any(|game| game.lot.folder == lot.folder));
            }
            let stop = self.storage.stop.0.clone();
            cx.spawn(async move |this, cx| {
                for lot in lots {
                    let folder = lot.folder.clone();
                    let stop = stop.clone();
                    let usage = cx
                        .background_executor()
                        .spawn(async move { lot.measure(&stop) })
                        .await;
                    let Some(usage) = usage else {
                        return;
                    };
                    let told = this.update(cx, |app, cx| {
                        let games = &mut app.storage.games;
                        if let Some(game) = games.iter_mut().find(|g| g.lot.folder == folder) {
                            game.usage = Some(usage);
                        }
                        app.storage.left = app.storage.left.saturating_sub(1);
                        if app.storage.left == 0 {
                            let took = started.elapsed().as_millis();
                            let games = &app.storage.games;
                            let files: u64 =
                                games.iter().filter_map(|g| g.usage).map(|u| u.files).sum();
                            tracing::info!(games = games.len(), files, took, "Storage measured");
                            app.storage.measured_at = Some(now());
                            app.keep_sizes();
                        }
                        cx.notify();
                    });
                    if told.is_err() {
                        return;
                    }
                }
            })
        });
        let tasks: Vec<_> = tasks.collect();
        let usage_of = |lot: &Lot| {
            (known.iter())
                .find(|game| game.lot.folder == lot.folder)
                .and_then(|game| game.usage)
        };
        self.storage.games = (lots.into_iter())
            .map(|lot| Measured {
                usage: usage_of(&lot),
                lot,
            })
            .chain((measured.into_iter()).map(|(lot, usage)| Measured {
                usage: Some(usage),
                lot,
            }))
            .collect();
        if (self.storage.drive.as_ref()).is_some_and(|at| !drives.iter().any(|d| d.root == *at)) {
            self.storage.drive = None;
        }
        self.storage.drives = drives;
        self.storage.tasks = tasks;
        if none_left {
            self.keep_sizes();
        }
        cx.notify();
    }

    /// The library can then be asked for games of a size. Only changes are written.
    fn keep_sizes(&mut self) {
        let mut sizes: HashMap<&str, u64> = HashMap::new();
        for game in &self.storage.games {
            let Some(usage) = game.usage else {
                continue;
            };
            let mut ids: Vec<&str> = game.lot.places.iter().map(|p| p.game.as_str()).collect();
            ids.sort_unstable();
            ids.dedup();
            for id in ids {
                // Copies from two stores both take room.
                *sizes.entry(id).or_default() += usage.size;
            }
        }
        let known: HashMap<&str, Option<u64>> = (self.data.games.iter())
            .map(|game| (game.id.as_str(), game.size_on_disk()))
            .collect();
        let new: Vec<_> = (sizes.into_iter())
            .filter(|(id, size)| known.get(id).is_some_and(|before| *before != Some(*size)))
            .map(|(id, size)| (id.to_owned(), size))
            .collect();
        if !new.is_empty() {
            self.send(Command::Sizes(new));
        }
    }

    /// Downloads and storage are two sides of one page.
    pub(super) fn downloads_or_storage(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> Div {
        let mut row = segmented(theme);
        for (id, label, target, icon) in [
            (
                "page-downloads",
                t!("downloads.downloads"),
                Surface::Downloads,
                Icon::Download,
            ),
            (
                "page-storage",
                t!("storage.storage"),
                Surface::Storage,
                Icon::Storage,
            ),
        ] {
            row = row.child(
                segment(id, theme, label, Some(icon), self.surface == target)
                    .on_click(cx.listener(move |this, _, _, cx| this.go_to(target, cx))),
            );
        }
        div().flex().flex_row().child(row)
    }

    /// The measured games of the chosen drive, largest first.
    fn storage_rows(&self) -> Vec<Row> {
        let known: HashMap<&str, &CardMeta> = (self.card_meta.iter())
            .map(|meta| (meta.id.as_str(), meta))
            .collect();
        let mut rows: Vec<Row> = (self.storage.games.iter())
            .filter(|game| {
                (self.storage.drive.as_ref()).is_none_or(|drive| game.lot.drive == *drive)
            })
            .filter_map(|game| {
                let mut ids: Vec<&str> = game.lot.places.iter().map(|p| p.game.as_str()).collect();
                ids.sort_unstable();
                ids.dedup();
                let meta = ids.iter().find_map(|id| known.get(id));
                Some(Row {
                    meta: meta.copied().cloned(),
                    others: ids.len().saturating_sub(1),
                    lot: game.lot.clone(),
                    usage: game.usage?,
                })
            })
            .collect();
        rows.sort_by(|a, b| {
            (b.usage.size.cmp(&a.usage.size)).then_with(|| a.lot.folder.cmp(&b.lot.folder))
        });
        rows
    }

    pub(super) fn render_storage(
        &mut self,
        theme: &ThemeTokens,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let viewport: f32 = window.viewport_size().width.into();
        let width = (viewport - self.rail_width() - 2.0 * GUTTER).clamp(320.0, 1280.0);
        let rows = self.storage_rows();
        let busy = self.storage.looking || self.storage.left > 0;
        let state = match (busy, self.storage.measured_at) {
            (true, _) if self.storage.left > 0 => {
                t!("storage.games_left", count = self.storage.left)
            }
            (true, _) => t!("storage.looking").into(),
            (false, Some(at)) => t!("storage.measured", when = format_relative_time(at)),
            (false, None) => String::new(),
        };
        let header = page_header(theme, t!("storage.storage"), t!("storage.explained")).child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(SPACE_3)
                .when(busy, |d| {
                    d.child(spinner("storage-busy", 16.0, theme.text_muted))
                })
                .child(
                    div()
                        .text_size(TEXT_BASE)
                        .text_color(theme.text_muted)
                        .child(state),
                )
                .child(
                    btn_standard(
                        "storage-again",
                        theme,
                        t!("storage.measure_again"),
                        Some(Icon::Refresh),
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.look_at_storage(true, cx))),
                ),
        );
        let mut body = div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(36.0))
            .child(self.render_drives(theme, cx));
        if !rows.is_empty() {
            body = body
                .child(self.render_map(&rows, width, theme, cx))
                .child(self.render_storage_list(rows, theme, cx));
        } else if !busy {
            body = body.child(
                div()
                    .max_w(px(620.0))
                    .text_size(px(15.0))
                    .line_height(px(24.0))
                    .text_color(theme.text_muted)
                    .child(match self.storage.drive {
                        Some(_) => t!("storage.none_here"),
                        None => t!("storage.no_games"),
                    }),
            );
        }
        div()
            .id("storage-scroll")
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
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .w(px(width))
                            .gap(SPACE_5)
                            .child(header)
                            .child(self.downloads_or_storage(theme, cx))
                            .child(body),
                    ),
            )
            .into_any_element()
    }

    fn render_drives(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> Div {
        let mut row = div().flex().flex_row().flex_wrap().w_full().gap(SPACE_4);
        for (at, drive) in self.storage.drives.iter().enumerate() {
            let games: u64 = (self.storage.games.iter())
                .filter(|game| game.lot.drive == drive.root)
                .filter_map(|game| game.usage)
                .map(|usage| usage.size)
                .sum();
            let used = drive.total.saturating_sub(drive.free);
            // Compressed or sparse files can add up to more than they take.
            let games_there = games.min(used);
            let others = used - games_there;
            let part = |size: u64| (size as f64 / drive.total.max(1) as f64) as f32;
            let full = drive.free.saturating_mul(10) < drive.total;
            let chosen = self.storage.drive.as_ref() == Some(&drive.root);
            let root = drive.root.clone();
            let hover = theme.glass_hover;
            let others_color = theme.text_muted.opacity(0.55);
            row = row.child(
                div()
                    .id(("storage-drive", at))
                    .reach(
                        Role::Button,
                        t!("storage.only_this_drive", drive = drive.name),
                    )
                    .aria_selected(chosen)
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(280.0))
                    .max_w(px(620.0))
                    .gap(SPACE_3)
                    .p(SPACE_4)
                    .rounded(RADIUS_MD)
                    .bg(theme.glass)
                    .border_1()
                    .border_color(if chosen {
                        theme.accent
                    } else {
                        theme.border_subtle
                    })
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        let now = this.storage.drive.as_ref() == Some(&root);
                        this.storage.drive = (!now).then(|| root.clone());
                        this.storage.show_all = false;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_baseline()
                            .justify_between()
                            .gap(SPACE_3)
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(TEXT_LG)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text)
                                    .child(drive.name.clone()),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(TEXT_MD)
                                    .text_color(if full { theme.warning_text } else { theme.text })
                                    .child(if full {
                                        t!("storage.nearly_full", free = format_size(drive.free))
                                    } else {
                                        t!("storage.free", free = format_size(drive.free))
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .w_full()
                            .h(px(10.0))
                            .gap(px(2.0))
                            .rounded(RADIUS_PILL)
                            .overflow_hidden()
                            .bg(theme.glass_hover)
                            .when(games_there > 0, |d| {
                                d.child(filled(part(games_there), theme.accent))
                            })
                            .when(others > 0, |d| d.child(filled(part(others), others_color))),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap_x(SPACE_4)
                            .gap_y(px(4.0))
                            .child(legend(
                                theme,
                                theme.accent,
                                t!("storage.games_take", size = format_size(games)),
                            ))
                            .child(legend(
                                theme,
                                others_color,
                                t!("storage.others_take", size = format_size(others)),
                            ))
                            .child(
                                div()
                                    .text_size(TEXT_SM)
                                    .text_color(theme.text_muted)
                                    .child(t!("storage.of", size = format_size(drive.total))),
                            ),
                    ),
            );
        }
        row
    }

    fn render_map(
        &mut self,
        rows: &[Row],
        width: f32,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let sizes: Vec<u64> = rows.iter().map(|row| row.usage.size).collect();
        let total: u64 = sizes.iter().sum();
        let shown = worth_showing(&sizes, ON_THE_MAP);
        let rest: u64 = sizes[shown..].iter().sum();
        let mut parts = sizes[..shown].to_vec();
        if rest > 0 {
            parts.push(rest);
        }
        let tiles = map(&parts, width, MAP_HEIGHT);
        let mut area = div().relative().w(px(width)).h(px(MAP_HEIGHT));
        for (at, tile) in tiles.iter().enumerate() {
            // Two points of the page stay visible between games.
            let (wide, high) = ((tile.width - 2.0).max(1.0), (tile.height - 2.0).max(1.0));
            let size = format_size(parts[at]);
            let row = (at < shown).then(|| &rows[at]);
            let title = match row {
                Some(row) => row.title(),
                None => t!("storage.smaller_games", count = rows.len() - shown),
            };
            let art = row
                .and_then(|row| row.meta.as_ref())
                .and_then(|meta| self.tile_art(meta, wide > high * 1.1));
            let short = match row {
                Some(row) => row.meta.as_ref().map(|meta| meta.initials.clone()),
                None => Some(format!("+{}", rows.len() - shown)),
            };
            let readable = wide >= 92.0 && high >= 58.0;
            let game = (row.and_then(|row| row.meta.as_ref())).map(|meta| meta.id.clone());
            let ring = theme.accent;
            area = area.child(
                div()
                    .id(("storage-tile", at))
                    .reach(Role::Button, "")
                    .named(format!("{title}  ·  {size}"))
                    .absolute()
                    .left(px(tile.x))
                    .top(px(tile.y))
                    .w(px(wide))
                    .h(px(high))
                    .rounded(RADIUS_SM)
                    .overflow_hidden()
                    .bg(match row {
                        Some(_) => title_tint(&title),
                        None => theme.glass_hover,
                    })
                    .map(|d| match (art, short) {
                        (Some(art), _) => d.child(art),
                        (None, Some(short)) if !readable && wide >= 34.0 && high >= 24.0 => d
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(TEXT_MD)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if row.is_some() {
                                gpui::white()
                            } else {
                                theme.text
                            })
                            .child(short),
                        _ => d,
                    })
                    .when(readable, |d| {
                        let art_below = row.is_some();
                        d.child(
                            div()
                                .absolute()
                                .inset_0()
                                .rounded(RADIUS_SM)
                                .flex()
                                .flex_col()
                                .justify_end()
                                .p(px(10.0))
                                .when(art_below, |d| {
                                    d.bg(linear_gradient(
                                        0.0,
                                        linear_color_stop(rgba_u8(4, 6, 10, 225), 0.0),
                                        linear_color_stop(rgba_u8(4, 6, 10, 20), 0.75),
                                    ))
                                })
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(if wide >= 200.0 { TEXT_LG } else { TEXT_BASE })
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(if art_below {
                                            gpui::white()
                                        } else {
                                            theme.text
                                        })
                                        .child(title.clone()),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(TEXT_SM)
                                        .text_color(if art_below {
                                            rgba_u8(255, 255, 255, 215)
                                        } else {
                                            theme.text_muted
                                        })
                                        .child(size.clone()),
                                ),
                        )
                    })
                    .child(
                        div()
                            .id(("storage-ring", at))
                            .absolute()
                            .inset_0()
                            .rounded(RADIUS_SM)
                            .border_2()
                            .border_color(gpui::transparent_black())
                            .hover(move |s| s.border_color(ring)),
                    )
                    .when_some(game, |d, game| {
                        d.cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_game_details(game.clone(), cx);
                            }))
                    }),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(SPACE_4)
            .child(heading(
                theme,
                t!("storage.where_the_room_went"),
                t!(
                    "storage.games_and_size",
                    count = rows.len(),
                    size = format_size(total)
                ),
            ))
            .child(area)
    }

    fn tile_art(&mut self, meta: &CardMeta, wide: bool) -> Option<AnyElement> {
        let (first, second) = if wide {
            (&meta.hero, &meta.thumbnail)
        } else {
            (&meta.thumbnail, &meta.hero)
        };
        let path = first.as_ref().or(second.as_ref());
        let image =
            (self.images).get_or_request(path.map(PathBuf::as_path), &self.worker.thumbnails, 0)?;
        Some(
            img(image)
                .absolute()
                .inset_0()
                .size_full()
                .rounded(RADIUS_SM)
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
        )
    }

    fn render_storage_list(
        &mut self,
        mut rows: Vec<Row>,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let largest = rows.first().map_or(1, |row| row.usage.size.max(1));
        if self.storage.longest_unplayed {
            // Never played comes first; equal ones stay with the largest first.
            rows.sort_by_key(|row| {
                let minutes = row.meta.as_ref().map_or(0, |meta| meta.playtime_minutes);
                (row.last_played().unwrap_or(0), minutes)
            });
        }
        let count = rows.len();
        if !self.storage.show_all {
            rows.truncate(IN_THE_LIST);
        }
        let mut order = segmented(theme);
        for (id, label, unplayed) in [
            ("storage-largest", t!("storage.largest"), false),
            ("storage-unplayed", t!("storage.longest_unplayed"), true),
        ] {
            let selected = self.storage.longest_unplayed == unplayed;
            order = order.child(
                segment(id, theme, label, None, selected).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.storage.longest_unplayed = unplayed;
                        cx.notify();
                    },
                )),
            );
        }
        let mut list = div()
            .flex()
            .flex_col()
            .w_full()
            .gap(SPACE_2)
            .child(heading(theme, t!("storage.make_room"), "").child(order));
        for (at, row) in rows.iter().enumerate() {
            list = list.child(self.storage_row(at, row, largest, theme, cx));
        }
        list.when(count > rows.len(), |d| {
            d.child(
                div().flex().flex_row().pt(SPACE_2).child(
                    btn_standard(
                        "storage-all",
                        theme,
                        t!("storage.show_all", count = count),
                        None,
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.storage.show_all = true;
                        cx.notify();
                    })),
                ),
            )
        })
    }

    fn storage_row(
        &mut self,
        at: usize,
        row: &Row,
        largest: u64,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let cover = row.meta.as_ref().map(|meta| self.small_cover(meta));
        let place = row.lot.places.first();
        let placed = place.and_then(|place| {
            (self.care.placed.iter()).find(|p| p.is(place.source, &place.source_id))
        });
        let way = place.and_then(|place| way(place.source, placed.is_some()));
        let mut line = Vec::new();
        if let Some(place) = place {
            let name = (row.meta.as_ref())
                .and_then(CardMeta::store_name)
                .filter(|_| place.source == Source::Emulated)
                .unwrap_or(place.source.name());
            line.push(name.to_owned());
        }
        line.push(row.played());
        if row.usage.closed > 0 {
            line.push(t!("storage.not_all_readable").into());
        }
        line.push(row.lot.folder.display().to_string());
        // Of a console game, the folder that its file is in.
        let is_file = place.is_some_and(|place| place.source == Source::Emulated);
        let folder = (row.lot.folder.parent().filter(|_| is_file))
            .unwrap_or(&row.lot.folder)
            .to_path_buf();
        let game = row.meta.as_ref().map(|meta| meta.id.clone());
        let mut buttons = div()
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .justify_end()
            .w(px(168.0))
            .gap(SPACE_2);
        if let (Some(way), Some(place)) = (way, place) {
            let (source, source_id) = (place.source, place.source_id.clone());
            let placed = placed.cloned();
            let button = btn_compact(
                ("storage-uninstall", at),
                theme,
                t!("care.uninstall"),
                (way != Way::Bohca).then_some(Icon::External),
                false,
            );
            let button = match way {
                Way::Bohca => button,
                Way::Steam => button.named(t!("storage.steam_asks")),
                Way::Windows => button.named(t!("storage.windows_lists_it")),
            };
            buttons = buttons.child(button.on_click(cx.listener(move |this, _, _, cx| {
                match &placed {
                    Some(placed) => this.ask_to_uninstall(placed.clone(), cx),
                    None => this.send(Command::UninstallGame {
                        source,
                        source_id: source_id.clone(),
                    }),
                }
                cx.notify();
            })));
        }
        buttons = buttons.child(
            btn_icon(("storage-folder", at), theme, Icon::Folder, 30.0, false)
                .named(t!("storage.open_folder"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Err(error) = open_folder(&folder) {
                        this.show_toast(error.to_string(), None, cx);
                    }
                })),
        );
        let hover = theme.glass;
        div()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .gap(SPACE_4)
            .child(
                div()
                    .id(("storage-row", at))
                    .reach(Role::Button, row.title())
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(SPACE_4)
                    .p(SPACE_2)
                    .rounded(RADIUS_MD)
                    .hover(move |s| s.bg(hover))
                    .when_some(game, |d, game| {
                        d.cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_game_details(game.clone(), cx);
                            }))
                    })
                    .child(
                        div()
                            .flex_shrink_0()
                            .w(px(38.0))
                            .h(px(53.0))
                            .children(cover),
                    )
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
                                    .text_size(TEXT_MD)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text)
                                    .child(row.title()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(TEXT_SM)
                                    .text_color(theme.text_muted)
                                    .child(line.join("  ·  ")),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_shrink_0()
                            .w(px(130.0))
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(TEXT_MD)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text)
                                    .child(format_size(row.usage.size)),
                            )
                            .child(progress_bar(
                                theme,
                                (row.usage.size as f64 / largest as f64) as f32,
                                4.0,
                            )),
                    ),
            )
            .child(buttons)
    }
}

fn filled(share: f32, color: Hsla) -> Div {
    div()
        .h_full()
        .flex_shrink_0()
        .w(relative(share.clamp(0.0, 1.0)))
        .min_w(px(3.0))
        .bg(color)
}

fn legend(theme: &ThemeTokens, color: Hsla, text: String) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(div().size(px(9.0)).rounded(px(2.0)).bg(color))
        .child(
            div()
                .text_size(TEXT_SM)
                .text_color(theme.text_muted)
                .child(text),
        )
}

fn heading(theme: &ThemeTokens, title: &'static str, note: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(SPACE_3)
        .child(super::components::section_title(theme, title))
        .child(
            div()
                .text_size(TEXT_MD)
                .text_color(theme.text_muted)
                .child(note.into()),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_ways_to_uninstall_are_offered() {
        assert!(way(Source::Gog, true) == Some(Way::Bohca));
        assert!(way(Source::Gog, false) == Some(Way::Windows));
        assert!(way(Source::Steam, false) == Some(Way::Steam));
        assert!(way(Source::Epic, false).is_none());
        assert!(way(Source::Manual, false).is_none());
    }
}
