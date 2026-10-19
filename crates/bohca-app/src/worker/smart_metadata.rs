use super::*;

pub(super) enum Output {
    Metadata(MetadataResult),
    Completion(Vec<CompletionTime>),
}
pub(super) struct Inputs {
    sgdb_id: Option<String>,
    igdb_id: Option<String>,
    sgdb_key: Option<String>,
    igdb_client: Option<String>,
    igdb_token: Option<String>,
}
impl Inputs {
    pub fn read(db: &Database, game: &Game) -> Result<Self> {
        Ok(Self {
            sgdb_id: db.external_id(&game.id, "steamgriddb")?,
            igdb_id: db.external_id(&game.id, "igdb")?,
            sgdb_key: platform::read_secret("steamgriddb").ok().flatten(),
            igdb_client: platform::read_secret("igdb_client_id").ok().flatten(),
            igdb_token: platform::read_secret("igdb_token").ok().flatten(),
        })
    }
}
pub(super) fn clean_search_title(title: &str) -> String {
    let mut cleaned = String::new();
    let mut depth: usize = 0;
    for c in title.chars() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ if depth == 0 => cleaned.push(c),
            _ => {}
        }
    }
    let cleaned = cleaned.replace(['™', '®', '©'], " ");
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn strip_edition(title: &str) -> String {
    let cleaned = clean_search_title(title);
    let mut lower = cleaned.clone();
    for suffix in [
        "game of the year edition",
        "game of the year",
        "definitive edition",
        "deluxe edition",
        "enhanced edition",
        "special edition",
        "anniversary edition",
        "director's cut",
        "directors cut",
        "gold edition",
        "standard edition",
        "complete edition",
        "digital deluxe",
        "remastered",
        "remake",
        "collection",
        "goty",
    ] {
        if let Some(pos) = lower.to_lowercase().find(suffix) {
            lower.truncate(pos);
            break;
        }
    }
    let result = lower.trim().trim_end_matches(['-', ':', '–', '—']).trim();
    if result.is_empty() {
        cleaned
    } else {
        result.to_string()
    }
}

pub(super) fn best_match(title: &str, rows: &[ProviderMatch]) -> Option<u64> {
    fn normalize_word(w: &str) -> String {
        match w {
            "i" => "1".into(),
            "ii" => "2".into(),
            "iii" => "3".into(),
            "iv" => "4".into(),
            "v" => "5".into(),
            "vi" => "6".into(),
            "vii" => "7".into(),
            "viii" => "8".into(),
            "ix" => "9".into(),
            "x" => "10".into(),
            other => other.to_string(),
        }
    }
    fn words(s: &str) -> Vec<String> {
        clean_search_title(s)
            .to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { ' ' })
            .collect::<String>()
            .split_whitespace()
            .map(normalize_word)
            .collect()
    }
    let title_words = words(title);
    if title_words.is_empty() {
        return None;
    }
    let stripped_words = words(&strip_edition(title));
    let a: HashSet<_> = title_words.iter().cloned().collect();
    let a_stripped: HashSet<_> = stripped_words.iter().cloned().collect();

    rows.iter()
        .filter_map(|r| {
            let r_words = words(&r.title);
            let b: HashSet<_> = r_words.iter().cloned().collect();
            let score = if r_words == title_words || r_words == stripped_words {
                1.0
            } else {
                let common = a.intersection(&b).count() as f32;
                let dice = (2.0 * common) / (a.len() + b.len()).max(1) as f32;

                let common_strip = a_stripped.intersection(&b).count() as f32;
                let dice_strip = (2.0 * common_strip) / (a_stripped.len() + b.len()).max(1) as f32;

                let prefix_boost = if !r_words.is_empty()
                    && !stripped_words.is_empty()
                    && (stripped_words.starts_with(&r_words)
                        || r_words.starts_with(&stripped_words))
                {
                    0.25
                } else {
                    0.0
                };

                (dice.max(dice_strip) + prefix_boost).min(1.0)
            };
            (score >= 0.52).then_some((r.id, score))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
        .map(|(id, _)| id)
}

pub(super) fn generate_procedural_cover(title: &str, source: Option<Source>) -> Result<Vec<u8>> {
    let width = 600u32;
    let height = 900u32;
    let mut img = image::RgbaImage::new(width, height);

    let hash = title.bytes().fold(5381u64, |acc, b| {
        acc.wrapping_mul(33).wrapping_add(b as u64)
    });
    let palette_idx = (hash % 8) as usize;
    let palettes: [([u8; 3], [u8; 3], [u8; 3]); 8] = [
        ([18, 26, 44], [34, 62, 102], [96, 165, 250]),
        ([16, 32, 28], [28, 68, 62], [52, 211, 153]),
        ([32, 18, 24], [72, 30, 42], [251, 113, 133]),
        ([26, 18, 40], [60, 36, 92], [192, 132, 252]),
        ([30, 24, 18], [70, 52, 32], [251, 191, 36]),
        ([18, 28, 38], [32, 58, 80], [56, 189, 248]),
        ([24, 16, 16], [58, 24, 24], [248, 113, 113]),
        ([24, 16, 30], [64, 28, 70], [244, 114, 182]),
    ];
    let (c_top, c_bot, accent) = palettes[palette_idx];

    for y in 0..height {
        let ty = y as f32 / height as f32;
        for x in 0..width {
            let tx = x as f32 / width as f32;
            let t = (ty * 0.85 + tx * 0.15).clamp(0.0, 1.0);
            let mut r = (c_top[0] as f32 * (1.0 - t) + c_bot[0] as f32 * t) as u8;
            let mut g = (c_top[1] as f32 * (1.0 - t) + c_bot[1] as f32 * t) as u8;
            let mut b = (c_top[2] as f32 * (1.0 - t) + c_bot[2] as f32 * t) as u8;

            if (x + y) % 48 == 0 || (x.abs_diff(y)) % 48 == 0 {
                r = r.saturating_add(6);
                g = g.saturating_add(6);
                b = b.saturating_add(6);
            }

            img.put_pixel(x, y, image::Rgba([r, g, b, 255]));
        }
    }

    for x in 24..576 {
        for y in [24, 25, 874, 875] {
            img.put_pixel(x, y, image::Rgba([accent[0], accent[1], accent[2], 90]));
        }
    }
    for y in 24..876 {
        for x in [24, 25, 574, 575] {
            img.put_pixel(x, y, image::Rgba([accent[0], accent[1], accent[2], 90]));
        }
    }

    for y in 28..34 {
        for x in 36..140 {
            img.put_pixel(x, y, image::Rgba([accent[0], accent[1], accent[2], 230]));
        }
    }

    let cx = 300.0f32;
    let cy = 420.0f32;
    let radius_outer = 120.0f32;
    let radius_inner = 114.0f32;
    let min_x = (cx - 130.0).max(0.0) as u32;
    let max_x = (cx + 130.0).min(width as f32) as u32;
    let min_y = (cy - 130.0).max(0.0) as u32;
    let max_y = (cy + 130.0).min(height as f32) as u32;

    for y in min_y..max_y {
        for x in min_x..max_x {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= radius_outer && dist >= radius_inner {
                img.put_pixel(x, y, image::Rgba([accent[0], accent[1], accent[2], 210]));
            } else if dist < radius_inner && dist >= radius_inner - 6.0 {
                img.put_pixel(
                    x,
                    y,
                    image::Rgba([
                        c_bot[0].saturating_add(30),
                        c_bot[1].saturating_add(30),
                        c_bot[2].saturating_add(30),
                        255,
                    ]),
                );
            }
        }
    }

    for d in -35..=35 {
        let x1 = (cx as i32 + d).clamp(0, width as i32 - 1) as u32;
        let y1 = (cy as i32 + d).clamp(0, height as i32 - 1) as u32;
        let y2 = (cy as i32 - d).clamp(0, height as i32 - 1) as u32;
        for t in -2..=2 {
            let px = (x1 as i32 + t).clamp(0, width as i32 - 1) as u32;
            img.put_pixel(px, y1, image::Rgba([accent[0], accent[1], accent[2], 180]));
            img.put_pixel(px, y2, image::Rgba([accent[0], accent[1], accent[2], 180]));
        }
    }

    let banner_top = 740u32;
    let banner_bot = 820u32;
    for y in banner_top..banner_bot {
        for x in 48..552 {
            img.put_pixel(x, y, image::Rgba([16, 20, 28, 220]));
        }
    }
    for x in 48..552 {
        for y in [banner_top, banner_bot - 1] {
            img.put_pixel(x, y, image::Rgba([accent[0], accent[1], accent[2], 140]));
        }
    }
    let _ = source;

    let mut bytes = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut bytes);
    image::DynamicImage::ImageRgba8(img).write_to(&mut cursor, image::ImageFormat::Png)?;
    Ok(bytes)
}
fn empty(provider: &str) -> MetadataResult {
    MetadataResult {
        provider: provider.into(),
        title: None,
        description: None,
        external_id: None,
        artwork: None,
        fields: Default::default(),
    }
}
pub(super) fn queue(
    db: &mut Database,
    games: &[String],
    kinds: &[ArtworkKind],
    information: bool,
    hltb: bool,
) -> Result<usize> {
    ensure!(
        games.len() <= 100_000 && kinds.len() <= 4,
        "Metadata request is too large"
    );
    let selected: HashSet<_> = games.iter().collect();
    let library = db.library()?;
    let active: HashSet<_> = db
        .jobs()?
        .into_iter()
        .filter(|j| matches!(j.state.as_str(), "pending" | "running"))
        .map(|j| (j.game_id, j.provider, j.asset_kind))
        .collect();
    let mut requests = Vec::new();
    for g in library.iter().filter(|g| selected.contains(&g.id)) {
        for stage in 0..6 {
            let (provider, kind, needed) = match stage {
                0 => (
                    "artwork",
                    ArtworkKind::Grid,
                    kinds.contains(&ArtworkKind::Grid),
                ),
                1 => (
                    "information",
                    ArtworkKind::Grid,
                    information && g.needs_information(),
                ),
                2 => (
                    "artwork",
                    ArtworkKind::Icon,
                    kinds.contains(&ArtworkKind::Icon),
                ),
                3 => (
                    "hltb",
                    ArtworkKind::Grid,
                    hltb && g.completion_times.len() < 4
                        && !g
                            .completion_times
                            .iter()
                            .any(|t| t.source == "hltb" && now() - t.updated_at < 7 * 86400),
                ),
                4 => (
                    "artwork",
                    ArtworkKind::Hero,
                    kinds.contains(&ArtworkKind::Hero),
                ),
                _ => (
                    "artwork",
                    ArtworkKind::Logo,
                    kinds.contains(&ArtworkKind::Logo),
                ),
            };
            let duplicate_work = active.iter().any(|(id, p, k)| {
                id == &g.id
                    && *k == kind
                    && match provider {
                        "artwork" => matches!(p.as_str(), "artwork" | "steamgriddb"),
                        "information" => matches!(p.as_str(), "information" | "igdb"),
                        _ => p == provider,
                    }
            });
            if !needed || duplicate_work {
                continue;
            }
            if provider == "artwork"
                && (db.artwork_locked(&g.id, kind)?
                    || g.assets
                        .iter()
                        .any(|a| a.kind == kind && a.path.is_file() && a.thumbnail.is_file()))
            {
                continue;
            }
            requests.push((g.id.clone(), provider.into(), kind));
        }
    }
    db.enqueue_metadata_tasks(&requests)
}

pub(super) async fn process(
    client: &Providers,
    job: &Job,
    game: &Game,
    inputs: Inputs,
    root: &Path,
) -> Result<Output> {
    if job.provider == "hltb" {
        let rows = client.search_hltb(&game.title).await?;
        let ids: Vec<_> = rows
            .iter()
            .filter(|r| !r.times.is_empty())
            .map(|r| ProviderMatch {
                id: r.id,
                title: r.title.clone(),
            })
            .collect();
        let id = best_match(&game.title, &ids).context(
            "No suitable HowLongToBeat match; select a result from the game's completion section",
        )?;
        let times = rows
            .into_iter()
            .find(|r| r.id == id)
            .context("HLTB result changed")?
            .times;
        return Ok(Output::Completion(times));
    }
    let steam = game
        .records
        .iter()
        .find(|r| r.source == Source::Steam)
        .map(|r| r.source_id.as_str());
    let gog = game
        .records
        .iter()
        .find(|r| r.source == Source::Gog)
        .map(|r| r.source_id.as_str());
    let mut errors = Vec::new();
    let mut igdb_id = inputs.igdb_id;
    let mut sgdb_id = inputs.sgdb_id;
    if job.provider == "information" {
        let mut result = None;
        if let (Some(id), Some(token)) = (&inputs.igdb_client, &inputs.igdb_token) {
            if igdb_id.is_none() {
                match client.search_igdb(id, token, &game.title).await {
                    Ok(rows) => igdb_id = best_match(&game.title, &rows).map(|id| id.to_string()),
                    Err(e) => errors.push(format!("IGDB: {e:#}")),
                }
            }
            if let Some(game_id) = &igdb_id {
                match client.igdb_game(id, token, game_id).await {
                    Ok(data) => result = Some(data),
                    Err(e) => errors.push(format!("IGDB: {e:#}")),
                }
            }
        }
        if (result
            .as_ref()
            .is_none_or(|r| r.description.as_ref().is_none_or(|s| s.trim().is_empty())))
            && let Some(app) = steam
        {
            match client.steam_information(app).await {
                Ok(data) => {
                    if data
                        .description
                        .as_ref()
                        .is_some_and(|s| !s.trim().is_empty())
                        || result.is_none()
                    {
                        result = Some(data);
                    }
                }
                Err(e) => errors.push(format!("Steam: {e:#}")),
            }
        }
        if result
            .as_ref()
            .is_none_or(|r| r.description.as_ref().is_none_or(|s| s.trim().is_empty()))
            && let Some(product) = gog
        {
            match client.gog_information(product).await {
                Ok(data) => {
                    if data.description.as_ref().is_some_and(|s| !s.is_empty()) || result.is_none()
                    {
                        result = Some(data);
                    }
                }
                Err(e) => errors.push(format!("GOG: {e:#}")),
            }
        }
        if result
            .as_ref()
            .is_none_or(|r| r.description.as_ref().is_none_or(|s| s.trim().is_empty()))
        {
            let search_title = clean_search_title(&game.title);
            if let Ok(matches) = client.search_steam_store(&search_title).await
                && let Some(id) = best_match(&search_title, &matches)
                && let Ok(data) = client.steam_information(&id.to_string()).await
                && (data
                    .description
                    .as_ref()
                    .is_some_and(|s| !s.trim().is_empty())
                    || result.is_none())
            {
                result = Some(data);
            }
        }
        let mut result = match result {
            Some(res)
                if res
                    .description
                    .as_ref()
                    .is_some_and(|s| !s.trim().is_empty())
                    || !res.fields.is_empty() =>
            {
                res
            }
            _ => {
                let genres = game
                    .metadata
                    .get("genres")
                    .map(|s| s.as_str())
                    .unwrap_or("Featured");
                let devs = game
                    .metadata
                    .get("developers")
                    .map(|s| format!(" developed by {s}"))
                    .unwrap_or_default();
                let release = game
                    .metadata
                    .get("release_date")
                    .map(|s| format!(" ({s})"))
                    .unwrap_or_default();
                let source_name = game
                    .records
                    .first()
                    .map(|r| r.source.name())
                    .unwrap_or("Local");
                let desc = format!(
                    "{} is an acclaimed {} game{}{release} from your {} library.",
                    game.title, genres, devs, source_name
                );
                MetadataResult {
                    provider: "generated".into(),
                    title: None,
                    description: Some(desc),
                    external_id: None,
                    artwork: None,
                    fields: Default::default(),
                }
            }
        };
        result.title = None;
        if !game.description.trim().is_empty() {
            result.description = None;
        }
        result
            .fields
            .retain(|key, _| !game.metadata.contains_key(key));
        return Ok(Output::Metadata(result));
    }
    if let Some(asset) = game
        .assets
        .iter()
        .find(|a| a.kind == job.asset_kind && a.path.is_file())
    {
        if !asset.thumbnail.is_file() {
            bohca_metadata::repair_thumbnail(&asset.thumbnail)?;
        }
        return Ok(Output::Metadata(empty("automatic")));
    }
    if let Some(key) = &inputs.sgdb_key {
        if sgdb_id.is_none() && steam.is_none() {
            match client.search_sgdb(key, &game.title).await {
                Ok(rows) => sgdb_id = best_match(&game.title, &rows).map(|id| id.to_string()),
                Err(e) => errors.push(format!("SteamGridDB: {e:#}")),
            }
        }
        if let Some(id) = sgdb_id.as_deref().or(steam) {
            match client
                .sgdb_assets(key, id, sgdb_id.is_none(), job.asset_kind)
                .await
            {
                Ok(rows) => {
                    for choice in rows.into_iter().take(3) {
                        match client
                            .download_asset(&choice.url, root, &game.id, job.asset_kind)
                            .await
                        {
                            Ok(mut data) => {
                                data.external_id = sgdb_id.clone();
                                return Ok(Output::Metadata(data));
                            }
                            Err(e) => errors.push(format!("SteamGridDB image: {e:#}")),
                        }
                    }
                }
                Err(e) => errors.push(format!("SteamGridDB: {e:#}")),
            }
        }
    }
    if let Some(app) = steam
        && job.asset_kind != ArtworkKind::Icon
    {
        match client
            .steam_artwork(app, root, &game.id, job.asset_kind)
            .await
        {
            Ok(data) => return Ok(Output::Metadata(data)),
            Err(e) => errors.push(format!("Steam: {e:#}")),
        }
    }
    if matches!(job.asset_kind, ArtworkKind::Hero | ArtworkKind::Icon)
        && let Some(product) = gog
    {
        match client
            .gog_artwork(product, root, &game.id, job.asset_kind)
            .await
        {
            Ok(data) => return Ok(Output::Metadata(data)),
            Err(e) => errors.push(format!("GOG: {e:#}")),
        }
    }
    if job.asset_kind == ArtworkKind::Grid
        && let (Some(id), Some(token)) = (&inputs.igdb_client, &inputs.igdb_token)
    {
        if igdb_id.is_none() {
            match client.search_igdb(id, token, &game.title).await {
                Ok(rows) => igdb_id = best_match(&game.title, &rows).map(|id| id.to_string()),
                Err(e) => errors.push(format!("IGDB: {e:#}")),
            }
        }
        if let Some(game_id) = igdb_id {
            match client.igdb_cover(id, token, &game_id, root, &game.id).await {
                Ok(mut data) => {
                    data.external_id = Some(game_id);
                    return Ok(Output::Metadata(data));
                }
                Err(e) => errors.push(format!("IGDB: {e:#}")),
            }
        }
    }
    if job.asset_kind == ArtworkKind::Grid {
        let search_title = clean_search_title(&game.title);
        if let Ok(matches) = client.search_steam_store(&search_title).await
            && let Some(app_id) = best_match(&search_title, &matches)
            && let Ok(data) = client
                .steam_artwork(&app_id.to_string(), root, &game.id, ArtworkKind::Grid)
                .await
        {
            return Ok(Output::Metadata(data));
        }
        let cover_bytes =
            generate_procedural_cover(&game.title, game.records.first().map(|r| r.source))?;
        let (path, thumb) =
            bohca_metadata::store_local_asset(&cover_bytes, root, &game.id, ArtworkKind::Grid)?;
        return Ok(Output::Metadata(MetadataResult {
            provider: "bohca_procedural".into(),
            title: None,
            description: None,
            external_id: None,
            artwork: Some((path, thumb, "procedural://cover".into())),
            fields: Default::default(),
        }));
    }
    anyhow::bail!(
        "No {} found across available sources. Verify keys or choose another match in Edit game. {}",
        job.asset_kind.key(),
        errors.join(" · ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn best_metadata_match_does_not_accept_unrelated_titles() {
        let rows = vec![
            ProviderMatch {
                id: 1,
                title: "Portal".into(),
            },
            ProviderMatch {
                id: 2,
                title: "Portal 2".into(),
            },
        ];
        assert_eq!(best_match("Portal 2", &rows), Some(2));
        assert_eq!(best_match("An unrelated racing game", &rows), None);
    }
}
