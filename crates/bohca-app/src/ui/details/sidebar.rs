use super::{install_supported, open_store_action};
use crate::{
    ui::{
        BohcaApp,
        assets::Icon,
        components::{
            accordion_header, btn_compact, btn_danger, btn_icon, btn_standard, pill, provider_mark,
            surface_card,
        },
        state::record_status,
        theme::{RADIUS_MD, RADIUS_SM, SPACE_1, SPACE_2, SPACE_4, TEXT_LG, TEXT_SM, ThemeTokens},
    },
    worker::Command,
};
use bohca_core::{Game, LaunchAvailability};
use bohca_metadata::GameMediaBundle;
use gpui::{Context, FontWeight, SharedString, div, prelude::*, px};
use std::path::PathBuf;

impl BohcaApp {
    pub(super) fn render_details_secondary(
        &self,
        game: &Game,
        media: Option<&GameMediaBundle>,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let mut col = div().flex().flex_col().w_full().gap(SPACE_4);

        // 1. Compact Segmented Personal Rating Bar
        let current_rating = game
            .metadata
            .get("user_rating")
            .and_then(|v| v.parse::<u8>().ok());
        let mut rating_bar = div()
            .flex()
            .flex_row()
            .w_full()
            .h(px(30.0))
            .rounded(RADIUS_MD)
            .overflow_hidden()
            .bg(theme.extreme_bg)
            .border_1()
            .border_color(theme.border_subtle);
        for score in 1u8..=10 {
            let selected = current_rating == Some(score);
            let filled = current_rating.is_some_and(|r| score <= r);
            let gid = game.id.clone();
            let hover_bg = theme.widget_hover_bg;
            rating_bar = rating_bar.child(
                div()
                    .id(("rate-score", score as usize))
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .h_full()
                    .when(score > 1, |d| {
                        d.border_l_1().border_color(theme.border_subtle)
                    })
                    .bg(if selected {
                        theme.accent
                    } else if filled {
                        theme.selection_bg
                    } else {
                        gpui::hsla(0.0, 0.0, 0.0, 0.0)
                    })
                    .text_size(TEXT_SM)
                    .font_weight(if selected {
                        FontWeight::BOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(if selected {
                        theme.accent_contrast
                    } else if filled {
                        theme.accent_text
                    } else {
                        theme.text_muted
                    })
                    .cursor_pointer()
                    .when(!selected, |d| d.hover(move |s| s.bg(hover_bg)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.send(Command::Rate {
                            game: gid.clone(),
                            score: Some(score),
                        });
                        cx.notify();
                    }))
                    .child(score.to_string()),
            );
        }
        let gid_clear_rate = game.id.clone();
        let rating_card = surface_card(theme)
            .gap(SPACE_2)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(SPACE_2)
                            .child(
                                div()
                                    .text_size(TEXT_LG)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text)
                                    .child("Personal rating"),
                            )
                            .when_some(current_rating, |d, r| {
                                d.child(pill(
                                    format!("{r}/10"),
                                    theme.accent_text,
                                    theme.selection_bg,
                                ))
                            }),
                    )
                    .when(current_rating.is_some(), |d| {
                        d.child(
                            btn_compact("rate-clear", theme, "Clear", None, false).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.send(Command::Rate {
                                        game: gid_clear_rate.clone(),
                                        score: None,
                                    });
                                    cx.notify();
                                }),
                            ),
                        )
                    }),
            )
            .child(rating_bar);
        col = col.child(rating_card);

        // 2. Game Facts & Features Card (deduplicated from hero playtime summary)
        let mut facts_card = surface_card(theme).gap(SPACE_2).child(
            accordion_header(
                "details-facts-acc",
                theme,
                "Game facts & features",
                self.facts_accordion_open,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.facts_accordion_open = !this.facts_accordion_open;
                cx.notify();
            })),
        );
        if self.facts_accordion_open {
            let merged_facts: [(&str, &str, Option<String>); 6] = [
                (
                    "release_date",
                    "Release date",
                    media.and_then(|m| m.release_date.clone()),
                ),
                (
                    "genres",
                    "Genres",
                    media
                        .filter(|m| !m.genres.is_empty())
                        .map(|m| m.genres.join(", ")),
                ),
                (
                    "developers",
                    "Developers",
                    media
                        .filter(|m| !m.developers.is_empty())
                        .map(|m| m.developers.join(", ")),
                ),
                (
                    "publishers",
                    "Publishers",
                    media
                        .filter(|m| !m.publishers.is_empty())
                        .map(|m| m.publishers.join(", ")),
                ),
                (
                    "platforms",
                    "Platforms",
                    media
                        .filter(|m| !m.platforms.is_empty())
                        .map(|m| m.platforms.join(", ")),
                ),
                (
                    "rating",
                    "Critic score",
                    media
                        .and_then(|m| m.metacritic_score)
                        .map(|s| format!("{s} / 100")),
                ),
            ];

            for (key, label, fallback) in merged_facts {
                let val_opt = game
                    .metadata
                    .get(key)
                    .filter(|v| !v.trim().is_empty())
                    .cloned()
                    .or(fallback);
                if let Some(val) = val_opt {
                    let locked = game.metadata_locked.iter().any(|k| k == key);
                    facts_card = facts_card.child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(SPACE_2)
                            .py(px(3.0))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(theme.text_muted)
                                    .flex_shrink_0()
                                    .child(label),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(SPACE_1)
                                    .min_w_0()
                                    .when(locked, |d| {
                                        d.child(pill(
                                            "Locked",
                                            theme.accent_text,
                                            theme.selection_bg,
                                        ))
                                    })
                                    .child(
                                        div().text_size(px(12.5)).text_color(theme.text).child(val),
                                    ),
                            ),
                    );
                }
            }

            if let Some(website) = media.and_then(|m| m.website.clone()) {
                facts_card = facts_card.child(
                    div().pt(SPACE_1).child(
                        btn_compact(
                            "details-official-site",
                            theme,
                            "Official website",
                            Some(Icon::External),
                            false,
                        )
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.open_url(&website);
                        })),
                    ),
                );
            }

            if let Some(cats) = media.map(|m| &m.categories).filter(|c| !c.is_empty()) {
                let mut chips = div().flex().flex_row().flex_wrap().gap(SPACE_1).pt(SPACE_1);
                for cat in cats.iter().take(10) {
                    chips = chips.child(pill(cat.clone(), theme.text_muted, theme.extreme_bg));
                }
                facts_card = facts_card.child(chips);
            }
        }
        col = col.child(facts_card);

        // 3. Store Copies Card
        let mut copies_card = surface_card(theme).gap(SPACE_2).child(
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
        col = col.child(copies_card);

        // 4. Launch Profiles Card
        if !game.profiles.is_empty() {
            let mut profiles_card = surface_card(theme).gap(SPACE_2).child(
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
                                            SharedString::from(format!(
                                                "launch-prof-{}",
                                                profile.id
                                            )),
                                            theme,
                                            Icon::Play,
                                            28.0,
                                            false,
                                        )
                                        .on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                this.send(Command::Launch {
                                                    game: gid_launch.clone(),
                                                    profile: pid_launch.clone(),
                                                });
                                                cx.notify();
                                            }),
                                        ),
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
            col = col.child(profiles_card);
        }

        // 5. Save Game Backups Card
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
        let mut backups_card = surface_card(theme)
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

        col.child(backups_card)
    }
}
