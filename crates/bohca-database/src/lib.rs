//! SQLite repository, accessed exclusively from a background worker.
use anyhow::{Context, Result, ensure};
use bohca_core::*;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io::Read,
    path::Path,
    time::Duration,
};

const VERSION: i64 = 2;
const APP_ID: i64 = 0x424F4843;
const ENQUEUE_SQL: &str = "INSERT INTO jobs(game_id,provider,state,available_at,asset_kind,selected_url) VALUES(?1,?2,'pending',?3,?4,?5) ON CONFLICT(game_id,provider,asset_kind) DO UPDATE SET state='pending',attempts=0,error=NULL,available_at=excluded.available_at,generation=jobs.generation+1,selected_url=excluded.selected_url WHERE jobs.state<>'running'";
const EXPORT_TABLES: &[&str] = &[
    "games",
    "catalog_entries",
    "entitlements",
    "installations",
    "launch_profiles",
    "external_ids",
    "metadata_values",
    "user_overrides",
    "artwork_assets",
    "tags",
    "game_tags",
    "play_sessions",
    "identity_overrides",
    "settings",
];

pub struct Database {
    conn: Connection,
    // Keep the OS lock until after SQLite closes; crash recovery must have one owner.
    _instance_lock: std::fs::File,
}
impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).context("Create library directory")?;
        }
        let mut lock_path = path.as_os_str().to_os_string();
        lock_path.push(".lock");
        let instance_lock = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(Path::new(&lock_path))
            .context("Open library ownership lock")?;
        instance_lock.try_lock().context(
            "Cannot acquire library ownership; close other BOHCA processes using this library or choose a different --data-dir",
        )?;
        let mut conn = Connection::open(path).context("Open BOHCA library")?;
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.pragma_update(None, "foreign_keys", true)?;
        conn.pragma_update(None, "trusted_schema", false)?;
        let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        ensure!(
            version <= VERSION,
            "Library schema {version} is newer than this BOHCA build; use a newer version"
        );
        if version == 0 {
            let existing:i64=conn.query_row("SELECT count(*) FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'",[],|r|r.get(0))?;
            ensure!(
                existing == 0,
                "Refusing to initialize an unrelated database"
            );
            let tx = conn.transaction()?;
            tx.execute_batch(include_str!("schema.sql"))?;
            tx.pragma_update(None, "user_version", VERSION)?;
            tx.pragma_update(None, "application_id", APP_ID)?;
            tx.commit()?;
        }
        let app_id: i64 = conn.pragma_query_value(None, "application_id", |r| r.get(0))?;
        ensure!(app_id == APP_ID, "This file is not a BOHCA library");
        if version == 1 {
            let recovery =
                path.with_file_name(format!("before-schema-2-{}.sqlite3", Uuid::new_v4()));
            conn.backup(rusqlite::MAIN_DB, &recovery, None)?;
            migrate_v2(&mut conn)?;
        }
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        // Never count downtime as playtime. Interrupted sessions remain visible in exports.
        conn.execute(
            "UPDATE play_sessions SET state='interrupted' WHERE state='running'",
            [],
        )?;
        conn.execute("UPDATE jobs SET state=CASE WHEN attempts>=5 THEN 'failed' ELSE 'pending' END,generation=generation+1 WHERE state='running'", [])?;
        conn.execute("UPDATE sync_runs SET state='failed',finished_at=?1,error='Application stopped during sync; retry required' WHERE state='running'",[now()])?;
        conn.execute("UPDATE connector_state SET state='stale',error='Previous operation interrupted; rescan to refresh' WHERE state='running'",[])?;
        Ok(Self {
            conn,
            _instance_lock: instance_lock,
        })
    }

    pub fn settings(&self) -> Result<Settings> {
        let value: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM settings WHERE key='application'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        value.map_or(Ok(Settings::default()), |s| {
            serde_json::from_str(&s).context("Read saved settings")
        })
    }
    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        ensure!(
            (64..=16384).contains(&settings.cache_limit_mib),
            "Cache limit must be 64–16384 MiB"
        );
        self.conn.execute("INSERT INTO settings VALUES('application',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[serde_json::to_string(settings)?])?;
        Ok(())
    }
    pub fn begin_sync(&self, source: Source, scope: SnapshotScope) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO sync_runs(source,scope,started_at,state) VALUES(?1,?2,?3,'running')",
            params![source.key(), format!("{scope:?}"), now()],
        )?;
        let id = self.conn.last_insert_rowid();
        self.conn.execute("INSERT INTO connector_state(source,state) VALUES(?1,'running') ON CONFLICT(source) DO UPDATE SET state='running',error=NULL",[source.key()])?;
        Ok(id)
    }
    pub fn fail_sync(&self, id: i64, source: Source, error: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE sync_runs SET state='failed',finished_at=?2,error=?3 WHERE id=?1",
            params![id, now(), error],
        )?;
        self.conn.execute("INSERT INTO connector_state(source,state,error) VALUES(?1,'stale',?2) ON CONFLICT(source) DO UPDATE SET state='stale',error=excluded.error",params![source.key(),error])?;
        Ok(())
    }
    pub fn apply_snapshot(&mut self, run: i64, snapshot: &Snapshot) -> Result<()> {
        let mut ids = HashSet::new();
        for game in &snapshot.games {
            ensure!(
                !game.source_id.is_empty() && game.source_id.len() <= 512,
                "Invalid catalog ID"
            );
            ensure!(
                !game.title.trim().is_empty() && game.title.len() <= 2048,
                "Invalid game title"
            );
            ensure!(
                ids.insert(&game.source_id),
                "Duplicate catalog ID in snapshot: {}",
                game.source_id
            );
            if let Some(target) = &game.launch {
                target.validate()?;
            }
        }
        let tx = self.conn.transaction()?;
        let mut added = 0;
        let mut changed = 0;
        let mut seen = HashSet::new();
        for record in &snapshot.games {
            let previous: Option<(String, String)> = tx
                .query_row(
                    "SELECT id,game_id FROM catalog_entries WHERE source=?1 AND source_id=?2",
                    params![snapshot.source.key(), record.source_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let is_new = previous.is_none();
            let (catalog, game_id) = if let Some(existing) = previous {
                changed += 1;
                existing
            } else {
                let game = Uuid::new_v4().to_string();
                let catalog = Uuid::new_v4().to_string();
                tx.execute(
                    "INSERT INTO games(id,title,normalized_title,created_at) VALUES(?1,?2,?3,?4)",
                    params![game, record.title, normalize(&record.title), now()],
                )?;
                tx.execute("INSERT INTO catalog_entries(id,game_id,source,source_id,title) VALUES(?1,?2,?3,?4,?5)",params![catalog,game,snapshot.source.key(),record.source_id,record.title])?;
                added += 1;
                (catalog, game)
            };
            tx.execute("UPDATE catalog_entries SET title=?2,imported_playtime_seconds=COALESCE(?3,imported_playtime_seconds) WHERE id=?1",params![catalog,record.title,record.imported_playtime_seconds])?;
            // Canonical title is a stable fallback; source names and user locks remain independent.
            tx.execute(
                "INSERT INTO sync_changes VALUES(?1,?2,?3)",
                params![run, catalog, if is_new { "added" } else { "observed" }],
            )?;
            for (kind, active) in [
                ("owned", record.owned),
                ("subscription", record.subscription),
            ] {
                if active {
                    tx.execute("INSERT INTO entitlements VALUES(?1,?2,1,?3) ON CONFLICT(catalog_id,kind) DO UPDATE SET active=1,observed_at=excluded.observed_at",params![catalog,kind,now()])?;
                }
            }
            if let Some(path) = &record.install_path {
                seen.insert((catalog.clone(), path.to_string_lossy().into_owned()));
                tx.execute("INSERT INTO installations(id,catalog_id,path,executable,last_seen) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(catalog_id,path) DO UPDATE SET present=1,executable=excluded.executable,last_seen=excluded.last_seen",params![Uuid::new_v4().to_string(),catalog,path.to_string_lossy(),record.executable.as_ref().map(|p|p.to_string_lossy().into_owned()),now()])?;
            }
            if let Some(target) = &record.launch {
                tx.execute("INSERT INTO launch_profiles(id,game_id,catalog_id,label,target_json,origin) VALUES(?1,?2,?3,?4,?5,'source') ON CONFLICT(catalog_id,origin) DO UPDATE SET target_json=excluded.target_json",params![Uuid::new_v4().to_string(),game_id,catalog,snapshot.source.name(),serde_json::to_string(target)?])?;
            }
        }
        let mut unavailable = 0;
        // Only a COMPLETE local snapshot may mark installations absent; ownership is never inferred.
        if snapshot.complete
            && snapshot.scope == SnapshotScope::Local
            && snapshot.source != Source::Manual
        {
            let existing = {
                let mut q=tx.prepare("SELECT i.id,i.catalog_id,i.path FROM installations i JOIN catalog_entries c ON c.id=i.catalog_id WHERE c.source=?1 AND i.present=1")?;
                q.query_map([snapshot.source.key()], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?
            };
            for (install, catalog, path) in existing {
                if !seen.contains(&(catalog, path)) {
                    tx.execute("UPDATE installations SET present=0 WHERE id=?1", [install])?;
                    unavailable += 1;
                }
            }
        }
        let state = if snapshot.complete {
            "completed"
        } else {
            "partial"
        };
        let warning = (!snapshot.warnings.is_empty()).then(|| snapshot.warnings.join("; "));
        tx.execute("UPDATE sync_runs SET state=?2,finished_at=?3,added=?4,changed=?5,unavailable=?6,error=?7 WHERE id=?1",params![run,state,now(),added,changed,unavailable,warning])?;
        tx.execute("INSERT INTO connector_state(source,last_success,state,error) VALUES(?1,?2,?3,?4) ON CONFLICT(source) DO UPDATE SET last_success=CASE WHEN ?3='completed' THEN excluded.last_success ELSE connector_state.last_success END,state=excluded.state,error=excluded.error",params![snapshot.source.key(),if snapshot.complete {Some(now())} else {None},state,warning])?;
        tx.commit()?;
        Ok(())
    }

    pub fn add_manual(&mut self, title: &str, target: LaunchTarget) -> Result<String> {
        target.validate()?;
        ensure!(!title.trim().is_empty(), "Enter a game title");
        if let LaunchTarget::Executable { path, .. } = &target {
            ensure!(
                path.is_file(),
                "Executable does not exist: {}",
                path.display()
            );
        }
        let source_id = Uuid::new_v4().to_string();
        let run = self.begin_sync(Source::Manual, SnapshotScope::Local)?;
        let (path, exe) = match &target {
            LaunchTarget::Executable { path, .. } => {
                (path.parent().map(Path::to_path_buf), Some(path.clone()))
            }
            _ => (None, None),
        };
        self.apply_snapshot(
            run,
            &Snapshot {
                source: Source::Manual,
                scope: SnapshotScope::Local,
                complete: false,
                warnings: vec![],
                games: vec![DiscoveredGame {
                    source_id: source_id.clone(),
                    title: title.trim().into(),
                    install_path: path,
                    executable: exe,
                    launch: Some(target),
                    owned: false,
                    subscription: false,
                    imported_playtime_seconds: None,
                }],
            },
        )?;
        Ok(self.conn.query_row(
            "SELECT game_id FROM catalog_entries WHERE source='manual' AND source_id=?1",
            [source_id],
            |r| r.get(0),
        )?)
    }

    pub fn library(&self) -> Result<Vec<Game>> {
        let mut statement=self.conn.prepare("SELECT g.id,COALESCE((SELECT value FROM user_overrides WHERE game_id=g.id AND field='title'),(SELECT value FROM metadata_values WHERE game_id=g.id AND field='title' AND provider='igdb' ORDER BY fetched_at DESC LIMIT 1),g.title),g.favorite,COALESCE((SELECT value FROM user_overrides WHERE game_id=g.id AND field='description'),(SELECT value FROM metadata_values WHERE game_id=g.id AND field='description' ORDER BY fetched_at DESC LIMIT 1),''),COALESCE((SELECT sum(duration_seconds) FROM play_sessions WHERE game_id=g.id AND state='complete'),0),(SELECT max(started_at) FROM play_sessions WHERE game_id=g.id),EXISTS(SELECT 1 FROM user_overrides WHERE game_id=g.id AND field='title') FROM games g WHERE NOT EXISTS(SELECT 1 FROM user_overrides u WHERE u.game_id=g.id AND u.field='hidden') AND EXISTS(SELECT 1 FROM catalog_entries c WHERE c.game_id=g.id) ORDER BY g.normalized_title,g.id")?;
        let mut games = statement
            .query_map([], |r| {
                let title: String = r.get(1)?;
                Ok(Game {
                    id: r.get(0)?,
                    sort_title: normalize(&title),
                    title,
                    favorite: r.get(2)?,
                    description: r.get(3)?,
                    observed_seconds: r.get(4)?,
                    last_played: r.get(5)?,
                    title_locked: r.get(6)?,
                    tags: vec![],
                    records: vec![],
                    profiles: vec![],
                    artwork: None,
                    thumbnail: None,
                    assets: vec![],
                    metadata: BTreeMap::new(),
                    metadata_locked: vec![],
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let indices: HashMap<String, usize> = games
            .iter()
            .enumerate()
            .map(|(i, g)| (g.id.clone(), i))
            .collect();
        let mut q=self.conn.prepare("SELECT c.game_id,c.id,c.source,c.source_id,c.title,EXISTS(SELECT 1 FROM installations i WHERE i.catalog_id=c.id AND present=1),EXISTS(SELECT 1 FROM entitlements e WHERE e.catalog_id=c.id AND kind='owned' AND active=1),EXISTS(SELECT 1 FROM entitlements e WHERE e.catalog_id=c.id AND kind='subscription' AND active=1),c.imported_playtime_seconds FROM catalog_entries c")?;
        for row in q.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
                r.get::<_, Option<i64>>(8)?,
            ))
        })? {
            let (
                gid,
                id,
                source,
                source_id,
                title,
                installed,
                owned,
                subscription,
                imported_playtime_seconds,
            ) = row?;
            if let Some(&i) = indices.get(&gid) {
                games[i].records.push(CatalogRecord {
                    id,
                    source: Source::parse(&source)?,
                    source_id,
                    title,
                    installed,
                    owned,
                    subscription,
                    imported_playtime_seconds,
                });
            }
        }
        let mut q=self.conn.prepare("SELECT game_id,id,label,target_json,preferred FROM launch_profiles ORDER BY preferred DESC,label")?;
        for row in q.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, bool>(4)?,
            ))
        })? {
            let (gid, id, label, target, preferred) = row?;
            if let Some(&i) = indices.get(&gid) {
                games[i].profiles.push(LaunchProfile {
                    id,
                    label,
                    target: serde_json::from_str(&target)?,
                    preferred,
                });
            }
        }
        let mut q=self.conn.prepare("SELECT gt.game_id,t.name FROM game_tags gt JOIN tags t ON gt.tag_id=t.id ORDER BY t.name")?;
        for row in q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (gid, tag) = row?;
            if let Some(&i) = indices.get(&gid) {
                games[i].tags.push(tag);
            }
        }
        let mut q = self
            .conn
            .prepare("SELECT a.game_id,a.path,a.thumbnail,a.kind,EXISTS(SELECT 1 FROM user_overrides u WHERE u.game_id=a.game_id AND u.field='artwork.'||a.kind) FROM artwork_assets a")?;
        for row in q.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, bool>(4)?,
            ))
        })? {
            let (gid, path, thumb, kind, locked) = row?;
            if let Some(&i) = indices.get(&gid) {
                let kind = ArtworkKind::parse(&kind)?;
                if kind == ArtworkKind::Grid {
                    games[i].artwork = Some(path.clone().into());
                    games[i].thumbnail = Some(thumb.clone().into());
                }
                games[i].assets.push(ArtworkAsset {
                    kind,
                    path: path.into(),
                    thumbnail: thumb.into(),
                    locked,
                });
            }
        }
        let mut fields = self
            .conn
            .prepare("SELECT game_id,field,value FROM metadata_values WHERE provider='igdb'")?;
        for row in fields.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })? {
            let (game, field, value) = row?;
            if METADATA_FIELDS.contains(&field.as_str())
                && let Some(&i) = indices.get(&game)
            {
                games[i].metadata.insert(field, value);
            }
        }
        let mut fields = self
            .conn
            .prepare("SELECT game_id,field,value FROM user_overrides")?;
        for row in fields.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })? {
            let (game, field, value) = row?;
            if METADATA_FIELDS.contains(&field.as_str())
                && let Some(&i) = indices.get(&game)
            {
                games[i].metadata_locked.push(field.clone());
                games[i].metadata.insert(field, value);
            }
        }
        Ok(games)
    }
    pub fn set_favorite(&self, id: &str, value: bool) -> Result<()> {
        self.conn.execute(
            "UPDATE games SET favorite=?2 WHERE id=?1",
            params![id, value],
        )?;
        Ok(())
    }
    pub fn hide_game(&self, id: &str) -> Result<()> {
        self.conn.execute("INSERT INTO user_overrides VALUES(?1,'hidden','true',1) ON CONFLICT(game_id,field) DO UPDATE SET value='true'",[id])?;
        self.cancel_jobs(Some(id))?;
        Ok(())
    }
    pub fn restore_hidden_games(&self) -> Result<()> {
        self.conn
            .execute("DELETE FROM user_overrides WHERE field='hidden'", [])?;
        Ok(())
    }
    pub fn set_override(&self, id: &str, field: &str, value: Option<&str>) -> Result<()> {
        ensure!(
            ["title", "description"].contains(&field) || METADATA_FIELDS.contains(&field),
            "Unsupported override field"
        );
        if let Some(value) = value {
            ensure!(
                value.len() <= 65536 && (field != "title" || !value.trim().is_empty()),
                "Invalid override"
            );
            self.conn.execute("INSERT INTO user_overrides VALUES(?1,?2,?3,1) ON CONFLICT(game_id,field) DO UPDATE SET value=excluded.value",params![id,field,value])?;
        } else {
            self.conn.execute(
                "DELETE FROM user_overrides WHERE game_id=?1 AND field=?2",
                params![id, field],
            )?;
        }
        Ok(())
    }
    pub fn set_metadata_overrides(
        &mut self,
        game: &str,
        fields: Option<&BTreeMap<String, String>>,
    ) -> Result<()> {
        if let Some(fields) = fields {
            ensure!(
                fields.len() <= METADATA_FIELDS.len()
                    && fields
                        .iter()
                        .all(|(k, v)| METADATA_FIELDS.contains(&k.as_str()) && v.len() <= 65536),
                "Invalid structured metadata overrides"
            );
        }
        let tx = self.conn.transaction()?;
        for field in METADATA_FIELDS {
            if let Some(value) = fields.and_then(|m| m.get(field)) {
                tx.execute("INSERT INTO user_overrides VALUES(?1,?2,?3,1) ON CONFLICT(game_id,field) DO UPDATE SET value=excluded.value",params![game,field,value])?;
            } else {
                tx.execute(
                    "DELETE FROM user_overrides WHERE game_id=?1 AND field=?2",
                    params![game, field],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }
    pub fn set_tags(&mut self, id: &str, tags: &[String]) -> Result<()> {
        ensure!(
            tags.len() <= 32 && tags.iter().all(|t| !t.trim().is_empty() && t.len() <= 64),
            "Use up to 32 tags, each at most 64 bytes"
        );
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM game_tags WHERE game_id=?1", [id])?;
        for tag in tags {
            tx.execute(
                "INSERT OR IGNORE INTO tags VALUES(?1,?2)",
                params![Uuid::new_v4().to_string(), tag.trim()],
            )?;
            tx.execute(
                "INSERT OR IGNORE INTO game_tags SELECT ?1,id FROM tags WHERE name=?2",
                params![id, tag.trim()],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
    pub fn save_details(
        &mut self,
        id: &str,
        title: &str,
        description: &str,
        tags: &[String],
    ) -> Result<()> {
        ensure!(
            !title.trim().is_empty() && title.len() <= 2048 && description.len() <= 65536,
            "Invalid game details"
        );
        ensure!(
            tags.len() <= 32 && tags.iter().all(|t| !t.trim().is_empty() && t.len() <= 64),
            "Use up to 32 tags, each at most 64 bytes"
        );
        let tx = self.conn.transaction()?;
        for (field, value) in [("title", title), ("description", description)] {
            tx.execute("INSERT INTO user_overrides VALUES(?1,?2,?3,1) ON CONFLICT(game_id,field) DO UPDATE SET value=excluded.value",params![id,field,value])?;
        }
        tx.execute("DELETE FROM game_tags WHERE game_id=?1", [id])?;
        for tag in tags {
            tx.execute(
                "INSERT OR IGNORE INTO tags VALUES(?1,?2)",
                params![Uuid::new_v4().to_string(), tag.trim()],
            )?;
            tx.execute(
                "INSERT OR IGNORE INTO game_tags SELECT ?1,id FROM tags WHERE name=?2",
                params![id, tag.trim()],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
    pub fn set_profile(&mut self, game: &str, label: &str, target: &LaunchTarget) -> Result<()> {
        target.validate()?;
        let tx = self.conn.transaction()?;
        tx.execute(
            "UPDATE launch_profiles SET preferred=0 WHERE game_id=?1",
            [game],
        )?;
        tx.execute("INSERT INTO launch_profiles(id,game_id,label,target_json,preferred,origin) VALUES(?1,?2,?3,?4,1,'user')",params![Uuid::new_v4().to_string(),game,label,serde_json::to_string(target)?])?;
        tx.commit()?;
        Ok(())
    }
    pub fn prefer_profile(&mut self, game: &str, profile: &str) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "UPDATE launch_profiles SET preferred=(id=?2) WHERE game_id=?1",
            params![game, profile],
        )?;
        tx.commit()?;
        Ok(())
    }
    pub fn merge(&mut self, into: &str, other: &str) -> Result<()> {
        ensure!(into != other, "Choose two different games");
        let tx = self.conn.transaction()?;
        let count: i64 = tx.query_row(
            "SELECT count(*) FROM games WHERE id IN(?1,?2)",
            params![into, other],
            |r| r.get(0),
        )?;
        ensure!(count == 2, "Game no longer exists");
        let running: i64 = tx.query_row(
            "SELECT count(*) FROM play_sessions WHERE game_id IN(?1,?2) AND state='running'",
            params![into, other],
            |r| r.get(0),
        )?;
        ensure!(
            running == 0,
            "Finish directly tracked play sessions before merging games"
        );
        tx.execute(
            "UPDATE jobs SET state='cancelled' WHERE game_id=?1 AND state IN('pending','running')",
            [other],
        )?;
        tx.execute("INSERT OR REPLACE INTO identity_overrides SELECT id,?1,?3 FROM catalog_entries WHERE game_id=?2",params![into,other,now()])?;
        for table in ["catalog_entries", "launch_profiles", "play_sessions"] {
            tx.execute(
                &format!("UPDATE {table} SET game_id=?1 WHERE game_id=?2"),
                params![into, other],
            )?;
        }
        for (table, columns) in [
            ("game_tags", "tag_id"),
            ("metadata_values", "field,provider,value,fetched_at"),
            ("user_overrides", "field,value,locked"),
            ("external_ids", "provider,external_id,user_approved"),
            (
                "artwork_assets",
                "kind,provider,path,thumbnail,source_url,selected_at",
            ),
        ] {
            tx.execute(&format!("INSERT OR IGNORE INTO {table}(game_id,{columns}) SELECT ?1,{columns} FROM {table} WHERE game_id=?2"),params![into,other])?;
        }
        // Original canonical record remains as a historical metadata container if it has conflicts.
        tx.execute("UPDATE games SET favorite=MAX(favorite,(SELECT favorite FROM games WHERE id=?2)) WHERE id=?1",params![into,other])?;
        tx.execute(
            "INSERT OR IGNORE INTO game_tags SELECT ?1,tag_id FROM game_tags WHERE game_id=?2",
            params![into, other],
        )?;
        // Hide empty canonical records through library() instead of deleting user data.
        tx.commit()?;
        Ok(())
    }
    pub fn split(&mut self, catalog: &str) -> Result<()> {
        let tx = self.conn.transaction()?;
        let (old, title): (String, String) = tx.query_row(
            "SELECT game_id,title FROM catalog_entries WHERE id=?1",
            [catalog],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let game = Uuid::new_v4().to_string();
        tx.execute(
            "INSERT INTO games VALUES(?1,?2,?3,0,?4)",
            params![game, title, normalize(&title), now()],
        )?;
        tx.execute(
            "UPDATE catalog_entries SET game_id=?2 WHERE id=?1",
            params![catalog, game],
        )?;
        tx.execute(
            "UPDATE launch_profiles SET game_id=?2 WHERE catalog_id=?1",
            params![catalog, game],
        )?;
        tx.execute(
            "INSERT OR REPLACE INTO identity_overrides VALUES(?1,?2,?3)",
            params![catalog, game, now()],
        )?;
        tx.execute(
            "INSERT OR IGNORE INTO game_tags SELECT ?1,tag_id FROM game_tags WHERE game_id=?2",
            params![game, old],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn source_states(&self) -> Result<Vec<SourceState>> {
        let mut q=self.conn.prepare("SELECT s.source,s.last_success,s.state,s.error,(SELECT count(*) FROM catalog_entries c WHERE c.source=s.source) FROM connector_state s")?;
        Ok(q.query_map([], |r| {
            Ok(SourceState {
                source: r.get(0)?,
                last_success: r.get(1)?,
                state: r.get(2)?,
                error: r.get(3)?,
                records: r.get::<_, u32>(4)? as usize,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
    }
    pub fn sync_history(&self) -> Result<Vec<SyncRun>> {
        let mut q=self.conn.prepare("SELECT id,source,started_at,finished_at,state,added,changed,unavailable,error FROM sync_runs ORDER BY id DESC LIMIT 100")?;
        Ok(q.query_map([], |r| {
            Ok(SyncRun {
                id: r.get(0)?,
                source: r.get(1)?,
                started: r.get(2)?,
                finished: r.get(3)?,
                state: r.get(4)?,
                added: r.get(5)?,
                changed: r.get(6)?,
                unavailable: r.get(7)?,
                error: r.get(8)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
    }
    pub fn start_session(&self, game: &str, profile: &str, tracked: bool) -> Result<String> {
        let id = Uuid::new_v4().to_string();
        self.conn.execute("INSERT INTO play_sessions(id,game_id,profile_id,started_at,state) VALUES(?1,?2,?3,?4,?5)",params![id,game,profile,now(),if tracked {"running"} else {"untracked"}])?;
        Ok(id)
    }
    pub fn end_session(&self, id: &str, elapsed: Option<i64>) -> Result<()> {
        self.conn.execute(
            "UPDATE play_sessions SET ended_at=?2,duration_seconds=?3,state=?4 WHERE id=?1",
            params![
                id,
                now(),
                elapsed,
                if elapsed.is_some() {
                    "complete"
                } else {
                    "interrupted"
                }
            ],
        )?;
        Ok(())
    }

    pub fn enqueue(&self, game: &str, provider: &str) -> Result<()> {
        self.enqueue_asset(game, provider, ArtworkKind::Grid, None)
    }
    pub fn enqueue_asset(
        &self,
        game: &str,
        provider: &str,
        kind: ArtworkKind,
        selected_url: Option<&str>,
    ) -> Result<()> {
        ensure!(
            ["steamgriddb", "igdb"].contains(&provider),
            "Unknown metadata provider"
        );
        ensure!(
            provider == "steamgriddb" || (kind == ArtworkKind::Grid && selected_url.is_none()),
            "IGDB jobs do not download selected artwork"
        );
        ensure!(
            selected_url.is_none_or(|v| v.len() <= 4096),
            "Selected artwork URL is too long"
        );
        self.conn.execute(
            ENQUEUE_SQL,
            params![game, provider, now(), kind.key(), selected_url],
        )?;
        Ok(())
    }
    pub fn enqueue_assets(
        &mut self,
        provider: &str,
        requests: &[(String, ArtworkKind)],
    ) -> Result<usize> {
        ensure!(
            ["steamgriddb", "igdb"].contains(&provider),
            "Unknown metadata provider"
        );
        ensure!(
            requests.len() <= 400000
                && (provider == "steamgriddb"
                    || requests.iter().all(|(_, k)| *k == ArtworkKind::Grid)),
            "Invalid asset batch"
        );
        let tx = self.conn.transaction()?;
        let mut written = 0;
        let mut unique = HashSet::new();
        {
            let mut stmt = tx.prepare_cached(ENQUEUE_SQL)?;
            for (game, kind) in requests {
                if unique.insert((game, kind)) {
                    written +=
                        stmt.execute(params![game, provider, now(), kind.key(), None::<String>])?;
                }
            }
        }
        tx.commit()?;
        Ok(written)
    }
    pub fn jobs(&self) -> Result<Vec<Job>> {
        let mut q=self.conn.prepare("SELECT id,game_id,provider,state,attempts,error,available_at,asset_kind,generation,selected_url FROM jobs ORDER BY id DESC")?;
        Ok(q.query_map([], map_job)?.collect::<rusqlite::Result<_>>()?)
    }
    pub fn claim_job(&mut self) -> Result<Option<Job>> {
        let tx = self.conn.transaction()?;
        let mut job=tx.query_row("SELECT id,game_id,provider,state,attempts,error,available_at,asset_kind,generation,selected_url FROM jobs WHERE state='pending' AND attempts<5 AND available_at<=?1 ORDER BY id LIMIT 1",[now()],map_job).optional()?;
        if let Some(job) = &mut job {
            tx.execute("UPDATE jobs SET state='running',attempts=attempts+1,generation=generation+1 WHERE id=?1",[job.id])?;
            job.state = "running".into();
            job.attempts += 1;
            job.generation += 1;
        }
        tx.commit()?;
        Ok(job)
    }
    pub fn finish_job(&self, job: &Job, error: Option<&str>) -> Result<()> {
        let attempt = job.attempts;
        let state = if error.is_none() {
            "completed"
        } else if attempt < 5 {
            "pending"
        } else {
            "failed"
        };
        let jitter = (Uuid::new_v4().as_u128() % 17) as i64;
        self.conn.execute("UPDATE jobs SET state=?2,error=?3,available_at=?4 WHERE id=?1 AND state='running' AND generation=?5",params![job.id,state,error,now()+30*(1_i64<<attempt.min(10))+jitter,job.generation])?;
        Ok(())
    }
    pub fn cancel_jobs(&self, game: Option<&str>) -> Result<()> {
        self.conn.execute("UPDATE jobs SET state='cancelled',generation=generation+1 WHERE state IN('pending','running') AND (?1 IS NULL OR game_id=?1)",[game])?;
        Ok(())
    }
    pub fn cancel_job(&self, id: i64) -> Result<()> {
        self.conn.execute("UPDATE jobs SET state='cancelled',generation=generation+1 WHERE id=?1 AND state IN('pending','running')",[id])?;
        Ok(())
    }
    pub fn job_current(&self, job: &Job) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM jobs WHERE id=?1 AND generation=?2 AND state='running')",
            params![job.id, job.generation],
            |r| r.get(0),
        )?)
    }
    pub fn pause_jobs(&self) -> Result<()> {
        self.conn.execute("UPDATE jobs SET state='pending',attempts=MAX(0,attempts-1),generation=generation+1 WHERE state='running'",[])?;
        Ok(())
    }
    pub fn resume_cancelled(&self, game: Option<&str>) -> Result<()> {
        self.conn.execute("UPDATE jobs SET state='pending',attempts=0,error=NULL,available_at=?2,generation=generation+1 WHERE state='cancelled' AND (?1 IS NULL OR game_id=?1)",params![game,now()])?;
        Ok(())
    }
    pub fn artwork_locked(&self, game: &str, kind: ArtworkKind) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM user_overrides WHERE game_id=?1 AND field=?2)",
            params![game, format!("artwork.{}", kind.key())],
            |r| r.get(0),
        )?)
    }
    pub fn unlock_artwork(&self, game: &str, kind: ArtworkKind) -> Result<()> {
        self.conn.execute(
            "DELETE FROM user_overrides WHERE game_id=?1 AND field=?2",
            params![game, format!("artwork.{}", kind.key())],
        )?;
        Ok(())
    }
    pub fn artwork_references(&self) -> Result<HashSet<std::path::PathBuf>> {
        let mut q = self
            .conn
            .prepare("SELECT path,thumbnail FROM artwork_assets")?;
        let mut paths = HashSet::new();
        for row in q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (path, thumb) = row?;
            paths.insert(path.into());
            paths.insert(thumb.into());
        }
        Ok(paths)
    }
    pub fn external_id(&self, game: &str, provider: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT external_id FROM external_ids WHERE game_id=?1 AND provider=?2",
                params![game, provider],
                |r| r.get(0),
            )
            .optional()?)
    }
    pub fn approve_identity(&self, game: &str, provider: &str, id: &str) -> Result<()> {
        ensure!(
            ["steamgriddb", "igdb"].contains(&provider) && id.parse::<u64>().is_ok(),
            "Invalid provider identity"
        );
        self.conn.execute("INSERT INTO external_ids VALUES(?1,?2,?3,1) ON CONFLICT(game_id,provider) DO UPDATE SET external_id=excluded.external_id,user_approved=1",params![game,provider,id])?;
        Ok(())
    }
    pub fn apply_metadata(
        &mut self,
        game: &str,
        result: &MetadataResult,
        user_selected: bool,
    ) -> Result<()> {
        self.apply_metadata_kind(game, result, user_selected, ArtworkKind::Grid)
    }
    pub fn apply_metadata_kind(
        &mut self,
        game: &str,
        result: &MetadataResult,
        user_selected: bool,
        kind: ArtworkKind,
    ) -> Result<()> {
        let tx = self.conn.transaction()?;
        for (field, value) in [
            ("title", result.title.as_ref()),
            ("description", result.description.as_ref()),
        ] {
            if let Some(value) = value {
                tx.execute("INSERT INTO metadata_values VALUES(?1,?2,?3,?4,?5) ON CONFLICT(game_id,field,provider) DO UPDATE SET value=excluded.value,fetched_at=excluded.fetched_at",params![game,field,result.provider,value,now()])?;
            }
        }
        for (field, value) in &result.fields {
            ensure!(
                METADATA_FIELDS.contains(&field.as_str()) && value.len() <= 65536,
                "Invalid structured metadata field"
            );
            tx.execute("INSERT INTO metadata_values VALUES(?1,?2,?3,?4,?5) ON CONFLICT(game_id,field,provider) DO UPDATE SET value=excluded.value,fetched_at=excluded.fetched_at",params![game,field,result.provider,value,now()])?;
        }
        if let Some(id) = &result.external_id {
            tx.execute("INSERT INTO external_ids VALUES(?1,?2,?3,0) ON CONFLICT(game_id,provider) DO UPDATE SET external_id=excluded.external_id WHERE external_ids.user_approved=0",params![game,result.provider,id])?;
        }
        let artwork_locked: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM user_overrides WHERE game_id=?1 AND field=?2)",
            params![game, format!("artwork.{}", kind.key())],
            |r| r.get(0),
        )?;
        if let Some((path, thumb, url)) = &result.artwork
            && (!artwork_locked || user_selected)
        {
            tx.execute("INSERT INTO artwork_assets VALUES(?1,?7,?2,?3,?4,?5,?6) ON CONFLICT(game_id,kind) DO UPDATE SET provider=excluded.provider,path=excluded.path,thumbnail=excluded.thumbnail,source_url=excluded.source_url,selected_at=excluded.selected_at",params![game,result.provider,path.to_string_lossy(),thumb.to_string_lossy(),url,now(),kind.key()])?;
            if user_selected {
                tx.execute("INSERT INTO user_overrides VALUES(?1,?3,?2,1) ON CONFLICT(game_id,field) DO UPDATE SET value=excluded.value",params![game,path.to_string_lossy(),format!("artwork.{}",kind.key())])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn backup(&self, path: &Path) -> Result<()> {
        ensure!(
            !path.exists(),
            "Backup already exists; choose a new filename"
        );
        let file = tempfile::NamedTempFile::new_in(
            path.parent()
                .context("Backup requires a parent directory")?,
        )?;
        self.conn
            .backup(rusqlite::MAIN_DB, file.path(), None)
            .context("Create consistent SQLite backup")?;
        file.as_file().sync_all()?;
        file.persist_noclobber(path)
            .context("Commit SQLite backup")?;
        Ok(())
    }
    pub fn validate_backup(path: &Path) -> Result<()> {
        let conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        ensure!(
            conn.pragma_query_value::<i64, _>(None, "application_id", |r| r.get(0))? == APP_ID,
            "Not a BOHCA backup"
        );
        ensure!(
            (1..=VERSION).contains(&conn.pragma_query_value::<i64, _>(
                None,
                "user_version",
                |r| r.get(0)
            )?),
            "Unsupported backup schema"
        );
        let check: String = conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
        ensure!(check == "ok", "Backup integrity check failed");
        let violations: i64 =
            conn.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| {
                r.get(0)
            })?;
        ensure!(violations == 0, "Backup has broken references");
        validate_domain_rows(&conn)?;
        Ok(())
    }
    pub fn restore(&mut self, path: &Path, recovery: &Path) -> Result<()> {
        Self::validate_backup(path)?;
        self.backup(recovery)?;
        let upgraded = tempfile::NamedTempFile::new_in(
            recovery.parent().context("Recovery directory missing")?,
        )?;
        let source = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        source.backup(rusqlite::MAIN_DB, upgraded.path(), None)?;
        {
            let mut conn = Connection::open(upgraded.path())?;
            if conn.pragma_query_value::<i64, _>(None, "user_version", |r| r.get(0))? == 1 {
                migrate_v2(&mut conn)?;
            }
        }
        self.conn
            .restore(
                rusqlite::MAIN_DB,
                upgraded.path(),
                None::<fn(rusqlite::backup::Progress)>,
            )
            .context("Restore SQLite backup")?;
        self.conn
            .execute("UPDATE jobs SET state=CASE WHEN attempts>=5 THEN 'failed' ELSE 'pending' END,generation=generation+1 WHERE state='running'", [])?;
        self.conn.execute(
            "UPDATE play_sessions SET state='interrupted' WHERE state='running'",
            [],
        )?;
        Ok(())
    }
    pub fn export_json(&mut self, path: &Path) -> Result<()> {
        ensure!(
            !path.exists(),
            "Export already exists; choose a new filename"
        );
        let tx = self.conn.transaction()?;
        let mut tables = BTreeMap::new();
        for table in EXPORT_TABLES {
            let mut stmt = tx.prepare(&format!("SELECT * FROM {table}"))?;
            let columns: Vec<String> = stmt.column_names().into_iter().map(str::to_owned).collect();
            let rows = stmt
                .query_map([], |row| {
                    let mut values = serde_json::Map::new();
                    for (i, name) in columns.iter().enumerate() {
                        let value = match row.get_ref(i)? {
                            rusqlite::types::ValueRef::Null => serde_json::Value::Null,
                            rusqlite::types::ValueRef::Integer(n) => n.into(),
                            rusqlite::types::ValueRef::Real(n) => serde_json::json!(n),
                            rusqlite::types::ValueRef::Text(s) => {
                                String::from_utf8_lossy(s).into_owned().into()
                            }
                            rusqlite::types::ValueRef::Blob(_) => serde_json::Value::Null,
                        };
                        values.insert(name.clone(), value);
                    }
                    Ok(serde_json::Value::Object(values))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            tables.insert((*table).to_owned(), rows);
        }
        let export = LibraryExport {
            format: "bohca-library".into(),
            version: 1,
            exported_at: now(),
            tables,
        };
        let mut file = tempfile::NamedTempFile::new_in(
            path.parent()
                .context("Export requires a parent directory")?,
        )?;
        serde_json::to_writer_pretty(file.as_file_mut(), &export)?;
        file.as_file().sync_all()?;
        file.persist_noclobber(path).context("Commit JSON export")?;
        tx.commit()?;
        Ok(())
    }
    pub fn import_json(&mut self, path: &Path) -> Result<usize> {
        ensure!(
            std::fs::metadata(path)?.len() <= 64 * 1024 * 1024,
            "Import exceeds 64 MiB"
        );
        let export: LibraryExport =
            serde_json::from_reader(std::fs::File::open(path)?.take(64 * 1024 * 1024 + 1))
                .context("Read BOHCA JSON export")?;
        ensure!(
            export.format == "bohca-library" && export.version == 1,
            "Unsupported library export format"
        );
        ensure!(
            export
                .tables
                .keys()
                .all(|k| EXPORT_TABLES.contains(&k.as_str())),
            "Export contains unknown tables"
        );
        ensure!(
            export.tables.values().map(Vec::len).sum::<usize>() <= 500_000,
            "Too many imported records"
        );
        let tx = self.conn.transaction()?;
        tx.pragma_update(None, "defer_foreign_keys", true)?;
        let mut inserted = 0;
        for table in EXPORT_TABLES {
            let Some(rows) = export.tables.get(*table) else {
                continue;
            };
            let columns = {
                let mut q = tx.prepare(&format!("PRAGMA table_info({table})"))?;
                q.query_map([], |r| r.get::<_, String>(1))?
                    .collect::<rusqlite::Result<Vec<_>>>()?
            };
            let sql = format!(
                "INSERT OR IGNORE INTO {table}({}) VALUES({})",
                columns.join(","),
                (1..=columns.len())
                    .map(|i| format!("?{i}"))
                    .collect::<Vec<_>>()
                    .join(",")
            );
            let mut statement = tx.prepare(&sql)?;
            for row in rows {
                let object = row.as_object().context("Invalid export row")?;
                ensure!(
                    object.keys().all(|k| columns.contains(k)),
                    "Unknown column in export"
                );
                if *table == "launch_profiles" {
                    let target: LaunchTarget = serde_json::from_str(
                        object
                            .get("target_json")
                            .and_then(|v| v.as_str())
                            .context("Missing launch profile")?,
                    )?;
                    target.validate()?;
                }
                if *table == "games" {
                    Uuid::parse_str(
                        object
                            .get("id")
                            .and_then(|v| v.as_str())
                            .context("Missing game ID")?,
                    )?;
                    let title = object
                        .get("title")
                        .and_then(|v| v.as_str())
                        .context("Missing game title")?;
                    ensure!(
                        !title.trim().is_empty() && title.len() <= 2048,
                        "Invalid imported title"
                    );
                }
                if *table == "catalog_entries" {
                    Source::parse(
                        object
                            .get("source")
                            .and_then(|v| v.as_str())
                            .context("Missing catalog source")?,
                    )?;
                    let source_id = object
                        .get("source_id")
                        .and_then(|v| v.as_str())
                        .context("Missing source ID")?;
                    ensure!(
                        !source_id.is_empty() && source_id.len() <= 512,
                        "Invalid imported source ID"
                    );
                }
                if *table == "settings"
                    && object.get("key").and_then(|v| v.as_str()) == Some("application")
                {
                    let settings: Settings = serde_json::from_str(
                        object
                            .get("value")
                            .and_then(|v| v.as_str())
                            .context("Missing application settings")?,
                    )?;
                    ensure!(
                        settings.steam_roots.iter().all(|p| p.is_absolute()),
                        "Imported Steam roots must be absolute"
                    );
                }
                let mut values = vec![];
                for column in &columns {
                    let value = object
                        .get(column)
                        .context("Export row is missing a column")?;
                    values.push(match value {
                        serde_json::Value::Null => rusqlite::types::Value::Null,
                        serde_json::Value::String(s) => {
                            ensure!(s.len() <= 1024 * 1024, "Imported field too large");
                            rusqlite::types::Value::Text(s.clone())
                        }
                        serde_json::Value::Bool(b) => {
                            rusqlite::types::Value::Integer(i64::from(*b))
                        }
                        serde_json::Value::Number(n) => {
                            if let Some(i) = n.as_i64() {
                                rusqlite::types::Value::Integer(i)
                            } else {
                                bail_import_number()?
                            }
                        }
                        _ => anyhow::bail!("Invalid exported field"),
                    });
                }
                inserted += statement.execute(rusqlite::params_from_iter(values))?;
            }
        }
        validate_domain_rows(&tx)?;
        tx.execute(
            "UPDATE play_sessions SET state='interrupted' WHERE state='running'",
            [],
        )?;
        tx.commit()?;
        Ok(inserted)
    }
}
fn bail_import_number() -> Result<rusqlite::types::Value> {
    anyhow::bail!("Unsupported numeric value in library export")
}
fn migrate_v2(conn: &mut Connection) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute_batch(include_str!("migrate_v2.sql"))?;
    tx.pragma_update(None, "user_version", VERSION)?;
    tx.commit()?;
    Ok(())
}
fn map_job(r: &rusqlite::Row<'_>) -> rusqlite::Result<Job> {
    let kind: String = r.get(7)?;
    let kind = ArtworkKind::parse(&kind).map_err(|_| rusqlite::Error::InvalidQuery)?;
    Ok(Job {
        id: r.get(0)?,
        game_id: r.get(1)?,
        provider: r.get(2)?,
        state: r.get(3)?,
        attempts: r.get(4)?,
        error: r.get(5)?,
        available_at: r.get(6)?,
        asset_kind: kind,
        generation: r.get(8)?,
        selected_url: r.get(9)?,
    })
}
fn validate_domain_rows(conn: &Connection) -> Result<()> {
    let mut sources = conn.prepare("SELECT DISTINCT source FROM catalog_entries")?;
    for source in sources.query_map([], |r| r.get::<_, String>(0))? {
        Source::parse(&source?)?;
    }
    let mut profiles = conn.prepare("SELECT target_json FROM launch_profiles")?;
    for profile in profiles.query_map([], |r| r.get::<_, String>(0))? {
        let target: LaunchTarget = serde_json::from_str(&profile?)?;
        target.validate()?;
    }
    let settings: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key='application'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(settings) = settings {
        let settings: Settings = serde_json::from_str(&settings)?;
        ensure!(
            (64..=16384).contains(&settings.cache_limit_mib),
            "Invalid cache size limit"
        );
        ensure!(
            settings.steam_roots.iter().all(|p| p.is_absolute()),
            "Steam roots must be absolute"
        );
    }
    let bad_jobs:i64=conn.query_row("SELECT count(*) FROM jobs WHERE provider NOT IN('steamgriddb','igdb') OR attempts<0 OR attempts>5",[],|r|r.get(0))?;
    ensure!(bad_jobs == 0, "Library contains invalid metadata jobs");
    if conn.pragma_query_value::<i64, _>(None, "user_version", |r| r.get(0))? >= 2 {
        let bad:i64=conn.query_row("SELECT count(*) FROM jobs WHERE generation<0 OR asset_kind NOT IN('grid','hero','logo','icon') OR (provider='igdb' AND (asset_kind<>'grid' OR selected_url IS NOT NULL)) OR length(selected_url)>4096",[],|r|r.get(0))?;
        ensure!(bad == 0, "Library contains invalid asset jobs");
    }
    let mut assets = conn.prepare("SELECT DISTINCT kind FROM artwork_assets")?;
    for kind in assets.query_map([], |r| r.get::<_, String>(0))? {
        ArtworkKind::parse(&kind?)?;
    }
    Ok(())
}
#[derive(Serialize, Deserialize)]
pub struct LibraryExport {
    pub format: String,
    pub version: u32,
    pub exported_at: i64,
    pub tables: BTreeMap<String, Vec<serde_json::Value>>,
}

pub fn normalize(title: &str) -> String {
    title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub fn health(games: &[Game], sources: &[SourceState], jobs: &[Job]) -> Vec<Finding> {
    let mut findings = vec![];
    let mut titles: HashMap<String, Vec<&Game>> = HashMap::new();
    for game in games {
        let mut add = |category: &str, severity: &str, reason: String, repair: &str| {
            findings.push(Finding {
                id: format!("{}:{category}", game.id),
                game_id: Some(game.id.clone()),
                source: None,
                category: category.into(),
                severity: severity.into(),
                reason,
                repair: repair.into(),
            })
        };
        if game.artwork.as_ref().is_none_or(|p| !p.is_file()) {
            add(
                "artwork",
                "info",
                "No usable grid artwork on disk".into(),
                "Search artwork",
            );
        }
        for profile in &game.profiles {
            if let LaunchTarget::Executable { path, .. } = &profile.target
                && !path.is_file()
            {
                add(
                    "launch_path",
                    "warning",
                    format!("{} is missing", path.display()),
                    "Edit launch profile",
                );
            }
        }
        titles.entry(normalize(&game.title)).or_default().push(game);
    }
    for candidates in titles.values().filter(|items| items.len() > 1) {
        for game in candidates {
            findings.push(Finding {
                id: format!("{}:duplicate", game.id),
                game_id: Some(game.id.clone()),
                source: None,
                category: "identity".into(),
                severity: "info".into(),
                reason: "Same-title candidate; editions have not been merged automatically".into(),
                repair: "Review / merge manually".into(),
            });
        }
    }
    for source in sources {
        if source.error.is_some() || source.last_success.is_some_and(|t| now() - t > 7 * 86400) {
            findings.push(Finding {
                id: format!("source:{}", source.source),
                game_id: None,
                source: Some(source.source.clone()),
                category: "source".into(),
                severity: "warning".into(),
                reason: source
                    .error
                    .clone()
                    .unwrap_or_else(|| "Last successful sync is over seven days old".into()),
                repair: "Rescan source".into(),
            });
        }
    }
    for job in jobs.iter().filter(|j| j.state == "failed") {
        findings.push(Finding {
            id: format!("job:{}", job.id),
            game_id: Some(job.game_id.clone()),
            source: None,
            category: "metadata".into(),
            severity: "warning".into(),
            reason: job
                .error
                .clone()
                .unwrap_or_else(|| "Metadata job failed".into()),
            repair: "Retry metadata".into(),
        });
    }
    findings
}
