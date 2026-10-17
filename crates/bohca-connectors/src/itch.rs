//! First-class itch.io connector:
//! 1. Authenticated owned-library sync via the official itch.io HTTP API
//!    (`https://api.itch.io/profile` and `https://api.itch.io/profile/owned-keys`).
//! 2. Read-only local installation discovery from `%APPDATA%\itch\db\butler.db`,
//!    `%APPDATA%\itch\apps`, and `.itch.toml` manifests without requiring `butlerd`.
use super::*;
use rusqlite::{Connection, OpenFlags, OptionalExtension};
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
struct ItchProfileEnvelope {
    user: Option<ItchUser>,
    #[serde(default)]
    errors: Vec<String>,
}

#[derive(Deserialize)]
struct ItchUser {
    id: u64,
    username: String,
    #[serde(default)]
    display_name: Option<String>,
}

#[derive(Deserialize)]
struct ItchOwnedKeysPage {
    #[serde(default)]
    owned_keys: Vec<ItchOwnedKey>,
    #[serde(default)]
    per_page: Option<usize>,
    #[serde(default)]
    errors: Vec<String>,
}

#[derive(Deserialize)]
struct ItchOwnedKey {
    #[serde(default)]
    purchase_id: Option<u64>,
    game: Option<ItchApiGame>,
}

#[derive(Deserialize)]
struct ItchApiGame {
    id: u64,
    title: String,
    #[serde(default)]
    classification: Option<String>,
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
        !token.is_empty() && token.len() <= 512 && !token.chars().any(char::is_control),
        "itch.io API key is missing or invalid; configure your API key in Settings or Sources"
    );
    let client = reqwest::Client::builder()
        .user_agent("BOHCA-Launcher/0.6.0")
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|_| AccountFailure::Unavailable)?;

    if let Some(cb) = progress {
        cb(AccountProgress {
            source: Source::Itch,
            state: AccountState::Connecting,
            message: "Verifying itch.io account profile...".into(),
        });
    }

    let base = api_base.trim_end_matches('/');
    let profile_resp = client
        .get(format!("{base}/profile"))
        .header("Authorization", format!("Bearer {token}"))
        .send()
        .await
        .map_err(|_| AccountFailure::Unavailable)?;
    if matches!(profile_resp.status().as_u16(), 401 | 403) {
        bail!(AccountFailure::Expired);
    }
    ensure!(
        profile_resp.status().is_success(),
        AccountFailure::Unavailable
    );
    let profile_text = profile_resp
        .text()
        .await
        .map_err(|_| AccountFailure::Unavailable)?;
    let (user_id, label) = parse_profile_response(&profile_text)?;

    let mut collector = ItchOwnedCollector::new(user_id, label);
    for page in 1..=MAX_API_PAGES {
        check_cancel(cancel)?;
        if let Some(cb) = progress {
            cb(AccountProgress {
                source: Source::Itch,
                state: AccountState::Refreshing,
                message: format!("Fetching itch.io owned keys (page {page})..."),
            });
        }
        let resp = client
            .get(format!("{base}/profile/owned-keys?page={page}"))
            .header("Authorization", format!("Bearer {token}"))
            .send()
            .await
            .map_err(|_| AccountFailure::Unavailable)?;
        if matches!(resp.status().as_u16(), 401 | 403) {
            bail!(AccountFailure::Expired);
        }
        ensure!(resp.status().is_success(), AccountFailure::Unavailable);
        let body = resp.text().await.map_err(|_| AccountFailure::Unavailable)?;
        let has_more = collector.push_page(&body)?;
        if !has_more {
            break;
        }
    }
    collector.finish()
}

pub fn parse_profile_response(json: &str) -> Result<(u64, String)> {
    let env: ItchProfileEnvelope =
        serde_json::from_str(json).map_err(|_| AccountFailure::InvalidData)?;
    if !env.errors.is_empty() {
        let joined = env.errors.join("; ");
        if joined.to_ascii_lowercase().contains("invalid key")
            || joined.to_ascii_lowercase().contains("unauthorized")
        {
            bail!(AccountFailure::Expired);
        }
        bail!(AccountFailure::Unavailable);
    }
    let user = env.user.ok_or(AccountFailure::InvalidData)?;
    ensure!(user.id > 0, AccountFailure::InvalidData);
    let label = user
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| user.username.trim())
        .to_owned();
    ensure!(
        !label.is_empty() && label.len() <= 128 && !label.chars().any(char::is_control),
        AccountFailure::InvalidData
    );
    Ok((user.id, label))
}

pub struct ItchOwnedCollector {
    user_id: u64,
    label: String,
    games_by_id: BTreeMap<String, DiscoveredGame>,
    pages: u32,
}

impl ItchOwnedCollector {
    pub fn new(user_id: u64, label: String) -> Self {
        Self {
            user_id,
            label,
            games_by_id: BTreeMap::new(),
            pages: 0,
        }
    }

    /// Parse one `/profile/owned-keys` response page and return `true` if
    /// another page should be requested.
    pub fn push_page(&mut self, json: &str) -> Result<bool> {
        let parsed: ItchOwnedKeysPage =
            serde_json::from_str(json).map_err(|_| AccountFailure::InvalidData)?;
        if !parsed.errors.is_empty() {
            bail!(AccountFailure::Unavailable);
        }
        self.pages += 1;
        let count = parsed.owned_keys.len();
        let per_page = parsed.per_page.unwrap_or(50).max(1);
        for key in parsed.owned_keys {
            let Some(game) = key.game else {
                continue;
            };
            if game.id == 0 {
                continue;
            }
            let title = game.title.trim().to_owned();
            if title.is_empty() || title.len() > 2048 || title.contains('\0') {
                continue;
            }
            let source_id = game.id.to_string();
            let claim_type = if key.purchase_id.is_some_and(|p| p > 0) {
                "purchase"
            } else {
                "claimed_or_bundle"
            };
            let content_type = game
                .classification
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
                .unwrap_or("game")
                .to_owned();

            if let Some(existing) = self.games_by_id.get_mut(&source_id) {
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
        Ok(count >= per_page && self.pages < MAX_API_PAGES)
    }

    pub fn finish(self) -> Result<ConnectedInventory> {
        ensure!(
            self.user_id > 0 && !self.label.is_empty(),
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

/// Optional OAuth 2.0 loopback token receiver when a user has configured an
/// itch.io OAuth `client_id` (`https://itch.io/user/oauth`).
/// Because itch.io's implicit OAuth returns `#access_token=...` in the URL
/// fragment, the local loopback page extracts `location.hash` in-browser and
/// posts it back to `127.0.0.1` over loopback only.
pub fn oauth_loopback_token(client_id: &str, cancel: &AtomicBool) -> Result<String> {
    let client_id = client_id.trim();
    ensure!(
        !client_id.is_empty()
            && client_id.len() <= 128
            && client_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)),
        "Invalid itch.io OAuth Client ID"
    );
    let listener = TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let redirect = format!("http://127.0.0.1:{port}/callback");
    let mut auth_url = url::Url::parse("https://itch.io/user/oauth")?;
    auth_url
        .query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("scope", "profile:me profile:owned")
        .append_pair("response_type", "token")
        .append_pair("redirect_uri", &redirect);
    bohca_platform_windows::open_https_url(auth_url.as_str())?;

    let deadline = std::time::Instant::now() + Duration::from_secs(120);
    while std::time::Instant::now() < deadline {
        check_cancel(cancel)?;
        if let Ok((mut stream, _)) = listener.accept() {
            stream.set_read_timeout(Some(Duration::from_secs(5)))?;
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]);
            let first_line = req.lines().next().unwrap_or_default();
            if let Some(rest) = first_line.strip_prefix("GET /token?access_token=") {
                let token = rest
                    .split_whitespace()
                    .next()
                    .unwrap_or_default()
                    .split('&')
                    .next()
                    .unwrap_or_default()
                    .trim();
                let resp = "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nConnection: close\r\n\r\nitch.io connected! You may close this tab and return to BOHCA Launcher.";
                let _ = stream.write_all(resp.as_bytes());
                ensure!(!token.is_empty(), "Empty token received from itch.io OAuth");
                return Ok(token.to_owned());
            } else {
                let html = "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nConnection: close\r\n\r\n<!doctype html><html><body style='background:#0c1017;color:#eef3fb;font-family:sans-serif;padding:32px'><h3>Completing itch.io sign-in...</h3><script>const h=new URLSearchParams(location.hash.slice(1));const t=h.get('access_token');if(t){location.replace('/token?access_token='+encodeURIComponent(t));}else{document.body.innerHTML='<h3>No access_token found in callback URL.</h3>';}</script></body></html>";
                let _ = stream.write_all(html.as_bytes());
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    bail!("Timed out waiting for itch.io browser authorization")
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
                .push("APPDATA directory is unavailable for itch.io scan".into());
            return Ok(snapshot);
        };
        if !root.is_dir() {
            snapshot.complete = false;
            snapshot.warnings.push(format!(
                "itch.io app directory not found at {}; previous installations retained",
                root.display()
            ));
            return Ok(snapshot);
        }

        let mut by_id: HashMap<String, DiscoveredGame> = HashMap::new();
        let db_path = root.join("db").join("butler.db");
        if db_path.is_file() {
            match discover_from_butler_db(&db_path, cancel) {
                Ok((games, warnings)) => {
                    for w in warnings {
                        if snapshot.warnings.len() < 50 {
                            snapshot.warnings.push(w);
                        }
                    }
                    for g in games {
                        by_id.insert(g.source_id.clone(), g);
                    }
                }
                Err(e) => {
                    snapshot.complete = false;
                    snapshot.warnings.push(format!(
                        "Could not read itch butler.db ({}): {e}",
                        db_path.display()
                    ));
                }
            }
        }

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
                if by_id
                    .values()
                    .any(|g| g.install_path.as_deref() == Some(path.as_path()))
                {
                    continue;
                }
                let exe = resolve_itch_executable(&path, None);
                let launch = exe
                    .as_ref()
                    .map(|(exe_path, args)| LaunchTarget::Executable {
                        path: exe_path.clone(),
                        args: args.clone(),
                        working_dir: Some(path.clone()),
                    });
                if let Some(target) = &launch
                    && target.validate().is_err()
                {
                    continue;
                }
                let source_id = format!("local:{folder_name}");
                let mut identities = BTreeMap::new();
                identities.insert("product_id".into(), source_id.clone());
                by_id.entry(source_id.clone()).or_insert(DiscoveredGame {
                    identities,
                    source_id,
                    title: folder_name.replace(['-', '_'], " "),
                    install_path: Some(path),
                    executable: exe.map(|(p, _)| p),
                    launch,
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

fn discover_from_butler_db(
    db_path: &Path,
    cancel: &AtomicBool,
) -> Result<(Vec<DiscoveredGame>, Vec<String>)> {
    let replica = open_butler_replica(db_path, cancel)?;
    let conn = &replica.conn;
    let mut warnings = Vec::new();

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

    let mut stmt = conn.prepare(
        "SELECT c.game_id, COALESCE(g.title, ''), COALESCE(g.classification, 'game'),
                COALESCE(c.install_location_id, ''), COALESCE(c.install_folder, ''),
                COALESCE(c.custom_install_folder, ''), COALESCE(c.verdict, '')
         FROM caves c
         LEFT JOIN games g ON g.id = c.game_id
         LIMIT 10001",
    )?;
    let mut rows = stmt.query([])?;
    let mut games = Vec::new();
    let mut count = 0usize;
    while let Some(row) = rows.next()? {
        check_cancel(cancel)?;
        count += 1;
        if count > MAX_CAVE_ROWS {
            warnings.push("itch.io cave row limit exceeded; scan is partial".into());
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
            continue;
        };
        let available = install_dir.is_dir();
        if !available {
            warnings.push(format!(
                "itch.io installation directory unavailable for game {game_id}: {}",
                install_dir.display()
            ));
            continue;
        }

        let title = if !raw_title.trim().is_empty() {
            raw_title.trim().to_owned()
        } else {
            install_dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("itch.io Game")
                .to_owned()
        };

        let resolved_exe = resolve_itch_executable(&install_dir, verdict.as_ref());
        let launch = resolved_exe
            .as_ref()
            .map(|(exe_path, args)| LaunchTarget::Executable {
                path: exe_path.clone(),
                args: args.clone(),
                working_dir: Some(install_dir.clone()),
            });
        if let Some(target) = &launch
            && let Err(e) = target.validate()
        {
            warnings.push(format!("itch.io {game_id}: {e}"));
            continue;
        }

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
            executable: resolved_exe.map(|(p, _)| p),
            launch,
            owned: false,
            subscription: false,
            imported_playtime_seconds: None,
        });
    }
    Ok((games, warnings))
}

/// Resolve the primary executable and optional launch arguments from `.itch.toml`,
/// butler `verdict` candidates, or a shallow directory scan.
pub fn resolve_itch_executable(
    install_dir: &Path,
    verdict: Option<&ButlerVerdict>,
) -> Option<(PathBuf, Vec<String>)> {
    let manifest_path = install_dir.join(".itch.toml");
    if manifest_path.is_file()
        && let Ok(text) = read_bounded(&manifest_path)
        && let Some((rel, args)) = parse_itch_toml_play_action(&text)
        && let Ok(candidate) = child_path(install_dir, &rel.replace('/', "\\"))
        && candidate.is_file()
    {
        return Some((candidate, args));
    }

    if let Some(v) = verdict {
        for cand in &v.candidates {
            if cand.flavor.as_deref().is_some_and(|f| {
                !f.eq_ignore_ascii_case("windows")
                    && !f.eq_ignore_ascii_case("pe")
                    && !f.eq_ignore_ascii_case("script")
            }) {
                continue;
            }
            if let Ok(candidate) = child_path(install_dir, &cand.path.replace('/', "\\"))
                && candidate.is_file()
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
        if !path.is_empty() {
            if name.eq_ignore_ascii_case("play") || best_path.is_none() {
                best_path = Some(path);
                best_args = args;
                if name.eq_ignore_ascii_case("play") {
                    break;
                }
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
        "itch butler.db/sidecar is not a regular bounded file"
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
        "itch butler.db has an active rollback journal; retry when itch is idle"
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
        ensure!(check == "ok", "itch butler.db integrity check failed");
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
    fn itch_owned_keys_deduplicates_and_tracks_purchase_provenance() -> Result<()> {
        let profile_json =
            r#"{"user":{"id":424242,"username":"indiefan","display_name":"Indie Fan"}}"#;
        let (uid, label) = parse_profile_response(profile_json)?;
        assert_eq!(uid, 424242);
        assert_eq!(label, "Indie Fan");

        let mut collector = ItchOwnedCollector::new(uid, label);
        // Page 1 has two keys for game 1001 (one bundle claim, one direct purchase)
        // and one key for game 2002 (bundle/claim only).
        let page1 = r#"{
            "per_page": 2,
            "owned_keys": [
                {"id": 999001, "game_id": 1001, "game": {"id": 1001, "title": "Celeste", "classification": "game"}},
                {"id": 999002, "game_id": 2002, "game": {"id": 2002, "title": "A Short Hike", "classification": "game"}}
            ]
        }"#;
        let more = collector.push_page(page1)?;
        assert!(more);

        let page2 = r#"{
            "per_page": 2,
            "owned_keys": [
                {"id": 999003, "purchase_id": 555, "game_id": 1001, "game": {"id": 1001, "title": "Celeste", "classification": "game"}}
            ]
        }"#;
        let more2 = collector.push_page(page2)?;
        assert!(!more2);

        let inv = collector.finish()?;
        assert_eq!(inv.account_key, "itch:424242");
        assert_eq!(inv.mode, ConnectionMode::ItchApi);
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
        // Ensure raw download key IDs (999001, 999003) are never stored in identities.
        assert!(
            !celeste
                .identities
                .values()
                .any(|v| v.contains("999001") || v.contains("999003"))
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
    fn itch_discovers_local_butler_caves_and_itch_toml() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let appdata = temp.path().join("itch");
        let db_dir = appdata.join("db");
        let loc_dir = temp.path().join("ItchGames");
        let game_dir = loc_dir.join("celeste");
        fs::create_dir_all(&db_dir)?;
        fs::create_dir_all(&game_dir)?;

        let exe_path = game_dir.join("Celeste.exe");
        fs::write(&exe_path, b"MZ")?;
        fs::write(
            game_dir.join(".itch.toml"),
            "[[actions]]\nname = \"play\"\npath = \"Celeste.exe\"\nargs = [\"--fullscreen\"]\n",
        )?;

        let db_path = db_dir.join("butler.db");
        {
            let conn = Connection::open(&db_path)?;
            conn.execute_batch(
                "CREATE TABLE install_locations (id TEXT PRIMARY KEY, path TEXT);
                 CREATE TABLE games (id INTEGER PRIMARY KEY, title TEXT, classification TEXT);
                 CREATE TABLE caves (
                     id TEXT PRIMARY KEY,
                     game_id INTEGER,
                     install_location_id TEXT,
                     install_folder TEXT,
                     custom_install_folder TEXT,
                     verdict TEXT
                 );",
            )?;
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
            })
        );
        Ok(())
    }
}
