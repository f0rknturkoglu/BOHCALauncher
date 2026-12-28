use crate::Database;
use anyhow::Result;
use bohca_core::downloads::Download;
use rusqlite::params;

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
}

#[cfg(test)]
mod tests {
    use super::*;
    use bohca_core::{
        Source,
        downloads::{Part, State},
    };

    #[test]
    fn the_queue_is_the_same_after_a_restart() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("library.sqlite3");
        let make = |id: &str| Download {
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
        };
        let queue = vec![make("2"), make("1")];
        Database::open(&path)?.save_downloads(&queue)?;
        let mut again = Database::open(&path)?;
        assert_eq!(again.downloads()?, queue);
        again.save_downloads(&queue[1..])?;
        assert_eq!(again.downloads()?, queue[1..]);
        Ok(())
    }
}
