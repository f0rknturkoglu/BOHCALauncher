//! Finds, installs and switches the mods of a game, one job at a time, and has the game start
//! with them. Nothing is fetched before the person has seen what it will be.
use super::{Arc, Duration, JoinSet, Ordering, PathBuf, Result, Task};
use anyhow::{Context, ensure};
use bohca_connectors::{
    game_files::Pace,
    mod_files::{self, Home, Layout, shared, shared::Shared as Handed},
};
use bohca_core::{
    Game, LaunchTarget, Source,
    mods::{
        self, LoaderKind, Mod, ModGame, ModList, Plan, Shelf, can_take_mods, names, outdated,
        with_dependents, with_loader, with_needed,
    },
    t,
};
use bohca_metadata::{
    fetch::Watch,
    thunderstore::{Catalogue, Thunderstore, load_games, save_games},
};
use std::{
    path::Path,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicU8, AtomicUsize},
    },
    time::SystemTime,
};

/// How long the list of games is good for.
const LIST_LASTS: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const SHELF_LASTS: i64 = 6 * 60 * 60;

/// What the person wants to have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Want {
    Mods(Vec<String>),
    Updates,
    /// A profile that someone else shared.
    Code(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// Does what was asked for and shown.
    Install,
    /// Installs a local `.zip` mod archive picked by the user.
    InstallFile(PathBuf),
    Switch {
        names: Vec<String>,
        on: bool,
    },
    Remove(Vec<String>),
    AddProfile(String),
    UseProfile(String),
    RenameProfile(String, String),
    DeleteProfile(String),
    /// Whether the game starts with mods.
    Turn(bool),
    /// Takes everything out of the folder of the game.
    TakeBack,
    /// Leaves the profile at Thunderstore for others.
    Share,
}

#[derive(Clone, Debug)]
pub enum Ask {
    /// The page of this game is shown.
    Open(Box<Game>),
    /// Its mods are shown, so the list of all that there is will be needed.
    Browse,
    LookAgain,
    Close,
    Want(Want),
    /// Not after all.
    Drop,
    PickFile,
    Act(Act),
    Stop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Asking,
    Fetching,
    Checking,
    Placing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Work {
    pub phase: Phase,
    /// The mod that is being worked on.
    pub name: String,
    pub at: usize,
    pub all: usize,
    pub done: u64,
    pub size: u64,
}

/// What would be fetched, for the person to agree to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    pub plan: Plan,
    /// It becomes a profile of its own.
    pub handed: Option<Handed>,
}

/// What the page shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// The game in the library that is open.
    pub library: String,
    /// Its short name at Thunderstore. Empty if it has no mods.
    pub game: String,
    pub loader: LoaderKind,
    pub mods: mod_files::State,
    pub place: PathBuf,
    /// Of the list of all mods.
    pub read_at: Option<i64>,
    /// How far that list is being read.
    pub reading: Option<(usize, usize)>,
    pub work: Option<Work>,
    pub asked: Option<Asked>,
    /// The code of the shared profile.
    pub code: Option<String>,
    pub trouble: Option<String>,
}

pub enum Ended {
    Installed(usize),
    Asked(Asked),
    Shared(String),
    TakenBack { changed: usize },
    Done,
    Stopped,
}

#[derive(Default)]
struct Shared {
    phase: AtomicU8,
    pace: Pace,
    name: Mutex<String>,
    at: AtomicUsize,
    all: AtomicUsize,
}

impl Shared {
    fn phase(&self, phase: Phase) {
        self.pace.done.store(0, Ordering::Relaxed);
        self.pace.size.store(0, Ordering::Relaxed);
        self.phase.store(phase as u8, Ordering::Relaxed);
    }
    fn on(&self, name: &str, at: usize, all: usize) {
        let (_, own) = names(name);
        *self.name.lock().unwrap_or_else(PoisonError::into_inner) = own;
        self.at.store(at, Ordering::Relaxed);
        self.all.store(all, Ordering::Relaxed);
    }
    fn is_stopped(&self) -> bool {
        self.pace.cancel.load(Ordering::Relaxed)
    }
    fn work(&self) -> Work {
        Work {
            phase: match self.phase.load(Ordering::Relaxed) {
                0 => Phase::Asking,
                1 => Phase::Fetching,
                2 => Phase::Checking,
                _ => Phase::Placing,
            },
            name: (self.name.lock().unwrap_or_else(PoisonError::into_inner)).clone(),
            at: self.at.load(Ordering::Relaxed),
            all: self.all.load(Ordering::Relaxed),
            done: self.pace.done.load(Ordering::Relaxed),
            size: self.pace.size.load(Ordering::Relaxed),
        }
    }
}

impl Watch for Shared {
    fn stop(&self) -> bool {
        self.is_stopped()
    }
    fn at(&self, bytes: u64) {
        self.pace.done.store(bytes, Ordering::Relaxed);
    }
    fn checking(&self, now: bool) {
        let phase = if now {
            Phase::Checking
        } else {
            Phase::Fetching
        };
        self.phase.store(phase as u8, Ordering::Relaxed);
    }
}

/// How far the list of a game is being read. Closing the page stops it.
#[derive(Default)]
struct Reading {
    at: AtomicUsize,
    all: AtomicUsize,
    stop: std::sync::atomic::AtomicBool,
}

pub(super) struct Mods {
    folder: PathBuf,
    list: Option<Arc<ModList>>,
    asking_for_list: bool,
    /// Looked at again once there is a new list.
    opened: Option<Box<Game>>,
    state: State,
    shelf: Option<Arc<Shelf>>,
    told_shelf: bool,
    reading: Option<Arc<Reading>>,
    running: Option<(String, Arc<Shared>)>,
    /// Test windows on copies of real libraries ask nobody.
    held: bool,
    /// Such a copy also names the folders of the real games, which are left alone.
    is_smoke: bool,
}

impl Drop for Mods {
    fn drop(&mut self) {
        self.stop();
        self.stop_reading();
    }
}

fn wait_for<T>(work: impl Future<Output = Result<T>>) -> Result<T> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(work)
}

fn now() -> i64 {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs().cast_signed())
}

impl Mods {
    pub(super) fn new(root: &Path) -> Self {
        let folder = root.join("mods");
        let is_test = cfg!(debug_assertions) && std::env::var_os("BOHCA_TEST_MODS").is_some();
        let is_smoke = std::env::args().any(|arg| arg.starts_with("--smoke"));
        Self {
            list: load_games(&folder.join("games.json")).map(Arc::new),
            folder,
            asking_for_list: false,
            opened: None,
            state: State::default(),
            shelf: None,
            told_shelf: true,
            reading: None,
            running: None,
            held: !is_test && (cfg!(test) || is_smoke),
            is_smoke,
        }
    }

    fn entry(&self, game: &Game) -> Option<ModGame> {
        let can = |r: &bohca_core::CatalogRecord| r.installed && can_take_mods(r.source);
        let list = self
            .list
            .as_ref()
            .filter(|_| game.records.iter().any(can))?;
        list.game(game).cloned()
    }

    fn home(&self) -> Home {
        Home::of(&self.folder, &self.state.game)
    }

    fn file_of_shelf(&self, game: &str) -> PathBuf {
        self.folder.join(game).join("list.json")
    }

    /// Asks which games have mods, once a week.
    fn refresh_list(&mut self, tasks: &mut JoinSet<Task>) {
        let file = self.folder.join("games.json");
        let is_new = (std::fs::metadata(&file).and_then(|about| about.modified()))
            .is_ok_and(|at| at.elapsed().is_ok_and(|age| age < LIST_LASTS));
        if self.asking_for_list || self.held || is_new && self.list.is_some() {
            return;
        }
        self.asking_for_list = true;
        tasks.spawn_blocking(move || {
            let read = || -> Result<ModList> {
                let list = wait_for(Thunderstore::new()?.games())?;
                save_games(&file, &list)?;
                Ok(list)
            };
            Task::ModList(read())
        });
    }

    pub(super) fn listed(
        &mut self,
        list: Result<ModList>,
        offline: bool,
        tasks: &mut JoinSet<Task>,
    ) -> Result<()> {
        // One that failed is not asked for again until BOHCA starts anew.
        match list {
            Ok(list) => {
                self.asking_for_list = false;
                self.list = Some(Arc::new(list));
                if let Some(game) = self.opened.take() {
                    self.open(game, offline, tasks)?;
                }
            }
            Err(error) => {
                tracing::warn!(error = %format!("{error:#}"), "The list of games with mods could not be read");
            }
        }
        Ok(())
    }

    fn stop_reading(&mut self) {
        if let Some(reading) = self.reading.take() {
            reading.stop.store(true, Ordering::Relaxed);
        }
    }

    fn close(&mut self) {
        self.stop_reading();
        self.opened = None;
        self.state = State::default();
        self.shelf = None;
        self.told_shelf = true;
    }

    /// Shows the mods of this game, if it can have some.
    fn open(&mut self, game: Box<Game>, offline: bool, tasks: &mut JoinSet<Task>) -> Result<()> {
        if !offline {
            self.refresh_list(tasks);
        }
        let entry = self.entry(&game);
        let key = entry.as_ref().map(|e| e.key.clone()).unwrap_or_default();
        let loader = entry.map_or(LoaderKind::BepInEx, |e| e.loader);
        if key != self.state.game {
            self.close();
        }
        self.state.library.clone_from(&game.id);
        self.state.loader = loader;
        self.opened = Some(game);
        if !key.is_empty() {
            let is_busy = self.running.as_ref().is_some_and(|(game, _)| *game == key);
            self.state.game = key;
            let home = self.home();
            self.show(if is_busy { home.look() } else { home.load()? });
        }
        Ok(())
    }

    fn show(&mut self, mods: mod_files::State) {
        self.state.place = self.home().place(&mods.active);
        self.state.mods = mods;
    }

    fn browse(&mut self, again: bool, offline: bool, tasks: &mut JoinSet<Task>) {
        let is_old = (self.state.read_at).is_none_or(|at| now().abs_diff(at) > SHELF_LASTS as u64);
        if self.state.game.is_empty()
            || self.reading.is_some()
            || self.shelf.is_some() && !is_old && !again
        {
            return;
        }
        let may_ask = !offline && !self.held;
        let game = self.state.game.clone();
        let file = self.file_of_shelf(&game);
        let reading = Arc::new(Reading::default());
        self.reading = Some(reading.clone());
        self.state.trouble = None;
        // What was read last is shown at once, and replaced when there is something newer.
        let only_kept = self.shelf.is_none();
        tasks.spawn_blocking(move || {
            let read = || -> Result<Option<Catalogue>> {
                let kept = only_kept.then(|| Catalogue::load(&file)).flatten();
                if kept.is_some() || !may_ask {
                    return Ok(kept);
                }
                let progress = |at, all| {
                    reading.at.store(at, Ordering::Relaxed);
                    reading.all.store(all, Ordering::Relaxed);
                };
                let stop = || reading.stop.load(Ordering::Relaxed);
                wait_for(Thunderstore::new()?.refresh(&game, &file, now(), progress, stop))
            };
            let result = read().map(|found| found.map(|c| (c.read_at, Arc::new(c.shelf()))));
            Task::ModShelf { game, result }
        });
    }

    pub(super) fn shelved(
        &mut self,
        game: &str,
        result: Result<Option<(i64, Arc<Shelf>)>>,
        offline: bool,
        tasks: &mut JoinSet<Task>,
    ) {
        if game != self.state.game {
            return;
        }
        self.reading = None;
        match result {
            Ok(Some((read_at, shelf))) => {
                self.state.read_at = Some(read_at);
                self.shelf = Some(shelf);
                self.told_shelf = false;
                self.browse(false, offline || self.held, tasks);
            }
            Ok(None) if offline => self.state.trouble = Some(t!("mods.offline").into()),
            Ok(None) => {}
            Err(error) => self.trouble(&error),
        }
    }

    fn trouble(&mut self, error: &anyhow::Error) {
        tracing::warn!(error = %format!("{error:#}"), "Work on mods failed");
        self.state.trouble = Some(format!("{error:#}"));
    }

    /// `is_running` tells whether the game runs now.
    pub(super) fn ask(
        &mut self,
        ask: Ask,
        offline: bool,
        is_running: bool,
        tasks: &mut JoinSet<Task>,
    ) -> Result<Option<String>> {
        match ask {
            Ask::Open(game) => self.open(game, offline, tasks)?,
            Ask::Browse => self.browse(false, offline, tasks),
            Ask::LookAgain => {
                ensure!(!offline, t!("mods.offline"));
                self.browse(true, offline, tasks);
            }
            Ask::Close => self.close(),
            Ask::Stop => self.stop(),
            Ask::Drop => self.state.asked = None,
            Ask::PickFile => {
                ensure!(!is_running, t!("care.close_the_game_first"));
                ensure!(self.running.is_none(), t!("mods.one_at_a_time"));
                ensure!(!self.state.game.is_empty(), t!("mods.no_profile"));
                let game = self.state.game.clone();
                tasks.spawn_blocking(move || {
                    let path = rfd::FileDialog::new()
                        .set_title(t!("mods.install_from_file"))
                        .add_filter(t!("mods.mod_archive"), &["zip"])
                        .pick_file();
                    Task::ModsFile { game, path }
                });
            }
            Ask::Want(want) => {
                ensure!(!offline && !self.held, t!("mods.offline"));
                return self.want(want, tasks);
            }
            Ask::Act(act) => {
                ensure!(
                    !is_running || matches!(act, Act::Share),
                    t!("care.close_the_game_first")
                );
                let online = matches!(act, Act::Install | Act::Share);
                ensure!(!(online && (offline || self.held)), t!("mods.offline"));
                self.act(act, tasks)?;
            }
        }
        Ok(None)
    }

    pub(super) fn picked_file(
        &mut self,
        game: &str,
        path: Option<PathBuf>,
        is_running: bool,
        tasks: &mut JoinSet<Task>,
    ) -> Result<()> {
        let Some(path) = path.filter(|_| game == self.state.game) else {
            return Ok(());
        };
        ensure!(!is_running, t!("care.close_the_game_first"));
        self.act(Act::InstallFile(path), tasks)
    }

    fn want(&mut self, want: Want, tasks: &mut JoinSet<Task>) -> Result<Option<String>> {
        ensure!(self.running.is_none(), t!("mods.one_at_a_time"));
        let list = self.list.clone().context(t!("mods.list_first"))?;
        let shelf = self.shelf.clone().context(t!("mods.list_first"))?;
        let loaders = list.loaders_for(self.state.loader);
        self.state.trouble = None;
        self.state.code = None;
        let have: Vec<Mod> = (self.state.mods.profile()).map_or(Vec::new(), |p| p.mods.clone());
        let wanted = match want {
            Want::Mods(wanted) => wanted,
            Want::Updates => outdated(&shelf, &have)
                .into_iter()
                .map(|package| package.name.clone())
                .collect(),
            Want::Code(code) => {
                self.start(tasks, move |_, shared| {
                    shared.phase(Phase::Asking);
                    let text = wait_for(Thunderstore::new()?.shared(&code))?;
                    let handed = shared::read(&text)?;
                    let exact: Vec<_> = (handed.mods.iter())
                        .map(|(name, version, _)| (name.clone(), version.clone()))
                        .collect();
                    let mut plan = mods::plan_exactly(&shelf, &[], &exact);
                    mods::choose_by_need(&mut plan);
                    Ok(Ended::Asked(Asked {
                        plan: with_loader(&shelf, &loaders, &[], plan),
                        handed: Some(handed),
                    }))
                })?;
                return Ok(None);
            }
        };
        let plan = with_loader(&shelf, &loaders, &have, mods::plan(&shelf, &have, &wanted));
        if plan.get.is_empty() && plan.missing.is_empty() {
            return Ok(Some(t!("mods.all_there").into()));
        }
        self.state.asked = Some(Asked { plan, handed: None });
        Ok(None)
    }

    fn start(
        &mut self,
        tasks: &mut JoinSet<Task>,
        work: impl FnOnce(&Home, &Shared) -> Result<Ended> + Send + 'static,
    ) -> Result<()> {
        ensure!(self.running.is_none(), t!("mods.one_at_a_time"));
        ensure!(!self.state.game.is_empty(), t!("mods.no_profile"));
        self.state.trouble = None;
        let shared = Arc::new(Shared::default());
        let (game, home) = (self.state.game.clone(), self.home());
        self.running = Some((game.clone(), shared.clone()));
        tasks.spawn_blocking(move || {
            let result = match work(&home, &shared) {
                Err(_) if shared.is_stopped() => Ok(Ended::Stopped),
                result => result,
            };
            let mods = home.load();
            Task::ModsDone { game, result, mods }
        });
        Ok(())
    }

    fn act(&mut self, act: Act, tasks: &mut JoinSet<Task>) -> Result<()> {
        if matches!(act, Act::Install) {
            ensure!(self.running.is_none(), t!("mods.one_at_a_time"));
            let asked = self.state.asked.clone().context(t!("mods.no_profile"))?;
            let list = self.list.clone().context(t!("mods.list_first"))?;
            let game = (list.games.iter().find(|game| game.key == self.state.game)).cloned();
            let game = game.context(t!("mods.list_first"))?;
            self.start(tasks, move |home, shared| {
                install(home, &asked, &game, &list, shared)
            })?;
            self.state.asked = None;
            return Ok(());
        }
        if let Act::InstallFile(path) = act {
            ensure!(self.running.is_none(), t!("mods.one_at_a_time"));
            let list = self.list.clone().context(t!("mods.list_first"))?;
            let game = (list.games.iter().find(|game| game.key == self.state.game)).cloned();
            let game = game.context(t!("mods.list_first"))?;
            self.state.code = None;
            self.start(tasks, move |home, shared| {
                install_file(home, &path, &game, &list, shared)
            })?;
            return Ok(());
        }
        self.state.code = None;
        self.start(tasks, move |home, shared| {
            shared.phase(Phase::Placing);
            carry_out(home, act, shared)
        })
    }

    pub(super) fn stop(&self) {
        if let Some((_, shared)) = &self.running {
            shared.pace.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Returns what the person should be told.
    pub(super) fn done(
        &mut self,
        game: &str,
        result: Result<Ended>,
        mods: Result<mod_files::State>,
    ) -> Option<String> {
        self.running = None;
        let is_open = game == self.state.game;
        if is_open {
            match mods {
                Ok(mods) => self.show(mods),
                Err(error) => self.trouble(&error),
            }
        }
        match result {
            Ok(Ended::Installed(count)) => Some(t!("mods.installed", count = count)),
            Ok(Ended::Asked(asked)) => {
                if is_open {
                    self.state.asked = Some(asked);
                }
                None
            }
            Ok(Ended::Shared(code)) => {
                if is_open {
                    self.state.code = Some(code);
                }
                None
            }
            Ok(Ended::TakenBack { changed: 0 }) => Some(t!("mods.taken_back").into()),
            Ok(Ended::TakenBack { changed }) => {
                Some(t!("mods.taken_back_but_some", count = changed))
            }
            Ok(Ended::Done | Ended::Stopped) => None,
            Err(error) if is_open => {
                self.trouble(&error);
                None
            }
            Err(error) => Some(format!("{error:#}")),
        }
    }

    /// Gets a game ready to start with its mods. Returns what its command needs for that, or
    /// nothing if it shall start as it is.
    pub(super) fn ready(&self, game: &Game, target: &LaunchTarget) -> Result<Vec<String>> {
        let is_steam = matches!(target, LaunchTarget::Steam { .. });
        if !is_steam && !matches!(target, LaunchTarget::Executable { .. }) {
            return Ok(Vec::new());
        }
        let Some(entry) = self.entry(game) else {
            return Ok(Vec::new());
        };
        let home = Home::of(&self.folder, &entry.key);
        let is_busy = self
            .running
            .as_ref()
            .is_some_and(|(key, _)| *key == entry.key);
        // Reading would get in the way of the work.
        ensure!(!is_busy, t!("mods.wait_for_the_work"));
        let mut mods = home.load()?;
        if !mods.is_modded() {
            home.take_back_active(&mut mods)?;
            return Ok(Vec::new());
        }
        let folder = match target {
            LaunchTarget::Executable { path, .. } => path.parent().map(Path::to_path_buf),
            LaunchTarget::Steam { app_id } => {
                let id = app_id.to_string();
                (game.records.iter())
                    .find(|r| r.source == Source::Steam && r.source_id == id)
                    .and_then(|r| r.installations.first().cloned())
            }
            _ => None,
        };
        home.ready(
            &mut mods,
            entry.loader,
            &folder.context(t!("mods.no_program"))?,
        )
    }

    /// Takes what is beside the game out of it, before its folder is changed. The next start with
    /// mods puts it there again.
    pub(super) fn leave(&mut self, game: &Game) -> Result<()> {
        let Some(entry) = self.entry(game) else {
            return Ok(());
        };
        let home = Home::of(&self.folder, &entry.key);
        let is_busy = self
            .running
            .as_ref()
            .is_some_and(|(key, _)| *key == entry.key);
        ensure!(!is_busy, t!("mods.wait_for_the_work"));
        let mut mods = home.load()?;
        if mods.is_in_game() {
            home.take_back(&mut mods)?;
            if self.state.game == entry.key {
                self.show(mods);
            }
        }
        Ok(())
    }

    /// Takes out what would also load when the game is started from its store. Called when the
    /// game has closed; the next start with mods puts it there again.
    pub(super) fn played(&mut self, game: &Game) -> Result<()> {
        let Some(entry) = self.entry(game).filter(|_| !self.is_smoke) else {
            return Ok(());
        };
        let home = Home::of(&self.folder, &entry.key);
        let is_busy = self
            .running
            .as_ref()
            .is_some_and(|(key, _)| *key == entry.key);
        ensure!(!is_busy, t!("mods.wait_for_the_work"));
        let mut mods = home.load()?;
        home.take_back_active(&mut mods)?;
        if self.state.game == entry.key {
            self.show(mods);
        }
        Ok(())
    }

    /// The same for all games, if BOHCA was closed before they were. No game may run.
    pub(super) fn tidy(&self) {
        if self.is_smoke {
            return;
        }
        for folder in std::fs::read_dir(&self.folder)
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = folder.file_name();
            let Some(name) = name.to_str().filter(|_| folder.path().is_dir()) else {
                continue;
            };
            let home = Home::of(&self.folder, name);
            let tidied = home
                .load()
                .and_then(|mut mods| home.take_back_active(&mut mods));
            if let Err(error) = tidied {
                tracing::warn!(error = %format!("{error:#}"), "What loads mods could not be taken out of a game");
            }
        }
    }

    /// The list of all mods, once each time it is new.
    pub(super) fn new_shelf(&mut self) -> Option<(Arc<Shelf>, Arc<ModList>)> {
        let is_new = !std::mem::replace(&mut self.told_shelf, true);
        is_new.then(|| self.shelf.clone().zip(self.list.clone()))?
    }

    /// What to show, if that changed since it was last asked.
    pub(super) fn news(&mut self, told: &mut State) -> Option<State> {
        self.state.work = (self.running.as_ref())
            .filter(|(game, _)| *game == self.state.game)
            .map(|(_, shared)| shared.work());
        self.state.reading = (self.reading.as_ref()).map(|reading| {
            (
                reading.at.load(Ordering::Relaxed),
                reading.all.load(Ordering::Relaxed),
            )
        });
        (self.state != *told).then(|| {
            told.clone_from(&self.state);
            told.clone()
        })
    }
}

fn install(
    home: &Home,
    asked: &Asked,
    game: &ModGame,
    list: &ModList,
    shared: &Shared,
) -> Result<Ended> {
    let store = Thunderstore::new()?;
    let folder = home.downloads();
    let all = asked.plan.get.len();
    let mut files = Vec::new();
    // Everything is there before anything changes.
    for (at, get) in asked.plan.get.iter().enumerate() {
        shared.on(&get.name, at + 1, all);
        shared.phase(Phase::Fetching);
        shared.pace.size.store(get.size, Ordering::Relaxed);
        let Some(file) = wait_for(store.fetch(get, &folder, shared))? else {
            return Ok(Ended::Stopped);
        };
        files.push(file);
    }
    let mut mods = home.load()?;
    let is_first = mods.profiles.iter().all(|profile| profile.mods.is_empty());
    let profile = match &asked.handed {
        Some(handed) => {
            let name = Some(handed.name.trim()).filter(|name| !name.is_empty());
            let id = home.add_profile(&mut mods, name.unwrap_or(t!("mods.from_a_friend")))?;
            home.put_settings(&id, &handed.settings)?;
            id
        }
        None => match mods.profile() {
            Some(profile) => profile.id.clone(),
            None => home.add_profile(&mut mods, t!("mods.first_profile"))?,
        },
    };
    if is_first {
        home.turn(&mut mods, true)?;
    }
    let loaders = list.loaders_for(game.loader);
    let layout = Layout {
        rules: &game.rules,
        loaders: &loaders,
    };
    for (at, (get, file)) in asked.plan.get.iter().zip(&files).enumerate() {
        shared.on(&get.name, at + 1, all);
        shared.phase(Phase::Placing);
        home.put(&mut mods, &profile, get, file, &layout, &shared.pace)?;
    }
    let current = |mods: &mod_files::State| -> Vec<Mod> {
        (mods.profiles.iter().find(|p| p.id == profile)).map_or(Vec::new(), |p| p.mods.clone())
    };
    let there = current(&mods);
    if let Some(handed) = &asked.handed {
        let off: Vec<_> = (handed.mods.iter())
            .filter(|(.., on)| !on)
            .map(|(name, ..)| name.clone())
            .collect();
        if !off.is_empty() {
            home.switch(&mut mods, &profile, &off, false)?;
        }
    } else {
        // A mod that was just chosen must not stand there without what it needs.
        let chosen = (asked.plan.get.iter())
            .filter(|get| get.chosen && there.iter().any(|m| m.name == get.name && m.on));
        let needed: Vec<_> = chosen
            .flat_map(|get| with_needed(&there, &get.name))
            .filter(|name| there.iter().any(|m| m.name == *name && !m.on))
            .collect();
        if !needed.is_empty() {
            home.switch(&mut mods, &profile, &needed, true)?;
        }
    }
    let _ = std::fs::remove_dir_all(folder);
    Ok(Ended::Installed(all))
}

fn install_file(
    home: &Home,
    archive: &Path,
    game: &ModGame,
    list: &ModList,
    shared: &Shared,
) -> Result<Ended> {
    let mut mods = home.load()?;
    let is_first = mods.profiles.iter().all(|profile| profile.mods.is_empty());
    let profile = match mods.profile() {
        Some(profile) => profile.id.clone(),
        None => home.add_profile(&mut mods, t!("mods.first_profile"))?,
    };
    if is_first {
        home.turn(&mut mods, true)?;
    }
    let loaders = list.loaders_for(game.loader);
    let layout = Layout {
        rules: &game.rules,
        loaders: &loaders,
    };
    let name = archive
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Mod");
    shared.on(name, 1, 1);
    shared.phase(Phase::Placing);
    home.put_local_zip(&mut mods, &profile, archive, &layout, &shared.pace)?;
    Ok(Ended::Installed(1))
}

fn carry_out(home: &Home, act: Act, shared: &Shared) -> Result<Ended> {
    let mut mods = home.load()?;
    let active = mods.active.clone();
    match act {
        Act::Install | Act::InstallFile(_) => {}
        Act::Switch { names, on } => {
            let there = mods.profile().map_or(Vec::new(), |p| p.mods.clone());
            let with = if on { with_needed } else { with_dependents };
            let all: Vec<_> = (names.iter()).flat_map(|name| with(&there, name)).collect();
            home.switch(&mut mods, &active, &all, on)?;
        }
        Act::Remove(names) => home.remove(&mut mods, &active, &names)?,
        Act::AddProfile(name) => {
            home.add_profile(&mut mods, &name)?;
        }
        Act::UseProfile(id) => home.use_profile(&mut mods, &id)?,
        Act::RenameProfile(id, name) => home.rename_profile(&mut mods, &id, &name)?,
        Act::DeleteProfile(id) => home.delete_profile(&mut mods, &id)?,
        Act::Turn(on) => home.turn(&mut mods, on)?,
        Act::TakeBack => {
            let changed = home.take_back(&mut mods)?;
            home.turn(&mut mods, false)?;
            return Ok(Ended::TakenBack { changed });
        }
        Act::Share => {
            shared.phase(Phase::Asking);
            let profile = mods.profile().context(t!("mods.no_profile"))?;
            let text = home.pack_profile(profile)?;
            return Ok(Ended::Shared(wait_for(Thunderstore::new()?.share(text))?));
        }
    }
    if !mods.is_modded() {
        let changed = home.take_back_active(&mut mods)?;
        if changed > 0 {
            return Ok(Ended::TakenBack { changed });
        }
    }
    Ok(Ended::Done)
}
