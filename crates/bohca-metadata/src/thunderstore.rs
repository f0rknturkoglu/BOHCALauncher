//! Mods from Thunderstore: which games have some, what there is for one of them, and the files.
//! Only its own servers are asked, and nothing about the person or this PC is sent.
use crate::Told as _;
use crate::{
    bounded_response,
    fetch::{End, Fetcher, Watch},
    safe_http,
    updates::to_hex,
};
use anyhow::{Context, Result, bail, ensure};
use aws_lc_rs::digest;
use bohca_core::{
    mods::{
        Get, LoaderKind, ModGame, ModList, Package, Rule, Shelf, compare_versions, is_name,
        is_version,
    },
    t,
};
use flate2::read::GzDecoder;
use reqwest::{Client, StatusCode, Url, redirect::Policy};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use tokio::task::JoinSet;

const LARGEST_ANSWER: usize = 64 * 1024 * 1024;
/// A part of the list, unpacked.
const LARGEST_PART: u64 = 1024 * 1024 * 1024;
const LARGEST_MOD: u64 = 4 * 1024 * 1024 * 1024;
const LARGEST_PROFILE: usize = 32 * 1024 * 1024;
const AT_ONCE: usize = 4;
const LONGEST_ABOUT: usize = 260;
const HOME: &str = "thunderstore.io";

#[derive(Clone)]
pub struct Thunderstore {
    client: Client,
    fetcher: Fetcher,
    base: String,
    /// The servers that may be asked. A test server is only one.
    domain: String,
}

/// Whether an address is on this domain, over a safe connection.
fn is_at(url: &Url, domain: &str) -> bool {
    let host = url.host_str().unwrap_or_default();
    let fits = |host: &str| host == domain || host.ends_with(&format!(".{domain}"));
    if domain == HOME {
        url.scheme() == "https" && fits(host)
    } else {
        host == domain
    }
}

impl Thunderstore {
    pub fn new() -> Result<Self> {
        // A development build can be pointed at a test server. A release cannot.
        #[cfg(debug_assertions)]
        if let Ok(address) = std::env::var("BOHCA_TEST_MODS") {
            return Self::at(&address, "127.0.0.1");
        }
        Self::at("https://thunderstore.io", HOME)
    }

    fn at(base: &str, domain: &str) -> Result<Self> {
        let place = domain.to_owned();
        let redirects = move || {
            let place = place.clone();
            Policy::custom(move |next| {
                if next.previous().len() < 5 && is_at(next.url(), &place) {
                    next.follow()
                } else {
                    next.stop()
                }
            })
        };
        Ok(Self {
            client: Client::builder()
                .https_only(domain == HOME)
                .redirect(redirects())
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(120))
                .user_agent("BOHCA")
                .build()?,
            fetcher: Fetcher::with_redirects(domain == HOME, redirects())?,
            base: base.trim_end_matches('/').to_owned(),
            domain: domain.to_owned(),
        })
    }

    async fn ask(&self, address: &str, limit: usize) -> Result<Vec<u8>> {
        let answer = self.look_for(address, limit).await?;
        answer.context(t!("mods.not_at_thunderstore"))
    }

    /// Nothing if there is no such address.
    async fn look_for(&self, address: &str, limit: usize) -> Result<Option<Vec<u8>>> {
        let url = Url::parse(address)?;
        ensure!(is_at(&url, &self.domain), t!("mods.unknown_answer"));
        let response = self.client.get(url).send_told().await.map_err(safe_http)?;
        let status = response.status();
        if status == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        ensure!(
            status.is_success(),
            t!("fetch.server_said", status = status.as_u16())
        );
        bounded_response(response, limit).await.map(Some)
    }

    /// The games that have mods here and can be started with them.
    pub async fn games(&self) -> Result<ModList> {
        let address = format!("{}/api/experimental/schema/dev/latest/", self.base);
        let list = games(&self.ask(&address, LARGEST_ANSWER).await?)?;
        ensure!(!list.games.is_empty(), t!("mods.unknown_answer"));
        Ok(list)
    }

    /// Brings the list of a game up to date. Only parts that changed are fetched.
    pub async fn refresh(
        &self,
        game: &str,
        file: &Path,
        now: i64,
        progress: impl Fn(usize, usize),
        stop: impl Fn() -> bool,
    ) -> Result<Option<Catalogue>> {
        ensure!(is_key(game), t!("mods.unknown_answer"));
        let address = format!("{}/c/{game}/api/v1/package-listing-index/", self.base);
        let answer = self.ask(&address, LARGEST_ANSWER).await?;
        let addresses: Vec<String> =
            serde_json::from_reader(unpacked(&answer)).context(t!("mods.unknown_answer"))?;
        let mut before = Catalogue::load(file).unwrap_or_default();
        let mut parts: Vec<Option<Part>> = Vec::new();
        let mut wanted = Vec::new();
        for address in &addresses {
            let name = part_name(address).context(t!("mods.unknown_answer"))?;
            let known = before.parts.iter().position(|part| part.name == name);
            let known = known.map(|at| before.parts.swap_remove(at));
            if known.is_none() {
                wanted.push((parts.len(), name.to_owned(), address.clone()));
            }
            parts.push(known);
        }
        let (mut done, all) = (0, wanted.len());
        progress(done, all);
        let mut wanted = wanted.into_iter();
        let mut running = JoinSet::new();
        loop {
            if stop() {
                return Ok(None);
            }
            while running.len() < AT_ONCE
                && let Some((at, name, address)) = wanted.next()
            {
                let this = self.clone();
                running.spawn(async move {
                    let bytes = this.ask(&address, LARGEST_ANSWER).await?;
                    let read = move || read_part(name, &bytes);
                    anyhow::Ok((at, tokio::task::spawn_blocking(read).await??))
                });
            }
            let Some(result) = running.join_next().await else {
                break;
            };
            let (at, part) = result??;
            parts[at] = Some(part);
            done += 1;
            progress(done, all);
        }
        let catalogue = Catalogue {
            read_at: now,
            parts: parts.into_iter().flatten().collect(),
        };
        catalogue.save(file)?;
        Ok(Some(catalogue))
    }

    /// Fetches a mod. Nothing if it was stopped.
    pub async fn fetch(
        &self,
        get: &Get,
        folder: &Path,
        watch: &dyn Watch,
    ) -> Result<Option<PathBuf>> {
        ensure!(
            is_name(&get.name) && is_version(&get.version),
            t!("mods.unknown_answer")
        );
        let (maker, own) = get.name.rsplit_once('-').unwrap_or_default();
        let address = format!(
            "{}/package/download/{maker}/{own}/{}/",
            self.base, get.version
        );
        let name = format!("{}-{}.zip", get.name, get.version);
        let found = self.fetcher.look_for(&address, &name, None).await?;
        let found = found.with_context(|| t!("mods.gone", name = get.name))?;
        ensure!(
            found.size <= LARGEST_MOD && (get.size == 0 || get.size == found.size),
            t!("fetch.damaged", name = name)
        );
        match self.fetcher.fetch(&found, folder, watch).await? {
            End::Whole(file) => Ok(Some(file)),
            End::Stopped => Ok(None),
            End::Expired => bail!(t!("mods.gone", name = get.name)),
        }
    }

    /// Leaves a profile there for others. Returns the code that they need.
    pub async fn share(&self, profile: String) -> Result<String> {
        #[derive(Deserialize)]
        struct Answer {
            key: String,
        }
        let address = format!("{}/api/experimental/legacyprofile/create/", self.base);
        let request = (self.client.post(address))
            .header("Content-Type", "application/octet-stream")
            .body(profile);
        let response = request.send_told().await.map_err(safe_http)?;
        let status = response.status();
        ensure!(
            status.is_success(),
            t!("fetch.server_said", status = status.as_u16())
        );
        let answer = bounded_response(response, 4096).await?;
        let answer: Answer = serde_json::from_slice(&answer).context(t!("mods.unknown_answer"))?;
        ensure!(is_code(&answer.key), t!("mods.unknown_answer"));
        Ok(answer.key)
    }

    pub async fn shared(&self, code: &str) -> Result<String> {
        let code = code.trim();
        ensure!(is_code(code), t!("mods.not_a_code"));
        let address = format!("{}/api/experimental/legacyprofile/get/{code}/", self.base);
        let answer = self.look_for(&address, LARGEST_PROFILE).await?;
        let answer = answer.context(t!("mods.unknown_code"))?;
        String::from_utf8(answer).context(t!("mods.not_a_profile"))
    }
}

/// The picture of a mod.
pub fn icon(name: &str, version: &str) -> Option<String> {
    // The mods of a test server have none there.
    if cfg!(debug_assertions) && std::env::var_os("BOHCA_TEST_MODS").is_some() {
        return None;
    }
    let url = format!("https://ccdn.thunderstore.io/live/repository/icons/{name}-{version}.png");
    (is_name(name) && is_version(version)).then_some(url)
}

/// The page of a mod.
pub fn page(game: &str, name: &str) -> Option<String> {
    let (maker, own) = name.rsplit_once('-').filter(|_| is_name(name))?;
    is_key(game).then(|| format!("https://thunderstore.io/c/{game}/p/{maker}/{own}/"))
}

fn is_code(code: &str) -> bool {
    (8..=64).contains(&code.len()) && (code.bytes()).all(|c| c.is_ascii_alphanumeric() || c == b'-')
}

fn is_key(game: &str) -> bool {
    !game.is_empty()
        && game.len() <= 80
        && (game.bytes()).all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

/// All that there is for a game, as it was read last.
#[derive(Default, Serialize, Deserialize)]
pub struct Catalogue {
    pub read_at: i64,
    parts: Vec<Part>,
}

#[derive(Default, Serialize, Deserialize)]
struct Part {
    /// The checksum of what it was read from.
    name: String,
    packages: Vec<Package>,
}

impl Catalogue {
    pub fn load(file: &Path) -> Option<Self> {
        serde_json::from_slice(&fs::read(file).ok()?).ok()
    }

    fn save(&self, file: &Path) -> Result<()> {
        write_whole(file, self)
    }

    pub fn shelf(self) -> Shelf {
        let packages = self.parts.into_iter().flat_map(|part| part.packages);
        packages.map(|p| (p.name.clone(), p)).collect()
    }
}

/// Reads or refreshes the list of games in this file.
pub fn load_games(file: &Path) -> Option<ModList> {
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}

pub fn save_games(file: &Path, list: &ModList) -> Result<()> {
    write_whole(file, list)
}

fn write_whole(file: &Path, what: &impl Serialize) -> Result<()> {
    let folder = file.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(folder)?;
    let mut new = tempfile::NamedTempFile::new_in(folder)?;
    new.write_all(&serde_json::to_vec(what)?)?;
    new.persist(file)?;
    Ok(())
}

/// Parts are named after their checksum.
fn part_name(address: &str) -> Option<&str> {
    let name = address.rsplit('/').next()?.split('.').next()?;
    (name.len() == 64 && name.bytes().all(|c| c.is_ascii_hexdigit())).then_some(name)
}

fn unpacked(bytes: &[u8]) -> Box<dyn Read + '_> {
    if bytes.starts_with(&[0x1f, 0x8b]) {
        Box::new(GzDecoder::new(bytes).take(LARGEST_PART))
    } else {
        Box::new(bytes)
    }
}

fn read_part(name: String, bytes: &[u8]) -> Result<Part> {
    #[derive(Deserialize)]
    struct Raw {
        full_name: String,
        date_updated: String,
        #[serde(default)]
        rating_score: i64,
        #[serde(default)]
        is_deprecated: bool,
        #[serde(default)]
        has_nsfw_content: bool,
        #[serde(default)]
        categories: Vec<String>,
        versions: Vec<RawVersion>,
    }
    #[derive(Deserialize)]
    struct RawVersion {
        version_number: String,
        #[serde(default)]
        description: String,
        #[serde(default)]
        dependencies: Vec<String>,
        #[serde(default)]
        downloads: u64,
        #[serde(default)]
        file_size: u64,
        #[serde(default = "yes")]
        is_active: bool,
    }
    fn yes() -> bool {
        true
    }
    let sum = to_hex(digest::digest(&digest::SHA256, bytes).as_ref());
    ensure!(sum == name, t!("fetch.damaged", name = "Thunderstore"));
    let raw: Vec<Raw> =
        serde_json::from_reader(unpacked(bytes)).context(t!("mods.unknown_answer"))?;
    let packages = raw.into_iter().filter_map(|raw| {
        let downloads = raw.versions.iter().map(|v| v.downloads).sum();
        let sound = |v: &RawVersion| v.is_active && is_version(&v.version_number);
        let newest = (raw.versions.into_iter().filter(sound))
            .max_by(|a, b| compare_versions(&a.version_number, &b.version_number))?;
        is_name(&raw.full_name).then(|| Package {
            name: raw.full_name,
            version: newest.version_number,
            about: newest.description.chars().take(LONGEST_ABOUT).collect(),
            needs: newest.dependencies,
            size: newest.file_size,
            at: OffsetDateTime::parse(&raw.date_updated, &Rfc3339)
                .map_or(0, OffsetDateTime::unix_timestamp),
            likes: raw.rating_score,
            downloads,
            kinds: raw.categories,
            given_up: raw.is_deprecated,
            adult: raw.has_nsfw_content,
        })
    });
    Ok(Part {
        name,
        packages: packages.collect(),
    })
}

/// Keeps games whose mods are loaded by one of the supported Thunderstore loaders.
fn games(json: &[u8]) -> Result<ModList> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Raw {
        games: BTreeMap<String, RawGame>,
        modloader_packages: Vec<RawLoader>,
    }
    #[derive(Deserialize)]
    struct RawGame {
        #[serde(default)]
        r2modman: Option<Vec<RawEntry>>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct RawEntry {
        meta: RawMeta,
        distributions: Vec<RawPlace>,
        package_index: String,
        game_instance_type: String,
        package_loader: String,
        install_rules: Vec<RawRule>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct RawMeta {
        display_name: String,
    }
    #[derive(Deserialize)]
    struct RawPlace {
        platform: String,
        identifier: Option<String>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct RawRule {
        route: String,
        #[serde(default)]
        default_file_extensions: Vec<String>,
        tracking_method: String,
        #[serde(default)]
        is_default_location: bool,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct RawLoader {
        package_id: String,
        root_folder: String,
        loader: String,
    }
    let raw: Raw = serde_json::from_slice(json).context(t!("mods.unknown_answer"))?;
    let mut loaders = BTreeMap::new();
    let mut loader_kinds = BTreeMap::new();
    for package in raw.modloader_packages {
        let Some(kind) = LoaderKind::parse_thunderstore(&package.loader) else {
            continue;
        };
        if is_name(&package.package_id) {
            loaders.insert(package.package_id.clone(), package.root_folder);
            loader_kinds.insert(package.package_id, kind);
        }
    }
    let mut games = Vec::new();
    for entry in raw.games.into_values().filter_map(|game| game.r2modman) {
        let found = entry.into_iter().find_map(|e| {
            let kind = LoaderKind::parse_thunderstore(&e.package_loader)?;
            (e.game_instance_type == "game").then_some((e, kind))
        });
        let Some((entry, loader)) = found else {
            continue;
        };
        let key = (entry.package_index.split("/c/").nth(1)).and_then(|rest| rest.split('/').next());
        let Some(key) = key.filter(|key| is_key(key)) else {
            continue;
        };
        let steam = (entry.distributions.into_iter())
            .filter(|place| place.platform == "steam")
            .filter_map(|place| place.identifier);
        let rules = entry.install_rules.into_iter().map(|rule| Rule {
            folder: rule.route,
            endings: rule.default_file_extensions,
            apart: rule.tracking_method.starts_with("subdir"),
            stays: rule.tracking_method == "none",
            rest: rule.is_default_location,
        });
        games.push(ModGame {
            key: key.to_owned(),
            name: entry.meta.display_name,
            steam: steam.collect(),
            loader,
            rules: rules.collect(),
        });
    }
    Ok(ModList {
        games,
        loaders,
        loader_kinds,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::GzEncoder};
    use serde_json::json;
    use std::{
        net::TcpListener,
        sync::{Arc, Mutex},
    };

    struct Patient;
    impl Watch for Patient {
        fn stop(&self) -> bool {
            false
        }
        fn at(&self, _: u64) {}
    }

    type Asked = Arc<Mutex<Vec<String>>>;

    /// Serves fixed answers, one connection at a time, and notes what was asked for.
    fn serve(answers: impl Fn(&str) -> Vec<(String, Vec<u8>)>) -> Result<(Thunderstore, Asked)> {
        let server = TcpListener::bind("127.0.0.1:0")?;
        let address = format!("http://{}", server.local_addr()?);
        let answers = answers(&address);
        let asked = Asked::default();
        let notes = asked.clone();
        std::thread::spawn(move || {
            for stream in server.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut request = [0; 8192];
                let length = stream.read(&mut request).unwrap_or(0);
                let request = String::from_utf8_lossy(&request[..length]).into_owned();
                let path = request.split(' ').nth(1).unwrap_or_default().to_owned();
                if let Ok(mut notes) = notes.lock() {
                    notes.push(path.clone());
                }
                let found = answers.iter().find(|(name, _)| *name == path);
                let head = match found {
                    Some((_, body)) if body.starts_with(b"->") => format!(
                        "HTTP/1.1 302 Test\r\nLocation: {}\r\nContent-Length: 0\r\n",
                        String::from_utf8_lossy(&body[2..])
                    ),
                    Some((_, body)) => {
                        format!("HTTP/1.1 200 Test\r\nContent-Length: {}\r\n", body.len())
                    }
                    None => "HTTP/1.1 404 Test\r\nContent-Length: 0\r\n".into(),
                };
                let body = found.map_or(&[][..], |(_, body)| body);
                let body = if body.starts_with(b"->") { &[] } else { body };
                let head = format!("{head}Connection: close\r\n\r\n");
                let _ = stream.write_all(&[head.as_bytes(), body].concat());
            }
        });
        Ok((Thunderstore::at(&address, "127.0.0.1")?, asked))
    }

    fn packed(value: &serde_json::Value) -> Result<Vec<u8>> {
        let mut gz = GzEncoder::new(Vec::new(), Compression::fast());
        gz.write_all(value.to_string().as_bytes())?;
        Ok(gz.finish()?)
    }

    fn a_mod(name: &str, versions: &[&str]) -> serde_json::Value {
        let versions: Vec<_> = versions.iter().map(|version| json!({
            "version_number": version, "description": "What it does", "downloads": 5,
            "dependencies": ["a-Loader-5.4.0"], "file_size": 7, "is_active": *version != "9.0.0",
            "icon": "ignored",
        })).collect();
        json!({
            "full_name": name, "date_updated": "2026-12-28T09:21:04.546058+00:00",
            "rating_score": 3, "is_deprecated": false, "has_nsfw_content": false,
            "categories": ["Mods"], "versions": versions,
        })
    }

    fn sum(bytes: &[u8]) -> String {
        to_hex(digest::digest(&digest::SHA256, bytes).as_ref())
    }

    #[tokio::test]
    async fn only_changed_parts_of_the_list_are_read_again() -> Result<()> {
        let one = packed(&json!([
            a_mod("a-Loader", &["5.4.2"]),
            a_mod("bad name", &["1.0.0"])
        ]))?;
        let two = packed(&json!([a_mod("b-Mod", &["1.9.0", "9.0.0", "1.10.0"])]))?;
        let answer = |parts: Vec<(String, Vec<u8>)>| {
            move |address: &str| {
                let list: Vec<_> = (parts.iter())
                    .map(|(name, _)| format!("{address}/{name}.sh_x.blob"))
                    .collect();
                let mut answers = vec![(
                    "/c/some-game/api/v1/package-listing-index/".to_owned(),
                    packed(&json!(list)).unwrap_or_default(),
                )];
                for (name, bytes) in &parts {
                    answers.push((format!("/{name}.sh_x.blob"), bytes.clone()));
                }
                answers
            }
        };
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("mods").join("some-game.json");
        let (store, _) = serve(answer(vec![(sum(&one), one.clone())]))?;
        let read = store.refresh("some-game", &file, 9, |_, _| (), || false);
        let shelf = read.await?.context("stopped")?.shelf();
        // Names that could lead elsewhere are not let in.
        assert_eq!(shelf.len(), 1);

        let parts = vec![(sum(&one), one.clone()), (sum(&two), two.clone())];
        let (store, asked) = serve(answer(parts))?;
        let read = store.refresh("some-game", &file, 10, |_, _| (), || false);
        let read = read.await?.context("stopped")?;
        assert_eq!(read.read_at, 10);
        let shelf = read.shelf();
        // The newest one that was not withdrawn.
        assert_eq!(shelf["b-Mod"].version, "1.10.0");
        assert_eq!((shelf["b-Mod"].downloads, shelf["b-Mod"].likes), (15, 3));
        assert_eq!(asked.lock().map(|asked| asked.len()).unwrap_or(0), 2);
        assert_eq!(Catalogue::load(&file).map(|c| c.shelf()), Some(shelf));

        let (store, _) = serve(answer(vec![(sum(b"other"), one)]))?;
        assert!(
            (store.refresh("some-game", &file, 11, |_, _| (), || false))
                .await
                .is_err()
        );
        assert!(
            (store.refresh("../x", &file, 11, |_, _| (), || false))
                .await
                .is_err()
        );
        Ok(())
    }

    #[tokio::test]
    async fn files_come_from_its_own_servers_only() -> Result<()> {
        let (store, _) = serve(|address| {
            vec![
                (
                    "/package/download/b/Mod/1.0.0/".into(),
                    format!("->{address}/file.zip").into_bytes(),
                ),
                (
                    "/package/download/b/Bad/1.0.0/".into(),
                    b"->http://localhost:1/file.zip".to_vec(),
                ),
                ("/file.zip".into(), b"content".to_vec()),
            ]
        })?;
        let dir = tempfile::tempdir()?;
        let mut get = Get {
            name: "b-Mod".into(),
            version: "1.0.0".into(),
            size: 7,
            about: String::new(),
            needs: Vec::new(),
            chosen: true,
        };
        let file = store.fetch(&get, dir.path(), &Patient).await?;
        assert_eq!(fs::read(file.context("stopped")?)?, b"content");
        get.size = 8;
        assert!(store.fetch(&get, dir.path(), &Patient).await.is_err());
        (get.name, get.size) = ("b-Bad".into(), 0);
        assert!(store.fetch(&get, dir.path(), &Patient).await.is_err());
        get.name = "../b-Mod".into();
        assert!(store.fetch(&get, dir.path(), &Patient).await.is_err());
        let ours = Url::parse("https://ccdn.thunderstore.io/x")?;
        let other = Url::parse("https://notthunderstore.io/x")?;
        let open = Url::parse("http://thunderstore.io/x")?;
        assert!(is_at(&ours, HOME) && !is_at(&other, HOME) && !is_at(&open, HOME));
        Ok(())
    }

    #[test]
    fn supported_loaders_are_kept_and_unknown_ones_skipped() -> Result<()> {
        let entry = |key: &str, loader: &str, kind: &str| {
            json!({
                "meta": { "displayName": "Some Game" },
                "distributions": [
                    { "platform": "steam", "identifier": "12" },
                    { "platform": "other", "identifier": null },
                ],
                "packageIndex": format!("https://thunderstore.io/c/{key}/api/v1/package-listing-index/"),
                "gameInstanceType": kind, "packageLoader": loader,
                "installRules": [
                    { "route": "BepInEx/plugins", "defaultFileExtensions": [".dll"],
                      "trackingMethod": "subdir", "isDefaultLocation": true },
                    { "route": "BepInEx/config", "trackingMethod": "none" },
                ],
            })
        };
        let list = json!({
            "games": {
                "one": { "r2modman": [entry("some-game", "bepinex", "server"), entry("some-game", "bepinex", "game")] },
                "two": { "r2modman": [entry("melon-game", "melonloader", "game")] },
                "three": { "r2modman": [entry("shim-game", "shimloader", "game")] },
                "four": { "r2modman": [entry("rom-game", "returnofmodding", "game")] },
                "five": { "r2modman": [entry("gd-game", "gdweave", "game")] },
                "six": { "r2modman": [entry("love-game", "lovely", "game")] },
                "seven": { "r2modman": [entry("skip-game", "mysteryloader", "game")] },
                "eight": { "r2modman": null },
                "nine": {},
            },
            "modloaderPackages": [
                { "packageId": "a-Loader", "rootFolder": "Pack", "loader": "bepinex" },
                { "packageId": "b-Loader", "rootFolder": "", "loader": "melonloader" },
                { "packageId": "c-Loader", "rootFolder": "", "loader": "lovely" },
                { "packageId": "d-Loader", "rootFolder": "", "loader": "mysteryloader" },
            ],
        });
        let list = games(list.to_string().as_bytes())?;
        assert_eq!(list.games.len(), 6);
        let by_key = |key: &str| list.games.iter().find(|g| g.key == key);
        assert_eq!(
            by_key("some-game").map(|g| g.loader),
            Some(LoaderKind::BepInEx)
        );
        assert_eq!(
            by_key("melon-game").map(|g| g.loader),
            Some(LoaderKind::MelonLoader)
        );
        assert_eq!(
            by_key("shim-game").map(|g| g.loader),
            Some(LoaderKind::Shimloader)
        );
        assert_eq!(
            by_key("rom-game").map(|g| g.loader),
            Some(LoaderKind::ReturnOfModding)
        );
        assert_eq!(
            by_key("gd-game").map(|g| g.loader),
            Some(LoaderKind::GdWeave)
        );
        assert_eq!(
            by_key("love-game").map(|g| g.loader),
            Some(LoaderKind::Lovely)
        );
        assert!(by_key("skip-game").is_none());
        let first = by_key("some-game").context("missing some-game")?;
        assert_eq!(&first.steam[..], &["12".to_owned()][..]);
        assert!(first.rules[0].apart && first.rules[0].rest);
        assert!(first.rules[1].stays);
        assert_eq!(list.loaders.len(), 3);
        assert_eq!(
            list.loader_kinds.get("b-Loader"),
            Some(&LoaderKind::MelonLoader)
        );
        assert_eq!(list.loader_kinds.get("c-Loader"), Some(&LoaderKind::Lovely));
        assert!(!list.loaders.contains_key("d-Loader"));
        Ok(())
    }

    /// Only reads the public lists; no mod is fetched.
    #[tokio::test]
    #[ignore = "asks the real Thunderstore"]
    async fn the_real_lists_are_understood() -> Result<()> {
        let store = Thunderstore::new()?;
        let list = store.games().await?;
        assert!(list.games.len() > 200 && list.loaders.len() > 40);
        assert!(list.games.iter().filter(|g| !g.steam.is_empty()).count() > 200);
        let rests = |game: &ModGame| game.rules.iter().filter(|rule| rule.rest).count();
        assert!(list.games.iter().all(|game| rests(game) == 1));
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("list.json");
        let read = store.refresh("rounds", &file, 1, |_, _| (), || false);
        let shelf = read.await?.context("stopped")?.shelf();
        println!("{} games, {} mods for one", list.games.len(), shelf.len());
        assert!(shelf.len() > 100);
        let loader = |package: &&Package| list.loaders.contains_key(&package.name);
        assert!(shelf.values().any(|package| loader(&package)));
        Ok(())
    }

    #[tokio::test]
    async fn profiles_are_shared_by_code() -> Result<()> {
        let key = "0199c0de-aaaa-bbbb-cccc-000000000000";
        let (store, _) = serve(|_| {
            vec![
                (
                    "/api/experimental/legacyprofile/create/".into(),
                    json!({ "key": key }).to_string().into_bytes(),
                ),
                (
                    format!("/api/experimental/legacyprofile/get/{key}/"),
                    b"#r2modman\nabc".to_vec(),
                ),
            ]
        })?;
        assert_eq!(store.share("#r2modman\nabc".into()).await?, key);
        assert_eq!(store.shared(&format!(" {key} ")).await?, "#r2modman\nabc");
        assert!(store.shared("../../x").await.is_err());
        let unknown = store.shared("0199c0de-ffff").await;
        assert!(unknown.is_err_and(|error| error.to_string() == t!("mods.unknown_code")));
        Ok(())
    }
}
