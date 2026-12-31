//! Synthetic, isolated storage/query benchmark. Never seeds the user's production library.
use anyhow::Result;
use bohca_core::{search::Search, *};
use bohca_database::{Database, health};
use std::{path::PathBuf, time::Instant};
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let export = args
        .iter()
        .position(|a| a == "--export-dir")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from);
    for count in [0, 100, 2000, 10000] {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("library.sqlite3");
        let start = Instant::now();
        let mut db = Database::open(&path)?;
        let init_ms = start.elapsed().as_secs_f64() * 1000.;
        let snapshot = Snapshot {
            source: Source::Steam,
            scope: SnapshotScope::Local,
            complete: true,
            warnings: vec![],
            games: (0..count)
                .map(|i| DiscoveredGame {
                    identities: Default::default(),
                    source_id: (1_000_000 + i).to_string(),
                    title: format!("Benchmark game {i:05}"),
                    install_path: Some(temp.path().into()),
                    executable: None,
                    launch: Some(LaunchTarget::Steam {
                        app_id: 1_000_000 + i,
                    }),
                    owned: false,
                    subscription: false,
                    imported_playtime_seconds: None,
                })
                .collect(),
        };
        let start = Instant::now();
        let run = db.begin_sync(Source::Steam, SnapshotScope::Local)?;
        db.apply_snapshot(run, &snapshot)?;
        let import_ms = start.elapsed().as_secs_f64() * 1000.;
        let start = Instant::now();
        let library = db.library()?;
        let load_ms = start.elapsed().as_secs_f64() * 1000.;
        let search: Vec<_> = library.iter().map(Game::search_key).collect();
        let start = Instant::now();
        let mut hits = 0;
        for _ in 0..100 {
            let keys = std::hint::black_box(&search);
            let wanted = Search::new(std::hint::black_box("game 00"), keys.iter());
            hits += keys.iter().filter(|key| wanted.accepts(key)).count();
        }
        std::hint::black_box(hits);
        let search_ms = start.elapsed().as_secs_f64() * 1000. / 100.;
        // The slowest case: nothing fits, so every title is compared letter by letter.
        let start = Instant::now();
        for _ in 0..10 {
            let keys = std::hint::black_box(&search);
            let wanted = Search::new(std::hint::black_box("benhcmrak game"), keys.iter());
            hits += keys.iter().filter(|key| wanted.accepts(key)).count();
        }
        std::hint::black_box(hits);
        let mistyped_search_ms = start.elapsed().as_secs_f64() * 1000. / 10.;
        let start = Instant::now();
        let findings = health(&library, &db.source_states()?, &db.jobs()?);
        let health_ms = start.elapsed().as_secs_f64() * 1000.;
        let start = Instant::now();
        db.backup(&temp.path().join("backup.sqlite3"))?;
        let backup_ms = start.elapsed().as_secs_f64() * 1000.;
        println!(
            "{}",
            serde_json::json!({"games":count,"init_ms":init_ms,"import_ms":import_ms,"load_ms":load_ms,"cached_search_ms":search_ms,"mistyped_search_ms":mistyped_search_ms,"health_ms":health_ms,"findings":findings.len(),"backup_ms":backup_ms,"profile":if cfg!(debug_assertions){"debug"}else{"release"}})
        );
        if let Some(root) = &export {
            let dest = root.join(count.to_string());
            std::fs::create_dir_all(&dest)?;
            let file = dest.join("library.sqlite3");
            if !file.exists() {
                db.backup(&file)?;
            }
            // Otherwise BOHCA looks for covers of these games while it is being measured.
            Database::open(&file)?.save_settings(&Settings {
                offline: true,
                setup_complete: true,
                ..Default::default()
            })?;
        }
    }
    Ok(())
}
