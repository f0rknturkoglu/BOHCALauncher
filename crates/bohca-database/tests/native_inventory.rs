use anyhow::Result;
use bohca_core::*;
use bohca_database::Database;
use std::collections::BTreeMap;

fn fixture(source: Source, account: &str, owned: bool, subscription: bool) -> ConnectedInventory {
    let key = format!("{}:{account}", source.key());
    let mut ids = BTreeMap::from([
        ("product_id".into(), "fixture-product".into()),
        ("content_type".into(), "game".into()),
    ]);
    if subscription {
        ids.insert(
            "subscription_valid_until".into(),
            (now() + 3600).to_string(),
        );
        ids.insert("subscription_account".into(), key.clone());
    }
    let record = DiscoveredGame {
        source_id: "fixture-product".into(),
        title: "Fixture Game".into(),
        identities: ids.clone(),
        owned,
        subscription,
        install_path: None,
        executable: None,
        launch: None,
        imported_playtime_seconds: None,
    };
    ConnectedInventory {
        account_key: key,
        label: "Fixture account".into(),
        identity_kind: "provider_id".into(),
        mode: if source == Source::Xbox {
            ConnectionMode::XboxStore
        } else {
            ConnectionMode::AmazonNative
        },
        pages: 1,
        complete: true,
        inventory: ManualAccountInventory {
            identities: BTreeMap::from([("fixture-product".into(), ids)]),
            snapshot: Snapshot {
                source,
                scope: SnapshotScope::Account,
                complete: true,
                games: vec![record],
                warnings: vec![],
            },
        },
    }
}
fn apply(db: &mut Database, inventory: &ConnectedInventory) -> Result<()> {
    let source = inventory.inventory.snapshot.source;
    let run = db.begin_sync(source, SnapshotScope::Account)?;
    match db.apply_connected_inventory(run, inventory) {
        Ok(()) => Ok(()),
        Err(e) => {
            db.fail_sync(run, source, "Rejected fixture")?;
            Err(e)
        }
    }
}
#[test]
fn native_scopes_are_idempotent_preserve_edits_and_roundtrip() -> Result<()> {
    for source in [Source::Amazon, Source::Xbox] {
        let dir = tempfile::tempdir()?;
        let mut db = Database::open(&dir.path().join("library.db"))?;
        let inventory = fixture(source, "account-one", true, false);
        apply(&mut db, &inventory)?;
        let id = db.library()?[0].id.clone();
        db.set_override(&id, "title", Some("My title"))?;
        db.set_favorite(&id, true)?;
        apply(&mut db, &inventory)?;
        let games = db.library()?;
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].id, id);
        assert_eq!(games[0].title, "My title");
        assert!(games[0].favorite && games[0].records[0].active_owned);
        let wrong = fixture(source, "account-two", true, false);
        assert!(apply(&mut db, &wrong).is_err());
        assert_eq!(db.store_accounts()?[0].account_key, inventory.account_key);
        let export = dir.path().join("library.json");
        db.export_json(&export)?;
        let mut target = Database::open(&dir.path().join("target.db"))?;
        target.import_json(&export)?;
        assert_eq!(target.library()?[0].title, "My title");
        assert_eq!(
            target.store_accounts()?[0].state,
            AccountState::NeedsUserAction
        );
        let backup = dir.path().join("snapshot.db");
        db.backup(&backup)?;
        target.restore(&backup, &dir.path().join("recovery.db"))?;
        assert_eq!(target.library()?[0].id, id);
    }
    Ok(())
}
#[test]
fn game_pass_is_not_owned_and_expires_on_verified_empty_sync() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.db");
    let mut db = Database::open(&path)?;
    let inventory = fixture(Source::Xbox, "account-one", false, true);
    apply(&mut db, &inventory)?;
    let game = &db.library()?[0];
    assert!(
        !game.records[0].owned && !game.records[0].active_owned && game.records[0].subscription
    );
    let mut invalid = inventory.clone();
    invalid.inventory.snapshot.games[0]
        .identities
        .insert("subscription_account".into(), "xbox:other".into());
    invalid.inventory.identities.insert(
        "fixture-product".into(),
        invalid.inventory.snapshot.games[0].identities.clone(),
    );
    assert!(apply(&mut db, &invalid).is_err());
    assert!(db.library()?[0].records[0].subscription);
    let export = dir.path().join("subscription.json");
    db.export_json(&export)?;
    let mut imported = Database::open(&dir.path().join("imported.db"))?;
    imported.import_json(&export)?;
    assert!(imported.library()?[0].records[0].subscription);
    assert!(!imported.library()?[0].records[0].active_owned);
    // Failed network/parse transactions preserve current access. A fully staged
    // empty collection is the explicit evidence that can clear current access.
    let mut empty = inventory.clone();
    empty.inventory.snapshot.games.clear();
    empty.inventory.identities.clear();
    apply(&mut db, &empty)?;
    assert!(!db.library()?[0].records[0].subscription);
    assert_eq!(db.library()?.len(), 1);
    apply(&mut db, &inventory)?;
    let conn = rusqlite::Connection::open(&path)?;
    conn.execute(
        "UPDATE catalog_identity SET value='1' WHERE field='subscription_valid_until'",
        [],
    )?;
    assert!(!db.library()?[0].records[0].subscription);
    Ok(())
}
#[test]
fn partial_xbox_catalog_imports_resolved_games_without_expiring_previous_access() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("library.db"))?;
    apply(&mut db, &fixture(Source::Xbox, "account-one", false, true))?;
    let old_id = db.library()?[0].id.clone();
    db.set_override(&old_id, "title", Some("My previous title"))?;
    let mut partial = fixture(Source::Xbox, "account-one", true, false);
    partial.complete = false;
    partial.inventory.snapshot.complete = false;
    let record = &mut partial.inventory.snapshot.games[0];
    record.source_id = "fixture-owned".into();
    record
        .identities
        .insert("product_id".into(), record.source_id.clone());
    partial.inventory.identities =
        BTreeMap::from([(record.source_id.clone(), record.identities.clone())]);
    apply(&mut db, &partial)?;
    let games = db.library()?;
    assert_eq!(games.len(), 2);
    let previous = games
        .iter()
        .find(|g| g.id == old_id)
        .ok_or_else(|| anyhow::anyhow!("Previous game missing"))?;
    assert!(previous.records[0].subscription);
    assert_eq!(previous.title, "My previous title");
    assert!(
        games
            .iter()
            .any(|g| g.records[0].source_id == "fixture-owned" && g.records[0].active_owned)
    );
    assert!(!db.store_accounts()?[0].complete);
    assert_eq!(
        db.store_accounts()?[0].state,
        AccountState::AuthenticatedLimited
    );
    // A later complete query may expire access; metadata omissions may not.
    partial.complete = true;
    partial.inventory.snapshot.complete = true;
    apply(&mut db, &partial)?;
    assert!(
        !db.library()?
            .iter()
            .find(|g| g.id == old_id)
            .ok_or_else(|| anyhow::anyhow!("Previous game missing"))?
            .records[0]
            .subscription
    );
    Ok(())
}
#[test]
fn automatic_match_cannot_replace_explicit_provider_choice() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut db = Database::open(&dir.path().join("library.db"))?;
    apply(&mut db, &fixture(Source::Amazon, "account", true, false))?;
    let id = db.library()?[0].id.clone();
    db.approve_identity(&id, "igdb", "17")?;
    db.save_automatic_identity(&id, "igdb", 42)?;
    assert_eq!(db.external_id(&id, "igdb")?, Some("17".into()));
    Ok(())
}
