//! Settings page for the person's own console games: their folders, the emulators on this PC,
//! and how each console is played.
use super::before_start::firmware_line;
use super::settings::{EMULATORS_TAB, SETUP_TAB};
use crate::{
    ui::{
        BohcaApp, Surface,
        assets::Icon,
        components::{btn_compact, btn_icon, icon_svg, progress_bar, section_group},
        reach::Reach,
        theme::{RADIUS_MD, SPACE_2, SPACE_3, TEXT_BASE, TEXT_SM, ThemeTokens},
    },
    worker::{
        Command,
        emulators::{Act, Phase, State, Work},
    },
};
use bohca_core::{
    Source,
    emulation::{Emulator, Installed, Platform, chosen_way, ways},
    t,
};
use bohca_platform_windows::{
    emulators::RUNTIME_PAGE,
    firmware::{self, Missing},
    save_backup::format_size,
};
use gpui::{Context, FontWeight, SharedString, div, prelude::*, px};
use std::collections::BTreeMap;

#[derive(Default)]
pub struct Emulators {
    /// Nothing until BOHCA has looked for them.
    pub found: Option<Vec<Installed>>,
    /// The folder whose console is being chosen.
    choosing: Option<usize>,
    /// Those that BOHCA installed.
    pub own: State,
    /// The one that is removed if the person says so again.
    removing: Option<Emulator>,
    /// Files of real consoles that a way to play needs and that are not there.
    missing: BTreeMap<(Platform, String), Missing>,
}

impl BohcaApp {
    pub(super) fn open_settings_tab(&mut self, tab: usize, cx: &mut Context<Self>) {
        if tab == SETUP_TAB {
            return self.open_setup(cx);
        }
        self.settings_section = tab;
        self.settings_goal = None;
        self.settings_scroll.set_offset(gpui::Point::default());
        self.clear_settings_search(cx);
        self.go_to(Surface::Settings, cx);
    }

    /// Asked each time the page opens: an emulator may have been installed meanwhile.
    pub(super) fn look_for_emulators(&mut self) {
        if self.surface == Surface::Settings && self.settings_section == EMULATORS_TAB {
            self.send(Command::LookForEmulators);
        }
    }

    /// Looks for every way to play, so that choosing another one answers at once.
    pub(super) fn look_for_firmware(&mut self, cx: &mut Context<Self>) {
        let Some(found) = self.emulators.found.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let missing = cx
                .background_executor()
                .spawn(async move {
                    let mut all = BTreeMap::new();
                    for &platform in Platform::ALL {
                        for way in ways(platform, &found) {
                            let core = way.core.as_ref().map(|(core, _)| core.as_str());
                            let missing =
                                firmware::missing(platform, way.emulator, &way.program, core, None);
                            if let Some(missing) = missing {
                                all.insert((platform, way.key()), missing);
                            }
                        }
                    }
                    all
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.emulators.missing = missing;
                cx.notify();
            });
        })
        .detach();
    }

    /// Stores what was changed; the worker looks through the folders again by itself.
    fn emulation_changed(&mut self, cx: &mut Context<Self>) {
        self.send(Command::Settings(Box::new(self.settings.clone())));
        cx.notify();
    }

    pub(super) fn render_emulators(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let mut games = BTreeMap::<Platform, usize>::new();
        let records = self.data.games.iter().flat_map(|game| &game.records);
        for record in records.filter(|r| r.source == Source::Emulated && r.installed) {
            let platform = record.identities.get("platform");
            if let Some(platform) = platform.and_then(|key| Platform::parse(key)) {
                *games.entry(platform).or_default() += 1;
            }
        }
        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(16.0))
            .child(self.render_rom_folders(theme, cx))
            .child(self.render_installed_emulators(&games, theme, cx))
            .when(!games.is_empty(), |d| {
                d.child(self.render_consoles(&games, theme, cx))
            })
    }

    fn render_rom_folders(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> gpui::Div {
        let state = (self.data.sources.iter()).find(|s| s.source == Source::Emulated.key());
        let busy = state.is_some_and(|s| s.state == "running");
        let folders = &self.settings.rom_folders;
        let mut section = section_group(
            theme,
            t!("emulators.folders_with_your_games"),
            t!("emulators.bohca_only_reads_these_folders"),
        );
        for (at, folder) in folders.iter().enumerate() {
            let choosing = self.emulators.choosing == Some(at);
            let console: SharedString = match folder.platform {
                Some(platform) => platform.name().into(),
                None => t!("emulators.find_out_the_console").into(),
            };
            let icon = if choosing {
                Icon::ChevronDown
            } else {
                Icon::ChevronRight
            };
            let head = row()
                .child(icon_svg(Icon::Folder, 18.0, theme.text_muted))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(TEXT_BASE)
                        .text_color(theme.text)
                        .child(folder.path.display().to_string()),
                )
                .child(
                    btn_compact(("rom-console", at), theme, console, Some(icon), false).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.emulators.choosing = (!choosing).then_some(at);
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    btn_icon(("rom-remove", at), theme, Icon::Close, 28.0, false)
                        .named(t!("emulators.remove_this_folder"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if at < this.settings.rom_folders.len() {
                                this.settings.rom_folders.remove(at);
                                this.emulators.choosing = None;
                                this.emulation_changed(cx);
                            }
                        })),
                );
            let choices = choosing.then(|| {
                let consoles = std::iter::once(None).chain(Platform::ALL.iter().copied().map(Some));
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(6.0))
                    .children(consoles.enumerate().map(|(number, platform)| {
                        let name =
                            platform.map_or(t!("emulators.find_out_the_console"), Platform::name);
                        btn_compact(
                            ("rom-choice", number),
                            theme,
                            name,
                            None,
                            folder.platform == platform,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(folder) = this.settings.rom_folders.get_mut(at) {
                                folder.platform = platform;
                                this.emulators.choosing = None;
                                this.emulation_changed(cx);
                            }
                        }))
                    }))
            });
            section = section.child(boxed(theme).child(head).children(choices));
        }
        let trouble = state.and_then(|s| s.error.clone()).filter(|_| !busy);
        section
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(SPACE_2)
                    .child(
                        btn_compact(
                            "rom-add",
                            theme,
                            t!("emulators.add_a_folder"),
                            Some(Icon::Plus),
                            folders.is_empty(),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.send(Command::PickRomFolder);
                            cx.notify();
                        })),
                    )
                    .when(!folders.is_empty(), |d| {
                        let label = if busy {
                            t!("sources.scanning")
                        } else {
                            t!("emulators.look_again")
                        };
                        d.child(
                            btn_compact("rom-scan", theme, label, Some(Icon::Refresh), false)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if !busy {
                                        this.send(Command::Scan(Source::Emulated));
                                        cx.notify();
                                    }
                                })),
                        )
                    }),
            )
            .when_some(trouble.filter(|_| !folders.is_empty()), |d, trouble| {
                d.child(note(theme).text_color(theme.warning_text).child(trouble))
            })
            .child(note(theme).child(t!("emulators.bohca_brings_no_games")))
    }

    fn render_installed_emulators(
        &self,
        games: &BTreeMap<Platform, usize>,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let mut section = section_group(
            theme,
            t!("emulators.on_this_pc"),
            t!("emulators.they_keep_their_own_settings"),
        );
        for emulator in Emulator::ALL {
            section = section.child(self.render_emulator(emulator, games, theme, cx));
        }
        let looking = self.emulators.own.looking;
        section
            .when(!self.emulators.own.own.is_empty(), |d| {
                let label = if looking {
                    t!("emulators.looking")
                } else {
                    t!("emulators.look_for_newer")
                };
                d.child(
                    div().flex().child(
                        btn_compact("emulators-newer", theme, label, Some(Icon::Refresh), false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !looking {
                                    this.send(Command::AskForNewerEmulators);
                                    cx.notify();
                                }
                            })),
                    ),
                )
            })
            .child(note(theme).child(t!("emulators.where_they_come_from")))
    }

    fn render_emulator(
        &self,
        emulator: Emulator,
        games: &BTreeMap<Platform, usize>,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let found = (self.emulators.found.as_ref())
            .and_then(|found| found.iter().find(|f| f.emulator == emulator));
        let own = self.emulators.own.own.get(&emulator);
        let work = (self.emulators.own.work).filter(|work| work.emulator == emulator);
        let trouble = self.emulators.own.trouble.get(&emulator);
        let state: SharedString = match (own, found, &self.emulators.found) {
            // Another one can be chosen all the same.
            (Some(own), Some(found), _) if own.program == found.program => {
                t!("emulators.from_bohca", version = own.version.name).into()
            }
            (_, Some(found), _) => found.program.display().to_string().into(),
            (_, None, Some(_)) => t!("emulators.not_found").into(),
            (_, None, None) => t!("emulators.looking").into(),
        };
        let plays = (Platform::ALL.iter())
            .filter(|platform| platform.emulators().first() == Some(&emulator))
            .map(|platform| platform.name())
            .collect::<Vec<_>>();
        let plays: SharedString = match (emulator, found) {
            (Emulator::RetroArch, Some(found)) if found.cores.is_empty() => if own.is_some() {
                t!("emulators.cores_come_with_games")
            } else {
                t!("emulators.retroarch_has_no_cores_yet")
            }
            .into(),
            (Emulator::RetroArch, Some(found)) => {
                t!("emulators.cores", count = found.cores.len()).into()
            }
            (Emulator::RetroArch, None) => t!("emulators.plays_most_older_consoles").into(),
            _ => plays.join(", ").into(),
        };
        let (icon, color) = match found {
            Some(_) => (Icon::Check, theme.accent_text),
            None => (Icon::Joystick, theme.text_muted),
        };
        let id = |what: &str| SharedString::from(format!("emulator-{what}-{}", emulator.key()));
        let idle = self.emulators.own.work.is_none();
        let consoles: Vec<Platform> = games.keys().copied().collect();
        let act = |act: Act| {
            cx.listener(move |this, _: &gpui::ClickEvent, _, cx| {
                this.emulators.removing = None;
                this.send(Command::Emulator(emulator, act.clone()));
                cx.notify();
            })
        };
        let mut actions = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .justify_end()
            .gap(px(6.0));
        if let Some(work) = work {
            if work.phase != Phase::Placing {
                actions = actions.child(
                    btn_compact(id("stop"), theme, t!("emulators.stop"), None, false).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.send(Command::StopEmulator);
                            cx.notify();
                        }),
                    ),
                );
            }
        } else {
            let installs = |label: SharedString| {
                btn_compact(id("install"), theme, label, Some(Icon::Download), true)
                    .on_click(act(Act::Install(consoles.clone())))
            };
            if let Some(own) = own.filter(|_| idle) {
                if let Some(newer) = &own.newer {
                    let label = t!("emulators.update_to", version = newer.name);
                    actions = actions.child(installs(label.into()));
                }
                if let Some(before) = &own.before {
                    let label = t!("emulators.go_back_to", version = before.name);
                    actions = actions.child(
                        btn_compact(id("back"), theme, label, Some(Icon::Back), false)
                            .on_click(act(Act::GoBack)),
                    );
                }
                let remove = if self.emulators.removing == Some(emulator) {
                    btn_compact(
                        id("remove"),
                        theme,
                        t!("emulators.really_remove"),
                        None,
                        true,
                    )
                    .on_click(act(Act::Remove))
                } else {
                    btn_compact(id("remove"), theme, t!("emulators.remove"), None, false).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.emulators.removing = Some(emulator);
                            cx.notify();
                        }),
                    )
                };
                actions = actions.child(remove);
            } else if found.is_none() && self.emulators.found.is_some() && idle {
                actions = actions.child(installs(t!("emulators.install").into()));
            }
            let pick = btn_compact(
                id("pick"),
                theme,
                t!("emulators.choose_program"),
                Some(Icon::Folder),
                false,
            );
            actions = actions.child(pick.on_click(cx.listener(|this, _, _, cx| {
                this.send(Command::PickEmulator);
                cx.notify();
            })));
        }
        boxed(theme)
            .child(
                // In a small window the buttons go below the text.
                row()
                    .flex_wrap()
                    .child(
                        row()
                            .flex_1()
                            .min_w(px(240.0))
                            .child(icon_svg(icon, 18.0, color))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_baseline()
                                            .gap(SPACE_2)
                                            .child(name(theme, emulator.name()))
                                            .child(note(theme).truncate().child(plays)),
                                    )
                                    .child(note(theme).truncate().child(match work {
                                        Some(work) => progress_text(&work).into(),
                                        None => state,
                                    })),
                            ),
                    )
                    .child(actions.ml_auto()),
            )
            .when_some(work.filter(|work| work.size > 0), |d, work| {
                let share = work.done as f64 / work.size as f64;
                d.child(progress_bar(theme, share as f32, 4.0))
            })
            .when_some(trouble.filter(|_| work.is_none()), |d, trouble| {
                d.child(
                    note(theme)
                        .text_color(theme.warning_text)
                        .child(trouble.clone()),
                )
            })
            .when(own.is_some_and(|own| own.needs_runtime), |d| {
                d.child(
                    row()
                        .child(
                            note(theme)
                                .flex_1()
                                .min_w_0()
                                .text_color(theme.warning_text)
                                .child(t!("emulators.needs_the_runtime")),
                        )
                        .child(
                            btn_compact(
                                id("runtime"),
                                theme,
                                t!("emulators.open_microsofts_page"),
                                Some(Icon::External),
                                false,
                            )
                            .on_click(cx.listener(|_, _, _, cx| cx.open_url(RUNTIME_PAGE))),
                        ),
                )
            })
    }

    /// What brings a way to play the games of a console that has none.
    fn render_way_to_get(
        &self,
        platform: Platform,
        games: &BTreeMap<Platform, usize>,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Stateful<gpui::Div>> {
        let emulator = *platform.emulators().first()?;
        let found = self.emulators.found.as_ref()?;
        let consoles = games.keys().copied().collect();
        let (label, act): (SharedString, _) =
            if !found.iter().any(|installed| installed.emulator == emulator) {
                let label = t!("emulators.install_this", name = emulator.name());
                (label.into(), Act::Install(consoles))
            } else if self.emulators.own.own.contains_key(&emulator) {
                (t!("emulators.get_the_core").into(), Act::Cores(consoles))
            } else {
                return None;
            };
        let id = SharedString::from(format!("way-get-{}", platform.key()));
        Some(
            btn_compact(id, theme, label, Some(Icon::Download), true).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.send(Command::Emulator(emulator, act.clone()));
                    cx.notify();
                },
            )),
        )
    }

    fn render_consoles(
        &self,
        games: &BTreeMap<Platform, usize>,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let mut section = section_group(
            theme,
            t!("emulators.how_each_console_is_played"),
            t!("emulators.the_choice_is_for_all_its_games"),
        );
        let Some(found) = &self.emulators.found else {
            return section.child(note(theme).child(t!("emulators.looking")));
        };
        for (&platform, &count) in games {
            let all = ways(platform, found);
            let choice = self.settings.emulator_ways.get(platform.key());
            let used = chosen_way(all.clone(), choice).map(|way| way.key());
            let mut options = div().flex().flex_row().flex_wrap().gap(px(6.0));
            if all.is_empty() {
                let needed = (platform.emulators().iter())
                    .map(|emulator| emulator.name())
                    .collect::<Vec<_>>()
                    .join(", ");
                options = options.child(
                    note(theme)
                        .text_color(theme.warning_text)
                        .child(t!("emulators.none_yet_played_by", names = needed)),
                );
                if self.emulators.own.work.is_none() {
                    options = options.children(self.render_way_to_get(platform, games, theme, cx));
                }
            }
            for way in all {
                let key = way.key();
                options = options.child(
                    btn_compact(
                        SharedString::from(format!("way-{}-{key}", platform.key())),
                        theme,
                        way.name(),
                        None,
                        used.as_ref() == Some(&key),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let ways = &mut this.settings.emulator_ways;
                        ways.insert(platform.key().into(), key.clone());
                        this.emulation_changed(cx);
                    })),
                );
            }
            let missing = (used.as_ref())
                .and_then(|way| self.emulators.missing.get(&(platform, way.clone())));
            section = section.child(
                boxed(theme)
                    .child(
                        row()
                            .flex_wrap()
                            .child(
                                div()
                                    .w(px(210.0))
                                    .flex_shrink_0()
                                    .child(name(theme, platform.name()))
                                    .child(note(theme).child(t!("emulators.games", count = count))),
                            )
                            .child(options.flex_1().min_w(px(200.0))),
                    )
                    .children(
                        missing.map(|missing| self.render_missing(platform, missing, theme, cx)),
                    ),
            );
        }
        section
    }

    /// BOHCA does not bring such a file and does not say where there is one. The person has it
    /// from their own console.
    fn render_missing(
        &self,
        platform: Platform,
        missing: &Missing,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let folder = missing.folder.clone();
        let key = platform.key();
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                note(theme)
                    .text_color(theme.warning_text)
                    .child(t!("firmware.is_missing")),
            )
            .child(note(theme).child(firmware_line(&missing.names)))
            .child(note(theme).child(folder.display().to_string()))
            .child(
                row()
                    .flex_wrap()
                    .gap(px(6.0))
                    .pt(px(4.0))
                    .child(
                        btn_compact(
                            SharedString::from(format!("firmware-folder-{key}")),
                            theme,
                            t!("firmware.open_the_folder"),
                            Some(Icon::Folder),
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.send(Command::OpenFirmwareFolder(folder.clone()));
                            cx.notify();
                        })),
                    )
                    .child(
                        btn_compact(
                            SharedString::from(format!("firmware-again-{key}")),
                            theme,
                            t!("firmware.look_again"),
                            Some(Icon::Refresh),
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.look_for_firmware(cx))),
                    ),
            )
    }
}

fn row() -> gpui::Div {
    div().flex().flex_row().items_center().w_full().gap(SPACE_3)
}

fn boxed(theme: &ThemeTokens) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(SPACE_3)
        .p(SPACE_3)
        .rounded(RADIUS_MD)
        .bg(theme.extreme_bg)
        .border_1()
        .border_color(theme.border_subtle)
}

fn name(theme: &ThemeTokens, text: &'static str) -> gpui::Div {
    div()
        .flex_shrink_0()
        .text_size(TEXT_BASE)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text)
        .child(text)
}

fn note(theme: &ThemeTokens) -> gpui::Div {
    div().text_size(TEXT_SM).text_color(theme.text_muted)
}

/// What is being done with an emulator, in one line.
fn progress_text(work: &Work) -> String {
    match work.phase {
        Phase::Asking => t!("emulators.asking").into(),
        Phase::Fetching if work.size > 0 => t!(
            "emulators.fetching",
            done = format_size(work.done),
            size = format_size(work.size)
        ),
        Phase::Fetching => t!("emulators.asking").into(),
        Phase::Checking => t!("emulators.checking").into(),
        Phase::Unpacking => t!("emulators.unpacking").into(),
        Phase::Placing => t!("emulators.placing").into(),
    }
}
