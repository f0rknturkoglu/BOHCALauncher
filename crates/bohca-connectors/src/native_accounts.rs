//! Provider identity verification is separate from game ownership reconciliation.
//! Upstream compatibility authorized by the user on 2026-10-17. No launcher
//! credential files, device identifiers, passwords or unrelated profiles are read.
use anyhow::{Result, ensure};
use bohca_core::{AccountFailure, NativeAccountIdentity as Identity, Source, Uuid};
use bohca_platform_windows::{self as platform, native_auth};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use url::Url;

const XBOX_CLIENT: &str = "38cd2fa8-66fd-4760-afb2-405eb65d5b0c";
const XBOX_RETURN: &str = "https://login.live.com/oauth20_desktop.srf";
const XBOX_SCOPE: &str = "Xboxlive.signin Xboxlive.offline_access";
const AMAZON_DEVICE: &str = "A2UMVHOX7UP4V7";
const AMAZON_CLIENT: &str = "3733646238643238366332613932346432653737653161663637373636363435234132554d56484f58375550345637";
const STEAM_RETURN: &str = "http://127.0.0.1:43821/bohca/steam";
mod inventory;
pub use inventory::sync;

#[derive(Serialize, Deserialize)]
struct Saved {
    refresh: String,
    id: String,
    #[serde(default)]
    serial: String,
}
struct AmazonSession {
    identity: Identity,
    access: String,
    refresh: String,
    serial: String,
}

fn nonce() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}
fn challenge(verifier: &str) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let bytes = Sha256::digest(verifier.as_bytes());
    let mut out = String::new();
    let mut bits = 0u32;
    let mut n = 0;
    for b in bytes {
        bits = (bits << 8) | b as u32;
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
fn query(uri: &str) -> Result<BTreeMap<String, String>> {
    let uri = Url::parse(uri).map_err(|_| AccountFailure::InvalidData)?;
    let mut fields = BTreeMap::new();
    for (k, v) in uri.query_pairs() {
        ensure!(
            fields.insert(k.into_owned(), v.into_owned()).is_none(),
            AccountFailure::InvalidData
        );
    }
    Ok(fields)
}
fn field(value: &Value, pointer: &str) -> Result<String> {
    let s = value
        .pointer(pointer)
        .and_then(Value::as_str)
        .ok_or(AccountFailure::InvalidData)?;
    ensure!(
        !s.is_empty() && s.len() <= 16384 && !s.chars().any(char::is_control),
        AccountFailure::InvalidData
    );
    Ok(s.into())
}
fn validate(identity: &Identity) -> Result<()> {
    ensure!(
        !identity.id.is_empty()
            && identity.id.len() <= 128
            && identity
                .id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)),
        AccountFailure::InvalidData
    );
    ensure!(
        !identity.label.trim().is_empty()
            && identity.label.len() <= 128
            && !identity.label.chars().any(char::is_control),
        AccountFailure::InvalidData
    );
    Ok(())
}
struct Client {
    http: reqwest::Client,
    cancel: Arc<AtomicBool>,
}
impl Client {
    async fn wait<T>(
        &self,
        future: impl std::future::Future<Output = reqwest::Result<T>>,
    ) -> Result<T> {
        tokio::pin!(future);
        loop {
            ensure!(
                !self.cancel.load(Ordering::Relaxed),
                AccountFailure::Cancelled
            );
            tokio::select! { result = &mut future => return result.map_err(|_| AccountFailure::Unavailable.into()), _ = tokio::time::sleep(Duration::from_millis(100)) => {} }
        }
    }
    async fn bytes(&self, request: reqwest::RequestBuilder) -> Result<Vec<u8>> {
        let mut response = self.wait(request.send()).await?;
        ensure!(
            response.status().is_success(),
            if matches!(response.status().as_u16(), 401 | 403) {
                AccountFailure::Expired
            } else {
                AccountFailure::Unavailable
            }
        );
        ensure!(
            response
                .content_length()
                .is_none_or(|v| v <= 8 * 1024 * 1024),
            AccountFailure::InvalidData
        );
        let mut bytes = Vec::new();
        while let Some(chunk) = self.wait(response.chunk()).await? {
            ensure!(
                bytes.len() + chunk.len() <= 8 * 1024 * 1024,
                AccountFailure::InvalidData
            );
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
    }
    async fn json<T: DeserializeOwned>(&self, request: reqwest::RequestBuilder) -> Result<T> {
        serde_json::from_slice(&self.bytes(request).await?)
            .map_err(|_| AccountFailure::InvalidData.into())
    }
    async fn post(&self, endpoint: &str, value: Value) -> Result<Value> {
        self.json(
            self.http
                .post(endpoint)
                .header("Content-Type", "application/json")
                .body(serde_json::to_vec(&value)?),
        )
        .await
    }
}

pub fn connect(
    source: Source,
    profile: PathBuf,
    interactive: bool,
    cancel: Arc<AtomicBool>,
) -> Result<Identity> {
    ensure!(
        matches!(source, Source::Xbox | Source::Amazon | Source::Steam) && profile.is_absolute(),
        "Unsupported native account"
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(900), async {
            let client = Client {
                http: reqwest::Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .connect_timeout(Duration::from_secs(10))
                    .timeout(Duration::from_secs(30))
                    .user_agent(concat!("BOHCA/", env!("CARGO_PKG_VERSION")))
                    .build()?,
                cancel: cancel.clone(),
            };
            let slot = slot(source, &profile)?;
            let saved = if !interactive && source != Source::Steam {
                Some(
                    serde_json::from_str::<Saved>(
                        &platform::read_secret(&slot)?.ok_or(AccountFailure::Expired)?,
                    )
                    .map_err(|_| AccountFailure::InvalidData)?,
                )
            } else {
                None
            };
            let (identity, refresh, serial) = match source {
                Source::Xbox => {
                    let (identity, refresh) = xbox(&client, profile, saved.as_ref()).await?;
                    (identity, refresh, String::new())
                }
                Source::Amazon => {
                    let s = amazon(&client, profile, saved.as_ref()).await?;
                    (s.identity, Some(s.refresh), s.serial)
                }
                Source::Steam => (steam(&client, profile).await?, None, String::new()),
                _ => return Err(AccountFailure::Unavailable.into()),
            };
            validate(&identity)?;
            if let Some(saved) = saved {
                ensure!(
                    saved.id == identity.id,
                    "Provider identity changed; reconnect explicitly. Previous library retained"
                );
            }
            ensure!(!cancel.load(Ordering::Relaxed), AccountFailure::Cancelled);
            if let Some(refresh) = refresh {
                platform::save_secret(
                    &slot,
                    &serde_json::to_string(&Saved {
                        refresh,
                        id: identity.id.clone(),
                        serial,
                    })?,
                )?;
            }
            Ok(identity)
        })
        .await
        .map_err(|_| AccountFailure::Unavailable)?
    })
}
fn slot(source: Source, profile: &std::path::Path) -> Result<String> {
    ensure!(profile.is_absolute(), "Absolute session directory required");
    Ok(format!(
        "native_refresh_{:x}",
        Sha256::digest(
            format!(
                "{}:{}",
                source.key(),
                profile.to_string_lossy().replace('/', "\\").to_lowercase()
            )
            .as_bytes()
        )
    ))
}
pub fn disconnect(source: Source, profile: PathBuf, cancel: Arc<AtomicBool>) -> Result<()> {
    ensure!(
        matches!(source, Source::Xbox | Source::Amazon | Source::Steam),
        "Unsupported native account"
    );
    platform::remove_secret(&slot(source, &profile)?)?;
    native_auth::run(source, profile, None, cancel)?;
    Ok(())
}

async fn xbox(
    client: &Client,
    profile: PathBuf,
    saved: Option<&Saved>,
) -> Result<(Identity, Option<String>)> {
    let state = nonce();
    let verifier = nonce();
    let grant = if let Some(saved) = saved {
        vec![
            ("grant_type", "refresh_token".into()),
            ("refresh_token", saved.refresh.clone()),
        ]
    } else {
        let mut start = Url::parse("https://login.live.com/oauth20_authorize.srf")?;
        start.query_pairs_mut().extend_pairs([
            ("client_id", XBOX_CLIENT),
            ("response_type", "code"),
            ("scope", XBOX_SCOPE),
            ("redirect_uri", XBOX_RETURN),
            ("state", &state),
            ("code_challenge", &challenge(&verifier)),
            ("code_challenge_method", "S256"),
        ]);
        let uri = native_auth::run(
            Source::Xbox,
            profile,
            Some(start.into()),
            client.cancel.clone(),
        )?;
        ensure!(
            native_auth::is_callback(Source::Xbox, &uri),
            AccountFailure::InvalidData
        );
        let q = query(&uri)?;
        ensure!(q.get("state") == Some(&state), AccountFailure::InvalidData);
        ensure!(!q.contains_key("error"), AccountFailure::Cancelled);
        vec![
            ("grant_type", "authorization_code".into()),
            (
                "code",
                q.get("code").ok_or(AccountFailure::InvalidData)?.clone(),
            ),
            ("code_verifier", verifier),
        ]
    };
    let mut form = grant;
    form.extend([
        ("client_id", XBOX_CLIENT.into()),
        ("scope", XBOX_SCOPE.into()),
        ("redirect_uri", XBOX_RETURN.into()),
    ]);
    let token: Value = client
        .json(
            client
                .http
                .post("https://login.live.com/oauth20_token.srf")
                .form(&form),
        )
        .await?;
    let access = field(&token, "/access_token")?;
    let refresh = field(&token, "/refresh_token")?;
    let user=client.post("https://user.auth.xboxlive.com/user/authenticate",json!({"Properties":{"AuthMethod":"RPS","SiteName":"user.auth.xboxlive.com","RpsTicket":format!("d={access}")},"RelyingParty":"http://auth.xboxlive.com","TokenType":"JWT"})).await?;
    let auth=client.post("https://xsts.auth.xboxlive.com/xsts/authorize",json!({"Properties":{"SandboxId":"RETAIL","UserTokens":[field(&user,"/Token")?]},"RelyingParty":"http://xboxlive.com","TokenType":"JWT"})).await?;
    let id = field(&auth, "/DisplayClaims/xui/0/xid")?;
    ensure!(
        id.bytes().all(|b| b.is_ascii_digit()) && id.len() <= 20,
        AccountFailure::InvalidData
    );
    let header = format!(
        "XBL3.0 x={};{}",
        field(&auth, "/DisplayClaims/xui/0/uhs")?,
        field(&auth, "/Token")?
    );
    let profile: Value = client
        .json(
            client
                .http
                .post("https://profile.xboxlive.com/users/batch/profile/settings")
                .header("x-xbl-contract-version", "2")
                .header("Authorization", header)
                .header("Content-Type", "application/json")
                .body(serde_json::to_vec(
                    &json!({"settings":["GameDisplayName"],"userIds":[id.clone()]}),
                )?),
        )
        .await?;
    ensure!(
        field(&profile, "/profileUsers/0/id")? == id,
        AccountFailure::InvalidData
    );
    let settings = profile
        .pointer("/profileUsers/0/settings")
        .and_then(Value::as_array)
        .ok_or(AccountFailure::InvalidData)?;
    let label = settings
        .iter()
        .find(|v| v.get("id").and_then(Value::as_str) == Some("GameDisplayName"))
        .and_then(|v| v.get("value"))
        .and_then(Value::as_str)
        .ok_or(AccountFailure::InvalidData)?
        .into();
    Ok((Identity { id, label }, Some(refresh)))
}

async fn amazon(client: &Client, profile: PathBuf, saved: Option<&Saved>) -> Result<AmazonSession> {
    let (tokens, expected_id, serial) = if let Some(saved) = saved {
        (client.post("https://api.amazon.com/auth/token",json!({"app_name":"AGSLauncher","app_version":"3.0.9495.3","source_token":saved.refresh,"requested_token_type":"access_token","source_token_type":"refresh_token"})).await?,Some(saved.id.clone()),saved.serial.clone())
    } else {
        let state = nonce();
        let verifier = nonce();
        let return_to = format!("https://www.amazon.com/?bohca_state={state}");
        let mut start = Url::parse("https://www.amazon.com/ap/signin")?;
        start.query_pairs_mut().extend_pairs([
            ("openid.ns", "http://specs.openid.net/auth/2.0"),
            (
                "openid.claimed_id",
                "http://specs.openid.net/auth/2.0/identifier_select",
            ),
            (
                "openid.identity",
                "http://specs.openid.net/auth/2.0/identifier_select",
            ),
            ("openid.mode", "checkid_setup"),
            ("openid.oa2.scope", "device_auth_access"),
            ("openid.ns.oa2", "http://www.amazon.com/ap/ext/oauth/2"),
            ("openid.oa2.response_type", "code"),
            ("openid.oa2.code_challenge_method", "S256"),
            ("openid.oa2.client_id", &format!("device:{AMAZON_CLIENT}")),
            ("openid.return_to", &return_to),
            ("openid.pape.max_auth_age", "0"),
            ("openid.assoc_handle", "amzn_sonic_games_launcher"),
            ("pageId", "amzn_sonic_games_launcher"),
            ("marketPlaceId", "ATVPDKIKX0DER"),
            ("openid.oa2.code_challenge", &challenge(&verifier)),
        ]);
        let uri = native_auth::run(
            Source::Amazon,
            profile,
            Some(start.into()),
            client.cancel.clone(),
        )?;
        ensure!(
            native_auth::is_callback(Source::Amazon, &uri),
            AccountFailure::InvalidData
        );
        let q = query(&uri)?;
        ensure!(
            q.get("bohca_state") == Some(&state),
            AccountFailure::InvalidData
        );
        let code = q
            .get("openid.oa2.authorization_code")
            .ok_or(AccountFailure::Cancelled)?;
        let serial = nonce();
        let response=client.post("https://api.amazon.com/auth/register",json!({"auth_data":{"use_global_authentication":false,"authorization_code":code,"code_verifier":verifier,"code_algorithm":"SHA-256","client_id":AMAZON_CLIENT,"client_domain":"DeviceLegacy"},"registration_data":{"app_name":"AGSLauncher for Windows","app_version":"1.0.0","device_model":"Windows","device_serial":serial,"device_type":AMAZON_DEVICE,"domain":"Device","os_version":"10.0"},"requested_extensions":["customer_info","device_info"],"requested_token_type":["bearer"]})).await?;
        (
            response
                .pointer("/response/success/tokens/bearer")
                .ok_or(AccountFailure::InvalidData)?
                .clone(),
            None,
            serial,
        )
    };
    let access = field(&tokens, "/access_token")?;
    let profile: Value = client
        .json(
            client
                .http
                .get("https://api.amazon.com/user/profile")
                .bearer_auth(&access),
        )
        .await?;
    let id = field(&profile, "/user_id")?;
    if let Some(expected) = expected_id {
        ensure!(expected == id, AccountFailure::InvalidData);
    }
    let label = field(&profile, "/name")?;
    let refresh = tokens
        .get("refresh_token")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| saved.map(|s| s.refresh.clone()))
        .ok_or(AccountFailure::Expired)?;
    Ok(AmazonSession {
        identity: Identity { id, label },
        access,
        refresh,
        serial,
    })
}

async fn steam(client: &Client, profile: PathBuf) -> Result<Identity> {
    let state = nonce();
    let return_to = format!("{STEAM_RETURN}?state={state}");
    let mut start = Url::parse("https://steamcommunity.com/openid/login")?;
    start.query_pairs_mut().extend_pairs([
        ("openid.ns", "http://specs.openid.net/auth/2.0"),
        ("openid.mode", "checkid_setup"),
        ("openid.return_to", &return_to),
        ("openid.realm", "http://127.0.0.1:43821/"),
        (
            "openid.identity",
            "http://specs.openid.net/auth/2.0/identifier_select",
        ),
        (
            "openid.claimed_id",
            "http://specs.openid.net/auth/2.0/identifier_select",
        ),
    ]);
    let uri = native_auth::run(
        Source::Steam,
        profile,
        Some(start.into()),
        client.cancel.clone(),
    )?;
    ensure!(
        native_auth::is_callback(Source::Steam, &uri),
        AccountFailure::InvalidData
    );
    let mut fields = query(&uri)?;
    let id = steam_assertion(&fields, &state, &return_to)?;
    fields.retain(|k, _| k.starts_with("openid."));
    fields.insert("openid.mode".into(), "check_authentication".into());
    let response = client
        .bytes(
            client
                .http
                .post("https://steamcommunity.com/openid/login")
                .form(&fields),
        )
        .await?;
    ensure!(
        std::str::from_utf8(&response)
            .is_ok_and(|s| s.lines().any(|l| l.trim() == "is_valid:true")),
        AccountFailure::Expired
    );
    Ok(Identity {
        label: format!("Steam {id}"),
        id,
    })
}
fn steam_assertion(q: &BTreeMap<String, String>, state: &str, return_to: &str) -> Result<String> {
    ensure!(
        q.get("state").is_some_and(|s| s == state)
            && q.get("openid.return_to").is_some_and(|s| s == return_to)
            && q.get("openid.mode").is_some_and(|s| s == "id_res")
            && q.get("openid.ns")
                .is_some_and(|s| s == "http://specs.openid.net/auth/2.0")
            && q.get("openid.op_endpoint")
                .is_some_and(|s| s == "https://steamcommunity.com/openid/login"),
        AccountFailure::InvalidData
    );
    let claimed = q
        .get("openid.claimed_id")
        .ok_or(AccountFailure::InvalidData)?;
    ensure!(
        q.get("openid.identity") == Some(claimed),
        AccountFailure::InvalidData
    );
    let signed = q.get("openid.signed").ok_or(AccountFailure::InvalidData)?;
    for field in [
        "claimed_id",
        "identity",
        "return_to",
        "op_endpoint",
        "response_nonce",
        "assoc_handle",
    ] {
        ensure!(
            signed.split(',').any(|s| s == field),
            AccountFailure::InvalidData
        );
    }
    let id = claimed
        .strip_prefix("https://steamcommunity.com/openid/id/")
        .ok_or(AccountFailure::InvalidData)?;
    ensure!(
        id.len() == 17 && id.bytes().all(|b| b.is_ascii_digit()),
        AccountFailure::InvalidData
    );
    Ok(id.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn steam_assertion_binds_signed_identity_return_and_state() -> Result<()> {
        let state = "fixture-state";
        let return_to = format!("{STEAM_RETURN}?state={state}");
        let mut q = BTreeMap::from([
            ("state".into(), state.into()),
            (
                "openid.ns".into(),
                "http://specs.openid.net/auth/2.0".into(),
            ),
            ("openid.mode".into(), "id_res".into()),
            (
                "openid.op_endpoint".into(),
                "https://steamcommunity.com/openid/login".into(),
            ),
            (
                "openid.claimed_id".into(),
                "https://steamcommunity.com/openid/id/76561198000000001".into(),
            ),
            (
                "openid.identity".into(),
                "https://steamcommunity.com/openid/id/76561198000000001".into(),
            ),
            ("openid.return_to".into(), return_to.clone()),
            (
                "openid.signed".into(),
                "op_endpoint,claimed_id,identity,return_to,response_nonce,assoc_handle".into(),
            ),
        ]);
        assert_eq!(steam_assertion(&q, state, &return_to)?, "76561198000000001");
        assert!(steam_assertion(&q, "another-state", &return_to).is_err());
        let valid = q.clone();
        for (key, value) in [
            (
                "openid.identity",
                "https://steamcommunity.com/openid/id/76561198000000002",
            ),
            ("openid.op_endpoint", "https://evil.test/openid"),
            ("openid.return_to", "http://127.0.0.1:43821/elsewhere"),
            ("openid.signed", "op_endpoint,return_to"),
            (
                "openid.claimed_id",
                "https://steamcommunity.com.evil.test/openid/id/76561198000000001",
            ),
        ] {
            q = valid.clone();
            q.insert(key.into(), value.into());
            assert!(steam_assertion(&q, state, &return_to).is_err());
        }
        Ok(())
    }
    #[test]
    fn cancelled_sign_in_does_not_open_a_browser_or_read_saved_credentials() {
        let cancel = Arc::new(AtomicBool::new(true));
        let result = connect(
            Source::Xbox,
            PathBuf::from("C:/bohca-fixture/not-created"),
            true,
            cancel,
        );
        assert!(matches!(
            result
                .err()
                .and_then(|e| e.downcast::<AccountFailure>().ok()),
            Some(AccountFailure::Cancelled)
        ));
    }
    #[test]
    fn pkce_and_duplicate_callback_validation() -> Result<()> {
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        assert!(query("https://login.live.com/oauth20_desktop.srf?code=a&code=b").is_err());
        assert_ne!(
            slot(Source::Xbox, std::path::Path::new("C:/test/auth/xbox"))?,
            slot(Source::Amazon, std::path::Path::new("C:/test/auth/amazon"))?
        );
        assert!(steam_assertion(&BTreeMap::new(), "state", "return").is_err());
        assert!(
            validate(&Identity {
                id: "id".into(),
                label: "\n".into()
            })
            .is_err()
        );
        Ok(())
    }
}
