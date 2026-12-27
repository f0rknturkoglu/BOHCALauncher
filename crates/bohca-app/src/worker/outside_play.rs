//! Opens a playtime session when a library game was started outside BOHCA.
use super::{
    Database, HashMap, Instant, JoinSet, PathBuf, Result, Task, platform,
    sessions::{Sessions, Start, places},
};
use std::time::Duration;

const LOOK_EVERY: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 5 });
/// Newly installed games are watched after at most this long.
const RELOAD_EVERY: Duration = Duration::from_secs(30);
/// Anything shorter was an updater or a settings tool rather than play.
const MIN_SECONDS: i64 = if cfg!(test) { 3 } else { 30 };

pub fn is_play(seconds: Option<i64>) -> bool {
    seconds.is_some_and(|s| s >= MIN_SECONDS)
}

#[derive(Default)]
pub struct Watch {
    watcher: platform::GameWatcher,
    folders: HashMap<String, Vec<PathBuf>>,
    looked: Option<Instant>,
    loaded: Option<Instant>,
}

impl Watch {
    /// Returns whether a session was opened. Games already being followed are left alone.
    pub fn start_sessions(
        &mut self,
        db: &Database,
        sessions: &mut Sessions,
        tasks: &mut JoinSet<Task>,
    ) -> Result<bool> {
        let due = |last: Option<Instant>, every| last.is_none_or(|t| t.elapsed() >= every);
        if !due(self.looked, LOOK_EVERY) {
            return Ok(false);
        }
        self.looked = Some(Instant::now());
        if due(self.loaded, RELOAD_EVERY) {
            self.loaded = Some(Instant::now());
            self.folders = places(db)?;
            let all = self.folders.iter().flat_map(|(game, folders)| {
                folders.iter().map(|folder| (game.clone(), folder.clone()))
            });
            self.watcher.watch(all.collect());
        }
        let mut opened = false;
        for game in self.watcher.look() {
            if sessions.is_followed(&game) {
                continue;
            }
            let folders = self.folders.get(&game).cloned().unwrap_or_default();
            let session = db.start_session(&game, None, true)?;
            tracing::info!("Counting a game that was started outside BOHCA");
            opened = true;
            let start = Start {
                game,
                session,
                outside: true,
                child: None,
                folders,
            };
            sessions.follow(start, tasks);
        }
        Ok(opened)
    }
}
