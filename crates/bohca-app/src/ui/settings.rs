use crate::ui::names::{job_line, job_message, provider_name, state_name};
use crate::ui::reach::Reach;
use crate::{
    ui::{
        BohcaApp,
        assets::Icon,
        components::{
            btn_compact, btn_danger, btn_primary, btn_primary_md, btn_standard, checkbox, icon_svg,
            marking, page_header, pill, progress_bar, provider_mark, section_group, surface_card,
        },
        sources::key_id,
        state::Surface,
        theme::{
            GUTTER, RADIUS_MD, RADIUS_SM, SPACE_1, SPACE_2, SPACE_3, SPACE_4, SPACE_6,
            TITLEBAR_HEIGHT, ThemeTokens,
        },
    },
    worker::{Command, discord::is_possible},
};
use bohca_core::{
    Assist, CustomFieldDef, GameAmbienceMode, InterfaceSize, Moment, OnController, OverlayHotkey,
    SavedFilter, Settings, Source, ThemeMode, ThemePalette, TrailerAutoplayMode, custom_field_slug,
};
use bohca_core::{
    i18n::{LanguageChoice, text},
    panel::{PadAct, PadKey, PanelPart},
    t,
};
use gpui::{
    ClipboardItem, Context, FontWeight, Role, SharedString, Window, WindowAppearance, div,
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
/// Opens the welcome instead of a page.
pub(super) const SETUP_TAB: usize = 5;
pub(super) const EMULATORS_TAB: usize = 6;
pub(super) const SYNC_TAB: usize = 7;
/// The order in which they are shown.
const SHOWN_TABS: [usize; 8] = [0, 1, 2, EMULATORS_TAB, 3, SYNC_TAB, 4, SETUP_TAB];

pub(super) struct CredentialSlot {
    pub id: &'static str,
    /// The name of its text.
    pub label: &'static str,
    /// The page of the service that gives it.
    pub url: &'static str,
    /// The name of the text that tells how to get it there.
    pub how: &'static str,
}

pub(super) const CREDENTIAL_SLOTS: [CredentialSlot; 7] = [
    CredentialSlot {
        id: "steamgriddb",
        label: "settings.steamgriddb_api_key",
        url: "https://www.steamgriddb.com/profile/preferences/api",
        how: "how_to.steamgriddb",
    },
    CredentialSlot {
        id: "igdb_client_id",
        label: "settings.igdb_twitch_client_id",
        url: "https://dev.twitch.tv/console/apps",
        how: "how_to.igdb_client_id",
    },
    // Before, this had to be a pass from Twitch, which it still may be.
    CredentialSlot {
        id: "igdb_token",
        label: "settings.igdb_twitch_client_secret",
        url: "https://dev.twitch.tv/console/apps",
        how: "how_to.igdb_client_secret",
    },
    CredentialSlot {
        id: "steam_key",
        label: "settings.steam_web_api_key",
        url: "https://steamcommunity.com/dev/apikey",
        how: "how_to.steam",
    },
    CredentialSlot {
        id: "itch_key",
        label: "settings.itch_io_personal_api_key",
        url: "https://itch.io/user/settings/api-keys",
        how: "how_to.itch",
    },
    CredentialSlot {
        id: "retro_key",
        label: "settings.retro_achievements_key",
        url: "https://retroachievements.org/settings",
        how: "how_to.retro_achievements",
    },
    CredentialSlot {
        id: "itad_key",
        label: "settings.past_prices_key",
        url: "https://isthereanydeal.com/apps/my/",
        how: "how_to.past_prices",
    },
];

const MARKET_PRESETS: [&str; 10] = ["US", "GB", "DE", "FR", "TR", "CA", "AU", "JP", "BR", "PL"];

impl BohcaApp {
    pub(super) fn add_custom_field(&mut self, raw_label: &str, cx: &mut Context<Self>) {
        let label = raw_label.trim();
        let slug = custom_field_slug(label);
        if label.is_empty()
            || slug.is_empty()
            || self.settings.custom_fields.iter().any(|f| f.key == slug)
        {
            return;
        }
        self.settings.custom_fields.push(CustomFieldDef {
            key: slug,
            label: label.to_owned(),
        });
        self.custom_field_input
            .update(cx, |input, cx| input.set_text(String::new(), cx));
        self.send(Command::Settings(Box::new(self.settings.clone())));
        cx.notify();
    }

    pub(super) fn render_settings(
        &self,
        theme: &ThemeTokens,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let searching = !self.settings_query.is_empty();
        let mut nav_rail = div()
            .flex()
            .flex_col()
            .w(px(220.0))
            .flex_shrink_0()
            .h_full()
            .pt(px(TITLEBAR_HEIGHT + 14.0))
            .pl(px(8.0))
            .pr(px(10.0))
            .gap(px(2.0))
            .child(self.render_settings_search(theme, cx));

        for idx in SHOWN_TABS {
            let (label, icon) = SETTINGS_TABS[idx];
            let label = text(label);
            let active = self.settings_section == idx && !searching;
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

        let section_title = match SETTINGS_TABS.get(self.settings_section) {
            _ if searching => t!("common.settings"),
            Some(&(label, _)) => text(label),
            None => t!("common.general"),
        };

        let header = page_header(theme, section_title, "");

        let sought = self.settings_goal.as_ref().map(|goal| goal.sought.clone());
        let content = marking(sought, || match self.settings_section {
            _ if searching => self.render_found_settings(theme, cx),
            1 => self.render_settings_accounts(theme, cx).into_any_element(),
            2 => self.render_settings_keys(theme, cx).into_any_element(),
            3 => self.render_settings_storage(theme, cx).into_any_element(),
            4 => div()
                .flex()
                .flex_col()
                .gap(SPACE_4)
                .child(self.render_settings_jobs(theme, cx))
                .child(self.render_requests(theme, cx))
                .into_any_element(),
            EMULATORS_TAB => self.render_emulators(theme, cx).into_any_element(),
            SYNC_TAB => self.render_pc_sync(theme, cx).into_any_element(),
            _ => self.render_settings_general(theme, cx).into_any_element(),
        });
        self.follow_goal(window, cx);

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
                            .track_scroll(&self.settings_scroll)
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
                            Source::Others,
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

    pub(super) fn keep_assists(&mut self, cx: &mut Context<Self>) {
        self.assists_due = true;
        self.send(Command::Settings(Box::new(self.settings.clone())));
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
                    this.send(Command::Settings(Box::new(this.settings.clone())));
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
                        this.send(Command::Settings(Box::new(this.settings.clone())));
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
                    this.send(Command::Settings(Box::new(this.settings.clone())));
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
                    this.send(Command::Settings(Box::new(this.settings.clone())));
                    cx.notify();
                })),
            );
        }

        let mut languages = div().flex().flex_row().flex_wrap().gap(SPACE_2);
        for choice in LanguageChoice::ALL {
            languages = languages.child(
                btn_compact(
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
                this.send(Command::Settings(Box::new(this.settings.clone())));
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
                    this.send(Command::Settings(Box::new(this.settings.clone())));
                    cx.notify();
                })),
            )
            .child(
                checkbox(
                    "set-couch-button",
                    theme,
                    t!("couch.open_with_the_button"),
                    self.settings.couch_button,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.couch_button = !this.settings.couch_button;
                    this.pad_wants.home.store(
                        this.settings.couch_button,
                        std::sync::atomic::Ordering::Relaxed,
                    );
                    this.send(Command::Settings(Box::new(this.settings.clone())));
                    cx.notify();
                })),
            )
            .child({
                let mut row = div().flex().flex_row().flex_wrap().gap(SPACE_2);
                for what in OnController::ALL {
                    let active = self.settings.couch_on_controller == what;
                    row = row.child(
                        btn_compact(
                            ("couch-on-controller", what as usize),
                            theme,
                            what.label(),
                            None,
                            active,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.settings.couch_on_controller = what;
                            this.send(Command::Settings(Box::new(this.settings.clone())));
                            cx.notify();
                        })),
                    );
                }
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(t!("couch.when_a_controller_comes")),
                    )
                    .child(row)
            })
            .child(
                checkbox(
                    "set-couch-sounds",
                    theme,
                    t!("couch.play_sounds"),
                    self.settings.couch_sounds,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.couch_sounds = !this.settings.couch_sounds;
                    this.send(Command::Settings(Box::new(this.settings.clone())));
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
                    this.send(Command::Settings(Box::new(this.settings.clone())));
                    cx.notify();
                })),
            )
            .child(
                checkbox(
                    "set-couch-trailers",
                    theme,
                    t!("couch.play_trailers"),
                    self.settings.couch_trailers,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.couch_trailers = !this.settings.couch_trailers;
                    this.send(Command::Settings(Box::new(this.settings.clone())));
                    cx.notify();
                })),
            )
            .child(
                checkbox(
                    "set-couch-music",
                    theme,
                    t!("couch.play_music"),
                    self.settings.couch_music,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.couch_music = !this.settings.couch_music;
                    this.send(Command::Settings(Box::new(this.settings.clone())));
                    cx.notify();
                })),
            );
        let mut hotkey_row = div().flex().flex_row().flex_wrap().gap(SPACE_2);
        for key in OverlayHotkey::PANEL {
            let active = self.settings.overlay_hotkey == key;
            hotkey_row = hotkey_row.child(
                btn_compact(
                    ("overlay-hotkey", key as usize),
                    theme,
                    key.label(),
                    None,
                    active,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings.overlay_hotkey = key;
                    this.sync_overlay_hotkey();
                    this.send(Command::Settings(Box::new(this.settings.clone())));
                    cx.notify();
                })),
            );
        }
        let mut parts = div().flex().flex_row().flex_wrap().gap(SPACE_2);
        for part in PanelPart::ALL {
            let shown = !self.settings.panel_hides.contains(&part);
            parts = parts.child(
                btn_compact(
                    ("panel-part", part as usize),
                    theme,
                    part.label(),
                    shown.then_some(Icon::Check),
                    shown,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let hides = &mut this.settings.panel_hides;
                    if shown {
                        hides.push(part);
                    } else {
                        hides.retain(|hidden| *hidden != part);
                    }
                    this.send(Command::Settings(Box::new(this.settings.clone())));
                    cx.notify();
                })),
            );
        }
        let overlay = section_group(theme, t!("overlay.title"), t!("overlay.note"))
            .child(
                checkbox(
                    "set-game-overlay",
                    theme,
                    t!("overlay.enable"),
                    self.settings.game_overlay,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.game_overlay = !this.settings.game_overlay;
                    this.sync_overlay_hotkey();
                    this.send(Command::Settings(Box::new(this.settings.clone())));
                    cx.notify();
                })),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(t!("overlay.shortcut")),
                    )
                    .child(hotkey_row),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(t!("overlay.shows")),
                    )
                    .child(parts),
            )
            .child(
                div().flex().child(
                    btn_standard(
                        "preview-overlay",
                        theme,
                        t!("overlay.preview"),
                        Some(Icon::Picture),
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.preview_overlay(cx))),
                ),
            );
        let mut clip_keys = div().flex().flex_row().flex_wrap().gap(SPACE_2);
        for key in OverlayHotkey::CLIP {
            let active = self.settings.clip_hotkey == key;
            clip_keys = clip_keys.child(
                btn_compact(
                    ("clip-hotkey", key as usize),
                    theme,
                    key.label(),
                    None,
                    active,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings.clip_hotkey = key;
                    this.sync_overlay_hotkey();
                    this.send(Command::Settings(Box::new(this.settings.clone())));
                    cx.notify();
                })),
            );
        }
        let mut clip_lengths = div().flex().flex_row().flex_wrap().gap(SPACE_2);
        for seconds in bohca_clips::LENGTHS {
            let active = self.settings.clip_seconds == seconds;
            clip_lengths = clip_lengths.child(
                btn_compact(
                    ("clip-length", seconds as usize),
                    theme,
                    match seconds {
                        0..60 => t!("clips.seconds", count = seconds),
                        _ => t!("clips.minutes", count = seconds / 60),
                    },
                    None,
                    active,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings.clip_seconds = seconds;
                    this.send(Command::Settings(Box::new(this.settings.clone())));
                    cx.notify();
                })),
            );
        }
        let clips = section_group(theme, t!("clips.title"), t!("clips.note"))
            .children((self.clips_possible == Some(false)).then(|| {
                div()
                    .text_size(px(12.5))
                    .text_color(theme.warning_text)
                    .child(t!("clips.one_card"))
            }))
            .child(
                checkbox(
                    "set-game-clips",
                    theme,
                    t!("clips.enable"),
                    self.settings.game_clips,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.game_clips = !this.settings.game_clips;
                    this.sync_overlay_hotkey();
                    this.send(Command::Settings(Box::new(this.settings.clone())));
                    cx.notify();
                })),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(t!("clips.length")),
                    )
                    .child(clip_lengths)
                    .children((self.settings.clip_seconds > 60).then(|| {
                        div()
                            .text_size(px(12.0))
                            .text_color(theme.text_muted)
                            .child(t!("clips.long_ones_on_the_disk"))
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(t!("overlay.shortcut")),
                    )
                    .child(clip_keys),
            );
        let mut pad_keys = section_group(theme, t!("pad_keys.title"), t!("pad_keys.note"));
        for act in PadAct::ALL {
            let chosen = self.settings.pad_keys.of(act);
            let mut row = div().flex().flex_row().flex_wrap().gap(SPACE_2);
            let keys = (PadKey::ALL.into_iter()).map(Some);
            for (n, key) in std::iter::once(None).chain(keys).enumerate() {
                let label = key.map_or(t!("pad_keys.none"), PadKey::sign);
                row = row.child(
                    btn_compact(
                        ("pad-key", act as usize * 10 + n),
                        theme,
                        label,
                        None,
                        chosen == key,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.pad_keys.choose(act, key);
                        this.sync_overlay_hotkey();
                        this.send(Command::Settings(Box::new(this.settings.clone())));
                        cx.notify();
                    })),
                );
            }
            let without_clips =
                act == PadAct::Clip && chosen.is_some() && !self.settings.game_clips;
            pad_keys = pad_keys.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(act.label()),
                    )
                    .child(row)
                    .when(without_clips, |d| {
                        d.child(
                            div()
                                .text_size(px(12.5))
                                .text_color(theme.warning_text)
                                .child(t!("pad_keys.clips_are_off")),
                        )
                    }),
            );
        }
        let mut moments = div().flex().flex_row().flex_wrap().gap(SPACE_2);
        for (n, moment) in Moment::ALL.into_iter().enumerate() {
            let active = self.settings.achievement_moment == moment;
            moments = moments.child(
                btn_compact(("moment", n), theme, moment.label(), None, active).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.settings.achievement_moment = moment;
                        this.send(Command::Settings(Box::new(this.settings.clone())));
                        cx.notify();
                    }),
                ),
            );
        }
        let without_clips = self.settings.achievement_moment == Moment::Clip
            && !(self.settings.game_clips && self.clips_possible == Some(true));
        let moments = section_group(theme, t!("moments.title"), t!("moments.note"))
            .child(moments)
            .children(without_clips.then(|| {
                div()
                    .text_size(px(12.5))
                    .text_color(theme.text_muted)
                    .child(t!("moments.without_clips"))
            }));
        let needs_leave = self.settings.measure_frames && !self.frames_allowed;
        let frames = section_group(theme, t!("frames.title"), t!("frames.note"))
            .child(
                checkbox(
                    "set-measure-frames",
                    theme,
                    t!("frames.enable"),
                    self.settings.measure_frames,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.measure_frames = !this.settings.measure_frames;
                    this.send(Command::Settings(Box::new(this.settings.clone())));
                    cx.notify();
                })),
            )
            .when(needs_leave, |d| {
                d.child(
                    div()
                        .text_size(px(12.5))
                        .text_color(theme.warning_text)
                        .child(t!("frames.not_allowed")),
                )
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(theme.text_muted)
                        .child(t!("frames.how_to_allow")),
                )
                .child(
                    div().flex().child(
                        btn_standard(
                            "allow-frames",
                            theme,
                            t!("frames.ask"),
                            Some(Icon::Lock),
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, _| this.send(Command::AllowFrames))),
                    ),
                )
            });
        let after = section_group(theme, t!("after.title"), t!("after.note"))
            .child(
                checkbox(
                    "set-sum-up",
                    theme,
                    t!("after.sum_up"),
                    self.settings.sum_up_after_game,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.sum_up_after_game = !this.settings.sum_up_after_game;
                    this.send(Command::Settings(Box::new(this.settings.clone())));
                    cx.notify();
                })),
            )
            .child(
                checkbox(
                    "set-front-after",
                    theme,
                    t!("after.come_to_front"),
                    self.settings.front_after_game,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.front_after_game = !this.settings.front_after_game;
                    this.send(Command::Settings(Box::new(this.settings.clone())));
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
                this.send(Command::Settings(Box::new(this.settings.clone())));
                cx.notify();
            })),
        )
        .child(
            checkbox(
                "set-look-before",
                theme,
                t!("before.look_before_start"),
                self.settings.look_before_start,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings.look_before_start = !this.settings.look_before_start;
                this.send(Command::Settings(Box::new(this.settings.clone())));
                cx.notify();
            })),
        )
        .child(
            div()
                .text_size(px(11.5))
                .text_color(theme.text_muted)
                .child(t!("before.about_the_look")),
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
                this.send(Command::Settings(Box::new(this.settings.clone())));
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
                this.send(Command::Settings(Box::new(this.settings.clone())));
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
                this.send(Command::Settings(Box::new(this.settings.clone())));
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
                this.send(Command::Settings(Box::new(this.settings.clone())));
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
                this.send(Command::Settings(Box::new(this.settings.clone())));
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
                this.send(Command::Settings(Box::new(this.settings.clone())));
                cx.notify();
            })),
        )
        .child(
            checkbox(
                "set-auto-save-backups",
                theme,
                t!("settings.auto_save_backups"),
                self.settings.auto_save_backups,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings.auto_save_backups = !this.settings.auto_save_backups;
                this.send(Command::Settings(Box::new(this.settings.clone())));
                cx.notify();
            })),
        )
        .when(self.settings.auto_save_backups, |d| {
            let mut row = div().flex().flex_row().flex_wrap().gap(SPACE_2);
            for keep in [3usize, 5, 10, 20] {
                let active = self.settings.max_auto_save_backups == keep;
                row = row.child(
                    btn_compact(
                        ("auto-save-keep", keep),
                        theme,
                        keep.to_string(),
                        None,
                        active,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.max_auto_save_backups = keep;
                        this.send(Command::Settings(Box::new(this.settings.clone())));
                        cx.notify();
                    })),
                );
            }
            let mut times = div().flex().flex_row().flex_wrap().gap(SPACE_2);
            for minutes in [0u32, 10, 20, 30, 60] {
                let active = self.settings.save_backup_minutes == minutes;
                times = times.child(
                    btn_compact(
                        ("auto-save-while-playing", minutes as usize),
                        theme,
                        match minutes {
                            0 => t!("sources.never").into(),
                            _ => t!("settings.every_minutes", count = minutes),
                        },
                        None,
                        active,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.save_backup_minutes = minutes;
                        this.send(Command::Settings(Box::new(this.settings.clone())));
                        cx.notify();
                    })),
                );
            }
            let under = |label: &'static str, row| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .pl(SPACE_6)
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(theme.text_muted)
                            .child(label),
                    )
                    .child(row)
            };
            d.child(under(t!("settings.keep_auto_backups"), row))
                .child(under(t!("settings.back_up_while_playing"), times))
        })
        .child(
            checkbox(
                "set-news",
                theme,
                t!("news.show_on_the_home_page"),
                self.settings.news,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings.news = !this.settings.news;
                this.send(Command::Settings(Box::new(this.settings.clone())));
                cx.notify();
            })),
        )
        .child(self.friends_switches(theme, cx))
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
                    this.send(Command::Settings(Box::new(this.settings.clone())));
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
                        this.send(Command::Settings(Box::new(this.settings.clone())));
                    } else {
                        this.error = Some(t!("settings.steam_roots_must_be_absolute_paths").into());
                    }
                    cx.notify();
                })),
            ),
        );

        let custom_fields = {
            let mut body =
                section_group(theme, t!("custom_fields.title"), t!("custom_fields.note")).child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(SPACE_2)
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(180.0))
                                .child(self.custom_field_input.clone()),
                        )
                        .child(
                            btn_standard(
                                "cf-add",
                                theme,
                                t!("custom_fields.add"),
                                Some(Icon::Plus),
                                false,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                let label = this.custom_field_input.read(cx).text().to_owned();
                                this.add_custom_field(&label, cx);
                            })),
                        ),
                );
            let presets = [
                t!("custom_fields.preset_engine"),
                t!("custom_fields.preset_price"),
                t!("custom_fields.preset_edition"),
            ];
            let missing_presets: Vec<&'static str> = presets
                .into_iter()
                .filter(|label| {
                    let slug = custom_field_slug(label);
                    !slug.is_empty() && !self.settings.custom_fields.iter().any(|f| f.key == slug)
                })
                .collect();
            if !missing_presets.is_empty() {
                let mut row = div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(SPACE_1);
                for (i, label) in missing_presets.into_iter().enumerate() {
                    row = row.child(
                        btn_compact(("cf-preset", i), theme, label, Some(Icon::Plus), false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.add_custom_field(label, cx);
                            })),
                    );
                }
                body = body.child(row);
            }
            if !self.settings.custom_fields.is_empty() {
                let mut list = div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(SPACE_2);
                for (i, def) in self.settings.custom_fields.iter().enumerate() {
                    let key = def.key.clone();
                    list = list.child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(SPACE_1)
                            .pl(SPACE_2)
                            .pr(px(4.0))
                            .py(px(3.0))
                            .rounded(RADIUS_SM)
                            .bg(theme.glass)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(theme.text)
                                    .child(def.label.clone()),
                            )
                            .child(
                                btn_compact(("cf-remove", i), theme, "", Some(Icon::Close), false)
                                    .named(t!("custom_fields.remove"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.settings.custom_fields.retain(|f| f.key != key);
                                        if this
                                            .filters
                                            .custom_field
                                            .as_ref()
                                            .is_some_and(|(k, _)| k == &key)
                                        {
                                            this.filters.custom_field = None;
                                            this.refilter();
                                        }
                                        this.send(Command::Settings(Box::new(
                                            this.settings.clone(),
                                        )));
                                        cx.notify();
                                    })),
                            ),
                    );
                }
                body = body.child(list);
            }
            body
        };

        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(SPACE_4)
            .child(language)
            .child(appearance)
            .child(couch)
            .child(overlay)
            .child(clips)
            .child(pad_keys)
            .child(moments)
            .child(frames)
            .child(after)
            .child(self.render_companions_settings(theme, cx))
            .child(custom_fields)
            .child(accessibility)
            .child(connectivity)
            .child(self.render_download_settings(theme, cx))
            .child(self.render_update_settings(theme, cx))
            .child(care)
            .child(steam_itch)
    }

    pub(super) fn render_market_selector(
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
                    this.send(Command::Settings(Box::new(this.settings.clone())));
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
        for slot in CREDENTIAL_SLOTS {
            let CredentialSlot {
                id: slot,
                label,
                url,
                ..
            } = slot;
            let label = text(label);
            let saved = self.credentials.get(slot).copied().unwrap_or(false);
            let active_slot = self.secret_slot == slot;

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
                                    move |this, _, _, cx| {
                                        // The steps on that page are told below.
                                        this.secret_slot = slot.into();
                                        cx.open_url(url);
                                        cx.notify();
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

        let selected = (CREDENTIAL_SLOTS.iter()).find(|slot| slot.id == self.secret_slot);
        let selected_label = selected.map_or(t!("settings.credential"), |slot| text(slot.label));
        let how = selected.map_or(t!("settings.click_a_credential_row_above_to"), |slot| {
            text(slot.how)
        });
        let needs_steam_id = self.secret_slot == "steam_key";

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
                    how,
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(SPACE_2)
                        .when(needs_steam_id, |d| {
                            d.child(div().w(px(230.0)).child(self.steam_id_input.clone()))
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(220.0))
                                .child(self.secret_value_input.clone()),
                        )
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
                                    let steam_id =
                                        this.steam_id_input.read(cx).text().trim().to_owned();
                                    if this.secret_slot == "steam_key"
                                        && steam_id != this.settings.steam_id
                                    {
                                        this.settings.steam_id = steam_id;
                                        this.send(Command::Settings(Box::new(
                                            this.settings.clone(),
                                        )));
                                        cx.notify();
                                    }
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
                        this.send(Command::Settings(Box::new(this.settings.clone())));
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

        let newest = crate::worker::library_backups::list(&self.paths.backups)
            .first()
            .map(|(at, _)| super::state::format_relative_time(*at));
        col = col.child(
            section_group(
                theme,
                t!("backups.library_title"),
                t!("backups.library_note"),
            )
            .child(
                checkbox(
                    "stor-library-backups",
                    theme,
                    t!("backups.library_daily"),
                    self.settings.library_backups,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.library_backups = !this.settings.library_backups;
                    this.send(Command::Settings(Box::new(this.settings.clone())));
                    cx.notify();
                })),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme.text_muted)
                    .child(match newest {
                        Some(when) => t!("backups.library_newest", when = when),
                        None => t!("backups.library_none").into(),
                    }),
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
                                this.send(Command::Settings(Box::new(this.settings.clone())));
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
                                this.send(Command::Settings(Box::new(this.settings.clone())));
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
                                this.send(Command::Settings(Box::new(this.settings.clone())));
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
                                this.send(Command::Settings(Box::new(this.settings.clone())));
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
