use anyhow::{Context, Result};
use bohca_core::{
    DiscoveredGame, LaunchTarget, Snapshot, SnapshotScope, Source,
    emulation::{Emulator, Platform},
};
use bohca_database::Database;
use std::path::{Path, PathBuf};

fn apply(db: &mut Database, files: &[&Path]) -> Result<()> {
    let run = db.begin_sync(Source::Emulated, SnapshotScope::Local)?;
    let games = (files.iter())
        .map(|file| {
            let name = file.file_stem().context("no name")?.to_string_lossy();
            Ok(DiscoveredGame {
                identities: [("platform".into(), Platform::Psp.key().into())].into(),
                source_id: format!("psp:{name}"),
                title: name.into_owned(),
                install_path: Some(file.to_path_buf()),
                executable: None,
                launch: Some(LaunchTarget::Emulated {
                    emulator: Emulator::Ppsspp,
                    program: r"C:\Emulators\PPSSPPWindows64.exe".into(),
                    core: None,
                    file: file.to_path_buf(),
                }),
                owned: false,
                subscription: false,
                imported_playtime_seconds: None,
            })
        })
        .collect::<Result<_>>()?;
    let snapshot = Snapshot {
        source: Source::Emulated,
        scope: SnapshotScope::Local,
        games,
        complete: true,
        warnings: vec![],
    };
    db.apply_snapshot_reviewed(run, &snapshot, true)
}

#[test]
fn games_whose_files_are_gone_stay_only_if_they_were_played() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let files: Vec<PathBuf> = ["One.iso", "Two.iso", "Three.iso"]
        .iter()
        .map(|name| temp.path().join(name))
        .collect();
    for file in &files {
        std::fs::write(file, "x")?;
    }
    let mut db = Database::open(&temp.path().join("library.sqlite3"))?;
    apply(&mut db, &[&files[0], &files[1], &files[2]])?;
    let games = db.library()?;
    assert_eq!(games.len(), 3);
    assert!(
        games
            .iter()
            .all(|g| g.installed() && g.has_launch_profile())
    );
    // The emulator does not say what it plays, and the files are where they should be.
    let locations = db.game_locations()?;
    assert!(locations.folders.is_empty() && locations.executables.is_empty());
    assert!(
        db.installation_findings(&db.source_states()?, std::path::Path::exists)?
            .is_empty()
    );

    let one = games.iter().find(|g| g.title == "One").context("no game")?;
    let session = db.start_session(&one.id, None, true)?;
    db.end_session(&session, Some(60), 0)?;
    apply(&mut db, &[&files[2]])?;
    let titles = |db: &Database| -> Result<Vec<(String, bool)>> {
        let games = db.library()?.into_iter();
        Ok(games.map(|g| (g.title.clone(), g.installed())).collect())
    };
    assert_eq!(
        titles(&db)?,
        [("One".into(), false), ("Three".into(), true)]
    );
    // A backup with console games can be restored.
    let backup = temp.path().join("backup.sqlite3");
    db.backup(&backup)?;
    db.restore(&backup, &temp.path().join("recovery.sqlite3"))?;
    assert_eq!(db.library()?.len(), 2);
    // Back again, it is the same game with its playtime.
    apply(&mut db, &[&files[0], &files[1], &files[2]])?;
    let games = db.library()?;
    let back = games.iter().find(|g| g.id == one.id).context("lost")?;
    assert!(games.len() == 3 && back.installed() && back.observed_seconds == 60);
    Ok(())
}
