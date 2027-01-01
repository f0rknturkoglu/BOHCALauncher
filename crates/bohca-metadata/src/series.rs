//! Which series a game belongs to, from Wikidata. It is free for everybody and needs no key.
use crate::{Providers, Told as _, safe_http};
use anyhow::{Result, ensure};
use bohca_core::t;
use serde_json::Value;
use std::collections::BTreeMap;

/// Games in one question.
pub const SERIES_AT_ONCE: usize = 50;

/// A game to ask for: by its number at Steam if it has one, and by its exact title.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeriesOf {
    pub app: Option<u32>,
    pub title: String,
}

/// Titles there are written without marks.
fn plain(title: &str) -> String {
    let title = title.replace(['™', '®', '©'], "");
    title.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn question(games: &[SeriesOf]) -> String {
    let apps: Vec<String> = (games.iter())
        .filter_map(|game| Some(format!("\"{}\"", game.app?)))
        .collect();
    // Only letters that cannot end the text or begin a command get into it.
    let titles: Vec<String> = (games.iter())
        .map(|game| plain(&game.title))
        .filter(|title| {
            (1..=200).contains(&title.len())
                && !title.contains(['"', '\\'])
                && !title.chars().any(char::is_control)
        })
        .flat_map(|title| [format!("\"{title}\"@en"), format!("\"{title}\"@mul")])
        .collect();
    // P1733 is the number at Steam, P179 the series, and Q7889 a video game.
    format!(
        "SELECT ?app ?title ?series ?name WHERE {{ \
         {{ VALUES ?app {{ {} }} ?game wdt:P1733 ?app. }} UNION \
         {{ VALUES ?title {{ {} }} ?game rdfs:label ?title; wdt:P31 wd:Q7889. }} \
         ?game wdt:P179 ?series. \
         OPTIONAL {{ ?series rdfs:label ?en. FILTER(lang(?en) = \"en\") }} \
         OPTIONAL {{ ?series rdfs:label ?all. FILTER(lang(?all) = \"mul\") }} \
         BIND(COALESCE(?en, ?all) AS ?name) }}",
        apps.join(" "),
        titles.join(" ")
    )
}

/// The name of the series of each game, in the order of the games.
fn read(answer: &Value, games: &[SeriesOf]) -> Result<Vec<Option<String>>> {
    let rows = answer["results"]["bindings"].as_array();
    ensure!(
        rows.is_some(),
        t!("metadata.provider_returned_an_invalid_response")
    );
    // A game may be in several. The one that was written down first is the widest known one.
    let mut by_app: BTreeMap<&str, (u64, &str)> = BTreeMap::new();
    let mut by_title: BTreeMap<&str, (u64, &str)> = BTreeMap::new();
    for row in rows.into_iter().flatten() {
        let value = |key: &str| row[key]["value"].as_str().filter(|v| !v.trim().is_empty());
        let number = value("series")
            .and_then(|link| link.rsplit_once("/Q"))
            .and_then(|(_, number)| number.parse::<u64>().ok());
        let (Some(number), Some(name)) = (number, value("name")) else {
            continue;
        };
        if name.len() > 200 {
            continue;
        }
        for (known, key) in [(&mut by_app, value("app")), (&mut by_title, value("title"))] {
            if let Some(key) = key {
                let first = known.entry(key).or_insert((number, name));
                *first = (*first).min((number, name));
            }
        }
    }
    Ok((games.iter())
        .map(|game| {
            let by_number = game.app.map(|app| app.to_string());
            let found = by_number.and_then(|app| by_app.get(app.as_str()));
            let found = found.or_else(|| by_title.get(plain(&game.title).as_str()))?;
            Some(found.1.trim().to_owned())
        })
        .collect())
}

impl Providers {
    pub async fn series(&self, games: &[SeriesOf]) -> Result<Vec<Option<String>>> {
        ensure!(games.len() <= SERIES_AT_ONCE, "too many games at once");
        self.throttle().await;
        let response = self
            .client
            .post("https://query.wikidata.org/sparql")
            .header("Accept", "application/sparql-results+json")
            .form(&[("query", question(games))])
            .send_told()
            .await
            .map_err(safe_http)?;
        read(&self.receive_json(response).await?, games)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn game(app: Option<u32>, title: &str) -> SeriesOf {
        SeriesOf {
            app,
            title: title.into(),
        }
    }

    #[test]
    fn a_title_cannot_become_part_of_the_question() {
        let asked = question(&[game(Some(620), "Portal™ 2"), game(None, "a\" } DROP")]);
        assert!(asked.contains("\"620\"") && asked.contains("\"Portal 2\"@en"));
        assert!(!asked.contains("DROP"));
    }

    #[test]
    fn the_number_counts_more_than_the_title() -> Result<()> {
        let row = |key: &str, value: &str, series: u64, name: &str| {
            json!({ key: { "value": value }, "name": { "value": name },
                "series": { "value": format!("http://www.wikidata.org/entity/Q{series}") } })
        };
        let answer = json!({ "results": { "bindings": [
            row("app", "20920", 99, "Trilogy"),
            row("app", "20920", 18, "The Witcher"),
            row("title", "Doom", 7, "Doom"),
            row("title", "Portal 2", 5, "Other"),
            row("app", "620", 6, "Portal"),
        ] } });
        let games = [
            game(Some(620), "Portal 2"),
            game(Some(20920), "The Witcher 2"),
            game(None, "DOOM®"),
            game(None, "Doom®"),
        ];
        let named = read(&answer, &games)?;
        let named: Vec<_> = named.iter().map(Option::as_deref).collect();
        assert_eq!(
            named,
            [Some("Portal"), Some("The Witcher"), None, Some("Doom")]
        );
        assert!(read(&json!({}), &games).is_err());
        Ok(())
    }

    #[tokio::test]
    #[ignore = "asks Wikidata"]
    async fn wikidata_knows_well_known_series() -> Result<()> {
        let games = [game(Some(292_030), "x"), game(None, "Half-Life 2")];
        let found = Providers::new()?.series(&games).await?;
        assert_eq!(found[0].as_deref(), Some("The Witcher"));
        assert_eq!(found[1].as_deref(), Some("Half-Life"));
        Ok(())
    }
}
