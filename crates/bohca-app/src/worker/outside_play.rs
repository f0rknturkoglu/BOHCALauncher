//! Opens a playtime session when a library game was started outside BOHCA.
use super::{Database, HashMap, HashSet, Instant, JoinSet, PathBuf, Result, Task, platform};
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
        playing: &mut HashSet<String>,
        tasks: &mut JoinSet<Task>,
    ) -> Result<bool> {
        let due = |last: Option<Instant>, every| last.is_none_or(|t| t.elapsed() >= every);
        if !due(self.looked, LOOK_EVERY) {
            return Ok(false);
        }
        self.looked = Some(Instant::now());
        if due(self.loaded, RELOAD_EVERY) {
            self.loaded = Some(Instant::now());
            let locations = db.game_locations()?;
            let mut games = locations.folders;
            games.extend(
                locations
                    .executables
                    .into_iter()
                    .map(|(game, path)| (game, platform::place_of_executable(&path))),
            );
            self.folders.clear();
            for (game, folder) in &games {
                self.folders
                    .entry(game.clone())
                    .or_default()
                    .push(folder.clone());
            }
            self.watcher.watch(games);
        }
        let mut opened = false;
        for game in self.watcher.look() {
            if playing.contains(&game) {
                continue;
            }
            let folders = self.folders.get(&game).cloned().unwrap_or_default();
            let session = db.start_session(&game, None, true)?;
            tracing::info!("Counting a game that was started outside BOHCA");
            playing.insert(game.clone());
            opened = true;
            tasks.spawn(async move {
                let result = platform::observe_game(None, folders).await;
                Task::Session {
                    game,
                    session,
                    outside: true,
                    result,
                }
            });
        }
        Ok(opened)
    }
}
