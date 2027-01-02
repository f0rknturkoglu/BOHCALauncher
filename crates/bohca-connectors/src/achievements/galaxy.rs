//! GOG Galaxy's database. Besides GOG's own games it has those of every store that the
//! person connected to Galaxy, with names, how many players have each one, and when it was
//! unlocked.
use super::stamp;
use anyhow::{Context, Result};
use bohca_core::{
    Source,
    achievements::{Achievement, AchievementSet, Origin},
    i18n::Language,
    t,
};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

const MOST_PER_GAME: usize = 10_000;

pub struct Galaxy {
    database: PathBuf,
}

impl Galaxy {
    /// `program_data` is Windows' folder for data of all users.
    pub fn find(program_data: &Path) -> Option<Self> {
        let database = program_data.join("GOG.com/Galaxy/storage/galaxy-2.0.db");
        database.is_file().then_some(Self { database })
    }

    fn log(&self) -> PathBuf {
        self.database.with_extension("db-wal")
    }

    pub fn stamp(&self) -> Option<String> {
        let log = stamp(&self.log()).unwrap_or_default();
        Some(format!("{}/{log}", stamp(&self.database)?))
    }

    /// Galaxy's name for a store copy.
    pub(crate) fn key(source: Source, id: &str) -> Option<String> {
        let store = match source {
            Source::Gog => "gog",
            Source::Steam => "steam",
            Source::Epic => "epic",
            Source::Ea => "origin",
            Source::Ubisoft => "uplay",
            Source::BattleNet => "battlenet",
            _ => return None,
        };
        (!id.is_empty()).then(|| format!("{store}_{id}"))
    }

    pub(crate) fn open(&self) -> Result<Connection> {
        let mut path = url::Url::from_file_path(&self.database)
            .map_err(|()| anyhow::anyhow!(t!("connectors.galaxy_achievements_unreadable")))?;
        // Without a log Galaxy is closed. Reading the file as it is then leaves no files
        // of our own beside it.
        path.set_query(Some(if self.log().exists() {
            "mode=ro"
        } else {
            "mode=ro&immutable=1"
        }));
        let conn = Connection::open_with_flags(
            path.as_str(),
            OpenFlags::SQLITE_OPEN_READ_ONLY
                | OpenFlags::SQLITE_OPEN_NO_MUTEX
                | OpenFlags::SQLITE_OPEN_URI,
        )
        .context(t!("connectors.galaxy_achievements_unreadable"))?;
        conn.busy_timeout(Duration::from_secs(2))?;
        Ok(conn)
    }

    /// The lists of the given store copies that Galaxy knows, with their places in `copies`.
    pub fn read(
        &self,
        copies: &[(Source, String)],
        language: Language,
        now: i64,
    ) -> Result<Vec<(usize, AchievementSet)>> {
        let conn = self.open()?;
        let code = language.galaxy_code();
        // Several people may use Galaxy here; the one with the most unlocked is meant.
        let person: Option<rusqlite::types::Value> = conn
            .query_row("SELECT userId FROM UserAchievements GROUP BY userId ORDER BY sum(isUnlocked) DESC LIMIT 1",[],|r| r.get(0))
            .optional()?;
        let Some(person) = person else {
            return Ok(Vec::new());
        };
        // Texts in the wanted language, else in English, else in whatever there is.
        let mut query = conn.prepare("SELECT a.apikey,COALESCE(n.name,''),COALESCE(n.description,''),a.isVisible,a.imageUnlockedUrl,a.imageLockedUrl,COALESCE(u.isUnlocked,0),CAST(strftime('%s',u.unlockTime) AS INTEGER),CASE WHEN a.raritySlug IS NULL THEN NULL ELSE a.rarity END FROM Achievements a LEFT JOIN UserAchievements u ON u.gameReleaseKey=a.gameReleaseKey AND u.apikey=a.apikey AND u.userId=?2 LEFT JOIN LocalizedAchievements n ON n.gameReleaseKey=a.gameReleaseKey AND n.apikey=a.apikey AND n.languageId=(SELECT l.languageId FROM LocalizedAchievements l LEFT JOIN Languages g ON g.id=l.languageId WHERE l.gameReleaseKey=a.gameReleaseKey AND l.apikey=a.apikey ORDER BY (g.code LIKE ?3||'%') DESC,(g.code LIKE 'en%') DESC LIMIT 1) WHERE a.gameReleaseKey=?1")?;
        let mut sets = Vec::new();
        for (place, (source, id)) in copies.iter().enumerate() {
            let Some(key) = Self::key(*source, id) else {
                continue;
            };
            let mut items = Vec::new();
            for row in query
                .query_map(params![key, person, code], |r| {
                    let key: String = r.get(0)?;
                    let name: String = r.get(1)?;
                    let unlocked: bool = r.get(6)?;
                    let picture = |at| -> rusqlite::Result<String> {
                        let url: Option<String> = r.get(at)?;
                        Ok(url
                            .filter(|url| url.starts_with("https://"))
                            .unwrap_or_default())
                    };
                    Ok(Achievement {
                        name: if name.is_empty() { key.clone() } else { name },
                        key,
                        description: r.get(2)?,
                        hidden: !r.get::<_, Option<bool>>(3)?.unwrap_or(true),
                        icon: picture(4)?,
                        icon_locked: picture(5)?,
                        unlocked,
                        unlocked_at: r.get::<_, Option<i64>>(7)?.filter(|t| unlocked && *t > 0),
                        rarity: r.get(8)?,
                        mark: None,
                    })
                })?
                .take(MOST_PER_GAME)
            {
                items.push(row?);
            }
            if !items.is_empty() {
                let set = AchievementSet {
                    source: *source,
                    source_id: id.clone(),
                    origin: Origin::Galaxy,
                    read_at: now,
                    items,
                };
                sets.push((place, set));
            }
        }
        Ok(sets)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn galaxy_knows_the_games_of_several_stores() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let folder = dir.path().join("GOG.com/Galaxy/storage");
        std::fs::create_dir_all(&folder)?;
        assert!(Galaxy::find(dir.path()).is_none());
        let conn = Connection::open(folder.join("galaxy-2.0.db"))?;
        conn.execute_batch("
            CREATE TABLE Languages(id INTEGER,name TEXT,code TEXT);
            INSERT INTO Languages VALUES(16,'English','en-US'),(77,'Turkish','tr-TR'),(5,'Other','xx');
            CREATE TABLE Achievements(gameReleaseKey TEXT,apikey TEXT,backendId TEXT,imageUnlockedUrl TEXT,imageLockedUrl TEXT,isVisible INTEGER,rarity REAL,raritySlug TEXT);
            CREATE TABLE LocalizedAchievements(gameReleaseKey TEXT,apikey TEXT,name TEXT,description TEXT,languageId INTEGER,isLocalized INTEGER);
            CREATE TABLE UserAchievements(gameReleaseKey TEXT,userId INTEGER,apikey TEXT,unlockTime TEXT,isUnlocked INTEGER);
            INSERT INTO Achievements VALUES
              ('gog_1','A','','https://images.gog.com/a.jpg','http://images.gog.com/b.jpg',1,4.91,'rare'),
              ('gog_1','B','',NULL,NULL,0,0,NULL),
              ('steam_620','C','','','',1,50,'common');
            INSERT INTO LocalizedAchievements VALUES
              ('gog_1','A','Axe','Find it',16,0),('gog_1','A','Balta','Onu bul',77,0),
              ('gog_1','B','Else','Only here',5,0);
            INSERT INTO UserAchievements VALUES
              ('gog_1',1,'A',NULL,0),('gog_1',2,'A','2023-05-02 09:10:08',1),('gog_1',2,'B',NULL,0);")?;
        drop(conn);
        let galaxy = Galaxy::find(dir.path()).context("the database")?;
        assert!(galaxy.stamp().is_some());
        let copies = [
            (Source::Epic, "nothing".to_owned()),
            (Source::Gog, "1".into()),
            (Source::Manual, "1".into()),
            (Source::Steam, "620".into()),
        ];
        let sets = galaxy.read(&copies, Language::Turkish, 9)?;
        assert_eq!(sets.iter().map(|(at, _)| *at).collect::<Vec<_>>(), [1, 3]);
        let [axe, other] = &sets[0].1.items[..] else {
            anyhow::bail!("two achievements");
        };
        assert_eq!((&*axe.name, &*axe.description), ("Balta", "Onu bul"));
        assert_eq!(axe.unlocked_at, Some(1_683_018_608));
        assert_eq!(axe.rarity, Some(4.91));
        assert_eq!(axe.icon, "https://images.gog.com/a.jpg");
        assert!(axe.icon_locked.is_empty(), "only over a safe connection");
        assert_eq!((&*other.name, other.rarity), ("Else", None));
        assert!(other.hidden && !other.unlocked);
        assert!(!sets[1].1.items[0].unlocked);
        let left = std::fs::read_dir(&folder)?.count();
        assert_eq!(left, 1, "reading leaves nothing behind");
        Ok(())
    }
}
