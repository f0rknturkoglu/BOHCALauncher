//! Asks Steam which languages its games speak and how they are played: fifty games with one
//! question, so that a large library takes some dozen of them.
use super::{Database, Duration, Instant, JoinSet, Providers, Result, Settings, Task, now};
use bohca_metadata::{
    facts::{FACTS_AT_ONCE, SteamFacts},
    series::{SERIES_AT_ONCE, SeriesOf},
};

const BETWEEN: Duration = Duration::from_secs(5);
const WHEN_DONE: Duration = Duration::from_secs(10 * 60);
const AFTER_TROUBLE: Duration = Duration::from_secs(30 * 60);
/// Games learn languages, though seldom.
const ASK_AGAIN: i64 = 60 * 24 * 60 * 60;

pub(super) enum Answer {
    Facts {
        asked: Vec<(String, u32)>,
        told: Result<Vec<SteamFacts>>,
    },
    Series {
        asked: Vec<String>,
        told: Result<Vec<Option<String>>>,
    },
}

#[derive(Default)]
pub(super) struct Facts {
    asking: bool,
    next: Option<Instant>,
}

impl Facts {
    pub(super) fn turn(
        &mut self,
        settings: &Settings,
        db: &Database,
        providers: &Providers,
        tasks: &mut JoinSet<Task>,
    ) -> Result<()> {
        let is_time = !self.asking && self.next.is_none_or(|at| Instant::now() >= at);
        if !is_time || settings.offline || settings.jobs_paused || !settings.automatic_metadata {
            return Ok(());
        }
        let asked = db.without_facts(now() - ASK_AGAIN, FACTS_AT_ONCE)?;
        if asked.is_empty() {
            return self.ask_for_series(db, providers, tasks);
        }
        self.asking = true;
        let providers = providers.clone();
        tasks.spawn(async move {
            let apps: Vec<u32> = asked.iter().map(|(_, app)| *app).collect();
            let told = providers.steam_facts(&apps).await;
            Task::Facts(Answer::Facts { asked, told })
        });
        Ok(())
    }

    fn ask_for_series(
        &mut self,
        db: &Database,
        providers: &Providers,
        tasks: &mut JoinSet<Task>,
    ) -> Result<()> {
        let games = db.without_series(now() - ASK_AGAIN, SERIES_AT_ONCE)?;
        if games.is_empty() {
            self.next = Some(Instant::now() + WHEN_DONE);
            return Ok(());
        }
        self.asking = true;
        let providers = providers.clone();
        tasks.spawn(async move {
            let (asked, games): (Vec<_>, Vec<_>) = (games.into_iter())
                .map(|(game, app, title)| (game, SeriesOf { app, title }))
                .unzip();
            let told = providers.series(&games).await;
            Task::Facts(Answer::Series { asked, told })
        });
        Ok(())
    }

    /// Returns whether something new is known.
    pub(super) fn answered(&mut self, answer: Answer, db: &mut Database) -> Result<bool> {
        self.asking = false;
        let stored = match answer {
            Answer::Facts { asked, told } => told.map(|told| store_facts(asked, &told, db)),
            Answer::Series { asked, told } => told.map(|told| {
                let found: Vec<_> = asked.into_iter().zip(told).collect();
                db.store_series(&found)?;
                Ok(found.iter().any(|(_, series)| series.is_some()))
            }),
        };
        match stored {
            Ok(stored) => {
                self.next = Some(Instant::now() + BETWEEN);
                stored
            }
            Err(error) => {
                self.next = Some(Instant::now() + AFTER_TROUBLE);
                tracing::warn!(error = %format!("{error:#}"), "Languages, play modes and series are not known yet");
                Ok(false)
            }
        }
    }
}

fn store_facts(asked: Vec<(String, u32)>, told: &[SteamFacts], db: &mut Database) -> Result<bool> {
    let facts: Vec<_> = (asked.into_iter())
        .filter_map(|(game, app)| {
            let told = told.iter().find(|told| told.app == app)?;
            Some((game, told.languages.clone(), told.modes.clone()))
        })
        .collect();
    db.store_facts(&facts)?;
    Ok(facts.iter().any(|(_, a, b)| !a.is_empty() || !b.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context;
    use bohca_core::{DiscoveredGame, Snapshot, SnapshotScope, Source, facts::Voice};

    #[test]
    fn facts_are_kept_and_not_asked_for_again() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut db = Database::open(&dir.path().join("library.sqlite3"))?;
        let game = |id: &str| DiscoveredGame {
            identities: Default::default(),
            source_id: id.into(),
            title: format!("Game {id}"),
            install_path: None,
            executable: None,
            launch: None,
            owned: true,
            subscription: false,
            imported_playtime_seconds: None,
        };
        let run = db.begin_sync(Source::Steam, SnapshotScope::Account)?;
        let snapshot = Snapshot {
            source: Source::Steam,
            scope: SnapshotScope::Account,
            games: vec![game("620"), game("70")],
            complete: true,
            warnings: vec![],
        };
        db.apply_snapshot(run, &snapshot)?;
        let asked = db.without_facts(0, 50)?;
        assert_eq!(asked.len(), 2);
        let told = |app, languages: &str| SteamFacts {
            app,
            languages: languages.into(),
            modes: String::new(),
        };
        let mut facts = Facts::default();
        let answer = Answer::Facts {
            asked,
            told: Ok(vec![told(620, "tr=is"), told(70, "")]),
        };
        assert!(facts.answered(answer, &mut db)?);
        // Also the one of which nothing is known.
        assert!(db.without_facts(0, 50)?.is_empty());
        let asked: Vec<_> = (db.without_series(0, 50)?.into_iter())
            .map(|(game, ..)| game)
            .collect();
        assert_eq!(asked.len(), 2);
        let told = Ok(vec![Some("Boxes".to_owned()), None]);
        let first = asked[0].clone();
        assert!(facts.answered(Answer::Series { asked, told }, &mut db)?);
        assert!(db.without_series(0, 50)?.is_empty());
        db.store_sizes(&[(first.clone(), 5)])?;

        let library = db.library()?;
        for game in &library {
            let is_first = game.id == first;
            assert_eq!(game.series(), is_first.then_some("Boxes"));
            // It is not installed, so it takes nothing.
            assert_eq!(game.size_on_disk(), None);
        }
        let speaks = |id: &str| {
            let game = (library.iter()).find(|g| g.records.iter().any(|r| r.source_id == id));
            Ok::<_, anyhow::Error>(game.context("no game")?.speaks("tr", Voice::Interface))
        };
        assert_eq!(speaks("620")?, Some(true));
        assert_eq!(speaks("70")?, None);
        // Words of their own do not count as information about the game.
        assert!(library.iter().all(|g| !g.has_structured_information()));
        Ok(())
    }
}
