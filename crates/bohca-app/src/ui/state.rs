use crate::ui::facts::Together;
use crate::ui::news::games_with_news;
use crate::worker::LibraryData;
pub use bohca_core::listing::SortBy;
use bohca_core::t;
use bohca_core::{
    ArtworkCandidate, ArtworkKind, CatalogRecord, CompletionStyle, Game, LaunchAvailability,
    Preset, Source,
    collections::SmartCollection,
    edits::Status,
    emulation::Platform,
    facts::{PlayMode, Voice},
    search::{Search, SearchKey},
};
use bohca_metadata::{ProviderMatch, hltb::HltbMatch};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::PathBuf,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Surface {
    #[default]
    Home,
    Library,
    GameDetails,
    Sources,
    Health,
    Stats,
    Achievements,
    Gallery,
    Downloads,
    /// The other side of the page of downloads.
    Storage,
    Wishes,
    Settings,
}

impl Surface {
    /// The pages in the rail, each with the name of its text.
    pub fn nav_items() -> [(Surface, &'static str); 9] {
        [
            (Surface::Home, "common.home"),
            (Surface::Library, "common.library"),
            (Surface::Achievements, "achievements.achievements"),
            (Surface::Gallery, "gallery.gallery"),
            (Surface::Downloads, "downloads.downloads"),
            (Surface::Wishes, "wishes.wish_list"),
            (Surface::Stats, "common.stats"),
            (Surface::Sources, "common.connections"),
            (Surface::Health, "common.health"),
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum InstallFilter {
    #[default]
    Any,
    Installed,
    NotInstalled,
}

impl InstallFilter {
    pub fn as_u8(self) -> u8 {
        match self {
            Self::Any => 0,
            Self::Installed => 1,
            Self::NotInstalled => 2,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Any => t!("state.any_installation"),
            Self::Installed => t!("common.installed"),
            Self::NotInstalled => t!("common.not_installed"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LibraryFilters {
    pub source: Option<Source>,
    pub console: Option<Platform>,
    pub installed: InstallFilter,
    pub tag: String,
    pub favorite: bool,
    pub minimum_rating: u8,
    /// Optional `(field_key, value)` custom field filter. Empty value checks presence.
    pub custom_field: Option<(String, String)>,
    /// A language by its short name, and where the game should have it.
    pub language: Option<(String, Voice)>,
    pub mode: Option<PlayMode>,
    /// Only what this friend has as well.
    pub friend: Option<Together>,
    /// The smart collection that is shown.
    pub smart: Option<SmartCollection>,
}

impl LibraryFilters {
    pub fn is_active(&self) -> bool {
        self.source.is_some()
            || self.console.is_some()
            || self.installed != InstallFilter::Any
            || !self.tag.is_empty()
            || self.favorite
            || self.minimum_rating > 0
            || self.custom_field.is_some()
            || self.language.is_some()
            || self.mode.is_some()
            || self.friend.is_some()
            || self.smart.is_some()
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Leaves the tag or smart collection that is shown, and keeps the other filters.
    pub fn leave_collection(&mut self) {
        self.tag.clear();
        self.smart = None;
    }

    pub fn accepts(&self, game: &Game, now: i64) -> bool {
        source_install_matches(game, self.source, self.installed)
            && (self.console.is_none() || game.console() == self.console)
            && (self.tag.is_empty() || game.tags.contains(&self.tag))
            && (!self.favorite || game.favorite)
            && (self.minimum_rating == 0 || game.rating().is_some_and(|v| v >= self.minimum_rating))
            && (self.custom_field.as_ref()).is_none_or(|(field, value)| {
                let wanted = value.trim();
                if wanted.is_empty() {
                    game.custom_field(field).is_some()
                } else {
                    game.custom_field(field)
                        .is_some_and(|actual| actual.eq_ignore_ascii_case(wanted))
                }
            })
            && (self.language.as_ref())
                .is_none_or(|(language, voice)| game.speaks(language, *voice) == Some(true))
            && (self.mode).is_none_or(|mode| game.is_played(mode) == Some(true))
            && (self.friend.as_ref()).is_none_or(|friend| friend.accepts(game))
            && (self.smart.as_ref()).is_none_or(|smart| smart.accepts(game, now))
    }
}

pub fn source_install_matches(
    game: &Game,
    source: Option<Source>,
    installed: InstallFilter,
) -> bool {
    if let Some(source) = source {
        if !game.records.iter().any(|r| r.source == source) {
            return false;
        }
        let any_installed = game
            .records
            .iter()
            .any(|r| r.source == source && r.installed);
        match installed {
            InstallFilter::Any => true,
            InstallFilter::Installed => any_installed,
            InstallFilter::NotInstalled => !any_installed,
        }
    } else {
        match installed {
            InstallFilter::Any => true,
            InstallFilter::Installed => game.installed(),
            InstallFilter::NotInstalled => !game.installed(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CardDensity {
    Compact,
    #[default]
    Standard,
    Large,
}

impl CardDensity {
    pub fn label(self) -> &'static str {
        match self {
            Self::Compact => t!("state.size_small"),
            Self::Standard => t!("state.size_medium"),
            Self::Large => t!("state.size_large"),
        }
    }

    pub fn card_width(self) -> f32 {
        match self {
            Self::Compact => 140.0,
            Self::Standard => 176.0,
            Self::Large => 224.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct CardMeta {
    pub id: String,
    pub title: String,
    pub initials: String,
    pub source_marks: Vec<(Source, String)>,
    pub console: Option<Platform>,
    pub installed: bool,
    pub installed_sources: Vec<Source>,
    pub favorite: bool,
    pub status: Option<Status>,
    pub rating: Option<u8>,
    /// Seconds the main story takes.
    pub length: Option<i64>,
    pub released: Option<u16>,
    pub genres: String,
    pub series: Option<String>,
    pub launchable: bool,
    pub playtime_minutes: i64,
    pub last_played: Option<i64>,
    pub thumbnail: Option<PathBuf>,
    pub icon: Option<PathBuf>,
    pub hero: Option<PathBuf>,
    pub logo: Option<PathBuf>,
}

/// One horizontal row of games on the home stage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shelf {
    pub title: &'static str,
    /// Collection opened by the shelf heading.
    pub preset: Preset,
    /// Landscape cards for the leading shelf, portrait covers for the rest.
    pub wide: bool,
    pub games: Vec<usize>,
}

/// Everything the home surface shows, precomputed once per library refresh.
#[derive(Clone, Debug, Default)]
pub struct HomeFeed {
    pub spotlight: Option<String>,
    pub shelves: Vec<Shelf>,
    pub all: Vec<usize>,
    /// Games whose news are shown, with their numbers in Steam's shop.
    pub news: Vec<(usize, u32)>,
}

impl HomeFeed {
    /// Below this size every shelf would only repeat the full grid underneath it.
    const SMALL_LIBRARY: usize = 12;
    const SHELF_LIMIT: usize = 24;

    pub fn compute(data: &LibraryData, all: Vec<usize>) -> Self {
        let pick = |keep: &dyn Fn(&Game) -> bool| -> Vec<usize> {
            all.iter()
                .copied()
                .filter(|&i| data.games.get(i).is_some_and(keep))
                .collect()
        };

        let mut played = pick(&|g| g.last_played.is_some() || game_playtime(g) > 0);
        played.sort_by_key(|&i| {
            let g = &data.games[i];
            std::cmp::Reverse((g.last_played.unwrap_or(0), game_playtime(g)))
        });

        let installed = pick(&|g| g.records.iter().any(|r| r.installed));
        let news = games_with_news(&data.games, played.iter().copied().chain(installed));

        let mut shelves: Vec<Shelf> = [
            (t!("state.continue_playing"), Preset::Recent, played),
            (
                t!("state.ready_to_play"),
                Preset::ReadyToPlay,
                pick(&|g| Preset::ReadyToPlay.accepts(g)),
            ),
            (
                Preset::Backlog.label(),
                Preset::Backlog,
                pick(&|g| Preset::Backlog.accepts(g)),
            ),
            (
                t!("common.favorites"),
                Preset::Favorites,
                pick(&|g| g.favorite),
            ),
            (
                t!("state.done_in_an_evening"),
                Preset::QuickBites,
                pick(&|g| Preset::QuickBites.accepts(g)),
            ),
            (
                t!("state.long_journeys"),
                Preset::EpicJourneys,
                pick(&|g| Preset::EpicJourneys.accepts(g)),
            ),
        ]
        .into_iter()
        .filter(|(_, _, games)| !games.is_empty())
        .map(|(title, preset, mut games)| {
            games.truncate(Self::SHELF_LIMIT);
            Shelf {
                title,
                preset,
                wide: false,
                games,
            }
        })
        .collect();
        if all.len() <= Self::SMALL_LIBRARY {
            shelves.truncate(1);
        }
        if let Some(first) = shelves.first_mut() {
            first.wide = true;
        }

        let has = |i: usize, kind: ArtworkKind| {
            data.games
                .get(i)
                .is_some_and(|g| g.assets.iter().any(|a| a.kind == kind))
        };
        let candidates = || {
            shelves
                .iter()
                .flat_map(|s| s.games.iter())
                .chain(all.iter())
                .copied()
        };
        let spotlight = candidates()
            .find(|&i| has(i, ArtworkKind::Hero) && has(i, ArtworkKind::Grid))
            .or_else(|| candidates().find(|&i| has(i, ArtworkKind::Hero)))
            .or_else(|| candidates().next())
            .and_then(|i| data.games.get(i))
            .map(|g| g.id.clone());

        Self {
            spotlight,
            shelves,
            all,
            news,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct StatsSnapshot {
    pub total_games: usize,
    pub installed_games: usize,
    pub total_playtime_secs: i64,
    pub backlog_main_secs: i64,
    pub backlog_extra_secs: i64,
    pub backlog_comp_secs: i64,
    pub games_with_hltb: usize,
    pub quick_bites: usize,
    pub short_games: usize,
    pub medium_games: usize,
    pub long_games: usize,
    pub epic_games: usize,
    pub grids: usize,
    pub heroes: usize,
    pub logos: usize,
    pub descriptions: usize,
    pub store_counts: Vec<(Source, usize, usize)>,
}

const PRESETS: usize = Preset::ALL.len();

const fn preset_slot(p: Preset) -> usize {
    match p {
        Preset::All => 0,
        Preset::Installed => 1,
        Preset::NotInstalled => 2,
        Preset::Unplayed => 3,
        Preset::Recent => 4,
        Preset::Favorites => 5,
        Preset::Duplicates => 6,
        Preset::MissingArtwork => 7,
        Preset::SteamOwned => 8,
        Preset::EpicOwned => 9,
        Preset::GogOwned => 10,
        Preset::AmazonOwned => 11,
        Preset::XboxOwned => 12,
        Preset::UbisoftLibrary => 13,
        Preset::BattleNetLibrary => 14,
        Preset::ItchOwned => 15,
        Preset::EaLibrary => 16,
        Preset::RockstarLibrary => 17,
        Preset::AmazonCached => 18,
        Preset::OwnedUninstalled => 19,
        Preset::Subscription => 20,
        Preset::FamilyShared => 21,
        Preset::DuplicateCandidates => 22,
        Preset::ReadyToPlay => 23,
        Preset::QuickBites => 24,
        Preset::EpicJourneys => 25,
        Preset::Playing => 26,
        Preset::Backlog => 27,
        Preset::Completed => 28,
        Preset::Dropped => 29,
        Preset::Extras => 30,
    }
}

#[derive(Clone, Debug, Default)]
pub struct LibrarySummary {
    pub active_jobs: usize,
    pub failed_jobs: usize,
    pub source_busy: bool,
    pub preset_counts: [usize; PRESETS],
    pub tag_counts: HashMap<String, usize>,
    pub stats: StatsSnapshot,
}

impl LibrarySummary {
    pub fn compute(data: &LibraryData, candidate_games: &HashSet<String>) -> Self {
        let mut preset_counts = [0usize; PRESETS];
        let mut tag_counts: HashMap<String, usize> = HashMap::new();
        let mut store_map: BTreeMap<Source, (usize, usize)> = BTreeMap::new();

        let mut stats = StatsSnapshot::default();

        for g in &data.games {
            if g.is_extra() {
                preset_counts[preset_slot(Preset::Extras)] += 1;
                continue;
            }
            stats.total_games += 1;
            let installed = g.installed();
            if installed {
                stats.installed_games += 1;
                preset_counts[preset_slot(Preset::Installed)] += 1;
                if Preset::ReadyToPlay.accepts(g) {
                    preset_counts[preset_slot(Preset::ReadyToPlay)] += 1;
                }
            } else {
                preset_counts[preset_slot(Preset::NotInstalled)] += 1;
            }
            if g.favorite {
                preset_counts[preset_slot(Preset::Favorites)] += 1;
            }
            if g.last_played.is_some() {
                preset_counts[preset_slot(Preset::Recent)] += 1;
            }
            if Preset::Unplayed.accepts(g) {
                preset_counts[preset_slot(Preset::Unplayed)] += 1;
            }
            if candidate_games.contains(&g.id) {
                preset_counts[preset_slot(Preset::DuplicateCandidates)] += 1;
            }

            let mut is_quick = false;
            let mut is_epic = false;
            let mut has_hltb = false;
            for ct in &g.completion_times {
                has_hltb = true;
                match ct.style {
                    CompletionStyle::MainStory => {
                        stats.backlog_main_secs += ct.seconds;
                        if ct.seconds > 0 && ct.seconds <= 5 * 3600 {
                            is_quick = true;
                        }
                        if ct.seconds >= 30 * 3600 {
                            is_epic = true;
                        }
                        let h = ct.seconds / 3600;
                        if h < 5 {
                            stats.quick_bites += 1;
                        } else if h < 15 {
                            stats.short_games += 1;
                        } else if h < 40 {
                            stats.medium_games += 1;
                        } else if h < 100 {
                            stats.long_games += 1;
                        } else {
                            stats.epic_games += 1;
                        }
                    }
                    CompletionStyle::MainExtra => stats.backlog_extra_secs += ct.seconds,
                    CompletionStyle::Completionist => stats.backlog_comp_secs += ct.seconds,
                    CompletionStyle::AllStyles => {}
                }
            }
            if is_quick {
                preset_counts[preset_slot(Preset::QuickBites)] += 1;
            }
            if is_epic {
                preset_counts[preset_slot(Preset::EpicJourneys)] += 1;
            }
            if has_hltb {
                stats.games_with_hltb += 1;
            }

            for preset in Preset::ALL {
                if !matches!(
                    preset,
                    Preset::All
                        | Preset::Installed
                        | Preset::Favorites
                        | Preset::Recent
                        | Preset::Unplayed
                        | Preset::NotInstalled
                        | Preset::ReadyToPlay
                        | Preset::QuickBites
                        | Preset::EpicJourneys
                        | Preset::DuplicateCandidates
                ) && preset.accepts(g)
                {
                    preset_counts[preset_slot(preset)] += 1;
                }
            }

            for tag in &g.tags {
                *tag_counts.entry(tag.clone()).or_insert(0) += 1;
            }

            // The store and BOHCA often counted the same hours, so they are never added up.
            stats.total_playtime_secs += game_playtime(g);

            let mut seen_sources = Vec::new();
            for rec in &g.records {
                if !seen_sources.contains(&rec.source) {
                    seen_sources.push(rec.source);
                    let e = store_map.entry(rec.source).or_insert((0, 0));
                    e.0 += 1;
                    if rec.installed {
                        e.1 += 1;
                    }
                }
            }

            if g.assets.iter().any(|a| a.kind == ArtworkKind::Grid) {
                stats.grids += 1;
            }
            if g.assets.iter().any(|a| a.kind == ArtworkKind::Hero) {
                stats.heroes += 1;
            }
            if g.assets.iter().any(|a| a.kind == ArtworkKind::Logo) {
                stats.logos += 1;
            }
            if !g.description.trim().is_empty() {
                stats.descriptions += 1;
            }
        }
        preset_counts[preset_slot(Preset::All)] = stats.total_games;

        stats.store_counts = store_map
            .into_iter()
            .map(|(src, (total, inst))| (src, total, inst))
            .collect();

        let active_jobs = data
            .jobs
            .iter()
            .filter(|j| matches!(j.state.as_str(), "pending" | "running"))
            .count();
        let failed_jobs = data.jobs.iter().filter(|j| j.state == "failed").count();
        let source_busy = data.sources.iter().any(|s| s.state == "running");

        Self {
            active_jobs,
            failed_jobs,
            source_busy,
            preset_counts,
            tag_counts,
            stats,
        }
    }

    pub fn preset_count(&self, preset: Preset) -> usize {
        self.preset_counts[preset_slot(preset)]
    }

    pub fn tag_count(&self, tag: &str) -> usize {
        self.tag_counts.get(tag).copied().unwrap_or(0)
    }
}

impl CardMeta {
    /// The console says more about a game than that an emulator plays it.
    pub fn store_name(&self) -> Option<&'static str> {
        let (source, _) = self.source_marks.first()?;
        let console = self.console.filter(|_| *source == Source::Emulated);
        Some(console.map_or_else(|| source.name(), Platform::name))
    }

    pub fn installed_for(&self, source: Option<Source>) -> bool {
        source.map_or(self.installed, |s| self.installed_sources.contains(&s))
    }
}

/// The number of the game in Steam's shop, when it is owned or installed there.
pub fn steam_app(game: &Game) -> Option<u32> {
    let record = game.records.iter().find(|r| r.source == Source::Steam)?;
    let named = |key: &str| record.identities.get(key)?.parse().ok();
    (record.source_id.parse().ok())
        .or_else(|| named("steam_appid"))
        .or_else(|| named("app_id"))
}

pub fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

pub fn format_relative_time(ts: i64) -> String {
    let diff = (unix_now() - ts).max(0);
    if diff < 60 {
        t!("state.just_now").into()
    } else if diff < 3600 {
        t!("state.minutes_min_ago", minutes = diff / 60)
    } else if diff < 86400 {
        match diff / 3600 {
            1 => t!("state.1_hour_ago").into(),
            hours => t!("state.hours_ago", hours = hours),
        }
    } else {
        match diff / 86400 {
            1 => t!("state.yesterday").into(),
            days @ 2..60 => t!("state.days_days_ago", days = days),
            days @ 60..730 => t!("state.months_ago", months = days / 30),
            days => t!("state.years_ago", years = days / 365),
        }
    }
}

pub fn record_status(record: &CatalogRecord) -> String {
    let mut parts = Vec::new();
    if record.installed {
        parts.push(t!("state.installed_locally").to_owned());
    }
    let is_from_galaxy = matches!(
        record.source,
        Source::Ea | Source::Ubisoft | Source::BattleNet
    ) && record.observations.iter().any(|o| o.origin == "cached");
    if is_from_galaxy {
        parts.push(t!("state.owned_as_galaxy_knows").to_owned());
    } else if record.active_owned {
        if record.source == Source::Amazon {
            parts.push(t!("state.owned_live_amazon_entitlement").to_owned());
        } else if record.source == Source::Itch {
            match record.identities.get("itch_claim_type").map(String::as_str) {
                Some("purchase") => parts.push(t!("state.purchased_on_itch_io").to_owned()),
                Some("claimed_or_bundle" | "claimed") => {
                    parts.push(t!("state.claimed_bundle_gift_access").to_owned())
                }
                _ => parts.push(t!("state.owned_acquisition_type_unknown").to_owned()),
            }
        } else {
            parts.push(t!("state.owned_verified_observation").to_owned());
        }
    } else if record.owned {
        if record.source == Source::Itch {
            parts.push(t!("state.historical_observation").to_owned());
        } else {
            parts.push(t!("state.ownership_observed_historically").to_owned());
        }
    }
    if record.source == Source::Amazon && record.observations.iter().any(|o| o.origin == "cached") {
        parts.push(t!("state.cached_historical_observation_may_be").to_owned());
    }
    if record.is_shared() {
        parts.push(t!("family.shared_with_you").to_owned());
    }
    if record.subscription {
        parts.push(t!("state.game_pass_access_subscription_not").to_owned());
    }
    if parts.is_empty() {
        parts.push(t!("state.observed_in_library").to_owned());
    }
    parts.join(" · ")
}

fn asset_thumbnail(game: &Game, kind: ArtworkKind) -> Option<PathBuf> {
    game.assets
        .iter()
        .find(|a| a.kind == kind)
        .map(|a| a.thumbnail.clone())
}

pub fn build_card_meta(data: &LibraryData) -> Vec<CardMeta> {
    data.games
        .iter()
        .map(|g| CardMeta {
            id: g.id.clone(),
            title: g.title.clone(),
            initials: g
                .title
                .split_whitespace()
                .take(2)
                .filter_map(|w| w.chars().next())
                .collect(),
            source_marks: {
                let mut seen = HashSet::new();
                g.records
                    .iter()
                    .filter(|r| seen.insert(r.source))
                    .map(|r| {
                        (
                            r.source,
                            format!("{} · {}", r.source.name(), record_status(r)),
                        )
                    })
                    .collect()
            },
            console: g.console(),
            installed: g.installed(),
            installed_sources: g
                .records
                .iter()
                .filter(|r| r.installed)
                .map(|r| r.source)
                .collect(),
            favorite: g.favorite,
            status: g.status,
            rating: g.rating(),
            length: g.main_story_seconds(),
            released: g.released().map(|(year, _, _)| year),
            genres: g.genres().collect::<Vec<_>>().join(", "),
            series: g.series().map(str::to_owned),
            launchable: g
                .profiles
                .iter()
                .find(|p| p.preferred)
                .or_else(|| g.profiles.first())
                .is_some_and(|p| {
                    g.launchable(p)
                        && data.launch_states.get(&p.id) == Some(&LaunchAvailability::Ready)
                }),
            last_played: g.last_played,
            playtime_minutes: g.playtime_seconds() / 60,
            thumbnail: g.thumbnail.clone(),
            icon: g
                .assets
                .iter()
                .find(|a| a.kind == ArtworkKind::Icon)
                .map(|a| a.thumbnail.clone())
                .or_else(|| g.thumbnail.clone()),
            hero: asset_thumbnail(g, ArtworkKind::Hero),
            logo: asset_thumbnail(g, ArtworkKind::Logo),
        })
        .collect()
}

pub struct FilterResult {
    pub indices: Vec<usize>,
    pub hidden_duplicate_ids: HashSet<String>,
    /// Nothing fits the typed text; these games only resemble it.
    pub close_only: bool,
}

pub struct FilterCriteria<'a> {
    pub search_keys: &'a [SearchKey],
    pub candidate_games: &'a HashSet<String>,
    pub query: &'a str,
    pub preset: Preset,
    pub filters: &'a LibraryFilters,
    pub sort_by: SortBy,
    pub sort_ascending: bool,
    pub hide_lower_priority_duplicates: bool,
}

pub fn game_playtime(game: &Game) -> i64 {
    game.playtime_seconds()
}

/// Games without a known time come last.
pub fn game_main_hltb_secs(game: &Game) -> i64 {
    game.main_story_seconds().unwrap_or(i64::MAX)
}

pub fn compute_filtered_indices(data: &LibraryData, criteria: &FilterCriteria<'_>) -> FilterResult {
    let search = Search::new(criteria.query, criteria.search_keys.iter());
    let now = unix_now();
    let mut indices: Vec<usize> = data
        .games
        .iter()
        .enumerate()
        .filter(|(i, g)| {
            criteria.preset.accepts(g)
                && g.is_extra() == (criteria.preset == Preset::Extras)
                && criteria.filters.accepts(g, now)
                && (criteria.preset != Preset::DuplicateCandidates
                    || criteria.candidate_games.contains(&g.id))
                && (criteria.query.is_empty()
                    || criteria
                        .search_keys
                        .get(*i)
                        .is_some_and(|key| search.accepts(key)))
        })
        .map(|(i, _)| i)
        .collect();

    indices.sort_by(|&a, &b| {
        let ga = &data.games[a];
        let gb = &data.games[b];
        (criteria.sort_by).compare(criteria.sort_ascending, ga, gb)
    });

    let mut hidden_duplicate_ids = HashSet::new();
    if criteria.hide_lower_priority_duplicates && criteria.preset != Preset::DuplicateCandidates {
        hidden_duplicate_ids = bohca_core::display::hidden_lower_priority_duplicates(
            indices.iter().map(|&i| &data.games[i]),
        );
        for candidate in data
            .identity
            .candidates
            .iter()
            .filter(|c| c.decision.as_deref() == Some("rejected"))
        {
            hidden_duplicate_ids.remove(&candidate.left.game_id);
            hidden_duplicate_ids.remove(&candidate.right.game_id);
        }
        indices.retain(|&i| !hidden_duplicate_ids.contains(&data.games[i].id));
    }

    FilterResult {
        indices,
        hidden_duplicate_ids,
        close_only: search.is_close_only(),
    }
}

#[derive(Clone, Debug)]
pub struct ManualForm {
    pub editing: Option<String>,
    /// The launch profile that is changed.
    pub replaces: Option<String>,
}

#[derive(Clone, Debug)]
pub struct HltbDialog {
    pub game: String,
    pub query: String,
    pub matches: Vec<HltbMatch>,
    pub error: Option<String>,
    pub loading: bool,
}

#[derive(Clone, Debug)]
pub struct MetadataEditorState {
    pub game_id: String,
}

#[derive(Clone, Debug)]
pub struct CompletionEditState {
    pub game_id: String,
    pub style: CompletionStyle,
}

#[derive(Clone, Debug)]
pub struct MatchesModalState {
    pub game_id: String,
    pub provider: String,
    pub kind: ArtworkKind,
    pub matches: Vec<ProviderMatch>,
}

#[derive(Clone, Debug)]
pub struct ArtworkModalState {
    pub game_id: String,
    pub kind: ArtworkKind,
    pub choices: Vec<ArtworkCandidate>,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct SmokeOptions {
    pub enabled: bool,
    pub scroll: bool,
    pub review: bool,
    /// How long an idle smoke window stays open.
    pub seconds: u64,
}

#[derive(Default, Debug)]
pub struct PerfStats {
    pub visible_cards_max: usize,
    pub decode_count: u64,
    pub decode_ms_total: f64,
    pub decode_ms_max: f64,
    pub wait_ms_total: f64,
    pub wait_ms_max: f64,
    pub first_frame_logged: bool,
    /// Frame starts collected while a scroll measurement runs.
    pub frames: Option<Vec<std::time::Instant>>,
}

/// How evenly frames followed each other during a scroll measurement.
#[derive(Debug, PartialEq)]
pub struct FrameCadence {
    pub frames: usize,
    pub mean_fps: f64,
    pub p95_ms: f64,
    pub worst_ms: f64,
}

impl FrameCadence {
    pub fn measure(frames: &[std::time::Instant]) -> Option<Self> {
        let mut intervals: Vec<f64> = frames
            .windows(2)
            .map(|pair| pair[1].duration_since(pair[0]).as_secs_f64() * 1000.0)
            .collect();
        let total: f64 = intervals.iter().sum();
        if total <= 0.0 {
            return None;
        }
        intervals.sort_by(f64::total_cmp);
        let round = |value: f64| (value * 10.0).round() / 10.0;
        let count = intervals.len();
        Some(Self {
            frames: count,
            mean_fps: round(count as f64 * 1000.0 / total),
            p95_ms: round(intervals[(count * 95).div_ceil(100) - 1]),
            worst_ms: round(intervals[count - 1]),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bohca_core::identity::CandidateReport;
    use std::collections::{BTreeMap, HashMap};

    fn sample_game(
        id: &str,
        title: &str,
        source: Source,
        installed: bool,
        favorite: bool,
        last_played: Option<i64>,
    ) -> Game {
        Game {
            id: id.into(),
            title: title.into(),
            sort_title: title.to_lowercase(),
            description: String::new(),
            favorite,
            last_played,
            observed_seconds: 0,
            idle_seconds: 0,
            title_locked: false,
            tags: if favorite { vec!["RPG".into()] } else { vec![] },
            records: vec![CatalogRecord {
                id: format!("cat-{id}"),
                source,
                source_id: id.into(),
                title: title.into(),
                installed,
                owned: true,
                active_owned: true,
                subscription: false,
                imported_playtime_seconds: None,
                identities: BTreeMap::new(),
                observations: vec![],
                installations: if installed {
                    vec![PathBuf::from("C:\\Games\\Test")]
                } else {
                    vec![]
                },
            }],
            profiles: vec![],
            assets: vec![],
            thumbnail: None,
            artwork: None,
            metadata: BTreeMap::new(),
            metadata_locked: vec![],
            status: None,
            finished_on: None,
            notes: String::new(),
            completion_times: vec![],
            achievements: None,
        }
    }

    fn sample_library(games: Vec<Game>) -> LibraryData {
        LibraryData {
            metadata_missing: HashMap::new(),
            games,
            launch_states: HashMap::new(),
            sources: vec![],
            findings: vec![],
            jobs: vec![],
            history: vec![],
            identity: CandidateReport::default(),
            accounts: vec![],
            counts: HashMap::new(),
        }
    }

    #[test]
    fn tab_counts_match_the_games_behind_them() {
        let unplayed = sample_game("1", "Zelda", Source::Steam, true, false, None);
        let mut store_played = sample_game("2", "Apex", Source::Steam, true, false, None);
        for record in &mut store_played.records {
            record.imported_playtime_seconds = Some(7_200);
        }
        let launched = sample_game("3", "Balatro", Source::Gog, true, false, Some(500));
        let data = sample_library(vec![unplayed, store_played, launched]);
        let summary = LibrarySummary::compute(&data, &HashSet::new());
        for preset in [Preset::Unplayed, Preset::ReadyToPlay, Preset::Recent] {
            let listed = data.games.iter().filter(|g| preset.accepts(g)).count();
            assert_eq!(summary.preset_count(preset), listed, "{}", preset.label());
        }
        assert_eq!(summary.preset_count(Preset::Unplayed), 1);
    }

    #[test]
    fn console_games_are_filtered_and_named_by_their_console() {
        let mut snes = sample_game("1", "Zelda", Source::Emulated, true, false, None);
        let platform = |name: &str| BTreeMap::from([("platform".to_owned(), name.to_owned())]);
        snes.records[0].identities = platform("snes");
        let mut arcade = sample_game("2", "Pang", Source::Emulated, true, false, None);
        arcade.records[0].identities = platform("arcade");
        let steam = sample_game("3", "Portal", Source::Steam, true, false, None);
        let filters = LibraryFilters {
            console: Some(Platform::Snes),
            ..LibraryFilters::default()
        };
        assert!(filters.is_active());
        assert_eq!(
            [&snes, &arcade, &steam].map(|game| filters.accepts(game, 0)),
            [true, false, false]
        );
        let cards = build_card_meta(&sample_library(vec![snes, arcade, steam]));
        let names: Vec<_> = cards.iter().map(CardMeta::store_name).collect();
        assert_eq!(names, [Some("SNES"), Some("Arcade"), Some("Steam")]);
    }

    #[test]
    fn hours_counted_by_a_store_and_by_bohca_are_not_added_up() {
        let mut game = sample_game("1", "Portal", Source::Steam, true, false, None);
        game.observed_seconds = 3_600;
        game.records[0].imported_playtime_seconds = Some(7_200);
        let data = sample_library(vec![game]);
        let summary = LibrarySummary::compute(&data, &HashSet::new());
        assert_eq!(summary.stats.total_playtime_secs, 7_200);
    }

    #[test]
    fn frame_cadence_reports_the_slow_frames() {
        let start = std::time::Instant::now();
        let at = |ms: u64| start + std::time::Duration::from_millis(ms);
        // 99 intervals of 10 ms and a last one of 60 ms.
        let mut frames: Vec<_> = (0..100).map(|i| at(i * 10)).collect();
        frames.push(at(990 + 60));
        assert_eq!(
            FrameCadence::measure(&frames),
            Some(FrameCadence {
                frames: 100,
                mean_fps: 95.2,
                p95_ms: 10.0,
                worst_ms: 60.0,
            })
        );
        assert!(FrameCadence::measure(&frames[..1]).is_none());
    }

    #[test]
    fn filtering_and_sorting_work_consistently() {
        let g1 = sample_game("1", "Zelda", Source::Steam, true, true, Some(200));
        let g2 = sample_game("2", "Apex", Source::Epic, false, false, Some(500));
        let g3 = sample_game("3", "Balatro", Source::Gog, true, false, None);
        let data = sample_library(vec![g1, g2, g3]);
        let search: Vec<SearchKey> = data.games.iter().map(Game::search_key).collect();
        let candidates = HashSet::new();
        let summary = LibrarySummary::compute(&data, &candidates);

        let alpha = compute_filtered_indices(
            &data,
            &FilterCriteria {
                search_keys: &search,
                candidate_games: &candidates,
                query: "",
                preset: Preset::All,
                filters: &LibraryFilters::default(),
                sort_by: SortBy::Title,
                sort_ascending: true,
                hide_lower_priority_duplicates: false,
            },
        );
        assert_eq!(alpha.indices, vec![1, 2, 0]);

        let recent = compute_filtered_indices(
            &data,
            &FilterCriteria {
                search_keys: &search,
                candidate_games: &candidates,
                query: "",
                preset: Preset::All,
                filters: &LibraryFilters::default(),
                sort_by: SortBy::LastPlayed,
                sort_ascending: false,
                hide_lower_priority_duplicates: false,
            },
        );
        assert_eq!(recent.indices, vec![1, 0, 2]);

        let tag_filtered = compute_filtered_indices(
            &data,
            &FilterCriteria {
                search_keys: &search,
                candidate_games: &candidates,
                query: "",
                preset: Preset::All,
                filters: &LibraryFilters {
                    tag: "RPG".into(),
                    ..Default::default()
                },
                sort_by: SortBy::Title,
                sort_ascending: true,
                hide_lower_priority_duplicates: false,
            },
        );
        assert_eq!(tag_filtered.indices, vec![0]);

        let typed = |query: &str| {
            let found = compute_filtered_indices(
                &data,
                &FilterCriteria {
                    search_keys: &search,
                    candidate_games: &candidates,
                    query,
                    preset: Preset::All,
                    filters: &LibraryFilters::default(),
                    sort_by: SortBy::Title,
                    sort_ascending: true,
                    hide_lower_priority_duplicates: false,
                },
            );
            (found.indices, found.close_only)
        };
        assert_eq!(typed("rpg zel"), (vec![0], false));
        assert_eq!(typed("baltaro"), (vec![2], true));
        assert_eq!(typed("nothing like it"), (vec![], false));

        assert_eq!(summary.preset_count(Preset::Installed), 2);
        assert_eq!(summary.preset_count(Preset::Favorites), 1);
        assert_eq!(summary.tag_count("RPG"), 1);
    }

    #[test]
    fn home_feed_leads_with_recent_games_and_collapses_for_small_libraries() {
        let old = sample_game("old", "Old", Source::Steam, true, true, Some(100));
        let new = sample_game("new", "New", Source::Steam, true, false, Some(900));
        let fresh = sample_game("fresh", "Fresh", Source::Gog, true, true, None);
        let small = sample_library(vec![old.clone(), new.clone(), fresh.clone()]);
        let feed = HomeFeed::compute(&small, vec![0, 1, 2]);
        assert_eq!(feed.shelves.len(), 1);
        assert_eq!(feed.shelves[0].games, vec![1, 0]);
        assert!(feed.shelves[0].wide);
        assert_eq!(feed.spotlight.as_deref(), Some("new"));

        let mut games = vec![old, new, fresh];
        for i in 0..20 {
            let id = format!("g{i}");
            games.push(sample_game(&id, &id, Source::Steam, false, false, None));
        }
        let all = (0..games.len()).collect();
        let feed = HomeFeed::compute(&sample_library(games), all);
        let titles: Vec<_> = feed.shelves.iter().map(|s| s.title).collect();
        assert_eq!(titles, ["Continue playing", "Ready to play", "Favorites"]);
        assert_eq!(feed.shelves.iter().filter(|s| s.wide).count(), 1);
        assert_eq!(feed.all.len(), 23);

        let empty = HomeFeed::compute(&sample_library(vec![]), vec![]);
        assert!(empty.shelves.is_empty() && empty.spotlight.is_none());
    }

    #[test]
    fn a_soundtrack_is_shown_only_among_what_is_no_game() {
        let game = sample_game("1", "Blasphemous", Source::Epic, false, false, None);
        let mut music = sample_game("2", "Blasphemous - OST", Source::Epic, false, false, None);
        let mut addition = sample_game("3", "The Bozak", Source::Epic, false, false, None);
        let kind = |kind: &str| BTreeMap::from([("content_type".to_owned(), kind.to_owned())]);
        music.records[0].identities = kind("game");
        addition.records[0].identities = kind("dlc");
        let shown = |data: &LibraryData, preset| {
            let keys: Vec<SearchKey> = data.games.iter().map(Game::search_key).collect();
            let criteria = FilterCriteria {
                search_keys: &keys,
                candidate_games: &HashSet::new(),
                query: "",
                preset,
                filters: &LibraryFilters::default(),
                sort_by: SortBy::Title,
                sort_ascending: true,
                hide_lower_priority_duplicates: true,
            };
            compute_filtered_indices(data, &criteria).indices
        };
        let mut data = sample_library(vec![game, music, addition]);
        assert_eq!(shown(&data, Preset::All), [0]);
        assert_eq!(shown(&data, Preset::Extras), [1, 2]);
        let summary = LibrarySummary::compute(&data, &HashSet::new());
        assert_eq!(summary.stats.total_games, 1);
        assert_eq!(summary.preset_count(Preset::All), 1);
        assert_eq!(summary.preset_count(Preset::Extras), 2);
        // Whoever plays it says that it is a game.
        data.games[2].last_played = Some(1);
        assert_eq!(shown(&data, Preset::All), [0, 2]);
    }

    #[test]
    fn duplicate_hiding_respects_source_priority() {
        let steam = sample_game("steam-1", "Hades", Source::Steam, true, false, None);
        let epic = sample_game("epic-1", "Hades", Source::Epic, false, false, None);
        let data = sample_library(vec![epic, steam]);
        let search: Vec<SearchKey> = data.games.iter().map(Game::search_key).collect();
        let candidates = HashSet::new();

        let res = compute_filtered_indices(
            &data,
            &FilterCriteria {
                search_keys: &search,
                candidate_games: &candidates,
                query: "",
                preset: Preset::All,
                filters: &LibraryFilters::default(),
                sort_by: SortBy::Title,
                sort_ascending: true,
                hide_lower_priority_duplicates: true,
            },
        );
        assert_eq!(res.indices, vec![1]);
        assert!(res.hidden_duplicate_ids.contains("epic-1"));
    }
}
