use crate::{
    ui::{
        BohcaApp,
        assets::Icon,
        components::{
            accordion_header, btn_compact, btn_danger, btn_primary, btn_primary_md, btn_standard,
            checkbox, icon_svg, pill, progress_bar, provider_mark, section_group, surface_card,
        },
        sources::key_id,
        state::{SETUP_STEPS, Surface},
        theme::{
            RADIUS_MD, RADIUS_PILL, RADIUS_SM, SPACE_1, SPACE_2, SPACE_3, SPACE_4, SPACE_5,
            ThemeTokens,
        },
    },
    worker::Command,
};
use bohca_core::{
    GameAmbienceMode, SavedFilter, Source, ThemeMode, ThemePalette, TrailerAutoplayMode,
};
use gpui::{
    ClipboardItem, Context, FontWeight, SharedString, Window, WindowAppearance, div, img,
    prelude::*, px,
};
use std::{collections::HashMap, path::PathBuf};

const SETTINGS_TABS: [(&str, Icon); 6] = [
    ("General", Icon::Filter),
    ("Accounts", Icon::Connections),
    ("Metadata & keys", Icon::Collections),
    ("Library & storage", Icon::Library),
    ("Background jobs", Icon::Download),
    ("Setup", Icon::Repair),
];

const CREDENTIAL_SLOTS: [(&str, &str, &str); 5] = [
    (
        "steamgriddb",
        "SteamGridDB API key",
        "https://www.steamgriddb.com/profile/preferences/api",
    ),
    (
        "igdb_client_id",
        "IGDB / Twitch Client ID",
        "https://dev.twitch.tv/console/apps",
    ),
    (
        "igdb_token",
        "IGDB / Twitch access token",
        "https://dev.twitch.tv/docs/authentication/getting-tokens-oauth/#client-credentials-grant-flow",
    ),
    (
        "steam_key",
        "Steam Web API key",
        "https://steamcommunity.com/dev/apikey",
    ),
    (
        "itch_key",
        "itch.io personal API key",
        "https://itch.io/user/settings/api-keys",
    ),
];

const MARKET_PRESETS: [(&str, &str); 10] = [
    ("US", "United States"),
    ("GB", "United Kingdom"),
    ("DE", "Germany"),
    ("FR", "France"),
    ("TR", "Turkey"),
    ("CA", "Canada"),
    ("AU", "Australia"),
    ("JP", "Japan"),
    ("BR", "Brazil"),
    ("PL", "Poland"),
];

struct SetupKeySpec {
    slot: &'static str,
    title: &'static str,
    subtitle: &'static str,
    url: &'static str,
    logo_asset: Option<&'static str>,
}

impl BohcaApp {
    pub(super) fn render_settings(
        &self,
        theme: &ThemeTokens,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut nav_rail = div()
            .flex()
            .flex_col()
            .w(px(196.0))
            .flex_shrink_0()
            .h_full()
            .bg(theme.sidebar_bg)
            .border_r_1()
            .border_color(theme.border_subtle)
            .p(SPACE_3)
            .gap(SPACE_1)
            .child(
                div()
                    .px(SPACE_2)
                    .pb(SPACE_2)
                    .text_size(px(11.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme.text_muted)
                    .child("SETTINGS"),
            );

        for (idx, &(label, icon)) in SETTINGS_TABS.iter().enumerate() {
            let active = self.settings_section == idx;
            let hover_bg = theme.widget_hover_weak_bg;
            let mut item = div()
                .id(("settings-tab", idx))
                .relative()
                .flex()
                .flex_row()
                .items_center()
                .gap(SPACE_2)
                .h(px(34.0))
                .px(SPACE_3)
                .rounded(RADIUS_MD)
                .cursor_pointer()
                .text_size(px(13.0))
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                });
            if active {
                item = item.bg(theme.selection_bg).text_color(theme.text).child(
                    div()
                        .absolute()
                        .left(px(3.0))
                        .w(px(3.0))
                        .h(px(16.0))
                        .rounded(px(2.0))
                        .bg(theme.accent),
                );
            } else {
                item = item
                    .text_color(theme.text_muted)
                    .hover(move |s| s.bg(hover_bg));
            }
            nav_rail = nav_rail.child(
                item.on_click(cx.listener(move |this, _, _, cx| {
                    this.settings_section = idx;
                    cx.notify();
                }))
                .child(icon_svg(
                    icon,
                    16.0,
                    if active {
                        theme.accent_text
                    } else {
                        theme.text_muted
                    },
                ))
                .child(label),
            );
        }

        let section_title = SETTINGS_TABS
            .get(self.settings_section)
            .map_or("General", |&(label, _)| label);

        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .flex_wrap()
            .gap(SPACE_3)
            .child(
                div()
                    .text_size(px(20.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme.text)
                    .child(section_title),
            )
            .child(
                btn_standard(
                    "settings-back-lib",
                    theme,
                    "Library",
                    Some(Icon::Back),
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.surface = Surface::Library;
                    cx.notify();
                })),
            );

        let content = match self.settings_section {
            1 => self.render_settings_accounts(theme, cx).into_any_element(),
            2 => self.render_settings_keys(theme, cx).into_any_element(),
            3 => self.render_settings_storage(theme, cx).into_any_element(),
            4 => self.render_settings_jobs(theme, cx).into_any_element(),
            5 => self.render_setup_wizard(theme, cx).into_any_element(),
            _ => self.render_settings_general(theme, cx).into_any_element(),
        };

        div()
            .flex()
            .flex_row()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .child(nav_rail)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .p(SPACE_5)
                    .gap(SPACE_4)
                    .overflow_hidden()
                    .child(header)
                    .child(
                        div()
                            .id("settings-scroll")
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .overflow_y_scroll()
                            .pr(SPACE_1)
                            .child(
                                div()
                                    .w_full()
                                    .max_w(px(920.0))
                                    .flex()
                                    .flex_col()
                                    .flex_shrink_0()
                                    .gap(SPACE_4)
                                    .child(content),
                            ),
                    ),
            )
    }

    fn render_setup_wizard(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> gpui::Div {
        let step = self.settings.setup_step.min(SETUP_STEPS.len() - 1);
        let progress = (step + 1) as f32 / SETUP_STEPS.len() as f32;

        let mut step_pills = div().flex().flex_row().flex_wrap().gap(SPACE_1);
        for (i, title) in SETUP_STEPS.iter().enumerate() {
            step_pills = step_pills.child(
                btn_compact(
                    ("setup-jump", i),
                    theme,
                    format!("{}. {title}", i + 1),
                    None,
                    i == step,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.advance_setup(i);
                    cx.notify();
                })),
            );
        }

        let header = div()
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_wrap()
                    .gap(SPACE_2)
                    .child(
                        div()
                            .px(px(10.0))
                            .py(px(3.0))
                            .rounded(RADIUS_PILL)
                            .bg(theme.selection_bg)
                            .text_size(px(11.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.warning_text)
                            .child("SETUP WIZARD"),
                    )
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(theme.text_muted)
                            .child(
                                "Configure accounts, metadata providers, and game scanning at your own pace.",
                            ),
                    ),
            )
            .child(
                div()
                    .text_size(px(20.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme.text)
                    .child(format!(
                        "Step {} of {}: {}",
                        step + 1,
                        SETUP_STEPS.len(),
                        SETUP_STEPS[step]
                    )),
            )
            .child(progress_bar(theme, progress, 6.0))
            .child(step_pills);

        let body: gpui::Div = match step {
            0 => section_group(
                theme,
                "Welcome to BOHCA Launcher",
                "All your games. One bundle. Local-first, offline-safe, and non-destructive.",
            )
            .child(
                div()
                    .text_size(px(13.5))
                    .text_color(theme.text)
                    .child(
                        "BOHCA keeps your library in a single local SQLite database on this PC. You can connect storefronts, add artwork/metadata keys, or skip straight to your library at any time.",
                    ),
            ),
            1 => self.setup_account_step(
                theme,
                Source::Steam,
                "Verify your Steam identity via OpenID or scan local Steam library folders.",
                cx,
            ),
            2 => self.setup_account_step(
                theme,
                Source::Epic,
                "Sign in to Epic Games inside an isolated BOHCA WebView2 session.",
                cx,
            ),
            3 => self.setup_account_step(
                theme,
                Source::Gog,
                "Sign in to GOG Galaxy to synchronize your GOG library.",
                cx,
            ),
            4 => self
                .setup_account_step(
                    theme,
                    Source::Xbox,
                    "Sign in with Microsoft/Xbox to sync store licenses and Game Pass.",
                    cx,
                )
                .child(self.render_market_selector(theme, "setup", cx)),
            5 => self.setup_account_step(
                theme,
                Source::Amazon,
                "Sign in to Amazon Games or import your cached Amazon launcher library.",
                cx,
            ),
            6 => self.setup_key_step(
                theme,
                &SetupKeySpec {
                    slot: "steamgriddb",
                    title: "Cover artwork (SteamGridDB)",
                    subtitle: "SteamGridDB provides crisp covers, heroes, logos, and icons.",
                    url: "https://www.steamgriddb.com/profile/preferences/api",
                    logo_asset: Some("providers/steamgriddb.svg"),
                },
                cx,
            ),
            7 => div()
                .flex()
                .flex_col()
                .gap(SPACE_3)
                .child(self.setup_key_step(
                    theme,
                    &SetupKeySpec {
                        slot: "igdb_client_id",
                        title: "Game information · Client ID (IGDB / Twitch)",
                        subtitle: "IGDB uses your own Twitch application. Register an application, then save its Client ID.",
                        url: "https://dev.twitch.tv/console/apps",
                        logo_asset: Some("providers/twitch.svg"),
                    },
                    cx,
                ))
                .child(self.setup_key_step(
                    theme,
                    &SetupKeySpec {
                        slot: "igdb_token",
                        title: "Game information · Access token",
                        subtitle: "Save your Twitch app access token. Keep your Client Secret out of BOHCA.",
                        url: "https://dev.twitch.tv/docs/authentication/getting-tokens-oauth/#client-credentials-grant-flow",
                        logo_asset: None,
                    },
                    cx,
                )),
            8 => self
                .setup_key_step(
                    theme,
                    &SetupKeySpec {
                        slot: "steam_key",
                        title: "Steam account inventory",
                        subtitle: "Steam OpenID identifies your account. Listing owned games also needs your Steam Web API key and SteamID64.",
                        url: "https://steamcommunity.com/dev/apikey",
                        logo_asset: Some("providers/steam.svg"),
                    },
                    cx,
                )
                .child(
                    surface_card(theme)
                        .gap(SPACE_2)
                        .child(
                            div()
                                .text_size(px(13.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                .child("SteamID64"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(SPACE_2)
                                .child(div().w(px(300.0)).child(self.steam_id_input.clone()))
                                .child(
                                    btn_standard("setup-save-steam-id", theme, "Save Steam ID", None, false)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.settings.steam_id =
                                                this.steam_id_input.read(cx).text().trim().to_string();
                                            this.send(Command::Settings(this.settings.clone()));
                                            cx.notify();
                                        })),
                                ),
                        ),
                ),
            9 => {
                let mut discover = section_group(
                    theme,
                    "Discover local games",
                    "Scan local storefront folders or import installed Windows apps.",
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap(SPACE_2)
                        .children([
                            (Source::Steam, "Scan Steam"),
                            (Source::Epic, "Scan Epic"),
                            (Source::Gog, "Scan GOG"),
                            (Source::Amazon, "Scan Amazon"),
                            (Source::Ubisoft, "Scan Ubisoft"),
                            (Source::BattleNet, "Scan Battle.net"),
                            (Source::Ea, "Scan EA App"),
                            (Source::Rockstar, "Scan Rockstar"),
                        ]
                        .into_iter()
                        .map(|(src, label)| {
                            btn_standard(
                                SharedString::from(format!("setup-scan-{}", src.key())),
                                theme,
                                label,
                                Some(Icon::Refresh),
                                false,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.send(Command::Scan(src));
                                cx.notify();
                            }))
                        }))
                        .child(
                            btn_standard(
                                "setup-xbox-pkgs",
                                theme,
                                "Choose installed Windows apps",
                                None,
                                false,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.send(Command::Packages);
                                cx.notify();
                            })),
                        ),
                )
                .child(
                    checkbox(
                        "setup-sync-on-start",
                        theme,
                        "Discover Steam installations when BOHCA starts",
                        self.settings.sync_on_start,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings.sync_on_start = !this.settings.sync_on_start;
                        this.send(Command::Settings(this.settings.clone()));
                        cx.notify();
                    })),
                );

                discover = discover.child(
                    accordion_header(
                        "setup-itch-acc",
                        theme,
                        "Optional: itch.io library & OAuth",
                        self.setup_itch_open,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.setup_itch_open = !this.setup_itch_open;
                        cx.notify();
                    })),
                );
                if self.setup_itch_open {
                    discover = discover.child(self.render_account_access(
                        theme,
                        Source::Itch,
                        "setup-itch",
                        cx,
                    ));
                }
                discover
            }
            _ => section_group(
                theme,
                "Setup complete",
                "You're ready to explore your unified game library.",
            )
            .child(
                div()
                    .text_size(px(13.5))
                    .text_color(theme.text)
                    .child(format!(
                        "Currently tracked: {} games across {} sources.",
                        self.data.games.len(),
                        self.data.sources.len()
                    )),
            )
            .child(
                div().flex().child(
                    btn_primary("setup-open-library", theme, "Open My Library", Some(Icon::Library))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.settings.setup_complete = true;
                            this.settings_section = 0;
                            this.send(Command::Settings(this.settings.clone()));
                            this.surface = Surface::Library;
                            cx.notify();
                        })),
                ),
            ),
        };

        let next_title = SETUP_STEPS.get(step + 1).copied();
        let footer = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .flex_wrap()
            .gap(SPACE_2)
            .p(SPACE_3)
            .rounded(RADIUS_MD)
            .bg(theme.faint_bg)
            .border_1()
            .border_color(theme.border)
            .child(
                btn_standard("setup-prev", theme, "Back", Some(Icon::Back), false).when(
                    step > 0,
                    |b| {
                        b.on_click(cx.listener(move |this, _, _, cx| {
                            this.advance_setup(step.saturating_sub(1));
                            cx.notify();
                        }))
                    },
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(SPACE_2)
                    .child(
                        btn_standard("setup-skip", theme, "Skip this step", None, false).on_click(
                            cx.listener(move |this, _, _, cx| {
                                if step + 1 < SETUP_STEPS.len() {
                                    this.advance_setup(step + 1);
                                } else {
                                    this.settings.setup_complete = true;
                                    this.send(Command::Settings(this.settings.clone()));
                                    this.surface = Surface::Library;
                                }
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        btn_primary_md(
                            "setup-next",
                            theme,
                            match next_title {
                                Some(next) => format!("Continue to {next}"),
                                None => "Finish Setup".into(),
                            },
                            Some(Icon::Forward),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if step + 1 < SETUP_STEPS.len() {
                                this.advance_setup(step + 1);
                            } else {
                                this.settings.setup_complete = true;
                                this.send(Command::Settings(this.settings.clone()));
                                this.surface = Surface::Library;
                            }
                            cx.notify();
                        })),
                    ),
            );

        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(SPACE_4)
            .child(header)
            .child(body)
            .child(footer)
    }

    fn setup_account_step(
        &self,
        theme: &ThemeTokens,
        source: Source,
        subtitle: &'static str,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        surface_card(theme)
            .gap(SPACE_3)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_3)
                    .child(provider_mark(source, 32.0, theme.text_muted))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(19.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme.text)
                                    .child(source.name()),
                            )
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(theme.text_muted)
                                    .child(subtitle),
                            ),
                    ),
            )
            .child(self.render_account_access(theme, source, "setup-acct", cx))
    }

    fn setup_key_step(
        &self,
        theme: &ThemeTokens,
        spec: &SetupKeySpec,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let slot = spec.slot;
        let title = spec.title;
        let subtitle = spec.subtitle;
        let logo_asset = spec.logo_asset;
        let saved = self.credentials.get(slot).copied().unwrap_or(false);
        let url_open = spec.url.to_string();
        let url_copy = spec.url.to_string();

        surface_card(theme)
            .gap(SPACE_3)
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
                            .gap(SPACE_3)
                            .when_some(logo_asset, |d, path| {
                                d.child(img(SharedString::from(path)).size(px(32.0)))
                            })
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_size(px(18.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(theme.text)
                                            .child(title),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .text_color(theme.text_muted)
                                            .child(subtitle),
                                    ),
                            ),
                    )
                    .child(self.render_connection_badge(theme, key_id(slot))),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(SPACE_2)
                    .child(pill(
                        if saved {
                            "Saved in Windows Credential Manager"
                        } else {
                            "Not configured"
                        },
                        if saved {
                            theme.installed_green
                        } else {
                            theme.text_muted
                        },
                        theme.extreme_bg,
                    ))
                    .child(
                        btn_compact(
                            SharedString::from(format!("setup-open-{slot}")),
                            theme,
                            "Open key page",
                            Some(Icon::External),
                            false,
                        )
                        .on_click(cx.listener(move |_this, _, _, cx| {
                            cx.open_url(&url_open);
                        })),
                    )
                    .child(
                        btn_compact(
                            SharedString::from(format!("setup-copy-{slot}")),
                            theme,
                            "Copy link",
                            None,
                            false,
                        )
                        .on_click(cx.listener(move |_this, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(url_copy.clone()));
                        })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_2)
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(240.0))
                            .child(self.secret_value_input.clone()),
                    )
                    .child(
                        btn_primary(
                            SharedString::from(format!("setup-save-{slot}")),
                            theme,
                            "Save securely",
                            None,
                        )
                        .h(px(33.0))
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                let val =
                                    this.secret_value_input.read(cx).text().trim().to_string();
                                if !val.is_empty() {
                                    this.send(Command::Secret {
                                        slot: slot.into(),
                                        value: val,
                                    });
                                    this.secret_value_input
                                        .update(cx, |i, cx| i.clear(window, cx));
                                    cx.notify();
                                }
                            },
                        )),
                    )
                    .when(saved, |d| {
                        d.child(
                            btn_danger(
                                SharedString::from(format!("setup-rm-{slot}")),
                                theme,
                                "Remove",
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.send(Command::RemoveSecret(slot.into()));
                                    cx.notify();
                                },
                            )),
                        )
                    }),
            )
    }

    fn render_settings_accounts(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> gpui::Div {
        let mut col = div().flex().flex_col().w_full().gap(SPACE_4).child(
            section_group(
                theme,
                "Connection health",
                "Live verification status for accounts and metadata providers",
            )
            .child(self.render_connection_overview(theme, true, "set-acct", cx)),
        );

        for source in [
            Source::Steam,
            Source::Epic,
            Source::Gog,
            Source::Xbox,
            Source::Amazon,
            Source::Itch,
        ] {
            col = col.child(
                surface_card(theme)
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
                                    .child(provider_mark(source, 24.0, theme.text_muted))
                                    .child(
                                        div()
                                            .text_size(px(16.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(theme.text)
                                            .child(source.name()),
                                    ),
                            )
                            .child(
                                btn_compact(
                                    SharedString::from(format!("acct-src-det-{}", source.key())),
                                    theme,
                                    "Source details",
                                    None,
                                    false,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.source_details = Some(source);
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .child(self.render_account_access(theme, source, "set-acct", cx)),
            );
        }

        col = col.child(
            section_group(
                theme,
                "Local launcher clients",
                "Scan local installations for clients without API sign-in",
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(SPACE_2)
                    .children(
                        [
                            Source::Ubisoft,
                            Source::BattleNet,
                            Source::Ea,
                            Source::Rockstar,
                        ]
                        .into_iter()
                        .map(|src| {
                            btn_standard(
                                SharedString::from(format!("acct-scan-{}", src.key())),
                                theme,
                                format!("Scan {}", src.name()),
                                Some(Icon::Refresh),
                                false,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.send(Command::Scan(src));
                                    cx.notify();
                                },
                            ))
                        }),
                    )
                    .child(
                        btn_primary_md(
                            "acct-open-sources",
                            theme,
                            "Open Sources & library synchronization",
                            None,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.surface = Surface::Sources;
                            cx.notify();
                        })),
                    ),
            ),
        );

        col
    }

    fn render_settings_general(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> gpui::Div {
        let mut mode_row = div().flex().flex_row().flex_wrap().gap(SPACE_2);
        for mode in ThemeMode::ALL {
            let active = self.settings.theme_mode == mode;
            mode_row = mode_row.child(
                btn_standard(
                    SharedString::from(format!("theme-mode-{}", mode.label())),
                    theme,
                    mode.label(),
                    None,
                    active,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.settings.theme_mode = mode;
                    this.settings.dark_mode = mode != ThemeMode::Light;
                    this.refresh_theme(window.appearance(), cx);
                    this.send(Command::Settings(this.settings.clone()));
                    cx.notify();
                })),
            );
        }

        let mut palette_grid = div().flex().flex_row().flex_wrap().gap(SPACE_2);
        let swatch_mode = if theme.dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        let swatch_appearance = if theme.dark {
            WindowAppearance::Dark
        } else {
            WindowAppearance::Light
        };
        for palette in ThemePalette::ALL {
            let active = self.settings.theme_palette == palette;
            let preview_tokens = ThemeTokens::resolve_with_system(
                swatch_mode,
                palette,
                swatch_appearance,
                &self.system_theme,
            );
            let hover_bg = theme.widget_hover_bg;
            palette_grid = palette_grid.child(
                div()
                    .id(SharedString::from(format!("palette-{}", palette.label())))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_2)
                    .px(SPACE_3)
                    .py(px(7.0))
                    .rounded(RADIUS_MD)
                    .bg(if active {
                        theme.selection_bg
                    } else {
                        theme.widget_weak_bg
                    })
                    .border_1()
                    .border_color(if active {
                        theme.accent
                    } else {
                        theme.border_subtle
                    })
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.settings.theme_palette = palette;
                        this.refresh_theme(window.appearance(), cx);
                        this.send(Command::Settings(this.settings.clone()));
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(3.0))
                            .px(px(4.0))
                            .py(px(3.0))
                            .rounded(px(6.0))
                            .bg(preview_tokens.panel_fill)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .child(
                                div()
                                    .size(px(10.0))
                                    .rounded(px(5.0))
                                    .bg(preview_tokens.accent),
                            )
                            .child(
                                div()
                                    .w(px(6.0))
                                    .h(px(10.0))
                                    .rounded(px(2.0))
                                    .bg(preview_tokens.faint_bg),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(theme.text)
                            .child(palette.label()),
                    ),
            );
        }

        let mut ambience_row = div().flex().flex_row().flex_wrap().gap(SPACE_2);
        for mode in GameAmbienceMode::ALL {
            let active = self.settings.game_ambience == mode;
            ambience_row = ambience_row.child(
                btn_compact(
                    SharedString::from(format!("game-ambience-{}", mode.label())),
                    theme,
                    mode.label(),
                    None,
                    active,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings.game_ambience = mode;
                    this.send(Command::Settings(this.settings.clone()));
                    cx.notify();
                })),
            );
        }

        let mut autoplay_row = div().flex().flex_row().flex_wrap().gap(SPACE_2);
        for mode in TrailerAutoplayMode::ALL {
            let active = self.settings.trailer_autoplay == mode;
            autoplay_row = autoplay_row.child(
                btn_compact(
                    SharedString::from(format!("trailer-autoplay-{}", mode.label())),
                    theme,
                    mode.label(),
                    None,
                    active,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings.trailer_autoplay = mode;
                    this.send(Command::Settings(this.settings.clone()));
                    cx.notify();
                })),
            );
        }

        let appearance = section_group(
            theme,
            "Appearance",
            "Theme mode, color palette, game page ambience, and trailer behavior",
        )
        .child(
            div()
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text)
                .child("Theme mode"),
        )
        .child(mode_row)
        .child(
            div()
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text)
                .child("Color palette"),
        )
        .child(palette_grid)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .p(SPACE_2)
                .rounded(RADIUS_SM)
                .bg(theme.extreme_bg)
                .child(
                    div()
                        .text_size(px(12.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text)
                        .child("Game page ambience"),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(theme.text_muted)
                        .child("Tint each game page using dominant and accent colors extracted from its hero, cover, or logo"),
                )
                .child(ambience_row),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .p(SPACE_2)
                .rounded(RADIUS_SM)
                .bg(theme.extreme_bg)
                .child(
                    div()
                        .text_size(px(12.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text)
                        .child("Embedded trailer autoplay"),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(theme.text_muted)
                        .child("Control whether storefront trailers play inline automatically (always starts muted)"),
                )
                .child(autoplay_row),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .p(SPACE_2)
                .rounded(RADIUS_SM)
                .bg(theme.extreme_bg)
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(theme.text)
                        .child("Display refresh"),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(theme.text_muted)
                        .child("Native display vsync (GPUI)"),
                ),
        )
        .child(
            checkbox(
                "set-hide-dups",
                theme,
                "Hide duplicate entries by source priority (Steam → Xbox → Epic → GOG)",
                self.settings.hide_lower_priority_duplicates,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings.hide_lower_priority_duplicates =
                    !this.settings.hide_lower_priority_duplicates;
                this.refilter();
                this.send(Command::Settings(this.settings.clone()));
                cx.notify();
            })),
        );

        let connectivity = section_group(
            theme,
            "Startup & connectivity",
            "Store region, system tray behavior, startup checks, and offline mode",
        )
        .child(self.render_market_selector(theme, "gen", cx))
        .child(
            checkbox(
                "set-min-tray",
                theme,
                "Minimize to system tray on close",
                self.minimize_to_tray,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.minimize_to_tray = !this.minimize_to_tray;
                cx.notify();
            })),
        )
        .child(
            checkbox(
                "set-sync-start",
                theme,
                "Discover Steam installations when BOHCA starts",
                self.settings.sync_on_start,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings.sync_on_start = !this.settings.sync_on_start;
                this.send(Command::Settings(this.settings.clone()));
                cx.notify();
            })),
        )
        .child(
            checkbox(
                "set-conn-start",
                theme,
                "Check configured provider connections on startup",
                self.settings.check_connections_on_start,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings.check_connections_on_start =
                    !this.settings.check_connections_on_start;
                this.send(Command::Settings(this.settings.clone()));
                cx.notify();
            })),
        )
        .child(
            checkbox(
                "set-offline",
                theme,
                "Offline mode (do not contact remote providers)",
                self.settings.offline,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings.offline = !this.settings.offline;
                this.send(Command::Settings(this.settings.clone()));
                cx.notify();
            })),
        );

        let care = section_group(
            theme,
            "Automatic library care",
            "Control background artwork, descriptions, and HowLongToBeat lookups",
        )
        .child(
            checkbox(
                "set-auto-meta",
                theme,
                "Automatically download missing artwork & game information",
                self.settings.automatic_metadata,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings.automatic_metadata = !this.settings.automatic_metadata;
                this.send(Command::Settings(this.settings.clone()));
                cx.notify();
            })),
        )
        .child(
            checkbox(
                "set-auto-hltb",
                theme,
                "Automatically look up HowLongToBeat completion estimates",
                self.settings.automatic_hltb,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings.automatic_hltb = !this.settings.automatic_hltb;
                this.send(Command::Settings(this.settings.clone()));
                cx.notify();
            })),
        )
        .when(self.settings.jobs_paused, |d| {
            d.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .p(SPACE_2)
                    .rounded(RADIUS_MD)
                    .bg(theme.extreme_bg)
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(theme.text_muted)
                            .child("Background downloads are currently paused."),
                    )
                    .child(
                        btn_compact(
                            "set-resume-jobs",
                            theme,
                            "Resume background downloads",
                            None,
                            true,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.send(Command::PauseJobs(false));
                            cx.notify();
                        })),
                    ),
            )
        });

        let steam_itch = section_group(
            theme,
            "Steam & itch.io options",
            "SteamID64, custom Steam library roots, and itch.io OAuth client ID",
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(SPACE_1)
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(theme.text_muted)
                        .child("SteamID64"),
                )
                .child(
                    div()
                        .w(px(340.0))
                        .max_w_full()
                        .child(self.steam_id_input.clone()),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(SPACE_1)
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(theme.text_muted)
                        .child("Additional Steam library folders (one absolute path per line)"),
                )
                .child(self.steam_roots_input.clone()),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(SPACE_1)
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(theme.text_muted)
                        .child("itch.io OAuth Client ID (optional)"),
                )
                .child(
                    div()
                        .w(px(340.0))
                        .max_w_full()
                        .child(self.itch_client_id_input.clone()),
                ),
        )
        .child(div().pt(SPACE_1).child(
            btn_primary("set-save-general", theme, "Save general settings", None).on_click(
                cx.listener(|this, _, _, cx| {
                    let roots: Vec<PathBuf> = this
                        .steam_roots_input
                        .read(cx)
                        .text()
                        .lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty())
                        .map(PathBuf::from)
                        .collect();
                    if roots.iter().all(|p| p.is_absolute()) {
                        this.settings.steam_id =
                            this.steam_id_input.read(cx).text().trim().to_string();
                        this.settings.steam_roots = roots;
                        this.settings.itch_client_id =
                            this.itch_client_id_input.read(cx).text().trim().to_string();
                        let market = this
                            .store_market_input
                            .read(cx)
                            .text()
                            .trim()
                            .to_uppercase();
                        if market.len() == 2 {
                            this.settings.store_market = market;
                        }
                        this.send(Command::Settings(this.settings.clone()));
                    } else {
                        this.error = Some("Steam roots must be absolute paths".into());
                    }
                    cx.notify();
                }),
            ),
        ));

        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(SPACE_4)
            .child(appearance)
            .child(connectivity)
            .child(care)
            .child(steam_itch)
    }

    fn render_market_selector(
        &self,
        theme: &ThemeTokens,
        id_prefix: &'static str,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let mut presets = div().flex().flex_row().flex_wrap().gap(SPACE_1);
        for (code, _label) in MARKET_PRESETS {
            let active = self.settings.store_market.eq_ignore_ascii_case(code);
            presets = presets.child(
                btn_compact(
                    SharedString::from(format!("{id_prefix}-mkt-{code}")),
                    theme,
                    code,
                    None,
                    active,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings.store_market = code.into();
                    this.store_market_input
                        .update(cx, |i, cx| i.set_text(code, cx));
                    this.send(Command::Settings(this.settings.clone()));
                    cx.notify();
                })),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap(SPACE_1)
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(theme.text_muted)
                    .child("Microsoft Store region (2-letter ISO code)"),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(SPACE_2)
                    .child(div().w(px(72.0)).child(self.store_market_input.clone()))
                    .child(presets),
            )
    }

    fn render_settings_keys(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> gpui::Div {
        let mut status_list = div().flex().flex_col().gap(SPACE_2);
        for (slot, label, url) in CREDENTIAL_SLOTS {
            let saved = self.credentials.get(slot).copied().unwrap_or(false);
            let active_slot = self.secret_slot == slot;
            let url_open = url.to_string();

            status_list = status_list.child(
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
                    .border_color(if active_slot {
                        theme.accent
                    } else {
                        theme.border
                    })
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .flex_wrap()
                            .gap(SPACE_2)
                            .child(
                                btn_compact(
                                    SharedString::from(format!("key-select-{slot}")),
                                    theme,
                                    label,
                                    None,
                                    active_slot,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.secret_slot = slot.into();
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(pill(
                                if saved { "Saved" } else { "Missing" },
                                if saved {
                                    theme.installed_green
                                } else {
                                    theme.text_muted
                                },
                                theme.faint_bg,
                            ))
                            .child(self.render_connection_badge(theme, key_id(slot))),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(SPACE_1)
                            .child(
                                btn_compact(
                                    SharedString::from(format!("key-open-{slot}")),
                                    theme,
                                    "Get key",
                                    Some(Icon::External),
                                    false,
                                )
                                .on_click(cx.listener(
                                    move |_this, _, _, cx| {
                                        cx.open_url(&url_open);
                                    },
                                )),
                            )
                            .when(!self.settings.offline, |d| {
                                d.child(
                                    btn_compact(
                                        SharedString::from(format!("key-check-{slot}")),
                                        theme,
                                        "Check now",
                                        None,
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            this.send(Command::CheckConnections(Some(
                                                key_id(slot).into(),
                                            )));
                                            cx.notify();
                                        },
                                    )),
                                )
                            })
                            .when(saved, |d| {
                                d.child(
                                    btn_danger(
                                        SharedString::from(format!("key-rm-{slot}")),
                                        theme,
                                        "Remove",
                                    )
                                    .h(px(27.0))
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            this.send(Command::RemoveSecret(slot.into()));
                                            cx.notify();
                                        },
                                    )),
                                )
                            }),
                    ),
            );
        }

        let selected_label = CREDENTIAL_SLOTS
            .iter()
            .find(|(s, _, _)| *s == self.secret_slot)
            .map(|(_, l, _)| *l)
            .unwrap_or("Credential");

        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(SPACE_4)
            .child(
                section_group(
                    theme,
                    "Saved credentials (Windows Credential Manager)",
                    "API keys and tokens are encrypted per-user in Windows Credential Manager and never logged.",
                )
                .child(status_list),
            )
            .child(
                section_group(
                    theme,
                    format!("Update: {selected_label}"),
                    "Click a credential row above to select which slot to update.",
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(SPACE_2)
                        .child(div().flex_1().child(self.secret_value_input.clone()))
                        .child(
                            btn_primary("key-save-btn", theme, "Save credential", None).on_click(
                                cx.listener(|this, _, window, cx| {
                                    let val =
                                        this.secret_value_input.read(cx).text().trim().to_string();
                                    if !val.is_empty() {
                                        this.send(Command::Secret {
                                            slot: this.secret_slot.clone(),
                                            value: val,
                                        });
                                        this.secret_value_input
                                            .update(cx, |i, cx| i.clear(window, cx));
                                        cx.notify();
                                    }
                                }),
                            ),
                        ),
                ),
            )
    }

    fn render_settings_storage(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> gpui::Div {
        let mut col = div()
            .flex()
            .flex_col()
            .w_full()
            .gap(SPACE_4)
            .child(self.render_storage_diagnostics(theme, "settings", cx));

        col = col.child(
            section_group(
                theme,
                "Paths & library portability",
                "Locked user fields → IGDB metadata → store title. Artwork is selected separately.",
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(SPACE_1)
                    .text_size(px(12.5))
                    .child(
                        div()
                            .text_color(theme.text)
                            .child(format!("Database: {}", self.paths.database.display())),
                    )
                    .child(
                        div()
                            .text_color(theme.text)
                            .child(format!("Artwork: {}", self.paths.artwork.display())),
                    )
                    .child(
                        div()
                            .text_color(theme.text)
                            .child(format!("Logs: {}", self.paths.logs.display())),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(SPACE_2)
                    .child(
                        btn_standard("stor-export", theme, "Export JSON", None, false).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.send(Command::ExportJson);
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        btn_standard("stor-import", theme, "Import JSON", None, false).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.send(Command::ImportJson);
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        btn_standard("stor-backup", theme, "Create SQLite backup", None, false)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.send(Command::Backup);
                                cx.notify();
                            })),
                    )
                    .child(
                        btn_standard(
                            "stor-restore-hidden",
                            theme,
                            "Restore hidden games",
                            None,
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.send(Command::RestoreHidden);
                            cx.notify();
                        })),
                    ),
            ),
        );

        col = col.child(
            section_group(
                theme,
                "Restore a library",
                "Restoring replaces the current library. BOHCA creates a recovery backup first.",
            )
            .child(
                checkbox(
                    "stor-restore-confirm",
                    theme,
                    "I want to replace this library from a backup",
                    self.restore_confirm,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.restore_confirm = !this.restore_confirm;
                    cx.notify();
                })),
            )
            .when(self.restore_confirm, |d| {
                d.child(div().flex().child(
                    btn_danger("stor-restore-btn", theme, "Choose backup to restore").on_click(
                        cx.listener(|this, _, _, cx| {
                            this.send(Command::Restore);
                            this.restore_confirm = false;
                            cx.notify();
                        }),
                    ),
                ))
            }),
        );

        let mut saved_views_list = div().flex().flex_col().gap(SPACE_1);
        for (idx, saved) in self.settings.saved_filters.iter().enumerate() {
            saved_views_list = saved_views_list.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .p(SPACE_2)
                    .rounded(RADIUS_SM)
                    .bg(theme.extreme_bg)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(SPACE_2)
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text)
                                    .child(saved.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(theme.text_muted)
                                    .child(format!("{} / {}", saved.preset.label(), saved.query)),
                            ),
                    )
                    .child(
                        btn_compact(("del-saved-view", idx), theme, "Delete view", None, false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if idx < this.settings.saved_filters.len() {
                                    this.settings.saved_filters.remove(idx);
                                    this.send(Command::Settings(this.settings.clone()));
                                    cx.notify();
                                }
                            })),
                    ),
            );
        }

        col = col.child(
            section_group(
                theme,
                "Saved smart views",
                "Keep your current search and library preset together.",
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_2)
                    .child(div().w(px(240.0)).child(self.filter_name_input.clone()))
                    .child(
                        btn_standard("stor-save-view", theme, "Save current view", None, false)
                            .on_click(cx.listener(|this, _, window, cx| {
                                let name =
                                    this.filter_name_input.read(cx).text().trim().to_string();
                                if !name.is_empty() {
                                    this.settings.saved_filters.push(SavedFilter {
                                        name,
                                        query: this.query.clone(),
                                        preset: this.preset,
                                    });
                                    this.filter_name_input
                                        .update(cx, |i, cx| i.clear(window, cx));
                                    this.send(Command::Settings(this.settings.clone()));
                                    cx.notify();
                                }
                            })),
                    ),
            )
            .child(saved_views_list),
        );

        col = col.child(
            section_group(
                theme,
                "Migrate from Playnite",
                "Bring an existing Playnite library into BOHCA without touching Playnite's files.",
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(SPACE_2)
                    .child(
                        btn_standard(
                            "stor-playnite-file",
                            theme,
                            "Import Playnite JSON file…",
                            None,
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.send(Command::ImportPlayniteFile);
                            cx.notify();
                        })),
                    )
                    .child(
                        btn_standard(
                            "stor-playnite-folder",
                            theme,
                            "Import Playnite library folder…",
                            None,
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.send(Command::ImportPlayniteFolder);
                            cx.notify();
                        })),
                    ),
            ),
        );

        let limit_mib = self.settings.cache_limit_mib;
        col = col.child(
            section_group(
                theme,
                "Artwork cache",
                "Selected artwork is always protected.",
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
                            .text_size(px(13.0))
                            .text_color(theme.text)
                            .child("Soft disk limit:"),
                    )
                    .child(
                        btn_compact("cache-dec", theme, "− 256 MiB", None, false).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.settings.cache_limit_mib =
                                    this.settings.cache_limit_mib.saturating_sub(256).max(64);
                                this.send(Command::Settings(this.settings.clone()));
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        div()
                            .text_size(px(13.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.text)
                            .child(format!("{limit_mib} MiB")),
                    )
                    .child(
                        btn_compact("cache-inc", theme, "+ 256 MiB", None, false).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.settings.cache_limit_mib =
                                    (this.settings.cache_limit_mib + 256).min(16384);
                                this.send(Command::Settings(this.settings.clone()));
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        btn_standard("cache-clean", theme, "Clean unused artwork", None, false)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.send(Command::CleanCache);
                                cx.notify();
                            })),
                    ),
            )
            .when_some(self.cache_report.as_ref(), |d, report| {
                d.child(
                    div()
                        .text_size(px(12.5))
                        .text_color(theme.text_muted)
                        .child(format!(
                            "{:.1} MiB cached · {:.1} MiB protected · {} files removed",
                            report.bytes as f64 / 1_048_576.0,
                            report.protected_bytes as f64 / 1_048_576.0,
                            report.removed
                        )),
                )
            }),
        );

        col
    }

    fn render_settings_jobs(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> gpui::Div {
        let total = self.data.jobs.len();
        let completed = self
            .data
            .jobs
            .iter()
            .filter(|j| j.state == "completed")
            .count();
        let frac = if total > 0 {
            completed as f32 / total as f32
        } else {
            0.0
        };

        section_group(
            theme,
            "Background download queue",
            "Pause, resume, retry failed tasks, or inspect individual job logs",
        )
        .child(progress_bar(theme, frac, 8.0))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(SPACE_2)
                .child(
                    btn_standard(
                        "jobs-pause-toggle",
                        theme,
                        if self.settings.jobs_paused {
                            "Resume queue"
                        } else {
                            "Pause queue"
                        },
                        Some(if self.settings.jobs_paused {
                            Icon::Download
                        } else {
                            Icon::Pause
                        }),
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.send(Command::PauseJobs(!this.settings.jobs_paused));
                        cx.notify();
                    })),
                )
                .child(
                    btn_standard("jobs-retry-failed", theme, "Retry failed", None, false).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.send(Command::RetryFailed);
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    btn_standard(
                        "jobs-resume-cancelled",
                        theme,
                        "Resume cancelled",
                        None,
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.send(Command::ResumeJobs(None));
                        cx.notify();
                    })),
                )
                .child(
                    btn_danger("jobs-cancel-all", theme, "Cancel scans & jobs").on_click(
                        cx.listener(|this, _, _, cx| {
                            this.send(Command::Cancel);
                            cx.notify();
                        }),
                    ),
                ),
        )
        .child(self.render_jobs_browser(theme, false, cx))
    }

    pub(super) fn render_jobs_browser(
        &self,
        theme: &ThemeTokens,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let failed = self
            .data
            .jobs
            .iter()
            .filter(|j| j.state == "failed")
            .count();

        let mut filter_row = div().flex().flex_row().flex_wrap().gap(SPACE_1);
        for (state, label) in [
            ("failed", "Failed"),
            ("pending", "Queued"),
            ("running", "Downloading"),
            ("completed", "Completed"),
            ("cancelled", "Cancelled"),
            ("all", "All tasks"),
        ] {
            let active = self.job_filter == state;
            filter_row = filter_row.child(
                btn_compact(
                    SharedString::from(format!("job-flt-{state}-{compact}")),
                    theme,
                    label,
                    None,
                    active,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.job_filter = state.into();
                    cx.notify();
                })),
            );
        }

        let titles: HashMap<&str, &str> = self
            .card_meta
            .iter()
            .map(|g| (g.id.as_str(), g.title.as_str()))
            .collect();
        let query = self.job_query.to_lowercase();

        let filtered_jobs: Vec<_> = self
            .data
            .jobs
            .iter()
            .filter(|j| {
                (self.job_filter == "all" || j.state == self.job_filter)
                    && (query.is_empty()
                        || titles
                            .get(j.game_id.as_str())
                            .is_some_and(|t| t.to_lowercase().contains(&query))
                        || j.provider.to_lowercase().contains(&query)
                        || j.error
                            .as_deref()
                            .is_some_and(|e| e.to_lowercase().contains(&query)))
            })
            .take(150)
            .cloned()
            .collect();

        let mut list = div()
            .id(if compact {
                "jobs-list-compact"
            } else {
                "jobs-list-full"
            })
            .flex()
            .flex_col()
            .gap(SPACE_1)
            .max_h(px(if compact { 200.0 } else { 420.0 }))
            .overflow_y_scroll();

        for job in filtered_jobs {
            let title = titles
                .get(job.game_id.as_str())
                .copied()
                .unwrap_or(job.game_id.as_str())
                .to_string();
            let gid = job.game_id.clone();
            let job_id = job.id;
            let details_text = format!(
                "Job #{}\nGame: {}\nProvider: {}\nKind: {}\nState: {}\nAttempts: {}\nError: {}",
                job.id,
                title,
                job.provider,
                job.asset_kind.key(),
                job.state,
                job.attempts,
                job.error.as_deref().unwrap_or("none")
            );

            list = list.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .p(SPACE_2)
                    .rounded(RADIUS_SM)
                    .bg(theme.extreme_bg)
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
                                    .min_w_0()
                                    .flex_1()
                                    .child(
                                        btn_compact(
                                            ("job-game", job_id as usize),
                                            theme,
                                            title,
                                            None,
                                            false,
                                        )
                                        .on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                this.notifications_open = false;
                                                this.open_game_details(gid.clone(), cx);
                                            }),
                                        ),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(theme.text_muted)
                                            .child(format!(
                                                "{} · {} · {}",
                                                job.provider,
                                                job.asset_kind.key(),
                                                job.state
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
                                            ("job-det", job_id as usize),
                                            theme,
                                            "Details",
                                            None,
                                            false,
                                        )
                                        .on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                this.job_details = Some(job_id);
                                                cx.notify();
                                            }),
                                        ),
                                    )
                                    .child(
                                        btn_compact(
                                            ("job-copy", job_id as usize),
                                            theme,
                                            "Copy",
                                            None,
                                            false,
                                        )
                                        .on_click(
                                            cx.listener(move |_this, _, _, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    details_text.clone(),
                                                ));
                                            }),
                                        ),
                                    ),
                            ),
                    )
                    .when_some(job.error.clone(), |d, err| {
                        d.child(
                            div()
                                .text_size(px(11.5))
                                .text_color(theme.error_text)
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(err),
                        )
                    }),
            );
        }

        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(SPACE_2)
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(theme.text_muted)
                    .child(format!("{} tasks · {failed} failed", self.data.jobs.len())),
            )
            .child(filter_row)
            .child(self.job_query_input.clone())
            .when(compact, |d| {
                d.child(
                    div().flex().child(
                        btn_compact(
                            "jobs-open-full-log",
                            theme,
                            "Full download log",
                            None,
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.notifications_open = false;
                            this.surface = Surface::Settings;
                            this.settings_section = 4;
                            cx.notify();
                        })),
                    ),
                )
            })
            .child(list)
    }
}
