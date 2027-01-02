use crate::ui::names::{field_name, provider_name, scope_name, state_name};
use crate::ui::reach::Reach;
use crate::{
    ui::{
        BohcaApp,
        assets::Icon,
        components::{
            accordion_header, btn_compact, btn_danger, btn_icon, btn_primary, btn_standard,
            checkbox, modal_backdrop, page_header, pill, provider_mark, surface_card,
            surface_elevated,
        },
        settings::EMULATORS_TAB,
        state::{Surface, format_relative_time},
        theme::{
            GUTTER, RADIUS_MD, RADIUS_SM, SPACE_1, SPACE_2, SPACE_3, SPACE_4, SPACE_6,
            TITLEBAR_HEIGHT, ThemeTokens,
        },
    },
    worker::Command,
};
use bohca_core::t;
use bohca_core::{
    AccountState, ConnectionMode, ConnectionStatus, Source, StoreAccount, SyncRun, now,
};
use gpui::{Context, FontWeight, MouseButton, SharedString, Window, div, prelude::*, px};

pub(super) fn key_id(slot: &str) -> &str {
    if slot.starts_with("igdb_") {
        "igdb"
    } else {
        slot
    }
}

/// What to tell about an account. After every start its session counts as unchecked, which is
/// nothing the person has to do something about: until the check says otherwise, it is as good
/// as it was when its library was read.
pub(super) fn told_state(account: &StoreAccount, check: ConnectionStatus) -> AccountState {
    let last = if account.complete || account.mode == ConnectionMode::SteamApi {
        AccountState::Connected
    } else {
        AccountState::AuthenticatedLimited
    };
    match account.state {
        AccountState::Unsupported if account.mode == ConnectionMode::SteamApi => last,
        AccountState::NeedsUserAction if account.error.is_none() && account.last_sync.is_some() => {
            match check {
                ConnectionStatus::NeedsLogin => AccountState::Expired,
                ConnectionStatus::Unavailable => AccountState::TemporarilyUnavailable,
                _ => last,
            }
        }
        state => state,
    }
}

/// How an account is doing, and the colour for it.
pub(super) fn account_state(
    theme: &ThemeTokens,
    state: AccountState,
) -> (&'static str, gpui::Hsla) {
    let colour = match state {
        AccountState::Connected => theme.status_active,
        AccountState::Expired => theme.status_expired,
        _ => theme.text_muted,
    };
    let label = match state {
        AccountState::NotConnected => t!("sources.not_connected"),
        AccountState::Connecting => t!("sources.connecting"),
        AccountState::Connected => t!("common.connected"),
        AccountState::Refreshing => t!("sources.refreshing"),
        AccountState::Expired => t!("sources.expired"),
        AccountState::NeedsUserAction => t!("sources.needs_action"),
        AccountState::TemporarilyUnavailable => t!("sources.temporarily_unavailable"),
        AccountState::AuthenticatedLimited => t!("sources.limited"),
        AccountState::Unsupported => t!("sources.unsupported"),
    };
    (label, colour)
}

/// What is connected with a key instead of a sign-in.
fn has_key(id: &str) -> bool {
    matches!(
        id,
        "steamgriddb" | "igdb" | "steam_key" | "itch_key" | "retro_key" | "itad_key"
    )
}

pub(super) fn source_health_id(source: Source) -> &'static str {
    match source {
        Source::Steam => "steam_key",
        Source::Itch => "itch_key",
        _ => source.key(),
    }
}

fn freshness(id: &str) -> i64 {
    match id {
        "hltb" => 6 * 60 * 60,
        // Nothing checks it in between; see `connection_health::start`.
        "xbox" => i64::MAX,
        _ => 15 * 60,
    }
}

fn checked_ago(time: i64) -> String {
    let age = (now() - time).max(0);
    match age {
        0..60 => t!("sources.checked_just_now").into(),
        60..3600 => t!("sources.checked_min_ago", minutes = age / 60),
        _ => t!("sources.checked_h_ago", hours = age / 3600),
    }
}

impl BohcaApp {
    pub(super) fn told_account(&self, account: &StoreAccount) -> AccountState {
        told_state(
            account,
            self.current_connection_status(source_health_id(account.source)),
        )
    }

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
        if has_key(id) {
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
                            t!("sources.offline_mode_is_active_remote").into()
                        } else if self.connection_health.is_empty() {
                            t!("sources.no_configured_providers_have_been").into()
                        } else {
                            t!(
                                "sources.active_needing_attention",
                                active = active_n,
                                issues = issues_n
                            )
                        }),
                )
                .child(
                    btn_compact(
                        SharedString::from(format!("{id_prefix}-check-now")),
                        theme,
                        if checking {
                            t!("common.checking")
                        } else {
                            t!("common.check_now")
                        },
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
                                    .flex_wrap()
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
                                let label = if has_key(&hid) {
                                    t!("sources.update_key")
                                } else {
                                    t!("sources.reconnect")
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
                                        t!("sources.retry_check"),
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
            let state = self.told_account(account);
            let (state_label, status_color) = account_state(theme, state);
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
                            .child(t!(
                                "sources.last_synced",
                                when = account.last_sync.map_or_else(
                                    || t!("sources.never").into(),
                                    format_relative_time
                                )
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
                            t!("sources.sync_itch_io_library")
                        } else {
                            t!("sources.sign_in_with_itch_io_oauth")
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
                        t!("sources.add_itch_io_api_key"),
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
                        t!("sources.open_itch_io_api_keys_page"),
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
                            t!("common.cancel"),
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
                            t!("sources.disconnect"),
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
                        t!("sources.itch_io_token_or_personal_api")
                    } else {
                        t!("sources.configure_your_itch_io_oauth_client")
                    }),
            );
        }

        let mut row = div().flex().flex_row().flex_wrap().gap(SPACE_2);
        row = row
            .child(
                btn_standard(
                    SharedString::from(format!("{id_prefix}-signin-{}", source.key())),
                    theme,
                    if native {
                        t!("sources.sign_in")
                    } else {
                        t!("sources.sign_in_sync")
                    },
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
                        t!("sources.verify_saved_session")
                    } else {
                        t!("sources.sync_library")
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
                        t!("sources.signed_in_verify"),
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
                        t!("common.cancel"),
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
                        t!("sources.disconnect"),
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
            Source::Steam => Some(t!("sources.openid_verifies_your_steamid_owned")),
            Source::Amazon => Some(t!("sources.live_amazon_game_library_a_first")),
            Source::Xbox => Some(t!("sources.microsoft_store_licenses_and_pc_game")),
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
            .pt(px(TITLEBAR_HEIGHT + 12.0))
            .px(px(GUTTER))
            .gap(SPACE_6)
            .overflow_hidden()
            .child(
                page_header(
                    theme,
                    t!("common.connections"),
                    t!("sources.sign_in_to_your_stores_and"),
                )
                .child(
                    btn_standard(
                        "sources-check-all",
                        theme,
                        t!("sources.check_all_connections"),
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
                        t!("common.connection_health"),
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
        inner = inner
            .child(cards_grid)
            .child(self.render_achievement_sources(theme, cx));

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
            .track_scroll(&self.sources_scroll)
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
            Source::Manual => t!("sources.add_a_windows_executable_and_manage"),
            Source::Emulated => t!("sources.console_games_from_your_folders"),
            Source::Steam => t!("sources.owned_library_api_installed_games_and"),
            Source::Epic => t!("sources.epic_account_library_and_installed"),
            Source::Gog => t!("sources.gog_account_library_local_games_and"),
            Source::Xbox => t!("sources.microsoft_store_licenses_and_pc_game_2"),
            Source::Amazon => t!("sources.amazon_game_library_and_installed_game"),
            Source::Itch => t!("sources.itch_io_api_oauth_and_installed"),
            Source::Ubisoft | Source::Ea | Source::BattleNet => {
                t!("sources.installed_and_from_galaxy")
            }
            Source::Others => t!("connectors.others_found_on_this_pc"),
            Source::Rockstar => t!("sources.local_installations_and_client_launch"),
        };

        let status_badge = if is_account {
            self.render_connection_badge(theme, source_health_id(source))
                .into_any_element()
        } else if matches!(source, Source::Manual | Source::Emulated) {
            pill(
                t!("sources.local_manual"),
                theme.text_muted,
                theme.extreme_bg,
            )
            .into_any_element()
        } else {
            pill(
                t!("sources.local_client"),
                theme.text_muted,
                theme.extreme_bg,
            )
            .into_any_element()
        };

        let mut footer = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .flex_wrap()
            .gap(SPACE_2)
            .mt_auto();

        let mut left_actions = div()
            .flex()
            .flex_row()
            .items_center()
            .flex_wrap()
            .gap(SPACE_1);
        if is_account {
            if is_signed_in {
                left_actions = left_actions
                    .child(
                        btn_compact(
                            SharedString::from(format!("src-sync-{}", source.key())),
                            theme,
                            if busy {
                                t!("sources.busy")
                            } else {
                                t!("sources.sync")
                            },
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
                            t!("sources.reconnect"),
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
                        t!("sources.sign_in"),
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
                .named(t!("reach.check_again"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.settings.offline {
                        this.send(Command::CheckConnections(Some(
                            source_health_id(source).into(),
                        )));
                    }
                    cx.notify();
                })),
            );
        } else if source == Source::Emulated {
            left_actions = left_actions.child(
                btn_compact("src-emulators", theme, t!("sources.set_up"), None, true).on_click(
                    cx.listener(|this, _, _, cx| this.open_settings_tab(EMULATORS_TAB, cx)),
                ),
            );
        } else if source == Source::Manual {
            left_actions = left_actions.child(
                btn_compact("src-add-manual", theme, t!("sources.add_game"), None, true).on_click(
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
                    if busy {
                        t!("sources.scanning")
                    } else {
                        t!("sources.scan")
                    },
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
                t!("common.details"),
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
            .min_h(px(220.0))
            .gap(SPACE_2)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    // A long state goes below a long name instead of out of the card.
                    .flex_wrap()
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
                    .flex_wrap()
                    .gap(SPACE_2)
                    .child(pill(
                        t!("sources.in_library", owned = owned),
                        theme.text_muted,
                        theme.extreme_bg,
                    ))
                    .child(pill(
                        t!("common.installed_2", installed = installed),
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
                t!("sources.recent_synchronization_history"),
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
                .child(t!("sources.newest_100_operations_counts_describe")),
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
                        format!(
                            "#{} {} / {} · {}",
                            run.id,
                            provider_name(&run.source),
                            scope_name(&run.scope),
                            state_name(&run.state)
                        ),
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
                            .child(t!(
                                "sources.started_finished",
                                started = format_relative_time(run.started),
                                finished = run.finished.map_or_else(
                                    || t!("sources.in_progress").into(),
                                    format_relative_time
                                )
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
                            .child(t!("sources.legacy_v0_2_history_field_level")),
                    );
                } else if self.history_fields.is_empty() {
                    row = row.child(
                        div()
                            .text_size(px(12.0))
                            .text_color(theme.text_muted)
                            .child(t!("sources.no_field_changes_on_this_page")),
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
                                            change.title,
                                            change.source_id,
                                            field_name(&change.field)
                                        )),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(theme.text_muted)
                                        .child(t!(
                                            "sources.field_change",
                                            previous = change
                                                .previous
                                                .as_deref()
                                                .unwrap_or(t!("sources.absent")),
                                            current = change
                                                .current
                                                .as_deref()
                                                .unwrap_or(t!("sources.absent")),
                                            number = idx + 1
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
                                        t!("sources.first_page"),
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
                                        t!("sources.next_100_field_changes"),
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
                    t!("sources.in_library", owned = owned),
                    theme.text,
                    theme.extreme_bg,
                ))
                .child(pill(
                    t!("common.installed_2", installed = installed),
                    theme.installed_green,
                    theme.extreme_bg,
                ))
                .when_some(state, |d, st| {
                    d.child(pill(
                        t!("sources.state_state", state = state_name(&st.state)),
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
                            .child(t!("sources.account_access")),
                    )
                    .child(self.render_account_access(theme, source, "src-modal", cx)),
            );
        }

        // Action bar inside source details
        let mut actions = div().flex().flex_row().flex_wrap().gap(SPACE_2);
        if source == Source::Manual {
            actions = actions.child(
                btn_primary("src-mod-add", theme, t!("sources.add_game"), None).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.send(Command::PickExecutable(None));
                        cx.notify();
                    }),
                ),
            );
        } else {
            actions = actions.child(
                btn_standard(
                    "src-mod-scan",
                    theme,
                    t!("sources.scan_local_installations"),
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
                    t!("sources.sync_steam_account_library"),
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
                    t!("common.choose_installed_windows_apps"),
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
                    t!("sources.import_amazon_cached_account_library"),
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
                    t!("sources.inspect_last_operation"),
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
        if source == Source::Steam {
            body = body.child(self.render_steam_family(theme, cx));
        }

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
                            t!("sources.allow_large_removals_on_next_rescan"),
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
                                t!("sources.rescan_and_allow_large_removals"),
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
                            t!("sources.advanced_import_an_existing_json"),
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
                                        t!("sources.choose_json_snapshot"),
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
                                                t!(
                                                    "sources.source_snapshot",
                                                    source = source.name()
                                                )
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
                                    btn_standard(
                                        "src-mod-close",
                                        theme,
                                        t!("common.close"),
                                        None,
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.source_details = None;
                                            cx.notify();
                                        },
                                    )),
                                ),
                        )
                        .child(body),
                ),
        )
    }
}

fn sync_summary(run: &SyncRun) -> String {
    t!(
        "sources.added_updated_unchanged_unavailable",
        added = run.added,
        changed = run.changed,
        unchanged = run.unchanged,
        unavailable = run.unavailable
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unchecked_account_is_no_alarm() {
        let mut account = StoreAccount {
            source: Source::Epic,
            account_key: "epic:1".into(),
            label: "Someone".into(),
            state: AccountState::NeedsUserAction,
            last_sync: Some(1),
            mode: ConnectionMode::EpicNative,
            identity_kind: "provider_id".into(),
            verified_at: None,
            complete: true,
            error: None,
        };
        let told = told_state(&account, ConnectionStatus::Unchecked);
        assert_eq!(told, AccountState::Connected);
        let told = told_state(&account, ConnectionStatus::NeedsLogin);
        assert_eq!(told, AccountState::Expired);
        // It was never read, or something did go wrong.
        account.last_sync = None;
        let told = told_state(&account, ConnectionStatus::Unchecked);
        assert_eq!(told, AccountState::NeedsUserAction);
        account.last_sync = Some(1);
        account.error = Some("refused".into());
        let told = told_state(&account, ConnectionStatus::Active);
        assert_eq!(told, AccountState::NeedsUserAction);
    }
}
