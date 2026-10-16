//! Explicit account operations. No automatic startup network or credential-store scraping.
use super::*;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::Duration,
};
pub type Progress = Arc<dyn Fn(AccountProgress) + Send + Sync>;
fn report(progress: &Progress, source: Source, state: AccountState, message: &str) {
    progress(AccountProgress {
        source,
        state,
        message: message.into(),
    });
}

#[derive(Deserialize)]
struct LegendaryStatus {
    account: String,
    games_available: usize,
}
fn status(
    helper: &bohca_platform_windows::legendary::VerifiedHelper,
    cancel: &AtomicBool,
) -> Result<LegendaryStatus> {
    let bytes = helper.run(
        &["status", "--json"],
        false,
        Duration::from_secs(120),
        cancel,
    )?;
    let value: LegendaryStatus =
        serde_json::from_slice(&bytes).map_err(|_| AccountFailure::InvalidData)?;
    ensure!(
        !value.account.trim().is_empty()
            && !value.account.starts_with('<')
            && value.account.len() <= 128
            && !value.account.chars().any(char::is_control),
        AccountFailure::Expired
    );
    ensure!(
        value.games_available <= 100_000,
        AccountFailure::InvalidData
    );
    Ok(value)
}
pub fn epic(
    path: &Path,
    connect: bool,
    cancel: &AtomicBool,
    progress: &Progress,
) -> Result<ConnectedInventory> {
    report(
        progress,
        Source::Epic,
        AccountState::Connecting,
        "Verifying official Legendary executable origin/version",
    );
    let helper = bohca_platform_windows::legendary::VerifiedHelper::open(path)?;
    let version = helper.run(&["--version"], false, Duration::from_secs(15), cancel)?;
    ensure!(
        std::str::from_utf8(&version)
            .is_ok_and(|s| s.contains(bohca_platform_windows::legendary::VERSION)),
        "Legendary version mismatch"
    );
    if connect {
        report(
            progress,
            Source::Epic,
            AccountState::NeedsUserAction,
            "Complete Epic sign-in in Legendary's own window/console. BOHCA never requests your password/code.",
        );
        helper.run(&["auth"], true, Duration::from_secs(600), cancel)?;
    }
    report(
        progress,
        Source::Epic,
        AccountState::Refreshing,
        "Verifying the helper's online account identity",
    );
    let before = status(&helper, cancel)?;
    report(
        progress,
        Source::Epic,
        AccountState::Refreshing,
        "Retrieving fresh Legendary inventory; upstream handles library cursors",
    );
    let bytes = helper.run(
        &["list", "--json", "--include-non-installable"],
        false,
        Duration::from_secs(300),
        cancel,
    )?;
    let mut inventory = account_import::parse(Source::Epic, &bytes, cancel)?;
    let after = status(&helper, cancel)?;
    ensure!(
        before.account == after.account,
        "Epic helper account changed during sync; disconnect before switching accounts"
    );
    ensure!(
        inventory.snapshot.games.len() >= before.games_available
            && inventory.snapshot.games.len() >= after.games_available,
        AccountFailure::InvalidData
    );
    inventory.snapshot.scope = SnapshotScope::Account;
    inventory.snapshot.complete = false;
    inventory.snapshot.warnings=vec!["Helper-managed online sync. Legendary reports completion; provider-wide completeness, excluded platform content and immutable Epic account ID are not exposed by this CLI. Historical positives are never revoked.".into()];
    // The helper exposes a verified display name, not the immutable Epic account ID.
    // Preserve this limitation in identity_kind and require explicit scope switching.
    let key = format!("epic-helper:{}", before.account);
    Ok(ConnectedInventory {
        inventory,
        account_key: key,
        label: before.account,
        mode: ConnectionMode::Legendary,
        identity_kind: "helper_display_name".into(),
        pages: 0,
        complete: false,
    })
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
            .context("GOG account response is missing required fields")?;
        ensure!(account.is_logged_in, AccountFailure::Expired);
        let id = account.user_id.context("GOG account ID missing")?;
        let name = account.username.context("GOG username missing")?;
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
                "GOG account changed during inventory retrieval; previous library preserved"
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
                && (1..=500).contains(&page.total_pages)
                && page.page <= page.total_pages
                && page.total_products <= 100_000
                && page.products.len() <= 1000,
            AccountFailure::InvalidData
        );
        if requested == 1 {
            self.pages = page.total_pages;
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
                "Duplicate GOG product ID across inventory pages; previous library preserved"
            );
            ensure!(
                product.is_game.is_some() && product.is_movie.is_some(),
                AccountFailure::InvalidData
            );
            if product.is_movie == Some(true) || product.is_game == Some(false) {
                continue;
            }
            let kind = match product.category.as_deref() {
                Some("dlc") => "dlc",
                Some("demo") => "demo",
                Some("soundtrack") => "soundtrack",
                Some("bundle") => "bundle",
                _ => "game",
            };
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
                self.received == self.total && !self.records.is_empty(),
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
        let collector = Arc::new(Mutex::new(Some(GogCollector::default())));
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
                        let final_check = state.identity.is_some();
                        state.account(json)?;
                        if final_check {
                            return Ok(None);
                        }
                        report(
                            &notices,
                            Source::Gog,
                            AccountState::Refreshing,
                            "GOG account verified; loading owned products page 1",
                        );
                        Ok(Some(Request::Products(1)))
                    }
                    Request::Products(page) => {
                        let next = state.page(page, json)?;
                        report(
                            &notices,
                            Source::Gog,
                            AccountState::Refreshing,
                            &format!("Validated GOG inventory page {page}/{}", state.pages),
                        );
                        Ok(Some(next.map_or(Request::Account, Request::Products)))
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
}
