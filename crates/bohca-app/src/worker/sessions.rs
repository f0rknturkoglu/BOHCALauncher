//! Playtime sessions of the games that are running now, including ones from before a restart.
use super::{Arc, Database, HashMap, Instant, JoinSet, PathBuf, Result, Task, outside_play};
use bohca_platform_windows::{self as platform, PlayProgress, close_game::Programs};
use std::{process::Child, time::Duration};

/// A crash loses at most this much. A normal close saves once more.
const SAVE_EVERY: Duration = Duration::from_secs(10);
/// A game that ran this long and has no program for that long was closed. Starters that hand
/// over to the game do so much earlier, but some games start themselves again.
const LONG_ENOUGH: i64 = 60;
const GONE: i64 = 3;

struct Live {
    session: String,
    progress: Arc<PlayProgress>,
    folders: Vec<PathBuf>,
    child: Option<u32>,
    outside: bool,
    started: i64,
    told_gone: bool,
}

/// Games whose processes are being followed, by game id. Another launch joins that session.
#[derive(Default)]
pub struct Sessions {
    live: HashMap<String, Live>,
    changed: bool,
    saved: Option<Instant>,
}

/// What to follow, and where it came from.
pub struct Start {
    pub game: String,
    pub session: String,
    /// Not started from BOHCA.
    pub outside: bool,
    pub child: Option<Child>,
    pub folders: Vec<PathBuf>,
}

impl Sessions {
    pub fn is_followed(&self, game: &str) -> bool {
        self.live.contains_key(game)
    }

    pub fn any(&self) -> bool {
        !self.live.is_empty()
    }

    /// Current live session seconds, idle seconds, and watched folders for a running game.
    pub fn live_info(&self, game: &str) -> Option<(i64, i64, Vec<PathBuf>)> {
        let live = self.live.get(game)?;
        Some((
            live.progress.played(),
            live.progress.idle(),
            live.folders.clone(),
        ))
    }

    /// What has to be closed for the game to be over.
    pub fn programs(&self, game: &str) -> Option<Programs> {
        let live = self.live.get(game)?;
        Some(Programs {
            folders: live.folders.clone(),
            child: live.child,
        })
    }

    /// Counts the time of a game no longer, or again.
    pub fn pause(&self, game: &str, paused: bool) {
        if let Some(live) = self.live.get(game) {
            live.progress.pause(paused);
        }
    }

    pub fn paused(&self) -> Vec<String> {
        (self.live.iter())
            .filter(|(_, live)| live.progress.is_paused())
            .map(|(game, _)| game.clone())
            .collect()
    }

    /// When the session of a game began, in Unix seconds, and whether its end was told already.
    pub fn since(&self, game: &str) -> Option<(i64, bool)> {
        self.live
            .get(game)
            .map(|live| (live.started, live.told_gone))
    }

    /// Games from BOHCA that were closed just now. Their sessions go on for a while, in case
    /// another program of the game takes over.
    pub fn just_gone(&mut self) -> Vec<String> {
        let mut gone = Vec::new();
        for (game, live) in &mut self.live {
            let away = live.progress.absent() >= GONE && live.progress.played() >= LONG_ENOUGH;
            if away && !live.told_gone && !live.outside {
                gone.push(game.clone());
            }
            live.told_gone = away;
        }
        gone
    }

    /// The person closed it, so its session ends without waiting for a successor.
    pub fn closed(&self, game: &str) {
        if let Some(live) = self.live.get(game) {
            live.progress.close();
        }
    }

    /// The games that run, each with its folders.
    pub fn running(&self) -> Vec<(String, Vec<PathBuf>)> {
        (self.live.iter())
            .map(|(game, live)| (game.clone(), live.folders.clone()))
            .collect()
    }

    /// All folders across currently running games (used for preview anti-cheat checks).
    pub fn all_folders(&self) -> Vec<PathBuf> {
        self.live
            .values()
            .flat_map(|live| live.folders.iter().cloned())
            .collect()
    }

    /// The games that run now, if that is not what was told last.
    pub fn news(&mut self) -> Option<Vec<String>> {
        std::mem::take(&mut self.changed).then(|| self.live.keys().cloned().collect())
    }

    pub fn follow(&mut self, start: Start, tasks: &mut JoinSet<Task>) {
        self.follow_from(start, PlayProgress::default(), super::now(), tasks);
    }

    fn follow_from(
        &mut self,
        start: Start,
        progress: PlayProgress,
        started: i64,
        tasks: &mut JoinSet<Task>,
    ) {
        let Start {
            game,
            session,
            outside,
            child,
            folders,
        } = start;
        let progress = Arc::new(progress);
        self.changed = true;
        self.live.insert(
            game.clone(),
            Live {
                session: session.clone(),
                progress: progress.clone(),
                folders: folders.clone(),
                child: child.as_ref().map(Child::id),
                outside,
                started,
                told_gone: false,
            },
        );
        tasks.spawn(async move {
            let result = platform::observe_game(child, folders, &progress).await;
            Task::Session {
                game,
                session,
                outside,
                result,
            }
        });
    }

    /// Picks up the sessions that were open when BOHCA last closed. A game that kept running
    /// goes on counting; one that has closed since keeps the time saved until then.
    pub fn resume(&mut self, db: &Database, tasks: &mut JoinSet<Task>) -> Result<()> {
        let open = db.open_sessions()?;
        if open.is_empty() {
            return Ok(());
        }
        let mut places = places(db)?;
        for session in open {
            let folders = places.remove(&session.game).unwrap_or_default();
            if platform::runs_since(&folders, session.seen_at) {
                let missed = awake_since(session.awake_ms, session.seen_at);
                tracing::info!(missed, "Continuing a playtime session from before");
                let progress = PlayProgress::resumed(session.played + missed, session.idle);
                let start = Start {
                    game: session.game,
                    session: session.id,
                    outside: session.outside,
                    child: None,
                    folders,
                };
                self.follow_from(start, progress, session.started_at, tasks);
            } else if session.outside && !outside_play::is_play(Some(session.played)) {
                db.discard_session(&session.id)?;
            } else {
                db.close_open_session(&session.id)?;
            }
        }
        self.save(db)
    }

    pub fn save_if_due(&mut self, db: &Database) -> Result<()> {
        if self.live.is_empty() || self.saved.is_some_and(|t| t.elapsed() < SAVE_EVERY) {
            return Ok(());
        }
        self.save(db)
    }

    pub fn save(&mut self, db: &Database) -> Result<()> {
        self.saved = Some(Instant::now());
        let awake = platform::awake_ms();
        for live in self.live.values() {
            let (played, idle) = (live.progress.played(), live.progress.idle());
            // After a restart the time in between is added, but not if it was not to be counted.
            let awake = awake.filter(|_| !live.progress.is_paused());
            db.save_session(&live.session, played, idle, awake)?;
        }
        Ok(())
    }

    /// Stores how a session ended. Returns whether the game was never seen running.
    pub fn finish(
        &mut self,
        db: &Database,
        game: &str,
        session: &str,
        outside: bool,
        result: Result<Option<i64>>,
    ) -> Result<bool> {
        self.changed = true;
        let idle = self.live.remove(game).map_or(0, |l| l.progress.idle());
        match result {
            Ok(seconds) if outside && !outside_play::is_play(seconds) => {
                db.discard_session(session)?;
            }
            Ok(Some(seconds)) => db.end_session(session, Some(seconds), idle)?,
            Ok(None) => {
                db.session_not_observed(session)?;
                return Ok(true);
            }
            Err(error) => {
                db.end_session(session, None, 0)?;
                return Err(error);
            }
        }
        Ok(false)
    }
}

/// Where each game's programs lie, by game id.
pub fn places(db: &Database) -> Result<HashMap<String, Vec<PathBuf>>> {
    let locations = db.game_locations()?;
    let programs = locations
        .executables
        .into_iter()
        .map(|(game, path)| (game, platform::place_of_executable(&path)));
    let mut places = HashMap::<String, Vec<PathBuf>>::new();
    for (game, folder) in locations.folders.into_iter().chain(programs) {
        places.entry(game).or_default().push(folder);
    }
    Ok(places)
}

/// Seconds since the last save, without the time the PC slept. Only meaningful while the PC
/// has not been restarted. Never more than the calendar says; unknown counts as nothing.
fn awake_since(saved_ms: Option<i64>, seen_at: i64) -> i64 {
    let (Some(before), Some(now)) = (saved_ms, platform::awake_ms()) else {
        return 0;
    };
    let by_calendar = super::now() - seen_at;
    ((now - before) / 1000).min(by_calendar).max(0)
}
