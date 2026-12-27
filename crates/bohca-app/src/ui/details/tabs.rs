//! Pill tabs under the game header and the content behind each of them.

use super::{install_supported, open_store_action, page_card};
use crate::{
    ui::{
        BohcaApp,
        assets::Icon,
        components::{
            btn_compact, btn_danger, btn_icon, btn_standard, icon_svg, provider_mark, section_title,
        },
        state::record_status,
        theme::{
            RADIUS_MD, RADIUS_SM, SPACE_1, SPACE_2, SPACE_3, SPACE_4, TEXT_BASE, TEXT_LG, TEXT_SM,
            ThemeTokens,
        },
    },
    worker::Command,
};
use bohca_core::{Game, LaunchAvailability};
use bohca_metadata::GameMediaBundle;
use gpui::{Context, FontWeight, SharedString, div, prelude::*, px};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::ui) enum DetailTab {
    #[default]
    Overview,
    Requirements,
    Launch,
    Saves,
}

impl DetailTab {
    const ALL: [(Self, &'static str, Icon); 4] = [
        (Self::Overview, "Overview", Icon::Grid),
        (Self::Launch, "Install & launch", Icon::Filter),
        (Self::Saves, "Saves", Icon::Save),
        (Self::Requirements, "Requirements", Icon::Requirements),
    ];
}

pub(super) fn has_requirements(media: Option<&GameMediaBundle>) -> bool {
    media.is_some_and(|m| m.pc_min_requirements.is_some() || m.pc_rec_requirements.is_some())
}

impl BohcaApp {
    pub(super) fn save_snapshot_count(&self, game: &Game) -> usize {
        self.save_backups
            .as_ref()
            .filter(|(id, _, _)| id == &game.id)
            .map_or(0, |(_, _, snapshots)| snapshots.len())
    }

    pub(in crate::ui) fn show_detail_tab(&mut self, tab: DetailTab, cx: &mut Context<Self>) {
        if self.detail_tab != tab {
            // The player only exists on the overview; do not leave it running unseen.
            self.stop_inline_video(None);
            self.detail_tab = tab;
        }
        cx.notify();
    }

    pub(super) fn render_detail_tabs(
        &self,
        game: &Game,
        media: Option<&GameMediaBundle>,
        active: DetailTab,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let saves = self.save_snapshot_count(game);
        let mut bar = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .p(px(4.0))
            .gap(px(2.0))
            .rounded(RADIUS_MD)
            .bg(theme.faint_bg)
            .border_1()
            .border_color(theme.border_subtle);
        for (tab, label, icon) in DetailTab::ALL {
            if tab == DetailTab::Requirements && !has_requirements(media) {
                continue;
            }
            let selected = tab == active;
            let fg = if selected {
                theme.accent_text
            } else {
                theme.text_muted
            };
            let hover_fg = theme.text;
            let label: SharedString = if tab == DetailTab::Saves && saves > 0 {
                format!("{label} · {saves}").into()
            } else {
                label.into()
            };
            bar = bar.child(
                div()
                    .id(("detail-tab", tab as usize))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(7.0))
                    .h(px(34.0))
                    .px(px(14.0))
                    .rounded(RADIUS_SM)
                    .border_1()
                    .border_color(if selected {
                        theme.accent.opacity(0.55)
                    } else {
                        gpui::transparent_black()
                    })
                    .when(selected, |d| d.bg(theme.selection_bg))
                    .text_size(TEXT_BASE)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if selected { theme.text } else { fg })
                    .cursor_pointer()
                    .hover(move |s| s.text_color(hover_fg))
                    .on_click(cx.listener(move |this, _, _, cx| this.show_detail_tab(tab, cx)))
                    .child(icon_svg(icon, 14.0, fg))
                    .child(label),
            );
        }
        div().flex().flex_row().child(bar)
    }

    pub(super) fn render_about_card(
        &mut self,
        game: &Game,
        media: Option<&GameMediaBundle>,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let gid_info = game.id.clone();
        let short_desc = media.and_then(|m| m.short_description.as_ref());
        let mut desc_card = page_card(theme)
            .gap(SPACE_4)
            .child(section_title(theme, "About this game"));
        if let Some(lead) = short_desc
            && lead.trim() != game.description.trim()
        {
            desc_card = desc_card.child(
                div()
                    .text_size(px(17.0))
                    .line_height(px(27.0))
                    .text_color(theme.text)
                    .child(lead.clone()),
            );
        }
        if game.description.trim().is_empty() {
            if short_desc.is_none() {
                desc_card = desc_card
                    .child(
                        div()
                            .text_size(px(14.0))
                            .text_color(theme.text_muted)
                            .child("A description will appear when metadata is available."),
                    )
                    .child(
                        div().flex().child(
                            btn_standard(
                                "details-find-info",
                                theme,
                                "Find game information",
                                Some(Icon::Search),
                                false,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    if !this.settings.offline {
                                        this.send(Command::QueueMissing {
                                            games: vec![gid_info.clone()],
                                            kinds: vec![],
                                            information: true,
                                            hltb: false,
                                        });
                                    }
                                    cx.notify();
                                },
                            )),
                        ),
                    );
            }
        } else {
            const COLLAPSE_CHARS: usize = 680;
            let total_chars = game.description.chars().count();
            let can_collapse = total_chars > COLLAPSE_CHARS;
            let body_text = if can_collapse && !self.details_desc_expanded {
                let mut truncated: String = game.description.chars().take(COLLAPSE_CHARS).collect();
                if let Some(last_space) = truncated.rfind(' ') {
                    truncated.truncate(last_space);
                }
                truncated.push('…');
                truncated
            } else {
                game.description.clone()
            };
            desc_card = desc_card.child(
                div()
                    .text_size(px(15.0))
                    .line_height(px(25.0))
                    .text_color(theme.text_muted)
                    .child(body_text),
            );
            if can_collapse {
                let expanded = self.details_desc_expanded;
                desc_card = desc_card.child(
                    div().flex().child(
                        btn_compact(
                            "details-desc-toggle",
                            theme,
                            if expanded {
                                "Show less"
                            } else {
                                "Show full description"
                            },
                            Some(if expanded {
                                Icon::ArrowUp
                            } else {
                                Icon::ArrowDown
                            }),
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.details_desc_expanded = !this.details_desc_expanded;
                            cx.notify();
                        })),
                    ),
                );
            }
        }

        desc_card
    }

    pub(super) fn render_requirements_card(
        &self,
        bundle: &GameMediaBundle,
        theme: &ThemeTokens,
        narrow: bool,
    ) -> gpui::Div {
        let mut req_row = div()
            .flex()
            .when(narrow, |d| d.flex_col())
            .when(!narrow, |d| d.flex_row())
            .gap(SPACE_3)
            .w_full();
        if let Some(min_req) = &bundle.pc_min_requirements {
            req_row = req_row.child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(SPACE_1)
                    .child(
                        div()
                            .text_size(TEXT_SM)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child("Minimum"),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .line_height(px(18.0))
                            .text_color(theme.text_muted)
                            .child(min_req.clone()),
                    ),
            );
        }
        if let Some(rec_req) = &bundle.pc_rec_requirements {
            req_row = req_row.child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(SPACE_1)
                    .child(
                        div()
                            .text_size(TEXT_SM)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.accent_text)
                            .child("Recommended"),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .line_height(px(18.0))
                            .text_color(theme.text_muted)
                            .child(rec_req.clone()),
                    ),
            );
        }
        page_card(theme)
            .gap(SPACE_3)
            .child(section_title(theme, "System requirements"))
            .child(req_row)
    }

    pub(super) fn render_copies_card(
        &self,
        game: &Game,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let mut copies_card = page_card(theme).gap(SPACE_2).child(
            div()
                .text_size(TEXT_LG)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text)
                .child("Store copies"),
        );
        for record in &game.records {
            let rec_id = record.id.clone();
            let src = record.source;
            let src_id = record.source_id.clone();
            let can_install = !record.installed && install_supported(record);
            let store_label = open_store_action(record);

            copies_card = copies_card.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(SPACE_1)
                    .p(SPACE_2)
                    .rounded(RADIUS_MD)
                    .bg(theme.extreme_bg)
                    .border_1()
                    .border_color(theme.border_subtle)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(SPACE_2)
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(SPACE_2)
                                    .child(provider_mark(src, 20.0, theme.text_muted))
                                    .child(
                                        div()
                                            .text_size(px(13.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme.text)
                                            .child(src.name()),
                                    ),
                            )
                            .child(
                                btn_icon(
                                    SharedString::from(format!("copy-info-{rec_id}")),
                                    theme,
                                    Icon::Info,
                                    26.0,
                                    false,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.copy_info = Some(rec_id.clone());
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .child(
                        div()
                            .text_size(TEXT_SM)
                            .text_color(theme.text_muted)
                            .child(record_status(record)),
                    )
                    .when(can_install || store_label.is_some(), |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap(SPACE_1)
                                .when(can_install, |row| {
                                    let sid = src_id.clone();
                                    row.child(
                                        btn_compact(
                                            SharedString::from(format!(
                                                "install-copy-{}",
                                                record.id
                                            )),
                                            theme,
                                            format!("Install on {}", src.name()),
                                            Some(Icon::Download),
                                            false,
                                        )
                                        .on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                this.send(Command::InstallGame {
                                                    source: src,
                                                    source_id: sid.clone(),
                                                });
                                                cx.notify();
                                            }),
                                        ),
                                    )
                                })
                                .when_some(store_label, |row, label| {
                                    row.child(
                                        btn_compact(
                                            SharedString::from(format!("open-store-{}", record.id)),
                                            theme,
                                            label,
                                            Some(Icon::External),
                                            false,
                                        )
                                        .on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                this.send(Command::OpenStore(src));
                                                cx.notify();
                                            }),
                                        ),
                                    )
                                }),
                        )
                    }),
            );
        }
        copies_card
    }

    pub(super) fn render_profiles_card(
        &self,
        game: &Game,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let mut profiles_card = page_card(theme).gap(SPACE_2).child(
            div()
                .text_size(TEXT_LG)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text)
                .child("Launch profiles"),
        );
        for profile in &game.profiles {
            let gid_pref = game.id.clone();
            let pid_pref = profile.id.clone();
            let gid_launch = game.id.clone();
            let pid_launch = profile.id.clone();
            let ready = self.can_launch(game, profile);
            let state = self.data.launch_states.get(&profile.id).copied();

            profiles_card = profiles_card.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .p(SPACE_2)
                    .rounded(RADIUS_MD)
                    .bg(theme.extreme_bg)
                    .border_1()
                    .border_color(theme.border_subtle)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(SPACE_2)
                            .child(
                                btn_compact(
                                    SharedString::from(format!("prefer-prof-{}", profile.id)),
                                    theme,
                                    profile.label.clone(),
                                    None,
                                    profile.preferred,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.send(Command::Prefer {
                                            game: gid_pref.clone(),
                                            profile: pid_pref.clone(),
                                        });
                                        cx.notify();
                                    },
                                )),
                            )
                            .when(ready, |d| {
                                d.child(
                                    btn_icon(
                                        SharedString::from(format!("launch-prof-{}", profile.id)),
                                        theme,
                                        Icon::Play,
                                        28.0,
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            this.send(Command::Launch {
                                                game: gid_launch.clone(),
                                                profile: pid_launch.clone(),
                                            });
                                            cx.notify();
                                        },
                                    )),
                                )
                            }),
                    )
                    .when_some(state.filter(|s| *s != LaunchAvailability::Ready), |d, s| {
                        d.child(
                            div()
                                .text_size(px(11.5))
                                .text_color(theme.text_muted)
                                .child(s.label()),
                        )
                    }),
            );
        }
        profiles_card
    }

    pub(super) fn render_saves_card(
        &self,
        game: &Game,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let detected = self
            .save_backups
            .as_ref()
            .filter(|(id, _, _)| id == &game.id)
            .and_then(|(_, p, _)| p.clone());
        let snapshots = self
            .save_backups
            .as_ref()
            .filter(|(id, _, _)| id == &game.id)
            .map(|(_, _, s)| s.clone())
            .unwrap_or_default();

        let gid_backup = game.id.clone();
        let gtitle_backup = game.title.clone();
        let mut backups_card = page_card(theme)
            .gap(SPACE_2)
            .child(
                div()
                    .text_size(TEXT_LG)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child("Save game backups"),
            )
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(theme.text_muted)
                    .child(match &detected {
                        Some(path) => format!("Save directory: {}", path.display()),
                        None => "Save directory: Auto-detecting in common locations…".into(),
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(SPACE_2)
                    .child(
                        btn_standard("save-backup-now", theme, "Create backup now", None, false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let raw = this
                                    .custom_save_dir_input
                                    .read(cx)
                                    .text()
                                    .trim()
                                    .to_string();
                                let source_dir = (!raw.is_empty()).then(|| PathBuf::from(raw));
                                this.send(Command::CreateSaveBackup {
                                    game: gid_backup.clone(),
                                    title: gtitle_backup.clone(),
                                    source_dir,
                                });
                                cx.notify();
                            })),
                    )
                    .child(
                        btn_compact(
                            "save-custom-dir-toggle",
                            theme,
                            if self.custom_save_dir_editing {
                                "Hide custom folder"
                            } else {
                                "Custom folder…"
                            },
                            None,
                            self.custom_save_dir_editing,
                        )
                        .h(px(32.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.custom_save_dir_editing = !this.custom_save_dir_editing;
                            cx.notify();
                        })),
                    ),
            )
            .when(self.custom_save_dir_editing, |d| {
                d.child(self.custom_save_dir_input.clone())
            });

        if snapshots.is_empty() {
            backups_card = backups_card.child(
                div()
                    .text_size(px(12.5))
                    .text_color(theme.text_muted)
                    .child("No save backups yet for this game."),
            );
        } else {
            backups_card = backups_card.child(
                div()
                    .text_size(px(12.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child(format!("Saved snapshots ({})", snapshots.len())),
            );
            for (idx, snap) in snapshots.into_iter().enumerate() {
                let gid_restore = game.id.clone();
                let gid_delete = game.id.clone();
                let snap_restore = snap.clone();
                let snap_delete = snap.clone();

                backups_card = backups_card.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .flex_wrap()
                        .gap(SPACE_2)
                        .p(SPACE_2)
                        .rounded(RADIUS_SM)
                        .bg(theme.extreme_bg)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.text)
                                        .child(snap.id.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(theme.text_muted)
                                        .child(format!(
                                            "{} · {} files",
                                            snap.formatted_size(),
                                            snap.file_count
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .gap(SPACE_1)
                                .child(
                                    btn_compact(
                                        ("snap-restore", idx),
                                        theme,
                                        "Restore",
                                        None,
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            this.send(Command::RestoreSaveBackup {
                                                game: gid_restore.clone(),
                                                snapshot: snap_restore.clone(),
                                            });
                                            cx.notify();
                                        },
                                    )),
                                )
                                .child(
                                    btn_danger(("snap-delete", idx), theme, "Delete")
                                        .h(px(28.0))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.send(Command::DeleteSaveBackup {
                                                game: gid_delete.clone(),
                                                snapshot: snap_delete.clone(),
                                            });
                                            cx.notify();
                                        })),
                                ),
                        ),
                );
            }
        }

        backups_card
    }
}
