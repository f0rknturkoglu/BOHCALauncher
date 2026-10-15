//! Isolated 2k/10k source-diff and cross-store candidate measurements.
use anyhow::{Result, ensure};
use bohca_core::*;
use bohca_database::Database;
use std::time::Instant;
fn apply(db: &mut Database, s: &Snapshot) -> Result<()> {
    let run = db.begin_sync(s.source, s.scope)?;
    db.apply_snapshot(run, s)
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let export = args
        .iter()
        .position(|v| v == "--export-dir")
        .and_then(|i| args.get(i + 1))
        .map(std::path::PathBuf::from);
    for count in [2000usize, 10000] {
        let temp = tempfile::tempdir()?;
        let mut db = Database::open(&temp.path().join("benchmark.sqlite3"))?;
        let mut snapshots: Vec<_> = [Source::Steam, Source::Gog]
            .into_iter()
            .map(|source| Snapshot {
                source,
                scope: SnapshotScope::Local,
                complete: true,
                warnings: vec![],
                games: (0..count / 2)
                    .map(|i| DiscoveredGame {
                        identities: Default::default(),
                        source_id: format!("product-{i}"),
                        title: format!("Benchmark title {i:05}"),
                        install_path: Some(temp.path().to_path_buf()),
                        executable: None,
                        launch: None,
                        owned: false,
                        subscription: false,
                        imported_playtime_seconds: None,
                    })
                    .collect(),
            })
            .collect();
        let start = Instant::now();
        for s in &snapshots {
            apply(&mut db, s)?;
        }
        let import_ms = start.elapsed().as_secs_f64() * 1000.;
        let start = Instant::now();
        for s in &snapshots {
            apply(&mut db, s)?;
            ensure!(db.sync_history()?[0].changed == 0, "No-op produced updates");
        }
        let noop_ms = start.elapsed().as_secs_f64() * 1000.;
        let start = Instant::now();
        let games = db.library()?;
        let library_ms = start.elapsed().as_secs_f64() * 1000.;
        let start = Instant::now();
        let report = db.identity_candidates_for(&games, false)?;
        let candidates_ms = start.elapsed().as_secs_f64() * 1000.;
        ensure!(
            report.candidates.len() == count / 2 && report.comparisons == count / 2,
            "Unexpected pair scaling"
        );
        let changed = count / 100;
        for g in snapshots[0].games.iter_mut().take(changed) {
            g.title.push_str(" renamed");
        }
        let start = Instant::now();
        apply(&mut db, &snapshots[0])?;
        let update_ms = start.elapsed().as_secs_f64() * 1000.;
        ensure!(
            db.sync_history()?[0].changed == changed as i64,
            "Incorrect update count"
        );
        if let Some(root) = &export {
            let dest = root.join(count.to_string());
            std::fs::create_dir_all(&dest)?;
            db.backup(&dest.join("library.sqlite3"))?;
        }
        println!(
            "{}",
            serde_json::json!({"catalog_records":count,"canonical_games":games.len(),"import_ms":import_ms,"noop_rescan_ms":noop_ms,"noop_updated":0,"library_ms":library_ms,"candidate_ms":candidates_ms,"candidates":report.candidates.len(),"comparisons":report.comparisons,"truncated":report.truncated,"changed_records":changed,"update_rescan_ms":update_ms,"profile":if cfg!(debug_assertions){"debug"}else{"release"}})
        );
    }
    Ok(())
}
