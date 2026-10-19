use super::*;
use serde_json::Value;

impl Providers {
    async fn gog_product(&self, id: &str) -> Result<Value> {
        ensure!(
            id.parse::<u64>().is_ok_and(|id| id > 0),
            "Invalid GOG product ID"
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
            "GOG metadata identity mismatch"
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
            _ => bail!("GOG does not expose a verified portrait/transparent logo for this record"),
        };
        let value = self.gog_product(id).await?;
        let raw = value["images"][field]
            .as_str()
            .context("GOG artwork unavailable")?;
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
        let id: u32 = app.parse().context("Invalid Steam app ID")?;
        ensure!(id > 0, "Invalid Steam app ID");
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
            "Steam store metadata unavailable for this product"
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
        ensure!(app.parse::<u32>().is_ok(), "Invalid Steam app ID");
        let files: &[&str] = match kind {
            ArtworkKind::Grid => &["library_600x900_2x.jpg", "library_600x900.jpg"],
            ArtworkKind::Hero => &["library_hero_2x.jpg", "library_hero.jpg"],
            ArtworkKind::Logo => &["logo.png"],
            ArtworkKind::Icon => bail!(
                "Steam does not expose a verified icon URL for this record; use SteamGridDB or a local icon"
            ),
        };
        let mut error = anyhow::anyhow!("Steam artwork unavailable");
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
        let id: u64 = id.parse().context("Choose an IGDB match first")?;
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
            .context("IGDB has no cover for this game")?;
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
            "Set a valid SteamID64 before checking the key"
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
            "Steam did not validate the requested profile"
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
            "itch.io profile validation failed"
        );
        Ok(())
    }
    /// Search public Steam storefront for a matching game title. No API key or account required.
    pub async fn search_steam_store(&self, title: &str) -> Result<Vec<ProviderMatch>> {
        ensure!(
            !title.trim().is_empty() && title.len() <= 512,
            "Enter a game title"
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
    #[test]
    fn store_descriptions_are_plain_text() {
        assert_eq!(
            super::plain_description("<p>Hello &amp; <b>world</b></p><br>More"),
            "Hello & world More"
        );
    }
}
