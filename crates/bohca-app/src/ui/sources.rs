use crate::{
    ui::{
        BohcaApp,
        assets::Icon,
        components::{
            accordion_header, btn_compact, btn_danger, btn_icon, btn_primary, btn_standard,
            checkbox, modal_backdrop, pill, provider_mark, surface_card, surface_elevated,
        },
        state::{Surface, format_relative_time},
        theme::{RADIUS_MD, RADIUS_SM, SPACE_1, SPACE_2, SPACE_3, SPACE_4, SPACE_5, ThemeTokens},
    },
    worker::Command,
};
use bohca_core::{ConnectionStatus, Source, SyncRun, now};
use gpui::{Context, FontWeight, MouseButton, SharedString, Window, div, prelude::*, px};

pub(super) fn key_id(slot: &str) -> &str {
    if slot.starts_with("igdb_") {
        "igdb"
    } else {
        slot
    }
}

pub(super) fn source_health_id(source: Source) -> &'static str {
    match source {
        Source::Steam => "steam_key",
        Source::Itch => "itch_key",
        _ => source.key(),
    }
}

fn freshness(id: &str) -> i64 {
    if id == "hltb" { 6 * 60 * 60 } else { 15 * 60 }
}

fn checked_ago(time: i64) -> String {
    let age = (now() - time).max(0);
    match age {
        0..60 => "Checked just now".into(),
        60..3600 => format!("Checked {} min ago", age / 60),
        _ => format!("Checked {} h ago", age / 3600),
    }
}

impl BohcaApp {
    pub(super) fn current_connection_status(&self, id: &str) -> ConnectionStatus {
        if self.settings.offline {
            return ConnectionStatus::Offline;
        }
        self.connection_health
            .get(id)
            .map_or(ConnectionStatus::Unchecked, |h| {
                if h.status == ConnectionStatus::Active && now() - h.checked_at > freshness(id) {
                    ConnectionStatus::Unchecked
                } else {
                    h.status
                }
            })
    }

    pub(super) fn render_connection_badge(&self, theme: &ThemeTokens, id: &str) -> gpui::Div {
        let status = self.current_connection_status(id);
        let (label, fg, bg) = theme.connection_colors(status);
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(5.0))
            .px(px(7.0))
            .py(px(3.0))
            .rounded(RADIUS_SM)
            .bg(bg)
            .child(div().size(px(6.0)).rounded(px(3.0)).bg(fg))
            .child(
                div()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(fg)
                    .child(label),
            )
    }

    pub(super) fn connection_repair(&mut self, id: &str, source: Option<Source>) {
        if matches!(id, "steamgriddb" | "igdb" | "steam_key" | "itch_key") {
            self.surface = Surface::Settings;
            self.settings_section = 2;
            self.notifications_open = false;
        } else if let Some(source) = source {
            self.send(Command::ConnectAccount {
                source,
                interactive: true,
            });
        }
    }

    pub(super) fn render_connection_overview(
        &self,
        theme: &ThemeTokens,
        all: bool,
        id_prefix: &'static str,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let checking = self
            .connection_health
            .values()
            .any(|h| h.status == ConnectionStatus::Checking);

        let mut items: Vec<_> = self
            .connection_health
            .values()
            .filter(|h| {
                all || matches!(
                    self.current_connection_status(&h.id),
                    ConnectionStatus::NeedsLogin | ConnectionStatus::Unavailable
                )
            })
            .cloned()
            .collect();

        items.sort_by_key(|h| match self.current_connection_status(&h.id) {
            ConnectionStatus::NeedsLogin => 0,
            ConnectionStatus::Unavailable => 1,
            ConnectionStatus::Unchecked => 2,
            ConnectionStatus::Checking => 3,
            ConnectionStatus::Offline => 4,
            ConnectionStatus::Active => 5,
        });

        let active_n = self
            .connection_health
            .keys()
            .filter(|id| self.current_connection_status(id) == ConnectionStatus::Active)
            .count();
        let issues_n = self
            .connection_health
            .keys()
            .filter(|id| {
                matches!(
                    self.current_connection_status(id),
                    ConnectionStatus::NeedsLogin | ConnectionStatus::Unavailable
                )
            })
            .count();

        let mut container = div().flex().flex_col().w_full().gap(SPACE_2).child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap(SPACE_2)
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(theme.text_muted)
                        .child(if self.settings.offline {
                            "Offline mode is active; remote connection checks are paused.".into()
                        } else if self.connection_health.is_empty() {
                            "No configured providers have been checked yet.".into()
                        } else {
                            format!("{active_n} active · {issues_n} needing attention")
                        }),
                )
                .child(
                    btn_compact(
                        SharedString::from(format!("{id_prefix}-check-now")),
                        theme,
                        if checking { "Checking…" } else { "Check now" },
                        Some(Icon::Refresh),
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        if !this.settings.offline {
                            this.send(Command::CheckConnections(None));
                        }
                        cx.notify();
                    })),
                ),
        );

        for (idx, health) in items.into_iter().enumerate() {
            let status = self.current_connection_status(&health.id);
            let hid = health.id.clone();
            let hsource = health.source;
            let hid_retry = health.id.clone();
            let needs_repair = matches!(status, ConnectionStatus::NeedsLogin);
            let retryable = matches!(
                status,
                ConnectionStatus::Unavailable | ConnectionStatus::Unchecked
            );

            container = container.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap(SPACE_2)
                    .p(SPACE_2)
                    .rounded(RADIUS_MD)
                    .bg(theme.extreme_bg)
                    .border_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .flex_1()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(SPACE_2)
                                    .child(
                                        div()
                                            .text_size(px(13.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme.text)
                                            .child(health.label.clone()),
                                    )
                                    .child(self.render_connection_badge(theme, &health.id)),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(theme.text_muted)
                                    .child(format!(
                                        "{} · {}",
                                        health.message,
                                        checked_ago(health.checked_at)
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(SPACE_1)
                            .when(needs_repair, |d| {
                                let label = if matches!(
                                    hid.as_str(),
                                    "steamgriddb" | "igdb" | "steam_key" | "itch_key"
                                ) {
                                    "Update key"
                                } else {
                                    "Reconnect"
                                };
                                d.child(
                                    btn_compact(
                                        SharedString::from(format!("{id_prefix}-fix-{idx}")),
                                        theme,
                                        label,
                                        None,
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            this.connection_repair(&hid, hsource);
                                            cx.notify();
                                        },
                                    )),
                                )
                            })
                            .when(retryable && !self.settings.offline, |d| {
                                d.child(
                                    btn_compact(
                                        SharedString::from(format!("{id_prefix}-retry-{idx}")),
                                        theme,
                                        "Retry check",
                                        None,
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            this.send(Command::CheckConnections(Some(
                                                hid_retry.clone(),
                                            )));
                                            cx.notify();
                                        },
                                    )),
                                )
                            }),
                    ),
            );
        }

        container
    }

    pub(super) fn render_account_access(
        &self,
        theme: &ThemeTokens,
        source: Source,
        id_prefix: &'static str,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let native = source == Source::Steam;
        let busy = self.account_busy.contains(&source);
        let source_busy = self
            .data
            .sources
            .iter()
            .any(|s| s.source == source.key() && s.state == "running");

        let mut block = div().flex().flex_col().w_full().gap(SPACE_2);

        if let Some(account) = self.data.accounts.iter().find(|a| a.source == source) {
            let status_color = match account.state {
                bohca_core::AccountState::Connected => theme.status_active,
                bohca_core::AccountState::Expired => theme.status_expired,
                _ => theme.text_muted,
            };
            let state_label = match account.state {
                bohca_core::AccountState::NotConnected => "Not connected",
                bohca_core::AccountState::Connecting => "Connecting",
                bohca_core::AccountState::Connected => "Connected",
                bohca_core::AccountState::Refreshing => "Refreshing",
                bohca_core::AccountState::Expired => "Expired",
                bohca_core::AccountState::NeedsUserAction => "Needs action",
                bohca_core::AccountState::TemporarilyUnavailable => "Temporarily unavailable",
                bohca_core::AccountState::AuthenticatedLimited => "Limited",
                bohca_core::AccountState::Unsupported => "Unsupported",
            };
            block = block.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_wrap()
                    .gap(SPACE_2)
                    .child(pill(
                        format!("{} ({})", account.label, state_label),
                        status_color,
                        theme.extreme_bg,
                    ))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(theme.text_muted)
                            .child(format!(
                                "Last synced: {}",
                                account
                                    .last_sync
                                    .map_or_else(|| "Never".into(), format_relative_time)
                            )),
                    ),
            );
        }

        if let Some(progress) = self.account_progress.get(&source) {
            block = block.child(
                div()
                    .text_size(px(12.5))
                    .text_color(theme.text_muted)
                    .child(progress.message.clone()),
            );
        }

        if source == Source::Itch {
            let has_key = self.credentials.get("itch_key").copied().unwrap_or(false);
            let has_oauth = !self.settings.itch_client_id.trim().is_empty();

            let mut row = div().flex().flex_row().flex_wrap().gap(SPACE_2);
            if has_key || has_oauth {
                row = row.child(
                    btn_standard(
                        SharedString::from(format!("{id_prefix}-itch-sync")),
                        theme,
                        if has_key {
                            "Sync itch.io library"
                        } else {
                            "Sign in with itch.io (OAuth)"
                        },
                        None,
                        false,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !busy && !source_busy && !this.settings.offline {
                            this.send(Command::ConnectAccount {
                                source,
                                interactive: !has_key,
                            });
                            cx.notify();
                        }
                    })),
                );
            } else {
                row = row.child(
                    btn_standard(
                        SharedString::from(format!("{id_prefix}-itch-key")),
                        theme,
                        "Add itch.io API key",
                        None,
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.surface = Surface::Settings;
                        this.settings_section = 2;
                        this.secret_slot = "itch_key".into();
                        cx.notify();
                    })),
                );
            }
            row = row
                .child(
                    btn_compact(
                        SharedString::from(format!("{id_prefix}-itch-open-keys")),
                        theme,
                        "Open itch.io API keys page",
                        Some(Icon::External),
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.send(Command::OpenItchApiKeys);
                        cx.notify();
                    })),
                )
                .when(busy, |d| {
                    d.child(
                        btn_compact(
                            SharedString::from(format!("{id_prefix}-itch-cancel")),
                            theme,
                            "Cancel",
                            None,
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.send(Command::CancelSource(source));
                            cx.notify();
                        })),
                    )
                })
                .when(!busy && !source_busy, |d| {
                    d.child(
                        btn_compact(
                            SharedString::from(format!("{id_prefix}-itch-disconnect")),
                            theme,
                            "Disconnect",
                            None,
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.send(Command::DisconnectAccount(source));
                            cx.notify();
                        })),
                    )
                });

            return block.child(row).child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme.text_muted)
                    .child(if has_key {
                        "itch.io token or personal API key is saved in Windows Credential Manager (slot: itch_key). Sync verifies your profile and fetches all owned download keys."
                    } else {
                        "Configure your itch.io OAuth Client ID (OAuth 2.0 Authorization Code + PKCE S256) in Settings → General, or save a personal API key under Settings → Metadata & keys → itch.io API key."
                    }),
            );
        }

        let mut row = div().flex().flex_row().flex_wrap().gap(SPACE_2);
        row = row
            .child(
                btn_standard(
                    SharedString::from(format!("{id_prefix}-signin-{}", source.key())),
                    theme,
                    if native { "Sign in" } else { "Sign in & sync" },
                    None,
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !busy && !source_busy && !this.settings.offline {
                        this.send(if native {
                            Command::NativeAccount {
                                source,
                                interactive: Some(true),
                            }
                        } else {
                            Command::ConnectAccount {
                                source,
                                interactive: true,
                            }
                        });
                        cx.notify();
                    }
                })),
            )
            .child(
                btn_standard(
                    SharedString::from(format!("{id_prefix}-verify-{}", source.key())),
                    theme,
                    if native {
                        "Verify saved session"
                    } else {
                        "Sync library"
                    },
                    None,
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !busy && !source_busy && !this.settings.offline {
                        this.send(if native {
                            Command::NativeAccount {
                                source,
                                interactive: Some(false),
                            }
                        } else {
                            Command::ConnectAccount {
                                source,
                                interactive: false,
                            }
                        });
                        cx.notify();
                    }
                })),
            )
            .when(source == Source::Gog && busy, |d| {
                d.child(
                    btn_primary(
                        SharedString::from(format!("{id_prefix}-gog-verify")),
                        theme,
                        "Signed in — verify",
                        None,
                    )
                    .h(px(33.0))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.send(Command::VerifyGog);
                        cx.notify();
                    })),
                )
            })
            .when(busy, |d| {
                d.child(
                    btn_compact(
                        SharedString::from(format!("{id_prefix}-cancel-{}", source.key())),
                        theme,
                        "Cancel",
                        None,
                        false,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.send(Command::CancelSource(source));
                        cx.notify();
                    })),
                )
            })
            .when(!busy && !source_busy, |d| {
                d.child(
                    btn_compact(
                        SharedString::from(format!("{id_prefix}-disconnect-{}", source.key())),
                        theme,
                        "Disconnect",
                        None,
                        false,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.send(if native {
                            Command::NativeAccount {
                                source,
                                interactive: None,
                            }
                        } else {
                            Command::DisconnectAccount(source)
                        });
                        cx.notify();
                    })),
                )
            });

        block = block.child(row);

        let note = match source {
            Source::Steam => Some(
                "OpenID verifies your SteamID. Owned-library sync still uses your Steam API key and privacy settings.",
            ),
            Source::Amazon => Some(
                "Live Amazon game library. A first-time connection may require signing in again to register BOHCA's device session.",
            ),
            Source::Xbox => Some(
                "Microsoft Store licenses and PC Game Pass / Ultimate access are synchronized separately. Subscription access expires locally after 24 hours without a new verification.",
            ),
            _ => None,
        };
        if let Some(note) = note {
            block = block.child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme.text_muted)
                    .child(note),
            );
        }

        block
    }

    pub(super) fn render_sources(
        &mut self,
        theme: &ThemeTokens,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let root = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .p(SPACE_5)
            .gap(SPACE_3)
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap(SPACE_3)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(22.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme.text)
                                    .child("Connections & Store Accounts"),
                            )
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(theme.text_muted)
                                    .child("Manage your game storefront accounts, library synchronizations, and local discovery."),
                            ),
                    )
                    .child(
                        btn_standard(
                            "sources-check-all",
                            theme,
                            "Check all connections",
                            Some(Icon::Refresh),
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            if !this.settings.offline {
                                this.send(Command::CheckConnections(None));
                            }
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

        // Connection health accordion
        inner = inner.child(
            surface_card(theme)
                .gap(SPACE_2)
                .child(
                    accordion_header(
                        "sources-conn-acc",
                        theme,
                        "Connection health",
                        self.sources_conn_open,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.sources_conn_open = !this.sources_conn_open;
                        cx.notify();
                    })),
                )
                .when(self.sources_conn_open, |d| {
                    d.child(self.render_connection_overview(theme, true, "src-health", cx))
                }),
        );

        // 11 Source cards responsive grid
        let mut cards_grid = div().flex().flex_row().flex_wrap().gap(SPACE_3).w_full();
        for source in Source::ALL {
            cards_grid = cards_grid.child(self.render_source_card(theme, source, cx));
        }
        inner = inner.child(cards_grid);

        // Recent synchronization history accordion
        inner = inner.child(self.render_sync_history_section(theme, cx));

        let scroll = div()
            .id("sources-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .pr(SPACE_1)
            .child(inner);

        root.child(scroll)
    }

    fn render_source_card(
        &self,
        theme: &ThemeTokens,
        source: Source,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let (owned, installed, _) = self
            .data
            .counts
            .get(source.key())
            .copied()
            .unwrap_or((0, 0, 0));
        let is_account = matches!(
            source,
            Source::Steam
                | Source::Epic
                | Source::Gog
                | Source::Amazon
                | Source::Xbox
                | Source::Itch
        );
        let is_signed_in = self.data.accounts.iter().any(|a| a.source == source);
        let busy = self.account_busy.contains(&source)
            || self
                .data
                .sources
                .iter()
                .any(|s| s.source == source.key() && s.state == "running");

        let capability_blurb = match source {
            Source::Manual => "Add a Windows executable and manage launch profiles.",
            Source::Steam => "Owned-library API, installed games and Steam launch.",
            Source::Epic => "Epic account library and installed-game discovery.",
            Source::Gog => "GOG account library, local games and executable launch.",
            Source::Xbox => "Microsoft Store licenses and PC Game Pass access.",
            Source::Amazon => "Amazon game library and installed game launch.",
            Source::Itch => "itch.io API/OAuth and installed butler games.",
            Source::Ubisoft | Source::BattleNet | Source::Ea | Source::Rockstar => {
                "Local installations and client launch."
            }
        };

        let status_badge = if is_account {
            self.render_connection_badge(theme, source_health_id(source))
                .into_any_element()
        } else if source == Source::Manual {
            pill("Local manual", theme.text_muted, theme.extreme_bg).into_any_element()
        } else {
            pill("Local client", theme.text_muted, theme.extreme_bg).into_any_element()
        };

        let mut footer = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(SPACE_2)
            .mt_auto();

        let mut left_actions = div().flex().flex_row().items_center().gap(SPACE_1);
        if is_account {
            if is_signed_in {
                left_actions = left_actions
                    .child(
                        btn_compact(
                            SharedString::from(format!("src-sync-{}", source.key())),
                            theme,
                            if busy { "Busy…" } else { "Sync" },
                            None,
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !busy && !this.settings.offline {
                                if source == Source::Steam {
                                    this.send(Command::SteamOwned);
                                } else {
                                    this.send(Command::ConnectAccount {
                                        source,
                                        interactive: false,
                                    });
                                }
                                cx.notify();
                            }
                        })),
                    )
                    .child(
                        btn_compact(
                            SharedString::from(format!("src-reconn-{}", source.key())),
                            theme,
                            "Reconnect",
                            None,
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !busy && !this.settings.offline {
                                if source == Source::Steam {
                                    this.send(Command::NativeAccount {
                                        source,
                                        interactive: Some(true),
                                    });
                                } else if source == Source::Itch {
                                    this.surface = Surface::Settings;
                                    this.settings_section = 2;
                                } else {
                                    this.send(Command::ConnectAccount {
                                        source,
                                        interactive: true,
                                    });
                                }
                                cx.notify();
                            }
                        })),
                    );
            } else {
                left_actions = left_actions.child(
                    btn_compact(
                        SharedString::from(format!("src-signin-{}", source.key())),
                        theme,
                        "Sign in",
                        None,
                        true,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !busy && !this.settings.offline {
                            if source == Source::Steam {
                                this.send(Command::NativeAccount {
                                    source,
                                    interactive: Some(true),
                                });
                            } else if source == Source::Itch {
                                this.surface = Surface::Settings;
                                this.settings_section = 2;
                            } else {
                                this.send(Command::ConnectAccount {
                                    source,
                                    interactive: true,
                                });
                            }
                            cx.notify();
                        }
                    })),
                );
            }
            left_actions = left_actions.child(
                btn_icon(
                    SharedString::from(format!("src-health-{}", source.key())),
                    theme,
                    Icon::Refresh,
                    27.0,
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.settings.offline {
                        this.send(Command::CheckConnections(Some(
                            source_health_id(source).into(),
                        )));
                    }
                    cx.notify();
                })),
            );
        } else if source == Source::Manual {
            left_actions = left_actions.child(
                btn_compact("src-add-manual", theme, "+ Add game", None, true).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.send(Command::PickExecutable(None));
                        cx.notify();
                    }),
                ),
            );
        } else {
            left_actions = left_actions.child(
                btn_compact(
                    SharedString::from(format!("src-scan-{}", source.key())),
                    theme,
                    if busy { "Scanning…" } else { "Scan" },
                    Some(Icon::Refresh),
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !busy {
                        this.send(Command::Scan(source));
                        cx.notify();
                    }
                })),
            );
        }

        footer = footer.child(left_actions).child(
            btn_compact(
                SharedString::from(format!("src-details-{}", source.key())),
                theme,
                "Details",
                None,
                false,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.source_details = Some(source);
                this.removal_confirm = None;
                this.source_import_open = false;
                cx.notify();
            })),
        );

        surface_card(theme)
            .flex_1()
            .min_w(px(310.0))
            .h(px(220.0))
            .gap(SPACE_2)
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
                            .child(provider_mark(source, 28.0, theme.text_muted))
                            .child(
                                div()
                                    .text_size(px(16.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme.text)
                                    .child(source.name()),
                            ),
                    )
                    .child(status_badge),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(SPACE_2)
                    .child(pill(
                        format!("{owned} in library"),
                        theme.text_muted,
                        theme.extreme_bg,
                    ))
                    .child(pill(
                        format!("{installed} installed"),
                        if installed > 0 {
                            theme.installed_green
                        } else {
                            theme.text_muted
                        },
                        theme.extreme_bg,
                    )),
            )
            .child(
                div()
                    .text_size(px(13.0))
                    .text_color(theme.text_muted)
                    .child(capability_blurb),
            )
            .child(footer)
    }

    fn render_sync_history_section(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut card = surface_card(theme).gap(SPACE_2).child(
            accordion_header(
                "sources-sync-history-acc",
                theme,
                "Recent synchronization history",
                self.sync_history_open,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.sync_history_open = !this.sync_history_open;
                cx.notify();
            })),
        );

        if !self.sync_history_open {
            return card;
        }

        card = card.child(
            div()
                .text_size(px(12.0))
                .text_color(theme.text_muted)
                .child("Newest 100 operations. Counts describe records; unavailable counts records that lost their last observed installation."),
        );

        for run in self.data.history.clone() {
            let selected = self.history_run == Some(run.id);
            let run_id = run.id;
            let mut row = div()
                .flex()
                .flex_col()
                .gap(SPACE_1)
                .p(SPACE_2)
                .rounded(RADIUS_MD)
                .bg(theme.extreme_bg)
                .border_1()
                .border_color(if selected { theme.accent } else { theme.border })
                .child(
                    btn_compact(
                        ("sync-run", run_id as usize),
                        theme,
                        format!("#{} {} / {} · {}", run.id, run.source, run.scope, run.state),
                        None,
                        selected,
                    )
                    .justify_start()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_sync(run_id);
                        cx.notify();
                    })),
                );

            if selected {
                row = row
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(theme.text)
                            .child(sync_summary(&run)),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(theme.text_muted)
                            .child(format!(
                                "Started: {} · Finished: {}",
                                format_relative_time(run.started),
                                run.finished
                                    .map_or_else(|| "In progress".into(), format_relative_time)
                            )),
                    )
                    .when_some(run.error.clone(), |d, err| {
                        d.child(
                            div()
                                .text_size(px(12.0))
                                .text_color(theme.error_text)
                                .child(err),
                        )
                    });

                if run.count_version == 1 {
                    row = row.child(
                        div()
                            .text_size(px(12.0))
                            .text_color(theme.text_muted)
                            .child("Legacy v0.2 history: field-level details were not recorded."),
                    );
                } else if self.history_fields.is_empty() {
                    row = row.child(
                        div()
                            .text_size(px(12.0))
                            .text_color(theme.text_muted)
                            .child("No field changes on this page."),
                    );
                } else {
                    for (idx, (_, change)) in self.history_fields.iter().take(40).enumerate() {
                        row = row.child(
                            div()
                                .flex()
                                .flex_col()
                                .p(SPACE_1)
                                .rounded(RADIUS_SM)
                                .bg(theme.faint_bg)
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.text)
                                        .child(format!(
                                            "{} · {} · {}",
                                            change.title, change.source_id, change.field
                                        )),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(theme.text_muted)
                                        .child(format!(
                                            "{} -> {} (cat #{})",
                                            change.previous.as_deref().unwrap_or("absent"),
                                            change.current.as_deref().unwrap_or("absent"),
                                            idx + 1
                                        )),
                                ),
                        );
                    }
                    row = row.child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(SPACE_2)
                            .when(self.history_after > 0, |d| {
                                d.child(
                                    btn_compact(
                                        "sync-first-page",
                                        theme,
                                        "First page",
                                        None,
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            this.select_sync(run_id);
                                            cx.notify();
                                        },
                                    )),
                                )
                            })
                            .when(self.history_fields.len() == 100, |d| {
                                let next_after = self.history_fields.last().map_or(0, |v| v.0);
                                d.child(
                                    btn_compact(
                                        "sync-next-page",
                                        theme,
                                        "Next 100 field changes",
                                        None,
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            this.history_after = next_after;
                                            this.history_fields.clear();
                                            this.send(Command::SyncFields {
                                                run: run_id,
                                                after: next_after,
                                            });
                                            cx.notify();
                                        },
                                    )),
                                )
                            }),
                    );
                }
            }
            card = card.child(row);
        }

        card
    }

    pub(super) fn render_source_details_modal(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        let source = self.source_details?;
        let (owned, installed, _) = self
            .data
            .counts
            .get(source.key())
            .copied()
            .unwrap_or((0, 0, 0));
        let is_account = matches!(
            source,
            Source::Steam
                | Source::Epic
                | Source::Gog
                | Source::Amazon
                | Source::Xbox
                | Source::Itch
        );
        let state = self.data.sources.iter().find(|s| s.source == source.key());
        let last_run = self.data.history.iter().find(|r| r.source == source.key());
        let allow_removal = self.removal_confirm == Some(source);

        let mut body = div()
            .id("source-details-scroll")
            .flex()
            .flex_col()
            .gap(SPACE_3)
            .max_h(px(540.0))
            .overflow_y_scroll()
            .pr(SPACE_1);

        body = body.child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(SPACE_2)
                .child(pill(
                    format!("{owned} in library"),
                    theme.text,
                    theme.extreme_bg,
                ))
                .child(pill(
                    format!("{installed} installed"),
                    theme.installed_green,
                    theme.extreme_bg,
                ))
                .when_some(state, |d, st| {
                    d.child(pill(
                        format!("State: {}", st.state),
                        theme.text_muted,
                        theme.extreme_bg,
                    ))
                }),
        );

        if is_account {
            body = body.child(
                surface_card(theme)
                    .gap(SPACE_2)
                    .child(
                        div()
                            .text_size(px(15.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child("Account access"),
                    )
                    .child(self.render_account_access(theme, source, "src-modal", cx)),
            );
        }

        // Action bar inside source details
        let mut actions = div().flex().flex_row().flex_wrap().gap(SPACE_2);
        if source == Source::Manual {
            actions = actions.child(
                btn_primary("src-mod-add", theme, "+ Add game", None).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.send(Command::PickExecutable(None));
                        cx.notify();
                    },
                )),
            );
        } else {
            actions = actions.child(
                btn_standard(
                    "src-mod-scan",
                    theme,
                    "Scan local installations",
                    Some(Icon::Refresh),
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.send(Command::Scan(source));
                    cx.notify();
                })),
            );
        }
        if source == Source::Steam {
            actions = actions.child(
                btn_standard(
                    "src-mod-steam-owned",
                    theme,
                    "Sync Steam account library",
                    None,
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.send(Command::SteamOwned);
                    cx.notify();
                })),
            );
        }
        if source == Source::Xbox {
            actions = actions.child(
                btn_standard(
                    "src-mod-xbox-pkgs",
                    theme,
                    "Choose installed Windows apps",
                    None,
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.send(Command::Packages);
                    cx.notify();
                })),
            );
        }
        if source == Source::Amazon {
            actions = actions.child(
                btn_standard(
                    "src-mod-amazon-cached",
                    theme,
                    "Import Amazon cached account library",
                    None,
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.send(Command::AmazonCached);
                    cx.notify();
                })),
            );
        }
        if let Some(run) = last_run {
            let rid = run.id;
            actions = actions.child(
                btn_compact(
                    "src-mod-inspect-last",
                    theme,
                    "Inspect last operation",
                    None,
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select_sync(rid);
                    this.sync_history_open = true;
                    this.source_details = None;
                    cx.notify();
                })),
            );
        }
        body = body.child(actions);

        // Large-removal confirmation rescan
        if source != Source::Manual {
            body = body.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_wrap()
                    .gap(SPACE_2)
                    .child(
                        checkbox(
                            "src-mod-allow-removal",
                            theme,
                            "Allow large removals on next rescan",
                            allow_removal,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.removal_confirm = if allow_removal { None } else { Some(source) };
                            cx.notify();
                        })),
                    )
                    .when(allow_removal, |d| {
                        d.child(
                            btn_danger(
                                "src-mod-scan-confirmed",
                                theme,
                                "Rescan and allow large removals",
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.send(Command::ScanConfirmed(source));
                                    this.removal_confirm = None;
                                    cx.notify();
                                },
                            )),
                        )
                    }),
            );
        }

        // Epic / GOG JSON snapshot import
        if matches!(source, Source::Epic | Source::Gog) {
            body = body.child(
                surface_card(theme)
                    .gap(SPACE_2)
                    .child(
                        accordion_header(
                            "src-mod-import-acc",
                            theme,
                            "Advanced: import an existing JSON snapshot (unverified)",
                            self.source_import_open,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.source_import_open = !this.source_import_open;
                            cx.notify();
                        })),
                    )
                    .when(self.source_import_open, |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(SPACE_2)
                                .child(div().w(px(260.0)).child(self.account_label_input.clone()))
                                .child(
                                    btn_standard(
                                        "src-mod-import-json",
                                        theme,
                                        "Choose JSON snapshot…",
                                        None,
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            let label = this
                                                .account_label_input
                                                .read(cx)
                                                .text()
                                                .trim()
                                                .to_string();
                                            let final_label = if label.is_empty() {
                                                format!("{} Snapshot", source.name())
                                            } else {
                                                label
                                            };
                                            this.send(Command::ImportAccount {
                                                source,
                                                label: final_label,
                                            });
                                            cx.notify();
                                        },
                                    )),
                                ),
                        )
                    }),
            );
        }

        Some(
            modal_backdrop("source-details-backdrop")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.source_details = None;
                        cx.notify();
                    }),
                )
                .child(
                    surface_elevated(theme)
                        .w(px(740.0))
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
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(SPACE_2)
                                        .child(provider_mark(source, 28.0, theme.text_muted))
                                        .child(
                                            div()
                                                .text_size(px(19.0))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(theme.text)
                                                .child(source.name()),
                                        ),
                                )
                                .child(
                                    btn_standard("src-mod-close", theme, "Close", None, false)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.source_details = None;
                                            cx.notify();
                                        })),
                                ),
                        )
                        .child(body),
                ),
        )
    }
}

fn sync_summary(run: &SyncRun) -> String {
    format!(
        "Added {} · Updated {} · Unchanged {} · Unavailable {}",
        run.added, run.changed, run.unchanged, run.unavailable
    )
}
