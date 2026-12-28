use crate::ui::names::decision_name;
use crate::{
    ui::{
        BohcaApp,
        assets::Icon,
        components::{
            accordion_header, btn_compact, btn_primary, btn_standard, checkbox, page_header, pill,
            surface_card,
        },
        state::Surface,
        theme::{
            GUTTER, RADIUS_MD, RADIUS_SM, SPACE_1, SPACE_2, SPACE_3, SPACE_4, TITLEBAR_HEIGHT,
            ThemeTokens,
        },
    },
    worker::Command,
};
use bohca_core::Source;
use bohca_core::{i18n::text, t};
use gpui::{ClipboardItem, Context, FontWeight, SharedString, div, prelude::*, px};
use std::collections::BTreeMap;

impl BohcaApp {
    pub(super) fn render_storage_diagnostics(
        &self,
        theme: &ThemeTokens,
        id_prefix: &'static str,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let mut card = surface_card(theme).gap(SPACE_2).child(
            accordion_header(
                SharedString::from(format!("{id_prefix}-storage-acc")),
                theme,
                t!("health.active_library_storage"),
                self.health_storage_open,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.health_storage_open = !this.health_storage_open;
                cx.notify();
            })),
        );

        if !self.health_storage_open {
            return card;
        }

        let db_display = self.paths.database.display().to_string();
        let db_copy = db_display.clone();

        card = card
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(theme.text)
                    .child(t!("health.database", path = db_display)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(SPACE_2)
                    .child(
                        btn_compact(
                            SharedString::from(format!("{id_prefix}-copy-db")),
                            theme,
                            t!("health.copy_active_database_path"),
                            None,
                            false,
                        )
                        .on_click(cx.listener(move |_this, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(db_copy.clone()));
                        })),
                    )
                    .when(
                        self.storage_context.as_ref().is_some_and(|s| s.virtualized),
                        |d| {
                            d.child(
                                btn_compact(
                                    SharedString::from(format!("{id_prefix}-open-desktop-lib")),
                                    theme,
                                    t!("health.open_normal_desktop_library"),
                                    Some(Icon::External),
                                    false,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.send(Command::OpenDesktopLibrary);
                                        cx.notify();
                                    },
                                )),
                            )
                        },
                    ),
            );

        if let Some(ctx) = &self.storage_context
            && ctx.virtualized
        {
            card = card.child(
                div()
                    .p(SPACE_2)
                    .rounded(RADIUS_SM)
                    .bg(theme.error_bg)
                    .text_size(px(12.0))
                    .text_color(theme.error_text)
                    .child(t!("health.windows_packaged_app_virtualization")),
            );
        }

        card
    }

    pub(super) fn render_health(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let header = page_header(
            theme,
            t!("common.health"),
            t!("health.missing_information_broken_launch"),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(SPACE_2)
                .child(
                    btn_standard(
                        "health-recheck",
                        theme,
                        t!("health.recheck"),
                        Some(Icon::Refresh),
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.images.clear_failed();
                        this.send(Command::Reload);
                        if !this.settings.offline {
                            this.send(Command::CheckConnections(None));
                        }
                        cx.notify();
                    })),
                )
                .child(
                    btn_primary(
                        "health-fill-missing",
                        theme,
                        t!("common.fill_in_whats_missing"),
                        Some(Icon::Download),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        let ids = this.data.games.iter().map(|g| g.id.clone()).collect();
                        this.fill_missing(ids, true);
                        cx.notify();
                    })),
                )
                .child(
                    btn_standard(
                        "health-retry-failed",
                        theme,
                        t!("health.retry_failed_downloads"),
                        None,
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.send(Command::RetryFailed);
                        cx.notify();
                    })),
                ),
        );

        let mut inner = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w_full()
            .gap(SPACE_4);
        inner = inner
            .child(self.render_storage_diagnostics(theme, "health", cx))
            .child(
                surface_card(theme)
                    .gap(SPACE_2)
                    .child(
                        accordion_header(
                            "health-conn-acc",
                            theme,
                            t!("common.connections"),
                            self.health_conn_open,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.health_conn_open = !this.health_conn_open;
                            cx.notify();
                        })),
                    )
                    .when(self.health_conn_open, |d| {
                        d.child(self.render_connection_overview(theme, true, "health-conn", cx))
                    }),
            );

        // Findings summary & Identity review toggle
        let unreviewed_candidates = self
            .data
            .identity
            .candidates
            .iter()
            .filter(|c| c.decision.is_none())
            .count();

        inner = inner.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap(SPACE_2)
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text)
                        .child(t!(
                            "health.findings_based_on_your_actual_library",
                            count = self.data.findings.len()
                        )),
                )
                .child(
                    btn_standard(
                        "health-identity-toggle",
                        theme,
                        t!(
                            "health.review_cross_store_identity",
                            count = unreviewed_candidates
                        ),
                        None,
                        self.identity_open,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.identity_open = !this.identity_open;
                        cx.notify();
                    })),
                ),
        );

        if self.identity_open {
            inner = inner.child(self.render_identity_review(theme, cx));
        }

        // Grouped Findings Accordions
        let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (idx, finding) in self.data.findings.iter().enumerate() {
            groups
                .entry(finding.category.clone())
                .or_default()
                .push(idx);
        }

        if groups.is_empty() {
            inner = inner.child(
                surface_card(theme).child(
                    div()
                        .text_size(px(13.5))
                        .text_color(theme.text_muted)
                        .child(t!("health.no_current_findings")),
                ),
            );
        } else {
            for (category, indices) in groups {
                let open = self.finding_categories_open.contains(&category);
                let title = format!(
                    "{} · {}",
                    match category.as_str() {
                        "artwork" => t!("common.missing_artwork"),
                        "metadata" => t!("health.missing_information"),
                        "source" => t!("health.store_connections"),
                        "launch" | "launch_path" => t!("health.broken_launch_targets"),
                        "identity" => t!("health.possible_duplicates"),
                        other => other,
                    },
                    indices.len()
                );
                let cat_toggle = category.clone();

                let mut cat_card = surface_card(theme).gap(SPACE_2).child(
                    accordion_header(
                        SharedString::from(format!("finding-cat-{category}")),
                        theme,
                        title,
                        open,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.finding_categories_open.remove(&cat_toggle) {
                            this.finding_categories_open.insert(cat_toggle.clone());
                        }
                        cx.notify();
                    })),
                );

                if open {
                    let mut rows_col = div()
                        .id(SharedString::from(format!("finding-rows-{category}")))
                        .flex()
                        .flex_col()
                        .gap(SPACE_2)
                        .max_h(px(460.0))
                        .overflow_y_scroll();

                    for (pos_i, &finding_idx) in indices.iter().take(200).enumerate() {
                        let Some(finding) = self.data.findings.get(finding_idx).cloned() else {
                            continue;
                        };
                        let game_title = finding
                            .game_id
                            .as_ref()
                            .and_then(|gid| self.data.games.iter().find(|g| &g.id == gid))
                            .map(|g| g.title.clone());
                        let repair_label =
                            if matches!(finding.category.as_str(), "artwork" | "metadata") {
                                t!("common.retry_fill_missing").to_string()
                            } else {
                                text(finding.repair).to_string()
                            };
                        let f_for_repair = finding.clone();
                        let gid_open = finding.game_id.clone();
                        let source_for_hist = finding.source.clone();

                        rows_col = rows_col.child(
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
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .flex_wrap()
                                        .gap(SPACE_2)
                                        .child(
                                            div()
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .gap(SPACE_2)
                                                .child({
                                                    let severity_label = match finding
                                                        .severity
                                                        .as_str()
                                                    {
                                                        "error" => t!("health.error").to_owned(),
                                                        "warning" => {
                                                            t!("health.warning").to_owned()
                                                        }
                                                        "info" => t!("health.info").to_owned(),
                                                        other => other.to_owned(),
                                                    };
                                                    let (sev_fg, sev_bg) =
                                                        match finding.severity.as_str() {
                                                            "error" => {
                                                                (theme.error_text, theme.error_bg)
                                                            }
                                                            "warning" => (
                                                                theme.warning_text,
                                                                theme.warning_bg,
                                                            ),
                                                            _ => (theme.text_muted, theme.faint_bg),
                                                        };
                                                    pill(severity_label, sev_fg, sev_bg)
                                                })
                                                .when_some(
                                                    game_title.zip(gid_open),
                                                    |d, (gtitle, gid)| {
                                                        d.child(
                                                            btn_compact(
                                                                SharedString::from(format!(
                                                                    "f-game-{category}-{pos_i}"
                                                                )),
                                                                theme,
                                                                gtitle,
                                                                None,
                                                                false,
                                                            )
                                                            .on_click(cx.listener(
                                                                move |this, _, _, cx| {
                                                                    this.open_game_details(
                                                                        gid.clone(),
                                                                        cx,
                                                                    );
                                                                },
                                                            )),
                                                        )
                                                    },
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_row()
                                                .gap(SPACE_1)
                                                .when(finding.category == "source", |d| {
                                                    d.child(
                                                        btn_compact(
                                                            SharedString::from(format!(
                                                                "f-hist-{category}-{pos_i}"
                                                            )),
                                                            theme,
                                                            t!("health.inspect_last_changes"),
                                                            None,
                                                            false,
                                                        )
                                                        .on_click(cx.listener(
                                                            move |this, _, _, cx| {
                                                                if let Some(src) = &source_for_hist
                                                                    && let Some(run) = this
                                                                        .data
                                                                        .history
                                                                        .iter()
                                                                        .find(|r| r.source == *src)
                                                                        .map(|r| r.id)
                                                                {
                                                                    this.select_sync(run);
                                                                    this.sync_history_open = true;
                                                                }
                                                                this.surface = Surface::Sources;
                                                                cx.notify();
                                                            },
                                                        )),
                                                    )
                                                })
                                                .child(
                                                    btn_compact(
                                                        SharedString::from(format!(
                                                            "f-fix-{category}-{pos_i}"
                                                        )),
                                                        theme,
                                                        repair_label,
                                                        None,
                                                        true,
                                                    )
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.apply_finding_repair(
                                                            &f_for_repair,
                                                            cx,
                                                        );
                                                    })),
                                                ),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .text_color(theme.text_muted)
                                        .child(finding.reason.clone()),
                                ),
                        );
                    }
                    if indices.len() > 200 {
                        rows_col = rows_col.child(
                            div()
                                .text_size(px(12.0))
                                .text_color(theme.text_muted)
                                .px(SPACE_2)
                                .py(SPACE_1)
                                .child(t!(
                                    "health.showing_first_200_of_findings",
                                    count = indices.len()
                                )),
                        );
                    }
                    cat_card = cat_card.child(rows_col);
                }

                inner = inner.child(cat_card);
            }
        }

        let scroll = div()
            .id("health-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .pr(SPACE_1)
            .child(inner);

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .pt(px(TITLEBAR_HEIGHT + 12.0))
            .px(px(GUTTER))
            .gap(px(24.0))
            .overflow_hidden()
            .child(header)
            .child(scroll)
    }

    fn apply_finding_repair(&mut self, finding: &bohca_core::Finding, cx: &mut Context<Self>) {
        if finding.category == "identity" {
            self.identity_open = true;
            cx.notify();
            return;
        }
        if let Some(id) = finding.game_id.clone() {
            match finding.category.as_str() {
                "artwork" | "metadata" => self.fill_missing(vec![id], true),
                _ => {
                    self.open_game_details(id, cx);
                    return;
                }
            }
        } else if let Some(source) = &finding.source
            && let Ok(source) = Source::parse(source)
        {
            match (source, finding.repair) {
                (_, "common.import_updated_snapshot") => {
                    self.surface = Surface::Sources;
                    self.source_details = Some(source);
                }
                (Source::Steam, "common.retry_account_sync") => self.send(Command::SteamOwned),
                (Source::Amazon, "common.retry_cached_library_import") => {
                    self.send(Command::AmazonCached)
                }
                (Source::Itch, "common.retry_account_sync") => self.send(Command::ConnectAccount {
                    source: Source::Itch,
                    interactive: false,
                }),
                _ => self.send(Command::Scan(source)),
            }
        }
        cx.notify();
    }

    fn render_identity_review(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let candidates: Vec<_> = self
            .data
            .identity
            .candidates
            .iter()
            .filter(|c| self.identity_rejected || c.decision.as_deref() != Some("rejected"))
            .cloned()
            .collect();

        let mut card = surface_card(theme)
            .gap(SPACE_3)
            .child(
                div()
                    .text_size(px(18.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme.text)
                    .child(t!("health.cross_store_identity_review")),
            )
            .child(
                div()
                    .text_size(px(13.0))
                    .text_color(theme.text_muted)
                    .child(t!("health.suggestions_never_merge_games")),
            )
            .child(
                checkbox(
                    "identity-inc-rejected",
                    theme,
                    t!("health.include_rejected_relationships_allow"),
                    self.identity_rejected,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.identity_rejected = !this.identity_rejected;
                    cx.notify();
                })),
            )
            .when(self.data.identity.truncated, |d| {
                d.child(
                    div()
                        .text_size(px(12.5))
                        .text_color(theme.warning_text)
                        .child(t!("health.candidate_limits_reached_only_a")),
                )
            })
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme.text_muted)
                    .child(t!(
                        "health.candidates_indexed_comparisons",
                        candidates = candidates.len(),
                        comparisons = self.data.identity.comparisons
                    )),
            );

        let mut list = div()
            .id("identity-candidates-scroll")
            .flex()
            .flex_col()
            .gap(SPACE_1)
            .max_h(px(180.0))
            .overflow_y_scroll();

        for (idx, c) in candidates.iter().enumerate() {
            let key = (c.left.catalog_id.clone(), c.right.catalog_id.clone());
            let selected = self.identity_selected.as_ref() == Some(&key);
            list = list.child(
                btn_compact(
                    ("id-cand", idx),
                    theme,
                    format!(
                        "{} / {} · {} · {}",
                        c.left.title,
                        c.right.title,
                        c.confidence.label(),
                        decision_name(c.decision.as_deref())
                    ),
                    None,
                    selected,
                )
                .justify_start()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.identity_selected = Some(key.clone());
                    this.identity_confirm = false;
                    this.identity_keep_left = true;
                    cx.notify();
                })),
            );
        }
        card = card.child(list);

        if let Some(selected) = self.identity_selected.as_ref().and_then(|pair| {
            self.data
                .identity
                .candidates
                .iter()
                .find(|c| (&c.left.catalog_id, &c.right.catalog_id) == (&pair.0, &pair.1))
                .cloned()
        }) {
            let (into, other) = if self.identity_keep_left {
                (&selected.left.game_id, &selected.right.game_id)
            } else {
                (&selected.right.game_id, &selected.left.game_id)
            };
            let kept = self.data.games.iter().find(|g| &g.id == into);
            let moved = self.data.games.iter().find(|g| &g.id == other);

            let mut detail = div()
                .flex()
                .flex_col()
                .gap(SPACE_2)
                .p(SPACE_3)
                .rounded(RADIUS_MD)
                .bg(theme.extreme_bg)
                .border_1()
                .border_color(theme.border);

            for r in [&selected.left, &selected.right] {
                detail = detail.child(div().text_size(px(12.5)).text_color(theme.text).child(t!(
                    "health.id_installed_owned_subscription",
                    title = r.title,
                    source = r.source.name(),
                    source_id = r.source_id,
                    installed = r.installed,
                    owned = if r.owned {
                        t!("health.observed_positive")
                    } else {
                        "unknown"
                    },
                    subscription = if r.subscription {
                        t!("health.observed_access")
                    } else {
                        "unknown"
                    }
                )));
            }
            detail = detail.child(
                div()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme.accent)
                    .child(selected.confidence.label()),
            );
            for ev in &selected.evidence {
                detail = detail.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(theme.text_muted)
                        .child(ev.clone()),
                );
            }
            for conflict in &selected.conflicts {
                detail = detail.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(theme.error_text)
                        .child(conflict.clone()),
                );
            }

            detail = detail.child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(SPACE_2)
                    .child(
                        btn_compact(
                            "id-keep-left",
                            theme,
                            t!("health.keep_first_canonical_record"),
                            None,
                            self.identity_keep_left,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.identity_keep_left = true;
                            cx.notify();
                        })),
                    )
                    .child(
                        btn_compact(
                            "id-keep-right",
                            theme,
                            t!("health.keep_second_canonical_record"),
                            None,
                            !self.identity_keep_left,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.identity_keep_left = false;
                            cx.notify();
                        })),
                    ),
            );

            if let (Some(a), Some(b)) = (kept, moved) {
                detail = detail.child(div().text_size(px(12.5)).text_color(theme.text).child(t!(
                    "health.proposed_result_source_copies_launch",
                    title = a.title,
                    records = a.records.len() + b.records.len(),
                    profiles = a.profiles.len() + b.profiles.len()
                )));
            }

            let into_id = into.clone();
            let other_id = other.clone();
            let left_cat = selected.left.catalog_id.clone();
            let right_cat = selected.right.catalog_id.clone();
            let left_cat_later = left_cat.clone();
            let right_cat_later = right_cat.clone();
            let left_cat_clear = left_cat.clone();
            let right_cat_clear = right_cat.clone();

            detail = detail
                .child(
                    checkbox(
                        "id-confirm-merge",
                        theme,
                        t!("health.i_verified_these_are_the_same"),
                        self.identity_confirm,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.identity_confirm = !this.identity_confirm;
                        cx.notify();
                    })),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap(SPACE_2)
                        .when(self.identity_confirm, |d| {
                            d.child(
                                btn_primary(
                                    "id-merge-btn",
                                    theme,
                                    t!("health.confirm_same_game_merge"),
                                    None,
                                )
                                .h(px(32.0))
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.send(Command::Merge {
                                            into: into_id.clone(),
                                            other: other_id.clone(),
                                        });
                                        this.identity_confirm = false;
                                        cx.notify();
                                    },
                                )),
                            )
                        })
                        .child(
                            btn_standard(
                                "id-reject-btn",
                                theme,
                                t!("health.not_the_same_game"),
                                None,
                                false,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.send(Command::IdentityDecision {
                                        left: left_cat.clone(),
                                        right: right_cat.clone(),
                                        decision: Some("rejected".into()),
                                    });
                                    this.identity_confirm = false;
                                    cx.notify();
                                },
                            )),
                        )
                        .child(
                            btn_standard(
                                "id-later-btn",
                                theme,
                                t!("health.review_later"),
                                None,
                                false,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.send(Command::IdentityDecision {
                                        left: left_cat_later.clone(),
                                        right: right_cat_later.clone(),
                                        decision: Some("later".into()),
                                    });
                                    this.identity_confirm = false;
                                    cx.notify();
                                },
                            )),
                        )
                        .when(selected.decision.is_some(), |d| {
                            d.child(
                                btn_compact(
                                    "id-clear-btn",
                                    theme,
                                    t!("health.reconsider_clear_decision"),
                                    None,
                                    false,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.send(Command::IdentityDecision {
                                            left: left_cat_clear.clone(),
                                            right: right_cat_clear.clone(),
                                            decision: None,
                                        });
                                        this.identity_confirm = false;
                                        cx.notify();
                                    },
                                )),
                            )
                        }),
                );

            card = card.child(detail);
        }

        card
    }
}
