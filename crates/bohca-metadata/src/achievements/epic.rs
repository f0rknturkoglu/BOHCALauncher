//! What the Epic Games Store shows to everyone: the achievements of a game, and which of them
//! the owner of a public profile unlocked. No sign-in is used or sent.
use crate::{Providers, safe_http};
use anyhow::{Result, ensure};
use bohca_core::{
    Source,
    achievements::{Achievement, AchievementSet, Origin},
    i18n::Language,
    t,
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::collections::HashMap;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

const API: &str = "https://store.epicgames.com/graphql";
const LIST: &str = "query Achievement($sandboxId: String!, $locale: String!) { Achievement { productAchievementsRecordBySandbox(sandboxId: $sandboxId, locale: $locale) { achievements { achievement { name hidden unlockedDisplayName lockedDisplayName unlockedDescription lockedDescription unlockedIconLink lockedIconLink rarity { percent } } } } } }";
const UNLOCKED: &str = "query PlayerAchievement($epicAccountId: String!, $sandboxId: String!) { PlayerAchievement { playerAchievementGameRecordsBySandbox(epicAccountId: $epicAccountId, sandboxId: $sandboxId) { records { playerAchievements { playerAchievement { achievementName unlocked unlockDate } } } } } }";

#[derive(Deserialize)]
struct Answer {
    data: Option<Value>,
    #[serde(default)]
    errors: Vec<Value>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    name: String,
    hidden: Option<bool>,
    unlocked_display_name: Option<String>,
    locked_display_name: Option<String>,
    unlocked_description: Option<String>,
    locked_description: Option<String>,
    unlocked_icon_link: Option<String>,
    locked_icon_link: Option<String>,
    rarity: Option<Rarity>,
}
#[derive(Deserialize)]
struct Rarity {
    percent: Option<f32>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Unlock {
    achievement_name: String,
    unlocked: Option<bool>,
    unlock_date: Option<String>,
}

/// The things below `list`, each of which is wrapped in a field `name`.
fn unwrap<T: DeserializeOwned>(list: Option<&Value>, name: &str) -> Result<Vec<T>> {
    let mut found = Vec::new();
    for entry in list.and_then(Value::as_array).into_iter().flatten() {
        if let Some(entry) = entry.get(name).filter(|entry| !entry.is_null()) {
            found.push(T::deserialize(entry)?);
        }
    }
    Ok(found)
}

fn entries(data: &Value) -> Result<Vec<Entry>> {
    let list = data.pointer("/Achievement/productAchievementsRecordBySandbox/achievements");
    unwrap(list, "achievement")
}

fn unlocks(data: &Value) -> Result<HashMap<String, Option<i64>>> {
    let records = data.pointer("/PlayerAchievement/playerAchievementGameRecordsBySandbox/records");
    let mut found = HashMap::new();
    for record in records.and_then(Value::as_array).into_iter().flatten() {
        let list: Vec<Unlock> = unwrap(record.get("playerAchievements"), "playerAchievement")?;
        for unlock in list {
            if unlock.unlocked == Some(true) {
                let time = (unlock.unlock_date)
                    .and_then(|date| OffsetDateTime::parse(&date, &Rfc3339).ok())
                    .map(OffsetDateTime::unix_timestamp);
                found.insert(unlock.achievement_name, time.filter(|time| *time > 0));
            }
        }
    }
    Ok(found)
}

fn joined(entries: Vec<Entry>, mut unlocks: HashMap<String, Option<i64>>) -> Vec<Achievement> {
    let picture = |url: Option<String>| {
        url.filter(|url| url.starts_with("https://"))
            .unwrap_or_default()
    };
    (entries.into_iter())
        .map(|entry| {
            let unlock = unlocks.remove(&entry.name);
            let hidden = entry.hidden.unwrap_or(false);
            // What stands there for a hidden one tells nothing; BOHCA hides it by itself.
            let full = unlock.is_some() || hidden;
            let choose = |unlocked: Option<String>, locked: Option<String>| {
                let (first, second) = if full {
                    (unlocked, locked)
                } else {
                    (locked, unlocked)
                };
                (first.filter(|text| !text.trim().is_empty()))
                    .or(second)
                    .unwrap_or_default()
            };
            let name = choose(entry.unlocked_display_name, entry.locked_display_name);
            Achievement {
                name: if name.is_empty() {
                    entry.name.clone()
                } else {
                    name
                },
                key: entry.name,
                description: choose(entry.unlocked_description, entry.locked_description),
                hidden,
                icon: picture(entry.unlocked_icon_link),
                icon_locked: picture(entry.locked_icon_link),
                unlocked: unlock.is_some(),
                unlocked_at: unlock.flatten(),
                rarity: (entry.rarity)
                    .and_then(|rarity| rarity.percent)
                    .filter(|share| (0.0..=100.0).contains(share)),
            }
        })
        .collect()
}

impl Providers {
    /// `sandbox` is Epic's number for the game. It and the number of the account are all that
    /// is sent. A game without achievements has an empty list.
    pub async fn epic_achievements(
        &self,
        sandbox: &str,
        account: &str,
        app: &str,
        language: Language,
        now: i64,
    ) -> Result<AchievementSet> {
        let locale = match language {
            Language::English => "en-US",
            Language::Turkish => "tr",
        };
        let mut set = AchievementSet {
            source: Source::Epic,
            source_id: app.to_owned(),
            origin: Origin::EpicStore,
            read_at: now,
            items: Vec::new(),
        };
        let list = self
            .ask_epic(LIST, json!({"sandboxId":sandbox,"locale":locale}))
            .await?;
        let entries = entries(&list)?;
        if entries.is_empty() {
            return Ok(set);
        }
        let unlocked = self
            .ask_epic(
                UNLOCKED,
                json!({"epicAccountId":account,"sandboxId":sandbox}),
            )
            .await?;
        set.items = joined(entries, unlocks(&unlocked)?);
        Ok(set)
    }

    async fn ask_epic(&self, query: &str, variables: Value) -> Result<Value> {
        self.throttle().await;
        let response = self
            .client
            .post(API)
            .json(&json!({"query":query,"variables":variables}))
            .send()
            .await
            .map_err(safe_http)?;
        let answer: Answer = self.receive_json(response).await?;
        ensure!(
            answer.errors.is_empty(),
            t!("metadata.epic_does_not_show_the_achievements")
        );
        Ok(answer.data.unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_joined_with_what_the_person_unlocked() -> Result<()> {
        let list = json!({"Achievement":{"productAchievementsRecordBySandbox":{"achievements":[
            {"achievement":{"name":"0","hidden":false,"unlockedDisplayName":"Virtuoso","lockedDisplayName":"Virtuoso","unlockedDescription":"You did it","lockedDescription":"Do it","unlockedIconLink":"https://x/a","lockedIconLink":"http://x/b","rarity":{"percent":0.1}}},
            {"achievement":{"name":"1","hidden":true,"unlockedDisplayName":"The end","lockedDisplayName":"Hidden","unlockedDescription":"","lockedDescription":"?","rarity":null}},
            {"achievement":{"name":"2","unlockedDisplayName":null,"lockedDisplayName":null}},
            {"achievement":null}]}}});
        let player = json!({"PlayerAchievement":{"playerAchievementGameRecordsBySandbox":{"records":[{"playerAchievements":[
            {"playerAchievement":{"achievementName":"0","unlocked":true,"unlockDate":"2024-03-01T10:00:00.000Z"}},
            {"playerAchievement":{"achievementName":"1","unlocked":false,"unlockDate":"0001-01-01T00:00:00.000Z"}},
            {"playerAchievement":{"achievementName":"2","unlocked":true,"unlockDate":"0001-01-01T00:00:00.000Z"}}]}]}}});
        let items = joined(entries(&list)?, unlocks(&player)?);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].unlocked_at, Some(1_709_287_200));
        assert_eq!(
            (&*items[0].description, items[0].rarity),
            ("You did it", Some(0.1))
        );
        assert_eq!(
            (&*items[0].icon, &*items[0].icon_locked),
            ("https://x/a", "")
        );
        assert!(items[1].is_secret() && items[1].name == "The end");
        assert_eq!(items[1].description, "?");
        assert!(items[2].unlocked && items[2].unlocked_at.is_none() && items[2].name == "2");
        Ok(())
    }

    #[test]
    fn games_without_any_and_unknown_players_are_no_error() -> Result<()> {
        // The answers of the store for a game without achievements and for a new player.
        let none = json!({"Achievement":{"productAchievementsRecordBySandbox":{"productId":null,"achievements":null}}});
        assert!(entries(&none)?.is_empty());
        let nobody =
            json!({"PlayerAchievement":{"playerAchievementGameRecordsBySandbox":{"records":null}}});
        assert!(unlocks(&nobody)?.is_empty());
        Ok(())
    }

    /// Only when asked for: this one goes to the store itself.
    #[tokio::test]
    #[ignore = "asks the Epic Games Store"]
    async fn the_store_answers_for_a_known_game() -> Result<()> {
        let set = Providers::new()?
            .epic_achievements(
                "9773aa1aa54f4f7b80e44bef04986cea",
                &"0".repeat(32),
                "Sugar",
                Language::Turkish,
                1,
            )
            .await?;
        assert!(set.items.len() > 50 && set.progress().unlocked == 0);
        assert!(
            set.items
                .iter()
                .all(|a| !a.icon.is_empty() && a.rarity.is_some())
        );
        // Their pictures may be loaded.
        for a in &set.items {
            for url in [&a.icon, &a.icon_locked] {
                assert!(crate::asset_url(url).is_ok(), "{url}");
            }
        }
        Ok(())
    }
}
