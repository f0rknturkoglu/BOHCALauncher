//! Opt-in live provider check. Uses BOHCA's vault and an isolated temporary library.
//! Store credentials through stdin, never as command-line arguments or source literals.
use anyhow::{Context, Result, ensure};
use bohca_core::*;
use bohca_database::Database;
use bohca_metadata::Providers;
use bohca_platform_windows as platform;
use std::io::Read;

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let mode = args.next();
    if mode.as_deref() == Some("store") {
        let slot = args
            .next()
            .context("Usage: provider_probe store <slot>, credential on stdin")?;
        let mut value = String::new();
        std::io::stdin().take(4097).read_to_string(&mut value)?;
        ensure!(value.len() <= 4096, "Credential is too long");
        println!("{slot}: received stdin; saving to protected storage");
        platform::save_secret(&slot, value.trim())?;
        println!("{slot}: saved; checking read-back");
        ensure!(
            platform::read_secret(&slot)?.as_deref() == Some(value.trim()),
            "Vault read-back failed"
        );
        println!("{slot}: saved and read back from Windows Credential Manager");
        return Ok(());
    }
    let client = Providers::new()?;
    if mode.as_deref() == Some("steam") {
        let id = args
            .next()
            .context("Usage: provider_probe steam <SteamID64> [--apply]")?;
        let key =
            platform::read_secret("steam_key")?.context("Configure Steam Web API key first")?;
        let snapshot = client.steam_owned(&key, &id).await?;
        println!(
            "Steam account: authenticated complete response, {} owned games",
            snapshot.games.len()
        );
        if args.next().as_deref() == Some("--apply") {
            let paths = platform::DataPaths::resolve(None)?;
            paths.create()?;
            let mut db = Database::open(&paths.database)?;
            db.backup(
                &paths
                    .backups
                    .join(format!("before-steam-sync-{}.sqlite3", Uuid::new_v4())),
            )?;
            let mut settings = db.settings()?;
            settings.steam_id = id;
            db.save_settings(&settings)?;
            let run = db.begin_sync(Source::Steam, SnapshotScope::Account)?;
            db.apply_snapshot(run, &snapshot)?;
            println!(
                "SteamID64 and account library saved; {} canonical games; existing local data preserved",
                db.library()?.len()
            );
        } else {
            let dir = tempfile::tempdir()?;
            let mut db = Database::open(&dir.path().join("steam.sqlite3"))?;
            let run = db.begin_sync(Source::Steam, SnapshotScope::Account)?;
            db.apply_snapshot(run, &snapshot)?;
            ensure!(
                db.library()?.iter().all(|g| !g.installed()),
                "Account discovery must not imply installed games"
            );
            println!(
                "Steam account: isolated SQLite import passed; ownership did not imply installation"
            );
        }
        return Ok(());
    }
    if let Some(key) = platform::read_secret("steamgriddb")? {
        let matches = client.search_sgdb(&key, "Portal 2").await?;
        ensure!(
            !matches.is_empty(),
            "Live search returned no Portal 2 candidates"
        );
        println!(
            "SteamGridDB: authenticated search OK ({} candidates)",
            matches.len()
        );
        let choices = client.sgdb_artwork(&key, "620", true).await?;
        let choice = choices.first().context("No Portal 2 grids returned")?;
        let (width, height, rgba) = client.preview(&choice.thumbnail).await?;
        ensure!(
            width > 0 && height > 0 && rgba.len() == width * height * 4,
            "Invalid preview pixels"
        );
        println!(
            "SteamGridDB: {} grids; preview decoded {width}x{height}",
            choices.len()
        );

        let dir = tempfile::tempdir()?;
        let path = dir.path().join("library.sqlite3");
        let mut db = Database::open(&path)?;
        let snapshot = Snapshot {
            source: Source::Steam,
            scope: SnapshotScope::Local,
            complete: true,
            warnings: vec![],
            games: vec![DiscoveredGame {
                identities: Default::default(),
                source_id: "620".into(),
                title: "Portal 2".into(),
                install_path: None,
                executable: None,
                launch: Some(LaunchTarget::Steam { app_id: 620 }),
                owned: false,
                subscription: false,
                imported_playtime_seconds: None,
            }],
        };
        let run = db.begin_sync(snapshot.source, snapshot.scope)?;
        db.apply_snapshot(run, &snapshot)?;
        let game = db
            .library()?
            .into_iter()
            .next()
            .context("Fixture game missing")?;
        db.enqueue(&game.id, "steamgriddb")?;
        ensure!(db.claim_job()?.is_some(), "Queue did not claim initial job");
        drop(db); // Simulate restart during a claimed job, without stopping a real app.
        let mut db = Database::open(&path)?;
        let job = db
            .claim_job()?
            .context("Job did not recover across restart")?;
        let result = client
            .download_artwork(&choice.url, dir.path(), &game.id)
            .await?;
        let (original, thumbnail, _) = result
            .artwork
            .as_ref()
            .context("Artwork was not downloaded")?;
        ensure!(
            original.is_file() && thumbnail.is_file(),
            "Artwork cache files missing"
        );
        db.apply_metadata(&game.id, &result, true)?;
        db.finish_job(&job, None)?;
        drop(db);
        let mut db = Database::open(&path)?;
        ensure!(
            db.jobs()?.iter().all(|j| j.state == "completed"),
            "Job completion was not persisted"
        );
        ensure!(
            db.library()?[0].artwork.is_some(),
            "Selected artwork was not persisted"
        );
        println!(
            "SteamGridDB: original + thumbnail downloaded; interrupted job resumed; selection and completion persisted"
        );
        for kind in [ArtworkKind::Hero, ArtworkKind::Logo, ArtworkKind::Icon] {
            let assets = client.sgdb_assets(&key, "620", true, kind).await?;
            let choice = assets
                .first()
                .context("No artwork returned for this kind")?;
            let result = client
                .download_asset(&choice.url, dir.path(), &game.id, kind)
                .await?;
            db.apply_metadata_kind(&game.id, &result, true, kind)?;
            println!(
                "SteamGridDB: {} lookup/download/persistence OK ({} choices)",
                kind.key(),
                assets.len()
            );
        }
        ensure!(
            db.library()?[0].assets.len() == 4,
            "All artwork kinds were not persisted"
        );
    } else {
        println!("SteamGridDB: not configured");
    }
    match (
        platform::read_secret("igdb_client_id")?,
        platform::read_secret("igdb_token")?,
    ) {
        (Some(id), Some(token)) => {
            let matches = client.search_igdb(&id, &token, "Portal 2").await?;
            let game = matches
                .iter()
                .find(|g| g.title == "Portal 2")
                .context("IGDB exact match missing")?;
            let result = client.igdb_game(&id, &token, &game.id.to_string()).await?;
            ensure!(
                result.title.is_some() && result.description.is_some(),
                "IGDB metadata missing"
            );
            ensure!(
                result.fields.contains_key("genres") && result.fields.contains_key("release_date"),
                "IGDB structured fields missing"
            );
            println!(
                "IGDB: authenticated search and title/summary + {} structured fields OK",
                result.fields.len()
            );
        }
        (Some(_), None) => println!("IGDB: Client ID configured; app access token missing"),
        _ => println!("IGDB: Client ID and app access token are required"),
    }
    Ok(())
}
