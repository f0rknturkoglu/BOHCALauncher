//! Settings page for the person's own console games: their folders, the emulators on this PC,
//! and how each console is played.
use super::settings::EMULATORS_TAB;
use crate::{
    ui::{
        BohcaApp, Surface,
        assets::Icon,
        components::{btn_compact, btn_icon, icon_svg, section_group},
        reach::Reach,
        theme::{RADIUS_MD, SPACE_2, SPACE_3, TEXT_BASE, TEXT_SM, ThemeTokens},
    },
    worker::Command,
};
use bohca_core::{
    Source,
    emulation::{Emulator, Installed, Platform, chosen_way, ways},
    t,
};
use gpui::{Context, FontWeight, SharedString, div, prelude::*, px};
use std::collections::BTreeMap;

#[derive(Default)]
pub struct Emulators {
    /// Nothing until BOHCA has looked for them.
    pub found: Option<Vec<Installed>>,
    /// The folder whose console is being chosen.
    choosing: Option<usize>,
}

impl BohcaApp {
    pub(super) fn open_settings_tab(&mut self, tab: usize, cx: &mut Context<Self>) {
        self.settings_section = tab;
        self.go_to(Surface::Settings, cx);
    }

    /// Asked each time the page opens: an emulator may have been installed meanwhile.
    pub(super) fn look_for_emulators(&mut self) {
        if self.surface == Surface::Settings && self.settings_section == EMULATORS_TAB {
            self.send(Command::LookForEmulators);
        }
    }

    /// Stores what was changed; the worker looks through the folders again by itself.
    fn emulation_changed(&mut self, cx: &mut Context<Self>) {
        self.send(Command::Settings(self.settings.clone()));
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
            .child(self.render_installed_emulators(theme, cx))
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

    fn render_installed_emulators(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> gpui::Div {
        let mut section = section_group(
            theme,
            t!("emulators.on_this_pc"),
            t!("emulators.they_keep_their_own_settings"),
        );
        for emulator in Emulator::ALL {
            let found = (self.emulators.found.as_ref())
                .and_then(|found| found.iter().find(|f| f.emulator == emulator));
            let state: SharedString = match (found, &self.emulators.found) {
                (Some(found), _) => found.program.display().to_string().into(),
                (None, Some(_)) => t!("emulators.not_found").into(),
                (None, None) => t!("emulators.looking").into(),
            };
            let plays = (Platform::ALL.iter())
                .filter(|platform| platform.emulators().first() == Some(&emulator))
                .map(|platform| platform.name())
                .collect::<Vec<_>>();
            let plays: SharedString = match (emulator, found) {
                (Emulator::RetroArch, Some(found)) if found.cores.is_empty() => {
                    t!("emulators.retroarch_has_no_cores_yet").into()
                }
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
            section = section.child(
                boxed(theme).child(
                    row()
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
                                .child(note(theme).truncate().child(state)),
                        )
                        .child(
                            btn_compact(
                                SharedString::from(format!("emulator-{}", emulator.key())),
                                theme,
                                t!("emulators.choose_program"),
                                Some(Icon::Folder),
                                false,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.send(Command::PickEmulator);
                                cx.notify();
                            })),
                        ),
                ),
            );
        }
        section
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
            section = section.child(
                boxed(theme).child(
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
                ),
            );
        }
        section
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
