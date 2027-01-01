//! Pill tabs under the game header and the content behind each of them.

use super::{install_supported, open_store_action, page_card};
use crate::ui::reach::Reach;
use crate::{
    ui::{
        BohcaApp,
        assets::Icon,
        components::{
            btn_compact, btn_danger, btn_icon, btn_standard, icon_svg, provider_mark, section_title,
        },
        news::news_of,
        state::{format_relative_time, record_status},
        theme::{
            RADIUS_MD, RADIUS_SM, SPACE_1, SPACE_2, SPACE_3, SPACE_4, TEXT_BASE, TEXT_LG, TEXT_SM,
            ThemeTokens,
        },
    },
    worker::{
        Command,
        saves::{SavesView, Work},
    },
};
use bohca_core::{Game, LaunchAvailability, edits::Edit};
use bohca_core::{i18n::text, t};
use bohca_metadata::GameMediaBundle;
use bohca_platform_windows::{FoundBy, format_size};
use gpui::{Context, FontWeight, Role, SharedString, div, prelude::*, px};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::ui) enum DetailTab {
    #[default]
    Overview,
    Requirements,
    Launch,
    Saves,
    Mods,
    Achievements,
    Gallery,
    News,
}

impl DetailTab {
    /// Each tab with the name of its text.
    const ALL: [(Self, &'static str, Icon); 8] = [
        (Self::Overview, "tabs.overview", Icon::Grid),
        (Self::News, "news.news", Icon::News),
        (
            Self::Achievements,
            "achievements.achievements",
            Icon::Trophy,
        ),
        (Self::Gallery, "gallery.gallery", Icon::Picture),
        (Self::Launch, "tabs.install_launch", Icon::Filter),
        (Self::Mods, "mods.mods", Icon::Mods),
        (Self::Saves, "common.saves", Icon::Save),
        (Self::Requirements, "tabs.requirements", Icon::Requirements),
    ];
}

/// Whether there is anything to see on a tab.
pub(super) fn has_tab(
    tab: DetailTab,
    game: &Game,
    media: Option<&GameMediaBundle>,
    captures: usize,
    has_mods: bool,
) -> bool {
    match tab {
        DetailTab::Requirements => media
            .is_some_and(|m| m.pc_min_requirements.is_some() || m.pc_rec_requirements.is_some()),
        DetailTab::Achievements => game.achievements.is_some(),
        DetailTab::Gallery => captures > 0,
        DetailTab::News => news_of(game, media).is_some(),
        DetailTab::Mods => has_mods,
        DetailTab::Overview | DetailTab::Launch | DetailTab::Saves => true,
    }
}

impl BohcaApp {
    pub(super) fn save_snapshot_count(&self, game: &Game) -> usize {
        self.saves_of(game).map_or(0, |view| view.backups.len())
    }

    fn saves_of(&self, game: &Game) -> Option<&SavesView> {
        let (id, view) = self.saves.as_ref()?;
        (id == &game.id).then_some(view)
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
        let captures = self.capture_count(&game.id);
        let mods = self.mods.count();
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
            let label = text(label);
            if !has_tab(tab, game, media, captures, self.mods.fits(game)) {
                continue;
            }
            let selected = tab == active;
            let fg = if selected {
                theme.accent_text
            } else {
                theme.text_muted
            };
            let hover_fg = theme.text;
            let label: SharedString = match (tab, game.achievements) {
                (DetailTab::Saves, _) if saves > 0 => format!("{label} · {saves}").into(),
                (DetailTab::Mods, _) if mods > 0 => format!("{label} · {mods}").into(),
                (DetailTab::Gallery, _) => format!("{label} · {captures}").into(),
                (DetailTab::Achievements, Some(done)) => {
                    format!("{label} · {}/{}", done.unlocked, done.total).into()
                }
                _ => label.into(),
            };
            bar = bar.child(
                div()
                    .id(("detail-tab", tab as usize))
                    .reach(Role::Tab, label.clone())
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
            .child(section_title(theme, t!("tabs.about_this_game")));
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
                            .child(t!("tabs.a_description_will_appear_when")),
                    )
                    .child(
                        div().flex().child(
                            btn_standard(
                                "details-find-info",
                                theme,
                                t!("tabs.find_game_information"),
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
                                t!("tabs.show_less")
                            } else {
                                t!("tabs.show_full_description")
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
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(SPACE_1)
                    .child(
                        div()
                            .text_size(TEXT_SM)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(t!("tabs.minimum")),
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
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(SPACE_1)
                    .child(
                        div()
                            .text_size(TEXT_SM)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.accent_text)
                            .child(t!("tabs.recommended")),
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
            .child(section_title(theme, t!("tabs.system_requirements")))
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
                .child(t!("tabs.store_copies")),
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
                                .named(t!("reach.copy_details"))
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
                    .children(self.render_care(src, &src_id, theme, cx))
                    .when(can_install || store_label.is_some(), |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap(SPACE_1)
                                .when(can_install, |row| {
                                    let (game_id, sid) = (game.id.clone(), src_id.clone());
                                    row.child(
                                        btn_compact(
                                            SharedString::from(format!(
                                                "install-copy-{}",
                                                record.id
                                            )),
                                            theme,
                                            Self::install_label(src),
                                            Some(Icon::Download),
                                            false,
                                        )
                                        .on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                this.install(&game_id, src, sid.clone(), cx);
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
                .child(t!("tabs.launch_profiles")),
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
                                        let prefer = Edit::Prefer(Some(pid_pref.clone()));
                                        this.edit_game(&gid_pref, prefer, cx);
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
                                    .named(t!("common.play"))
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
        let view = self.saves_of(game);
        let snapshots = view.map(|v| v.backups.clone()).unwrap_or_default();
        let mut elsewhere = Vec::new();
        for (index, saves) in view.into_iter().flat_map(|v| &v.elsewhere).enumerate() {
            let id = ("saves-elsewhere", index);
            elsewhere.push(self.render_saves_elsewhere(id, saves, game, theme, cx));
        }
        let target = Box::new(game.clone());
        let mut backups_card = page_card(theme)
            .gap(SPACE_2)
            .child(
                div()
                    .text_size(TEXT_LG)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child(t!("common.save_backups")),
            )
            .child(render_found_saves(view, theme))
            .children(elsewhere)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(SPACE_2)
                    .child(
                        btn_standard(
                            "save-backup-now",
                            theme,
                            t!("tabs.back_up_now"),
                            None,
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let raw = this
                                .custom_save_dir_input
                                .read(cx)
                                .text()
                                .trim()
                                .to_string();
                            let folder = (this.custom_save_dir_editing && !raw.is_empty())
                                .then(|| PathBuf::from(raw));
                            this.send(Command::Saves {
                                game: target.clone(),
                                work: Work::Back { folder },
                            });
                            cx.notify();
                        })),
                    )
                    .child(
                        btn_standard(
                            "save-custom-dir-toggle",
                            theme,
                            if self.custom_save_dir_editing {
                                t!("tabs.hide_custom_folder")
                            } else {
                                t!("tabs.custom_folder")
                            },
                            None,
                            self.custom_save_dir_editing,
                        )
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
                    .child(t!("tabs.no_backups_yet")),
            );
        } else {
            backups_card = backups_card.child(
                div()
                    .text_size(px(12.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child(t!("tabs.backups", count = snapshots.len())),
            );
            for (idx, snap) in snapshots.into_iter().enumerate() {
                let (for_restore, for_delete) = (Box::new(game.clone()), Box::new(game.clone()));
                let snap_restore = Box::new(snap.clone());
                let snap_delete = Box::new(snap.clone());
                let armed = self.save_delete_armed.as_ref() == Some(&snap.id);
                let mut detail = t!(
                    "tabs.files_files_size",
                    files = snap.file_count,
                    size = snap.formatted_size()
                );
                if snap.registry_entries > 0 {
                    detail.push_str(&t!(
                        "tabs.registry_entries_backed",
                        entries = snap.registry_entries
                    ));
                }
                if snap.automatic {
                    detail.push_str(t!("tabs.made_automatically"));
                }
                if snap.before_restore {
                    detail.push_str(t!("tabs.made_before_a_restore"));
                }
                if let Some(pc) = &snap.from {
                    detail.push_str(&t!("tabs.from_another_pc", pc = pc));
                }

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
                                        .child(format_relative_time(snap.timestamp)),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(theme.text_muted)
                                        .child(detail),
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
                                        t!("tabs.restore"),
                                        None,
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            this.send(Command::Saves {
                                                game: for_restore.clone(),
                                                work: Work::Restore(snap_restore.clone()),
                                            });
                                            cx.notify();
                                        },
                                    )),
                                )
                                .child(
                                    btn_danger(
                                        ("snap-delete", idx),
                                        theme,
                                        if armed {
                                            t!("tabs.delete_for_good")
                                        } else {
                                            t!("tabs.delete")
                                        },
                                    )
                                    .h(px(28.0))
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            if this.save_delete_armed.as_ref()
                                                == Some(&snap_delete.id)
                                            {
                                                this.save_delete_armed = None;
                                                this.send(Command::Saves {
                                                    game: for_delete.clone(),
                                                    work: Work::Delete(snap_delete.clone()),
                                                });
                                            } else {
                                                this.save_delete_armed =
                                                    Some(snap_delete.id.clone());
                                            }
                                            cx.notify();
                                        },
                                    )),
                                ),
                        ),
                );
            }
        }

        backups_card
    }
}

/// Where the saves are, how sure that is, and what is not covered.
fn render_found_saves(view: Option<&SavesView>, theme: &ThemeTokens) -> gpui::Div {
    let line = |text: String| {
        div()
            .text_size(px(12.5))
            .text_color(theme.text_muted)
            .child(text)
    };
    let list = div().flex().flex_col().gap(SPACE_1);
    let Some(view) = view else {
        return list.child(line(t!("tabs.looking_for_saves").into()));
    };
    let found = &view.found;
    let amount = t!(
        "tabs.files_files_bytes",
        files = found.files,
        bytes = format_size(found.bytes)
    );
    let summary = match found.by {
        FoundBy::KnownLocation | FoundBy::FolderName if found.files == 0 => {
            t!("tabs.the_save_folder_exists_but_it").into()
        }
        FoundBy::KnownLocation => t!("tabs.found_in_the_known_save_location", amount = amount),
        FoundBy::Chosen => t!("tabs.from_the_folder_you_chose", amount = amount),
        FoundBy::FolderName => {
            t!("tabs.found_only_by_folder_name_so", amount = amount)
        }
        FoundBy::Nothing if found.registry => t!("tabs.no_save_files_found_on_this").into(),
        FoundBy::Nothing => t!("tabs.no_saves_found_on_this_pc").into(),
    };
    list.child(line(summary).text_color(theme.text))
        .children(found.places.iter().map(|place| {
            line(match place.only.as_slice() {
                [] => place.folder.display().to_string(),
                [name] => place.folder.join(name).display().to_string(),
                names => t!(
                    "tabs.folder_files_files",
                    folder = place.folder.display(),
                    files = names.len()
                ),
            })
        }))
        .when(!found.registry_keys.is_empty(), |d| {
            d.child(line(t!("tabs.registry_saves_included").into()))
                .children(found.registry_keys.iter().map(|key| line(key.clone())))
        })
        .when(found.registry && found.registry_keys.is_empty(), |d| {
            d.child(line(t!("tabs.this_game_also_keeps_saves_in").into()))
        })
        .when(!view.has_list, |d| {
            d.child(line(t!("tabs.the_list_of_known_save_locations").into()))
        })
        .when(found.by == FoundBy::KnownLocation, |d| {
            d.child(line(t!("tabs.save_locations_from_pcgamingwiki").into()).text_size(px(11.5)))
        })
}
