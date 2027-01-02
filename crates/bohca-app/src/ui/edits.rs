//! What a person decides about their games, for one game or for many at once: status,
//! notes, rating, favorite, tags and hiding. All of it can be undone.

use crate::ui::reach::Reach;
use crate::ui::{
    BohcaApp,
    assets::Icon,
    components::{
        btn_compact, btn_icon, btn_primary_md, btn_standard, icon_svg, section_title,
        surface_elevated, text_input::TextInput,
    },
    state::Surface,
    theme::{
        RADIUS_CONTROL, RADIUS_SURFACE, SPACE_1, SPACE_2, SPACE_3, TEXT_BASE, TEXT_SM, ThemeTokens,
    },
};
use crate::worker::{Command, EditStep};
use bohca_core::{
    Game,
    edits::{Change, Edit, Status},
    t,
};
use gpui::{
    AnyElement, Context, Div, Entity, Focusable, FontWeight, Hsla, Modifiers, MouseButton, Role,
    SharedString, Stateful, div, prelude::*, px, relative,
};
use std::{collections::HashSet, time::Duration};

/// Steps that can be undone, the oldest go first.
const MOST_STEPS: usize = 100;
const TOAST_TIME: Duration = Duration::from_secs(7);

struct Step {
    /// What was done, as it is told to the person.
    what: String,
    /// The changes that take it back, or do it again.
    changes: Vec<Change>,
}

#[derive(Default)]
pub(super) struct Edits {
    done: Vec<Step>,
    undone: Vec<Step>,
    toast: Option<Toast>,
    toasts: u64,
    refill: bool,
}

struct Toast {
    text: String,
    offer: Option<Offer>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Offer {
    Undo,
    Redo,
    CouchMode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BulkMenu {
    Status,
    Tags,
}

/// Several games chosen in the library.
#[derive(Default)]
pub(super) struct Selection {
    pub on: bool,
    pub games: HashSet<String>,
    /// Where a range chosen with Shift starts.
    anchor: Option<String>,
    menu: Option<BulkMenu>,
}

impl Selection {
    pub fn contains(&self, id: &str) -> bool {
        self.on && self.games.contains(id)
    }
}

pub(super) struct NotesEditor {
    game: String,
    input: Entity<TextInput>,
}

pub(super) fn status_icon(status: Status) -> Icon {
    match status {
        Status::Playing => Icon::Library,
        Status::Backlog => Icon::Bookmark,
        Status::Completed => Icon::Goal,
        Status::Dropped => Icon::Close,
    }
}

pub(super) fn status_color(status: Status, theme: &ThemeTokens) -> Hsla {
    match status {
        Status::Playing => theme.accent_text,
        Status::Backlog => theme.text,
        Status::Completed => theme.installed_green,
        Status::Dropped => theme.text_muted,
    }
}

/// Tells what one edit did to `who`: the name of a game or a number of games.
fn tell(edit: &Edit, who: &str) -> String {
    match edit {
        Edit::Status(Some(status)) => t!("edits.status", who = who, status = status.label()),
        Edit::Status(None) => t!("edits.no_status", who = who),
        Edit::Notes(_) => t!("edits.notes", who = who),
        Edit::Rating(Some(score)) => t!("edits.rating", who = who, score = score),
        Edit::Rating(None) => t!("edits.no_rating", who = who),
        Edit::Favorite(true) => t!("edits.favorite", who = who),
        Edit::Favorite(false) => t!("edits.no_favorite", who = who),
        Edit::AddTag(tag) => t!("edits.tag_added", who = who, tag = tag),
        Edit::RemoveTag(tag) => t!("edits.tag_removed", who = who, tag = tag),
        Edit::Tags(_) => t!("edits.tags_changed", who = who),
        Edit::Field { .. } => t!("edits.details", who = who),
        Edit::Completion { .. } => t!("edits.completion", who = who),
        Edit::Artwork { .. } => t!("edits.picture", who = who),
        Edit::UnlockArtwork(_) => t!("edits.picture_unlocked", who = who),
        Edit::Prefer(_) | Edit::AddProfile(_) | Edit::RemoveProfile(_) => {
            t!("edits.launch", who = who)
        }
        Edit::Merge(_) => t!("edits.merged", who = who),
        Edit::Split(_) | Edit::Unmerge(_) => t!("edits.split", who = who),
        Edit::Hidden(true) => t!("edits.hidden", who = who),
        Edit::Hidden(false) => t!("edits.shown_again", who = who),
    }
}

/// Small choices for one game show their result right where they are made.
fn is_quiet(edit: &Edit, games: usize) -> bool {
    games == 1 && matches!(edit, Edit::Favorite(_) | Edit::Rating(_) | Edit::Notes(_))
}

impl BohcaApp {
    pub(super) fn edit_game(&mut self, id: &str, edit: Edit, cx: &mut Context<Self>) {
        self.edit_games(vec![id.to_owned()], edit, cx);
    }

    pub(super) fn edit_games(&mut self, games: Vec<String>, edit: Edit, cx: &mut Context<Self>) {
        if games.is_empty() {
            return;
        }
        self.show_edit(&games, &edit);
        self.send(Command::Edit {
            changes: vec![Change { games, edit }],
            step: EditStep::New,
        });
        cx.notify();
    }

    /// Several edits of one game that are taken back together.
    pub(super) fn edit_together(&mut self, id: &str, edits: Vec<Edit>, cx: &mut Context<Self>) {
        let games = vec![id.to_owned()];
        self.send(Command::Edit {
            changes: (edits.into_iter())
                .map(|edit| Change {
                    games: games.clone(),
                    edit,
                })
                .collect(),
            step: EditStep::New,
        });
        cx.notify();
    }

    /// Shows an edit at once; the library follows as soon as it is stored.
    fn show_edit(&mut self, games: &[String], edit: &Edit) {
        let games: HashSet<&str> = games.iter().map(String::as_str).collect();
        for game in &mut self.data.games {
            if !games.contains(game.id.as_str()) {
                continue;
            }
            match edit {
                Edit::Status(status) => game.status = *status,
                Edit::Notes(notes) => game.notes = notes.trim().to_owned(),
                Edit::Favorite(favorite) => game.favorite = *favorite,
                Edit::Rating(Some(score)) => {
                    let field = "user_rating".to_owned();
                    game.metadata.insert(field, score.to_string());
                }
                Edit::Rating(None) => {
                    game.metadata.remove("user_rating");
                }
                Edit::AddTag(tag) if !game.tags.contains(tag) => game.tags.push(tag.clone()),
                Edit::RemoveTag(tag) => game.tags.retain(|t| t != tag),
                Edit::Tags(tags) => game.tags.clone_from(tags),
                _ => {}
            }
        }
        for meta in &mut self.card_meta {
            if games.contains(meta.id.as_str()) {
                match edit {
                    Edit::Status(status) => meta.status = *status,
                    Edit::Favorite(favorite) => meta.favorite = *favorite,
                    Edit::Rating(rating) => meta.rating = *rating,
                    _ => {}
                }
            }
        }
        self.refresh_summary();
    }

    /// The library stored an edit. `back` takes it back.
    pub(super) fn on_edited(
        &mut self,
        step: EditStep,
        made: &[Change],
        back: Vec<Change>,
        cx: &mut Context<Self>,
    ) {
        if back.is_empty() {
            return;
        }
        match step {
            EditStep::New => {
                let Some(edit) = made.first().map(|change| &change.edit) else {
                    return;
                };
                let changed: HashSet<&String> = back.iter().flat_map(|c| &c.games).collect();
                let who = match changed.iter().next() {
                    Some(one) if changed.len() == 1 => {
                        (self.data.games.iter().find(|g| &g.id == *one))
                            .map_or_else(|| t!("edits.this_game").to_owned(), |g| g.title.clone())
                    }
                    _ => t!("library.n_games", n = changed.len()),
                };
                let what = tell(edit, &who);
                let quiet = is_quiet(edit, changed.len());
                self.edits.undone.clear();
                if self.edits.done.len() >= MOST_STEPS {
                    self.edits.done.remove(0);
                }
                self.edits.done.push(Step {
                    what: what.clone(),
                    changes: back,
                });
                if quiet {
                    // An older offer to undo would now undo this one instead.
                    self.edits.toast = None;
                } else {
                    self.show_toast(what, Some(Offer::Undo), cx);
                }
            }
            EditStep::Undo(what) => {
                self.edits.refill = true;
                self.show_toast(t!("edits.undone", what = what), Some(Offer::Redo), cx);
                self.edits.undone.push(Step {
                    what,
                    changes: back,
                });
            }
            EditStep::Redo(what) => {
                self.edits.refill = true;
                self.show_toast(what.clone(), Some(Offer::Undo), cx);
                self.edits.done.push(Step {
                    what,
                    changes: back,
                });
            }
        }
        cx.notify();
    }

    /// Taking back or doing again failed, so the step stays for another try.
    pub(super) fn on_not_edited(&mut self, step: EditStep, changes: Vec<Change>) {
        match step {
            EditStep::New => {}
            EditStep::Undo(what) => self.edits.done.push(Step { what, changes }),
            EditStep::Redo(what) => self.edits.undone.push(Step { what, changes }),
        }
    }

    /// The edit dialog shows what is stored again after something was taken back.
    pub(super) fn refill_edit_dialog(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.edits.refill) && self.details_edit_open {
            self.fill_edit_dialog(cx);
        }
    }

    pub(super) fn show_toast(
        &mut self,
        text: String,
        offer: Option<Offer>,
        cx: &mut Context<Self>,
    ) {
        self.edits.toast = Some(Toast { text, offer });
        self.edits.toasts += 1;
        let shown = self.edits.toasts;
        // Somebody with a controller in the hand needs a moment for the mouse.
        let time = match offer {
            Some(Offer::CouchMode) => TOAST_TIME * 2,
            _ if self.couch.is_some() => TOAST_TIME * 2,
            _ => TOAST_TIME,
        };
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(time).await;
            let _ = this.update(cx, |app, cx| {
                if app.edits.toasts == shown {
                    app.edits.toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn can_undo(&self) -> bool {
        !self.edits.done.is_empty()
    }

    pub(super) fn undo_edit(&mut self, cx: &mut Context<Self>) {
        if let Some(step) = self.edits.done.pop() {
            self.send(Command::Edit {
                changes: step.changes,
                step: EditStep::Undo(step.what),
            });
            cx.notify();
        }
    }

    pub(super) fn redo_edit(&mut self, cx: &mut Context<Self>) {
        if let Some(step) = self.edits.undone.pop() {
            self.send(Command::Edit {
                changes: step.changes,
                step: EditStep::Redo(step.what),
            });
            cx.notify();
        }
    }

    /// Another library was read in; the steps kept here belong to the old one.
    pub(super) fn forget_edits(&mut self) {
        self.edits = Edits::default();
    }

    pub(super) fn render_edit_toast(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        // While games are being chosen it sits on top of their bar.
        if self.selection.on && self.surface == Surface::Library {
            return None;
        }
        let bottom = if self.is_busy() && !self.notifications_open {
            72.0
        } else {
            18.0
        };
        let toast = self.toast_box(theme, cx)?;
        // In couch mode the keys are at the bottom and the eyes are far away.
        let couch = self.couch.is_some();
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .when(couch, |d| d.top(px(88.0)))
                .when(!couch, |d| d.bottom(px(bottom)))
                .flex()
                .justify_center()
                .child(toast)
                .into_any_element(),
        )
    }

    fn toast_box(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let toast = self.edits.toast.as_ref()?;
        let couch = self.couch.is_some();
        let act = toast.offer.map(|offer| {
            let (label, keys) = match offer {
                Offer::Undo => (t!("edits.undo"), "Ctrl+Z"),
                Offer::Redo => (t!("edits.redo"), "Ctrl+Y"),
                Offer::CouchMode => (t!("couch.open_mode"), "F11"),
            };
            btn_compact("edit-toast-act", theme, label, None, true)
                .named(keys)
                .on_click(cx.listener(move |this, _, _, cx| match offer {
                    Offer::Undo => this.undo_edit(cx),
                    Offer::Redo => this.redo_edit(cx),
                    Offer::CouchMode => {
                        this.edits.toast = None;
                        this.couch_due = true;
                        cx.notify();
                    }
                }))
        });
        Some(
            surface_elevated(theme)
                .id("edit-toast")
                .occlude()
                .flex_row()
                .items_center()
                .gap(SPACE_3)
                .max_w(px(if couch { 860.0 } else { 560.0 }))
                .min_h(px(46.0))
                .py(px(if couch { 14.0 } else { 8.0 }))
                .pl(px(16.0))
                .pr(px(if act.is_some() { 8.0 } else { 16.0 }))
                .child(
                    div()
                        .min_w_0()
                        .text_size(if couch { px(21.0) } else { TEXT_BASE })
                        .text_color(theme.text)
                        .child(toast.text.clone()),
                )
                .children(act),
        )
    }

    /// The four statuses; choosing the current one again clears it.
    pub(super) fn render_status_choice(
        &self,
        place: &'static str,
        game: &Game,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut rows = div().flex().flex_col().gap(px(6.0)).w_full();
        for pair in Status::ALL.chunks(2) {
            let mut row = div().flex().flex_row().gap(px(6.0)).w_full();
            for &status in pair {
                let chosen = game.status == Some(status);
                let id = game.id.clone();
                let hover = theme.glass_hover;
                let color = if chosen {
                    status_color(status, theme)
                } else {
                    theme.text_muted
                };
                row = row.child(
                    div()
                        .id((place, status as usize))
                        .reach(Role::RadioButton, status.label())
                        .aria_selected(chosen)
                        .flex()
                        .flex_row()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .gap(px(7.0))
                        .h(px(34.0))
                        .px(px(10.0))
                        .rounded(RADIUS_CONTROL)
                        .bg(if chosen {
                            theme.selection_bg
                        } else {
                            theme.glass
                        })
                        .border_1()
                        .border_color(if chosen {
                            color.opacity(0.6)
                        } else {
                            gpui::transparent_black()
                        })
                        .cursor_pointer()
                        .when(!chosen, |d| d.hover(move |s| s.bg(hover)))
                        .text_size(TEXT_BASE)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text)
                        .child(icon_svg(status_icon(status), 14.0, color))
                        .child(div().min_w_0().truncate().child(status.label()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.context_menu = None;
                            let status = (!chosen).then_some(status);
                            this.edit_games(this.games_meant(&id), Edit::Status(status), cx);
                        })),
                );
            }
            rows = rows.child(row);
        }
        rows
    }

    /// Status and notes on the game page.
    pub(super) fn render_own_card(
        &self,
        card: Div,
        game: &Game,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let (edit_id, add_id) = (game.id.clone(), game.id.clone());
        let editor = (self.notes_editor.as_ref()).filter(|editor| editor.game == game.id);
        let hover = theme.glass;
        card.gap(SPACE_3)
            .child(section_title(theme, t!("edits.status_and_notes")))
            .child(self.render_status_choice("own-status", game, theme, cx))
            .map(|d| match editor {
                Some(editor) => d.child(editor.input.clone()).child(
                    div().flex().flex_row().justify_end().child(
                        btn_compact(
                            "notes-done",
                            theme,
                            t!("edits.done"),
                            Some(Icon::Check),
                            true,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.keep_notes(cx))),
                    ),
                ),
                None if game.notes.is_empty() => d.child(
                    div().flex().child(
                        btn_compact(
                            "notes-add",
                            theme,
                            t!("edits.add_a_note"),
                            Some(Icon::Edit),
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.edit_notes(&add_id, cx))),
                    ),
                ),
                None => d.child(
                    div()
                        .id("notes-text")
                        .reach(Role::Button, t!("edits.edit_note"))
                        .px(SPACE_2)
                        .mx(px(-8.0))
                        .py(px(6.0))
                        .rounded(RADIUS_CONTROL)
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover))
                        .named(t!("edits.edit_note"))
                        .text_size(px(14.0))
                        .line_height(px(22.0))
                        .text_color(theme.text)
                        .child(game.notes.clone())
                        .on_click(cx.listener(move |this, _, _, cx| this.edit_notes(&edit_id, cx))),
                ),
            })
    }

    pub(super) fn edit_notes(&mut self, id: &str, cx: &mut Context<Self>) {
        self.keep_notes(cx);
        let Some(game) = self.data.games.iter().find(|g| g.id == id) else {
            return;
        };
        let notes = game.notes.clone();
        let input = cx.new(|cx| {
            TextInput::new(cx, "edits.where_you_left_off")
                .multiline(true, 5)
                .with_text(notes)
        });
        self.focus_next = Some(input.focus_handle(cx));
        self.notes_editor = Some(NotesEditor {
            game: id.to_owned(),
            input,
        });
        cx.notify();
    }

    /// Stores what is being written. Notes are never thrown away: leaving the page keeps
    /// them too, and undo brings the old ones back.
    pub(super) fn keep_notes(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.notes_editor.take() else {
            return;
        };
        let written = editor.input.read(cx).text().trim().to_owned();
        let changed =
            (self.data.games.iter()).any(|game| game.id == editor.game && game.notes != written);
        if changed {
            self.edit_game(&editor.game, Edit::Notes(written), cx);
        }
        self.focus_next = Some(self.focus_handle.clone());
        cx.notify();
    }

    /// An action on one of several chosen games means all of them.
    pub(super) fn games_meant(&self, id: &str) -> Vec<String> {
        if self.selection.contains(id) {
            self.selection.games.iter().cloned().collect()
        } else {
            vec![id.to_owned()]
        }
    }

    pub(super) fn start_selecting(&mut self, id: Option<&str>, cx: &mut Context<Self>) {
        self.selection = Selection {
            on: true,
            games: id.map(str::to_owned).into_iter().collect(),
            anchor: id.map(str::to_owned),
            menu: None,
        };
        self.quick_view = None;
        cx.notify();
    }

    pub(super) fn stop_selecting(&mut self, cx: &mut Context<Self>) {
        self.selection = Selection::default();
        cx.notify();
    }

    pub(super) fn select_all_shown(&mut self, cx: &mut Context<Self>) {
        if !self.selection.on {
            self.start_selecting(None, cx);
        }
        self.selection.games = (self.filtered.iter())
            .filter_map(|&index| self.data.games.get(index).map(|game| game.id.clone()))
            .collect();
        cx.notify();
    }

    /// Ctrl or Shift with a click chooses games, and starts choosing them.
    /// Returns whether the click was used for that.
    pub(super) fn select_click(
        &mut self,
        id: &str,
        keys: Modifiers,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.surface != Surface::Library || !(self.selection.on || keys.control || keys.shift) {
            return false;
        }
        if !self.selection.on {
            let from = self.quick_view.clone().filter(|_| keys.shift);
            self.start_selecting(from.as_deref(), cx);
        }
        let place = |id: &str| {
            (self.filtered.iter())
                .position(|&index| self.data.games.get(index).is_some_and(|g| g.id == id))
        };
        let from = self.selection.anchor.as_deref().and_then(place);
        if keys.shift
            && let (Some(from), Some(to)) = (from, place(id))
        {
            let range: Vec<String> = (self.filtered[from.min(to)..=from.max(to)].iter())
                .filter_map(|&index| self.data.games.get(index).map(|g| g.id.clone()))
                .collect();
            self.selection.games.extend(range);
        } else {
            if !self.selection.games.remove(id) {
                self.selection.games.insert(id.to_owned());
            }
            self.selection.anchor = Some(id.to_owned());
        }
        cx.notify();
        true
    }

    pub(super) fn chosen_games(&self) -> impl Iterator<Item = &Game> {
        (self.data.games.iter()).filter(|game| self.selection.games.contains(&game.id))
    }

    fn edit_chosen(&mut self, edit: Edit, cx: &mut Context<Self>) {
        let games = self.selection.games.iter().cloned().collect();
        self.edit_games(games, edit, cx);
    }

    pub(super) fn add_typed_tag(&mut self, cx: &mut Context<Self>) {
        let tag = self.bulk_tag_input.read(cx).text().trim().to_owned();
        if tag.is_empty() {
            return;
        }
        self.bulk_tag_input
            .update(cx, |input, cx| input.set_text("", cx));
        self.edit_chosen(Edit::AddTag(tag), cx);
    }

    /// What can be done with the chosen games, under the library.
    pub(super) fn render_selection_bar(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if !self.selection.on {
            return None;
        }
        let count = self.selection.games.len();
        let some = count > 0;
        let shown = self.games_in_view();
        let favorites = some && self.chosen_games().all(|game| game.favorite);
        let open = self.selection.menu.filter(|_| some);
        let toggle = |id: &'static str, label, icon, menu: BulkMenu| {
            btn_standard(id, theme, label, Some(icon), open == Some(menu)).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.selection.menu = (this.selection.menu != Some(menu)).then_some(menu);
                    if menu == BulkMenu::Tags {
                        this.focus_next = Some(this.bulk_tag_input.focus_handle(cx));
                    }
                    cx.notify();
                },
            ))
        };
        let label: SharedString = if some {
            t!("edits.count_chosen", count = count).into()
        } else {
            t!("edits.click_games_to_choose_them").into()
        };
        let row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(SPACE_2)
            .child(
                div()
                    .flex_1()
                    .min_w(px(90.0))
                    .truncate()
                    .text_size(TEXT_BASE)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child(label),
            )
            .when(count < shown, |d| {
                d.child(
                    btn_standard(
                        "bulk-all",
                        theme,
                        t!("edits.choose_all", count = shown),
                        None,
                        false,
                    )
                    .named("Ctrl+A")
                    .on_click(cx.listener(|this, _, _, cx| this.select_all_shown(cx))),
                )
            })
            .when(some, |d| {
                d.child(toggle(
                    "bulk-status",
                    t!("common.status"),
                    Icon::Goal,
                    BulkMenu::Status,
                ))
                .child(toggle(
                    "bulk-tags",
                    t!("edits.tags"),
                    Icon::Collections,
                    BulkMenu::Tags,
                ))
                .child(
                    btn_icon(
                        "bulk-favorite",
                        theme,
                        if favorites {
                            Icon::HeartFilled
                        } else {
                            Icon::Heart
                        },
                        36.0,
                        false,
                    )
                    .named(if favorites {
                        t!("common.remove_favorite")
                    } else {
                        t!("common.favorite")
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.edit_chosen(Edit::Favorite(!favorites), cx);
                    })),
                )
                .child(
                    btn_standard("bulk-hide", theme, t!("edits.hide"), None, false)
                        .named(t!("edits.files_and_history_stay"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.edit_chosen(Edit::Hidden(true), cx);
                        })),
                )
                .children(self.bulk_care_buttons(theme, cx))
            })
            .child(
                btn_primary_md("bulk-done", theme, t!("edits.done"), None)
                    .on_click(cx.listener(|this, _, _, cx| this.stop_selecting(cx))),
            );
        let menu = open.map(|menu| match menu {
            BulkMenu::Status => self.render_bulk_status(theme, cx).into_any_element(),
            BulkMenu::Tags => self.render_bulk_tags(theme, cx).into_any_element(),
        });
        Some(
            div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .gap(SPACE_2)
                .mb(px(14.0))
                .px(SPACE_3)
                .py(px(8.0))
                .rounded(RADIUS_SURFACE)
                .bg(theme.elevated_bg)
                .border_1()
                .border_color(theme.border)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .relative()
                .children(self.toast_box(theme, cx).map(|toast| {
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom(relative(1.0))
                        .pb(px(10.0))
                        .flex()
                        .justify_center()
                        .child(toast)
                }))
                .children(menu)
                .child(row),
        )
    }

    fn render_bulk_status(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> Div {
        let choices = (Status::ALL.into_iter().map(Some)).chain([None]);
        let mut row = div().flex().flex_row().flex_wrap().gap(SPACE_1);
        for (at, status) in choices.enumerate() {
            let all = self.chosen_games().all(|game| game.status == status);
            row = row.child(
                btn_compact(
                    ("bulk-status-choice", at),
                    theme,
                    status.map_or_else(|| t!("edits.no_status_choice"), Status::label),
                    status.map(status_icon),
                    all,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.selection.menu = None;
                    this.edit_chosen(Edit::Status(status), cx);
                })),
            );
        }
        row
    }

    fn render_bulk_tags(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> Stateful<Div> {
        let mut row = div()
            .id("bulk-tag-choices")
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(SPACE_1)
            .max_h(px(140.0))
            .overflow_y_scroll()
            .child(div().w(px(200.0)).child(self.bulk_tag_input.clone()))
            .child(
                btn_compact(
                    "bulk-tag-add",
                    theme,
                    t!("edits.add_tag"),
                    Some(Icon::Plus),
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| this.add_typed_tag(cx))),
            );
        for (at, tag) in self.known_tags.iter().enumerate() {
            let all = self.chosen_games().all(|game| game.tags.contains(tag));
            let tag = tag.clone();
            row = row.child(
                btn_compact(
                    ("bulk-tag", at),
                    theme,
                    tag.clone(),
                    all.then_some(Icon::Check),
                    all,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let edit = if all {
                        Edit::RemoveTag(tag.clone())
                    } else {
                        Edit::AddTag(tag.clone())
                    };
                    this.edit_chosen(edit, cx);
                })),
            );
        }
        row
    }

    /// Leaves the menu of the bar first, then the choice itself.
    pub(super) fn leave_selecting(&mut self, cx: &mut Context<Self>) {
        if self.selection.menu.take().is_none() {
            self.stop_selecting(cx);
        }
        self.focus_next = Some(self.focus_handle.clone());
        cx.notify();
    }
}

/// A status in a line of small facts.
pub(super) fn status_mark(status: Status, theme: &ThemeTokens) -> Div {
    div()
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .gap(px(4.0))
        .text_size(TEXT_SM)
        .text_color(status_color(status, theme))
        .child(icon_svg(
            status_icon(status),
            13.0,
            status_color(status, theme),
        ))
        .child(status.label())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_choices_for_one_game_stay_quiet() {
        assert!(is_quiet(&Edit::Favorite(true), 1));
        assert!(is_quiet(&Edit::Notes("Boss".into()), 1));
        assert!(!is_quiet(&Edit::Favorite(true), 2));
        assert!(!is_quiet(&Edit::Status(None), 1));
        assert!(!is_quiet(&Edit::Hidden(true), 1));
    }
}
