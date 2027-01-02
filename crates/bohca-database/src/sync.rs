use super::*;
use bohca_core::{
    drives::{Away, away},
    t,
};

fn field(
    tx: &Connection,
    run: i64,
    catalog: &str,
    name: &str,
    old: Option<String>,
    new: Option<String>,
) -> Result<bool> {
    if old == new {
        return Ok(false);
    }
    tx.execute("INSERT INTO sync_fields(run_id,catalog_id,change_kind,field,previous_value,current_value) VALUES(?1,?2,'updated',?3,?4,?5)",params![run,catalog,name,old,new])?;
    Ok(true)
}
fn safe_target(value: Option<&LaunchTarget>) -> Option<String> {
    value.map(|target| match target {
        LaunchTarget::Executable {
            path,
            args,
            working_dir,
            ..
        } => t!(
            "database.exe_arguments_values_omitted_working",
            path = path.display(),
            count = args.len(),
            folder = working_dir.as_ref().map_or_else(
                || t!("database.default_folder").into(),
                |p| p.display().to_string()
            )
        ),
        LaunchTarget::Steam { app_id } => format!("Steam {app_id}"),
        LaunchTarget::Epic { app_name } => format!("Epic {app_name}"),
        LaunchTarget::WindowsApp { aumid } => t!("database.windows_app", aumid = aumid),
        LaunchTarget::Ubisoft { game_id } => format!("Ubisoft {game_id}"),
        LaunchTarget::BattleNet { product } => format!("Battle.net {product}"),
        LaunchTarget::Ea { content_id } => format!("EA App {content_id}"),
        LaunchTarget::Rockstar { title_id } => format!("Rockstar {title_id}"),
        LaunchTarget::Amazon { product_id } => format!("Amazon {product_id}"),
        LaunchTarget::Emulated { emulator, file, .. } => {
            format!("{} · {}", emulator.name(), file.display())
        }
    })
}

impl Database {
    /// `exists` tells whether a folder is there.
    pub fn installation_findings(
        &self,
        sources: &[SourceState],
        exists: impl Fn(&Path) -> bool,
    ) -> Result<Vec<Finding>> {
        let outages: HashSet<_> = sources
            .iter()
            .filter(|s| {
                s.error.is_some() || matches!(s.state.as_str(), "partial" | "stale" | "failed")
            })
            .map(|s| s.source.as_str())
            .collect();
        let mut missing: HashMap<String, (usize, Vec<String>)> = HashMap::new();
        let mut waiting: BTreeMap<Away, usize> = BTreeMap::new();
        let mut q=self.conn.prepare("SELECT c.source,i.path FROM installations i JOIN catalog_entries c ON c.id=i.catalog_id WHERE i.present=1 LIMIT 100000")?;
        for row in q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (source, path) = row?;
            if exists(Path::new(&path)) {
                continue;
            }
            if let Some(away) = away(Path::new(&path)) {
                *waiting.entry(away).or_default() += 1;
            } else if !outages.contains(source.as_str()) {
                let value = missing.entry(source).or_default();
                value.0 += 1;
                if value.1.len() < 3 {
                    value.1.push(path);
                }
            }
        }
        let mut findings: Vec<_> = missing
            .into_iter()
            .map(|(source, (count, paths))| Finding {
                id: format!("installations:{source}"),
                game_id: None,
                source: Some(source),
                category: "source".into(),
                severity: "warning".into(),
                reason: t!(
                    "database.observed_installation_paths_are",
                    count = count,
                    paths = paths.join("; ")
                ),
                repair: "database.rescan_source",
            })
            .collect();
        findings.extend(waiting.into_iter().map(|(away, count)| Finding {
            id: format!("drive:{away:?}"),
            game_id: None,
            source: None,
            category: "launch".into(),
            severity: "info".into(),
            reason: t!("drives.games_there", drive = away.label(), count = count),
            repair: "drives.look_again",
        }));
        findings.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(findings)
    }
    /// Whether games of a store are installed as far as the library knows.
    pub fn has_installed(&self, source: Source) -> Result<bool> {
        Ok(self.conn.query_row("SELECT EXISTS(SELECT 1 FROM installations i JOIN catalog_entries c ON c.id=i.catalog_id WHERE c.source=?1 AND i.present=1)",[source.key()],|r|r.get(0))?)
    }
    pub fn begin_sync(&self, source: Source, scope: SnapshotScope) -> Result<i64> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("INSERT INTO sync_runs(source,scope,started_at,state,count_version) VALUES(?1,?2,?3,'running',2)",params![source.key(),format!("{scope:?}"),now()])?;
        let id = tx.last_insert_rowid();
        tx.execute("INSERT INTO connector_state(source,state) VALUES(?1,'running') ON CONFLICT(source) DO UPDATE SET state='running',error=NULL",[source.key()])?;
        tx.commit()?;
        Ok(id)
    }
    pub fn fail_sync(&self, id: i64, source: Source, error: &str) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        ensure!(tx.execute("UPDATE sync_runs SET state='failed',finished_at=?2,error=?3 WHERE id=?1 AND source=?4 AND state='running'",params![id,now(),error,source.key()])?==1,t!("database.sync_is_no_longer_running"));
        tx.execute("INSERT INTO connector_state(source,state,error) VALUES(?1,'stale',?2) ON CONFLICT(source) DO UPDATE SET state='stale',error=excluded.error",params![source.key(),error])?;
        tx.commit()?;
        Ok(())
    }
    pub fn apply_snapshot(&mut self, run: i64, snapshot: &Snapshot) -> Result<()> {
        self.apply_snapshot_reviewed(run, snapshot, false)
    }
    pub fn apply_snapshot_reviewed(
        &mut self,
        run: i64,
        snapshot: &Snapshot,
        allow_large_removals: bool,
    ) -> Result<()> {
        self.apply_snapshot_context(run, snapshot, allow_large_removals, None, None, None)
    }
    pub fn apply_imported_inventory(
        &mut self,
        run: i64,
        inventory: &ManualAccountInventory,
        label: &str,
    ) -> Result<()> {
        ensure!(
            inventory.snapshot.scope == SnapshotScope::ImportedAccount
                && matches!(inventory.snapshot.source, Source::Epic | Source::Gog),
            t!("database.unsupported_imported_inventory")
        );
        ensure!(
            !label.is_empty()
                && label.len() <= 64
                && label
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')),
            t!("database.use_an_account_label_of_1")
        );
        ensure!(
            inventory.identities.len() == inventory.snapshot.games.len(),
            t!("database.incomplete_catalog_identities")
        );
        for record in &inventory.snapshot.games {
            let ids = inventory
                .identities
                .get(&record.source_id)
                .context(t!("database.missing_catalog_identity"))?;
            ensure!(
                record.identities == *ids
                    && record.owned
                    && !record.subscription
                    && record.install_path.is_none()
                    && record.executable.is_none()
                    && record.launch.is_none(),
                t!("database.imported_inventory_must_contain")
            );
            ensure!(
                ids.contains_key("content_type"),
                t!("database.missing_content_type")
            );
            if inventory.snapshot.source == Source::Epic {
                ensure!(
                    ids.contains_key("namespace") && ids.contains_key("catalog_id"),
                    t!("database.epic_namespace_catalog_identity")
                );
            } else {
                ensure!(
                    ids.get("product_id") == Some(&record.source_id),
                    t!("database.gog_product_identity_mismatch")
                );
            }
        }
        self.apply_snapshot_context(
            run,
            &inventory.snapshot,
            false,
            Some((inventory, label)),
            None,
            None,
        )
    }
    pub fn apply_steam_inventory(
        &mut self,
        run: i64,
        snapshot: &Snapshot,
        steam_id: &str,
    ) -> Result<()> {
        ensure!(
            snapshot.source == Source::Steam && snapshot.scope == SnapshotScope::Account,
            t!("database.expected_steam_account_inventory")
        );
        ensure!(
            steam_id.len() == 17 && steam_id.bytes().all(|v| v.is_ascii_digit()),
            t!("database.invalid_steamid64")
        );
        self.apply_snapshot_context(run, snapshot, false, None, Some(steam_id), None)
    }
    pub fn apply_connected_inventory(
        &mut self,
        run: i64,
        result: &ConnectedInventory,
    ) -> Result<()> {
        let inventory = &result.inventory;
        ensure!(
            inventory.snapshot.scope == SnapshotScope::Account,
            t!("database.expected_authenticated_inventory")
        );
        ensure!(
            result.complete == inventory.snapshot.complete,
            t!("database.completeness_mismatch")
        );
        ensure!(
            !result.label.is_empty()
                && result.label.len() <= 128
                && !result.label.chars().any(char::is_control),
            t!("database.invalid_account_label")
        );
        match result.mode {
            ConnectionMode::AmazonNative | ConnectionMode::XboxStore | ConnectionMode::ItchApi => {
                ensure!(
                    result.identity_kind == "provider_id"
                        && result
                            .mode
                            .valid_inventory_key(inventory.snapshot.source, &result.account_key),
                    t!("database.invalid_native_inventory_scope")
                )
            }
            ConnectionMode::EpicNative => ensure!(
                inventory.snapshot.source == Source::Epic
                    && result.identity_kind == "provider_id"
                    && result
                        .account_key
                        .strip_prefix("epic:")
                        .is_some_and(|v| v.len() == 32 && v.bytes().all(|b| b.is_ascii_hexdigit())),
                t!("database.invalid_native_epic_scope")
            ),
            ConnectionMode::Legendary => ensure!(
                inventory.snapshot.source == Source::Epic
                    && result.account_key == format!("epic-helper:{}", result.label)
                    && result.identity_kind == "helper_display_name",
                t!("database.invalid_epic_scope")
            ),
            ConnectionMode::GogWeb => ensure!(
                inventory.snapshot.source == Source::Gog
                    && result.identity_kind == "provider_id"
                    && result
                        .account_key
                        .strip_prefix("gog:")
                        .is_some_and(|v| !v.is_empty()
                            && v.len() <= 32
                            && v.bytes().all(|c| c.is_ascii_digit())),
                t!("database.invalid_gog_scope")
            ),
            _ => anyhow::bail!(t!("database.invalid_authenticated_connection_mode")),
        }
        ensure!(
            inventory.identities.len() == inventory.snapshot.games.len(),
            t!("database.missing_identities")
        );
        for record in &inventory.snapshot.games {
            ensure!(
                (record.owned || (result.mode == ConnectionMode::XboxStore && record.subscription))
                    && (!record.subscription || result.mode == ConnectionMode::XboxStore)
                    && record.launch.is_none()
                    && record.install_path.is_none()
                    && record.executable.is_none()
                    && inventory.identities.get(&record.source_id) == Some(&record.identities),
                t!("database.invalid_authenticated_observation")
            );
            ensure!(
                record.identities.contains_key("content_type"),
                t!("database.missing_content_type")
            );
            if record.subscription {
                ensure!(
                    record.identities.get("subscription_account") == Some(&result.account_key)
                        && record
                            .identities
                            .get("subscription_valid_until")
                            .and_then(|v| v.parse::<i64>().ok())
                            .is_some_and(|end| end > now() && end <= now() + 86400),
                    t!("database.invalid_subscription_validity")
                );
            }
            if matches!(
                result.mode,
                ConnectionMode::Legendary | ConnectionMode::EpicNative
            ) {
                ensure!(
                    record.identities.contains_key("namespace")
                        && record.identities.contains_key("catalog_id"),
                    t!("database.missing_epic_identity")
                );
            } else {
                ensure!(
                    record.identities.get("product_id") == Some(&record.source_id),
                    t!("database.invalid_provider_product_identity")
                );
            }
        }
        self.apply_snapshot_context(run, &inventory.snapshot, false, None, None, Some(result))
    }
    fn apply_snapshot_context(
        &mut self,
        run: i64,
        snapshot: &Snapshot,
        allow_large_removals: bool,
        imported: Option<(&ManualAccountInventory, &str)>,
        steam_id: Option<&str>,
        connected: Option<&ConnectedInventory>,
    ) -> Result<()> {
        ensure!(
            snapshot.scope != SnapshotScope::ImportedAccount || imported.is_some(),
            t!("database.manual_inventory_requires_explicit")
        );
        ensure!(
            snapshot.games.len() <= 100_000,
            t!("database.snapshot_exceeds_100_000_records")
        );
        if matches!(
            snapshot.scope,
            SnapshotScope::Account | SnapshotScope::CachedAccount | SnapshotScope::ImportedAccount
        ) {
            ensure!(
                !snapshot.games.is_empty()
                    || connected.is_some_and(|c| c.mode == ConnectionMode::XboxStore && c.complete),
                t!("database.empty_account_response_is_not_evidence")
            );
        }
        let mut ids = HashSet::new();
        for game in &snapshot.games {
            ensure!(
                !game.source_id.is_empty()
                    && game.source_id.len() <= 512
                    && !game.source_id.chars().any(char::is_control),
                t!("database.invalid_catalog_id")
            );
            ensure!(
                !game.title.trim().is_empty()
                    && game.title.len() <= 2048
                    && !game.title.contains('\0'),
                t!("database.invalid_game_title")
            );
            ensure!(
                ids.insert(&game.source_id),
                t!("database.duplicate_catalog_id_in_snapshot")
            );
            ensure!(
                game.imported_playtime_seconds.is_none_or(|v| v >= 0),
                t!("database.invalid_imported_playtime")
            );
            for path in [&game.install_path, &game.executable].into_iter().flatten() {
                ensure!(
                    path.is_absolute() && path.as_os_str().len() <= 32768,
                    t!("database.invalid_installation_path")
                );
            }
            if let Some(target) = &game.launch {
                target.validate()?;
            }
        }
        let tx = self.conn.transaction()?;
        let account_key = connected
            .map(|c| c.account_key.clone())
            .or_else(|| {
                imported.map(|(_, label)| format!("snapshot:{}", label.to_ascii_lowercase()))
            })
            .or_else(|| steam_id.map(|id| format!("steam:{id}")))
            .unwrap_or_else(|| "unknown".into());
        if let Some(label) = imported
            .map(|(_, label)| label)
            .or(steam_id)
            .or_else(|| connected.map(|c| c.label.as_str()))
        {
            let previous: Option<(String, String)> = tx
                .query_row(
                    "SELECT account_key,state FROM store_accounts WHERE source=?1",
                    [snapshot.source.key()],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            ensure!(
                previous.is_none_or(|(key, state)| key == account_key || state == "NotConnected"),
                t!("database.different_account_label_disconnect_the")
            );
            tx.execute("INSERT INTO store_accounts(source,account_key,label,state,last_sync,error) VALUES(?1,?2,?3,'Unsupported',?4,NULL) ON CONFLICT(source) DO UPDATE SET account_key=excluded.account_key,label=excluded.label,state='Unsupported',last_sync=excluded.last_sync,error=NULL",params![snapshot.source.key(),account_key,label,now()])?;
        }
        if let Some(c) = connected {
            let state = if c.mode == ConnectionMode::XboxStore && !c.complete {
                "AuthenticatedLimited"
            } else {
                "Connected"
            };
            tx.execute("UPDATE store_accounts SET state=?6,connection_mode=?2,identity_kind=?3,verified_at=?4,complete=?5 WHERE source=?1",params![snapshot.source.key(),c.mode.key(),c.identity_kind,now(),c.complete,state])?;
            if c.mode == ConnectionMode::XboxStore && c.complete {
                // Only a fully staged query can invalidate previous Game Pass
                // access. Historical ownership observations are retained.
                tx.execute("UPDATE catalog_identity SET value='0' WHERE field='subscription_valid_until' AND catalog_id IN(SELECT id FROM catalog_entries WHERE source='xbox')",[])?;
            }
        } else if steam_id.is_some() {
            tx.execute("UPDATE store_accounts SET connection_mode='steam_api',identity_kind='provider_id',verified_at=?2 WHERE source=?1",params![snapshot.source.key(),now()])?;
        } else if imported.is_some() {
            tx.execute("UPDATE store_accounts SET connection_mode='manual',identity_kind='self_declared',verified_at=NULL,complete=0 WHERE source=?1",[snapshot.source.key()])?;
        }
        let matches:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM sync_runs WHERE id=?1 AND source=?2 AND scope=?3 AND state='running')",params![run,snapshot.source.key(),format!("{:?}",snapshot.scope)],|r|r.get(0))?;
        ensure!(matches, t!("database.snapshot_does_not_match_an_active"));
        if snapshot.source == Source::Steam && snapshot.scope == SnapshotScope::Local {
            // Earlier versions took these for games. As long as they still count as installed,
            // no scan has run since; the person can show them again later.
            for id in STEAM_NO_GAMES {
                tx.execute("INSERT INTO user_overrides(game_id,field,value,locked) SELECT DISTINCT c.game_id,'hidden','true',1 FROM catalog_entries c JOIN installations i ON i.catalog_id=c.id AND i.present=1 WHERE c.source='steam' AND c.source_id=?1 ON CONFLICT(game_id,field) DO NOTHING",[id.to_string()])?;
            }
        }
        let mut summaries: HashMap<String, (&str, bool)> = HashMap::new();
        let mut seen = HashSet::new();
        for record in &snapshot.games {
            if snapshot.scope == SnapshotScope::Local
                && crate::galaxy::has_two_numbers(snapshot.source)
            {
                crate::galaxy::take_over(&tx, snapshot.source, record)?;
            }
            let previous:Option<(String,String,String,Option<i64>)>=tx.query_row("SELECT id,game_id,title,imported_playtime_seconds FROM catalog_entries WHERE source=?1 AND source_id=?2",params![snapshot.source.key(),record.source_id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional()?;
            let is_new = previous.is_none();
            let (catalog, game, old_title, old_playtime) = if let Some(p) = previous {
                p
            } else {
                let game = Uuid::new_v4().to_string();
                let catalog = Uuid::new_v4().to_string();
                tx.execute(
                    "INSERT INTO games(id,title,normalized_title,created_at) VALUES(?1,?2,?3,?4)",
                    params![game, record.title, normalize(&record.title), now()],
                )?;
                tx.execute("INSERT INTO catalog_entries(id,game_id,source,source_id,title) VALUES(?1,?2,?3,?4,?5)",params![catalog,game,snapshot.source.key(),record.source_id,record.title])?;
                (catalog, game, String::new(), None)
            };
            let mut changed = false;
            let identities = if let Some((inventory, _)) = imported {
                inventory
                    .identities
                    .get(&record.source_id)
                    .context(t!("database.missing_catalog_identity"))?
            } else {
                &record.identities
            };
            if !identities.is_empty() {
                for (key, value) in identities {
                    ensure!(
                        IDENTITY_FIELDS.contains(&key.as_str())
                            && !value.is_empty()
                            && value.len() <= 256
                            && !value.chars().any(char::is_control),
                        t!("database.invalid_catalog_identity")
                    );
                    let old: Option<String> = tx
                        .query_row(
                            "SELECT value FROM catalog_identity WHERE catalog_id=?1 AND field=?2",
                            params![catalog, key],
                            |r| r.get(0),
                        )
                        .optional()?;
                    // Only worth a note where the library thought otherwise.
                    if key == bohca_core::family::SHARED && value == "no" && old.is_none() {
                        continue;
                    }
                    ensure!(
                        is_new
                            || snapshot.source != Source::Epic
                            || (imported.is_none() && connected.is_none())
                            || !matches!(key.as_str(), "namespace" | "catalog_id")
                            || old.is_some(),
                        t!("database.existing_epic_copy_has_no_confirmed")
                    );
                    // Stores sort their products anew at times. That must not stop a sync,
                    // now and each time after it; the numbers of a product never change.
                    let classification = (key == "content_type"
                        && (connected.is_some() || snapshot.scope == SnapshotScope::Local))
                        // BOHCA's own table gives Battle.net games their codes.
                        || (key == "product_id" && snapshot.source == Source::BattleNet)
                        || (matches!(
                            key.as_str(),
                            "subscription_valid_until" | "subscription_account"
                        ) && connected.is_some_and(|c| c.mode == ConnectionMode::XboxStore))
                        || matches!(
                            key.as_str(),
                            "itch_claim_type"
                                | "battlenet_region"
                                | "battlenet_branch"
                                | bohca_core::family::SHARED
                        );
                    ensure!(
                        old.as_ref().is_none_or(|v| v == value) || classification,
                        t!("database.catalog_identity_conflict_in_no", key = key)
                    );
                    changed |= field(
                        &tx,
                        run,
                        &catalog,
                        &format!("identity.{key}"),
                        old,
                        Some(value.clone()),
                    )?;
                    tx.execute(
                        "INSERT INTO catalog_identity VALUES(?1,?2,?3) ON CONFLICT(catalog_id,field) DO UPDATE SET value=excluded.value",
                        params![catalog, key, value],
                    )?;
                }
            }
            // Epic's launcher does not always know a name. The folder's stands in for it then, but
            // not in place of the name that the library has already.
            let stands_in = snapshot.source == Source::Epic
                && snapshot.scope == SnapshotScope::Local
                && (record.install_path.as_ref())
                    .and_then(|folder| folder.file_name())
                    .is_some_and(|name| name.to_string_lossy() == record.title);
            let title = if stands_in && !is_new {
                old_title.clone()
            } else {
                record.title.clone()
            };
            changed |= field(
                &tx,
                run,
                &catalog,
                "catalog_title",
                (!is_new).then_some(old_title),
                Some(title.clone()),
            )?;
            if let Some(seconds) = record.imported_playtime_seconds {
                changed |= field(
                    &tx,
                    run,
                    &catalog,
                    "source_playtime_seconds",
                    old_playtime.map(|v| v.to_string()),
                    Some(seconds.to_string()),
                )?;
            }
            tx.execute("UPDATE catalog_entries SET title=?2,imported_playtime_seconds=COALESCE(?3,imported_playtime_seconds) WHERE id=?1",params![catalog,title,record.imported_playtime_seconds])?;
            // Source fallback follows title changes; provider metadata and user overrides take precedence.
            tx.execute("UPDATE games SET title=?2,normalized_title=?3 WHERE id=?1 AND (SELECT count(*) FROM catalog_entries WHERE game_id=?1)=1",params![game,title,normalize(&title)])?;
            if matches!(
                snapshot.scope,
                SnapshotScope::Account
                    | SnapshotScope::CachedAccount
                    | SnapshotScope::ImportedAccount
            ) {
                for (kind, positive) in [
                    ("owned", record.owned),
                    ("subscription", record.subscription),
                ] {
                    if positive {
                        let active: Option<bool> = tx
                            .query_row(
                                "SELECT active FROM entitlements WHERE catalog_id=?1 AND kind=?2",
                                params![catalog, kind],
                                |r| r.get(0),
                            )
                            .optional()?;
                        if active != Some(true) {
                            changed |= field(
                                &tx,
                                run,
                                &catalog,
                                kind,
                                active.map(|v| v.to_string()),
                                Some("true".into()),
                            )?;
                        }
                        tx.execute("INSERT INTO entitlements VALUES(?1,?2,1,?3) ON CONFLICT(catalog_id,kind) DO UPDATE SET active=1,observed_at=excluded.observed_at",params![catalog,kind,now()])?;
                        let origin = if let Some(c) = connected {
                            if c.mode == ConnectionMode::Legendary {
                                "helper"
                            } else {
                                "native"
                            }
                        } else if snapshot.scope == SnapshotScope::ImportedAccount {
                            "manual"
                        } else if snapshot.scope == SnapshotScope::CachedAccount {
                            "cached"
                        } else {
                            "provider"
                        };
                        let observed:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM entitlement_observations WHERE catalog_id=?1 AND kind=?2 AND account_key=?3 AND origin=?4)",params![catalog,kind,account_key,origin],|r|r.get(0))?;
                        if !observed {
                            changed |= field(
                                &tx,
                                run,
                                &catalog,
                                &format!("observation.{kind}.{origin}"),
                                None,
                                Some(account_key.clone()),
                            )?;
                        }
                        tx.execute("INSERT INTO entitlement_observations VALUES(?1,?2,?3,?4,?5,?5) ON CONFLICT(catalog_id,kind,account_key,origin) DO UPDATE SET last_observed=excluded.last_observed",params![catalog,kind,account_key,origin,now()])?;
                    }
                }
            }
            if snapshot.scope == SnapshotScope::Local
                && let Some(path) = &record.install_path
            {
                let path = path.to_string_lossy().into_owned();
                seen.insert((catalog.clone(), path.clone()));
                let old:Option<(String,bool,Option<String>)>=tx.query_row("SELECT id,present,executable FROM installations WHERE catalog_id=?1 AND path=?2",params![catalog,path],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
                let install = old
                    .as_ref()
                    .map_or_else(|| Uuid::new_v4().to_string(), |v| v.0.clone());
                if old.is_none() {
                    changed |= field(
                        &tx,
                        run,
                        &catalog,
                        "installation_path",
                        None,
                        Some(path.clone()),
                    )?;
                }
                changed |= field(
                    &tx,
                    run,
                    &catalog,
                    &format!("installation.{install}.present"),
                    old.as_ref().map(|v| v.1.to_string()),
                    Some("true".into()),
                )?;
                let executable = record
                    .executable
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned());
                // Missing executable metadata in a partial scan is not an authoritative deletion.
                if executable.is_some() || snapshot.complete {
                    changed |= field(
                        &tx,
                        run,
                        &catalog,
                        "source_executable",
                        old.as_ref().and_then(|v| v.2.clone()),
                        executable.clone(),
                    )?;
                }
                tx.execute("INSERT INTO installations(id,catalog_id,path,executable,present,last_seen) VALUES(?1,?2,?3,?4,1,?5) ON CONFLICT(catalog_id,path) DO UPDATE SET present=1,executable=CASE WHEN ?6 THEN excluded.executable ELSE COALESCE(excluded.executable,installations.executable) END,last_seen=excluded.last_seen",params![install,catalog,path,executable,now(),snapshot.complete])?;
            }
            if let Some(target) = &record.launch {
                let old:Option<String>=tx.query_row("SELECT target_json FROM launch_profiles WHERE catalog_id=?1 AND origin='source' AND source_available=1",[&catalog],|r|r.get(0)).optional()?;
                let old_target = old
                    .as_deref()
                    .map(serde_json::from_str::<LaunchTarget>)
                    .transpose()?;
                if old_target.as_ref() != Some(target) {
                    let old = safe_target(old_target.as_ref());
                    let new = safe_target(Some(target));
                    // Two argument lists can differ while having the same safe representation.
                    tx.execute("INSERT INTO sync_fields(run_id,catalog_id,change_kind,field,previous_value,current_value) VALUES(?1,?2,'updated','source_launch_target',?3,?4)",params![run,catalog,old,new])?;
                    changed = true;
                }
                tx.execute("INSERT INTO launch_profiles(id,game_id,catalog_id,label,target_json,origin) VALUES(?1,?2,?3,?4,?5,'source') ON CONFLICT(catalog_id,origin) DO UPDATE SET target_json=excluded.target_json,source_available=1",params![Uuid::new_v4().to_string(),game,catalog,snapshot.source.name(),serde_json::to_string(target)?])?;
            } else if snapshot.complete && snapshot.scope == SnapshotScope::Local {
                let old:Option<String>=tx.query_row("SELECT target_json FROM launch_profiles WHERE catalog_id=?1 AND origin='source' AND source_available=1",[&catalog],|r|r.get(0)).optional()?;
                if let Some(old) = old {
                    let target: LaunchTarget = serde_json::from_str(&old)?;
                    field(
                        &tx,
                        run,
                        &catalog,
                        "source_launch_target",
                        safe_target(Some(&target)),
                        None,
                    )?;
                    changed = true;
                    tx.execute("UPDATE launch_profiles SET source_available=0 WHERE catalog_id=?1 AND origin='source'",[&catalog])?;
                }
            }
            summaries.insert(
                catalog,
                (if is_new { "added" } else { "unchanged" }, changed),
            );
        }
        let mut missing = HashSet::new();
        let mut removal_warning = None;
        let seen_catalog: HashSet<_> = seen.iter().map(|(id, _)| id.clone()).collect();
        if snapshot.complete
            && snapshot.scope == SnapshotScope::Local
            && !matches!(snapshot.source, Source::Manual | Source::Xbox)
        {
            let existing = {
                let mut q=tx.prepare("SELECT i.id,i.catalog_id,i.path FROM installations i JOIN catalog_entries c ON c.id=i.catalog_id WHERE c.source=?1 AND i.present=1")?;
                q.query_map([snapshot.source.key()], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?
            };
            // Nobody can uninstall a game from a drive that is not connected. It may have been
            // moved to another one, though.
            let elsewhere: HashSet<_> = seen.iter().map(|(catalog, _)| catalog).collect();
            let existing: Vec<_> = (existing.into_iter())
                .filter(|(_, catalog, path)| {
                    allow_large_removals
                        || elsewhere.contains(catalog)
                        || away(Path::new(path)).is_none()
                })
                .collect();
            let proposals = existing
                .iter()
                .filter(|(_, catalog, path)| !seen.contains(&(catalog.clone(), path.clone())))
                .count();
            // A completely vanished source is suspicious even in a one-game library.
            let entire_source = proposals > 0 && proposals == existing.len();
            if !allow_large_removals
                && (entire_source || (proposals >= 10 && proposals * 2 >= existing.len()))
            {
                removal_warning = Some(t!(
                    "database.large_removal_proposal_of_installation",
                    proposals = proposals,
                    existing = existing.len()
                ));
            }
            for (install, catalog, path) in existing {
                if removal_warning.is_some() {
                    break;
                }
                if !seen.contains(&(catalog.clone(), path.clone())) {
                    tx.execute("UPDATE installations SET present=0 WHERE id=?1", [&install])?;
                    field(
                        &tx,
                        run,
                        &catalog,
                        &format!("installation.{install}.present"),
                        Some(format!("true: {path}")),
                        Some(format!("false: {path}")),
                    )?;
                    if let Some(summary) = summaries.get_mut(&catalog) {
                        summary.1 = true;
                    } else {
                        summaries.insert(catalog.clone(), ("unavailable", false));
                    }
                    if !seen_catalog.contains(&catalog) {
                        missing.insert(catalog);
                    }
                }
            }
        }
        let (mut added, mut updated, mut unchanged) = (0, 0, 0);
        for (catalog, (kind, changed)) in summaries {
            let kind = match (kind, changed) {
                ("added", _) => {
                    added += 1;
                    "added"
                }
                ("unchanged", true) => {
                    updated += 1;
                    "updated"
                }
                ("unchanged", false) => {
                    unchanged += 1;
                    "unchanged"
                }
                _ => "unavailable",
            };
            tx.execute(
                "INSERT INTO sync_changes(run_id,catalog_id,change_kind) VALUES(?1,?2,?3)",
                params![run, catalog, kind],
            )?;
            if kind == "added" {
                tx.execute(
                    "UPDATE sync_fields SET change_kind='added' WHERE run_id=?1 AND catalog_id=?2",
                    params![run, catalog],
                )?;
            }
        }
        let state = if snapshot.complete && removal_warning.is_none() {
            "completed"
        } else {
            "partial"
        };
        let mut warnings: Vec<_> = snapshot.warnings.iter().take(100).cloned().collect();
        if let Some(warning) = removal_warning {
            warnings.push(warning);
        }
        let warning = (!warnings.is_empty()).then(|| warnings.join("; "));
        tx.execute("UPDATE sync_runs SET state=?2,finished_at=?3,added=?4,changed=?5,unchanged=?6,unavailable=?7,error=?8 WHERE id=?1",params![run,state,now(),added,updated,unchanged,missing.len() as i64,warning])?;
        tx.execute("INSERT INTO connector_state(source,last_success,state,error) VALUES(?1,?2,?3,?4) ON CONFLICT(source) DO UPDATE SET last_success=CASE WHEN ?3='completed' THEN excluded.last_success ELSE connector_state.last_success END,state=excluded.state,error=excluded.error",params![snapshot.source.key(),(state=="completed").then(now),state,warning])?;
        tx.commit()?;
        Ok(())
    }
    pub fn source_states(&self) -> Result<Vec<SourceState>> {
        let mut q=self.conn.prepare("SELECT s.source,s.last_success,s.state,s.error,(SELECT count(*) FROM catalog_entries c WHERE c.source=s.source),(SELECT max(finished_at) FROM sync_runs WHERE source=s.source AND scope='Local' AND state='completed'),(SELECT max(finished_at) FROM sync_runs WHERE source=s.source AND scope='Account' AND state='completed'),(SELECT max(finished_at) FROM sync_runs WHERE source=s.source AND scope='CachedAccount' AND state='completed') FROM connector_state s")?;
        Ok(q.query_map([], |r| {
            Ok(SourceState {
                source: r.get(0)?,
                last_success: r.get(1)?,
                state: r.get(2)?,
                error: r.get(3)?,
                records: r.get::<_, u32>(4)? as usize,
                last_local: r.get(5)?,
                last_account: r.get(6)?,
                last_cached_account: r.get(7)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
    }
    pub fn sync_history(&self) -> Result<Vec<SyncRun>> {
        let mut q=self.conn.prepare("SELECT id,source,started_at,finished_at,state,added,changed,unavailable,error,scope,unchanged,count_version FROM sync_runs ORDER BY id DESC LIMIT 100")?;
        Ok(q.query_map([], |r| {
            Ok(SyncRun {
                id: r.get(0)?,
                source: r.get(1)?,
                started: r.get(2)?,
                finished: r.get(3)?,
                state: r.get(4)?,
                added: r.get(5)?,
                changed: r.get(6)?,
                unavailable: r.get(7)?,
                error: r.get(8)?,
                scope: r.get(9)?,
                unchanged: r.get(10)?,
                count_version: r.get(11)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
    }
    pub fn sync_fields(&self, run: i64, after: i64) -> Result<Vec<(i64, SyncFieldChange)>> {
        let mut q=self.conn.prepare("SELECT f.id,c.id,c.source_id,c.title,f.change_kind,f.field,f.previous_value,f.current_value FROM sync_fields f JOIN catalog_entries c ON c.id=f.catalog_id WHERE f.run_id=?1 AND f.id>?2 ORDER BY f.id LIMIT 100")?;
        Ok(q.query_map(params![run, after], |r| {
            Ok((
                r.get(0)?,
                SyncFieldChange {
                    catalog_id: r.get(1)?,
                    source_id: r.get(2)?,
                    title: r.get(3)?,
                    kind: r.get(4)?,
                    field: r.get(5)?,
                    previous: r.get(6)?,
                    current: r.get(7)?,
                },
            ))
        })?
        .collect::<rusqlite::Result<_>>()?)
    }
}
