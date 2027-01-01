//! Looks after the games that BOHCA installed: newer versions, repairs, moves, uninstalling.
use super::{
    Arc, Database, Duration, Instant, JoinSet, Ordering, Path, PathBuf, Result, Task,
    downloads::{Downloads, Order},
    platform,
};
use anyhow::{Context, ensure};
use bohca_connectors::game_files::{
    self, Change, Pace, Receipt, is_same_place, put_link_back, real_folder,
};
use bohca_core::{
    CatalogRecord, Settings, Source,
    downloads::{Offer, Placed, Version, Why, is_usable_library},
    now, t,
};
use platform::game_setup;
use std::collections::{BTreeSet, VecDeque};

/// How often BOHCA asks a store for a newer version of a game.
const LOOK_EVERY: i64 = 24 * 60 * 60;
const AFTER_FAILURE: Duration = Duration::from_secs(60 * 60);
/// Not all at once.
const BETWEEN: Duration = Duration::from_secs(20);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    LookForUpdate,
    Update,
    Repair,
    /// Into another folder of games.
    Move(PathBuf),
    Uninstall {
        /// Also what the game made, such as saves.
        everything: bool,
    },
    /// Also takes a game that waits out of the line.
    Stop,
}

/// Games that wait for the same to be done to them.
pub type Line = Vec<(Source, String)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    Checking,
    Moving,
    Uninstalling,
}

/// What is being done with a game right now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Work {
    pub source: Source,
    pub source_id: String,
    pub doing: Doing,
    pub done: u64,
    pub size: u64,
}

/// How work ended.
pub enum Ended {
    Whole(usize),
    Damaged(usize),
    /// The files are at the new place; the old ones may still lie aside.
    Moved(Box<Change>),
    Settled,
    /// So many files stay in this folder.
    Uninstalled(usize, PathBuf),
}

/// What the person should be told, and what has to happen next.
pub enum News {
    Tell(String),
    Fail(String),
    /// The library has to learn of it.
    Rescan(String),
    /// Files are wrong and have to be fetched again.
    Fetch(String),
    Nothing,
}

struct Running {
    source: Source,
    source_id: String,
    title: String,
    doing: Doing,
    pace: Arc<Pace>,
}

pub(super) struct Care {
    running: Option<Running>,
    /// Finishing what was left in the middle when BOHCA was closed.
    tidying: bool,
    looking: bool,
    next_look: Instant,
    root: PathBuf,
    line: VecDeque<(Source, String, Act)>,
    /// Stores whose games have to be read again once that is possible.
    stale: BTreeSet<Source>,
    told: (Option<Work>, Line),
}

impl Drop for Care {
    fn drop(&mut self) {
        if let Some(running) = &self.running {
            running.pace.cancel.store(true, Ordering::Relaxed);
        }
    }
}

/// Where BOHCA writes down which files belong to a game.
pub(super) fn receipt(root: &Path, source: Source, source_id: &str) -> PathBuf {
    // Ids of itch.io are numbers; others have no receipt.
    let id: String = (source_id.chars())
        .filter(char::is_ascii_alphanumeric)
        .collect();
    root.join("installed")
        .join(format!("{}-{id}.json", source.key()))
}

pub(super) fn update_journal(root: &Path) -> PathBuf {
    root.join("installed/update.journal")
}

fn move_journal(root: &Path) -> PathBuf {
    root.join("installed/move.journal")
}

/// The games as the person sees them: with the folder that holds the files, not a link to it.
pub(super) fn shown(db: &Database) -> Result<Vec<Placed>> {
    let mut all = db.placed()?;
    for game in &mut all {
        let files = real_folder(&game.folder);
        if let Ok(program) = game.program.strip_prefix(&game.folder) {
            game.program = files.join(program);
        }
        game.folder = files;
    }
    Ok(all)
}

/// Whether the store has something else than what is installed.
fn is_newer(game: &Placed, now: &Version, page: Option<&str>) -> bool {
    if game.version == Version::default() {
        // Installed before BOHCA noted versions.
        return page != Some(game.page.as_str());
    }
    (&game.version.edition, &game.version.mark) != (&now.edition, &now.mark)
}

impl Care {
    pub(super) fn new(root: &Path, db: &Database, tasks: &mut JoinSet<Task>) -> Self {
        let journals = [update_journal(root), move_journal(root)];
        let known: Vec<_> = (db.placed().unwrap_or_default().into_iter())
            .map(|game| game.folder)
            .collect();
        let tidying = !known.is_empty() || journals.iter().any(|journal| journal.exists());
        if tidying {
            tasks.spawn_blocking(move || {
                let known: Vec<_> = known.iter().map(PathBuf::as_path).collect();
                let links = known.iter().map(|place| put_link_back(place));
                let changes = journals.iter().map(|j| Change::recover(j, &known));
                // One that fails does not keep the others from being done.
                Task::Tidied(links.chain(changes).fold(Ok(()), Result::and))
            });
        }
        Self {
            running: None,
            tidying,
            looking: false,
            next_look: Instant::now() + BETWEEN,
            root: root.to_owned(),
            line: VecDeque::new(),
            stale: BTreeSet::new(),
            told: (None, Line::new()),
        }
    }

    pub(super) fn tidied(&mut self, result: Result<()>) {
        self.tidying = false;
        if let Err(error) = result {
            tracing::warn!(error = %format!("{error:#}"), "Interrupted work on a game could not be finished");
        }
    }

    /// Nothing may be installed while something is being put in order.
    pub(super) fn is_tidying(&self) -> bool {
        self.tidying
    }

    pub(super) fn is_busy(&self) -> bool {
        self.tidying || self.running.is_some() || !self.line.is_empty()
    }

    /// Does the same to several games, one after the other.
    pub(super) fn line_up(&mut self, games: Line, act: &Act) {
        for (source, id) in games {
            self.leave_line(source, &id);
            self.line.push_back((source, id, act.clone()));
        }
    }

    /// Whose turn it is now. It stays in the line until that has begun.
    pub(super) fn next_in_line(&self) -> Option<(Source, String, Act)> {
        (self.ensure_free().is_ok())
            .then(|| self.line.front().cloned())
            .flatten()
    }

    /// Returns whether the game was waiting.
    pub(super) fn leave_line(&mut self, source: Source, source_id: &str) -> bool {
        let before = self.line.len();
        (self.line).retain(|(s, id, _)| (*s, id.as_str()) != (source, source_id));
        self.line.len() < before
    }

    pub(super) fn skip_the_rest(&mut self) {
        self.line.clear();
    }

    pub(super) fn read_later(&mut self, source: Source) {
        self.stale.insert(source);
    }

    /// A store that has to be read again and that nothing reads now.
    pub(super) fn next_to_read(&mut self, is_read: impl Fn(Source) -> bool) -> Option<Source> {
        let source = self
            .stale
            .iter()
            .copied()
            .find(|source| !is_read(*source))?;
        self.stale.remove(&source);
        Some(source)
    }

    pub(super) fn is_busy_with(&self, records: &[CatalogRecord]) -> bool {
        let same =
            |r: &CatalogRecord, w: &Running| r.source == w.source && r.source_id == w.source_id;
        (self.running.as_ref()).is_some_and(|work| records.iter().any(|r| same(r, work)))
    }

    /// What to show, if that changed.
    pub(super) fn progress(&mut self) -> Option<(Option<Work>, Line)> {
        let work = self.running.as_ref().map(|running| Work {
            source: running.source,
            source_id: running.source_id.clone(),
            doing: running.doing,
            done: running.pace.done.load(Ordering::Relaxed),
            size: running.pace.size.load(Ordering::Relaxed),
        });
        let waiting = self
            .line
            .iter()
            .map(|(source, id, _)| (*source, id.clone()));
        let news = (work, waiting.collect());
        (news != self.told).then(|| {
            self.told.clone_from(&news);
            news
        })
    }

    /// The game that is being worked on.
    pub(super) fn at(&self) -> Option<(Source, String)> {
        (self.running.as_ref()).map(|work| (work.source, work.source_id.clone()))
    }

    pub(super) fn stop(&mut self, source: Source, source_id: &str) {
        if self.leave_line(source, source_id) {
            return;
        }
        // An uninstaller cannot be stopped halfway.
        if let Some(running) = self
            .running
            .as_ref()
            .filter(|r| r.doing != Doing::Uninstalling)
        {
            running.pace.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Whether nothing else is being done with games.
    pub(super) fn ensure_free(&self) -> Result<()> {
        ensure!(self.running.is_none() && !self.tidying, t!("care.busy"));
        Ok(())
    }

    fn begin(
        &mut self,
        game: &Placed,
        doing: Doing,
        tasks: &mut JoinSet<Task>,
        work: impl FnOnce(&Arc<Pace>) -> Result<Ended> + Send + 'static,
    ) -> Result<()> {
        self.ensure_free()?;
        let pace = Arc::new(Pace::default());
        self.running = Some(Running {
            source: game.source,
            source_id: game.source_id.clone(),
            title: game.title.clone(),
            doing,
            pace: pace.clone(),
        });
        tasks.spawn_blocking(move || Task::Cared(work(&pace)));
        Ok(())
    }

    /// Compares the files with what was installed. Returns whether BOHCA can do that at all.
    pub(super) fn check(&mut self, game: &Placed, tasks: &mut JoinSet<Task>) -> Result<bool> {
        self.ensure_free()?;
        let Some(receipt) = Receipt::load(&receipt(&self.root, game.source, &game.source_id))
            .filter(|receipt| !receipt.is_left_behind())
        else {
            return Ok(false);
        };
        let folder = game.folder.clone();
        self.begin(game, Doing::Checking, tasks, move |pace| {
            let checked = receipt.check(&folder, pace)?;
            Ok(match checked.damaged {
                0 => Ended::Whole(checked.files),
                damaged => Ended::Damaged(damaged),
            })
        })?;
        Ok(true)
    }

    /// `known_by_path`: something else than the library knows the game by its folder, such as a
    /// launch option that the person made.
    pub(super) fn relocate(
        &mut self,
        game: &Placed,
        library: PathBuf,
        known_by_path: bool,
        tasks: &mut JoinSet<Task>,
    ) -> Result<()> {
        ensure!(
            is_usable_library(&library),
            t!("downloads.choose_another_folder")
        );
        let (journal, place) = (move_journal(&self.root), game.folder.clone());
        let linked = known_by_path || game.has_uninstaller();
        self.begin(game, Doing::Moving, tasks, move |pace| {
            // One that could not be finished at the start, because its drive was away.
            Change::recover(&journal, &[&place])?;
            let change = Change::moving(&place, &library, linked)?;
            match change.carry_out(&journal, pace, || Ok(())) {
                Ok(()) => Ok(Ended::Moved(Box::new(change))),
                failed => change.end(&journal, &[], failed).map(|()| Ended::Settled),
            }
        })
    }

    pub(super) fn uninstall(
        &mut self,
        game: &Placed,
        everything: bool,
        tasks: &mut JoinSet<Task>,
    ) -> Result<()> {
        let paper = receipt(&self.root, game.source, &game.source_id);
        let place = game.folder.clone();
        self.begin(game, Doing::Uninstalling, tasks, move |pace| {
            uninstall(&place, &paper, everything, pace)
        })
    }

    pub(super) fn ended(
        &mut self,
        result: Result<Ended>,
        db: &mut Database,
        tasks: &mut JoinSet<Task>,
    ) -> Result<News> {
        let Some(running) = self.running.take() else {
            return Ok(News::Nothing);
        };
        let (source, id, title) = (running.source, &running.source_id, &running.title);
        Ok(match result {
            Err(_) if running.pace.cancel.load(Ordering::Relaxed) => News::Nothing,
            Err(error) => News::Fail(format!("{title}: {error:#}")),
            Ok(Ended::Whole(files)) => {
                News::Tell(t!("care.is_whole", title = title, files = files))
            }
            Ok(Ended::Damaged(files)) => {
                News::Fetch(t!("care.is_damaged", title = title, files = files))
            }
            Ok(Ended::Moved(change)) => {
                let to = change.to().map(Path::to_path_buf).unwrap_or_default();
                let paper = receipt(&self.root, source, id);
                let linked = (db.placed()?.iter().find(|game| game.is(source, id)))
                    .and_then(|game| game_setup::link_target(&game.folder))
                    .is_some_and(|there| is_same_place(&there, &to));
                if !linked {
                    // Otherwise its old place leads there, and it stays known by that.
                    db.move_placed(source, id, &to)?;
                }
                if let Some(mut receipt) = Receipt::load(&paper) {
                    receipt.folder.clone_from(&to);
                    receipt.save(&paper)?;
                }
                let journal = move_journal(&self.root);
                tasks.spawn_blocking(move || {
                    Task::Cared(
                        change
                            .end(&journal, &[&to], Ok(()))
                            .map(|()| Ended::Settled),
                    )
                });
                self.running = Some(running);
                News::Nothing
            }
            Ok(Ended::Settled) => News::Rescan(t!("care.is_moved", title = title)),
            Ok(Ended::Uninstalled(left, folder)) => {
                db.forget_placed(source, id)?;
                News::Rescan(match left {
                    0 => t!("care.is_uninstalled", title = title),
                    left => t!(
                        "care.is_uninstalled_but_files_stay",
                        title = title,
                        files = left,
                        folder = folder.display()
                    ),
                })
            }
        })
    }

    /// The game to look for a newer version of now, without having been asked.
    pub(super) fn due(&mut self, db: &Database) -> Option<Placed> {
        if self.looking || self.running.is_some() || Instant::now() < self.next_look {
            return None;
        }
        self.next_look = Instant::now() + BETWEEN;
        let before = now() - LOOK_EVERY;
        let game = (db.placed().ok()?.into_iter())
            .filter(|game| game.looked_at < before)
            .min_by_key(|game| game.looked_at)?;
        self.looking = true;
        Some(game)
    }

    /// Notes what the store has now. Returns whether that is something else than before.
    pub(super) fn compared(
        &mut self,
        game: &Placed,
        result: &Result<Offer>,
        db: &mut Database,
    ) -> Result<bool> {
        self.looking = false;
        let Ok(offer) = result else {
            self.next_look = Instant::now() + AFTER_FAILURE;
            return Ok(false);
        };
        let found = offer.now(&game.version, bohca_core::i18n::language());
        let newer = found
            .map(|edition| edition.clone().without(&game.left_out))
            .filter(|edition| {
                let page = edition.parts.first().map(|part| part.page.as_str());
                is_newer(game, &edition.version, page)
            })
            .map(|edition| edition.version);
        let is_news = newer.is_some() && newer != game.newer;
        db.change_placed(game.source, &game.source_id, |game| {
            game.newer = newer;
            game.looked_at = now();
        })?;
        Ok(is_news)
    }
}

/// What has to be fetched for a game that is installed already.
pub(super) fn order(game: &Placed, record: String, offer: &Offer, why: Why) -> Result<Order> {
    let edition = offer
        .now(&game.version, bohca_core::i18n::language())
        .context(t!("files.no_windows_version", store = game.source.name()))?
        .clone()
        .without(&game.left_out);
    // Not through a link: new installers refuse that.
    let files = real_folder(&game.folder);
    ensure!(files.is_dir(), t!("care.no_game_folder"));
    Ok(Order {
        source: game.source,
        game: record,
        source_id: game.source_id.clone(),
        language: edition.language,
        parts: edition.parts,
        library: files.parent().context(t!("care.no_game_folder"))?.into(),
        quiet: true,
        why,
        folder: Some(files),
        version: edition.version,
        left_out: game.left_out.clone(),
    })
}

/// A game that was updated stays known by the place it had, if that leads to its files.
pub(super) fn keep_link(new: &mut Placed, before: Option<&Placed>) {
    if let Some(before) = before
        && game_setup::link_target(&before.folder).is_some_and(|t| is_same_place(&t, &new.folder))
    {
        if let Ok(program) = new.program.strip_prefix(&new.folder) {
            new.program = before.folder.join(program);
        }
        new.folder.clone_from(&before.folder);
    }
}

fn uninstall(place: &Path, paper: &Path, everything: bool, pace: &Pace) -> Result<Ended> {
    let files = real_folder(place);
    ensure!(
        files.is_dir() && files.file_name().is_some(),
        t!("care.no_game_folder")
    );
    let receipt = Receipt::load(paper).filter(|receipt| !receipt.is_left_behind());
    if game_setup::uninstaller(place).is_some() {
        if is_same_place(place, &files) {
            game_setup::uninstall(place, &pace.cancel)?;
        } else {
            game_files::uninstall_moved(place, |place| game_setup::uninstall(place, &pace.cancel))?;
        }
        game_files::delete_empty(&files)?;
    } else if let Some(receipt) = &receipt {
        receipt.delete(&files)?;
    } else {
        ensure!(everything, t!("care.files_are_unknown"));
    }
    if everything && files.is_dir() {
        std::fs::remove_dir_all(&files).with_context(|| files.display().to_string())?;
    }
    if !is_same_place(place, &files) && place.symlink_metadata().is_ok() {
        // Only the link.
        std::fs::remove_dir(place).with_context(|| place.display().to_string())?;
    }
    let left = if files.is_dir() {
        game_files::count(&files)?
    } else {
        0
    };
    if left > 0 && receipt.is_some() {
        // So that the game finds its saves when it is installed again.
        Receipt::left_behind(&files).save(paper)?;
    } else if paper.exists() {
        std::fs::remove_file(paper)?;
    }
    Ok(Ended::Uninstalled(left, files))
}

/// Asks the store, unless something speaks against it.
pub(super) fn may_look(settings: &Settings, downloads: &Downloads, playing: bool) -> bool {
    settings.check_game_updates && !settings.offline && !playing && downloads.is_idle()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bohca_core::downloads::{Edition, Part};

    fn game(folder: &Path) -> Placed {
        Placed {
            source: Source::Itch,
            source_id: "7".into(),
            title: "Example".into(),
            folder: folder.into(),
            program: folder.join("game.exe"),
            arguments: vec![],
            page: "/uploads/1/download".into(),
            placed_at: 1,
            version: version("1", "a"),
            newer: None,
            looked_at: 0,
            left_out: Vec::new(),
        }
    }

    fn version(edition: &str, mark: &str) -> Version {
        Version {
            edition: edition.into(),
            mark: mark.into(),
            name: None,
        }
    }

    fn offer(version: Version) -> Offer {
        Offer {
            editions: vec![Edition {
                language: "Example".into(),
                parts: vec![Part {
                    page: "/uploads/1/download".into(),
                    ..Part::default()
                }],
                version,
                ..Edition::default()
            }],
        }
    }

    async fn end(care: &mut Care, db: &mut Database, tasks: &mut JoinSet<Task>) -> Result<News> {
        loop {
            let Task::Cared(result) = tasks.join_next().await.context("a task")?? else {
                anyhow::bail!("another task");
            };
            let news = care.ended(result, db, tasks)?;
            if care.running.is_none() {
                return Ok(news);
            }
        }
    }

    #[tokio::test]
    async fn a_game_is_checked_moved_and_uninstalled() -> Result<()> {
        let disk = tempfile::tempdir()?;
        let mut db = Database::open(&disk.path().join("library.sqlite3"))?;
        let mut tasks = JoinSet::new();
        let mut care = Care::new(disk.path(), &db, &mut tasks);
        let folder = disk.path().join("one/Game");
        std::fs::create_dir_all(&folder)?;
        std::fs::write(folder.join("game.exe"), "MZ")?;
        let paper = receipt(disk.path(), Source::Itch, "7");
        Receipt::of(&folder, &Pace::default())?.save(&paper)?;
        std::fs::write(folder.join("1.sav"), "mine")?;
        db.place(game(&folder))?;

        assert!(care.check(&game(&folder), &mut tasks)?);
        // One thing at a time.
        assert!(care.uninstall(&game(&folder), false, &mut tasks).is_err());
        let news = end(&mut care, &mut db, &mut tasks).await?;
        assert!(matches!(news, News::Tell(_)));

        let library = disk.path().join("two");
        care.relocate(&game(&folder), library.clone(), false, &mut tasks)?;
        let news = end(&mut care, &mut db, &mut tasks).await?;
        assert!(matches!(news, News::Rescan(_)));
        let moved = db.placed()?.remove(0);
        assert_eq!(moved.folder, library.join("Game"));
        assert_eq!(moved.program, library.join("Game").join("game.exe"));
        assert!(moved.program.is_file() && !folder.exists());

        std::fs::write(&moved.program, "XX")?;
        care.check(&moved, &mut tasks)?;
        let news = end(&mut care, &mut db, &mut tasks).await?;
        assert!(matches!(news, News::Fetch(_)));

        care.uninstall(&moved, false, &mut tasks)?;
        end(&mut care, &mut db, &mut tasks).await?;
        assert!(db.placed()?.is_empty());
        assert!(moved.folder.join("1.sav").exists() && !moved.program.exists());
        // Installing it again there is fine, but nothing else may go there.
        let free = |why| bohca_connectors::itch_downloads::is_free_for(&moved.folder, why, &paper);
        assert!(free(Why::Install));
        std::fs::remove_file(&paper)?;
        assert!(!free(Why::Install));
        Ok(())
    }

    #[tokio::test]
    async fn games_wait_in_line() -> Result<()> {
        let disk = tempfile::tempdir()?;
        let db = Database::open(&disk.path().join("library.sqlite3"))?;
        let mut tasks = JoinSet::new();
        let mut care = Care::new(disk.path(), &db, &mut tasks);
        let act = Act::Uninstall { everything: false };
        let of = |id: &str| (Source::Itch, id.to_owned());
        care.line_up(vec![of("7"), of("8"), of("9")], &act);
        // A second wish for the same game takes the place of the first.
        care.line_up(vec![of("7")], &Act::Move("D:/Games".into()));
        let (_, line) = care.progress().context("news")?;
        assert_eq!(line, [of("8"), of("9"), of("7")]);
        assert!(care.progress().is_none() && care.is_busy());

        assert_eq!(care.next_in_line(), Some((Source::Itch, "8".into(), act)));
        assert!(care.leave_line(Source::Itch, "8"));
        care.begin(&game(disk.path()), Doing::Moving, &mut tasks, |_| {
            Ok(Ended::Settled)
        })?;
        // Not while another is being worked on.
        assert_eq!(care.next_in_line(), None);
        care.stop(Source::Itch, "9");
        assert_eq!(care.line.len(), 1);
        care.skip_the_rest();
        assert!(care.line.is_empty());

        care.read_later(Source::Gog);
        assert_eq!(care.next_to_read(|_| true), None);
        assert_eq!(care.next_to_read(|_| false), Some(Source::Gog));
        assert_eq!(care.next_to_read(|_| false), None);
        Ok(())
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn a_linked_game_goes_with_its_link() -> Result<()> {
        let disk = tempfile::tempdir()?;
        let mut db = Database::open(&disk.path().join("library.sqlite3"))?;
        let mut tasks = JoinSet::new();
        let mut care = Care::new(disk.path(), &db, &mut tasks);
        let folder = disk.path().join("one/Game");
        std::fs::create_dir_all(&folder)?;
        std::fs::write(folder.join("game.exe"), "MZ")?;
        let paper = receipt(disk.path(), Source::Itch, "7");
        Receipt::of(&folder, &Pace::default())?.save(&paper)?;
        db.place(game(&folder))?;
        let library = disk.path().join("two");
        care.relocate(&game(&folder), library.clone(), true, &mut tasks)?;
        end(&mut care, &mut db, &mut tasks).await?;
        let known = db.placed()?.remove(0);
        assert_eq!(known.folder, folder);
        assert_eq!(shown(&db)?[0].folder, library.join("Game"));
        assert!(known.program.is_file() && library.join("Game/game.exe").is_file());

        // An update goes to the files, and the game is still known by its old place.
        let order = order(
            &known,
            "game".into(),
            &offer(version("1", "b")),
            Why::Update,
        )?;
        assert_eq!(order.folder, Some(library.join("Game")));
        assert_eq!(order.library, library);
        let mut new = game(&library.join("Game"));
        keep_link(&mut new, Some(&known));
        assert_eq!((&new.folder, &new.program), (&known.folder, &known.program));

        care.uninstall(&known, true, &mut tasks)?;
        end(&mut care, &mut db, &mut tasks).await?;
        assert!(folder.symlink_metadata().is_err() && !library.join("Game").exists());
        Ok(())
    }

    #[test]
    fn files_that_nobody_noted_are_not_deleted_unasked() -> Result<()> {
        let disk = tempfile::tempdir()?;
        let folder = disk.path().join("Game");
        std::fs::create_dir(&folder)?;
        std::fs::write(folder.join("game.exe"), "MZ")?;
        let paper = disk.path().join("none.json");
        assert!(uninstall(&folder, &paper, false, &Pace::default()).is_err());
        assert!(folder.join("game.exe").exists());
        uninstall(&folder, &paper, true, &Pace::default())?;
        assert!(!folder.exists());
        Ok(())
    }

    #[test]
    fn a_newer_version_is_told_once() -> Result<()> {
        let disk = tempfile::tempdir()?;
        let mut db = Database::open(&disk.path().join("library.sqlite3"))?;
        let mut care = Care::new(disk.path(), &db, &mut JoinSet::new());
        db.place(game(disk.path()))?;
        let mut look = |care: &mut Care, mark: &str| -> Result<(bool, Placed)> {
            let game = db.placed()?.remove(0);
            let found = care.compared(&game, &Ok(offer(version("1", mark))), &mut db)?;
            Ok((found, db.placed()?.remove(0)))
        };
        assert!(!look(&mut care, "a")?.0);
        let (told, noted) = look(&mut care, "b")?;
        assert!(told && noted.newer == Some(version("1", "b")) && noted.looked_at > 0);
        assert!(!look(&mut care, "b")?.0);
        assert!(look(&mut care, "c")?.0);
        // Its makers took the newer one back.
        assert_eq!(look(&mut care, "a")?.1.newer, None);
        Ok(())
    }

    #[test]
    fn games_are_looked_up_once_a_day_one_after_the_other() -> Result<()> {
        let disk = tempfile::tempdir()?;
        let mut db = Database::open(&disk.path().join("library.sqlite3"))?;
        let mut care = Care::new(disk.path(), &db, &mut JoinSet::new());
        db.place(Placed {
            looked_at: now(),
            left_out: Vec::new(),
            ..game(disk.path())
        })?;
        care.next_look = Instant::now();
        assert!(care.due(&db).is_none());
        db.change_placed(Source::Itch, "7", |game| game.looked_at -= LOOK_EVERY + 5)?;
        assert!(care.due(&db).is_none());
        care.next_look = Instant::now();
        let game = care.due(&db).context("due")?;
        care.next_look = Instant::now();
        assert!(care.due(&db).is_none());
        // Without a connection it waits longer.
        care.compared(&game, &Err(anyhow::anyhow!("away")), &mut db)?;
        assert!(care.next_look > Instant::now() + BETWEEN && !care.looking);
        Ok(())
    }
}
