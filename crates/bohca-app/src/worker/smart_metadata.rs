use super::*;
use bohca_core::{emulation::Platform, t};

pub(super) enum Output {
    Metadata(MetadataResult),
    MetadataBatch(Vec<MetadataResult>),
    Completion(Vec<CompletionTime>),
}
/// A successful lookup yielded no suitable data. Retrying immediately cannot help.
#[derive(Debug)]
pub(super) struct MissingMetadata(pub String);
impl std::fmt::Display for MissingMetadata {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}
impl std::error::Error for MissingMetadata {}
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
    pub fn with_health(mut self, health: &HashMap<String, ConnectionHealth>) -> Self {
        let rejected = |id| {
            health.get(id).is_some_and(|status| {
                matches!(
                    status.status,
                    ConnectionStatus::NeedsLogin | ConnectionStatus::Unavailable
                )
            })
        };
        if rejected("steamgriddb") {
            self.sgdb_key = None;
        }
        if rejected("igdb") {
            self.igdb_client = None;
            self.igdb_token = None;
        }
        self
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
    let mut short = cleaned.clone();
    let suffixes = [
        "game of the year edition",
        "game of the year",
        "definitive edition",
        "deluxe edition",
        "ultimate edition",
        "enhanced edition",
        "special edition",
        "anniversary edition",
        "director's cut",
        "directors cut",
        "gold edition",
        "standard edition",
        "complete edition",
        "digital deluxe",
        "goty edition",
        "deluxe",
        "goty",
    ];
    // There may be more than one: "GOTY Deluxe".
    while let Some(end) = suffixes.iter().find_map(|suffix| {
        let lower = short.to_ascii_lowercase();
        let rest = lower.strip_suffix(suffix)?;
        rest.is_empty().then_some(0).or_else(|| {
            let whole_word = rest.ends_with(|c: char| !c.is_alphanumeric());
            whole_word.then_some(rest.len())
        })
    }) {
        short.truncate(end);
        let kept = short.trim_end().trim_end_matches(['-', ':', '–', '—']);
        short.truncate(kept.trim_end().len());
    }
    let result = short.trim();
    if result.is_empty() {
        cleaned
    } else {
        result.to_string()
    }
}

/// What to ask a provider for: the name, and the name without its edition, which many leave out.
fn search_titles(title: &str) -> Vec<String> {
    let mut titles = vec![clean_search_title(title)];
    let short = strip_edition(title);
    if short != titles[0] {
        titles.push(short);
    }
    titles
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
    let identity_words = |list: &[String]| -> HashSet<String> {
        list.iter()
            .filter(|word| {
                word.chars().any(|c| c.is_ascii_digit())
                    || matches!(word.as_str(), "remastered" | "remake" | "collection" | "vr")
            })
            .cloned()
            .collect()
    };
    let identity = identity_words(&words(&title.replace(['(', ')', '[', ']', '{', '}'], " ")));
    let mut scored: Vec<_> = rows
        .iter()
        .filter_map(|r| {
            let r_words = words(&r.title);
            if identity_words(&words(
                &r.title.replace(['(', ')', '[', ']', '{', '}'], " "),
            )) != identity
            {
                return None;
            }
            let b: HashSet<_> = r_words.iter().cloned().collect();
            // The same name comes before the game without its edition, that before another edition
            // of it, and all of them before a name that is only similar.
            let (rank, score) = if r_words == title_words {
                (3, 1.0)
            } else if r_words == stripped_words {
                (2, 1.0)
            } else if words(&strip_edition(&r.title)) == stripped_words {
                (1, 1.0)
            } else {
                let common = a.intersection(&b).count() as f32;
                let dice = (2.0 * common) / (a.len() + b.len()).max(1) as f32;

                let common_strip = a_stripped.intersection(&b).count() as f32;
                let dice_strip = (2.0 * common_strip) / (a_stripped.len() + b.len()).max(1) as f32;

                (0, dice.max(dice_strip))
            };
            (score >= 0.85).then_some((r.id, rank, score))
        })
        .collect();
    scored.sort_by(|a, b| {
        (b.1.cmp(&a.1))
            .then_with(|| b.2.total_cmp(&a.2))
            .then_with(|| a.0.cmp(&b.0))
    });
    let &(id, rank, score) = scored.first()?;
    if scored
        .iter()
        .skip(1)
        .any(|&(other, other_rank, other_score)| {
            other != id && other_rank == rank && score - other_score < 0.035
        })
    {
        return None;
    }
    Some(id)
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
fn information_complete(description: bool, fields: &HashSet<String>) -> bool {
    description
        && ["genres", "developers", "publishers", "release_date"]
            .iter()
            .all(|key| fields.contains(*key))
}
fn collect_information(
    mut data: MetadataResult,
    description: &mut bool,
    fields: &mut HashSet<String>,
    results: &mut Vec<MetadataResult>,
) {
    data.title = None;
    data.artwork = None;
    if *description {
        data.description = None;
    } else {
        data.description = data.description.filter(|text| !text.trim().is_empty());
        *description = data.description.is_some();
    }
    data.fields
        .retain(|key, value| !value.trim().is_empty() && fields.insert(key.clone()));
    if data.description.is_some() || !data.fields.is_empty() {
        results.push(data);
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
        t!("worker.metadata_request_is_too_large")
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

pub(super) async fn search_igdb(
    client: &Providers,
    id: &str,
    token: &str,
    title: &str,
    console: Option<Platform>,
) -> Result<Vec<ProviderMatch>> {
    match console {
        Some(console) => client.search_igdb_for(id, token, title, console).await,
        None => client.search_igdb(id, token, title).await,
    }
}
pub(super) async fn search_sgdb(
    client: &Providers,
    key: &str,
    title: &str,
    console: Option<Platform>,
) -> Result<Vec<ProviderMatch>> {
    match console {
        Some(console) => client.search_sgdb_for(key, title, console).await,
        None => client.search_sgdb(key, title).await,
    }
}

pub(super) async fn process(
    client: &Providers,
    job: &Job,
    game: &Game,
    inputs: Inputs,
    root: &Path,
) -> Result<Output> {
    if job.provider == "hltb" {
        let mut found = None;
        for title in search_titles(&game.title) {
            let rows = client.search_hltb(&title).await?;
            let ids: Vec<_> = rows
                .iter()
                .filter(|r| !r.times.is_empty())
                .map(|r| ProviderMatch {
                    id: r.id,
                    title: r.title.clone(),
                })
                .collect();
            if let Some(id) = best_match(&game.title, &ids) {
                found = Some((id, rows));
                break;
            }
        }
        let (id, rows) = found.ok_or_else(|| {
            MissingMetadata(t!("worker.no_suitable_howlongtobeat_match_select").into())
        })?;
        let times = rows
            .into_iter()
            .find(|r| r.id == id)
            .context(t!("worker.hltb_result_changed"))?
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
    // A store only knows the game of this name for the computer.
    let console = game.only_console();
    let mut errors = Vec::new();
    let mut igdb_id = inputs.igdb_id;
    let mut sgdb_id = inputs.sgdb_id;
    if job.provider == "information" {
        let mut results = Vec::new();
        let mut fields: HashSet<String> = game
            .metadata
            .iter()
            .filter(|(_, value)| !value.trim().is_empty())
            .map(|(key, _)| key.clone())
            .collect();
        fields.extend(game.metadata_locked.iter().cloned());
        let mut description = !game.description.trim().is_empty()
            || game.metadata_locked.iter().any(|key| key == "description");
        if let (Some(id), Some(token)) = (&inputs.igdb_client, &inputs.igdb_token) {
            if igdb_id.is_none() {
                for title in search_titles(&game.title) {
                    match search_igdb(client, id, token, &title, console).await {
                        Ok(rows) => {
                            igdb_id = best_match(&game.title, &rows).map(|id| id.to_string())
                        }
                        Err(error) => {
                            errors.push(format!("IGDB: {error:#}"));
                            break;
                        }
                    }
                    if igdb_id.is_some() {
                        break;
                    }
                }
            }
            if let Some(game_id) = &igdb_id {
                match client.igdb_game(id, token, game_id).await {
                    Ok(data) => {
                        collect_information(data, &mut description, &mut fields, &mut results)
                    }
                    Err(error) => errors.push(format!("IGDB: {error:#}")),
                }
            }
        }
        if !information_complete(description, &fields)
            && let Some(app) = steam
        {
            match client.steam_information(app).await {
                Ok(data) => collect_information(data, &mut description, &mut fields, &mut results),
                Err(error) => errors.push(format!("Steam: {error:#}")),
            }
        }
        if !information_complete(description, &fields)
            && let Some(product) = gog
        {
            match client.gog_information(product).await {
                Ok(data) => collect_information(data, &mut description, &mut fields, &mut results),
                Err(error) => errors.push(format!("GOG: {error:#}")),
            }
        }
        if !information_complete(description, &fields) && steam.is_none() && console.is_none() {
            match client
                .search_steam_store(&clean_search_title(&game.title))
                .await
            {
                Ok(matches) => {
                    if let Some(id) = best_match(&game.title, &matches) {
                        match client.steam_information(&id.to_string()).await {
                            Ok(data) => collect_information(
                                data,
                                &mut description,
                                &mut fields,
                                &mut results,
                            ),
                            Err(error) => errors.push(format!("Steam: {error:#}")),
                        }
                    }
                }
                Err(error) => errors.push(t!(
                    "worker.steam_search",
                    error = format_args!("{:#}", error)
                )),
            }
        }
        if results.is_empty() {
            if errors.is_empty() {
                return Err(MissingMetadata(
                    t!("worker.no_matching_provider_supplied_new_game").into(),
                )
                .into());
            }
            anyhow::bail!(t!(
                "worker.game_information_could_not_be",
                details = errors.join(" · ")
            ));
        }
        return Ok(Output::MetadataBatch(results));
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
    if let Some(console) = console {
        let record = game.records.first();
        let file = (record.and_then(|record| record.installations.first()))
            .and_then(|file| file.file_stem())
            .map(|name| name.to_string_lossy())
            .unwrap_or_default();
        let title = record.map_or(game.title.as_str(), |record| record.title.as_str());
        match client
            .console_artwork(console, &file, title, job.asset_kind, root, &game.id)
            .await
        {
            Ok(Some(data)) => return Ok(Output::Metadata(data)),
            Ok(None) => {}
            Err(error) => errors.push(format!("libretro: {error:#}")),
        }
    }
    if let Some(key) = &inputs.sgdb_key {
        if sgdb_id.is_none() && steam.is_none() {
            for title in search_titles(&game.title) {
                match search_sgdb(client, key, &title, console).await {
                    Ok(rows) => sgdb_id = best_match(&game.title, &rows).map(|id| id.to_string()),
                    Err(error) => {
                        errors.push(format!("SteamGridDB: {error:#}"));
                        break;
                    }
                }
                if sgdb_id.is_some() {
                    break;
                }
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
                            Err(e) => errors
                                .push(t!("worker.steamgriddb_image", e = format_args!("{:#}", e))),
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
            for title in search_titles(&game.title) {
                match search_igdb(client, id, token, &title, console).await {
                    Ok(rows) => igdb_id = best_match(&game.title, &rows).map(|id| id.to_string()),
                    Err(error) => {
                        errors.push(format!("IGDB: {error:#}"));
                        break;
                    }
                }
                if igdb_id.is_some() {
                    break;
                }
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
    if job.asset_kind == ArtworkKind::Grid && console.is_none() {
        let search_title = clean_search_title(&game.title);
        match client.search_steam_store(&search_title).await {
            Ok(matches) => {
                if let Some(app_id) = best_match(&game.title, &matches) {
                    match client
                        .steam_artwork(&app_id.to_string(), root, &game.id, ArtworkKind::Grid)
                        .await
                    {
                        Ok(data) => return Ok(Output::Metadata(data)),
                        Err(error) => errors.push(t!(
                            "worker.steam_image",
                            error = format_args!("{:#}", error)
                        )),
                    }
                }
            }
            Err(error) => errors.push(t!(
                "worker.steam_search",
                error = format_args!("{:#}", error)
            )),
        }
    }
    if errors.is_empty() {
        return Err(MissingMetadata(t!(
            "worker.no_found_across_available_sources",
            key = job.asset_kind.label()
        ))
        .into());
    }
    anyhow::bail!(t!(
        "worker.no_found_across_available_sources_2",
        key = job.asset_kind.label(),
        details = errors.join(" · ")
    ))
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
    #[test]
    fn automatic_matches_preserve_sequels_remakes_and_ambiguous_choices() {
        let only = |name: &str| {
            vec![ProviderMatch {
                id: 1,
                title: name.into(),
            }]
        };
        assert_eq!(best_match("Portal", &only("Portal 2")), None);
        assert_eq!(best_match("Portal 2", &only("Portal")), None);
        assert_eq!(
            best_match("Tomb Raider Remastered", &only("Tomb Raider")),
            None
        );
        assert_eq!(
            best_match("Tomb Raider (Remastered)", &only("Tomb Raider")),
            None
        );
        assert_eq!(best_match("Halo Collection", &only("Halo")), None);
        assert_eq!(
            best_match("DOOM Eternal - Deluxe Edition", &only("DOOM Eternal")),
            Some(1)
        );
        let oblivion = "The Elder Scrolls IV: Oblivion";
        for edition in ["GOTY Deluxe", "- Game of the Year Edition", "GOTY Edition"] {
            let title = format!("{oblivion} {edition}");
            assert_eq!(strip_edition(&title), oblivion);
            assert_eq!(best_match(&title, &only(oblivion)), Some(1), "{title}");
        }
        let both = [
            ProviderMatch {
                id: 1,
                title: oblivion.into(),
            },
            ProviderMatch {
                id: 2,
                title: format!("{oblivion} - Game of the Year Edition"),
            },
        ];
        assert_eq!(
            best_match(&format!("{oblivion} GOTY Deluxe"), &both),
            Some(1)
        );
        assert_eq!(
            best_match(&format!("{oblivion}: Game of the Year Edition"), &both),
            Some(2)
        );
        assert_eq!(best_match(oblivion, &both), Some(1));
        assert_eq!(strip_edition("Deluxe"), "Deluxe");
        assert_eq!(strip_edition("Megagoty"), "Megagoty");
        assert_eq!(search_titles("Portal 2"), ["Portal 2"]);
        assert_eq!(
            best_match("Grand Theft Auto IV", &only("Grand Theft Auto 4")),
            Some(1)
        );
        assert_eq!(
            best_match(
                "Portal",
                &[
                    ProviderMatch {
                        id: 1,
                        title: "Portal".into()
                    },
                    ProviderMatch {
                        id: 2,
                        title: "Portal".into()
                    },
                ]
            ),
            None
        );
    }
    #[test]
    fn fallback_information_fills_only_missing_fields_with_real_source_provenance() {
        let mut description = true;
        let mut fields = HashSet::from(["genres".into(), "rating".into()]);
        let mut results = Vec::new();
        collect_information(
            MetadataResult {
                provider: "steam".into(),
                description: Some("A replacement for the user's description".into()),
                fields: std::collections::BTreeMap::from([
                    ("genres".into(), "Replacement genre".into()),
                    ("rating".into(), "Replacement locked score".into()),
                    ("publishers".into(), "Publisher from Steam".into()),
                    ("developers".into(), "   ".into()),
                ]),
                ..Default::default()
            },
            &mut description,
            &mut fields,
            &mut results,
        );
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].provider, "steam");
        assert_eq!(results[0].description, None);
        assert_eq!(results[0].fields.len(), 1);
        assert_eq!(results[0].fields["publishers"], "Publisher from Steam");
    }
}
