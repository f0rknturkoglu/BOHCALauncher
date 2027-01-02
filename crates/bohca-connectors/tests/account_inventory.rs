use anyhow::{Context, Result};
use bohca_core::*;
use bohca_database::Database;
use std::{collections::BTreeMap, sync::atomic::AtomicBool};
fn read(source: Source, root: &std::path::Path, text: &str) -> Result<ManualAccountInventory> {
    let path = root.join("selected-inventory.json");
    std::fs::write(&path, text)?;
    bohca_connectors::account_import::read(source, &path, &AtomicBool::new(false))
}
fn apply(db: &mut Database, inventory: &ManualAccountInventory, label: &str) -> Result<()> {
    let run = db.begin_sync(inventory.snapshot.source, inventory.snapshot.scope)?;
    match db.apply_imported_inventory(run, inventory, label) {
        Ok(()) => Ok(()),
        Err(e) => {
            db.fail_sync(
                run,
                inventory.snapshot.source,
                "Import rejected; previous inventory preserved",
            )?;
            Err(e)
        }
    }
}
const EPIC: &str = r#"[{"app_name":"synthetic-app","app_title":"Fixture Game","metadata":{"id":"synthetic-catalog","namespace":"synthetic-namespace"},"download_url":"https://invalid.example/?token=sensitive-fixture","dlcs":[{"app_name":"synthetic-dlc","app_title":"Fixture Game","metadata":{"id":"synthetic-dlc-catalog","namespace":"synthetic-namespace","mainGameItem":{}}}]}]"#;
const GOG: &str = r#"[{"product_id":"000123","title":"Fixture Game","serials":"sensitive-fixture-serial","dlcs":[{"product_id":"456","title":"Fixture Game Expansion"}]}]"#;

#[test]
fn exported_formats_reconcile_installs_preserve_ids_and_never_create_launchers() -> Result<()> {
    for (source, text, id) in [
        (Source::Epic, EPIC, "synthetic-app"),
        (Source::Gog, GOG, "123"),
    ] {
        let dir = tempfile::tempdir()?;
        let mut db = Database::open(&dir.path().join("library.db"))?;
        let inventory = read(source, dir.path(), text)?;
        assert_eq!(inventory.snapshot.games.len(), 2);
        assert!(!inventory.snapshot.complete);
        let mut local = inventory.snapshot.clone();
        local.scope = SnapshotScope::Local;
        local.complete = true;
        local.games.truncate(1);
        local.games[0].install_path = Some(dir.path().to_path_buf());
        local.games[0].launch = Some(if source == Source::Epic {
            LaunchTarget::Epic {
                app_name: id.into(),
            }
        } else {
            LaunchTarget::Executable {
                path: dir.path().join("fixture.exe"),
                args: vec![],
                working_dir: None,
                env: vec![],
            }
        });
        let run = db.begin_sync(source, local.scope)?;
        db.apply_snapshot(run, &local)?;
        let old = db.library()?.remove(0);
        db.set_override(&old.id, "title", Some("Locked title"))?;
        db.set_metadata_overrides(
            &old.id,
            Some(&BTreeMap::from([("genres".into(), "User genre".into())])),
        )?;
        let art = MetadataResult {
            provider: "steamgriddb".into(),
            title: None,
            description: None,
            external_id: None,
            artwork: Some((
                dir.path().join("manual.original"),
                dir.path().join("manual.png"),
                "https://cdn2.steamgriddb.com/grid/fixture.png".into(),
            )),
            fields: BTreeMap::new(),
        };
        db.apply_metadata_kind(&old.id, &art, true, ArtworkKind::Grid)?;
        apply(&mut db, &inventory, "primary")?;
        let games = db.library()?;
        let game = games
            .iter()
            .find(|g| g.id == old.id)
            .context("Existing installation")?;
        assert_eq!(game.title, "Locked title");
        assert_eq!(game.metadata["genres"], "User genre");
        assert!(game.assets[0].locked);
        assert_eq!(game.records[0].id, old.records[0].id);
        assert!(game.installed());
        assert!(game.records[0].active_owned);
        assert_eq!(game.profiles[0].id, old.profiles[0].id);
        assert!(
            games
                .iter()
                .filter(|g| g.id != old.id)
                .all(|g| g.profiles.is_empty() && !g.installed())
        );
        let ids: Vec<_> = games.iter().map(|g| g.id.clone()).collect();
        apply(&mut db, &inventory, "primary")?;
        assert_eq!(
            db.library()?
                .iter()
                .map(|g| g.id.clone())
                .collect::<Vec<_>>(),
            ids
        );
        assert_eq!(db.sync_history()?[0].changed, 0);
        assert_eq!(db.store_accounts()?[0].state, AccountState::Unsupported);
        assert_eq!(game.records[0].observations[0].origin, "manual");
        let export = dir.path().join("bohca.json");
        db.export_json(&export)?;
        let serialized = std::fs::read_to_string(&export)?;
        assert!(!serialized.contains("sensitive-fixture"));
        let mut untrusted: serde_json::Value = serde_json::from_str(&serialized)?;
        untrusted["tables"]["store_accounts"][0]["state"] = "Connected".into();
        std::fs::write(&export, serde_json::to_vec(&untrusted)?)?;
        let mut restored = Database::open(&dir.path().join("restored.db"))?;
        restored.import_json(&export)?;
        assert_eq!(
            restored.store_accounts()?[0].account_key,
            "snapshot:primary"
        );
        assert_eq!(restored.library()?.len(), 2);
        assert_eq!(
            restored.store_accounts()?[0].state,
            AccountState::Unsupported
        );
    }
    Ok(())
}

#[test]
fn partial_failed_expired_and_empty_inventory_preserve_ownership_and_account_scope() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("library.db"))?;
    let inventory = read(Source::Epic, dir.path(), EPIC)?;
    apply(&mut db, &inventory, "first")?;
    let mut partial = inventory.clone();
    partial.snapshot.games.truncate(1);
    partial.identities.remove("synthetic-dlc");
    apply(&mut db, &partial, "first")?;
    assert_eq!(db.library()?.len(), 2);
    assert!(db.library()?.iter().all(|g| g.records[0].active_owned));
    for failure in [
        "401 authorization expired",
        "403",
        "429 retry delayed",
        "500",
        "timeout",
        "incomplete next page",
    ] {
        let run = db.begin_sync(Source::Epic, SnapshotScope::Account)?;
        db.fail_sync(run, Source::Epic, failure)?;
        assert_eq!(db.library()?.len(), 2);
        assert!(db.library()?.iter().all(|g| g.records[0].owned));
    }
    for bad in [
        "[]",
        "{\"access_token\":\"sensitive-fixture-value\"}",
        "[{\"app_name\":\"partial\"}]",
        "[",
    ] {
        let e = read(Source::Epic, dir.path(), bad)
            .err()
            .context("Expected invalid inventory")?;
        assert!(!e.to_string().contains("sensitive-fixture-value"));
        assert_eq!(db.library()?.len(), 2);
    }
    assert!(apply(&mut db, &inventory, "second").is_err());
    assert_eq!(db.store_accounts()?[0].account_key, "snapshot:first");
    db.disconnect_snapshot(Source::Epic)?;
    assert_eq!(db.library()?.len(), 2);
    assert_eq!(db.store_accounts()?[0].state, AccountState::NotConnected);
    let second = read(
        Source::Epic,
        dir.path(),
        r#"[{"app_name":"other-app","app_title":"Other Game","metadata":{"id":"other-catalog","namespace":"other-namespace"}}]"#,
    )?;
    apply(&mut db, &second, "second")?;
    assert_eq!(db.library()?.len(), 3);
    assert_eq!(
        db.library()?
            .iter()
            .filter(|g| Preset::EpicOwned.accepts(g))
            .count(),
        1
    );
    assert!(db.library()?.iter().all(|g| g.records[0].owned));
    assert!(
        db.library()?
            .iter()
            .flat_map(|g| &g.records)
            .flat_map(|r| &r.observations)
            .any(|o| o.account_key == "snapshot:first")
    );
    Ok(())
}

#[test]
fn steam_inventory_scope_cannot_silently_mix_accounts() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("library.db"))?;
    let mut snapshot = Snapshot {
        source: Source::Steam,
        scope: SnapshotScope::Account,
        complete: true,
        warnings: vec![],
        games: vec![DiscoveredGame {
            identities: BTreeMap::new(),
            source_id: "620".into(),
            title: "Synthetic Steam game".into(),
            owned: true,
            subscription: false,
            install_path: None,
            executable: None,
            launch: None,
            imported_playtime_seconds: None,
        }],
    };
    snapshot.games[0].launch = Some(LaunchTarget::Steam { app_id: 620 });
    let run = db.begin_sync(Source::Steam, SnapshotScope::Account)?;
    db.apply_steam_inventory(run, &snapshot, "76561198000000001")?;
    assert!(!db.library()?[0].has_launch_profile());
    let mut local = snapshot.clone();
    local.scope = SnapshotScope::Local;
    local.games[0].install_path = Some(dir.path().into());
    let run = db.begin_sync(Source::Steam, SnapshotScope::Local)?;
    db.apply_snapshot(run, &local)?;
    assert!(db.library()?[0].has_launch_profile());
    snapshot.games[0].source_id = "621".into();
    snapshot.games[0].launch = Some(LaunchTarget::Steam { app_id: 621 });
    let run = db.begin_sync(Source::Steam, SnapshotScope::Account)?;
    assert!(
        db.apply_steam_inventory(run, &snapshot, "76561198000000002")
            .is_err()
    );
    db.fail_sync(run, Source::Steam, "Different account scope")?;
    assert_eq!(db.library()?.len(), 1);
    db.disconnect_snapshot(Source::Steam)?;
    let run = db.begin_sync(Source::Steam, SnapshotScope::Account)?;
    db.apply_steam_inventory(run, &snapshot, "76561198000000002")?;
    assert_eq!(db.library()?.len(), 2);
    assert_eq!(
        db.library()?
            .iter()
            .filter(|g| Preset::SteamOwned.accepts(g))
            .count(),
        1
    );
    Ok(())
}

#[test]
fn identity_conflicts_and_duplicate_ids_rollback_instead_of_mixing_editions() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("library.db"))?;
    let inventory = read(Source::Epic, dir.path(), EPIC)?;
    apply(&mut db, &inventory, "first")?;
    let before = db.library()?;
    let conflicting = read(
        Source::Epic,
        dir.path(),
        &EPIC.replace("synthetic-namespace", "different-namespace"),
    )?;
    assert!(apply(&mut db, &conflicting, "first").is_err());
    assert_eq!(
        db.library()?[0].records[0].identities,
        before[0].records[0].identities
    );
    let report = db.identity_candidates(false)?;
    // Source copies remain separate; title similarity is never an automatic merge.
    assert!(report.candidates.is_empty());
    let gog = read(Source::Gog, dir.path(), GOG)?;
    apply(&mut db, &gog, "first")?;
    let candidate = db
        .identity_candidates(false)?
        .candidates
        .into_iter()
        .next()
        .context("Cross-store candidate")?;
    db.decide_identity(
        &candidate.left.catalog_id,
        &candidate.right.catalog_id,
        Some("rejected"),
    )?;
    apply(&mut db, &inventory, "first")?;
    apply(&mut db, &gog, "first")?;
    assert!(
        !db.identity_candidates(false)?
            .candidates
            .iter()
            .any(|c| c.left.catalog_id == candidate.left.catalog_id
                && c.right.catalog_id == candidate.right.catalog_id)
    );
    assert_eq!(db.library()?.len(), 4);
    let duplicated = format!("[{},{}]", &GOG[1..GOG.len() - 1], &GOG[1..GOG.len() - 1]);
    assert!(read(Source::Gog, dir.path(), &duplicated).is_err());
    let mut legacy = Database::open(&dir.path().join("legacy-epic.db"))?;
    let mut local = inventory.snapshot.clone();
    local.scope = SnapshotScope::Local;
    local.games.truncate(1);
    local.games[0].identities.clear();
    local.games[0].install_path = Some(dir.path().into());
    let run = legacy.begin_sync(Source::Epic, SnapshotScope::Local)?;
    legacy.apply_snapshot(run, &local)?;
    assert!(apply(&mut legacy, &inventory, "first").is_err());
    assert!(legacy.store_accounts()?.is_empty());
    assert_eq!(legacy.library()?.len(), 1);
    local.games[0].identities = inventory.snapshot.games[0].identities.clone();
    let run = legacy.begin_sync(Source::Epic, SnapshotScope::Local)?;
    legacy.apply_snapshot(run, &local)?;
    apply(&mut legacy, &inventory, "first")?;
    assert_eq!(legacy.library()?.len(), 2);
    Ok(())
}
