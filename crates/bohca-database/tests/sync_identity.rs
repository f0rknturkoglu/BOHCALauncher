use anyhow::{Context, Result};
use bohca_core::identity::Confidence;
use bohca_core::*;
use bohca_database::Database;
use std::{collections::BTreeMap, path::Path};

fn snapshot(source: Source, root: &Path) -> Snapshot {
    Snapshot {
        source,
        scope: SnapshotScope::Local,
        complete: true,
        warnings: vec![],
        games: vec![DiscoveredGame {
            identities: Default::default(),
            source_id: "fixture-product".into(),
            title: "Fixture Game".into(),
            install_path: Some(root.to_path_buf()),
            executable: None,
            launch: Some(LaunchTarget::Steam { app_id: 620 }),
            owned: false,
            subscription: false,
            imported_playtime_seconds: None,
        }],
    }
}
fn apply(db: &mut Database, s: &Snapshot) -> Result<i64> {
    let run = db.begin_sync(s.source, s.scope)?;
    db.apply_snapshot(run, s)?;
    Ok(run)
}

#[test]
fn noop_title_launch_executable_and_entitlements_have_real_field_diffs() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("library.db"))?;
    let mut s = snapshot(Source::Steam, dir.path());
    apply(&mut db, &s)?;
    let id = db.library()?[0].id.clone();
    db.set_profile(&id, "User profile", &LaunchTarget::Steam { app_id: 10 })?;
    let first = db.library()?[0]
        .profiles
        .iter()
        .find(|p| p.label == "User profile")
        .context("user profile")?
        .id
        .clone();
    s.games[0].owned = true; // A local observation must never establish ownership.
    let run = apply(&mut db, &s)?;
    let h = &db.sync_history()?[0];
    assert_eq!(
        (h.added, h.changed, h.unchanged, h.unavailable),
        (0, 0, 1, 0)
    );
    assert!(db.sync_fields(run, 0)?.is_empty());
    assert!(!db.library()?[0].records[0].owned);
    s.games[0].title = "Fixture Game renamed".into();
    s.games[0].executable = Some(dir.path().join("changed.exe"));
    s.games[0].launch = Some(LaunchTarget::Executable {
        path: dir.path().join("changed.exe"),
        args: vec!["sensitive-argument-value".into()],
        working_dir: Some(dir.path().into()),
        env: vec![],
    });
    db.set_override(&id, "title", Some("User title"))?;
    let run = apply(&mut db, &s)?;
    let changes = db.sync_fields(run, 0)?;
    assert_eq!(db.sync_history()?[0].changed, 1);
    assert!(changes.iter().any(|(_, f)| f.field == "catalog_title"
        && f.previous.as_deref() == Some("Fixture Game")
        && f.current.as_deref() == Some("Fixture Game renamed")));
    assert!(changes.iter().any(|(_, f)| f.field == "source_executable"));
    assert!(
        changes
            .iter()
            .any(|(_, f)| f.field == "source_launch_target")
    );
    assert!(!format!("{changes:?}").contains("sensitive-argument-value"));
    assert_eq!(db.library()?[0].title, "User title");
    assert!(
        db.library()?[0]
            .profiles
            .iter()
            .any(|p| p.id == first && p.preferred)
    );
    s.games[0].launch = None;
    s.complete = false;
    apply(&mut db, &s)?;
    assert_eq!(db.library()?[0].profiles.len(), 2);
    s.complete = true;
    let run = apply(&mut db, &s)?;
    assert_eq!(db.library()?[0].profiles.len(), 1);
    assert_eq!(db.library()?[0].profiles[0].id, first);
    assert!(
        db.sync_fields(run, 0)?
            .iter()
            .any(|(_, f)| f.field == "source_launch_target" && f.current.is_none())
    );
    apply(&mut db, &s)?;
    assert_eq!(db.sync_history()?[0].changed, 0);
    s.games[0].launch = Some(LaunchTarget::Steam { app_id: 620 });
    s.scope = SnapshotScope::Account;
    s.games[0].install_path = None;
    s.games[0].owned = true;
    s.games[0].subscription = true;
    s.games[0].imported_playtime_seconds = Some(120);
    let run = apply(&mut db, &s)?;
    assert!(
        db.sync_fields(run, 0)?
            .iter()
            .any(|(_, f)| f.field == "owned")
    );
    let run = apply(&mut db, &s)?;
    assert_eq!(db.sync_history()?[0].changed, 0);
    assert!(db.sync_fields(run, 0)?.is_empty());
    let failed = db.begin_sync(Source::Steam, SnapshotScope::Account)?;
    db.fail_sync(failed, Source::Steam, "API unavailable")?;
    s.games.clear();
    let run = db.begin_sync(Source::Steam, SnapshotScope::Account)?;
    assert!(db.apply_snapshot(run, &s).is_err());
    db.fail_sync(run, Source::Steam, "Empty account response")?;
    let current = db.library()?.remove(0);
    assert!(current.records[0].owned);
    assert!(current.records[0].subscription);
    assert!(current.installed());
    s.scope = SnapshotScope::Local;
    s.complete = false;
    apply(&mut db, &s)?;
    assert!(db.library()?[0].installed());
    s.complete = true;
    let run = db.begin_sync(s.source, s.scope)?;
    db.apply_snapshot_reviewed(run, &s, true)?;
    assert!(!db.library()?[0].installed());
    assert_eq!(db.sync_history()?[0].unavailable, 1);
    assert!(!db.sync_fields(run, 0)?.is_empty());
    assert!(db.library()?[0].records[0].owned);
    Ok(())
}

#[test]
fn moved_installations_and_large_removal_proposals_are_safe() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("library.db"))?;
    let mut s = snapshot(Source::Amazon, dir.path());
    s.games = (0..20)
        .map(|i| {
            let mut g = s.games[0].clone();
            g.source_id = format!("product-{i}");
            g
        })
        .collect();
    apply(&mut db, &s)?;
    s.games[0].install_path = Some(dir.path().join("moved"));
    let run = apply(&mut db, &s)?;
    assert_eq!(db.sync_history()?[0].changed, 1);
    assert_eq!(db.sync_history()?[0].unavailable, 0);
    assert!(
        db.sync_fields(run, 0)?
            .iter()
            .any(|(_, c)| c.field == "installation_path")
    );
    let all = db.library()?;
    s.games.clear();
    apply(&mut db, &s)?;
    assert_eq!(db.sync_history()?[0].state, "partial");
    assert!(
        db.sync_history()?[0]
            .error
            .as_ref()
            .is_some_and(|e| e.contains("Large removal proposal:"))
    );
    assert!(db.library()?.iter().all(Game::installed));
    let run = db.begin_sync(s.source, s.scope)?;
    db.apply_snapshot_reviewed(run, &s, true)?;
    assert_eq!(db.sync_history()?[0].unavailable, 20);
    assert!(db.library()?.iter().all(|g| !g.installed()));
    assert_eq!(db.library()?.len(), all.len());
    Ok(())
}

#[test]
fn version_two_upgrade_preserves_legacy_semantics_metadata_jobs_and_backups() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("v2.db");
    let legacy = dir.path().join("v2-backup.sqlite3");
    let conn = rusqlite::Connection::open(&path)?;
    conn.execute_batch(include_str!("fixtures/schema_v2.sql"))?;
    conn.pragma_update(None, "application_id", 0x424F4843)?;
    conn.pragma_update(None, "user_version", 2)?;
    let game = Uuid::new_v4().to_string();
    let catalog = Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO games VALUES(?1,'Original','original',1,1)",
        [&game],
    )?;
    conn.execute(
        "INSERT INTO catalog_entries VALUES(?1,?2,'steam','620','Original',120)",
        rusqlite::params![catalog, game],
    )?;
    conn.execute(
        "INSERT INTO user_overrides VALUES(?1,'title','Locked title',1)",
        [&game],
    )?;
    let profile = Uuid::new_v4().to_string();
    conn.execute("INSERT INTO launch_profiles(id,game_id,catalog_id,label,target_json,preferred,origin) VALUES(?1,?2,?3,'Legacy source',?4,1,'source')",rusqlite::params![profile,game,catalog,serde_json::to_string(&LaunchTarget::Steam{app_id:620})?])?;
    conn.execute(
        "INSERT INTO metadata_values VALUES(?1,'genres','igdb','Puzzle',1)",
        [&game],
    )?;
    conn.execute("INSERT INTO artwork_assets VALUES(?1,'hero','steamgriddb','original','thumb','https://cdn2.steamgriddb.com/hero/a.png',1)",[&game])?;
    conn.execute("INSERT INTO jobs(game_id,provider,state,available_at,asset_kind,generation) VALUES(?1,'steamgriddb','completed',0,'hero',7)",[&game])?;
    conn.execute("INSERT INTO sync_runs(id,source,scope,started_at,state,changed) VALUES(1,'steam','Local',1,'completed',42)",[])?;
    conn.execute(
        "INSERT INTO sync_changes VALUES(1,?1,'observed')",
        [&catalog],
    )?;
    conn.backup(rusqlite::MAIN_DB, &legacy, None)?;
    drop(conn);
    let mut db = Database::open(&path)?;
    assert_eq!(db.sync_history()?[0].count_version, 1);
    assert_eq!(db.sync_history()?[0].changed, 42);
    assert!(db.sync_fields(1, 0)?.is_empty());
    let current = db.library()?.remove(0);
    assert_eq!(current.id, game);
    assert_eq!(current.title, "Locked title");
    assert_eq!(current.metadata["genres"], "Puzzle");
    assert_eq!(current.assets[0].kind, ArtworkKind::Hero);
    assert_eq!(db.jobs()?[0].generation, 7);
    assert!(
        std::fs::read_dir(dir.path())?
            .filter_map(|e| e.ok())
            .any(|e| e
                .file_name()
                .to_string_lossy()
                .starts_with("before-schema-3-"))
    );
    db.restore(&legacy, &dir.path().join("recovery.sqlite3"))?;
    assert_eq!(db.library()?[0].title, "Locked title");
    assert_eq!(db.jobs()?[0].state, "completed");
    assert_eq!(db.library()?[0].profiles[0].id, profile);
    let old_json = dir.path().join("old-format.json");
    db.export_json(&old_json)?;
    let mut old: serde_json::Value = serde_json::from_reader(std::fs::File::open(&old_json)?)?;
    let tables = old["tables"].as_object_mut().context("export tables")?;
    tables.remove("identity_decisions");
    for row in tables["launch_profiles"]
        .as_array_mut()
        .context("profiles")?
    {
        row.as_object_mut()
            .context("profile row")?
            .remove("source_available");
    }
    std::fs::write(&old_json, serde_json::to_vec(&old)?)?;
    let mut imported = Database::open(&dir.path().join("old-json-import.db"))?;
    imported.import_json(&old_json)?;
    assert_eq!(imported.library()?[0].profiles[0].id, profile);
    drop(db);
    Database::open(&path)?;
    let original = rusqlite::Connection::open(&legacy)?;
    assert_eq!(
        original.pragma_query_value::<i64, _>(None, "user_version", |r| r.get(0))?,
        2
    );
    Ok(())
}

#[test]
fn identity_rejections_reconsideration_merge_split_and_portability_preserve_data() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.db");
    let mut db = Database::open(&path)?;
    apply(&mut db, &snapshot(Source::Steam, dir.path()))?;
    apply(&mut db, &snapshot(Source::Gog, dir.path()))?;
    let report = db.identity_candidates(false)?;
    assert_eq!(report.candidates.len(), 1);
    assert_eq!(report.candidates[0].confidence, Confidence::Strong);
    assert_eq!(db.library()?.len(), 2);
    let c = report.candidates[0].clone();
    db.decide_identity(&c.left.catalog_id, &c.right.catalog_id, Some("rejected"))?;
    drop(db);
    let mut db = Database::open(&path)?;
    apply(&mut db, &snapshot(Source::Gog, dir.path()))?;
    assert!(db.identity_candidates(false)?.candidates.is_empty());
    assert_eq!(db.identity_candidates(true)?.candidates.len(), 1);
    let export = dir.path().join("export.json");
    db.export_json(&export)?;
    let mut copy = Database::open(&dir.path().join("copy.db"))?;
    copy.import_json(&export)?;
    assert!(copy.identity_candidates(false)?.candidates.is_empty());
    db.decide_identity(&c.left.catalog_id, &c.right.catalog_id, None)?;
    db.decide_identity(&c.left.catalog_id, &c.right.catalog_id, Some("later"))?;
    assert_eq!(
        db.identity_candidates(false)?.candidates[0]
            .decision
            .as_deref(),
        Some("later")
    );
    db.set_override(&c.left.game_id, "title", Some("Kept title"))?;
    db.set_favorite(&c.right.game_id, true)?;
    db.set_tags(&c.right.game_id, &["tag".into()])?;
    db.set_metadata_overrides(
        &c.right.game_id,
        Some(&BTreeMap::from([("genres".into(), "User genre".into())])),
    )?;
    db.approve_identity(&c.left.game_id, "igdb", "123")?;
    db.approve_identity(&c.right.game_id, "igdb", "123")?;
    assert_eq!(
        db.identity_candidates(false)?.candidates[0].confidence,
        Confidence::Verified
    );
    let result = MetadataResult {
        provider: "steamgriddb".into(),
        artwork: Some((
            dir.path().join("hero"),
            dir.path().join("thumb"),
            "https://cdn2.steamgriddb.com/hero/a.png".into(),
        )),
        ..Default::default()
    };
    db.apply_metadata_kind(&c.right.game_id, &result, true, ArtworkKind::Hero)?;
    db.merge(&c.left.game_id, &c.right.game_id)?;
    let game = db.library()?.remove(0);
    assert_eq!(game.title, "Kept title");
    assert!(game.favorite);
    assert_eq!(game.records.len(), 2);
    assert_eq!(game.profiles.len(), 2);
    assert_eq!(game.tags, ["tag"]);
    assert_eq!(game.metadata["genres"], "User genre");
    assert!(game.assets[0].locked);
    assert!(db.identity_candidates(false)?.candidates.is_empty());
    db.split(&c.right.catalog_id)?;
    apply(&mut db, &snapshot(Source::Gog, dir.path()))?;
    assert_eq!(db.library()?.len(), 2);
    Ok(())
}

#[test]
fn the_name_of_an_epic_folder_does_not_replace_a_better_title() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("library.db"))?;
    let folder = dir.path().join("BuildName");
    let mut s = snapshot(Source::Epic, &folder);
    s.games[0].title = "BuildName".into();
    apply(&mut db, &s)?;
    assert_eq!(db.library()?[0].title, "BuildName");
    s.games[0].title = "Real Name".into();
    apply(&mut db, &s)?;
    assert_eq!(db.library()?[0].title, "Real Name");
    s.games[0].title = "BuildName".into();
    let run = apply(&mut db, &s)?;
    assert_eq!(db.library()?[0].title, "Real Name");
    assert!(db.sync_fields(run, 0)?.is_empty());
    s.games[0].title = "Renamed".into();
    apply(&mut db, &s)?;
    assert_eq!(db.library()?[0].title, "Renamed");
    Ok(())
}
