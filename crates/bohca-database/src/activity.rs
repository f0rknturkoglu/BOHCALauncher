use crate::Database;
use anyhow::Result;
use bohca_core::activity::{Activity, Day, Played, Review, Unlock, date, day, day_of};
use rusqlite::params;

/// SQLite asks Windows for the time zone, with the rules that held at that time.
const LOCAL: &str = "CAST(strftime('%s',{},'unixepoch','localtime') AS INTEGER)";

fn local(column: &str) -> String {
    LOCAL.replace("{}", column)
}

impl Database {
    /// Today's date, where the person is.
    pub fn today(&self) -> Result<Day> {
        Ok(day_of(self.on_the_clock(&[None])?.remove(0)))
    }

    /// The times on the clock on the wall, with the summer time of then. Nothing is now.
    pub fn on_the_clock(&self, times: &[Option<i64>]) -> Result<Vec<i64>> {
        let time = local("COALESCE(?1,strftime('%s','now'))");
        let mut query = self.conn.prepare_cached(&format!("SELECT {time}"))?;
        (times.iter())
            .map(|at| Ok(query.query_row([at], |r| r.get(0))?))
            .collect()
    }

    /// Everything that was played on the given days. Only sessions BOHCA counted have a time.
    pub fn activity(&self, first: Day, last: Day) -> Result<Activity> {
        let mut activity = Activity {
            today: self.today()?,
            ..Default::default()
        };
        // Two days more, as a session may have begun on the day before and places differ
        // from UTC by up to 14 hours.
        let (from, to) = (
            (i64::from(first) - 2) * 86_400,
            (i64::from(last) + 2) * 86_400,
        );
        const VISIBLE: &str =
            "NOT EXISTS(SELECT 1 FROM user_overrides u WHERE u.game_id={} AND u.field='hidden')";
        let mut query = self.conn.prepare_cached(&format!(
            "SELECT game_id,started_at,{},duration_seconds FROM play_sessions s WHERE state IN('complete','running') AND duration_seconds>0 AND started_at BETWEEN ?1 AND ?2 AND {} ORDER BY started_at DESC,id",
            local("started_at"),
            VISIBLE.replace("{}", "s.game_id"),
        ))?;
        let mut rows = query.query(params![from, to])?;
        while let Some(r) = rows.next()? {
            let played = Played {
                game: r.get(0)?,
                started_at: r.get(1)?,
                started_local: r.get(2)?,
                seconds: r.get(3)?,
            };
            activity.add(&played);
            if (first..=last).contains(&day_of(played.started_local)) {
                activity.sessions.push(played);
            }
        }
        let mut query = self.conn.prepare_cached(&format!(
            "SELECT {} / 86400,count(*) FROM achievements a JOIN catalog_entries c ON c.id=a.catalog_id WHERE a.unlocked=1 AND a.unlocked_at BETWEEN ?1 AND ?2 AND {} GROUP BY 1",
            local("a.unlocked_at"),
            VISIBLE.replace("{}", "c.game_id"),
        ))?;
        let mut rows = query.query(params![from, to])?;
        while let Some(r) = rows.next()? {
            activity.days.entry(r.get(0)?).or_default().unlocked += r.get::<_, u32>(1)?;
        }
        let mut query = self.conn.prepare_cached(&format!(
            "SELECT c.game_id,a.unlocked_at,{} / 86400,a.name FROM achievements a JOIN catalog_entries c ON c.id=a.catalog_id WHERE a.unlocked=1 AND a.unlocked_at BETWEEN ?1 AND ?2 AND {} ORDER BY a.unlocked_at DESC,a.name",
            local("a.unlocked_at"),
            VISIBLE.replace("{}", "c.game_id"),
        ))?;
        let mut rows = query.query(params![from, to])?;
        while let Some(r) = rows.next()? {
            let unlock = Unlock {
                game: r.get(0)?,
                at: r.get(1)?,
                day: r.get(2)?,
                name: r.get(3)?,
            };
            if (first..=last).contains(&unlock.day) {
                activity.unlocked.push(unlock);
            }
        }
        // Two copies of a game often have the same one.
        let mut seen = std::collections::HashSet::new();
        (activity.unlocked).retain(|u| seen.insert((u.game.clone(), u.name.clone())));
        activity.days.retain(|day, _| (first..=last).contains(day));
        Ok(activity)
    }

    pub fn review(&self, year: i32) -> Result<Review> {
        let days = day(year, 1, 1)..=day(year, 12, 31);
        let activity = self.activity(*days.start(), *days.end())?;
        let mut review = Review::new(year, activity);
        review.rarest = self.rarest_between(&local("a.unlocked_at"), &days)?;
        review.unlocked_in = self.unlocked_between(&local("a.unlocked_at"), &days)?;
        Ok(review)
    }

    /// The years with something to look back on, the newest first.
    pub fn review_years(&self) -> Result<Vec<i32>> {
        let first: Option<i64> = self.conn.query_row(
            &format!("SELECT {} FROM (SELECT min(at) first FROM (SELECT min(started_at) at FROM play_sessions WHERE duration_seconds>0 UNION ALL SELECT min(unlocked_at) FROM achievements WHERE unlocked=1 AND unlocked_at>0))", local("first")),
            [],
            |r| r.get(0),
        )?;
        let this = date(self.today()?).0;
        let first = first
            .map_or(this, |at| date(day_of(at)).0)
            .clamp(1990, this);
        let mut years = vec![this];
        for year in (first..this).rev() {
            let days = (day(year, 1, 1), day(year, 12, 31));
            if !self.activity(days.0, days.1)?.days.is_empty() {
                years.push(year);
            }
        }
        Ok(years)
    }
}
