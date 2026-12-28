//! Explicit inventory operations and opt-in quiet startup identity checks.
//! Only BOHCA-owned sessions are used; unrelated credential profiles are never read.
use super::*;
use bohca_core::t;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};
pub type Progress = Arc<dyn Fn(AccountProgress) + Send + Sync>;
/// Startup health probe: only BOHCA's existing session and the basic identity endpoint.
pub fn probe_gog(
    profile: PathBuf,
    cancel: Arc<std::sync::atomic::AtomicBool>,
) -> Result<NativeAccountIdentity> {
    #[cfg(windows)]
    {
        let result = Arc::new(Mutex::new(None));
        let sink = result.clone();
        bohca_platform_windows::gog_browser::run(
            profile,
            false,
            false,
            Arc::new(std::sync::atomic::AtomicBool::new(false)),
            cancel,
            Arc::new(|_| {}),
            move |_, json| {
                let value: Envelope<GogAccount> =
                    serde_json::from_str(json).map_err(|_| AccountFailure::InvalidData)?;
                ensure!(
                    value.status == 0 || (200..300).contains(&value.status),
                    AccountFailure::Unavailable
                );
                let user = value.data.ok_or(AccountFailure::Expired)?;
                ensure!(user.is_logged_in, AccountFailure::Expired);
                *sink.lock().map_err(|_| AccountFailure::Unavailable)? =
                    Some(NativeAccountIdentity {
                        id: user.user_id.ok_or(AccountFailure::InvalidData)?,
                        label: user.username.ok_or(AccountFailure::InvalidData)?,
                    });
                Ok(None)
            },
        )?;
        result
            .lock()
            .map_err(|_| AccountFailure::Unavailable)?
            .take()
            .ok_or_else(|| AccountFailure::Unavailable.into())
    }
    #[cfg(not(windows))]
    {
        let _ = (profile, cancel);
        Err(AccountFailure::Unavailable.into())
    }
}
fn report(progress: &Progress, source: Source, state: AccountState, message: &str) {
    progress(AccountProgress {
        source,
        state,
        message: message.into(),
    });
}

#[derive(Deserialize)]
struct Envelope<T> {
    status: u16,
    data: Option<T>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GogAccount {
    is_logged_in: bool,
    user_id: Option<String>,
    username: Option<String>,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum ProductId {
    Number(u64),
    Text(String),
}
impl ProductId {
    fn canonical(self) -> Result<String> {
        let id = match self {
            Self::Number(v) => v,
            Self::Text(v) => v.parse().map_err(|_| AccountFailure::InvalidData)?,
        };
        ensure!(id > 0, AccountFailure::InvalidData);
        Ok(id.to_string())
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GogProduct {
    id: ProductId,
    title: String,
    is_game: Option<bool>,
    is_movie: Option<bool>,
    category: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GogPage {
    page: u32,
    total_pages: u32,
    total_products: usize,
    products: Vec<GogProduct>,
}
#[derive(Default)]
pub struct GogCollector {
    identity: Option<(String, String)>,
    pages: u32,
    total: usize,
    received: usize,
    next: u32,
    records: Vec<DiscoveredGame>,
    identities: BTreeMap<String, BTreeMap<String, String>>,
    seen: std::collections::HashSet<String>,
    allow_empty: bool,
    excluded: usize,
    unclassified: usize,
    declared_dlc: usize,
    unclassified_ids: std::collections::HashSet<String>,
}
impl GogCollector {
    pub fn account(&mut self, json: &str) -> Result<()> {
        let response: Envelope<GogAccount> =
            serde_json::from_str(json).map_err(|_| AccountFailure::InvalidData)?;
        ensure!(
            response.status == 0 || (200..300).contains(&response.status),
            AccountFailure::Unavailable
        );
        let account = response
            .data
            .context(t!("connectors.gog_account_response_is_missing"))?;
        ensure!(account.is_logged_in, AccountFailure::Expired);
        let id = account
            .user_id
            .context(t!("connectors.gog_account_id_missing"))?;
        let name = account
            .username
            .context(t!("connectors.gog_username_missing"))?;
        ensure!(
            !id.is_empty()
                && id.len() <= 32
                && id.bytes().all(|b| b.is_ascii_digit())
                && !name.is_empty()
                && name.len() <= 128
                && !name.chars().any(char::is_control),
            AccountFailure::InvalidData
        );
        if let Some((previous, _)) = &self.identity {
            ensure!(
                previous == &id,
                t!("connectors.gog_account_changed_during_inventory")
            );
            return Ok(());
        }
        self.identity = Some((id, name));
        self.next = 1;
        Ok(())
    }
    pub fn page(&mut self, requested: u32, json: &str) -> Result<Option<u32>> {
        ensure!(
            self.identity.is_some() && self.next == requested,
            AccountFailure::InvalidData
        );
        let response: Envelope<GogPage> =
            serde_json::from_str(json).map_err(|_| AccountFailure::InvalidData)?;
        ensure!(
            response.status == 0 || (200..300).contains(&response.status),
            AccountFailure::Unavailable
        );
        let page = response.data.ok_or(AccountFailure::InvalidData)?;
        ensure!(
            page.page == requested
                && page.total_pages <= 500
                && (page.page <= page.total_pages
                    || (self.allow_empty
                        && requested == 1
                        && page.total_pages == 0
                        && page.total_products == 0
                        && page.products.is_empty()))
                && page.total_products <= 100_000
                && page.products.len() <= 1000,
            AccountFailure::InvalidData
        );
        if requested == 1 {
            self.pages = page.total_pages.max(1);
            self.total = page.total_products;
        } else {
            ensure!(
                self.pages == page.total_pages && self.total == page.total_products,
                AccountFailure::InvalidData
            );
        }
        self.received += page.products.len();
        ensure!(self.received <= self.total, AccountFailure::InvalidData);
        for product in page.products {
            let id = product.id.canonical()?;
            ensure!(
                !product.title.trim().is_empty()
                    && product.title.len() <= 2048
                    && !product.title.chars().any(char::is_control),
                AccountFailure::InvalidData
            );
            ensure!(
                self.seen.insert(id.clone()),
                t!("connectors.duplicate_gog_product_id_across")
            );
            ensure!(
                product.is_game.is_some() && product.is_movie.is_some(),
                AccountFailure::InvalidData
            );
            if product.is_movie == Some(true) || product.is_game == Some(false) {
                self.excluded += 1;
                continue;
            }
            if !matches!(
                product.category.as_deref(),
                Some("game" | "games" | "dlc" | "demo" | "soundtrack" | "bundle")
            ) {
                self.unclassified += 1;
                self.unclassified_ids.insert(id.clone());
            }
            let kind = match product.category.as_deref() {
                Some("dlc") => "dlc",
                Some("demo") => "demo",
                Some("soundtrack") => "soundtrack",
                Some("bundle") => "bundle",
                // Existing schema-5 observations used this compatibility value.
                // Coverage below counts absent categories as unclassified, never proven base games.
                _ => "game",
            };
            self.declared_dlc += usize::from(kind == "dlc");
            let ids = BTreeMap::from([
                ("product_id".into(), id.clone()),
                ("content_type".into(), kind.into()),
            ]);
            self.identities.insert(id.clone(), ids.clone());
            self.records.push(DiscoveredGame {
                identities: ids,
                source_id: id,
                title: product.title,
                owned: true,
                subscription: false,
                install_path: None,
                executable: None,
                launch: None,
                imported_playtime_seconds: None,
            });
        }
        self.next += 1;
        if requested < self.pages {
            ensure!(self.received < self.total, AccountFailure::InvalidData);
            Ok(Some(requested + 1))
        } else {
            ensure!(
                self.received == self.total && (self.allow_empty || !self.records.is_empty()),
                AccountFailure::InvalidData
            );
            Ok(None)
        }
    }
    pub fn finish(self) -> Result<ConnectedInventory> {
        ensure!(
            self.next == self.pages + 1 && self.received == self.total && !self.records.is_empty(),
            AccountFailure::InvalidData
        );
        let (id, label) = self.identity.ok_or(AccountFailure::Expired)?;
        Ok(ConnectedInventory {
            account_key: format!("gog:{id}"),
            label,
            mode: ConnectionMode::GogWeb,
            identity_kind: "provider_id".into(),
            pages: self.pages as usize,
            complete: true,
            inventory: ManualAccountInventory {
                snapshot: Snapshot {
                    source: Source::Gog,
                    scope: SnapshotScope::Account,
                    complete: true,
                    warnings: vec![],
                    games: self.records,
                },
                identities: self.identities,
            },
        })
    }
}
/// Stages optional hidden products separately: an incomplete optional response can
/// never discard a fully validated visible inventory or commit partial hidden rows.
#[derive(Default)]
pub struct GogCoverageCollector {
    primary: GogCollector,
    hidden: Option<GogCollector>,
    primary_done: bool,
    hidden_done: bool,
    hidden_failed: bool,
    verified_after: bool,
}
impl GogCoverageCollector {
    pub fn account(&mut self, json: &str) -> Result<()> {
        self.primary.account(json)?;
        if self.primary_done && self.hidden_done {
            self.verified_after = true;
        }
        Ok(())
    }
    pub fn visible(&mut self, page: u32, json: &str) -> Result<Option<u32>> {
        ensure!(!self.primary_done, AccountFailure::InvalidData);
        let next = self.primary.page(page, json)?;
        if next.is_none() {
            self.primary_done = true;
            self.hidden = Some(GogCollector {
                identity: self.primary.identity.clone(),
                next: 1,
                allow_empty: true,
                ..Default::default()
            });
        }
        Ok(next)
    }
    pub fn hidden(&mut self, page: u32, json: &str) -> Result<Option<u32>> {
        ensure!(
            self.primary_done && !self.hidden_done,
            AccountFailure::InvalidData
        );
        match self
            .hidden
            .as_mut()
            .ok_or(AccountFailure::InvalidData)?
            .page(page, json)
        {
            Ok(next) => {
                self.hidden_done = next.is_none();
                Ok(next)
            }
            Err(_) => {
                self.hidden = None;
                self.hidden_failed = true;
                self.hidden_done = true;
                Ok(None)
            }
        }
    }
    pub fn finish(self) -> Result<ConnectedInventory> {
        ensure!(
            self.primary_done && self.hidden_done && self.verified_after,
            AccountFailure::InvalidData
        );
        let visible = self.primary.received;
        let mut excluded = self.primary.excluded;
        let mut unclassified = self.primary.unclassified;
        let mut declared_dlc = self.primary.declared_dlc;
        let mut result = self.primary.finish()?;
        result.complete = !self.hidden_failed;
        result.inventory.snapshot.complete = result.complete;
        let mut added = 0;
        let mut hidden_total = None;
        if let Some(hidden) = self.hidden {
            hidden_total = Some(hidden.received);
            excluded += hidden.excluded;
            result.pages += hidden.pages as usize;
            for record in hidden.records {
                if !result.inventory.identities.contains_key(&record.source_id) {
                    let kind = record.identities.get("content_type").map(String::as_str);
                    // Missing GOG categories use the legacy schema-5 value `game`.
                    // Count these conservatively as unclassified in the coverage summary.
                    unclassified +=
                        usize::from(hidden.unclassified_ids.contains(&record.source_id));
                    declared_dlc += usize::from(kind == Some("dlc"));
                    result
                        .inventory
                        .identities
                        .insert(record.source_id.clone(), record.identities.clone());
                    result.inventory.snapshot.games.push(record);
                    added += 1;
                }
            }
        }
        ensure!(
            result.inventory.snapshot.games.len() <= 100_000,
            AccountFailure::InvalidData
        );
        result.inventory.snapshot.warnings.push(t!(
            "connectors.gog_coverage_visible_products_hidden",
            visible = visible,
            hidden = hidden_total.map_or_else(|| "unavailable".into(), |n| n.to_string()),
            added = added,
            main_games = result
                .inventory
                .snapshot
                .games
                .iter()
                .filter(|g| g
                    .identities
                    .get("content_type")
                    .is_some_and(|v| v == "game"))
                .count()
                .saturating_sub(unclassified),
            declared_dlc = declared_dlc,
            unclassified = unclassified,
            excluded = excluded,
            hidden_failed = if self.hidden_failed {
                t!("connectors.optional_hidden_query_failed_visible")
            } else {
                " plus hiddenFlag=1"
            }
        ));
        Ok(result)
    }
}
pub fn gog(
    profile: PathBuf,
    connect: bool,
    verify: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    progress: Progress,
) -> Result<ConnectedInventory> {
    #[cfg(windows)]
    {
        use bohca_platform_windows::gog_browser::{self, Request};
        let collector = Arc::new(Mutex::new(Some(GogCoverageCollector::default())));
        let sink = collector.clone();
        let notices = progress.clone();
        gog_browser::run(
            profile,
            connect,
            false,
            verify,
            cancel,
            progress,
            move |request, json| {
                let mut locked = sink.lock().map_err(|_| AccountFailure::Unavailable)?;
                let state = locked.as_mut().ok_or(AccountFailure::InvalidData)?;
                match request {
                    Request::Account => {
                        let final_check = state.primary_done && state.hidden_done;
                        state.account(json)?;
                        if final_check {
                            return Ok(None);
                        }
                        report(
                            &notices,
                            Source::Gog,
                            AccountState::Refreshing,
                            t!("connectors.gog_account_verified_loading_owned"),
                        );
                        Ok(Some(Request::Products(1)))
                    }
                    Request::Products(page) => {
                        let next = state.visible(page, json)?;
                        report(
                            &notices,
                            Source::Gog,
                            AccountState::Refreshing,
                            &t!(
                                "connectors.validated_visible_gog_inventory_page",
                                page = page,
                                pages = state.primary.pages
                            ),
                        );
                        Ok(Some(
                            next.map_or(Request::HiddenProducts(1), Request::Products),
                        ))
                    }
                    Request::HiddenProducts(page) => {
                        let next = state.hidden(page, json)?;
                        report(
                            &notices,
                            Source::Gog,
                            AccountState::Refreshing,
                            if state.hidden_failed {
                                t!("connectors.optional_hidden_query_unavailable")
                            } else {
                                t!("connectors.validated_hidden_gog_products")
                            },
                        );
                        Ok(Some(next.map_or(Request::Account, Request::HiddenProducts)))
                    }
                }
            },
        )?;
        collector
            .lock()
            .map_err(|_| AccountFailure::Unavailable)?
            .take()
            .ok_or(AccountFailure::InvalidData)?
            .finish()
    }
    #[cfg(not(windows))]
    {
        let _ = (profile, connect, verify, cancel, progress);
        Err(AccountFailure::Unavailable.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn account(id: &str) -> String {
        serde_json::json!({"status":200,"data":{"isLoggedIn":true,"userId":id,"username":"Fixture user"}}).to_string()
    }
    fn page(n: u32, pages: u32, total: usize, ids: &[u64]) -> String {
        serde_json::json!({"status":200,"data":{"page":n,"totalPages":pages,"totalProducts":total,"products":ids.iter().map(|id|serde_json::json!({"id":id,"title":format!("Fixture {id}"),"isGame":true,"isMovie":false})).collect::<Vec<_>>()}}).to_string()
    }
    #[test]
    fn gog_all_pages_are_required_and_identity_is_checked_again() -> Result<()> {
        let mut c = GogCollector::default();
        c.account(&account("123"))?;
        assert_eq!(c.page(1, &page(1, 2, 3, &[10, 11]))?, Some(2));
        assert_eq!(c.page(2, &page(2, 2, 3, &[12]))?, None);
        c.account(&account("123"))?;
        let inventory = c.finish()?;
        assert_eq!(inventory.pages, 2);
        assert_eq!(inventory.inventory.snapshot.games.len(), 3);
        assert!(inventory.complete);
        assert!(
            inventory
                .inventory
                .snapshot
                .games
                .iter()
                .all(|g| g.launch.is_none() && g.install_path.is_none())
        );
        Ok(())
    }
    #[test]
    fn gog_partial_duplicate_inconsistent_empty_or_expired_data_is_rejected() -> Result<()> {
        let mut partial = GogCollector::default();
        partial.account(&account("123"))?;
        partial.page(1, &page(1, 2, 2, &[10]))?;
        assert!(partial.finish().is_err());
        for second in [
            page(2, 2, 2, &[10]),
            page(2, 3, 2, &[11]),
            page(2, 2, 3, &[11]),
            page(1, 2, 2, &[11]),
            "{truncated".into(),
        ] {
            let mut c = GogCollector::default();
            c.account(&account("123"))?;
            c.page(1, &page(1, 2, 2, &[10]))?;
            assert!(c.page(2, &second).is_err());
        }
        let mut c = GogCollector::default();
        assert!(
            c.account(r#"{"status":200,"data":{"isLoggedIn":false}}"#)
                .is_err()
        );
        c.account(&account("123"))?;
        assert!(c.account(&account("456")).is_err());
        assert!(c.page(1, &page(1, 1, 0, &[])).is_err());
        Ok(())
    }
    #[test]
    fn gog_product_categories_survive_and_secrets_are_not_projected_into_records() -> Result<()> {
        let mut c = GogCollector::default();
        c.account(&account("123"))?;
        c.page(1,r#"{"status":200,"data":{"page":1,"totalPages":1,"totalProducts":2,"products":[{"id":101,"title":"Expansion","category":"dlc","isGame":true,"isMovie":false,"serial":"secret-fixture"},{"id":102,"title":"Movie","isGame":false,"isMovie":true}]}}"#)?;
        let result = c.finish()?;
        assert_eq!(result.inventory.snapshot.games.len(), 1);
        assert_eq!(
            result.inventory.snapshot.games[0].identities["content_type"],
            "dlc"
        );
        assert!(
            !serde_json::to_string(&result.inventory.snapshot.games)?.contains("secret-fixture")
        );
        Ok(())
    }
    #[test]
    fn hidden_pages_are_staged_deduplicated_and_require_final_identity_check() -> Result<()> {
        let mut c = GogCoverageCollector::default();
        c.account(&account("123"))?;
        c.visible(1, &page(1, 1, 2, &[10, 11]))?;
        assert_eq!(c.hidden(1, &page(1, 2, 3, &[10, 12]))?, Some(2));
        assert_eq!(c.hidden(2, &page(2, 2, 3, &[13]))?, None);
        c.account(&account("123"))?;
        let result = c.finish()?;
        assert_eq!(result.inventory.snapshot.games.len(), 4);
        assert_eq!(result.pages, 3);
        assert!(result.inventory.snapshot.warnings[0].contains("hidden-only additions 2"));
        let mut c = GogCoverageCollector::default();
        c.account(&account("123"))?;
        c.visible(1, &page(1, 1, 1, &[10]))?;
        c.hidden(1, &page(1, 1, 1, &[12]))?;
        assert!(c.account(&account("456")).is_err());
        assert!(c.finish().is_err());
        Ok(())
    }
    #[test]
    fn empty_hidden_is_valid_and_optional_failure_discards_all_staged_hidden_rows() -> Result<()> {
        for failure in [None, Some("{truncated"), Some(r#"{"status":403}"#)] {
            let mut c = GogCoverageCollector::default();
            c.account(&account("123"))?;
            c.visible(1, &page(1, 1, 1, &[10]))?;
            if let Some(failure) = failure {
                c.hidden(1, &page(1, 2, 2, &[12]))?;
                c.hidden(2, failure)?;
            } else {
                c.hidden(1, &page(1, 0, 0, &[]))?;
            }
            c.account(&account("123"))?;
            let result = c.finish()?;
            assert_eq!(result.inventory.snapshot.games.len(), 1);
            assert_eq!(result.complete, failure.is_none());
            assert!(
                result.inventory.snapshot.warnings[0].contains(if failure.is_some() {
                    "hidden products unavailable"
                } else {
                    "hidden products 0"
                })
            );
        }
        Ok(())
    }
}
