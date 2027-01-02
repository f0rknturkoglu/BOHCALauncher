//! Programs that are opened together with games: on the page of a game, in the settings, and
//! the dialog for one of them.
use super::{
    BohcaApp,
    assets::Icon,
    components::{
        btn_compact, btn_danger, btn_icon, btn_primary_md, btn_standard, checkbox, modal_backdrop,
        section_group, surface_elevated, text_input::TextInput,
    },
    details::page_card,
    reach::Reach,
    theme::{RADIUS_MD, SPACE_2, SPACE_3, TEXT_BASE, TEXT_LG, TEXT_SM, ThemeTokens},
};
use crate::worker::Command;
use bohca_core::{Game, Uuid, companions::Companion, t};
use gpui::{
    AnyElement, Context, Div, Entity, FontWeight, MouseButton, SharedString, Stateful, div,
    prelude::*, px,
};
use std::path::PathBuf;

/// The dialog for one program.
pub(super) struct CompanionEditor {
    companion: Companion,
    /// Not in the list yet.
    is_new: bool,
    /// The game on whose page it was opened.
    game: Option<String>,
    name: Entity<TextInput>,
    arguments: Entity<TextInput>,
}

impl BohcaApp {
    fn keep_companions(&mut self, cx: &mut Context<Self>) {
        self.send(Command::Settings(Box::new(self.settings.clone())));
        cx.notify();
    }

    pub(super) fn on_companion_picked(
        &mut self,
        game: Option<String>,
        path: PathBuf,
        cx: &mut Context<Self>,
    ) {
        let known = (self.settings.companions.iter())
            .find(|companion| companion.program == path)
            .cloned();
        let is_new = known.is_none();
        let mut companion = known.unwrap_or_else(|| {
            let (name, arguments) = bohca_platform_windows::beside::started_by_its_updater(&path)
                .unwrap_or_else(|| {
                    let name = path.file_stem().unwrap_or_default().to_string_lossy();
                    (name.into_owned(), String::new())
                });
            Companion {
                id: Uuid::new_v4().to_string(),
                name,
                program: path,
                arguments,
                close_after: true,
                every_game: game.is_none(),
                games: Default::default(),
            }
        });
        companion.games.extend(game.clone());
        self.edit_companion(companion, is_new, game, cx);
    }

    fn edit_companion(
        &mut self,
        companion: Companion,
        is_new: bool,
        game: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let (name, arguments) = (companion.name.clone(), companion.arguments.clone());
        let filled = |key: &'static str, text: String, cx: &mut Context<Self>| {
            cx.new(|cx| {
                let mut input = TextInput::new(cx, key);
                input.set_text(text, cx);
                input
            })
        };
        self.companion_editor = Some(CompanionEditor {
            companion,
            is_new,
            game,
            name: filled("companions.name", name, cx),
            arguments: filled("companions.arguments", arguments, cx),
        });
        cx.notify();
    }

    fn save_companion(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.companion_editor.take() else {
            return;
        };
        let mut companion = editor.companion;
        let name = editor.name.read(cx).text().trim().to_owned();
        if !name.is_empty() {
            companion.name = name;
        }
        companion.arguments = editor.arguments.read(cx).text().trim().to_owned();
        let list = &mut self.settings.companions;
        match list.iter_mut().find(|known| known.id == companion.id) {
            Some(known) => *known = companion,
            None => list.push(companion),
        }
        self.keep_companions(cx);
    }

    /// How many games it goes with, for the settings.
    fn companion_goes_with(&self, companion: &Companion) -> String {
        if companion.every_game {
            return t!("companions.every_game").into();
        }
        // A game may have been taken out of the library since.
        let mut titles = (self.data.games.iter())
            .filter(|game| companion.games.contains(&game.id))
            .map(|game| game.title.as_str());
        match (titles.next(), titles.count()) {
            (None, _) => t!("companions.no_game").into(),
            (Some(title), 0) => title.to_owned(),
            (Some(_), more) => t!("companions.with_games", count = more + 1),
        }
    }

    fn companion_row(
        &self,
        companion: &Companion,
        game: Option<&str>,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let (edited, from) = (companion.clone(), game.map(str::to_owned));
        let named = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(match game {
                Some(game) => {
                    let (id, game) = (companion.id.clone(), game.to_owned());
                    checkbox(
                        SharedString::from(format!("companion-{id}")),
                        theme,
                        companion.name.clone(),
                        companion.goes_with(&game),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let list = &mut this.settings.companions;
                        let Some(known) = list.iter_mut().find(|known| known.id == id) else {
                            return;
                        };
                        // One that goes with every game is changed in its dialog.
                        if known.every_game {
                            let known = known.clone();
                            return this.edit_companion(known, false, Some(game.clone()), cx);
                        }
                        if !known.games.remove(&game) {
                            known.games.insert(game.clone());
                        }
                        this.keep_companions(cx);
                    }))
                    .into_any_element()
                }
                None => div()
                    .truncate()
                    .text_size(TEXT_BASE)
                    .text_color(theme.text)
                    .child(companion.name.clone())
                    .into_any_element(),
            })
            .when(game.is_none() || companion.every_game, |d| {
                d.child(
                    div()
                        .truncate()
                        .text_size(TEXT_SM)
                        .text_color(theme.text_muted)
                        .child(self.companion_goes_with(companion)),
                )
            });
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(SPACE_2)
            .p(SPACE_2)
            .rounded(RADIUS_MD)
            .bg(theme.extreme_bg)
            .border_1()
            .border_color(theme.border_subtle)
            .child(named)
            .child(
                btn_icon(
                    SharedString::from(format!("companion-edit-{}", companion.id)),
                    theme,
                    Icon::Edit,
                    28.0,
                    false,
                )
                .named(t!("companions.change"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit_companion(edited.clone(), false, from.clone(), cx);
                })),
            )
    }

    fn companion_adder(
        &self,
        game: Option<String>,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        div().flex().flex_row().child(
            btn_standard(
                "companion-add",
                theme,
                t!("companions.add"),
                Some(Icon::Plus),
                false,
            )
            .on_click(cx.listener(move |this, _, _, _| {
                this.send(Command::PickCompanion(game.clone()));
            })),
        )
    }

    pub(super) fn render_companions_card(
        &self,
        game: &Game,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut card = page_card(theme)
            .gap(SPACE_2)
            .child(
                div()
                    .text_size(TEXT_LG)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child(t!("companions.title")),
            )
            .child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(theme.text_muted)
                    .child(t!("companions.note")),
            );
        for companion in &self.settings.companions {
            card = card.child(self.companion_row(companion, Some(&game.id), theme, cx));
        }
        card.child(self.companion_adder(Some(game.id.clone()), theme, cx))
    }

    pub(super) fn render_companions_settings(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut group = section_group(theme, t!("companions.title"), t!("companions.note"));
        for companion in &self.settings.companions {
            group = group.child(self.companion_row(companion, None, theme, cx));
        }
        group.child(self.companion_adder(None, theme, cx))
    }

    pub(super) fn render_companion_editor(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let editor = self.companion_editor.as_ref()?;
        let companion = &editor.companion;
        let label = |text: &'static str| {
            div()
                .text_size(TEXT_SM)
                .text_color(theme.text_muted)
                .child(text)
        };
        let close = |this: &mut Self, cx: &mut Context<Self>| {
            this.companion_editor = None;
            cx.notify();
        };
        let id = companion.id.clone();
        let this_game: Option<AnyElement> = (editor.game.as_ref())
            .filter(|_| !companion.every_game)
            .map(|game| {
                let (on, game) = (companion.games.contains(game), game.clone());
                checkbox("companion-this-game", theme, t!("companions.this_game"), on)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(editor) = &mut this.companion_editor
                            && !editor.companion.games.remove(&game)
                        {
                            editor.companion.games.insert(game.clone());
                        }
                        cx.notify();
                    }))
                    .into_any_element()
            });
        let card = surface_elevated(theme)
            .w(px(480.0))
            .max_w_full()
            .gap(SPACE_3)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.text)
                            .child(t!("companions.title")),
                    )
                    .child(
                        btn_compact("companion-cancel", theme, t!("common.cancel"), None, false)
                            .on_click(cx.listener(move |this, _, _, cx| close(this, cx))),
                    ),
            )
            .child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(theme.text_muted)
                    .child(companion.program.display().to_string()),
            )
            .child(label(t!("companions.name")))
            .child(editor.name.clone())
            .child(label(t!("companions.arguments")))
            .child(editor.arguments.clone())
            .child(
                checkbox(
                    "companion-every-game",
                    theme,
                    t!("companions.every_game"),
                    companion.every_game,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(editor) = &mut this.companion_editor {
                        editor.companion.every_game = !editor.companion.every_game;
                    }
                    cx.notify();
                })),
            )
            .children(this_game)
            .child(
                checkbox(
                    "companion-close-after",
                    theme,
                    t!("companions.close_after"),
                    companion.close_after,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(editor) = &mut this.companion_editor {
                        editor.companion.close_after = !editor.companion.close_after;
                    }
                    cx.notify();
                })),
            )
            .child(label(t!("companions.about_closing")))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap(SPACE_2)
                    .when(!editor.is_new, |d| {
                        d.child(
                            btn_danger("companion-remove", theme, t!("companions.remove"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.companion_editor = None;
                                    this.settings.companions.retain(|known| known.id != id);
                                    this.keep_companions(cx);
                                })),
                        )
                    })
                    .child(
                        btn_primary_md("companion-save", theme, t!("modals.save"), None)
                            .on_click(cx.listener(|this, _, _, cx| this.save_companion(cx))),
                    ),
            );
        Some(
            modal_backdrop("companion-modal")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| close(this, cx)),
                )
                .child(card),
        )
    }
}
