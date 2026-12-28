//! Read-only observation of the documented Amazon installed-game store.
//! Never open the external database with SQLite: read-only WAL connections can
//! still create/change shared-memory sidecars. Read stable bytes through read-only
//! file handles, then query a private temporary replica with SQLITE_OPEN_READ_ONLY.
use super::*;
use bohca_core::t;
use rusqlite::{Connection, OpenFlags};
use std::{collections::HashMap, fs, time::Duration};

pub struct Amazon {
    pub database: PathBuf,
}
const MAX_BYTES: u64 = 64 * 1024 * 1024;
const MAX_ROWS: usize = 10_000;
fn bytes(path: &Path, cancel: &AtomicBool) -> Result<Vec<u8>> {
    check_cancel(cancel)?;
    let metadata = fs::symlink_metadata(path)?;
    ensure!(
        metadata.is_file() && !metadata.file_type().is_symlink() && metadata.len() <= MAX_BYTES,
        t!("connectors.amazon_database_sidecar_is_not_a")
    );
    let mut file = fs::File::open(path)?;
    let mut result = Vec::new();
    let mut block = [0u8; 65536];
    loop {
        check_cancel(cancel)?;
        let n = file.read(&mut block)?;
        if n == 0 {
            break;
        }
        ensure!(
            result.len() + n <= MAX_BYTES as usize,
            t!("connectors.amazon_database_grew_beyond_64_mib")
        );
        result.extend_from_slice(&block[..n]);
    }
    Ok(result)
}
fn optional_bytes(path: &Path, cancel: &AtomicBool) -> Result<Option<Vec<u8>>> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(Some(bytes(path, cancel)?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
fn sidecar(path: &Path, suffix: &str) -> PathBuf {
    let mut value = path.as_os_str().to_os_string();
    value.push(suffix);
    PathBuf::from(value)
}
impl Connector for Amazon {
    fn source(&self) -> Source {
        Source::Amazon
    }
    fn capabilities(&self) -> Capabilities {
        capabilities(self.source())
    }
    fn discover(&self, cancel: &AtomicBool) -> Result<Snapshot> {
        check_cancel(cancel)?;
        let mut snapshot = Snapshot {
            source: Source::Amazon,
            scope: SnapshotScope::Local,
            games: vec![],
            complete: true,
            warnings: vec![],
        };
        match fs::symlink_metadata(&self.database) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                snapshot.complete = false;
                snapshot
                    .warnings
                    .push(t!("connectors.amazon_installation_database_is_absent").into());
                return Ok(snapshot);
            }
            Err(e) => {
                return Err(e).context(t!("connectors.cannot_access_amazon_installation"));
            }
            Ok(_) => {}
        }
        let replica = open_replica(&self.database, cancel)?;
        let conn = &replica.conn;
        let definition: Option<String> = conn
            .query_row(
                "SELECT sql FROM sqlite_schema WHERE type='table' AND name='DbSet'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        ensure!(
            definition.is_some_and(|sql| sql
                .trim_start()
                .to_ascii_uppercase()
                .starts_with("CREATE TABLE")),
            t!("connectors.unsupported_amazon_schema_dbset_must")
        );
        let mut info = conn.prepare("PRAGMA table_info('DbSet')")?;
        let columns = info
            .query_map([], |r| r.get::<_, String>(1))?
            .collect::<rusqlite::Result<HashSet<_>>>()?;
        ensure!(
            [
                "Id",
                "ProductTitle",
                "InstallDirectory",
                t!("common.installed")
            ]
            .iter()
            .all(|c| columns.iter().any(|v| v.eq_ignore_ascii_case(c))),
            t!("connectors.unsupported_amazon_schema_required")
        );
        let mut q = conn
            .prepare("SELECT Id,ProductTitle,InstallDirectory,Installed FROM DbSet LIMIT 10001")?;
        let mut rows = q.query([])?;
        let mut games = HashMap::new();
        let mut duplicates = HashSet::new();
        let mut count = 0;
        while let Some(row) = rows.next()? {
            check_cancel(cancel)?;
            count += 1;
            if count > MAX_ROWS {
                snapshot.complete = false;
                snapshot
                    .warnings
                    .push(t!("connectors.amazon_row_limit_exceeded_scan_is").into());
                break;
            }
            let read = || -> Result<Option<DiscoveredGame>> {
                let installed: i64 = row.get(3)?;
                ensure!(
                    matches!(installed, 0 | 1),
                    t!("connectors.invalid_amazon_installed_flag")
                );
                if installed == 0 {
                    return Ok(None);
                }
                let id: String = row.get(0)?;
                let title: String = row.get(1)?;
                let directory: String = row.get(2)?;
                ensure!(
                    !id.is_empty()
                        && id.len() <= 512
                        && id
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || "-_.:".contains(c)),
                    t!("connectors.invalid_amazon_product_id")
                );
                ensure!(
                    !title.trim().is_empty()
                        && title.len() <= 2048
                        && !title.chars().any(char::is_control),
                    t!("connectors.invalid_amazon_product_title")
                );
                let path = PathBuf::from(directory);
                ensure!(
                    path.is_absolute() && path.as_os_str().len() <= 32768,
                    t!("connectors.invalid_amazon_installation_path")
                );
                ensure!(
                    path.is_dir(),
                    t!("connectors.amazon_installation_directory_missing", id = id)
                );
                Ok(Some(DiscoveredGame {
                    identities: Default::default(),
                    source_id: id,
                    title,
                    install_path: Some(path),
                    executable: None,
                    launch: None,
                    owned: false,
                    subscription: false,
                    imported_playtime_seconds: None,
                }))
            };
            match read() {
                Ok(Some(game)) => {
                    if games.insert(game.source_id.clone(), game.clone()).is_some() {
                        duplicates.insert(game.source_id);
                        snapshot.complete = false;
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    snapshot.complete = false;
                    if snapshot.warnings.len() < 50 {
                        snapshot.warnings.push(e.to_string());
                    }
                }
            }
        }
        if !duplicates.is_empty() {
            snapshot
                .warnings
                .push(t!("connectors.duplicate_amazon_ids_excluded_scan_is").into());
        }
        snapshot.games = games
            .into_iter()
            .filter(|(id, _)| !duplicates.contains(id))
            .map(|(_, game)| game)
            .collect();
        snapshot.games.sort_by(|a, b| a.source_id.cmp(&b.source_id));
        check_cancel(cancel)?;
        Ok(snapshot)
    }
}
use rusqlite::OptionalExtension;

struct Replica {
    conn: Connection,
    _copy: tempfile::TempDir,
}
fn open_replica(database: &Path, cancel: &AtomicBool) -> Result<Replica> {
    let wal = sidecar(database, "-wal");
    let journal = sidecar(database, "-journal");
    let copy = tempfile::tempdir()?;
    let replica = copy.path().join("install.sqlite");
    let mut stable = false;
    for _ in 0..3 {
        check_cancel(cancel)?;
        ensure!(
            optional_bytes(&journal, cancel)?.is_none_or(|b| b.is_empty()),
            t!("connectors.amazon_database_has_an_active_rollback")
        );
        let main =
            bytes(database, cancel).context(t!("connectors.read_amazon_database_without_write"))?;
        let log = optional_bytes(&wal, cancel)?;
        if main != bytes(database, cancel)? || log != optional_bytes(&wal, cancel)? {
            continue;
        }
        ensure!(
            optional_bytes(&journal, cancel)?.is_none_or(|b| b.is_empty()),
            t!("connectors.amazon_database_changed_during")
        );
        fs::write(&replica, main)?;
        if let Some(log) = log {
            fs::write(sidecar(&replica, "-wal"), log)?;
        }
        stable = true;
        break;
    }
    ensure!(
        stable,
        t!("connectors.amazon_database_is_changing_retry_when")
    );
    // Recover/initialize only our private replica so WAL data is visible without
    // ever writing the external DB, WAL, SHM or rollback journal.
    {
        let clone = Connection::open(&replica)?;
        clone.busy_timeout(Duration::from_millis(250))?;
        clone.pragma_update(None, "trusted_schema", false)?;
        let check: String = clone.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
        ensure!(
            check == "ok",
            t!("connectors.amazon_database_integrity_check_failed")
        );
    }
    let conn = Connection::open_with_flags(
        &replica,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    conn.busy_timeout(Duration::from_millis(250))?;
    conn.pragma_update(None, "trusted_schema", false)?;
    Ok(Replica { conn, _copy: copy })
}
mod account;
