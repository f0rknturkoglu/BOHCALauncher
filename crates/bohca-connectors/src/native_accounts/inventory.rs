//! Bounded native account inventories, staged completely before database writes.
use super::*;
mod catalog;
use anyhow::Context;
use bohca_core::{
    ConnectedInventory, ConnectionMode, DiscoveredGame, ManualAccountInventory, Snapshot,
    SnapshotScope, now,
};
use std::collections::HashSet;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

pub fn sync(
    source: Source,
    profile: PathBuf,
    interactive: bool,
    market: String,
    cancel: Arc<AtomicBool>,
) -> Result<ConnectedInventory> {
    ensure!(
        matches!(source, Source::Amazon | Source::Xbox) && profile.is_absolute(),
        "Unsupported inventory source"
    );
    ensure!(
        market.len() == 2 && market.bytes().all(|b| b.is_ascii_uppercase()),
        "Choose a two-letter Store market"
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        // Interactive surfaces have their own ten-minute deadline. Network work
        // afterwards is individually timed and bounded by page/record limits.
        let client = Client {
            http: reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(30))
                .user_agent(concat!("BOHCA/", env!("CARGO_PKG_VERSION")))
                .build()?,
            cancel,
        };
        if source == Source::Amazon {
            amazon_library(&client, profile, interactive).await
        } else {
            xbox_library(&client, profile, &market).await
        }
    })
}

fn make_inventory(
    source: Source,
    identity: Identity,
    games: Vec<DiscoveredGame>,
    pages: usize,
    warnings: Vec<String>,
) -> Result<ConnectedInventory> {
    validate(&identity)?;
    ensure!(
        (!games.is_empty() || source == Source::Xbox) && games.len() <= 100_000,
        "No positively verified games returned; previous library retained"
    );
    let identities = games
        .iter()
        .map(|g| (g.source_id.clone(), g.identities.clone()))
        .collect();
    Ok(ConnectedInventory {
        inventory: ManualAccountInventory {
            snapshot: Snapshot {
                source,
                scope: SnapshotScope::Account,
                complete: true,
                warnings,
                games,
            },
            identities,
        },
        account_key: format!("{}:{}", source.key(), identity.id),
        label: identity.label,
        mode: if source == Source::Amazon {
            ConnectionMode::AmazonNative
        } else {
            ConnectionMode::XboxStore
        },
        identity_kind: "provider_id".into(),
        pages,
        complete: true,
    })
}
fn game(
    id: String,
    title: String,
    owned: bool,
    subscription: bool,
    content_type: &str,
) -> Result<DiscoveredGame> {
    ensure!(
        !id.is_empty()
            && id.len() <= 128
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.:".contains(&b)),
        AccountFailure::InvalidData
    );
    ensure!(
        !title.trim().is_empty() && title.len() <= 2048 && !title.chars().any(char::is_control),
        AccountFailure::InvalidData
    );
    let identities = BTreeMap::from([
        ("product_id".into(), id.clone()),
        ("content_type".into(), content_type.into()),
    ]);
    Ok(DiscoveredGame {
        source_id: id,
        title,
        owned,
        subscription,
        identities,
        install_path: None,
        executable: None,
        launch: None,
        imported_playtime_seconds: None,
    })
}
/// Amazon entitlement rows are only positive when the provider explicitly
/// reports `LIVE`. Missing, null or non-string state is malformed provider
/// data and must never fabricate ownership; unknown non-live semantics are
/// rejected conservatively so a later successful sync can re-establish truth.
const AMAZON_NON_LIVE_STATES: [&str; 7] = [
    "CANCELLED",
    "CANCELED",
    "EXPIRED",
    "REVOKED",
    "PENDING",
    "PENDING_ACTIVATION",
    "NOT_ENTITLED",
];
fn amazon_entitlement_state(row: &Value) -> Result<bool> {
    let state = row
        .get("state")
        .and_then(Value::as_str)
        .ok_or(AccountFailure::InvalidData)?;
    if state == "LIVE" {
        return Ok(true);
    }
    ensure!(
        AMAZON_NON_LIVE_STATES.contains(&state),
        AccountFailure::InvalidData
    );
    Ok(false)
}
#[derive(Default)]
struct AmazonCollector {
    games: BTreeMap<String, DiscoveredGame>,
    cursors: HashSet<String>,
    pages: usize,
    rows: usize,
    ignored: usize,
}
impl AmazonCollector {
    fn page(&mut self, value: &Value) -> Result<Option<String>> {
        self.pages += 1;
        ensure!(self.pages <= 500, AccountFailure::InvalidData);
        let rows = value
            .get("entitlements")
            .and_then(Value::as_array)
            .ok_or(AccountFailure::InvalidData)?;
        self.rows += rows.len();
        ensure!(
            rows.len() <= 2000 && self.rows <= 100_000,
            AccountFailure::InvalidData
        );
        for row in rows {
            let product = row.get("product").ok_or(AccountFailure::InvalidData)?;
            // Full requests (syncPoint=null) may still carry tombstones. They
            // never authorize removal of historical ownership observations.
            if !amazon_entitlement_state(row)? {
                self.ignored += 1;
                continue;
            }
            let id = field(product, "/id")?;
            let title = field(product, "/title")?;
            let candidate = game(id.clone(), title, true, false, "game")?;
            if let Some(previous) = self.games.get(&id) {
                ensure!(
                    previous.title == candidate.title,
                    "Conflicting Amazon products across pages"
                );
            }
            self.games.insert(id, candidate);
        }
        let next = match value.get("nextToken") {
            None | Some(Value::Null) => None,
            Some(Value::String(v)) if v.is_empty() => None,
            Some(Value::String(v)) if v.len() <= 8192 => Some(v.clone()),
            _ => return Err(AccountFailure::InvalidData.into()),
        };
        if let Some(next) = &next {
            ensure!(
                self.cursors.insert(next.clone()),
                "Repeated Amazon continuation; previous library retained"
            );
        }
        Ok(next)
    }
}
async fn amazon_library(
    client: &Client,
    profile: PathBuf,
    interactive: bool,
) -> Result<ConnectedInventory> {
    let name = slot(Source::Amazon, &profile)?;
    let saved = if interactive {
        None
    } else {
        Some(
            serde_json::from_str::<Saved>(
                &platform::read_secret(&name)?.ok_or(AccountFailure::Expired)?,
            )
            .map_err(|_| AccountFailure::InvalidData)?,
        )
    };
    let session = amazon(client, profile, saved.as_ref())
        .await
        .context("Amazon account connection failed")?;
    ensure!(
        !session.serial.is_empty(),
        "Reconnect Amazon once to enable live library sync for this BOHCA session"
    );
    validate(&session.identity)?;
    // Persist the verified rotation before a later library/network failure.
    platform::save_secret(
        &name,
        &serde_json::to_string(&Saved {
            refresh: session.refresh,
            id: session.identity.id.clone(),
            serial: session.serial.clone(),
        })?,
    )?;
    let hardware = format!("{:X}", Sha256::digest(session.serial.as_bytes()));
    let mut collector = AmazonCollector::default();
    let mut cursor = None::<String>;
    loop {
        let body = json!({"Operation":"GetEntitlements","clientId":"Sonic","syncPoint":null,"nextToken":cursor,"maxResults":50,"productIdFilter":null,"keyId":"d5dc8b8b-86c8-4fc4-ae93-18c0def5314d","hardwareHash":hardware});
        let value:Value=client.json(client.http.post("https://gaming.amazon.com/api/distribution/entitlements").header(reqwest::header::USER_AGENT,AMAZON_LIBRARY_AGENT).header("UserAgent",AMAZON_LIBRARY_AGENT).header("Content-Type","application/json").header("Content-Encoding","amz-1.0").header("X-Amz-Target","com.amazon.animusdistributionservice.entitlement.AnimusEntitlementsService.GetEntitlements").header("x-amzn-token",&session.access).body(serde_json::to_vec(&body)?)).await.with_context(||format!("Amazon live library request failed on page {}",collector.pages+1))?;
        cursor = collector.page(&value).with_context(|| {
            format!(
                "Amazon live library validation failed on page {}",
                collector.pages
            )
        })?;
        if cursor.is_none() {
            break;
        }
    }
    let after: Value = client
        .json(
            client
                .http
                .get("https://api.amazon.com/user/profile")
                .bearer_auth(&session.access),
        )
        .await
        .context("Amazon final account verification failed")?;
    ensure!(
        field(&after, "/user_id")? == session.identity.id,
        AccountFailure::InvalidData
    );
    make_inventory(
        Source::Amazon,
        session.identity,
        collector.games.into_values().collect(),
        collector.pages,
        vec![],
    )
}

fn fragment(uri: &str, expected_state: &str) -> Result<BTreeMap<String, String>> {
    ensure!(
        native_auth::is_callback(Source::Xbox, uri),
        "Microsoft sign-in returned an unexpected callback address"
    );
    let uri = Url::parse(uri).map_err(|_| AccountFailure::InvalidData)?;
    // Live adds locale/version metadata to its registered desktop return,
    // e.g. ?lc=1033#access_token=... . It is not an OAuth response query.
    // Accept only bounded numeric metadata, never credentials/state here.
    let mut query_fields = HashSet::new();
    for (key, value) in uri.query_pairs() {
        ensure!(
            matches!(key.as_ref(), "lc" | "vv")
                && !value.is_empty()
                && value.len() <= 10
                && value.bytes().all(|b| b.is_ascii_digit())
                && query_fields.insert(key.into_owned()),
            "Microsoft sign-in callback contains unexpected or repeated query parameters"
        );
    }
    let mut fields = BTreeMap::new();
    for (k, v) in url::form_urlencoded::parse(
        uri.fragment()
            .context("Microsoft sign-in callback has no OAuth response fragment")?
            .as_bytes(),
    ) {
        ensure!(
            fields.insert(k.into_owned(), v.into_owned()).is_none(),
            "Microsoft sign-in callback repeats an OAuth response field"
        );
    }
    if let Some(error) = fields.get("error") {
        // Fixed categories only: error_description can contain private data.
        let category = match error.as_str() {
            "access_denied" => "access denied",
            "invalid_scope" => "requested Store scope rejected",
            "invalid_request" => "sign-in request rejected",
            "unauthorized_client" => "Store client not authorized",
            "server_error" | "temporarily_unavailable" => {
                "Microsoft sign-in temporarily unavailable"
            }
            _ => "provider rejected sign-in",
        };
        return Err(anyhow::Error::new(AccountFailure::Expired).context(category));
    }
    let returned_state = fields
        .get("state")
        .context("Microsoft sign-in callback did not return the requested state")?;
    ensure!(
        returned_state == expected_state,
        "Microsoft sign-in callback state does not match this operation"
    );
    Ok(fields)
}
fn timestamp(value: &str) -> Result<i64> {
    OffsetDateTime::parse(value, &Rfc3339)
        .map(|t| t.unix_timestamp())
        .map_err(|_| AccountFailure::InvalidData.into())
}
fn store_id(value: &str) -> bool {
    value.len() == 12 && value.bytes().all(|b| b.is_ascii_alphanumeric())
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoreItem {
    #[serde(alias = "ProductId")]
    product_id: String,
    #[serde(alias = "ProductKind", alias = "productType", alias = "ProductType")]
    product_kind: String,
    #[serde(alias = "Status")]
    status: String,
    #[serde(alias = "OwnershipType")]
    ownership_type: String,
    #[serde(alias = "StartDate")]
    start_date: String,
    #[serde(alias = "EndDate")]
    end_date: String,
    #[serde(default, alias = "SkuType")]
    sku_type: Option<String>,
    #[serde(default, alias = "AcquisitionType")]
    acquisition_type: Option<String>,
    #[serde(default, alias = "SatisfiedByProductIds")]
    satisfied_by_product_ids: Option<Vec<String>>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StorePage {
    #[serde(alias = "Items")]
    items: Vec<Value>,
    #[serde(default, alias = "ContinuationToken")]
    continuation_token: Option<String>,
}
fn json_type(value: Option<&Value>) -> &'static str {
    match value {
        None => "missing",
        Some(Value::Null) => "null",
        Some(Value::Bool(_)) => "boolean",
        Some(Value::Number(_)) => "number",
        Some(Value::String(_)) => "string",
        Some(Value::Array(_)) => "array",
        Some(Value::Object(_)) => "object",
    }
}
fn parse_store_page(value: Value) -> Result<StorePage> {
    // Diagnostic shape includes only fixed field names and JSON types. Never
    // include response values, identifiers, tickets or the provider's error body.
    let shape = format!(
        "items={}, Items={}, continuationToken={}, ContinuationToken={}",
        json_type(value.get("items")),
        json_type(value.get("Items")),
        json_type(value.get("continuationToken")),
        json_type(value.get("ContinuationToken"))
    );
    let page:StorePage=serde_json::from_value(value).map_err(|_|anyhow::anyhow!("Xbox Store collection response has an unsupported schema ({shape}); previous library retained"))?;
    ensure!(
        page.continuation_token
            .as_ref()
            .is_none_or(|v| v.len() <= 8192),
        "Xbox Store continuation exceeds the supported limit"
    );
    Ok(page)
}
fn parse_store_item(value: Value) -> Result<StoreItem> {
    let fields = [
        ("productId", "ProductId"),
        ("productKind", "ProductKind"),
        ("productType", "ProductType"),
        ("status", "Status"),
        ("ownershipType", "OwnershipType"),
        ("startDate", "StartDate"),
        ("endDate", "EndDate"),
        ("skuType", "SkuType"),
        ("acquisitionType", "AcquisitionType"),
        ("satisfiedByProductIds", "SatisfiedByProductIds"),
    ];
    let shape = fields
        .iter()
        .map(|(camel, pascal)| {
            format!(
                "{camel}={}/{}",
                json_type(value.get(*camel)),
                json_type(value.get(*pascal))
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    let item: StoreItem = serde_json::from_value(value).map_err(|_| {
        anyhow::anyhow!(
            "Xbox Store license row has an unsupported schema ({shape}); previous library retained"
        )
    })?;
    ensure!(
        store_id(&item.product_id),
        "Xbox Store license productId is not a supported 12-character Store ID; previous library retained"
    );
    Ok(item)
}
impl StoreItem {
    fn active(&self, at: i64) -> Result<bool> {
        Ok(self.status.eq_ignore_ascii_case("Active")
            && self
                .ownership_type
                .eq_ignore_ascii_case("OwnedByBeneficiary")
            && timestamp(&self.start_date)
                .context("Xbox Store license startDate is not a supported timestamp")?
                <= at
            && timestamp(&self.end_date)
                .context("Xbox Store license endDate is not a supported timestamp")?
                > at)
    }
    fn perpetual(&self, at: i64) -> Result<bool> {
        Ok(self.active(at)?
            && self
                .sku_type
                .as_deref()
                .is_some_and(|v| v.eq_ignore_ascii_case("Full"))
            && self.end_date.starts_with("9999-")
            && !self
                .acquisition_type
                .as_deref()
                .is_some_and(|v| v.eq_ignore_ascii_case("Recurring"))
            && self
                .satisfied_by_product_ids
                .as_ref()
                .is_none_or(Vec::is_empty))
    }
}
async fn xbox_library(
    client: &Client,
    profile: PathBuf,
    market: &str,
) -> Result<ConnectedInventory> {
    let state = nonce();
    let mut start = Url::parse("https://login.live.com/oauth20_authorize.srf")?;
    start.query_pairs_mut().extend_pairs([
        ("client_id", "0000000048093EE3"),
        ("response_type", "token"),
        ("scope", "service::collections.mp.microsoft.com::MBI_SSL"),
        ("redirect_uri", XBOX_RETURN),
        ("state", &state),
    ]);
    let uri = native_auth::run(
        Source::Xbox,
        profile,
        Some(start.into()),
        client.cancel.clone(),
    )?;
    let auth = fragment(&uri, &state).context("Xbox sign-in callback validation failed")?;
    let ticket = auth
        .get("access_token")
        .filter(|s| !s.is_empty() && s.len() <= 16384 && !s.chars().any(char::is_control))
        .context("Xbox sign-in did not return a valid Store access ticket")?;
    let id = auth
        .get("user_id")
        .ok_or_else(|| {
            anyhow::anyhow!("Store sign-in did not identify the account; previous library retained")
        })?
        .clone();
    let identity = Identity {
        label: format!("Microsoft Store {id}"),
        id,
    };
    validate(&identity).context("Xbox sign-in returned an unsupported account identifier")?;
    let mut items = Vec::<StoreItem>::new();
    let mut cursors = HashSet::new();
    let mut continuation = None::<String>;
    let mut pages = 0;
    loop {
        pages += 1;
        ensure!(pages <= 100, AccountFailure::InvalidData);
        let value=client.post("https://collections.mp.microsoft.com/v7.0/collections/query",json!({"maxPageSize":100,"market":market,"productTypes":["Game","Durable","Application","Pass"],"continuationToken":continuation,"beneficiaries":[{"identitytype":"msa","identityValue":ticket,"localTicketReference":"1"}]})).await.with_context(||format!("Xbox Store collection request failed on page {pages}"))?;
        let page = parse_store_page(value)
            .with_context(|| format!("Xbox Store collection page {pages}"))?;
        let rows = page.items;
        ensure!(
            rows.len() <= 1000 && items.len() + rows.len() <= 100_000,
            AccountFailure::InvalidData
        );
        for (index, row) in rows.into_iter().enumerate() {
            let item = parse_store_item(row).with_context(|| {
                format!("Xbox Store collection page {pages}, row {}", index + 1)
            })?;
            items.push(item);
        }
        continuation = page.continuation_token.filter(|v| !v.is_empty());
        if let Some(next) = &continuation {
            ensure!(cursors.insert(next.clone()), "Repeated Store continuation");
        } else {
            break;
        }
    }
    let at = now();
    let mut owned = HashSet::new();
    let mut pass_until = 0;
    for item in &items {
        if item.product_kind == "Pass"
            && matches!(item.product_id.as_str(), "CFQ7TTC0KGQ8" | "CFQ7TTC0KHS0")
            && item.active(at)?
        {
            pass_until = pass_until.max(timestamp(&item.end_date)?);
        }
        if matches!(
            item.product_kind.as_str(),
            "Game" | "Durable" | "Application"
        ) && item.perpetual(at)?
        {
            owned.insert(item.product_id.clone());
        }
    }
    let mut subscriptions = HashSet::new();
    if pass_until > at {
        let rows: Vec<Value> = client
            .json(
                client
                    .http
                    .get("https://catalog.gamepass.com/sigls/v2")
                    .query(&[
                        ("id", "fdd9e2a7-0fee-49f6-ad69-4354098401ff"),
                        ("language", "en-us"),
                        ("market", market),
                    ]),
            )
            .await
            .context("Xbox Game Pass PC catalog request failed")?;
        ensure!(
            rows.first()
                .and_then(|v| v.get("siglId"))
                .and_then(Value::as_str)
                == Some("fdd9e2a7-0fee-49f6-ad69-4354098401ff")
                && rows.len() <= 5000,
            "Xbox Game Pass PC catalog metadata is missing or does not match the requested catalog; previous library retained"
        );
        for row in rows.into_iter().skip(1) {
            let id =
                field(&row, "/id").context("Xbox Game Pass PC catalog entry has no product ID")?;
            ensure!(
                store_id(&id) && subscriptions.insert(id),
                "Xbox Game Pass PC catalog contains invalid or duplicate product IDs; previous library retained"
            );
        }
        ensure!(
            !subscriptions.is_empty(),
            "Xbox Game Pass PC catalog is empty; previous library retained"
        );
    }
    let mut ids: Vec<_> = owned.union(&subscriptions).cloned().collect();
    ids.sort();
    let mut resolved = catalog::Catalog::default();
    for (batch_number, batch) in ids.chunks(20).enumerate() {
        let response = catalog::fetch(client, market, batch)
            .await
            .with_context(|| format!("Xbox Store catalog batch {}", batch_number + 1))?;
        resolved.accept(batch, &response)?;
        // A batch can omit individual, otherwise resolvable products. Retry
        // only those IDs once in the same market; never fabricate a title or
        // change the user's selected market to make coverage look complete.
        for id in resolved.missing(batch) {
            let single = vec![id];
            let response = catalog::fetch(client, market, &single)
                .await
                .context("Xbox Store missing-product retry")?;
            resolved.accept(&single, &response)?;
        }
    }
    let unresolved = resolved.missing(&ids).len();
    let excluded = resolved.excluded_count();
    let mut games = Vec::new();
    for product in resolved.products.into_values() {
        let subscribed = subscriptions.contains(&product.id);
        let mut record = game(
            product.id.clone(),
            product.title,
            owned.contains(&product.id),
            subscribed,
            if product.dlc { "dlc" } else { "game" },
        )?;
        if subscribed {
            record.identities.insert(
                "subscription_valid_until".into(),
                pass_until.min(at + 86400).to_string(),
            );
            record.identities.insert(
                "subscription_account".into(),
                format!("xbox:{}", identity.id),
            );
        }
        games.push(record);
    }
    ensure!(
        !games.is_empty() || unresolved == 0,
        "Xbox account verified, but none of the requested game titles could be resolved for this Store region; previous library retained"
    );
    let mut warnings = vec![format!(
        "Store coverage: direct perpetual Full licenses; {excluded} non-game products excluded. PC Game Pass/Ultimate access is a time-bounded catalog observation, not ownership. Other subscription tiers, sharing, console-only catalogs and EA/Ubisoft client licensing are not inferred."
    )];
    if unresolved > 0 {
        warnings.push(format!("Xbox catalog coverage is partial: {unresolved} products were omitted or have no localized title after individual retry. Resolved games imported; previous ownership and subscription observations retained. Retry later or check the Microsoft Store region."));
    }
    let mut result = make_inventory(Source::Xbox, identity, games, pages, warnings)?;
    result.complete = unresolved == 0;
    result.inventory.snapshot.complete = result.complete;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn microsoft_desktop_callback_accepts_only_documented_numeric_locale_metadata() -> Result<()> {
        let base = "https://login.live.com/oauth20_desktop.srf";
        for query in ["", "?lc=1033", "?lc=1055&vv=1550"] {
            let fields = fragment(
                &format!("{base}{query}#access_token=fixture&state=operation&user_id=123"),
                "operation",
            )?;
            assert_eq!(
                fields.get("access_token").map(String::as_str),
                Some("fixture")
            );
        }
        for query in [
            "?lc=1033&lc=1055",
            "?lc=invalid",
            "?state=operation",
            "?access_token=fixture",
            "?redirect_uri=https%3A%2F%2Fevil.example",
        ] {
            assert!(
                fragment(
                    &format!("{base}{query}#access_token=fixture&state=operation"),
                    "operation"
                )
                .is_err()
            );
        }
        assert!(
            fragment(
                &format!("{base}?lc=1033#access_token=fixture&state=other"),
                "operation"
            )
            .is_err()
        );
        assert!(
            fragment(
                &format!("{base}?lc=1033#access_token=fixture&state=operation&state=operation"),
                "operation"
            )
            .is_err()
        );
        let denied = fragment(
            &format!("{base}?lc=1033#error=access_denied&error_description=private-fixture"),
            "operation",
        )
        .err()
        .context("Denial fixture should fail")?;
        assert!(!format!("{denied:#}").contains("private-fixture"));
        Ok(())
    }
    #[test]
    fn store_response_accepts_pascal_fields_and_nullable_optional_license_fields() -> Result<()> {
        let raw = json!({"ProductId":"9NPDN9R45JX4","ProductKind":"Game","Status":"Active","OwnershipType":"OwnedByBeneficiary","SkuType":"Full","StartDate":"2015-09-22T19:22:51.2068724+00:00","EndDate":"9999-12-31T23:59:59.9999999+00:00","AcquisitionType":null,"SatisfiedByProductIds":null});
        let page = parse_store_page(json!({"Items":[raw],"ContinuationToken":null}))?;
        assert!(page.continuation_token.is_none());
        let item = parse_store_item(page.items[0].clone())?;
        assert!(item.perpetual(1_800_000_000)?);
        let mut missing_sku = page.items[0].clone();
        missing_sku["SkuType"] = Value::Null;
        assert!(!parse_store_item(missing_sku)?.perpetual(1_800_000_000)?);
        let mut shared = page.items[0].clone();
        shared["SatisfiedByProductIds"] = json!(["CFQ7TTC0KGQ8"]);
        assert!(!parse_store_item(shared)?.perpetual(1_800_000_000)?);
        Ok(())
    }
    #[test]
    fn store_schema_diagnostics_never_include_response_values_or_accept_partial_pages() -> Result<()>
    {
        assert!(parse_store_page(json!({"Items":null})).is_err());
        assert!(parse_store_page(json!({"items":[],"Items":[]})).is_err());
        assert!(parse_store_page(json!({"items":[],"continuationToken":false})).is_err());
        assert!(
            parse_store_page(json!({"items":[],"continuationToken":"next"}))?
                .continuation_token
                .is_some()
        );
        let malformed = json!({"ProductId":"secret-fixture-must-not-appear","Status":[],"unknown":"secret-fixture-must-not-appear"});
        let error = parse_store_item(malformed)
            .err()
            .context("Malformed fixture should fail")?;
        let message = format!("{error:#}");
        assert!(message.contains("status=missing/array"));
        assert!(!message.contains("secret-fixture"));
        Ok(())
    }
    #[test]
    fn amazon_rejects_partial_schema_conflicts_and_repeated_pages() -> Result<()> {
        let mut c = AmazonCollector::default();
        let first = json!({"entitlements":[{"state":"LIVE","product":{"id":"game-1","title":"Fixture"}}],"nextToken":"next"});
        assert_eq!(c.page(&first)?, Some("next".into()));
        assert!(c.page(&first).is_err());
        assert!(
            AmazonCollector::default()
                .page(&json!({"error":"denied"}))
                .is_err()
        );
        let mut c = AmazonCollector::default();
        c.page(&first)?;
        assert!(
            c.page(&json!({"entitlements":[{"state":"LIVE","product":{"id":"game-1","title":"Wrong"}}]}))
                .is_err()
        );
        Ok(())
    }
    #[test]
    fn amazon_requires_explicit_live_state_and_never_fabricates_ownership() -> Result<()> {
        let live =
            json!({"entitlements":[{"state":"LIVE","product":{"id":"game-live","title":"Owned"}}]});
        let mut c = AmazonCollector::default();
        c.page(&live)?;
        assert_eq!(c.games.len(), 1);
        assert!(c.games.contains_key("game-live"));
        assert_eq!(c.ignored, 0);
        // Known non-live tombstones are skipped, not treated as ownership.
        let mut c = AmazonCollector::default();
        c.page(&json!({"entitlements":[
            {"state":"CANCELLED","product":{"id":"gone","title":"Cancelled"}},
            {"state":"EXPIRED","product":{"id":"old","title":"Expired"}},
            {"state":"PENDING","product":{"id":"soon","title":"Pending"}},
            {"state":"LIVE","product":{"id":"kept","title":"Kept"}}
        ]}))?;
        assert_eq!(c.games.len(), 1);
        assert!(c.games.contains_key("kept"));
        assert_eq!(c.ignored, 3);
        // Missing, null and malformed state are invalid provider data, not ownership.
        for row in [
            json!({"product":{"id":"game-x","title":"No state"}}),
            json!({"state":null,"product":{"id":"game-x","title":"Null state"}}),
            json!({"state":7,"product":{"id":"game-x","title":"Number state"}}),
            json!({"state":{"kind":"LIVE"},"product":{"id":"game-x","title":"Object state"}}),
            json!({"state":"LIVE ","product":{"id":"game-x","title":"Padded state"}}),
            json!({"state":"SOMETHING_NEW","product":{"id":"game-x","title":"Unknown state"}}),
        ] {
            let mut c = AmazonCollector::default();
            let mut page = json!({"entitlements":[row]});
            assert!(c.page(&page).is_err());
            // An empty but structurally valid page is accepted and yields no games.
            page = json!({"entitlements":[]});
            let mut empty = AmazonCollector::default();
            assert_eq!(empty.page(&page)?, None);
            assert!(empty.games.is_empty());
        }
        Ok(())
    }
    #[test]
    fn amazon_invalid_or_conflicting_rows_abort_before_any_commit_and_preserve_history()
    -> Result<()> {
        // A partially invalid page is rejected as a whole; nothing is staged.
        let mut collector = AmazonCollector::default();
        assert!(
            collector
                .page(&json!({"entitlements":[
                    {"state":"LIVE","product":{"id":"good","title":"Good"}},
                    {"product":{"id":"bad","title":"Missing state"}}
                ]}))
                .is_err()
        );
        // Conflicting duplicate product IDs across pages are rejected.
        let mut collector = AmazonCollector::default();
        collector.page(
            &json!({"entitlements":[{"state":"LIVE","product":{"id":"dup","title":"One"}}]}),
        )?;
        assert!(
            collector
                .page(
                    &json!({"entitlements":[{"state":"LIVE","product":{"id":"dup","title":"Two"}}]})
                )
                .is_err()
        );
        // A structurally valid empty result is not evidence of an empty library:
        // make_inventory rejects it so historical ownership is never revoked.
        let identity = Identity {
            id: "amazon-fixture".into(),
            label: "Amazon Fixture".into(),
        };
        let empty = make_inventory(Source::Amazon, identity, vec![], 1, vec![]);
        assert!(empty.is_err());
        Ok(())
    }
    #[test]
    fn rentals_expired_and_subscription_grants_are_not_permanent_ownership() -> Result<()> {
        let raw = json!({"productId":"9NPDN9R45JX4","productKind":"Game","status":"Active","ownershipType":"OwnedByBeneficiary","skuType":"Full","startDate":"2020-01-01T00:00:00Z","endDate":"9999-12-31T23:59:59Z"});
        let item: StoreItem = serde_json::from_value(raw.clone())?;
        assert!(item.perpetual(1_800_000_000)?);
        for (key, value) in [
            ("skuType", "Trial"),
            ("acquisitionType", "Recurring"),
            ("endDate", "2021-01-01T00:00:00Z"),
            ("status", "Revoked"),
            ("ownershipType", "Other"),
        ] {
            let mut raw = raw.clone();
            raw[key] = json!(value);
            let item: StoreItem = serde_json::from_value(raw)?;
            assert!(!item.perpetual(1_800_000_000)?);
        }
        assert!(
            fragment(
                "https://login.live.com/oauth20_desktop.srf#state=wrong&access_token=fixture",
                "expected"
            )
            .is_err()
        );
        Ok(())
    }
}
