use crate::Database;
use anyhow::Result;
use bohca_core::{
    Source,
    downloads::{Download, Placed},
};
use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;

impl Database {
    /// In the order of the queue. What cannot be read any more is left out.
    pub fn downloads(&self) -> Result<Vec<Download>> {
        let mut query = self
            .conn
            .prepare("SELECT data FROM downloads ORDER BY position,id")?;
        let rows = query.query_map([], |r| r.get::<_, String>(0))?;
        let mut all = Vec::new();
        for row in rows {
            if let Ok(download) = serde_json::from_str(&row?) {
                all.push(download);
            }
        }
        Ok(all)
    }

    /// Stores the whole queue in its order.
    pub fn save_downloads(&mut self, all: &[Download]) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM downloads", [])?;
        for (position, d) in all.iter().enumerate() {
            tx.execute(
                "INSERT INTO downloads(id,source,source_id,position,data) VALUES(?1,?2,?3,?4,?5)",
                params![
                    d.id,
                    d.source.key(),
                    d.source_id,
                    position as i64,
                    serde_json::to_string(d)?
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The games that BOHCA installed.
    pub fn placed(&self) -> Result<Vec<Placed>> {
        let text: Option<String> = self
            .conn
            .query_row("SELECT value FROM settings WHERE key='placed'", [], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(text
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default())
    }

    /// Remembers one, in place of an earlier one of the same store copy.
    pub fn place(&mut self, new: Placed) -> Result<()> {
        let mut all = self.placed()?;
        all.retain(|p| !p.is(new.source, &new.source_id));
        all.push(new);
        keep(&self.conn, &all)
    }

    /// Changes what is remembered about one, if there is such a game.
    pub fn change_placed(
        &mut self,
        source: Source,
        source_id: &str,
        change: impl FnOnce(&mut Placed),
    ) -> Result<()> {
        let mut all = self.placed()?;
        if let Some(game) = all.iter_mut().find(|p| p.is(source, source_id)) {
            change(game);
            keep(&self.conn, &all)?;
        }
        Ok(())
    }

    /// Notes that a game lies in another folder now. The next scan finds it there.
    pub fn move_placed(&mut self, source: Source, source_id: &str, to: &Path) -> Result<()> {
        let mut all = self.placed()?;
        let Some(game) = all.iter_mut().find(|p| p.is(source, source_id)) else {
            return Ok(());
        };
        let from = std::mem::replace(&mut game.folder, to.to_owned());
        if let Ok(program) = game.program.strip_prefix(&from) {
            game.program = to.join(program);
        }
        let tx = self.conn.transaction()?;
        no_longer_in(&tx, source, source_id, &from)?;
        keep(&tx, &all)?;
        tx.commit()?;
        Ok(())
    }

    /// Forgets a game that was uninstalled, even if some of its files stay.
    pub fn forget_placed(&mut self, source: Source, source_id: &str) -> Result<()> {
        self.forget(|game| game.is(source, source_id))
    }

    /// Forgets those whose folder was deleted, so that they can be installed again. A scan of
    /// itch.io cannot tell that by itself when the itch app is missing.
    pub fn forget_deleted(&mut self) -> Result<()> {
        self.forget(Placed::is_gone)
    }

    fn forget(&mut self, which: impl Fn(&Placed) -> bool) -> Result<()> {
        let (gone, left): (Vec<_>, Vec<_>) = self.placed()?.into_iter().partition(which);
        if gone.is_empty() {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        for game in gone {
            no_longer_in(&tx, game.source, &game.source_id, &game.folder)?;
        }
        keep(&tx, &left)?;
        tx.commit()?;
        Ok(())
    }
}

fn no_longer_in(conn: &Connection, source: Source, source_id: &str, folder: &Path) -> Result<()> {
    conn.execute(
        "UPDATE installations SET present=0 WHERE path=?1 AND catalog_id IN (SELECT id FROM catalog_entries WHERE source=?2 AND source_id=?3)",
        params![folder.to_string_lossy(), source.key(), source_id],
    )?;
    Ok(())
}

fn keep(conn: &Connection, placed: &[Placed]) -> Result<()> {
    conn.execute(
        "INSERT INTO settings VALUES('placed',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        [serde_json::to_string(placed)?],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use bohca_core::{
        DiscoveredGame, Snapshot, SnapshotScope,
        downloads::{Part, State},
    };

    #[test]
    fn the_queue_is_the_same_after_a_restart() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("library.sqlite3");
        let make = |id: &str| Download {
            left_out: Vec::new(),
            id: id.into(),
            source: Source::Gog,
            source_id: format!("10{id}"),
            game: "game".into(),
            title: "Örnek".into(),
            language: "English".into(),
            library: r"D:\Games".into(),
            parts: vec![Part {
                label: "Örnek".into(),
                page: "/downlink/ornek/en1installer0".into(),
                about: 5,
                ..Part::default()
            }],
            files: vec![],
            quiet: true,
            install: true,
            state: State::Paused,
            problem: None,
            sign_in: false,
            size: 5,
            done: 2,
            added_at: 1,
            why: Default::default(),
            folder: None,
            version: Default::default(),
        };
        let queue = vec![make("2"), make("1")];
        Database::open(&path)?.save_downloads(&queue)?;
        let mut again = Database::open(&path)?;
        assert_eq!(again.downloads()?, queue);
        again.save_downloads(&queue[1..])?;
        assert_eq!(again.downloads()?, queue[1..]);
        Ok(())
    }

    #[test]
    fn a_placed_game_is_remembered_once() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let mut db = Database::open(&folder.path().join("library.sqlite3"))?;
        let settings = db.settings()?;
        let make = |id: &str, folder: &str| Placed {
            source: Source::Itch,
            source_id: id.into(),
            title: "Örnek".into(),
            folder: folder.into(),
            program: format!("{folder}/game.exe").into(),
            arguments: vec![],
            page: "/uploads/1/download".into(),
            placed_at: 1,
            version: Default::default(),
            newer: None,
            looked_at: 0,
            left_out: Vec::new(),
        };
        db.place(make("1", "D:/Old"))?;
        db.place(make("2", "D:/Other"))?;
        db.place(make("1", "D:/New"))?;
        assert_eq!(db.placed()?, [make("2", "D:/Other"), make("1", "D:/New")]);
        db.save_settings(&settings)?;
        assert_eq!(db.placed()?.len(), 2);
        Ok(())
    }

    #[test]
    fn a_deleted_game_can_be_installed_again() -> Result<()> {
        let place = tempfile::tempdir()?;
        let mut db = Database::open(&place.path().join("library.sqlite3"))?;
        let make = |id: &str, folder: std::path::PathBuf| Placed {
            source: Source::Itch,
            source_id: id.into(),
            title: "Örnek".into(),
            program: folder.join("game.exe"),
            folder,
            arguments: vec![],
            page: "/uploads/1/download".into(),
            placed_at: 1,
            version: Default::default(),
            newer: None,
            looked_at: 0,
            left_out: Vec::new(),
        };
        let all = [
            make("1", place.path().join("Deleted")),
            make("2", place.path().join("There")),
            // On a drive that is not connected.
            make("3", place.path().join("drive").join("Away")),
        ];
        std::fs::create_dir(&all[1].folder)?;
        let games = all.iter().map(|p| DiscoveredGame {
            identities: Default::default(),
            source_id: p.source_id.clone(),
            title: p.title.clone(),
            install_path: Some(p.folder.clone()),
            executable: Some(p.program.clone()),
            launch: None,
            owned: false,
            subscription: false,
            imported_playtime_seconds: None,
        });
        let snapshot = Snapshot {
            source: Source::Itch,
            scope: SnapshotScope::Local,
            games: games.collect(),
            complete: false,
            warnings: vec![],
        };
        let run = db.begin_sync(Source::Itch, SnapshotScope::Local)?;
        db.apply_snapshot(run, &snapshot)?;
        for game in all.clone() {
            db.place(game)?;
        }
        db.forget_deleted()?;
        assert_eq!(db.placed()?, all[1..]);
        let present: Vec<String> = db
            .conn
            .prepare("SELECT c.source_id FROM installations i JOIN catalog_entries c ON c.id=i.catalog_id WHERE i.present=1 ORDER BY 1")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        assert_eq!(present, ["2", "3"]);
        // Uninstalled, though its saves are still there.
        db.change_placed(Source::Itch, "2", |game| game.looked_at = 5)?;
        assert_eq!(db.placed()?[0].looked_at, 5);
        let present = |db: &Database, id: &str| -> Result<bool> {
            Ok(db.conn.query_row("SELECT EXISTS(SELECT 1 FROM installations i JOIN catalog_entries c ON c.id=i.catalog_id WHERE i.present=1 AND c.source_id=?1)", [id], |r| r.get(0))?)
        };
        assert!(present(&db, "2")?);
        let to = place.path().join("Moved");
        db.move_placed(Source::Itch, "2", &to)?;
        assert_eq!(db.placed()?[0].program, to.join("game.exe"));
        assert!(!present(&db, "2")?);
        db.forget_placed(Source::Itch, "2")?;
        assert_eq!(db.placed()?, all[2..]);
        Ok(())
    }
}
