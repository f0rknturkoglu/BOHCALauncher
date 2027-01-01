//! Reads which installers GOG offers for a game.
use anyhow::{Result, ensure};
use bohca_core::{
    AccountFailure, Source,
    downloads::{AddOn, Edition, Offer, Part, Version},
    t,
};
use serde::Deserialize;

const MOST_PARTS: usize = 400;

#[derive(Deserialize)]
struct Game {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    downloads: Vec<Language>,
    #[serde(default)]
    dlcs: Vec<Game>,
}

#[derive(Deserialize)]
struct Language {
    language: String,
    windows: Vec<File>,
}

#[derive(Clone, Deserialize)]
struct File {
    page: Option<String>,
    name: Option<String>,
    size: Option<String>,
    #[serde(default)]
    version: Option<String>,
}

/// "1.5 GB" in bytes; 0 when it is not told.
fn bytes(text: &str) -> u64 {
    let mut words = text.split_whitespace();
    let number = words
        .next()
        .and_then(|n| n.replace(',', ".").parse::<f64>().ok())
        .filter(|n| n.is_finite() && *n >= 0.0);
    let unit: f64 = match words.next().map(str::to_ascii_uppercase).as_deref() {
        Some("TB") => 1024.0_f64.powi(4),
        Some("GB") => 1024.0_f64.powi(3),
        Some("MB") => 1024.0_f64.powi(2),
        Some("KB") => 1024.0,
        _ => 1.0,
    };
    (number.unwrap_or(0.0) * unit) as u64
}

fn parts(files: &[File]) -> impl Iterator<Item = Part> + '_ {
    files.iter().filter_map(|file| {
        let label = file.name.clone().unwrap_or_default();
        // A patch brings an older version up to date. The installers are the newest already.
        let patch = label.to_lowercase().starts_with("patch");
        Some(Part {
            page: file.page.clone().filter(|_| !patch)?,
            about: bytes(file.size.as_deref().unwrap_or_default()),
            label,
            ..Part::default()
        })
    })
}

/// Add-ons may have add-ons of their own. Each comes in the wanted language, else in English,
/// else in whatever there is.
fn add_ons(games: &[Game], language: &str, edition: &mut Edition) {
    for game in games {
        let find = |wanted: &str| {
            (game.downloads.iter())
                .find(|l| l.language.eq_ignore_ascii_case(wanted) && !l.windows.is_empty())
        };
        let files = find(language)
            .or_else(|| find("English"))
            .or_else(|| game.downloads.iter().find(|l| !l.windows.is_empty()));
        if let Some(files) = files {
            let before = edition.parts.len();
            edition.parts.extend(parts(&files.windows));
            if edition.parts.len() > before {
                edition.add_ons.push(AddOn {
                    title: (game.title.clone())
                        .unwrap_or_else(|| edition.parts[before].label.clone()),
                    parts: edition.parts.len() - before,
                });
            }
        }
        add_ons(&game.dlcs, language, edition);
    }
}

/// GOG keeps its pages when a newer version comes out. It tells the version of most games; where
/// it does not, the sizes have to do.
fn version(language: &str, files: &[File], parts: &[Part]) -> Version {
    let name = (files.iter())
        .find_map(|file| file.version.as_deref())
        .map(str::trim)
        .filter(|v| (1..=60).contains(&v.len()) && !v.chars().any(char::is_control));
    let mut mark = name.unwrap_or_default().to_owned();
    for part in parts {
        mark += &part.marked();
    }
    Version {
        edition: language.to_owned(),
        mark,
        name: name.map(str::to_owned),
    }
}

/// `json` is what `gog_files::details` returns.
pub fn offer(json: &str) -> Result<Offer> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|_| AccountFailure::InvalidData)?;
    // GOG answers with an empty list for games the account does not own.
    ensure!(value.get("empty").is_none(), t!("files.not_available"));
    let game: Game = serde_json::from_value(value)
        .map_err(|_| anyhow::anyhow!(t!("files.unexpected_answer")))?;
    let mut editions = Vec::new();
    for language in &game.downloads {
        let mut edition = Edition {
            language: language.language.clone(),
            parts: parts(&language.windows).collect(),
            ..Edition::default()
        };
        if edition.parts.is_empty() {
            continue;
        }
        add_ons(&game.dlcs, &language.language, &mut edition);
        ensure!(
            edition.parts.len() <= MOST_PARTS,
            t!("files.unexpected_answer")
        );
        edition.version = version(&language.language, &language.windows, &edition.parts);
        editions.push(edition);
    }
    ensure!(
        !editions.is_empty(),
        t!("files.no_windows_version", store = Source::Gog.name())
    );
    Ok(Offer { editions })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_comes_with_its_add_ons_in_the_same_language() -> Result<()> {
        let offer = offer(
            r#"{"title":"Example","downloads":[
              {"language":"English","windows":[
                {"page":"/downlink/example/en1installer0","name":"Example (Part 1 of 2)","size":"1.5 GB"},
                {"page":"/downlink/example/en1installer1","name":"Example (Part 2 of 2)","size":"300 MB"},
                {"page":"/downlink/example/en1patch0","name":"Patch: Example (1.0 to 1.1)","size":"5 MB"}]},
              {"language":"Türkçe","windows":[
                {"page":"/downlink/example/tr1installer0","name":"Example","size":"1 GB"}]},
              {"language":"Deutsch","windows":[]}],
             "dlcs":[{"title":"More","downloads":[
                {"language":"English","windows":[{"page":"/downlink/more/en1installer0","name":"More","size":"10 MB"}]}],
                "dlcs":[{"title":"Songs only","downloads":[],"dlcs":[]}]}]}"#,
        )?;
        let [english, turkish] = offer.editions.as_slice() else {
            anyhow::bail!("{offer:?}");
        };
        assert_eq!(english.parts.len(), 3);
        assert_eq!(
            english.about(),
            (1.5 * 1024.0 * 1024.0 * 1024.0) as u64 + 310 * 1024 * 1024
        );
        assert_eq!(english.add_ons[0].title, "More");
        let without = english.clone().without(&["More".into()]);
        assert_eq!(without.parts, english.parts[..2]);
        assert!(without.add_ons.is_empty() && !without.version.mark.contains("/more/"));
        assert_eq!(english.clone().without(&[]), *english);
        assert_eq!(turkish.parts[1].page, "/downlink/more/en1installer0");
        Ok(())
    }

    #[test]
    fn nothing_to_install_is_said_plainly() {
        assert!(offer("{\"empty\":true}").is_err());
        assert!(offer("null").is_err());
        assert!(offer(r#"{"title":"Mac only","downloads":[{"language":"English","windows":[]}],"dlcs":[]}"#).is_err());
    }
}
