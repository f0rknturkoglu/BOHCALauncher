use anyhow::Result;
use bohca_connectors::{Amazon, Connector};
use bohca_core::*;
use std::{
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};
fn setup(path: &Path) -> Result<rusqlite::Connection> {
    let conn = rusqlite::Connection::open(path)?;
    conn.execute_batch("CREATE TABLE DbSet(Id TEXT,ProductTitle TEXT,InstallDirectory TEXT,Installed INTEGER,ExtraFutureColumn TEXT);")?;
    Ok(conn)
}
fn insert(conn: &rusqlite::Connection, id: &str, path: &Path, installed: i64) -> Result<()> {
    conn.execute(
        "INSERT INTO DbSet(Id,ProductTitle,InstallDirectory,Installed) VALUES(?1,?2,?3,?4)",
        rusqlite::params![
            id,
            format!("Fixture {id}"),
            path.to_string_lossy(),
            installed
        ],
    )?;
    Ok(())
}
fn sidecar(path: &Path, suffix: &str) -> PathBuf {
    let mut p = path.as_os_str().to_os_string();
    p.push(suffix);
    p.into()
}

#[test]
fn empty_and_multiple_installed_records_have_stable_ids_without_ownership() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("amazon.sqlite");
    let conn = setup(&path)?;
    let reader = Amazon { database: path };
    let cancel = AtomicBool::new(false);
    let empty = reader.discover(&cancel)?;
    assert!(empty.complete && empty.games.is_empty());
    insert(&conn, "product-a", dir.path(), 1)?;
    insert(&conn, "product-b", dir.path(), 1)?;
    insert(&conn, "not-installed", dir.path(), 0)?;
    let s = reader.discover(&cancel)?;
    assert!(s.complete);
    assert_eq!(s.source, Source::Amazon);
    assert_eq!(s.games.len(), 2);
    assert_eq!(s.games[0].source_id, "product-a");
    assert_eq!(s.games[1].source_id, "product-b");
    assert!(s.games.iter().all(|g| !g.owned
        && !g.subscription
        && matches!(&g.launch, Some(LaunchTarget::Amazon { product_id }) if *product_id == g.source_id)
        && g.executable.is_none()
        && g.install_path.is_some()));
    Ok(())
}

#[test]
fn duplicate_bad_and_unavailable_records_make_scan_partial_without_arbitrary_winner() -> Result<()>
{
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("amazon.sqlite");
    let conn = setup(&path)?;
    insert(&conn, "duplicate", dir.path(), 1)?;
    insert(&conn, "duplicate", dir.path(), 1)?;
    insert(&conn, "missing", &dir.path().join("unavailable"), 1)?;
    insert(&conn, "valid", dir.path(), 1)?;
    insert(&conn, "bad/id", dir.path(), 1)?;
    insert(&conn, "bad-state", dir.path(), 3)?;
    let s = Amazon { database: path }.discover(&AtomicBool::new(false))?;
    assert!(!s.complete);
    assert!(!s.warnings.is_empty());
    assert_eq!(s.games.len(), 1);
    assert_eq!(s.games[0].source_id, "valid");
    Ok(())
}

#[test]
fn missing_inaccessible_invalid_schema_and_cancellation_are_distinct() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("missing.sqlite");
    let cancel = AtomicBool::new(false);
    let reader = Amazon {
        database: path.clone(),
    };
    let error = reader.discover(&cancel).err();
    assert!(error.is_some_and(|e| e.is::<bohca_connectors::StoreAbsent>()));
    assert!(!path.exists());
    assert!(reader.discover(&AtomicBool::new(true)).is_err());
    std::fs::create_dir(&path)?;
    assert!(reader.discover(&cancel).is_err());
    std::fs::remove_dir(&path)?;
    std::fs::write(&path, b"invalid sqlite fixture")?;
    assert!(reader.discover(&cancel).is_err());
    std::fs::remove_file(&path)?;
    let conn = rusqlite::Connection::open(&path)?;
    conn.execute_batch("CREATE TABLE DbSet(Id TEXT,ProductTitle TEXT)")?;
    assert!(reader.discover(&cancel).is_err());
    Ok(())
}

#[test]
fn live_wal_and_readonly_main_file_are_never_modified() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("amazon.sqlite");
    let conn = setup(&path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    insert(&conn, "in-wal", dir.path(), 1)?;
    let paths = [path.clone(), sidecar(&path, "-wal"), sidecar(&path, "-shm")];
    let before: Vec<_> = paths
        .iter()
        .map(std::fs::read)
        .collect::<std::io::Result<_>>()?;
    let reader = Amazon {
        database: path.clone(),
    };
    let s = reader.discover(&AtomicBool::new(false))?;
    assert!(s.complete);
    assert_eq!(s.games[0].source_id, "in-wal");
    let after: Vec<_> = paths
        .iter()
        .map(std::fs::read)
        .collect::<std::io::Result<_>>()?;
    assert_eq!(before, after);
    drop(conn);
    let original = std::fs::metadata(&path)?.permissions();
    let mut readonly = original.clone();
    readonly.set_readonly(true);
    std::fs::set_permissions(&path, readonly)?;
    let result = reader.discover(&AtomicBool::new(false));
    std::fs::set_permissions(&path, original)?;
    assert!(result?.complete);
    assert!(!sidecar(&path, "-shm").exists());
    assert!(!sidecar(&path, "-wal").exists());
    Ok(())
}

#[test]
fn incomplete_amazon_snapshot_preserves_previous_installations() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let source = dir.path().join("amazon.sqlite");
    let conn = setup(&source)?;
    insert(&conn, "fixture", dir.path(), 1)?;
    let reader = Amazon { database: source };
    let cancel = AtomicBool::new(false);
    let mut db = bohca_database::Database::open(&dir.path().join("library.db"))?;
    let run = db.begin_sync(Source::Amazon, SnapshotScope::Local)?;
    db.apply_snapshot(run, &reader.discover(&cancel)?)?;
    conn.execute(
        "UPDATE DbSet SET InstallDirectory=?1",
        [dir.path().join("unavailable").to_string_lossy()],
    )?;
    let s = reader.discover(&cancel)?;
    assert!(!s.complete);
    let run = db.begin_sync(s.source, s.scope)?;
    db.apply_snapshot(run, &s)?;
    assert!(db.library()?[0].installed());
    Ok(())
}
