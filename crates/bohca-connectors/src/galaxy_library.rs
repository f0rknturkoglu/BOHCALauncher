//! Games of EA, Ubisoft and Battle.net that GOG Galaxy knows. None of them lets other programs ask
//! for what somebody owns, but who connected them to Galaxy has the list in its database on this PC.
//! Nothing is asked over the internet, and nothing is written there.
use crate::{achievements::Galaxy, battlenet};
use anyhow::{Context, Result};
use bohca_core::{DiscoveredGame, Source, t};
use rusqlite::{OptionalExtension, params};

/// The stores that are only read this way.
pub const SOURCES: [Source; 3] = [Source::Ea, Source::Ubisoft, Source::BattleNet];
const MOST: usize = 10_000;

impl Galaxy {
    /// What the person owns at one of `SOURCES`.
    pub fn owned(&self, source: Source) -> Result<Vec<DiscoveredGame>> {
        if !SOURCES.contains(&source) {
            return Ok(Vec::new());
        }
        let prefix = Self::key(source, "%").unwrap_or_default();
        self.owned_like(source, &prefix)
            .context(t!("connectors.galaxy_library_unreadable"))
    }

    fn owned_like(&self, source: Source, prefix: &str) -> Result<Vec<DiscoveredGame>> {
        let conn = self.open()?;
        // Several people may use Galaxy here; the one with the most games is meant.
        let person: Option<i64> = conn
            .query_row(
                "SELECT userId FROM LibraryReleases GROUP BY userId ORDER BY count(*) DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        let Some(person) = person else {
            return Ok(Vec::new());
        };
        // Games of a subscription are in the library too, but are not owned.
        let mut query = conn.prepare(
            "SELECT l.releaseKey,(SELECT g.value FROM GamePieces g JOIN GamePieceTypes t ON t.id=g.gamePieceTypeId \
             WHERE g.releaseKey=l.releaseKey AND t.type IN('originalTitle','title') ORDER BY t.type='originalTitle' DESC LIMIT 1) \
             FROM LibraryReleases l JOIN LicensedReleases o ON o.libraryId=l.id \
             LEFT JOIN ReleaseProperties p ON p.releaseKey=l.releaseKey \
             WHERE l.userId=?1 AND o.isOwned=1 AND l.releaseKey LIKE ?2 \
             AND COALESCE(p.isDlc,0)=0 AND COALESCE(p.isVisibleInLibrary,1)=1 ORDER BY l.releaseKey",
        )?;
        let rows = query.query_map(params![person, prefix], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
        })?;
        let mut games = Vec::new();
        for row in rows.take(MOST) {
            let (key, title) = row?;
            // "…@steam" was bought there and comes from there.
            let id = key.split_once('_').map(|(_, id)| id);
            let id = id.filter(|id| !id.contains('@') && id.len() <= 256);
            let title = title.and_then(|text| {
                let value: serde_json::Value = serde_json::from_str(&text).ok()?;
                let title = value.get("title")?.as_str()?.trim();
                (!title.is_empty() && title.len() <= 1000).then(|| title.to_owned())
            });
            if let (Some(id), Some(title)) = (id, title) {
                // Battle.net's games have one code each, which also opens their page.
                let code = (source == Source::BattleNet)
                    .then(|| battlenet::galaxy_product(id))
                    .flatten();
                let (id, title) =
                    code.map_or_else(|| (id, title), |(code, title)| (code, title.to_owned()));
                games.push(DiscoveredGame {
                    source_id: id.to_owned(),
                    title,
                    identities: (code.iter())
                        .map(|(code, _)| ("product_id".to_owned(), (*code).to_owned()))
                        .collect(),
                    install_path: None,
                    executable: None,
                    launch: None,
                    owned: true,
                    subscription: false,
                    imported_playtime_seconds: None,
                });
            }
        }
        tracing::debug!(
            source = source.key(),
            games = games.len(),
            "Read from GOG Galaxy"
        );
        Ok(games)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_owned_games_of_the_one_who_uses_it_come() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let folder = dir.path().join("GOG.com/Galaxy/storage");
        std::fs::create_dir_all(&folder)?;
        let conn = rusqlite::Connection::open(folder.join("galaxy-2.0.db"))?;
        conn.execute_batch(r#"
            CREATE TABLE LibraryReleases(id INTEGER PRIMARY KEY,userId INT64,releaseKey TEXT);
            CREATE TABLE LicensedReleases(libraryId INTEGER,isOwned BOOLEAN);
            CREATE TABLE ReleaseProperties(releaseKey TEXT,isDlc INTEGER,isVisibleInLibrary INTEGER,gameId TEXT);
            CREATE TABLE GamePieces(releaseKey TEXT,gamePieceTypeId INTEGER,userId INT64,value TEXT,languageId INTEGER);
            CREATE TABLE GamePieceTypes(id INTEGER,type TEXT);
            INSERT INTO GamePieceTypes VALUES(1,'title'),(2,'originalTitle'),(3,'meta');
            INSERT INTO LibraryReleases VALUES
              (1,7,'origin_OFB-EAST:1'),(2,7,'origin_A@steam'),(3,7,'origin_play'),(4,7,'origin_dlc'),
              (5,7,'uplay_ee2e'),(6,7,'steam_620'),(7,8,'origin_other'),(8,7,'origin_nameless'),
              (9,7,'battlenet_prometheus'),(10,7,'battlenet_new');
            INSERT INTO LicensedReleases VALUES(1,1),(2,1),(3,0),(4,1),(5,1),(6,1),(7,1),(8,1),(9,1),(10,1);
            INSERT INTO ReleaseProperties VALUES('origin_OFB-EAST:1',0,1,'x'),('origin_dlc',1,1,'x');
            INSERT INTO GamePieces VALUES
              ('origin_OFB-EAST:1',3,NULL,'{"title":"no"}',NULL),
              ('origin_OFB-EAST:1',1,7,'{"title":"My name"}',NULL),
              ('origin_OFB-EAST:1',2,NULL,'{"title":"Dead Space™ 2"}',NULL),
              ('origin_A@steam',2,NULL,'{"title":"Battle"}',NULL),
              ('origin_play',2,NULL,'{"title":"Lent"}',NULL),
              ('origin_dlc',2,NULL,'{"title":"More"}',NULL),
              ('origin_other',2,NULL,'{"title":"Other"}',NULL),
              ('uplay_ee2e',2,NULL,'{"title":"The Crew™"}',NULL),
              ('battlenet_prometheus',2,NULL,'{"title":"Overwatch"}',NULL),
              ('battlenet_new',2,NULL,'{"title":"New one"}',NULL);"#)?;
        drop(conn);
        let galaxy = Galaxy::find(dir.path()).context("the database")?;
        let names = |source| -> Result<Vec<(String, String)>> {
            let games = galaxy.owned(source)?;
            assert!(games.iter().all(|game| game.owned && game.launch.is_none()));
            Ok((games.into_iter())
                .map(|g| (g.source_id, g.title))
                .collect())
        };
        let own = |id: &str, title: &str| vec![(id.to_owned(), title.to_owned())];
        assert_eq!(names(Source::Ea)?, own("OFB-EAST:1", "Dead Space™ 2"));
        assert_eq!(names(Source::Ubisoft)?, own("ee2e", "The Crew™"));
        let blizzard = [own("new", "New one"), own("Pro", "Overwatch 2")].concat();
        assert_eq!(names(Source::BattleNet)?, blizzard);
        assert!(names(Source::Steam)?.is_empty(), "Steam tells by itself");
        assert_eq!(std::fs::read_dir(&folder)?.count(), 1);
        Ok(())
    }
}
