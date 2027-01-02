//! SQLite repository, accessed exclusively from a background worker.
use anyhow::{Context, Result, ensure};
use bohca_core::edits::{Change, Edit, FINISHED_ON, Status, UserProfile};
use bohca_core::facts::{FACT_FIELDS, LANGUAGES_FIELD, MODES_FIELD, SERIES_FIELD, SIZE_FIELD};
use bohca_core::goal::read_day;
use bohca_core::t;
use bohca_core::*;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io::Read,
    path::Path,
    time::Duration,
};

mod accounts;
pub mod achievements;
mod activity;
mod downloads;
mod edits;
mod frames;
mod galaxy;
mod identity;
mod notices;
mod pc_sync;
mod playnite;
mod sync;
mod wishes;
const VERSION: i64 = 17;
/// Closes sessions whose game cannot be followed any more, keeping the time saved so far.
const CLOSE_SESSIONS: &str = "UPDATE play_sessions SET state=CASE WHEN duration_seconds>0 THEN 'complete' ELSE 'interrupted' END,ended_at=seen_at WHERE state='running'";
const APP_ID: i64 = 0x424F4843;
const ENQUEUE_SQL: &str = "INSERT INTO jobs(game_id,provider,state,available_at,asset_kind,selected_url) VALUES(?1,?2,'pending',?3,?4,?5) ON CONFLICT(game_id,provider,asset_kind) DO UPDATE SET state='pending',attempts=0,error=NULL,available_at=excluded.available_at,generation=jobs.generation+1,selected_url=excluded.selected_url WHERE jobs.state<>'running'";
const EXPORT_TABLES: &[&str] = &[
    "games",
    "catalog_entries",
    "entitlements",
    "entitlement_observations",
    "store_accounts",
    "catalog_identity",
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
    "identity_decisions",
    "completion_times",
    "achievement_sets",
    "achievements",
    "achievement_marks",
    "wishes",
    "settings",
];

/// Where the library's games live on this PC.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct GameLocations {
    pub folders: Vec<(String, std::path::PathBuf)>,
    pub executables: Vec<(String, std::path::PathBuf)>,
}

/// A play session that BOHCA did not see end.
#[derive(Debug, PartialEq, Eq)]
pub struct OpenSession {
    pub id: String,
    pub game: String,
    /// Not started from BOHCA.
    pub outside: bool,
    pub started_at: i64,
    pub played: i64,
    pub idle: i64,
    /// Unix seconds of the last save.
    pub seen_at: i64,
    /// How long the PC had been awake by then.
    pub awake_ms: Option<i64>,
}

pub struct Database {
    conn: Connection,
    // Keep the OS lock until after SQLite closes; crash recovery must have one owner.
    _instance_lock: std::fs::File,
}
fn store_completion_time(
    conn: &Connection,
    game: &str,
    entry: &CompletionTime,
    updated_at: i64,
) -> Result<()> {
    ensure!(
        (0..=100_000 * 3600).contains(&entry.seconds),
        t!("database.completion_estimate_is_out_of_range")
    );
    ensure!(
        matches!(entry.source.as_str(), "hltb" | "manual" | "import"),
        t!("database.unknown_completion_source")
    );
    ensure!(
        matches!(
            entry.confidence.as_str(),
            "confirmed" | "manual" | "unverified"
        ),
        t!("database.unknown_completion_confidence")
    );
    ensure!(
        !entry.provided_by.is_empty()
            && entry.provided_by.len() <= 64
            && !entry.provided_by.chars().any(char::is_control),
        t!("database.invalid_completion_author")
    );
    ensure!(
        entry
            .source_url
            .as_ref()
            .is_none_or(|url| url.len() <= 4096 && !url.chars().any(char::is_control)),
        t!("database.invalid_completion_source_url")
    );
    conn.execute("INSERT INTO completion_times(game_id,style,seconds,source,source_url,confidence,provided_by,updated_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8) ON CONFLICT(game_id,style) DO UPDATE SET seconds=excluded.seconds,source=excluded.source,source_url=excluded.source_url,confidence=excluded.confidence,provided_by=excluded.provided_by,updated_at=excluded.updated_at",params![game,entry.style.key(),entry.seconds,entry.source,entry.source_url,entry.confidence,entry.provided_by,updated_at])?;
    Ok(())
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).context(t!("database.create_library_directory"))?;
        }
        let mut lock_path = path.as_os_str().to_os_string();
        lock_path.push(".lock");
        let instance_lock = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(Path::new(&lock_path))
            .context(t!("database.open_library_ownership_lock"))?;
        instance_lock
            .try_lock()
            .context(t!("database.cannot_acquire_library_ownership_close"))?;
        let mut conn = Connection::open(path).context(t!("database.open_bohca_library"))?;
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.pragma_update(None, "foreign_keys", true)?;
        conn.pragma_update(None, "trusted_schema", false)?;
        let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        ensure!(
            version <= VERSION,
            t!(
                "database.library_schema_is_newer_than_this",
                version = version
            )
        );
        if version == 0 {
            let existing:i64=conn.query_row("SELECT count(*) FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'",[],|r|r.get(0))?;
            ensure!(
                existing == 0,
                t!("database.refusing_to_initialize_an_unrelated")
            );
            let tx = conn.transaction()?;
            tx.execute_batch(include_str!("schema.sql"))?;
            tx.execute_batch(include_str!("migrate_v4.sql"))?;
            tx.execute_batch(include_str!("migrate_v5.sql"))?;
            tx.execute_batch(include_str!("migrate_v6.sql"))?;
            tx.execute_batch(include_str!("migrate_v7.sql"))?;
            tx.execute_batch(include_str!("migrate_v8.sql"))?;
            tx.execute_batch(include_str!("migrate_v9.sql"))?;
            tx.execute_batch(include_str!("migrate_v10.sql"))?;
            tx.execute_batch(include_str!("migrate_v11.sql"))?;
            tx.execute_batch(include_str!("migrate_v12.sql"))?;
            tx.execute_batch(include_str!("migrate_v13.sql"))?;
            tx.execute_batch(include_str!("migrate_v14.sql"))?;
            tx.execute_batch(include_str!("migrate_v15.sql"))?;
            tx.execute_batch(include_str!("migrate_v16.sql"))?;
            tx.execute_batch(include_str!("migrate_v17.sql"))?;
            tx.pragma_update(None, "user_version", VERSION)?;
            tx.pragma_update(None, "application_id", APP_ID)?;
            tx.commit()?;
        }
        let app_id: i64 = conn.pragma_query_value(None, "application_id", |r| r.get(0))?;
        ensure!(app_id == APP_ID, t!("database.this_file_is_not_a_bohca"));
        if version == 1 {
            let recovery =
                path.with_file_name(format!("before-schema-2-{}.sqlite3", Uuid::new_v4()));
            conn.backup(rusqlite::MAIN_DB, &recovery, None)?;
            migrate_v2(&mut conn)?;
        }
        if (1..3).contains(&version) {
            let recovery =
                path.with_file_name(format!("before-schema-3-{}.sqlite3", Uuid::new_v4()));
            conn.backup(rusqlite::MAIN_DB, &recovery, None)?;
            migrate_v3(&mut conn)?;
        }
        if (1..4).contains(&version) {
            let recovery =
                path.with_file_name(format!("before-schema-4-{}.sqlite3", Uuid::new_v4()));
            conn.backup(rusqlite::MAIN_DB, &recovery, None)?;
            migrate_v4(&mut conn)?;
        }
        if (1..5).contains(&version) {
            let recovery =
                path.with_file_name(format!("before-schema-5-{}.sqlite3", Uuid::new_v4()));
            conn.backup(rusqlite::MAIN_DB, &recovery, None)?;
            migrate_v5(&mut conn)?;
        }
        if (1..6).contains(&version) {
            let recovery =
                path.with_file_name(format!("before-schema-6-{}.sqlite3", Uuid::new_v4()));
            conn.backup(rusqlite::MAIN_DB, &recovery, None)?;
            migrate_v6(&mut conn)?;
        }
        if (1..7).contains(&version) {
            let recovery =
                path.with_file_name(format!("before-schema-7-{}.sqlite3", Uuid::new_v4()));
            conn.backup(rusqlite::MAIN_DB, &recovery, None)?;
            migrate_v7(&mut conn)?;
        }
        if (1..8).contains(&version) {
            let recovery =
                path.with_file_name(format!("before-schema-8-{}.sqlite3", Uuid::new_v4()));
            conn.backup(rusqlite::MAIN_DB, &recovery, None)?;
            migrate_v8(&mut conn)?;
        }
        if (1..9).contains(&version) {
            let recovery =
                path.with_file_name(format!("before-schema-9-{}.sqlite3", Uuid::new_v4()));
            conn.backup(rusqlite::MAIN_DB, &recovery, None)?;
            migrate_v9(&mut conn)?;
        }
        if (1..10).contains(&version) {
            let recovery =
                path.with_file_name(format!("before-schema-10-{}.sqlite3", Uuid::new_v4()));
            conn.backup(rusqlite::MAIN_DB, &recovery, None)?;
            migrate_v10(&mut conn)?;
        }
        if (1..11).contains(&version) {
            let recovery =
                path.with_file_name(format!("before-schema-11-{}.sqlite3", Uuid::new_v4()));
            conn.backup(rusqlite::MAIN_DB, &recovery, None)?;
            migrate_v11(&mut conn)?;
        }
        if (1..12).contains(&version) {
            let recovery =
                path.with_file_name(format!("before-schema-12-{}.sqlite3", Uuid::new_v4()));
            conn.backup(rusqlite::MAIN_DB, &recovery, None)?;
            migrate_v12(&mut conn)?;
        }
        if (1..13).contains(&version) {
            let recovery =
                path.with_file_name(format!("before-schema-13-{}.sqlite3", Uuid::new_v4()));
            conn.backup(rusqlite::MAIN_DB, &recovery, None)?;
            migrate_v13(&mut conn)?;
        }
        if (1..14).contains(&version) {
            let recovery =
                path.with_file_name(format!("before-schema-14-{}.sqlite3", Uuid::new_v4()));
            conn.backup(rusqlite::MAIN_DB, &recovery, None)?;
            migrate_v14(&mut conn)?;
        }
        if (1..15).contains(&version) {
            let recovery =
                path.with_file_name(format!("before-schema-15-{}.sqlite3", Uuid::new_v4()));
            conn.backup(rusqlite::MAIN_DB, &recovery, None)?;
            migrate_v15(&mut conn)?;
        }
        if (1..16).contains(&version) {
            let recovery =
                path.with_file_name(format!("before-schema-16-{}.sqlite3", Uuid::new_v4()));
            conn.backup(rusqlite::MAIN_DB, &recovery, None)?;
            migrate_v16(&mut conn)?;
        }
        if (1..17).contains(&version) {
            let recovery =
                path.with_file_name(format!("before-schema-17-{}.sqlite3", Uuid::new_v4()));
            conn.backup(rusqlite::MAIN_DB, &recovery, None)?;
            migrate_v17(&mut conn)?;
        }
        conn.execute("UPDATE store_accounts SET state='NeedsUserAction' WHERE connection_mode IN('legendary','gog_web','epic_native','amazon_native','xbox_store','itch_api') AND state IN('Connected','Connecting','Refreshing')",[])?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "cache_size", -64000)?;
        conn.pragma_update(None, "mmap_size", 268435456)?;
        conn.pragma_update(None, "temp_store", "MEMORY")?;
        conn.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_play_sessions_game_state ON play_sessions(game_id, state, duration_seconds);
             CREATE INDEX IF NOT EXISTS idx_jobs_pending_claim ON jobs(state, available_at, provider, asset_kind, id);
             CREATE INDEX IF NOT EXISTS idx_metadata_values_provider_fetched ON metadata_values(game_id, field, provider, fetched_at DESC);"
        )?;
        // Sessions with saved progress stay open: the caller finds out whether the game still
        // runs. Without any, nothing is claimed; those remain visible in exports.
        conn.execute(
            "UPDATE play_sessions SET state='interrupted' WHERE state='running' AND seen_at IS NULL",
            [],
        )?;
        conn.execute("UPDATE jobs SET state=CASE WHEN attempts>=5 THEN 'failed' ELSE 'pending' END,generation=generation+1 WHERE state='running'", [])?;
        conn.execute(
            "UPDATE sync_runs SET state='failed',finished_at=?1,error=?2 WHERE state='running'",
            params![now(), t!("database.application_stopped_during_sync")],
        )?;
        conn.execute(
            "UPDATE connector_state SET state='stale',error=?1 WHERE state='running'",
            [t!("database.previous_operation_interrupted")],
        )?;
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
            serde_json::from_str(&s).context(t!("database.read_saved_settings"))
        })
    }
    /// A small thing BOHCA has to know the next time.
    pub fn remembered(&self, key: &str) -> Result<Option<String>> {
        let key = format!("bohca:{key}");
        Ok(self
            .conn
            .query_row("SELECT value FROM settings WHERE key=?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }
    pub fn remember(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute("INSERT INTO settings VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[&format!("bohca:{key}"),value])?;
        Ok(())
    }
    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        ensure!(
            settings.store_market.len() == 2
                && settings
                    .store_market
                    .bytes()
                    .all(|b| b.is_ascii_uppercase()),
            t!("database.microsoft_store_region_must_be_a")
        );
        ensure!(
            (settings.companions.iter()).all(|companion| companion.program.is_absolute()),
            t!("core.executable_path_must_be_absolute")
        );
        ensure!(settings.setup_step <= 10, t!("database.invalid_setup_step"));
        ensure!(
            (64..=16384).contains(&settings.cache_limit_mib),
            t!("database.cache_limit_must_be_64_16384")
        );
        self.conn.execute("INSERT INTO settings VALUES('application',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[serde_json::to_string(settings)?])?;
        Ok(())
    }
    pub fn add_manual(&mut self, title: &str, target: LaunchTarget) -> Result<String> {
        target.validate()?;
        ensure!(!title.trim().is_empty(), t!("common.enter_a_game_title"));
        if let LaunchTarget::Executable { path, .. } = &target {
            ensure!(
                path.is_file(),
                t!("database.executable_does_not_exist", path = path.display())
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
                    identities: Default::default(),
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

    /// Console games whose file is gone are only listed if they were played.
    pub fn library(&self) -> Result<Vec<Game>> {
        self.read_games(None)
    }
    /// One game as the library has it, without reading all the others.
    pub fn game(&self, id: &str) -> Result<Option<Game>> {
        Ok(self.read_games(Some(id))?.pop())
    }
    /// The game with this copy of a store.
    pub fn game_of(&self, source: Source, source_id: &str) -> Result<Option<Game>> {
        let id: Option<String> = (self.conn)
            .query_row(
                "SELECT game_id FROM catalog_entries WHERE source=?1 AND source_id=?2",
                params![source.key(), source_id],
                |r| r.get(0),
            )
            .optional()?;
        match id {
            Some(id) => self.game(&id),
            None => Ok(None),
        }
    }
    fn read_games(&self, only: Option<&str>) -> Result<Vec<Game>> {
        // Every query below is told the one game, or takes all.
        let one = |column: &str| match only {
            Some(_) => format!("{column}=?1"),
            None => "TRUE".to_owned(),
        };
        let copies = match only {
            Some(_) => "catalog_id IN(SELECT id FROM catalog_entries WHERE game_id=?1)",
            None => "TRUE",
        };
        let bound = || rusqlite::params_from_iter(only);
        let mut statement=self.conn.prepare(&format!("SELECT g.id,COALESCE((SELECT value FROM user_overrides WHERE game_id=g.id AND field='title'),(SELECT value FROM metadata_values WHERE game_id=g.id AND field='title' AND provider='igdb' ORDER BY fetched_at DESC LIMIT 1),g.title),g.favorite,COALESCE((SELECT value FROM user_overrides WHERE game_id=g.id AND field='description'),(SELECT value FROM metadata_values WHERE game_id=g.id AND field='description' AND provider<>'generated' AND trim(value)<>'' ORDER BY fetched_at DESC LIMIT 1),''),COALESCE((SELECT sum(duration_seconds) FROM play_sessions WHERE game_id=g.id AND state='complete'),0),(SELECT max(started_at) FROM play_sessions WHERE game_id=g.id),EXISTS(SELECT 1 FROM user_overrides WHERE game_id=g.id AND field='title'),COALESCE((SELECT sum(idle_seconds) FROM play_sessions WHERE game_id=g.id AND state='complete'),0) FROM games g WHERE {} AND NOT EXISTS(SELECT 1 FROM user_overrides u WHERE u.game_id=g.id AND u.field='hidden') AND EXISTS(SELECT 1 FROM catalog_entries c WHERE c.game_id=g.id AND (c.source<>'emulated' OR EXISTS(SELECT 1 FROM installations i WHERE i.catalog_id=c.id AND i.present=1) OR EXISTS(SELECT 1 FROM play_sessions s WHERE s.game_id=g.id))) ORDER BY g.normalized_title,g.id", one("g.id")))?;
        let mut games = statement
            .query_map(bound(), |r| {
                let title: String = r.get(1)?;
                Ok(Game {
                    id: r.get(0)?,
                    sort_title: normalize(&title),
                    title,
                    favorite: r.get(2)?,
                    description: r.get(3)?,
                    observed_seconds: r.get(4)?,
                    idle_seconds: r.get(7)?,
                    last_played: r.get(5)?,
                    title_locked: r.get(6)?,
                    status: None,
                    finished_on: None,
                    notes: String::new(),
                    tags: vec![],
                    records: vec![],
                    profiles: vec![],
                    artwork: None,
                    thumbnail: None,
                    assets: vec![],
                    metadata: BTreeMap::new(),
                    metadata_locked: vec![],
                    completion_times: vec![],
                    achievements: None,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let indices: HashMap<String, usize> = games
            .iter()
            .enumerate()
            .map(|(i, g)| (g.id.clone(), i))
            .collect();
        let mut q=self.conn.prepare(&format!("SELECT c.game_id,c.id,c.source,c.source_id,c.title,EXISTS(SELECT 1 FROM installations i WHERE i.catalog_id=c.id AND present=1),EXISTS(SELECT 1 FROM entitlements e WHERE e.catalog_id=c.id AND kind='owned' AND active=1),EXISTS(SELECT 1 FROM entitlements e WHERE e.catalog_id=c.id AND kind='subscription' AND active=1),c.imported_playtime_seconds FROM catalog_entries c WHERE {} ORDER BY c.rowid", one("c.game_id")))?;
        for row in q.query_map(bound(), |r| {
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
                    observations: vec![],
                    active_owned: owned,
                    installations: vec![],
                    identities: BTreeMap::new(),
                });
            }
        }
        let catalog_indices: HashMap<String, (usize, usize)> = games
            .iter()
            .enumerate()
            .flat_map(|(gi, g)| {
                g.records
                    .iter()
                    .enumerate()
                    .map(move |(ri, r)| (r.id.clone(), (gi, ri)))
            })
            .collect();
        let mut q=self.conn.prepare(&format!("SELECT catalog_id,kind,origin,account_key,first_observed,last_observed FROM entitlement_observations WHERE {} ORDER BY rowid", copies))?;
        for row in q.query_map(bound(), |r| {
            Ok((
                r.get::<_, String>(0)?,
                EntitlementObservation {
                    kind: r.get(1)?,
                    origin: r.get(2)?,
                    account_key: r.get(3)?,
                    first_observed: r.get(4)?,
                    last_observed: r.get(5)?,
                },
            ))
        })? {
            let (id, obs) = row?;
            if let Some(&(gi, ri)) = catalog_indices.get(&id) {
                games[gi].records[ri].observations.push(obs);
            }
        }
        let mut q = self.conn.prepare(&format!(
            "SELECT catalog_id,path FROM installations WHERE present=1 AND {} ORDER BY rowid",
            copies
        ))?;
        for row in q.query_map(bound(), |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })? {
            let (id, path) = row?;
            if let Some(&(gi, ri)) = catalog_indices.get(&id) {
                games[gi].records[ri].installations.push(path.into());
            }
        }
        let mut q = self.conn.prepare(&format!(
            "SELECT catalog_id,field,value FROM catalog_identity WHERE {}",
            copies
        ))?;
        for row in q.query_map(bound(), |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })? {
            let (id, key, value) = row?;
            if let Some(&(gi, ri)) = catalog_indices.get(&id) {
                games[gi].records[ri].identities.insert(key, value);
            }
        }
        let mut achievements = self.achievement_progress(false)?;
        for game in &mut games {
            game.achievements = achievements.remove(&game.id);
        }
        let account_keys: HashMap<_, _> = self
            .store_accounts()?
            .into_iter()
            .map(|a| (a.source.key(), a.account_key))
            .collect();
        for record in games.iter_mut().flat_map(|g| &mut g.records) {
            if record.source == Source::Xbox {
                record.subscription = record
                    .identities
                    .get("subscription_valid_until")
                    .and_then(|v| v.parse::<i64>().ok())
                    .is_some_and(|end| end > now())
                    && record
                        .identities
                        .get("subscription_account")
                        .is_some_and(|key| account_keys.get("xbox") == Some(key))
                    && record.observations.iter().any(|o| {
                        o.kind == "subscription"
                            && o.origin == "native"
                            && record.identities.get("subscription_account") == Some(&o.account_key)
                    });
            }
            record.active_owned = record.observations.iter().any(|o| {
                o.kind == "owned"
                    && account_keys
                        .get(record.source.key())
                        .is_none_or(|key| key == &o.account_key)
            });
        }
        let mut q=self.conn.prepare(&format!("SELECT game_id,id,label,target_json,preferred,origin='user' FROM launch_profiles WHERE source_available=1 AND {} ORDER BY preferred DESC,label", one("game_id")))?;
        for row in q.query_map(bound(), |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, bool>(4)?,
                r.get::<_, bool>(5)?,
            ))
        })? {
            let (gid, id, label, target, preferred, own) = row?;
            if let Some(&i) = indices.get(&gid) {
                games[i].profiles.push(LaunchProfile {
                    id,
                    label,
                    target: serde_json::from_str(&target)?,
                    preferred,
                    own,
                });
            }
        }
        let mut q=self.conn.prepare(&format!("SELECT gt.game_id,t.name FROM game_tags gt JOIN tags t ON gt.tag_id=t.id WHERE {} ORDER BY t.name", one("gt.game_id")))?;
        for row in q.query_map(bound(), |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })? {
            let (gid, tag) = row?;
            if let Some(&i) = indices.get(&gid) {
                games[i].tags.push(tag);
            }
        }
        let mut q = self
            .conn
            .prepare(&format!("SELECT a.game_id,a.path,a.thumbnail,a.kind,EXISTS(SELECT 1 FROM user_overrides u WHERE u.game_id=a.game_id AND u.field='artwork.'||a.kind) FROM artwork_assets a WHERE {} AND ((a.provider<>'bohca_procedural' AND a.source_url NOT LIKE 'procedural:%') OR EXISTS(SELECT 1 FROM user_overrides u WHERE u.game_id=a.game_id AND u.field='artwork.'||a.kind)) ORDER BY a.rowid", one("a.game_id")))?;
        for row in q.query_map(bound(), |r| {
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
            .prepare(&format!("SELECT game_id,field,value FROM metadata_values WHERE {} AND provider IN('igdb','steam','gog','wikidata','bohca') AND trim(value)<>'' ORDER BY CASE provider WHEN 'igdb' THEN 0 ELSE 1 END,fetched_at DESC", one("game_id")))?;
        for row in fields.query_map(bound(), |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })? {
            let (game, field, value) = row?;
            if (METADATA_FIELDS.contains(&field.as_str()) || FACT_FIELDS.contains(&field.as_str()))
                && let Some(&i) = indices.get(&game)
            {
                games[i].metadata.entry(field).or_insert(value);
            }
        }
        let mut imported = self.conn.prepare(&format!(
            "SELECT game_id,field,value FROM metadata_values WHERE {} AND provider='playnite'",
            one("game_id")
        ))?;
        for row in imported.query_map(bound(), |r| {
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
                games[i].metadata.entry(field).or_insert(value);
            }
        }
        let mut fields = self.conn.prepare(&format!(
            "SELECT game_id,field,value FROM user_overrides WHERE {} ORDER BY rowid",
            one("game_id")
        ))?;
        for row in fields.query_map(bound(), |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })? {
            let (game, field, value) = row?;
            if let Some(&i) = indices.get(&game) {
                if METADATA_FIELDS.contains(&field.as_str()) || is_custom_field(&field) {
                    games[i].metadata_locked.push(field.clone());
                    games[i].metadata.insert(field, value);
                } else if field == "description" {
                    games[i].metadata_locked.push(field);
                } else if field == "status" {
                    games[i].status = Status::parse(&value);
                } else if field == FINISHED_ON {
                    games[i].finished_on = read_day(&value);
                } else if field == "notes" {
                    games[i].notes = value;
                }
            }
        }
        let mut completion = self.conn.prepare(&format!("SELECT game_id,style,seconds,source,source_url,confidence,provided_by,updated_at FROM completion_times WHERE {} ORDER BY rowid", one("game_id")))?;
        for row in completion.query_map(bound(), |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, i64>(7)?,
            ))
        })? {
            let (game, style, seconds, source, source_url, confidence, provided_by, updated_at) =
                row?;
            if let Some(&i) = indices.get(&game) {
                games[i].completion_times.push(CompletionTime {
                    style: CompletionStyle::parse(&style)?,
                    seconds,
                    source,
                    source_url,
                    confidence,
                    provided_by,
                    updated_at,
                });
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
    pub fn set_user_rating(&self, game: &str, score: Option<u8>) -> Result<()> {
        ensure!(
            score.is_none_or(|v| (1..=10).contains(&v)),
            t!("database.rating_must_be_between_1_and")
        );
        self.set_override(game, "user_rating", score.map(|v| v.to_string()).as_deref())
    }
    pub fn rename_tag(&mut self, old: &str, new: Option<&str>) -> Result<()> {
        let tx = self.conn.transaction()?;
        if let Some(new) = new {
            let new = new.trim();
            ensure!(
                !new.is_empty() && new.len() <= 64 && !new.chars().any(char::is_control),
                t!("database.invalid_tag_name")
            );
            if old == new {
                return Ok(());
            }
            tx.execute(
                "INSERT OR IGNORE INTO tags VALUES(?1,?2)",
                params![Uuid::new_v4().to_string(), new],
            )?;
            tx.execute("INSERT OR IGNORE INTO game_tags SELECT gt.game_id,t.id FROM game_tags gt JOIN tags original ON gt.tag_id=original.id CROSS JOIN tags t WHERE original.name=?1 AND t.name=?2",params![old,new])?;
        }
        tx.execute(
            "DELETE FROM game_tags WHERE tag_id IN (SELECT id FROM tags WHERE name=?1)",
            [old],
        )?;
        tx.execute("DELETE FROM tags WHERE name=?1", [old])?;
        tx.commit()?;
        Ok(())
    }
    /// Every copy of the hidden games: the source, its number and the title.
    pub fn hidden_copies(&self) -> Result<Vec<(Source, String, String)>> {
        let mut query = self.conn.prepare_cached("SELECT c.source,c.source_id,c.title FROM catalog_entries c JOIN user_overrides h ON h.game_id=c.game_id AND h.field='hidden'")?;
        let mut rows = query.query([])?;
        let mut copies = Vec::new();
        while let Some(row) = rows.next()? {
            copies.push((
                Source::parse(&row.get::<_, String>(0)?)?,
                row.get(1)?,
                row.get(2)?,
            ));
        }
        Ok(copies)
    }

    pub fn restore_hidden_games(&self) -> Result<()> {
        self.conn
            .execute("DELETE FROM user_overrides WHERE field='hidden'", [])?;
        Ok(())
    }
    pub fn set_override(&self, id: &str, field: &str, value: Option<&str>) -> Result<()> {
        ensure!(
            ["title", "description"].contains(&field) || METADATA_FIELDS.contains(&field),
            t!("database.unsupported_override_field")
        );
        if let Some(value) = value {
            ensure!(
                value.len() <= 65536 && (field != "title" || !value.trim().is_empty()),
                t!("database.invalid_override")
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
        ensure!(
            (fields.iter().flat_map(|f| f.keys())).all(|k| METADATA_FIELDS.contains(&k.as_str())),
            t!("database.invalid_structured_metadata_overrides")
        );
        let edits = METADATA_FIELDS
            .into_iter()
            .filter(|field| *field != "user_rating")
            .map(|field| Edit::Field {
                field: field.into(),
                value: fields.and_then(|f| f.get(field)).cloned(),
            });
        self.edit(game, edits)
    }
    /// Edits one game without a way back.
    fn edit(&mut self, game: &str, edits: impl IntoIterator<Item = Edit>) -> Result<()> {
        let changes: Vec<_> = (edits.into_iter())
            .map(|edit| Change {
                games: vec![game.to_owned()],
                edit,
            })
            .collect();
        self.edit_games(&changes)?;
        Ok(())
    }
    /// Store a completion estimate. Values are only ever written from an
    /// explicit user action, a user-confirmed provider match or an imported
    /// export; `source` records which. Replaces the same style in place.
    pub fn set_completion_time(&self, game: &str, entry: &CompletionTime) -> Result<()> {
        store_completion_time(&self.conn, game, entry, now())
    }
    /// One transaction; automated estimates never replace manual/imported values.
    pub fn apply_hltb_times(
        &self,
        game: &str,
        entries: &[CompletionTime],
        refresh: bool,
    ) -> Result<()> {
        ensure!(
            entries.len() <= 4 && entries.iter().all(|e| e.source == "hltb"),
            t!("database.invalid_hltb_result")
        );
        let tx = self.conn.unchecked_transaction()?;
        for entry in entries {
            let old: Option<String> = self
                .conn
                .query_row(
                    "SELECT source FROM completion_times WHERE game_id=?1 AND style=?2",
                    params![game, entry.style.key()],
                    |r| r.get(0),
                )
                .optional()?;
            if old.is_none() || (refresh && old.as_deref() == Some("hltb")) {
                self.set_completion_time(game, entry)?;
            }
        }
        tx.commit()?;
        Ok(())
    }
    pub fn clear_completion_time(&self, game: &str, style: CompletionStyle) -> Result<()> {
        self.conn.execute(
            "DELETE FROM completion_times WHERE game_id=?1 AND style=?2",
            params![game, style.key()],
        )?;
        Ok(())
    }
    pub fn set_tags(&mut self, id: &str, tags: &[String]) -> Result<()> {
        self.edit(id, [Edit::Tags(tags.to_vec())])
    }
    pub fn save_details(
        &mut self,
        id: &str,
        title: &str,
        description: &str,
        tags: &[String],
    ) -> Result<()> {
        let field = |field: &str, value: &str| Edit::Field {
            field: field.into(),
            value: Some(value.into()),
        };
        self.edit(
            id,
            [
                field("title", title),
                field("description", description),
                Edit::Tags(tags.to_vec()),
            ],
        )
    }
    pub fn set_profile(&mut self, game: &str, label: &str, target: &LaunchTarget) -> Result<()> {
        let id = Uuid::new_v4().to_string();
        let profile = UserProfile {
            id: id.clone(),
            label: label.into(),
            target: target.clone(),
        };
        self.edit(game, [Edit::AddProfile(profile), Edit::Prefer(Some(id))])
    }
    pub fn merge(&mut self, into: &str, other: &str) -> Result<()> {
        self.edit(into, [Edit::Merge(other.into())])
    }
    pub fn split(&mut self, catalog: &str) -> Result<()> {
        let game: String = self.conn.query_row(
            "SELECT game_id FROM catalog_entries WHERE id=?1",
            [catalog],
            |r| r.get(0),
        )?;
        self.edit(&game, [Edit::Split(catalog.into())])
    }

    pub fn start_session(
        &self,
        game: &str,
        profile: Option<&str>,
        tracked: bool,
    ) -> Result<String> {
        let id = Uuid::new_v4().to_string();
        self.conn.execute("INSERT INTO play_sessions(id,game_id,profile_id,started_at,state) VALUES(?1,?2,?3,?4,?5)",params![id,game,profile,now(),if tracked {"running"} else {"untracked"}])?;
        Ok(id)
    }
    /// `idle` is the part of `elapsed` during which nobody touched the PC.
    pub fn end_session(&self, id: &str, elapsed: Option<i64>, idle: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE play_sessions SET ended_at=?2,duration_seconds=?3,state=?4,idle_seconds=?5 WHERE id=?1",
            params![
                id,
                now(),
                elapsed,
                if elapsed.is_some() {
                    "complete"
                } else {
                    "interrupted"
                },
                idle
            ],
        )?;
        Ok(())
    }

    /// Remembers how far a running session got, so that it survives a restart.
    pub fn save_session(
        &self,
        id: &str,
        played: i64,
        idle: i64,
        awake_ms: Option<i64>,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE play_sessions SET duration_seconds=?2,idle_seconds=?3,awake_ms=?4,seen_at=?5 WHERE id=?1 AND state='running'",
            params![id, played, idle, awake_ms, now()],
        )?;
        Ok(())
    }

    /// Sessions that were still running when BOHCA last saved them.
    pub fn open_sessions(&self) -> Result<Vec<OpenSession>> {
        let mut q = self.conn.prepare(
            "SELECT id,game_id,profile_id IS NULL,COALESCE(duration_seconds,0),idle_seconds,seen_at,awake_ms,started_at FROM play_sessions WHERE state='running' AND seen_at IS NOT NULL ORDER BY started_at,id",
        )?;
        let open = q
            .query_map([], |r| {
                Ok(OpenSession {
                    id: r.get(0)?,
                    game: r.get(1)?,
                    outside: r.get(2)?,
                    played: r.get(3)?,
                    idle: r.get(4)?,
                    seen_at: r.get(5)?,
                    awake_ms: r.get(6)?,
                    started_at: r.get(7)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(open)
    }

    /// Ends a session of a game that closed while BOHCA was not running.
    pub fn close_open_session(&self, id: &str) -> Result<()> {
        self.conn
            .execute(&format!("{CLOSE_SESSIONS} AND id=?1"), [id])?;
        Ok(())
    }

    /// Forgets a session that turned out not to be play.
    pub fn discard_session(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM play_sessions WHERE id=?1", [id])?;
        Ok(())
    }

    /// Folders of installed copies and programs that start a game, each with its game id.
    /// Added programs are only listed as programs: they may lie in a folder like Downloads.
    /// Console games are left out: the emulator that runs does not say which one it plays.
    /// Much cheaper than `library`, so it can be asked for regularly.
    pub fn game_locations(&self) -> Result<GameLocations> {
        const VISIBLE: &str =
            "NOT EXISTS(SELECT 1 FROM user_overrides u WHERE u.game_id=g.id AND u.field='hidden')";
        let mut found = GameLocations::default();
        let mut q = self.conn.prepare(&format!(
            "SELECT DISTINCT g.id,i.path FROM installations i JOIN catalog_entries c ON c.id=i.catalog_id JOIN games g ON g.id=c.game_id WHERE i.present=1 AND c.source NOT IN('manual','emulated') AND {VISIBLE} ORDER BY g.id,i.path"
        ))?;
        for row in q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (game, path) = row?;
            found.folders.push((game, path.into()));
        }
        let mut q = self.conn.prepare(&format!(
            "SELECT DISTINCT g.id,p.target_json FROM launch_profiles p JOIN games g ON g.id=p.game_id WHERE p.source_available=1 AND {VISIBLE} ORDER BY g.id,p.target_json"
        ))?;
        for row in q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (game, target) = row?;
            if let Ok(LaunchTarget::Executable { path, .. }) = serde_json::from_str(&target) {
                found.executables.push((game, path));
            }
        }
        Ok(found)
    }

    /// The game was started but never seen running: keep when, claim no duration.
    pub fn session_not_observed(&self, id: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE play_sessions SET ended_at=NULL,duration_seconds=NULL,state='untracked' WHERE id=?1",
            [id],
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
            ["steamgriddb", "igdb", "artwork", "information", "hltb"].contains(&provider),
            t!("database.unknown_metadata_provider")
        );
        ensure!(
            (provider == "steamgriddb" || provider == "artwork" || kind == ArtworkKind::Grid)
                && (provider == "steamgriddb" || selected_url.is_none()),
            t!("database.igdb_jobs_do_not_download_selected")
        );
        ensure!(
            selected_url.is_none_or(|v| v.len() <= 4096),
            t!("database.selected_artwork_url_is_too_long")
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
            ["steamgriddb", "igdb", "artwork", "information", "hltb"].contains(&provider),
            t!("database.unknown_metadata_provider")
        );
        ensure!(
            requests.len() <= 400000
                && ((provider == "steamgriddb" || provider == "artwork")
                    || requests.iter().all(|(_, k)| *k == ArtworkKind::Grid)),
            t!("database.invalid_asset_batch")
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
    /// Interleave cover/information/icon work without one transaction per game.
    pub fn enqueue_metadata_tasks(
        &mut self,
        requests: &[(String, String, ArtworkKind)],
    ) -> Result<usize> {
        ensure!(
            requests.len() <= 400_000
                && requests.iter().all(|(_, p, k)| matches!(
                    p.as_str(),
                    "artwork" | "information" | "hltb"
                ) && (p == "artwork"
                    || *k == ArtworkKind::Grid)),
            t!("database.invalid_metadata_plan")
        );
        let tx = self.conn.transaction()?;
        let mut written = 0;
        let mut unique = HashSet::new();
        for (game, provider, kind) in requests {
            if unique.insert((game, provider, kind)) {
                written += tx.execute(
                    ENQUEUE_SQL,
                    params![game, provider, now(), kind.key(), Option::<String>::None],
                )?;
            }
        }
        tx.commit()?;
        Ok(written)
    }
    pub fn claim_job(&mut self) -> Result<Option<Job>> {
        self.claim_job_preferred(None)
    }
    /// Legacy generated fillers are missing metadata, unless the user explicitly
    /// locked them. Keep their rows for recovery while scheduling real sources.
    pub fn placeholder_metadata(&self) -> Result<HashMap<String, HashSet<String>>> {
        let mut result: HashMap<String, HashSet<String>> = HashMap::new();
        let mut query = self.conn.prepare(
            "SELECT m.game_id,'description' FROM metadata_values m WHERE m.provider='generated' AND m.field='description' AND NOT EXISTS(SELECT 1 FROM user_overrides u WHERE u.game_id=m.game_id AND u.field='description') AND NOT EXISTS(SELECT 1 FROM metadata_values r WHERE r.game_id=m.game_id AND r.field='description' AND r.provider<>'generated' AND trim(r.value)<>'') UNION SELECT a.game_id,'artwork.'||a.kind FROM artwork_assets a WHERE (a.provider='bohca_procedural' OR a.source_url LIKE 'procedural:%') AND NOT EXISTS(SELECT 1 FROM user_overrides u WHERE u.game_id=a.game_id AND u.field='artwork.'||a.kind)",
        )?;
        for row in query.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (game, field) = row?;
            result.entry(game).or_default().insert(field);
        }
        Ok(result)
    }
    /// Give each missing field a turn, while retaining FIFO within that field.
    /// A large cover backlog must not delay descriptions or completion estimates.
    pub fn claim_job_preferred(&mut self, purpose: Option<&str>) -> Result<Option<Job>> {
        ensure!(
            purpose.is_none_or(|p| matches!(
                p,
                "hltb" | "information" | "grid" | "icon" | "hero" | "logo"
            )),
            t!("database.invalid_preferred_metadata_field")
        );
        let tx = self.conn.transaction()?;
        let mut job = if let Some(p) = purpose {
            let (provider_cond, kind_cond) = match p {
                "hltb" => ("provider='hltb'", "?2='hltb'"),
                "information" => ("provider IN('igdb','information')", "?2='information'"),
                _ => ("provider IN('steamgriddb','artwork')", "asset_kind=?2"),
            };
            let sql = format!(
                "SELECT id,game_id,provider,state,attempts,error,available_at,asset_kind,generation,selected_url FROM jobs WHERE state='pending' AND attempts<5 AND available_at<=?1 AND {provider_cond} AND {kind_cond} ORDER BY id LIMIT 1"
            );
            tx.query_row(&sql, params![now(), p], map_job).optional()?
        } else {
            None
        };
        if job.is_none() {
            job = tx.query_row(
                "SELECT id,game_id,provider,state,attempts,error,available_at,asset_kind,generation,selected_url FROM jobs WHERE state='pending' AND attempts<5 AND available_at<=?1 ORDER BY id LIMIT 1",
                params![now()],
                map_job,
            ).optional()?;
        }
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
        let available_at = if state == "pending" {
            now() + 30 * (1_i64 << attempt.min(10)) + jitter
        } else {
            now()
        };
        self.conn.execute("UPDATE jobs SET state=?2,error=?3,available_at=?4 WHERE id=?1 AND state='running' AND generation=?5",params![job.id,state,error,available_at,job.generation])?;
        Ok(())
    }
    /// A missing match or rejected credential needs changed input, not five
    /// immediate attempts. Preserve the actual attempt count and error history.
    pub fn fail_job_permanently(&self, job: &Job, error: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE jobs SET state='failed',error=?2,available_at=?3 WHERE id=?1 AND state='running' AND generation=?4",
            params![job.id,error,now(),job.generation],
        )?;
        Ok(())
    }
    /// An in-flight request used credentials that have since changed. Its
    /// authorization failure says nothing about the replacement credentials.
    pub fn requeue_stale_credential_job(&self, job: &Job) -> Result<()> {
        self.conn.execute(
            "UPDATE jobs SET state='pending',attempts=0,error=NULL,available_at=?2,generation=generation+1 WHERE id=?1 AND state='running' AND generation=?3",
            params![job.id,now(),job.generation],
        )?;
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
    /// A later provider completed the missing field. Retain the original failure
    /// in history, but stop presenting it as an unresolved download problem.
    pub fn resolve_metadata_failures(
        &self,
        game: &str,
        purpose: &str,
        kind: ArtworkKind,
        provider: &str,
    ) -> Result<()> {
        ensure!(
            matches!(purpose, "artwork" | "information" | "hltb"),
            t!("database.invalid_metadata_purpose")
        );
        self.conn.execute("UPDATE jobs SET state='cancelled',generation=generation+1,error='Resolved by ' || ?4 || '. Previous failure: ' || COALESCE(error,'') WHERE game_id=?1 AND state='failed' AND asset_kind=?3 AND ((?2='artwork' AND provider IN('artwork','steamgriddb')) OR (?2='information' AND provider IN('information','igdb')) OR (?2='hltb' AND provider='hltb'))",params![game,purpose,kind.key(),provider])?;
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
            t!("database.invalid_provider_identity")
        );
        self.conn.execute("INSERT INTO external_ids VALUES(?1,?2,?3,1) ON CONFLICT(game_id,provider) DO UPDATE SET external_id=excluded.external_id,user_approved=1",params![game,provider,id])?;
        Ok(())
    }
    /// An exact automatic match never replaces an existing or user-approved ID.
    pub fn save_automatic_identity(&self, game: &str, provider: &str, id: u64) -> Result<()> {
        ensure!(
            ["steamgriddb", "igdb"].contains(&provider),
            t!("database.unknown_metadata_provider")
        );
        self.conn.execute(
            "INSERT INTO external_ids VALUES(?1,?2,?3,0) ON CONFLICT(game_id,provider) DO NOTHING",
            params![game, provider, id.to_string()],
        )?;
        Ok(())
    }
    /// Games at Steam whose languages and ways to play nobody asked for since then, with their
    /// numbers there. Those on this PC come first.
    pub fn without_facts(&self, since: i64, most: usize) -> Result<Vec<(String, u32)>> {
        let mut query = self.conn.prepare_cached("SELECT c.game_id,min(CAST(c.source_id AS INTEGER)) app FROM catalog_entries c WHERE c.source='steam' AND CAST(c.source_id AS INTEGER) BETWEEN 1 AND 4294967295 AND NOT EXISTS(SELECT 1 FROM metadata_values m WHERE m.game_id=c.game_id AND m.provider='steam' AND m.field=?1 AND m.fetched_at>=?2) GROUP BY c.game_id ORDER BY EXISTS(SELECT 1 FROM installations i WHERE i.catalog_id=c.id AND i.present=1) DESC,app LIMIT ?3")?;
        let found = query
            .query_map(params![MODES_FIELD, since, most as i64], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(found)
    }
    /// Keeps the languages and the ways to play of each game, also where nothing was told.
    pub fn store_facts(&mut self, facts: &[(String, String, String)]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for (game, languages, modes) in facts {
            for (field, value) in [(LANGUAGES_FIELD, languages), (MODES_FIELD, modes)] {
                // The game may have been joined with another one meanwhile.
                tx.execute("INSERT INTO metadata_values SELECT ?1,?2,'steam',?3,?4 WHERE EXISTS(SELECT 1 FROM games WHERE id=?1) ON CONFLICT(game_id,field,provider) DO UPDATE SET value=excluded.value,fetched_at=excluded.fetched_at",params![game,field,value,now()])?;
            }
        }
        tx.commit()?;
        Ok(())
    }
    /// Games whose series was not asked for since then, with their number at Steam and title.
    pub fn without_series(
        &self,
        since: i64,
        most: usize,
    ) -> Result<Vec<(String, Option<u32>, String)>> {
        let mut query = self.conn.prepare_cached("SELECT g.id,(SELECT min(CAST(c.source_id AS INTEGER)) FROM catalog_entries c WHERE c.game_id=g.id AND c.source='steam' AND CAST(c.source_id AS INTEGER) BETWEEN 1 AND 4294967295),g.title FROM games g WHERE EXISTS(SELECT 1 FROM catalog_entries c WHERE c.game_id=g.id) AND NOT EXISTS(SELECT 1 FROM metadata_values m WHERE m.game_id=g.id AND m.provider='wikidata' AND m.field=?1 AND m.fetched_at>=?2) ORDER BY g.id LIMIT ?3")?;
        let found = query
            .query_map(params![SERIES_FIELD, since, most as i64], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(found)
    }
    /// Keeps the series of each game, also where none is known.
    pub fn store_series(&mut self, found: &[(String, Option<String>)]) -> Result<()> {
        let found: Vec<_> = (found.iter())
            .map(|(game, name)| (game.as_str(), name.clone().unwrap_or_default()))
            .collect();
        self.store_fact(SERIES_FIELD, "wikidata", &found)
    }
    pub fn store_sizes(&mut self, sizes: &[(String, u64)]) -> Result<()> {
        let sizes: Vec<_> = (sizes.iter())
            .map(|(game, size)| (game.as_str(), size.to_string()))
            .collect();
        self.store_fact(SIZE_FIELD, "bohca", &sizes)
    }
    fn store_fact(&mut self, field: &str, provider: &str, values: &[(&str, String)]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for (game, value) in values {
            tx.execute("INSERT INTO metadata_values SELECT ?1,?2,?3,?4,?5 WHERE EXISTS(SELECT 1 FROM games WHERE id=?1) ON CONFLICT(game_id,field,provider) DO UPDATE SET value=excluded.value,fetched_at=excluded.fetched_at",params![game,field,provider,value,now()])?;
        }
        tx.commit()?;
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
                t!("database.invalid_structured_metadata_field")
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
            t!("database.backup_already_exists_choose_a_new")
        );
        let file = tempfile::NamedTempFile::new_in(
            path.parent()
                .context(t!("database.backup_requires_a_parent_directory"))?,
        )?;
        self.conn
            .backup(rusqlite::MAIN_DB, file.path(), None)
            .context(t!("database.create_consistent_sqlite_backup"))?;
        file.as_file().sync_all()?;
        file.persist_noclobber(path)
            .context(t!("database.commit_sqlite_backup"))?;
        Ok(())
    }
    /// Copies a library that may be in use, without stopping the work on it.
    pub fn copy(library: &Path, path: &Path) -> Result<()> {
        ensure!(
            !path.exists(),
            t!("database.backup_already_exists_choose_a_new")
        );
        let conn =
            Connection::open_with_flags(library, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        let file = tempfile::NamedTempFile::new_in(
            path.parent()
                .context(t!("database.backup_requires_a_parent_directory"))?,
        )?;
        conn.backup(rusqlite::MAIN_DB, file.path(), None)
            .context(t!("database.create_consistent_sqlite_backup"))?;
        file.as_file().sync_all()?;
        file.persist_noclobber(path)
            .context(t!("database.commit_sqlite_backup"))?;
        Ok(())
    }
    pub fn validate_backup(path: &Path) -> Result<()> {
        let conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        ensure!(
            conn.pragma_query_value::<i64, _>(None, "application_id", |r| r.get(0))? == APP_ID,
            t!("database.not_a_bohca_backup")
        );
        ensure!(
            (1..=VERSION).contains(&conn.pragma_query_value::<i64, _>(
                None,
                "user_version",
                |r| r.get(0)
            )?),
            t!("database.unsupported_backup_schema")
        );
        let check: String = conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
        ensure!(check == "ok", t!("database.backup_integrity_check_failed"));
        let violations: i64 =
            conn.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| {
                r.get(0)
            })?;
        ensure!(violations == 0, t!("database.backup_has_broken_references"));
        validate_domain_rows(&conn)?;
        Ok(())
    }
    pub fn restore(&mut self, path: &Path, recovery: &Path) -> Result<()> {
        Self::validate_backup(path)?;
        self.backup(recovery)?;
        let upgraded = tempfile::NamedTempFile::new_in(
            recovery
                .parent()
                .context(t!("database.recovery_directory_missing"))?,
        )?;
        let source = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        source.backup(rusqlite::MAIN_DB, upgraded.path(), None)?;
        {
            let mut conn = Connection::open(upgraded.path())?;
            if conn.pragma_query_value::<i64, _>(None, "user_version", |r| r.get(0))? == 1 {
                migrate_v2(&mut conn)?;
            }
            if conn.pragma_query_value::<i64, _>(None, "user_version", |r| r.get(0))? == 2 {
                migrate_v3(&mut conn)?;
            }
            if conn.pragma_query_value::<i64, _>(None, "user_version", |r| r.get(0))? == 3 {
                migrate_v4(&mut conn)?;
            }
            if conn.pragma_query_value::<i64, _>(None, "user_version", |r| r.get(0))? == 4 {
                migrate_v5(&mut conn)?;
            }
            if conn.pragma_query_value::<i64, _>(None, "user_version", |r| r.get(0))? == 5 {
                migrate_v6(&mut conn)?;
            }
            if conn.pragma_query_value::<i64, _>(None, "user_version", |r| r.get(0))? == 6 {
                migrate_v7(&mut conn)?;
            }
            if conn.pragma_query_value::<i64, _>(None, "user_version", |r| r.get(0))? == 7 {
                migrate_v8(&mut conn)?;
            }
            if conn.pragma_query_value::<i64, _>(None, "user_version", |r| r.get(0))? == 8 {
                migrate_v9(&mut conn)?;
            }
            if conn.pragma_query_value::<i64, _>(None, "user_version", |r| r.get(0))? == 9 {
                migrate_v10(&mut conn)?;
            }
            if conn.pragma_query_value::<i64, _>(None, "user_version", |r| r.get(0))? == 10 {
                migrate_v11(&mut conn)?;
            }
            if conn.pragma_query_value::<i64, _>(None, "user_version", |r| r.get(0))? == 11 {
                migrate_v12(&mut conn)?;
            }
            if conn.pragma_query_value::<i64, _>(None, "user_version", |r| r.get(0))? == 12 {
                migrate_v13(&mut conn)?;
            }
            if conn.pragma_query_value::<i64, _>(None, "user_version", |r| r.get(0))? == 13 {
                migrate_v14(&mut conn)?;
            }
            if conn.pragma_query_value::<i64, _>(None, "user_version", |r| r.get(0))? == 14 {
                migrate_v15(&mut conn)?;
            }
            if conn.pragma_query_value::<i64, _>(None, "user_version", |r| r.get(0))? == 15 {
                migrate_v16(&mut conn)?;
            }
            if conn.pragma_query_value::<i64, _>(None, "user_version", |r| r.get(0))? == 16 {
                migrate_v17(&mut conn)?;
            }
        }
        self.conn
            .restore(
                rusqlite::MAIN_DB,
                upgraded.path(),
                None::<fn(rusqlite::backup::Progress)>,
            )
            .context(t!("database.restore_sqlite_backup"))?;
        self.invalidate_account_sessions()?;
        self.conn
            .execute("UPDATE jobs SET state=CASE WHEN attempts>=5 THEN 'failed' ELSE 'pending' END,generation=generation+1 WHERE state='running'", [])?;
        self.conn.execute(CLOSE_SESSIONS, [])?;
        Ok(())
    }
    pub fn export_json(&mut self, path: &Path) -> Result<()> {
        ensure!(
            !path.exists(),
            t!("database.export_already_exists_choose_a_new")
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
                .context(t!("database.export_requires_a_parent_directory"))?,
        )?;
        serde_json::to_writer_pretty(file.as_file_mut(), &export)?;
        file.as_file().sync_all()?;
        file.persist_noclobber(path)
            .context(t!("database.commit_json_export"))?;
        tx.commit()?;
        Ok(())
    }
    pub fn import_json(&mut self, path: &Path) -> Result<usize> {
        ensure!(
            std::fs::metadata(path)?.len() <= 64 * 1024 * 1024,
            t!("database.import_exceeds_64_mib")
        );
        let export: LibraryExport =
            serde_json::from_reader(std::fs::File::open(path)?.take(64 * 1024 * 1024 + 1))
                .context(t!("database.read_bohca_json_export"))?;
        ensure!(
            export.format == "bohca-library" && export.version == 1,
            t!("database.unsupported_library_export_format")
        );
        ensure!(
            export
                .tables
                .keys()
                .all(|k| EXPORT_TABLES.contains(&k.as_str())),
            t!("database.export_contains_unknown_tables")
        );
        ensure!(
            export.tables.values().map(Vec::len).sum::<usize>() <= 500_000,
            t!("database.too_many_imported_records")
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
                let object = row.as_object().context(t!("database.invalid_export_row"))?;
                ensure!(
                    object.keys().all(|k| columns.contains(k)),
                    t!("database.unknown_column_in_export")
                );
                if *table == "launch_profiles" {
                    let target: LaunchTarget = serde_json::from_str(
                        object
                            .get("target_json")
                            .and_then(|v| v.as_str())
                            .context(t!("database.missing_launch_profile"))?,
                    )?;
                    target.validate()?;
                }
                if *table == "games" {
                    Uuid::parse_str(
                        object
                            .get("id")
                            .and_then(|v| v.as_str())
                            .context(t!("database.missing_game_id"))?,
                    )?;
                    let title = object
                        .get("title")
                        .and_then(|v| v.as_str())
                        .context(t!("database.missing_game_title"))?;
                    ensure!(
                        !title.trim().is_empty() && title.len() <= 2048,
                        t!("database.invalid_imported_title")
                    );
                }
                if *table == "catalog_entries" {
                    Source::parse(
                        object
                            .get("source")
                            .and_then(|v| v.as_str())
                            .context(t!("database.missing_catalog_source"))?,
                    )?;
                    let source_id = object
                        .get("source_id")
                        .and_then(|v| v.as_str())
                        .context(t!("database.missing_source_id"))?;
                    ensure!(
                        !source_id.is_empty() && source_id.len() <= 512,
                        t!("database.invalid_imported_source_id")
                    );
                }
                if *table == "settings"
                    && object.get("key").and_then(|v| v.as_str()) == Some("application")
                {
                    let settings: Settings = serde_json::from_str(
                        object
                            .get("value")
                            .and_then(|v| v.as_str())
                            .context(t!("database.missing_application_settings"))?,
                    )?;
                    ensure!(
                        settings.steam_roots.iter().all(|p| p.is_absolute()),
                        t!("database.imported_steam_roots_must_be_absolute")
                    );
                }
                let mut values = vec![];
                for column in &columns {
                    let default_available = serde_json::Value::Number(1.into());
                    let account_default = match column.as_str() {
                        "connection_mode" => {
                            serde_json::json!(if object.get("source").and_then(|v| v.as_str())
                                == Some("steam")
                            {
                                "steam_api"
                            } else {
                                "manual"
                            })
                        }
                        "identity_kind" => serde_json::json!("self_declared"),
                        "complete" => serde_json::json!(0),
                        _ => serde_json::Value::Null,
                    };
                    // Exports from before schema 10 do not have these.
                    let session_default = match column.as_str() {
                        "idle_seconds" => serde_json::json!(0),
                        _ => serde_json::Value::Null,
                    };
                    let value = object
                        .get(column)
                        .or_else(|| {
                            (*table == "play_sessions"
                                && matches!(
                                    column.as_str(),
                                    "idle_seconds" | "seen_at" | "awake_ms"
                                ))
                            .then_some(&session_default)
                        })
                        .or_else(|| {
                            (*table == "launch_profiles" && column == "source_available")
                                .then_some(&default_available)
                        })
                        .or_else(|| {
                            (*table == "store_accounts"
                                && matches!(
                                    column.as_str(),
                                    "connection_mode"
                                        | "identity_kind"
                                        | "verified_at"
                                        | "complete"
                                ))
                            .then_some(&account_default)
                        })
                        .context(t!("database.export_row_is_missing_a_column"))?;
                    values.push(match value {
                        serde_json::Value::Null => rusqlite::types::Value::Null,
                        serde_json::Value::String(s) => {
                            ensure!(
                                s.len() <= 1024 * 1024,
                                t!("database.imported_field_too_large")
                            );
                            rusqlite::types::Value::Text(s.clone())
                        }
                        serde_json::Value::Bool(b) => {
                            rusqlite::types::Value::Integer(i64::from(*b))
                        }
                        serde_json::Value::Number(n) => {
                            if let Some(i) = n.as_i64() {
                                rusqlite::types::Value::Integer(i)
                            } else if let Some(real) = n.as_f64().filter(|_| n.is_f64()) {
                                rusqlite::types::Value::Real(real)
                            } else {
                                bail_import_number()?
                            }
                        }
                        _ => anyhow::bail!(t!("database.invalid_exported_field")),
                    });
                }
                inserted += statement.execute(rusqlite::params_from_iter(values))?;
            }
        }
        // Older JSON exports have no provenance table. Preserve evidence without inventing verification.
        tx.execute("INSERT OR IGNORE INTO entitlement_observations SELECT e.catalog_id,e.kind,'unknown',CASE WHEN c.source='amazon' THEN 'cached' ELSE 'legacy' END,e.observed_at,e.observed_at FROM entitlements e JOIN catalog_entries c ON c.id=e.catalog_id WHERE e.active=1 AND NOT EXISTS(SELECT 1 FROM entitlement_observations o WHERE o.catalog_id=e.catalog_id AND o.kind=e.kind)",[])?;
        tx.execute("UPDATE store_accounts SET state='NeedsUserAction' WHERE connection_mode IN('legendary','gog_web','epic_native','amazon_native','xbox_store','itch_api') AND state<>'NotConnected'",[])?;
        validate_domain_rows(&tx)?;
        tx.execute(CLOSE_SESSIONS, [])?;
        tx.commit()?;
        Ok(inserted)
    }
}
fn bail_import_number() -> Result<rusqlite::types::Value> {
    anyhow::bail!(t!("database.unsupported_numeric_value_in_library"))
}
fn migrate_v2(conn: &mut Connection) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute_batch(include_str!("migrate_v2.sql"))?;
    tx.pragma_update(None, "user_version", 2)?;
    tx.commit()?;
    Ok(())
}
fn migrate_v3(conn: &mut Connection) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute_batch(include_str!("migrate_v3.sql"))?;
    tx.pragma_update(None, "user_version", 3)?;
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
            t!("database.invalid_cache_size_limit")
        );
        ensure!(
            settings.steam_roots.iter().all(|p| p.is_absolute()),
            t!("database.steam_roots_must_be_absolute")
        );
    }
    let bad_jobs:i64=conn.query_row("SELECT count(*) FROM jobs WHERE provider NOT IN('steamgriddb','igdb','artwork','information','hltb') OR attempts<0 OR attempts>5",[],|r|r.get(0))?;
    ensure!(
        bad_jobs == 0,
        t!("database.library_contains_invalid_metadata_jobs")
    );
    if conn.pragma_query_value::<i64, _>(None, "user_version", |r| r.get(0))? >= 2 {
        let bad:i64=conn.query_row("SELECT count(*) FROM jobs WHERE generation<0 OR asset_kind NOT IN('grid','hero','logo','icon') OR (provider='igdb' AND (asset_kind<>'grid' OR selected_url IS NOT NULL)) OR length(selected_url)>4096",[],|r|r.get(0))?;
        ensure!(bad == 0, t!("database.library_contains_invalid_asset_jobs"));
    }
    let mut assets = conn.prepare("SELECT DISTINCT kind FROM artwork_assets")?;
    for kind in assets.query_map([], |r| r.get::<_, String>(0))? {
        ArtworkKind::parse(&kind?)?;
    }
    if conn.pragma_query_value::<i64, _>(None, "user_version", |r| r.get(0))? >= 4 {
        let mut q = conn.prepare("SELECT source,account_key,label,state FROM store_accounts")?;
        for row in q.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })? {
            let (source, key, label, state) = row?;
            ensure!(
                matches!(
                    source.as_str(),
                    "epic" | "gog" | "steam" | "amazon" | "xbox" | "ubisoft" | "battlenet" | "itch"
                ),
                t!("database.invalid_account_source")
            );
            let mode: String =
                if conn.pragma_query_value::<i64, _>(None, "user_version", |r| r.get(0))? >= 5 {
                    conn.query_row(
                        "SELECT connection_mode FROM store_accounts WHERE source=?1",
                        [&source],
                        |r| r.get(0),
                    )?
                } else if source == "steam" {
                    "steam_api".into()
                } else {
                    "manual".into()
                };
            if matches!(
                mode.as_str(),
                "legendary"
                    | "gog_web"
                    | "epic_native"
                    | "amazon_native"
                    | "xbox_store"
                    | "itch_api"
            ) {
                ensure!(
                    !label.is_empty() && label.len() <= 128 && !label.chars().any(char::is_control),
                    t!("database.invalid_verified_account_label")
                );
                ensure!(
                    (ConnectionMode::AmazonNative
                        .valid_inventory_key(Source::parse(&source)?, &key)
                        && mode == "amazon_native")
                        || (ConnectionMode::XboxStore
                            .valid_inventory_key(Source::parse(&source)?, &key)
                            && mode == "xbox_store")
                        || (ConnectionMode::ItchApi
                            .valid_inventory_key(Source::parse(&source)?, &key)
                            && mode == "itch_api")
                        || (mode == "legendary"
                            && source == "epic"
                            && key == format!("epic-helper:{label}"))
                        || (mode == "epic_native"
                            && source == "epic"
                            && key.strip_prefix("epic:").is_some_and(
                                |v| v.len() == 32 && v.bytes().all(|b| b.is_ascii_hexdigit())
                            ))
                        || (mode == "gog_web"
                            && source == "gog"
                            && key.strip_prefix("gog:").is_some_and(|v| !v.is_empty()
                                && v.len() <= 32
                                && v.bytes().all(|b| b.is_ascii_digit()))),
                    t!("database.invalid_verified_account_scope")
                );
            } else {
                ensure!(
                    matches!(mode.as_str(), "manual" | "steam_api"),
                    t!("database.invalid_connection_mode")
                );
                ensure!(
                    !label.is_empty()
                        && label.len() <= 64
                        && label
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')),
                    t!("database.invalid_account_label")
                );
                let expected = if source == "steam" {
                    format!("steam:{label}")
                } else {
                    format!("snapshot:{}", label.to_ascii_lowercase())
                };
                ensure!(key == expected, t!("database.account_scope_mismatch"));
            }
            let _: AccountState = serde_json::from_value(serde_json::Value::String(state))
                .context(t!("database.invalid_account_state"))?;
        }
        let bad:i64=conn.query_row("SELECT count(*) FROM entitlement_observations WHERE first_observed<0 OR last_observed<first_observed OR length(account_key)>256",[],|r|r.get(0))?;
        ensure!(bad == 0, t!("database.invalid_entitlement_observation"));
        let known = IDENTITY_FIELDS.map(|field| format!("'{field}'")).join(",");
        let bad:i64=conn.query_row(&format!("SELECT count(*) FROM catalog_identity WHERE field NOT IN({known}) OR length(value)=0 OR length(value)>256"),[],|r|r.get(0))?;
        ensure!(bad == 0, t!("database.invalid_catalog_identity"));
    }
    if conn.pragma_query_value::<i64, _>(None, "user_version", |r| r.get(0))? >= 8 {
        let bad:i64=conn.query_row("SELECT count(*) FROM completion_times WHERE seconds<0 OR style NOT IN('main_story','main_extra','completionist','all_styles') OR source NOT IN('hltb','manual','import') OR confidence NOT IN('confirmed','manual','unverified') OR length(provided_by)=0 OR length(provided_by)>64 OR (source_url IS NOT NULL AND length(source_url)>4096)",[],|r|r.get(0))?;
        ensure!(bad == 0, t!("database.invalid_completion_time_record"));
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
    for game in games {
        let mut add = |category: &str, severity: &str, reason: String, repair: &'static str| {
            findings.push(Finding {
                id: format!("{}:{category}", game.id),
                game_id: Some(game.id.clone()),
                source: None,
                category: category.into(),
                severity: severity.into(),
                reason,
                repair,
            })
        };
        if game.artwork.as_ref().is_none_or(|p| !p.is_file()) {
            add(
                "artwork",
                "info",
                t!("database.no_usable_grid_artwork_on_disk").into(),
                "common.search_artwork",
            );
        }
        for profile in &game.profiles {
            if game.records.iter().any(|r| {
                sources.iter().any(|s| {
                    s.source == r.source.key()
                        && (s.error.is_some()
                            || matches!(s.state.as_str(), "partial" | "stale" | "failed"))
                })
            }) {
                continue;
            }
            if let LaunchTarget::Executable { path, .. } = &profile.target
                && !path.is_file()
                && bohca_core::drives::away(path).is_none()
            {
                add(
                    "launch_path",
                    "warning",
                    t!("database.is_missing", path = path.display()),
                    "database.edit_launch_profile",
                );
            }
        }
    }
    for source in sources {
        if matches!(source.state.as_str(), "partial" | "stale" | "failed")
            || source.error.is_some()
            || source.last_success.is_some_and(|t| now() - t > 7 * 86400)
        {
            findings.push(Finding {
                id: format!("source:{}", source.source),
                game_id: None,
                source: Some(source.source.clone()),
                category: "source".into(),
                severity: "warning".into(),
                reason: source
                    .error
                    .clone()
                    .unwrap_or_else(|| t!("database.last_successful_sync_is_over_seven").into()),
                repair: "database.rescan_source",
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
                .unwrap_or_else(|| t!("database.metadata_job_failed").into()),
            repair: "database.retry_metadata",
        });
    }
    findings
}

fn migrate_v4(conn: &mut Connection) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute_batch(include_str!("migrate_v4.sql"))?;
    tx.commit()?;
    Ok(())
}

fn migrate_v5(conn: &mut Connection) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute_batch(include_str!("migrate_v5.sql"))?;
    tx.commit()?;
    Ok(())
}
fn migrate_v6(conn: &mut Connection) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute_batch(include_str!("migrate_v6.sql"))?;
    tx.commit()?;
    Ok(())
}
fn migrate_v7(conn: &mut Connection) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute_batch(include_str!("migrate_v7.sql"))?;
    tx.commit()?;
    Ok(())
}
fn migrate_v8(conn: &mut Connection) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute_batch(include_str!("migrate_v8.sql"))?;
    tx.commit()?;
    Ok(())
}
fn migrate_v9(conn: &mut Connection) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute_batch(include_str!("migrate_v9.sql"))?;
    tx.commit()?;
    Ok(())
}
fn migrate_v17(conn: &mut Connection) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute_batch(include_str!("migrate_v17.sql"))?;
    tx.commit()?;
    Ok(())
}
fn migrate_v16(conn: &mut Connection) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute_batch(include_str!("migrate_v16.sql"))?;
    tx.commit()?;
    Ok(())
}
fn migrate_v15(conn: &mut Connection) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute_batch(include_str!("migrate_v15.sql"))?;
    tx.commit()?;
    Ok(())
}
fn migrate_v14(conn: &mut Connection) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute_batch(include_str!("migrate_v14.sql"))?;
    tx.commit()?;
    Ok(())
}
fn migrate_v13(conn: &mut Connection) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute_batch(include_str!("migrate_v13.sql"))?;
    tx.commit()?;
    Ok(())
}
fn migrate_v12(conn: &mut Connection) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute_batch(include_str!("migrate_v12.sql"))?;
    tx.commit()?;
    Ok(())
}
fn migrate_v11(conn: &mut Connection) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute_batch(include_str!("migrate_v11.sql"))?;
    tx.commit()?;
    Ok(())
}
fn migrate_v10(conn: &mut Connection) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute_batch(include_str!("migrate_v10.sql"))?;
    tx.commit()?;
    Ok(())
}
