//! In-process Epic account/library connector. Shared compatibility OAuth client is user-authorized.
//! Shipping cutover is gated on real authenticated library acceptance.
use anyhow::{Context, Result, ensure};
use bohca_core::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool},
};
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Account {
    account_id: String,
    display_name: String,
}
#[derive(Clone, Deserialize, Serialize)]
struct Category {
    path: String,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Catalog {
    id: String,
    namespace: String,
    title: String,
    #[serde(default)]
    categories: Vec<Category>,
    main_game_item: Option<Parent>,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    app_name: Option<String>,
    namespace: String,
    catalog_item_id: String,
    catalog_item: Option<Catalog>,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Metadata {
    #[serde(default)]
    next_cursor: serde_json::Value,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    records: Vec<Record>,
    response_metadata: Metadata,
}
#[derive(Default)]
pub struct Collector {
    identity: Option<(String, String)>,
    pages: usize,
    ended: bool,
    cursors: HashSet<String>,
    games: Vec<DiscoveredGame>,
    identities: BTreeMap<String, BTreeMap<String, String>>,
    excluded: usize,
    received: usize,
    verified_after: bool,
    duplicates: usize,
}
fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 256
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
}
impl Collector {
    pub fn account(&mut self, status: u16, json: &str) -> Result<()> {
        ensure!(!matches!(status, 429 | 503), AccountFailure::Unavailable);
        ensure!(status == 200, AccountFailure::Expired);
        let mut account: Account = serde_json::from_str(json)
            .map_err(|_| AccountFailure::Expired)
            .context(
                "Official Epic account page did not expose the required account ID/display name",
            )?;
        account.account_id.make_ascii_lowercase();
        ensure!(
            account.account_id.len() == 32
                && account.account_id.bytes().all(|c| c.is_ascii_hexdigit())
                && !account.display_name.is_empty()
                && account.display_name.len() <= 128
                && !account.display_name.chars().any(char::is_control),
            AccountFailure::Expired
        );
        if let Some((id, _)) = &self.identity {
            ensure!(
                id == &account.account_id,
                "Epic account changed during sync; previous library retained"
            );
        } else {
            self.identity = Some((account.account_id, account.display_name));
        }
        self.verified_after = self.ended;
        Ok(())
    }
    pub fn page(&mut self, status: u16, json: &str) -> Result<Option<String>> {
        ensure!(
            self.identity.is_some() && !self.ended,
            AccountFailure::InvalidData
        );
        ensure!(!matches!(status, 429 | 503), AccountFailure::Unavailable);
        ensure!(status == 200, AccountFailure::LibraryUnavailable);
        let page: Page =
            serde_json::from_str(json).map_err(|_| AccountFailure::LibraryUnavailable)?;
        self.pages += 1;
        self.received += page.records.len();
        ensure!(
            self.pages <= 500 && page.records.len() <= 2000 && self.received <= 100_000,
            AccountFailure::InvalidData
        );
        for record in page.records {
            ensure!(
                identifier(&record.namespace) && identifier(&record.catalog_item_id),
                AccountFailure::InvalidData
            );
            if record.namespace == "ue" {
                self.excluded += 1;
                continue;
            }
            let Some(app) = record.app_name else {
                self.excluded += 1;
                continue;
            };
            ensure!(identifier(&app), AccountFailure::InvalidData);
            let item = record.catalog_item.ok_or(AccountFailure::InvalidData)?;
            ensure!(
                item.id == record.catalog_item_id && item.namespace == record.namespace,
                AccountFailure::InvalidData
            );
            let title = item.title.split_whitespace().collect::<Vec<_>>().join(" ");
            ensure!(
                !title.is_empty() && title.len() <= 2048 && !title.chars().any(char::is_control),
                AccountFailure::InvalidData
            );
            let paths: Vec<_> = item.categories.iter().map(|c| c.path.as_str()).collect();
            let kind =
                if item.main_game_item.is_some() || paths.iter().any(|p| p.starts_with("addons")) {
                    "dlc"
                } else if paths.iter().any(|p| p.contains("demo")) {
                    "demo"
                } else if paths.iter().any(|p| p.contains("soundtrack")) {
                    "soundtrack"
                } else if paths.iter().any(|p| p.contains("bundle")) {
                    "bundle"
                } else if paths
                    .iter()
                    .any(|p| *p == "games" || p.starts_with("games/"))
                {
                    "game"
                } else {
                    "unclassified"
                };
            let ids = BTreeMap::from([
                ("namespace".into(), record.namespace),
                ("catalog_id".into(), record.catalog_item_id),
                ("content_type".into(), kind.into()),
            ]);
            if let Some(previous) = self.identities.get(&app) {
                ensure!(
                    previous == &ids,
                    "Conflicting Epic application identity; previous library retained"
                );
                self.duplicates += 1;
                continue;
            }
            self.identities.insert(app.clone(), ids.clone());
            self.games.push(DiscoveredGame {
                source_id: app,
                title,
                identities: ids,
                owned: true,
                subscription: false,
                install_path: None,
                executable: None,
                launch: None,
                imported_playtime_seconds: None,
            });
        }
        let next_cursor = match page.response_metadata.next_cursor {
            serde_json::Value::Null => None,
            serde_json::Value::String(cursor) => Some(cursor),
            _ => return Err(AccountFailure::InvalidData.into()),
        };
        if let Some(cursor) = &next_cursor {
            ensure!(
                !cursor.is_empty()
                    && cursor.len() <= 2048
                    && !cursor.chars().any(char::is_control)
                    && self.cursors.insert(cursor.clone()),
                "Invalid/repeated Epic continuation cursor; previous library retained"
            );
        } else {
            self.ended = true;
        }
        Ok(next_cursor)
    }
    pub fn finish(self) -> Result<ConnectedInventory> {
        ensure!(
            self.ended && self.pages > 0 && !self.games.is_empty() && self.verified_after,
            AccountFailure::InvalidData
        );
        let (id, label) = self.identity.ok_or(AccountFailure::Expired)?;
        let kinds = self
            .games
            .iter()
            .fold(BTreeMap::<&str, usize>::new(), |mut counts, g| {
                *counts
                    .entry(
                        g.identities
                            .get("content_type")
                            .map(String::as_str)
                            .unwrap_or("unclassified"),
                    )
                    .or_default() += 1;
                counts
            });
        let coverage = format!(
            "Epic coverage: game-classified {}; DLC {}; demos {}; soundtracks {}; bundles {}; unclassified {}. Library Service pages {}; {} identical application observations deduplicated; {} non-game/Unreal records excluded. Completeness covers this query, not all provider entitlement categories.",
            kinds.get("game").copied().unwrap_or(0),
            kinds.get("dlc").copied().unwrap_or(0),
            kinds.get("demo").copied().unwrap_or(0),
            kinds.get("soundtrack").copied().unwrap_or(0),
            kinds.get("bundle").copied().unwrap_or(0),
            kinds.get("unclassified").copied().unwrap_or(0),
            self.pages,
            self.duplicates,
            self.excluded
        );
        Ok(ConnectedInventory {
            account_key: format!("epic:{id}"),
            label,
            mode: ConnectionMode::EpicNative,
            identity_kind: "provider_id".into(),
            pages: self.pages,
            complete: true,
            inventory: ManualAccountInventory {
                identities: self.identities,
                snapshot: Snapshot {
                    source: Source::Epic,
                    scope: SnapshotScope::Account,
                    games: self.games,
                    complete: true,
                    warnings: vec![coverage],
                },
            },
        })
    }
}
#[derive(Clone, Deserialize, Serialize)]
struct Parent {
    id: String,
}
mod oauth;
pub fn probe(profile: PathBuf, cancel: Arc<AtomicBool>) -> Result<NativeAccountIdentity> {
    oauth::probe(profile, cancel)
}
pub fn connect(
    profile: PathBuf,
    interactive: bool,
    cancel: Arc<AtomicBool>,
    progress: super::accounts::Progress,
) -> Result<ConnectedInventory> {
    oauth::connect(profile, interactive, cancel, progress)
}

#[cfg(test)]
mod tests {
    use super::*;
    const ID: &str = "00000000000000000000000000000001";
    fn account(id: &str, name: &str) -> String {
        serde_json::json!({"accountId":id,"displayName":name}).to_string()
    }
    fn page(app: &str, cursor: Option<&str>) -> String {
        serde_json::json!({"records":[{"appName":app,"namespace":"fixture","catalogItemId":app,"catalogItem":{"id":app,"namespace":"fixture","title":"Fixture game","categories":[{"path":"games"}],"mainGameItem":null}}],"responseMetadata":{"nextCursor":cursor}}).to_string()
    }
    #[test]
    fn pages_and_post_inventory_identity_are_required() -> Result<()> {
        let mut c = Collector::default();
        c.account(200, &account(ID, "Before"))?;
        assert_eq!(
            c.page(200, &page("one", Some("next")))?,
            Some("next".into())
        );
        assert_eq!(c.page(200, &page("two", None))?, None);
        c.account(200, &account(ID, "Renamed"))?;
        let result = c.finish()?;
        assert_eq!(result.pages, 2);
        assert_eq!(result.inventory.snapshot.games.len(), 2);
        assert_eq!(result.account_key, format!("epic:{ID}"));
        assert!(
            result
                .inventory
                .snapshot
                .games
                .iter()
                .all(|g| g.launch.is_none() && g.install_path.is_none())
        );
        let mut missing_final = Collector::default();
        missing_final.account(200, &account(ID, "Before"))?;
        missing_final.account(200, &account(ID, "Before"))?;
        missing_final.page(200, &page("one", None))?;
        assert!(missing_final.finish().is_err());
        Ok(())
    }
    #[test]
    fn duplicate_cursor_duplicate_app_and_switched_account_never_finish() -> Result<()> {
        let mut c = Collector::default();
        c.account(200, &account(ID, "Before"))?;
        c.page(200, &page("one", Some("same")))?;
        assert!(c.page(200, &page("two", Some("same"))).is_err());
        let mut c = Collector::default();
        c.account(200, &account(ID, "Before"))?;
        c.page(200, &page("one", Some("next")))?;
        let mut conflict: serde_json::Value = serde_json::from_str(&page("one", None))?;
        conflict["records"][0]["namespace"] = serde_json::json!("other");
        conflict["records"][0]["catalogItem"]["namespace"] = serde_json::json!("other");
        assert!(c.page(200, &conflict.to_string()).is_err());
        let mut c = Collector::default();
        c.account(200, &account(ID, "Before"))?;
        c.page(200, &page("one", None))?;
        assert!(
            c.account(200, &account("00000000000000000000000000000002", "Other"))
                .is_err()
        );
        assert!(c.finish().is_err());
        Ok(())
    }
    #[test]
    fn identical_application_overlap_across_provider_pages_is_deduplicated() -> Result<()> {
        let mut c = Collector::default();
        c.account(200, &account(ID, "Fixture"))?;
        c.page(200, &page("one", Some("next")))?;
        c.page(200, &page("one", None))?;
        c.account(200, &account(ID, "Fixture"))?;
        let result = c.finish()?;
        assert_eq!(result.pages, 2);
        assert_eq!(result.inventory.snapshot.games.len(), 1);
        assert!(result.inventory.snapshot.warnings[0].contains("1 identical"));
        Ok(())
    }
    #[test]
    fn catalog_dlc_trees_cannot_create_unobserved_ownership() -> Result<()> {
        let mut c = Collector::default();
        c.account(200, &account(ID, "Fixture"))?;
        let mut p: serde_json::Value = serde_json::from_str(&page("base", None))?;
        p["records"][0]["catalogItem"]["dlcItemList"] =
            serde_json::json!([{"id":"not-owned","title":"Not owned fixture"}]);
        p["records"][0]["catalogItem"]["accessToken"] = serde_json::json!("forbidden-fixture");
        c.page(200, &p.to_string())?;
        c.account(200, &account(ID, "Fixture"))?;
        let result = c.finish()?;
        assert_eq!(result.inventory.snapshot.games.len(), 1);
        assert!(
            !serde_json::to_string(&result.inventory.snapshot.games)?.contains("forbidden-fixture")
        );
        Ok(())
    }
    #[test]
    fn authenticated_but_denied_or_malformed_library_is_not_connected() -> Result<()> {
        for (status, payload) in [(403, "{}"), (200, "{truncated"), (200, r#"{"records":[]}"#)] {
            let mut c = Collector::default();
            c.account(200, &account(ID, "Fixture"))?;
            assert!(c.page(status, payload).is_err());
            assert!(c.finish().is_err());
        }
        Ok(())
    }
}
