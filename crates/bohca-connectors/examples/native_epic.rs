//! Native Epic acceptance only: explicit app-owned isolated session and library.
use anyhow::{Context, Result, ensure};
use std::{
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool},
};
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let root = PathBuf::from(
        args.first()
            .context("Absolute new test directory required")?,
    );
    ensure!(root.is_absolute(), "Absolute isolated directory required");
    if let Some(index) = args.iter().position(|a| a == "--promote-session") {
        #[cfg(windows)]
        {
            use bohca_platform_windows::{DataPaths, epic_auth};
            let destination = PathBuf::from(
                args.get(index + 1)
                    .context("Destination BOHCA Epic profile required")?,
            );
            ensure!(
                destination == DataPaths::resolve(None)?.root.join("auth/epic"),
                "Only the BOHCA production Epic profile is a session destination"
            );
            let evidence: serde_json::Value =
                serde_json::from_slice(&std::fs::read(root.join("result.json"))?)?;
            ensure!(
                evidence["native"] == true
                    && evidence["complete_requested_query"] == true
                    && evidence["verified_identity_kind"] == "provider_id",
                "Native acceptance must succeed before session promotion"
            );
            ensure!(
                !destination.exists() && epic_auth::refresh(&destination)?.is_none(),
                "Existing user authentication must never be replaced"
            );
            let source = root.join("auth/epic");
            let refresh =
                epic_auth::refresh(&source)?.context("No BOHCA-owned Epic session to promote")?;
            std::fs::create_dir_all(destination.parent().context("Destination parent missing")?)?;
            std::fs::rename(&source, &destination)
                .context("Move only the BOHCA-owned Epic profile")?;
            if let Err(error) = epic_auth::save_refresh(&destination, &refresh) {
                let _ = std::fs::rename(&destination, &source);
                return Err(error);
            }
            epic_auth::clear_refresh(&source)?;
            println!(
                "Verified BOHCA-owned Epic session moved to the normal application profile; existing authentication was not replaced. The library database was not opened."
            );
            return Ok(());
        }
        #[cfg(not(windows))]
        anyhow::bail!("Windows required for protected session promotion");
    }
    let interactive = !args.iter().any(|a| a == "saved");
    println!(
        "Epic sign-in: verification starts automatically. No console input or copied authorization code is needed. Close the provider window to cancel."
    );
    let progress_root = root.clone();
    let result = bohca_connectors::epic::connect(
        root.join("auth/epic"),
        interactive,
        Arc::new(AtomicBool::new(false)),
        Arc::new(move |p| {
            println!("{:?}: {}", p.state, p.message);
            let _ = std::fs::write(
                progress_root.join("progress.json"),
                serde_json::json!({"state":format!("{:?}",p.state),"message":p.message})
                    .to_string(),
            );
        }),
    );
    std::fs::create_dir_all(&root)?;
    match result {
        Ok(inventory) => {
            // Developer acceptance artifact: owned observations only, never codes/tokens.
            std::fs::write(
                root.join("native-owned-observations.json"),
                serde_json::to_vec_pretty(&inventory.inventory.snapshot.games)?,
            )?;
            if let Some(index) = args.iter().position(|a| a == "--library-copy") {
                let copy = PathBuf::from(
                    args.get(index + 1)
                        .context("Isolated online-backup copy required")?,
                );
                let production = bohca_platform_windows::DataPaths::resolve(None)?;
                ensure!(
                    copy.is_absolute()
                        && copy.join("library.sqlite3").is_file()
                        && copy.canonicalize()? != production.root.canonicalize()?,
                    "Only an isolated existing online-backup copy is allowed"
                );
                let mut db = bohca_database::Database::open(&copy.join("library.sqlite3"))?;
                let old = db.library()?;
                let jobs = db.jobs()?.len();
                let protected = protected_rows(&copy)?;
                let run =
                    db.begin_sync(bohca_core::Source::Epic, bohca_core::SnapshotScope::Account)?;
                db.apply_connected_inventory(run, &inventory)?;
                let new = db.library()?;
                ensure!(
                    old.iter().all(|g| new.iter().any(|n| n.id == g.id)),
                    "Existing canonical IDs changed"
                );
                ensure!(
                    jobs == db.jobs()?.len() && protected == protected_rows(&copy)?,
                    "User data, historical helper observations or metadata jobs changed"
                );
                println!(
                    "Isolated import PASS: games={}; canonical IDs, profiles, edits, metadata, jobs and helper evidence retained",
                    new.len()
                );
            }
            std::fs::write(root.join("result.json"),serde_json::json!({"native":true,"verified_identity_kind":inventory.identity_kind,"observations":inventory.inventory.snapshot.games.len(),"pages":inventory.pages,"complete_requested_query":inventory.complete}).to_string())?;
            println!(
                "Native Epic verified {} records over {} pages",
                inventory.inventory.snapshot.games.len(),
                inventory.pages
            );
        }
        Err(e) => {
            std::fs::write(
                root.join("result.json"),
                serde_json::json!({"native":true,"success":false,"error":format!("{e:#}")})
                    .to_string(),
            )?;
            return Err(e);
        }
    }
    Ok(())
}
fn protected_rows(root: &std::path::Path) -> Result<Vec<Vec<Vec<rusqlite::types::Value>>>> {
    let conn = rusqlite::Connection::open_with_flags(
        root.join("library.sqlite3"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    let tables = [
        "launch_profiles",
        "user_overrides",
        "tags",
        "game_tags",
        "identity_overrides",
        "identity_decisions",
        "external_ids",
        "artwork_assets",
        "metadata_values",
        "play_sessions",
        "jobs",
    ];
    let mut result = vec![];
    for table in tables {
        let mut query = conn.prepare(&format!("SELECT * FROM {table} ORDER BY rowid"))?;
        let count = query.column_count();
        let rows = query
            .query_map([], |r| {
                (0..count)
                    .map(|i| r.get(i))
                    .collect::<rusqlite::Result<Vec<rusqlite::types::Value>>>()
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        result.push(rows);
    }
    let mut query = conn
        .prepare("SELECT * FROM entitlement_observations WHERE origin='helper' ORDER BY rowid")?;
    let count = query.column_count();
    result.push(
        query
            .query_map([], |r| {
                (0..count)
                    .map(|i| r.get(i))
                    .collect::<rusqlite::Result<Vec<rusqlite::types::Value>>>()
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?,
    );
    Ok(result)
}
