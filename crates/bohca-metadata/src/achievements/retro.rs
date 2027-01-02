//! Achievements for console games from RetroAchievements, with the person's own key.
//! Only the number of the console or of the game and the person's name are sent: which game a
//! file is gets decided on this PC, with the list of all games of its console.
use crate::Told as _;
use crate::{Providers, consoles::words, safe_http};
use anyhow::{Context, Result, ensure};
use bohca_core::{
    Source,
    achievements::{Achievement, AchievementSet, Origin},
    emulation::Platform,
    t,
};
use serde::{Deserialize, Deserializer, Serialize};
use std::{
    cmp::Reverse,
    collections::HashMap,
    path::{Path, PathBuf},
    time::Duration,
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

const API: &str = "https://retroachievements.org/API";
const BADGES: &str = "https://media.retroachievements.org/Badge";
/// The lists are long and seldom change; RetroAchievements asks to keep them.
const LIST_AGE: Duration = Duration::from_secs(30 * 24 * 3600);
const LONGEST_LIST: usize = 32 * 1024 * 1024;

/// What is known about a game on this PC.
pub struct ConsoleFile<'a> {
    pub platform: Platform,
    /// The sum that emulators know the game by, where BOHCA can read it.
    pub identity: Option<&'a str>,
    /// Names, the best one first.
    pub names: [&'a str; 2],
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct Listed {
    #[serde(rename = "ID")]
    id: u32,
    #[serde(rename = "Title", default)]
    title: String,
    #[serde(rename = "Hashes", default)]
    hashes: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Progress {
    #[serde(rename = "ID")]
    id: Option<u32>,
    #[serde(default, deserialize_with = "count")]
    num_distinct_players: u32,
    #[serde(default, deserialize_with = "by_number")]
    achievements: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Entry {
    #[serde(rename = "ID", deserialize_with = "count")]
    id: u32,
    #[serde(default, deserialize_with = "count")]
    num_awarded: u32,
    #[serde(default)]
    title: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    badge_name: String,
    #[serde(default, deserialize_with = "count")]
    display_order: u32,
    date_earned: Option<String>,
    date_earned_hardcore: Option<String>,
}

/// Numbers are sometimes written as text, or missing.
fn count<'de, D: Deserializer<'de>>(input: D) -> Result<u32, D::Error> {
    let value = serde_json::Value::deserialize(input)?;
    let number = (value.as_u64()).or_else(|| value.as_str()?.parse().ok());
    Ok(number.and_then(|n| u32::try_from(n).ok()).unwrap_or(0))
}

/// Entries come under their number, or as an empty list when there are none.
fn by_number<'de, D: Deserializer<'de>>(input: D) -> Result<Vec<Entry>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Either {
        Numbered(HashMap<String, Entry>),
        List(Vec<Entry>),
    }
    Ok(match Option::<Either>::deserialize(input)? {
        Some(Either::Numbered(entries)) => entries.into_values().collect(),
        Some(Either::List(entries)) => entries,
        None => Vec::new(),
    })
}

/// Such as "2024-05-01 18:30:00", in universal time.
fn time_of(text: &str) -> Option<i64> {
    let text = format!("{}Z", text.trim().replacen(' ', "T", 1));
    Some(
        OffsetDateTime::parse(&text, &Rfc3339)
            .ok()?
            .unix_timestamp(),
    )
}

fn items(progress: Progress) -> Vec<Achievement> {
    let players = progress.num_distinct_players;
    let mut entries = progress.achievements;
    entries.sort_by_key(|entry| (entry.display_order, entry.id));
    (entries.into_iter())
        .map(|entry| {
            // The second one is for playing without the help of an emulator.
            let dates = [entry.date_earned, entry.date_earned_hardcore];
            let badge = &entry.badge_name;
            let has_badge = !badge.is_empty() && badge.bytes().all(|b| b.is_ascii_alphanumeric());
            let icon = |end: &str| match has_badge {
                true => format!("{BADGES}/{badge}{end}.png"),
                false => String::new(),
            };
            Achievement {
                key: entry.id.to_string(),
                icon: icon(""),
                icon_locked: icon("_lock"),
                unlocked: dates.iter().flatten().any(|date| !date.is_empty()),
                unlocked_at: dates.iter().flatten().filter_map(|d| time_of(d)).min(),
                rarity: (players > 0)
                    .then(|| (entry.num_awarded as f32 * 100.0 / players as f32).min(100.0)),
                name: entry.title,
                description: entry.description,
                hidden: false,
                mark: None,
            }
        })
        .collect()
}

/// The words that count: "Legend of Example, The" is "The Legend of Example".
fn compared(name: &str) -> Vec<String> {
    let mut words = words(name);
    words.retain(|word| !matches!(word.as_str(), "the" | "a" | "an"));
    words
}

/// The number of the game. A file that was read is either known or not; only for others does
/// an equal name count.
fn fitting(list: &[Listed], file: &ConsoleFile<'_>) -> Option<u32> {
    // Further lists for the same game have a note in brackets.
    let is_part = |game: &Listed| game.title.contains("[Subset");
    if let Some(identity) = file.identity {
        return (list.iter())
            .filter(|game| game.hashes.iter().any(|h| h.eq_ignore_ascii_case(identity)))
            .min_by_key(|game| (is_part(game), game.id))
            .map(|game| game.id);
    }
    file.names.iter().find_map(|name| {
        let wanted = compared(name);
        (list.iter())
            // Changed games say so in front: "~Hack~".
            .filter(|game| !wanted.is_empty() && !is_part(game) && !game.title.starts_with('~'))
            .filter(|game| game.title.split('|').any(|name| compared(name) == wanted))
            .max_by_key(|game| (game.hashes.len(), Reverse(game.id)))
            .map(|game| game.id)
    })
}

/// A list that was kept, and whether it is still new enough.
fn kept(path: &Path) -> Option<(Vec<Listed>, bool)> {
    let list = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let age = (path.metadata().ok()?.modified().ok()?.elapsed()).unwrap_or_default();
    Some((list, age < LIST_AGE))
}

fn keep(path: &Path, list: &[Listed]) -> Result<()> {
    let folder = path.parent().unwrap_or(path);
    std::fs::create_dir_all(folder)?;
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    serde_json::to_writer(std::io::BufWriter::new(&mut file), list)?;
    file.persist(path)?;
    Ok(())
}

impl Providers {
    async fn retro_list(&self, key: &str, folder: &Path, console: u32) -> Result<Vec<Listed>> {
        let path: PathBuf = folder.join(format!("{console}.json"));
        let old = {
            let path = path.clone();
            tokio::task::spawn_blocking(move || kept(&path)).await?
        };
        if let Some((list, true)) = old {
            return Ok(list);
        }
        match self.ask_retro_list(key, console).await {
            Ok(list) => {
                let kept = list.clone();
                tokio::task::spawn_blocking(move || keep(&path, &kept)).await??;
                Ok(list)
            }
            // An old list is better than none.
            Err(error) => match old {
                Some((list, _)) if !error.is::<crate::AuthorizationError>() => Ok(list),
                _ => Err(error),
            },
        }
    }

    async fn ask_retro_list(&self, key: &str, console: u32) -> Result<Vec<Listed>> {
        self.throttle().await;
        let console = console.to_string();
        let response = self
            .client
            .get(format!("{API}/API_GetGameList.php"))
            .query(&[("i", console.as_str()), ("f", "1"), ("h", "1"), ("y", key)])
            .send_told()
            .await
            .map_err(safe_http)?;
        let bytes = self.receive_bytes(response, LONGEST_LIST).await?;
        serde_json::from_slice(&bytes).context(t!("metadata.provider_returned_an_invalid_response"))
    }

    /// Which game at RetroAchievements a file is. `folder` is where the lists are kept.
    pub async fn retro_game(
        &self,
        key: &str,
        folder: &Path,
        file: &ConsoleFile<'_>,
    ) -> Result<Option<u32>> {
        for console in file.platform.retro() {
            let list = self.retro_list(key, folder, *console).await?;
            if let Some(game) = fitting(&list, file) {
                return Ok(Some(game));
            }
        }
        Ok(None)
    }

    /// All achievements of a game, with what `person` unlocked.
    pub async fn retro_achievements(
        &self,
        key: &str,
        person: &str,
        game: u32,
    ) -> Result<Vec<Achievement>> {
        self.throttle().await;
        let number = game.to_string();
        let response = self
            .client
            .get(format!("{API}/API_GetGameInfoAndUserProgress.php"))
            .query(&[("g", number.as_str()), ("u", person), ("y", key)])
            .send_told()
            .await
            .map_err(safe_http)?;
        let progress: Progress = self.receive_json(response).await?;
        ensure!(
            progress.id == Some(game),
            t!("metadata.provider_returned_an_invalid_response")
        );
        Ok(items(progress))
    }

    pub async fn check_retro_key(&self, key: &str, person: &str) -> Result<()> {
        self.throttle().await;
        let response = self
            .client
            .get(format!("{API}/API_GetUserProfile.php"))
            .query(&[("u", person), ("y", key)])
            .send_told()
            .await
            .map_err(safe_http)?;
        let profile: serde_json::Value = self.receive_json(response).await?;
        ensure!(
            (profile["User"].as_str()).is_some_and(|name| !name.is_empty()),
            t!("metadata.retro_achievements_does_not_know_the_name")
        );
        Ok(())
    }
}

/// The list of a console game; an empty one for a game that has none.
pub fn retro_set(source_id: &str, items: Vec<Achievement>, now: i64) -> AchievementSet {
    AchievementSet {
        source: Source::Emulated,
        source_id: source_id.to_owned(),
        origin: Origin::RetroAchievements,
        read_at: now,
        items,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> Result<Vec<Listed>> {
        Ok(serde_json::from_str(
            r#"[
            {"Title":"~Hack~ Example Quest","ID":1,"ConsoleID":3,"Hashes":["aa"]},
            {"Title":"Example Quest, The: First Steps | Beispiel","ID":2,"Hashes":["bb","cc"]},
            {"Title":"Example Quest, The: First Steps [Subset - Bonus]","ID":3,"Hashes":["bb"]},
            {"Title":"Other Quest II","ID":4}
            ]"#,
        )?)
    }

    fn known(identity: Option<&str>, names: [&str; 2]) -> Result<Option<u32>> {
        let file = ConsoleFile {
            platform: Platform::Snes,
            identity,
            names,
        };
        Ok(fitting(&list()?, &file))
    }

    #[test]
    fn a_file_is_known_by_its_sum_and_only_unread_ones_by_name() -> Result<()> {
        assert_eq!(known(Some("BB"), ["", ""])?, Some(2));
        assert_eq!(known(Some("aa"), ["", ""])?, Some(1));
        // The emulator would not know it either.
        assert_eq!(known(Some("dd"), ["Other Quest 2", ""])?, None);
        assert_eq!(
            known(None, ["The Example Quest: First Steps", ""])?,
            Some(2)
        );
        assert_eq!(known(None, ["unknown", "Beispiel"])?, Some(2));
        assert_eq!(known(None, ["Other Quest 2", ""])?, Some(4));
        assert_eq!(known(None, ["Other Quest", "Example Quest"])?, None);
        assert_eq!(known(None, ["", "the"])?, None);
        Ok(())
    }

    #[test]
    fn progress_becomes_a_list() -> Result<()> {
        let found = items(serde_json::from_str(
            r#"{"ID":2,"Title":"x","NumDistinctPlayers":"200","Achievements":{
            "9":{"ID":9,"NumAwarded":"50","Title":"Second","Description":"d","BadgeName":"00136","DisplayOrder":2,
                 "DateEarned":"2024-05-01 18:30:00","DateEarnedHardcore":"2024-05-02 18:30:00"},
            "10":{"ID":10,"NumAwarded":300,"Title":"First","BadgeName":"../x","DisplayOrder":1}}}"#,
        )?);
        assert_eq!(found.len(), 2);
        assert_eq!((&*found[0].name, &*found[1].name), ("First", "Second"));
        assert!(!found[0].unlocked && found[0].icon.is_empty());
        assert_eq!(found[0].rarity, Some(100.0));
        assert!(found[1].unlocked);
        assert_eq!(found[1].unlocked_at, Some(1_714_588_200));
        assert_eq!(found[1].rarity, Some(25.0));
        assert_eq!(
            found[1].icon_locked,
            "https://media.retroachievements.org/Badge/00136_lock.png"
        );
        let none: Progress = serde_json::from_str(r#"{"ID":2,"Achievements":[]}"#)?;
        assert!(items(none).is_empty());
        Ok(())
    }

    /// Only when asked for: this one goes to RetroAchievements itself.
    #[tokio::test]
    #[ignore = "asks RetroAchievements"]
    async fn a_wrong_key_is_told_apart() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let client = Providers::new()?;
        let file = ConsoleFile {
            platform: Platform::Snes,
            identity: None,
            names: ["Example", ""],
        };
        let answers = [
            client.check_retro_key("wrong", "Example").await.err(),
            client.retro_game("wrong", folder.path(), &file).await.err(),
            client.retro_achievements("wrong", "Example", 1).await.err(),
        ];
        for error in answers {
            let error = error.context("accepted")?;
            assert!(error.is::<crate::AuthorizationError>(), "{error:#}");
        }
        Ok(())
    }

    #[test]
    fn lists_are_kept() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("lists/3.json");
        assert!(kept(&path).is_none());
        keep(&path, &list()?)?;
        let (list, is_new) = kept(&path).context("not kept")?;
        assert_eq!((list.len(), is_new), (4, true));
        std::fs::write(&path, "damaged")?;
        assert!(kept(&path).is_none());
        Ok(())
    }
}
