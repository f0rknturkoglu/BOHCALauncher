//! Explicit saved-session read against BOHCA's own GOG profile. Only an isolated
//! SQLite online-backup copy can receive observations; no session reset or login.
use anyhow::{Context, Result, ensure};
use bohca_core::*;
use bohca_database::Database;
use std::{
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool},
};
fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let profile = PathBuf::from(
        args.next()
            .context("Absolute BOHCA-owned GOG profile required")?,
    );
    let root = PathBuf::from(
        args.next()
            .context("Absolute online-backup copy directory required")?,
    );
    ensure!(
        profile.is_absolute() && root.is_absolute() && profile.is_dir(),
        "Explicit existing profile and isolated directory required"
    );
    let production = bohca_platform_windows::DataPaths::resolve(None)?;
    ensure!(
        root.canonicalize()? != production.root.canonicalize()?,
        "Production library is not a test destination"
    );
    ensure!(
        root.join("library.sqlite3").is_file(),
        "Create an online-backup copy first"
    );
    let mut db = Database::open(&root.join("library.sqlite3"))?;
    let before = db.library()?;
    let jobs = db.jobs()?.len();
    let run = db.begin_sync(Source::Gog, SnapshotScope::Account)?;
    let result = bohca_connectors::accounts::gog(
        profile,
        false,
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
        Arc::new(|p| println!("{:?}: {}", p.state, p.message)),
    );
    match result {
        Ok(inventory) => {
            for warning in &inventory.inventory.snapshot.warnings {
                println!("{warning}");
            }
            db.apply_connected_inventory(run, &inventory)?;
            let after = db.library()?;
            ensure!(
                before
                    .iter()
                    .all(|old| after.iter().any(|new| new.id == old.id)),
                "Existing canonical IDs changed"
            );
            ensure!(
                db.jobs()?.len() == jobs,
                "Account sync queued metadata jobs"
            );
            println!(
                "VERIFIED: observations={}; pages={}; copy_games={}; old_ids_retained=true; jobs_unchanged=true",
                inventory.inventory.snapshot.games.len(),
                inventory.pages,
                after.len()
            );
            std::fs::write(root.join("gog-coverage.json"),serde_json::json!({"observations":inventory.inventory.snapshot.games.len(),"pages":inventory.pages,"warnings":inventory.inventory.snapshot.warnings,"copy_games":after.len(),"old_ids_retained":true,"jobs_unchanged":true}).to_string())?;
        }
        Err(error) => {
            db.fail_sync(run, Source::Gog, &format!("{error:#}"))?;
            return Err(error);
        }
    }
    Ok(())
}
