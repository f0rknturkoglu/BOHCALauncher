//! Finds single settings by name, for the field beside the settings and for Ctrl+K, and leads
//! to the one that was chosen.
use super::{
    BohcaApp,
    assets::Icon,
    components::{Sought, icon_svg, surface_card, text_input::TextInput},
    reach::Reach,
    settings::{CREDENTIAL_SLOTS, EMULATORS_TAB, SETTINGS_TABS, SYNC_TAB},
    theme::{
        RADIUS_CONTROL, RADIUS_MD, SPACE_1, SPACE_2, SPACE_3, TEXT_BASE, TEXT_SM, ThemeTokens,
    },
};
use crate::worker::discord::is_possible;
use bohca_core::{
    i18n::{Language, language, text, text_in},
    search::{Fit, Search, SearchKey},
    t,
};
use gpui::{
    AnyElement, Context, Entity, FontWeight, Role, ScrollAnchor, Window, div, prelude::*, px,
};
use std::{cell::Cell, rc::Rc, time::Duration};

const ACCOUNTS_TAB: usize = 1;
const KEYS_TAB: usize = 2;
const STORAGE_TAB: usize = 3;
const JOBS_TAB: usize = 4;

/// A card of the settings: its page, the names of its title and its explanation, and what can
/// be set in it.
struct Group {
    tab: usize,
    title: &'static str,
    about: &'static str,
    settings: &'static [&'static str],
}

const fn group(
    tab: usize,
    title: &'static str,
    about: &'static str,
    settings: &'static [&'static str],
) -> Group {
    Group {
        tab,
        title,
        about,
        settings,
    }
}

/// Only there in a BOHCA that Discord knows.
const DISCORD: &str = "friends.show_in_discord";
const KEYS: &str = "settings.saved_credentials_windows_credential";

/// In the order of the pages. A test compares it with them.
static GROUPS: [Group; 40] = [
    group(0, "settings.language", "settings.language_note", &[]),
    group(
        0,
        "settings.appearance",
        "settings.theme_mode_color_palette_game_page",
        &[
            "settings.theme_mode",
            "settings.color_palette",
            "settings.game_page_ambience",
            "settings.embedded_trailer_autoplay",
            "settings.display_refresh",
            "settings.hide_duplicate_entries_by_source",
        ],
    ),
    group(
        0,
        "couch.mode",
        "couch.mode_note",
        &[
            "couch.open_at_start",
            "couch.open_with_the_button",
            "couch.when_a_controller_comes",
            "couch.play_sounds",
            "couch.animated_covers",
            "couch.play_trailers",
            "couch.play_music",
        ],
    ),
    group(
        0,
        "overlay.title",
        "overlay.note",
        &["overlay.enable", "overlay.shows"],
    ),
    group(
        0,
        "clips.title",
        "clips.note",
        &["clips.enable", "clips.length"],
    ),
    group(
        0,
        "pad_keys.title",
        "pad_keys.note",
        &["pad_keys.panel", "pad_keys.clip", "overlay.screenshot"],
    ),
    group(0, "moments.title", "moments.note", &[]),
    group(0, "frames.title", "frames.note", &["frames.enable"]),
    group(
        0,
        "after.title",
        "after.note",
        &["after.sum_up", "after.come_to_front"],
    ),
    group(
        0,
        "notices.title",
        "notices.note",
        &["notices.quiet_in_game"],
    ),
    group(
        0,
        "companions.title",
        "companions.note",
        &["companions.add"],
    ),
    group(0, "custom_fields.title", "custom_fields.note", &[]),
    group(
        0,
        "settings.accessibility",
        "settings.accessibility_note",
        &[
            "settings.interface_size",
            "settings.high_contrast",
            "settings.reduce_motion",
        ],
    ),
    group(
        0,
        "settings.startup_connectivity",
        "settings.store_region_system_tray_behavior",
        &[
            "settings.keep_running_beside_the_clock_when",
            "before.look_before_start",
            "settings.start_with_windows_hidden_beside_the",
            "settings.discover_steam_installations_when",
            "settings.count_playtime_of_games_started",
            "settings.check_configured_provider_connections",
            "settings.offline_mode_do_not_contact_remote",
            "settings.microsoft_store_region_2_letter_iso",
        ],
    ),
    group(
        0,
        "downloads.downloads",
        "downloads.settings_explained",
        &["downloads.keep_installers", "care.look_once_a_day"],
    ),
    group(
        0,
        "updates.updates",
        "updates.bohca_only_asks_github_for_the",
        &["updates.look_for_a_new_version_once"],
    ),
    group(
        0,
        "settings.automatic_library_care",
        "settings.control_background_artwork",
        &[
            "settings.automatically_download_missing_artwork",
            "settings.automatically_look_up_howlongtobeat",
            "settings.auto_save_backups",
            "settings.keep_auto_backups",
            "settings.back_up_while_playing",
            "news.show_on_the_home_page",
            "friends.on_the_home_page",
            DISCORD,
        ],
    ),
    group(
        0,
        "settings.steam_itch_io_options",
        "settings.steamid64_custom_steam_library_roots",
        &[
            "settings.additional_steam_library_folders_one",
            "settings.itch_io_oauth_client_id_optional",
        ],
    ),
    group(
        ACCOUNTS_TAB,
        "common.connection_health",
        "settings.live_verification_status_for_accounts",
        &[],
    ),
    group(
        ACCOUNTS_TAB,
        "settings.local_launcher_clients",
        "settings.scan_local_installations_for_clients",
        &[],
    ),
    // Its settings are the keys themselves.
    group(
        KEYS_TAB,
        KEYS,
        "settings.api_keys_and_tokens_are_encrypted",
        &[],
    ),
    group(
        KEYS_TAB,
        "RetroAchievements",
        "settings.retro_achievements_needs_your_name",
        &[],
    ),
    group(
        EMULATORS_TAB,
        "emulators.folders_with_your_games",
        "emulators.bohca_only_reads_these_folders",
        &[],
    ),
    group(
        EMULATORS_TAB,
        "emulators.on_this_pc",
        "emulators.they_keep_their_own_settings",
        &[],
    ),
    group(
        EMULATORS_TAB,
        "emulators.how_each_console_is_played",
        "emulators.the_choice_is_for_all_its_games",
        &[],
    ),
    group(
        STORAGE_TAB,
        "settings.paths_library_portability",
        "settings.locked_user_fields_igdb_metadata_store",
        &[
            "settings.export_json",
            "settings.import_json",
            "settings.create_sqlite_backup",
            "settings.restore_hidden_games",
        ],
    ),
    group(
        STORAGE_TAB,
        "backups.library_title",
        "backups.library_note",
        &["backups.library_daily"],
    ),
    group(
        STORAGE_TAB,
        "settings.restore_a_library",
        "restoring.note",
        &["settings.choose_backup_to_restore"],
    ),
    group(
        STORAGE_TAB,
        "moving.title",
        "moving.note",
        &["moving.with_pictures"],
    ),
    group(STORAGE_TAB, "report.title", "report.note", &["report.show"]),
    group(
        STORAGE_TAB,
        "settings.saved_smart_views",
        "settings.keep_your_current_search_and_library",
        &[],
    ),
    group(
        STORAGE_TAB,
        "settings.migrate_from_playnite",
        "settings.bring_an_existing_playnite_library",
        &[],
    ),
    group(
        STORAGE_TAB,
        "settings.artwork_cache",
        "settings.selected_artwork_is_always_protected",
        &["settings.clean_unused_artwork"],
    ),
    group(
        SYNC_TAB,
        "pc_sync.keep_your_pcs_the_same",
        "pc_sync.how_it_works",
        &[],
    ),
    group(SYNC_TAB, "pc_sync.syncing_is_on", "", &[]),
    group(
        SYNC_TAB,
        "pc_sync.saves",
        "pc_sync.how_saves_are_synced",
        &["pc_sync.sync_saves_too"],
    ),
    group(
        SYNC_TAB,
        "pc_sync.your_other_pcs",
        "pc_sync.this_pc_is_called",
        &[],
    ),
    group(SYNC_TAB, "pc_sync.what_is_synced", "", &[]),
    group(
        JOBS_TAB,
        "settings.background_download_queue",
        "settings.pause_resume_retry_failed_tasks_or",
        &[],
    ),
    group(JOBS_TAB, "requests.title", "requests.note", &[]),
];

/// A group of settings, or a single one in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Entry {
    group: usize,
    setting: Option<&'static str>,
}

impl Entry {
    fn group(self) -> &'static Group {
        &GROUPS[self.group]
    }

    /// The name of its text.
    pub(super) fn label(self) -> &'static str {
        self.setting.unwrap_or(self.group().title)
    }

    /// The text that tells where it is.
    pub(super) fn place(self) -> &'static str {
        if self.setting.is_some() {
            self.group().title
        } else {
            SETTINGS_TABS[self.group().tab].0
        }
    }

    /// The text that explains it, if it is a whole group.
    pub(super) fn about(self) -> &'static str {
        if self.setting.is_some() {
            ""
        } else {
            self.group().about
        }
    }

    pub(super) fn icon(self) -> Icon {
        SETTINGS_TABS[self.group().tab].1
    }
}

/// Everything that can be found. `synced` says whether the PCs are kept the same, as half of
/// that page is only there then.
pub(super) fn entries(synced: bool) -> impl Iterator<Item = Entry> {
    (GROUPS.iter().enumerate())
        .filter(move |(_, group)| match group.title {
            "pc_sync.keep_your_pcs_the_same" => !synced,
            "pc_sync.syncing_is_on" | "pc_sync.saves" | "pc_sync.your_other_pcs" => synced,
            _ => true,
        })
        .flat_map(|(at, group)| {
            let keys = (group.title == KEYS).then_some(&CREDENTIAL_SLOTS);
            let keys = keys.into_iter().flatten().map(|slot| slot.label);
            let settings = (group.settings.iter().copied())
                .filter(|setting| *setting != DISCORD || is_possible())
                .chain(keys);
            std::iter::once(None)
                .chain(settings.map(Some))
                .map(move |setting| Entry { group: at, setting })
        })
}

/// The entries for what was typed, in the chosen language or in English, the best first.
fn find(typed: &str, synced: bool) -> Vec<Entry> {
    let key = SearchKey::new(typed);
    if key.is_empty() {
        return Vec::new();
    }
    let languages = [language(), Language::English];
    let names: Vec<(Entry, [SearchKey; 2])> = entries(synced)
        .map(|entry| {
            let name = |language| SearchKey::new(text_in(language, entry.label()));
            (entry, languages.map(name))
        })
        .collect();
    let about = |entry: Entry| {
        let tab = SETTINGS_TABS[entry.group().tab].0;
        let told = (entry.setting.is_none()).then(|| {
            languages.map(|language| [entry.about(), tab].map(|key| text_in(language, key)))
        });
        (told.into_iter().flatten().flatten()).any(|told| {
            SearchKey::new(told)
                .fit(&key)
                .is_some_and(|fit| fit <= Fit::Words)
        })
    };
    let mut found: Vec<((bool, Fit), Entry)> = (names.iter())
        .filter_map(|(entry, names)| {
            let by_name = names.iter().filter_map(|name| name.fit(&key)).min();
            let rank = match by_name {
                Some(fit) => (false, fit),
                None if about(*entry) => (true, Fit::Words),
                None => return None,
            };
            Some((rank, *entry))
        })
        .collect();
    found.sort_by_key(|(rank, _)| *rank);
    if found.is_empty() {
        let search = Search::new(typed, names.iter().flat_map(|(_, names)| names));
        if search.is_close_only() {
            return (names.iter())
                .filter(|(_, names)| names.iter().any(|name| search.accepts(name)))
                .map(|(entry, _)| *entry)
                .collect();
        }
    }
    found.into_iter().map(|(_, entry)| entry).collect()
}

/// The setting that was chosen; the page scrolls to it once it has been drawn.
pub(super) struct Goal {
    pub sought: Sought,
    waits: Cell<bool>,
}

/// Room above a setting, which shows what it belongs to.
const ABOVE: f32 = 120.0;
const SHOWN_FOR: Duration = Duration::from_secs(4);

impl BohcaApp {
    pub(super) fn settings_search(cx: &mut Context<Self>) -> Entity<TextInput> {
        let weak = cx.entity().downgrade();
        cx.new(move |cx| {
            let typing = weak.clone();
            TextInput::new(cx, "settings.search")
                .borderless(true)
                .on_change(move |typed, _, cx| {
                    let _ = typing.update(cx, |app, cx| {
                        typed.trim().clone_into(&mut app.settings_query);
                        cx.notify();
                    });
                })
                .on_submit(move |_, _, cx| {
                    let _ = weak.update(cx, |app, cx| {
                        if let Some(&first) = app.found_settings().first() {
                            app.open_setting(first, cx);
                        }
                    });
                })
        })
    }

    pub(super) fn is_synced(&self) -> bool {
        self.pc_sync.state.folder.is_some()
    }

    fn found_settings(&self) -> Vec<Entry> {
        find(&self.settings_query, self.is_synced())
    }

    pub(super) fn clear_settings_search(&mut self, cx: &mut Context<Self>) {
        self.settings_query.clear();
        self.settings_input
            .update(cx, |input, cx| input.set_text("", cx));
        cx.notify();
    }

    /// Opens the page of a setting, scrolls to it and marks it for a moment.
    pub(super) fn open_setting(&mut self, entry: Entry, cx: &mut Context<Self>) {
        self.open_settings_tab(entry.group().tab, cx);
        let sought = Sought {
            group: text(entry.group().title).into(),
            setting: entry.setting.map(|setting| text(setting).into()),
            anchor: ScrollAnchor::for_handle(self.settings_scroll.clone()),
            drawn: Rc::new(Cell::new(None)),
        };
        let drawn = sought.drawn.clone();
        self.settings_goal = Some(Goal {
            sought,
            waits: Cell::new(true),
        });
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SHOWN_FOR).await;
            let _ = this.update(cx, |app, cx| {
                let goal = app.settings_goal.as_ref();
                if goal.is_some_and(|goal| Rc::ptr_eq(&goal.sought.drawn, &drawn)) {
                    app.settings_goal = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Called once the page is built: then the setting has a place to scroll to.
    pub(super) fn follow_goal(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(goal) = &self.settings_goal else {
            return;
        };
        let Some(single) = goal.sought.drawn.get() else {
            return;
        };
        if !goal.waits.replace(false) {
            return;
        }
        goal.sought.anchor.scroll_to(window, cx);
        cx.on_next_frame(window, move |app, _, cx| {
            if single {
                let mut offset = app.settings_scroll.offset();
                offset.y = (offset.y + px(ABOVE)).min(px(0.0));
                app.settings_scroll.set_offset(offset);
            }
            cx.notify();
        });
    }

    pub(super) fn render_settings_search(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let hover = theme.glass_hover;
        div()
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .gap(SPACE_2)
            .h(px(36.0))
            .px(SPACE_3)
            .mb(SPACE_2)
            .rounded(RADIUS_CONTROL)
            .bg(theme.glass)
            .border_1()
            .border_color(theme.glass_border)
            .child(icon_svg(Icon::Search, 14.0, theme.text_muted))
            .child(div().flex_1().min_w_0().child(self.settings_input.clone()))
            .when(!self.settings_query.is_empty(), |d| {
                d.child(
                    div()
                        .id("settings-search-clear")
                        .named(t!("couch.clear"))
                        .p(px(3.0))
                        .rounded(RADIUS_MD)
                        .cursor_pointer()
                        .hover(move |style| style.bg(hover))
                        .child(icon_svg(Icon::Close, 12.0, theme.text_muted))
                        .on_click(cx.listener(|this, _, _, cx| this.clear_settings_search(cx))),
                )
            })
            .into_any_element()
    }

    pub(super) fn render_found_settings(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let found = self.found_settings();
        if found.is_empty() {
            return div()
                .py(SPACE_3)
                .text_size(TEXT_BASE)
                .text_color(theme.text_muted)
                .child(t!("settings.nothing_found"))
                .into_any_element();
        }
        let hover = theme.glass;
        let rows = found.into_iter().enumerate().map(|(at, entry)| {
            div()
                .id(("setting-found", at))
                .reach(Role::Link, text(entry.label()))
                .flex()
                .flex_row()
                .items_center()
                .gap(SPACE_3)
                .px(SPACE_3)
                .py(px(9.0))
                .rounded(RADIUS_MD)
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .child(icon_svg(entry.icon(), 16.0, theme.text_muted))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(TEXT_BASE)
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.text)
                                .child(text(entry.label())),
                        )
                        .child(
                            div()
                                .text_size(TEXT_SM)
                                .text_color(theme.text_muted)
                                .child(text(entry.place())),
                        ),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.open_setting(entry, cx)))
        });
        surface_card(theme)
            .w_full()
            .gap(SPACE_1)
            .children(rows)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGES: [&str; 5] = [
        include_str!("settings.rs"),
        include_str!("emulators.rs"),
        include_str!("pc_sync.rs"),
        include_str!("requests.rs"),
        include_str!("updates.rs"),
    ];
    /// Its title changes with the key that is chosen above it.
    const NOT_FOUND: [&str; 1] = ["settings.update_label"];

    /// The name of the first text after each place where `call` is written.
    fn named_after(source: &'static str, call: &str) -> Vec<&'static str> {
        (source.split(call).skip(1))
            .filter_map(|rest| {
                let near = rest.get(..260.min(rest.len())).unwrap_or(rest);
                near.split_once("t!(")?.1.split('"').nth(1)
            })
            .collect()
    }

    #[test]
    fn every_group_and_switch_can_be_found() {
        let known: Vec<&str> = entries(true)
            .chain(entries(false))
            .map(Entry::label)
            .collect();
        for source in PAGES {
            let titles = named_after(source, "section_group(");
            let switches = named_after(source, "checkbox(");
            for key in titles.into_iter().chain(switches) {
                let is_known = known.contains(&key) || NOT_FOUND.contains(&key) || key == DISCORD;
                // The explanation follows a title that is not a text.
                let explains = GROUPS.iter().any(|group| group.about == key);
                assert!(is_known || explains, "{key} is missing from the index");
            }
        }
        for entry in entries(true) {
            assert_ne!(text_in(Language::English, entry.place()), "");
        }
    }

    #[test]
    fn a_setting_is_found_by_its_name_its_group_and_with_a_mistake() {
        let labels =
            |typed| -> Vec<&str> { find(typed, false).into_iter().map(Entry::label).collect() };
        assert_eq!(labels("high contrast")[0], "settings.high_contrast");
        // Both keys, before a group that only mentions it.
        let igdb = labels("igdb");
        assert!(
            igdb[..2]
                .iter()
                .all(|key| key.starts_with("settings.igdb_twitch"))
        );
        // From the explanation of the group.
        assert!(labels("tray").contains(&"settings.startup_connectivity"));
        assert_eq!(labels("contarst")[0], "settings.high_contrast");
        assert!(labels("").is_empty());
        assert!(labels("qqqqqqq").is_empty());
        // That half of the page is not there yet.
        assert!(!labels("saves").contains(&"pc_sync.sync_saves_too"));
    }
}
