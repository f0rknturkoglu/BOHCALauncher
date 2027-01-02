use crate::ui::names::{field_name, job_message, provider_name, state_name};
use crate::ui::reach::Reach;
use crate::{
    ui::{
        BohcaApp,
        assets::Icon,
        cards::format_playtime,
        components::{
            btn_compact, btn_danger, btn_primary_md, btn_standard, checkbox, modal_backdrop, pill,
            provider_mark, surface_elevated,
        },
        state::{ManualForm, unix_now},
        theme::{RADIUS_MD, RADIUS_SM, SPACE_1, SPACE_2, SPACE_3, ThemeTokens},
    },
    worker::Command,
};
use bohca_core::edits::{Edit, FINISHED_ON};
use bohca_core::goal::{read_day, write_day};
use bohca_core::t;
use bohca_core::{
    ArtworkCandidate, ArtworkKind, CompletionStyle, CompletionTime, Game, LaunchTarget,
    METADATA_FIELDS, variables_of,
};
use gpui::{
    ClipboardItem, Context, FontWeight, MouseButton, ObjectFit, RenderImage, Role, SharedString,
    div, img, prelude::*, px,
};
use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

fn format_launch_target(target: &LaunchTarget) -> String {
    match target {
        LaunchTarget::Executable {
            path,
            working_dir,
            args,
            env,
        } => {
            let mut parts = vec![t!("modals.executable", path = path.display())];
            if let Some(dir) = working_dir {
                parts.push(t!("modals.launch_folder", folder = dir.display()));
            }
            if !args.is_empty() {
                parts.push(t!("modals.launch_arguments", arguments = args.join(" ")));
            }
            if !env.is_empty() {
                let env: Vec<_> = (env.iter()).map(|(n, v)| format!("{n}={v}")).collect();
                parts.push(t!("modals.variables", variables = env.join(" ")));
            }
            parts.join(" · ")
        }
        LaunchTarget::Steam { app_id } => format!("Steam · App {app_id}"),
        LaunchTarget::Epic { app_name } => format!("Epic Games · {app_name}"),
        LaunchTarget::WindowsApp { aumid } => format!("Xbox / Microsoft Store · {aumid}"),
        LaunchTarget::Ubisoft { game_id } => format!("Ubisoft Connect · {game_id}"),
        LaunchTarget::BattleNet { product } => format!("Battle.net · {product}"),
        LaunchTarget::Ea { content_id } => format!("EA App · {content_id}"),
        LaunchTarget::Rockstar { title_id } => format!("Rockstar Games · {title_id}"),
        LaunchTarget::Amazon { product_id } => format!("Amazon Games · {product_id}"),
        LaunchTarget::Emulated { emulator, file, .. } => {
            format!("{} · {}", emulator.name(), file.display())
        }
    }
}

/// Every field about a game except the own rating, which has its own place.
fn metadata_edits(value: impl Fn(&str) -> Option<String>) -> Vec<Edit> {
    (METADATA_FIELDS.into_iter())
        .filter(|field| *field != "user_rating")
        .map(|field| Edit::Field {
            field: field.into(),
            value: value(field),
        })
        .collect()
}

impl BohcaApp {
    /// The day that was typed in the edit dialog, or nothing if it is none. Says so then.
    fn typed_finished_on(&mut self, cx: &mut Context<Self>) -> Option<Edit> {
        let typed = self.edit_finished_input.read(cx).text().trim().to_owned();
        let day = read_day(&typed).map(write_day);
        if day.is_none() && !typed.is_empty() {
            self.show_toast(t!("goal.not_a_date").to_owned(), None, cx);
            return None;
        }
        Some(Edit::Field {
            field: FINISHED_ON.into(),
            value: day,
        })
    }

    fn preview_image(&mut self, choice: &ArtworkCandidate) -> Option<Arc<RenderImage>> {
        let key = PathBuf::from(format!("sgdb-preview-{}", choice.id));
        if let Some(image) = self.images.get_cached(&key) {
            return Some(image);
        }
        if self.images.pending.len() < 24
            && !self.images.pending.contains(&key)
            && !self.images.failed.contains(&key)
        {
            let url = if choice.thumbnail.is_empty() {
                choice.url.clone()
            } else {
                choice.thumbnail.clone()
            };
            if self
                .worker
                .sender
                .try_send(Command::Preview {
                    key: key.clone(),
                    url,
                })
                .is_ok()
            {
                self.images.pending.insert(key);
            }
        }
        None
    }

    /// Estimates the person confirmed. Hours they entered or imported stay.
    fn use_estimates(&mut self, id: &str, times: &[CompletionTime], cx: &mut Context<Self>) {
        let kept: Vec<CompletionStyle> = (self.data.games.iter())
            .filter(|game| game.id == id)
            .flat_map(|game| &game.completion_times)
            .filter(|time| time.source != "hltb")
            .map(|time| time.style)
            .collect();
        let edits = (times.iter())
            .filter(|time| !kept.contains(&time.style))
            .map(|time| Edit::Completion {
                style: time.style,
                time: Some(CompletionTime {
                    confidence: "confirmed".into(),
                    updated_at: unix_now(),
                    ..time.clone()
                }),
            })
            .collect();
        self.hltb_dialog = None;
        self.edit_together(id, edits, cx);
    }

    pub(super) fn render_edit_game_modal(
        &mut self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Stateful<gpui::Div>> {
        if !self.details_edit_open {
            return None;
        }
        let game_id = self.selected.clone()?;
        let game = self.data.games.iter().find(|g| g.id == game_id)?.clone();

        let mut tabs_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(SPACE_1)
            .pb(SPACE_2)
            .border_b_1()
            .border_color(theme.border_subtle);
        for (idx, label) in [
            t!("common.general"),
            t!("modals.artwork_meta"),
            t!("modals.launch"),
            t!("modals.copies_merge"),
        ]
        .into_iter()
        .enumerate()
        {
            tabs_row = tabs_row.child(
                btn_compact(
                    SharedString::from(format!("edit-tab-{idx}")),
                    theme,
                    label,
                    None,
                    self.edit_tab == idx,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit_tab = idx;
                    cx.notify();
                })),
            );
        }

        let tab_content = match self.edit_tab {
            1 => self.render_edit_artwork_tab(&game, theme, cx),
            2 => self.render_edit_launch_tab(&game, theme, cx),
            3 => self.render_edit_copies_tab(&game, theme, cx),
            _ => self.render_edit_general_tab(&game, theme, cx),
        };

        let body = div()
            .id("edit-game-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap(SPACE_3)
            .pr(SPACE_1)
            .child(tab_content);

        let card = surface_elevated(theme)
            .w(px(740.0))
            .max_w_full()
            .h(px(640.0))
            .max_h(px(680.0))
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
                            .text_size(px(17.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.text)
                            .child(t!("modals.edit_title", title = game.title)),
                    )
                    .child(
                        btn_compact("edit-game-close", theme, t!("common.close"), None, false)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.details_edit_open = false;
                                cx.notify();
                            })),
                    ),
            )
            .child(tabs_row)
            .child(body);

        Some(
            modal_backdrop("edit-game-modal")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.details_edit_open = false;
                        cx.notify();
                    }),
                )
                .child(card),
        )
    }

    fn render_edit_general_tab(
        &self,
        game: &Game,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let current_rating: u8 = game
            .metadata
            .get("user_rating")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        let mut rating_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(2.0));
        for score in 1u8..=10 {
            let gid = game.id.clone();
            rating_row = rating_row.child(
                btn_compact(
                    SharedString::from(format!("edit-rate-{score}")),
                    theme,
                    format!("{score}"),
                    None,
                    current_rating == score,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit_game(&gid, Edit::Rating(Some(score)), cx);
                    cx.notify();
                })),
            );
        }
        if current_rating > 0 {
            let gid = game.id.clone();
            rating_row = rating_row.child(
                btn_compact("edit-rate-clear", theme, t!("modals.clear"), None, false).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.edit_game(&gid, Edit::Rating(None), cx);
                        cx.notify();
                    }),
                ),
            );
        }

        let gid_unlock_title = game.id.clone();
        let gid_save_tags = game.id.clone();
        let gid_save_finished = game.id.clone();
        let gid_save_all = game.id.clone();

        div()
            .flex()
            .flex_col()
            .gap(SPACE_3)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(SPACE_2)
                    .p(SPACE_3)
                    .rounded(RADIUS_MD)
                    .bg(theme.faint_bg)
                    .border_1()
                    .border_color(theme.border_subtle)
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(t!("modals.identity_details")),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(theme.text_muted)
                            .child(t!("modals.title_override")),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(SPACE_2)
                            .child(div().flex_1().child(self.edit_title_input.clone()))
                            .when(game.title_locked, |d| {
                                d.child(
                                    btn_compact(
                                        "edit-unlock-title",
                                        theme,
                                        t!("modals.unlock_title"),
                                        None,
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            let title = Edit::Field {
                                                field: "title".into(),
                                                value: None,
                                            };
                                            this.edit_game(&gid_unlock_title, title, cx);
                                        },
                                    )),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(theme.text_muted)
                            .child(t!("common.tags_comma_separated")),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(SPACE_2)
                            .child(div().flex_1().child(self.edit_tags_input.clone()))
                            .child(
                                btn_compact(
                                    "edit-save-tags",
                                    theme,
                                    t!("modals.save_tags_only"),
                                    None,
                                    false,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        let tags = this
                                            .edit_tags_input
                                            .read(cx)
                                            .text()
                                            .split(',')
                                            .map(str::trim)
                                            .filter(|t| !t.is_empty())
                                            .map(str::to_owned)
                                            .collect();
                                        this.edit_game(&gid_save_tags, Edit::Tags(tags), cx);
                                    },
                                )),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(theme.text_muted)
                            .child(t!("modals.description_override")),
                    )
                    .child(self.edit_description_input.clone())
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(theme.text_muted)
                            .child(t!("goal.finished_on")),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(SPACE_2)
                            .child(div().w(px(260.0)).child(self.edit_finished_input.clone()))
                            .child(
                                btn_compact(
                                    "edit-save-finished",
                                    theme,
                                    t!("goal.save_day"),
                                    None,
                                    false,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        if let Some(edit) = this.typed_finished_on(cx) {
                                            this.edit_game(&gid_save_finished, edit, cx);
                                        }
                                    },
                                )),
                            ),
                    )
                    .child(
                        div().flex().flex_row().pt(SPACE_1).child(
                            btn_primary_md(
                                "edit-save-all",
                                theme,
                                t!("modals.save_lock_fields"),
                                None,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    let title = this.edit_title_input.read(cx).text().to_owned();
                                    let description =
                                        this.edit_description_input.read(cx).text().to_owned();
                                    let tags = this
                                        .edit_tags_input
                                        .read(cx)
                                        .text()
                                        .split(',')
                                        .map(str::trim)
                                        .filter(|s| !s.is_empty())
                                        .map(str::to_owned)
                                        .collect();
                                    let field = |field: &str, value| Edit::Field {
                                        field: field.into(),
                                        value: Some(value),
                                    };
                                    let Some(finished) = this.typed_finished_on(cx) else {
                                        return;
                                    };
                                    let edits = vec![
                                        field("title", title),
                                        field("description", description),
                                        Edit::Tags(tags),
                                        finished,
                                    ];
                                    this.edit_together(&gid_save_all, edits, cx);
                                },
                            )),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(SPACE_2)
                    .p(SPACE_3)
                    .rounded(RADIUS_MD)
                    .bg(theme.faint_bg)
                    .border_1()
                    .border_color(theme.border_subtle)
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(t!("modals.personal_rating")),
                    )
                    .child(rating_row),
            )
    }

    fn render_edit_artwork_tab(
        &mut self,
        game: &Game,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let current_asset = game
            .assets
            .iter()
            .find(|a| a.kind == self.asset_kind)
            .cloned();
        let asset_preview = current_asset.as_ref().and_then(|asset| {
            self.images
                .get_or_request(Some(&asset.thumbnail), &self.worker.thumbnails, 0)
        });

        let mut kind_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(SPACE_1);
        for kind in ArtworkKind::ALL {
            kind_row = kind_row.child(
                btn_compact(
                    SharedString::from(format!("edit-art-kind-{}", kind.key())),
                    theme,
                    kind.label(),
                    None,
                    self.asset_kind == kind,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.asset_kind = kind;
                    cx.notify();
                })),
            );
        }

        let mut quick_upload_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(SPACE_1);
        for (idx, (kind, label)) in [
            (ArtworkKind::Grid, t!("modals.cover")),
            (ArtworkKind::Hero, t!("modals.background")),
            (ArtworkKind::Logo, t!("modals.logo")),
            (ArtworkKind::Icon, t!("modals.icon")),
        ]
        .into_iter()
        .enumerate()
        {
            let gid_up = game.id.clone();
            quick_upload_row = quick_upload_row.child(
                btn_compact(
                    SharedString::from(format!("edit-upload-quick-{idx}")),
                    theme,
                    t!("modals.upload_label", label = label),
                    None,
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.asset_kind = kind;
                    this.send(Command::UploadArtwork {
                        game: gid_up.clone(),
                        kind,
                    });
                    cx.notify();
                })),
            );
        }

        let current_kind = self.asset_kind;
        let gid_art = game.id.clone();
        let gid_unlock_art = game.id.clone();
        let gid_upload = game.id.clone();
        let gid_choose = game.id.clone();
        let gid_queue = game.id.clone();
        let gid_restore = game.id.clone();
        let gid_igdb = game.id.clone();
        let gid_meta_clr = game.id.clone();
        let gid_cancel = game.id.clone();
        let gid_resume = game.id.clone();
        let game_for_meta = game.clone();

        let mut art_sec = div()
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .p(SPACE_3)
            .rounded(RADIUS_MD)
            .bg(theme.faint_bg)
            .border_1()
            .border_color(theme.border_subtle)
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child(t!("modals.metadata_artwork")),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(SPACE_2)
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(theme.text_muted)
                            .child(t!("modals.artwork_kind")),
                    )
                    .child(kind_row),
            )
            .child(quick_upload_row);

        if let Some(asset) = &current_asset {
            if asset.locked {
                art_sec = art_sec.child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(SPACE_2)
                        .child(pill(
                            t!("modals.user_selected_artwork_locked"),
                            theme.accent,
                            theme.selection_bg,
                        ))
                        .child(
                            btn_compact(
                                "edit-unlock-art",
                                theme,
                                t!("modals.allow_automatic_artwork_updates"),
                                None,
                                false,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    let unlock = Edit::UnlockArtwork(current_kind);
                                    this.edit_game(&gid_unlock_art, unlock, cx);
                                },
                            )),
                        ),
                );
            }
            if let Some(render_img) = asset_preview {
                art_sec = art_sec.child(
                    div()
                        .w(px(240.0))
                        .h(px(150.0))
                        .rounded(RADIUS_SM)
                        .overflow_hidden()
                        .bg(theme.extreme_bg)
                        .child(img(render_img).size_full().object_fit(ObjectFit::Contain)),
                );
            }
        } else {
            art_sec = art_sec.child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme.text_muted)
                    .child(t!(
                        "modals.no_artwork_cached_yet",
                        key = self.asset_kind.label()
                    )),
            );
        }

        art_sec = art_sec
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(SPACE_2)
                    .child(
                        btn_compact(
                            "edit-art-upload",
                            theme,
                            t!("modals.upload_local_image"),
                            None,
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.send(Command::UploadArtwork {
                                game: gid_upload.clone(),
                                kind: current_kind,
                            });
                            cx.notify();
                        })),
                    )
                    .child(
                        btn_compact(
                            "edit-art-choose",
                            theme,
                            t!("modals.choose_artwork"),
                            None,
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.send(Command::Search {
                                game: gid_choose.clone(),
                                provider: "steamgriddb".into(),
                                kind: current_kind,
                            });
                            cx.notify();
                        })),
                    )
                    .child(
                        btn_compact(
                            "edit-art-queue",
                            theme,
                            t!("modals.queue_artwork"),
                            None,
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.send(Command::Enqueue {
                                game: gid_queue.clone(),
                                provider: "steamgriddb".into(),
                                kind: current_kind,
                            });
                            cx.notify();
                        })),
                    )
                    .child(
                        btn_compact(
                            "edit-art-restore",
                            theme,
                            t!("modals.restore_provider_artwork"),
                            None,
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.edit_game(&gid_restore, Edit::UnlockArtwork(current_kind), cx);
                            this.send(Command::Enqueue {
                                game: gid_art.clone(),
                                provider: "steamgriddb".into(),
                                kind: current_kind,
                            });
                            cx.notify();
                        })),
                    )
                    .child(
                        btn_compact(
                            "edit-match-igdb",
                            theme,
                            t!("modals.match_igdb"),
                            None,
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.send(Command::Search {
                                game: gid_igdb.clone(),
                                provider: "igdb".into(),
                                kind: ArtworkKind::Grid,
                            });
                            cx.notify();
                        })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(SPACE_2)
                    .child(
                        btn_compact(
                            "edit-structured-meta",
                            theme,
                            t!("modals.edit_structured_metadata"),
                            None,
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_metadata_editor(&game_for_meta, cx);
                        })),
                    )
                    .when(!game.metadata_locked.is_empty(), |d| {
                        d.child(
                            btn_compact(
                                "edit-meta-provider",
                                theme,
                                t!("modals.use_provider_fields"),
                                None,
                                false,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    let edits = metadata_edits(|_| None);
                                    this.edit_together(&gid_meta_clr, edits, cx);
                                },
                            )),
                        )
                    })
                    .child(
                        btn_compact(
                            "edit-cancel-jobs",
                            theme,
                            t!("modals.cancel_this_games_tasks"),
                            None,
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.send(Command::CancelGame(gid_cancel.clone()));
                            cx.notify();
                        })),
                    )
                    .child(
                        btn_compact(
                            "edit-resume-jobs",
                            theme,
                            t!("modals.resume_cancelled_tasks"),
                            None,
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.send(Command::ResumeJobs(Some(gid_resume.clone())));
                            cx.notify();
                        })),
                    ),
            );

        let mut hltb_tiles = div().flex().flex_row().flex_wrap().gap(SPACE_2);
        for style in CompletionStyle::ALL {
            let maybe_time = game.completion_times.iter().find(|t| t.style == style);
            let gid_clear = game.id.clone();
            let gid_set = game.id.clone();
            hltb_tiles = hltb_tiles.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .w(px(148.0))
                    .p(SPACE_2)
                    .rounded(RADIUS_SM)
                    .bg(theme.extreme_bg)
                    .border_1()
                    .border_color(theme.border_subtle)
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(theme.text_muted)
                            .child(style.label()),
                    )
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if maybe_time.is_some() {
                                theme.accent
                            } else {
                                theme.text_muted
                            })
                            .child(match maybe_time {
                                Some(t) => {
                                    t!(
                                        "common.hours_h",
                                        hours = bohca_core::i18n::decimal(t.hours(), 1)
                                    )
                                }
                                None => "—".to_owned(),
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(SPACE_1)
                            .child(
                                btn_compact(
                                    SharedString::from(format!("edit-hltb-set-{}", style.label())),
                                    theme,
                                    t!("modals.set"),
                                    None,
                                    false,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.open_completion_edit(gid_set.clone(), style, cx);
                                    },
                                )),
                            )
                            .when(maybe_time.is_some(), |d| {
                                d.child(
                                    btn_compact(
                                        SharedString::from(format!(
                                            "edit-hltb-clr-{}",
                                            style.label()
                                        )),
                                        theme,
                                        t!("modals.clear"),
                                        None,
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            let clear = Edit::Completion { style, time: None };
                                            this.edit_game(&gid_clear, clear, cx);
                                        },
                                    )),
                                )
                            }),
                    ),
            );
        }
        let gid_hltb_now = game.id.clone();
        let gid_hltb_search = game.id.clone();
        let gtitle_hltb = game.title.clone();
        let hltb_sec = div()
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .p(SPACE_3)
            .rounded(RADIUS_MD)
            .bg(theme.faint_bg)
            .border_1()
            .border_color(theme.border_subtle)
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child(t!("modals.howlongtobeat_completion_estimates")),
            )
            .child(hltb_tiles)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(SPACE_2)
                    .child(
                        btn_compact(
                            "edit-hltb-check",
                            theme,
                            t!("common.check_now"),
                            None,
                            false,
                        )
                        .when(self.settings.offline, |b| b.opacity(0.5))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.settings.offline {
                                this.send(Command::QueueMissing {
                                    games: vec![gid_hltb_now.clone()],
                                    kinds: vec![],
                                    information: false,
                                    hltb: true,
                                });
                                cx.notify();
                            }
                        })),
                    )
                    .child(
                        btn_compact(
                            "edit-hltb-match",
                            theme,
                            t!("modals.change_match"),
                            None,
                            false,
                        )
                        .when(self.settings.offline, |b| b.opacity(0.5))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.settings.offline {
                                this.open_hltb_dialog(
                                    gid_hltb_search.clone(),
                                    gtitle_hltb.clone(),
                                    cx,
                                );
                            }
                        })),
                    ),
            );

        let music_file = self.settings.game_music.get(&game.id).cloned();
        let music_name = music_file
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| t!("modals.no_game_music").to_owned());
        let gid_music = game.id.clone();
        let gid_music_clear = game.id.clone();
        let music_sec = div()
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .p(SPACE_3)
            .rounded(RADIUS_MD)
            .bg(theme.faint_bg)
            .border_1()
            .border_color(theme.border_subtle)
            .child(
                div()
                    .text_size(px(13.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child(t!("modals.couch_music")),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(SPACE_2)
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.5))
                            .text_color(theme.text_muted)
                            .child(music_name),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(SPACE_2)
                            .child(
                                btn_compact(
                                    "edit-music-pick",
                                    theme,
                                    t!("modals.choose_audio"),
                                    Some(Icon::Volume),
                                    false,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.send(Command::PickGameMusic(gid_music.clone()));
                                        cx.notify();
                                    },
                                )),
                            )
                            .when(music_file.is_some(), |d| {
                                d.child(
                                    btn_compact(
                                        "edit-music-remove",
                                        theme,
                                        t!("modals.remove_audio"),
                                        None,
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            this.settings.game_music.remove(&gid_music_clear);
                                            this.send(Command::Settings(Box::new(
                                                this.settings.clone(),
                                            )));
                                            cx.notify();
                                        },
                                    )),
                                )
                            }),
                    ),
            );

        div()
            .flex()
            .flex_col()
            .gap(SPACE_3)
            .child(art_sec)
            .child(music_sec)
            .child(hltb_sec)
    }

    fn render_edit_launch_tab(
        &self,
        game: &Game,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let mut launch_sec = div()
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .p(SPACE_3)
            .rounded(RADIUS_MD)
            .bg(theme.faint_bg)
            .border_1()
            .border_color(theme.border_subtle)
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child(t!("modals.launch_options")),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme.text_muted)
                    .child(t!(
                        "modals.counted_by_bohca",
                        time = format_playtime(game.observed_seconds / 60)
                            .unwrap_or_else(|| t!("modals.nothing_yet").into())
                    )),
            );

        if game.profiles.is_empty() {
            launch_sec = launch_sec.child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme.text_muted)
                    .child(t!("modals.no_launch_profiles_registered_yet_for")),
            );
        } else {
            for (idx, profile) in game.profiles.iter().enumerate() {
                let gid_pref = game.id.clone();
                let pid_pref = profile.id.clone();
                let gid_launch = game.id.clone();
                let pid_launch = profile.id.clone();
                let can_launch = self.can_launch(game, profile);
                launch_sec = launch_sec.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .p(SPACE_2)
                        .rounded(RADIUS_SM)
                        .bg(theme.extreme_bg)
                        .border_1()
                        .border_color(if profile.preferred {
                            theme.accent
                        } else {
                            theme.border_subtle
                        })
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .gap(SPACE_2)
                                .child(
                                    checkbox(
                                        SharedString::from(format!("edit-prof-{idx}")),
                                        theme,
                                        profile.label.clone(),
                                        profile.preferred,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            let prefer = Edit::Prefer(Some(pid_pref.clone()));
                                            this.edit_game(&gid_pref, prefer, cx);
                                        },
                                    )),
                                )
                                .when(can_launch, |d| {
                                    d.child(
                                        btn_compact(
                                            SharedString::from(format!("edit-prof-run-{idx}")),
                                            theme,
                                            t!("modals.launch"),
                                            Some(Icon::Play),
                                            false,
                                        )
                                        .on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                this.send(Command::Launch {
                                                    game: gid_launch.clone(),
                                                    profile: pid_launch.clone(),
                                                    anyway: false,
                                                });
                                                cx.notify();
                                            }),
                                        ),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(theme.text_muted)
                                .child(format_launch_target(&profile.target)),
                        ),
                );
            }
        }
        let gid_pick = game.id.clone();
        let launch_sec = launch_sec.child(
            div().flex().flex_row().pt(SPACE_1).child(
                btn_standard(
                    "edit-pick-exe",
                    theme,
                    t!("modals.add_repair_executable_profile"),
                    None,
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.send(Command::PickExecutable(Some(gid_pick.clone())));
                    cx.notify();
                })),
            ),
        );
        div()
            .flex()
            .flex_col()
            .gap(SPACE_3)
            .child(launch_sec)
            .child(self.render_game_screen(game, theme, cx))
    }

    fn render_edit_copies_tab(
        &self,
        game: &Game,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let can_split = game.records.len() > 1;
        let mut copy_list = div().flex().flex_col().gap(SPACE_1);
        for (idx, record) in game.records.iter().enumerate() {
            let rec_id = record.id.clone();
            let gid_split = game.id.clone();
            copy_list = copy_list.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(SPACE_2)
                    .p(SPACE_2)
                    .rounded(RADIUS_SM)
                    .bg(theme.extreme_bg)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(SPACE_2)
                            .min_w_0()
                            .flex_1()
                            .child(provider_mark(record.source, 16.0, theme.text_muted))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.text)
                                    .child(record.source.name()),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(px(12.0))
                                    .text_color(theme.text_muted)
                                    .child(record.source_id.clone()),
                            ),
                    )
                    .when(can_split, |d| {
                        d.child(
                            btn_compact(
                                SharedString::from(format!("edit-split-{idx}")),
                                theme,
                                t!("modals.split_this_copy"),
                                None,
                                false,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.edit_game(&gid_split, Edit::Split(rec_id.clone()), cx);
                                },
                            )),
                        )
                    }),
            );
        }

        let copies_sec = div()
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .p(SPACE_3)
            .rounded(RADIUS_MD)
            .bg(theme.faint_bg)
            .border_1()
            .border_color(theme.border_subtle)
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child(t!("modals.linked_copies_identity")),
            )
            .child(copy_list);

        let merge_query = self.edit_merge_query.trim().to_ascii_lowercase();
        let other_games: Vec<(String, String)> = self
            .data
            .games
            .iter()
            .filter(|g| g.id != game.id)
            .filter(|g| {
                merge_query.is_empty() || g.title.to_ascii_lowercase().contains(&merge_query)
            })
            .take(80)
            .map(|g| (g.id.clone(), g.title.clone()))
            .collect();

        let selected_label = self
            .data
            .games
            .iter()
            .find(|g| g.id == self.merge_target)
            .map_or(t!("modals.choose_a_game"), |g| g.title.as_str())
            .to_owned();

        let mut merge_list = div()
            .id("edit-merge-targets")
            .flex()
            .flex_col()
            .max_h(px(150.0))
            .overflow_y_scroll()
            .gap(px(4.0))
            .p(SPACE_2)
            .rounded(RADIUS_SM)
            .bg(theme.extreme_bg);
        if other_games.is_empty() {
            merge_list = merge_list.child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme.text_muted)
                    .child(t!("modals.no_matching_games_found")),
            );
        } else {
            for (idx, (other_id, other_title)) in other_games.iter().enumerate() {
                let selected = &self.merge_target == other_id;
                let oid = other_id.clone();
                merge_list = merge_list.child(
                    btn_compact(
                        SharedString::from(format!("edit-merge-opt-{idx}")),
                        theme,
                        other_title.clone(),
                        None,
                        selected,
                    )
                    .justify_start()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.merge_target = oid.clone();
                        cx.notify();
                    })),
                );
            }
        }

        let gid_merge = game.id.clone();
        let gid_hide = game.id.clone();
        let can_merge = self.merge_confirm && !self.merge_target.is_empty();

        let merge_sec = div()
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .p(SPACE_3)
            .rounded(RADIUS_MD)
            .bg(theme.faint_bg)
            .border_1()
            .border_color(theme.border_subtle)
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child(t!("modals.merge_another_canonical_game")),
            )
            .child(self.edit_merge_query_input.clone())
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme.text_muted)
                    .child(t!("modals.selected_target", label = selected_label)),
            )
            .child(merge_list)
            .child(
                checkbox(
                    "edit-merge-confirm",
                    theme,
                    t!("modals.i_verified_these_are_the_same"),
                    self.merge_confirm,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.merge_confirm = !this.merge_confirm;
                    cx.notify();
                })),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(SPACE_2)
                    .child(
                        btn_danger("edit-merge-apply", theme, t!("modals.merge_into_this_game"))
                            .when(!can_merge, |b| b.opacity(0.5))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if this.merge_confirm && !this.merge_target.is_empty() {
                                    let other = std::mem::take(&mut this.merge_target);
                                    this.merge_confirm = false;
                                    this.edit_game(&gid_merge, Edit::Merge(other), cx);
                                }
                            })),
                    )
                    .child(
                        btn_danger(
                            "edit-hide-game",
                            theme,
                            t!("modals.hide_from_library_keep_files_history"),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.edit_game(&gid_hide, Edit::Hidden(true), cx);
                            this.details_edit_open = false;
                            this.selected = None;
                            this.close_game_details(cx);
                        })),
                    ),
            );

        div()
            .flex()
            .flex_col()
            .gap(SPACE_3)
            .child(copies_sec)
            .child(merge_sec)
    }

    pub(super) fn render_hltb_modal(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Stateful<gpui::Div>> {
        let dialog = self.hltb_dialog.as_ref()?;
        let gid_search = dialog.game.clone();
        let can_search = !dialog.loading && !self.settings.offline;

        let mut list = div()
            .id("hltb-results-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .max_h(px(360.0))
            .overflow_y_scroll()
            .gap(SPACE_2);

        if dialog.loading {
            list = list.child(
                div()
                    .text_size(px(13.0))
                    .text_color(theme.text_muted)
                    .child(t!("modals.searching_howlongtobeat")),
            );
        }
        if let Some(error) = &dialog.error {
            list = list.child(
                div()
                    .p(SPACE_2)
                    .rounded(RADIUS_SM)
                    .bg(theme.error_bg)
                    .text_size(px(12.5))
                    .text_color(theme.warning_text)
                    .child(error.clone()),
            );
        }
        for (idx, row) in dialog.matches.iter().enumerate() {
            let times_line = row
                .times
                .iter()
                .map(|t| {
                    t!(
                        "modals.style_hours_h",
                        style = t.style.label(),
                        hours = bohca_core::i18n::decimal(t.hours(), 1)
                    )
                })
                .collect::<Vec<_>>()
                .join(" · ");
            let apply_gid = dialog.game.clone();
            let apply_times = row.times.clone();
            let can_apply = !row.times.is_empty();
            list = list.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(SPACE_1)
                    .p(SPACE_3)
                    .rounded(RADIUS_MD)
                    .bg(theme.extreme_bg)
                    .border_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(row.title.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(theme.text_muted)
                            .child(if times_line.is_empty() {
                                t!("modals.no_timing_breakdown_available").to_owned()
                            } else {
                                times_line
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(SPACE_2)
                            .child(
                                btn_compact(
                                    SharedString::from(format!("hltb-apply-{idx}")),
                                    theme,
                                    t!("modals.use_these_estimates"),
                                    None,
                                    false,
                                )
                                .when(!can_apply, |b| b.opacity(0.5))
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        if !apply_times.is_empty() {
                                            this.use_estimates(&apply_gid, &apply_times, cx);
                                        }
                                    },
                                )),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(theme.text_muted)
                                    .child(format!("HLTB #{}", row.id)),
                            ),
                    ),
            );
        }
        if !dialog.loading && dialog.error.is_none() && dialog.matches.is_empty() {
            list = list.child(
                div()
                    .text_size(px(12.5))
                    .text_color(theme.text_muted)
                    .child(t!("modals.no_matching_game_found_try_another")),
            );
        }

        let card = surface_elevated(theme)
            .w(px(620.0))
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
                            .child(t!("modals.howlongtobeat_choose_a_game")),
                    )
                    .child(
                        btn_compact("hltb-close", theme, t!("common.close"), None, false).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.hltb_dialog = None;
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme.text_muted)
                    .child(t!("modals.community_completion_estimates")),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_2)
                    .child(div().flex_1().child(self.hltb_query_input.clone()))
                    .child(
                        btn_primary_md(
                            "hltb-search",
                            theme,
                            t!("modals.search"),
                            Some(Icon::Search),
                        )
                        .when(!can_search, |b| b.opacity(0.5))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let query = this.hltb_query_input.read(cx).text().to_owned();
                            if let Some(d) = this.hltb_dialog.as_mut()
                                && !d.loading
                                && !this.settings.offline
                            {
                                d.query = query.clone();
                                d.loading = true;
                                d.error = None;
                                this.send(Command::SearchHltb {
                                    game: gid_search.clone(),
                                    title: query,
                                });
                                cx.notify();
                            }
                        })),
                    ),
            )
            .child(list);

        Some(
            modal_backdrop("hltb-modal")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.hltb_dialog = None;
                        cx.notify();
                    }),
                )
                .child(card),
        )
    }

    pub(super) fn render_completion_edit_modal(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Stateful<gpui::Div>> {
        let edit = self.completion_edit.as_ref()?;
        let gid = edit.game_id.clone();
        let style = edit.style;

        let card = surface_elevated(theme)
            .w(px(380.0))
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
                            .child(t!("modals.style_estimate", style = style.label())),
                    )
                    .child(
                        btn_compact("comp-edit-close", theme, t!("common.cancel"), None, false)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.completion_edit = None;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(theme.text_muted)
                    .child(t!("modals.enter_hours_this_estimate_is_stored")),
            )
            .child(self.completion_hours_input.clone())
            .child(div().flex().flex_row().justify_end().child(
                btn_primary_md("comp-edit-save", theme, t!("modals.save_estimate"), None).on_click(
                    cx.listener(move |this, _, _, cx| {
                        let raw = this
                            .completion_hours_input
                            .read(cx)
                            .text()
                            .trim()
                            .to_owned();
                        match raw.parse::<f64>() {
                            Ok(value)
                                if value.is_finite() && (0.0..=100_000.0).contains(&value) =>
                            {
                                let time = Some(CompletionTime {
                                    style,
                                    seconds: (value * 3600.0).round() as i64,
                                    source: "manual".into(),
                                    source_url: None,
                                    confidence: "manual".into(),
                                    provided_by: "user".into(),
                                    updated_at: unix_now(),
                                });
                                this.edit_game(&gid, Edit::Completion { style, time }, cx);
                                this.completion_edit = None;
                            }
                            _ => {
                                this.error =
                                    Some(t!("modals.enter_a_valid_number_of_hours").into());
                            }
                        }
                        cx.notify();
                    }),
                ),
            ));

        Some(
            modal_backdrop("completion-edit-modal")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.completion_edit = None;
                        cx.notify();
                    }),
                )
                .child(card),
        )
    }

    pub(super) fn render_metadata_editor_modal(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Stateful<gpui::Div>> {
        let editor = self.metadata_editor.as_ref()?;
        let gid = editor.game_id.clone();

        let mut list = div()
            .id("meta-editor-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .max_h(px(420.0))
            .overflow_y_scroll()
            .gap(SPACE_2);

        for (key, input) in &self.metadata_field_inputs {
            let label = if bohca_core::is_custom_field(key) {
                self.settings
                    .custom_fields
                    .iter()
                    .find(|def| bohca_core::custom_field_storage_key(&def.key) == *key)
                    .map(|def| def.label.clone())
                    .unwrap_or_else(|| {
                        key.strip_prefix(bohca_core::CUSTOM_FIELD_PREFIX)
                            .unwrap_or(key)
                            .to_owned()
                    })
            } else {
                field_name(key).to_owned()
            };
            list = list.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(theme.text_muted)
                            .child(label),
                    )
                    .child(input.clone()),
            );
        }

        let card = surface_elevated(theme)
            .w(px(500.0))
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
                            .child(t!("modals.structured_metadata_overrides")),
                    )
                    .child(
                        btn_compact("meta-edit-close", theme, t!("common.cancel"), None, false)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.metadata_editor = None;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme.text_muted)
                    .child(t!("modals.saving_locks_these_fields_against")),
            )
            .child(list)
            .child(
                div().flex().flex_row().justify_end().child(
                    btn_primary_md("meta-edit-save", theme, t!("modals.save_lock_fields"), None)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let values: BTreeMap<String, String> = this
                                .metadata_field_inputs
                                .iter()
                                .map(|(k, input)| (k.clone(), input.read(cx).text().to_owned()))
                                .collect();
                            let mut edits = metadata_edits(|field| values.get(field).cloned());
                            for (key, value) in &values {
                                if bohca_core::is_custom_field(key) {
                                    let trimmed = value.trim();
                                    edits.push(Edit::Field {
                                        field: key.clone(),
                                        value: (!trimmed.is_empty()).then(|| trimmed.to_owned()),
                                    });
                                }
                            }
                            this.metadata_editor = None;
                            this.edit_together(&gid, edits, cx);
                        })),
                ),
            );

        Some(
            modal_backdrop("metadata-editor-modal")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.metadata_editor = None;
                        cx.notify();
                    }),
                )
                .child(card),
        )
    }

    pub(super) fn render_manual_modal(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Stateful<gpui::Div>> {
        let form = self.manual.as_ref()?;
        let heading = if form.editing.is_some() {
            t!("modals.custom_launch_profile")
        } else {
            t!("common.add_a_game")
        };
        let editing_id = form.editing.clone();
        let replaces = form.replaces.clone();

        let card = surface_elevated(theme)
            .w(px(500.0))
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
                            .child(heading),
                    )
                    .child(
                        btn_compact("manual-close", theme, t!("common.cancel"), None, false)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.manual = None;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(SPACE_2)
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(theme.text_muted)
                            .child(t!("common.title")),
                    )
                    .child(self.manual_title_input.clone())
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(theme.text_muted)
                            .child(t!("modals.executable_2")),
                    )
                    .child(self.manual_path_input.clone())
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(theme.text_muted)
                            .child(t!("modals.working_directory")),
                    )
                    .child(self.manual_workdir_input.clone())
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(theme.text_muted)
                            .child(t!("modals.arguments_one_argument_per_line_no")),
                    )
                    .child(self.manual_args_input.clone())
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(theme.text_muted)
                            .child(t!("modals.variables_one_per_line")),
                    )
                    .child(self.manual_env_input.clone()),
            )
            .child(div().flex().flex_row().justify_end().child(
                btn_primary_md("manual-save", theme, t!("modals.save"), None).on_click(
                    cx.listener(move |this, _, _, cx| {
                        let title = this.manual_title_input.read(cx).text().to_owned();
                        let path = this.manual_path_input.read(cx).text().to_owned();
                        let working_dir =
                            this.manual_workdir_input.read(cx).text().trim().to_owned();
                        let args = this
                            .manual_args_input
                            .read(cx)
                            .text()
                            .lines()
                            .map(str::to_owned)
                            .collect();
                        let env = match variables_of(this.manual_env_input.read(cx).text()) {
                            Ok(env) => env,
                            Err(line) => {
                                this.error = Some(t!("modals.not_a_variable", line = line));
                                cx.notify();
                                return;
                            }
                        };
                        let target = LaunchTarget::Executable {
                            path: path.into(),
                            args,
                            working_dir: (!working_dir.is_empty())
                                .then(|| PathBuf::from(working_dir)),
                            env,
                        };
                        if let Some(game) = editing_id.clone() {
                            this.send(Command::Profile {
                                game,
                                target,
                                replaces: replaces.clone(),
                            });
                        } else {
                            this.send(Command::AddManual { title, target });
                        }
                        this.manual = None;
                        cx.notify();
                    }),
                ),
            ));

        Some(
            modal_backdrop("manual-modal")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.manual = None;
                        cx.notify();
                    }),
                )
                .child(card),
        )
    }

    /// Opens the dialog with what a profile has now. One of a store is not changed: an own one
    /// is added beside it.
    pub(super) fn edit_profile(&mut self, game: &Game, profile: &str, cx: &mut Context<Self>) {
        let Some(profile) = game.profiles.iter().find(|known| known.id == profile) else {
            return;
        };
        let LaunchTarget::Executable {
            path,
            args,
            working_dir,
            env,
        } = &profile.target
        else {
            return;
        };
        let env: Vec<_> = (env.iter()).map(|(n, v)| format!("{n}={v}")).collect();
        let folder = (working_dir.as_ref()).map_or_else(String::new, |f| f.display().to_string());
        for (input, text) in [
            (&self.manual_title_input, game.title.clone()),
            (&self.manual_path_input, path.display().to_string()),
            (&self.manual_workdir_input, folder),
            (&self.manual_args_input, args.join("\n")),
            (&self.manual_env_input, env.join("\n")),
        ] {
            input.update(cx, |input, cx| input.set_text(text, cx));
        }
        self.manual = Some(ManualForm {
            editing: Some(game.id.clone()),
            replaces: profile.own.then(|| profile.id.clone()),
        });
        cx.notify();
    }

    pub(super) fn render_matches_modal(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Stateful<gpui::Div>> {
        let state = self.matches.as_ref()?;
        let provider = state.provider.clone();

        let mut list = div()
            .id("matches-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .max_h(px(400.0))
            .overflow_y_scroll()
            .gap(SPACE_2);

        if state.matches.is_empty() {
            list = list.child(
                div()
                    .text_size(px(13.0))
                    .text_color(theme.text_muted)
                    .child(t!("modals.no_matches_returned")),
            );
        } else {
            for (idx, candidate) in state.matches.iter().enumerate() {
                let gid = state.game_id.clone();
                let prov = state.provider.clone();
                let kind = state.kind;
                let cid = candidate.id;
                list = list.child(
                    btn_standard(
                        SharedString::from(format!("match-opt-{idx}")),
                        theme,
                        format!("{} · #{}", candidate.title, candidate.id),
                        None,
                        false,
                    )
                    .justify_start()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.send(Command::ApproveMatch {
                            game: gid.clone(),
                            provider: prov.clone(),
                            id: cid,
                            kind,
                        });
                        this.matches = None;
                        cx.notify();
                    })),
                );
            }
        }

        let card = surface_elevated(theme)
            .w(px(520.0))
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
                            .child(t!(
                                "modals.confirm_identity",
                                provider = provider_name(&provider)
                            )),
                    )
                    .child(
                        btn_compact("matches-close", theme, t!("common.close"), None, false)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.matches = None;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(theme.text_muted)
                    .child(t!("modals.verify_the_exact_game_and_edition")),
            )
            .child(list);

        Some(
            modal_backdrop("matches-modal")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.matches = None;
                        cx.notify();
                    }),
                )
                .child(card),
        )
    }

    pub(super) fn render_artwork_modal(
        &mut self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Stateful<gpui::Div>> {
        let state = self.artwork.clone()?;

        let mut grid = div()
            .id("artwork-choices-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .max_h(px(480.0))
            .overflow_y_scroll()
            .gap(SPACE_3);

        if state.choices.is_empty() {
            grid = grid.child(
                div()
                    .text_size(px(13.0))
                    .text_color(theme.text_muted)
                    .child(t!("modals.no_static_portrait_grids_available")),
            );
        } else {
            for (row_idx, chunk) in state.choices.chunks(3).enumerate() {
                let mut row_div = div().flex().flex_row().gap(SPACE_3);
                for (col_idx, choice) in chunk.iter().enumerate() {
                    let preview_img = self.preview_image(choice);
                    let gid = state.game_id.clone();
                    let kind = state.kind;
                    let chosen_url = choice.url.clone();
                    let card_id = SharedString::from(format!("art-choice-{row_idx}-{col_idx}"));

                    row_div = row_div.child(
                        div()
                            .id(card_id)
                            .reach(
                                Role::Button,
                                t!("reach.artwork", number = row_idx * 3 + col_idx + 1),
                            )
                            .flex()
                            .flex_col()
                            .w(px(176.0))
                            .gap(SPACE_1)
                            .p(SPACE_1)
                            .rounded(RADIUS_MD)
                            .bg(theme.extreme_bg)
                            .border_1()
                            .border_color(theme.border)
                            .cursor_pointer()
                            .hover({
                                let hover = theme.widget_hover_bg;
                                move |s| s.bg(hover)
                            })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.send(Command::ChooseArtwork {
                                    game: gid.clone(),
                                    url: chosen_url.clone(),
                                    kind,
                                });
                                this.images.drop_prefix("sgdb-preview-", Some(window));
                                this.artwork = None;
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .w_full()
                                    .h(px(230.0))
                                    .rounded(RADIUS_SM)
                                    .overflow_hidden()
                                    .bg(theme.faint_bg)
                                    .child(if let Some(render_img) = preview_img {
                                        img(render_img)
                                            .size_full()
                                            .object_fit(ObjectFit::Contain)
                                            .into_any_element()
                                    } else {
                                        div()
                                            .size_full()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .text_size(px(11.5))
                                            .text_color(theme.text_muted)
                                            .child(t!("modals.loading_preview"))
                                            .into_any_element()
                                    }),
                            )
                            .child(
                                div()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(px(11.5))
                                    .text_color(theme.text)
                                    .child(choice.label.clone()),
                            ),
                    );
                }
                grid = grid.child(row_div);
            }
        }

        let card = surface_elevated(theme)
            .w(px(620.0))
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
                            .child(t!("modals.choose_steamgriddb_artwork")),
                    )
                    .child(
                        btn_compact("artwork-close", theme, t!("common.close"), None, false)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.images.drop_prefix("sgdb-preview-", Some(window));
                                this.artwork = None;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(theme.text_muted)
                    .child(t!("modals.choose_the_artwork_for_your_library")),
            )
            .child(grid);

        Some(
            modal_backdrop("artwork-modal")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.images.drop_prefix("sgdb-preview-", Some(window));
                        this.artwork = None;
                        cx.notify();
                    }),
                )
                .child(card),
        )
    }

    pub(super) fn render_packages_modal(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Stateful<gpui::Div>> {
        let apps = self.packages.as_ref()?;
        let query = self.package_query.to_lowercase();
        let filtered: Vec<_> = apps
            .iter()
            .filter(|a| a.title.to_lowercase().contains(&query))
            .collect();

        let mut list = div()
            .id("packages-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .max_h(px(420.0))
            .overflow_y_scroll()
            .gap(SPACE_1);

        for (idx, app) in filtered.iter().enumerate() {
            let chosen = (*app).clone();
            list = list.child(
                btn_standard(
                    SharedString::from(format!("pkg-item-{idx}")),
                    theme,
                    format!("{}  ({})", app.title, app.aumid),
                    None,
                    false,
                )
                .justify_start()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.send(Command::ImportPackage(chosen.clone()));
                    cx.notify();
                })),
            );
        }

        let card = surface_elevated(theme)
            .w(px(620.0))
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
                            .child(t!("modals.installed_windows_applications")),
                    )
                    .child(
                        btn_compact("packages-close", theme, t!("common.close"), None, false)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.packages = None;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(theme.text_muted)
                    .child(t!("modals.choose_applications_that_are_games")),
            )
            .child(self.package_query_input.clone())
            .child(list);

        Some(
            modal_backdrop("packages-modal")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.packages = None;
                        cx.notify();
                    }),
                )
                .child(card),
        )
    }

    pub(super) fn render_playnite_modal(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Stateful<gpui::Div>> {
        if !self.playnite_open {
            return None;
        }
        let preview = self.playnite_preview.as_ref()?;
        let can_apply = preview.total > 0;

        let mut card = surface_elevated(theme)
            .w(px(540.0))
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
                            .child(t!("modals.playnite_library_import")),
                    )
                    .child(
                        btn_compact("playnite-close", theme, t!("common.cancel"), None, false)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.playnite_open = false;
                                this.playnite_preview = None;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .text_size(px(13.0))
                    .text_color(theme.text)
                    .child(t!(
                        "modals.records_found_in_the_selected_playnite",
                        total = preview.total
                    ))
                    .child(t!(
                        "modals.new_linked_to_an_existing_store",
                        new_games = preview.new_games,
                        linked = preview.linked,
                        already_imported = preview.already_imported
                    ))
                    .child(t!(
                        "modals.with_playtime_with_artwork_with_custom",
                        with_playtime = preview.with_playtime,
                        with_artwork = preview.with_artwork,
                        custom_executables = preview.custom_executables
                    )),
            );

        for warning in preview.warnings.iter().take(5) {
            card = card.child(
                div()
                    .text_size(px(11.5))
                    .text_color(theme.text_muted)
                    .child(warning.clone()),
            );
        }

        let opts = self.playnite_options;
        let checks = div()
            .flex()
            .flex_col()
            .gap(SPACE_1)
            .child(
                checkbox(
                    "playnite-opt-fav",
                    theme,
                    t!("modals.favorites_never_removes_existing"),
                    opts.favorites,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.playnite_options.favorites = !this.playnite_options.favorites;
                    cx.notify();
                })),
            )
            .child(
                checkbox(
                    "playnite-opt-play",
                    theme,
                    t!("modals.imported_playtime_only_when_empty"),
                    opts.playtime,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.playnite_options.playtime = !this.playnite_options.playtime;
                    cx.notify();
                })),
            )
            .child(
                checkbox(
                    "playnite-opt-last",
                    theme,
                    t!("modals.last_played_stored_as_untracked"),
                    opts.last_played,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.playnite_options.last_played = !this.playnite_options.last_played;
                    cx.notify();
                })),
            )
            .child(
                checkbox(
                    "playnite-opt-art",
                    theme,
                    t!("modals.copy_cover_background_and_icon_artwork"),
                    opts.artwork,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.playnite_options.artwork = !this.playnite_options.artwork;
                    cx.notify();
                })),
            )
            .child(
                checkbox(
                    "playnite-opt-desc",
                    theme,
                    t!("common.descriptions"),
                    opts.description,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.playnite_options.description = !this.playnite_options.description;
                    cx.notify();
                })),
            )
            .child(
                checkbox(
                    "playnite-opt-tags",
                    theme,
                    t!("modals.tags_and_categories"),
                    opts.tags,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.playnite_options.tags = !this.playnite_options.tags;
                    cx.notify();
                })),
            )
            .child(
                checkbox(
                    "playnite-opt-status",
                    theme,
                    t!("modals.status_and_notes_only_when_empty"),
                    opts.status,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.playnite_options.status = !this.playnite_options.status;
                    cx.notify();
                })),
            )
            .child(
                checkbox(
                    "playnite-opt-exe",
                    theme,
                    t!("modals.custom_executables_when_none_exist"),
                    opts.custom_executables,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.playnite_options.custom_executables =
                        !this.playnite_options.custom_executables;
                    cx.notify();
                })),
            )
            .child(
                checkbox(
                    "playnite-opt-hidden",
                    theme,
                    t!("modals.hidden_status"),
                    opts.hidden,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.playnite_options.hidden = !this.playnite_options.hidden;
                    cx.notify();
                })),
            );

        card = card
            .child(div().h(px(1.0)).w_full().bg(theme.border))
            .child(
                div()
                    .text_size(px(13.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child(t!("modals.import_options")),
            )
            .child(checks)
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(theme.text_muted)
                    .child(t!("modals.a_recovery_backup_is_created_before")),
            )
            .child(
                div().flex().flex_row().justify_end().child(
                    btn_primary_md("playnite-apply", theme, t!("modals.apply_import"), None)
                        .when(!can_apply, |b| b.opacity(0.5))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if can_apply {
                                let options = this.playnite_options;
                                this.send(Command::ApplyPlaynite(options));
                                this.playnite_open = false;
                                this.playnite_preview = None;
                                cx.notify();
                            }
                        })),
                ),
            );

        Some(
            modal_backdrop("playnite-modal")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.playnite_open = false;
                        this.playnite_preview = None;
                        cx.notify();
                    }),
                )
                .child(card),
        )
    }

    pub(super) fn render_job_details_modal(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Stateful<gpui::Div>> {
        let job_id = self.job_details?;
        let job = self.data.jobs.iter().find(|j| j.id == job_id)?;

        let title = self
            .data
            .games
            .iter()
            .find(|g| g.id == job.game_id)
            .map_or_else(|| job.game_id.clone(), |g| g.title.clone());
        let details = t!(
            "modals.job_game_provider_kind_state_attempts",
            id = job.id,
            title = title,
            game_id = job.game_id,
            provider = provider_name(&job.provider),
            key = job.asset_kind.label(),
            state = state_name(&job.state),
            attempts = job.attempts,
            error = job_message(job)
                .as_deref()
                .unwrap_or(t!("modals.no_details"))
        );
        let details_copy = details.clone();

        let card = surface_elevated(theme)
            .w(px(520.0))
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
                            .child(t!("modals.download_task_details")),
                    )
                    .child(
                        btn_compact("job-details-close", theme, t!("common.close"), None, false)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.job_details = None;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .id("job-details-scroll")
                    .max_h(px(340.0))
                    .overflow_y_scroll()
                    .p(SPACE_3)
                    .rounded(RADIUS_MD)
                    .bg(theme.extreme_bg)
                    .text_size(px(12.5))
                    .text_color(theme.text)
                    .child(details),
            )
            .child(
                div().flex().flex_row().justify_end().gap(SPACE_2).child(
                    btn_compact(
                        "job-details-copy",
                        theme,
                        t!("modals.copy_details"),
                        None,
                        false,
                    )
                    .on_click(cx.listener(move |_this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(details_copy.clone()));
                    })),
                ),
            );

        Some(
            modal_backdrop("job-details-modal")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.job_details = None;
                        cx.notify();
                    }),
                )
                .child(card),
        )
    }
}
