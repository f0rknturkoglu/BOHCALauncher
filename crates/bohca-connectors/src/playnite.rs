//! Read-only Playnite library import.
//!
//! Playnite stores each game as a plain JSON document (one object per game,
//! sometimes wrapped in an array or a `{ "Games": [...] }` object) alongside
//! lookup tables such as `genres.json`, `companies.json`, `tags.json` and
//! `sources.json`. BOHCA reads those files without ever modifying Playnite's
//! own data and never imports credentials, cookies or authentication state.
//!
//! Known limitation: very new Playnite builds may keep metadata in an internal
//! database instead of JSON files. When the selected input does not contain
//! readable game JSON documents, BOHCA reports that clearly instead of importing
//! placeholder data. Exporting the Playnite library to a JSON folder and
//! selecting that folder is the supported path.
use anyhow::{Context, Result, ensure};
use bohca_core::Source;
use bohca_core::edits::{LONGEST_NOTES, Status};
use bohca_core::t;
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

/// Published Playnite Steam library plugin id. Used only as a fallback when the
/// library's `sources.json` is unavailable; all other sources are resolved from
/// names, never guessed from a plugin GUID.
const PLAYNOTE_STEAM_PLUGIN: &str = "cb91dfc9-b977-43bf-8e70-55f46e410fab";
const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_GAMES: usize = 100_000;
const MAX_FILES: usize = 200_000;
const LOOKUP_FILES: [&str; 9] = [
    "genres",
    "companies",
    "tags",
    "platforms",
    "categories",
    "sources",
    "series",
    "ageratings",
    "completionstatuses",
];

pub use bohca_core::playnite::{PlayniteGame, PlayniteLibrary};

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawGame {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    plugin_id: Option<String>,
    #[serde(default)]
    game_id: Option<String>,
    #[serde(default)]
    source_id: Option<String>,
    #[serde(default)]
    install_directory: Option<String>,
    #[serde(default)]
    is_installed: bool,
    #[serde(default)]
    playtime: Option<u64>,
    #[serde(default)]
    last_activity: Option<String>,
    #[serde(default)]
    favorite: bool,
    #[serde(default)]
    hidden: bool,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    completion_status_id: Option<String>,
    #[serde(default)]
    release_date: Option<RawReleaseDate>,
    #[serde(default)]
    developer_ids: Vec<String>,
    #[serde(default)]
    publisher_ids: Vec<String>,
    #[serde(default)]
    genre_ids: Vec<String>,
    #[serde(default)]
    tag_ids: Vec<String>,
    #[serde(default)]
    category_ids: Vec<String>,
    #[serde(default)]
    cover_image: Option<String>,
    #[serde(default)]
    background_image: Option<String>,
    #[serde(default)]
    icon: Option<String>,
    #[serde(default)]
    game_actions: Vec<RawAction>,
}
#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawReleaseDate {
    #[serde(default)]
    year: Option<i32>,
    #[serde(default)]
    month: Option<u32>,
    #[serde(default)]
    day: Option<u32>,
}
#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawAction {
    #[serde(default)]
    r#type: String,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    working_dir: Option<String>,
    #[serde(default)]
    arguments: Option<String>,
    #[serde(default)]
    is_play_action: bool,
}
#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawEntry {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
}

fn timestamp(value: &str) -> Option<i64> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    OffsetDateTime::parse(value, &Rfc3339)
        .or_else(|_| OffsetDateTime::parse(&format!("{value}Z"), &Rfc3339))
        .ok()
        .map(|t| t.unix_timestamp())
}
fn existing(path: Option<&str>, base: Option<&Path>) -> Option<PathBuf> {
    let raw = path?.trim();
    if raw.is_empty() {
        return None;
    }
    let candidate = PathBuf::from(raw);
    let candidate = if candidate.is_absolute() {
        candidate
    } else {
        base?.join(candidate)
    };
    // Only reference real local files; URLs and Playnite database ids are skipped.
    candidate.is_file().then_some(candidate)
}
fn map_source(name: &str) -> Option<Source> {
    let name = name.to_ascii_lowercase();
    if name.contains("steam") {
        Some(Source::Steam)
    } else if name.contains("epic") {
        Some(Source::Epic)
    } else if name.contains("gog") {
        Some(Source::Gog)
    } else if name.contains("amazon") {
        Some(Source::Amazon)
    } else if name.contains("xbox") || name.contains("microsoft") {
        Some(Source::Xbox)
    } else if name.contains("ubisoft") || name.contains("uplay") {
        Some(Source::Ubisoft)
    } else if name.contains("battle.net") || name.contains("battlenet") || name.contains("blizzard")
    {
        Some(Source::BattleNet)
    } else if name.contains("itch") {
        Some(Source::Itch)
    } else if name.contains("ea") || name.contains("origin") {
        Some(Source::Ea)
    } else if name.contains("rockstar") {
        Some(Source::Rockstar)
    } else {
        None
    }
}
fn load_lookups(root: &Path) -> BTreeMap<String, String> {
    let mut lookups = BTreeMap::new();
    for name in LOOKUP_FILES {
        let Ok(text) = std::fs::read_to_string(root.join(format!("{name}.json"))) else {
            continue;
        };
        let Ok(entries) = serde_json::from_str::<Vec<RawEntry>>(&text) else {
            continue;
        };
        for entry in entries {
            if !entry.id.is_empty() {
                lookups.insert(entry.id, entry.name);
            }
        }
    }
    lookups
}
fn names(ids: &[String], lookups: &BTreeMap<String, String>) -> Vec<String> {
    let mut values: Vec<String> = ids
        .iter()
        .filter_map(|id| lookups.get(id).cloned())
        .filter(|v| !v.trim().is_empty())
        .collect();
    values.sort();
    values.dedup();
    values
}
/// Playnite's own statuses. "Played" and "Not Played" say no more than the playtime does.
fn map_status(name: &str) -> Option<Status> {
    match name.trim().to_lowercase().as_str() {
        "playing" => Some(Status::Playing),
        "plan to play" | "on hold" => Some(Status::Backlog),
        "beaten" | "completed" => Some(Status::Completed),
        "abandoned" => Some(Status::Dropped),
        _ => None,
    }
}
fn release(value: &Option<RawReleaseDate>) -> Option<String> {
    let date = value.as_ref()?;
    let year = date.year?;
    let month = date.month.unwrap_or(1).clamp(1, 12);
    let day = date.day.unwrap_or(1).clamp(1, 31);
    Some(format!("{year:04}-{month:02}-{day:02}"))
}
fn game_from(
    value: RawGame,
    base: &Path,
    lookups: &BTreeMap<String, String>,
) -> Option<PlayniteGame> {
    let name = value.name.trim().to_owned();
    let playnite_id = value.id.trim().to_owned();
    if name.is_empty() || playnite_id.is_empty() || name.len() > 2048 {
        return None;
    }
    let install_directory = value
        .install_directory
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|v| v.is_absolute());
    let (executable, working_dir, arguments) = value
        .game_actions
        .iter()
        .find(|action| action.is_play_action && action.r#type.eq_ignore_ascii_case("File"))
        .map_or((None, None, vec![]), |action| {
            let executable = action
                .path
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .map(|path| {
                    if path.is_absolute() {
                        path
                    } else if let Some(base) = install_directory.as_deref() {
                        base.join(path)
                    } else {
                        path
                    }
                });
            let working_dir = action
                .working_dir
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .map(|path| {
                    if path.is_absolute() {
                        path
                    } else if let Some(base) = install_directory.as_deref() {
                        base.join(path)
                    } else {
                        path
                    }
                });
            let arguments = action
                .arguments
                .as_deref()
                .into_iter()
                .flat_map(str::split_whitespace)
                .map(str::to_owned)
                .collect();
            (executable, working_dir, arguments)
        });
    let source_name = value
        .source_id
        .as_deref()
        .and_then(|id| lookups.get(id).cloned());
    let source = source_name.as_deref().and_then(map_source).or_else(|| {
        value
            .plugin_id
            .as_deref()
            .is_some_and(|id| id.eq_ignore_ascii_case(PLAYNOTE_STEAM_PLUGIN))
            .then_some(Source::Steam)
    });
    Some(PlayniteGame {
        playnite_id,
        name,
        plugin_id: value.plugin_id,
        game_id: value.game_id,
        source_name,
        source,
        install_directory,
        is_installed: value.is_installed,
        playtime_seconds: value.playtime.map(|v| v.min(100_000 * 3600) as i64),
        last_activity: value.last_activity.as_deref().and_then(timestamp),
        favorite: value.favorite,
        hidden: value.hidden,
        description: value
            .description
            .filter(|v| !v.trim().is_empty() && v.len() <= 65536),
        status: value
            .completion_status_id
            .and_then(|id| lookups.get(&id))
            .and_then(|name| map_status(name)),
        notes: value
            .notes
            .map(|notes| notes.trim().to_owned())
            .filter(|notes| !notes.is_empty() && notes.len() <= LONGEST_NOTES),
        release_date: release(&value.release_date),
        developers: names(&value.developer_ids, lookups),
        publishers: names(&value.publisher_ids, lookups),
        genres: names(&value.genre_ids, lookups),
        tags: names(&value.tag_ids, lookups),
        categories: names(&value.category_ids, lookups),
        cover: existing(value.cover_image.as_deref(), Some(base)),
        background: existing(value.background_image.as_deref(), Some(base)),
        icon: existing(value.icon.as_deref(), Some(base)),
        executable,
        working_dir,
        arguments,
    })
}
fn push_games(
    value: Value,
    base: &Path,
    lookups: &BTreeMap<String, String>,
    library: &mut PlayniteLibrary,
) {
    let objects: Vec<Value> = match value {
        Value::Array(rows) => rows,
        Value::Object(mut map) => match map.remove("Games") {
            Some(Value::Array(rows)) => rows,
            _ => vec![Value::Object(map)],
        },
        _ => return,
    };
    for object in objects {
        let Ok(raw) = serde_json::from_value::<RawGame>(object) else {
            continue;
        };
        if let Some(game) = game_from(raw, base, lookups) {
            if library.games.len() >= MAX_GAMES {
                library
                    .warnings
                    .push(t!("connectors.playnite_import_stopped_at_the_100").into());
                return;
            }
            library.games.push(game);
        }
    }
}
fn read_value(path: &Path) -> Result<Option<Value>> {
    let metadata = std::fs::metadata(path)?;
    ensure!(
        metadata.len() <= MAX_FILE_BYTES,
        t!(
            "connectors.exceeds_the_8_mib_playnite_file",
            path = path.display()
        )
    );
    let text = std::fs::read_to_string(path)
        .with_context(|| t!("connectors.read_playnite_file", path = path.display()))?;
    Ok(serde_json::from_str(&text).ok())
}
fn walk(
    root: &Path,
    lookups: &BTreeMap<String, String>,
    library: &mut PlayniteLibrary,
    visited: &mut usize,
    cancel: &AtomicBool,
) -> Result<()> {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        ensure!(
            !cancel.load(Ordering::Relaxed),
            t!("connectors.playnite_import_cancelled_your_library")
        );
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries {
            *visited += 1;
            ensure!(
                *visited <= MAX_FILES,
                t!("connectors.playnite_folder_has_too_many_files")
            );
            let path = entry?.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path
                .extension()
                .is_none_or(|e| !e.eq_ignore_ascii_case("json"))
                || LOOKUP_FILES.iter().any(|name| {
                    path.file_name().is_some_and(|f| {
                        f.to_string_lossy()
                            .eq_ignore_ascii_case(&format!("{name}.json"))
                    })
                })
            {
                continue;
            }
            match read_value(&path) {
                Ok(Some(value)) => {
                    push_games(value, path.parent().unwrap_or(root), lookups, library)
                }
                Ok(None) => {}
                Err(error) => library
                    .warnings
                    .push(format!("{}: {error:#}", path.display())),
            }
        }
    }
    Ok(())
}

/// Read a Playnite game JSON file, a wrapper export or a library folder.
pub fn read(path: &Path, cancel: &AtomicBool) -> Result<PlayniteLibrary> {
    ensure!(
        path.exists(),
        t!("connectors.choose_an_existing_playnite_file_or")
    );
    let mut library = PlayniteLibrary::default();
    if path.is_file() {
        let base = path.parent().unwrap_or(path);
        let lookups = load_lookups(base);
        let value =
            read_value(path)?.context(t!("connectors.playnite_json_file_is_not_readable"))?;
        push_games(value, base, &lookups, &mut library);
    } else {
        let lookups = load_lookups(path);
        let nested = path.join("library");
        let mut visited = 0;
        walk(path, &lookups, &mut library, &mut visited, cancel)?;
        if nested.is_dir() {
            walk(&nested, &lookups, &mut library, &mut visited, cancel)?;
        }
    }
    library.games.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then(a.playnite_id.cmp(&b.playnite_id))
    });
    library
        .games
        .dedup_by(|a, b| a.playnite_id == b.playnite_id);
    if library.games.is_empty() {
        library
            .warnings
            .push(t!("connectors.no_readable_playnite_game_json").into());
    }
    Ok(library)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn write(path: &Path, value: Value) -> Result<()> {
        std::fs::write(path, serde_json::to_vec(&value)?)?;
        Ok(())
    }
    #[test]
    fn reads_array_wrapper_and_single_game_documents() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let game = serde_json::json!({
            "Id": "11111111-1111-1111-1111-111111111111",
            "Name": "Fixture Game",
            "PluginId": PLAYNOTE_STEAM_PLUGIN,
            "GameId": "620",
            "Playtime": 3600,
            "LastActivity": "2024-05-06T07:08:09.1234567Z",
            "Favorite": true,
            "GameActions": [{"Type":"File","Path":"C:/Games/portal2.exe","IsPlayAction":true}]
        });
        let array = dir.path().join("array.json");
        write(&array, serde_json::json!([game.clone()]))?;
        let library = read(&array, &AtomicBool::new(false))?;
        assert_eq!(library.games.len(), 1);
        assert_eq!(library.games[0].name, "Fixture Game");
        assert_eq!(library.games[0].source, Some(Source::Steam));
        assert_eq!(library.games[0].playtime_seconds, Some(3600));
        assert!(library.games[0].last_activity.is_some());
        assert!(library.games[0].favorite);
        let wrapper = dir.path().join("wrapper.json");
        write(&wrapper, serde_json::json!({"Games": [game]}))?;
        assert_eq!(read(&wrapper, &AtomicBool::new(false))?.games.len(), 1);
        Ok(())
    }
    #[test]
    fn folder_resolves_lookup_names_sources_and_skips_non_game_json() -> Result<()> {
        let dir = tempfile::tempdir()?;
        write(
            &dir.path().join("genres.json"),
            serde_json::json!([{"Id":"g1","Name":"Action"},{"Id":"g2","Name":"RPG"}]),
        )?;
        write(
            &dir.path().join("sources.json"),
            serde_json::json!([{"Id":"s1","Name":"GOG"}]),
        )?;
        write(
            &dir.path().join("tags.json"),
            serde_json::json!([{"Id":"t1","Name":"Roguelike"}]),
        )?;
        write(
            &dir.path().join("completionstatuses.json"),
            serde_json::json!([{"Id":"c1","Name":"Plan to Play"}]),
        )?;
        let games = dir.path().join("games");
        std::fs::create_dir(&games)?;
        write(
            &games.join("one.json"),
            serde_json::json!({"Id":"id-1","Name":"Folder Game","SourceId":"s1","GenreIds":["g1","g2"],"TagIds":["t1"],"CompletionStatusId":"c1","Notes":" Ask Ada "}),
        )?;
        // A non-game JSON file is ignored without aborting the import.
        write(
            &games.join("config.json"),
            serde_json::json!({"Setting":true}),
        )?;
        let library = read(dir.path(), &AtomicBool::new(false))?;
        assert_eq!(library.games.len(), 1);
        let game = &library.games[0];
        assert_eq!(game.source, Some(Source::Gog));
        assert_eq!(game.source_name.as_deref(), Some("GOG"));
        assert_eq!(game.genres, ["Action", "RPG"]);
        assert_eq!(game.tags, ["Roguelike"]);
        assert_eq!(game.status, Some(Status::Backlog));
        assert_eq!(game.notes.as_deref(), Some("Ask Ada"));
        Ok(())
    }
    #[test]
    fn rejects_oversized_and_missing_inputs_and_honours_cancellation() -> Result<()> {
        let dir = tempfile::tempdir()?;
        assert!(read(&dir.path().join("missing.json"), &AtomicBool::new(false)).is_err());
        let big = dir.path().join("big.json");
        std::fs::write(&big, vec![b' '; (MAX_FILE_BYTES + 1) as usize])?;
        assert!(read(&big, &AtomicBool::new(false)).is_err());
        let empty = dir.path().join("empty");
        std::fs::create_dir(&empty)?;
        let library = read(&empty, &AtomicBool::new(false))?;
        assert!(library.games.is_empty());
        assert!(!library.warnings.is_empty());
        assert!(read(&empty, &AtomicBool::new(true)).is_err());
        Ok(())
    }
}
