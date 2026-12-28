//! The download queue: one game at a time, kept across restarts.
use super::{
    Arc, AtomicBool, Database, Duration, Instant, JoinSet, Ordering, Path, PathBuf, Result, Task,
    platform,
};
use anyhow::{Context, bail, ensure};
use bohca_core::{
    AccountFailure, Settings, Source, Uuid,
    downloads::{self, Download, Offer, Part, Phase, Progress, State},
    now, t,
};
use bohca_metadata::fetch::{End, Fetcher, Lost, Watch};
use std::{
    collections::HashMap,
    sync::atomic::{AtomicU8, AtomicU64},
};

/// How often the state of a running download is written down, for the list after a crash.
const SAVE_EVERY: Duration = Duration::from_secs(15);
/// Kept free for Windows and everything else.
const MARGIN: u64 = 512 * 1024 * 1024;

/// Without a connection, a download is tried this often before it needs the person.
const TRIES: u32 = 60;

/// What the person chose.
#[derive(Clone, Debug)]
pub struct Order {
    pub game: String,
    pub source_id: String,
    pub language: String,
    pub parts: Vec<Part>,
    pub library: PathBuf,
    pub quiet: bool,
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
    /// Address of the store and its browser profile.
    shop: String,
    profile: PathBuf,
    saved: Instant,
    told: Option<Progress>,
    /// Test windows run on copies of real libraries: they must not go on with real downloads.
    held: bool,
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

/// Whether a test server stands in for GOG.
pub fn is_test() -> bool {
    cfg!(debug_assertions) && std::env::var_os("BOHCA_TEST_GOG").is_some()
}

/// GOG, or a test server for development builds.
fn shop() -> String {
    #[cfg(debug_assertions)]
    if let Ok(server) = std::env::var("BOHCA_TEST_GOG") {
        return server;
    }
    bohca_platform_windows::gog_files::GOG.into()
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
            shop: shop(),
            profile: root.join("auth/gog"),
            saved: Instant::now(),
            told: None,
            held: !is_test() && std::env::args().any(|arg| arg.starts_with("--smoke")),
        })
    }

    pub(super) fn list(&self) -> Vec<Download> {
        self.list.clone()
    }

    pub(super) fn save(&mut self, db: &mut Database) -> Result<()> {
        self.saved = Instant::now();
        db.save_downloads(&self.list)
    }

    /// Asks what can be installed. With `take`, the usual choice is made right away.
    pub(super) fn ask(
        &self,
        game: String,
        source_id: String,
        take: bool,
        tasks: &mut JoinSet<Task>,
    ) {
        let (shop, profile) = (self.shop.clone(), self.profile.clone());
        tasks.spawn_blocking(move || {
            let cancel = Arc::new(AtomicBool::new(false));
            let result =
                bohca_platform_windows::gog_files::details(&shop, profile, &source_id, cancel)
                    .and_then(|json| bohca_connectors::gog_downloads::offer(&json));
            Task::Offer {
                game,
                source_id,
                take,
                result,
            }
        });
    }

    pub(super) fn usual_order(
        game: String,
        source_id: String,
        offer: &Offer,
        settings: &Settings,
    ) -> Result<Order> {
        let edition = offer
            .editions
            .get(offer.best(bohca_core::i18n::language()))
            .context(t!("files.no_windows_version"))?;
        Ok(Order {
            game,
            source_id,
            language: edition.language.clone(),
            parts: edition.parts.clone(),
            library: library(settings),
            quiet: true,
        })
    }

    pub(super) fn add(&mut self, order: Order, title: String) -> Result<()> {
        ensure!(
            downloads::is_usable_library(&order.library),
            t!("downloads.choose_another_folder")
        );
        let known = |d: &Download| d.source == Source::Gog && d.source_id == order.source_id;
        ensure!(
            !self.list.iter().any(|d| known(d) && !d.is_over()),
            t!("downloads.already_in_the_list", title = title)
        );
        self.list.retain(|d| !known(d));
        self.list.push(Download {
            id: Uuid::new_v4().to_string(),
            source: Source::Gog,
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
    pub(super) fn turn(&mut self, offline: bool, playing: bool, tasks: &mut JoinSet<Task>) -> bool {
        let mut changed = false;
        if self.held {
            return false;
        }
        if offline && let Some(running) = &self.running {
            running.cancel.store(true, Ordering::Relaxed);
        }
        if self.running.is_none()
            && !offline
            && let Some(next) = self.list.iter_mut().find(|d| {
                let due = |(at, _): &(Instant, u32)| *at <= Instant::now();
                d.state == State::Waiting && self.again.get(&d.id).is_none_or(due)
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
            let work = Work {
                shop: self.shop.clone(),
                profile: self.profile.clone(),
                pages: next.parts.iter().map(|part| part.page.clone()).collect(),
                folder: next.files(),
                library: next.library.clone(),
                cancel,
                shared,
            };
            let id = next.id.clone();
            tasks.spawn_blocking(move || Task::Downloaded {
                id,
                result: work.run(),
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
            tasks.spawn_blocking(move || Task::GameInstalled {
                id,
                result: (files.iter())
                    .filter(|file| file.to_lowercase().ends_with(".exe"))
                    .try_for_each(|file| {
                        platform::game_setup::install(&folder.join(file), &target, quiet, &leave)
                    }),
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
                _ => Phase::Fetching,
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
                download.problem = Some(t!("downloads.no_connection_tries_again").into());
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
                    t!("downloads.sign_in_to_gog_again").into()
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
                Some(Ok(t!("downloads.is_installed", title = download.title)))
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

struct Work {
    shop: String,
    profile: PathBuf,
    pages: Vec<String>,
    folder: PathBuf,
    library: PathBuf,
    cancel: Arc<AtomicBool>,
    shared: Arc<Shared>,
}

struct Eye<'a> {
    work: &'a Work,
    /// Bytes of the files before this one.
    before: u64,
}

impl Watch for Eye<'_> {
    fn stop(&self) -> bool {
        self.work.cancel.load(Ordering::Relaxed)
    }
    fn at(&self, bytes: u64) {
        (self.work.shared.done).store(self.before + bytes, Ordering::Relaxed);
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
        };
        self.shared.phase.store(number, Ordering::Relaxed);
    }

    fn addresses(&self, pages: Vec<String>) -> Result<Vec<String>> {
        let (profile, cancel) = (self.profile.clone(), self.cancel.clone());
        bohca_platform_windows::gog_files::addresses(&self.shop, profile, pages, cancel)
    }

    /// Runs on a thread of its own, where writing to a slow disk holds nothing up.
    fn run(&self) -> Result<Ended> {
        let result = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(self.fetch());
        if self.cancel.load(Ordering::Relaxed) {
            return Ok(Ended::Stopped);
        }
        result
    }

    async fn fetch(&self) -> Result<Ended> {
        let fetcher = Fetcher::new(self.shop.starts_with("https://"))?;
        let mut files = Vec::new();
        for (page, address) in self.pages.iter().zip(self.addresses(self.pages.clone())?) {
            if self.cancel.load(Ordering::Relaxed) {
                return Ok(Ended::Stopped);
            }
            let found = (fetcher.look(&address).await?).context(AccountFailure::Unavailable)?;
            let known = |(_, other): &(&String, bohca_metadata::fetch::Found)| {
                other.name.eq_ignore_ascii_case(&found.name)
            };
            if !found.name.to_lowercase().starts_with("patch_") && !files.iter().any(known) {
                files.push((page, found));
            }
        }
        ensure!(!files.is_empty(), t!("files.no_windows_version"));
        let size: u64 = files.iter().map(|(_, found)| found.size).sum();
        self.shared.size.store(size, Ordering::Relaxed);
        self.enough_space(size)?;

        let mut before = 0;
        let mut names = Vec::new();
        for (page, mut found) in files {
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
                        let address = (self.addresses(vec![page.clone()])?.pop())
                            .context(AccountFailure::Unavailable)?;
                        let again =
                            (fetcher.look(&address).await?).context(AccountFailure::Unavailable)?;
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
            game: "game".into(),
            source_id: id.into(),
            language: "English".into(),
            parts: vec![Part {
                label: "Example".into(),
                page: "/downlink/example/en1installer0".into(),
                about: 10,
            }],
            library: library.into(),
            quiet: true,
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
