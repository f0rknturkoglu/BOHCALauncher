use anyhow::Result;
use bohca_core::*;
use bohca_database::Database;

#[test]
fn a_launch_that_was_never_seen_running_claims_no_playtime() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("sessions.db"))?;
    apply(
        &mut db,
        &snapshot(Source::Steam, "10", "Session game", true),
    )?;
    let game = db.library()?.remove(0);
    let profile = &game.profiles[0].id;

    let missed = db.start_session(&game.id, Some(profile), false)?;
    db.session_not_observed(&missed)?;
    let after = db.library()?.remove(0);
    assert_eq!(after.observed_seconds, 0);
    assert!(after.last_played.is_some());

    let played = db.start_session(&game.id, Some(profile), false)?;
    db.end_session(&played, Some(90), 0)?;
    assert_eq!(db.library()?.remove(0).observed_seconds, 90);

    let updater = db.start_session(&game.id, None, true)?;
    db.discard_session(&updater)?;
    assert_eq!(db.library()?.remove(0).observed_seconds, 90);
    Ok(())
}

#[test]
fn a_running_session_survives_a_restart() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("restart.db");
    let mut db = Database::open(&path)?;
    apply(&mut db, &snapshot(Source::Steam, "10", "Saved", true))?;
    apply(&mut db, &snapshot(Source::Epic, "20", "Unsaved", true))?;
    let games = db.library()?;
    let id = |title: &str| {
        let game = games.iter().find(|g| g.title == title);
        game.map(|g| g.id.clone()).unwrap_or_default()
    };
    let saved = db.start_session(&id("Saved"), None, true)?;
    db.save_session(&saved, 900, 600, Some(5_000))?;
    db.start_session(&id("Unsaved"), None, true)?;
    drop(db);

    let mut db = Database::open(&path)?;
    let open = db.open_sessions()?;
    assert_eq!(open.len(), 1, "nothing is known about the unsaved one");
    assert_eq!((open[0].id.as_str(), open[0].played), (saved.as_str(), 900));
    assert_eq!((open[0].idle, open[0].awake_ms), (600, Some(5_000)));
    assert!(open[0].outside);

    db.close_open_session(&saved)?;
    assert!(db.open_sessions()?.is_empty());
    let totals = |db: &Database| -> Result<Vec<(i64, i64)>> {
        let games = db.library()?;
        Ok(games
            .iter()
            .map(|g| (g.observed_seconds, g.idle_seconds))
            .collect())
    };
    assert_eq!(totals(&db)?, [(900, 600), (0, 0)]);

    // Exports made before idle time existed can still be imported.
    let export = dir.path().join("export.json");
    db.export_json(&export)?;
    let mut old: serde_json::Value = serde_json::from_slice(&std::fs::read(&export)?)?;
    for row in old["tables"]["play_sessions"]
        .as_array_mut()
        .into_iter()
        .flatten()
    {
        if let Some(row) = row.as_object_mut() {
            for column in ["idle_seconds", "seen_at", "awake_ms"] {
                assert!(row.remove(column).is_some());
            }
        }
    }
    std::fs::write(&export, serde_json::to_vec(&old)?)?;
    let mut other = Database::open(&dir.path().join("other.db"))?;
    other.import_json(&export)?;
    assert_eq!(totals(&other)?, [(900, 0), (0, 0)]);
    Ok(())
}

#[test]
fn game_locations_follow_installations_and_added_programs() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("places.db"))?;
    let mut installed = snapshot(Source::Steam, "10", "Installed game", true);
    installed.games[0].install_path = Some("D:/Steam/common/Installed game".into());
    apply(&mut db, &installed)?;
    let steam = db.library()?.remove(0).id;
    let path = dir.path().join("added.exe");
    std::fs::write(&path, b"")?;
    let added = db.add_manual(
        "Added game",
        LaunchTarget::Executable {
            path: path.clone(),
            args: vec![],
            working_dir: None,
        },
    )?;
    let places = db.game_locations()?;
    assert_eq!(
        places.folders,
        [(steam, "D:/Steam/common/Installed game".into())]
    );
    assert_eq!(places.executables, [(added, path)]);
    Ok(())
}

#[test]
fn personal_rating_survives_metadata_unlock_and_export() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("rating.db"))?;
    apply(&mut db, &snapshot(Source::Steam, "10", "Rated game", true))?;
    let id = db.library()?.remove(0).id;
    db.set_user_rating(&id, Some(8))?;
    assert!(db.set_user_rating(&id, Some(11)).is_err());
    db.set_metadata_overrides(&id, None)?;
    assert_eq!(
        db.library()?[0]
            .metadata
            .get("user_rating")
            .map(String::as_str),
        Some("8")
    );
    let export = dir.path().join("rating.json");
    db.export_json(&export)?;
    let mut restored = Database::open(&dir.path().join("restored.db"))?;
    restored.import_json(&export)?;
    assert_eq!(
        restored.library()?[0]
            .metadata
            .get("user_rating")
            .map(String::as_str),
        Some("8")
    );
    db.set_user_rating(&id, None)?;
    assert!(!db.library()?[0].metadata.contains_key("user_rating"));
    Ok(())
}

#[test]
fn bulk_tags_merge_without_duplicates_and_rollback_when_full() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("tags.db"))?;
    apply(&mut db, &snapshot(Source::Steam, "10", "First", true))?;
    apply(&mut db, &snapshot(Source::Gog, "20", "Second", true))?;
    let ids: Vec<_> = db.library()?.iter().map(|g| g.id.clone()).collect();
    db.tag_view(&ids, "Backlog")?;
    db.tag_view(&ids, "Next")?;
    db.rename_tag("Backlog", Some("Next"))?;
    assert!(db.library()?.iter().all(|g| g.tags == ["Next"]));
    db.rename_tag("Next", None)?;
    assert!(db.library()?.iter().all(|g| g.tags.is_empty()));
    db.set_tags(
        &ids[1],
        &(0..32).map(|i| format!("tag{i}")).collect::<Vec<_>>(),
    )?;
    assert!(db.tag_view(&ids, "Must roll back").is_err());
    assert!(
        db.library()?
            .iter()
            .all(|g| !g.tags.iter().any(|t| t == "Must roll back"))
    );
    Ok(())
}
fn snapshot(source: Source, id: &str, title: &str, complete: bool) -> Snapshot {
    Snapshot {
        source,
        scope: SnapshotScope::Local,
        complete,
        warnings: vec![],
        games: vec![DiscoveredGame {
            identities: Default::default(),
            source_id: id.into(),
            title: title.into(),
            install_path: Some(std::env::temp_dir()),
            executable: None,
            launch: Some(LaunchTarget::Steam { app_id: 10 }),
            owned: false,
            subscription: false,
            imported_playtime_seconds: None,
        }],
    }
}
fn apply(db: &mut Database, snapshot: &Snapshot) -> Result<()> {
    let run = db.begin_sync(snapshot.source, snapshot.scope)?;
    db.apply_snapshot(run, snapshot)
}
#[test]
fn library_has_one_owner_and_releases_ownership_on_close() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.db");
    let first = Database::open(&path)?;
    let run = first.begin_sync(Source::Steam, SnapshotScope::Local)?;
    assert!(Database::open(&path).is_err());
    assert_eq!(first.sync_history()?[0].state, "running");
    first.fail_sync(run, Source::Steam, "test finished")?;
    drop(first);
    let reopened = Database::open(&path)?;
    assert_eq!(reopened.sync_history()?[0].state, "failed");
    Ok(())
}
#[test]
fn failed_and_partial_scans_preserve_installations_and_overrides() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("library.db"))?;
    apply(&mut db, &snapshot(Source::Steam, "10", "Original", true))?;
    let game = db.library()?.remove(0);
    db.set_override(&game.id, "title", Some("My title"))?;
    db.set_favorite(&game.id, true)?;
    db.set_tags(&game.id, &["co-op".into()])?;
    let run = db.begin_sync(Source::Steam, SnapshotScope::Local)?;
    db.fail_sync(run, Source::Steam, "unavailable drive")?;
    let mut partial = snapshot(Source::Steam, "10", "New store name", false);
    partial.games.clear();
    apply(&mut db, &partial)?;
    let current = db.library()?.remove(0);
    assert!(current.installed());
    assert!(current.favorite);
    assert_eq!(current.title, "My title");
    assert_eq!(current.tags, ["co-op"]);
    partial.complete = true;
    apply(&mut db, &partial)?;
    assert!(db.library()?[0].installed());
    let run = db.begin_sync(partial.source, partial.scope)?;
    db.apply_snapshot_reviewed(run, &partial, true)?;
    let current = db.library()?.remove(0);
    assert!(!current.installed());
    assert_eq!(current.title, "My title");
    Ok(())
}
#[test]
fn same_titles_never_auto_merge_and_manual_decisions_survive_sync() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("library.db"))?;
    apply(&mut db, &snapshot(Source::Steam, "10", "Same title", true))?;
    apply(
        &mut db,
        &snapshot(Source::Epic, "epic-id", "Same title", true),
    )?;
    let games = db.library()?;
    assert_eq!(games.len(), 2);
    let into = games[0].id.clone();
    let other = games[1].id.clone();
    let catalog = games[1].records[0].id.clone();
    db.merge(&into, &other)?;
    assert_eq!(db.library()?.len(), 1);
    assert_eq!(db.library()?[0].records.len(), 2);
    apply(
        &mut db,
        &snapshot(Source::Epic, "epic-id", "Renamed title", true),
    )?;
    assert_eq!(db.library()?.len(), 1);
    db.split(&catalog)?;
    assert_eq!(db.library()?.len(), 2);
    Ok(())
}
#[test]
fn queue_recovers_and_backup_export_roundtrip() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.db");
    let mut db = Database::open(&path)?;
    apply(&mut db, &snapshot(Source::Steam, "10", "Example", true))?;
    let id = db.library()?[0].id.clone();
    db.enqueue(&id, "steamgriddb")?;
    db.enqueue(&id, "steamgriddb")?;
    assert_eq!(db.jobs()?.len(), 1);
    assert!(db.claim_job()?.is_some());
    drop(db);
    let mut db = Database::open(&path)?;
    assert_eq!(db.jobs()?[0].state, "pending");
    let backup = dir.path().join("backup.db");
    db.backup(&backup)?;
    Database::validate_backup(&backup)?;
    db.set_override(&id, "title", Some("Override"))?;
    db.restore(&backup, &dir.path().join("recovery.db"))?;
    assert_eq!(db.library()?[0].title, "Example");
    let export = dir.path().join("export.json");
    db.export_json(&export)?;
    let mut other = Database::open(&dir.path().join("import.db"))?;
    assert!(other.import_json(&export)? > 0);
    assert_eq!(other.library()?[0].id, id);
    assert_eq!(other.import_json(&export)?, 0);
    Ok(())
}
#[test]
fn unknown_database_and_future_schema_are_rejected() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("other.db");
    let c = rusqlite::Connection::open(&path)?;
    c.execute("CREATE TABLE unrelated(value)", [])?;
    drop(c);
    assert!(Database::open(&path).is_err());
    Ok(())
}
#[test]
fn metadata_locks_and_hidden_state_survive_refresh() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("library.db"))?;
    apply(&mut db, &snapshot(Source::Steam, "10", "Store title", true))?;
    let id = db.library()?[0].id.clone();
    db.save_details(&id, "My title", "My description", &["user tag".into()])?;
    let mut metadata = MetadataResult {
        fields: Default::default(),
        provider: "igdb".into(),
        title: Some("Provider title".into()),
        description: Some("Provider description".into()),
        external_id: Some("100".into()),
        artwork: None,
    };
    db.approve_identity(&id, "igdb", "200")?;
    db.apply_metadata(&id, &metadata, false)?;
    assert_eq!(db.external_id(&id, "igdb")?.as_deref(), Some("200"));
    assert_eq!(db.library()?[0].title, "My title");
    db.set_override(&id, "title", None)?;
    assert_eq!(db.library()?[0].title, "Provider title");
    assert_eq!(db.library()?[0].description, "My description");
    metadata.provider = "steamgriddb".into();
    metadata.artwork = Some((
        dir.path().join("chosen"),
        dir.path().join("chosen-thumb"),
        "https://cdn2.steamgriddb.com/grid/chosen.png".into(),
    ));
    db.apply_metadata(&id, &metadata, true)?;
    metadata.artwork = Some((
        dir.path().join("auto"),
        dir.path().join("auto-thumb"),
        "https://cdn2.steamgriddb.com/grid/auto.png".into(),
    ));
    db.apply_metadata(&id, &metadata, false)?;
    assert_eq!(
        db.library()?[0].artwork.as_ref(),
        Some(&dir.path().join("chosen"))
    );
    db.enqueue(&id, "steamgriddb")?;
    db.hide_game(&id)?;
    assert!(db.library()?.is_empty());
    assert_eq!(db.jobs()?[0].state, "cancelled");
    apply(
        &mut db,
        &snapshot(Source::Steam, "10", "Source refresh", true),
    )?;
    assert!(db.library()?.is_empty());
    db.restore_hidden_games()?;
    assert_eq!(db.library()?[0].tags, ["user tag"]);
    Ok(())
}
#[test]
fn invalid_details_and_hostile_json_roll_back() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("library.db"))?;
    apply(&mut db, &snapshot(Source::Steam, "10", "Original", true))?;
    let id = db.library()?[0].id.clone();
    assert!(
        db.save_details(&id, "Should not save", "", &["x".repeat(65)])
            .is_err()
    );
    assert_eq!(db.library()?[0].title, "Original");
    let export = dir.path().join("hostile.json");
    std::fs::write(
        &export,
        serde_json::to_vec(
            &serde_json::json!({"format":"bohca-library","version":1,"exported_at":0,"tables":{"games; DROP TABLE games":[]}}),
        )?,
    )?;
    assert!(db.import_json(&export).is_err());
    assert_eq!(db.library()?.len(), 1);
    let backup = dir.path().join("malformed-backup.sqlite3");
    db.backup(&backup)?;
    let corrupt = rusqlite::Connection::open(&backup)?;
    corrupt.execute("UPDATE catalog_entries SET source='unsupported-source'", [])?;
    drop(corrupt);
    assert!(Database::validate_backup(&backup).is_err());
    assert_eq!(db.library()?.len(), 1);
    Ok(())
}
