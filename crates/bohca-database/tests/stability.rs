use anyhow::Result;
use bohca_core::*;
use bohca_database::Database;

#[test]
fn vanished_sources_need_confirmation_but_individual_uninstalls_do_not() -> Result<()> {
    for count in [1, 3, 8, 20, 100] {
        let dir = tempfile::tempdir()?;
        let mut db = Database::open(&dir.path().join("library.db"))?;
        let mut s = Snapshot {
            source: Source::Steam,
            scope: SnapshotScope::Local,
            complete: true,
            warnings: vec![],
            games: (0..count)
                .map(|i| DiscoveredGame {
                    identities: Default::default(),
                    source_id: i.to_string(),
                    title: format!("Game {i}"),
                    install_path: Some(dir.path().join(i.to_string())),
                    executable: None,
                    launch: None,
                    owned: false,
                    subscription: false,
                    imported_playtime_seconds: None,
                })
                .collect(),
        };
        let run = db.begin_sync(s.source, s.scope)?;
        db.apply_snapshot(run, &s)?;
        let original = s.games.clone();
        if count > 1 {
            s.games.pop();
            let run = db.begin_sync(s.source, s.scope)?;
            db.apply_snapshot(run, &s)?;
            assert_eq!(
                db.library()?.iter().filter(|g| g.installed()).count(),
                count - 1
            );
            s.games = original;
            let run = db.begin_sync(s.source, s.scope)?;
            db.apply_snapshot(run, &s)?;
        }
        s.games.clear();
        s.complete = false;
        let run = db.begin_sync(s.source, s.scope)?;
        db.apply_snapshot(run, &s)?;
        assert_eq!(
            db.library()?.iter().filter(|g| g.installed()).count(),
            count
        );
        s.complete = true;
        let run = db.begin_sync(s.source, s.scope)?;
        db.apply_snapshot(run, &s)?;
        assert_eq!(
            db.library()?.iter().filter(|g| g.installed()).count(),
            count
        );
        assert!(
            db.sync_history()?[0]
                .error
                .as_ref()
                .is_some_and(|e| e.contains("Large removal proposal"))
        );
        let run = db.begin_sync(s.source, s.scope)?;
        db.apply_snapshot_reviewed(run, &s, true)?;
        assert!(db.library()?.iter().all(|g| !g.installed()));
        assert_eq!(db.library()?.len(), count);
    }
    Ok(())
}

#[test]
fn version_three_amazon_observations_are_preserved_with_honest_provenance() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("library.db");
    let c = rusqlite::Connection::open(&path)?;
    c.execute_batch(include_str!("fixtures/schema_v3.sql"))?;
    c.pragma_update(None, "user_version", 3)?;
    c.pragma_update(None, "application_id", 0x424F4843)?;
    for i in 0..217 {
        let game = Uuid::new_v4().to_string();
        let catalog = Uuid::new_v4().to_string();
        c.execute("INSERT INTO games(id,title,normalized_title,created_at) VALUES(?1,'Synthetic','synthetic',1)",[&game])?;
        c.execute("INSERT INTO catalog_entries(id,game_id,source,source_id,title) VALUES(?1,?2,'amazon',?3,'Synthetic')",rusqlite::params![catalog,game,format!("synthetic-{i}")])?;
        c.execute(
            "INSERT INTO entitlements VALUES(?1,'owned',1,123)",
            [catalog],
        )?;
    }
    c.execute("INSERT INTO sync_runs(source,scope,started_at,state,count_version,unchanged) VALUES('amazon','CachedAccount',123,'completed',2,217)",[])?;
    let catalogs = {
        let mut q = c.prepare("SELECT id FROM catalog_entries ORDER BY id LIMIT 2")?;
        q.query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?
    };
    c.execute(
        "INSERT INTO identity_decisions VALUES(?1,?2,'rejected',123)",
        rusqlite::params![catalogs[0], catalogs[1]],
    )?;
    c.execute("INSERT INTO sync_fields(run_id,catalog_id,change_kind,field,current_value) VALUES(1,?1,'updated','owned','true')",[&catalogs[0]])?;
    drop(c);
    let mut db = Database::open(&path)?;
    let games = db.library()?;
    assert_eq!(games.len(), 217);
    for g in &games {
        assert!(g.records[0].owned);
        assert!(!g.installed());
        let o = &g.records[0].observations[0];
        assert_eq!(o.origin, "cached");
        assert_eq!(o.last_observed, 123);
    }
    assert_eq!(db.sync_history()?[0].unchanged, 217);
    assert_eq!(db.sync_fields(1, 0)?.len(), 1);
    let ids: Vec<_> = games
        .iter()
        .map(|g| (&g.id, &g.records[0].id, &g.records[0].source_id))
        .collect();
    let export = dir.path().join("export.json");
    db.export_json(&export)?;
    let serialized: serde_json::Value = serde_json::from_reader(std::fs::File::open(&export)?)?;
    assert_eq!(
        serialized["tables"]["identity_decisions"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
    let mut old = serialized;
    if let Some(tables) = old["tables"].as_object_mut() {
        for table in [
            "entitlement_observations",
            "store_accounts",
            "catalog_identity",
        ] {
            tables.remove(table);
        }
    }
    let old_path = dir.path().join("v3-export.json");
    std::fs::write(&old_path, serde_json::to_vec(&old)?)?;
    let mut old_import = Database::open(&dir.path().join("old-import.db"))?;
    old_import.import_json(&old_path)?;
    assert_eq!(old_import.library()?.len(), 217);
    assert!(old_import.library()?.iter().all(|g| {
        g.records[0]
            .observations
            .iter()
            .any(|o| o.origin == "cached" && o.last_observed == 123)
    }));
    let mut restored = Database::open(&dir.path().join("restored.db"))?;
    restored.import_json(&export)?;
    let after = restored.library()?;
    assert_eq!(
        ids,
        after
            .iter()
            .map(|g| (&g.id, &g.records[0].id, &g.records[0].source_id))
            .collect::<Vec<_>>()
    );
    assert!(
        std::fs::read_dir(dir.path())?
            .filter_map(|e| e.ok())
            .any(|e| e
                .file_name()
                .to_string_lossy()
                .starts_with("before-schema-4-"))
    );
    Ok(())
}
