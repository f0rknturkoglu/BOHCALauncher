//! Explicit live acceptance harness; the same connector/database paths as Sources.
//! Default to a new directory/copy. Explicit --apply-to-library delivers a verified
//! inventory to a selected library, first saving an online recovery backup.
use anyhow::{Context, Result, ensure};
use bohca_core::*;
use bohca_database::Database;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    ensure!(
        args.len() >= 2,
        "Usage: account_connection epic|gog ABSOLUTE_NEW_DATA_DIRECTORY [LEGENDARY_EXE] [saved]"
    );
    let root = PathBuf::from(&args[1]);
    ensure!(root.is_absolute(), "Use an absolute test directory");
    let connect = !args.iter().any(|s| s == "saved");
    let database = root.join("library.sqlite3");
    let delivery = args.iter().any(|s| s == "--apply-to-library");
    if delivery && database.exists() {
        std::fs::create_dir_all(root.join("backups"))?;
        let old = rusqlite::Connection::open_with_flags(
            &database,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?;
        old.backup(
            rusqlite::MAIN_DB,
            root.join("backups")
                .join(format!("before-account-041-{}.sqlite3", Uuid::new_v4())),
            None,
        )?;
    }
    let mut db = Database::open(&database)?;
    let source = if args[0] == "epic" {
        Source::Epic
    } else {
        ensure!(args[0] == "gog", "Unsupported source");
        Source::Gog
    };
    let progress: bohca_connectors::accounts::Progress =
        Arc::new(|p| println!("{:?}: {}", p.state, p.message));
    let cancel = Arc::new(AtomicBool::new(false));
    let run = db.begin_sync(source, SnapshotScope::Account)?;
    let result = if source == Source::Epic {
        let helper = PathBuf::from(args.get(2).context("Legendary path required")?);
        bohca_connectors::accounts::epic(&helper, connect, &cancel, &progress)
    } else {
        let verify = Arc::new(AtomicBool::new(false));
        if connect {
            let input = verify.clone();
            std::thread::spawn(move || {
                println!(
                    "Sign in in the GOG window, then press Enter HERE to verify and synchronize."
                );
                let mut line = String::new();
                if std::io::stdin().read_line(&mut line).is_ok() {
                    input.store(true, Ordering::Relaxed);
                }
            });
        }
        bohca_connectors::accounts::gog(root.join("auth/gog"), connect, verify, cancel, progress)
    };
    match result {
        Ok(inventory) => {
            db.apply_connected_inventory(run, &inventory)?;
            if delivery && source == Source::Epic {
                let mut settings = db.settings()?;
                settings.legendary_path = Some(PathBuf::from(
                    args.get(2).context("Legendary path required")?,
                ));
                db.save_settings(&settings)?;
            }
            let count = inventory.inventory.snapshot.games.len();
            println!(
                "VERIFIED: mode={:?}; observations={count}; pages={}; requested_inventory_complete={}; library_games={}",
                inventory.mode,
                inventory.pages,
                inventory.complete,
                db.library()?.len()
            );
        }
        Err(e) => {
            db.fail_sync(run, source, &format!("{e:#}"))?;
            return Err(e);
        }
    }
    Ok(())
}
