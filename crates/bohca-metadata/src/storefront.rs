use super::*;
use bohca_core::t;
use serde_json::Value;

impl Providers {
    async fn gog_product(&self, id: &str) -> Result<Value> {
        ensure!(
            id.parse::<u64>().is_ok_and(|id| id > 0),
            t!("metadata.invalid_gog_product_id")
        );
        self.throttle().await;
        let response = self
            .client
            .get(format!("https://api.gog.com/products/{id}"))
            .query(&[("expand", "description")])
            .send()
            .await
            .map_err(safe_http)?;
        let value: Value = self.receive_json(response).await?;
        ensure!(
            value["id"].as_u64() == id.parse().ok(),
            t!("metadata.gog_metadata_identity_mismatch")
        );
        Ok(value)
    }
    pub async fn gog_information(&self, id: &str) -> Result<MetadataResult> {
        let value = self.gog_product(id).await?;
        let description = value["description"]["full"]
            .as_str()
            .or_else(|| value["description"]["lead"].as_str())
            .map(plain_description)
            .filter(|s| !s.is_empty());
        let mut fields = std::collections::BTreeMap::new();
        if let Some(date) = value["release_date"].as_str() {
            fields.insert("release_date".into(), date.chars().take(10).collect());
        }
        Ok(MetadataResult {
            provider: "gog".into(),
            title: None,
            description,
            external_id: None,
            artwork: None,
            fields,
        })
    }
    pub async fn gog_artwork(
        &self,
        id: &str,
        root: &Path,
        game: &str,
        kind: ArtworkKind,
    ) -> Result<MetadataResult> {
        let field = match kind {
            ArtworkKind::Hero => "background",
            ArtworkKind::Icon => "icon",
            _ => bail!(t!("metadata.gog_does_not_expose_a_verified")),
        };
        let value = self.gog_product(id).await?;
        let raw = value["images"][field]
            .as_str()
            .context(t!("metadata.gog_artwork_unavailable"))?;
        let url = if raw.starts_with("//") {
            format!("https:{raw}")
        } else {
            raw.into()
        };
        let mut result = self.download_asset(&url, root, game, kind).await?;
        result.provider = "gog".into();
        Ok(result)
    }
    /// Identity comes only from the existing Steam source record, never a title guess.
    pub async fn steam_information(&self, app: &str) -> Result<MetadataResult> {
        let id: u32 = app.parse().context(t!("metadata.invalid_steam_app_id"))?;
        ensure!(id > 0, t!("metadata.invalid_steam_app_id"));
        self.throttle().await;
        let response = self
            .client
            .get("https://store.steampowered.com/api/appdetails")
            .query(&[("appids", app), ("l", "english")])
            .send()
            .await
            .map_err(safe_http)?;
        let value: Value = self.receive_json(response).await?;
        let item = &value[app];
        ensure!(
            item["success"].as_bool() == Some(true)
                && item["data"]["steam_appid"].as_u64() == Some(u64::from(id)),
            t!("metadata.steam_store_metadata_unavailable_for")
        );
        let data = &item["data"];
        let description = data["detailed_description"]
            .as_str()
            .or_else(|| data["short_description"].as_str())
            .map(plain_description)
            .filter(|s| !s.trim().is_empty());
        let mut fields = std::collections::BTreeMap::new();
        for field in ["developers", "publishers"] {
            if let Some(values) = data[field].as_array() {
                let value = values
                    .iter()
                    .filter_map(Value::as_str)
                    .take(32)
                    .collect::<Vec<_>>()
                    .join(", ");
                if !value.is_empty() {
                    fields.insert(field.into(), value);
                }
            }
        }
        if let Some(genres) = data["genres"].as_array() {
            let value = genres
                .iter()
                .filter_map(|v| v["description"].as_str())
                .take(32)
                .collect::<Vec<_>>()
                .join(", ");
            if !value.is_empty() {
                fields.insert("genres".into(), value);
            }
        }
        if let Some(date) = data["release_date"]["date"]
            .as_str()
            .filter(|s| !s.is_empty())
        {
            fields.insert("release_date".into(), date.into());
        }
        if let Some(score) = data["metacritic"]["score"].as_u64() {
            fields.insert("rating".into(), score.to_string());
        }
        let platforms = parse_steam_platforms(&data["platforms"]);
        if !platforms.is_empty() {
            fields.insert("platforms".into(), platforms.join(", "));
        }
        Ok(MetadataResult {
            provider: "steam".into(),
            title: None,
            description,
            external_id: None,
            artwork: None,
            fields,
        })
    }
    pub async fn steam_artwork(
        &self,
        app: &str,
        root: &Path,
        game: &str,
        kind: ArtworkKind,
    ) -> Result<MetadataResult> {
        ensure!(
            app.parse::<u32>().is_ok(),
            t!("metadata.invalid_steam_app_id")
        );
        let files: &[&str] = match kind {
            ArtworkKind::Grid => &["library_600x900_2x.jpg", "library_600x900.jpg"],
            ArtworkKind::Hero => &["library_hero_2x.jpg", "library_hero.jpg"],
            ArtworkKind::Logo => &["logo.png"],
            ArtworkKind::Icon => bail!(t!("metadata.steam_does_not_expose_a_verified")),
        };
        let mut error = anyhow::anyhow!(t!("metadata.steam_artwork_unavailable"));
        for file in files {
            match self.download_asset(&format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{app}/{file}"),root,game,kind).await {
                Ok(mut result)=>{result.provider="steam".into();return Ok(result);},
                Err(e)=>error=e,
            }
        }
        Err(error)
    }
    pub async fn igdb_cover(
        &self,
        client_id: &str,
        token: &str,
        id: &str,
        root: &Path,
        game: &str,
    ) -> Result<MetadataResult> {
        let id: u64 = id
            .parse()
            .context(t!("common.choose_an_igdb_match_first"))?;
        let rows: Vec<Value> = self
            .igdb_request(
                client_id,
                token,
                format!("fields cover.image_id; where id = {id}; limit 1;"),
            )
            .await?;
        let image = rows
            .first()
            .and_then(|v| v["cover"]["image_id"].as_str())
            .filter(|s| {
                !s.is_empty()
                    && s.len() <= 128
                    && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            })
            .context(t!("metadata.igdb_has_no_cover_for_this"))?;
        let mut result = self
            .download_asset(
                &format!("https://images.igdb.com/igdb/image/upload/t_cover_big_2x/{image}.jpg"),
                root,
                game,
                ArtworkKind::Grid,
            )
            .await?;
        result.provider = "igdb".into();
        Ok(result)
    }
    pub async fn check_steam_key(&self, key: &str, steam_id: &str) -> Result<()> {
        ensure!(
            steam_id.len() == 17 && steam_id.bytes().all(|b| b.is_ascii_digit()),
            t!("metadata.set_a_valid_steamid64_before_checking")
        );
        self.throttle().await;
        let response = self
            .client
            .get("https://api.steampowered.com/ISteamUser/GetPlayerSummaries/v0002/")
            .query(&[("key", key), ("steamids", steam_id)])
            .send()
            .await
            .map_err(safe_http)?;
        let data: Value = self.receive_json(response).await?;
        ensure!(
            data["response"]["players"]
                .as_array()
                .is_some_and(|rows| rows.iter().any(|r| r["steamid"].as_str() == Some(steam_id))),
            t!("metadata.steam_did_not_validate_the_requested")
        );
        Ok(())
    }
    pub async fn check_itch_key(&self, key: &str) -> Result<()> {
        self.throttle().await;
        let response = self
            .client
            .get("https://api.itch.io/profile")
            .bearer_auth(key)
            .send()
            .await
            .map_err(safe_http)?;
        let data: Value = self.receive_json(response).await?;
        ensure!(
            data["user"]["id"].as_u64().is_some_and(|id| id > 0),
            t!("metadata.itch_io_profile_validation_failed")
        );
        Ok(())
    }
    /// Search public Steam storefront for a matching game title. No API key or account required.
    pub async fn search_steam_store(&self, title: &str) -> Result<Vec<ProviderMatch>> {
        ensure!(
            !title.trim().is_empty() && title.len() <= 512,
            t!("common.enter_a_game_title")
        );
        self.throttle().await;
        let response = self
            .client
            .get("https://store.steampowered.com/api/storesearch/")
            .query(&[("term", title), ("l", "english"), ("cc", "US")])
            .send()
            .await
            .map_err(safe_http)?;
        let value: Value = self.receive_json(response).await?;
        let items = value["items"].as_array().cloned().unwrap_or_default();
        let mut matches = Vec::new();
        for item in items {
            if let (Some(id), Some(name)) = (item["id"].as_u64(), item["name"].as_str())
                && id > 0
                && !name.trim().is_empty()
            {
                matches.push(ProviderMatch {
                    id,
                    title: name.to_string(),
                });
            }
        }
        Ok(matches)
    }

    pub async fn fetch_game_media(
        &self,
        steam_app_id: Option<&str>,
        title: &str,
        existing_trailer_url: Option<&str>,
    ) -> Result<GameMediaBundle> {
        let mut bundle = GameMediaBundle::default();

        let resolved_id: Option<u32> = match steam_app_id.and_then(|s| s.parse::<u32>().ok()) {
            Some(id) if id > 0 => Some(id),
            _ => {
                let target_norm = normalize_alnum(title);
                if target_norm.is_empty() {
                    None
                } else {
                    match self.search_steam_store(title).await {
                        Ok(hits) => hits
                            .into_iter()
                            .find(|h| normalize_alnum(&h.title) == target_norm)
                            .and_then(|h| u32::try_from(h.id).ok()),
                        Err(_) => None,
                    }
                }
            }
        };

        if let Some(app_id) = resolved_id {
            let app_str = app_id.to_string();
            self.throttle().await;
            if let Ok(response) = self
                .client
                .get("https://store.steampowered.com/api/appdetails")
                .query(&[("appids", app_str.as_str()), ("l", "english")])
                .send()
                .await
                && let Ok(value) = self.receive_json::<Value>(response).await
            {
                let item = &value[app_str.as_str()];
                if item["success"].as_bool() == Some(true)
                    && item["data"]["steam_appid"].as_u64() == Some(u64::from(app_id))
                {
                    bundle = parse_steam_media_bundle(app_id, &item["data"]);
                }
            }
        }

        if let Some(url) = existing_trailer_url
            && let Some(vid) = extract_youtube_id(url)
            && !bundle
                .trailers
                .iter()
                .any(|t| t.youtube_id.as_deref() == Some(vid.as_str()))
        {
            bundle.trailers.push(GameTrailer {
                name: t!("common.official_trailer_youtube").into(),
                thumbnail_url: format!("https://i.ytimg.com/vi/{vid}/hqdefault.jpg"),
                video_url: None,
                web_url: format!("https://www.youtube.com/watch?v={vid}"),
                youtube_id: Some(vid),
            });
        }

        Ok(bundle)
    }
}

fn normalize_alnum(input: &str) -> String {
    input
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .flat_map(char::to_lowercase)
        .collect()
}

fn normalize_https_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let normalized = if let Some(rest) = trimmed.strip_prefix("http://") {
        format!("https://{rest}")
    } else if trimmed.starts_with("https://") {
        trimmed.to_owned()
    } else {
        return None;
    };
    Some(normalized)
}

fn extract_youtube_id(raw: &str) -> Option<String> {
    let url = Url::parse(raw.trim()).ok()?;
    let host = url.host_str()?.to_ascii_lowercase();
    let candidate = if host == "youtu.be" {
        url.path().trim_matches('/').split('/').next()?.to_owned()
    } else if host.ends_with("youtube.com") || host.ends_with("youtube-nocookie.com") {
        if let Some((_, v)) = url.query_pairs().find(|(k, _)| k == "v") {
            v.into_owned()
        } else {
            let rest = url.path().strip_prefix("/embed/")?;
            rest.split('/').next()?.to_owned()
        }
    } else {
        return None;
    };
    if candidate.len() == 11
        && candidate
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        Some(candidate)
    } else {
        None
    }
}

fn parse_steam_platforms(val: &Value) -> Vec<String> {
    let mut out = Vec::new();
    if val["windows"].as_bool() == Some(true) {
        out.push("Windows".into());
    }
    if val["mac"].as_bool() == Some(true) {
        out.push("macOS".into());
    }
    if val["linux"].as_bool() == Some(true) {
        out.push("Linux".into());
    }
    out
}

fn parse_steam_media_bundle(app_id: u32, data: &Value) -> GameMediaBundle {
    let short_description = data["short_description"]
        .as_str()
        .map(plain_description)
        .filter(|s| !s.trim().is_empty());
    let metacritic_score = data["metacritic"]["score"]
        .as_u64()
        .and_then(|v| u32::try_from(v).ok());
    let metacritic_url = data["metacritic"]["url"]
        .as_str()
        .and_then(normalize_https_url);
    let recommendations = data["recommendations"]["total"].as_u64();

    let categories = data["categories"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|c| c["description"].as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .take(16)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();

    let platforms = parse_steam_platforms(&data["platforms"]);
    let release_date = data["release_date"]["date"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let developers = data["developers"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .take(8)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let publishers = data["publishers"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .take(8)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let genres = data["genres"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v["description"].as_str())
                .take(12)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();

    let pc_min_requirements = data["pc_requirements"]["minimum"]
        .as_str()
        .map(plain_requirements)
        .filter(|s| !s.is_empty());
    let pc_rec_requirements = data["pc_requirements"]["recommended"]
        .as_str()
        .map(plain_requirements)
        .filter(|s| !s.is_empty());
    let website = data["website"].as_str().and_then(normalize_https_url);
    let header_image = data["header_image"].as_str().and_then(normalize_https_url);

    let store_url = format!("https://store.steampowered.com/app/{app_id}/");
    let mut trailers = Vec::new();
    if let Some(movies) = data["movies"].as_array() {
        for (idx, movie) in movies.iter().take(4).enumerate() {
            let Some(thumb) = movie["thumbnail"].as_str().and_then(normalize_https_url) else {
                continue;
            };
            let name = movie["name"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| t!("metadata.trailer_idx", idx = idx + 1));
            let video_url = [
                movie["mp4"]["max"].as_str(),
                movie["mp4"]["480"].as_str(),
                movie["webm"]["max"].as_str(),
                movie["webm"]["480"].as_str(),
            ]
            .into_iter()
            .flatten()
            .find_map(normalize_https_url);
            trailers.push(GameTrailer {
                name,
                thumbnail_url: thumb,
                video_url,
                web_url: store_url.clone(),
                youtube_id: None,
            });
        }
    }

    let mut screenshots = Vec::new();
    if let Some(shots) = data["screenshots"].as_array() {
        for shot in shots.iter().take(8) {
            let Some(thumb) = shot["path_thumbnail"]
                .as_str()
                .and_then(normalize_https_url)
            else {
                continue;
            };
            let full = shot["path_full"]
                .as_str()
                .and_then(normalize_https_url)
                .unwrap_or_else(|| thumb.clone());
            screenshots.push(GameScreenshot {
                thumbnail_url: thumb,
                full_url: full,
            });
        }
    }

    GameMediaBundle {
        short_description,
        metacritic_score,
        metacritic_url,
        recommendations,
        categories,
        platforms,
        release_date,
        developers,
        publishers,
        genres,
        pc_min_requirements,
        pc_rec_requirements,
        website,
        steam_app_id: Some(app_id),
        header_image,
        trailers,
        screenshots,
    }
}

fn plain_requirements(html: &str) -> String {
    let pre = html
        .replace("<br>", "\n")
        .replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("</li>", "\n")
        .replace("</p>", "\n")
        .replace("<strong>", "")
        .replace("</strong>", " ");
    let mut stripped = String::new();
    let mut in_tag = false;
    for ch in pre.chars().take(20_000) {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => stripped.push(ch),
            _ => {}
        }
    }
    for (from, to) in [
        ("&nbsp;", " "),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&apos;", "'"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&amp;", "&"),
    ] {
        stripped = stripped.replace(from, to);
    }
    stripped
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty() && !matches!(l.as_str(), "Minimum:" | "Recommended:"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn plain_description(html: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for ch in html.chars().take(200_000) {
        match ch {
            '<' => {
                tag = true;
                out.push(' ');
            }
            '>' => {
                tag = false;
            }
            _ if !tag => out.push(ch),
            _ => {}
        }
    }
    for (from, to) in [
        ("&nbsp;", " "),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&apos;", "'"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&amp;", "&"),
    ] {
        out = out.replace(from, to);
    }
    out.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(60_000)
        .collect()
}
#[cfg(test)]
mod tests {
    use serde_json::json;

    #[test]
    fn store_descriptions_are_plain_text() {
        assert_eq!(
            super::plain_description("<p>Hello &amp; <b>world</b></p><br>More"),
            "Hello & world More"
        );
    }

    #[test]
    fn youtube_id_extraction_and_media_parsing() {
        assert_eq!(
            super::extract_youtube_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ"),
            Some("dQw4w9WgXcQ".into())
        );
        assert_eq!(
            super::extract_youtube_id("https://youtu.be/dQw4w9WgXcQ?t=10"),
            Some("dQw4w9WgXcQ".into())
        );
        assert_eq!(
            super::extract_youtube_id("https://evil.example/watch?v=dQw4w9WgXcQ"),
            None
        );

        let payload = json!({
            "short_description": "Medieval <b>sandbox</b> RPG.",
            "metacritic": { "score": 78, "url": "https://www.metacritic.com/game/warband/" },
            "recommendations": { "total": 125000 },
            "platforms": { "windows": true, "mac": true, "linux": true },
            "categories": [{ "description": "Single-player" }, { "description": "Multi-player" }],
            "movies": [{
                "name": "Launch Trailer",
                "thumbnail": "http://shared.fastly.steamstatic.com/thumb.jpg",
                "mp4": { "max": "http://video.akamai.steamstatic.com/movie_max.mp4" }
            }],
            "screenshots": [{
                "path_thumbnail": "http://shared.fastly.steamstatic.com/ss_thumb.jpg",
                "path_full": "http://shared.fastly.steamstatic.com/ss_full.jpg"
            }]
        });
        let bundle = super::parse_steam_media_bundle(48700, &payload);
        assert_eq!(bundle.steam_app_id, Some(48700));
        assert_eq!(bundle.metacritic_score, Some(78));
        assert_eq!(bundle.recommendations, Some(125_000));
        assert_eq!(bundle.platforms, vec!["Windows", "macOS", "Linux"]);
        assert_eq!(bundle.trailers.len(), 1);
        assert_eq!(
            bundle.trailers[0].video_url.as_deref(),
            Some("https://video.akamai.steamstatic.com/movie_max.mp4")
        );
        assert_eq!(bundle.screenshots.len(), 1);
        assert_eq!(
            bundle.screenshots[0].full_url,
            "https://shared.fastly.steamstatic.com/ss_full.jpg"
        );
    }
}
