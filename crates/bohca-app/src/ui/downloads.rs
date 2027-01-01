//! The page with the download queue, and the window that asks how a game shall be installed.
use super::{
    BohcaApp,
    assets::Icon,
    components::{
        btn_compact, btn_danger, btn_icon, btn_primary_md, btn_standard, checkbox, modal_backdrop,
        page_header, pill, progress_bar, provider_mark, section_group, section_title, segment,
        spinner, surface_card, surface_elevated,
    },
    queue_rules::hour_text,
    reach::Reach,
    state::Surface,
    theme::{
        GUTTER, SPACE_2, SPACE_3, SPACE_4, SPACE_5, TEXT_BASE, TEXT_LG, TEXT_MD, TEXT_SM,
        TITLEBAR_HEIGHT, ThemeTokens,
    },
};
use crate::worker::{
    Command,
    downloads::{Act, Order, installs_from},
};
use bohca_core::{
    Source,
    downloads::{Download, Edition, Offer, Phase, Progress, Rules, State, Why},
    t,
};
use bohca_platform_windows::{game_setup, save_backup::format_size};
use gpui::{
    AnyElement, Context, Div, FontWeight, MouseButton, SharedString, Stateful, div, prelude::*, px,
};
use std::path::PathBuf;

#[derive(Default)]
pub(super) struct Downloads {
    pub list: Vec<Download>,
    pub progress: Option<Progress>,
    pub rules: Rules,
    /// Asked once whether this one shall really be removed.
    armed: Option<String>,
}

pub(super) struct InstallDialog {
    game: String,
    source: Source,
    source_id: String,
    title: String,
    offer: Option<Result<Offer, String>>,
    edition: usize,
    /// Add-ons that shall not come along.
    left_out: Vec<String>,
    /// Show the windows of the store's installer.
    windows: bool,
    /// Free space where the games go.
    free: Option<u64>,
}

fn time_left(seconds: u64) -> String {
    match seconds {
        0..60 => t!("downloads.less_than_a_minute").into(),
        60..3_600 => t!("downloads.minutes_left", minutes = seconds.div_ceil(60)),
        _ => t!(
            "downloads.hours_left",
            hours = seconds / 3_600,
            minutes = seconds % 3_600 / 60
        ),
    }
}

/// What happens with a download, in one line.
fn state_line(download: &Download, progress: Option<&Progress>, rules: &Rules) -> String {
    let done = |done: u64, size: u64| {
        t!(
            "downloads.done_of_size",
            done = format_size(done),
            size = format_size(size)
        )
    };
    match (download.state, progress) {
        (State::Waiting, Some(progress)) => match progress.phase {
            Phase::Tool => t!("downloads.fetching_butler").into(),
            Phase::Asking => t!("downloads.asking", store = download.source.name()),
            Phase::Checking => t!("downloads.checking_what_is_there").into(),
            Phase::Fetching => {
                let mut line = done(progress.done, progress.size);
                if progress.speed > 0 {
                    line += &format!("  ·  {}/s", format_size(progress.speed));
                }
                if let Some(seconds) = progress.seconds_left() {
                    line += &format!("  ·  {}", time_left(seconds));
                }
                line
            }
        },
        (State::Waiting, None) => match (&download.problem, rules.waits_until) {
            (Some(problem), _) => problem.clone(),
            (None, Some(hour)) => t!("queue.waits_until", hour = hour_text(hour)),
            (None, None) => t!("downloads.in_the_queue").into(),
        },
        (State::Paused, _) => {
            let paused = t!("downloads.paused");
            format!("{paused}  ·  {}", done(download.done, download.size))
        }
        (State::Failed, _) => download.problem.clone().unwrap_or_default(),
        (State::Ready, _) if download.install => t!("downloads.installs_soon").into(),
        (State::Ready, _) => t!("downloads.ready_to_install").into(),
        (State::Installing, _) if download.source == Source::Itch => {
            t!("downloads.is_being_unpacked").into()
        }
        (State::Installing, _) => t!("downloads.is_being_installed").into(),
        (State::Done, _) => t!(
            "downloads.installed_in",
            folder = download.target().display()
        ),
    }
}

/// By its store copy: games can be merged and split while they are being fetched.
fn belongs(download: &Download, game: &bohca_core::Game) -> bool {
    let same = |r: &bohca_core::CatalogRecord| {
        r.source == download.source && r.source_id == download.source_id
    };
    game.records.iter().any(same)
}

fn share(done: u64, size: u64) -> f32 {
    if size == 0 {
        0.0
    } else {
        (done as f64 / size as f64) as f32
    }
}

impl BohcaApp {
    pub(super) fn games_folder(&self) -> PathBuf {
        self.settings
            .games_folder
            .clone()
            .unwrap_or_else(game_setup::usual_library)
    }

    /// The unfinished download of a game.
    pub(super) fn download_of(&self, game: &str) -> Option<&Download> {
        let game = self.data.games.iter().find(|g| g.id == game)?;
        (self.downloads.list.iter()).find(|d| belongs(d, game) && !d.is_over())
    }

    fn progress_of(&self, download: &Download) -> Option<&Progress> {
        (self.downloads.progress.as_ref()).filter(|p| p.id == download.id)
    }

    /// BOHCA installs from some stores by itself; elsewhere the store's own program does it.
    pub(super) fn install_label(source: Source) -> String {
        match source {
            Source::Gog | Source::Itch => t!("downloads.install").into(),
            _ => t!("hero.install_on", source = source.name()),
        }
    }

    /// Short words for a button of the game.
    pub(super) fn download_label(&self, download: &Download) -> String {
        match download.state {
            State::Installing => t!("downloads.installing").into(),
            State::Ready => t!("downloads.ready").into(),
            State::Failed => t!("downloads.stopped").into(),
            State::Paused => t!("downloads.paused").into(),
            State::Waiting | State::Done => match self.progress_of(download) {
                Some(progress) => t!(
                    "downloads.percent",
                    percent = (share(progress.done, progress.size) * 100.0) as u32
                ),
                None => t!("downloads.in_the_queue").into(),
            },
        }
    }

    /// How far everything that is being fetched has come, for the rail.
    pub(super) fn downloads_share(&self) -> Option<f32> {
        (self.downloads.progress.as_ref()).map(|p| share(p.done, p.size))
    }

    /// Asks how to install, or hands over to the store's own program.
    pub(super) fn install(
        &mut self,
        game: &str,
        source: Source,
        source_id: String,
        cx: &mut Context<Self>,
    ) {
        if !installs_from(source, &source_id) {
            self.send(Command::InstallGame { source, source_id });
            return cx.notify();
        }
        let title = (self.data.games.iter())
            .find(|g| g.id == game)
            .map(|g| g.title.clone())
            .unwrap_or_default();
        self.install_dialog = Some(InstallDialog {
            game: game.to_owned(),
            source,
            source_id,
            title,
            offer: None,
            edition: 0,
            left_out: Vec::new(),
            windows: false,
            free: None,
        });
        self.ask_for_offer();
        self.look_for_free_space(cx);
        cx.notify();
    }

    fn ask_for_offer(&mut self) {
        let Some(dialog) = &mut self.install_dialog else {
            return;
        };
        if self.settings.offline {
            dialog.offer = Some(Err(t!("downloads.bohca_is_offline").into()));
            return;
        }
        dialog.offer = None;
        let (game, source) = (dialog.game.clone(), dialog.source);
        let source_id = dialog.source_id.clone();
        self.send(Command::Offer {
            game,
            source,
            source_id,
            take: false,
        });
    }

    pub(super) fn on_offer(&mut self, source_id: &str, result: Result<Offer, String>) {
        let dialog = (self.install_dialog.as_mut()).filter(|d| d.source_id == source_id);
        if let Some(dialog) = dialog {
            if let Ok(offer) = &result {
                dialog.edition = offer.best(bohca_core::i18n::language());
            }
            dialog.offer = Some(result);
        }
    }

    pub(super) fn look_for_free_space(&mut self, cx: &mut Context<Self>) {
        if self.install_dialog.is_none() {
            return;
        }
        let folder = self.games_folder();
        cx.spawn(async move |this, cx| {
            let free = cx
                .background_executor()
                .spawn(async move { game_setup::free_space(&folder).ok() })
                .await;
            let _ = this.update(cx, |app, cx| {
                if let Some(dialog) = &mut app.install_dialog {
                    dialog.free = free;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn render_install_dialog(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let dialog = self.install_dialog.as_ref()?;
        let store = dialog.source.name();
        let note = |text: SharedString| {
            div()
                .text_size(TEXT_SM)
                .line_height(px(18.0))
                .text_color(theme.text_muted)
                .child(text)
        };
        let mut card = surface_elevated(theme)
            .id("install-dialog")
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
                    .child(provider_mark(dialog.source, 22.0, theme.text_muted))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(18.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.text)
                            .child(t!("downloads.install_title", title = dialog.title)),
                    )
                    .child(
                        btn_icon("install-close", theme, Icon::Close, 30.0, false)
                            .named(t!("common.close"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.install_dialog = None;
                                cx.notify();
                            })),
                    ),
            );
        match &dialog.offer {
            None => {
                card = card.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(SPACE_3)
                        .py(SPACE_4)
                        .child(spinner("install-asking", 18.0, theme.accent))
                        .child(note(t!("downloads.asking", store = store).into())),
                );
            }
            Some(Err(problem)) => {
                let (source, source_id) = (dialog.source, dialog.source_id.clone());
                card = card
                    .child(
                        div()
                            .text_size(TEXT_BASE)
                            .line_height(px(21.0))
                            .text_color(theme.text)
                            .child(problem.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap(SPACE_2)
                            .child(
                                btn_primary_md(
                                    "install-connect",
                                    theme,
                                    t!("downloads.connect", store = store),
                                    Some(Icon::Connections),
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.install_dialog = None;
                                        this.repair_sign_in(source, cx);
                                    },
                                )),
                            )
                            .child(
                                btn_standard(
                                    "install-again",
                                    theme,
                                    t!("downloads.try_again"),
                                    Some(Icon::Refresh),
                                    false,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.ask_for_offer();
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                btn_standard(
                                    "install-page",
                                    theme,
                                    t!("downloads.open_page", store = store),
                                    Some(Icon::External),
                                    false,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.send(Command::InstallGame {
                                            source,
                                            source_id: source_id.clone(),
                                        });
                                        cx.notify();
                                    },
                                )),
                            ),
                    );
            }
            Some(Ok(offer)) => {
                let edition = offer.editions.get(dialog.edition)?;
                if offer.editions.len() > 1 {
                    let mut languages = div().flex().flex_row().flex_wrap().gap(px(4.0));
                    for (at, edition) in offer.editions.iter().enumerate() {
                        languages = languages.child(
                            segment(
                                ("install-language", at),
                                theme,
                                edition.language.clone(),
                                None,
                                at == dialog.edition,
                            )
                            .h(px(30.0))
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    if let Some(dialog) = &mut this.install_dialog {
                                        dialog.edition = at;
                                    }
                                    cx.notify();
                                },
                            )),
                        );
                    }
                    card = card.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(SPACE_2)
                            .child(note(
                                match dialog.source {
                                    Source::Itch => t!("downloads.version"),
                                    _ => t!("downloads.language"),
                                }
                                .into(),
                            ))
                            .child(languages),
                    );
                }
                card = card.child(self.folder_row("install-folder", theme, cx));
                // An add-on may be left out, where the game has any.
                let whole = edition;
                let edition = &whole.clone().without(&dialog.left_out);
                let about = edition.about();
                let mut sizes = t!("downloads.download_about", size = format_size(about));
                if let Some(free) = dialog.free {
                    sizes += &format!(
                        "  ·  {}",
                        t!("downloads.free_there", size = format_size(free))
                    );
                }
                // Packed and unpacked files are there at the same time.
                let tight = dialog.free.is_some_and(|free| free < about * 2);
                card = card.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(TEXT_BASE)
                                .text_color(theme.text)
                                .child(sizes),
                        )
                        .when(tight, |d| {
                            d.child(
                                note(t!("downloads.probably_not_enough_space").into())
                                    .text_color(theme.error_text),
                            )
                        }),
                );
                if !whole.add_ons.is_empty() {
                    card = card.child(self.choose_add_ons(whole, &dialog.left_out, theme, cx));
                }
                let has_installer = (edition.parts.iter())
                    .any(|part| part.name.as_ref().is_none_or(|name| name.ends_with(".exe")));
                if dialog.source == Source::Itch {
                    card = card.child(note(t!("downloads.about_butler").into()));
                }
                if has_installer {
                    card = card
                        .child(
                            checkbox(
                                "install-windows",
                                theme,
                                t!("downloads.show_the_installer"),
                                dialog.windows,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(dialog) = &mut this.install_dialog {
                                    dialog.windows = !dialog.windows;
                                }
                                cx.notify();
                            })),
                        )
                        .child(note(t!("downloads.agreement_and_permission").into()));
                }
                card = card.child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(SPACE_2)
                        .child(
                            btn_primary_md(
                                "install-start",
                                theme,
                                t!("downloads.download_and_install"),
                                Some(Icon::Download),
                            )
                            .h(px(36.0))
                            .on_click(cx.listener(|this, _, _, cx| this.start_download(cx))),
                        )
                        .child(
                            btn_standard("install-cancel", theme, t!("common.cancel"), None, false)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.install_dialog = None;
                                    cx.notify();
                                })),
                        ),
                );
            }
        }
        Some(
            modal_backdrop("install-modal")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.install_dialog = None;
                        cx.notify();
                    }),
                )
                .child(card),
        )
    }

    /// Leads to where the account can be connected again.
    fn repair_sign_in(&mut self, source: Source, cx: &mut Context<Self>) {
        if source == Source::Itch {
            // Its browser sign-in is for the list of games only; files need a key.
            self.connection_repair("itch_key", None);
            self.secret_slot = "itch_key".into();
            return cx.notify();
        }
        self.connection_repair("", Some(source));
        self.go_to(Surface::Sources, cx);
    }

    fn start_download(&mut self, cx: &mut Context<Self>) {
        let library = self.games_folder();
        let Some(dialog) = self.install_dialog.take() else {
            return;
        };
        if let Some(Ok(mut offer)) = dialog.offer
            && dialog.edition < offer.editions.len()
        {
            let edition = offer.editions.swap_remove(dialog.edition);
            // The other language may not have all of them.
            let mut left_out = dialog.left_out;
            left_out.retain(|title| edition.add_ons.iter().any(|more| more.title == *title));
            let edition = edition.without(&left_out);
            self.send(Command::Download(Order {
                source: dialog.source,
                game: dialog.game,
                source_id: dialog.source_id,
                language: edition.language,
                parts: edition.parts,
                library,
                quiet: !dialog.windows,
                why: Why::Install,
                folder: None,
                version: edition.version,
                left_out,
            }));
        }
        cx.notify();
    }

    fn choose_add_ons(
        &self,
        edition: &Edition,
        left_out: &[String],
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let mut list = div()
            .id("install-add-ons")
            .flex()
            .flex_col()
            .gap(px(6.0))
            .max_h(px(220.0))
            .overflow_y_scroll()
            .child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(theme.text_muted)
                    .child(t!("downloads.your_add_ons")),
            );
        for (at, (more, parts)) in edition.of_add_ons().enumerate() {
            let size = parts.iter().map(|part| part.about).sum();
            let title = more.title.clone();
            list = list.child(
                checkbox(
                    ("install-add-on", at),
                    theme,
                    format!("{title}  ·  {}", format_size(size)),
                    !left_out.contains(&title),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(dialog) = &mut this.install_dialog {
                        let before = dialog.left_out.len();
                        dialog.left_out.retain(|other| *other != title);
                        if dialog.left_out.len() == before {
                            dialog.left_out.push(title.clone());
                        }
                    }
                    cx.notify();
                })),
            );
        }
        list
    }

    /// Where games go, and the way to change it.
    fn folder_row(&self, id: &'static str, theme: &ThemeTokens, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(SPACE_3)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(TEXT_SM)
                            .text_color(theme.text_muted)
                            .child(t!("downloads.games_go_to")),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(TEXT_BASE)
                            .text_color(theme.text)
                            .child(self.games_folder().display().to_string()),
                    ),
            )
            .child(
                btn_compact(
                    id,
                    theme,
                    t!("downloads.change_folder"),
                    Some(Icon::Folder),
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.send(Command::PickGamesFolder);
                    cx.notify();
                })),
            )
    }

    pub(super) fn render_download_settings(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        section_group(
            theme,
            t!("downloads.downloads"),
            t!("downloads.settings_explained"),
        )
        .child(self.folder_row("settings-games-folder", theme, cx))
        .child(
            checkbox(
                "set-keep-installers",
                theme,
                t!("downloads.keep_installers"),
                self.settings.keep_installers,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings.keep_installers = !this.settings.keep_installers;
                this.send(Command::Settings(Box::new(this.settings.clone())));
                cx.notify();
            })),
        )
        .child(
            checkbox(
                "set-game-updates",
                theme,
                t!("care.look_once_a_day"),
                self.settings.check_game_updates,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings.check_game_updates = !this.settings.check_game_updates;
                this.send(Command::Settings(Box::new(this.settings.clone())));
                cx.notify();
            })),
        )
    }

    pub(super) fn render_downloads(
        &mut self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let list = self.downloads.list.clone();
        let running = self.downloads.progress.as_ref().map(|p| p.id.clone());
        let (mut over, open): (Vec<_>, Vec<_>) = list.into_iter().partition(Download::is_over);
        // Those that are installed have a place of their own below.
        let placed = self.render_placed(theme, cx);
        let is_placed =
            |d: &Download| (self.care.placed.iter()).any(|p| p.is(d.source, &d.source_id));
        over.retain(|d| !is_placed(d));
        let folder = self.folder_row("downloads-folder", theme, cx);
        let mut body = div()
            .flex()
            .flex_col()
            .w_full()
            .max_w(px(980.0))
            .gap(SPACE_3);
        if open.is_empty() && over.is_empty() && placed.is_none() {
            body = body.child(
                div()
                    .max_w(px(620.0))
                    .text_size(px(15.0))
                    .line_height(px(24.0))
                    .text_color(theme.text_muted)
                    .child(t!("downloads.nothing_yet")),
            );
        }
        let several = open.len() > 1;
        for download in &open {
            let first = open.first().is_some_and(|d| d.id == download.id);
            let runs = running.as_ref() == Some(&download.id);
            let can_go_first = several
                && !runs
                && download.state != State::Installing
                && !(first && running.is_none());
            body = body.child(self.download_card(download, can_go_first, theme, cx));
        }
        if !over.is_empty() {
            body = body.child(section_title(theme, t!("downloads.finished")).mt(SPACE_4));
            for download in &over {
                body = body.child(self.download_card(download, false, theme, cx));
            }
        }
        body = body.children(placed);
        div()
            .id("downloads-scroll")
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
                    .gap(SPACE_5)
                    .child(page_header(
                        theme,
                        t!("downloads.downloads"),
                        t!("downloads.explained"),
                    ))
                    .child(self.downloads_or_storage(theme, cx))
                    .child(folder.w_full().max_w(px(980.0)))
                    .child(body)
                    .child(self.render_queue_rules(theme, cx)),
            )
            .into_any_element()
    }

    fn download_card(
        &mut self,
        download: &Download,
        can_go_first: bool,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let progress = self.progress_of(download).cloned();
        let meta = (self.data.games.iter())
            .position(|game| belongs(download, game))
            .and_then(|at| self.card_meta.get(at).cloned());
        let meta_id = meta.as_ref().map(|meta| meta.id.clone());
        let cover = meta.map(|meta| self.small_cover(&meta));
        let failed = download.state == State::Failed;
        let bar = match (&progress, download.state) {
            (Some(p), State::Waiting) if p.phase == Phase::Fetching => Some(share(p.done, p.size)),
            (_, State::Waiting | State::Paused | State::Failed) if download.done > 0 => {
                Some(share(download.done, download.size))
            }
            _ => None,
        };

        let mut buttons = div()
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .gap(SPACE_2);
        let button = |name: &str| SharedString::from(format!("download-{name}-{}", download.id));
        let act = |act: Act| {
            let id = download.id.clone();
            cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _, cx| {
                this.downloads.armed = None;
                this.send(Command::DownloadAct {
                    id: id.clone(),
                    act,
                });
                cx.notify();
            })
        };
        // Outside the chosen hours nothing runs, but the person may want this one now.
        let held = self.downloads.rules.waits_until.is_some()
            && progress.is_none()
            && download.state == State::Waiting;
        if held {
            buttons = buttons.child(
                btn_compact(
                    button("now"),
                    theme,
                    t!("queue.fetch_now"),
                    Some(Icon::Download),
                    true,
                )
                .on_click(act(Act::First)),
            );
        } else if can_go_first && !failed {
            buttons = buttons.child(
                btn_compact(
                    button("first"),
                    theme,
                    t!("downloads.do_first"),
                    Some(Icon::ArrowUp),
                    false,
                )
                .on_click(act(Act::First)),
            );
        }
        if download.sign_in {
            let source = download.source;
            buttons = buttons.child(
                btn_compact(
                    button("sign-in"),
                    theme,
                    t!("downloads.connect", store = download.source.name()),
                    Some(Icon::Connections),
                    true,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.repair_sign_in(source, cx))),
            );
        }
        let main = match download.state {
            State::Waiting => Some((t!("downloads.pause"), Icon::Pause, Act::Pause)),
            State::Paused => Some((t!("downloads.go_on"), Icon::Play, Act::Resume)),
            State::Failed => Some((t!("downloads.try_again"), Icon::Refresh, Act::Resume)),
            State::Ready if !download.install => {
                Some((t!("downloads.install"), Icon::Download, Act::Resume))
            }
            _ => None,
        };
        if let Some((label, icon, what)) = main {
            buttons = buttons.child(
                btn_compact(button("main"), theme, label, Some(icon), false).on_click(act(what)),
            );
        }
        if download.is_over() {
            let game = (meta_id.clone()).unwrap_or_else(|| download.game.clone());
            buttons = buttons.child(
                btn_compact(
                    button("open"),
                    theme,
                    t!("downloads.show_game"),
                    Some(Icon::Forward),
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_game_details(game.clone(), cx);
                })),
            );
        }
        buttons = buttons.child(
            btn_icon(button("folder"), theme, Icon::Folder, 30.0, false)
                .named(t!("downloads.open_folder"))
                .on_click(act(Act::ShowFiles)),
        );
        if download.state != State::Installing {
            buttons = if self.downloads.armed.as_ref() == Some(&download.id) {
                buttons.child(
                    btn_danger(button("remove"), theme, t!("downloads.really_remove"))
                        .on_click(act(Act::Remove)),
                )
            } else if download.is_over() || download.done == 0 {
                // Nothing is lost.
                buttons.child(
                    btn_icon(button("remove"), theme, Icon::Close, 30.0, false)
                        .named(t!("downloads.remove"))
                        .on_click(act(Act::Remove)),
                )
            } else {
                let id = download.id.clone();
                buttons.child(
                    btn_icon(button("ask"), theme, Icon::Close, 30.0, false)
                        .named(t!("downloads.remove"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.downloads.armed = Some(id.clone());
                            cx.notify();
                        })),
                )
            };
        }

        surface_card(theme).p(SPACE_3).child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(SPACE_4)
                .children(
                    cover.map(|cover| div().flex_shrink_0().w(px(52.0)).h(px(73.0)).child(cover)),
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
                                .child(provider_mark(download.source, 15.0, theme.text_muted))
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(TEXT_LG)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.text)
                                        .child(download.title.clone()),
                                )
                                .children(
                                    match download.why {
                                        Why::Install => None,
                                        Why::Update => Some(t!("care.an_update")),
                                        Why::Repair => Some(t!("care.a_repair")),
                                    }
                                    .map(|why| pill(why, theme.text_muted, theme.glass_hover)),
                                ),
                        )
                        .children(bar.map(|share| progress_bar(theme, share, 6.0)))
                        .child(
                            div()
                                .text_size(TEXT_MD)
                                .line_height(px(20.0))
                                .text_color(if failed {
                                    theme.error_text
                                } else {
                                    theme.text_muted
                                })
                                .child(state_line(
                                    download,
                                    progress.as_ref(),
                                    &self.downloads.rules,
                                )),
                        ),
                )
                .child(buttons),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_share_of_an_unknown_size_is_nothing() {
        assert_eq!(share(5, 0), 0.0);
        assert_eq!(share(5, 10), 0.5);
    }
}
