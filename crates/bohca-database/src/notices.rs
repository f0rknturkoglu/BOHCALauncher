//! What the bell keeps, the newest first.

use crate::{Database, now};
use anyhow::Result;
use bohca_core::notices::{MOST_KEPT, NewNotice, Notice, NoticeKind};
use rusqlite::params;

impl Database {
    pub fn notices(&self) -> Result<Vec<Notice>> {
        let mut query = self.conn.prepare_cached(
            "SELECT id,kind,text,game_id,key,at,read FROM notices ORDER BY at DESC,id DESC",
        )?;
        let rows = query.query_map([], |r| {
            Ok((
                r.get::<_, String>(1)?,
                Notice {
                    id: r.get(0)?,
                    kind: NoticeKind::Problem,
                    text: r.get(2)?,
                    game: r.get(3)?,
                    key: r.get(4)?,
                    at: r.get(5)?,
                    read: r.get(6)?,
                },
            ))
        })?;
        let mut notices = Vec::new();
        for row in rows {
            let (kind, notice) = row?;
            // A newer BOHCA may know more kinds.
            if let Some(kind) = NoticeKind::from_key(&kind) {
                notices.push(Notice { kind, ..notice });
            }
        }
        Ok(notices)
    }

    /// A problem that comes again counts as new. That a sign-in is needed is told once, until
    /// it worked again.
    pub fn add_notice(&mut self, notice: &NewNotice) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO notices(kind,text,game_id,key,at) VALUES(?1,?2,(SELECT id FROM games WHERE id=?3),?4,?5)
             ON CONFLICT(key) DO UPDATE SET at=excluded.at,read=0 WHERE excluded.kind<>'sign_in'",
            params![notice.kind.key(), notice.text, notice.game, notice.key, now()],
        )?;
        tx.execute(
            "DELETE FROM notices WHERE id NOT IN(SELECT id FROM notices ORDER BY at DESC,id DESC LIMIT ?1)",
            [MOST_KEPT as i64],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// One of them, or all.
    pub fn read_notices(&self, id: Option<i64>) -> Result<()> {
        self.conn.execute(
            "UPDATE notices SET read=1 WHERE read=0 AND (?1 IS NULL OR id=?1)",
            [id],
        )?;
        Ok(())
    }

    /// One of them, or all that were read.
    pub fn delete_notices(&self, id: Option<i64>) -> Result<()> {
        self.conn.execute(
            "DELETE FROM notices WHERE id=?1 OR (?1 IS NULL AND read=1)",
            [id],
        )?;
        Ok(())
    }

    /// What it told about is over.
    pub fn settle_notice(&self, key: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM notices WHERE key=?1", [key])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_are_kept_read_and_taken_away() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut db = Database::open(&dir.path().join("one.sqlite3"))?;
        db.add_notice(&NewNotice::new(NoticeKind::Library, "Three new games"))?;
        // A game that is gone by now does not keep the word about it away.
        db.add_notice(
            &NewNotice::new(NoticeKind::Game, "Boxes is ready").about(Some("gone".into())),
        )?;
        let notices = db.notices()?;
        assert_eq!(notices.len(), 2);
        assert_eq!(notices[0].text, "Boxes is ready");
        assert_eq!(notices[0].game, None);
        assert!(notices.iter().all(|notice| !notice.read));
        db.read_notices(Some(notices[0].id))?;
        let unread = |db: &Database| -> Result<Vec<String>> {
            Ok((db.notices()?.into_iter())
                .filter(|notice| !notice.read)
                .map(|notice| notice.text)
                .collect())
        };
        assert_eq!(unread(&db)?, ["Three new games"]);
        db.delete_notices(None)?;
        assert_eq!(db.notices()?.len(), 1);
        db.read_notices(None)?;
        assert!(unread(&db)?.is_empty());
        db.delete_notices(None)?;
        assert!(db.notices()?.is_empty());
        Ok(())
    }

    #[test]
    fn the_same_again_is_no_second_entry() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut db = Database::open(&dir.path().join("one.sqlite3"))?;
        let (problem, sign_in) = (
            NewNotice::problem("The drive is full"),
            NewNotice::sign_in("epic", "Sign in to Epic again"),
        );
        for _ in 0..2 {
            db.add_notice(&problem)?;
            db.add_notice(&sign_in)?;
            db.read_notices(None)?;
        }
        db.add_notice(&problem)?;
        db.add_notice(&sign_in)?;
        let notices = db.notices()?;
        assert_eq!(notices.len(), 2);
        for notice in notices {
            assert_eq!(notice.read, notice.kind == NoticeKind::SignIn);
        }
        db.settle_notice(&bohca_core::notices::sign_in_key("epic"))?;
        assert_eq!(db.notices()?.len(), 1);
        for number in 0..MOST_KEPT + 5 {
            db.add_notice(&NewNotice::new(NoticeKind::Library, number.to_string()))?;
        }
        assert_eq!(db.notices()?.len(), MOST_KEPT);
        Ok(())
    }
}
