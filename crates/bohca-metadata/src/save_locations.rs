//! Save locations from the Ludusavi manifest, which is compiled from PCGamingWiki.
//!
//! The data is never shipped with BOHCA: PCGamingWiki restricts commercial reuse. It is
//! fetched from its public source to the user's PC and reduced there to a small index. The
//! request names no game, so it does not reveal what is in the library.
use crate::Told as _;
use crate::{Providers, bounded_response};
use anyhow::{Context, Result, bail, ensure};
use bohca_core::saves::{GameSaves, SaveRule, title_key};
use bohca_core::t;
use reqwest::header::{ETAG, IF_NONE_MATCH};
use saphyr_parser::{Event, Parser};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, BufWriter, Write},
    path::Path,
    time::Duration,
};

const SOURCE: &str =
    "https://raw.githubusercontent.com/mtkennerly/ludusavi-manifest/master/data/manifest.yaml";
const MAX_BYTES: usize = 96 * 1024 * 1024;
/// Raised when the index has to be built again after an update of BOHCA.
const FORMAT: u32 = 2;

/// First line of the index file; one [`GameSaves`] per line follows.
#[derive(Debug, Serialize, Deserialize)]
struct Header {
    format: u32,
    games: usize,
    etag: Option<String>,
}

impl Providers {
    /// Brings the index at `path` up to date.
    pub async fn update_save_locations(&self, path: &Path) -> Result<()> {
        let known = read_header(path).and_then(|header| header.etag);
        let mut request = self.client.get(SOURCE).timeout(Duration::from_secs(180));
        if let Some(etag) = &known {
            request = request.header(IF_NONE_MATCH, etag);
        }
        let response = request
            .send_told()
            .await
            .context(t!("metadata.fetch_save_locations"))?;
        let index = path.to_path_buf();
        if response.status() == reqwest::StatusCode::NOT_MODIFIED {
            // Only its age changes, which is what decides about the next look.
            return tokio::task::spawn_blocking(move || {
                std::fs::File::options()
                    .append(true)
                    .open(&index)?
                    .set_modified(std::time::SystemTime::now())
                    .context(t!("metadata.mark_save_locations_as_current"))
            })
            .await?;
        }
        ensure!(
            response.status().is_success(),
            t!(
                "metadata.save_locations_are_not_available",
                status = response.status()
            )
        );
        let etag = response
            .headers()
            .get(ETAG)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let bytes = bounded_response(response, MAX_BYTES).await?;
        tokio::task::spawn_blocking(move || {
            let text =
                std::str::from_utf8(&bytes).context(t!("metadata.save_locations_are_not_text"))?;
            let games = parse(text)?;
            // The real list has tens of thousands; far fewer means it was cut or replaced.
            ensure!(
                games.len() > 1_000,
                t!("metadata.save_locations_are_incomplete")
            );
            write_index(&index, &games, etag)
        })
        .await?
    }
}

/// Whether the index is missing, from another version of BOHCA, or older than `age`.
pub fn is_outdated(path: &Path, age: Duration) -> bool {
    let modified = std::fs::metadata(path).and_then(|m| m.modified());
    let old = modified.map_or(true, |time| time.elapsed().is_ok_and(|e| e > age));
    old || read_header(path).is_none()
}

fn read_header(path: &Path) -> Option<Header> {
    let mut line = String::new();
    BufReader::new(std::fs::File::open(path).ok()?)
        .read_line(&mut line)
        .ok()?;
    let header: Header = serde_json::from_str(&line).ok()?;
    (header.format == FORMAT).then_some(header)
}

/// Finds a game by its store ids first and by its exact title otherwise. `None` also when
/// there is no index yet.
pub fn find(path: &Path, steam: &[u64], gog: &[u64], titles: &[&str]) -> Result<Option<GameSaves>> {
    if read_header(path).is_none() {
        return Ok(None);
    }
    let titles: Vec<String> = titles.iter().map(|title| title_key(title)).collect();
    let mut by_title = None;
    for line in BufReader::new(std::fs::File::open(path)?).lines().skip(1) {
        let game: GameSaves =
            serde_json::from_str(&line?).context(t!("metadata.read_save_locations"))?;
        let shares = |a: &[u64], b: &[u64]| a.iter().any(|id| b.contains(id));
        if shares(&game.steam, steam) || shares(&game.gog, gog) {
            return Ok(Some(game));
        }
        // The same name with another store id is another game, such as a remake.
        let other = |known: &[u64], mine: &[u64]| !known.is_empty() && !mine.is_empty();
        if by_title.is_none()
            && !other(&game.steam, steam)
            && !other(&game.gog, gog)
            && game
                .titles
                .iter()
                .any(|t| !t.is_empty() && titles.contains(t))
        {
            by_title = Some(game);
        }
    }
    Ok(by_title)
}

fn write_index(path: &Path, games: &[GameSaves], etag: Option<String>) -> Result<()> {
    let folder = path
        .parent()
        .context(t!("metadata.save_locations_need_a_folder"))?;
    let file = tempfile::NamedTempFile::new_in(folder)?;
    let mut out = BufWriter::new(file);
    let header = Header {
        format: FORMAT,
        games: games.len(),
        etag,
    };
    serde_json::to_writer(&mut out, &header)?;
    for game in games {
        out.write_all(b"\n")?;
        serde_json::to_writer(&mut out, game)?;
    }
    let file = out.into_inner().map_err(|error| error.into_error())?;
    file.persist(path)
        .context(t!("metadata.store_save_locations"))?;
    Ok(())
}

/// The parts of a YAML document that matter here.
#[derive(Debug)]
enum Node {
    Text(String),
    List(Vec<Node>),
    Map(Vec<(String, Node)>),
}

impl Node {
    fn get(&self, key: &str) -> Option<&Node> {
        self.entries()
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }
    fn entries(&self) -> &[(String, Node)] {
        match self {
            Node::Map(entries) => entries,
            _ => &[],
        }
    }
    fn items(&self) -> &[Node] {
        match self {
            Node::List(items) => items,
            _ => &[],
        }
    }
    fn text(&self) -> Option<&str> {
        match self {
            Node::Text(text) => Some(text),
            _ => None,
        }
    }
    fn number(&self) -> Option<u64> {
        self.text()?.parse().ok()
    }
}

struct Reader<'a>(Parser<'a, saphyr_parser::StrInput<'a>>);

impl<'a> Reader<'a> {
    fn next(&mut self) -> Result<Event<'a>> {
        let (event, _) = self
            .0
            .next()
            .context(t!("metadata.save_locations_end_too_early"))??;
        Ok(event)
    }

    fn node(&mut self, first: Event<'a>, depth: usize) -> Result<Node> {
        ensure!(
            depth < 16,
            t!("metadata.save_locations_are_nested_too_deeply")
        );
        Ok(match first {
            Event::Scalar(text, ..) => Node::Text(text.into_owned()),
            Event::SequenceStart(..) => {
                let mut items = Vec::new();
                loop {
                    match self.next()? {
                        Event::SequenceEnd => break Node::List(items),
                        event => items.push(self.node(event, depth + 1)?),
                    }
                }
            }
            Event::MappingStart(..) => {
                let mut entries = Vec::new();
                while let Some(entry) = self.entry(depth)? {
                    entries.push(entry);
                }
                Node::Map(entries)
            }
            other => bail!(t!(
                "metadata.unexpected_content_in_save_locations",
                other = format_args!("{:?}", other)
            )),
        })
    }

    /// The next key and value of the current mapping, or `None` at its end.
    fn entry(&mut self, depth: usize) -> Result<Option<(String, Node)>> {
        let key = match self.next()? {
            Event::MappingEnd => return Ok(None),
            Event::Scalar(text, ..) => text.into_owned(),
            other => bail!(t!(
                "metadata.unexpected_key_in_save_locations",
                other = format_args!("{:?}", other)
            )),
        };
        let value = self.next()?;
        Ok(Some((key, self.node(value, depth + 1)?)))
    }
}

/// Reads the manifest one game at a time and keeps the games with saves on Windows.
fn parse(text: &str) -> Result<Vec<GameSaves>> {
    let mut reader = Reader(Parser::new_from_str(text));
    while !matches!(reader.next()?, Event::MappingStart(..)) {}
    let mut games = Vec::new();
    let mut positions = HashMap::new();
    let mut aliases = Vec::new();
    while let Some((title, entry)) = reader.entry(0)? {
        if let Some(target) = entry.get("alias").and_then(Node::text) {
            aliases.push((title, target.to_owned()));
            continue;
        }
        let game = game_saves(&title, &entry);
        if game.registry || !game.rules.is_empty() {
            positions.insert(title, games.len());
            games.push(game);
        }
    }
    for (title, mut target) in aliases.iter().cloned() {
        // An alias may name another alias.
        for _ in 0..4 {
            if let Some(&position) = positions.get(&target) {
                games[position].titles.push(title_key(&title));
                break;
            }
            match aliases.iter().find(|(name, _)| *name == target) {
                Some((_, next)) => target.clone_from(next),
                None => break,
            }
        }
    }
    Ok(games)
}

fn game_saves(title: &str, entry: &Node) -> GameSaves {
    let is_save = |file: &Node| {
        file.get("tags")
            .is_some_and(|tags| tags.items().iter().any(|tag| tag.text() == Some("save")))
    };
    let id = |store: &str| entry.get(store)?.get("id")?.number();
    let more = |kind: &str| -> Vec<u64> {
        let ids = entry.get("id").and_then(|ids| ids.get(kind));
        ids.map_or(&[][..], Node::items)
            .iter()
            .filter_map(Node::number)
            .collect()
    };
    let mut rules = Vec::new();
    for (path, file) in entry.get("files").map_or(&[][..], Node::entries) {
        if !is_save(file) {
            continue;
        }
        let conditions = file.get("when").map_or(&[][..], Node::items);
        let mut stores: Vec<Option<String>> = conditions
            .iter()
            .filter(|c| {
                let os = c.get("os").and_then(Node::text);
                os.is_none_or(|os| os == "windows")
            })
            .map(|c| c.get("store").and_then(Node::text).map(str::to_owned))
            .collect();
        if conditions.is_empty() || stores.contains(&None) {
            stores = vec![None];
        }
        stores.sort();
        stores.dedup();
        rules.extend(stores.into_iter().map(|store| SaveRule {
            path: path.clone(),
            store,
        }));
    }
    let registry = entry.get("registry").map_or(&[][..], Node::entries);
    let mut registry_keys = Vec::new();
    let mut any_registry_save = false;
    for (path, key) in registry {
        if !is_save(key) {
            continue;
        }
        let conditions = key.get("when").map_or(&[][..], Node::items);
        let windows_ok = conditions.is_empty()
            || conditions.iter().any(|c| {
                c.get("os")
                    .and_then(Node::text)
                    .is_none_or(|os| os == "windows")
            });
        if !windows_ok {
            continue;
        }
        any_registry_save = true;
        if let Some((full, _)) = bohca_core::saves::normalize_registry_key(path) {
            registry_keys.push(full);
        }
    }
    registry_keys.sort();
    registry_keys.dedup();
    GameSaves {
        titles: vec![title_key(title)],
        steam: id("steam").into_iter().chain(more("steamExtra")).collect(),
        gog: id("gog").into_iter().chain(more("gogExtra")).collect(),
        rules,
        registry: any_registry_save,
        registry_keys,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"---
"Quoted: Game™":
  files:
    "<winDocuments>/Quoted":
      tags:
        - config
        - save
    <base>/linux:
      tags:
        - save
      when:
        - os: linux
    <base>/settings.ini:
      tags:
        - config
    <root>/userdata/<storeUserId>/42/remote:
      tags:
        - save
      when:
        - os: windows
          store: steam
        - store: steam
  id:
    steamExtra:
      - 43
  installDir:
    Quoted: {}
  steam:
    id: 42
Old Name:
  alias: Middle Name
Middle Name:
  alias: "Quoted: Game™"
Registry Only:
  gog:
    id: 7
  registry:
    HKEY_CURRENT_USER/Software/Reg:
      tags:
        - save
Nothing Known:
  steam:
    id: 9
Remake:
  files:
    <base>/save:
      tags: [save]
  steam:
    id: 50
"#;

    #[test]
    fn only_windows_saves_are_kept() -> Result<()> {
        let games = parse(SAMPLE)?;
        assert_eq!(games.len(), 3);
        let game = &games[0];
        assert_eq!(game.titles, ["quotedgame", "oldname", "middlename"]);
        assert_eq!(game.steam, [42, 43]);
        let rules: Vec<_> = game
            .rules
            .iter()
            .map(|r| (r.path.as_str(), r.store.as_deref()))
            .collect();
        assert_eq!(
            rules,
            [
                ("<winDocuments>/Quoted", None),
                ("<root>/userdata/<storeUserId>/42/remote", Some("steam")),
            ]
        );
        assert!(games[1].registry && games[1].rules.is_empty());
        assert_eq!(
            games[1].registry_keys,
            vec!["HKEY_CURRENT_USER\\Software\\Reg".to_owned()]
        );
        Ok(())
    }

    #[test]
    fn games_are_found_by_id_before_title() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("saves.jsonl");
        assert!(find(&path, &[42], &[], &["Old Name"])?.is_none());
        assert!(is_outdated(&path, Duration::from_secs(60)));
        write_index(&path, &parse(SAMPLE)?, Some("tag".into()))?;
        assert!(!is_outdated(&path, Duration::from_secs(60)));

        let steam = |id, titles: &[&str]| -> Result<Option<Vec<u64>>> {
            Ok(find(&path, id, &[], titles)?.map(|game| game.steam))
        };
        assert_eq!(steam(&[43], &["Remake"])?, Some(vec![42, 43]));
        assert_eq!(steam(&[], &["OLD name!"])?, Some(vec![42, 43]));
        // Same title, but Steam says it is a different game.
        assert_eq!(steam(&[51], &["Remake"])?, None);
        assert_eq!(steam(&[], &["™"])?, None);
        assert!(find(&path, &[], &[7], &[])?.is_some_and(|game| game.registry));
        Ok(())
    }

    #[test]
    fn broken_data_is_refused() {
        assert!(parse("just text").is_err());
        assert!(parse("Game:\n  files: {a: [").is_err());
    }

    /// Run with BOHCA_SAVE_MANIFEST pointing to a downloaded manifest.
    #[test]
    #[ignore = "Needs a downloaded copy of the real manifest"]
    fn the_real_manifest_is_understood() -> Result<()> {
        let source = std::env::var("BOHCA_SAVE_MANIFEST")?;
        let text = std::fs::read_to_string(source)?;
        let started = std::time::Instant::now();
        let games = parse(&text)?;
        let parsed = started.elapsed();
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("saves.jsonl");
        write_index(&path, &games, None)?;
        let started = std::time::Instant::now();
        let found = find(&path, &[u64::MAX], &[], &[])?;
        println!(
            "{} games, {} only in the registry, read in {parsed:?}; index {} KiB, search {:?}",
            games.len(),
            games.iter().filter(|g| g.rules.is_empty()).count(),
            std::fs::metadata(&path)?.len() / 1024,
            started.elapsed()
        );
        let mut placeholders = std::collections::BTreeMap::<&str, usize>::new();
        let mut stores = std::collections::BTreeMap::<Option<&str>, usize>::new();
        for rule in games.iter().flat_map(|g| &g.rules) {
            *stores.entry(rule.store.as_deref()).or_default() += 1;
            for part in rule.path.split('<').skip(1) {
                *placeholders
                    .entry(part.split('>').next().unwrap_or_default())
                    .or_default() += 1;
            }
        }
        let odd = |p: &str| !p.starts_with('<') || p.contains("..");
        let odd: Vec<_> = games
            .iter()
            .flat_map(|g| &g.rules)
            .filter(|r| odd(&r.path) || r.path.ends_with('>'))
            .map(|r| r.path.as_str())
            .take(12)
            .collect();
        println!("{placeholders:?}\n{stores:?}\n{odd:?}");
        for title in ["celeste", "hades", "deadlock", "portal2", "stardewvalley"] {
            let game = games.iter().find(|g| g.titles.iter().any(|t| t == title));
            println!("{title}: {:?}", game.map(|g| &g.rules));
        }
        assert!(found.is_none() && games.len() > 10_000);
        Ok(())
    }
}
