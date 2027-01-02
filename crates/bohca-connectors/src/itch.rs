//! First-class itch.io connector:
//! 1. Authenticated owned-library sync via the official itch.io HTTP API
//!    (`https://api.itch.io/profile` and `https://api.itch.io/profile/owned-keys`)
//!    using either a personal API key or official OAuth 2.0 Authorization Code + PKCE S256.
//! 2. Read-only local installation discovery from `%APPDATA%\itch\db\butler.db`
//!    and validated `.itch.toml` manifests without requiring `butlerd`.
use super::*;
use bohca_core::t;
use bohca_metadata::Told as _;
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::Write,
    net::TcpListener,
    time::Duration,
};

const MAX_DB_BYTES: u64 = 64 * 1024 * 1024;
const MAX_CAVE_ROWS: usize = 10_000;
const MAX_API_PAGES: u32 = 200;
const ITCH_PER_PAGE: usize = 50;
const MAX_OWNED_KEYS: usize = 50_000;
const MAX_API_BODY_BYTES: usize = 8 * 1024 * 1024;

pub struct Itch {
    pub appdata_dir: Option<PathBuf>,
}

impl Itch {
    pub fn system() -> Self {
        Self {
            appdata_dir: bohca_platform_windows::itch_appdata_path(),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ButlerVerdict {
    #[serde(default)]
    pub base_path: Option<String>,
    #[serde(default)]
    pub candidates: Vec<ButlerCandidate>,
}

#[derive(Deserialize)]
pub struct ButlerCandidate {
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub flavor: Option<String>,
}

/// Generate a cryptographically random 64-character hex nonce suitable for
/// OAuth 2.0 `state` and PKCE `code_verifier` (RFC 7636 requires 43..=128 ASCII chars).
pub fn pkce_nonce() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

/// Derive `BASE64URL(SHA256(code_verifier))` without padding for PKCE `S256`.
pub fn pkce_challenge_s256(verifier: &str) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let bytes = Sha256::digest(verifier.as_bytes());
    let mut out = String::with_capacity(43);
    let mut bits = 0u32;
    let mut n = 0;
    for b in bytes {
        bits = (bits << 8) | u32::from(b);
        n += 8;
        while n >= 6 {
            n -= 6;
            out.push(ALPHABET[((bits >> n) & 63) as usize] as char);
        }
    }
    if n > 0 {
        out.push(ALPHABET[((bits << (6 - n)) & 63) as usize] as char);
    }
    out
}

/// Build the official itch.io OAuth 2.0 Authorization Code + PKCE request URL.
pub fn build_oauth_authorize_url(
    client_id: &str,
    redirect_uri: &str,
    state: &str,
    code_challenge: &str,
) -> Result<url::Url> {
    let client_id = client_id.trim();
    ensure!(
        !client_id.is_empty()
            && client_id.len() <= 128
            && client_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)),
        t!("connectors.invalid_itch_io_oauth_client_id")
    );
    ensure!(
        !state.is_empty() && !code_challenge.is_empty(),
        t!("connectors.missing_oauth_state_or_pkce_challenge")
    );
    let mut auth_url = url::Url::parse("https://itch.io/user/oauth")?;
    auth_url
        .query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("response_type", "code")
        .append_pair("scope", "profile:me profile:owned")
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("state", state)
        .append_pair("code_challenge", code_challenge)
        .append_pair("code_challenge_method", "S256");
    Ok(auth_url)
}

/// Validate the first HTTP request line received by the loopback OAuth listener.
/// Returns `Ok(None)` only for browser `/favicon.ico` probes so the listener can
/// ignore them and wait for `/callback`. Returns `Ok(Some(code))` when a valid
/// authorization code callback matching `expected_state` is received.
pub fn validate_oauth_callback_request(
    request_line: &str,
    expected_state: &str,
) -> Result<Option<String>> {
    let line = request_line.trim();
    let Some(rest) = line.strip_prefix("GET ") else {
        bail!(AccountFailure::InvalidData);
    };
    let Some((target, version)) = rest.rsplit_once(' ') else {
        bail!(AccountFailure::InvalidData);
    };
    ensure!(
        matches!(version, "HTTP/1.1" | "HTTP/1.0"),
        AccountFailure::InvalidData
    );
    if target == "/favicon.ico" {
        return Ok(None);
    }
    let parsed = url::Url::parse(&format!("http://127.0.0.1{target}"))
        .map_err(|_| AccountFailure::InvalidData)?;
    ensure!(
        parsed.path() == "/callback" && parsed.fragment().is_none(),
        AccountFailure::InvalidData
    );
    let mut params = BTreeMap::new();
    for (k, v) in parsed.query_pairs() {
        ensure!(
            params.insert(k.into_owned(), v.into_owned()).is_none(),
            AccountFailure::InvalidData
        );
    }
    // Never accept implicit access tokens in callbacks.
    ensure!(
        !params.contains_key("access_token") && !params.contains_key("token"),
        AccountFailure::InvalidData
    );
    ensure!(
        params.get("state").is_some_and(|s| s == expected_state),
        AccountFailure::InvalidData
    );
    if let Some(err) = params.get("error") {
        if err == "access_denied" {
            return Err(anyhow::Error::new(AccountFailure::Cancelled)
                .context(t!("connectors.itch_io_authorization_was_denied_or")));
        }
        return Err(anyhow::Error::new(AccountFailure::Unavailable)
            .context(t!("connectors.itch_io_authorization_returned_an")));
    }
    for key in params.keys() {
        ensure!(
            matches!(key.as_str(), "code" | "state" | "scope"),
            AccountFailure::InvalidData
        );
    }
    let code = params
        .get("code")
        .map(String::as_str)
        .map(str::trim)
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 512
                && !s.chars().any(|c| c.is_control() || c.is_whitespace())
        })
        .ok_or(AccountFailure::InvalidData)?;
    Ok(Some(code.to_owned()))
}

/// Validate the JSON body returned by `POST https://api.itch.io/oauth/token`.
pub fn validate_oauth_token_response(json_body: &str) -> Result<String> {
    ensure!(json_body.len() <= 65_536, AccountFailure::InvalidData);
    let val: Value = serde_json::from_str(json_body).map_err(|_| AccountFailure::InvalidData)?;
    let Some(obj) = val.as_object() else {
        bail!(AccountFailure::InvalidData);
    };
    if let Some(errs) = obj.get("errors") {
        if let Some(arr) = errs.as_array() {
            if !arr.is_empty() {
                let joined = arr
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join("; ")
                    .to_ascii_lowercase();
                if joined.contains("invalid")
                    || joined.contains("expired")
                    || joined.contains("unauthorized")
                {
                    bail!(AccountFailure::Expired);
                }
                bail!(AccountFailure::Unavailable);
            }
        } else if !errs.is_null() {
            bail!(AccountFailure::InvalidData);
        }
    }
    if let Some(err) = obj.get("error").and_then(Value::as_str) {
        if err.eq_ignore_ascii_case("invalid_grant") || err.eq_ignore_ascii_case("invalid_client") {
            bail!(AccountFailure::Expired);
        }
        bail!(AccountFailure::Unavailable);
    }
    if let Some(scope_val) = obj.get("scope") {
        let scopes: Vec<&str> = if let Some(s) = scope_val.as_str() {
            s.split(|c: char| c.is_whitespace() || c == ',').collect()
        } else if let Some(arr) = scope_val.as_array() {
            arr.iter().filter_map(Value::as_str).collect()
        } else {
            bail!(AccountFailure::InvalidData);
        };
        if !scopes.is_empty() {
            ensure!(
                scopes.contains(&"profile:me") && scopes.contains(&"profile:owned"),
                AccountFailure::Expired
            );
        }
    }
    let token = obj
        .get("access_token")
        .or_else(|| obj.get("key").and_then(|k| k.get("key")))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 512
                && !s.chars().any(|c| c.is_control() || c.is_whitespace())
        })
        .ok_or(AccountFailure::InvalidData)?;
    Ok(token.to_owned())
}

/// Exchange an authorization code and PKCE `code_verifier` for an itch.io access token.
pub async fn exchange_oauth_code(
    api_base: &str,
    client_id: &str,
    redirect_uri: &str,
    code: &str,
    code_verifier: &str,
    cancel: &AtomicBool,
) -> Result<String> {
    check_cancel(cancel)?;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("BOHCA-Launcher/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|_| AccountFailure::Unavailable)?;
    let base = api_base.trim_end_matches('/');
    let resp = client
        .post(format!("{base}/oauth/token"))
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("code_verifier", code_verifier),
            ("redirect_uri", redirect_uri),
            ("client_id", client_id),
        ])
        .send_told()
        .await
        .map_err(|_| AccountFailure::Unavailable)?;
    check_cancel(cancel)?;
    let status = resp.status().as_u16();
    if matches!(status, 400 | 401 | 403) {
        bail!(AccountFailure::Expired);
    }
    ensure!(resp.status().is_success(), AccountFailure::Unavailable);
    let body = resp.text().await.map_err(|_| AccountFailure::Unavailable)?;
    validate_oauth_token_response(&body)
}

/// What the browser shows once itch.io has sent the person back.
fn callback_page(status: &str, message: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{message}"
    )
}

/// Run the official OAuth 2.0 Authorization Code + PKCE S256 loopback flow
/// in the user's system browser and exchange the resulting code for a token.
pub async fn oauth_pkce_login(
    api_base: &str,
    client_id: &str,
    cancel: &std::sync::Arc<AtomicBool>,
) -> Result<String> {
    let client_id = client_id.trim().to_owned();
    let listener = TcpListener::bind("127.0.0.1:0")
        .context(t!("connectors.could_not_bind_local_loopback_oauth"))?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let redirect = format!("http://127.0.0.1:{port}/callback");
    let mut verifier = pkce_nonce();
    let challenge = pkce_challenge_s256(&verifier);
    let mut state = pkce_nonce();
    let auth_url = build_oauth_authorize_url(&client_id, &redirect, &state, &challenge)?;
    bohca_platform_windows::open_https_url(auth_url.as_str())?;

    let cancel_wait = cancel.clone();
    let expected_state = state.clone();
    let code_res = tokio::task::spawn_blocking(move || -> Result<String> {
        let deadline = std::time::Instant::now() + Duration::from_secs(120);
        while std::time::Instant::now() < deadline {
            check_cancel(&cancel_wait)?;
            if let Ok((mut stream, _)) = listener.accept() {
                stream.set_read_timeout(Some(Duration::from_secs(5)))?;
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or_default();
                match validate_oauth_callback_request(first_line, &expected_state) {
                    Ok(None) => {
                        let _ = stream.write_all(
                            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        );
                        continue;
                    }
                    Ok(Some(code)) => {
                        let resp = callback_page("200 OK", t!("connectors.itch_code_received"));
                        let _ = stream.write_all(resp.as_bytes());
                        return Ok(code);
                    }
                    Err(err) => {
                        let resp = callback_page(
                            "400 Bad Request",
                            t!("connectors.itch_sign_in_not_completed"),
                        );
                        let _ = stream.write_all(resp.as_bytes());
                        return Err(err);
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Err(anyhow::Error::new(AccountFailure::Unavailable)
            .context(t!("connectors.timed_out_waiting_for_itch_io")))
    })
    .await
    .map_err(|_| AccountFailure::Unavailable)?;

    let mut code = match code_res {
        Ok(code) => code,
        Err(e) => {
            verifier.clear();
            state.clear();
            return Err(e);
        }
    };
    let token_res =
        exchange_oauth_code(api_base, &client_id, &redirect, &code, &verifier, cancel).await;
    verifier.clear();
    state.clear();
    code.clear();
    token_res
}

/// Verify an itch.io API token and fetch the complete paginated owned-keys
/// inventory from `https://api.itch.io`.
pub async fn fetch_owned_inventory(
    api_base: &str,
    token: &str,
    cancel: &AtomicBool,
    progress: Option<&accounts::Progress>,
) -> Result<ConnectedInventory> {
    let token = token.trim();
    ensure!(
        !token.is_empty()
            && token.len() <= 512
            && !token.chars().any(|c| c.is_control() || c.is_whitespace()),
        t!("connectors.itch_io_api_credential_is_missing")
    );
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("BOHCA-Launcher/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|_| AccountFailure::Unavailable)?;

    if let Some(cb) = progress {
        cb(AccountProgress {
            source: Source::Itch,
            state: AccountState::Connecting,
            message: t!("connectors.verifying_itch_io_account_profile").into(),
        });
    }

    let base = api_base.trim_end_matches('/');
    let (user_id, label) = fetch_profile(&client, base, token, cancel).await?;

    let mut collector = ItchOwnedCollector::new(user_id, label);
    for page in 1..=MAX_API_PAGES {
        check_cancel(cancel)?;
        if let Some(cb) = progress {
            cb(AccountProgress {
                source: Source::Itch,
                state: AccountState::Refreshing,
                message: t!("connectors.fetching_itch_io_owned_keys_page", page = page),
            });
        }
        let resp = client
            .get(format!(
                "{base}/profile/owned-keys?page={page}&per_page={ITCH_PER_PAGE}"
            ))
            .header("Authorization", format!("Bearer {token}"))
            .send_told()
            .await
            .map_err(|_| AccountFailure::Unavailable)?;
        check_cancel(cancel)?;
        if matches!(resp.status().as_u16(), 401 | 403) {
            bail!(AccountFailure::Expired);
        }
        ensure!(resp.status().is_success(), AccountFailure::Unavailable);
        ensure!(
            resp.content_length()
                .is_none_or(|len| len <= MAX_API_BODY_BYTES as u64),
            AccountFailure::InvalidData
        );
        let body = resp.text().await.map_err(|_| AccountFailure::Unavailable)?;
        let has_more = collector.push_page(&body)?;
        if !has_more {
            break;
        }
    }

    // Re-verify account profile at completion so identity cannot drift mid-sync.
    let (final_user_id, _) = fetch_profile(&client, base, token, cancel).await?;
    ensure!(final_user_id == user_id, AccountFailure::InvalidData);

    collector.finish()
}

async fn fetch_profile(
    client: &reqwest::Client,
    base: &str,
    token: &str,
    cancel: &AtomicBool,
) -> Result<(u64, String)> {
    check_cancel(cancel)?;
    let profile_resp = client
        .get(format!("{base}/profile"))
        .header("Authorization", format!("Bearer {token}"))
        .send_told()
        .await
        .map_err(|_| AccountFailure::Unavailable)?;
    check_cancel(cancel)?;
    if matches!(profile_resp.status().as_u16(), 401 | 403) {
        bail!(AccountFailure::Expired);
    }
    ensure!(
        profile_resp.status().is_success(),
        AccountFailure::Unavailable
    );
    ensure!(
        profile_resp
            .content_length()
            .is_none_or(|len| len <= MAX_API_BODY_BYTES as u64),
        AccountFailure::InvalidData
    );
    let profile_text = profile_resp
        .text()
        .await
        .map_err(|_| AccountFailure::Unavailable)?;
    parse_profile_response(&profile_text)
}

pub fn parse_profile_response(json: &str) -> Result<(u64, String)> {
    ensure!(
        json.len() <= MAX_API_BODY_BYTES,
        AccountFailure::InvalidData
    );
    let val: Value = serde_json::from_str(json).map_err(|_| AccountFailure::InvalidData)?;
    let Some(obj) = val.as_object() else {
        bail!(AccountFailure::InvalidData);
    };
    check_provider_errors(obj)?;
    let Some(user_obj) = obj.get("user").and_then(Value::as_object) else {
        bail!(AccountFailure::InvalidData);
    };
    let id = user_obj
        .get("id")
        .and_then(Value::as_u64)
        .filter(|&id| id > 0)
        .ok_or(AccountFailure::InvalidData)?;
    let username = user_obj
        .get("username")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
        .ok_or(AccountFailure::InvalidData)?;
    let display_name = match user_obj.get("display_name") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => {
            let trimmed = s.trim();
            if trimmed.chars().any(char::is_control) {
                bail!(AccountFailure::InvalidData);
            }
            (!trimmed.is_empty()).then_some(trimmed)
        }
        Some(_) => bail!(AccountFailure::InvalidData),
    };
    let label = display_name.unwrap_or(username).to_owned();
    ensure!(
        !label.is_empty() && label.len() <= 128 && !label.chars().any(char::is_control),
        AccountFailure::InvalidData
    );
    Ok((id, label))
}

fn check_provider_errors(obj: &serde_json::Map<String, Value>) -> Result<()> {
    if let Some(errs) = obj.get("errors") {
        let Some(arr) = errs.as_array() else {
            bail!(AccountFailure::InvalidData);
        };
        if !arr.is_empty() {
            let joined = arr
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join("; ")
                .to_ascii_lowercase();
            if joined.contains("invalid key")
                || joined.contains("unauthorized")
                || joined.contains("invalid token")
                || joined.contains("jwt")
            {
                bail!(AccountFailure::Expired);
            }
            bail!(AccountFailure::Unavailable);
        }
    }
    Ok(())
}

pub struct ItchOwnedCollector {
    user_id: u64,
    label: String,
    games_by_id: BTreeMap<String, DiscoveredGame>,
    pages: u32,
    expected_page: u32,
    total_keys: usize,
    completed_with_empty_page: bool,
}

impl ItchOwnedCollector {
    pub fn new(user_id: u64, label: String) -> Self {
        Self {
            user_id,
            label,
            games_by_id: BTreeMap::new(),
            pages: 0,
            expected_page: 1,
            total_keys: 0,
            completed_with_empty_page: false,
        }
    }

    /// Parse one `/profile/owned-keys` response page and return `true` if
    /// another page must be requested.
    ///
    /// Per official itch.io server-side documentation, a page may contain fewer
    /// than `per_page` keys even when additional pages exist. Pagination
    /// continues until a structurally valid response with `"owned_keys": []` is
    /// received.
    pub fn push_page(&mut self, json: &str) -> Result<bool> {
        ensure!(
            !self.completed_with_empty_page && json.len() <= MAX_API_BODY_BYTES,
            AccountFailure::InvalidData
        );
        let val: Value = serde_json::from_str(json).map_err(|_| AccountFailure::InvalidData)?;
        let Some(obj) = val.as_object() else {
            bail!(AccountFailure::InvalidData);
        };
        check_provider_errors(obj)?;

        if let Some(page_val) = obj.get("page") {
            let page_num = page_val.as_u64().ok_or(AccountFailure::InvalidData)?;
            ensure!(
                page_num == u64::from(self.expected_page),
                AccountFailure::InvalidData
            );
        }
        if let Some(per_page_val) = obj.get("per_page") {
            let per_page = per_page_val.as_u64().ok_or(AccountFailure::InvalidData)?;
            ensure!((1..=500).contains(&per_page), AccountFailure::InvalidData);
        }

        let Some(items_val) = obj.get("owned_keys") else {
            bail!(AccountFailure::InvalidData);
        };
        let Some(items) = items_val.as_array() else {
            bail!(AccountFailure::InvalidData);
        };
        ensure!(items.len() <= 500, AccountFailure::InvalidData);
        self.total_keys = self
            .total_keys
            .checked_add(items.len())
            .ok_or(AccountFailure::InvalidData)?;
        ensure!(
            self.total_keys <= MAX_OWNED_KEYS,
            AccountFailure::InvalidData
        );

        self.pages += 1;
        self.expected_page += 1;

        if items.is_empty() {
            self.completed_with_empty_page = true;
            return Ok(false);
        }

        for item in items {
            let Some(item_obj) = item.as_object() else {
                bail!(AccountFailure::InvalidData);
            };
            if let Some(key_id) = item_obj.get("id")
                && !key_id.is_null()
            {
                ensure!(
                    key_id.as_u64().is_some_and(|id| id > 0),
                    AccountFailure::InvalidData
                );
            }
            let purchase_id = match item_obj.get("purchase_id") {
                None | Some(Value::Null) => None,
                Some(Value::Number(n)) => {
                    let pid = n.as_u64().ok_or(AccountFailure::InvalidData)?;
                    (pid > 0).then_some(pid)
                }
                Some(_) => bail!(AccountFailure::InvalidData),
            };
            let Some(game_obj) = item_obj.get("game").and_then(Value::as_object) else {
                bail!(AccountFailure::InvalidData);
            };
            let game_id = game_obj
                .get("id")
                .and_then(Value::as_u64)
                .filter(|&id| id > 0)
                .ok_or(AccountFailure::InvalidData)?;
            if let Some(outer_gid) = item_obj.get("game_id")
                && !outer_gid.is_null()
            {
                ensure!(
                    outer_gid.as_u64() == Some(game_id),
                    AccountFailure::InvalidData
                );
            }
            let title = game_obj
                .get("title")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty() && s.len() <= 2048 && !s.chars().any(char::is_control))
                .ok_or(AccountFailure::InvalidData)?
                .to_owned();
            let content_type = match game_obj.get("classification") {
                None | Some(Value::Null) => "game".to_owned(),
                Some(Value::String(s)) => {
                    let clean = s.trim();
                    ensure!(
                        !clean.chars().any(char::is_control) && clean.len() <= 64,
                        AccountFailure::InvalidData
                    );
                    if clean.is_empty() {
                        "game".to_owned()
                    } else {
                        clean.to_owned()
                    }
                }
                Some(_) => bail!(AccountFailure::InvalidData),
            };

            let source_id = game_id.to_string();
            let claim_type = if purchase_id.is_some() {
                "purchase"
            } else {
                "claimed_or_bundle"
            };

            if let Some(existing) = self.games_by_id.get_mut(&source_id) {
                ensure!(
                    existing.title == title
                        && existing.identities.get("content_type").map(String::as_str)
                            == Some(content_type.as_str()),
                    AccountFailure::InvalidData
                );
                if claim_type == "purchase" {
                    existing
                        .identities
                        .insert("itch_claim_type".into(), "purchase".into());
                }
                continue;
            }
            let mut identities = BTreeMap::new();
            identities.insert("product_id".into(), source_id.clone());
            identities.insert("content_type".into(), content_type);
            identities.insert("itch_claim_type".into(), claim_type.into());
            self.games_by_id.insert(
                source_id.clone(),
                DiscoveredGame {
                    identities,
                    source_id,
                    title,
                    install_path: None,
                    executable: None,
                    launch: None,
                    owned: true,
                    subscription: false,
                    imported_playtime_seconds: None,
                },
            );
        }

        ensure!(self.pages < MAX_API_PAGES, AccountFailure::InvalidData);
        Ok(true)
    }

    pub fn finish(self) -> Result<ConnectedInventory> {
        ensure!(
            self.user_id > 0 && !self.label.is_empty() && self.completed_with_empty_page,
            AccountFailure::InvalidData
        );
        let mut games = Vec::with_capacity(self.games_by_id.len());
        let mut identities = BTreeMap::new();
        for (id, game) in self.games_by_id {
            identities.insert(id, game.identities.clone());
            games.push(game);
        }
        Ok(ConnectedInventory {
            account_key: format!("itch:{}", self.user_id),
            label: self.label,
            mode: ConnectionMode::ItchApi,
            identity_kind: "provider_id".into(),
            pages: self.pages.max(1) as usize,
            complete: true,
            inventory: ManualAccountInventory {
                snapshot: Snapshot {
                    source: Source::Itch,
                    scope: SnapshotScope::Account,
                    games,
                    complete: true,
                    warnings: vec![],
                },
                identities,
            },
        })
    }
}

impl Connector for Itch {
    fn source(&self) -> Source {
        Source::Itch
    }

    fn capabilities(&self) -> Capabilities {
        capabilities(self.source())
    }

    fn discover(&self, cancel: &AtomicBool) -> Result<Snapshot> {
        check_cancel(cancel)?;
        let mut snapshot = Snapshot {
            source: Source::Itch,
            scope: SnapshotScope::Local,
            games: vec![],
            complete: true,
            warnings: vec![],
        };
        let Some(root) = &self.appdata_dir else {
            snapshot.complete = false;
            snapshot
                .warnings
                .push(t!("connectors.appdata_directory_is_unavailable_for").into());
            return Ok(snapshot);
        };
        if !root.is_dir() {
            snapshot.complete = false;
            snapshot.warnings.push(t!(
                "connectors.itch_io_app_directory_not_found",
                root = root.display()
            ));
            return Ok(snapshot);
        }

        let mut by_id: HashMap<String, DiscoveredGame> = HashMap::new();
        let mut cave_paths = HashSet::new();
        let db_path = root.join("db").join("butler.db");
        if db_path.is_file() {
            match discover_from_butler_db(&db_path, cancel) {
                Ok((games, warnings, complete)) => {
                    if !complete {
                        snapshot.complete = false;
                    }
                    for w in warnings {
                        if snapshot.warnings.len() < 50 {
                            snapshot.warnings.push(w);
                        }
                    }
                    for g in games {
                        if let Some(p) = &g.install_path {
                            cave_paths.insert(norm_itch_path(p));
                        }
                        by_id.insert(g.source_id.clone(), g);
                    }
                }
                Err(e) => {
                    snapshot.complete = false;
                    snapshot.warnings.push(t!(
                        "connectors.could_not_read_itch_butler_db",
                        db_path = db_path.display(),
                        e = e
                    ));
                }
            }
        } else {
            snapshot.complete = false;
            snapshot.warnings.push(t!(
                "connectors.itch_io_butler_db_not_found",
                db_path = db_path.display()
            ));
        }

        // Only accept subdirectories under `apps/` when they are not already
        // represented by a butler.db cave AND contain a validated `.itch.toml`
        // manifest pointing to a verified `.exe` inside the folder.
        let apps_dir = root.join("apps");
        if apps_dir.is_dir()
            && let Ok(entries) = fs::read_dir(&apps_dir)
        {
            for entry in entries.flatten() {
                check_cancel(cancel)?;
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let Some(folder_name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                let norm = norm_itch_path(&path);
                if cave_paths.contains(&norm) {
                    continue;
                }
                let Some((exe_path, args)) = resolve_itch_toml_executable(&path) else {
                    continue;
                };
                let launch = LaunchTarget::Executable {
                    path: exe_path.clone(),
                    args,
                    working_dir: Some(path.clone()),
                    env: vec![],
                };
                if launch.validate().is_err() {
                    continue;
                }
                let source_id = format!("local:{folder_name}");
                cave_paths.insert(norm);
                by_id.entry(source_id.clone()).or_insert(DiscoveredGame {
                    identities: BTreeMap::new(),
                    source_id,
                    title: folder_name.replace(['-', '_'], " "),
                    install_path: Some(path),
                    executable: Some(exe_path),
                    launch: Some(launch),
                    owned: false,
                    subscription: false,
                    imported_playtime_seconds: None,
                });
            }
        }

        snapshot.games = by_id.into_values().collect();
        snapshot.games.sort_by(|a, b| a.source_id.cmp(&b.source_id));
        Ok(snapshot)
    }
}

/// Adds the games that BOHCA unpacked by itself, as long as they are still there. What the itch
/// app says about its own copy of a game comes first.
pub(crate) fn add_placed(snapshot: &mut Snapshot, placed: &[downloads::Placed]) {
    for game in placed.iter().filter(|p| p.source == Source::Itch) {
        let known = snapshot
            .games
            .iter()
            .any(|g| g.source_id == game.source_id && g.install_path.is_some());
        let launch = LaunchTarget::Executable {
            path: game.program.clone(),
            args: game.arguments.clone(),
            working_dir: game.program.parent().map(Path::to_path_buf),
            env: vec![],
        };
        if known || !game.program.is_file() || launch.validate().is_err() {
            continue;
        }
        snapshot.games.push(DiscoveredGame {
            identities: BTreeMap::from([("product_id".into(), game.source_id.clone())]),
            source_id: game.source_id.clone(),
            title: game.title.clone(),
            install_path: Some(game.folder.clone()),
            executable: Some(game.program.clone()),
            launch: Some(launch),
            owned: false,
            subscription: false,
            imported_playtime_seconds: None,
        });
    }
    snapshot.games.sort_by(|a, b| a.source_id.cmp(&b.source_id));
}

fn norm_itch_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase()
}

fn discover_from_butler_db(
    db_path: &Path,
    cancel: &AtomicBool,
) -> Result<(Vec<DiscoveredGame>, Vec<String>, bool)> {
    let replica = open_butler_replica(db_path, cancel)?;
    let conn = &replica.conn;
    let mut warnings = Vec::new();
    let mut complete = true;

    let mut locations: HashMap<String, PathBuf> = HashMap::new();
    if let Ok(mut stmt) = conn.prepare("SELECT id, path FROM install_locations LIMIT 1000")
        && let Ok(rows) =
            stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
    {
        for row in rows.flatten() {
            let p = PathBuf::from(row.1);
            if p.is_absolute() {
                locations.insert(row.0, p);
            }
        }
    }

    // Its name in the itch app; older copies call it otherwise.
    let has_name = conn
        .prepare("SELECT install_folder_name FROM caves LIMIT 0")
        .is_ok();
    let folder = if has_name {
        "install_folder_name"
    } else {
        "install_folder"
    };
    let mut stmt = conn.prepare(&format!(
        "SELECT c.game_id, COALESCE(g.title, ''), COALESCE(g.classification, 'game'),
                COALESCE(c.install_location_id, ''), COALESCE(c.{folder}, ''),
                COALESCE(c.custom_install_folder, ''), COALESCE(c.verdict, '')
         FROM caves c
         LEFT JOIN games g ON g.id = c.game_id
         LIMIT 10001"
    ))?;
    let mut rows = stmt.query([])?;
    let mut games = Vec::new();
    let mut count = 0usize;
    while let Some(row) = rows.next()? {
        check_cancel(cancel)?;
        count += 1;
        if count > MAX_CAVE_ROWS {
            complete = false;
            warnings.push(t!("connectors.itch_io_cave_row_limit_exceeded").into());
            break;
        }
        let game_id: i64 = row.get(0).unwrap_or(0);
        if game_id <= 0 {
            continue;
        }
        let raw_title: String = row.get(1).unwrap_or_default();
        let classification: String = row.get(2).unwrap_or_else(|_| "game".into());
        let loc_id: String = row.get(3).unwrap_or_default();
        let folder: String = row.get(4).unwrap_or_default();
        let custom_folder: String = row.get(5).unwrap_or_default();
        let verdict_raw: String = row.get(6).unwrap_or_default();

        let verdict: Option<ButlerVerdict> = (!verdict_raw.trim().is_empty())
            .then(|| serde_json::from_str(&verdict_raw).ok())
            .flatten();

        let install_dir = if !custom_folder.trim().is_empty() {
            Some(PathBuf::from(custom_folder.trim()))
        } else if let Some(base) = locations.get(&loc_id) {
            if !folder.trim().is_empty() {
                child_path(base, folder.trim()).ok()
            } else {
                None
            }
        } else {
            verdict
                .as_ref()
                .and_then(|v| v.base_path.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
        };

        let Some(install_dir) = install_dir.filter(|p| p.is_absolute()) else {
            complete = false;
            warnings.push(t!(
                "connectors.itch_io_cave_for_game_has",
                game_id = game_id
            ));
            continue;
        };
        if !install_dir.is_dir() {
            complete = false;
            warnings.push(t!(
                "connectors.itch_io_installation_directory",
                game_id = game_id,
                install_dir = install_dir.display()
            ));
            continue;
        }

        let Some((exe_path, args)) = resolve_itch_executable(&install_dir, verdict.as_ref()) else {
            complete = false;
            warnings.push(t!(
                "connectors.itch_io_installation_for_game_has",
                game_id = game_id,
                install_dir = install_dir.display()
            ));
            continue;
        };
        let launch = LaunchTarget::Executable {
            path: exe_path.clone(),
            args,
            working_dir: Some(install_dir.clone()),
            env: vec![],
        };
        if let Err(e) = launch.validate() {
            complete = false;
            warnings.push(format!("itch.io {game_id}: {e}"));
            continue;
        }

        let title = if !raw_title.trim().is_empty() {
            raw_title.trim().to_owned()
        } else {
            install_dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(t!("connectors.itch_io_game"))
                .to_owned()
        };

        let source_id = game_id.to_string();
        let mut identities = BTreeMap::new();
        identities.insert("product_id".into(), source_id.clone());
        let clean_class = classification.trim();
        identities.insert(
            "content_type".into(),
            if clean_class.is_empty() || clean_class.chars().any(char::is_control) {
                "game".into()
            } else {
                clean_class.to_owned()
            },
        );

        games.push(DiscoveredGame {
            identities,
            source_id,
            title,
            install_path: Some(install_dir),
            executable: Some(exe_path),
            launch: Some(launch),
            owned: false,
            subscription: false,
            imported_playtime_seconds: None,
        });
    }
    Ok((games, warnings, complete))
}

fn resolve_itch_toml_executable(install_dir: &Path) -> Option<(PathBuf, Vec<String>)> {
    let manifest_path = install_dir.join(".itch.toml");
    if !manifest_path.is_file() {
        return None;
    }
    let text = read_bounded(&manifest_path).ok()?;
    let (rel, args) = parse_itch_toml_play_action(&text)?;
    let candidate = child_path(install_dir, &rel.replace('/', "\\")).ok()?;
    if candidate.is_file()
        && candidate
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
    {
        Some((candidate, args))
    } else {
        None
    }
}

/// Resolve the primary executable and optional launch arguments from `.itch.toml`,
/// butler `verdict` candidates, or a shallow directory scan.
/// Scripts, shell commands, and non-`.exe` targets are never accepted.
pub fn resolve_itch_executable(
    install_dir: &Path,
    verdict: Option<&ButlerVerdict>,
) -> Option<(PathBuf, Vec<String>)> {
    if let Some(found) = resolve_itch_toml_executable(install_dir) {
        return Some(found);
    }

    if let Some(v) = verdict {
        for cand in &v.candidates {
            if cand.flavor.as_deref().is_some_and(|f| {
                !f.eq_ignore_ascii_case("windows") && !f.eq_ignore_ascii_case("pe")
            }) {
                continue;
            }
            if let Ok(candidate) = child_path(install_dir, &cand.path.replace('/', "\\"))
                && candidate.is_file()
                && candidate
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
            {
                return Some((candidate, vec![]));
            }
        }
    }

    if let Ok(entries) = fs::read_dir(install_dir) {
        let mut exes = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file()
                && path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
            {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if !name.contains("unins")
                    && !name.contains("unitycrashhandler")
                    && !name.contains("vc_redist")
                {
                    exes.push(path);
                }
            }
        }
        exes.sort();
        if let Some(first) = exes.into_iter().next() {
            return Some((first, vec![]));
        }
    }
    None
}

fn parse_itch_toml_play_action(toml_text: &str) -> Option<(String, Vec<String>)> {
    let mut best_path: Option<String> = None;
    let mut best_args: Vec<String> = Vec::new();
    for block in toml_text.split("[[actions]]").skip(1) {
        let mut name = String::new();
        let mut path = String::new();
        let mut platform = String::new();
        let mut args = Vec::new();
        for raw_line in block.lines() {
            let line = raw_line.split('#').next().unwrap_or_default().trim();
            if line.starts_with('[') {
                break;
            }
            if let Some((k, v)) = line.split_once('=') {
                let key = k.trim();
                let val = v.trim().trim_matches('"').trim_matches('\'').trim();
                match key {
                    "name" => name = val.to_owned(),
                    "path" => path = val.to_owned(),
                    "platform" => platform = val.to_owned(),
                    "args" => {
                        let inner = v.trim().trim_start_matches('[').trim_end_matches(']');
                        for item in inner.split(',') {
                            let clean = item.trim().trim_matches('"').trim_matches('\'').trim();
                            if !clean.is_empty() && !clean.chars().any(char::is_control) {
                                args.push(clean.to_owned());
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        if !platform.is_empty() && !platform.eq_ignore_ascii_case("windows") {
            continue;
        }
        if !path.is_empty()
            && path.to_ascii_lowercase().ends_with(".exe")
            && (name.eq_ignore_ascii_case("play") || best_path.is_none())
        {
            best_path = Some(path);
            best_args = args;
            if name.eq_ignore_ascii_case("play") {
                break;
            }
        }
    }
    best_path.map(|p| (p, best_args))
}

struct ButlerReplica {
    conn: Connection,
    _copy: tempfile::TempDir,
}

fn read_file_bounded(path: &Path, cancel: &AtomicBool) -> Result<Vec<u8>> {
    check_cancel(cancel)?;
    let meta = fs::symlink_metadata(path)?;
    ensure!(
        meta.is_file() && !meta.file_type().is_symlink() && meta.len() <= MAX_DB_BYTES,
        t!("connectors.itch_butler_db_sidecar_is_not")
    );
    Ok(fs::read(path)?)
}

fn read_optional_sidecar(path: &Path, cancel: &AtomicBool) -> Result<Option<Vec<u8>>> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(Some(read_file_bounded(path, cancel)?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn sidecar(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_os_string();
    s.push(suffix);
    PathBuf::from(s)
}

fn open_butler_replica(database: &Path, cancel: &AtomicBool) -> Result<ButlerReplica> {
    let wal = sidecar(database, "-wal");
    let journal = sidecar(database, "-journal");
    let copy = tempfile::tempdir()?;
    let replica = copy.path().join("butler.sqlite");
    let main = read_file_bounded(database, cancel)?;
    let log = read_optional_sidecar(&wal, cancel)?;
    let jrn = read_optional_sidecar(&journal, cancel)?;
    ensure!(
        jrn.is_none_or(|b| b.is_empty()),
        t!("connectors.itch_butler_db_has_an_active")
    );
    fs::write(&replica, main)?;
    if let Some(log) = log {
        fs::write(sidecar(&replica, "-wal"), log)?;
    }
    {
        let clone = Connection::open(&replica)?;
        clone.busy_timeout(Duration::from_millis(250))?;
        clone.pragma_update(None, "trusted_schema", false)?;
        let check: String = clone
            .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
            .optional()?
            .unwrap_or_default();
        ensure!(
            check == "ok",
            t!("connectors.itch_butler_db_integrity_check_failed")
        );
    }
    let conn = Connection::open_with_flags(
        &replica,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    conn.busy_timeout(Duration::from_millis(250))?;
    conn.pragma_update(None, "trusted_schema", false)?;
    Ok(ButlerReplica { conn, _copy: copy })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_that_bohca_unpacked_are_found_while_they_are_there() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let program = folder.path().join("game.exe");
        let placed = |id: &str, program: PathBuf| downloads::Placed {
            source: Source::Itch,
            source_id: id.into(),
            title: "Example".into(),
            folder: folder.path().into(),
            program,
            arguments: vec![],
            page: "/uploads/1/download".into(),
            placed_at: 1,
            version: Default::default(),
            newer: None,
            looked_at: 0,
            left_out: Vec::new(),
        };
        fs::write(&program, "MZ")?;
        let all = [
            placed("7", program.clone()),
            placed("8", folder.path().join("deleted.exe")),
        ];
        let mut snapshot = Snapshot {
            source: Source::Itch,
            scope: SnapshotScope::Local,
            games: vec![],
            complete: true,
            warnings: vec![],
        };
        add_placed(&mut snapshot, &all);
        // Once is enough, also when the itch app has it too.
        add_placed(&mut snapshot, &all);
        assert_eq!(snapshot.games.len(), 1);
        assert_eq!(snapshot.games[0].source_id, "7");
        assert_eq!(snapshot.games[0].executable.as_ref(), Some(&program));
        Ok(())
    }

    #[test]
    fn oauth_pkce_authorize_url_and_callback_validation_enforce_state_and_code() -> Result<()> {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let challenge = pkce_challenge_s256(verifier);
        // RFC 7636 Appendix B test vector
        assert_eq!(challenge, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");

        let url = build_oauth_authorize_url(
            "bohca_client_123",
            "http://127.0.0.1:49152/callback",
            "state_expected_abc",
            &challenge,
        )?;
        let q: BTreeMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(q.get("response_type").map(String::as_str), Some("code"));
        assert_eq!(
            q.get("code_challenge_method").map(String::as_str),
            Some("S256")
        );
        assert_eq!(
            q.get("code_challenge").map(String::as_str),
            Some(challenge.as_str())
        );
        assert_eq!(
            q.get("scope").map(String::as_str),
            Some("profile:me profile:owned")
        );

        // Valid authorization code callback
        let code = validate_oauth_callback_request(
            "GET /callback?code=auth_code_xyz&state=state_expected_abc HTTP/1.1",
            "state_expected_abc",
        )?;
        assert_eq!(code.as_deref(), Some("auth_code_xyz"));

        // Mismatched state is rejected
        assert!(
            validate_oauth_callback_request(
                "GET /callback?code=auth_code_xyz&state=wrong_state HTTP/1.1",
                "state_expected_abc",
            )
            .is_err()
        );

        // Implicit access_token in callback is rejected
        assert!(
            validate_oauth_callback_request(
                "GET /callback?access_token=secret&state=state_expected_abc HTTP/1.1",
                "state_expected_abc",
            )
            .is_err()
        );

        // Duplicate state or code parameters are rejected
        assert!(
            validate_oauth_callback_request(
                "GET /callback?code=a&code=b&state=state_expected_abc HTTP/1.1",
                "state_expected_abc",
            )
            .is_err()
        );

        // User denial maps to AccountFailure::Cancelled
        let Err(denied) = validate_oauth_callback_request(
            "GET /callback?error=access_denied&state=state_expected_abc HTTP/1.1",
            "state_expected_abc",
        ) else {
            bail!("Expected access_denied callback to return Err");
        };
        assert!(matches!(
            denied.downcast_ref::<AccountFailure>(),
            Some(AccountFailure::Cancelled)
        ));

        // Token response validation rejects errors/missing scopes and extracts valid token
        assert!(validate_oauth_token_response(r#"{"error":"invalid_grant"}"#).is_err());
        assert!(
            validate_oauth_token_response(r#"{"access_token":"tok_123","scope":"profile:me"}"#)
                .is_err()
        );
        let tok = validate_oauth_token_response(
            r#"{"access_token":"tok_valid_456","scope":"profile:me profile:owned","token_type":"Bearer"}"#,
        )?;
        assert_eq!(tok, "tok_valid_456");
        Ok(())
    }

    #[test]
    fn itch_owned_keys_continues_across_short_pages_until_empty_terminal_page() -> Result<()> {
        let profile_json =
            r#"{"user":{"id":424242,"username":"indiefan","display_name":"Indie Fan"}}"#;
        let (uid, label) = parse_profile_response(profile_json)?;
        assert_eq!(uid, 424242);
        assert_eq!(label, "Indie Fan");

        let mut collector = ItchOwnedCollector::new(uid, label);
        // Page 1 has per_page=50 but only 1 item (a short nonempty page!).
        // Per itch.io docs, pagination MUST continue until an empty owned_keys array is returned.
        let page1 = r#"{
            "page": 1,
            "per_page": 50,
            "owned_keys": [
                {"id": 999001, "game_id": 1001, "game": {"id": 1001, "title": "Celeste", "classification": "game"}}
            ]
        }"#;
        assert!(collector.push_page(page1)?);
        // Calling finish before receiving an empty terminal page must fail!
        let mut premature = ItchOwnedCollector::new(uid, "Indie Fan".into());
        assert!(premature.push_page(page1)?);
        assert!(premature.finish().is_err());

        // Page 2 also has fewer than per_page items, including a duplicate key for game 1001 with purchase_id
        // and a second game 2002.
        let page2 = r#"{
            "page": 2,
            "per_page": 50,
            "owned_keys": [
                {"id": 999002, "purchase_id": 555, "game_id": 1001, "game": {"id": 1001, "title": "Celeste", "classification": "game"}},
                {"id": 999003, "game_id": 2002, "game": {"id": 2002, "title": "A Short Hike", "classification": "game"}}
            ]
        }"#;
        assert!(collector.push_page(page2)?);

        // Page 3 is the valid empty terminal page.
        let page3 = r#"{"page": 3, "per_page": 50, "owned_keys": []}"#;
        assert!(!collector.push_page(page3)?);

        let inv = collector.finish()?;
        assert_eq!(inv.account_key, "itch:424242");
        assert_eq!(inv.mode, ConnectionMode::ItchApi);
        assert_eq!(inv.pages, 3);
        assert!(inv.complete);
        assert_eq!(inv.inventory.snapshot.games.len(), 2);

        let celeste = inv
            .inventory
            .snapshot
            .games
            .iter()
            .find(|g| g.source_id == "1001")
            .context("Missing Celeste")?;
        assert!(celeste.owned);
        assert_eq!(
            celeste
                .identities
                .get("itch_claim_type")
                .map(String::as_str),
            Some("purchase")
        );
        // Ensure raw download key IDs (999001, 999002) are never stored in identities.
        assert!(
            !celeste
                .identities
                .values()
                .any(|v| v.contains("999001") || v.contains("999002"))
        );

        let hike = inv
            .inventory
            .snapshot
            .games
            .iter()
            .find(|g| g.source_id == "2002")
            .context("Missing A Short Hike")?;
        assert_eq!(
            hike.identities.get("itch_claim_type").map(String::as_str),
            Some("claimed_or_bundle")
        );
        Ok(())
    }

    #[test]
    fn itch_owned_keys_rejects_missing_or_wrong_type_collection_and_page_cap_overflow() {
        let mut c1 = ItchOwnedCollector::new(1, "User".into());
        assert!(c1.push_page(r#"{}"#).is_err());

        let mut c2 = ItchOwnedCollector::new(1, "User".into());
        assert!(c2.push_page(r#"{"owned_keys": null}"#).is_err());

        let mut c3 = ItchOwnedCollector::new(1, "User".into());
        assert!(c3.push_page(r#"{"owned_keys": {"id": 1}}"#).is_err());

        let mut c4 = ItchOwnedCollector::new(1, "User".into());
        assert!(
            c4.push_page(r#"{"owned_keys": [{"id": 1, "game": null}]}"#)
                .is_err()
        );

        // Contradictory title for same game ID is rejected
        let mut c5 = ItchOwnedCollector::new(1, "User".into());
        assert!(
            c5.push_page(
                r#"{"owned_keys": [
                    {"id": 1, "game": {"id": 10, "title": "Alpha"}},
                    {"id": 2, "game": {"id": 10, "title": "Beta"}}
                ]}"#
            )
            .is_err()
        );

        // Reaching MAX_API_PAGES without a terminal empty page fails
        let mut capped = ItchOwnedCollector::new(1, "User".into());
        for page in 1..MAX_API_PAGES {
            let body = format!(
                r#"{{"page": {page}, "owned_keys": [{{"id": {page}, "game": {{"id": 10, "title": "Same Game"}}}}]}}"#
            );
            assert!(capped.push_page(&body).unwrap_or(false));
        }
        let overflow_body = format!(
            r#"{{"page": {MAX_API_PAGES}, "owned_keys": [{{"id": 9999, "game": {{"id": 10, "title": "Same Game"}}}}]}}"#
        );
        assert!(capped.push_page(&overflow_body).is_err());
        assert!(capped.finish().is_err());
    }

    fn itch_discovers_local_butler_caves_and_rejects_unverified_app_folders_with(
        column: &str,
    ) -> Result<()> {
        let temp = tempfile::tempdir()?;
        let appdata = temp.path().join("itch");
        let db_dir = appdata.join("db");
        let apps_dir = appdata.join("apps");
        let loc_dir = temp.path().join("ItchGames");
        let game_dir = loc_dir.join("celeste");
        let random_dir = apps_dir.join("random-unverified-folder");
        fs::create_dir_all(&db_dir)?;
        fs::create_dir_all(&game_dir)?;
        fs::create_dir_all(&random_dir)?;

        // Arbitrary folder under apps/ with a bare .exe but NO .itch.toml must NOT become a verified game.
        fs::write(random_dir.join("something.exe"), b"MZ")?;

        let exe_path = game_dir.join("Celeste.exe");
        fs::write(&exe_path, b"MZ")?;
        fs::write(
            game_dir.join(".itch.toml"),
            "[[actions]]\nname = \"play\"\npath = \"Celeste.exe\"\nargs = [\"--fullscreen\"]\n",
        )?;

        let db_path = db_dir.join("butler.db");
        {
            let conn = Connection::open(&db_path)?;
            conn.execute_batch(&format!(
                "CREATE TABLE install_locations (id TEXT PRIMARY KEY, path TEXT);
                 CREATE TABLE games (id INTEGER PRIMARY KEY, title TEXT, classification TEXT);
                 CREATE TABLE caves (
                     id TEXT PRIMARY KEY,
                     game_id INTEGER,
                     install_location_id TEXT,
                     {column} TEXT,
                     custom_install_folder TEXT,
                     verdict TEXT
                 );"
            ))?;
            conn.execute(
                "INSERT INTO install_locations VALUES ('loc1', ?1)",
                [loc_dir.to_string_lossy().as_ref()],
            )?;
            conn.execute("INSERT INTO games VALUES (1001, 'Celeste', 'game')", [])?;
            conn.execute(
                "INSERT INTO caves VALUES ('cave1', 1001, 'loc1', 'celeste', '', '')",
                [],
            )?;
        }

        let connector = Itch {
            appdata_dir: Some(appdata),
        };
        let snapshot = connector.discover(&AtomicBool::new(false))?;
        assert!(snapshot.complete);
        assert_eq!(snapshot.games.len(), 1);
        let g = &snapshot.games[0];
        assert_eq!(g.source_id, "1001");
        assert_eq!(g.title, "Celeste");
        assert_eq!(g.install_path.as_deref(), Some(game_dir.as_path()));
        assert_eq!(g.executable.as_deref(), Some(exe_path.as_path()));
        assert_eq!(
            g.launch,
            Some(LaunchTarget::Executable {
                path: exe_path,
                args: vec!["--fullscreen".into()],
                working_dir: Some(game_dir),
                env: vec![]
            })
        );
        Ok(())
    }

    #[test]
    fn itch_discovers_local_butler_caves_and_rejects_unverified_app_folders() -> Result<()> {
        itch_discovers_local_butler_caves_and_rejects_unverified_app_folders_with(
            "install_folder_name",
        )?;
        itch_discovers_local_butler_caves_and_rejects_unverified_app_folders_with("install_folder")
    }
}
