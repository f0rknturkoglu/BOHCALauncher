//! Ctrl+K: every game, page and action in one list that needs no mouse.

use crate::ui::details::DetailTab;
use crate::ui::edits::status_icon;
use crate::{
    ui::{
        BohcaApp, OpenPalette, PaletteDown, PaletteOpenPage, PaletteUp,
        assets::Icon,
        cards::format_playtime,
        components::{icon_svg, provider_mark, surface_elevated},
        settings::{EMULATORS_TAB, SETTINGS_TABS, SYNC_TAB},
        settings_index::{Entry, entries},
        state::{CardMeta, Surface, format_relative_time},
        theme::{
            RADIUS_MD, RADIUS_SM, SPACE_1, SPACE_2, SPACE_3, SPACE_4, TEXT_BASE, TEXT_MD, TEXT_SM,
            TEXT_XS, ThemeTokens, rgba_u8,
        },
    },
    worker::Command,
};
use bohca_core::collections::{Rule, SmartCollection};
use bohca_core::edits::{Edit, Status};
use bohca_core::t;
use bohca_core::{
    Preset, ThemeMode,
    i18n::{Language, language, text_in},
    search::{Fit, Search, SearchKey},
};
use gpui::{
    AnyElement, Context, FocusHandle, Focusable, FontWeight, MouseButton, MouseMoveEvent, Role,
    ScrollHandle, SharedString, Window, div, prelude::*, px,
};
use std::cmp::Reverse;

/// Games offered before anything is typed.
const RECENT_GAMES: usize = 5;
const FOUND_GAMES: usize = 8;
const FOUND_PLACES: usize = 6;
const WIDTH: f32 = 640.0;
const ROW_HEIGHT: f32 = 48.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Group {
    /// The games that a sentence asks for.
    Asked,
    Games,
    ThisGame,
    Pages,
    Actions,
    /// Single settings; only offered for what is typed.
    Settings,
    Library,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Favorite,
    /// The bool says whether the game already has it; then it is cleared.
    Status(Status, bool),
    Notes,
    Undo,
    SelectGames,
    Suggest,
    EditDetails,
    AddGame,
    AddWindowsApps,
    NewSmartCollection,
    SyncStores,
    Offline,
    Downloads,
    LookForUpdates,
    LibraryView,
    Theme(ThemeMode),
    Language(Language),
    Activity,
    Couch,
    Overlay,
    Quit,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    Game(String),
    Page(Surface),
    SettingsTab(usize),
    Setting(Entry),
    Collection(Preset),
    Smart(u32),
    /// Looks for the typed text in the library itself, which also searches tags.
    Library(String),
    Do(Action),
    /// Everything in the library that these rules fit.
    Fitting(Vec<Rule>),
}

/// A game that can be found.
struct Candidate {
    id: String,
    name: SearchKey,
    ready: bool,
    last_played: Option<i64>,
}

/// A page or an action that can be found.
struct Place {
    row: Row,
    name: SearchKey,
    /// Other words people use for it.
    also: SearchKey,
    /// The same words as written, to add the English ones to.
    words: &'static str,
}

impl Place {
    /// Makes this place answer to its English name and words too.
    fn also_as(&mut self, english: &Self) {
        let words = format!("{} {} {}", self.words, english.row.label, english.words);
        self.also = SearchKey::new(&words);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    group: Group,
    target: Target,
    icon: Icon,
    label: SharedString,
    /// Where it leads, for pages inside another page.
    note: &'static str,
}

impl Row {
    fn game(id: String) -> Self {
        Self {
            group: Group::Games,
            target: Target::Game(id),
            icon: Icon::Library,
            label: SharedString::default(),
            note: "",
        }
    }
}

pub(super) struct Palette {
    games: Vec<Candidate>,
    places: Vec<Place>,
    typed: String,
    /// What the typed sentence asks for, if it is one.
    asked: Option<Row>,
    rows: Vec<Row>,
    /// Nothing fits what was typed; the rows only resemble it.
    close_only: bool,
    selected: usize,
    scroll: ScrollHandle,
}

impl Palette {
    fn show(&mut self, typed: &str) {
        self.typed = typed.trim().to_owned();
        self.arrange();
        self.selected = 0;
        self.scroll.scroll_to_item(0);
    }

    fn arrange(&mut self) {
        (self.rows, self.close_only) = arrange(&self.typed, &self.games, &self.places);
        if let Some(asked) = &self.asked {
            self.rows.insert(0, asked.clone());
        }
    }

    fn step(&mut self, forward: bool) {
        let count = self.rows.len();
        if count == 0 {
            return;
        }
        self.selected = if forward {
            (self.selected + 1) % count
        } else {
            (self.selected + count - 1) % count
        };
        // The first row brings its heading along.
        let child = if self.selected == 0 {
            0
        } else {
            child_index(&self.rows, self.selected)
        };
        self.scroll.scroll_to_item(child);
    }
}

/// Position of a row in the list on screen, where each group starts with a heading.
fn child_index(rows: &[Row], row: usize) -> usize {
    let headings = rows
        .iter()
        .take(row + 1)
        .enumerate()
        .filter(|(at, r)| starts_group(rows, *at, r))
        .count();
    row + headings
}

fn starts_group(rows: &[Row], at: usize, row: &Row) -> bool {
    at == 0
        || rows
            .get(at - 1)
            .is_none_or(|before| before.group != row.group)
}

/// The rows for what was typed: the best group first, games before the rest when equal.
/// Also says whether they only resemble it.
fn arrange(typed: &str, games: &[Candidate], places: &[Place]) -> (Vec<Row>, bool) {
    let key = SearchKey::new(typed);
    if key.is_empty() {
        let mut recent: Vec<&Candidate> =
            games.iter().filter(|g| g.last_played.is_some()).collect();
        recent.sort_by_key(|g| Reverse(g.last_played));
        let rows = recent
            .into_iter()
            .take(RECENT_GAMES)
            .map(|g| Row::game(g.id.clone()))
            .chain(
                (places.iter())
                    .filter(|p| p.row.group != Group::Settings)
                    .map(|p| p.row.clone()),
            )
            .collect();
        return (rows, false);
    }

    let mut found: Vec<(Fit, &Candidate)> = games
        .iter()
        .filter_map(|g| Some((g.name.fit(&key)?, g)))
        .collect();
    // Games come in title order, and the sort keeps it where everything else is equal.
    found.sort_by_key(|(fit, g)| (*fit, !g.ready, Reverse(g.last_played)));
    let mut groups: Vec<(Fit, Vec<Row>)> = Vec::new();
    if let Some((best, _)) = found.first() {
        groups.push((
            *best,
            found
                .iter()
                .take(FOUND_GAMES)
                .map(|(_, g)| Row::game(g.id.clone()))
                .collect(),
        ));
    }
    for group in [
        Group::ThisGame,
        Group::Pages,
        Group::Actions,
        Group::Settings,
    ] {
        let mut hits: Vec<(Fit, bool, &Place)> = places
            .iter()
            .filter(|p| p.row.group == group)
            .filter_map(|p| {
                let by_name = p.name.fit(&key).map(|fit| (fit, false));
                // There are so many of them that only whole words count.
                let by_name =
                    by_name.filter(|(fit, _)| group != Group::Settings || *fit <= Fit::Words);
                // Letters inside an unseen word would look like a mistake.
                let by_other_word = p
                    .also
                    .fit(&key)
                    .filter(|fit| *fit <= Fit::Words)
                    .map(|_| (Fit::Words, true));
                let (fit, other) = by_name.into_iter().chain(by_other_word).min()?;
                Some((fit, other, p))
            })
            .collect();
        hits.sort_by_key(|(fit, other, _)| (*fit, *other));
        if let Some((best, _, _)) = hits.first() {
            groups.push((
                *best,
                hits.iter()
                    .take(FOUND_PLACES)
                    .map(|(_, _, p)| p.row.clone())
                    .collect(),
            ));
        }
    }
    groups.sort_by_key(|(best, _)| *best);
    let mut rows: Vec<Row> = groups.into_iter().flat_map(|(_, rows)| rows).collect();
    let close_only = rows.is_empty();
    if close_only {
        rows = resembling(typed, games, places);
    }
    let close_only = close_only && !rows.is_empty();
    rows.push(Row {
        group: Group::Library,
        target: Target::Library(typed.to_owned()),
        icon: Icon::Search,
        label: t!("palette.search_the_library_for", typed = typed).into(),
        note: t!("palette.titles_and_tags"),
    });
    (rows, close_only)
}

/// What was probably meant when nothing fits.
fn resembling(typed: &str, games: &[Candidate], places: &[Place]) -> Vec<Row> {
    let names = games.iter().map(|g| &g.name).chain(
        (places.iter())
            .filter(|p| p.row.group != Group::Settings)
            .flat_map(|p| [&p.name, &p.also]),
    );
    let search = Search::new(typed, names);
    if !search.is_close_only() {
        return Vec::new();
    }
    let mut found: Vec<&Candidate> = games.iter().filter(|g| search.accepts(&g.name)).collect();
    found.sort_by_key(|g| (!g.ready, Reverse(g.last_played)));
    let places = places
        .iter()
        .filter(|p| search.accepts(&p.name) || search.accepts(&p.also))
        .filter(|p| p.row.group != Group::Settings);
    found
        .into_iter()
        .take(FOUND_GAMES)
        .map(|g| Row::game(g.id.clone()))
        .chain(places.take(FOUND_PLACES).map(|p| p.row.clone()))
        .collect()
}

impl BohcaApp {
    pub(super) fn on_open_palette(
        &mut self,
        _: &OpenPalette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.palette.is_some() {
            self.palette = None;
        } else {
            self.open_palette(window, cx);
        }
        cx.notify();
    }

    pub(super) fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.context_menu = None;
        self.sort_menu_open = false;
        self.notifications_open = false;
        self.detail_lightbox_index = None;
        // A dialog may hold unsaved text; it has to be closed first.
        if self.has_open_modal() {
            return;
        }
        let mut palette = Palette {
            games: self.palette_games(),
            places: self.palette_places(),
            typed: String::new(),
            asked: None,
            rows: Vec::new(),
            close_only: false,
            selected: 0,
            scroll: ScrollHandle::new(),
        };
        palette.show("");
        self.palette = Some(palette);
        self.focus_next = window.focused(cx);
        self.palette_input
            .update(cx, |input, cx| input.clear(window, cx));
        let handle = self.palette_input.focus_handle(cx);
        window.focus(&handle, cx);
        cx.notify();
    }

    /// Gives the keyboard back once the palette is gone, however it was closed.
    pub(super) fn take_focus_next(&mut self) -> Option<FocusHandle> {
        if self.palette.is_some() {
            return None;
        }
        self.focus_next.take()
    }

    pub(super) fn type_in_palette(&mut self, typed: &str, cx: &mut Context<Self>) {
        let asked = self.asked_row(typed);
        if let Some(palette) = &mut self.palette {
            palette.asked = asked;
            palette.show(typed);
            cx.notify();
        }
    }

    /// What was understood of a sentence, in the words of the rules, and how many games fit.
    fn asked_row(&self, typed: &str) -> Option<Row> {
        let rules = bohca_core::ask::understand(typed);
        if rules.is_empty() {
            return None;
        }
        let smart = SmartCollection {
            rules,
            ..Default::default()
        };
        let now = bohca_core::now();
        let fitting = (self.data.games.iter()).filter(|game| smart.accepts(game, now));
        let count = t!("collections.count_games", count = fitting.count());
        let words: Vec<_> = smart.rules.iter().map(super::smart::in_words).collect();
        Some(Row {
            group: Group::Asked,
            target: Target::Fitting(smart.rules),
            icon: Icon::Filter,
            label: format!("{}  —  {count}", words.join(" · ")).into(),
            note: t!("common.library"),
        })
    }

    /// Keeps an open palette true when the library or the settings change underneath it.
    pub(super) fn refresh_palette(&mut self) {
        if self.palette.is_none() {
            return;
        }
        let games = self.palette_games();
        let places = self.palette_places();
        if let Some(palette) = &mut self.palette {
            let chosen = palette
                .rows
                .get(palette.selected)
                .map(|row| row.target.clone());
            palette.games = games;
            palette.places = places;
            palette.arrange();
            palette.selected = palette
                .rows
                .iter()
                .position(|row| Some(&row.target) == chosen.as_ref())
                .unwrap_or(0);
        }
    }

    fn palette_games(&self) -> Vec<Candidate> {
        self.home
            .all
            .iter()
            .filter_map(|&index| self.card_meta.get(index))
            .map(|meta| Candidate {
                id: meta.id.clone(),
                name: SearchKey::new(&meta.title),
                ready: meta.launchable,
                last_played: meta.last_played,
            })
            .collect()
    }

    /// Every page and action. Those who chose another language still find them
    /// under their English names.
    fn palette_places(&self) -> Vec<Place> {
        let shown = language();
        let mut places = self.palette_places_in(shown);
        if shown != Language::English {
            for (place, english) in places
                .iter_mut()
                .zip(self.palette_places_in(Language::English))
            {
                place.also_as(&english);
            }
        }
        places
    }

    fn palette_places_in(&self, language: Language) -> Vec<Place> {
        let say = |key| text_in(language, key);
        let mut places = Vec::new();
        let mut add = |group, target, icon, label: SharedString, note, also: &'static str| {
            places.push(Place {
                name: SearchKey::new(&label),
                also: SearchKey::new(also),
                words: also,
                row: Row {
                    group,
                    target,
                    icon,
                    label,
                    note,
                },
            });
        };

        if self.surface == Surface::GameDetails
            && let Some(game) = self
                .data
                .games
                .iter()
                .find(|g| Some(&g.id) == self.selected.as_ref())
        {
            let (label, icon) = if game.favorite {
                (say("palette.remove_from_favorites"), Icon::HeartFilled)
            } else {
                (say("palette.add_to_favorites"), Icon::Heart)
            };
            let here = Group::ThisGame;
            let favorite = Target::Do(Action::Favorite);
            add(
                here,
                favorite,
                icon,
                label.into(),
                "",
                say("palette.favourite_like"),
            );
            for status in Status::ALL {
                let has = game.status == Some(status);
                add(
                    here,
                    Target::Do(Action::Status(status, has)),
                    if has {
                        Icon::Check
                    } else {
                        status_icon(status)
                    },
                    say(status.label_key()).into(),
                    say("common.status"),
                    say("palette.status_mark_progress"),
                );
            }
            add(
                here,
                Target::Do(Action::Notes),
                Icon::Edit,
                say("palette.write_a_note").into(),
                "",
                say("palette.notes_remember"),
            );
            let edit = Target::Do(Action::EditDetails);
            let also = say("palette.change_rename_title_artwork_cover_tags");
            add(
                here,
                edit,
                Icon::Edit,
                say("palette.edit_details").into(),
                "",
                also,
            );
        }

        let hidden = [(Surface::Storage, "storage.storage")];
        for (surface, label) in Surface::nav_items().into_iter().chain(hidden) {
            let also = match surface {
                Surface::Home => say("palette.home_start"),
                Surface::Library => say("palette.all_games"),
                Surface::Achievements => say("palette.trophies_unlocked"),
                Surface::Gallery => say("palette.your_screenshots"),
                Surface::Downloads => say("palette.installs_queue"),
                Surface::Storage => say("palette.disk_space"),
                Surface::Wishes => say("palette.deals_prices"),
                Surface::Stats => say("palette.statistics_playtime_hours"),
                Surface::Sources => say("palette.stores_accounts_steam_epic_gog_xbox"),
                Surface::Health => say("palette.problems_storage_repair"),
                Surface::GameDetails | Surface::Settings => "",
            };
            add(
                Group::Pages,
                Target::Page(surface),
                Self::surface_icon(surface),
                say(label).into(),
                "",
                also,
            );
        }
        for (preset, icon) in [
            (Preset::Installed, Icon::Installed),
            (Preset::Favorites, Icon::Heart),
            (Preset::Recent, Icon::Clock),
            (Preset::Unplayed, Icon::Star),
            (Preset::Playing, status_icon(Status::Playing)),
            (Preset::Backlog, status_icon(Status::Backlog)),
            (Preset::Completed, status_icon(Status::Completed)),
            (Preset::Dropped, status_icon(Status::Dropped)),
        ] {
            let also = match preset {
                Preset::Favorites => say("palette.favourites_liked"),
                Preset::Unplayed => say("palette.backlog_never_played"),
                _ => "",
            };
            let target = Target::Collection(preset);
            let label = say(preset.label_key()).into();
            add(
                Group::Pages,
                target,
                icon,
                label,
                say("common.library"),
                also,
            );
        }
        for smart in &self.settings.smart_collections {
            add(
                Group::Pages,
                Target::Smart(smart.id),
                Icon::Filter,
                smart.name.clone().into(),
                say("common.library"),
                say("palette.smart_collection_rules"),
            );
        }
        add(
            Group::Pages,
            Target::Page(Surface::Settings),
            Icon::Settings,
            say("common.settings").into(),
            "",
            say("palette.preferences_options"),
        );
        for (tab, &(label, icon)) in SETTINGS_TABS.iter().enumerate() {
            let also = match tab {
                0 => say("palette.settings_theme_startup_tray_updates"),
                1 => say("palette.settings_sign_in_login"),
                2 => say("palette.settings_api_artwork"),
                3 => say("palette.settings_folders_backup"),
                4 => say("palette.settings_downloads_queue"),
                EMULATORS_TAB => say("palette.settings_consoles_retro"),
                SYNC_TAB => say("palette.settings_other_pcs"),
                _ => say("palette.settings_first_run_guide"),
            };
            let target = Target::SettingsTab(tab);
            add(
                Group::Pages,
                target,
                icon,
                say(label).into(),
                say("common.settings"),
                also,
            );
        }

        let mut act = |action, icon, label: &'static str, also: &'static str| {
            add(
                Group::Actions,
                Target::Do(action),
                icon,
                label.into(),
                "",
                also,
            );
        };
        if self.can_undo() {
            act(
                Action::Undo,
                Icon::Back,
                say("palette.undo_the_last_change"),
                "ctrl z",
            );
        }
        act(
            Action::Couch,
            Icon::Television,
            say("couch.mode"),
            say("palette.fullscreen_controller"),
        );
        act(
            Action::Overlay,
            Icon::Picture,
            say("overlay.title"),
            say("overlay.palette_words"),
        );
        act(
            Action::Suggest,
            Icon::Dice,
            say("suggest.what_should_i_play"),
            say("palette.random_surprise_suggest"),
        );
        act(
            Action::SelectGames,
            Icon::Check,
            say("edits.choose_several"),
            say("palette.select_bulk_edit_multiple"),
        );
        act(
            Action::AddGame,
            Icon::Plus,
            say("common.add_a_game"),
            say("palette.new_manual_program_exe"),
        );
        act(
            Action::AddWindowsApps,
            Icon::Plus,
            say("palette.add_installed_windows_apps"),
            say("palette.xbox_microsoft_store_new"),
        );
        act(
            Action::NewSmartCollection,
            Icon::Plus,
            say("smart.new_smart_collection"),
            say("palette.smart_collection_rules"),
        );
        act(
            Action::SyncStores,
            Icon::Refresh,
            say("common.sync_stores"),
            say("palette.scan_refresh_library_update_games"),
        );
        let offline = if self.settings.offline {
            say("palette.go_online")
        } else {
            say("palette.go_offline")
        };
        act(
            Action::Offline,
            Icon::Connections,
            offline,
            say("palette.internet_network_mode"),
        );
        let downloads = if self.settings.jobs_paused {
            say("palette.resume_downloads")
        } else {
            say("palette.pause_downloads")
        };
        act(
            Action::Downloads,
            Icon::Download,
            downloads,
            say("palette.background_jobs_artwork"),
        );
        if !self.settings.offline {
            act(
                Action::LookForUpdates,
                Icon::Info,
                say("palette.look_for_a_new_version"),
                say("palette.check_for_updates_bohca_upgrade"),
            );
        }
        act(
            Action::LibraryView,
            if self.settings.grid {
                Icon::List
            } else {
                Icon::Grid
            },
            if self.settings.grid {
                say("palette.show_the_library_as_a_list")
            } else {
                say("palette.show_the_library_as_covers")
            },
            say("palette.view_grid"),
        );
        for mode in ThemeMode::ALL {
            if mode != self.settings.theme_mode {
                let label = match mode {
                    ThemeMode::Dark => say("palette.use_the_dark_theme"),
                    ThemeMode::Light => say("palette.use_the_light_theme"),
                    ThemeMode::System => say("palette.use_the_windows_theme"),
                };
                let also = say("palette.mode_colour_color_appearance_system");
                act(Action::Theme(mode), Icon::Filter, label, also);
            }
        }
        for other in Language::ALL {
            if other != bohca_core::i18n::language() {
                let label = bohca_core::i18n::text_with_in(
                    language,
                    "palette.show_bohca_in",
                    &[("language", &other.name())],
                );
                let also = say("palette.language_words");
                add(
                    Group::Actions,
                    Target::Do(Action::Language(other)),
                    Icon::Filter,
                    label.into(),
                    "",
                    also,
                );
            }
        }
        add(
            Group::Actions,
            Target::Do(Action::Activity),
            Icon::Bell,
            say("palette.show_activity").into(),
            "",
            say("palette.notifications_errors_messages"),
        );
        add(
            Group::Actions,
            Target::Do(Action::Quit),
            Icon::Close,
            say("palette.quit_bohca").into(),
            "",
            say("palette.exit_close"),
        );
        for entry in entries(self.is_synced()) {
            add(
                Group::Settings,
                Target::Setting(entry),
                entry.icon(),
                say(entry.label()).into(),
                say(entry.place()),
                match entry.about() {
                    "" => "",
                    about => say(about),
                },
            );
        }
        places
    }

    /// Does what the highlighted row says. `page` opens a game's page instead of playing it.
    pub(super) fn run_palette(&mut self, page: bool, cx: &mut Context<Self>) {
        let Some(row) = self
            .palette
            .as_ref()
            .and_then(|p| p.rows.get(p.selected).cloned())
        else {
            return;
        };
        let typed = self.palette.take().map_or_else(String::new, |p| p.typed);
        // The field that had the keyboard may belong to the page being left.
        self.focus_next = Some(self.focus_handle.clone());
        match row.target {
            Target::Game(id) => {
                let ready = self.card_meta.iter().any(|m| m.id == id && m.launchable);
                if ready && !page {
                    self.launch_game(&id);
                } else {
                    self.open_game_details(id, cx);
                }
            }
            Target::Page(surface) => self.go_to(surface, cx),
            Target::SettingsTab(tab) => self.open_settings_tab(tab, cx),
            Target::Setting(entry) => self.open_setting(entry, cx),
            Target::Collection(preset) => self.open_preset(preset, cx),
            Target::Smart(id) => self.open_smart(id, cx),
            Target::Library(typed) => {
                self.open_preset(Preset::All, cx);
                self.query.clone_from(&typed);
                self.search_input
                    .update(cx, |input, cx| input.set_text(typed, cx));
                self.refilter();
            }
            Target::Fitting(rules) => self.show_fitting(typed, rules, cx),
            Target::Do(action) => self.run_palette_action(action, cx),
        }
        cx.notify();
    }

    fn run_palette_action(&mut self, action: Action, cx: &mut Context<Self>) {
        match action {
            Action::Favorite => {
                if let Some(id) = self.selected.clone()
                    && let Some(game) = self.data.games.iter().find(|g| g.id == id)
                {
                    let was = game.favorite;
                    self.toggle_favorite(&id, was, cx);
                }
            }
            Action::Status(status, has) => {
                if let Some(id) = self.selected.clone() {
                    self.edit_game(&id, Edit::Status((!has).then_some(status)), cx);
                }
            }
            Action::Notes => {
                if let Some(id) = self.selected.clone() {
                    self.show_detail_tab(DetailTab::Overview, cx);
                    self.edit_notes(&id, cx);
                }
            }
            Action::Undo => self.undo_edit(cx),
            Action::Suggest => self.open_suggestions(cx),
            Action::SelectGames => {
                self.go_to(Surface::Library, cx);
                self.start_selecting(None, cx);
            }
            Action::EditDetails => self.open_edit_game(cx),
            Action::AddGame => self.send(Command::PickExecutable(None)),
            Action::AddWindowsApps => self.send(Command::Packages),
            Action::NewSmartCollection => self.new_smart(Vec::new(), cx),
            Action::SyncStores => self.sync_all_stores(cx),
            Action::Offline => {
                self.settings.offline = !self.settings.offline;
                self.send(Command::Settings(Box::new(self.settings.clone())));
            }
            Action::Downloads => self.send(Command::PauseJobs(!self.settings.jobs_paused)),
            Action::LookForUpdates => {
                self.send(Command::CheckForUpdates);
                // The answer appears there.
                self.settings_section = 0;
                self.go_to(Surface::Settings, cx);
            }
            Action::LibraryView => self.set_library_view(!self.settings.grid, cx),
            Action::Theme(mode) => {
                self.settings.theme_mode = mode;
                self.settings.dark_mode = mode != ThemeMode::Light;
                self.refresh_theme(self.last_appearance, cx);
                self.send(Command::Settings(Box::new(self.settings.clone())));
            }
            Action::Language(language) => self.choose_language(language.into(), cx),
            Action::Activity => self.notifications_open = true,
            Action::Couch => self.couch_due = true,
            Action::Overlay => self.toggle_overlay_from_ui(cx),
            Action::Quit => {
                self.keep_notes(cx);
                self.close_overlay(false, cx);
                self.tray = None;
                cx.quit();
            }
        }
    }

    pub(super) fn step_palette(&mut self, forward: bool, cx: &mut Context<Self>) {
        if let Some(palette) = &mut self.palette {
            palette.step(forward);
            cx.notify();
        }
    }

    pub(super) fn render_palette(
        &mut self,
        theme: &ThemeTokens,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let palette = self.palette.as_ref()?;
        let rows = palette.rows.clone();
        let selected = palette.selected;
        let scroll = palette.scroll.clone();
        let typing = !palette.typed.is_empty();
        let close_only = palette.close_only;

        let viewport = window.viewport_size();
        let viewport_h: f32 = viewport.height.into();
        let viewport_w: f32 = viewport.width.into();
        let top = (viewport_h * 0.12).max(24.0);
        let width = WIDTH.min(viewport_w - 32.0);

        let mut list = div()
            .id("palette-list")
            .flex()
            .flex_col()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .px(SPACE_2)
            .pb(SPACE_2);
        let mut runs_game = false;
        let mut opens_game = false;
        for (at, row) in rows.iter().enumerate() {
            if starts_group(&rows, at, row) {
                let title = match row.group {
                    Group::Asked => t!("ask.what_you_asked_for"),
                    Group::Games if close_only => t!("palette.games_with_a_similar_name"),
                    Group::Games if typing => t!("common.games"),
                    Group::Games => t!("common.recently_played"),
                    Group::ThisGame => t!("palette.this_game"),
                    Group::Pages => t!("palette.pages"),
                    Group::Actions => t!("palette.actions"),
                    Group::Settings => t!("common.settings"),
                    Group::Library => t!("common.library"),
                };
                list = list.child(
                    div()
                        .flex_shrink_0()
                        .px(SPACE_3)
                        .pt(SPACE_3)
                        .pb(SPACE_1)
                        .text_size(TEXT_XS)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_muted)
                        .child(title),
                );
            }
            let game = match &row.target {
                Target::Game(id) => self.card_meta.iter().find(|m| &m.id == id).cloned(),
                _ => None,
            };
            if at == selected {
                runs_game = game.as_ref().is_some_and(|m| m.launchable);
                opens_game = game.is_some();
            }
            list = list.child(self.render_palette_row(at, row, game, at == selected, theme, cx));
        }

        let key = |label: &'static str| {
            div()
                .px(px(6.0))
                .py(px(1.0))
                .rounded(px(4.0))
                .border_1()
                .border_color(theme.border)
                .text_color(theme.text)
                .child(label)
        };
        let hint = |keys: AnyElement, label: &'static str| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(keys)
                .child(label)
        };
        let enter = match (runs_game, opens_game) {
            (true, _) => t!("common.play"),
            (false, true) => t!("palette.game_page"),
            _ => t!("palette.go"),
        };
        let footer = div()
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .gap(SPACE_4)
            .h(px(38.0))
            .px(SPACE_4)
            .border_t_1()
            .border_color(theme.border_subtle)
            .text_size(TEXT_XS)
            .text_color(theme.text_muted)
            .child(hint(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(2.0))
                    .child(icon_svg(Icon::ArrowUp, 12.0, theme.text))
                    .child(icon_svg(Icon::ArrowDown, 12.0, theme.text))
                    .into_any_element(),
                t!("palette.choose"),
            ))
            .child(hint(key("Enter").into_any_element(), enter))
            .when(runs_game, |d| {
                d.child(hint(
                    key("Shift Enter").into_any_element(),
                    t!("palette.game_page"),
                ))
            })
            .child(div().flex_1())
            .child(hint(key("Esc").into_any_element(), t!("common.close")));

        let card = surface_elevated(theme)
            .id("palette")
            .key_context("Palette")
            .on_action(cx.listener(|this, _: &PaletteUp, _, cx| this.step_palette(false, cx)))
            .on_action(cx.listener(|this, _: &PaletteDown, _, cx| this.step_palette(true, cx)))
            .on_action(cx.listener(|this, _: &PaletteOpenPage, _, cx| this.run_palette(true, cx)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .w(px(width))
            .max_h(px((viewport_h - top - 24.0).min(560.0)))
            .p(px(0.0))
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_shrink_0()
                    .items_center()
                    .gap(SPACE_3)
                    .h(px(54.0))
                    .px(px(18.0))
                    .border_b_1()
                    .border_color(theme.border_subtle)
                    .text_size(TEXT_MD)
                    .child(icon_svg(Icon::Search, 18.0, theme.text_muted))
                    .child(div().flex_1().min_w_0().child(self.palette_input.clone())),
            )
            .child(list)
            .child(footer);

        Some(
            div()
                .id("palette-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .flex_col()
                .items_center()
                .pt(px(top))
                .bg(rgba_u8(4, 5, 8, 150))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.palette = None;
                        cx.notify();
                    }),
                )
                .child(card)
                .into_any_element(),
        )
    }

    fn render_palette_row(
        &mut self,
        at: usize,
        row: &Row,
        game: Option<CardMeta>,
        selected: bool,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (picture, label, note) = match &game {
            Some(meta) => (
                self.game_icon(meta, 34.0),
                SharedString::from(meta.title.clone()),
                game_note(meta),
            ),
            None => (
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(34.0))
                    .flex_shrink_0()
                    .rounded(RADIUS_SM)
                    .bg(theme.glass)
                    .child(icon_svg(row.icon, 16.0, theme.text_muted))
                    .into_any_element(),
                row.label.clone(),
                row.note.to_owned(),
            ),
        };
        let store = game
            .as_ref()
            .and_then(|m| m.source_marks.first())
            .map(|(source, _)| provider_mark(*source, 15.0, theme.text_muted));
        div()
            .id(("palette-row", at))
            .role(Role::ListBoxOption)
            .aria_label(label.clone())
            .aria_selected(selected)
            .when(selected, |d| d.aria_active_descendant())
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .gap(SPACE_3)
            .h(px(ROW_HEIGHT))
            .px(SPACE_3)
            .rounded(RADIUS_MD)
            .cursor_pointer()
            .when(selected, |d| d.bg(theme.selection_bg))
            // Only a moving pointer chooses, so that scrolling with the keys is not undone.
            .on_mouse_move(cx.listener(move |this, _: &MouseMoveEvent, _, cx| {
                if let Some(palette) = &mut this.palette
                    && palette.selected != at
                {
                    palette.selected = at;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(palette) = &mut this.palette {
                    palette.selected = at;
                }
                this.run_palette(false, cx);
            }))
            .child(picture)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(TEXT_BASE)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.text)
                    .child(label),
            )
            .when(!note.is_empty(), |d| {
                d.child(
                    div()
                        .flex_shrink_0()
                        .text_size(TEXT_SM)
                        .text_color(theme.text_muted)
                        .child(note),
                )
            })
            .children(store)
            .into_any_element()
    }
}

fn game_note(meta: &CardMeta) -> String {
    let state = if meta.launchable {
        None
    } else if meta.installed {
        Some(t!("common.installed").to_owned())
    } else {
        Some(t!("common.not_installed").to_owned())
    };
    let played =
        format_playtime(meta.playtime_minutes).map(|time| t!("common.time_played", time = time));
    let when = meta.last_played.map(format_relative_time);
    [state, played, when]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(title: &str, ready: bool, last_played: Option<i64>) -> Candidate {
        Candidate {
            id: title.into(),
            name: SearchKey::new(title),
            ready,
            last_played,
        }
    }

    fn place(group: Group, action: Action, label: &'static str, also: &'static str) -> Place {
        Place {
            name: SearchKey::new(label),
            also: SearchKey::new(also),
            words: also,
            row: Row {
                group,
                target: Target::Do(action),
                icon: Icon::Info,
                label: label.into(),
                note: "",
            },
        }
    }

    fn places() -> Vec<Place> {
        vec![
            place(Group::Pages, Action::Activity, "Settings", "preferences"),
            place(Group::Actions, Action::SyncStores, "Sync stores", "refresh"),
            place(Group::Actions, Action::Quit, "Quit BOHCA", "exit close"),
        ]
    }

    fn names(typed: &str, games: &[Candidate]) -> Vec<String> {
        arrange(typed, games, &places())
            .0
            .into_iter()
            .map(|row| match row.target {
                Target::Game(id) => id,
                _ => row.label.to_string(),
            })
            .collect()
    }

    #[test]
    fn starts_with_the_games_played_last() {
        let games = [
            game("Never", true, None),
            game("Older", true, Some(10)),
            game("Newest", false, Some(20)),
        ];
        assert_eq!(
            names("  ", &games),
            ["Newest", "Older", "Settings", "Sync stores", "Quit BOHCA"]
        );
    }

    #[test]
    fn the_best_name_wins_then_what_can_be_played() {
        let games = [
            game("Dead Cells", false, Some(99)),
            game("Dead Space", true, None),
            game("Deadlock", true, Some(5)),
            game("Red Dead", true, Some(50)),
            game("Portal", true, Some(1)),
        ];
        assert_eq!(
            names("dead", &games),
            [
                "Deadlock",
                "Dead Space",
                "Dead Cells",
                "Red Dead",
                "Search the library for “dead”"
            ]
        );
    }

    #[test]
    fn a_page_named_exactly_comes_before_loosely_matching_games() {
        let games = [game("The Settings Game", true, None)];
        assert_eq!(names("settings", &games)[0], "Settings");
        // Equal fits keep the game first.
        let games = [game("Settlers", true, None)];
        assert_eq!(names("sett", &games)[..2], ["Settlers", "Settings"]);
    }

    #[test]
    fn other_words_find_actions_only_from_their_start() {
        assert_eq!(names("exit", &[])[0], "Quit BOHCA");
        assert_eq!(names("xit", &[]), ["Search the library for “xit”"]);
    }

    #[test]
    fn mistyped_names_are_found_only_when_nothing_fits() {
        let games = [
            game("Deadlock", true, None),
            game("Dread", true, Some(3)),
            game("Settlers", true, None),
        ];
        assert_eq!(names("dedlock", &games)[0], "Deadlock");
        assert!(arrange("dedlock", &games, &places()).1);
        assert_eq!(names("setings", &games)[0], "Settings");
        assert_eq!(names("dread", &games).len(), 2);
        assert!(!arrange("dread", &games, &places()).1);
        // Nothing even close: the library search stays, and that is not a similar name.
        assert_eq!(names("zzzzzz", &games).len(), 1);
        assert!(!arrange("zzzzzz", &games, &places()).1);
    }

    #[test]
    fn long_results_are_cut_short() {
        let games: Vec<Candidate> = (0..50)
            .map(|n| game(&format!("Game {n}"), true, None))
            .collect();
        assert_eq!(names("game", &games).len(), FOUND_GAMES + 1);
    }

    #[test]
    fn choosing_goes_round_and_counts_headings() {
        let mut palette = Palette {
            games: vec![game("One", true, Some(1))],
            places: places(),
            typed: String::new(),
            asked: None,
            rows: Vec::new(),
            close_only: false,
            selected: 0,
            scroll: ScrollHandle::new(),
        };
        palette.show("");
        palette.step(false);
        assert_eq!(palette.selected, 3);
        assert_eq!(child_index(&palette.rows, 0), 1);
        // Three headings: recently played, pages and actions.
        assert_eq!(child_index(&palette.rows, 3), 6);
        palette.step(true);
        assert_eq!(palette.selected, 0);
    }

    #[test]
    fn space_is_left_to_a_text_field() {
        let context = |name: &str| gpui::KeyContext::parse(name).unwrap_or_default();
        let predicate = gpui::KeyBindingContextPredicate::parse(crate::ui::OUTSIDE_TEXT);
        let applies = |contexts: &[gpui::KeyContext]| {
            predicate
                .as_ref()
                .is_ok_and(|p| p.depth_of(contexts).is_some())
        };
        assert!(applies(&[context("BohcaApp")]));
        assert!(!applies(&[context("BohcaApp"), context("TextInput")]));
    }

    #[test]
    fn a_translated_place_answers_to_both_languages() {
        let mut settings = place(Group::Pages, Action::Activity, "Ayarlar", "tercihler");
        settings.also_as(&places()[0]);
        for typed in ["ayar", "AYARLAR", "tercih", "settings", "prefer"] {
            let found = arrange(typed, &[], std::slice::from_ref(&settings)).0;
            assert_eq!(
                found.first().map(|row| &*row.label),
                Some("Ayarlar"),
                "{typed}"
            );
        }
    }
}
