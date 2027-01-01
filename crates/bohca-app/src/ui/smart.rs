//! Smart collections: the dialog that writes their rules, and opening them.

use super::series::ASKED;
use crate::ui::reach::Reach;
use crate::ui::{
    BohcaApp,
    assets::Icon,
    components::{
        btn_compact, btn_danger, btn_icon, btn_primary_md, icon_svg, modal_backdrop, segment,
        segmented, surface_elevated,
    },
    state::{InstallFilter, LibraryFilters, Surface, unix_now},
    theme::{
        RADIUS_CONTROL, RADIUS_SM, SPACE_1, SPACE_2, SPACE_3, TEXT_BASE, TEXT_LG, TEXT_SM,
        ThemeTokens,
    },
};
use crate::worker::Command;
use bohca_core::{
    Game, Preset, Source,
    collections::{Rule, SmartCollection},
    edits::Status,
    emulation::Platform,
    facts::{PlayMode, Voice, language_name},
    t,
};
use gpui::{
    Context, Div, Focusable, FontWeight, MouseButton, ObjectFit, SharedString, Stateful, div, img,
    prelude::*, px,
};
use std::{cmp::Reverse, collections::HashMap};

/// Gigabytes that a size can be compared with.
const GIGABYTES: [u32; 10] = [1, 2, 5, 10, 20, 30, 50, 75, 100, 150];
const HOURS: [u32; 18] = [
    1, 2, 3, 5, 8, 10, 15, 20, 25, 30, 40, 50, 60, 80, 100, 150, 200, 500,
];
const DAYS: [u32; 9] = [7, 14, 30, 60, 90, 180, 365, 730, 1825];
const RATINGS: [u32; 10] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
/// Covers shown as a first look at what fits.
const PREVIEW: usize = 9;

pub(super) struct SmartEditor {
    /// The name is in its own text field until it is saved.
    draft: SmartCollection,
    is_new: bool,
    /// The rule whose store, tag or genre is being chosen.
    choosing: Option<usize>,
    adding: bool,
    confirm_delete: bool,
    problem: Option<&'static str>,
    /// Games that fit, in title order.
    fitting: Vec<usize>,
    stores: Vec<Source>,
    consoles: Vec<Platform>,
    genres: Vec<String>,
}

/// The rules that say the same as what the library shows now.
fn rules_of(preset: Preset, filters: &LibraryFilters) -> Vec<Rule> {
    let store = |store| vec![Rule::Store { store, is: true }];
    let mut rules = match preset {
        Preset::Installed => vec![Rule::Installed { is: true }],
        Preset::NotInstalled => vec![Rule::Installed { is: false }],
        Preset::Unplayed => vec![Rule::Played { is: false }],
        Preset::Recent => vec![Rule::Played { is: true }],
        Preset::Favorites => vec![Rule::Favorite { is: true }],
        Preset::ReadyToPlay => vec![Rule::Installed { is: true }, Rule::Played { is: false }],
        Preset::Playing | Preset::Backlog | Preset::Completed | Preset::Dropped => {
            vec![Rule::Status {
                status: preset.status(),
                is: true,
            }]
        }
        Preset::QuickBites => vec![Rule::TimeToBeat {
            over: false,
            hours: 5,
        }],
        Preset::EpicJourneys => vec![Rule::TimeToBeat {
            over: true,
            hours: 30,
        }],
        Preset::SteamOwned => store(Source::Steam),
        Preset::EpicOwned => store(Source::Epic),
        Preset::GogOwned => store(Source::Gog),
        Preset::AmazonOwned | Preset::AmazonCached => store(Source::Amazon),
        Preset::XboxOwned => store(Source::Xbox),
        Preset::UbisoftLibrary => store(Source::Ubisoft),
        Preset::BattleNetLibrary => store(Source::BattleNet),
        Preset::ItchOwned => store(Source::Itch),
        Preset::EaLibrary => store(Source::Ea),
        Preset::RockstarLibrary => store(Source::Rockstar),
        _ => Vec::new(),
    };
    if let Some(smart) = filters.smart.as_ref().filter(|smart| !smart.any) {
        rules.extend(smart.rules.iter().cloned());
    }
    if let Some(console) = filters.console {
        rules.push(Rule::Console { console, is: true });
    }
    if let Some(store) = filters.source {
        rules.push(Rule::Store { store, is: true });
    }
    match filters.installed {
        InstallFilter::Any => {}
        InstallFilter::Installed => rules.push(Rule::Installed { is: true }),
        InstallFilter::NotInstalled => rules.push(Rule::Installed { is: false }),
    }
    if !filters.tag.is_empty() {
        rules.push(Rule::Tag {
            tag: filters.tag.clone(),
            is: true,
        });
    }
    if filters.favorite {
        rules.push(Rule::Favorite { is: true });
    }
    if filters.minimum_rating > 0 {
        rules.push(Rule::Rating {
            over: true,
            rating: filters.minimum_rating,
        });
    }
    if let Some((language, voice)) = &filters.language {
        rules.push(Rule::Language {
            language: language.clone(),
            voice: *voice,
            is: true,
        });
    }
    if let Some(mode) = filters.mode {
        rules.push(Rule::Mode { mode, is: true });
    }
    if let Some((field, value)) = &filters.custom_field {
        rules.push(Rule::CustomField {
            field: field.clone(),
            value: value.clone(),
            is: true,
        });
    }
    let mut seen = Vec::new();
    rules.retain(|rule| {
        let first = !seen.contains(rule);
        seen.push(rule.clone());
        first
    });
    rules
}

fn rule_name(rule: &Rule) -> &'static str {
    match rule {
        Rule::Store { .. } => t!("library.store"),
        Rule::Console { .. } => t!("library.console"),
        Rule::Tag { .. } => t!("library.tag"),
        Rule::Genre { .. } => t!("smart.genre"),
        Rule::Status { .. } => t!("common.status"),
        Rule::Installed { .. } => t!("smart.installation"),
        Rule::Favorite { .. } => t!("smart.favorite"),
        Rule::Played { .. } => t!("smart.played"),
        Rule::Playtime { .. } => t!("smart.playtime"),
        Rule::LastPlayed { .. } => t!("smart.last_played"),
        Rule::TimeToBeat { .. } => t!("smart.time_to_beat"),
        Rule::Rating { .. } => t!("smart.my_rating"),
        Rule::Language { .. } => t!("facts.language"),
        Rule::Mode { .. } => t!("facts.mode"),
        Rule::Kind { .. } => t!("smart.genre"),
        Rule::Series { .. } => t!("facts.series"),
        Rule::Size { .. } => t!("facts.size"),
        Rule::CustomField { .. } => t!("custom_fields.title"),
        Rule::Unknown => t!("smart.from_a_newer_version"),
    }
}

/// The two sides of a rule, and which one is chosen.
fn sides(rule: &Rule) -> Option<(&'static str, &'static str, bool)> {
    Some(match rule {
        Rule::Store { is, .. }
        | Rule::Console { is, .. }
        | Rule::Genre { is, .. }
        | Rule::Status { is, .. }
        | Rule::Language { is, .. }
        | Rule::Mode { is, .. }
        | Rule::Kind { is, .. }
        | Rule::Series { is, .. }
        | Rule::CustomField { is, .. } => (t!("smart.is"), t!("smart.is_not"), *is),
        Rule::Tag { is, .. } => (t!("smart.has"), t!("smart.has_not"), *is),
        Rule::Installed { is } => (t!("common.installed"), t!("common.not_installed"), *is),
        Rule::Favorite { is } => (t!("smart.yes"), t!("smart.no"), *is),
        Rule::Played { is } => (t!("smart.played_before"), t!("smart.never_played"), *is),
        Rule::Playtime { over, .. }
        | Rule::TimeToBeat { over, .. }
        | Rule::Size { over, .. }
        | Rule::Rating { over, .. } => (t!("smart.at_least"), t!("smart.at_most"), *over),
        Rule::LastPlayed { within, .. } => (t!("smart.within"), t!("smart.not_within"), *within),
        Rule::Unknown => return None,
    })
}

fn set_side(rule: &mut Rule, first: bool) {
    match rule {
        Rule::Store { is, .. }
        | Rule::Console { is, .. }
        | Rule::Tag { is, .. }
        | Rule::Genre { is, .. }
        | Rule::Status { is, .. }
        | Rule::Language { is, .. }
        | Rule::Mode { is, .. }
        | Rule::Kind { is, .. }
        | Rule::Series { is, .. }
        | Rule::CustomField { is, .. }
        | Rule::Installed { is }
        | Rule::Favorite { is }
        | Rule::Played { is } => *is = first,
        Rule::Playtime { over, .. }
        | Rule::TimeToBeat { over, .. }
        | Rule::Size { over, .. }
        | Rule::Rating { over, .. } => *over = first,
        Rule::LastPlayed { within, .. } => *within = first,
        Rule::Unknown => {}
    }
}

/// A rule as one short text, such as "At most 20 GB".
pub(super) fn in_words(rule: &Rule) -> String {
    let (first, second, is_first) = sides(rule).unwrap_or_default();
    let side = if is_first { first } else { second };
    let value = match rule {
        Rule::Kind { part, .. } => {
            let mut letters = part.chars();
            let first = letters.next().map(|c| c.to_uppercase().to_string());
            Some(first.unwrap_or_default() + letters.as_str())
        }
        rule => choice(rule),
    };
    match (amount(rule), value) {
        (Some(amount), _) => format!("{side} {amount}"),
        // "Is" says nothing more than the value does.
        (None, Some(value)) if is_first => value,
        (None, Some(value)) => format!("{side} {value}"),
        (None, None) => side.to_owned(),
    }
}

/// The number of a rule as it is read.
fn amount(rule: &Rule) -> Option<String> {
    match rule {
        Rule::Playtime { hours, .. } | Rule::TimeToBeat { hours, .. } => {
            Some(t!("smart.hours", hours = hours))
        }
        Rule::LastPlayed { days, .. } => Some(t!("smart.days", days = days)),
        Rule::Size { gb, .. } => Some(format!("{gb} GB")),
        Rule::Rating { rating, .. } => Some(format!("{rating} / 10")),
        _ => None,
    }
}

fn step_amount(rule: &mut Rule, up: bool) {
    match rule {
        Rule::Playtime { hours, .. } | Rule::TimeToBeat { hours, .. } => {
            *hours = stepped(&HOURS, *hours, up);
        }
        Rule::LastPlayed { days, .. } => *days = stepped(&DAYS, *days, up),
        Rule::Size { gb, .. } => *gb = stepped(&GIGABYTES, *gb, up),
        Rule::Rating { rating, .. } => {
            let next = stepped(&RATINGS, u32::from(*rating), up);
            *rating = u8::try_from(next).unwrap_or(*rating);
        }
        _ => {}
    }
}

/// The next value of a list, also from a number between two of them.
fn stepped(steps: &[u32], now: u32, up: bool) -> u32 {
    let next = if up {
        steps.iter().find(|step| **step > now)
    } else {
        steps.iter().rev().find(|step| **step < now)
    };
    next.copied().unwrap_or(now)
}

fn status_name(status: Option<Status>) -> &'static str {
    status.map_or_else(|| t!("edits.no_status_choice"), Status::label)
}

/// What a rule needs chosen from a list, if anything.
fn choice(rule: &Rule) -> Option<String> {
    match rule {
        Rule::Store { store, .. } => Some(store.name().to_owned()),
        Rule::Console { console, .. } => Some(console.name().to_owned()),
        Rule::Status { status, .. } => Some(status_name(*status).to_owned()),
        Rule::Language {
            language, voice, ..
        } => Some(format!("{} ({})", language_name(language), voice.label())),
        Rule::Mode { mode, .. } => Some(mode.label().to_owned()),
        Rule::Kind { part, .. } => Some(part.clone()),
        Rule::Series { name, .. } => Some(name.clone()),
        Rule::Tag { tag: name, .. } | Rule::Genre { genre: name, .. } => Some(if name.is_empty() {
            t!("smart.choose").to_owned()
        } else {
            name.clone()
        }),
        Rule::CustomField { field, value, .. } => Some(if field.is_empty() {
            t!("smart.choose").to_owned()
        } else if value.is_empty() {
            format!("{field} ({})", t!("custom_fields.any_value"))
        } else {
            format!("{field}: {value}")
        }),
        _ => None,
    }
}

impl BohcaApp {
    pub(super) fn open_smart(&mut self, id: u32, cx: &mut Context<Self>) {
        let found = self.settings.smart_collections.iter().find(|c| c.id == id);
        let Some(smart) = found.cloned() else {
            return;
        };
        self.preset = Preset::All;
        self.filters.reset();
        self.filters.smart = Some(smart);
        self.query.clear();
        self.search_input
            .update(cx, |input, cx| input.set_text(String::new(), cx));
        self.refilter();
        self.go_to(Surface::Library, cx);
        cx.notify();
    }

    /// Counts the games of every smart collection, and keeps the shown one up to date.
    pub(super) fn refresh_smart(&mut self) {
        let now = unix_now();
        self.smart_counts = (self.settings.smart_collections.iter())
            .map(|smart| {
                let fitting = self.data.games.iter().filter(|g| smart.accepts(g, now));
                fitting.count()
            })
            .collect();
        let shown = self.filters.smart.as_ref().map(|smart| smart.id);
        if let Some(shown) = shown.filter(|id| *id != ASKED) {
            let kept = self
                .settings
                .smart_collections
                .iter()
                .find(|c| c.id == shown);
            if kept != self.filters.smart.as_ref() {
                self.filters.smart = kept.cloned();
                self.refilter();
            }
        }
        self.find_fitting();
    }

    pub(super) fn new_smart(&mut self, rules: Vec<Rule>, cx: &mut Context<Self>) {
        let adding = rules.is_empty();
        let draft = SmartCollection {
            rules,
            ..SmartCollection::default()
        };
        self.edit_smart(draft, adding, cx);
    }

    /// Starts a collection from what the library shows now.
    pub(super) fn new_smart_from_filters(&mut self, cx: &mut Context<Self>) {
        let rules = rules_of(self.preset, &self.filters);
        self.new_smart(rules, cx);
    }

    fn edit_smart(&mut self, draft: SmartCollection, adding: bool, cx: &mut Context<Self>) {
        let mut stores: HashMap<Source, usize> = HashMap::new();
        let mut genres: HashMap<&str, usize> = HashMap::new();
        for game in &self.data.games {
            for record in &game.records {
                *stores.entry(record.source).or_default() += 1;
            }
            for genre in game.genres() {
                *genres.entry(genre).or_default() += 1;
            }
        }
        let mut consoles: Vec<_> = self.data.games.iter().filter_map(Game::console).collect();
        consoles.sort();
        consoles.dedup();
        let mut stores: Vec<_> = stores.into_iter().collect();
        stores.sort_by_key(|(store, count)| (Reverse(*count), *store));
        let mut genres: Vec<_> = genres.into_iter().collect();
        genres.sort_by_key(|(genre, count)| (Reverse(*count), *genre));

        let name = draft.name.clone();
        self.smart_editor = Some(SmartEditor {
            is_new: draft.id == 0,
            draft,
            choosing: None,
            adding,
            confirm_delete: false,
            problem: None,
            fitting: Vec::new(),
            stores: stores.into_iter().map(|(store, _)| store).collect(),
            consoles,
            genres: genres.into_iter().map(|(g, _)| g.to_owned()).collect(),
        });
        self.find_fitting();
        self.smart_name_input
            .update(cx, |input, cx| input.set_text(name, cx));
        self.focus_next = Some(self.smart_name_input.focus_handle(cx));
        cx.notify();
    }

    fn find_fitting(&mut self) {
        let Some(editor) = &mut self.smart_editor else {
            return;
        };
        let now = unix_now();
        editor.fitting = (self.data.games.iter().enumerate())
            .filter(|(_, game)| editor.draft.accepts(game, now))
            .map(|(index, _)| index)
            .collect();
        let games = &self.data.games;
        editor
            .fitting
            .sort_by(|a, b| games[*a].sort_title.cmp(&games[*b].sort_title));
    }

    fn change_smart(&mut self, change: impl FnOnce(&mut SmartEditor), cx: &mut Context<Self>) {
        if let Some(editor) = &mut self.smart_editor {
            editor.problem = None;
            editor.confirm_delete = false;
            change(editor);
            self.find_fitting();
            cx.notify();
        }
    }

    fn change_rule(
        &mut self,
        index: usize,
        change: impl FnOnce(&mut Rule),
        cx: &mut Context<Self>,
    ) {
        self.change_smart(
            |editor| {
                if let Some(rule) = editor.draft.rules.get_mut(index) {
                    change(rule);
                }
            },
            cx,
        );
    }

    pub(super) fn edit_smart_by_id(&mut self, id: u32, cx: &mut Context<Self>) {
        let found = self.settings.smart_collections.iter().find(|c| c.id == id);
        if let Some(smart) = found.cloned() {
            self.edit_smart(smart, false, cx);
        }
    }

    pub(super) fn save_smart(&mut self, cx: &mut Context<Self>) {
        let name = self.smart_name_input.read(cx).text().trim().to_owned();
        let Some(editor) = &mut self.smart_editor else {
            return;
        };
        editor.problem = if name.is_empty() {
            Some(t!("smart.give_it_a_name"))
        } else if !editor.draft.rules.iter().any(Rule::is_complete) {
            Some(t!("smart.add_at_least_one_rule"))
        } else if editor
            .draft
            .rules
            .iter()
            .any(|r| !r.is_complete() && *r != Rule::Unknown)
        {
            Some(t!("smart.finish_or_remove_the_open_rule"))
        } else {
            None
        };
        if editor.problem.is_some() {
            cx.notify();
            return;
        }
        let mut smart = editor.draft.clone();
        smart.name = name;
        let kept = &mut self.settings.smart_collections;
        match kept.iter_mut().find(|c| c.id == smart.id && smart.id != 0) {
            Some(old) => *old = smart.clone(),
            None => {
                smart.id = kept.iter().map(|c| c.id).max().unwrap_or(0) + 1;
                kept.push(smart.clone());
            }
        }
        self.close_smart(cx);
        self.keep_smart();
        self.open_smart(smart.id, cx);
    }

    fn delete_smart(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.smart_editor.take() else {
            return;
        };
        self.settings
            .smart_collections
            .retain(|c| c.id != editor.draft.id);
        // A new one may get its number.
        let view = bohca_core::listing::view(Preset::All, "", Some(editor.draft.id));
        self.settings.library_sorts.remove(&view);
        self.close_smart(cx);
        self.keep_smart();
    }

    /// Closes the dialog and gives the keyboard back to the window.
    pub(super) fn close_smart(&mut self, cx: &mut Context<Self>) {
        self.smart_editor = None;
        self.focus_next = Some(self.focus_handle.clone());
        cx.notify();
    }

    fn keep_smart(&mut self) {
        self.send(Command::Settings(Box::new(self.settings.clone())));
        self.refresh_smart();
    }

    /// Rules follow a tag that was given another name.
    pub(super) fn rename_tag_in_smart(&mut self, from: &str, to: &str) {
        let mut changed = false;
        for smart in &mut self.settings.smart_collections {
            changed |= smart.rename_tag(from, to);
        }
        let view = |tag: &str| bohca_core::listing::view(Preset::All, tag, None);
        if let Some(order) = self.settings.library_sorts.remove(&view(from)) {
            self.settings.library_sorts.insert(view(to), order);
            changed = true;
        }
        if changed {
            self.keep_smart();
        }
    }

    /// Starters for "Add a rule": the most common use of each kind.
    fn new_rules(&self) -> Vec<Rule> {
        let editor = self.smart_editor.as_ref();
        let first_store = editor.and_then(|e| e.stores.first().copied());
        let mut rules = vec![
            Rule::Store {
                store: first_store.unwrap_or(Source::Steam),
                is: true,
            },
            Rule::Status {
                status: Some(Status::Backlog),
                is: true,
            },
            Rule::Installed { is: true },
            Rule::Played { is: false },
            Rule::Playtime {
                over: false,
                hours: 2,
            },
            Rule::LastPlayed {
                within: false,
                days: 90,
            },
            Rule::TimeToBeat {
                over: false,
                hours: 10,
            },
        ];
        if let Some(&console) = editor.and_then(|e| e.consoles.first()) {
            rules.push(Rule::Console { console, is: true });
        }
        if editor.is_some_and(|e| !e.genres.is_empty()) {
            rules.push(Rule::Genre {
                genre: String::new(),
                is: true,
            });
        }
        if !self.known_tags.is_empty() {
            rules.push(Rule::Tag {
                tag: String::new(),
                is: true,
            });
        }
        if !self.facts.modes.is_empty() {
            rules.push(Rule::Mode {
                mode: PlayMode::Coop,
                is: true,
            });
        }
        if let Some((name, _)) = self.series.first() {
            rules.push(Rule::Series {
                name: name.clone(),
                is: true,
            });
        }
        rules.push(Rule::Size {
            over: false,
            gb: 20,
        });
        if !self.facts.languages.is_empty() {
            rules.push(Rule::Language {
                language: bohca_core::i18n::language().code().into(),
                voice: Voice::Interface,
                is: true,
            });
        }
        rules.push(Rule::Favorite { is: true });
        rules.push(Rule::Rating {
            over: true,
            rating: 7,
        });
        if !self.settings.custom_fields.is_empty() {
            rules.push(Rule::CustomField {
                field: String::new(),
                value: String::new(),
                is: true,
            });
        }
        rules
    }

    pub(super) fn render_smart_editor(
        &mut self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let editor = self.smart_editor.as_ref()?;
        let any = editor.draft.any;
        let is_new = editor.is_new;
        let confirm_delete = editor.confirm_delete;
        let problem = editor.problem;
        let several = editor.draft.rules.len() > 1;

        let mut rules = div()
            .id("smart-rules")
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .max_h(px(330.0))
            .overflow_y_scroll();
        for index in 0..editor.draft.rules.len() {
            rules = rules.children(self.render_rule(index, theme, cx));
        }

        let add: gpui::AnyElement = if editor.adding {
            let mut kinds = div().flex().flex_row().flex_wrap().gap(SPACE_1);
            for (index, rule) in self.new_rules().into_iter().enumerate() {
                kinds = kinds.child(
                    btn_compact(("smart-kind", index), theme, rule_name(&rule), None, false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let rule = rule.clone();
                            this.change_smart(
                                move |editor| {
                                    let at = editor.draft.rules.len();
                                    editor.choosing = choice(&rule).map(|_| at);
                                    editor.draft.rules.push(rule);
                                    editor.adding = false;
                                },
                                cx,
                            );
                        })),
                );
            }
            div()
                .flex()
                .flex_col()
                .gap(SPACE_2)
                .child(note(theme, t!("smart.what_should_the_rule_look_at")))
                .child(kinds)
                .into_any_element()
        } else {
            div()
                .flex()
                .child(
                    btn_compact(
                        "smart-add",
                        theme,
                        t!("smart.add_a_rule"),
                        Some(Icon::Plus),
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.change_smart(
                            |editor| {
                                editor.adding = true;
                                editor.choosing = None;
                            },
                            cx,
                        );
                    })),
                )
                .into_any_element()
        };

        let title = if is_new {
            t!("smart.new_smart_collection")
        } else {
            t!("smart.edit_smart_collection")
        };
        let footer = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(SPACE_2)
            .child(div().when(!is_new, |d| {
                let label = if confirm_delete {
                    t!("smart.delete_for_good")
                } else {
                    t!("smart.delete")
                };
                d.child(
                    btn_danger("smart-delete", theme, label).on_click(cx.listener(
                        move |this, _, _, cx| {
                            if confirm_delete {
                                this.delete_smart(cx);
                            } else {
                                this.change_smart(|editor| editor.confirm_delete = true, cx);
                            }
                        },
                    )),
                )
            }))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_3)
                    .children(problem.map(|problem| {
                        div()
                            .text_size(TEXT_SM)
                            .text_color(theme.error_text)
                            .child(problem)
                    }))
                    .child(
                        btn_primary_md("smart-save", theme, t!("smart.save"), None)
                            .on_click(cx.listener(|this, _, _, cx| this.save_smart(cx))),
                    ),
            );

        let preview = self.render_smart_preview(theme);
        let card = surface_elevated(theme)
            .w(px(640.0))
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
                            .text_size(TEXT_LG)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(title),
                    )
                    .child(
                        btn_icon("smart-close", theme, Icon::Close, 30.0, false)
                            .named(t!("common.cancel"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.close_smart(cx);
                            })),
                    ),
            )
            .child(self.smart_name_input.clone())
            .when(several, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(SPACE_3)
                        .child(note(theme, t!("smart.show_games_that_fit")))
                        .child(
                            segmented(theme)
                                .child(
                                    segment("smart-all", theme, t!("smart.all_rules"), None, !any)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.change_smart(|e| e.draft.any = false, cx);
                                        })),
                                )
                                .child(
                                    segment("smart-any", theme, t!("smart.any_rule"), None, any)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.change_smart(|e| e.draft.any = true, cx);
                                        })),
                                ),
                        ),
                )
            })
            .child(rules)
            .child(add)
            .child(preview)
            .child(footer);

        Some(
            modal_backdrop("smart-modal")
                // Growing downwards keeps the buttons where they were.
                .items_start()
                .pt(px(72.0))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.close_smart(cx);
                    }),
                )
                .child(card),
        )
    }

    fn render_rule(
        &self,
        index: usize,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let editor = self.smart_editor.as_ref()?;
        let rule = editor.draft.rules.get(index)?;
        let choosing = editor.choosing == Some(index);

        let mut line = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(SPACE_2)
            .child(
                div()
                    .w(px(128.0))
                    .flex_shrink_0()
                    .text_size(TEXT_BASE)
                    .text_color(theme.text)
                    .child(rule_name(rule)),
            );
        if let Some((first, second, on_first)) = sides(rule) {
            let side = |slot: usize, label, chosen| {
                segment(("smart-side", index * 2 + slot), theme, label, None, chosen)
            };
            line = line.child(
                segmented(theme)
                    .child(
                        side(0, first, on_first).on_click(cx.listener(move |this, _, _, cx| {
                            this.change_rule(index, |rule| set_side(rule, true), cx);
                        })),
                    )
                    .child(side(1, second, !on_first).on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.change_rule(index, |rule| set_side(rule, false), cx);
                        },
                    ))),
            );
        }
        if let Some(amount) = amount(rule) {
            let step = |slot: usize, label: &'static str| {
                btn_compact(("smart-step", index * 2 + slot), theme, label, None, false)
            };
            line = line.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_1)
                    .child(step(0, "−").on_click(cx.listener(move |this, _, _, cx| {
                        this.change_rule(index, |rule| step_amount(rule, false), cx);
                    })))
                    .child(
                        div()
                            .min_w(px(72.0))
                            .text_center()
                            .text_size(TEXT_BASE)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(amount),
                    )
                    .child(step(1, "+").on_click(cx.listener(move |this, _, _, cx| {
                        this.change_rule(index, |rule| step_amount(rule, true), cx);
                    }))),
            );
        }
        if let Some(mut chosen) = choice(rule) {
            if let Rule::CustomField { field, value, .. } = rule
                && !field.is_empty()
            {
                let label = self
                    .settings
                    .custom_fields
                    .iter()
                    .find(|d| d.key == *field)
                    .map(|d| d.label.as_str())
                    .unwrap_or(field.as_str());
                chosen = if value.is_empty() {
                    format!("{label} ({})", t!("custom_fields.any_value"))
                } else {
                    format!("{label}: {value}")
                };
            }
            line = line.child(
                btn_compact(
                    ("smart-choose", index),
                    theme,
                    chosen,
                    Some(Icon::ChevronDown),
                    choosing,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change_smart(
                        |e| {
                            e.choosing = (e.choosing != Some(index)).then_some(index);
                            e.adding = false;
                        },
                        cx,
                    );
                })),
            );
        }
        line = line.child(div().flex_1()).child(
            btn_icon(("smart-remove", index), theme, Icon::Close, 26.0, false)
                .named(t!("smart.remove_rule"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change_smart(
                        |e| {
                            if index < e.draft.rules.len() {
                                e.draft.rules.remove(index);
                            }
                            e.choosing = None;
                        },
                        cx,
                    );
                })),
        );

        Some(
            div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .gap(SPACE_2)
                .px(SPACE_3)
                .py(SPACE_2)
                .rounded(RADIUS_CONTROL)
                .bg(theme.glass)
                .child(line)
                .when(choosing, |d| {
                    d.child(self.render_choices(index, rule, theme, cx))
                }),
        )
    }

    /// Every store, tag or genre a rule can ask for.
    fn render_choices(
        &self,
        index: usize,
        rule: &Rule,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let mut row = div()
            .id(("smart-choices", index))
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(SPACE_1)
            .max_h(px(126.0))
            .overflow_y_scroll();
        let Some(editor) = self.smart_editor.as_ref() else {
            return row;
        };
        let options: Vec<(String, bool, Rule)> = match rule {
            Rule::Store { store, is } => (editor.stores.iter())
                .map(|&option| {
                    let rule = Rule::Store {
                        store: option,
                        is: *is,
                    };
                    (option.name().to_owned(), option == *store, rule)
                })
                .collect(),
            Rule::Console { console, is } => (editor.consoles.iter())
                .map(|&option| {
                    let rule = Rule::Console {
                        console: option,
                        is: *is,
                    };
                    (option.name().to_owned(), option == *console, rule)
                })
                .collect(),
            Rule::Status { status, is } => (Status::ALL.into_iter().map(Some))
                .chain([None])
                .map(|option| {
                    let rule = Rule::Status {
                        status: option,
                        is: *is,
                    };
                    (status_name(option).to_owned(), option == *status, rule)
                })
                .collect(),
            Rule::Tag { tag, is } => (self.known_tags.iter())
                .map(|option| {
                    let rule = Rule::Tag {
                        tag: option.clone(),
                        is: *is,
                    };
                    (option.clone(), option == tag, rule)
                })
                .collect(),
            Rule::Genre { genre, is } => (editor.genres.iter())
                .map(|option| {
                    let rule = Rule::Genre {
                        genre: option.clone(),
                        is: *is,
                    };
                    (option.clone(), option == genre, rule)
                })
                .collect(),
            Rule::Series { name, is } => (self.series.iter())
                .map(|(option, _)| {
                    let rule = Rule::Series {
                        name: option.clone(),
                        is: *is,
                    };
                    (option.clone(), option == name, rule)
                })
                .collect(),
            Rule::Mode { mode, is } => (PlayMode::ALL.into_iter())
                .map(|option| {
                    let rule = Rule::Mode {
                        mode: option,
                        is: *is,
                    };
                    (option.label().to_owned(), option == *mode, rule)
                })
                .collect(),
            Rule::Language {
                language,
                voice,
                is,
            } => {
                let rule = |language: &str, voice| Rule::Language {
                    language: language.into(),
                    voice,
                    is: *is,
                };
                let places = Voice::ALL.into_iter().map(|option| {
                    let label = option.label().to_owned();
                    (label, option == *voice, rule(language, option))
                });
                let languages = self.facts.languages.iter().map(|(option, _)| {
                    let label = language_name(option).to_owned();
                    (label, option == language, rule(option, *voice))
                });
                places.chain(languages).collect()
            }
            Rule::CustomField { field, value, is } => {
                let mut opts = Vec::new();
                for def in &self.settings.custom_fields {
                    let rule = Rule::CustomField {
                        field: def.key.clone(),
                        value: String::new(),
                        is: *is,
                    };
                    opts.push((
                        def.label.clone(),
                        *field == def.key && value.is_empty(),
                        rule,
                    ));
                }
                if !field.is_empty() {
                    let mut values: Vec<String> = Vec::new();
                    for game in &self.data.games {
                        if let Some(actual) = game.custom_field(field)
                            && !values.iter().any(|v| v.eq_ignore_ascii_case(actual))
                        {
                            values.push(actual.to_owned());
                        }
                    }
                    values.sort_by_key(|v| v.to_lowercase());
                    let label = self
                        .settings
                        .custom_fields
                        .iter()
                        .find(|d| d.key == *field)
                        .map(|d| d.label.as_str())
                        .unwrap_or(field.as_str());
                    for val in values {
                        let rule = Rule::CustomField {
                            field: field.clone(),
                            value: val.clone(),
                            is: *is,
                        };
                        let selected = value.eq_ignore_ascii_case(&val);
                        opts.push((format!("{label}: {val}"), selected, rule));
                    }
                }
                opts
            }
            _ => Vec::new(),
        };
        for (at, (label, chosen, rule)) in options.into_iter().enumerate() {
            row = row.child(
                btn_compact(("smart-choice", at), theme, label, None, chosen).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.change_smart(|e| e.choosing = None, cx);
                        this.change_rule(index, |old| *old = rule.clone(), cx);
                    }),
                ),
            );
        }
        row
    }

    /// How many games fit, with the first covers.
    fn render_smart_preview(&mut self, theme: &ThemeTokens) -> Div {
        let Some(editor) = self.smart_editor.as_ref() else {
            return div();
        };
        let count = editor.fitting.len();
        let covers: Vec<_> = editor
            .fitting
            .iter()
            .filter_map(|&index| self.card_meta.get(index)?.thumbnail.clone())
            .take(PREVIEW)
            .collect();
        let any_cover = !covers.is_empty();
        let label = if count == 0 {
            t!("smart.no_game_fits_yet").to_owned()
        } else {
            t!("smart.count_games_fit", count = count)
        };
        let mut row = div().flex().flex_row().gap(SPACE_2).h(px(82.0));
        for cover in covers {
            let image = self
                .images
                .get_or_request(Some(&cover), &self.worker.thumbnails, 0);
            row = row.child(
                div()
                    .w(px(55.0))
                    .h_full()
                    .flex_shrink_0()
                    .rounded(RADIUS_SM)
                    .overflow_hidden()
                    .bg(theme.glass)
                    .children(image.map(|image| {
                        img(image)
                            .size_full()
                            .rounded(RADIUS_SM)
                            .object_fit(ObjectFit::Cover)
                    })),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_2)
                    .child(icon_svg(Icon::Library, 14.0, theme.text_muted))
                    .child(note(theme, label)),
            )
            .when(any_cover, |d| d.child(row))
    }
}

fn note(theme: &ThemeTokens, text: impl Into<SharedString>) -> Div {
    div()
        .text_size(TEXT_SM)
        .text_color(theme.text_muted)
        .child(text.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_step_through_the_list_and_stop_at_its_ends() {
        assert_eq!(stepped(&HOURS, 10, true), 15);
        assert_eq!(stepped(&HOURS, 10, false), 8);
        assert_eq!(stepped(&HOURS, 12, true), 15);
        assert_eq!(stepped(&HOURS, 12, false), 10);
        assert_eq!(stepped(&HOURS, 1, false), 1);
        assert_eq!(stepped(&HOURS, 500, true), 500);
    }

    #[test]
    fn a_collection_can_start_from_the_filters() {
        let filters = LibraryFilters {
            source: Some(Source::Gog),
            installed: InstallFilter::Installed,
            minimum_rating: 7,
            tag: "Co-op".into(),
            ..LibraryFilters::default()
        };
        assert_eq!(
            // Ready to play asks for installed games too, which is said once.
            rules_of(Preset::ReadyToPlay, &filters),
            [
                Rule::Installed { is: true },
                Rule::Played { is: false },
                Rule::Store {
                    store: Source::Gog,
                    is: true
                },
                Rule::Tag {
                    tag: "Co-op".into(),
                    is: true
                },
                Rule::Rating {
                    over: true,
                    rating: 7
                },
            ]
        );
        assert!(rules_of(Preset::All, &LibraryFilters::default()).is_empty());
        let filters = LibraryFilters {
            console: Some(Platform::Snes),
            ..LibraryFilters::default()
        };
        assert_eq!(
            rules_of(Preset::All, &filters),
            [Rule::Console {
                console: Platform::Snes,
                is: true
            }]
        );
    }
}
