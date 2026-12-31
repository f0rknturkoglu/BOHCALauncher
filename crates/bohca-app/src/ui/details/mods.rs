//! The mods of a game: what is installed, what there is, and what would be fetched.

use super::page_card;
use crate::{
    ui::{
        BohcaApp, Surface,
        assets::Icon,
        components::{
            btn_compact, btn_icon, btn_primary_md, btn_standard, checkbox, icon_svg, pill,
            progress_bar, segment, segmented, spinner, text_input::TextInput, tip,
        },
        state::format_relative_time,
        theme::{
            RADIUS_MD, RADIUS_SM, SPACE_1, SPACE_2, SPACE_3, TEXT_BASE, TEXT_LG, TEXT_SM,
            ThemeTokens,
        },
    },
    worker::{
        Command,
        mods::{Act, Ask, Asked, Phase, State, Want, Work},
    },
};
use bohca_core::{
    Game,
    mods::{ModList, Order, Package, Shelf, compare_versions, leaving, names, search},
    t,
};
use bohca_metadata::thunderstore::{icon, page};
use bohca_platform_windows::format_size;
use gpui::{
    ClickEvent, ClipboardItem, Context, Div, Entity, FontWeight, ObjectFit, SharedString, Window,
    div, img, prelude::*, px,
};
use std::{collections::HashSet, sync::Arc};

/// Results that are shown at first, and added with each click for more.
const STEP: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Typing {
    NewProfile,
    Rename,
    Code,
}

pub struct ModsPage {
    pub state: State,
    all: Option<(Arc<Shelf>, Arc<ModList>)>,
    words: Entity<TextInput>,
    order: Order,
    found: Vec<Package>,
    shown: usize,
    /// Counts searches, so that a slow one does not replace a newer one.
    searches: usize,
    text: Entity<TextInput>,
    typing: Option<Typing>,
    /// What the next click does for good.
    sure: Option<SharedString>,
    /// What was asked for stands at the top of the page, but is asked for from below.
    pub(super) go_to_top: bool,
    /// The list of all mods was asked for since the page was opened.
    browsing: bool,
}

impl ModsPage {
    pub fn new(cx: &mut Context<BohcaApp>) -> Self {
        let (searching, typed) = (cx.entity().downgrade(), cx.entity().downgrade());
        let words = cx.new(|cx| {
            TextInput::new(cx, "mods.search").on_change(move |_, _, cx| {
                let app = searching.clone();
                // The field is still busy with the key that was pressed.
                cx.defer(move |cx| {
                    let _ = app.update(cx, |app, cx| app.search_mods(cx));
                });
            })
        });
        let text = cx.new(|cx| {
            TextInput::new(cx, "mods.name_or_code").on_submit(move |_, _, cx| {
                let app = typed.clone();
                cx.defer(move |cx| {
                    let _ = app.update(cx, |app, cx| app.typed_for_mods(cx));
                });
            })
        });
        Self {
            state: State::default(),
            all: None,
            words,
            order: Order::default(),
            found: Vec::new(),
            shown: STEP,
            searches: 0,
            text,
            typing: None,
            sure: None,
            browsing: false,
            go_to_top: false,
        }
    }

    /// Whether this game can have mods, as far as that is known.
    pub fn fits(&self, game: &Game) -> bool {
        self.state.library == game.id && !self.state.game.is_empty()
    }

    /// Whether this game starts with mods.
    pub fn is_modded(&self, game: &Game) -> bool {
        self.fits(game) && self.state.mods.is_modded()
    }

    pub(super) fn count(&self) -> usize {
        let profile = self.state.mods.profile();
        profile.map_or(0, |p| p.mods.iter().filter(|m| !m.loader).count())
    }
}

impl BohcaApp {
    pub(in crate::ui) fn look_for_mods(&mut self) {
        let selected = self.selected.as_deref();
        let game = (self.data.games.iter()).find(|g| Some(g.id.as_str()) == selected);
        if let Some(game) = game.cloned() {
            self.send(Command::Mods(Ask::Open(Box::new(game))));
        }
    }

    pub(in crate::ui) fn told_mods(&mut self, state: State, cx: &mut Context<Self>) {
        if state.game != self.mods.state.game {
            self.mods.all = None;
            self.mods.found.clear();
            self.mods.typing = None;
            self.mods.browsing = false;
            self.mods.order = Order::default();
            (self.mods.words).update(cx, |input, cx| input.set_text("", cx));
        }
        if state.mods != self.mods.state.mods {
            self.mods.sure = None;
        }
        self.mods.go_to_top |= state.asked.is_some() && self.mods.state.asked.is_none();
        self.mods.state = state;
    }

    pub(in crate::ui) fn told_all_mods(
        &mut self,
        shelf: Arc<Shelf>,
        list: Arc<ModList>,
        cx: &mut Context<Self>,
    ) {
        self.mods.all = Some((shelf, list));
        self.search_mods(cx);
    }

    /// Lets go of the long list once the page is left.
    pub(in crate::ui) fn leave_mods(&mut self) {
        if self.surface != Surface::GameDetails && !self.mods.state.library.is_empty() {
            self.mods.state = State::default();
            self.mods.all = None;
            self.mods.found = Vec::new();
            self.mods.browsing = false;
            self.send(Command::Mods(Ask::Close));
        }
    }

    fn search_mods(&mut self, cx: &mut Context<Self>) {
        let Some((shelf, list)) = self.mods.all.clone() else {
            return;
        };
        self.mods.searches += 1;
        let (number, order) = (self.mods.searches, self.mods.order);
        let text = self.mods.words.read(cx).text().to_owned();
        cx.spawn(async move |app, cx| {
            let found = cx
                .background_executor()
                .spawn(async move {
                    let found = search(&shelf, &list.loaders, &text, order);
                    found.into_iter().take(STEP * 10).cloned().collect()
                })
                .await;
            let _ = app.update(cx, |app, cx| {
                if app.mods.searches == number {
                    app.mods.found = found;
                    app.mods.shown = STEP;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn typed_for_mods(&mut self, cx: &mut Context<Self>) {
        let text = self.mods.text.read(cx).text().trim().to_owned();
        let Some(typing) = self.mods.typing.filter(|_| !text.is_empty()) else {
            return;
        };
        let active = self.mods.state.mods.active.clone();
        self.send(Command::Mods(match typing {
            Typing::NewProfile => Ask::Act(Act::AddProfile(text)),
            Typing::Rename => Ask::Act(Act::RenameProfile(active, text)),
            Typing::Code => Ask::Want(Want::Code(text)),
        }));
        self.mods.typing = None;
        cx.notify();
    }

    fn type_for_mods(&mut self, typing: Typing, cx: &mut Context<Self>) {
        let is_open = self.mods.typing == Some(typing);
        self.mods.typing = (!is_open).then_some(typing);
        let text = match (typing, self.mods.state.mods.profile()) {
            (Typing::Rename, Some(profile)) => profile.name.clone(),
            _ => String::new(),
        };
        (self.mods.text).update(cx, |input, cx| input.set_text(text, cx));
        cx.notify();
    }

    fn mods_click(
        &self,
        ask: Ask,
        cx: &mut Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static {
        cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.mods.sure = None;
            this.send(Command::Mods(ask.clone()));
            cx.notify();
        })
    }

    pub(super) fn render_mods_tab(&mut self, theme: &ThemeTokens, cx: &mut Context<Self>) -> Div {
        if !self.mods.browsing {
            self.mods.browsing = true;
            self.send(Command::Mods(Ask::Browse));
        }
        let asked = self.mods.state.asked.clone();
        div()
            .flex()
            .flex_col()
            .gap(px(super::COLUMN_GAP))
            .children(asked.map(|asked| self.render_asked(&asked, theme, cx)))
            .child(self.render_own_mods(theme, cx))
            .child(self.render_all_mods(theme, cx))
    }

    /// What would be fetched. Nothing is before this was seen.
    fn render_asked(&mut self, asked: &Asked, theme: &ThemeTokens, cx: &mut Context<Self>) -> Div {
        let plan = &asked.plan;
        let is_first = self
            .mods
            .state
            .mods
            .profiles
            .iter()
            .all(|p| p.mods.is_empty());
        let title = match &asked.handed {
            Some(handed) if !handed.name.trim().is_empty() => {
                t!("mods.profile_will_come", name = handed.name)
            }
            Some(_) => t!("mods.a_profile_will_come").into(),
            None => t!("mods.this_will_come").into(),
        };
        let unknown = plan.get.iter().any(|get| get.size == 0);
        let sum = if unknown && plan.size() == 0 {
            t!("mods.count", count = plan.get.len())
        } else {
            let size = format_size(plan.size());
            let count = plan.get.len();
            if unknown {
                t!("mods.count_and_least", count = count, size = size)
            } else {
                t!("mods.count_and_size", count = count, size = size)
            }
        };
        let mut list = div()
            .id("mods-asked")
            .flex()
            .flex_col()
            .gap(px(6.0))
            .max_h(px(260.0))
            .overflow_y_scroll();
        for get in plan.get.iter().rev() {
            let (maker, own) = names(&get.name);
            let size = (get.size > 0).then(|| format_size(get.size));
            list = list.child(
                row()
                    .child(strong(theme).truncate().child(own))
                    .child(
                        note(theme)
                            .truncate()
                            .child(format!("{maker} · {}", get.version)),
                    )
                    .when(!get.chosen && asked.handed.is_none(), |d| {
                        d.child(pill(t!("mods.needed"), theme.text_muted, theme.glass))
                    })
                    .child(note(theme).ml_auto().flex_shrink_0().children(size)),
            );
        }
        let missing = plan.missing.iter().map(|name| names(name).1);
        let missing = missing.collect::<Vec<_>>().join(", ");
        page_card(theme)
            .gap(SPACE_3)
            .border_color(theme.accent.opacity(0.55))
            .child(
                row()
                    .child(title_text(theme).child(title))
                    .child(note(theme).ml_auto().child(sum)),
            )
            .when(is_first, |d| {
                d.child(
                    row()
                        .items_start()
                        .p(SPACE_3)
                        .rounded(RADIUS_SM)
                        .bg(theme.warning_text.opacity(0.12))
                        .child(icon_svg(Icon::Info, 18.0, theme.warning_text))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(TEXT_BASE)
                                .text_color(theme.text)
                                .child(t!("mods.nobody_checked_them")),
                        ),
                )
            })
            .child(list)
            .when(!missing.is_empty(), |d| {
                d.child(warning(theme).child(t!("mods.missing", names = missing)))
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(SPACE_2)
                    .when(!plan.get.is_empty() || asked.handed.is_some(), |d| {
                        d.child(
                            btn_primary_md(
                                "mods-install",
                                theme,
                                t!("mods.install"),
                                Some(Icon::Download),
                            )
                            .on_click(self.mods_click(Ask::Act(Act::Install), cx)),
                        )
                    })
                    .child(
                        btn_standard("mods-drop", theme, t!("common.cancel"), None, false)
                            .on_click(self.mods_click(Ask::Drop, cx)),
                    ),
            )
    }

    fn render_own_mods(&mut self, theme: &ThemeTokens, cx: &mut Context<Self>) -> Div {
        let state = self.mods.state.clone();
        let idle = state.work.is_none();
        let mods = state.mods.profile().map_or(Vec::new(), |p| p.mods.clone());
        let updates = (mods.iter())
            .filter(|m| self.newer_mod(&m.name, &m.version).is_some())
            .count();
        let on = state.mods.on;
        let has_mods = mods.iter().any(|m| !m.loader);
        let mut card = page_card(theme).gap(SPACE_3).child(
            row()
                .flex_wrap()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(240.0))
                        .gap(px(2.0))
                        .child(
                            row()
                                .w_auto()
                                .gap(SPACE_2)
                                .child(title_text(theme).child(t!("mods.installed_mods")))
                                .child(pill(
                                    state.loader.label(),
                                    theme.accent_text,
                                    theme.selection_bg,
                                )),
                        )
                        .child(note(theme).child(if !has_mods {
                            t!("mods.none_yet")
                        } else if on {
                            t!("mods.starts_with_them")
                        } else {
                            t!("mods.starts_without_them")
                        })),
                )
                .when(has_mods, |d| {
                    d.child(
                        checkbox("mods-on", theme, t!("mods.play_with_mods"), on)
                            .on_click(self.mods_click(Ask::Act(Act::Turn(!on)), cx)),
                    )
                }),
        );
        card = card.child(self.render_mod_profiles(&state, idle, theme, cx));
        if let Some(typing) = self.mods.typing {
            let (label, hint) = match typing {
                Typing::NewProfile => (t!("mods.make"), t!("mods.what_profiles_are_for")),
                Typing::Rename => (t!("mods.rename"), ""),
                Typing::Code => (t!("mods.look_at_it"), t!("mods.where_codes_come_from")),
            };
            card = card
                .child(
                    row()
                        .child(
                            div()
                                .w(px(340.0))
                                .max_w_full()
                                .child(self.mods.text.clone()),
                        )
                        .child(
                            btn_standard("mods-typed", theme, label, None, false)
                                .on_click(cx.listener(|this, _, _, cx| this.typed_for_mods(cx))),
                        ),
                )
                .when(!hint.is_empty(), |d| d.child(note(theme).child(hint)));
        }
        if let Some(code) = &state.code {
            let copied = code.clone();
            card = card.child(
                row()
                    .flex_wrap()
                    .p(SPACE_3)
                    .rounded(RADIUS_SM)
                    .bg(theme.selection_bg)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(240.0))
                            .child(note(theme).child(t!("mods.your_code")))
                            .child(strong(theme).child(code.clone())),
                    )
                    .child(
                        btn_compact("mods-copy", theme, t!("mods.copy"), None, true).on_click(
                            cx.listener(move |this, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                                this.status = t!("mods.copied").into();
                                cx.notify();
                            }),
                        ),
                    ),
            );
        }
        if let Some(work) = &state.work {
            card = card.child(self.render_mod_work(work, theme, cx));
        }
        if let Some(trouble) = &state.trouble {
            card = card.child(warning(theme).child(trouble.clone()));
        }
        if updates > 0 && idle {
            card = card.child(
                div().flex().child(
                    btn_standard(
                        "mods-update",
                        theme,
                        t!("mods.update_all", count = updates),
                        Some(Icon::Refresh),
                        true,
                    )
                    .on_click(self.mods_click(Ask::Want(Want::Updates), cx)),
                ),
            );
        }
        let (loaders, mut others): (Vec<_>, Vec<_>) = mods.iter().partition(|m| m.loader);
        others.sort_by_key(|m| names(&m.name).1.to_lowercase());
        for m in others.into_iter().chain(loaders) {
            card = card.child(self.render_own_mod(m, &mods, idle, theme, cx));
        }
        card
    }

    fn newer_mod(&self, name: &str, version: &str) -> Option<String> {
        let (shelf, _) = self.mods.all.as_ref()?;
        let newest = &shelf.get(name)?.version;
        (compare_versions(newest, version).is_gt()).then(|| newest.clone())
    }

    fn render_mod_profiles(
        &self,
        state: &State,
        idle: bool,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut bar = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(6.0));
        if state.mods.profiles.len() > 1 {
            let mut profiles = div().flex().flex_row().flex_wrap().gap(px(6.0));
            for (index, profile) in state.mods.profiles.iter().enumerate() {
                let is_active = profile.id == state.mods.active;
                let ask = Ask::Act(Act::UseProfile(profile.id.clone()));
                profiles = profiles.child(
                    btn_compact(
                        ("mods-profile", index),
                        theme,
                        profile.name.clone(),
                        is_active.then_some(Icon::Check),
                        is_active,
                    )
                    .on_click(self.mods_click(ask, cx)),
                );
            }
            bar = bar
                .child(profiles)
                .child(div().w(px(1.0)).h(px(18.0)).mx(SPACE_1).bg(theme.border));
        }
        if !idle {
            return bar;
        }
        let pick_file = self.mods_click(Ask::PickFile, cx);
        let typing = |typing: Typing, id: &'static str, label: &'static str, icon| {
            btn_compact(id, theme, label, icon, self.mods.typing == Some(typing))
                .on_click(cx.listener(move |this, _, _, cx| this.type_for_mods(typing, cx)))
        };
        bar = bar
            .child(typing(
                Typing::NewProfile,
                "mods-new",
                t!("mods.new_profile"),
                Some(Icon::Plus),
            ))
            .child(typing(
                Typing::Code,
                "mods-code",
                t!("mods.enter_code"),
                None,
            ))
            .child(
                btn_compact(
                    "mods-install-file",
                    theme,
                    t!("mods.install_from_file"),
                    Some(Icon::Folder),
                    false,
                )
                .on_click(pick_file),
            );
        let Some(profile) = state.mods.profile() else {
            return bar;
        };
        let place = state.place.clone();
        bar = bar.child(typing(
            Typing::Rename,
            "mods-rename",
            t!("mods.rename"),
            None,
        ));
        if !profile.mods.is_empty() {
            bar = bar.child(self.twice(
                "mods-share",
                t!("mods.share"),
                t!("mods.really_share"),
                Act::Share,
                theme,
                cx,
            ));
        }
        bar = bar.child(
            btn_compact(
                "mods-folder",
                theme,
                t!("mods.open_folder"),
                Some(Icon::Folder),
                false,
            )
            .on_click(cx.listener(move |_, _, _, cx| cx.open_with_system(&place))),
        );
        bar = bar.child(self.twice(
            "mods-delete-profile",
            t!("mods.delete_profile"),
            t!("mods.really_delete_profile"),
            Act::DeleteProfile(profile.id.clone()),
            theme,
            cx,
        ));
        if state.mods.is_in_game() {
            bar = bar.child(
                btn_compact("mods-take-back", theme, t!("mods.clean_game"), None, false)
                    .tooltip(tip(t!("mods.what_cleaning_does")))
                    .on_click(self.mods_click(Ask::Act(Act::TakeBack), cx)),
            );
        }
        bar
    }

    /// A button that asks again before it does something for good.
    fn twice(
        &self,
        id: impl Into<SharedString>,
        label: &'static str,
        sure: impl Into<SharedString>,
        act: Act,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let id: SharedString = id.into();
        if self.mods.sure.as_ref() == Some(&id) {
            return btn_compact(id, theme, sure, None, true)
                .on_click(self.mods_click(Ask::Act(act), cx));
        }
        let own = id.clone();
        btn_compact(id, theme, label, None, false).on_click(cx.listener(move |this, _, _, cx| {
            this.mods.sure = Some(own.clone());
            cx.notify();
        }))
    }

    fn render_mod_work(&self, work: &Work, theme: &ThemeTokens, cx: &mut Context<Self>) -> Div {
        let text: SharedString = match work.phase {
            _ if work.all == 0 => t!("mods.working").into(),
            Phase::Asking => t!("mods.working").into(),
            Phase::Fetching | Phase::Checking => t!(
                "mods.fetching",
                name = work.name,
                at = work.at,
                all = work.all
            )
            .into(),
            Phase::Placing => t!(
                "mods.placing",
                name = work.name,
                at = work.at,
                all = work.all
            )
            .into(),
        };
        let of_this = if work.size > 0 {
            work.done as f64 / work.size as f64
        } else {
            0.0
        };
        let share = (work.at.saturating_sub(1) as f64 + of_this) / work.all.max(1) as f64;
        div()
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .child(
                row()
                    .child(spinner("mods-spinner", 16.0, theme.accent_text))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(TEXT_BASE)
                            .child(text),
                    )
                    .when(work.all > 0, |d| {
                        d.child(
                            btn_compact("mods-stop", theme, t!("emulators.stop"), None, false)
                                .on_click(self.mods_click(Ask::Stop, cx)),
                        )
                    }),
            )
            .when(work.all > 0, |d| {
                d.child(progress_bar(theme, share as f32, 4.0))
            })
    }

    fn render_mod_picture(&mut self, name: &str, version: &str, theme: &ThemeTokens) -> Div {
        let picture = icon(name, version)
            .and_then(|url| self.remote_image("detail-media-mod-", &url, 96, 96));
        let frame = div()
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .size(px(44.0))
            .rounded(RADIUS_SM)
            .overflow_hidden()
            .bg(theme.glass);
        match picture {
            Some(picture) => frame.child(
                img(picture)
                    .size_full()
                    .rounded(RADIUS_SM)
                    .object_fit(ObjectFit::Cover),
            ),
            None => frame.child(icon_svg(Icon::Mods, 20.0, theme.text_muted)),
        }
    }

    fn render_own_mod(
        &mut self,
        m: &bohca_core::mods::Mod,
        all: &[bohca_core::mods::Mod],
        idle: bool,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let (maker, own) = names(&m.name);
        let newer = self.newer_mod(&m.name, &m.version);
        let given_up = (self.mods.all.as_ref())
            .and_then(|(shelf, _)| shelf.get(&m.name))
            .is_some_and(|package| package.given_up);
        let gone = leaving(all, &m.name);
        let picture = self.render_mod_picture(&m.name, &m.version, theme);
        let mut about = format!("{maker} · {}", m.version);
        if m.loader {
            about = format!("{about} · {}", t!("mods.loads_the_others"));
        } else if !m.chosen {
            about = format!("{about} · {}", t!("mods.needed_by_others"));
        }
        let id = |what: &str| SharedString::from(format!("mod-{what}-{}", m.name));
        let mut actions = row().w_auto().flex_shrink_0().gap(px(6.0));
        if !m.whole {
            let ask = Ask::Want(Want::Mods(vec![m.name.clone()]));
            actions = actions.child(
                btn_compact(
                    id("repair"),
                    theme,
                    t!("mods.repair"),
                    Some(Icon::Repair),
                    true,
                )
                .on_click(self.mods_click(ask, cx)),
            );
        } else if let Some(newer) = newer {
            let ask = Ask::Want(Want::Mods(vec![m.name.clone()]));
            let label = t!("emulators.update_to", version = newer);
            actions = actions.child(
                btn_compact(id("update"), theme, label, Some(Icon::Refresh), true)
                    .on_click(self.mods_click(ask, cx)),
            );
        }
        if !m.loader || gone.len() == 1 {
            let sure = if gone.len() > 1 {
                t!("mods.really_remove_with", count = gone.len() - 1)
            } else {
                t!("mods.really_remove").into()
            };
            let act = Act::Remove(gone.clone());
            actions =
                actions.child(self.twice(id("remove"), t!("mods.remove"), sure, act, theme, cx));
        }
        if !m.loader {
            let act = Act::Switch {
                names: vec![m.name.clone()],
                on: !m.on,
            };
            let label = if m.on { t!("mods.on") } else { t!("mods.off") };
            actions = actions.child(
                checkbox(id("on"), theme, label, m.on).on_click(self.mods_click(Ask::Act(act), cx)),
            );
        }
        // Who goes with it, once the button was clicked.
        let is_asked = self.mods.sure == Some(id("remove"));
        let with: Vec<_> = (gone.iter().skip(1).filter(|_| is_asked))
            .map(|name| names(name).1)
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .p(SPACE_2)
            .rounded(RADIUS_MD)
            .border_1()
            .border_color(theme.border_subtle)
            .child(
                row()
                    .flex_wrap()
                    .child(
                        row()
                            .flex_1()
                            .min_w(px(240.0))
                            .when(!m.on, |d| d.opacity(0.6))
                            .child(picture)
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(2.0))
                                    .child(strong(theme).truncate().child(own))
                                    .child(note(theme).truncate().child(about)),
                            ),
                    )
                    .child(actions.ml_auto().when(!idle, |d| d.invisible())),
            )
            .when(!m.whole, |d| {
                d.child(warning(theme).child(t!("mods.not_whole")))
            })
            .when(given_up, |d| {
                d.child(warning(theme).child(t!("mods.given_up")))
            })
            .when(!with.is_empty(), |d| {
                d.child(warning(theme).child(t!("mods.goes_with_it", names = with.join(", "))))
            })
    }

    fn render_all_mods(&mut self, theme: &ThemeTokens, cx: &mut Context<Self>) -> Div {
        let reading = self.mods.state.reading;
        let state: SharedString = match (reading, self.mods.state.read_at) {
            (Some((_, 0)), _) => t!("mods.reading").into(),
            (Some((at, all)), _) => t!("mods.reading_part", at = at, all = all).into(),
            (None, Some(at)) => t!("mods.read_at", when = format_relative_time(at)).into(),
            (None, None) => t!("mods.from_thunderstore").into(),
        };
        let mut orders = segmented(theme);
        for (index, (order, label)) in [
            (Order::Downloads, t!("mods.most_downloaded")),
            (Order::Likes, t!("mods.most_liked")),
            (Order::Newest, t!("mods.newest")),
        ]
        .into_iter()
        .enumerate()
        {
            let selected = self.mods.order == order;
            orders = orders.child(
                segment(("mods-order", index), theme, label, None, selected).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.mods.order = order;
                        this.search_mods(cx);
                        cx.notify();
                    },
                )),
            );
        }
        let mut card = page_card(theme)
            .gap(SPACE_3)
            .child(
                row()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.0))
                            .child(title_text(theme).child(t!("mods.find_mods")))
                            .child(note(theme).child(state)),
                    )
                    .when(reading.is_some(), |d| {
                        d.child(spinner("mods-reading", 16.0, theme.accent_text))
                    })
                    .when(reading.is_none(), |d| {
                        d.child(
                            btn_icon("mods-again", theme, Icon::Refresh, 32.0, false)
                                .tooltip(tip(t!("mods.read_again")))
                                .on_click(self.mods_click(Ask::LookAgain, cx)),
                        )
                    }),
            )
            .child(
                row()
                    .flex_wrap()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(240.0))
                            .child(self.mods.words.clone()),
                    )
                    .child(orders),
            );
        if self.mods.all.is_none() {
            return card;
        }
        let there: HashSet<String> = (self.mods.state.mods.profile().into_iter())
            .flat_map(|profile| profile.mods.iter().map(|m| m.name.clone()))
            .collect();
        let found: Vec<_> = (self.mods.found.iter())
            .take(self.mods.shown)
            .cloned()
            .collect();
        if found.is_empty() {
            card = card.child(note(theme).child(t!("mods.nothing_found")));
        }
        for package in &found {
            card =
                card.child(self.render_package(package, there.contains(&package.name), theme, cx));
        }
        card.when(self.mods.found.len() > self.mods.shown, |d| {
            d.child(div().flex().justify_center().child(
                btn_standard("mods-more", theme, t!("mods.show_more"), None, false).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.mods.shown += STEP;
                        cx.notify();
                    }),
                ),
            ))
        })
    }

    fn render_package(
        &mut self,
        package: &Package,
        is_there: bool,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let (maker, own) = names(&package.name);
        let picture = self.render_mod_picture(&package.name, &package.version, theme);
        let about = t!(
            "mods.about_line",
            maker = maker,
            downloads = short_count(package.downloads),
            when = format_relative_time(package.at)
        );
        let id = |what: &str| SharedString::from(format!("mod-{what}-{}", package.name));
        let idle = self.mods.state.work.is_none() && self.mods.state.asked.is_none();
        let page = page(&self.mods.state.game, &package.name);
        let ask = Ask::Want(Want::Mods(vec![package.name.clone()]));
        row()
            .items_start()
            .py(SPACE_1)
            .child(picture)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.0))
                    .child(
                        row()
                            .gap(SPACE_2)
                            .child(strong(theme).truncate().child(own))
                            .when(package.is_pack(), |d| {
                                d.child(pill(t!("mods.pack"), theme.text_muted, theme.glass))
                            }),
                    )
                    .child(note(theme).truncate().child(about))
                    .child(
                        div()
                            .text_size(TEXT_SM)
                            .text_color(theme.text)
                            .line_clamp(2)
                            .child(package.about.clone()),
                    ),
            )
            .child(
                row()
                    .w_auto()
                    .flex_shrink_0()
                    .gap(px(6.0))
                    .children(page.map(|page| {
                        btn_icon(id("page"), theme, Icon::External, 28.0, false)
                            .tooltip(tip(t!("mods.open_page")))
                            .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&page)))
                    }))
                    .child(if is_there {
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(5.0))
                            .h(px(28.0))
                            .text_size(TEXT_SM)
                            .text_color(theme.accent_text)
                            .child(icon_svg(Icon::Check, 14.0, theme.accent_text))
                            .child(t!("mods.is_there"))
                            .into_any_element()
                    } else {
                        btn_compact(
                            id("get"),
                            theme,
                            t!("mods.install"),
                            Some(Icon::Download),
                            false,
                        )
                        .when(!idle, |d| d.invisible())
                        .on_click(self.mods_click(ask, cx))
                        .into_any_element()
                    }),
            )
    }
}

fn row() -> Div {
    div().flex().flex_row().items_center().w_full().gap(SPACE_3)
}

fn title_text(theme: &ThemeTokens) -> Div {
    div()
        .text_size(TEXT_LG)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text)
}

fn strong(theme: &ThemeTokens) -> Div {
    div()
        .text_size(TEXT_BASE)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text)
}

fn note(theme: &ThemeTokens) -> Div {
    div().text_size(TEXT_SM).text_color(theme.text_muted)
}

fn warning(theme: &ThemeTokens) -> Div {
    div().text_size(TEXT_SM).text_color(theme.warning_text)
}

/// 1.234.567 is easier to compare as "1,2 M".
fn short_count(count: u64) -> String {
    let short = |value: f64| {
        let text = if value < 10.0 {
            format!("{value:.1}")
        } else {
            format!("{value:.0}")
        };
        text.replace('.', t!("mods.decimal_sign"))
    };
    match count {
        0..1000 => count.to_string(),
        1000..1_000_000 => t!("mods.thousands", count = short(count as f64 / 1e3)),
        _ => t!("mods.millions", count = short(count as f64 / 1e6)),
    }
}
