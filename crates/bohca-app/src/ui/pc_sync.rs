//! Settings page for sharing the library with the person's other PCs, and the saves from there.
use crate::{
    ui::{
        BohcaApp,
        assets::Icon,
        components::{
            btn_compact, btn_danger, btn_primary_md, btn_standard, checkbox, icon_svg,
            section_group, text_input::TextInput,
        },
        state::format_relative_time,
        theme::{RADIUS_MD, SPACE_2, SPACE_3, TEXT_BASE, TEXT_SM, ThemeTokens},
    },
    worker::{
        Command,
        pc_sync::{Act, Elsewhere, State},
        saves::Work,
    },
};
use bohca_connectors::pc_folder::SHORTEST_PASSWORD;
use bohca_core::{Game, t};
use bohca_platform_windows::save_backup::format_size;
use gpui::{Context, Entity, FontWeight, Window, div, prelude::*, px};
use std::path::Path;

pub struct PcSync {
    pub state: State,
    password: Entity<TextInput>,
    repeated: Entity<TextInput>,
    /// What is wrong with the passwords.
    complaint: Option<&'static str>,
    /// The next click on the button turns it off.
    stopping: bool,
}

impl PcSync {
    pub fn new(cx: &mut Context<BohcaApp>) -> Self {
        Self {
            state: State::default(),
            password: cx.new(|cx| TextInput::new(cx, "pc_sync.password").masked(true)),
            repeated: cx.new(|cx| TextInput::new(cx, "pc_sync.password_again").masked(true)),
            complaint: None,
            stopping: false,
        }
    }

    pub fn told(&mut self, state: State) {
        self.stopping &= state.folder.is_some();
        self.state = state;
    }
}

impl BohcaApp {
    pub(super) fn render_pc_sync(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> gpui::Div {
        let state = &self.pc_sync.state;
        let page = div().flex().flex_col().w_full().gap(px(16.0));
        let page = match &state.folder {
            Some(folder) => page
                .child(self.render_sync_state(folder, theme, cx))
                .child(self.render_sync_choices(theme, cx))
                .child(render_other_pcs(state, theme)),
            None => page.child(self.render_sync_start(theme, cx)),
        };
        page.child(
            section_group(theme, t!("pc_sync.what_is_synced"), "")
                .gap(SPACE_2)
                .child(note(theme).child(t!("pc_sync.this_is_synced")))
                .child(note(theme).child(t!("pc_sync.this_is_not_synced"))),
        )
    }

    fn render_sync_start(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> gpui::Div {
        let state = &self.pc_sync.state;
        let section = section_group(
            theme,
            t!("pc_sync.keep_your_pcs_the_same"),
            t!("pc_sync.how_it_works"),
        );
        let choose = |label: &'static str| {
            btn_standard("sync-choose", theme, label, Some(Icon::Folder), false).on_click(
                cx.listener(|this, _, _, cx| {
                    this.send(Command::PcSync(Act::Choose));
                    cx.notify();
                }),
            )
        };
        let Some((folder, exists)) = state.chosen.clone() else {
            return section
                .child(div().flex().child(choose(t!("pc_sync.choose_folder"))))
                .child(note(theme).child(t!("pc_sync.which_folders_fit")))
                .children(trouble(state, theme));
        };
        let (explanation, start) = if exists {
            (t!("pc_sync.others_are_here"), t!("pc_sync.join"))
        } else {
            (t!("pc_sync.this_is_the_first"), t!("pc_sync.start"))
        };
        section
            .child(
                row()
                    .child(path(&folder, theme))
                    .child(choose(t!("pc_sync.another_folder"))),
            )
            .child(note(theme).child(explanation))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(SPACE_2)
                    .child(div().w(px(260.0)).child(self.pc_sync.password.clone()))
                    .when(!exists, |d| {
                        d.child(div().w(px(260.0)).child(self.pc_sync.repeated.clone()))
                    }),
            )
            .children(self.pc_sync.complaint.map(|text| warning(theme, text)))
            .children(trouble(state, theme))
            .child(div().flex().child(if state.working {
                btn_standard("sync-start", theme, t!("pc_sync.working"), None, false)
            } else {
                btn_primary_md("sync-start", theme, start, Some(Icon::Lock)).on_click(cx.listener(
                    move |this, _, window, cx| {
                        this.start_syncing(&folder, exists, window, cx);
                    },
                ))
            }))
    }

    fn start_syncing(
        &mut self,
        folder: &Path,
        exists: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let page = &mut self.pc_sync;
        let password = page.password.read(cx).text().to_owned();
        page.complaint = if password.is_empty() {
            Some(t!("pc_sync.enter_the_password"))
        } else if !exists && password.chars().count() < SHORTEST_PASSWORD {
            Some(t!("pc_sync.longer_password"))
        } else if !exists && page.repeated.read(cx).text() != password {
            Some(t!("pc_sync.passwords_differ"))
        } else {
            None
        };
        if page.complaint.is_none() {
            for input in [page.password.clone(), page.repeated.clone()] {
                input.update(cx, |input, cx| input.clear(window, cx));
            }
            let folder = folder.to_path_buf();
            self.send(Command::PcSync(Act::Start { folder, password }));
        }
        cx.notify();
    }

    fn render_sync_state(
        &self,
        folder: &Path,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let state = &self.pc_sync.state;
        let (icon, color) = if state.trouble.is_some() {
            (Icon::Info, theme.warning_text)
        } else {
            (Icon::Installed, theme.installed_green)
        };
        let line = match state.synced_at {
            _ if state.working => t!("pc_sync.working").into(),
            Some(at) => t!("pc_sync.last_synced", time = format_relative_time(at)),
            None => t!("pc_sync.not_synced_yet").into(),
        };
        let stopping = self.pc_sync.stopping;
        section_group(theme, t!("pc_sync.syncing_is_on"), "")
            .child(
                row()
                    .flex_wrap()
                    .child(icon_svg(icon, 20.0, color))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(220.0))
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(strong(theme, line))
                            .child(path(folder, theme)),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(SPACE_2)
                            .ml_auto()
                            .child(
                                btn_standard(
                                    "sync-now",
                                    theme,
                                    t!("pc_sync.sync_now"),
                                    Some(Icon::Refresh),
                                    false,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.send(Command::PcSync(Act::Now));
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                btn_danger(
                                    "sync-stop",
                                    theme,
                                    if stopping {
                                        t!("pc_sync.really_turn_off")
                                    } else {
                                        t!("pc_sync.turn_off")
                                    },
                                )
                                .h(px(36.0))
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.pc_sync.stopping = !stopping;
                                        if stopping {
                                            this.send(Command::PcSync(Act::Stop));
                                        }
                                        cx.notify();
                                    },
                                )),
                            ),
                    ),
            )
            .children(trouble(state, theme))
            .when(stopping, |d| {
                d.child(note(theme).child(t!("pc_sync.what_turning_off_does")))
            })
    }

    fn render_sync_choices(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> gpui::Div {
        let on = self.pc_sync.state.saves;
        section_group(
            theme,
            t!("pc_sync.saves"),
            t!("pc_sync.how_saves_are_synced"),
        )
        .child(
            checkbox("sync-saves", theme, t!("pc_sync.sync_saves_too"), on).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.send(Command::PcSync(Act::Saves(!on)));
                    cx.notify();
                },
            )),
        )
    }

    /// Tells on the game page that another PC has newer saves, before the game is started.
    pub(super) fn render_newer_saves(
        &self,
        game: &Game,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Div> {
        let (id, view) = self.saves.as_ref()?;
        let newest = view.elsewhere.iter().find(|e| e.newer)?;
        (*id == game.id).then(|| {
            div().child(
                self.render_saves_elsewhere("newer-saves", newest, game, theme, cx)
                    .bg(theme.warning_bg),
            )
        })
    }

    pub(super) fn render_saves_elsewhere(
        &self,
        id: impl Into<gpui::ElementId>,
        saves: &Elsewhere,
        game: &Game,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let title = if saves.newer {
            t!("pc_sync.newer_saves_on", pc = saves.pc)
        } else {
            t!("pc_sync.older_saves_on", pc = saves.pc)
        };
        let details = t!(
            "pc_sync.about_the_saves",
            time = format_relative_time(saves.saves.changed_at),
            files = saves.saves.files,
            size = format_size(saves.saves.bytes)
        );
        let (game, bring) = (Box::new(game.clone()), Box::new(saves.clone()));
        row()
            .flex_wrap()
            .p(SPACE_3)
            .rounded(RADIUS_MD)
            .bg(theme.extreme_bg)
            .child(icon_svg(Icon::Save, 18.0, theme.text_muted))
            .child(
                div()
                    .flex_1()
                    .min_w(px(220.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(strong(theme, title))
                    .child(note(theme).child(details)),
            )
            .child(
                btn_compact(
                    id,
                    theme,
                    t!("pc_sync.bring_them_here"),
                    Some(Icon::Download),
                    false,
                )
                .ml_auto()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.send(Command::Saves {
                        game: game.clone(),
                        work: Work::Bring {
                            from: bring.clone(),
                            play: None,
                        },
                    });
                    cx.notify();
                })),
            )
    }
}

fn render_other_pcs(state: &State, theme: &ThemeTokens) -> gpui::Div {
    let mut section = section_group(
        theme,
        t!("pc_sync.your_other_pcs"),
        t!("pc_sync.this_pc_is_called", name = state.this_pc),
    );
    if state.others.is_empty() {
        section = section.child(note(theme).child(t!("pc_sync.no_other_pc_yet")));
    }
    for (name, at) in &state.others {
        section = section.child(
            row()
                .p(SPACE_3)
                .rounded(RADIUS_MD)
                .bg(theme.extreme_bg)
                .child(icon_svg(Icon::Television, 18.0, theme.text_muted))
                .child(strong(theme, name.clone()).flex_1().min_w_0().truncate())
                .child(
                    note(theme).child(t!("pc_sync.last_wrote", time = format_relative_time(*at))),
                ),
        );
    }
    section
}

fn trouble(state: &State, theme: &ThemeTokens) -> Option<gpui::Div> {
    (state.trouble.as_ref()).map(|trouble| warning(theme, trouble.clone()))
}

fn warning(theme: &ThemeTokens, text: impl Into<gpui::SharedString>) -> gpui::Div {
    div()
        .w_full()
        .p(SPACE_3)
        .rounded(RADIUS_MD)
        .bg(theme.warning_bg)
        .text_size(TEXT_BASE)
        .text_color(theme.warning_text)
        .child(text.into())
}

fn row() -> gpui::Div {
    div().flex().flex_row().items_center().w_full().gap(SPACE_3)
}

fn strong(theme: &ThemeTokens, text: impl Into<gpui::SharedString>) -> gpui::Div {
    div()
        .text_size(TEXT_BASE)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text)
        .child(text.into())
}

fn path(path: &Path, theme: &ThemeTokens) -> gpui::Div {
    note(theme)
        .flex_1()
        .min_w_0()
        .truncate()
        .child(path.display().to_string())
}

fn note(theme: &ThemeTokens) -> gpui::Div {
    div().text_size(TEXT_SM).text_color(theme.text_muted)
}
