use anyhow::{Context, Result};
use bohca_core::edits::{Change, Edit, Picture, Status, UserProfile};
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
fn how_a_session_ran_stays_with_it() -> Result<()> {
    use bohca_core::frames::GameRate;
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("frames.db"))?;
    apply(&mut db, &snapshot(Source::Steam, "10", "Measured", true))?;
    let game = db.library()?.remove(0).id;
    let rate = |average| GameRate {
        average,
        low: average / 2.0,
        seconds: 600,
    };
    for average in [60.0, 30.0] {
        let session = db.start_session(&game, None, true)?;
        db.save_frame_rate(&session, rate(average))?;
        db.end_session(&session, Some(600), 0)?;
    }
    let forgotten = db.start_session(&game, None, true)?;
    db.save_frame_rate(&forgotten, rate(10.0))?;
    db.discard_session(&forgotten)?;
    db.save_frame_rate("nobody", rate(20.0))?;
    let mut rates: Vec<_> = (db.frame_rates(&game)?.into_iter())
        .map(|measured| measured.rate)
        .collect();
    rates.sort_by(|a, b| a.average.total_cmp(&b.average));
    assert_eq!(rates, [rate(30.0), rate(60.0)]);
    assert!(db.frame_rates("nobody")?.is_empty());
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
            env: vec![],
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
    db.edit_games(&[tag(&ids, "Backlog")])?;
    db.edit_games(&[tag(&ids, "Next")])?;
    db.rename_tag("Backlog", Some("Next"))?;
    assert!(db.library()?.iter().all(|g| g.tags == ["Next"]));
    db.rename_tag("Next", None)?;
    assert!(db.library()?.iter().all(|g| g.tags.is_empty()));
    db.set_tags(
        &ids[1],
        &(0..32).map(|i| format!("tag{i}")).collect::<Vec<_>>(),
    )?;
    assert!(db.edit_games(&[tag(&ids, "Must roll back")]).is_err());
    assert!(
        db.library()?
            .iter()
            .all(|g| !g.tags.iter().any(|t| t == "Must roll back"))
    );
    Ok(())
}
fn change(games: &[String], edit: Edit) -> Change {
    Change {
        games: games.to_vec(),
        edit,
    }
}
fn tag(games: &[String], tag: &str) -> Change {
    change(games, Edit::AddTag(tag.into()))
}

#[test]
fn edits_of_many_games_are_taken_back_to_how_each_one_was() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("edits.db"))?;
    for (id, title) in [("10", "Alpha"), ("20", "Beta"), ("30", "Gamma")] {
        apply(&mut db, &snapshot(Source::Steam, id, title, false))?;
    }
    let ids: Vec<_> = db.library()?.iter().map(|g| g.id.clone()).collect();
    assert_eq!(ids.len(), 3);
    db.edit_games(&[
        change(&ids[..1], Edit::Status(Some(Status::Playing))),
        change(&ids[..1], Edit::Notes("Left at the lighthouse".into())),
        change(&ids[1..2], Edit::Rating(Some(7))),
        change(&ids[2..], Edit::Favorite(true)),
        tag(&ids[..2], "Co-op"),
    ])?;
    let before = decisions(&db)?;

    let edits = [
        Edit::Status(Some(Status::Completed)),
        Edit::Notes("Done".into()),
        Edit::Rating(Some(9)),
        Edit::Favorite(true),
        Edit::AddTag("Co-op".into()),
        Edit::AddTag("2026".into()),
        Edit::Hidden(true),
    ];
    let mut gone = ids.clone();
    gone.push("not in the library".into());
    let changes: Vec<_> = edits.map(|edit| change(&gone, edit)).to_vec();
    let back = db.edit_games(&changes)?;
    assert!(db.library()?.is_empty(), "all of them are hidden");
    // The game that was a favorite before is not part of what is taken back.
    let favorites = back.iter().find(|c| c.edit == Edit::Favorite(false));
    assert_eq!(favorites.map(|c| c.games.len()), Some(2));

    let again = db.edit_games(&back)?;
    assert_eq!(decisions(&db)?, before);
    // Taking that back does everything once more, and nothing is left to change.
    db.edit_games(&again)?;
    assert!(db.library()?.is_empty());
    assert!(db.edit_games(&changes)?.is_empty());

    // One edit that cannot be made leaves the others out too.
    db.edit_games(&back)?;
    let bad = change(&ids, Edit::Rating(Some(11)));
    let good = change(&ids, Edit::Status(None));
    assert!(db.edit_games(&[good, bad]).is_err());
    assert_eq!(decisions(&db)?, before);
    Ok(())
}

type Decisions = (Option<Status>, String, Option<u8>, bool, Vec<String>);
fn decisions(db: &Database) -> Result<Vec<Decisions>> {
    Ok(db
        .library()?
        .into_iter()
        .map(|g| (g.status, g.notes.clone(), g.rating(), g.favorite, g.tags))
        .collect())
}

#[test]
fn status_and_notes_survive_export_and_merging() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("notes.db"))?;
    apply(&mut db, &snapshot(Source::Steam, "10", "First", true))?;
    apply(&mut db, &snapshot(Source::Gog, "20", "Second", true))?;
    let ids: Vec<_> = db.library()?.iter().map(|g| g.id.clone()).collect();
    db.edit_games(&[
        change(&ids[..1], Edit::Notes("From Steam".into())),
        change(&ids[1..], Edit::Notes("From GOG".into())),
        change(&ids[1..], Edit::Status(Some(Status::Dropped))),
    ])?;
    let export = dir.path().join("notes.json");
    db.export_json(&export)?;
    let mut restored = Database::open(&dir.path().join("restored.db"))?;
    restored.import_json(&export)?;
    assert_eq!(decisions(&restored)?, decisions(&db)?);

    db.merge(&ids[0], &ids[1])?;
    let games = db.library()?;
    assert_eq!(games.len(), 1);
    assert_eq!(games[0].notes, "From Steam\n\nFrom GOG");
    assert_eq!(games[0].status, Some(Status::Dropped));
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
#[cfg(windows)]
fn games_on_a_drive_that_is_away_are_not_gone() -> Result<()> {
    let Some(letter) = drives::free_letter() else {
        return Ok(());
    };
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("library.db"))?;
    let here = dir.path().join("Here");
    std::fs::create_dir(&here)?;
    let mut both = snapshot(Source::Gog, "1", "Away", true);
    both.games[0].install_path = Some(format!("{letter}:\\Games\\Away").into());
    both.games
        .extend(snapshot(Source::Gog, "2", "Here", true).games);
    both.games[1].install_path = Some(here.clone());
    apply(&mut db, &both)?;
    let installed = |db: &Database, title: &str| -> Result<bool> {
        let games = db.library()?;
        let game = games.iter().find(|g| g.title == title).context("no game")?;
        Ok(game.installed())
    };

    // The store no longer finds it, and nobody can have uninstalled it.
    let mut one = both.clone();
    one.games.remove(0);
    apply(&mut db, &one)?;
    assert!(installed(&db, "Away")? && installed(&db, "Here")?);
    let findings = db.installation_findings(&db.source_states()?, std::path::Path::exists)?;
    assert_eq!(findings.len(), 1);
    assert!(findings[0].id.starts_with("drive:"), "{}", findings[0].id);
    assert!(findings[0].reason.contains(&format!("{letter}:")));

    // It was moved to a drive that is there.
    let moved = dir.path().join("Moved");
    std::fs::create_dir(&moved)?;
    both.games[0].install_path = Some(moved);
    apply(&mut db, &both)?;
    let findings = db.installation_findings(&db.source_states()?, std::path::Path::exists)?;
    assert!(findings.is_empty() && installed(&db, "Away")?);
    Ok(())
}
#[test]
fn a_profile_keeps_its_variables_and_tells_whose_it_is() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("library.db"))?;
    apply(&mut db, &snapshot(Source::Steam, "10", "Game", true))?;
    let game = db.library()?.remove(0);
    assert!(!game.profiles[0].own);
    let target = LaunchTarget::Executable {
        path: std::env::current_exe()?,
        args: vec![],
        working_dir: None,
        env: vec![("LANG".into(), "tr_TR".into())],
    };
    let own = UserProfile {
        id: "own".into(),
        label: "Mine".into(),
        target: target.clone(),
    };
    db.edit_games(&[Change {
        games: vec![game.id.clone()],
        edit: Edit::AddProfile(own),
    }])?;
    let game = db.library()?.remove(0);
    let own = (game.profiles.iter())
        .find(|p| p.own)
        .context("no profile")?;
    assert_eq!((own.label.as_str(), &own.target), ("Mine", &target));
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
    db.edit_games(&[change(std::slice::from_ref(&id), Edit::Hidden(true))])?;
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

/// Everything stored about the games, in a form that can be compared.
fn whole(db: &Database) -> Result<Vec<serde_json::Value>> {
    let mut games = db.library()?;
    games.sort_by(|a, b| a.id.cmp(&b.id));
    for game in &mut games {
        game.records.sort_by(|a, b| a.id.cmp(&b.id));
        game.profiles.sort_by(|a, b| a.id.cmp(&b.id));
    }
    Ok(games
        .iter()
        .map(serde_json::to_value)
        .collect::<Result<_, _>>()?)
}

#[test]
fn every_edit_of_the_dialog_is_taken_back_and_done_again() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("dialog.db"))?;
    apply(&mut db, &snapshot(Source::Steam, "10", "Alpha", false))?;
    apply(&mut db, &snapshot(Source::Gog, "20", "Beta", false))?;
    let games = db.library()?;
    let id = |title: &str| {
        (games.iter().find(|g| g.title == title))
            .map(|g| g.id.clone())
            .context(title.to_owned())
    };
    let (alpha, beta) = (id("Alpha")?, id("Beta")?);
    let picture = |name: &str| -> Result<Picture> {
        let path = dir.path().join(name);
        std::fs::write(&path, "picture")?;
        let path = path.to_string_lossy().into_owned();
        Ok(Picture {
            provider: "custom".into(),
            thumbnail: path.clone(),
            source_url: path.clone(),
            path,
        })
    };
    let one = |edit| change(std::slice::from_ref(&alpha), edit);
    let time = |hours: i64| CompletionTime {
        style: CompletionStyle::MainStory,
        seconds: hours * 3600,
        source: "manual".into(),
        source_url: None,
        confidence: "manual".into(),
        provided_by: "user".into(),
        updated_at: 1,
    };
    let completion = |time| Edit::Completion {
        style: CompletionStyle::MainStory,
        time,
    };
    let field = |field: &str, value: Option<&str>| Edit::Field {
        field: field.into(),
        value: value.map(Into::into),
    };
    let art = |picture, locked| Edit::Artwork {
        kind: ArtworkKind::Grid,
        picture,
        locked,
    };
    db.edit_games(&[
        one(Edit::Tags(vec!["Old".into(), "Co-op".into()])),
        one(Edit::Notes("Mine".into())),
        one(completion(Some(time(5)))),
        one(art(Some(picture("old.png")?), true)),
        change(std::slice::from_ref(&beta), Edit::Notes("Yours".into())),
        change(std::slice::from_ref(&beta), Edit::Favorite(true)),
        change(
            std::slice::from_ref(&beta),
            Edit::Tags(vec!["Co-op".into(), "Beta".into()]),
        ),
        change(
            std::slice::from_ref(&beta),
            field("genres", Some("Adventure")),
        ),
    ])?;
    let session = db.start_session(&beta, None, true)?;
    db.end_session(&session, Some(600), 0)?;
    let catalog = games
        .iter()
        .find(|g| g.id == beta)
        .and_then(|g| g.records.first())
        .context("Beta has a copy")?
        .id
        .clone();
    let profile = UserProfile {
        id: "mine".into(),
        label: "Mine".into(),
        target: LaunchTarget::Steam { app_id: 10 },
    };

    let steps: Vec<Vec<Change>> = vec![
        vec![
            one(field("title", Some("Omega"))),
            one(field("description", Some("About it"))),
            one(Edit::Tags(vec!["New".into()])),
        ],
        vec![one(field("genres", Some("Puzzle")))],
        vec![one(completion(Some(time(9))))],
        vec![one(completion(None))],
        vec![one(Edit::UnlockArtwork(ArtworkKind::Grid))],
        vec![one(art(Some(picture("new.png")?), true))],
        vec![
            one(Edit::AddProfile(profile)),
            one(Edit::Prefer(Some("mine".into()))),
        ],
        vec![one(Edit::Merge(beta.clone()))],
        vec![one(Edit::Split(catalog))],
        vec![one(field("title", None))],
    ];
    let mut states = vec![whole(&db)?];
    let mut undo = Vec::new();
    for step in &steps {
        undo.push(db.edit_games(step)?);
        let now = whole(&db)?;
        assert_ne!(states.last(), Some(&now), "{step:?} changes something");
        states.push(now);
    }
    let played: i64 = db.library()?.iter().map(|g| g.observed_seconds).sum();
    assert_eq!(played, 600);
    // Back to the start one by one, then forward again, then back once more.
    for _ in 0..2 {
        let mut redo = Vec::new();
        for (step, before) in undo.iter().zip(&states).rev() {
            redo.push(db.edit_games(step)?);
            assert_eq!(&whole(&db)?, before, "after {step:?}");
        }
        undo.clear();
        for (step, after) in redo.iter().rev().zip(&states[1..]) {
            undo.push(db.edit_games(step)?);
            assert_eq!(&whole(&db)?, after, "after {step:?}");
        }
    }
    // A picture whose file is gone is not put back.
    std::fs::remove_file(dir.path().join("old.png"))?;
    assert!(db.edit_games(&undo[5]).is_err());
    Ok(())
}

#[test]
fn played_time_is_put_on_the_days_it_was_played() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("days.db"))?;
    apply(&mut db, &snapshot(Source::Steam, "10", "Played", true))?;
    let game = db.library()?.remove(0);
    let session = db.start_session(&game.id, None, true)?;
    db.end_session(&session, Some(1_800), 0)?;
    let missed = db.start_session(&game.id, None, true)?;
    db.session_not_observed(&missed)?;

    // It may have become a new day in between, or do so while the session lasts.
    let today = db.today()?;
    let activity = db.activity(today - 6, today + 1)?;
    assert!(activity.today >= today);
    assert_eq!(activity.seconds(today - 1..=today + 1), 1_800);
    assert_eq!(activity.sessions.len(), 1);
    assert_eq!(activity.sessions[0].game, game.id);
    assert!(db.activity(today - 30, today - 10)?.days.is_empty());

    db.edit_games(&[Change {
        games: vec![game.id.clone()],
        edit: Edit::Hidden(true),
    }])?;
    assert!(db.activity(today - 6, today + 1)?.days.is_empty());
    Ok(())
}

#[test]
fn custom_fields_persist_and_undo_through_edit_games() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("library.db"))?;
    apply(
        &mut db,
        &snapshot(Source::Steam, "42", "Custom Field Game", true),
    )?;
    let game = db.library()?.remove(0);

    let key = bohca_core::custom_field_storage_key("engine");
    let undo = db.edit_games(&[Change {
        games: vec![game.id.clone()],
        edit: Edit::Field {
            field: key.clone(),
            value: Some("Godot 4".into()),
        },
    }])?;
    let updated = db.library()?.remove(0);
    assert_eq!(updated.custom_field("engine"), Some("Godot 4"));
    assert!(updated.metadata_locked.contains(&key));

    // Invalid custom field key must be rejected.
    assert!(
        db.edit_games(&[Change {
            games: vec![game.id.clone()],
            edit: Edit::Field {
                field: "custom.Bad-Key".into(),
                value: Some("Nope".into()),
            },
        }])
        .is_err()
    );

    // Undo restores absence.
    db.edit_games(&undo)?;
    let restored = db.library()?.remove(0);
    assert_eq!(restored.custom_field("engine"), None);
    assert!(!restored.metadata_locked.contains(&key));
    Ok(())
}
