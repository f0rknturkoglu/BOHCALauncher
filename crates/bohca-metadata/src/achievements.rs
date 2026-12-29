//! What Steam tells online about achievements: how many players have each one, and, with the
//! person's own key, what they unlocked in games that were never started on this PC.
use crate::{Providers, safe_http};
use anyhow::{Context, Result};
use bohca_core::{
    Source,
    achievements::{Achievement, AchievementSet, Origin},
    i18n::Language,
    t,
};
use serde::{Deserialize, Deserializer};
use std::collections::HashMap;

mod epic;
mod gog;
mod retro;
pub use retro::{ConsoleFile, retro_set};

const API: &str = "https://api.steampowered.com/ISteamUserStats";

#[derive(Deserialize)]
struct Shares {
    achievementpercentages: Option<ShareList>,
}
#[derive(Deserialize)]
struct ShareList {
    #[serde(default)]
    achievements: Vec<Share>,
}
#[derive(Deserialize)]
struct Share {
    name: String,
    #[serde(deserialize_with = "number")]
    percent: f32,
}

/// Steam writes these numbers sometimes as a number, sometimes as text.
fn number<'de, D: Deserializer<'de>>(input: D) -> Result<f32, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Either {
        Number(f32),
        Text(String),
    }
    match Either::deserialize(input)? {
        Either::Number(number) => Ok(number),
        Either::Text(text) => text.parse().map_err(serde::de::Error::custom),
    }
}

#[derive(Deserialize)]
struct PlayerAnswer {
    playerstats: Player,
}
#[derive(Deserialize)]
struct Player {
    #[serde(default)]
    achievements: Vec<PlayerEntry>,
}
#[derive(Deserialize)]
struct PlayerEntry {
    apiname: String,
    #[serde(default)]
    achieved: u8,
    #[serde(default)]
    unlocktime: i64,
}

#[derive(Deserialize)]
struct SchemaAnswer {
    game: Schema,
}
#[derive(Deserialize)]
struct Schema {
    #[serde(rename = "availableGameStats", default)]
    stats: SchemaStats,
}
#[derive(Default, Deserialize)]
struct SchemaStats {
    #[serde(default)]
    achievements: Vec<SchemaEntry>,
}
#[derive(Deserialize)]
struct SchemaEntry {
    name: String,
    #[serde(rename = "displayName", default)]
    title: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    hidden: u8,
    #[serde(default)]
    icon: String,
    #[serde(default)]
    icongray: String,
}

fn shares(data: Shares) -> HashMap<String, f32> {
    let list = data.achievementpercentages.map(|list| list.achievements);
    (list.unwrap_or_default().into_iter())
        .filter(|share| (0.0..=100.0).contains(&share.percent))
        .map(|share| (share.name, share.percent))
        .collect()
}

fn joined(schema: Schema, player: Player) -> Vec<Achievement> {
    let mut unlocked: HashMap<String, i64> = (player.achievements.into_iter())
        .filter(|entry| entry.achieved == 1)
        .map(|entry| (entry.apiname, entry.unlocktime))
        .collect();
    (schema.stats.achievements.into_iter())
        .map(|entry| {
            let time = unlocked.remove(&entry.name);
            Achievement {
                name: if entry.title.is_empty() {
                    entry.name.clone()
                } else {
                    entry.title
                },
                key: entry.name,
                description: entry.description,
                hidden: entry.hidden == 1,
                icon: entry.icon,
                icon_locked: entry.icongray,
                unlocked: time.is_some(),
                unlocked_at: time.filter(|time| *time > 0),
                rarity: None,
            }
        })
        .collect()
}

impl Providers {
    /// Sends nothing but the number of the game. Games without achievements have no answer.
    pub async fn achievement_shares(&self, app: &str) -> Result<HashMap<String, f32>> {
        self.throttle().await;
        let response = self
            .client
            .get(format!(
                "{API}/GetGlobalAchievementPercentagesForApp/v0002/"
            ))
            .query(&[("gameid", app)])
            .send()
            .await
            .map_err(safe_http)?;
        if matches!(response.status().as_u16(), 400 | 403 | 404) {
            return Ok(HashMap::new());
        }
        Ok(shares(self.receive_json(response).await?))
    }

    /// The person's list for a game. It is empty for a game without achievements.
    pub async fn steam_achievements(
        &self,
        key: &str,
        steam_id: &str,
        app: &str,
        language: Language,
        now: i64,
    ) -> Result<AchievementSet> {
        let mut set = AchievementSet {
            source: Source::Steam,
            source_id: app.to_owned(),
            origin: Origin::SteamWeb,
            read_at: now,
            items: Vec::new(),
        };
        self.throttle().await;
        let response = self
            .client
            .get(format!("{API}/GetPlayerAchievements/v0001/"))
            .query(&[("key", key), ("steamid", steam_id), ("appid", app)])
            .send()
            .await
            .map_err(safe_http)?;
        // Steam's answer for a game that has none.
        if response.status().as_u16() == 400 {
            return Ok(set);
        }
        let player: PlayerAnswer = self.receive_json(response).await?;
        self.throttle().await;
        let words = match language {
            Language::English => "english",
            Language::Turkish => "turkish",
        };
        let response = self
            .client
            .get(format!("{API}/GetSchemaForGame/v2/"))
            .query(&[("key", key), ("appid", app), ("l", words)])
            .send()
            .await
            .map_err(safe_http)?;
        let schema: SchemaAnswer = self
            .receive_json(response)
            .await
            .context(t!("metadata.steam_achievements_unavailable"))?;
        set.items = joined(schema.game, player.playerstats);
        Ok(set)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_come_as_numbers_or_text() -> Result<()> {
        let data = r#"{"achievementpercentages":{"achievements":[{"name":"A","percent":"4.5"},{"name":"B","percent":61.25},{"name":"C","percent":"900"}]}}"#;
        let found = shares(serde_json::from_str(data)?);
        assert_eq!(found.len(), 2);
        assert_eq!((found["A"], found["B"]), (4.5, 61.25));
        assert!(shares(serde_json::from_str("{}")?).is_empty());
        Ok(())
    }

    #[test]
    fn the_persons_list_is_joined_with_the_games() -> Result<()> {
        let schema: SchemaAnswer = serde_json::from_str(
            r#"{"game":{"gameName":"X","availableGameStats":{"achievements":[
              {"name":"A","displayName":"First","description":"Do it","hidden":0,"icon":"https://x/a.jpg","icongray":"https://x/b.jpg"},
              {"name":"B","displayName":"","hidden":1}]}}}"#,
        )?;
        let player: PlayerAnswer = serde_json::from_str(
            r#"{"playerstats":{"success":true,"achievements":[{"apiname":"A","achieved":1,"unlocktime":77},{"apiname":"B","achieved":0,"unlocktime":0}]}}"#,
        )?;
        let items = joined(schema.game, player.playerstats);
        assert_eq!((items[0].unlocked_at, &*items[0].name), (Some(77), "First"));
        assert!(items[1].is_secret() && items[1].name == "B");

        let none: SchemaAnswer = serde_json::from_str(r#"{"game":{}}"#)?;
        assert!(none.game.stats.achievements.is_empty());
        Ok(())
    }
}
