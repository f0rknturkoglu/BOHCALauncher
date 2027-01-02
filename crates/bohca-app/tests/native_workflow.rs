use anyhow::{Context, Result};
use bohca_core::*;
use bohca_database::Database;
#[test]
fn manual_game_reopens_and_launches_explicit_system_test_process() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.db");
    let mut db = Database::open(&path)?;
    let cmd = std::path::PathBuf::from(std::env::var_os("SystemRoot").context("Windows required")?)
        .join("System32/where.exe");
    let target = LaunchTarget::Executable {
        path: cmd,
        args: vec!["/q".into(), "cmd.exe".into()],
        working_dir: None,
        env: vec![],
    };
    let id = db.add_manual("BOHCA isolated process test", target)?;
    drop(db);
    let db = Database::open(&path)?;
    let game = db
        .library()?
        .into_iter()
        .find(|g| g.id == id)
        .context("Persisted game missing")?;
    assert!(game.installed());
    let profile = game.profiles.first().context("Missing launch profile")?;
    let session = db.start_session(&game.id, Some(&profile.id), true)?;
    let mut process = bohca_platform_windows::launch(&profile.target, &[])?
        .context("Direct process was not returned")?;
    assert!(process.wait()?.success());
    db.end_session(&session, Some(0), 0)?;
    assert!(db.library()?[0].last_played.is_some());
    Ok(())
}
