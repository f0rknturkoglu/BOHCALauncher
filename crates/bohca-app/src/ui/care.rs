//! What can be done with the games that BOHCA installed: update, repair, move, uninstall.
use super::{
    BohcaApp,
    assets::Icon,
    components::{
        btn_compact, btn_danger, btn_icon, btn_primary_md, btn_standard, checkbox, modal_backdrop,
        progress_bar, provider_mark, section_title, surface_card, surface_elevated,
    },
    reach::Reach,
    theme::{SPACE_2, SPACE_3, SPACE_4, TEXT_BASE, TEXT_LG, TEXT_MD, TEXT_SM, ThemeTokens},
};
use crate::worker::{
    Command,
    care::{Act, Doing, Work},
};
use bohca_connectors::game_files;
use bohca_core::{Game, Source, downloads::Placed, t};
use bohca_platform_windows::{game_setup, save_backup::format_size};
use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, MouseButton, SharedString, Stateful, div,
    prelude::*, px,
};
use std::path::PathBuf;

#[derive(Default)]
pub(super) struct Care {
    pub placed: Vec<Placed>,
    pub work: Option<Work>,
}

pub(super) struct CareDialog {
    game: Placed,
    /// Of all files, once they are counted.
    size: Option<u64>,
    has_uninstaller: bool,
    what: What,
}

enum What {
    Move {
        library: Option<PathBuf>,
        free: Option<u64>,
    },
    Uninstall {
        everything: bool,
    },
}

/// What is being done, in one line.
fn work_line(work: &Work) -> String {
    let doing = match work.doing {
        Doing::Checking => t!("care.checking"),
        Doing::Moving => t!("care.moving"),
        Doing::Uninstalling => t!("care.uninstalling"),
    };
    if work.size == 0 || work.doing == Doing::Uninstalling {
        return doing.into();
    }
    format!(
        "{doing}  ·  {}",
        t!("downloads.percent", percent = percent(work))
    )
}

fn percent(work: &Work) -> u64 {
    (work.done.min(work.size) * 100)
        .checked_div(work.size)
        .unwrap_or(0)
}

fn version_line(game: &Placed) -> String {
    let mut line = match &game.version.name {
        Some(name) => t!("care.version", version = name),
        None => String::new(),
    };
    if let Some(newer) = &game.newer {
        let news = match &newer.name {
            Some(name) if Some(name) != game.version.name.as_ref() => {
                t!("care.version_is_out", version = name)
            }
            _ => t!("care.a_newer_version_is_out").into(),
        };
        line = if line.is_empty() {
            news
        } else {
            format!("{line}  ·  {news}")
        };
    }
    line
}

impl BohcaApp {
    /// The copy of a game that BOHCA installed, if it did.
    pub(super) fn placed_of(&self, game: &Game) -> Option<&Placed> {
        (self.care.placed.iter())
            .find(|p| (game.records.iter()).any(|r| p.is(r.source, &r.source_id)))
    }

    fn work_on(&self, game: &Placed) -> Option<&Work> {
        (self.care.work.as_ref()).filter(|w| game.is(w.source, &w.source_id))
    }

    fn care(&mut self, game: &Placed, act: Act) {
        self.send(Command::Care {
            source: game.source,
            source_id: game.source_id.clone(),
            act,
        });
    }

    /// Whether something is going on with it, so that nothing else may begin.
    fn is_taken_care_of(&self, game: &Placed) -> bool {
        self.work_on(game).is_some()
            || (self.downloads.list.iter()).any(|d| !d.is_over() && game.is(d.source, &d.source_id))
    }

    pub(super) fn on_move_folder(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        if let Some(CareDialog {
            what: What::Move { library, free },
            ..
        }) = &mut self.care_dialog
        {
            *library = Some(folder);
            *free = None;
            self.measure(cx);
        }
    }

    /// Reads sizes from the disk, away from the window.
    fn measure(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = &self.care_dialog else {
            return;
        };
        let game = dialog.game.clone();
        let known = dialog.size;
        let library = match &dialog.what {
            What::Move { library, .. } => library.clone(),
            What::Uninstall { .. } => None,
        };
        let id = dialog.game.source_id.clone();
        cx.spawn(async move |this, cx| {
            let measured = cx
                .background_executor()
                .spawn(async move {
                    (
                        known.or_else(|| game_files::size_of(&game.folder).ok()),
                        library.and_then(|library| game_setup::free_space(&library).ok()),
                        game.has_uninstaller(),
                    )
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                let dialog = (app.care_dialog.as_mut()).filter(|d| d.game.source_id == id);
                if let Some(dialog) = dialog {
                    dialog.size = measured.0;
                    dialog.has_uninstaller = measured.2;
                    if let What::Move { free, .. } = &mut dialog.what {
                        *free = measured.1;
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn open_care(&mut self, game: Placed, what: What, cx: &mut Context<Self>) {
        self.context_menu = None;
        self.care_dialog = Some(CareDialog {
            has_uninstaller: game.source == Source::Gog,
            game,
            size: None,
            what,
        });
        self.measure(cx);
        cx.notify();
    }

    fn ask_where_to_move(&mut self, game: Placed, cx: &mut Context<Self>) {
        // The usual folder, unless the game is there already.
        let usual = self.games_folder();
        let library = (game.folder.parent())
            .is_none_or(|around| !game_files::is_same_place(around, &usual))
            .then_some(usual);
        let what = What::Move {
            library,
            free: None,
        };
        self.open_care(game, what, cx);
    }

    pub(super) fn ask_to_uninstall(&mut self, game: Placed, cx: &mut Context<Self>) {
        self.open_care(game, What::Uninstall { everything: false }, cx);
    }

    /// Update, repair, move and uninstall, or what is being done right now.
    pub(super) fn care_buttons(
        &self,
        place: &'static str,
        game: &Placed,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = |name: &str| SharedString::from(format!("{place}-{name}-{}", game.source_id));
        let act = |act: Act| {
            let game = game.clone();
            cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| {
                this.care(&game, act.clone());
                cx.notify();
            })
        };
        let row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .flex_shrink_0()
            .items_center()
            .gap(SPACE_2);
        if let Some(work) = self.work_on(game) {
            return row.when(work.doing != Doing::Uninstalling, |row| {
                row.child(
                    btn_compact(id("stop"), theme, t!("care.stop"), Some(Icon::Close), false)
                        .on_click(act(Act::Stop)),
                )
            });
        }
        if self.is_taken_care_of(game) {
            return row;
        }
        let (to_move, to_uninstall) = (game.clone(), game.clone());
        row.child(if game.newer.is_some() {
            btn_compact(
                id("update"),
                theme,
                t!("care.update"),
                Some(Icon::Download),
                true,
            )
            .on_click(act(Act::Update))
        } else {
            btn_compact(
                id("look"),
                theme,
                t!("care.look"),
                Some(Icon::Refresh),
                false,
            )
            .on_click(act(Act::LookForUpdate))
        })
        .child(
            btn_compact(
                id("repair"),
                theme,
                t!("care.repair"),
                Some(Icon::Repair),
                false,
            )
            .on_click(act(Act::Repair)),
        )
        .child(
            btn_compact(
                id("move"),
                theme,
                t!("care.move"),
                Some(Icon::Folder),
                false,
            )
            .on_click(
                cx.listener(move |this, _, _, cx| this.ask_where_to_move(to_move.clone(), cx)),
            ),
        )
        .child(
            btn_compact(
                id("uninstall"),
                theme,
                t!("care.uninstall"),
                Some(Icon::Close),
                false,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.ask_to_uninstall(to_uninstall.clone(), cx);
            })),
        )
    }

    /// For the page of a game: its version and what can be done with it.
    pub(super) fn render_care(
        &self,
        source: Source,
        source_id: &str,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let game = (self.care.placed.iter()).find(|p| p.is(source, source_id))?;
        let line = match self.work_on(game) {
            Some(work) => work_line(work),
            None => version_line(game),
        };
        Some(
            div()
                .flex()
                .flex_col()
                .gap(SPACE_2)
                .when(!line.is_empty(), |d| {
                    d.child(
                        div()
                            .text_size(TEXT_SM)
                            .text_color(theme.text_muted)
                            .child(line),
                    )
                })
                .child(self.care_buttons("copy-care", game, theme, cx)),
        )
    }

    /// Beside Play, only while there is something newer.
    pub(super) fn render_newer_version(
        &self,
        game: &Game,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let placed = self.placed_of(game).filter(|p| p.newer.is_some())?;
        if self.is_taken_care_of(placed) {
            return None;
        }
        let placed = placed.clone();
        Some(
            btn_standard(
                "hero-update",
                theme,
                t!("care.update"),
                Some(Icon::Download),
                false,
            )
            .h(px(44.0))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.care(&placed, Act::Update);
                cx.notify();
            })),
        )
    }

    /// The games that BOHCA installed, on the page of downloads.
    pub(super) fn render_placed(
        &mut self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let mut games = self.care.placed.clone();
        // Those that are being fetched again have a card above.
        games.retain(|game| {
            (self.downloads.list.iter()).all(|d| d.is_over() || !game.is(d.source, &d.source_id))
        });
        if games.is_empty() {
            return None;
        }
        // What is waiting for the person comes first.
        games.sort_by_key(|game| (game.newer.is_none(), game.title.to_lowercase()));
        let mut list = div()
            .flex()
            .flex_col()
            .gap(SPACE_3)
            .child(section_title(theme, t!("care.installed_by_bohca")).mt(SPACE_4));
        for game in &games {
            list = list.child(self.placed_card(game, theme, cx));
        }
        Some(list)
    }

    fn placed_card(
        &mut self,
        game: &Placed,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let meta = (self.data.games.iter())
            .position(|g| (g.records.iter()).any(|r| game.is(r.source, &r.source_id)))
            .and_then(|at| self.card_meta.get(at).cloned());
        let page = meta.as_ref().map(|meta| meta.id.clone());
        let cover = meta.map(|meta| self.small_cover(&meta));
        let work = self.work_on(game).cloned();
        let line = match &work {
            Some(work) => work_line(work),
            None => match version_line(game) {
                line if line.is_empty() => game.folder.display().to_string(),
                line => format!("{line}  ·  {}", game.folder.display()),
            },
        };
        let bar = (work.as_ref())
            .filter(|work| work.size > 0 && work.doing != Doing::Uninstalling)
            .map(|work| progress_bar(theme, percent(work) as f32 / 100.0, 6.0));
        let id = SharedString::from(format!("placed-open-{}", game.source_id));
        surface_card(theme)
            .p(SPACE_3)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_4)
                    .children(
                        cover.map(|cover| {
                            div().flex_shrink_0().w(px(52.0)).h(px(73.0)).child(cover)
                        }),
                    )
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
                                    .child(provider_mark(game.source, 15.0, theme.text_muted))
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(TEXT_LG)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme.text)
                                            .child(game.title.clone()),
                                    ),
                            )
                            .children(bar)
                            .child(
                                div()
                                    .truncate()
                                    .text_size(TEXT_MD)
                                    .text_color(theme.text_muted)
                                    .child(line),
                            )
                            .child(self.care_buttons("placed", game, theme, cx)),
                    )
                    .children(page.map(|page| {
                        btn_icon(id, theme, Icon::Forward, 30.0, false)
                            .named(t!("downloads.show_game"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_game_details(page.clone(), cx);
                            }))
                    })),
            )
            .into_any_element()
    }

    pub(super) fn render_care_dialog(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let dialog = self.care_dialog.as_ref()?;
        let game = &dialog.game;
        let title = match dialog.what {
            What::Move { .. } => t!("care.move_title", title = game.title),
            What::Uninstall { .. } => t!("care.uninstall_title", title = game.title),
        };
        let note = |text: String| {
            div()
                .text_size(TEXT_SM)
                .line_height(px(18.0))
                .text_color(theme.text_muted)
                .child(text)
        };
        let fact = |label: String, value: String| {
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .min_w_0()
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(theme.text_muted)
                        .child(label),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(TEXT_BASE)
                        .text_color(theme.text)
                        .child(value),
                )
        };
        let size = (dialog.size).map_or_else(|| "…".to_owned(), format_size);
        let close = |this: &mut Self, cx: &mut Context<Self>| {
            this.care_dialog = None;
            cx.notify();
        };
        let has_installer = dialog.has_uninstaller;
        let card = surface_elevated(theme)
            .id("care-dialog")
            .w(px(560.0))
            .max_w_full()
            .max_h_full()
            .overflow_y_scroll()
            .gap(SPACE_4)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_3)
                    .child(provider_mark(game.source, 22.0, theme.text_muted))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(18.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.text)
                            .child(title),
                    )
                    .child(
                        btn_icon("care-close", theme, Icon::Close, 30.0, false)
                            .named(t!("common.close"))
                            .on_click(cx.listener(move |this, _, _, cx| close(this, cx))),
                    ),
            )
            .child(fact(
                format!("{}  ·  {size}", t!("care.is_in")),
                game.folder.display().to_string(),
            ));
        let cancel = btn_standard("care-cancel", theme, t!("common.cancel"), None, false)
            .on_click(cx.listener(move |this, _, _, cx| close(this, cx)));
        let buttons = div().flex().flex_row().gap(SPACE_2);
        let card = match &dialog.what {
            What::Move { library, free } => {
                let tight = matches!((free, dialog.size), (Some(free), Some(size)) if *free < size);
                let goes_to = match library {
                    Some(library) => {
                        let name = game.folder.file_name().unwrap_or_default();
                        library.join(name).display().to_string()
                    }
                    None => t!("care.choose_a_folder").into(),
                };
                let mut label = t!("care.goes_to").to_owned();
                if let Some(free) = free {
                    let free = t!("downloads.free_there", size = format_size(*free));
                    label += &format!("  ·  {free}");
                }
                let ready = library.is_some();
                card.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(SPACE_3)
                        .child(fact(label, goes_to).flex_1())
                        .child(
                            btn_compact(
                                "care-folder",
                                theme,
                                t!("downloads.change_folder"),
                                Some(Icon::Folder),
                                false,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.send(Command::PickMoveFolder);
                                cx.notify();
                            })),
                        ),
                )
                .when(tight, |card| {
                    card.child(
                        note(t!("downloads.probably_not_enough_space").into())
                            .text_color(theme.error_text),
                    )
                })
                .child(note(t!("care.about_moving").into()))
                .when(has_installer, |card| {
                    card.child(note(t!("care.about_the_link").into()))
                })
                .child(
                    buttons
                        .when(ready, |row| {
                            row.child(
                                btn_primary_md(
                                    "care-move",
                                    theme,
                                    t!("care.move"),
                                    Some(Icon::Folder),
                                )
                                .h(px(36.0))
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        if let Some(CareDialog {
                                            game,
                                            what:
                                                What::Move {
                                                    library: Some(library),
                                                    ..
                                                },
                                            ..
                                        }) = this.care_dialog.take()
                                        {
                                            this.care(&game, Act::Move(library));
                                        }
                                        cx.notify();
                                    },
                                )),
                            )
                        })
                        .child(cancel),
                )
            }
            What::Uninstall { everything } => card
                .child(
                    checkbox(
                        "care-everything",
                        theme,
                        t!("care.delete_saves_too"),
                        *everything,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(CareDialog {
                            what: What::Uninstall { everything },
                            ..
                        }) = &mut this.care_dialog
                        {
                            *everything = !*everything;
                        }
                        cx.notify();
                    })),
                )
                .child(note(
                    if *everything {
                        t!("care.about_everything")
                    } else {
                        t!("care.about_what_stays")
                    }
                    .into(),
                ))
                .when(has_installer, |card| {
                    card.child(note(t!("care.about_the_uninstaller").into()))
                })
                .child(
                    buttons
                        .child(
                            btn_danger("care-uninstall", theme, t!("care.uninstall"))
                                .h(px(36.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(CareDialog {
                                        game,
                                        what: What::Uninstall { everything },
                                        ..
                                    }) = this.care_dialog.take()
                                    {
                                        this.care(&game, Act::Uninstall { everything });
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(cancel),
                ),
        };
        Some(
            modal_backdrop("care-modal")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| close(this, cx)),
                )
                .child(card),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bohca_core::downloads::Version;

    #[test]
    fn work_without_a_size_shows_no_percentage() {
        let mut work = Work {
            source: Source::Itch,
            source_id: "1".into(),
            doing: Doing::Moving,
            done: 5,
            size: 0,
        };
        assert_eq!(percent(&work), 0);
        assert!(!work_line(&work).contains('%'));
        work.size = 10;
        assert_eq!(percent(&work), 50);
        // A file that grew meanwhile.
        work.done = 11;
        assert_eq!(percent(&work), 100);
    }

    #[test]
    fn a_newer_version_is_named_if_it_has_a_name_of_its_own() {
        let version = |name: Option<&str>| Version {
            name: name.map(str::to_owned),
            ..Version::default()
        };
        let mut game = Placed {
            source: Source::Itch,
            source_id: "1".into(),
            title: "Example".into(),
            folder: PathBuf::new(),
            program: PathBuf::new(),
            arguments: vec![],
            page: String::new(),
            placed_at: 0,
            version: version(None),
            newer: None,
            looked_at: 0,
        };
        assert_eq!(version_line(&game), "");
        game.version = version(Some("1.0"));
        game.newer = Some(version(Some("2.0")));
        let line = version_line(&game);
        assert!(line.contains("1.0") && line.contains("2.0"));
        // The makers forgot to count up.
        game.newer = Some(version(Some("1.0")));
        assert_eq!(version_line(&game).matches("1.0").count(), 1);
    }
}
