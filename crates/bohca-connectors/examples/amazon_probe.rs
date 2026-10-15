//! Opt-in real local Amazon observation. Default validates in an isolated DB;
//! --apply explicitly imports only Amazon observations into the user's library.
use anyhow::{Result, ensure};
use bohca_connectors::{Amazon, Connector};
use bohca_core::*;
use bohca_database::Database;
use bohca_platform_windows::{DataPaths, amazon_database_path};
use std::sync::atomic::AtomicBool;
fn main() -> Result<()> {
    let apply = std::env::args().any(|v| v == "--apply");
    let amazon = Amazon {
        database: amazon_database_path()?,
    };
    let cancel = AtomicBool::new(false);
    let local = amazon.discover(&cancel)?;
    let cached = amazon.cached_library(&cancel)?;
    let temp = tempfile::tempdir()?;
    let mut isolated = Database::open(&temp.path().join("validation.sqlite3"))?;
    for s in [&local, &cached] {
        let run = isolated.begin_sync(s.source, s.scope)?;
        isolated.apply_snapshot(run, s)?;
    }
    let run = isolated.begin_sync(cached.source, cached.scope)?;
    isolated.apply_snapshot(run, &cached)?;
    ensure!(
        isolated.sync_history()?[0].changed == 0,
        "Cached no-op import produced updates"
    );
    ensure!(
        isolated.library()?.iter().filter(|g| g.installed()).count() == local.games.len(),
        "Cached library inferred installations"
    );
    println!(
        "Amazon real observations: {} installed records (complete={}), {} validated cached entitlements (complete={}); repeated cached import updated=0",
        local.games.len(),
        local.complete,
        cached.games.len(),
        cached.complete
    );
    if apply {
        let paths = DataPaths::resolve(None)?;
        ensure!(
            paths.database.is_file(),
            "Existing BOHCA library not found; open BOHCA once before applying Amazon observations"
        );
        paths.create()?;
        let mut db = Database::open(&paths.database)?;
        let before = db.library()?;
        let backup = paths.backups.join(format!(
            "before-amazon-import-{}-{}.sqlite3",
            now(),
            Uuid::new_v4()
        ));
        db.backup(&backup)?;
        for s in [&local, &cached] {
            let run = db.begin_sync(s.source, s.scope)?;
            db.apply_snapshot(run, s)?;
        }
        let after = db.library()?;
        ensure!(
            before
                .iter()
                .all(|old| after.iter().any(|new| new.id == old.id)),
            "Existing canonical record missing after additive import"
        );
        println!(
            "Amazon observations saved: {} existing canonical games preserved, {} total; {} cached Amazon records. No Steam sync or automatic merges performed.",
            before.len(),
            after.len(),
            cached.games.len()
        );
        println!(
            "{} cross-store identity suggestions available for human review",
            db.identity_candidates(false)?.candidates.len()
        );
    }
    Ok(())
}
