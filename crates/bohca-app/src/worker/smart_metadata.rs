use super::matching::{Found, Wanted};
use super::*;
use bohca_core::{emulation::Platform, t};
use bohca_metadata::NotFound;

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
/// What the providers of one lookup answered.
#[derive(Default)]
struct Errors {
    messages: Vec<String>,
    /// One of them may answer differently in a while.
    may_pass: bool,
}
impl Errors {
    fn push(&mut self, message: String, error: &anyhow::Error) {
        self.messages.push(message);
        self.may_pass |= !error.is::<NotFound>();
    }
    fn ending(self, nothing: String, failed: impl Fn(&str) -> String) -> anyhow::Error {
        let message = if self.messages.is_empty() {
            nothing
        } else {
            failed(&self.messages.join(" · "))
        };
        if self.may_pass {
            anyhow::anyhow!(message)
        } else {
            MissingMetadata(message).into()
        }
    }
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
        // Asked for by itself, a soundtrack is looked up like a game.
        let only_basics = games.len() > 1 && g.is_extra();
        for stage in if only_basics { 0..2 } else { 0..6 } {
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

fn pick(wanted: &Wanted, rows: Vec<ProviderMatch>) -> Option<u64> {
    let rows: Vec<Found> = rows.into_iter().map(Found::from).collect();
    wanted.pick(&rows)
}

/// The number at Steam of a game from another store.
async fn by_name_at_steam(client: &Providers, wanted: &Wanted) -> Result<Option<String>> {
    for title in wanted.searches() {
        let rows = client.search_steam_store(&title).await?;
        if let Some(id) = pick(wanted, rows) {
            return Ok(Some(id.to_string()));
        }
    }
    Ok(None)
}

/// The icon of the program that starts the game, if BOHCA knows it.
async fn icon_of_program(game: &Game, root: &Path) -> Option<MetadataResult> {
    let mut profiles: Vec<_> = game.profiles.iter().collect();
    profiles.sort_by_key(|profile| !profile.preferred);
    let program = profiles.iter().find_map(|profile| match &profile.target {
        LaunchTarget::Executable { path, .. } => Some(path.clone()),
        _ => None,
    })?;
    let (root, id) = (root.to_owned(), game.id.clone());
    let stored = tokio::task::spawn_blocking(move || {
        let icon = platform::captures::program_icon(&program)?;
        let (path, thumbnail) = bohca_metadata::store_pixels(
            icon.width,
            icon.height,
            icon.bgra,
            &root,
            &id,
            ArtworkKind::Icon,
        )?;
        anyhow::Ok((path, thumbnail, String::new()))
    })
    .await;
    match stored {
        Ok(Ok(artwork)) => Some(MetadataResult {
            artwork: Some(artwork),
            ..empty("program")
        }),
        Ok(Err(error)) => {
            tracing::debug!("No icon in the program of a game: {error:#}");
            None
        }
        Err(_) => None,
    }
}

pub(super) async fn process(
    client: &Providers,
    job: &Job,
    game: &Game,
    inputs: Inputs,
    root: &Path,
) -> Result<Output> {
    let wanted = Wanted::new(game);
    if job.provider == "hltb" {
        let mut found = None;
        for title in wanted.searches() {
            let mut rows = client.search_hltb(&title).await?;
            rows.retain(|row| !row.times.is_empty());
            let games: Vec<Found> = rows.iter().map(Found::from).collect();
            if let Some(id) = wanted.pick(&games) {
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
    let mut errors = Errors::default();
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
                for title in wanted.searches() {
                    match search_igdb(client, id, token, &title, console).await {
                        Ok(rows) => igdb_id = pick(&wanted, rows).map(|id| id.to_string()),
                        Err(error) => {
                            errors.push(format!("IGDB: {error:#}"), &error);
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
                    Err(error) => errors.push(format!("IGDB: {error:#}"), &error),
                }
            }
        }
        if !information_complete(description, &fields)
            && let Some(app) = steam
        {
            match client.steam_information(app).await {
                Ok(data) => collect_information(data, &mut description, &mut fields, &mut results),
                Err(error) => errors.push(format!("Steam: {error:#}"), &error),
            }
        }
        if !information_complete(description, &fields)
            && let Some(product) = gog
        {
            match client.gog_information(product).await {
                Ok(data) => collect_information(data, &mut description, &mut fields, &mut results),
                Err(error) => errors.push(format!("GOG: {error:#}"), &error),
            }
        }
        if !information_complete(description, &fields) && steam.is_none() && console.is_none() {
            match by_name_at_steam(client, &wanted).await {
                Ok(Some(id)) => match client.steam_information_by_name(&id).await {
                    Ok(data) => {
                        collect_information(data, &mut description, &mut fields, &mut results)
                    }
                    Err(error) => errors.push(format!("Steam: {error:#}"), &error),
                },
                Ok(None) => {}
                Err(error) => errors.push(
                    t!("worker.steam_search", error = format_args!("{:#}", error)),
                    &error,
                ),
            }
        }
        if results.is_empty() {
            return Err(errors.ending(
                t!("worker.no_matching_provider_supplied_new_game").into(),
                |details| t!("worker.game_information_could_not_be", details = details),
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
            Err(error) => errors.push(format!("libretro: {error:#}"), &error),
        }
    }
    if let Some(key) = &inputs.sgdb_key {
        if sgdb_id.is_none() && steam.is_none() {
            for title in wanted.searches() {
                match search_sgdb(client, key, &title, console).await {
                    Ok(rows) => sgdb_id = pick(&wanted, rows).map(|id| id.to_string()),
                    Err(error) => {
                        errors.push(format!("SteamGridDB: {error:#}"), &error);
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
                            Err(e) => errors.push(
                                t!("worker.steamgriddb_image", e = format_args!("{:#}", e)),
                                &e,
                            ),
                        }
                    }
                }
                Err(e) => errors.push(format!("SteamGridDB: {e:#}"), &e),
            }
        }
    }
    if let Some(app) = steam {
        match client
            .steam_artwork(app, root, &game.id, job.asset_kind)
            .await
        {
            Ok(data) => return Ok(Output::Metadata(data)),
            Err(e) => errors.push(format!("Steam: {e:#}"), &e),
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
            Err(e) => errors.push(format!("GOG: {e:#}"), &e),
        }
    }
    if job.asset_kind == ArtworkKind::Grid
        && let (Some(id), Some(token)) = (&inputs.igdb_client, &inputs.igdb_token)
    {
        if igdb_id.is_none() {
            for title in wanted.searches() {
                match search_igdb(client, id, token, &title, console).await {
                    Ok(rows) => igdb_id = pick(&wanted, rows).map(|id| id.to_string()),
                    Err(error) => {
                        errors.push(format!("IGDB: {error:#}"), &error);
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
                Err(e) => errors.push(format!("IGDB: {e:#}"), &e),
            }
        }
    }
    if job.asset_kind == ArtworkKind::Icon
        && let Some(data) = icon_of_program(game, root).await
    {
        return Ok(Output::Metadata(data));
    }
    if console.is_none() && (steam.is_none() || job.asset_kind == ArtworkKind::Grid) {
        match by_name_at_steam(client, &wanted).await {
            Ok(Some(id)) if steam != Some(id.as_str()) => {
                match client
                    .steam_artwork(&id, root, &game.id, job.asset_kind)
                    .await
                {
                    Ok(data) => return Ok(Output::Metadata(data)),
                    Err(error) => errors.push(
                        t!("worker.steam_image", error = format_args!("{:#}", error)),
                        &error,
                    ),
                }
            }
            Ok(_) => {}
            Err(error) => errors.push(
                t!("worker.steam_search", error = format_args!("{:#}", error)),
                &error,
            ),
        }
    }
    // Its cover stands in for a missing icon.
    if job.asset_kind == ArtworkKind::Icon && game.thumbnail.is_some() && !errors.may_pass {
        return Ok(Output::Metadata(empty("automatic")));
    }
    let key = job.asset_kind.label();
    Err(errors.ending(
        t!("worker.no_found_across_available_sources", key = key),
        |details| {
            t!(
                "worker.no_found_across_available_sources_2",
                key = key,
                details = details
            )
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Looks for pictures of the games in a copy of a library that have none, and saves them
    /// elsewhere. Nothing is written to the library.
    #[tokio::test]
    #[ignore = "asks the picture providers, with the keys saved on this PC"]
    async fn missing_pictures_are_found_for_a_copy_of_a_library() -> Result<()> {
        let db = Database::open(Path::new(&std::env::var("BOHCA_LIBRARY")?))?;
        let folder = tempfile::tempdir()?;
        let client = Providers::new()?;
        let library = db.library()?;
        for kind in [
            ArtworkKind::Icon,
            ArtworkKind::Grid,
            ArtworkKind::Hero,
            ArtworkKind::Logo,
        ] {
            let without: Vec<_> = (library.iter())
                .filter(|game| !game.is_extra() && !game.assets.iter().any(|a| a.kind == kind))
                .collect();
            let (mut found, mut asked) = (BTreeMap::<String, usize>::new(), 0);
            for game in without.iter().step_by((without.len() / 14).max(1)) {
                let job = Job {
                    id: 1,
                    game_id: game.id.clone(),
                    provider: "artwork".into(),
                    state: "running".into(),
                    attempts: 1,
                    error: None,
                    available_at: 0,
                    asset_kind: kind,
                    generation: 0,
                    selected_url: None,
                };
                let inputs = Inputs::read(&db, game)?;
                asked += 1;
                let from = match process(&client, &job, game, inputs, folder.path()).await {
                    Ok(Output::Metadata(data)) if data.artwork.is_some() => data.provider,
                    Ok(_) => "stands in".into(),
                    Err(error) => {
                        println!("  {}: {error:#}", game.title);
                        let lasting = error.is::<MissingMetadata>();
                        if lasting { "none" } else { "again" }.into()
                    }
                };
                *found.entry(from).or_default() += 1;
            }
            println!(
                "{kind:?}: {} without, {asked} asked: {found:?}",
                without.len()
            );
        }
        Ok(())
    }

    #[test]
    fn only_what_may_change_soon_is_asked_again() {
        let ending =
            |errors: Errors| errors.ending("nothing".into(), |all| format!("tried: {all}"));
        assert!(ending(Errors::default()).is::<MissingMetadata>());
        let mut errors = Errors::default();
        errors.push("Offline".into(), &anyhow::anyhow!("request failed"));
        let error = ending(errors);
        assert!(!error.is::<MissingMetadata>());
        assert_eq!(error.to_string(), "tried: Offline");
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
