use crate::ui::names::{job_line, job_message, provider_name, state_name};
use crate::ui::reach::Reach;
use crate::{
    ui::{
        BohcaApp,
        assets::Icon,
        components::{
            accordion_header, btn_compact, btn_danger, btn_primary, btn_primary_md, btn_standard,
            checkbox, icon_svg, page_header, pill, progress_bar, provider_mark, section_group,
            surface_card,
        },
        sources::key_id,
        state::{SETUP_STEPS, Surface},
        theme::{
            GUTTER, RADIUS_MD, RADIUS_SM, SPACE_1, SPACE_2, SPACE_3, SPACE_4, SPACE_6,
            TITLEBAR_HEIGHT, ThemeTokens,
        },
    },
    worker::{Command, discord::is_possible},
};
use bohca_core::{
    Assist, GameAmbienceMode, InterfaceSize, SavedFilter, Settings, Source, ThemeMode,
    ThemePalette, TrailerAutoplayMode,
};
use bohca_core::{
    i18n::{LanguageChoice, text},
    t,
};
use gpui::{
    ClipboardItem, Context, FontWeight, Role, SharedString, Window, WindowAppearance, div, img,
    prelude::*, px,
};
use std::{collections::HashMap, path::PathBuf};

/// Each page with the name of its text.
pub(super) const SETTINGS_TABS: [(&str, Icon); 8] = [
    ("common.general", Icon::Filter),
    ("settings.accounts", Icon::Connections),
    ("settings.metadata_keys", Icon::Collections),
    ("settings.library_storage", Icon::Library),
    ("settings.background_jobs", Icon::Download),
    ("settings.setup", Icon::Repair),
    ("core.emulators", Icon::Joystick),
    ("pc_sync.title", Icon::Refresh),
];
pub(super) const EMULATORS_TAB: usize = 6;
pub(super) const SYNC_TAB: usize = 7;
/// The order in which they are shown.
const SHOWN_TABS: [usize; 8] = [0, 1, 2, EMULATORS_TAB, 3, SYNC_TAB, 4, 5];

const CREDENTIAL_SLOTS: [(&str, &str, &str); 6] = [
    (
        "steamgriddb",
        "settings.steamgriddb_api_key",
        "https://www.steamgriddb.com/profile/preferences/api",
    ),
    (
        "igdb_client_id",
        "settings.igdb_twitch_client_id",
        "https://dev.twitch.tv/console/apps",
    ),
    (
        "igdb_token",
        "settings.igdb_twitch_access_token",
        "https://dev.twitch.tv/docs/authentication/getting-tokens-oauth/#client-credentials-grant-flow",
    ),
    (
        "steam_key",
        "settings.steam_web_api_key",
        "https://steamcommunity.com/dev/apikey",
    ),
    (
        "itch_key",
        "settings.itch_io_personal_api_key",
        "https://itch.io/user/settings/api-keys",
    ),
    (
        "retro_key",
        "settings.retro_achievements_key",
        "https://retroachievements.org/controlpanel.php",
    ),
];

const MARKET_PRESETS: [&str; 10] = ["US", "GB", "DE", "FR", "TR", "CA", "AU", "JP", "BR", "PL"];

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
            .w(px(220.0))
            .flex_shrink_0()
            .h_full()
            .pt(px(TITLEBAR_HEIGHT + 14.0))
            .pl(px(8.0))
            .pr(px(10.0))
            .gap(px(2.0));

        for idx in SHOWN_TABS {
            let (label, icon) = SETTINGS_TABS[idx];
            let label = text(label);
            let active = self.settings_section == idx;
            let hover_bg = theme.glass;
            let mut item = div()
                .id(("settings-tab", idx))
                .reach(Role::Tab, label)
                .flex()
                .flex_row()
                .items_center()
                .gap(px(11.0))
                .h(px(38.0))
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
                item = item.bg(theme.selection_bg).text_color(theme.text);
            } else {
                item = item
                    .text_color(theme.text_muted)
                    .hover(move |s| s.bg(hover_bg));
            }
            nav_rail = nav_rail.child(
                item.on_click(cx.listener(move |this, _, _, cx| {
                    this.open_settings_tab(idx, cx);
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
            .map_or(t!("common.general"), |&(label, _)| text(label));

        let header = page_header(theme, section_title, "");

        let content = match self.settings_section {
            1 => self.render_settings_accounts(theme, cx).into_any_element(),
            2 => self.render_settings_keys(theme, cx).into_any_element(),
            3 => self.render_settings_storage(theme, cx).into_any_element(),
            4 => self.render_settings_jobs(theme, cx).into_any_element(),
            5 => self.render_setup_wizard(theme, cx).into_any_element(),
            EMULATORS_TAB => self.render_emulators(theme, cx).into_any_element(),
            SYNC_TAB => self.render_pc_sync(theme, cx).into_any_element(),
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
                    .pt(px(TITLEBAR_HEIGHT + 12.0))
                    .pl(px(14.0))
                    .pr(px(GUTTER))
                    .gap(SPACE_6)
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
        for (i, &title) in SETUP_STEPS.iter().enumerate() {
            let title = text(title);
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
                            .rounded(RADIUS_SM)
                            .bg(theme.selection_bg)
                            .text_size(px(11.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.warning_text)
                            .child(t!("settings.setup_wizard")),
                    )
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(theme.text_muted)
                            .child(t!("settings.configure_accounts_metadata_providers")),
                    ),
            )
            .child(
                div()
                    .text_size(px(20.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme.text)
                    .child(t!(
                        "settings.step_of",
                        step = step + 1,
                        steps = SETUP_STEPS.len(),
                        name = text(SETUP_STEPS[step])
                    )),
            )
            .child(progress_bar(theme, progress, 6.0))
            .child(step_pills);

        let body: gpui::Div = match step {
            0 => section_group(
                theme,
                t!("settings.welcome_to_bohca_launcher"),
                t!("settings.all_your_games_one_bundle_local"),
            )
            .child(
                div()
                    .text_size(px(13.5))
                    .text_color(theme.text)
                    .child(
                        t!("settings.bohca_keeps_your_library_in_a"),
                    ),
            ),
            1 => self.setup_account_step(
                theme,
                Source::Steam,
                t!("settings.verify_your_steam_identity_via_openid"),
                cx,
            ),
            2 => self.setup_account_step(
                theme,
                Source::Epic,
                t!("settings.sign_in_to_epic_games_inside"),
                cx,
            ),
            3 => self.setup_account_step(
                theme,
                Source::Gog,
                t!("settings.sign_in_to_gog_galaxy_to"),
                cx,
            ),
            4 => self
                .setup_account_step(
                    theme,
                    Source::Xbox,
                    t!("settings.sign_in_with_microsoft_xbox_to"),
                    cx,
                )
                .child(self.render_market_selector(theme, "setup", cx)),
            5 => self.setup_account_step(
                theme,
                Source::Amazon,
                t!("settings.sign_in_to_amazon_games_or"),
                cx,
            ),
            6 => self.setup_key_step(
                theme,
                &SetupKeySpec {
                    slot: "steamgriddb",
                    title: t!("settings.cover_artwork_steamgriddb"),
                    subtitle: t!("settings.steamgriddb_provides_crisp_covers"),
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
                        title: t!("settings.game_information_client_id_igdb_twitch"),
                        subtitle: t!("settings.igdb_uses_your_own_twitch_application"),
                        url: "https://dev.twitch.tv/console/apps",
                        logo_asset: Some("providers/twitch.svg"),
                    },
                    cx,
                ))
                .child(self.setup_key_step(
                    theme,
                    &SetupKeySpec {
                        slot: "igdb_token",
                        title: t!("settings.game_information_access_token"),
                        subtitle: t!("settings.save_your_twitch_app_access_token"),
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
                        title: t!("settings.steam_account_inventory"),
                        subtitle: t!("settings.steam_openid_identifies_your_account"),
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
                                    btn_standard("setup-save-steam-id", theme, t!("settings.save_steam_id"), None, false)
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
                    t!("settings.discover_local_games"),
                    t!("settings.scan_local_storefront_folders_or"),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap(SPACE_2)
                        .children([
                            (Source::Steam, t!("settings.scan_steam")),
                            (Source::Epic, t!("settings.scan_epic")),
                            (Source::Gog, t!("settings.scan_gog")),
                            (Source::Amazon, t!("settings.scan_amazon")),
                            (Source::Ubisoft, t!("settings.scan_ubisoft")),
                            (Source::BattleNet, t!("settings.scan_battle_net")),
                            (Source::Ea, t!("settings.scan_ea_app")),
                            (Source::Rockstar, t!("settings.scan_rockstar")),
                            (Source::Itch, t!("settings.scan_itch")),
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
                                t!("common.choose_installed_windows_apps"),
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
                        t!("settings.discover_steam_installations_when"),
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
                        t!("settings.optional_itch_io_library_oauth"),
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
                t!("settings.setup_complete"),
                t!("settings.youre_ready_to_explore_your_unified"),
            )
            .child(
                div()
                    .text_size(px(13.5))
                    .text_color(theme.text)
                    .child(t!("settings.currently_tracked_games_across_sources", games = self.data.games.len(), sources = self.data.sources.len())),
            )
            .child(
                div().flex().child(
                    btn_primary("setup-open-library", theme, t!("settings.open_my_library"), Some(Icon::Library))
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

        let next_title = SETUP_STEPS.get(step + 1).map(|title| text(title));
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
                btn_standard(
                    "setup-prev",
                    theme,
                    t!("settings.back"),
                    Some(Icon::Back),
                    false,
                )
                .when(step > 0, |b| {
                    b.on_click(cx.listener(move |this, _, _, cx| {
                        this.advance_setup(step.saturating_sub(1));
                        cx.notify();
                    }))
                }),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(SPACE_2)
                    .child(
                        btn_standard(
                            "setup-skip",
                            theme,
                            t!("settings.skip_this_step"),
                            None,
                            false,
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
                    )
                    .child(
                        btn_primary_md(
                            "setup-next",
                            theme,
                            match next_title {
                                Some(next) => t!("settings.continue_to", next = next),
                                None => t!("settings.finish_setup").into(),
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
                            t!("settings.saved_in_windows_credential_manager")
                        } else {
                            t!("settings.not_configured")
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
                            t!("settings.open_key_page"),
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
                            t!("settings.copy_link"),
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
                            t!("settings.save_securely"),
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
                                t!("settings.remove"),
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
                t!("common.connection_health"),
                t!("settings.live_verification_status_for_accounts"),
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
                                    t!("settings.source_details"),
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
                t!("settings.local_launcher_clients"),
                t!("settings.scan_local_installations_for_clients"),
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
                            Source::Itch,
                        ]
                        .into_iter()
                        .map(|src| {
                            btn_standard(
                                SharedString::from(format!("acct-scan-{}", src.key())),
                                theme,
                                t!("settings.scan_source", source = src.name()),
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
                            t!("settings.open_sources_library_synchronization"),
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

    fn keep_assists(&mut self, cx: &mut Context<Self>) {
        self.assists_due = true;
        self.send(Command::Settings(self.settings.clone()));
        cx.notify();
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
                    .reach(Role::RadioButton, palette.label())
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

        let mut languages = div().flex().flex_row().flex_wrap().gap(SPACE_2);
        for choice in LanguageChoice::ALL {
            languages = languages.child(
                btn_standard(
                    ("language", choice as usize),
                    theme,
                    choice.label(),
                    None,
                    self.settings.language == choice,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.choose_language(choice, cx))),
            );
        }
        let language = section_group(theme, t!("settings.language"), t!("settings.language_note"))
            .child(languages);

        let appearance = section_group(
            theme,
            t!("settings.appearance"),
            t!("settings.theme_mode_color_palette_game_page"),
        )
        .child(
            div()
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text)
                .child(t!("settings.theme_mode")),
        )
        .child(mode_row)
        .child(
            div()
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text)
                .child(t!("settings.color_palette")),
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
                        .child(t!("settings.game_page_ambience")),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(theme.text_muted)
                        .child(t!("settings.tint_each_game_page_using_dominant")),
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
                        .child(t!("settings.embedded_trailer_autoplay")),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(theme.text_muted)
                        .child(t!("settings.control_whether_storefront_trailers")),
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
                        .child(t!("settings.display_refresh")),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(theme.text_muted)
                        .child(t!("settings.native_display_vsync_gpui")),
                ),
        )
        .child(
            checkbox(
                "set-hide-dups",
                theme,
                t!("settings.hide_duplicate_entries_by_source"),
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

        let mut sizes = div().flex().flex_row().flex_wrap().gap(SPACE_2);
        for size in InterfaceSize::ALL {
            let label: SharedString = match size {
                InterfaceSize::System => t!("core.same_as_windows").into(),
                _ => t!("settings.percent", percent = size.percent(100)).into(),
            };
            sizes = sizes.child(
                btn_standard(
                    ("interface-size", size as usize),
                    theme,
                    label,
                    None,
                    self.settings.interface_size == size,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings.interface_size = size;
                    this.keep_assists(cx);
                })),
            );
        }
        let assist = |id: &'static str,
                      chosen: Assist,
                      set: fn(&mut Settings, Assist),
                      cx: &mut Context<Self>| {
            let mut row = div().flex().flex_row().flex_wrap().gap(SPACE_2);
            for choice in Assist::ALL {
                row = row.child(
                    btn_standard(
                        (id, choice as usize),
                        theme,
                        choice.label(),
                        None,
                        chosen == choice,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        set(&mut this.settings, choice);
                        this.keep_assists(cx);
                    })),
                );
            }
            row
        };
        let choice = |title: &'static str, note: &'static str, row: gpui::Div| {
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(theme.text_muted)
                                .child(note),
                        ),
                )
                .child(row)
        };
        let couch = section_group(theme, t!("couch.mode"), t!("couch.mode_note"))
            .child(
                div().flex().child(
                    btn_standard(
                        "open-couch",
                        theme,
                        t!("couch.open_mode"),
                        Some(Icon::Television),
                        false,
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_couch(window, cx))),
                ),
            )
            .child(
                checkbox(
                    "set-couch-start",
                    theme,
                    t!("couch.open_at_start"),
                    self.settings.couch_at_start,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.couch_at_start = !this.settings.couch_at_start;
                    this.send(Command::Settings(this.settings.clone()));
                    cx.notify();
                })),
            )
            .child(
                checkbox(
                    "set-couch-sounds",
                    theme,
                    t!("couch.play_sounds"),
                    self.settings.couch_sounds,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.couch_sounds = !this.settings.couch_sounds;
                    this.send(Command::Settings(this.settings.clone()));
                    cx.notify();
                })),
            )
            .child(
                checkbox(
                    "set-animated-covers",
                    theme,
                    t!("couch.animated_covers"),
                    self.settings.animated_covers,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.animated_covers = !this.settings.animated_covers;
                    this.send(Command::Settings(this.settings.clone()));
                    cx.notify();
                })),
            );
        let accessibility = section_group(
            theme,
            t!("settings.accessibility"),
            t!("settings.accessibility_note"),
        )
        .child(choice(
            t!("settings.interface_size"),
            t!("settings.interface_size_note"),
            sizes,
        ))
        .child(choice(
            t!("settings.high_contrast"),
            t!("settings.high_contrast_note"),
            assist(
                "high-contrast",
                self.settings.high_contrast,
                |settings, choice| settings.high_contrast = choice,
                cx,
            ),
        ))
        .child(choice(
            t!("settings.reduce_motion"),
            t!("settings.reduce_motion_note"),
            assist(
                "reduce-motion",
                self.settings.reduce_motion,
                |settings, choice| settings.reduce_motion = choice,
                cx,
            ),
        ));

        let connectivity = section_group(
            theme,
            t!("settings.startup_connectivity"),
            t!("settings.store_region_system_tray_behavior"),
        )
        .child(self.render_market_selector(theme, "gen", cx))
        .child(
            checkbox(
                "set-min-tray",
                theme,
                t!("settings.keep_running_beside_the_clock_when"),
                self.settings.close_to_tray,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings.close_to_tray = !this.settings.close_to_tray;
                this.send(Command::Settings(this.settings.clone()));
                cx.notify();
            })),
        )
        .child(
            checkbox(
                "set-autostart",
                theme,
                t!("settings.start_with_windows_hidden_beside_the"),
                self.starts_with_windows,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.send(Command::StartWithWindows(!this.starts_with_windows));
                cx.notify();
            })),
        )
        .child(
            checkbox(
                "set-sync-start",
                theme,
                t!("settings.discover_steam_installations_when"),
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
                "set-track-outside",
                theme,
                t!("settings.count_playtime_of_games_started"),
                self.settings.track_outside_games,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings.track_outside_games = !this.settings.track_outside_games;
                this.send(Command::Settings(this.settings.clone()));
                cx.notify();
            })),
        )
        .child(
            checkbox(
                "set-conn-start",
                theme,
                t!("settings.check_configured_provider_connections"),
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
                t!("settings.offline_mode_do_not_contact_remote"),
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
            t!("settings.automatic_library_care"),
            t!("settings.control_background_artwork"),
        )
        .child(
            checkbox(
                "set-auto-meta",
                theme,
                t!("settings.automatically_download_missing_artwork"),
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
                t!("settings.automatically_look_up_howlongtobeat"),
                self.settings.automatic_hltb,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings.automatic_hltb = !this.settings.automatic_hltb;
                this.send(Command::Settings(this.settings.clone()));
                cx.notify();
            })),
        )
        .child(
            checkbox(
                "set-news",
                theme,
                t!("news.show_on_the_home_page"),
                self.settings.news,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings.news = !this.settings.news;
                this.send(Command::Settings(this.settings.clone()));
                cx.notify();
            })),
        )
        .child(
            checkbox(
                "set-friends",
                theme,
                t!("friends.show_on_the_home_page"),
                self.settings.friends,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings.friends = !this.settings.friends;
                this.send(Command::Settings(this.settings.clone()));
                cx.notify();
            })),
        )
        .when(self.settings.friends, |d| {
            let state = &self.friends.state;
            let (told, colour) = match &state.trouble {
                Some(trouble) => (trouble.clone(), theme.warning_text),
                None if self.settings.offline => (t!("wishes.offline").into(), theme.text_muted),
                None if !state.known => (t!("friends.asking").into(), theme.text_muted),
                None => {
                    let count = state.friends.len();
                    (t!("friends.know_so_many", count = count), theme.text_muted)
                }
            };
            d.child(
                div()
                    .px(SPACE_2)
                    .text_size(px(13.0))
                    .text_color(colour)
                    .child(told),
            )
        })
        .when(is_possible(), |d| {
            d.child(
                checkbox(
                    "set-discord",
                    theme,
                    t!("friends.show_in_discord"),
                    self.settings.discord,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.discord = !this.settings.discord;
                    this.send(Command::Settings(this.settings.clone()));
                    cx.notify();
                })),
            )
        })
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
                            .child(t!("settings.background_downloads_are_currently")),
                    )
                    .child(
                        btn_compact(
                            "set-resume-jobs",
                            theme,
                            t!("settings.resume_background_downloads"),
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
            t!("settings.steam_itch_io_options"),
            t!("settings.steamid64_custom_steam_library_roots"),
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
                        .child(t!("settings.additional_steam_library_folders_one")),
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
                        .child(t!("settings.itch_io_oauth_client_id_optional")),
                )
                .child(
                    div()
                        .w(px(340.0))
                        .max_w_full()
                        .child(self.itch_client_id_input.clone()),
                ),
        )
        .child(
            div().pt(SPACE_1).child(
                btn_primary(
                    "set-save-general",
                    theme,
                    t!("settings.save_general_settings"),
                    None,
                )
                .on_click(cx.listener(|this, _, _, cx| {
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
                        this.error = Some(t!("settings.steam_roots_must_be_absolute_paths").into());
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
            .child(language)
            .child(appearance)
            .child(couch)
            .child(accessibility)
            .child(connectivity)
            .child(self.render_download_settings(theme, cx))
            .child(self.render_update_settings(theme, cx))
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
        for code in MARKET_PRESETS {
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
                    .child(t!("settings.microsoft_store_region_2_letter_iso")),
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
            let label = text(label);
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
                                if saved {
                                    t!("settings.saved")
                                } else {
                                    t!("settings.missing")
                                },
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
                                    t!("settings.get_key"),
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
                                        t!("common.check_now"),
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
                                        t!("settings.remove"),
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
            .map(|(_, l, _)| text(l))
            .unwrap_or(t!("settings.credential"));

        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(SPACE_4)
            .child(
                section_group(
                    theme,
                    t!("settings.saved_credentials_windows_credential"),
                    t!("settings.api_keys_and_tokens_are_encrypted"),
                )
                .child(status_list),
            )
            .child(
                section_group(
                    theme,
                    t!("settings.update_label", label = selected_label),
                    t!("settings.click_a_credential_row_above_to"),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(SPACE_2)
                        .child(div().flex_1().child(self.secret_value_input.clone()))
                        .child(
                            btn_primary(
                                "key-save-btn",
                                theme,
                                t!("settings.save_credential"),
                                None,
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| {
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
                                },
                            )),
                        ),
                ),
            )
            .child(self.render_retro_name(theme, cx))
    }

    /// The key alone does not tell whose achievements are meant.
    fn render_retro_name(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> gpui::Div {
        section_group(
            theme,
            "RetroAchievements",
            t!("settings.retro_achievements_needs_your_name"),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(SPACE_2)
                .child(div().w(px(300.0)).child(self.retro_name_input.clone()))
                .child(
                    btn_standard(
                        "retro-save-name",
                        theme,
                        t!("settings.save_name"),
                        None,
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings.retro_name =
                            this.retro_name_input.read(cx).text().trim().to_owned();
                        this.send(Command::Settings(this.settings.clone()));
                        cx.notify();
                    })),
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
                t!("settings.paths_library_portability"),
                t!("settings.locked_user_fields_igdb_metadata_store"),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(SPACE_1)
                    .text_size(px(12.5))
                    .child(div().text_color(theme.text).child(t!(
                        "settings.database",
                        path = self.paths.database.display()
                    )))
                    .child(div().text_color(theme.text).child(t!(
                        "settings.artwork_path",
                        path = self.paths.artwork.display()
                    )))
                    .child(
                        div()
                            .text_color(theme.text)
                            .child(t!("settings.logs_path", path = self.paths.logs.display())),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(SPACE_2)
                    .child(
                        btn_standard(
                            "stor-export",
                            theme,
                            t!("settings.export_json"),
                            None,
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.send(Command::ExportJson);
                            cx.notify();
                        })),
                    )
                    .child(
                        btn_standard(
                            "stor-import",
                            theme,
                            t!("settings.import_json"),
                            None,
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.send(Command::ImportJson);
                            cx.notify();
                        })),
                    )
                    .child(
                        btn_standard(
                            "stor-backup",
                            theme,
                            t!("settings.create_sqlite_backup"),
                            None,
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.send(Command::Backup);
                            cx.notify();
                        })),
                    )
                    .child(
                        btn_standard(
                            "stor-restore-hidden",
                            theme,
                            t!("settings.restore_hidden_games"),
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
                t!("settings.restore_a_library"),
                t!("settings.restoring_replaces_the_current_library"),
            )
            .child(
                checkbox(
                    "stor-restore-confirm",
                    theme,
                    t!("settings.i_want_to_replace_this_library"),
                    self.restore_confirm,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.restore_confirm = !this.restore_confirm;
                    cx.notify();
                })),
            )
            .when(self.restore_confirm, |d| {
                d.child(
                    div().flex().child(
                        btn_danger(
                            "stor-restore-btn",
                            theme,
                            t!("settings.choose_backup_to_restore"),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.send(Command::Restore);
                            this.restore_confirm = false;
                            cx.notify();
                        })),
                    ),
                )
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
                        btn_compact(
                            ("del-saved-view", idx),
                            theme,
                            t!("settings.delete_view"),
                            None,
                            false,
                        )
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
                t!("settings.saved_smart_views"),
                t!("settings.keep_your_current_search_and_library"),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_2)
                    .child(div().w(px(240.0)).child(self.filter_name_input.clone()))
                    .child(
                        btn_standard(
                            "stor-save-view",
                            theme,
                            t!("settings.save_current_view"),
                            None,
                            false,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            let name = this.filter_name_input.read(cx).text().trim().to_string();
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
                t!("settings.migrate_from_playnite"),
                t!("settings.bring_an_existing_playnite_library"),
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
                            t!("settings.import_playnite_json_file"),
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
                            t!("settings.import_playnite_library_folder"),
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
                t!("settings.artwork_cache"),
                t!("settings.selected_artwork_is_always_protected"),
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
                            .child(t!("settings.soft_disk_limit")),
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
                        btn_standard(
                            "cache-clean",
                            theme,
                            t!("settings.clean_unused_artwork"),
                            None,
                            false,
                        )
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
                        .child(t!(
                            "settings.mib_cached_mib_protected_files_removed",
                            cached =
                                bohca_core::i18n::decimal(report.bytes as f64 / 1_048_576.0, 1),
                            kept = bohca_core::i18n::decimal(
                                report.protected_bytes as f64 / 1_048_576.0,
                                1
                            ),
                            removed = report.removed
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
            t!("settings.background_download_queue"),
            t!("settings.pause_resume_retry_failed_tasks_or"),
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
                            t!("settings.resume_queue")
                        } else {
                            t!("settings.pause_queue")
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
                    btn_standard(
                        "jobs-retry-failed",
                        theme,
                        t!("settings.retry_failed"),
                        None,
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.send(Command::RetryFailed);
                        cx.notify();
                    })),
                )
                .child(
                    btn_standard(
                        "jobs-resume-cancelled",
                        theme,
                        t!("settings.resume_cancelled"),
                        None,
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.send(Command::ResumeJobs(None));
                        cx.notify();
                    })),
                )
                .child(
                    btn_danger("jobs-cancel-all", theme, t!("settings.cancel_scans_jobs"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.send(Command::Cancel);
                            cx.notify();
                        })),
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
            ("failed", t!("settings.failed")),
            ("pending", t!("settings.queued")),
            ("running", t!("settings.downloading")),
            ("completed", t!("settings.completed")),
            ("cancelled", t!("settings.cancelled")),
            ("all", t!("settings.all_tasks")),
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
            .max_h(px(if compact { 460.0 } else { 520.0 }))
            .overflow_y_scroll();

        for job in filtered_jobs {
            let title = titles
                .get(job.game_id.as_str())
                .copied()
                .unwrap_or(job.game_id.as_str())
                .to_string();
            let gid = job.game_id.clone();
            let job_id = job.id;
            let details_text = t!(
                "settings.job_game_provider_kind_state_attempts",
                id = job.id,
                title = title,
                provider = provider_name(&job.provider),
                key = job.asset_kind.label(),
                state = state_name(&job.state),
                attempts = job.attempts,
                error = job_message(&job)
                    .as_deref()
                    .unwrap_or(t!("settings.no_error"))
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
                                    .id(("job-game", job_id as usize))
                                    .reach(Role::Button, t!("common.open_game_page"))
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(2.0))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.notifications_open = false;
                                        this.open_game_details(gid.clone(), cx);
                                    }))
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(13.0))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(theme.text)
                                            .child(title),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(12.0))
                                            .text_color(theme.text_muted)
                                            .child(job_line(&job)),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .flex_shrink_0()
                                    .gap(SPACE_1)
                                    .child(
                                        btn_compact(
                                            ("job-det", job_id as usize),
                                            theme,
                                            t!("common.details"),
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
                                            t!("settings.copy"),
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
                    .when_some(job_message(&job), |d, err| {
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
                    .child(t!(
                        "settings.tasks_failed",
                        jobs = self.data.jobs.len(),
                        failed = failed
                    )),
            )
            .child(filter_row)
            .child(self.job_query_input.clone())
            .when(compact, |d| {
                d.child(
                    div().flex().child(
                        btn_compact(
                            "jobs-open-full-log",
                            theme,
                            t!("settings.full_download_log"),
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
