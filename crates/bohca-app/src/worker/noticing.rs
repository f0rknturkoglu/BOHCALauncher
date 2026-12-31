//! Fills the bell. That something cannot be kept there never stops the work it tells about.
use super::{Event, Wakeup, emit};
use anyhow::Result;
use bohca_core::{
    notices::{NewNotice, NoticeKind},
    t,
};
use bohca_database::Database;
use std::{collections::HashMap, sync::mpsc::SyncSender};

/// More games than this at once were read in, not played.
const MOST_GAMES: usize = 10;
/// A search for fewer missing things is not worth a word.
const LONG_SEARCH: usize = 10;

#[derive(Clone, Debug)]
pub enum Act {
    Keep(NewNotice),
    /// One of them, or all.
    Read(Option<i64>),
    /// One of them, or all that were read.
    Remove(Option<i64>),
    /// What it told about is over.
    Settle(String),
}

pub(super) fn act(db: &mut Database, act: &Act, events: &SyncSender<Event>, ctx: &Wakeup) {
    let done = match act {
        Act::Keep(notice) => db.add_notice(notice),
        Act::Read(id) => db.read_notices(*id),
        Act::Remove(id) => db.delete_notices(*id),
        Act::Settle(key) => db.settle_notice(key),
    };
    if let Err(error) = done {
        tracing::warn!(error = %format!("{error:#}"), "The bell could not be changed");
    }
    show(db, events, ctx);
}

pub(super) fn keep(
    db: &mut Database,
    notice: &NewNotice,
    events: &SyncSender<Event>,
    ctx: &Wakeup,
) {
    act(db, &Act::Keep(notice.clone()), events, ctx);
}

pub(super) fn show(db: &Database, events: &SyncSender<Event>, ctx: &Wakeup) {
    match db.notices() {
        Ok(notices) => emit(events, ctx, Event::Notices(notices)),
        Err(error) => {
            tracing::warn!(error = %format!("{error:#}"), "The bell could not be read");
        }
    }
}

/// How many achievements each copy had, to tell what is new.
#[derive(Default)]
pub(super) struct Unlocked(HashMap<String, u32>);

impl Unlocked {
    pub(super) fn known(db: &Database) -> Self {
        Self(count(db).unwrap_or_else(|error| {
            tracing::warn!(error = %format!("{error:#}"), "Achievements could not be counted");
            HashMap::new()
        }))
    }

    pub(super) fn changed(&mut self, db: &mut Database, events: &SyncSender<Event>, ctx: &Wakeup) {
        match self.news(db) {
            Ok(news) => {
                for notice in news {
                    keep(db, &notice, events, ctx);
                }
            }
            Err(error) => {
                tracing::warn!(error = %format!("{error:#}"), "Achievements could not be counted");
            }
        }
    }

    /// A list that is read for the first time tells of nothing new.
    fn news(&mut self, db: &Database) -> Result<Vec<NewNotice>> {
        let now = count(db)?;
        let before = std::mem::replace(&mut self.0, now);
        let more: HashMap<&str, u32> = (self.0.iter())
            .filter_map(|(copy, now)| {
                let more = now.checked_sub(*before.get(copy)?)?;
                (more > 0).then_some((copy.as_str(), more))
            })
            .collect();
        if more.is_empty() || more.len() > MOST_GAMES {
            return Ok(Vec::new());
        }
        Ok((db.library()?.into_iter())
            .filter_map(|game| {
                // Two copies of one game often count the same achievement.
                let count = (game.records.iter())
                    .filter_map(|copy| more.get(copy.id.as_str()))
                    .max()?;
                let text = t!(
                    "notifications.new_achievements",
                    title = game.title,
                    count = count
                );
                Some(NewNotice::new(NoticeKind::Achievement, text).about(Some(game.id)))
            })
            .collect())
    }
}

fn count(db: &Database) -> Result<HashMap<String, u32>> {
    Ok((db.known_achievements(None)?.into_iter())
        .map(|(copy, set)| (copy, set.progress.unlocked))
        .collect())
}

/// The search for missing pictures and information goes on in small batches; this tells
/// how all of them together have ended.
#[derive(Default)]
pub(super) struct Search {
    since: Option<i64>,
}

impl Search {
    pub(super) fn goes_on(&mut self, now: i64) {
        self.since.get_or_insert(now);
    }

    /// Nothing more was queued.
    pub(super) fn rests(&mut self, db: &mut Database, events: &SyncSender<Event>, ctx: &Wakeup) {
        let Some(since) = self.since else {
            return;
        };
        match ended(db, since) {
            Ok(None) => {}
            Ok(Some((found, missing))) => {
                self.since = None;
                if found > 0 && found + missing >= LONG_SEARCH {
                    let text = t!(
                        "notifications.search_ended",
                        found = found,
                        missing = missing
                    );
                    keep(db, &NewNotice::new(NoticeKind::Library, text), events, ctx);
                }
            }
            Err(error) => {
                self.since = None;
                tracing::warn!(error = %format!("{error:#}"), "The search could not be counted");
            }
        }
    }
}

/// How much was found since then and how much was not; nothing while it goes on.
fn ended(db: &Database, since: i64) -> Result<Option<(usize, usize)>> {
    let jobs = db.jobs()?;
    if (jobs.iter()).any(|job| matches!(job.state.as_str(), "pending" | "running")) {
        return Ok(None);
    }
    let count = |state: &str| {
        (jobs.iter())
            .filter(|job| job.available_at >= since && job.state == state)
            .count()
    };
    Ok(Some((count("completed"), count("failed"))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context;
    use bohca_core::{
        ArtworkKind, LaunchTarget,
        achievements::{Achievement, AchievementSet, Origin},
    };
    use std::sync::{Arc, mpsc};

    fn library() -> Result<(tempfile::TempDir, Database, String, String)> {
        let dir = tempfile::tempdir()?;
        let mut db = Database::open(&dir.path().join("library.sqlite3"))?;
        db.add_manual("Boxes", LaunchTarget::Steam { app_id: 7 })?;
        let game = db.library()?.remove(0);
        let copy = game.records[0].id.clone();
        Ok((dir, db, game.id, copy))
    }

    fn list(unlocked: usize) -> AchievementSet {
        AchievementSet {
            source: bohca_core::Source::Steam,
            source_id: "7".into(),
            origin: Origin::SteamClient,
            read_at: 1,
            items: (0..5)
                .map(|number| Achievement {
                    key: number.to_string(),
                    name: number.to_string(),
                    unlocked: number < unlocked,
                    ..Default::default()
                })
                .collect(),
        }
    }

    #[test]
    fn only_what_was_unlocked_since_is_news() -> Result<()> {
        let (_dir, mut db, game, copy) = library()?;
        let mut unlocked = Unlocked::known(&db);
        db.save_achievements(&copy, &list(2), "en", "a")?;
        assert_eq!(unlocked.news(&db)?, []);
        db.save_achievements(&copy, &list(4), "en", "b")?;
        let news = unlocked.news(&db)?;
        assert_eq!(news.len(), 1);
        assert_eq!(news[0].game.as_ref(), Some(&game));
        assert!(news[0].text.contains("Boxes") && news[0].text.contains('2'));
        assert_eq!(unlocked.news(&db)?, []);
        Ok(())
    }

    #[test]
    fn a_search_is_told_once_when_all_of_it_ended() -> Result<()> {
        let (_dir, mut db, game, _) = library()?;
        let (events, told) = mpsc::sync_channel(8);
        let ctx: Wakeup = Arc::new(|| {});
        let mut search = Search::default();
        db.enqueue_asset(&game, "artwork", ArtworkKind::Grid, None)?;
        search.goes_on(0);
        search.rests(&mut db, &events, &ctx);
        assert!(search.since.is_some(), "one is still waiting");
        assert_eq!(ended(&db, 0)?, None);
        let job = db.claim_job()?.context("a job")?;
        db.finish_job(&job, None)?;
        assert_eq!(ended(&db, 0)?, Some((1, 0)));
        search.rests(&mut db, &events, &ctx);
        assert!(search.since.is_none());
        assert!(told.try_recv().is_err(), "too little for a word");
        Ok(())
    }
}
