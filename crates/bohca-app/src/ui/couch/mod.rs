//! Couch mode: the library on the whole screen, for a controller and a chair further away.
//! Everything a controller can do here, the keyboard and the mouse can do too.
mod keyboard;
mod motion;
mod view;

use super::{
    BohcaApp, Surface,
    details::{install_supported, open_store_action},
    state::{FilterCriteria, LibraryFilters, SortBy, compute_filtered_indices, game_playtime},
};
use crate::worker::{
    Command,
    downloads::{Act, installs_from},
};
use bohca_core::{ArtworkKind, Game, Preset, Source, downloads::State, i18n, t};
use bohca_platform_windows::{
    GamepadAction, NavDirection, PadFamily,
    couch::{Around, Console, Cue, Power, Reply, Request, Volume, local_time, saves_power},
};
use gpui::{
    AppContext, Context, FocusHandle, Focusable, KeyDownEvent, KeyUpEvent, RenderImage, Task,
    Window,
};
use keyboard::{Key, Place};
use motion::Glide;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

/// Restarting and turning off need the button held this long.
const HOLD: Duration = Duration::from_millis(1300);
/// Artwork of games that are only passed by is not loaded.
const SETTLE: Duration = Duration::from_millis(170);
/// Trailers start only after resting on a game for a moment.
const TRAILER_SETTLE: Duration = Duration::from_millis(1200);
/// A moving cover is drawn at most about thirty times a second.
const SHORTEST_FRAME: Duration = Duration::from_millis(33);
const LAUNCH_SCREEN: Duration = Duration::from_secs(20);
const RECENT: usize = 40;
/// Covers per row of the search results.
const FOUND_COLUMNS: usize = 4;
const MOST_FOUND: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Section {
    Recent,
    Installed,
    Favorites,
    All,
}

impl Section {
    const ORDER: [Self; 4] = [Self::Recent, Self::Installed, Self::Favorites, Self::All];

    fn label(self) -> &'static str {
        match self {
            Self::Recent => t!("couch.continue"),
            Self::Installed => t!("common.installed"),
            Self::Favorites => t!("common.favorites"),
            Self::All => t!("couch.all_games"),
        }
    }

    /// The games of this section, from the whole library in the order of its titles.
    fn pick(self, all: &[usize], games: &[Game]) -> Vec<usize> {
        let keep = |wanted: &dyn Fn(&Game) -> bool| -> Vec<usize> {
            (all.iter().copied())
                .filter(|&i| games.get(i).is_some_and(wanted))
                .collect()
        };
        match self {
            Self::Recent => {
                let mut played = keep(&|g| g.last_played.is_some() || game_playtime(g) > 0);
                played.sort_by_key(|&i| {
                    let game = &games[i];
                    std::cmp::Reverse((game.last_played.unwrap_or(0), game_playtime(game)))
                });
                played.truncate(RECENT);
                played
            }
            Self::Installed => keep(&Game::installed),
            Self::Favorites => keep(&|g| g.favorite),
            Self::All => all.to_vec(),
        }
    }
}

/// What the person holds, and so which buttons the hints show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hands {
    Keys,
    Pad(PadFamily),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Screen {
    Browse,
    Search,
    Game(GameScreen),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct GameScreen {
    id: String,
    /// In the row of screenshots, not on the buttons.
    on_shots: bool,
    button: usize,
    shot: usize,
    /// The screenshot fills the screen.
    viewing: bool,
    from_search: bool,
}

#[derive(Default)]
struct SearchScreen {
    text: String,
    key: Place,
    found: Vec<usize>,
    /// On the results, not on the keyboard.
    on_found: bool,
    at: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum GameButton {
    Close,
    Pause,
    Play,
    Install { source: Source, source_id: String },
    OpenStore(Source),
    Favorite,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MenuItem {
    Volume,
    Sounds,
    Trailers,
    Music,
    Sleep,
    Restart,
    ShutDown,
    Leave,
    Quit,
}

impl MenuItem {
    const ORDER: [Self; 9] = [
        Self::Volume,
        Self::Sounds,
        Self::Trailers,
        Self::Music,
        Self::Sleep,
        Self::Restart,
        Self::ShutDown,
        Self::Leave,
        Self::Quit,
    ];

    /// What has to be held to happen.
    fn held(self) -> Option<Power> {
        match self {
            Self::Restart => Some(Power::Restart),
            Self::ShutDown => Some(Power::ShutDown),
            _ => None,
        }
    }
}

/// A cover that moves. Each frame is an image of its own, so that the screen is drawn again
/// only when the next one is due, not with every refresh of the display.
struct Moving {
    id: String,
    frames: Vec<(Arc<RenderImage>, Duration)>,
    at: usize,
    next: Option<Task<()>>,
}

/// The picture behind everything: the one that fades in and the one below it.
#[derive(Default)]
struct Art {
    shown: Option<String>,
    before: Option<String>,
    wanted: Option<(String, Instant)>,
}

pub(super) struct Couch {
    focus: FocusHandle,
    screen: Screen,
    section: Section,
    /// The names of the sections have the choice, not the games.
    on_tabs: bool,
    games: [Vec<usize>; 4],
    /// The ids of the library these games are counted in.
    known: Vec<String>,
    at: [usize; 4],
    /// Columns of the grid and covers that fit, as last drawn.
    columns: usize,
    fitting: usize,
    first: usize,
    scroll: Glide,
    ring: Glide,
    search: SearchScreen,
    menu: Option<usize>,
    hold: Option<(Power, Instant)>,
    art: Art,
    /// The cover of the chosen game, when it moves.
    moving: Option<Moving>,
    moving_asked: Option<String>,
    /// Ends the reading of a cover that is not chosen any more.
    moving_wanted: Arc<AtomicBool>,
    trailer_settled: Option<(String, Instant)>,
    trailer_game: Option<String>,
    music_player: Option<bohca_platform_windows::music::MusicPlayer>,
    music_game: Option<String>,
    pub(super) hands: Hands,
    launching: Option<(String, Instant)>,
    /// Games that were started from here. When one closes, BOHCA comes to the front.
    started: Vec<String>,
    console: Option<Console>,
    replies: mpsc::Receiver<Reply>,
    volume: Option<Volume>,
    time: (u16, u16),
    saves_power: bool,
    around: Around,
    made_fullscreen: bool,
    _clock: Task<()>,
}

impl Couch {
    fn list(&self) -> &[usize] {
        &self.games[self.section as usize]
    }

    fn position(&self) -> usize {
        self.at[self.section as usize]
    }

    fn tabs(&self) -> impl Iterator<Item = Section> + '_ {
        (Section::ORDER.into_iter())
            .filter(|&s| s == Section::All || !self.games[s as usize].is_empty())
    }

    fn first_tab(&self) -> Section {
        self.tabs().next().unwrap_or(Section::All)
    }

    /// Shows another section where it was left.
    fn show(&mut self, section: Section) {
        self.section = section;
        self.settle();
    }

    /// Puts the covers where they belong without a movement.
    fn settle(&mut self) {
        let at = self.position();
        self.first = usize::MAX;
        self.ring.jump(at as f32);
    }
}

/// Moves by one in a line or a grid; nothing at the edge.
fn step(at: usize, count: usize, columns: usize, way: NavDirection) -> Option<usize> {
    let columns = columns.max(1);
    match way {
        NavDirection::Left => (!at.is_multiple_of(columns)).then(|| at - 1),
        NavDirection::Right => (at % columns + 1 < columns && at + 1 < count).then(|| at + 1),
        NavDirection::Up => at.checked_sub(columns),
        // The last row may be shorter than this one.
        NavDirection::Down => (at / columns < count.saturating_sub(1) / columns)
            .then(|| (at + columns).min(count - 1)),
    }
}

/// The next or previous first letter in a list that is sorted by title.
fn jump_letter(titles: &[&str], at: usize, forward: bool) -> usize {
    let letter = |i: usize| -> Option<char> {
        let first = titles.get(i)?.chars().find(|c| c.is_alphanumeric())?;
        // All that begin with a digit belong together.
        if first.is_numeric() {
            Some('0')
        } else {
            first.to_lowercase().next()
        }
    };
    let here = letter(at);
    if forward {
        (at + 1..titles.len())
            .find(|&i| letter(i) != here)
            .unwrap_or(titles.len().saturating_sub(1))
    } else {
        // First to the beginning of this letter, then to the one before.
        let start = |from: usize| {
            let own = letter(from);
            (0..=from).rev().take_while(|&i| letter(i) == own).last()
        };
        match start(at) {
            Some(begin) if begin < at => begin,
            Some(begin) if begin > 0 => start(begin - 1).unwrap_or(0),
            _ => 0,
        }
    }
}

impl BohcaApp {
    pub(super) fn toggle_couch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.couch.is_some() {
            self.leave_couch(window, cx);
        } else {
            self.enter_couch(window, cx);
        }
    }

    fn enter_couch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_notes(cx);
        self.stop_inline_video(Some(window));
        self.palette = None;
        self.context_menu = None;
        let (sender, replies) = mpsc::channel();
        let wakeup = self.wakeup.clone();
        let console = Console::open(move |reply| {
            let _ = sender.send(reply);
            wakeup.notify_one();
        })
        .inspect_err(|error| tracing::warn!(%error, "No volume and no sounds"))
        .ok();
        if let Some(console) = &console {
            console.ask(Request::ReadVolume);
            console.ask(Request::ReadAround);
        }
        // Test windows keep their size.
        let made_fullscreen = !self.smoke.enabled && !window.is_fullscreen();
        if made_fullscreen {
            window.toggle_fullscreen();
        }
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let clock = cx.spawn(async move |this, cx| {
            loop {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default();
                let rest = 60_100 - (now.as_millis() % 60_000) as u64;
                cx.background_executor()
                    .timer(Duration::from_millis(rest))
                    .await;
                let alive = this.update(cx, |app, cx| {
                    if let Some(couch) = &mut app.couch {
                        couch.time = local_time();
                        couch.saves_power = saves_power();
                        if let Some(console) = &couch.console {
                            console.ask(Request::ReadAround);
                        }
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        });
        self.couch = Some(Couch {
            focus,
            screen: Screen::Browse,
            section: Section::All,
            on_tabs: false,
            games: Default::default(),
            known: Vec::new(),
            at: [0; 4],
            columns: 1,
            fitting: 1,
            first: 0,
            scroll: Glide::default(),
            ring: Glide::default(),
            search: SearchScreen::default(),
            menu: None,
            hold: None,
            art: Art::default(),
            moving: None,
            moving_asked: None,
            moving_wanted: Arc::default(),
            trailer_settled: None,
            trailer_game: None,
            music_player: None,
            music_game: None,
            hands: if self.gamepad_active {
                Hands::Pad(self.pad_family)
            } else {
                Hands::Keys
            },
            launching: None,
            started: Vec::new(),
            console,
            replies,
            volume: None,
            time: local_time(),
            saves_power: saves_power(),
            around: Around::default(),
            made_fullscreen,
            _clock: clock,
        });
        self.refresh_couch();
        if let Some(couch) = &mut self.couch {
            let first = couch.first_tab();
            couch.show(first);
        }
        cx.notify();
    }

    fn leave_couch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut couch) = self.couch.take() else {
            return;
        };
        couch.music_player = None;
        couch.moving_wanted.store(false, Ordering::Relaxed);
        for (image, _) in couch.moving.into_iter().flat_map(|m| m.frames) {
            self.images.retire(image);
        }
        self.stop_inline_video(Some(window));
        if couch.made_fullscreen && window.is_fullscreen() {
            window.toggle_fullscreen();
        }
        let home = self.focus_handle(cx);
        window.focus(&home, cx);
        self.images.drop_prefix("detail-media-", Some(window));
        // The page behind belongs to the game that was open before.
        if self.surface == Surface::GameDetails {
            self.close_game_details(cx);
        }
        cx.notify();
    }

    /// Reads the sections again. The chosen games stay chosen.
    pub(super) fn refresh_couch(&mut self) {
        let Some(mut couch) = self.couch.take() else {
            return;
        };
        let all = self.couch_search("");
        for section in Section::ORDER {
            let place = section as usize;
            let chosen = (couch.games[place].get(couch.at[place]))
                .and_then(|&i| couch.known.get(i))
                .cloned();
            let games = section.pick(&all, &self.data.games);
            couch.at[place] = chosen
                .and_then(|id| games.iter().position(|&i| self.data.games[i].id == id))
                .unwrap_or(couch.at[place])
                .min(games.len().saturating_sub(1));
            couch.games[place] = games;
        }
        couch.known = self.data.games.iter().map(|g| g.id.clone()).collect();
        couch.search.found = self.found_games(&couch.search.text);
        couch.search.at = (couch.search.at).min(couch.search.found.len().saturating_sub(1));
        couch.search.on_found &= !couch.search.found.is_empty();
        if couch.list().is_empty() {
            couch.section = couch.first_tab();
        }
        if let Screen::Game(screen) = &couch.screen
            && !couch.known.contains(&screen.id)
        {
            couch.screen = Screen::Browse;
        }
        couch.settle();
        self.couch = Some(couch);
    }

    fn couch_search(&self, query: &str) -> Vec<usize> {
        compute_filtered_indices(
            &self.data,
            &FilterCriteria {
                search_keys: &self.search_keys,
                candidate_games: &self.candidate_games,
                query,
                preset: Preset::All,
                filters: &LibraryFilters::default(),
                sort_by: SortBy::Title,
                sort_ascending: true,
                hide_lower_priority_duplicates: self.settings.hide_lower_priority_duplicates,
            },
        )
        .indices
    }

    fn found_games(&self, text: &str) -> Vec<usize> {
        if text.trim().is_empty() {
            return Vec::new();
        }
        let mut found = self.couch_search(text);
        found.truncate(MOST_FOUND);
        found
    }

    fn couch_cue(&self, cue: Cue) {
        // Test windows are silent.
        if self.settings.couch_sounds
            && !self.smoke.enabled
            && let Some(console) = self.couch.as_ref().and_then(|c| c.console.as_ref())
        {
            console.ask(Request::Play(cue));
        }
    }

    pub(super) fn couch_replies(&mut self) {
        let Some(couch) = &mut self.couch else {
            return;
        };
        while let Ok(reply) = couch.replies.try_recv() {
            match reply {
                Reply::Volume(volume) => couch.volume = volume,
                Reply::Around(around) => couch.around = around,
                Reply::Programs(_) | Reply::Song(_) => {}
                Reply::Failed(error) => self.error = Some(error),
            }
        }
    }

    /// The worker told which games run now.
    pub(super) fn on_playing(&mut self, playing: Vec<String>, cx: &mut Context<Self>) {
        if let Some(couch) = &mut self.couch {
            let ended =
                (couch.started.iter()).any(|id| self.playing.contains(id) && !playing.contains(id));
            if ended {
                couch.started.retain(|id| playing.contains(id));
                couch.launching = None;
                // Some launchers leave a window of their own in front, which a controller
                // cannot close.
                if couch.started.is_empty() && !self.smoke.enabled {
                    bohca_platform_windows::bring_to_front(self.native_window);
                }
            }
        }
        self.playing = playing;
        self.closing.retain(|id, _| self.playing.contains(id));
        self.paused.retain(|id| self.playing.contains(id));
        if (self.after_game.as_ref())
            .is_some_and(|after| self.playing.iter().any(|g| after.is_of(g)))
        {
            self.after_game = None;
        }
        self.tell_what_was_held(cx);
        self.sync_overlay_hotkey();
        self.close_overlay_if_ended(cx);
    }

    /// The game whose picture and facts are on the screen.
    fn couch_game(&self) -> Option<String> {
        let couch = self.couch.as_ref()?;
        let index = match &couch.screen {
            Screen::Game(screen) => return Some(screen.id.clone()),
            Screen::Browse => couch.list().get(couch.position()),
            Screen::Search => (couch.search.found).get(couch.search.at),
        };
        index
            .and_then(|&i| self.data.games.get(i))
            .map(|g| g.id.clone())
    }

    fn couch_buttons(&self, game: &Game) -> Vec<GameButton> {
        let mut buttons = Vec::new();
        if self.playing.contains(&game.id) {
            buttons.push(GameButton::Close);
            buttons.push(GameButton::Pause);
        } else if self.preferred_ready(game) {
            buttons.push(GameButton::Play);
        } else if !game.installed() {
            if let Some(record) = game.records.iter().find(|r| install_supported(r)) {
                buttons.push(GameButton::Install {
                    source: record.source,
                    source_id: record.source_id.clone(),
                });
            } else if let Some(record) =
                game.records.iter().find(|r| open_store_action(r).is_some())
            {
                buttons.push(GameButton::OpenStore(record.source));
            }
        }
        buttons.push(GameButton::Favorite);
        buttons
    }

    fn open_couch_game(&mut self, id: String, cx: &mut Context<Self>) {
        self.select_game(id.clone());
        if let Some(game) = self.data.games.iter().find(|g| g.id == id).cloned() {
            self.request_game_media(&game);
        }
        if let Some(couch) = &mut self.couch {
            couch.screen = Screen::Game(GameScreen {
                id,
                on_shots: false,
                button: 0,
                shot: 0,
                viewing: false,
                from_search: couch.screen == Screen::Search,
            });
        }
        self.couch_cue(Cue::Select);
        cx.notify();
    }

    /// One step of a controller, or of a key that means the same.
    pub(super) fn couch_input(
        &mut self,
        action: GamepadAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.notify();
        let Some(couch) = &mut self.couch else {
            return;
        };
        let held = couch.hold.take().is_some();
        if action == GamepadAction::Selected {
            return;
        }
        if held {
            // Anything else only means that it should not happen.
            return;
        }
        if action == GamepadAction::View {
            self.leave_couch(window, cx);
            return;
        }
        if couch.launching.take().is_some() {
            return;
        }
        if self.error.take().is_some() && action == GamepadAction::Back {
            return;
        }
        if action == GamepadAction::Menu {
            self.toggle_couch_menu();
            return;
        }
        if let Some(at) = self.couch.as_ref().and_then(|c| c.menu) {
            self.couch_menu_input(at, action, window, cx);
            return;
        }
        match self.couch.as_ref().map(|c| c.screen.clone()) {
            Some(Screen::Browse) => self.couch_browse(action, cx),
            Some(Screen::Search) => self.couch_type(action, cx),
            Some(Screen::Game(screen)) => self.couch_page(screen, action, cx),
            None => {}
        }
    }

    fn toggle_couch_menu(&mut self) {
        let Some(couch) = &mut self.couch else {
            return;
        };
        let opens = couch.menu.is_none();
        couch.menu = opens.then_some(0);
        if opens && let Some(console) = &couch.console {
            // It may have been changed elsewhere.
            console.ask(Request::ReadVolume);
        }
        self.couch_cue(if opens { Cue::Select } else { Cue::Back });
    }

    fn couch_browse(&mut self, action: GamepadAction, cx: &mut Context<Self>) {
        let Some(couch) = &mut self.couch else {
            return;
        };
        let count = couch.list().len();
        let at = couch.position();
        let grid = couch.section == Section::All;
        let turn = |couch: &Couch, forward: bool| {
            let tabs: Vec<_> = couch.tabs().collect();
            let here = tabs.iter().position(|&s| s == couch.section)?;
            let next = if forward {
                here + 1
            } else {
                here.checked_sub(1)?
            };
            tabs.get(next).copied()
        };
        let moved = match action {
            GamepadAction::Back | GamepadAction::Menu => {
                self.toggle_couch_menu();
                return;
            }
            GamepadAction::Search => {
                couch.screen = Screen::Search;
                self.couch_cue(Cue::Select);
                return;
            }
            GamepadAction::PrevTab | GamepadAction::NextTab => {
                let next = turn(couch, action == GamepadAction::NextTab);
                next.map(|section| couch.show(section))
            }
            GamepadAction::Navigate(way) if couch.on_tabs => match way {
                NavDirection::Left | NavDirection::Right => {
                    let next = turn(couch, way == NavDirection::Right);
                    next.map(|section| couch.show(section))
                }
                NavDirection::Down if count > 0 => {
                    couch.on_tabs = false;
                    Some(())
                }
                _ => None,
            },
            GamepadAction::Navigate(way) => {
                let columns = if grid { couch.columns } else { count };
                match step(at, count, columns, way) {
                    Some(next) => {
                        couch.at[couch.section as usize] = next;
                        Some(())
                    }
                    None if way == NavDirection::Up => {
                        couch.on_tabs = true;
                        Some(())
                    }
                    None => None,
                }
            }
            GamepadAction::PrevPage | GamepadAction::NextPage if !couch.on_tabs && count > 0 => {
                let forward = action == GamepadAction::NextPage;
                let next = if grid {
                    let titles: Vec<_> = (couch.list().iter())
                        .map(|&i| self.data.games.get(i).map_or("", |g| g.title.as_str()))
                        .collect();
                    jump_letter(&titles, at, forward)
                } else if forward {
                    (at + 5).min(count - 1)
                } else {
                    at.saturating_sub(5)
                };
                couch.at[couch.section as usize] = next;
                (next != at).then_some(())
            }
            GamepadAction::Select if self.data.games.is_empty() => {
                self.sync_all_stores(cx);
                self.couch_cue(Cue::Select);
                return;
            }
            GamepadAction::Select if couch.on_tabs => {
                couch.on_tabs = false;
                Some(())
            }
            GamepadAction::Select => {
                if let Some(id) = self.couch_game() {
                    self.open_couch_game(id, cx);
                }
                return;
            }
            GamepadAction::ToggleFav if !couch.on_tabs => {
                self.couch_favorite(cx);
                return;
            }
            _ => return,
        };
        self.couch_cue(if moved.is_some() {
            Cue::Move
        } else {
            Cue::Edge
        });
    }

    fn couch_favorite(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.couch_game()
            && let Some(game) = self.data.games.iter().find(|g| g.id == id)
        {
            let favorite = game.favorite;
            self.toggle_favorite(&id, favorite, cx);
            self.couch_cue(Cue::Select);
        }
    }

    /// The text of the search changed.
    fn couch_typed(&mut self) {
        let Some(text) = self.couch.as_ref().map(|c| c.search.text.clone()) else {
            return;
        };
        let found = self.found_games(&text);
        if let Some(couch) = &mut self.couch {
            couch.search.found = found;
            couch.search.at = 0;
            couch.search.on_found = false;
        }
    }

    fn press_key(&mut self, key: Key) {
        if let Some(couch) = &mut self.couch {
            key.press(&mut couch.search.text);
            self.couch_typed();
            self.couch_cue(Cue::Move);
        }
    }

    fn couch_type(&mut self, action: GamepadAction, cx: &mut Context<Self>) {
        let Some(couch) = &mut self.couch else {
            return;
        };
        let rows = keyboard::rows(i18n::language());
        let search = &mut couch.search;
        let moved = match action {
            GamepadAction::Back => {
                couch.screen = Screen::Browse;
                self.couch_cue(Cue::Back);
                return;
            }
            GamepadAction::ToggleFav => return self.press_key(Key::Delete),
            GamepadAction::Search => return self.press_key(Key::Space),
            GamepadAction::Select if search.on_found => {
                if let Some(id) = self.couch_game() {
                    self.open_couch_game(id, cx);
                }
                return;
            }
            GamepadAction::Select => {
                if let Some(key) = keyboard::key(&rows, search.key) {
                    self.press_key(key);
                }
                return;
            }
            // Between the keyboard and the results without crossing all the keys.
            GamepadAction::PrevTab => {
                let there = std::mem::take(&mut search.on_found);
                there.then_some(())
            }
            GamepadAction::NextTab => {
                let can = !search.on_found && !search.found.is_empty();
                search.on_found |= can;
                can.then_some(())
            }
            GamepadAction::Navigate(way) if search.on_found => {
                match step(search.at, search.found.len(), FOUND_COLUMNS, way) {
                    Some(next) => {
                        search.at = next;
                        Some(())
                    }
                    None if way == NavDirection::Left => {
                        search.on_found = false;
                        Some(())
                    }
                    None => None,
                }
            }
            GamepadAction::Navigate(way) => match keyboard::step(&rows, search.key, way) {
                Some(next) => {
                    search.key = next;
                    Some(())
                }
                None if way == NavDirection::Right && !search.found.is_empty() => {
                    search.on_found = true;
                    Some(())
                }
                None => None,
            },
            _ => return,
        };
        self.couch_cue(if moved.is_some() {
            Cue::Move
        } else {
            Cue::Edge
        });
    }

    fn couch_page(
        &mut self,
        mut screen: GameScreen,
        action: GamepadAction,
        cx: &mut Context<Self>,
    ) {
        let Some(game) = (self.data.games.iter())
            .find(|g| g.id == screen.id)
            .cloned()
        else {
            return;
        };
        let buttons = self.couch_buttons(&game);
        let shots = (self.game_media.get(&game.id)).map_or(0, |m| m.screenshots.len());
        screen.button = screen.button.min(buttons.len().saturating_sub(1));
        let before = screen.clone();
        match action {
            GamepadAction::Back if screen.viewing => screen.viewing = false,
            GamepadAction::Back => {
                let back = if screen.from_search {
                    Screen::Search
                } else {
                    Screen::Browse
                };
                if let Some(couch) = &mut self.couch {
                    couch.screen = back;
                }
                self.images.drop_prefix("detail-media-", None);
                self.couch_cue(Cue::Back);
                return;
            }
            GamepadAction::ToggleFav if !screen.viewing => return self.couch_favorite(cx),
            GamepadAction::Navigate(way) if screen.on_shots => match way {
                NavDirection::Up if !screen.viewing => screen.on_shots = false,
                NavDirection::Left | NavDirection::Right => {
                    screen.shot = step(screen.shot, shots, shots, way).unwrap_or(screen.shot);
                }
                _ => {}
            },
            GamepadAction::Navigate(NavDirection::Down) if shots > 0 => screen.on_shots = true,
            GamepadAction::Navigate(way @ (NavDirection::Left | NavDirection::Right)) => {
                let count = buttons.len();
                screen.button = step(screen.button, count, count, way).unwrap_or(screen.button);
            }
            GamepadAction::Navigate(_) => {}
            GamepadAction::Select if screen.on_shots => screen.viewing = !screen.viewing,
            GamepadAction::Select => {
                match buttons.get(screen.button) {
                    Some(GameButton::Play) => self.couch_launch(&game.id, cx),
                    Some(GameButton::Close) => self.close_running_game(&game.id, cx),
                    Some(GameButton::Pause) => self.pause_count(&game.id),
                    Some(GameButton::Install { source, source_id }) => {
                        self.couch_install(&game.id, *source, source_id.clone());
                        self.couch_cue(Cue::Select);
                    }
                    Some(GameButton::OpenStore(source)) => {
                        self.send(Command::OpenStore(*source));
                        self.couch_cue(Cue::Select);
                    }
                    Some(GameButton::Favorite) => self.couch_favorite(cx),
                    None => {}
                }
                return;
            }
            _ => return,
        }
        let cue = if screen == before {
            Cue::Edge
        } else if action == GamepadAction::Back {
            Cue::Back
        } else if screen.viewing != before.viewing {
            Cue::Select
        } else {
            Cue::Move
        };
        if let Some(couch) = &mut self.couch {
            couch.screen = Screen::Game(screen);
        }
        self.couch_cue(cue);
    }

    /// Without questions: the usual choices are made. A second press pauses, a third goes on.
    fn couch_install(&mut self, game: &str, source: Source, source_id: String) {
        let known = self.download_of(game).map(|d| (d.id.clone(), d.state));
        let command = match known {
            Some((id, State::Waiting)) => Command::DownloadAct {
                id,
                act: Act::Pause,
            },
            Some((id, _)) => Command::DownloadAct {
                id,
                act: Act::Resume,
            },
            None if installs_from(source, &source_id) => Command::Offer {
                game: game.to_owned(),
                source,
                source_id,
                take: true,
            },
            None => Command::InstallGame { source, source_id },
        };
        self.send(command);
    }

    fn couch_launch(&mut self, id: &str, cx: &mut Context<Self>) {
        self.couch_cue(Cue::Launch);
        self.stop_inline_video(None);
        if let Some(couch) = &mut self.couch {
            couch.music_player = None;
            couch.music_game = None;
            couch.trailer_game = None;
            couch.trailer_settled = None;
        }
        self.launch_game(id);
        let now = Instant::now();
        if let Some(couch) = &mut self.couch {
            couch.launching = Some((id.to_owned(), now));
            if !couch.started.iter().any(|known| known == id) {
                couch.started.push(id.to_owned());
            }
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(LAUNCH_SCREEN).await;
            let _ = this.update(cx, |app, cx| {
                if let Some(couch) = &mut app.couch
                    && couch.launching.as_ref().is_some_and(|(_, at)| *at == now)
                {
                    couch.launching = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn couch_menu_input(
        &mut self,
        at: usize,
        action: GamepadAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let last = MenuItem::ORDER.len() - 1;
        let item = MenuItem::ORDER[at.min(last)];
        let cue = match action {
            GamepadAction::Back => {
                self.toggle_couch_menu();
                return;
            }
            GamepadAction::Navigate(way @ (NavDirection::Up | NavDirection::Down)) => {
                let next = step(at, last + 1, 1, way);
                if let (Some(couch), Some(next)) = (&mut self.couch, next) {
                    couch.menu = Some(next);
                }
                if next.is_some() { Cue::Move } else { Cue::Edge }
            }
            GamepadAction::Navigate(way) if item == MenuItem::Volume => {
                self.change_volume(|v| v.stepped(way == NavDirection::Right));
                Cue::Move
            }
            GamepadAction::Select => match item {
                MenuItem::Volume => {
                    self.change_volume(|v| Volume {
                        muted: !v.muted,
                        ..v
                    });
                    Cue::Select
                }
                MenuItem::Sounds => {
                    self.settings.couch_sounds = !self.settings.couch_sounds;
                    self.send(Command::Settings(Box::new(self.settings.clone())));
                    Cue::Select
                }
                MenuItem::Trailers => {
                    self.settings.couch_trailers = !self.settings.couch_trailers;
                    if !self.settings.couch_trailers {
                        self.stop_inline_video(None);
                        if let Some(couch) = &mut self.couch {
                            couch.trailer_game = None;
                            couch.trailer_settled = None;
                        }
                    }
                    self.send(Command::Settings(Box::new(self.settings.clone())));
                    Cue::Select
                }
                MenuItem::Music => {
                    self.settings.couch_music = !self.settings.couch_music;
                    if !self.settings.couch_music
                        && let Some(couch) = &mut self.couch
                    {
                        couch.music_player = None;
                        couch.music_game = None;
                    }
                    self.send(Command::Settings(Box::new(self.settings.clone())));
                    Cue::Select
                }
                MenuItem::Sleep => {
                    self.toggle_couch_menu();
                    self.power(Power::Sleep);
                    return;
                }
                MenuItem::Restart | MenuItem::ShutDown => {
                    if let Some(power) = item.held() {
                        self.start_hold(power, cx);
                    }
                    Cue::Move
                }
                MenuItem::Leave => {
                    self.leave_couch(window, cx);
                    return;
                }
                MenuItem::Quit => {
                    self.keep_notes(cx);
                    self.tray = None;
                    cx.quit();
                    return;
                }
            },
            _ => return,
        };
        self.couch_cue(cue);
    }

    fn change_volume(&mut self, change: impl FnOnce(Volume) -> Volume) {
        let quiet = self.smoke.enabled;
        if let Some(couch) = &mut self.couch
            && let Some(volume) = &mut couch.volume
        {
            *volume = change(*volume);
            // Test windows only show it.
            if !quiet && let Some(console) = &couch.console {
                console.ask(Request::SetVolume(*volume));
            }
        }
    }

    fn start_hold(&mut self, power: Power, cx: &mut Context<Self>) {
        let since = Instant::now();
        if let Some(couch) = &mut self.couch {
            couch.hold = Some((power, since));
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HOLD).await;
            let _ = this.update(cx, |app, cx| {
                let held = (app.couch.as_mut())
                    .filter(|c| c.hold == Some((power, since)))
                    .and_then(|c| c.hold.take());
                if held.is_some() {
                    app.power(power);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn power(&mut self, power: Power) {
        if self.smoke.enabled {
            self.error = Some(t!("app.test_window_nothing_was_started_or").into());
        } else if let Some(console) = self.couch.as_ref().and_then(|c| c.console.as_ref()) {
            console.ask(Request::Power(power));
        }
    }

    pub(super) fn couch_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        let searching = self
            .couch
            .as_ref()
            .is_some_and(|c| c.screen == Screen::Search && c.menu.is_none());
        let action = match key {
            "left" => GamepadAction::Navigate(NavDirection::Left),
            "right" => GamepadAction::Navigate(NavDirection::Right),
            "up" => GamepadAction::Navigate(NavDirection::Up),
            "down" => GamepadAction::Navigate(NavDirection::Down),
            "enter" if !event.is_held => GamepadAction::Select,
            "escape" if !event.is_held => GamepadAction::Back,
            "tab" if modifiers.shift => GamepadAction::PrevTab,
            "tab" => GamepadAction::NextTab,
            "pageup" => GamepadAction::PrevPage,
            "pagedown" => GamepadAction::NextPage,
            "f2" => GamepadAction::ToggleFav,
            "f3" => GamepadAction::Search,
            "f10" | "menu" if !event.is_held => GamepadAction::Menu,
            "backspace" if searching => GamepadAction::ToggleFav,
            "space" if searching => GamepadAction::Search,
            _ => {
                let typed = (event.keystroke.key_char.as_deref())
                    .and_then(|text| text.chars().next())
                    .filter(|c| !c.is_control() && !c.is_whitespace());
                if let Some(letter) = typed
                    && !(modifiers.control && !modifiers.alt)
                    && !modifiers.platform
                {
                    self.type_letter(letter);
                    cx.stop_propagation();
                    cx.notify();
                }
                return;
            }
        };
        cx.stop_propagation();
        if let Some(couch) = &mut self.couch {
            couch.hands = Hands::Keys;
        }
        self.couch_input(action, window, cx);
    }

    /// Typing searches from everywhere but a dialog.
    fn type_letter(&mut self, letter: char) {
        let Some(couch) = &mut self.couch else {
            return;
        };
        couch.hands = Hands::Keys;
        if couch.menu.is_some() || couch.launching.is_some() {
            return;
        }
        if couch.screen != Screen::Search {
            couch.screen = Screen::Search;
            couch.search.text.clear();
        }
        self.press_key(Key::Letter(letter));
    }

    pub(super) fn couch_key_up(&mut self, event: &KeyUpEvent, cx: &mut Context<Self>) {
        if event.keystroke.key == "enter"
            && let Some(couch) = &mut self.couch
            && couch.hold.take().is_some()
        {
            cx.notify();
        }
    }

    /// Follows the choice: the picture behind, and the moving cover once it rests.
    fn follow_choice(&mut self, now: Instant, cx: &mut Context<Self>) -> bool {
        let chosen = self.couch_game();
        let Some(couch) = &mut self.couch else {
            return false;
        };
        if couch.art.shown == chosen {
            couch.art.wanted = None;
        } else if let Some(id) = &chosen {
            match &couch.art.wanted {
                Some((wanted, _)) if wanted == id => {}
                _ => couch.art.wanted = Some((id.clone(), now)),
            }
        }
        // The first picture is there at once.
        let settled = couch.art.shown.is_none()
            || (couch.art.wanted.as_ref()).is_some_and(|(_, at)| now.duration_since(*at) >= SETTLE);
        if settled && let Some((id, _)) = couch.art.wanted.take() {
            couch.art.before = couch.art.shown.replace(id);
        }
        let waiting = couch.art.wanted.is_some();
        self.follow_cover(chosen.filter(|_| !waiting), cx);
        waiting
    }

    /// Starts or stops the muted backdrop trailer and custom per-game music in couch mode.
    fn follow_media(
        &mut self,
        chosen: Option<String>,
        now: Instant,
        in_front: bool,
        window: &mut Window,
    ) {
        let quiet = self.smoke.enabled || !in_front || !self.playing.is_empty();
        let (launching, searching, menu_open, on_battery) = match &self.couch {
            Some(couch) => (
                couch.launching.is_some(),
                couch.screen == Screen::Search,
                couch.menu.is_some(),
                couch.saves_power,
            ),
            None => return,
        };

        // Per-game music
        let wanted_music = if !quiet && !launching && self.settings.couch_music {
            chosen.clone().and_then(|id| {
                let path = self.settings.game_music.get(&id)?;
                (bohca_core::is_supported_music_file(path) && path.is_file())
                    .then(|| (id, path.clone()))
            })
        } else {
            None
        };
        let wanted_music_id = wanted_music.as_ref().map(|(id, _)| id.clone());
        if let Some(couch) = &mut self.couch
            && couch.music_game != wanted_music_id
        {
            couch.music_player = None;
            couch.music_game = wanted_music_id;
            if let Some((_, path)) = wanted_music {
                match bohca_platform_windows::music::MusicPlayer::start(path) {
                    Ok(player) => couch.music_player = Some(player),
                    Err(error) => {
                        tracing::warn!(error = %format!("{error:#}"), "Could not play game music");
                    }
                }
            }
        }

        // Muted backdrop trailer
        let allow_trailer = !quiet
            && !launching
            && !searching
            && !menu_open
            && !on_battery
            && self.settings.couch_trailers
            && !self.settings.offline
            && !self.less_motion();
        let Some(id) = chosen.filter(|_| allow_trailer) else {
            if let Some(couch) = &mut self.couch {
                couch.trailer_settled = None;
                couch.trailer_game = None;
            }
            if self.inline_video.is_some() {
                self.stop_inline_video(Some(window));
            }
            return;
        };
        let ready = if let Some(couch) = &mut self.couch {
            match &couch.trailer_settled {
                Some((prev, at)) if prev == &id => now.duration_since(*at) >= TRAILER_SETTLE,
                _ => {
                    couch.trailer_settled = Some((id.clone(), now));
                    couch.trailer_game = None;
                    false
                }
            }
        } else {
            false
        };
        if !ready {
            if self.inline_video.is_some() {
                self.stop_inline_video(Some(window));
            }
            return;
        }
        if !self.game_media.contains_key(&id) {
            if let Some(game) = self.data.games.iter().find(|g| g.id == id).cloned() {
                self.request_game_media(&game);
            }
            return;
        }
        let direct_url = self.game_media.get(&id).and_then(|media| {
            media
                .trailers
                .iter()
                .find_map(|tr| tr.video_url.as_deref())
                .map(str::to_owned)
        });
        match direct_url {
            Some(url) => {
                let already = self
                    .couch
                    .as_ref()
                    .is_some_and(|c| c.trailer_game.as_deref() == Some(&id));
                if !already {
                    self.start_inline_video(&url, true);
                    if let Some(couch) = &mut self.couch {
                        couch.trailer_game = Some(id);
                    }
                }
            }
            None => {
                if let Some(couch) = &mut self.couch {
                    couch.trailer_game = None;
                }
                if self.inline_video.is_some() {
                    self.stop_inline_video(Some(window));
                }
            }
        }
    }

    fn follow_cover(&mut self, chosen: Option<String>, cx: &mut Context<Self>) {
        let wanted = self.settings.animated_covers && !self.less_motion();
        let Some(couch) = &mut self.couch else {
            return;
        };
        let chosen = chosen.filter(|_| wanted && !couch.saves_power);
        if couch.moving_asked == chosen {
            return;
        }
        couch.moving_asked = chosen.clone();
        couch.moving_wanted.store(false, Ordering::Relaxed);
        let wanted = Arc::new(AtomicBool::new(true));
        couch.moving_wanted = wanted.clone();
        for (image, _) in couch.moving.take().into_iter().flat_map(|m| m.frames) {
            self.images.retire(image);
        }
        let Some((id, path)) = chosen.and_then(|id| {
            let game = self.data.games.iter().find(|g| g.id == id)?;
            let cover = game.assets.iter().find(|a| a.kind == ArtworkKind::Grid)?;
            Some((id, cover.path.clone()))
        }) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let frames = cx
                .background_spawn(async move { moving_picture(path, &wanted) })
                .await;
            let _ = this.update(cx, |app, cx| {
                if let Some(frames) = frames
                    && let Some(couch) = &mut app.couch
                    && couch.moving_asked.as_ref() == Some(&id)
                {
                    couch.moving = Some(Moving {
                        id,
                        frames,
                        at: 0,
                        next: None,
                    });
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

impl Moving {
    /// Draws the next frame when it is due. Not called while the cover is out of sight.
    fn go_on(&mut self, cx: &mut Context<BohcaApp>) {
        let (None, Some((_, delay))) = (&self.next, self.frames.get(self.at)) else {
            return;
        };
        let due = cx.background_executor().timer((*delay).max(SHORTEST_FRAME));
        self.next = Some(cx.spawn(async move |this, cx| {
            due.await;
            let _ = this.update(cx, |app, cx| {
                if let Some(moving) = app.couch.as_mut().and_then(|c| c.moving.as_mut()) {
                    moving.at = (moving.at + 1) % moving.frames.len().max(1);
                    moving.next = None;
                    cx.notify();
                }
            });
        }));
    }
}

/// The frames of an animated cover; nothing for all others.
fn moving_picture(path: PathBuf, wanted: &AtomicBool) -> Option<Vec<(Arc<RenderImage>, Duration)>> {
    let frames = bohca_metadata::animated::frames(&path, &|| wanted.load(Ordering::Relaxed))
        .inspect_err(|error| tracing::debug!(%error, "This cover stays still"))
        .ok()??;
    let frames: Vec<_> = (frames.into_iter())
        .filter_map(|frame| {
            let pixels = crate::worker::rgba_to_bgra(frame.rgba);
            let buffer = image::RgbaImage::from_raw(frame.width, frame.height, pixels)?;
            let picture = RenderImage::new(smallvec::smallvec![image::Frame::new(buffer)]);
            Some((Arc::new(picture), frame.delay))
        })
        .collect();
    (frames.len() > 1).then_some(frames)
}

#[cfg(test)]
mod tests {
    use super::*;
    use NavDirection::{Down, Left, Right, Up};

    #[test]
    fn a_grid_is_left_only_where_it_ends() {
        // Two rows of four and one of two.
        assert_eq!(step(3, 10, 4, Right), None);
        assert_eq!(step(4, 10, 4, Left), None);
        assert_eq!(step(2, 10, 4, Up), None);
        assert_eq!(step(6, 10, 4, Up), Some(2));
        assert_eq!(step(7, 10, 4, Down), Some(9));
        assert_eq!(step(9, 10, 4, Right), None);
        assert_eq!(step(8, 10, 4, Down), None);
        assert_eq!(step(0, 0, 0, Down), None);
        assert_eq!(step(0, 0, 0, Right), None);
        // A line is one row.
        assert_eq!(step(1, 3, 3, Right), Some(2));
        assert_eq!(step(1, 3, 3, Down), None);
    }

    #[test]
    fn the_triggers_go_from_letter_to_letter() {
        let titles = ["2048", "7 Days", "Abzu", "Alba", "Braid", "Celeste"];
        assert_eq!(jump_letter(&titles, 0, true), 2);
        assert_eq!(jump_letter(&titles, 2, true), 4);
        assert_eq!(jump_letter(&titles, 5, true), 5);
        assert_eq!(jump_letter(&titles, 5, false), 4);
        assert_eq!(jump_letter(&titles, 3, false), 2);
        assert_eq!(jump_letter(&titles, 2, false), 0);
        assert_eq!(jump_letter(&titles, 0, false), 0);
        assert_eq!(jump_letter(&[], 0, true), 0);
    }

    #[test]
    fn only_restarting_and_turning_off_have_to_be_held() {
        let held: Vec<_> = (MenuItem::ORDER.into_iter())
            .filter(|item| item.held().is_some())
            .collect();
        assert_eq!(held, [MenuItem::Restart, MenuItem::ShutDown]);
    }
}
