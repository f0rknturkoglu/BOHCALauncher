//! Shares the library with the person's other PCs through a folder they chose.
//!
//! A round reads the files of the others, brings everything together in the database and writes
//! this PC's own file if that changed. Files are never touched on the worker's own thread.
use super::{Database, Duration, Instant, JoinSet, Path, PathBuf, Result, Task, now, saves};
use anyhow::Context;
use bohca_connectors::pc_folder::{self, Kept, PcFolder, Seen, Written};
use bohca_core::{
    Game,
    pc_sync::{Shared, SharedSaves},
    t,
};
use bohca_platform_windows::{FoundBy, save_travel::contents};
use std::{collections::BTreeMap, mem};

/// How often the files of the others are looked at. That only lists a small folder.
const LOOK: Duration = Duration::from_secs(60);
/// Changes made here are written soon, but several at once.
const SOON: Duration = Duration::from_secs(8);
/// Nothing may slow down a running game.
const WHILE_PLAYING: Duration = Duration::from_secs(10 * 60);
/// A drive that does not answer must not keep BOHCA from closing.
const LAST_WRITE: Duration = Duration::from_millis(1500);
/// How many saves of a game each PC keeps in the folder.
const KEPT_SAVES: usize = 3;

pub enum Act {
    /// Lets the person choose a folder.
    Choose,
    /// Uses the chosen folder: joins what is there or starts something new.
    Start {
        folder: PathBuf,
        password: String,
    },
    Now,
    /// Whether saves are shared as well.
    Saves(bool),
    Stop,
}

/// What the settings page shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub this_pc: String,
    pub folder: Option<PathBuf>,
    pub saves: bool,
    pub working: bool,
    pub synced_at: Option<i64>,
    pub trouble: Option<String>,
    /// The other PCs and when they last wrote, the newest first.
    pub others: Vec<(String, i64)>,
    /// A folder that was chosen, and whether PCs share something there already.
    pub chosen: Option<(PathBuf, bool)>,
}

/// Saves on another PC that differ from those here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Elsewhere {
    pub pc: String,
    pub saves: SharedSaves,
    /// They were written later than the ones here.
    pub newer: bool,
}

pub enum Done {
    Chosen(Option<(PathBuf, bool)>),
    Opened(Result<PcFolder>),
    Read {
        folder: PcFolder,
        seen: Seen,
        result: Result<(Vec<Written>, Option<anyhow::Error>)>,
    },
    Written(Result<String>),
    SavesShared(Result<Option<SharedSaves>>),
}

/// What a finished step means for the rest of BOHCA.
#[derive(Default)]
pub struct Effect {
    pub games_changed: bool,
    pub settings_changed: bool,
    pub wishes_changed: bool,
    pub notice: Option<String>,
}

struct Other {
    name: String,
    at: i64,
    saves: Vec<SharedSaves>,
}

pub struct PcSync {
    file: PathBuf,
    root: PathBuf,
    kept: Kept,
    open: Option<PcFolder>,
    seen: Seen,
    others: BTreeMap<String, Other>,
    busy: bool,
    /// The person asked for a round.
    asked: bool,
    /// The one that runs now was asked for.
    answering: bool,
    /// The last round did not work, so the next one waits.
    failed: bool,
    last: Option<Instant>,
    /// How much was written in the database when it was last compared.
    compared: Option<u64>,
    trouble: Option<String>,
    chosen: Option<(PathBuf, bool)>,
    told: Option<State>,
}

impl PcSync {
    pub(super) fn new(root: &Path) -> Self {
        let file = root.join("pc-sync.json");
        let name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".into());
        let kept = Kept::read(&file, &name);
        Self {
            file,
            root: root.to_path_buf(),
            kept,
            open: None,
            seen: Seen::new(),
            others: BTreeMap::new(),
            busy: false,
            asked: false,
            answering: false,
            failed: false,
            last: None,
            compared: None,
            trouble: None,
            chosen: None,
            told: None,
        }
    }

    fn keep(&self) -> Result<()> {
        self.kept.write(&self.file)
    }

    fn state(&self) -> State {
        let mut others: Vec<_> = (self.others.values())
            .map(|other| (other.name.clone(), other.at))
            .collect();
        others.sort_by_key(|(_, at)| -at);
        State {
            this_pc: self.kept.pc.name.clone(),
            folder: self.kept.folder.as_ref().map(|(path, _)| path.clone()),
            saves: self.kept.saves,
            // A quiet look at the folder every minute is not worth a word.
            working: self.busy && (self.open.is_none() || self.answering),
            synced_at: self.kept.synced_at,
            trouble: self.trouble.clone(),
            others,
            chosen: self.chosen.clone(),
        }
    }

    /// The state, if it is not what was told last.
    pub(super) fn news(&mut self) -> Option<State> {
        let state = self.state();
        (self.told.as_ref() != Some(&state)).then(|| {
            self.told = Some(state.clone());
            state
        })
    }

    pub(super) fn act(&mut self, act: Act, tasks: &mut JoinSet<Task>) -> Result<()> {
        match act {
            Act::Choose => {
                tasks.spawn_blocking(|| {
                    let chosen = test_folder().map_or_else(
                        || {
                            let title = t!("pc_sync.choose_a_folder");
                            rfd::FileDialog::new().set_title(title).pick_folder()
                        },
                        Some,
                    );
                    Task::PcSync(Done::Chosen(chosen.map(|folder| {
                        let exists = pc_folder::find(&folder).is_some();
                        (folder, exists)
                    })))
                });
            }
            Act::Start { folder, password } => {
                if self.busy || self.kept.folder.is_some() {
                    return Ok(());
                }
                self.busy = true;
                self.trouble = None;
                tasks.spawn_blocking(move || {
                    Task::PcSync(Done::Opened(match pc_folder::find(&folder) {
                        Some(there) => PcFolder::open(&there, &password),
                        None => PcFolder::create(&folder, &password),
                    }))
                });
            }
            Act::Now => {
                self.last = None;
                self.compared = None;
                self.asked = true;
            }
            Act::Saves(on) => {
                self.kept.saves = on;
                self.keep()?;
            }
            Act::Stop => {
                if let Some((path, id)) = self.kept.folder.take() {
                    #[cfg(not(test))]
                    super::platform::remove_secret(&pc_folder::secret_slot(&self.root, &id))?;
                    #[cfg(test)]
                    let _ = id;
                    tracing::info!(folder = %path.display(), "Syncing with other PCs was turned off");
                }
                self.open = None;
                self.seen.clear();
                self.others.clear();
                self.kept.synced_at = None;
                self.kept.written.clear();
                self.trouble = None;
                self.chosen = None;
                self.keep()?;
            }
        }
        Ok(())
    }

    /// Starts a round if it is time for one.
    pub(super) fn turn(&mut self, writes: u64, playing: bool, tasks: &mut JoinSet<Task>) {
        let Some((path, id)) = self.kept.folder.clone() else {
            return;
        };
        let changed = self.compared.is_none_or(|compared| compared != writes);
        let wait = match changed {
            _ if self.asked => Duration::ZERO,
            _ if playing => WHILE_PLAYING,
            true if !self.failed => SOON,
            _ => LOOK,
        };
        if self.busy || self.last.is_some_and(|last| last.elapsed() < wait) {
            return;
        }
        self.busy = true;
        self.answering = mem::take(&mut self.asked);
        self.last = Some(Instant::now());
        let (open, mut seen) = (self.open.clone(), mem::take(&mut self.seen));
        let root = self.root.clone();
        tasks.spawn_blocking(move || {
            let folder = open.map_or_else(|| open_again(&root, &path, &id), Ok);
            Task::PcSync(match folder {
                Ok(folder) => {
                    let result = folder.read_pcs(&mut seen);
                    Done::Read {
                        folder,
                        seen,
                        result,
                    }
                }
                Err(error) => Done::Written(Err(error)),
            })
        });
    }

    pub(super) fn done(
        &mut self,
        done: Done,
        db: &mut Database,
        tasks: &mut JoinSet<Task>,
    ) -> Result<Effect> {
        let mut effect = Effect::default();
        match done {
            Done::Chosen(chosen) => self.chosen = chosen.or(self.chosen.take()),
            Done::Opened(result) => {
                self.ended();
                match result {
                    Ok(folder) => {
                        #[cfg(not(test))]
                        super::platform::save_secret(
                            &pc_folder::secret_slot(&self.root, &folder.id),
                            &folder.secret(),
                        )?;
                        self.kept.folder = Some((folder.path.clone(), folder.id.clone()));
                        self.kept.written.clear();
                        // Saves of another folder are not in this one. If this PC was here
                        // before, its own file knows which are.
                        self.kept.my_saves.clear();
                        self.keep()?;
                        self.open = Some(folder);
                        self.seen.clear();
                        self.chosen = None;
                        self.act(Act::Now, tasks)?;
                    }
                    Err(error) => self.trouble = Some(format!("{error:#}")),
                }
            }
            Done::Read {
                folder,
                seen,
                result,
            } => {
                // It may have been turned off meanwhile.
                if (self.kept.folder.as_ref()).is_none_or(|(_, id)| *id != folder.id) {
                    self.ended();
                    return Ok(effect);
                }
                self.seen = seen;
                match result.and_then(|(files, trouble)| {
                    self.trouble = trouble.map(|error| format!("{error:#}"));
                    self.exchange(files, db, &mut effect)
                }) {
                    Ok(Some(shared)) => self.write(folder.clone(), shared, tasks),
                    Ok(None) => self.finished(),
                    Err(error) => {
                        // What was read has to be read again.
                        self.seen.clear();
                        self.failed(&error);
                    }
                }
                self.open = Some(folder);
            }
            Done::Written(Ok(written)) => {
                self.finished();
                self.kept.written = written;
                self.keep()?;
            }
            Done::Written(Err(error)) => self.failed(&error),
            // It may have been turned off meanwhile.
            Done::SavesShared(_) if self.kept.folder.is_none() => {}
            Done::SavesShared(Ok(Some(saves))) => {
                let title = saves.title.clone();
                self.kept.my_saves.push(saves);
                self.tidy_saves(tasks);
                self.keep()?;
                self.act(Act::Now, tasks)?;
                effect.notice = Some(t!("pc_sync.saves_are_shared", title = title));
            }
            Done::SavesShared(Ok(None)) => {}
            Done::SavesShared(Err(error)) => {
                effect.notice = Some(t!(
                    "pc_sync.saves_not_shared",
                    error = format_args!("{error:#}")
                ));
            }
        }
        Ok(effect)
    }

    fn finished(&mut self) {
        self.kept.synced_at = Some(now());
        self.failed = false;
        self.ended();
    }

    fn ended(&mut self) {
        self.busy = false;
        self.answering = false;
    }

    fn failed(&mut self, error: &anyhow::Error) {
        tracing::warn!(error = %format!("{error:#}"), "Syncing with other PCs did not work");
        self.trouble = Some(format!("{error:#}"));
        self.open = None;
        self.compared = None;
        self.failed = true;
        self.ended();
    }

    /// Returns what this PC has to tell, unless nothing can have changed.
    fn exchange(
        &mut self,
        files: Vec<Written>,
        db: &mut Database,
        effect: &mut Effect,
    ) -> Result<Option<Shared>> {
        let mut others = Vec::new();
        for Written { at, shared } in files {
            if shared.pc.id == self.kept.pc.id {
                if self.kept.my_saves.is_empty() {
                    self.kept.my_saves = shared.saves;
                }
                continue;
            }
            let other = Other {
                name: shared.pc.name.clone(),
                at,
                saves: shared.saves.clone(),
            };
            // A copy that a cloud drive made of an older file does not hide the newer one.
            if (self.others.get(&shared.pc.id)).is_none_or(|known| known.at <= at) {
                self.others.insert(shared.pc.id.clone(), other);
            }
            others.push(shared);
        }
        if others.is_empty() && self.compared == Some(db.writes()) && !self.answering {
            return Ok(None);
        }
        let exchanged = db.exchange(&self.kept.pc, &others, now() * 1000)?;
        self.compared = Some(db.writes());
        effect.games_changed = exchanged.games_changed;
        effect.settings_changed = exchanged.settings_changed;
        effect.wishes_changed = exchanged.wishes_changed;
        if let Some(error) = exchanged.trouble {
            tracing::warn!(error = %format!("{error:#}"), "Something from another PC does not fit");
        }
        let mut shared = exchanged.shared;
        shared.saves = self.kept.my_saves.clone();
        Ok(Some(shared))
    }

    fn write(&self, folder: PcFolder, shared: Shared, tasks: &mut JoinSet<Task>) {
        let written = self.kept.written.clone();
        tasks.spawn_blocking(move || {
            Task::PcSync(Done::Written(write_if_new(&folder, &shared, &written)))
        });
    }

    /// Writes what was changed just before closing.
    pub(super) async fn last_write(&mut self, db: &mut Database) {
        let Some(folder) = self.open.take().filter(|_| !self.busy) else {
            return;
        };
        self.answering = true;
        let shared = self.exchange(Vec::new(), db, &mut Effect::default());
        let Ok(Some(shared)) = shared else { return };
        let written = self.kept.written.clone();
        let write = tokio::task::spawn_blocking(move || write_if_new(&folder, &shared, &written));
        if let Ok(Ok(Ok(written))) = tokio::time::timeout(LAST_WRITE, write).await {
            self.kept.written = written;
            self.kept.synced_at = Some(now());
            if let Err(error) = self.keep() {
                tracing::warn!(%error, "The state of syncing could not be kept");
            }
        }
    }

    /// Saves of these copies on other PCs, the newest of each PC.
    pub(super) fn saves_elsewhere(&self, copies: &[String]) -> Vec<(String, SharedSaves)> {
        let of_game = |saves: &&SharedSaves| saves.copies.iter().any(|c| copies.contains(c));
        (self.others.values())
            .filter_map(|other| {
                let newest = other.saves.iter().filter(of_game);
                let newest = newest.max_by_key(|saves| saves.made_at)?;
                Some((other.name.clone(), newest.clone()))
            })
            .collect()
    }

    pub(super) fn folder(&self) -> Option<PcFolder> {
        self.open.clone()
    }

    /// Puts the saves of a game into the folder if the person wants that and they are new.
    pub(super) fn share_saves(
        &self,
        game: Game,
        copies: Vec<String>,
        places: saves::Places,
        tasks: &mut JoinSet<Task>,
    ) {
        let Some(folder) = self.open.clone().filter(|_| self.kept.saves) else {
            return;
        };
        let mut known: Vec<String> = (self.saves_elsewhere(&copies).into_iter())
            .map(|(_, saves)| saves.digest)
            .collect();
        let mine = (self.kept.my_saves.iter())
            .filter(|saves| saves.copies.iter().any(|copy| copies.contains(copy)))
            .max_by_key(|saves| saves.made_at);
        known.extend(mine.map(|saves| saves.digest.clone()));
        tasks.spawn_blocking(move || {
            Task::PcSync(Done::SavesShared((|| {
                let found = places.find(&game)?;
                // A folder that only has the right name may be anything.
                let sure = matches!(
                    found.by,
                    FoundBy::KnownLocation | FoundBy::Chosen | FoundBy::Emulator
                );
                // A card with saves of other games would take theirs along.
                if !sure || found.files == 0 || found.with_others {
                    return Ok(None);
                }
                let contents = contents(&found.places, &game)?
                    .context(t!("pc_sync.saves_only_make_sense_here"))?;
                if known.contains(&contents.digest) {
                    return Ok(None);
                }
                pc_folder::pack(&folder, &game, copies, &found.places, now())
                    .with_context(|| game.title.clone())
                    .map(Some)
            })()))
        });
    }

    /// Forgets all but the newest saves of each game and removes their files.
    fn tidy_saves(&mut self, tasks: &mut JoinSet<Task>) {
        let mut old = Vec::new();
        let mut kept: Vec<SharedSaves> = Vec::new();
        let mut all = mem::take(&mut self.kept.my_saves);
        all.sort_by_key(|saves| -saves.made_at);
        for saves in all {
            let same_game = |other: &&SharedSaves| {
                (other.copies.iter()).any(|copy| saves.copies.contains(copy))
            };
            if kept.iter().filter(same_game).count() < KEPT_SAVES {
                kept.push(saves);
            } else {
                old.push(saves);
            }
        }
        self.kept.my_saves = kept;
        if let Some(folder) = self.open.clone().filter(|_| !old.is_empty()) {
            tasks.spawn_blocking(move || {
                let removed = old.iter().try_for_each(|saves| folder.remove_saves(saves));
                Task::PcSync(Done::SavesShared(removed.map(|()| None)))
            });
        }
    }
}

/// Stands in for the choice of a folder in a test window.
pub fn test_folder() -> Option<PathBuf> {
    let folder = cfg!(debug_assertions).then(|| std::env::var_os("BOHCA_TEST_SYNC_FOLDER"));
    folder.flatten().map(PathBuf::from)
}

fn open_again(root: &Path, path: &Path, id: &str) -> Result<PcFolder> {
    let secret = super::platform::read_secret(&pc_folder::secret_slot(root, id))?
        .context(t!("pc_sync.password_is_gone"))?;
    PcFolder::open_again(path, id, &secret)
}

/// Returns what tells this content from others.
fn write_if_new(folder: &PcFolder, shared: &Shared, written: &str) -> Result<String> {
    let digest = pc_folder::digest(shared)?;
    if digest != written || !folder.has_pc(&shared.pc.id) {
        folder.write_pc(shared)?;
    }
    Ok(digest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bohca_core::{
        LaunchTarget,
        edits::{Change, Edit},
    };
    use tempfile::TempDir;

    struct Computer {
        sync: PcSync,
        db: Database,
        tasks: JoinSet<Task>,
        game: String,
        _dir: TempDir,
    }

    impl Computer {
        fn new() -> Result<Self> {
            let dir = tempfile::tempdir()?;
            let mut db = Database::open(&dir.path().join("library.sqlite3"))?;
            let target = LaunchTarget::Steam { app_id: 1 };
            Ok(Self {
                sync: PcSync::new(dir.path()),
                game: db.add_manual("The Tower", target)?,
                db,
                tasks: JoinSet::new(),
                _dir: dir,
            })
        }

        /// Works until there is nothing to do. Returns whether games changed.
        async fn work(&mut self) -> Result<bool> {
            let mut changed = false;
            loop {
                self.sync.turn(self.db.writes(), false, &mut self.tasks);
                let Some(task) = self.tasks.join_next().await else {
                    return Ok(changed);
                };
                if let Task::PcSync(done) = task? {
                    let effect = self.sync.done(done, &mut self.db, &mut self.tasks)?;
                    changed |= effect.games_changed;
                }
            }
        }

        async fn start(&mut self, folder: &Path, password: &str) -> Result<()> {
            let (folder, password) = (folder.to_path_buf(), password.to_owned());
            self.sync
                .act(Act::Start { folder, password }, &mut self.tasks)?;
            self.work().await.map(drop)
        }

        async fn now(&mut self) -> Result<bool> {
            self.sync.act(Act::Now, &mut self.tasks)?;
            self.work().await
        }

        fn like(&mut self, favorite: bool) -> Result<()> {
            let games = vec![self.game.clone()];
            let edit = Edit::Favorite(favorite);
            self.db.edit_games(&[Change { games, edit }]).map(drop)
        }

        fn likes(&self) -> Result<bool> {
            Ok(self.db.library()?.iter().any(|game| game.favorite))
        }
    }

    #[tokio::test]
    async fn two_pcs_share_a_library_through_a_folder() -> Result<()> {
        let shared = tempfile::tempdir()?;
        let (mut a, mut b) = (Computer::new()?, Computer::new()?);
        // Both run on this PC, but they are two.
        assert_ne!(a.sync.kept.pc.id, b.sync.kept.pc.id);
        a.like(true)?;
        a.start(shared.path(), "a good password").await?;
        let state = a.sync.state();
        assert!(state.trouble.is_none() && state.synced_at.is_some() && !state.working);

        b.start(shared.path(), "a bad password").await?;
        let state = b.sync.state();
        assert!(state.trouble.is_some() && state.folder.is_none());
        assert!(!b.likes()?);
        b.start(shared.path(), "a good password").await?;
        assert!(b.likes()?);
        assert_eq!(b.sync.state().others.len(), 1);

        b.like(false)?;
        b.now().await?;
        assert!(a.now().await?);
        assert!(!a.likes()?);
        assert!(!b.now().await?);

        // Which saves are in the folder is known again after leaving and coming back.
        let saves = SharedSaves {
            file: "saves".into(),
            copies: vec!["steam:1".into()],
            title: "The Tower".into(),
            made_at: 1,
            changed_at: 1,
            files: 1,
            bytes: 1,
            digest: "digest".into(),
        };
        a.sync.kept.my_saves = vec![saves.clone()];
        a.now().await?;
        a.sync.act(Act::Stop, &mut a.tasks)?;
        a.start(shared.path(), "a good password").await?;
        assert_eq!(a.sync.kept.my_saves.first(), Some(&saves));
        b.now().await?;
        let elsewhere = b.sync.saves_elsewhere(&["steam:1".into()]);
        assert!(elsewhere.iter().any(|(_, there)| *there == saves));
        assert!(b.sync.saves_elsewhere(&["steam:2".into()]).is_empty());

        // What is done just before closing is there as well.
        a.like(true)?;
        a.sync.last_write(&mut a.db).await;
        assert!(b.now().await?);
        assert!(b.likes()?);

        // A folder that is gone is told and not made again.
        let moved = shared.path().join("elsewhere");
        let folder = b.sync.state().folder.context("folder")?;
        std::fs::rename(&folder, &moved)?;
        b.now().await?;
        assert!(b.sync.state().trouble.is_some() && !folder.exists());
        b.sync.act(Act::Stop, &mut b.tasks)?;
        assert!(b.sync.state().folder.is_none() && b.likes()?);
        assert!(moved.is_dir());
        Ok(())
    }
}
