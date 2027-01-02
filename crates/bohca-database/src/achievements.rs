use crate::{Database, now};
use anyhow::{Result, ensure};
use bohca_core::{
    Source,
    achievements::{
        Achievement, AchievementSet, MOST_PINNED, Mark, Origin, Overview, Progress, RARE, Unlocked,
        replaces,
    },
    emulation::Platform,
    t,
};
use rusqlite::{Connection, OptionalExtension, Row, params};
use std::{collections::HashMap, path::PathBuf};

const LONGEST_TEXT: usize = 2048;
/// How many achievements the lists of the overview show.
const RECENT: i64 = 24;
const RAREST: i64 = 12;
/// The game of the copy `c` was not hidden.
const VISIBLE: &str =
    "NOT EXISTS(SELECT 1 FROM user_overrides h WHERE h.game_id=c.game_id AND h.field='hidden')";
const COLUMNS: &str = "a.key,a.name,a.description,a.hidden,a.icon,a.icon_locked,a.unlocked,a.unlocked_at,a.rarity,(SELECT m.mark FROM achievement_marks m WHERE m.catalog_id=a.catalog_id AND m.key=a.key)";
/// How many of the set `s` the person marked as unlocked. The store does not tell of them.
const BY_HAND: &str = "(SELECT count(*) FROM achievement_marks m JOIN achievements a USING(catalog_id,key) WHERE m.catalog_id=s.catalog_id AND m.mark='by_hand')";

/// What is known about the stored list of one store copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnownSet {
    pub origin: Origin,
    pub language: String,
    pub stamp: String,
    pub read_at: i64,
    pub rarity_at: Option<i64>,
    pub progress: Progress,
}

/// A copy in a store that has achievements at all.
#[derive(Clone, Debug)]
pub struct Copy {
    pub id: String,
    pub source: Source,
    pub source_id: String,
    /// Seconds, as the store tells it.
    pub played: Option<i64>,
    pub title: String,
    /// Epic's number for the game, which its parts share.
    pub namespace: Option<String>,
    /// When a session that BOHCA counted ended last.
    pub last_played: Option<i64>,
    /// The console and the file of a game for an emulator.
    pub console: Option<(Platform, PathBuf)>,
}

impl Database {
    pub fn copies_with_achievements(&self) -> Result<Vec<Copy>> {
        // What was played most is looked up first.
        let mut query = self.conn.prepare_cached("SELECT c.id,c.source,c.source_id,c.imported_playtime_seconds,c.title,(SELECT i.value FROM catalog_identity i WHERE i.catalog_id=c.id AND i.field='namespace'),(SELECT max(p.ended_at) FROM play_sessions p WHERE p.game_id=c.game_id),(SELECT i.value FROM catalog_identity i WHERE i.catalog_id=c.id AND i.field='platform'),(SELECT n.path FROM installations n WHERE n.catalog_id=c.id AND n.present=1) FROM catalog_entries c WHERE c.source IN('steam','gog','epic','ea','xbox','ubisoft','emulated') AND NOT EXISTS(SELECT 1 FROM catalog_identity i WHERE i.catalog_id=c.id AND i.field='content_type' AND i.value='dlc') ORDER BY c.imported_playtime_seconds DESC,c.id")?;
        let mut rows = query.query([])?;
        let mut copies = Vec::new();
        while let Some(r) = rows.next()? {
            let platform: Option<String> = r.get(7)?;
            let file: Option<String> = r.get(8)?;
            let platform = platform.and_then(|key| Platform::parse(&key));
            copies.push(Copy {
                id: r.get(0)?,
                source: Source::parse(&r.get::<_, String>(1)?)?,
                source_id: r.get(2)?,
                played: r.get(3)?,
                title: r.get(4)?,
                namespace: r.get(5)?,
                last_played: r.get(6)?,
                console: platform.zip(file.map(PathBuf::from)),
            });
        }
        Ok(copies)
    }

    /// The store copies of a game.
    pub fn copies_of(&self, game: &str) -> Result<Vec<(String, Source)>> {
        let mut query = self
            .conn
            .prepare_cached("SELECT id,source FROM catalog_entries WHERE game_id=?1")?;
        let rows = query.query_map([game], |r| Ok((r.get(0)?, r.get::<_, String>(1)?)))?;
        rows.map(|row| {
            let (id, source) = row?;
            Ok((id, Source::parse(&source)?))
        })
        .collect()
    }

    pub fn forget_achievements(&mut self, source: Source) -> Result<()> {
        let tx = self.conn.transaction()?;
        for table in ["achievements", "achievement_sets"] {
            tx.execute(
                &format!("DELETE FROM {table} WHERE catalog_id IN(SELECT id FROM catalog_entries WHERE source=?1)"),
                [source.key()],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn has_copy(&self, id: &str) -> Result<bool> {
        Ok(self
            .conn
            .prepare_cached("SELECT 1 FROM catalog_entries WHERE id=?1")?
            .exists([id])?)
    }

    /// Stores a list unless a better one is known. Shares of players that the new list does
    /// not have are kept. Returns whether anything a person sees may have changed.
    pub fn save_achievements(
        &mut self,
        catalog: &str,
        set: &AchievementSet,
        language: &str,
        stamp: &str,
    ) -> Result<bool> {
        let progress = set.progress();
        if let Some(known) = self.known_achievements(Some(catalog))?.remove(catalog)
            && !replaces((set.origin, progress), (known.origin, known.progress))
        {
            return Ok(false);
        }
        let tx = self.conn.transaction()?;
        let shares: HashMap<String, f32> = tx
            .prepare_cached(
                "SELECT key,rarity FROM achievements WHERE catalog_id=?1 AND rarity IS NOT NULL",
            )?
            .query_map([catalog], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        tx.prepare_cached("DELETE FROM achievements WHERE catalog_id=?1")?
            .execute([catalog])?;
        tx.prepare_cached("INSERT INTO achievement_sets(catalog_id,origin,language,stamp,read_at,unlocked,total) VALUES(?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(catalog_id) DO UPDATE SET origin=excluded.origin,language=excluded.language,stamp=excluded.stamp,read_at=excluded.read_at,unlocked=excluded.unlocked,total=excluded.total")?
            .execute(params![catalog,set.origin.key(),language,stamp,set.read_at,progress.unlocked,progress.total])?;
        let mut insert = tx.prepare_cached(
            "INSERT OR IGNORE INTO achievements VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
        )?;
        for (position, a) in set.items.iter().enumerate() {
            insert.execute(params![
                catalog,
                a.key,
                position as i64,
                short(&a.name),
                short(&a.description),
                a.hidden,
                short(&a.icon),
                short(&a.icon_locked),
                a.unlocked,
                a.unlocked_at,
                a.rarity.or_else(|| shares.get(&a.key).copied()),
            ])?;
        }
        drop(insert);
        // What the store tells by now needs no mark any more.
        tx.prepare_cached("DELETE FROM achievement_marks WHERE catalog_id=?1 AND key IN(SELECT key FROM achievements WHERE catalog_id=?1 AND unlocked=1)")?
            .execute([catalog])?;
        tx.prepare_cached("UPDATE achievements SET unlocked=1 WHERE catalog_id=?1 AND key IN(SELECT key FROM achievement_marks WHERE catalog_id=?1 AND mark='by_hand')")?
            .execute([catalog])?;
        count_again(&tx, catalog)?;
        tx.commit()?;
        Ok(true)
    }

    /// Notes something about an achievement, or takes the note away. Returns whether anything
    /// changed: what the store tells is unlocked needs no note.
    pub fn mark_achievement(
        &mut self,
        (source, source_id): (Source, &str),
        key: &str,
        mark: Option<Mark>,
    ) -> Result<bool> {
        let tx = self.conn.transaction()?;
        let known: Option<(String, bool, Option<String>)> = tx
            .query_row(
                "SELECT a.catalog_id,a.unlocked,(SELECT m.mark FROM achievement_marks m WHERE m.catalog_id=a.catalog_id AND m.key=a.key) FROM achievements a JOIN catalog_entries c ON c.id=a.catalog_id WHERE c.source=?1 AND c.source_id=?2 AND a.key=?3",
                params![source.key(), source_id, key],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((catalog, unlocked, before)) = known else {
            return Ok(false);
        };
        let before = before.as_deref().and_then(Mark::parse);
        if before == mark || (unlocked && before != Some(Mark::ByHand)) {
            return Ok(false);
        }
        if mark == Some(Mark::Pinned) {
            let pinned: i64 = tx.query_row(
                "SELECT count(*) FROM achievement_marks m JOIN achievements a USING(catalog_id,key) WHERE m.catalog_id=?1 AND m.mark='pinned'",
                [&catalog],
                |r| r.get(0),
            )?;
            ensure!(
                pinned < MOST_PINNED as i64,
                t!("achievements.three_at_most")
            );
        }
        match mark {
            Some(mark) => tx.execute(
                "INSERT OR REPLACE INTO achievement_marks VALUES(?1,?2,?3)",
                params![catalog, key, mark.key()],
            )?,
            None => tx.execute(
                "DELETE FROM achievement_marks WHERE catalog_id=?1 AND key=?2",
                params![catalog, key],
            )?,
        };
        // Without a time: nobody knows when it was, and no day should claim it.
        tx.execute(
            "UPDATE achievements SET unlocked=?3 WHERE catalog_id=?1 AND key=?2",
            params![catalog, key, mark == Some(Mark::ByHand)],
        )?;
        count_again(&tx, &catalog)?;
        tx.commit()?;
        Ok(true)
    }

    /// Shares of players in percent, by the name of the achievement inside the game.
    pub fn save_achievement_shares(
        &mut self,
        catalog: &str,
        shares: &HashMap<String, f32>,
    ) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "UPDATE achievement_sets SET rarity_at=?2 WHERE catalog_id=?1",
            params![catalog, now()],
        )?;
        for (key, share) in shares {
            tx.prepare_cached("UPDATE achievements SET rarity=?3 WHERE catalog_id=?1 AND key=?2")?
                .execute(params![catalog, key, share])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// By store copy; all of them or one. Only what the stores tell is counted.
    pub fn known_achievements(&self, catalog: Option<&str>) -> Result<HashMap<String, KnownSet>> {
        let mut known = HashMap::new();
        let mut query = self.conn.prepare_cached(&format!("SELECT catalog_id,origin,language,stamp,read_at,rarity_at,unlocked-{BY_HAND},total FROM achievement_sets s WHERE ?1 IS NULL OR catalog_id=?1"))?;
        let mut rows = query.query([catalog])?;
        while let Some(r) = rows.next()? {
            // A newer BOHCA may know more sources.
            let Some(origin) = Origin::parse(&r.get::<_, String>(1)?) else {
                continue;
            };
            let set = KnownSet {
                origin,
                language: r.get(2)?,
                stamp: r.get(3)?,
                read_at: r.get(4)?,
                rarity_at: r.get(5)?,
                progress: Progress {
                    unlocked: r.get(6)?,
                    total: r.get(7)?,
                },
            };
            known.insert(r.get(0)?, set);
        }
        Ok(known)
    }

    /// The lists of every copy of a game, the furthest one first.
    pub fn achievements(&self, game: &str) -> Result<Vec<AchievementSet>> {
        let copies: Vec<(String, String, String, String, i64)> = self
            .conn
            .prepare_cached("SELECT c.id,c.source,c.source_id,s.origin,s.read_at FROM achievement_sets s JOIN catalog_entries c ON c.id=s.catalog_id WHERE c.game_id=?1 AND s.total>0 ORDER BY CAST(s.unlocked AS REAL)/s.total DESC,c.source")?
            .query_map([game], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut sets = Vec::new();
        for (catalog, source, source_id, origin, read_at) in copies {
            let Some(origin) = Origin::parse(&origin) else {
                continue;
            };
            let items = self
                .conn
                .prepare_cached(&format!(
                    "SELECT {COLUMNS} FROM achievements a WHERE catalog_id=?1 ORDER BY position"
                ))?
                .query_map([catalog], |r| achievement(r, 0))?
                .collect::<rusqlite::Result<_>>()?;
            let mut set = AchievementSet {
                source: Source::parse(&source)?,
                source_id,
                origin,
                read_at,
                items,
            };
            set.sort();
            sets.push(set);
        }
        Ok(sets)
    }

    pub fn achievement_overview(&self) -> Result<Overview> {
        let list = |which: &str, limit: i64| -> Result<Vec<Unlocked>> {
            let found = self
                .conn
                .prepare_cached(&format!("SELECT c.game_id,{COLUMNS} FROM achievements a JOIN catalog_entries c ON c.id=a.catalog_id WHERE {VISIBLE} AND {which} LIMIT ?1"))?
                .query_map([limit], |r| {
                    Ok(Unlocked {
                        game: r.get(0)?,
                        achievement: achievement(r, 1)?,
                    })
                })?
                .collect::<rusqlite::Result<_>>()?;
            Ok(found)
        };
        let games = self.achievement_progress(true)?;
        let mut started: Vec<_> = (games.into_iter())
            .filter(|(_, progress)| progress.unlocked > 0)
            .collect();
        started.sort_by(|a, b| b.1.share().total_cmp(&a.1.share()).then(a.0.cmp(&b.0)));
        Ok(Overview {
            unlocked: started.iter().map(|(_, p)| p.unlocked).sum(),
            rare: self.conn.query_row(
                &format!("SELECT sum(rarity<?1) FROM achievements a JOIN catalog_entries c ON c.id=a.catalog_id WHERE a.unlocked=1 AND {VISIBLE}"),
                [RARE],
                |r| r.get(0),
            )?,
            recent: list("a.unlocked=1 AND a.unlocked_at>0 ORDER BY a.unlocked_at DESC", RECENT)?,
            pinned: list("a.unlocked=0 AND EXISTS(SELECT 1 FROM achievement_marks m WHERE m.catalog_id=a.catalog_id AND m.key=a.key AND m.mark='pinned') ORDER BY c.title,a.position", RECENT)?,
            rarest: list("a.unlocked=1 AND a.rarity>0 ORDER BY a.rarity,a.unlocked_at DESC", RAREST)?,
            games: started,
        })
    }

    /// `local` is the time of unlocking on the clock on the wall.
    pub(crate) fn rarest_between(
        &self,
        local: &str,
        days: &std::ops::RangeInclusive<i32>,
    ) -> Result<Option<Unlocked>> {
        let found = self
            .conn
            .prepare_cached(&format!("SELECT c.game_id,{COLUMNS} FROM achievements a JOIN catalog_entries c ON c.id=a.catalog_id WHERE a.unlocked=1 AND a.rarity>0 AND {local}/86400 BETWEEN ?1 AND ?2 AND {VISIBLE} ORDER BY a.rarity,a.unlocked_at LIMIT 1"))?
            .query_row([days.start(), days.end()], |r| {
                Ok(Unlocked {
                    game: r.get(0)?,
                    achievement: achievement(r, 1)?,
                })
            })
            .optional()?;
        Ok(found)
    }

    /// How many were unlocked in each game, the most first.
    pub(crate) fn unlocked_between(
        &self,
        local: &str,
        days: &std::ops::RangeInclusive<i32>,
    ) -> Result<Vec<(String, u32)>> {
        let mut query = self.conn.prepare_cached(&format!("SELECT c.game_id,count(*) n FROM achievements a JOIN catalog_entries c ON c.id=a.catalog_id WHERE a.unlocked=1 AND a.unlocked_at>0 AND {local}/86400 BETWEEN ?1 AND ?2 AND {VISIBLE} GROUP BY c.game_id ORDER BY n DESC,max(a.unlocked_at) DESC"))?;
        let found = query
            .query_map([days.start(), days.end()], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(found)
    }

    /// By game, the copy that is furthest.
    pub(crate) fn achievement_progress(
        &self,
        visible_only: bool,
    ) -> Result<HashMap<String, Progress>> {
        let mut games: HashMap<String, Progress> = HashMap::new();
        let mut query = self.conn.prepare_cached(&format!("SELECT c.game_id,s.unlocked,s.total FROM achievement_sets s JOIN catalog_entries c ON c.id=s.catalog_id WHERE s.total>0 AND (?1=0 OR {VISIBLE})"))?;
        let mut rows = query.query([visible_only])?;
        while let Some(r) = rows.next()? {
            let progress = Progress {
                unlocked: r.get(1)?,
                total: r.get(2)?,
            };
            let best = games.entry(r.get(0)?).or_insert(progress);
            if progress.share() > best.share() {
                *best = progress;
            }
        }
        Ok(games)
    }
}

fn achievement(r: &Row<'_>, at: usize) -> rusqlite::Result<Achievement> {
    Ok(Achievement {
        key: r.get(at)?,
        name: r.get(at + 1)?,
        description: r.get(at + 2)?,
        hidden: r.get(at + 3)?,
        icon: r.get(at + 4)?,
        icon_locked: r.get(at + 5)?,
        unlocked: r.get(at + 6)?,
        unlocked_at: r.get(at + 7)?,
        rarity: r.get(at + 8)?,
        mark: (r.get::<_, Option<String>>(at + 9)?).and_then(|mark| Mark::parse(&mark)),
    })
}

fn count_again(conn: &Connection, catalog: &str) -> Result<()> {
    conn.prepare_cached("UPDATE achievement_sets SET unlocked=(SELECT count(*) FROM achievements WHERE catalog_id=?1 AND unlocked=1) WHERE catalog_id=?1")?
        .execute([catalog])?;
    Ok(())
}

fn short(text: &str) -> &str {
    &text[..text.floor_char_boundary(LONGEST_TEXT)]
}
