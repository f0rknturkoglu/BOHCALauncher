use anyhow::{Result, anyhow};
use bohca_core::*;
use bohca_database::Database;

#[test]
fn field_rotation_prevents_cover_backlog_starving_information_and_hltb() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("library.db"))?;
    let first = db.add_manual("First", LaunchTarget::Steam { app_id: 10 })?;
    let second = db.add_manual("Second", LaunchTarget::Steam { app_id: 20 })?;
    db.enqueue_metadata_tasks(&[
        (first.clone(), "artwork".into(), ArtworkKind::Grid),
        (second, "artwork".into(), ArtworkKind::Grid),
        (first.clone(), "information".into(), ArtworkKind::Grid),
        (first, "hltb".into(), ArtworkKind::Grid),
    ])?;
    let hltb = db
        .claim_job_preferred(Some("hltb"))?
        .ok_or_else(|| anyhow!("No HLTB job"))?;
    assert_eq!(hltb.provider, "hltb");
    db.fail_job_permanently(&hltb, "No suitable match")?;
    let failed = db
        .jobs()?
        .into_iter()
        .find(|job| job.id == hltb.id)
        .ok_or_else(|| anyhow!("Missing history"))?;
    assert_eq!((failed.state.as_str(), failed.attempts), ("failed", 1));
    let info = db
        .claim_job_preferred(Some("information"))?
        .ok_or_else(|| anyhow!("No information job"))?;
    assert_eq!(info.provider, "information");
    let cover = db
        .claim_job_preferred(Some("grid"))?
        .ok_or_else(|| anyhow!("No cover job"))?;
    assert_eq!(cover.provider, "artwork");
    assert!(cover.id < info.id);
    Ok(())
}

#[test]
fn generated_fillers_remain_repairable_and_storefront_facts_are_visible() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.db");
    let mut db = Database::open(&path)?;
    let game = db.add_manual("Fixture", LaunchTarget::Steam { app_id: 620 })?;
    let connection = rusqlite::Connection::open(&path)?;
    connection.execute("INSERT INTO metadata_values VALUES(?1,'description','generated','Synthetic marketing filler',?2)", rusqlite::params![game,now()])?;
    connection.execute("INSERT INTO artwork_assets VALUES(?1,'grid','bohca_procedural',?2,?2,'procedural://cover',?3)", rusqlite::params![game,dir.path().join("placeholder.png").to_string_lossy(),now()])?;
    let missing = db.library()?.remove(0);
    assert!(missing.description.is_empty());
    assert!(missing.assets.is_empty());
    let placeholders = db.placeholder_metadata()?;
    assert!(placeholders[&game].contains("description"));
    assert!(placeholders[&game].contains("artwork.grid"));
    connection.execute(
        "INSERT INTO metadata_values VALUES(?1,'description','steam','Real store description',?2)",
        rusqlite::params![game, now()],
    )?;
    connection.execute(
        "INSERT INTO metadata_values VALUES(?1,'developers','steam','Actual studio',?2)",
        rusqlite::params![game, now()],
    )?;
    let fetched = db.library()?.remove(0);
    assert_eq!(fetched.description, "Real store description");
    assert_eq!(
        fetched.metadata.get("developers").map(String::as_str),
        Some("Actual studio")
    );
    assert!(!db.placeholder_metadata()?[&game].contains("description"));
    db.set_override(&game, "description", Some("My own review"))?;
    connection.execute(
        "INSERT INTO user_overrides VALUES(?1,'artwork.grid',?2,1)",
        rusqlite::params![game, dir.path().join("placeholder.png").to_string_lossy()],
    )?;
    let locked = db.library()?.remove(0);
    assert_eq!(locked.description, "My own review");
    assert!(locked.assets[0].locked);
    assert!(!db.placeholder_metadata()?.contains_key(&game));
    Ok(())
}

#[test]
fn replaced_credentials_retry_without_accepting_the_old_response() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("library.db"))?;
    let game = db.add_manual("Fixture", LaunchTarget::Steam { app_id: 620 })?;
    db.enqueue_metadata_tasks(&[(game, "artwork".into(), ArtworkKind::Grid)])?;
    let stale = db.claim_job()?.ok_or_else(|| anyhow!("No initial job"))?;
    db.requeue_stale_credential_job(&stale)?;
    assert!(!db.job_current(&stale)?);
    let pending = db.jobs()?.remove(0);
    assert_eq!((pending.state.as_str(), pending.attempts), ("pending", 0));
    let replacement = db.claim_job()?.ok_or_else(|| anyhow!("No retried job"))?;
    assert_eq!(replacement.id, stale.id);
    assert!(replacement.generation > stale.generation);
    db.fail_job_permanently(&stale, "Old credential rejected")?;
    assert!(db.job_current(&replacement)?);
    db.finish_job(&replacement, None)?;
    assert_eq!(db.jobs()?.remove(0).state, "completed");
    Ok(())
}

#[test]
fn older_settings_enable_care_without_changing_pause_or_offline_choices() -> Result<()> {
    let settings: Settings = serde_json::from_str(r#"{"jobs_paused":true,"offline":true}"#)?;
    assert!(settings.automatic_metadata && settings.automatic_hltb);
    assert!(settings.jobs_paused && settings.offline);
    Ok(())
}
