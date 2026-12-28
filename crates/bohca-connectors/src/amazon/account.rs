use super::*;
use bohca_core::t;
use serde::Deserialize;
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Entitlement {
    product_id: ProductId,
    product_id_str: String,
    product_title: String,
    state: String,
    product_line: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ProductId {
    id: String,
}
impl Amazon {
    /// Explicit cached-account observation, independent from installed discovery.
    /// Reads only Entitlements.sqlite, never secure.sqlite or authentication data.
    pub fn cached_library(&self, cancel: &AtomicBool) -> Result<Snapshot> {
        self.cached_with(cancel, bohca_platform_windows::unprotect_amazon_entitlement)
    }
    fn cached_with(
        &self,
        cancel: &AtomicBool,
        decode: impl Fn(&[u8]) -> Result<Vec<u8>>,
    ) -> Result<Snapshot> {
        check_cancel(cancel)?;
        let path = self
            .database
            .parent()
            .context(t!("connectors.amazon_database_parent_missing"))?
            .join("Entitlements.sqlite");
        let replica = open_replica(&path, cancel)
            .context(t!("connectors.cannot_read_amazons_local_entitlement"))?;
        let definition: String = replica
            .conn
            .query_row(
                "SELECT sql FROM sqlite_schema WHERE type='table' AND name='game_entitlements'",
                [],
                |r| r.get(0),
            )
            .context(t!("connectors.unsupported_cached_entitlement_schema"))?;
        ensure!(
            definition
                .trim_start()
                .to_ascii_uppercase()
                .starts_with("CREATE TABLE"),
            t!("connectors.expected_ordinary_game_entitlements")
        );
        let mut columns = replica
            .conn
            .prepare("PRAGMA table_info('game_entitlements')")?;
        let names = columns
            .query_map([], |r| r.get::<_, String>(1))?
            .collect::<rusqlite::Result<HashSet<_>>>()?;
        ensure!(
            ["context", "key", "value"]
                .iter()
                .all(|c| names.contains(*c)),
            t!("connectors.unsupported_cached_entitlement_columns")
        );
        let mut q = replica
            .conn
            .prepare("SELECT value FROM game_entitlements LIMIT 10001")?;
        let mut rows = q.query([])?;
        let mut snapshot = Snapshot {
            source: Source::Amazon,
            scope: SnapshotScope::CachedAccount,
            complete: true,
            games: vec![],
            warnings: vec![],
        };
        let mut seen = HashSet::new();
        let mut duplicates = HashSet::new();
        let mut count = 0;
        while let Some(row) = rows.next()? {
            check_cancel(cancel)?;
            count += 1;
            if count > MAX_ROWS {
                snapshot.complete = false;
                snapshot
                    .warnings
                    .push(t!("connectors.cached_entitlement_row_limit_exceeded").into());
                break;
            }
            let parsed = (|| -> Result<Entitlement> {
                let bytes: Vec<u8> = row.get(0)?;
                ensure!(
                    bytes.len() <= 1024 * 1024,
                    t!("connectors.cached_row_exceeds_limit")
                );
                let mut plain = decode(&bytes)?;
                let parsed = serde_json::from_slice(&plain);
                plain.fill(0);
                parsed.context(t!("connectors.unsupported_cached_entitlement"))
            })();
            let result = (|| -> Result<Option<DiscoveredGame>> {
                let item = parsed?;
                if item.state != "LIVE" || item.product_line != "Sonic:Game" {
                    snapshot.complete = false;
                    return Ok(None);
                }
                let id = item.product_id.id;
                ensure!(
                    id == item.product_id_str
                        && !id.is_empty()
                        && id.len() <= 512
                        && id
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || "-_.:".contains(c)),
                    t!("connectors.invalid_cached_amazon_product_identity")
                );
                ensure!(
                    !item.product_title.trim().is_empty()
                        && item.product_title.len() <= 2048
                        && !item.product_title.chars().any(char::is_control),
                    t!("connectors.invalid_cached_amazon_title")
                );
                Ok(Some(DiscoveredGame {
                    identities: Default::default(),
                    source_id: id,
                    title: item.product_title,
                    install_path: None,
                    executable: None,
                    launch: None,
                    owned: true,
                    subscription: false,
                    imported_playtime_seconds: None,
                }))
            })();
            match result {
                Ok(Some(game)) => {
                    if !seen.insert(game.source_id.clone()) {
                        duplicates.insert(game.source_id.clone());
                        snapshot.complete = false;
                    }
                    snapshot.games.push(game);
                }
                Ok(None) => {}
                Err(_) => {
                    snapshot.complete = false;
                    if snapshot.warnings.len() < 20 {
                        snapshot
                            .warnings
                            .push(t!("connectors.a_cached_entitlement_could_not_be").into());
                    }
                }
            }
        }
        if !snapshot.complete {
            snapshot
                .warnings
                .push(t!("connectors.some_cached_entitlements_are_duplicate").into());
        }
        snapshot
            .games
            .retain(|g| !duplicates.contains(&g.source_id));
        snapshot.games.sort_by(|a, b| a.source_id.cmp(&b.source_id));
        ensure!(
            !snapshot.games.is_empty(),
            t!("connectors.no_validated_amazon_cached_game")
        );
        check_cancel(cancel)?;
        Ok(snapshot)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cached_account_is_separate_from_installation_and_ignores_unknown_or_duplicate_entries()
    -> Result<()> {
        let dir = tempfile::tempdir()?;
        let source = dir.path().join("Entitlements.sqlite");
        let conn = Connection::open(&source)?;
        conn.execute_batch("CREATE TABLE game_entitlements(context TEXT,key TEXT,value BLOB)")?;
        for (id, state, line) in [
            ("a", "LIVE", "Sonic:Game"),
            ("b", "LIVE", "Sonic:Game"),
            ("b", "LIVE", "Sonic:Game"),
            ("c", "REVOKED", "Sonic:Game"),
            ("d", "LIVE", "Twitch:FuelEntitlement"),
        ] {
            let data = serde_json::json!({"ProductId":{"Id":id},"ProductIdStr":id,"ProductTitle":format!("Synthetic {id}"),"State":state,"ProductLine":line,"EntitlementSignature":"synthetic-not-imported"});
            conn.execute(
                "INSERT INTO game_entitlements VALUES('fixture',?1,?2)",
                rusqlite::params![id, serde_json::to_vec(&data)?],
            )?;
        }
        let amazon = Amazon {
            database: dir.path().join("GameInstallInfo.sqlite"),
        };
        let s = amazon.cached_with(&AtomicBool::new(false), |b| Ok(b.to_vec()))?;
        assert_eq!(s.scope, SnapshotScope::CachedAccount);
        assert!(!s.complete);
        assert_eq!(s.games.len(), 1);
        assert!(s.games[0].owned);
        assert_eq!(s.games[0].source_id, "a");
        assert!(s.games[0].install_path.is_none() && s.games[0].launch.is_none());
        assert!(
            amazon
                .cached_with(&AtomicBool::new(true), |b| Ok(b.to_vec()))
                .is_err()
        );
        assert!(
            amazon
                .cached_with(&AtomicBool::new(false), |_| anyhow::bail!("cannot decode"))
                .is_err()
        );
        Ok(())
    }
}
