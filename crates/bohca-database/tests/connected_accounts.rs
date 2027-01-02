use anyhow::{Context, Result};
use bohca_core::*;
use bohca_database::Database;
use std::collections::BTreeMap;
fn inventory(source: Source, account: &str, ids: &[&str]) -> ConnectedInventory {
    let games: Vec<_> = ids
        .iter()
        .map(|id| {
            let mut identities = BTreeMap::from([("content_type".into(), "game".into())]);
            if source == Source::Gog {
                identities.insert("product_id".into(), (*id).into());
            } else {
                identities.insert("namespace".into(), "fixture-namespace".into());
                identities.insert("catalog_id".into(), format!("catalog-{id}"));
            }
            DiscoveredGame {
                source_id: (*id).into(),
                title: format!("Fixture {id}"),
                identities,
                owned: true,
                subscription: false,
                install_path: None,
                executable: None,
                launch: None,
                imported_playtime_seconds: None,
            }
        })
        .collect();
    let identities = games
        .iter()
        .map(|g| (g.source_id.clone(), g.identities.clone()))
        .collect();
    ConnectedInventory {
        inventory: ManualAccountInventory {
            snapshot: Snapshot {
                source,
                scope: SnapshotScope::Account,
                games,
                complete: source == Source::Gog,
                warnings: vec![],
            },
            identities,
        },
        account_key: if source == Source::Gog {
            format!("gog:{account}")
        } else {
            format!("epic-helper:{account}")
        },
        label: account.into(),
        mode: if source == Source::Gog {
            ConnectionMode::GogWeb
        } else {
            ConnectionMode::Legendary
        },
        identity_kind: if source == Source::Gog {
            "provider_id"
        } else {
            "helper_display_name"
        }
        .into(),
        pages: 1,
        complete: source == Source::Gog,
    }
}
fn apply(db: &mut Database, i: &ConnectedInventory) -> Result<()> {
    let run = db.begin_sync(i.inventory.snapshot.source, SnapshotScope::Account)?;
    match db.apply_connected_inventory(run, i) {
        Ok(()) => Ok(()),
        Err(e) => {
            db.fail_sync(run, i.inventory.snapshot.source, "Fixture rejected")?;
            Err(e)
        }
    }
}
#[test]
fn connected_inventory_retains_identity_edits_profiles_and_history_without_revocation() -> Result<()>
{
    for source in [Source::Epic, Source::Gog] {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("library.db");
        let mut db = Database::open(&path)?;
        let result = inventory(source, "123", &["101", "102"]);
        let mut local = result.inventory.snapshot.clone();
        local.scope = SnapshotScope::Local;
        local.games.truncate(1);
        local.games[0].owned = false;
        local.games[0].install_path = Some(dir.path().into());
        local.games[0].launch = Some(LaunchTarget::Executable {
            path: dir.path().join("fixture.exe"),
            args: vec![],
            working_dir: None,
            env: vec![],
        });
        let run = db.begin_sync(source, SnapshotScope::Local)?;
        db.apply_snapshot(run, &local)?;
        let old = db.library()?.remove(0);
        db.set_favorite(&old.id, true)?;
        db.set_override(&old.id, "title", Some("User title"))?;
        apply(&mut db, &result)?;
        assert_eq!(db.library()?.len(), 2);
        let same = db
            .library()?
            .into_iter()
            .find(|g| g.id == old.id)
            .context("Original game missing")?;
        assert!(same.favorite && same.installed());
        assert_eq!(same.title, "User title");
        assert_eq!(same.profiles.len(), old.profiles.len());
        assert_eq!(
            same.records[0].observations[0].origin,
            if source == Source::Gog {
                "native"
            } else {
                "helper"
            }
        );
        assert_eq!(db.store_accounts()?[0].state, AccountState::Connected);
        apply(&mut db, &result)?;
        assert_eq!(db.sync_history()?[0].unchanged, 2);
        apply(&mut db, &inventory(source, "123", &["101"]))?;
        assert_eq!(
            db.library()?
                .iter()
                .filter(|g| g.records.iter().any(|r| r.owned))
                .count(),
            2
        );
        assert!(db.jobs()?.is_empty());
        drop(db);
        let db = Database::open(&path)?;
        assert_eq!(db.store_accounts()?[0].state, AccountState::NeedsUserAction);
        assert!(db.store_accounts()?[0].verified_at.is_some());
    }
    Ok(())
}
#[test]
fn failed_empty_conflicting_and_switched_accounts_apply_nothing() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("library.db"))?;
    let good = inventory(Source::Gog, "123", &["101"]);
    apply(&mut db, &good)?;
    let old = db.library()?[0].id.clone();
    assert!(apply(&mut db, &inventory(Source::Gog, "123", &[])).is_err());
    assert!(apply(&mut db, &inventory(Source::Gog, "456", &["202"])).is_err());
    let mut conflict = good.clone();
    conflict.inventory.snapshot.games[0]
        .identities
        .insert("product_id".into(), "102".into());
    conflict.inventory.identities.insert(
        "101".into(),
        conflict.inventory.snapshot.games[0].identities.clone(),
    );
    assert!(apply(&mut db, &conflict).is_err());
    assert_eq!(db.library()?.len(), 1);
    assert_eq!(db.library()?[0].id, old);
    // Shops sort their products anew. If that was an error, each later sync would fail too.
    let mut sorted = good.clone();
    sorted.inventory.snapshot.games[0]
        .identities
        .insert("content_type".into(), "demo".into());
    sorted.inventory.identities.insert(
        "101".into(),
        sorted.inventory.snapshot.games[0].identities.clone(),
    );
    apply(&mut db, &sorted)?;
    assert_eq!(db.library()?[0].id, old);
    assert_eq!(
        db.library()?[0].records[0].identities["content_type"],
        "demo"
    );
    db.account_failure(
        Source::Gog,
        AccountState::Expired,
        "Fixture session expired",
    )?;
    assert_eq!(db.store_accounts()?[0].state, AccountState::Expired);
    assert!(db.library()?[0].records.iter().any(|r| r.owned));
    db.disconnect_snapshot(Source::Gog)?;
    apply(&mut db, &inventory(Source::Gog, "456", &["202"]))?;
    assert_eq!(db.library()?.len(), 2);
    assert_eq!(db.store_accounts()?[0].account_key, "gog:456");
    Ok(())
}
#[test]
fn json_roundtrip_retains_evidence_but_requires_live_reverification() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("a.db"))?;
    apply(&mut db, &inventory(Source::Gog, "123", &["101"]))?;
    let path = dir.path().join("export.json");
    db.export_json(&path)?;
    let text = std::fs::read_to_string(&path)?;
    assert!(!text.contains("accessToken"));
    assert!(!text.contains("refresh_token"));
    let mut restored = Database::open(&dir.path().join("b.db"))?;
    restored.import_json(&path)?;
    assert_eq!(restored.library()?.len(), 1);
    assert_eq!(
        restored.store_accounts()?[0].state,
        AccountState::NeedsUserAction
    );
    apply(&mut restored, &inventory(Source::Gog, "123", &["101"]))?;
    assert_eq!(restored.store_accounts()?[0].state, AccountState::Connected);
    Ok(())
}
#[test]
fn v4_upgrade_and_restore_preserve_manual_scope_and_positive_evidence() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("v4.db");
    let conn = rusqlite::Connection::open(&path)?;
    conn.execute_batch(include_str!("fixtures/schema_v3.sql"))?;
    conn.execute_batch(include_str!("../src/migrate_v4.sql"))?;
    conn.pragma_update(None, "application_id", 0x424F4843i64)?;
    conn.execute("INSERT INTO store_accounts VALUES('gog','snapshot:fixture','fixture','Unsupported',100,NULL)",[])?;
    let backup = dir.path().join("original-v4.db");
    conn.backup(rusqlite::MAIN_DB, &backup, None)?;
    drop(conn);
    let mut db = Database::open(&path)?;
    assert_eq!(db.store_accounts()?[0].mode, ConnectionMode::Manual);
    assert_eq!(db.store_accounts()?[0].state, AccountState::Unsupported);
    assert!(
        std::fs::read_dir(dir.path())?
            .filter_map(Result::ok)
            .any(|p| p
                .file_name()
                .to_string_lossy()
                .starts_with("before-schema-5-"))
    );
    db.restore(&backup, &dir.path().join("recovery.db"))?;
    let original = rusqlite::Connection::open(&backup)?;
    assert_eq!(
        original.pragma_query_value::<i64, _>(None, "user_version", |r| r.get(0))?,
        4
    );
    assert_eq!(db.store_accounts()?[0].account_key, "snapshot:fixture");
    Ok(())
}

#[test]
fn v5_native_cutover_preserves_helper_evidence_without_aliasing_display_name() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.db");
    let mut db = Database::open(&path)?;
    apply(
        &mut db,
        &inventory(Source::Epic, "Old display name", &["101"]),
    )?;
    let original = db.library()?[0].id.clone();
    db.set_override(&original, "title", Some("User title"))?;
    drop(db);
    let conn = rusqlite::Connection::open(&path)?;
    conn.execute("UPDATE store_accounts SET state='Connected'", [])?;
    let mut settings = serde_json::to_value(Settings::default())?;
    settings["offline"] = serde_json::json!(true);
    settings["legendary_path"] = serde_json::json!("C:/fixture/retired-helper.exe");
    conn.execute(
        "INSERT OR REPLACE INTO settings VALUES('application',?1)",
        [settings.to_string()],
    )?;
    // Simulate a genuine v5 database: later additive tables and columns do not yet exist.
    conn.execute_batch("DROP TABLE downloads; DROP TABLE pc_values; DROP TABLE pc_sessions; DROP TABLE achievements; DROP TABLE achievement_sets; DROP TABLE completion_times; ALTER TABLE play_sessions DROP COLUMN idle_seconds; ALTER TABLE play_sessions DROP COLUMN seen_at; ALTER TABLE play_sessions DROP COLUMN awake_ms;")?;
    conn.pragma_update(None, "user_version", 5)?;
    drop(conn);
    let mut db = Database::open(&path)?;
    let historical = db.store_accounts()?.remove(0);
    assert_eq!(historical.mode, ConnectionMode::Legendary);
    assert_eq!(historical.state, AccountState::NotConnected);
    assert_eq!(historical.account_key, "epic-helper:Old display name");
    assert!(db.settings()?.offline);
    let mut native = inventory(Source::Epic, "Current display name", &["101"]);
    native.mode = ConnectionMode::EpicNative;
    native.account_key = "epic:00000000000000000000000000000001".into();
    native.identity_kind = "provider_id".into();
    native.complete = true;
    native.inventory.snapshot.complete = true;
    native.inventory.snapshot.games[0]
        .identities
        .insert("content_type".into(), "unclassified".into());
    native.inventory.identities.insert(
        "101".into(),
        native.inventory.snapshot.games[0].identities.clone(),
    );
    apply(&mut db, &native)?;
    let game = db.library()?.remove(0);
    assert_eq!(game.id, original);
    assert_eq!(game.title, "User title");
    assert!(
        game.records[0]
            .observations
            .iter()
            .any(|o| o.origin == "helper")
    );
    assert!(
        game.records[0]
            .observations
            .iter()
            .any(|o| o.origin == "native")
    );
    let mut conflict = native.clone();
    conflict.inventory.snapshot.games[0]
        .identities
        .insert("namespace".into(), "wrong".into());
    conflict.inventory.identities.insert(
        "101".into(),
        conflict.inventory.snapshot.games[0].identities.clone(),
    );
    assert!(apply(&mut db, &conflict).is_err());
    assert_eq!(db.library()?[0].id, original);
    let export = dir.path().join("native.json");
    db.export_json(&export)?;
    let text = std::fs::read_to_string(&export)?;
    assert!(!text.contains("legendary_path"));
    assert!(!text.contains("refresh_token"));
    let mut restored = Database::open(&dir.path().join("restored.db"))?;
    restored.import_json(&export)?;
    assert_eq!(
        restored.store_accounts()?[0].mode,
        ConnectionMode::EpicNative
    );
    assert_eq!(
        restored.store_accounts()?[0].state,
        AccountState::NeedsUserAction
    );
    assert_eq!(restored.library()?[0].id, original);
    assert!(
        std::fs::read_dir(dir.path())?
            .filter_map(Result::ok)
            .any(|p| p
                .file_name()
                .to_string_lossy()
                .starts_with("before-schema-6-"))
    );
    Ok(())
}
