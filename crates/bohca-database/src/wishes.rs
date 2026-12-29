//! The wish list, which goes along in backups and exports.

use crate::Database;
use anyhow::Result;
use bohca_core::wishes::Wish;
use rusqlite::{Connection, params};

/// One that cannot be read is left out.
pub(crate) fn read(conn: &Connection) -> Result<Vec<Wish>> {
    let mut query = conn.prepare_cached("SELECT data FROM wishes")?;
    let rows = query.query_map([], |r| r.get::<_, String>(0))?;
    let mut wishes = Vec::new();
    for row in rows {
        match serde_json::from_str::<Wish>(&row?) {
            Ok(wish) => wishes.push(wish),
            Err(error) => tracing::warn!(%error, "A wish could not be read"),
        }
    }
    Ok(wishes)
}

pub(crate) fn save(conn: &Connection, wish: &Wish) -> Result<()> {
    conn.prepare_cached(
        "INSERT INTO wishes(id,data) VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET data=excluded.data",
    )?
    .execute(params![wish.id, serde_json::to_string(wish)?])?;
    Ok(())
}

pub(crate) fn delete(conn: &Connection, id: &str) -> Result<()> {
    conn.execute("DELETE FROM wishes WHERE id=?1", [id])?;
    Ok(())
}

impl Database {
    /// Also those that were taken off.
    pub fn wishes(&self) -> Result<Vec<Wish>> {
        read(&self.conn)
    }

    pub fn save_wishes(&mut self, wishes: &[Wish]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for wish in wishes {
            save(&tx, wish)?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn delete_wish(&self, id: &str) -> Result<()> {
        delete(&self.conn, id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wishes_are_kept_and_go_along_in_exports() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut db = Database::open(&dir.path().join("one.sqlite3"))?;
        let wish = |id: &str| Wish {
            id: id.into(),
            title: "Boxes".into(),
            steam: Some(7),
            ..Default::default()
        };
        db.save_wishes(&[wish("a"), wish("b")])?;
        let mut newer = wish("a");
        newer.dropped = true;
        db.save_wishes(std::slice::from_ref(&newer))?;
        db.delete_wish("b")?;
        assert_eq!(db.wishes()?, std::slice::from_ref(&newer));
        let file = dir.path().join("export.json");
        db.export_json(&file)?;
        let mut other = Database::open(&dir.path().join("two.sqlite3"))?;
        other.import_json(&file)?;
        assert_eq!(other.wishes()?, [newer]);
        Ok(())
    }
}
