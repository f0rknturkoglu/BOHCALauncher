//! Independently implemented protocol adapter, informed by the MIT egs-api-rs
//! API descriptions. The user explicitly authorized its shared compatibility
//! OAuth client. This is unofficial interoperability, not a BOHCA-issued client.
use super::*;
use bohca_core::t;
use bohca_metadata::Told as _;
use serde::de::DeserializeOwned;
use std::{collections::HashMap, sync::atomic::Ordering, time::Duration};
pub(super) const ACCOUNT: &str =
    "https://account-public-service-prod03.ol.epicgames.com/account/api";
const LIBRARY: &str =
    "https://library-service.live.use1a.on.epicgames.com/library/api/public/items";
const CATALOG: &str =
    "https://catalog-public-service-prod06.ol.epicgames.com/catalog/api/shared/namespace";
const COMPATIBILITY_KEY: &str = "daafbccc737745039dffe53d94fc76cf";
const CLIENT_ID: &str = "34a02cf8f4414e29b15921876da36f9a";
// Tokens deliberately have no Debug or Serialize implementation.
#[derive(Deserialize)]
struct Tokens {
    access_token: String,
    refresh_token: String,
    account_id: String,
    client_id: String,
    /// In seconds.
    #[serde(default)]
    expires_in: u64,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Verification {
    #[serde(alias = "account_id")]
    account_id: String,
    #[serde(alias = "display_name")]
    display_name: String,
    #[serde(alias = "client_id")]
    client_id: String,
}
#[derive(Clone)]
struct Client {
    http: reqwest::Client,
    cancel: Arc<AtomicBool>,
}
pub(super) fn probe(profile: PathBuf, cancel: Arc<AtomicBool>) -> Result<NativeAccountIdentity> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let (client, tokens) = renewed(&profile, cancel).await?;
        let identity = client.verify(&tokens.access_token).await?;
        ensure!(
            identity.account_id == tokens.account_id,
            AccountFailure::InvalidData
        );
        Ok(NativeAccountIdentity {
            id: identity.account_id,
            label: identity.display_name,
        })
    })
}
/// A new pass with the kept sign-in: the token, the number of the account and how long the pass
/// lasts.
pub(super) async fn renew(
    profile: &std::path::Path,
    cancel: Arc<AtomicBool>,
) -> Result<(String, String, Duration)> {
    let (_, tokens) = renewed(profile, cancel).await?;
    // Not to the last minute.
    let lasts = Duration::from_secs(tokens.expires_in.saturating_sub(300));
    Ok((tokens.access_token, tokens.account_id, lasts))
}
async fn renewed(profile: &std::path::Path, cancel: Arc<AtomicBool>) -> Result<(Client, Tokens)> {
    use bohca_platform_windows::epic_auth;
    let refresh = epic_auth::refresh(profile)?.ok_or(AccountFailure::Expired)?;
    let client = Client {
        http: reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(20))
            .build()?,
        cancel: cancel.clone(),
    };
    let tokens: Tokens = client
        .json(
            client
                .http
                .post(format!("{ACCOUNT}/oauth/token"))
                .basic_auth(CLIENT_ID, Some(COMPATIBILITY_KEY))
                .form(&[
                    ("grant_type", "refresh_token"),
                    ("refresh_token", refresh.as_str()),
                    ("token_type", "eg1"),
                ]),
            false,
        )
        .await?;
    ensure!(
        tokens.client_id == CLIENT_ID
            && tokens.account_id.len() == 32
            && !tokens.refresh_token.is_empty()
            && tokens.refresh_token.len() <= 2560,
        AccountFailure::InvalidData
    );
    ensure!(!cancel.load(Ordering::Relaxed), AccountFailure::Cancelled);
    epic_auth::save_refresh(profile, &tokens.refresh_token)?;
    Ok((client, tokens))
}
async fn cancelled(cancel: &AtomicBool) {
    while !cancel.load(Ordering::Relaxed) {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}
impl Client {
    async fn json<T: DeserializeOwned>(
        &self,
        request: reqwest::RequestBuilder,
        library: bool,
    ) -> Result<T> {
        ensure!(
            !self.cancel.load(Ordering::Relaxed),
            AccountFailure::Cancelled
        );
        let mut response = tokio::select! {r=request.send_told()=>r.map_err(|_|AccountFailure::Unavailable)?,_=cancelled(&self.cancel)=>return Err(AccountFailure::Cancelled.into())};
        let status = response.status().as_u16();
        ensure!(!matches!(status, 429 | 503), AccountFailure::Unavailable);
        ensure!(
            !matches!(status, 400 | 401 | 403),
            if library {
                AccountFailure::LibraryUnavailable
            } else {
                AccountFailure::Expired
            }
        );
        ensure!(
            response.status().is_success(),
            t!(
                "connectors.epic_service_returned_http_previous",
                status = status
            )
        );
        ensure!(
            response
                .content_length()
                .is_none_or(|n| n <= 32 * 1024 * 1024),
            AccountFailure::InvalidData
        );
        let mut bytes = Vec::new();
        loop {
            let chunk = tokio::select! {r=response.chunk()=>r.map_err(|_|AccountFailure::Unavailable)?,_=cancelled(&self.cancel)=>return Err(AccountFailure::Cancelled.into())};
            let Some(chunk) = chunk else { break };
            ensure!(
                bytes.len() + chunk.len() <= 32 * 1024 * 1024,
                AccountFailure::InvalidData
            );
            bytes.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&bytes).map_err(|error| {
            let diagnostic = error.to_string();
            let missing = if diagnostic.starts_with("missing field `") {
                diagnostic
                    .split('`')
                    .nth(1)
                    .filter(|s| {
                        s.len() < 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    })
                    .unwrap_or(t!("connectors.required_field"))
            } else {
                t!("connectors.field_type_schema")
            };
            anyhow::Error::from(AccountFailure::InvalidData).context(t!(
                "connectors.epic_response_is_missing_invalid",
                type_name = std::any::type_name::<T>(),
                missing = missing
            ))
        })
    }
    async fn verify(&self, token: &str) -> Result<Account> {
        let verified: Verification = self
            .json(
                self.http
                    .get(format!("{ACCOUNT}/oauth/verify"))
                    .bearer_auth(token),
                false,
            )
            .await?;
        ensure!(verified.client_id == CLIENT_ID, AccountFailure::InvalidData);
        Ok(Account {
            account_id: verified.account_id,
            display_name: verified.display_name,
        })
    }
}
pub(super) fn connect(
    profile: PathBuf,
    interactive: bool,
    cancel: Arc<AtomicBool>,
    progress: super::super::accounts::Progress,
) -> Result<ConnectedInventory> {
    #[cfg(windows)]
    {
        use bohca_platform_windows::epic_auth;
        ensure!(!cancel.load(Ordering::Relaxed), AccountFailure::Cancelled);
        ensure!(
            profile.is_absolute(),
            t!("common.absolute_bohca_epic_profile_required")
        );
        let grant = if interactive {
            (
                "authorization_code",
                epic_auth::sign_in(profile.clone(), cancel.clone(), progress.clone())?,
            )
        } else {
            (
                "refresh_token",
                epic_auth::refresh(&profile)?.ok_or(AccountFailure::Expired)?,
            )
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        runtime.block_on(async {
            tokio::time::timeout(
                Duration::from_secs(300),
                sync(profile, grant, cancel, progress),
            )
            .await
            .map_err(|_| AccountFailure::Unavailable)?
        })
    }
    #[cfg(not(windows))]
    {
        let _ = (profile, interactive, cancel, progress);
        Err(AccountFailure::Unavailable.into())
    }
}
#[cfg(windows)]
async fn sync(
    profile: PathBuf,
    grant: (&str, String),
    cancel: Arc<AtomicBool>,
    progress: super::super::accounts::Progress,
) -> Result<ConnectedInventory> {
    use bohca_platform_windows::epic_auth;
    let client = Client {
        http: reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .user_agent(concat!("BOHCA/", env!("CARGO_PKG_VERSION")))
            .build()?,
        cancel,
    };
    progress(AccountProgress {
        source: Source::Epic,
        state: AccountState::Connecting,
        message: t!("connectors.exchanging_epic_authorization_inside").into(),
    });
    let field = if grant.0 == "authorization_code" {
        "code"
    } else {
        "refresh_token"
    };
    let tokens: Tokens = client
        .json(
            client
                .http
                .post(format!("{ACCOUNT}/oauth/token"))
                .basic_auth(CLIENT_ID, Some(COMPATIBILITY_KEY))
                .form(&[
                    ("grant_type", grant.0),
                    (field, grant.1.as_str()),
                    ("token_type", "eg1"),
                ]),
            false,
        )
        .await
        .context(t!("connectors.epic_oauth_token_response_was_not"))?;
    ensure!(
        tokens.client_id == CLIENT_ID
            && tokens.account_id.len() == 32
            && tokens.account_id.bytes().all(|c| c.is_ascii_hexdigit())
            && !tokens.access_token.is_empty()
            && tokens.access_token.len() <= 16384
            && !tokens.refresh_token.is_empty()
            && tokens.refresh_token.len() <= 2560,
        t!(
            "connectors.epic_token_identity_size_validation",
            client_id = tokens.client_id == CLIENT_ID,
            account_id = tokens.account_id.len() == 32,
            access_token = tokens.access_token.len(),
            refresh_token = tokens.refresh_token.len()
        )
    );
    // Save a rotated refresh token immediately; a later catalog/network failure
    // must not lose the valid replacement. Access tokens live only in memory.
    epic_auth::save_refresh(&profile, &tokens.refresh_token)?;
    let before = client
        .verify(&tokens.access_token)
        .await
        .context(t!("connectors.epic_oauth_session_verification_failed"))?;
    progress(AccountProgress {
        source: Source::Epic,
        state: AccountState::Refreshing,
        message: t!("connectors.epic_oauth_account_verified_requesting").into(),
    });
    ensure!(
        before.account_id.eq_ignore_ascii_case(&tokens.account_id),
        AccountFailure::InvalidData
    );
    let mut collector = Collector::default();
    collector.account(200, &serde_json::to_string(&before)?)?;
    let mut cursor = None::<String>;
    let mut catalog = HashMap::<String, HashMap<String, Catalog>>::new();
    loop {
        let mut request = client
            .http
            .get(LIBRARY)
            .bearer_auth(&tokens.access_token)
            .query(&[("includeMetadata", "true")]);
        if let Some(cursor) = &cursor {
            request = request.query(&[("cursor", cursor)]);
        }
        let mut page: Page = client.json(request, true).await?;
        ensure!(
            page.records.len() <= 2000 && collector.pages < 500,
            AccountFailure::InvalidData
        );
        // Only records from the authenticated ownership response can become
        // observations. Catalog DLC trees never manufacture ownership.
        let wanted: Vec<_> = page
            .records
            .iter()
            .filter(|r| r.namespace != "ue" && r.app_name.is_some())
            .collect();
        ensure!(
            wanted.iter().all(|r| identifier(&r.namespace)
                && identifier(&r.catalog_item_id)
                && r.app_name.as_deref().is_some_and(identifier)),
            AccountFailure::InvalidData
        );

        let unique: std::collections::BTreeSet<_> = wanted
            .iter()
            .map(|r| (r.namespace.clone(), r.catalog_item_id.clone()))
            .collect();
        let unique: Vec<_> = unique
            .into_iter()
            .filter(|(namespace, id)| {
                !catalog
                    .get(namespace)
                    .is_some_and(|items| items.contains_key(id))
            })
            .collect();
        let mut fetched = 0;
        for chunk in unique.chunks(2) {
            let mut requests = tokio::task::JoinSet::new();
            for (namespace, id) in chunk {
                let request = client
                    .http
                    .get(format!("{CATALOG}/{namespace}/bulk/items"))
                    .bearer_auth(&tokens.access_token)
                    .query(&[
                        ("id", id.as_str()),
                        ("country", "US"),
                        ("locale", "en-US"),
                        ("includeDLCDetails", "false"),
                        ("includeMainGameDetails", "true"),
                    ]);
                let api = client.clone();
                let namespace = namespace.clone();
                requests.spawn(async move {
                    let items: HashMap<String, Catalog> = api.json(request, true).await?;
                    Ok::<_, anyhow::Error>((namespace, items))
                });
            }
            while let Some(result) = requests.join_next().await {
                let (namespace, items) = result
                    .context(t!("connectors.epic_catalog_task_stopped"))?
                    .context(t!("connectors.epic_catalog_enrichment_failed"))?;
                catalog.entry(namespace).or_default().extend(items);
                fetched += 1;
                if fetched % 25 == 0 || fetched == unique.len() {
                    progress(AccountProgress {
                        source: Source::Epic,
                        state: AccountState::Refreshing,
                        message: t!(
                            "connectors.epic_library_page_catalog_metadata",
                            pages = collector.pages + 1,
                            fetched = fetched,
                            unique = unique.len()
                        ),
                    });
                }
            }
            tokio::select! {_=tokio::time::sleep(Duration::from_millis(150))=>{},_=cancelled(&client.cancel)=>return Err(AccountFailure::Cancelled.into())};
        }
        for record in &mut page.records {
            if record.namespace != "ue" && record.app_name.is_some() {
                record.catalog_item = catalog
                    .get(&record.namespace)
                    .and_then(|items| items.get(&record.catalog_item_id))
                    .cloned();
            }
        }
        cursor = collector.page(200, &serde_json::to_string(&page)?)?;
        progress(AccountProgress {
            source: Source::Epic,
            state: AccountState::Refreshing,
            message: t!(
                "connectors.validated_epic_library_page_owned_game",
                pages = collector.pages,
                games = collector.games.len()
            ),
        });
        if cursor.is_none() {
            break;
        }
    }
    let after = client.verify(&tokens.access_token).await?;
    collector.account(200, &serde_json::to_string(&after)?)?;
    collector.finish()
}
