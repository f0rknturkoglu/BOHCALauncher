use anyhow::{Context, Result};
use bohca_core::*;
use bohca_database::Database;
use std::collections::BTreeMap;

fn game(db: &mut Database) -> Result<String> {
    db.add_manual("Persistent test", LaunchTarget::Steam { app_id: 620 })
}

#[test]
fn cancellation_pause_and_restart_reject_stale_completions() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.db");
    let mut db = Database::open(&path)?;
    let id = game(&mut db)?;
    db.enqueue(&id, "steamgriddb")?;
    let first = db.claim_job()?.context("Initial job")?;
    db.cancel_job(first.id)?;
    db.enqueue_asset(
        &id,
        "steamgriddb",
        ArtworkKind::Grid,
        Some("https://cdn2.steamgriddb.com/grid/test.png"),
    )?;
    let second = db.claim_job()?.context("Replacement job")?;
    assert!(!db.job_current(&first)?);
    assert!(db.job_current(&second)?);
    db.finish_job(&first, None)?;
    assert_eq!(db.jobs()?[0].state, "running");
    db.pause_jobs()?;
    assert!(!db.job_current(&second)?);
    assert_eq!(db.jobs()?[0].attempts, 0);
    drop(db);
    let mut db = Database::open(&path)?;
    let resumed = db.claim_job()?.context("Resumed selected artwork")?;
    assert!(resumed.selected_url.is_some());
    assert_eq!(resumed.attempts, 1);
    db.finish_job(&resumed, Some("temporary provider failure"))?;
    assert_eq!(db.jobs()?[0].state, "pending");
    assert!(db.jobs()?[0].available_at > now());
    db.cancel_jobs(Some(&id))?;
    db.resume_cancelled(Some(&id))?;
    let retried = db.claim_job()?.context("User retry")?;
    db.finish_job(&retried, None)?;
    assert_eq!(db.jobs()?[0].state, "completed");
    Ok(())
}

#[test]
fn asset_kinds_and_structured_overrides_remain_independent() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("library.db"))?;
    let id = game(&mut db)?;
    for kind in ArtworkKind::ALL {
        db.enqueue_asset(&id, "steamgriddb", kind, None)?;
    }
    assert_eq!(db.jobs()?.len(), 4);
    let mut result = MetadataResult {
        provider: "igdb".into(),
        fields: BTreeMap::from([("genres".into(), "Action".into())]),
        ..Default::default()
    };
    db.apply_metadata(&id, &result, false)?;
    assert!(db.library()?[0].metadata_locked.is_empty());
    db.set_metadata_overrides(
        &id,
        Some(&BTreeMap::from([("genres".into(), "Puzzle".into())])),
    )?;
    result.fields.insert("genres".into(), "RPG".into());
    db.apply_metadata(&id, &result, false)?;
    assert_eq!(db.library()?[0].metadata["genres"], "Puzzle");
    assert_eq!(db.library()?[0].metadata_locked, ["genres"]);
    db.set_metadata_overrides(&id, None)?;
    assert_eq!(db.library()?[0].metadata["genres"], "RPG");
    result.provider = "steamgriddb".into();
    result.fields.clear();
    result.artwork = Some((
        dir.path().join("manual-hero"),
        dir.path().join("manual-thumb"),
        "https://cdn2.steamgriddb.com/hero/test.png".into(),
    ));
    db.apply_metadata_kind(&id, &result, true, ArtworkKind::Hero)?;
    result.artwork = Some((
        dir.path().join("auto"),
        dir.path().join("auto-thumb"),
        "https://cdn2.steamgriddb.com/hero/other.png".into(),
    ));
    db.apply_metadata_kind(&id, &result, false, ArtworkKind::Hero)?;
    assert_eq!(
        db.library()?[0].assets[0].path,
        dir.path().join("manual-hero")
    );
    assert!(db.artwork_locked(&id, ArtworkKind::Hero)?);
    assert!(!db.artwork_locked(&id, ArtworkKind::Grid)?);
    assert!(
        db.artwork_references()?
            .contains(&dir.path().join("manual-thumb"))
    );
    Ok(())
}

#[test]
fn version_one_upgrade_and_restore_preserve_library_and_legacy_jobs() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.db");
    let legacy = dir.path().join("v1.sqlite3");
    let mut db = Database::open(&path)?;
    let id = game(&mut db)?;
    db.set_override(&id, "title", Some("My title"))?;
    db.enqueue(&id, "steamgriddb")?;
    drop(db);
    let conn = rusqlite::Connection::open(&path)?;
    conn.execute_batch("DROP TABLE downloads; DROP TABLE pc_values; DROP TABLE pc_sessions; DROP TABLE achievements; DROP TABLE achievement_sets; DROP TABLE entitlement_observations; DROP TABLE store_accounts; DROP TABLE catalog_identity; DROP TABLE sync_fields; DROP TABLE identity_decisions; DROP TABLE completion_times; DROP INDEX sync_runs_source_scope;
      ALTER TABLE sync_runs DROP COLUMN unchanged; ALTER TABLE sync_runs DROP COLUMN count_version;
      ALTER TABLE launch_profiles DROP COLUMN source_available;
      ALTER TABLE play_sessions DROP COLUMN idle_seconds; ALTER TABLE play_sessions DROP COLUMN seen_at; ALTER TABLE play_sessions DROP COLUMN awake_ms;
      ALTER TABLE jobs RENAME TO new_jobs; DROP INDEX jobs_due;
      CREATE TABLE jobs(id INTEGER PRIMARY KEY,game_id TEXT NOT NULL REFERENCES games(id),provider TEXT NOT NULL,state TEXT NOT NULL,attempts INTEGER NOT NULL DEFAULT 0,error TEXT,available_at INTEGER NOT NULL,UNIQUE(game_id,provider));
      INSERT INTO jobs(id,game_id,provider,state,attempts,error,available_at) SELECT id,game_id,provider,state,attempts,error,available_at FROM new_jobs;
      DROP TABLE new_jobs; CREATE INDEX jobs_due ON jobs(state,available_at); PRAGMA user_version=1;")?;
    conn.backup(rusqlite::MAIN_DB, &legacy, None)?;
    drop(conn);
    Database::validate_backup(&legacy)?;
    let mut db = Database::open(&path)?;
    assert_eq!(db.library()?[0].title, "My title");
    assert_eq!(db.jobs()?[0].asset_kind, ArtworkKind::Grid);
    assert!(
        std::fs::read_dir(dir.path())?
            .filter_map(|e| e.ok())
            .any(|e| e
                .file_name()
                .to_string_lossy()
                .starts_with("before-schema-2-"))
    );
    db.enqueue_asset(&id, "steamgriddb", ArtworkKind::Hero, None)?;
    db.restore(&legacy, &dir.path().join("recovery.sqlite3"))?;
    assert_eq!(db.jobs()?.len(), 1);
    assert_eq!(db.library()?[0].title, "My title");
    db.enqueue_asset(&id, "steamgriddb", ArtworkKind::Icon, None)?;
    assert_eq!(db.jobs()?.len(), 2);
    let source = rusqlite::Connection::open(&legacy)?;
    assert_eq!(
        source.pragma_query_value::<i64, _>(None, "user_version", |r| r.get(0))?,
        1
    );
    Ok(())
}

#[test]
fn large_batch_restart_preserves_completed_assets_and_imported_playtime() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("batch.db");
    let mut db = Database::open(&path)?;
    let snapshot = Snapshot {
        source: Source::Steam,
        scope: SnapshotScope::Account,
        complete: true,
        warnings: vec![],
        games: (0..2000)
            .map(|i| DiscoveredGame {
                identities: Default::default(),
                source_id: (100000 + i).to_string(),
                title: format!("Batch game {i}"),
                install_path: None,
                executable: None,
                launch: Some(LaunchTarget::Steam { app_id: 100000 + i }),
                owned: true,
                subscription: false,
                imported_playtime_seconds: Some(600),
            })
            .collect(),
    };
    let run = db.begin_sync(snapshot.source, snapshot.scope)?;
    db.apply_snapshot(run, &snapshot)?;
    let library = db.library()?;
    assert!(
        library
            .iter()
            .all(|g| !g.installed() && !Preset::Unplayed.accepts(g) && g.observed_seconds == 0)
    );
    let mut requests: Vec<_> = library
        .iter()
        .flat_map(|g| ArtworkKind::ALL.map(|k| (g.id.clone(), k)))
        .collect();
    requests.push(requests[0].clone());
    assert_eq!(db.enqueue_assets("steamgriddb", &requests)?, 8000);
    assert_eq!(db.jobs()?.len(), 8000);
    let complete = db.claim_job()?.context("First asset")?;
    db.finish_job(&complete, None)?;
    let interrupted = db.claim_job()?.context("Interrupted asset")?;
    drop(db);
    let mut db = Database::open(&path)?;
    assert_eq!(
        db.jobs()?.iter().filter(|j| j.state == "completed").count(),
        1
    );
    let resumed = db.claim_job()?.context("Resume interrupted asset")?;
    assert_eq!(resumed.id, interrupted.id);
    assert!(resumed.generation > interrupted.generation);
    assert!(!db.job_current(&interrupted)?);
    db.finish_job(&resumed, None)?;
    assert_eq!(
        db.jobs()?.iter().filter(|j| j.state == "completed").count(),
        2
    );
    Ok(())
}
