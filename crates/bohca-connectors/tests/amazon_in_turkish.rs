//! In a program of its own, since the language counts for all tests of one.
use anyhow::Result;
use bohca_connectors::{Amazon, Connector};
use bohca_core::i18n::{LanguageChoice, set_language};
use std::sync::atomic::AtomicBool;

#[test]
fn the_columns_are_not_translated() -> Result<()> {
    set_language(LanguageChoice::Turkish);
    let dir = tempfile::tempdir()?;
    let database = dir.path().join("amazon.sqlite");
    let conn = rusqlite::Connection::open(&database)?;
    conn.execute_batch(
        "CREATE TABLE DbSet(Id TEXT,ProductTitle TEXT,InstallDirectory TEXT,Installed INTEGER);",
    )?;
    conn.execute(
        "INSERT INTO DbSet VALUES('a','Example',?1,1)",
        [dir.path().to_string_lossy()],
    )?;
    let snapshot = Amazon { database }.discover(&AtomicBool::new(false))?;
    assert!(snapshot.complete && snapshot.games.len() == 1);
    Ok(())
}
