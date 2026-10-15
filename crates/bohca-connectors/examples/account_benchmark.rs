//! Synthetic selected-export import benchmark; optional new fixture directory for native UI measurement.
use anyhow::{Context, Result, ensure};
use bohca_core::*;
use bohca_database::Database;
use std::{io::Write, sync::atomic::AtomicBool, time::Instant};
fn main() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let root = if let Some(path) = std::env::args_os().nth(1) {
        let root = std::path::PathBuf::from(path);
        ensure!(
            root.is_absolute() && !root.exists(),
            "Use a new absolute fixture directory"
        );
        std::fs::create_dir_all(&root)?;
        root
    } else {
        temporary.path().to_path_buf()
    };
    let export = root.join("synthetic-gog.json");
    let mut file = std::fs::File::create(&export)?;
    write!(file, "[")?;
    for i in 0..10_000 {
        if i > 0 {
            write!(file, ",")?;
        }
        write!(
            file,
            "{{\"product_id\":\"{}\",\"title\":\"Synthetic account game {}\"}}",
            100_000 + i,
            i
        )?;
    }
    write!(file, "]")?;
    drop(file);
    let start = Instant::now();
    let inventory =
        bohca_connectors::account_import::read(Source::Gog, &export, &AtomicBool::new(false))?;
    let parse = start.elapsed();
    let mut db = Database::open(&root.join("library.sqlite3"))?;
    let start = Instant::now();
    let run = db.begin_sync(Source::Gog, SnapshotScope::ImportedAccount)?;
    db.apply_imported_inventory(run, &inventory, "synthetic")?;
    let import = start.elapsed();
    let start = Instant::now();
    let run = db.begin_sync(Source::Gog, SnapshotScope::ImportedAccount)?;
    db.apply_imported_inventory(run, &inventory, "synthetic")?;
    let noop = start.elapsed();
    ensure!(
        db.sync_history()?[0].changed == 0,
        "No-op import produced changes"
    );
    let start = Instant::now();
    let games = db.library()?;
    let load = start.elapsed();
    let start = Instant::now();
    let suggestions = db.identity_candidates_for(&games, false)?;
    let identity = start.elapsed();
    ensure!(
        games.len() == 10_000
            && games
                .iter()
                .all(|g| !g.installed() && g.profiles.is_empty()),
        "Invalid account inventory"
    );
    db.save_settings(&Settings {
        offline: true,
        jobs_paused: true,
        ..Default::default()
    })?;
    println!(
        "Synthetic 10000 inventory: parse_ms={:.2} import_ms={:.2} noop_ms={:.2} load_ms={:.2} identity_ms={:.2} noop_updates=0 suggestions={} jobs={}",
        parse.as_secs_f64() * 1000.,
        import.as_secs_f64() * 1000.,
        noop.as_secs_f64() * 1000.,
        load.as_secs_f64() * 1000.,
        identity.as_secs_f64() * 1000.,
        suggestions.candidates.len(),
        db.jobs()?.len()
    );
    ensure!(db.jobs()?.is_empty(), "Import unexpectedly queued metadata");
    let _ = root.to_str().context("Fixture path")?;
    Ok(())
}
