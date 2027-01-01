//! The download queue: one game at a time, kept across restarts.
use super::{
    Arc, AtomicBool, Database, Duration, Instant, JoinSet, Ordering, Path, PathBuf, Result, Task,
    care, platform,
};
use anyhow::{Context, bail, ensure};
use bohca_connectors::itch_downloads::{self, Api, Setup};
use bohca_core::{
    AccountFailure, CatalogRecord, Settings, Source, Uuid,
    downloads::{
        self, Download, Offer, Part, Phase, Placed, Progress, Rules, State, Version, WhenDone, Why,
    },
    now, t,
};
use bohca_metadata::fetch::{End, Fetcher, Found, Lost, Watch};
use bohca_platform_windows::{
    butler::{self, Butler},
    couch::{Power, local_time},
    game_setup::Maker,
};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicU8, AtomicU64},
    },
};

/// How often the state of a running download is written down, for the list after a crash.
const SAVE_EVERY: Duration = Duration::from_secs(15);
/// Kept free for Windows and everything else.
const MARGIN: u64 = 512 * 1024 * 1024;

/// Without a connection, a download is tried this often before it needs the person.
const TRIES: u32 = 60;

const MB: u64 = 1024 * 1024;
/// "Slow for now" leaves most of any line to others, for this long.
const SLOW: u64 = MB;
const SLOW_FOR: Duration = Duration::from_secs(3600);
/// So long the person can still say no before the PC sleeps or shuts down.
const GRACE: Duration = Duration::from_secs(60);

/// What the person wants of the whole queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    Slow(bool),
    WhenDone(WhenDone),
}

/// How fast games may be fetched.
#[derive(Default)]
struct Pace {
    /// Bytes a second, or 0.
    limit: AtomicU64,
    /// When the bytes that came are paid for.
    paid: Mutex<Option<Instant>>,
}

impl Pace {
    /// How long to rest after so many bytes.
    fn rest(&self, bytes: usize, now: Instant) -> Duration {
        let limit = self.limit.load(Ordering::Relaxed);
        let mut paid = self.paid.lock().unwrap_or_else(PoisonError::into_inner);
        if limit == 0 {
            *paid = None;
            return Duration::ZERO;
        }
        // Time in which nothing came is not saved up.
        let from = paid.map_or(now, |paid| paid.max(now));
        let until = from + Duration::from_secs_f64(bytes as f64 / limit as f64);
        *paid = Some(until);
        until - now
    }
}

/// What the person chose.
#[derive(Clone, Debug)]
pub struct Order {
    pub source: Source,
    pub game: String,
    pub source_id: String,
    pub language: String,
    pub parts: Vec<Part>,
    pub library: PathBuf,
    pub quiet: bool,
    pub why: Why,
    /// Where the game is already.
    pub folder: Option<PathBuf>,
    pub version: Version,
    /// Add-ons that the person did not want.
    pub left_out: Vec<String>,
}

/// What happens with the answer of a store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Then {
    Show,
    /// Install the usual choice.
    Take,
    /// Fetch a game again that is installed.
    Fetch(Why),
    /// Only look whether there is something newer.
    Compare {
        /// Nobody asked for it.
        quietly: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Pause,
    /// Goes on, tries again, or installs what is ready.
    Resume,
    /// Before all others.
    First,
    /// Takes it off the list and deletes what was downloaded.
    Remove,
    ShowFiles,
}

/// How work on the files ended.
pub enum Ended {
    Whole { files: Vec<String>, size: u64 },
    Stopped,
}

#[derive(Default)]
struct Shared {
    phase: AtomicU8,
    done: AtomicU64,
    size: AtomicU64,
}

struct Running {
    id: String,
    /// Deleted once nothing writes there any more.
    folder: PathBuf,
    cancel: Arc<AtomicBool>,
    shared: Arc<Shared>,
    seen: (Instant, u64),
    speed: f64,
    /// What was here already does not count as speed.
    fetching: bool,
}

pub(super) struct Downloads {
    list: Vec<Download>,
    running: Option<Running>,
    /// When to try again without having been asked, and how often that happened.
    again: HashMap<String, (Instant, u32)>,
    installing: Option<(String, Arc<AtomicBool>)>,
    /// The data folder: browser profiles and tools are in it.
    root: PathBuf,
    saved: Instant,
    told: Option<Progress>,
    /// Test windows run on copies of real libraries: they must not go on with real downloads.
    held: bool,
    pace: Arc<Pace>,
    slow_until: Option<Instant>,
    /// Goes on at any hour, because the person said so.
    at_once: HashSet<String>,
    when_done: WhenDone,
    /// Something was fetched or installed since that was chosen.
    worked: bool,
    /// When the PC sleeps or shuts down.
    ends: Option<Instant>,
    told_rules: Rules,
}

impl Drop for Downloads {
    fn drop(&mut self) {
        if let Some(running) = &self.running {
            running.cancel.store(true, Ordering::Relaxed);
        }
        if let Some((_, leave)) = &self.installing {
            leave.store(true, Ordering::Relaxed);
        }
    }
}

/// Whether test servers stand in for the stores.
pub fn is_test() -> bool {
    cfg!(debug_assertions)
        && ["BOHCA_TEST_GOG", "BOHCA_TEST_ITCH"]
            .iter()
            .any(|name| std::env::var_os(name).is_some())
}

/// The stores that BOHCA installs from by itself.
pub fn installs_from(source: Source, source_id: &str) -> bool {
    match source {
        Source::Gog => true,
        // Others are folders of the itch app.
        Source::Itch => source_id.parse::<u64>().is_ok(),
        _ => false,
    }
}

#[derive(Clone, Debug)]
enum Shop {
    Gog { address: String, profile: PathBuf },
    Itch { api: String, tools: PathBuf },
}

impl Shop {
    /// The store itself, or a test server for development builds. While there is a test server
    /// for one store, the others are out of reach.
    fn of(source: Source, root: &Path) -> Result<Self> {
        let address = |real: &str, test: &str| {
            if is_test() {
                std::env::var(test).unwrap_or_else(|_| "http://127.0.0.1:9".into())
            } else {
                real.to_owned()
            }
        };
        Ok(match source {
            Source::Gog => Self::Gog {
                address: address(bohca_platform_windows::gog_files::GOG, "BOHCA_TEST_GOG"),
                profile: root.join("auth/gog"),
            },
            Source::Itch => Self::Itch {
                api: address(itch_downloads::API, "BOHCA_TEST_ITCH"),
                tools: root.join("tools"),
            },
            other => bail!(t!("downloads.not_from_there", store = other.name())),
        })
    }

    fn is_secure(&self) -> bool {
        let (Self::Gog { address, .. } | Self::Itch { api: address, .. }) = self;
        address.starts_with("https://")
    }
}

/// The key is read when it is needed and stays in memory only as long as that.
fn itch(api: &str) -> Result<Api> {
    let key = if is_test() {
        Some("test-key".to_owned())
    } else {
        platform::read_secret("itch_key")?
    };
    Api::new(api, &key.context(AccountFailure::Expired)?)
}

fn wait_for<T>(work: impl Future<Output = Result<T>>) -> Result<T> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(work)
}

/// What to do when a store does not accept the saved sign-in.
pub(super) fn sign_in_text(source: Source, again: bool) -> String {
    match source {
        Source::Itch => t!("downloads.itch_needs_a_key").into(),
        source if again => t!("downloads.sign_in_again", store = source.name()),
        source => t!("downloads.sign_in_first", store = source.name()),
    }
}

impl Downloads {
    pub(super) fn load(db: &Database, root: &Path) -> Result<Self> {
        let mut list = db.downloads()?;
        for download in &mut list {
            // Nothing asks for permission to install right after Windows has started.
            if matches!(download.state, State::Ready | State::Installing) {
                download.state = State::Ready;
                download.install = false;
            }
        }
        Ok(Self {
            list,
            running: None,
            again: HashMap::new(),
            installing: None,
            root: root.to_owned(),
            saved: Instant::now(),
            told: None,
            held: !is_test() && std::env::args().any(|arg| arg.starts_with("--smoke")),
            pace: Arc::default(),
            slow_until: None,
            at_once: HashSet::new(),
            when_done: WhenDone::default(),
            worked: false,
            ends: None,
            told_rules: Rules::default(),
        })
    }

    pub(super) fn rule(&mut self, rule: Rule) {
        match rule {
            Rule::Slow(slow) => self.slow_until = slow.then(|| Instant::now() + SLOW_FOR),
            Rule::WhenDone(when_done) => {
                self.when_done = when_done;
                (self.worked, self.ends) = (false, None);
            }
        }
    }

    /// The hour at which the queue goes on, if it has to wait for it.
    fn waits_until(&self, settings: &Settings, hour: u8) -> Option<u8> {
        let hours = settings.download_hours?;
        let waits = |d: &Download| d.state == State::Waiting && !self.at_once.contains(&d.id);
        (!downloads::is_within(hours, hour) && self.list.iter().any(waits)).then_some(hours.0)
    }

    /// What holds the queue back and what comes after it, if that changed.
    pub(super) fn rules(&mut self, settings: &Settings) -> Option<Rules> {
        let now = Instant::now();
        let rules = Rules {
            waits_until: self.waits_until(settings, local_time().0 as u8),
            slow: self.slow_until.is_some(),
            when_done: self.when_done,
            ends_in: (self.ends)
                .map(|at| at.saturating_duration_since(now).as_secs_f64().ceil() as u32),
        };
        (std::mem::replace(&mut self.told_rules, rules) != rules).then_some(rules)
    }

    /// Whether the PC shall sleep or shut down now. The queue is finished, and the minute in
    /// which the person could have said no is over.
    pub(super) fn power(&mut self, playing: bool, now: Instant) -> Option<Power> {
        let open = |d: &Download| {
            matches!(d.state, State::Waiting | State::Installing)
                || d.state == State::Ready && d.install
        };
        let busy =
            self.running.is_some() || self.installing.is_some() || self.list.iter().any(open);
        self.worked |= busy;
        if self.held || busy || playing || !self.worked || self.when_done == WhenDone::Nothing {
            self.ends = None;
            return None;
        }
        if *self.ends.get_or_insert(now + GRACE) > now {
            return None;
        }
        let power = match self.when_done {
            WhenDone::Nothing => None,
            WhenDone::Sleep => Some(Power::Sleep),
            WhenDone::ShutDown => Some(Power::ShutDown),
        };
        self.rule(Rule::WhenDone(WhenDone::Nothing));
        power
    }

    pub(super) fn list(&self) -> Vec<Download> {
        self.list.clone()
    }

    pub(super) fn save(&mut self, db: &mut Database) -> Result<()> {
        self.saved = Instant::now();
        db.save_downloads(&self.list)
    }

    /// Test windows do nothing by themselves.
    pub(super) fn is_idle(&self) -> bool {
        !self.held && self.running.is_none() && self.installing.is_none()
    }

    /// Whether an unfinished download belongs to one of these store copies.
    pub(super) fn is_open_for(&self, records: &[CatalogRecord]) -> bool {
        let same =
            |d: &Download, r: &CatalogRecord| r.source == d.source && r.source_id == d.source_id;
        (self.list.iter()).any(|d| !d.is_over() && records.iter().any(|r| same(d, r)))
    }

    /// Whether files of one of these store copies are being replaced right now.
    pub(super) fn installs_over(&self, records: &[CatalogRecord]) -> bool {
        let same =
            |d: &Download, r: &CatalogRecord| r.source == d.source && r.source_id == d.source_id;
        (self.list.iter())
            .filter(|d| d.state == State::Installing)
            .any(|d| records.iter().any(|r| same(d, r)))
    }

    /// Asks what can be installed.
    pub(super) fn ask(
        &self,
        game: String,
        source: Source,
        source_id: String,
        then: Then,
        tasks: &mut JoinSet<Task>,
    ) {
        let shop = Shop::of(source, &self.root);
        tasks.spawn_blocking(move || {
            let result = shop.and_then(|shop| match shop {
                Shop::Gog { address, profile } => {
                    let cancel = Arc::new(AtomicBool::new(false));
                    bohca_platform_windows::gog_files::details(
                        &address, profile, &source_id, cancel,
                    )
                    .and_then(|json| bohca_connectors::gog_downloads::offer(&json))
                }
                Shop::Itch { api, .. } => {
                    let api = itch(&api)?;
                    wait_for(api.offer(&source_id))
                }
            });
            Task::Offer {
                game,
                source,
                source_id,
                then,
                result,
            }
        });
    }

    pub(super) fn usual_order(
        game: String,
        source: Source,
        source_id: String,
        offer: &Offer,
        settings: &Settings,
    ) -> Result<Order> {
        let edition = offer
            .editions
            .get(offer.best(bohca_core::i18n::language()))
            .context(t!("files.no_windows_version", store = source.name()))?;
        Ok(Order {
            source,
            game,
            source_id,
            language: edition.language.clone(),
            parts: edition.parts.clone(),
            library: library(settings),
            quiet: true,
            why: Why::Install,
            folder: None,
            version: edition.version.clone(),
            left_out: Vec::new(),
        })
    }

    pub(super) fn add(&mut self, order: Order, title: String) -> Result<()> {
        ensure!(
            downloads::is_usable_library(&order.library),
            t!("downloads.choose_another_folder")
        );
        let known = |d: &Download| d.source == order.source && d.source_id == order.source_id;
        ensure!(
            !self.list.iter().any(|d| known(d) && !d.is_over()),
            t!("downloads.already_in_the_list", title = title)
        );
        self.list.retain(|d| !known(d));
        self.list.push(Download {
            id: Uuid::new_v4().to_string(),
            source: order.source,
            size: order.parts.iter().map(|part| part.about).sum(),
            source_id: order.source_id,
            game: order.game,
            title,
            language: order.language,
            library: order.library,
            parts: order.parts,
            files: Vec::new(),
            quiet: order.quiet,
            install: true,
            state: State::Waiting,
            problem: None,
            sign_in: false,
            done: 0,
            added_at: now(),
            why: order.why,
            folder: order.folder,
            version: order.version,
            left_out: order.left_out,
        });
        Ok(())
    }

    pub(super) fn act(&mut self, id: &str, act: Act) -> Result<()> {
        let Some(at) = self.list.iter().position(|d| d.id == id) else {
            return Ok(());
        };
        let installing = self.list[at].state == State::Installing;
        match act {
            Act::Pause => {
                if self.list[at].state == State::Waiting {
                    self.list[at].state = State::Paused;
                    self.stop(id);
                }
            }
            Act::Resume => {
                let download = &mut self.list[at];
                if installing || download.is_over() {
                    return Ok(());
                }
                self.again.remove(id);
                self.at_once.insert(id.to_owned());
                download.problem = None;
                download.sign_in = false;
                download.install = true;
                let folder = download.files();
                let whole = !download.files.is_empty()
                    && download
                        .files
                        .iter()
                        .all(|file| folder.join(file).is_file());
                download.state = if whole { State::Ready } else { State::Waiting };
            }
            Act::First => {
                let download = self.list.remove(at);
                self.list.insert(0, download);
                if let Some(running) = &self.running
                    && running.id != id
                {
                    // It stays in the queue and goes on later.
                    running.cancel.store(true, Ordering::Relaxed);
                }
                self.act(id, Act::Resume)?;
            }
            Act::Remove => {
                ensure!(!installing, t!("downloads.wait_for_the_installer"));
                let download = self.list.remove(at);
                // While it runs, its files are deleted as soon as it has stopped.
                // Installers that were kept on purpose stay.
                if !self.stop(id) && !download.is_over() {
                    delete(&download.files());
                }
            }
            Act::ShowFiles => {
                let download = &self.list[at];
                let folder = [
                    download.files(),
                    download.target(),
                    download.library.clone(),
                ]
                .into_iter()
                .find(|folder| folder.is_dir())
                .context(t!("downloads.the_folder_is_gone"))?;
                platform::open_folder(&folder)?;
            }
        }
        Ok(())
    }

    fn stop(&self, id: &str) -> bool {
        let running = self.running.as_ref().filter(|running| running.id == id);
        if let Some(running) = running {
            running.cancel.store(true, Ordering::Relaxed);
        }
        running.is_some()
    }

    /// Starts what is due. Returns whether the list looks different now.
    pub(super) fn turn(
        &mut self,
        settings: &Settings,
        playing: bool,
        tasks: &mut JoinSet<Task>,
    ) -> bool {
        let offline = settings.offline;
        let mut changed = false;
        if self.held {
            return false;
        }
        self.slow_until.take_if(|until| *until <= Instant::now());
        let limit = u64::from(settings.download_limit) * MB;
        let limit = match self.slow_until {
            Some(_) if limit == 0 => SLOW,
            Some(_) => limit.min(SLOW),
            None => limit,
        };
        self.pace.limit.store(limit, Ordering::Relaxed);
        self.at_once
            .retain(|id| self.list.iter().any(|d| d.id == *id && !d.is_over()));
        let closed = (settings.download_hours)
            .is_some_and(|hours| !downloads::is_within(hours, local_time().0 as u8));
        if let Some(running) = &self.running
            && (offline || closed && !self.at_once.contains(&running.id))
        {
            running.cancel.store(true, Ordering::Relaxed);
        }
        if self.running.is_none()
            && !offline
            && let Some(next) = self.list.iter_mut().find(|d| {
                let due = |(at, _): &(Instant, u32)| *at <= Instant::now();
                d.state == State::Waiting
                    && self.again.get(&d.id).is_none_or(due)
                    && (!closed || self.at_once.contains(&d.id))
            })
        {
            next.problem = None;
            let shared = Arc::new(Shared::default());
            shared.done.store(next.done, Ordering::Relaxed);
            shared.size.store(next.size, Ordering::Relaxed);
            let cancel = Arc::new(AtomicBool::new(false));
            self.running = Some(Running {
                id: next.id.clone(),
                folder: next.files(),
                cancel: cancel.clone(),
                shared: shared.clone(),
                seen: (Instant::now(), next.done),
                speed: 0.0,
                fetching: false,
            });
            let (parts, folder) = (next.parts.clone(), next.files());
            let (library, target) = (next.library.clone(), next.target());
            let receipt = care::receipt(&self.root, next.source, &next.source_id);
            let why = next.why;
            let work = Shop::of(next.source, &self.root).map(|shop| Work {
                shop,
                parts,
                folder,
                library,
                target,
                why,
                receipt,
                cancel,
                shared,
                pace: self.pace.clone(),
            });
            let id = next.id.clone();
            tasks.spawn_blocking(move || Task::Downloaded {
                id,
                result: work.and_then(|work| work.run()),
            });
            changed = true;
        }
        // An installer asks for permission and takes the focus: never during a game.
        if self.installing.is_none()
            && !playing
            && let Some(next) =
                (self.list.iter_mut()).find(|d| d.state == State::Ready && d.install)
        {
            next.state = State::Installing;
            next.problem = None;
            let leave = Arc::new(AtomicBool::new(false));
            self.installing = Some((next.id.clone(), leave.clone()));
            let (id, folder, target) = (next.id.clone(), next.files(), next.target());
            let (files, quiet) = (next.files.clone(), next.quiet);
            let setup = Setup {
                source_id: next.source_id.clone(),
                title: next.title.clone(),
                folder,
                files,
                target,
                quiet,
                page: next
                    .parts
                    .first()
                    .map(|p| p.page.clone())
                    .unwrap_or_default(),
                why: next.why,
                version: next.version.clone(),
                left_out: next.left_out.clone(),
                receipt: care::receipt(&self.root, next.source, &next.source_id),
                journal: care::update_journal(&self.root),
            };
            let shop = Shop::of(next.source, &self.root);
            tasks.spawn_blocking(move || Task::GameInstalled {
                id,
                result: shop.and_then(|shop| install(&shop, &setup, &leave)),
            });
            changed = true;
        }
        changed
    }

    /// What to show about the running download, if that changed.
    pub(super) fn progress(&mut self, db: &mut Database) -> Option<Option<Progress>> {
        let news = self.running.as_mut().map(|running| {
            let done = running.shared.done.load(Ordering::Relaxed);
            let phase = match running.shared.phase.load(Ordering::Relaxed) {
                0 => Phase::Asking,
                1 => Phase::Checking,
                2 => Phase::Fetching,
                _ => Phase::Tool,
            };
            let passed = running.seen.0.elapsed().as_secs_f64();
            if phase != Phase::Fetching || !running.fetching {
                running.fetching = phase == Phase::Fetching;
                running.seen = (Instant::now(), done);
                running.speed = 0.0;
            } else if passed >= 0.9 {
                let now = done.saturating_sub(running.seen.1) as f64 / passed;
                // Smooth enough to be read.
                running.speed = if running.speed == 0.0 {
                    now
                } else {
                    running.speed * 0.7 + now * 0.3
                };
                running.seen = (Instant::now(), done);
            }
            Progress {
                id: running.id.clone(),
                phase,
                done,
                size: running.shared.size.load(Ordering::Relaxed),
                speed: running.speed as u64,
            }
        });
        if news == self.told {
            return None;
        }
        self.told = news.clone();
        if let Some(progress) = &news {
            self.note(progress);
            if self.saved.elapsed() >= SAVE_EVERY
                && let Err(error) = self.save(db)
            {
                tracing::warn!(%error, "The state of a download was not saved");
            }
        }
        Some(news)
    }

    fn note(&mut self, progress: &Progress) {
        if let Some(download) = self.list.iter_mut().find(|d| d.id == progress.id) {
            download.done = progress.done;
            download.size = progress.size;
        }
    }

    /// Returns what the person should be told.
    pub(super) fn downloaded(&mut self, id: &str, result: Result<Ended>) -> Option<Result<String>> {
        let running = self.running.take_if(|running| running.id == id)?;
        self.note(&Progress {
            id: id.to_owned(),
            phase: Phase::Fetching,
            done: running.shared.done.load(Ordering::Relaxed),
            size: running.shared.size.load(Ordering::Relaxed),
            speed: 0,
        });
        let Some(download) = self.list.iter_mut().find(|d| d.id == id) else {
            delete(&running.folder);
            return None;
        };
        match result {
            Ok(Ended::Whole { files, size }) => {
                self.again.remove(id);
                download.files = files;
                (download.size, download.done) = (size, size);
                // It may have been paused in the very last moment.
                download.install &= download.state != State::Paused;
                download.state = State::Ready;
                None
            }
            Ok(Ended::Stopped) => None,
            Err(_) if running.cancel.load(Ordering::Relaxed) => None,
            Err(error)
                if (error.downcast_ref::<Lost>().is_some()
                    || matches!(
                        error.downcast_ref::<AccountFailure>(),
                        Some(AccountFailure::Unavailable)
                    ))
                    && self.again.get(id).is_none_or(|(_, tries)| *tries < TRIES) =>
            {
                // Perhaps Windows has only just started, or the router has.
                let tries = self.again.get(id).map_or(0, |(_, tries)| *tries) + 1;
                let pause = Duration::from_secs(10 * u64::from(tries.min(12)));
                (self.again).insert(id.to_owned(), (Instant::now() + pause, tries));
                download.problem = Some(t!(
                    "downloads.no_connection_tries_again",
                    store = download.source.name()
                ));
                tracing::warn!(error = %format!("{error:#}"), tries, "A download waits for a connection");
                None
            }
            Err(error) => {
                self.again.remove(id);
                download.state = State::Failed;
                download.sign_in = matches!(
                    error.downcast_ref::<AccountFailure>(),
                    Some(AccountFailure::Expired)
                );
                download.problem = Some(if download.sign_in {
                    sign_in_text(download.source, true)
                } else {
                    format!("{error:#}")
                });
                tracing::warn!(error = %format!("{error:#}"), "A download stopped");
                Some(Err(anyhow::anyhow!(
                    "{}: {}",
                    download.title,
                    download.problem.clone().unwrap_or_default()
                )))
            }
        }
    }

    /// After a game was moved or uninstalled, its old download would tell something wrong.
    pub(super) fn forget_finished(&mut self, source: Source, source_id: &str) {
        (self.list).retain(|d| !(d.is_over() && d.source == source && d.source_id == source_id));
    }

    pub(super) fn source_of(&self, id: &str) -> Option<Source> {
        Some(self.list.iter().find(|d| d.id == id)?.source)
    }

    /// Returns what the person should be told.
    pub(super) fn installed(
        &mut self,
        id: &str,
        result: Result<()>,
        keep: bool,
    ) -> Option<Result<String>> {
        self.installing
            .take_if(|(installing, _)| installing == id)?;
        let download = self.list.iter_mut().find(|d| d.id == id)?;
        match result {
            Ok(()) => {
                download.state = State::Done;
                if !keep {
                    delete(&download.files());
                }
                Some(Ok(match download.why {
                    Why::Install => t!("downloads.is_installed", title = download.title),
                    Why::Update => t!("care.is_updated", title = download.title),
                    Why::Repair => t!("care.is_repaired", title = download.title),
                }))
            }
            Err(error) => {
                download.state = State::Failed;
                download.problem = Some(format!("{error:#}"));
                Some(Err(anyhow::anyhow!("{}: {error:#}", download.title)))
            }
        }
    }
}

pub(super) fn library(settings: &Settings) -> PathBuf {
    settings
        .games_folder
        .clone()
        .unwrap_or_else(platform::game_setup::usual_library)
}

/// Deletes the installers of one game, and the folder around them once it is empty.
fn delete(folder: &Path) {
    if !folder.is_dir() {
        return;
    }
    if let Err(error) = std::fs::remove_dir_all(folder) {
        tracing::warn!(%error, "Downloaded files could not be deleted");
    }
    if let Some(around) = folder.parent() {
        // Fails while other downloads are in it, as it should.
        let _ = std::fs::remove_dir(around);
    }
}

/// Runs the store's installers, or unpacks the game where the store has none.
fn install(shop: &Shop, setup: &Setup, leave: &Arc<AtomicBool>) -> Result<Placed> {
    match shop {
        Shop::Gog { .. } => (setup.files.iter())
            .filter(|file| file.to_lowercase().ends_with(".exe"))
            .try_for_each(|file| {
                platform::game_setup::install(
                    &setup.folder.join(file),
                    &setup.target,
                    Maker::Inno,
                    setup.quiet,
                    leave,
                )
            })
            .map(|()| Placed {
                source: Source::Gog,
                source_id: setup.source_id.clone(),
                title: setup.title.clone(),
                folder: setup.target.clone(),
                program: PathBuf::new(),
                arguments: Vec::new(),
                page: setup.page.clone(),
                placed_at: now(),
                version: setup.version.clone(),
                newer: None,
                looked_at: now(),
                left_out: setup.left_out.clone(),
            }),
        Shop::Itch { tools, .. } => {
            let butler = Butler::find(tools).context(t!("itch.wrong_butler"))?;
            setup.run(&butler, leave)
        }
    }
}

struct Work {
    shop: Shop,
    parts: Vec<Part>,
    folder: PathBuf,
    library: PathBuf,
    target: PathBuf,
    why: Why,
    receipt: PathBuf,
    cancel: Arc<AtomicBool>,
    shared: Arc<Shared>,
    pace: Arc<Pace>,
}

struct Eye<'a> {
    work: &'a Work,
    /// Bytes of the files before this one.
    before: u64,
}

/// For what is not part of the game.
struct Aside<'a>(&'a Work);

impl Watch for Aside<'_> {
    fn stop(&self) -> bool {
        self.0.cancel.load(Ordering::Relaxed)
    }
    fn at(&self, _: u64) {}
}

impl Watch for Eye<'_> {
    fn stop(&self) -> bool {
        self.work.cancel.load(Ordering::Relaxed)
    }
    fn at(&self, bytes: u64) {
        (self.work.shared.done).store(self.before + bytes, Ordering::Relaxed);
    }
    fn rest(&self, bytes: usize) -> Duration {
        self.work.pace.rest(bytes, Instant::now())
    }
    fn checking(&self, now: bool) {
        self.work.phase(if now {
            Phase::Checking
        } else {
            Phase::Fetching
        });
    }
}

impl Work {
    fn phase(&self, phase: Phase) {
        let number = match phase {
            Phase::Asking => 0,
            Phase::Checking => 1,
            Phase::Fetching => 2,
            Phase::Tool => 3,
        };
        self.shared.phase.store(number, Ordering::Relaxed);
    }

    /// Asks where the parts lie now, in their order.
    async fn addresses(&self, parts: &[Part]) -> Result<Vec<String>> {
        match &self.shop {
            Shop::Gog { address, profile } => {
                let pages = parts.iter().map(|part| part.page.clone()).collect();
                let (profile, cancel) = (profile.clone(), self.cancel.clone());
                bohca_platform_windows::gog_files::addresses(address, profile, pages, cancel)
            }
            Shop::Itch { api, .. } => {
                let api = itch(api)?;
                let mut addresses = Vec::new();
                for part in parts {
                    addresses.push(api.address(&part.page).await?);
                }
                Ok(addresses)
            }
        }
    }

    async fn look(&self, fetcher: &Fetcher, part: &Part, address: &str) -> Result<Found> {
        let found = match &part.name {
            Some(name) => (fetcher.look_for(address, name, part.md5.as_deref())).await?,
            None => fetcher.look(address).await?,
        };
        found.context(AccountFailure::Unavailable)
    }

    /// Fetches butler from itch.io when it is not here yet.
    async fn need_butler(&self, fetcher: &Fetcher, api: &str, tools: &Path) -> Result<()> {
        let place = tools.join("new");
        if Butler::find(tools).is_some() {
            // Left over when BOHCA was closed in just that moment.
            let _ = std::fs::remove_dir_all(&place);
            return Ok(());
        }
        self.phase(Phase::Tool);
        let shop = if is_test() { api } else { butler::SHOP };
        let address = format!("{shop}{}", butler::PAGE);
        let found = (fetcher.look_for(&address, "butler.zip", None).await?)
            .context(AccountFailure::Unavailable)?;
        ensure!(found.size < 64 * 1024 * 1024, t!("itch.wrong_butler"));
        if let End::Whole(archive) = fetcher.fetch(&found, &place, &Aside(self)).await? {
            let settled = Butler::settle(&archive, tools);
            // A wrong one must not be taken for a finished download the next time.
            let _ = std::fs::remove_dir_all(&place);
            settled?;
        }
        self.phase(Phase::Asking);
        Ok(())
    }

    /// Runs on a thread of its own, where writing to a slow disk holds nothing up.
    fn run(&self) -> Result<Ended> {
        let result = wait_for(self.fetch());
        if self.cancel.load(Ordering::Relaxed) {
            return Ok(Ended::Stopped);
        }
        result
    }

    async fn fetch(&self) -> Result<Ended> {
        let fetcher = Fetcher::new(self.shop.is_secure())?;
        if let Shop::Itch { api, tools } = &self.shop {
            // Better now than after some gigabytes.
            ensure!(
                itch_downloads::is_free_for(&self.target, self.why, &self.receipt),
                t!("itch.folder_is_taken", folder = self.target.display())
            );
            self.need_butler(&fetcher, api, tools).await?;
        }
        let mut files = Vec::new();
        for (part, address) in self.parts.iter().zip(self.addresses(&self.parts).await?) {
            if self.cancel.load(Ordering::Relaxed) {
                return Ok(Ended::Stopped);
            }
            let found = self.look(&fetcher, part, &address).await?;
            let known = |(_, other): &(&Part, Found)| other.name.eq_ignore_ascii_case(&found.name);
            if !found.name.to_lowercase().starts_with("patch_") && !files.iter().any(known) {
                files.push((part, found));
            }
        }
        ensure!(!files.is_empty(), t!("fetch.unexpected_file"));
        let size: u64 = files.iter().map(|(_, found)| found.size).sum();
        self.shared.size.store(size, Ordering::Relaxed);
        self.enough_space(size)?;

        let mut before = 0;
        let mut names = Vec::new();
        for (part, mut found) in files {
            let eye = Eye { work: self, before };
            let mut renewed = 0;
            loop {
                match fetcher.fetch(&found, &self.folder, &eye).await? {
                    End::Whole(_) => break,
                    End::Stopped => return Ok(Ended::Stopped),
                    End::Expired => {
                        // Large games take longer than an address is good for.
                        renewed += 1;
                        ensure!(renewed < 20, AccountFailure::Unavailable);
                        self.phase(Phase::Asking);
                        let address = (self.addresses(std::slice::from_ref(part)).await?.pop())
                            .context(AccountFailure::Unavailable)?;
                        let again = self.look(&fetcher, part, &address).await?;
                        if again.name != found.name || again.size != found.size {
                            bail!(t!("downloads.a_newer_version_came_out"));
                        }
                        found = again;
                    }
                }
            }
            before += found.size;
            names.push(found.name);
        }
        Ok(Ended::Whole { files: names, size })
    }

    /// The game takes at least as much room again as its packed files.
    fn enough_space(&self, size: u64) -> Result<()> {
        let here: u64 = std::fs::read_dir(&self.folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|file| Some(file.metadata().ok()?.len()))
            .sum();
        let needed = size.saturating_sub(here) + size + MARGIN;
        let free = platform::game_setup::free_space(&self.library)?;
        ensure!(
            free >= needed,
            t!(
                "downloads.not_enough_space",
                needed = platform::save_backup::format_size(needed),
                free = platform::save_backup::format_size(free)
            )
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(id: &str, library: &Path) -> Order {
        Order {
            source: Source::Gog,
            game: "game".into(),
            source_id: id.into(),
            language: "English".into(),
            parts: vec![Part {
                label: "Example".into(),
                page: "/downlink/example/en1installer0".into(),
                about: 10,
                ..Part::default()
            }],
            library: library.into(),
            quiet: true,
            why: Why::Install,
            folder: None,
            version: Version::default(),
            left_out: Vec::new(),
        }
    }

    /// Pretends to fetch the first one.
    fn run(downloads: &mut Downloads) {
        downloads.running = Some(Running {
            id: downloads.list[0].id.clone(),
            folder: downloads.list[0].files(),
            cancel: Arc::default(),
            shared: Arc::default(),
            seen: (Instant::now(), 0),
            speed: 0.0,
            fetching: false,
        });
    }

    fn queue(folder: &Path) -> Result<(Database, Downloads)> {
        let db = Database::open(&folder.join("library.sqlite3"))?;
        let downloads = Downloads::load(&db, folder)?;
        Ok((db, downloads))
    }

    #[test]
    fn a_limit_makes_the_bytes_rest() {
        let pace = Pace::default();
        let now = Instant::now();
        assert_eq!(pace.rest(1 << 20, now), Duration::ZERO);
        pace.limit.store(MB, Ordering::Relaxed);
        assert_eq!(pace.rest(1 << 19, now), Duration::from_millis(500));
        // The next ones came while the first were still resting.
        assert_eq!(pace.rest(1 << 19, now), Duration::from_secs(1));
        // A pause is not made up for.
        let later = now + Duration::from_secs(60);
        assert_eq!(pace.rest(1 << 20, later), Duration::from_secs(1));
    }

    #[test]
    fn the_queue_waits_for_its_hours_unless_told_otherwise() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let (_, mut downloads) = queue(folder.path())?;
        downloads.add(order("1", folder.path()), "Example".into())?;
        let mut settings = Settings::default();
        assert_eq!(downloads.waits_until(&settings, 12), None);
        settings.download_hours = Some((2, 8));
        assert_eq!(downloads.waits_until(&settings, 12), Some(2));
        assert_eq!(downloads.waits_until(&settings, 3), None);
        let id = downloads.list[0].id.clone();
        downloads.act(&id, Act::First)?;
        assert_eq!(downloads.waits_until(&settings, 12), None);
        Ok(())
    }

    #[test]
    fn the_pc_sleeps_only_after_the_work_and_a_minute() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let (_, mut downloads) = queue(folder.path())?;
        let (now, second) = (Instant::now(), Duration::from_secs(1));
        // Chosen with nothing to do: nothing happens.
        downloads.rule(Rule::WhenDone(WhenDone::Sleep));
        assert_eq!(downloads.power(false, now), None);
        assert!(downloads.ends.is_none());
        downloads.add(order("1", folder.path()), "Example".into())?;
        assert_eq!(downloads.power(false, now), None);
        downloads.list[0].state = State::Done;
        // Never while somebody plays.
        assert_eq!(downloads.power(true, now), None);
        assert!(downloads.ends.is_none());
        assert_eq!(downloads.power(false, now), None);
        assert_eq!(downloads.power(false, now + 59 * second), None);
        assert_eq!(
            downloads.power(false, now + 61 * second),
            Some(Power::Sleep)
        );
        // Once, not every evening from now on.
        assert_eq!(downloads.power(false, now + 200 * second), None);
        // And the person can still say no.
        downloads.list[0].state = State::Waiting;
        downloads.rule(Rule::WhenDone(WhenDone::ShutDown));
        downloads.power(false, now);
        downloads.list[0].state = State::Done;
        downloads.power(false, now);
        assert!(downloads.ends.is_some());
        downloads.rule(Rule::WhenDone(WhenDone::Nothing));
        assert_eq!(downloads.power(false, now + 61 * second), None);
        Ok(())
    }

    #[test]
    fn a_game_is_in_the_queue_once() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let (_, mut downloads) = queue(folder.path())?;
        downloads.add(order("1", folder.path()), "Example".into())?;
        assert!(
            downloads
                .add(order("1", folder.path()), "Example".into())
                .is_err()
        );
        assert!(
            downloads
                .add(order("2", Path::new("here")), "Other".into())
                .is_err()
        );
        downloads.list[0].state = State::Done;
        downloads.add(order("1", folder.path()), "Example".into())?;
        assert_eq!(downloads.list.len(), 1);
        assert_eq!(downloads.list[0].state, State::Waiting);
        Ok(())
    }

    #[test]
    fn removing_deletes_only_the_files_of_that_game() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let (_, mut downloads) = queue(folder.path())?;
        for (id, title) in [("1", "Example"), ("2", "Other: Game")] {
            downloads.add(order(id, folder.path()), title.into())?;
        }
        let places: Vec<_> = downloads.list.iter().map(Download::files).collect();
        for place in &places {
            std::fs::create_dir_all(place)?;
            std::fs::write(place.join("setup.exe.part"), "x")?;
        }
        std::fs::create_dir(folder.path().join("Example"))?;
        let id = downloads.list[0].id.clone();
        downloads.act(&id, Act::Remove)?;
        assert!(!places[0].exists() && places[1].exists());
        assert!(folder.path().join("Example").exists());
        assert_eq!(downloads.list.len(), 1);
        Ok(())
    }

    #[test]
    fn nothing_installs_by_itself_after_a_restart() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let (mut db, mut downloads) = queue(folder.path())?;
        downloads.add(order("1", folder.path()), "Example".into())?;
        let files = downloads.list[0].files();
        std::fs::create_dir_all(&files)?;
        std::fs::write(files.join("setup.exe"), "x")?;
        downloads.list[0].files = vec!["setup.exe".into()];
        downloads.list[0].state = State::Installing;
        downloads.save(&mut db)?;
        let mut again = Downloads::load(&db, folder.path())?;
        assert_eq!(again.list[0].state, State::Ready);
        assert!(!again.list[0].install);
        let id = again.list[0].id.clone();
        again.act(&id, Act::Resume)?;
        assert_eq!(
            (again.list[0].state, again.list[0].install),
            (State::Ready, true)
        );
        // Without its files it has to be fetched again.
        std::fs::remove_file(files.join("setup.exe"))?;
        again.act(&id, Act::Resume)?;
        assert_eq!(again.list[0].state, State::Waiting);
        Ok(())
    }

    #[test]
    fn a_lost_connection_is_waited_for() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let (_, mut downloads) = queue(folder.path())?;
        downloads.add(order("1", folder.path()), "Example".into())?;
        let id = downloads.list[0].id.clone();
        for failure in [Lost.into(), AccountFailure::Unavailable.into()] {
            run(&mut downloads);
            assert!(downloads.downloaded(&id, Err(failure)).is_none());
            assert_eq!(downloads.list[0].state, State::Waiting);
            assert!(downloads.list[0].problem.is_some());
        }
        // Not at once, but some time later.
        assert!(downloads.again[&id].0 > Instant::now());
        downloads.act(&id, Act::Pause)?;
        downloads.act(&id, Act::Resume)?;
        assert!(downloads.again.is_empty());
        Ok(())
    }

    #[test]
    fn an_ended_session_asks_for_a_sign_in() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let (_, mut downloads) = queue(folder.path())?;
        downloads.add(order("1", folder.path()), "Example".into())?;
        let id = downloads.list[0].id.clone();
        run(&mut downloads);
        let told = downloads.downloaded(&id, Err(AccountFailure::Expired.into()));
        assert!(matches!(told, Some(Err(_))));
        assert_eq!(downloads.list[0].state, State::Failed);
        assert!(downloads.list[0].sign_in);
        Ok(())
    }
}
