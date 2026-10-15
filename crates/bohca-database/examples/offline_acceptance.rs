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
    // A copied database must not repair thumbnails in the production artwork directory.
    // Copy only selected bounded assets and remap references inside the isolated DB.
    let replica = rusqlite::Connection::open(root.join("library.sqlite3"))?;
    let assets = {
        let mut q = replica.prepare("SELECT game_id,kind,path,thumbnail FROM artwork_assets")?;
        q.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?
    };
    let cache = root.join("artwork");
    std::fs::create_dir_all(&cache)?;
    for (game, kind, original, thumbnail) in assets {
        Uuid::parse_str(&game)?;
        ArtworkKind::parse(&kind)?;
        let key = format!("{game}-{kind}-{}", Uuid::new_v4());
        let new_original = cache.join(format!("{key}.original"));
        let new_thumbnail = cache.join(format!("{key}.png"));
        for (old, new, limit) in [
            (original, &new_original, 20 * 1024 * 1024),
            (thumbnail, &new_thumbnail, 4 * 1024 * 1024),
        ] {
            if let Ok(metadata) = std::fs::metadata(&old)
                && metadata.is_file()
                && metadata.len() <= limit
            {
                std::fs::copy(old, new)?;
            }
        }
        replica.execute(
            "UPDATE artwork_assets SET path=?3,thumbnail=?4 WHERE game_id=?1 AND kind=?2",
            rusqlite::params![
                game,
                kind,
                new_original.to_string_lossy(),
                new_thumbnail.to_string_lossy()
            ],
        )?;
    }
    drop(replica);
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
        ensure!(
            a.profiles
                .iter()
                .map(|p| (&p.id, p.preferred))
                .eq(b.profiles.iter().map(|p| (&p.id, p.preferred))),
            "Launch profile preferences changed"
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
