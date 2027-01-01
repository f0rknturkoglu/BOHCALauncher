//! Says what would spoil a start, before the game is opened. Nobody sees this when all is well.
use super::{
    BohcaApp,
    assets::Icon,
    components::{
        btn_compact, btn_icon, btn_primary_md, btn_standard, modal_backdrop, surface_elevated,
    },
    reach::Reach,
    state::format_relative_time,
    theme::{SPACE_2, SPACE_3, SPACE_4, TEXT_BASE, TEXT_SM, ThemeTokens},
};
use crate::worker::{Command, before_start::Concern, saves::Work};
use bohca_core::t;
use bohca_platform_windows::save_backup::format_size;
use gpui::{Context, Div, FontWeight, MouseButton, SharedString, Stateful, div, prelude::*, px};

/// A start that waits for the person's word.
pub(super) struct Waiting {
    game: String,
    profile: String,
    title: String,
    concerns: Vec<Concern>,
}

/// What is wrong, and what the person can do about it.
fn told(concern: &Concern) -> (String, String) {
    match concern {
        Concern::SavesElsewhere(found, _) => (
            t!("pc_sync.newer_saves_on", pc = found.pc),
            format!(
                "{} {}",
                t!(
                    "pc_sync.about_the_saves",
                    time = format_relative_time(found.saves.changed_at),
                    files = found.saves.files,
                    size = format_size(found.saves.bytes)
                ),
                t!("before.about_newer_saves")
            ),
        ),
        Concern::Full { drive, free } => (
            t!(
                "before.drive_is_full",
                drive = drive.display(),
                free = format_size(*free)
            ),
            t!("before.about_a_full_drive").into(),
        ),
        Concern::StoreUpdates(store) => (
            t!("before.store_updates_first", store = store.name()),
            t!("before.about_the_store").into(),
        ),
        Concern::Newer(version) => (
            match version {
                Some(version) => t!("before.newer_version_named", version = version),
                None => t!("before.newer_version").into(),
            },
            t!("before.about_a_newer_version").into(),
        ),
        Concern::Firmware { names, .. } => (t!("firmware.is_missing").into(), firmware_line(names)),
    }
}

/// Names the files, if the emulator knows them by their names.
pub(super) fn firmware_line(names: &[&str]) -> String {
    if names.is_empty() {
        t!("firmware.any_name_will_do").into()
    } else {
        t!("firmware.one_of_these", names = names.join(", "))
    }
}

impl BohcaApp {
    pub(super) fn before_start(
        &mut self,
        game: String,
        profile: String,
        concerns: Vec<Concern>,
        cx: &mut Context<Self>,
    ) {
        // Where no window can be answered, the person is told and the game starts.
        if concerns.is_empty() || self.couch.is_some() || self.in_tray {
            let lines: Vec<_> = concerns.iter().map(|concern| told(concern).0).collect();
            if !lines.is_empty() {
                self.show_toast(lines.join("\n"), None, cx);
            }
            self.send(Command::Launch {
                game,
                profile,
                anyway: true,
            });
            return;
        }
        let title = (self.data.games.iter())
            .find(|known| known.id == game)
            .map_or_else(String::new, |known| known.title.clone());
        self.waiting_start = Some(Waiting {
            game,
            profile,
            title,
            concerns,
        });
        cx.notify();
    }

    pub(super) fn render_before_start(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let waiting = self.waiting_start.as_ref()?;
        let close = |this: &mut Self, cx: &mut Context<Self>| {
            this.waiting_start = None;
            cx.notify();
        };
        let mut card = surface_elevated(theme)
            .id("before-start")
            .w(px(540.0))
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
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(18.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.text)
                            .child(t!("before.title", title = waiting.title)),
                    )
                    .child(
                        btn_icon("before-close", theme, Icon::Close, 30.0, false)
                            .named(t!("common.close"))
                            .on_click(cx.listener(move |this, _, _, cx| close(this, cx))),
                    ),
            );
        for (place, concern) in waiting.concerns.iter().enumerate() {
            let (what, then) = told(concern);
            let folder = match concern {
                Concern::Firmware { folder, .. } => Some(folder.clone()),
                _ => None,
            };
            let elsewhere = match concern {
                Concern::SavesElsewhere(from, game) => Some((from.clone(), game.clone())),
                _ => None,
            };
            card = card.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(TEXT_BASE)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(what),
                    )
                    .child(
                        div()
                            .text_size(TEXT_SM)
                            .line_height(px(18.0))
                            .text_color(theme.text_muted)
                            .child(then),
                    )
                    .when_some(elsewhere, |d, (from, game)| {
                        d.child(
                            div().flex().pt(SPACE_2).child(
                                btn_compact(
                                    "before-bring",
                                    theme,
                                    t!("before.bring_and_play"),
                                    Some(Icon::Download),
                                    false,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        if let Some(waiting) = this.waiting_start.take() {
                                            this.send(Command::Saves {
                                                game: game.clone(),
                                                work: Work::Bring {
                                                    from: from.clone(),
                                                    play: Some(waiting.profile),
                                                },
                                            });
                                        }
                                        cx.notify();
                                    },
                                )),
                            ),
                        )
                    })
                    .when_some(folder, |d, folder| {
                        d.child(
                            div().flex().pt(SPACE_2).child(
                                btn_compact(
                                    SharedString::from(format!("before-folder-{place}")),
                                    theme,
                                    t!("firmware.open_the_folder"),
                                    Some(Icon::Folder),
                                    false,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.send(Command::OpenFirmwareFolder(folder.clone()));
                                        cx.notify();
                                    },
                                )),
                            ),
                        )
                    }),
            );
        }
        let card = card.child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(SPACE_2)
                .child(
                    btn_primary_md(
                        "before-play",
                        theme,
                        t!("before.play_anyway"),
                        Some(Icon::Play),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(waiting) = this.waiting_start.take() {
                            this.send(Command::Launch {
                                game: waiting.game,
                                profile: waiting.profile,
                                anyway: true,
                            });
                        }
                        cx.notify();
                    })),
                )
                .child(
                    btn_standard("before-cancel", theme, t!("common.cancel"), None, false)
                        .on_click(cx.listener(move |this, _, _, cx| close(this, cx))),
                ),
        );
        Some(
            modal_backdrop("before-start-modal")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| close(this, cx)),
                )
                .child(card),
        )
    }
}
