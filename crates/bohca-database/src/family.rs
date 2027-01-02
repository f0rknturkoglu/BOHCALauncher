//! What a Steam Family shares with the person, kept apart from what they own.
use crate::Database;
use anyhow::Result;
use bohca_core::{DiscoveredGame, Snapshot, SnapshotScope, Source, family::SHARED};
use rusqlite::{OptionalExtension, params};
use std::collections::HashSet;

impl Database {
    /// Writes the whole list of a family. What it no longer shares is not shown any more, but
    /// keeps everything the person did to it. Returns how many games are new.
    pub fn apply_steam_family(&mut self, games: Vec<DiscoveredGame>) -> Result<usize> {
        let now: HashSet<String> = games.iter().map(|game| game.source_id.clone()).collect();
        let mut fresh = Vec::new();
        let tx = self.conn.transaction()?;
        let before: Vec<(String, String)> = {
            let mut query = tx.prepare(
                "SELECT c.id,c.source_id FROM catalog_entries c JOIN catalog_identity i
                 ON i.catalog_id=c.id AND i.field=?1 AND i.value='yes' WHERE c.source='steam'
                 AND NOT EXISTS(SELECT 1 FROM installations n WHERE n.catalog_id=c.id AND n.present=1)",
            )?;
            let rows = query.query_map([SHARED], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        // The file of an installed game says itself whose it is.
        for (copy, id) in before {
            if !now.contains(&id) {
                tx.execute(
                    "UPDATE catalog_identity SET value='over' WHERE catalog_id=?1 AND field=?2",
                    params![copy, SHARED],
                )?;
            }
        }
        for game in games {
            let copy: Option<String> = tx
                .query_row(
                    "SELECT id FROM catalog_entries WHERE source='steam' AND source_id=?1",
                    [&game.source_id],
                    |r| r.get(0),
                )
                .optional()?;
            match copy {
                Some(copy) => {
                    tx.execute(
                        "INSERT INTO catalog_identity VALUES(?1,?2,'yes') ON CONFLICT(catalog_id,field) DO UPDATE SET value='yes'",
                        params![copy, SHARED],
                    )?;
                }
                None => fresh.push(game),
            }
        }
        tx.commit()?;
        if fresh.is_empty() {
            return Ok(0);
        }
        let added = fresh.len();
        let run = self.begin_sync(Source::Steam, SnapshotScope::CachedAccount)?;
        let snapshot = Snapshot {
            source: Source::Steam,
            scope: SnapshotScope::CachedAccount,
            games: fresh,
            complete: true,
            warnings: vec![],
        };
        if let Err(error) = self.apply_snapshot(run, &snapshot) {
            self.fail_sync(run, Source::Steam, &format!("{error:#}"))?;
            return Err(error);
        }
        Ok(added)
    }

    pub fn shared_by_steam_family(&self) -> Result<usize> {
        let count: i64 = self.conn.query_row(
            "SELECT count(*) FROM catalog_identity WHERE field=?1 AND value='yes'",
            [SHARED],
            |r| r.get(0),
        )?;
        Ok(usize::try_from(count)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bohca_core::{LaunchTarget, Preset};

    fn game(app_id: u32, shared: &str, owned: bool) -> DiscoveredGame {
        DiscoveredGame {
            identities: [(SHARED.to_owned(), shared.to_owned())].into(),
            source_id: app_id.to_string(),
            title: format!("Game {app_id}"),
            install_path: None,
            executable: None,
            launch: Some(LaunchTarget::Steam { app_id }),
            owned,
            subscription: false,
            imported_playtime_seconds: None,
        }
    }

    #[test]
    fn shared_games_come_and_go_without_being_owned() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let mut db = Database::open(&folder.path().join("library.sqlite3"))?;
        let shared = |db: &Database| -> Result<Vec<String>> {
            let games = db.library()?;
            let shared = games.iter().filter(|g| Preset::FamilyShared.accepts(g));
            Ok(shared.map(|g| g.title.clone()).collect())
        };
        let both = || vec![game(10, "yes", false), game(20, "yes", false)];
        assert_eq!(db.apply_steam_family(both())?, 2);
        assert_eq!(db.apply_steam_family(both())?, 0);
        assert_eq!(shared(&db)?, ["Game 10", "Game 20"]);
        assert!(db.library()?.iter().all(|g| !g.records[0].owned));

        // One of them was bought since.
        let run = db.begin_sync(Source::Steam, SnapshotScope::Account)?;
        let bought = Snapshot {
            source: Source::Steam,
            scope: SnapshotScope::Account,
            games: vec![DiscoveredGame {
                identities: Default::default(),
                ..game(10, "", true)
            }],
            complete: true,
            warnings: vec![],
        };
        db.apply_steam_inventory(run, &bought, "76561197960265729")?;
        assert_eq!(shared(&db)?, ["Game 20"]);

        // The family is over: what is owned stays, the other game is out of sight.
        assert_eq!(db.apply_steam_family(vec![])?, 0);
        assert_eq!(db.library()?.len(), 1);
        assert_eq!(db.shared_by_steam_family()?, 0);
        // And it is the same game when it comes back.
        assert_eq!(db.apply_steam_family(both())?, 0);
        assert_eq!(db.library()?.len(), 2);
        Ok(())
    }

    #[test]
    fn an_installed_game_says_itself_whose_it_is() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let mut db = Database::open(&folder.path().join("library.sqlite3"))?;
        let mut scan = |shared: &str| -> Result<bool> {
            let run = db.begin_sync(Source::Steam, SnapshotScope::Local)?;
            let snapshot = Snapshot {
                source: Source::Steam,
                scope: SnapshotScope::Local,
                games: vec![DiscoveredGame {
                    install_path: Some(folder.path().to_owned()),
                    ..game(10, shared, false)
                }],
                complete: true,
                warnings: vec![],
            };
            db.apply_snapshot(run, &snapshot)?;
            Ok(db.library()?[0].records[0].is_shared())
        };
        assert!(!scan("no")?);
        assert!(scan("yes")?);
        assert!(!scan("no")?);
        Ok(())
    }
}
