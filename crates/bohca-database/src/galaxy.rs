//! Copies that GOG Galaxy knows and the store's own scan does too, under another number.
use crate::Database;
use anyhow::Result;
use bohca_core::{
    DiscoveredGame, Snapshot, SnapshotScope, Source, battlenet_is_branch, saves::title_key,
};
use rusqlite::{Transaction, params};
use std::collections::HashSet;

/// Galaxy calls a game by the number of the purchase, an installed game may have another one.
pub(crate) fn has_two_numbers(source: Source) -> bool {
    matches!(source, Source::Ea | Source::Ubisoft | Source::BattleNet)
}

struct Copy {
    id: String,
    source_id: String,
    title: String,
    /// Battle.net's code for the game, which all its installations share.
    code: Option<String>,
    from_galaxy: bool,
    was_installed: bool,
}

fn copies(conn: &rusqlite::Connection, source: Source) -> Result<Vec<Copy>> {
    let mut query = conn.prepare_cached(
        "SELECT c.id,c.source_id,c.title,
         EXISTS(SELECT 1 FROM entitlement_observations o WHERE o.catalog_id=c.id AND o.kind='owned' AND o.origin='cached'),
         EXISTS(SELECT 1 FROM installations i WHERE i.catalog_id=c.id),
         (SELECT value FROM catalog_identity n WHERE n.catalog_id=c.id AND n.field='product_id')
         FROM catalog_entries c WHERE c.source=?1",
    )?;
    let rows = query.query_map([source.key()], |r| {
        Ok(Copy {
            id: r.get(0)?,
            source_id: r.get(1)?,
            title: r.get(2)?,
            from_galaxy: r.get(3)?,
            was_installed: r.get(4)?,
            code: (source == Source::BattleNet)
                .then(|| r.get(5))
                .transpose()?
                .flatten(),
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The only one that is the same game, by Battle.net's code or else by the name. A classic or
/// test version shares the code but is a copy of its own.
fn same<'a>(copies: impl Iterator<Item = &'a Copy>, game: &DiscoveredGame) -> Option<&'a Copy> {
    let name = title_key(&game.title);
    let code = game.identities.get("product_id");
    let mut found = copies.filter(|copy| {
        let is_branch =
            battlenet_is_branch(&copy.source_id) || battlenet_is_branch(&game.source_id);
        match (&copy.code, code) {
            (Some(theirs), Some(ours)) => theirs == ours && !is_branch,
            _ => !name.is_empty() && title_key(&copy.title) == name,
        }
    });
    found.next().filter(|_| found.next().is_none())
}

/// A game that so far only Galaxy knew is installed now: it stays the same copy, with all that
/// the person did to it, and takes the number that starts it.
pub(crate) fn take_over(tx: &Transaction, source: Source, game: &DiscoveredGame) -> Result<()> {
    let all = copies(tx, source)?;
    if all.iter().any(|copy| copy.source_id == game.source_id) {
        return Ok(());
    }
    let known = all.iter().filter(|c| c.from_galaxy && !c.was_installed);
    if let Some(copy) = same(known, game) {
        tx.execute(
            "UPDATE catalog_entries SET source_id=?2 WHERE id=?1",
            params![copy.id, game.source_id],
        )?;
        tx.execute(
            "DELETE FROM catalog_identity WHERE catalog_id=?1 AND field='product_id'",
            [&copy.id],
        )?;
    }
    Ok(())
}

impl Database {
    /// Writes what Galaxy knows and the library does not. Returns how many games are new.
    pub fn apply_galaxy_library(
        &mut self,
        source: Source,
        games: Vec<DiscoveredGame>,
    ) -> Result<usize> {
        let known = copies(&self.conn, source)?;
        let mut seen = HashSet::new();
        let mut added = 0;
        let mut fresh = Vec::new();
        for mut game in games {
            let there = (known.iter().find(|copy| copy.source_id == game.source_id))
                .or_else(|| same(known.iter(), &game));
            if let Some(copy) = there {
                if copy.from_galaxy {
                    continue;
                }
                game.source_id.clone_from(&copy.source_id);
                game.title.clone_from(&copy.title);
            }
            if seen.insert(game.source_id.clone()) {
                added += usize::from(there.is_none());
                fresh.push(game);
            }
        }
        if fresh.is_empty() {
            return Ok(0);
        }
        let run = self.begin_sync(source, SnapshotScope::CachedAccount)?;
        let snapshot = Snapshot {
            source,
            scope: SnapshotScope::CachedAccount,
            games: fresh,
            complete: true,
            warnings: vec![],
        };
        if let Err(error) = self.apply_snapshot(run, &snapshot) {
            self.fail_sync(run, source, &format!("{error:#}"))?;
            return Err(error);
        }
        Ok(added)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(id: &str, title: &str, folder: Option<&std::path::Path>) -> DiscoveredGame {
        DiscoveredGame {
            source_id: id.into(),
            title: title.into(),
            identities: (folder.is_some())
                .then(|| ("product_id".to_owned(), id.to_owned()))
                .into_iter()
                .collect(),
            install_path: folder.map(Into::into),
            executable: None,
            launch: None,
            owned: folder.is_none(),
            subscription: false,
            imported_playtime_seconds: None,
        }
    }

    fn scan(db: &mut Database, source: Source, games: Vec<DiscoveredGame>) -> Result<()> {
        let run = db.begin_sync(source, SnapshotScope::Local)?;
        db.apply_snapshot(
            run,
            &Snapshot {
                source,
                scope: SnapshotScope::Local,
                games,
                complete: true,
                warnings: vec![],
            },
        )
    }

    #[test]
    fn a_game_stays_one_copy_whoever_told_of_it_first() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut db = Database::open(&dir.path().join("library.sqlite3"))?;
        let there = Some(dir.path());
        scan(
            &mut db,
            Source::Ubisoft,
            vec![game("6100", "Watch Dogs", there)],
        )?;
        let told = || {
            vec![
                game("aa", "Watch_Dogs™", None),
                game("bb", "The Crew™", None),
            ]
        };
        assert_eq!(db.apply_galaxy_library(Source::Ubisoft, told())?, 1);
        let library = db.library()?;
        assert_eq!(library.len(), 2);
        assert!(library.iter().all(|g| g.records[0].active_owned));
        let crew = (library.iter().find(|g| g.title == "The Crew™")).map(|g| g.id.clone());
        assert!(crew.is_some());
        // Nothing new, so nothing is written.
        let runs = db.sync_history()?.len();
        assert_eq!(db.apply_galaxy_library(Source::Ubisoft, told())?, 0);
        assert_eq!(db.sync_history()?.len(), runs);
        // Installed later, it is still the same game.
        let both = vec![
            game("6100", "Watch Dogs", there),
            game("413", "The Crew", there),
        ];
        scan(&mut db, Source::Ubisoft, both)?;
        let library = db.library()?;
        assert_eq!(library.len(), 2);
        let now = library.iter().find(|g| Some(&g.id) == crew.as_ref());
        assert!(now.is_some_and(|g| g.installed() && g.records[0].source_id == "413"));
        assert_eq!(db.apply_galaxy_library(Source::Ubisoft, told())?, 0);
        assert_eq!(db.library()?.len(), 2);
        Ok(())
    }

    #[test]
    fn a_game_of_battle_net_is_known_by_its_code() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut db = Database::open(&dir.path().join("library.sqlite3"))?;
        let coded = |id: &str, title: &str, folder| {
            let mut game = game(id, title, folder);
            game.identities.insert("product_id".into(), "WoW".into());
            game
        };
        let told = || vec![coded("WoW", "World of Warcraft", None)];
        assert_eq!(db.apply_galaxy_library(Source::BattleNet, told())?, 1);
        let first = db.library()?[0].id.clone();
        // The classic version shares the code, and is a copy of its own.
        let there = Some(dir.path());
        let classic = || coded("wow_classic", "WoW Classic", there);
        scan(&mut db, Source::BattleNet, vec![classic()])?;
        assert_eq!(db.library()?.len(), 2);
        // Windows may call the game something else.
        let retail = coded("wow", "WoW", there);
        scan(&mut db, Source::BattleNet, vec![classic(), retail])?;
        let library = db.library()?;
        assert_eq!(library.len(), 2);
        let now = library.iter().find(|g| g.id == first);
        assert!(now.is_some_and(|g| g.installed() && g.records[0].source_id == "wow"));
        assert_eq!(db.apply_galaxy_library(Source::BattleNet, told())?, 0);
        Ok(())
    }
}
