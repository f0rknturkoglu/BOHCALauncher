//! Opt-in metadata HTTP clients. Tokens never appear in errors, logs or persisted jobs.
use anyhow::{Context, Result, bail, ensure};
use bohca_core::t;
use bohca_core::*;
use reqwest::{Client, Response, Url};
use serde::{Deserialize, de::DeserializeOwned};
use std::{
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::sync::Mutex;
pub use told::Told;
pub mod achievements;
pub mod animated;
pub mod cache;
mod consoles;
pub mod emulators;
pub mod fetch;
pub mod friends;
pub mod hltb;
mod igdb;
pub mod news;
pub mod past_prices;
pub mod save_locations;
pub mod shops;
/// The languages and play modes that Steam tells.
pub mod facts {
    pub use crate::storefront::{FACTS_AT_ONCE, SteamFacts};
}
pub mod series;
mod storefront;
pub mod thunderstore;
mod told;
pub mod trailer;
pub mod updates;

#[derive(Clone, Debug, Default)]
pub struct ProviderMatch {
    pub id: u64,
    pub title: String,
    /// Of its release, if the provider tells.
    pub year: Option<u16>,
}

fn year_of(released: Option<i64>) -> Option<u16> {
    let at = time::OffsetDateTime::from_unix_timestamp(released?).ok()?;
    u16::try_from(at.year()).ok()
}

#[derive(Clone, Debug, Default)]
pub struct GameTrailer {
    pub name: String,
    pub thumbnail_url: String,
    pub video_url: Option<String>,
    pub web_url: String,
    pub youtube_id: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct GameScreenshot {
    pub thumbnail_url: String,
    pub full_url: String,
}

#[derive(Clone, Debug, Default)]
pub struct GameMediaBundle {
    pub short_description: Option<String>,
    pub metacritic_score: Option<u32>,
    pub metacritic_url: Option<String>,
    pub recommendations: Option<u64>,
    pub categories: Vec<String>,
    pub platforms: Vec<String>,
    pub release_date: Option<String>,
    pub developers: Vec<String>,
    pub publishers: Vec<String>,
    pub genres: Vec<String>,
    pub pc_min_requirements: Option<String>,
    pub pc_rec_requirements: Option<String>,
    pub website: Option<String>,
    pub steam_app_id: Option<u32>,
    pub header_image: Option<String>,
    pub trailers: Vec<GameTrailer>,
    pub screenshots: Vec<GameScreenshot>,
}
#[derive(Debug)]
pub struct AuthorizationError;
impl std::fmt::Display for AuthorizationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(t!("metadata.provider_authorization_failed"))
    }
}
impl std::error::Error for AuthorizationError {}
/// The provider answered that it does not have it. Asking again soon is of no use.
#[derive(Debug)]
pub struct NotFound(String);
impl std::fmt::Display for NotFound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for NotFound {}
fn not_found(message: impl Into<String>) -> anyhow::Error {
    NotFound(message.into()).into()
}
#[derive(Clone)]
pub struct Providers {
    client: Client,
    gate: Arc<Mutex<tokio::time::Instant>>,
    hltb_auth: Arc<Mutex<Option<hltb::SearchAuth>>>,
    igdb_pass: igdb::Pass,
    console_lists: consoles::Lists,
}
impl Providers {
    pub fn new() -> Result<Self> {
        Ok(Self {
            client: Client::builder()
                .https_only(true)
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(30))
                .connect_timeout(Duration::from_secs(10))
                .user_agent(concat!("BOHCA/", env!("CARGO_PKG_VERSION")))
                .build()?,
            gate: Arc::new(Mutex::new(tokio::time::Instant::now())),
            hltb_auth: Arc::new(Mutex::new(None)),
            igdb_pass: Default::default(),
            console_lists: Default::default(),
        })
    }
    async fn throttle(&self) {
        let mut next = self.gate.lock().await;
        tokio::time::sleep_until(*next).await;
        *next = tokio::time::Instant::now() + Duration::from_millis(500);
    }
    async fn receive_bytes(&self, response: Response, limit: usize) -> Result<Vec<u8>> {
        if matches!(response.status().as_u16(), 429 | 503) {
            let seconds = response
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(60)
                .clamp(1, 3600);
            let mut gate = self.gate.lock().await;
            *gate = (*gate).max(tokio::time::Instant::now() + Duration::from_secs(seconds));
        }
        bounded_response(response, limit).await
    }
    async fn receive_json<T: DeserializeOwned>(&self, response: Response) -> Result<T> {
        let bytes = self.receive_bytes(response, 8 * 1024 * 1024).await?;
        serde_json::from_slice(&bytes).context(t!("metadata.provider_returned_an_invalid_response"))
    }
    pub async fn search_sgdb(&self, key: &str, title: &str) -> Result<Vec<ProviderMatch>> {
        let games = self.sgdb_games(key, title).await?;
        Ok(games.into_iter().map(SgGame::into_match).collect())
    }
    async fn sgdb_games(&self, key: &str, title: &str) -> Result<Vec<SgGame>> {
        ensure!(title.len() <= 512, t!("metadata.search_title_is_too_long"));
        self.throttle().await;
        let mut url = Url::parse("https://www.steamgriddb.com/api/v2/search/autocomplete/")?;
        url.path_segments_mut()
            .map_err(|_| anyhow::anyhow!(t!("metadata.invalid_metadata_url")))?
            .pop_if_empty()
            .push(title);
        let data: Envelope<Vec<SgGame>> = self
            .receive_json(
                self.client
                    .get(url)
                    .bearer_auth(key)
                    .send_told()
                    .await
                    .map_err(safe_http)?,
            )
            .await?;
        ensure!(data.success, t!("metadata.steamgriddb_rejected_the_search"));
        Ok(data.data)
    }
    pub async fn sgdb_artwork(
        &self,
        key: &str,
        id: &str,
        steam: bool,
    ) -> Result<Vec<ArtworkCandidate>> {
        self.sgdb_assets(key, id, steam, ArtworkKind::Grid).await
    }
    pub async fn sgdb_assets(
        &self,
        key: &str,
        id: &str,
        steam: bool,
        asset: ArtworkKind,
    ) -> Result<Vec<ArtworkCandidate>> {
        self.sgdb_of_type(key, id, steam, asset, "static").await
    }

    /// What a person can choose from: also covers that move, after the best still ones.
    pub async fn sgdb_choices(
        &self,
        key: &str,
        id: &str,
        asset: ArtworkKind,
    ) -> Result<Vec<ArtworkCandidate>> {
        const STILL_FIRST: usize = 6;
        const MOST_MOVING: usize = 9;
        let mut choices = self.sgdb_assets(key, id, false, asset).await?;
        if asset != ArtworkKind::Grid {
            return Ok(choices);
        }
        // The still ones are enough when this fails.
        let moving = self.sgdb_of_type(key, id, false, asset, "animated").await;
        let moving = moving.into_iter().flatten().take(MOST_MOVING);
        let place = STILL_FIRST.min(choices.len());
        let moving: Vec<_> = moving
            .map(|mut choice| {
                choice.label = format!("{} · {}", t!("metadata.animated"), choice.label);
                // Their small versions are films, which are not pictures.
                if choice.thumbnail.ends_with(".webm") {
                    choice.thumbnail.clone_from(&choice.url);
                }
                choice
            })
            .collect();
        choices.splice(place..place, moving);
        Ok(choices)
    }

    async fn sgdb_of_type(
        &self,
        key: &str,
        id: &str,
        steam: bool,
        asset: ArtworkKind,
        kinds: &str,
    ) -> Result<Vec<ArtworkCandidate>> {
        ensure!(
            id.parse::<u64>().is_ok(),
            t!("metadata.invalid_provider_game_id")
        );
        self.throttle().await;
        let kind = if steam { "steam" } else { "game" };
        let mut request = self.client.get(format!(
            "https://www.steamgriddb.com/api/v2/{}/{kind}/{id}",
            asset.endpoint()
        ));
        if asset == ArtworkKind::Grid {
            request = request.query(&[("dimensions", "600x900"), ("types", kinds)]);
        } else if asset == ArtworkKind::Hero {
            request = request.query(&[("types", "static")]);
        }
        let response = request
            .bearer_auth(key)
            .send_told()
            .await
            .map_err(safe_http)?;
        let data: Envelope<Vec<Grid>> = self.receive_json(response).await?;
        ensure!(
            data.success,
            t!("metadata.steamgriddb_could_not_resolve_this")
        );
        Ok(data
            .data
            .into_iter()
            .take(40)
            .filter(|g| asset_url(&g.url).is_ok())
            .map(|g| ArtworkCandidate {
                id: g.id,
                url: g.url,
                thumbnail: g.thumb,
                label: format!("{} {} · {}×{}", asset.key(), g.id, g.width, g.height),
                kind: asset.key().into(),
            })
            .collect())
    }
    pub async fn search_igdb(
        &self,
        client_id: &str,
        token: &str,
        title: &str,
    ) -> Result<Vec<ProviderMatch>> {
        self.search_igdb_where(client_id, token, title, "").await
    }
    async fn search_igdb_where(
        &self,
        client_id: &str,
        token: &str,
        title: &str,
        only: &str,
    ) -> Result<Vec<ProviderMatch>> {
        ensure!(title.len() <= 512, t!("metadata.search_title_is_too_long"));
        // JSON string escaping prevents quotes/control characters from changing the query.
        let query = format!(
            "search {}; fields name,first_release_date;{only} limit 20;",
            serde_json::to_string(title)?
        );
        let rows: Vec<IgGame> = self.igdb_request(client_id, token, query).await?;
        Ok(rows
            .into_iter()
            .map(|g| ProviderMatch {
                id: g.id,
                title: g.name,
                year: year_of(g.first_release_date),
            })
            .collect())
    }
    pub async fn igdb_game(
        &self,
        client_id: &str,
        token: &str,
        id: &str,
    ) -> Result<MetadataResult> {
        let id: u64 = id
            .parse()
            .context(t!("metadata.choose_an_igdb_identity_first"))?;
        let rows: Vec<IgGame> = self
            .igdb_request(
                client_id,
                token,
                format!("fields name,summary,genres.name,platforms.name,involved_companies.company.name,involved_companies.developer,involved_companies.publisher,first_release_date,aggregated_rating,videos.video_id; where id = {id}; limit 1;"),
            )
            .await?;
        let game = rows
            .into_iter()
            .next()
            .context(t!("metadata.igdb_no_longer_has_this_game"))?;
        let mut fields = std::collections::BTreeMap::new();
        for (field, values) in [
            (
                "genres",
                game.genres.into_iter().map(|v| v.name).collect::<Vec<_>>(),
            ),
            (
                "platforms",
                game.platforms.into_iter().map(|v| v.name).collect(),
            ),
            (
                "developers",
                game.involved_companies
                    .iter()
                    .filter(|c| c.developer)
                    .map(|c| c.company.name.clone())
                    .collect(),
            ),
            (
                "publishers",
                game.involved_companies
                    .iter()
                    .filter(|c| c.publisher)
                    .map(|c| c.company.name.clone())
                    .collect(),
            ),
        ] {
            if !values.is_empty() {
                fields.insert(field.into(), values.join(", "));
            }
        }
        if let Some(date) = game
            .first_release_date
            .and_then(|v| time::OffsetDateTime::from_unix_timestamp(v).ok())
        {
            fields.insert("release_date".into(), date.date().to_string());
        }
        if let Some(rating) = game.aggregated_rating.filter(|v| v.is_finite()) {
            fields.insert("rating".into(), format!("{rating:.1}"));
        }
        if let Some(video) = game.videos.iter().map(|v| v.video_id.as_str()).find(|id| {
            id.len() == 11
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        }) {
            fields.insert(
                "trailer_url".into(),
                format!("https://www.youtube.com/watch?v={video}"),
            );
        }
        Ok(MetadataResult {
            provider: "igdb".into(),
            title: Some(game.name),
            description: game.summary,
            external_id: Some(game.id.to_string()),
            artwork: None,
            fields,
        })
    }
    pub async fn download_artwork(
        &self,
        url: &str,
        root: &Path,
        game_id: &str,
    ) -> Result<MetadataResult> {
        self.download_asset(url, root, game_id, ArtworkKind::Grid)
            .await
    }
    pub async fn download_asset(
        &self,
        url: &str,
        root: &Path,
        game_id: &str,
        kind: ArtworkKind,
    ) -> Result<MetadataResult> {
        Uuid::parse_str(game_id).context(t!("metadata.invalid_canonical_game_id"))?;
        let url = asset_url(url)?;
        let bytes = self
            .receive_bytes(
                self.client
                    .get(url.clone())
                    .send_told()
                    .await
                    .map_err(safe_http)?,
                20 * 1024 * 1024,
            )
            .await?;
        let root = root.to_owned();
        let game = game_id.to_owned();
        let (path, thumb) =
            tokio::task::spawn_blocking(move || store_asset(&bytes, &root, &game, kind))
                .await
                .context(t!("metadata.artwork_decoder_stopped"))??;
        Ok(MetadataResult {
            provider: "steamgriddb".into(),
            title: None,
            description: None,
            external_id: None,
            artwork: Some((path, thumb, url.to_string())),
            fields: Default::default(),
        })
    }
    pub async fn preview(&self, url: &str) -> Result<(usize, usize, Vec<u8>)> {
        self.preview_bounded(url, 320, 480).await
    }

    pub async fn preview_bounded(
        &self,
        url: &str,
        max_w: u32,
        max_h: u32,
    ) -> Result<(usize, usize, Vec<u8>)> {
        let url = asset_url(url)?;
        let bytes = self
            .receive_bytes(
                self.client.get(url).send_told().await.map_err(safe_http)?,
                6 * 1024 * 1024,
            )
            .await?;
        let cap_w = max_w.clamp(32, 1920);
        let cap_h = max_h.clamp(32, 1920);
        tokio::task::spawn_blocking(move || {
            let image = decode(&bytes)?.thumbnail(cap_w, cap_h).to_rgba8();
            Ok((
                image.width() as usize,
                image.height() as usize,
                image.into_raw(),
            ))
        })
        .await
        .context(t!("metadata.artwork_preview_decoder_stopped"))?
    }
    pub async fn steam_owned(&self, key: &str, steam_id: &str) -> Result<Snapshot> {
        ensure!(
            steam_id.len() == 17 && steam_id.chars().all(|c| c.is_ascii_digit()),
            t!("metadata.enter_your_17_digit_steamid64")
        );
        self.throttle().await;
        let input = serde_json::json!({"steamid":steam_id,"include_appinfo":true,"include_played_free_games":true});
        let data: SteamEnvelope = self
            .receive_json(
                self.client
                    .get("https://api.steampowered.com/IPlayerService/GetOwnedGames/v1/")
                    .query(&[("key", key), ("input_json", &input.to_string())])
                    .send_told()
                    .await
                    .map_err(safe_http)?,
            )
            .await?;
        let count = data
            .response
            .game_count
            .context(t!("metadata.steam_did_not_return_a_visible"))?;
        let games = data.response.games.unwrap_or_default();
        ensure!(count > 0, t!("metadata.steam_returned_an_empty_account"));
        ensure!(
            count == games.len() as u64,
            t!("metadata.steam_returned_an_incomplete_owned")
        );
        Ok(Snapshot {
            source: Source::Steam,
            scope: SnapshotScope::Account,
            complete: true,
            warnings: vec![],
            games: games
                .into_iter()
                .map(|g| DiscoveredGame {
                    identities: Default::default(),
                    source_id: g.appid.to_string(),
                    title: g.name.unwrap_or_else(|| format!("Steam {}", g.appid)),
                    install_path: None,
                    executable: None,
                    launch: Some(LaunchTarget::Steam { app_id: g.appid }),
                    owned: true,
                    subscription: false,
                    imported_playtime_seconds: g.playtime_forever.map(|m| m.saturating_mul(60)),
                })
                .collect(),
        })
    }
}
fn safe_http(error: reqwest::Error) -> anyhow::Error {
    // Reqwest URLs may carry a Steam Web API key. Never return the original URL.
    anyhow::anyhow!(t!(
        "metadata.provider_request_failed",
        error = error.without_url()
    ))
}
async fn bounded_response(mut response: Response, limit: usize) -> Result<Vec<u8>> {
    let status = response.status();
    if !status.is_success() {
        match status.as_u16() {
            401 | 403 => return Err(AuthorizationError.into()),
            429 => bail!(t!("metadata.provider_rate_limit_reached_retry_is")),
            404 | 410 => {
                return Err(not_found(t!(
                    "metadata.provider_returned_http",
                    status = status.as_u16()
                )));
            }
            _ => bail!(t!(
                "metadata.provider_returned_http",
                status = status.as_u16()
            )),
        }
    }
    ensure!(
        response
            .content_length()
            .is_none_or(|len| len <= limit as u64),
        t!("metadata.provider_response_exceeds_download")
    );
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(safe_http)? {
        ensure!(
            bytes.len() + chunk.len() <= limit,
            t!("metadata.provider_response_exceeds_download")
        );
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
pub fn asset_url(input: &str) -> Result<Url> {
    let url = Url::parse(input).context(t!("metadata.invalid_artwork_url"))?;
    ensure!(
        url.scheme() == "https"
            && url.username().is_empty()
            && url.password().is_none()
            && url.port().is_none_or(|p| p == 443),
        t!("metadata.artwork_must_use_an_ordinary_https")
    );
    ensure!(
        matches!(
            url.host_str(),
            Some(
                "cdn2.steamgriddb.com"
                    | "cdn.steamgriddb.com"
                    | "shared.fastly.steamstatic.com"
                    | "shared.akamai.steamstatic.com"
                    | "cdn.akamai.steamstatic.com"
                    | "cdn.cloudflare.steamstatic.com"
                    | "store.akamai.steamstatic.com"
                    | "video.akamai.steamstatic.com"
                    | "video.fastly.steamstatic.com"
                    | "images.igdb.com"
                    | "images-1.gog-statics.com"
                    | "images-2.gog-statics.com"
                    | "images-3.gog-statics.com"
                    | "images-4.gog-statics.com"
                    | "i.ytimg.com"
                    | "shared.steamstatic.com"
                    // Pictures of friends.
                    | "avatars.steamstatic.com"
                    | "avatars.fastly.steamstatic.com"
                    | "avatars.akamai.steamstatic.com"
                    | "avatars.cloudflare.steamstatic.com"
                    // Pictures in news.
                    | "clan.fastly.steamstatic.com"
                    | "clan.akamai.steamstatic.com"
                    | "clan.cloudflare.steamstatic.com"
                    | "clan.steamstatic.com"
                    | "steamcdn-a.akamaihd.net"
                    | "images.gog.com"
                    | "images.gog-statics.com"
                    // Games that Epic gives away.
                    | "cdn1.epicgames.com"
                    | "m.media-amazon.com"
                    // Pictures of achievements.
                    | "media.retroachievements.org"
                    | "shared-static-prod.epicgames.com"
                    | "images-eds-ssl.xboxlive.com"
                    | "ubiservices.cdn.ubi.com"
            )
        ),
        t!("metadata.artwork_host_is_not_an_approved")
    );
    Ok(url)
}
fn decode_capped(bytes: &[u8], max_w: u32, max_h: u32) -> Result<(usize, usize, Vec<u8>)> {
    let decoded = decode(bytes)?;
    let rgba = if decoded.width() <= max_w && decoded.height() <= max_h {
        decoded.into_rgba8()
    } else {
        decoded.thumbnail(max_w, max_h).into_rgba8()
    };
    Ok((
        rgba.width() as usize,
        rgba.height() as usize,
        rgba.into_raw(),
    ))
}

pub fn decode_thumbnail(path: &Path) -> Result<(usize, usize, Vec<u8>)> {
    if !path.exists() {
        repair_thumbnail(path)?;
    }
    let mut bytes = Vec::with_capacity(256 * 1024);
    std::fs::File::open(path)
        .context(t!("metadata.read_cached_thumbnail"))?
        .take(4 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() <= 4 * 1024 * 1024,
        t!("metadata.thumbnail_exceeds_disk_limit")
    );
    let decoded = decode(&bytes)?;
    let image = if decoded.width() <= 960 && decoded.height() <= 480 {
        decoded.into_rgba8()
    } else {
        decoded.thumbnail(320, 480).into_rgba8()
    };
    Ok((
        image.width() as usize,
        image.height() as usize,
        image.into_raw(),
    ))
}

/// Strictly bounded thumbnail decoder for GPU-efficient grid/icon rendering.
pub fn decode_thumbnail_bounded(
    path: &Path,
    max_w: u32,
    max_h: u32,
) -> Result<(usize, usize, Vec<u8>)> {
    if !path.exists() {
        repair_thumbnail(path)?;
    }
    let mut bytes = Vec::with_capacity(128 * 1024);
    std::fs::File::open(path)
        .context(t!("metadata.read_cached_thumbnail"))?
        .take(4 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() <= 4 * 1024 * 1024,
        t!("metadata.thumbnail_exceeds_disk_limit")
    );
    decode_capped(&bytes, max_w, max_h)
}

/// Selected-game detail derivative, decoded on the existing bounded artwork workers.
/// The original is read once per cache miss; grid thumbnail behavior is unchanged.
pub fn decode_detail_artwork(path: &Path) -> Result<(usize, usize, Vec<u8>)> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(20 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() <= 20 * 1024 * 1024,
        t!("metadata.artwork_exceeds_disk_limit")
    );
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let (w, h) = if name.contains("-hero-") {
        (1920, 1080)
    } else if name.contains("-logo-") {
        (960, 360)
    } else {
        (720, 1080)
    };
    decode_capped(&bytes, w, h)
}

/// Display-matched detail artwork decoder with reduced GPU VRAM / RAM footprint.
pub fn decode_detail_bounded(path: &Path) -> Result<(usize, usize, Vec<u8>)> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(20 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() <= 20 * 1024 * 1024,
        t!("metadata.artwork_exceeds_disk_limit")
    );
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let (w, h) = if name.contains("-hero-") {
        (1920, 1080)
    } else if name.contains("-logo-") {
        (680, 160)
    } else if name.contains("-icon-") {
        (64, 64)
    } else {
        (440, 660)
    };
    decode_capped(&bytes, w, h)
}
/// A picture of the person's own, made to fit.
pub fn decode_picture(path: &Path, max_w: u32, max_h: u32) -> Result<(usize, usize, Vec<u8>)> {
    const MOST: u64 = 80 * 1024 * 1024;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(MOST + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= MOST,
        t!("metadata.artwork_exceeds_disk_limit")
    );
    decode_capped(&bytes, max_w, max_h)
}
// Repair only BOHCA's paired local cache files; never fetch a missing thumbnail.
pub fn repair_thumbnail(path: &Path) -> Result<()> {
    let original = path.with_extension("original");
    let stem = path
        .file_stem()
        .and_then(|v| v.to_str())
        .context(t!("metadata.invalid_thumbnail_path"))?;
    ensure!(
        path.extension().is_some_and(|e| e == "png")
            && stem.len() >= 36
            && stem.get(..36).is_some_and(|id| Uuid::parse_str(id).is_ok()),
        t!("metadata.not_a_managed_thumbnail")
    );
    let (max_w, max_h) = stem
        .get(37..)
        .and_then(|rest| rest.split('-').next())
        .and_then(|k| ArtworkKind::parse(k).ok())
        .map_or((320, 480), ArtworkKind::thumbnail_size);
    let mut bytes = Vec::new();
    std::fs::File::open(original)?
        .take(20 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() <= 20 * 1024 * 1024,
        t!("metadata.original_artwork_exceeds_disk_limit")
    );
    let image = decode(&bytes)?;
    let parent = path
        .parent()
        .context(t!("metadata.missing_artwork_directory"))?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    image
        .thumbnail(max_w, max_h)
        .write_to(&mut temporary, image::ImageFormat::Png)?;
    match temporary.persist_noclobber(path) {
        Ok(_) => Ok(()),
        Err(_) if path.is_file() => Ok(()),
        Err(e) => Err(e).context(t!("metadata.commit_repaired_thumbnail")),
    }
}
fn decode(bytes: &[u8]) -> Result<image::DynamicImage> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    ensure!(
        matches!(
            reader.format(),
            Some(
                image::ImageFormat::Png
                    | image::ImageFormat::Jpeg
                    | image::ImageFormat::WebP
                    | image::ImageFormat::Ico
            )
        ),
        t!("metadata.unsupported_artwork_format_use_png")
    );
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    reader
        .decode()
        .context(t!("metadata.artwork_is_not_a_supported_safely"))
}
/// Store an already-obtained local image (for example a user-selected Playnite
/// artwork file) using the same bounded decode and atomic write path as provider
/// downloads. Returns the original and thumbnail cache paths.
pub fn store_local_asset(
    bytes: &[u8],
    root: &Path,
    game: &str,
    kind: ArtworkKind,
) -> Result<(PathBuf, PathBuf)> {
    store_asset(bytes, root, game, kind)
}
/// The same for a picture that Windows gave, with blue first.
pub fn store_pixels(
    width: u32,
    height: u32,
    mut pixels: Vec<u8>,
    root: &Path,
    game: &str,
    kind: ArtworkKind,
) -> Result<(PathBuf, PathBuf)> {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let picture = image::RgbaImage::from_raw(width, height, pixels)
        .context(t!("metadata.unsupported_artwork_format_use_png"))?;
    let mut bytes = Vec::new();
    picture.write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)?;
    store_asset(&bytes, root, game, kind)
}
#[cfg(test)]
fn store_artwork(bytes: &[u8], root: &Path, game: &str) -> Result<(PathBuf, PathBuf)> {
    store_asset(bytes, root, game, ArtworkKind::Grid)
}
fn store_asset(
    bytes: &[u8],
    root: &Path,
    game: &str,
    kind: ArtworkKind,
) -> Result<(PathBuf, PathBuf)> {
    let image = decode(bytes)?;
    std::fs::create_dir_all(root)?;
    let key = format!("{game}-{}-{}", kind.key(), Uuid::new_v4());
    let path = root.join(format!("{key}.original"));
    let thumb = root.join(format!("{key}.png"));
    let mut original = tempfile::NamedTempFile::new_in(root)?;
    original.write_all(bytes)?;
    let mut thumbnail = tempfile::NamedTempFile::new_in(root)?;
    let (width, height) = kind.thumbnail_size();
    image
        .thumbnail(width, height)
        .write_to(&mut thumbnail, image::ImageFormat::Png)?;
    original
        .persist_noclobber(&path)
        .context(t!("metadata.commit_original_artwork"))?;
    thumbnail
        .persist_noclobber(&thumb)
        .context(t!("metadata.commit_artwork_thumbnail"))?;
    Ok((path, thumb))
}
#[derive(Deserialize)]
struct Envelope<T> {
    success: bool,
    data: T,
}
#[derive(Deserialize)]
struct SgGame {
    id: u64,
    name: String,
    #[serde(default)]
    release_date: Option<i64>,
}
impl SgGame {
    fn into_match(self) -> ProviderMatch {
        ProviderMatch {
            id: self.id,
            title: self.name,
            year: year_of(self.release_date),
        }
    }
}
#[derive(Deserialize)]
struct Grid {
    id: i64,
    url: String,
    #[serde(default)]
    thumb: String,
    #[serde(default)]
    width: u32,
    #[serde(default)]
    height: u32,
}
#[derive(Deserialize)]
struct IgGame {
    id: u64,
    name: String,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    genres: Vec<NamedValue>,
    #[serde(default)]
    platforms: Vec<NamedValue>,
    #[serde(default)]
    involved_companies: Vec<InvolvedCompany>,
    first_release_date: Option<i64>,
    aggregated_rating: Option<f64>,
    #[serde(default)]
    videos: Vec<IgVideo>,
}
#[derive(Deserialize)]
struct IgVideo {
    video_id: String,
}

#[derive(Deserialize)]
struct NamedValue {
    name: String,
}
#[derive(Deserialize)]
struct InvolvedCompany {
    company: NamedValue,
    #[serde(default)]
    developer: bool,
    #[serde(default)]
    publisher: bool,
}
#[derive(Deserialize)]
struct SteamEnvelope {
    response: SteamResponse,
}
#[derive(Deserialize)]
struct SteamResponse {
    game_count: Option<u64>,
    games: Option<Vec<SteamGame>>,
}
#[derive(Deserialize)]
struct SteamGame {
    appid: u32,
    name: Option<String>,
    playtime_forever: Option<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hostile_asset_urls_are_rejected() {
        for url in [
            "http://cdn2.steamgriddb.com/a.png",
            "https://localhost/a",
            "https://cdn2.steamgriddb.com.evil.example/a",
            "https://user:secret@cdn2.steamgriddb.com/a",
            "file:///C:/Windows/a",
        ] {
            assert!(asset_url(url).is_err());
        }
        assert!(asset_url("https://cdn2.steamgriddb.com/grid/a.png").is_ok());
        assert!(asset_url("https://media.retroachievements.org/Badge/1.png").is_ok());
    }
    #[test]
    fn original_and_thumbnail_are_atomic_and_decodable() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let mut bytes = Cursor::new(vec![]);
        image::DynamicImage::new_rgba8(600, 900).write_to(&mut bytes, image::ImageFormat::Png)?;
        let (original, thumb) =
            store_artwork(bytes.get_ref(), temp.path(), &Uuid::new_v4().to_string())?;
        assert!(original.is_file());
        let (w, h, rgba) = decode_thumbnail(&thumb)?;
        assert_eq!((w, h, rgba.len()), (320, 480, 320 * 480 * 4));
        let (detail_w, detail_h, _) = decode_detail_artwork(&original)?;
        assert_eq!(
            (detail_w, detail_h),
            (600, 900),
            "Selected-game detail keeps the sharper original while grid stays 320x480"
        );
        let before = std::fs::read(&original)?;
        std::fs::remove_file(&thumb)?;
        assert_eq!(decode_thumbnail(&thumb)?.0, 320);
        assert_eq!(std::fs::read(&original)?, before);
        let count = std::fs::read_dir(temp.path())?.count();
        assert!(
            store_artwork(b"incomplete PNG", temp.path(), &Uuid::new_v4().to_string()).is_err()
        );
        assert_eq!(std::fs::read_dir(temp.path())?.count(), count);
        assert!(decode(b"not an image").is_err());

        // Bounded decoders never bypass downscaling on medium/hero artwork.
        let mut wide = Cursor::new(vec![]);
        image::DynamicImage::new_rgba8(960, 480).write_to(&mut wide, image::ImageFormat::Png)?;
        let wide_thumb = temp.path().join("wide-hero-thumb.png");
        std::fs::write(&wide_thumb, wide.get_ref())?;
        let (bw, bh, _) = decode_thumbnail_bounded(&wide_thumb, 260, 390)?;
        assert!(bw <= 260 && bh <= 390);
        let hero_orig = temp.path().join("game-hero-abc.original");
        let mut hero_bytes = Cursor::new(vec![]);
        image::DynamicImage::new_rgba8(3840, 2160)
            .write_to(&mut hero_bytes, image::ImageFormat::Png)?;
        std::fs::write(&hero_orig, hero_bytes.get_ref())?;
        let (hw, hh, _) = decode_detail_bounded(&hero_orig)?;
        assert_eq!((hw, hh), (1920, 1080));
        Ok(())
    }
    #[tokio::test]
    async fn status_backoff_authorization_and_interrupted_bodies_are_safe() -> Result<()> {
        for (status, length, body) in [
            (401, 6, "secret"),
            (403, 6, "secret"),
            (429, 0, ""),
            (503, 0, ""),
            (200, 100, "partial"),
        ] {
            let server = std::net::TcpListener::bind("127.0.0.1:0")?;
            let address = server.local_addr()?;
            let thread = std::thread::spawn(move || -> std::io::Result<()> {
                let (mut stream, _) = server.accept()?;
                let mut request = [0; 4096];
                let _ = stream.read(&mut request)?;
                write!(
                    stream,
                    "HTTP/1.1 {status} Fixture\r\nContent-Length: {length}\r\nRetry-After: 10\r\nConnection: close\r\n\r\n{body}"
                )?;
                Ok(())
            });
            let response = Client::new()
                .get(format!("http://{address}/?token=sensitive-fixture-value"))
                .send()
                .await?;
            let provider = Providers::new()?;
            let error = provider
                .receive_bytes(response, 1024)
                .await
                .err()
                .context("Expected failure")?;
            assert!(!format!("{error:#}").contains("sensitive-fixture-value"));
            assert!(!format!("{error:#}").contains("secret"));
            if matches!(status, 401 | 403) {
                assert!(error.downcast_ref::<AuthorizationError>().is_some());
            }
            if matches!(status, 429 | 503) {
                assert!(
                    *provider.gate.lock().await
                        > tokio::time::Instant::now() + Duration::from_secs(8)
                );
            }
            thread
                .join()
                .map_err(|_| anyhow::anyhow!("Fixture server stopped"))??;
        }
        Ok(())
    }
}
