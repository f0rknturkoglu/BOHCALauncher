//! Explicitly selected source is opened READ_ONLY and backed up before any mutation.
//! Usage: cargo run -p bohca-database --example offline_acceptance -- <source.db> <new directory>
use anyhow::{Context, Result, ensure};
use bohca_core::*;
use bohca_database::Database;
fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let source = std::path::PathBuf::from(args.next().context("Source database required")?);
    let root = std::path::PathBuf::from(args.next().context("New isolated directory required")?);
    ensure!(
        source.is_absolute() && root.is_absolute() && !root.exists(),
        "Use absolute paths and a new isolation directory"
    );
    std::fs::create_dir_all(&root)?;
    let connection =
        rusqlite::Connection::open_with_flags(&source, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    connection.busy_timeout(std::time::Duration::from_secs(5))?;
    connection.backup(rusqlite::MAIN_DB, root.join("library.sqlite3"), None)?;
    drop(connection);
    let started = std::time::Instant::now();
    let db = Database::open(&root.join("library.sqlite3"))?;
    let before = db.library()?;
    ensure!(
        before.len() >= 1000,
        "Acceptance requires a 1,000+ game source"
    );
    let amazon = before
        .iter()
        .flat_map(|g| &g.records)
        .filter(|r| r.source == Source::Amazon)
        .count();
    let cached = before
        .iter()
        .flat_map(|g| &g.records)
        .flat_map(|r| &r.observations)
        .filter(|o| o.origin == "cached")
        .count();
    let history = db.sync_history()?.len();
    let suggestions = db.identity_candidates(false)?.candidates.len();
    let jobs = db.jobs()?.len();
    let refs = db.artwork_references()?.len();
    let mut settings = db.settings()?;
    settings.offline = true;
    settings.jobs_paused = true;
    settings.sync_on_start = false;
    db.save_settings(&settings)?;
    let first = before.first().context("Game")?;
    db.set_override(&first.id, "title", Some("Isolated acceptance edit"))?;
    db.set_favorite(&first.id, true)?;
    let id = first.id.clone();
    let profiles: Vec<_> = first
        .profiles
        .iter()
        .map(|p| (&p.id, p.preferred))
        .collect();
    for preset in Preset::ALL {
        let _ = before.iter().filter(|g| preset.accepts(g)).count();
    }
    let _ = before
        .iter()
        .filter(|g| g.title.to_lowercase().contains("game"))
        .count();
    drop(db);
    let db = Database::open(&root.join("library.sqlite3"))?;
    let after = db.library()?;
    ensure!(
        before.len() == after.len() && db.jobs()?.len() == jobs,
        "Restart changed inventory or queue"
    );
    let edited = after.iter().find(|g| g.id == id).context("Edited game")?;
    ensure!(
        edited.title == "Isolated acceptance edit" && edited.favorite,
        "User edit did not persist"
    );
    ensure!(
        profiles
            == edited
                .profiles
                .iter()
                .map(|p| (&p.id, p.preferred))
                .collect::<Vec<_>>(),
        "Preferred profiles changed"
    );
    ensure!(db.settings()?.offline, "Offline setting did not persist");
    for (a, b) in before.iter().zip(&after) {
        ensure!(
            a.id == b.id
                && a.records
                    .iter()
                    .map(|r| &r.id)
                    .eq(b.records.iter().map(|r| &r.id)),
            "Identity changed"
        );
    }
    println!(
        "Offline copy: games={} amazon_records={amazon} cached_observations={cached} history={history} identity_suggestions={suggestions} jobs={jobs} artwork_references={refs} backend_ms={} restart_edits_and_profiles=PASS",
        after.len(),
        started.elapsed().as_millis()
    );
    println!(
        "Production source opened READ_ONLY; all validation changes confined to isolated directory."
    );
    Ok(())
}
