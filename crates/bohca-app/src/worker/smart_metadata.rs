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
pub(super) fn best_match(title: &str, rows: &[ProviderMatch]) -> Option<u64> {
    fn words(s: &str) -> String {
        s.to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { ' ' })
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }
    let title = words(title);
    if title.is_empty() {
        return None;
    }
    let a: HashSet<_> = title.split_whitespace().collect();
    rows.iter()
        .filter_map(|r| {
            let name = words(&r.title);
            let score = if name == title {
                1.
            } else {
                let b: HashSet<_> = name.split_whitespace().collect();
                let common = a.intersection(&b).count() as f32;
                (2. * common) / (a.len() + b.len()).max(1) as f32
            };
            (score >= 0.65).then_some((r.id, score))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
        .map(|(id, _)| id)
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
        let mut result=result.context(format!("No matching description source. Add/verify IGDB credentials or correct the provider match. {}",errors.join(" · ")))?;
        result.title = None;
        if !game.description.trim().is_empty() {
            result.description = None;
        }
        result
            .fields
            .retain(|key, _| !game.metadata.contains_key(key));
        ensure!(
            result
                .description
                .as_ref()
                .is_some_and(|s| !s.trim().is_empty())
                || !result.fields.is_empty(),
            "No additional information found; correct the source match in Edit game"
        );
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
