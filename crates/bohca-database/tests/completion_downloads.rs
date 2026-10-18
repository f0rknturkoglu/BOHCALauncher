use anyhow::Result;
use bohca_core::*;
use bohca_database::Database;
fn estimate(style: CompletionStyle, seconds: i64) -> CompletionTime {
    CompletionTime {
        style,
        seconds,
        source: "hltb".into(),
        source_url: Some("https://howlongtobeat.com/game/7231".into()),
        confidence: "confirmed".into(),
        provided_by: "HowLongToBeat community".into(),
        updated_at: now(),
    }
}
#[test]
fn native_completion_import_preserves_manual_data_and_rolls_back_invalid_batches() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("library.db"))?;
    let id = db.add_manual("Portal 2", LaunchTarget::Steam { app_id: 620 })?;
    let mut manual = estimate(CompletionStyle::MainStory, 7200);
    manual.source = "manual".into();
    manual.confidence = "manual".into();
    db.set_completion_time(&id, &manual)?;
    db.apply_hltb_times(
        &id,
        &[
            estimate(CompletionStyle::MainStory, 30883),
            estimate(CompletionStyle::MainExtra, 49570),
        ],
        true,
    )?;
    let game = db.library()?.remove(0);
    assert_eq!(
        game.completion_times
            .iter()
            .find(|t| t.style == CompletionStyle::MainStory)
            .map(|t| (t.source.as_str(), t.seconds)),
        Some(("manual", 7200))
    );
    assert_eq!(game.completion_times.len(), 2);
    let mut invalid = estimate(CompletionStyle::AllStyles, -1);
    invalid.provided_by.clear();
    assert!(
        db.apply_hltb_times(
            &id,
            &[estimate(CompletionStyle::Completionist, 82559), invalid],
            false
        )
        .is_err()
    );
    assert_eq!(db.library()?.remove(0).completion_times.len(), 2);
    db.enqueue_metadata_tasks(&[
        (id.clone(), "artwork".into(), ArtworkKind::Grid),
        (id.clone(), "information".into(), ArtworkKind::Grid),
        (id.clone(), "artwork".into(), ArtworkKind::Icon),
        (id, "hltb".into(), ArtworkKind::Grid),
    ])?;
    let job = db
        .claim_job()?
        .ok_or_else(|| anyhow::anyhow!("No artwork task"))?;
    assert_eq!(job.provider, "artwork");
    db.finish_job(&job, None)?;
    let job = db
        .claim_job()?
        .ok_or_else(|| anyhow::anyhow!("No information task"))?;
    assert_eq!(job.provider, "information");
    let backup = dir.path().join("backup.sqlite3");
    db.backup(&backup)?;
    Database::validate_backup(&backup)?;
    Ok(())
}
#[test]
fn fallback_resolution_keeps_failure_history_without_an_unresolved_alert() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.db");
    let mut db = Database::open(&path)?;
    let id = db.add_manual("Fixture", LaunchTarget::Steam { app_id: 620 })?;
    db.enqueue_asset(&id, "steamgriddb", ArtworkKind::Icon, None)?;
    // Simulate a persisted exhausted download from an earlier provider attempt.
    let conn = rusqlite::Connection::open(&path)?;
    conn.execute(
        "UPDATE jobs SET state='failed',attempts=5,error='Original provider has no icon'",
        [],
    )?;
    drop(conn);
    db.resolve_metadata_failures(&id, "artwork", ArtworkKind::Icon, "gog")?;
    let jobs = db.jobs()?;
    assert_eq!(jobs[0].state, "cancelled");
    assert!(jobs[0].error.as_deref().is_some_and(
        |e| e.contains("Resolved by gog") && e.contains("Original provider has no icon")
    ));
    Ok(())
}
