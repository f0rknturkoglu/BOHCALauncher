//! The achievements on a public GOG profile. Read from the page that everyone can open, so
//! that they are there without GOG Galaxy. No sign-in is used or sent.
use crate::Told as _;
use crate::{Providers, safe_http};
use anyhow::{Context, Result, ensure};
use bohca_core::{
    Source,
    achievements::{Achievement, AchievementSet, Origin},
    t,
};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;

/// The page is about half a megabyte.
const LARGEST_PAGE: usize = 8 * 1024 * 1024;

#[derive(Deserialize)]
struct Entry {
    achievement: Item,
    #[serde(default)]
    stats: HashMap<String, Value>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    id: Value,
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: String,
    visible: Option<bool>,
    rarity: Option<Value>,
    image_url_unlocked: Option<String>,
    image_url_locked: Option<String>,
}

/// Numbers are sometimes written as text.
fn number(value: &Value) -> Option<f64> {
    value.as_f64().or_else(|| value.as_str()?.parse().ok())
}

/// The value that the page gives to `window.profilesData.<name>`.
fn on_page(page: &str, name: &str) -> Result<Option<Value>> {
    let start = format!("window.profilesData.{name}");
    for (at, _) in page.match_indices(&start) {
        let Some(rest) = page[at + start.len()..].trim_start().strip_prefix('=') else {
            continue;
        };
        let first = serde_json::Deserializer::from_str(rest)
            .into_iter::<Value>()
            .next();
        return first
            .transpose()
            .context(t!("metadata.provider_returned_an_invalid_response"));
    }
    Ok(None)
}

fn items(list: Value, person: &str) -> Result<Vec<Achievement>> {
    let entries: Vec<Entry> = serde_json::from_value(list)
        .context(t!("metadata.provider_returned_an_invalid_response"))?;
    let picture = |url: Option<String>| {
        url.filter(|url| url.starts_with("https://"))
            .unwrap_or_default()
    };
    let found = entries.into_iter().map(|entry| {
        let item = entry.achievement;
        let own = entry.stats.get(person);
        let unlocked = own
            .and_then(|own| own.get("isUnlocked"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let key = match &item.id {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        let name = item.name.trim();
        Achievement {
            name: if name.is_empty() { &key } else { name }.to_owned(),
            key,
            description: item.description.trim().to_owned(),
            hidden: !item.visible.unwrap_or(true),
            icon: picture(item.image_url_unlocked),
            icon_locked: picture(item.image_url_locked),
            unlocked,
            unlocked_at: own
                .filter(|_| unlocked)
                .and_then(|own| number(own.get("unlockDate")?))
                .map(|time| time as i64)
                .filter(|time| *time > 0),
            rarity: (item.rarity.as_ref().and_then(number))
                .map(|share| share as f32)
                .filter(|share| (0.0..=100.0).contains(share)),
            mark: None,
        }
    });
    Ok(found.collect())
}

fn is_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && !name.chars().any(|c| c.is_control() || c == '/')
}

impl Providers {
    /// `person` is GOG's number for the account, `name` what the profile is called. A game
    /// without achievements has an empty list.
    pub async fn gog_achievements(
        &self,
        person: &str,
        name: &str,
        game: &str,
        now: i64,
    ) -> Result<AchievementSet> {
        ensure!(
            is_name(name) && !game.is_empty() && game.bytes().all(|b| b.is_ascii_digit()),
            t!("metadata.invalid_metadata_url")
        );
        let mut url = reqwest::Url::parse("https://www.gog.com/u/")?;
        url.path_segments_mut()
            .map_err(|()| anyhow::anyhow!(t!("metadata.invalid_metadata_url")))?
            .pop_if_empty()
            .extend([name, "game", game]);
        self.throttle().await;
        let response = self.client.get(url).send_told().await.map_err(safe_http)?;
        let mut set = AchievementSet {
            source: Source::Gog,
            source_id: game.to_owned(),
            origin: Origin::GogProfile,
            read_at: now,
            items: Vec::new(),
        };
        let page = self.receive_bytes(response, LARGEST_PAGE).await?;
        let page = String::from_utf8_lossy(&page);
        // Another person has this name now, or the profile is not shown to everyone.
        let owner = on_page(&page, "profileUser")?.and_then(|user| {
            let id = user.get("userId")?;
            Some(id.as_str().map_or_else(|| id.to_string(), str::to_owned))
        });
        ensure!(
            owner.as_deref() == Some(person),
            t!("metadata.gog_does_not_show_the_profile")
        );
        if let Some(list) = on_page(&page, "achievements")?.filter(Value::is_array) {
            set.items = items(list, person)?;
        }
        Ok(set)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_read_from_the_page() -> Result<()> {
        let page = r#"<script>
            window.profilesData.profileUser = {"userId":"77","username":"a"};
            if (window.profilesData.achievements) {}
            window.profilesData.achievements = [
              {"achievement":{"id":"5","name":" First ","description":"Say; \"hi\" </b>","visible":true,"rarity":4.5,"imageUrlUnlocked":"https://x/a.jpg","imageUrlLocked":"https://x/b.jpg"},"stats":{"77":{"isUnlocked":true,"unlockDate":1700000000},"78":{"isUnlocked":false,"unlockDate":null}}},
              {"achievement":{"id":6,"name":"","description":"","visible":false,"rarity":"61.2"},"stats":{"77":{"isUnlocked":false,"unlockDate":null}}}];
            window.profilesData.more = 1;</script>"#;
        assert_eq!(
            on_page(page, "profileUser")?
                .and_then(|user| user["userId"].as_str().map(str::to_owned)),
            Some("77".into())
        );
        let items = items(on_page(page, "achievements")?.context("list")?, "77")?;
        assert_eq!(items.len(), 2);
        assert_eq!(
            (&*items[0].name, items[0].unlocked_at),
            ("First", Some(1_700_000_000))
        );
        assert_eq!(items[0].description, "Say; \"hi\" </b>");
        assert_eq!((&*items[1].name, items[1].rarity), ("6", Some(61.2)));
        assert!(items[1].is_secret() && !items[1].unlocked);
        assert!(on_page(page, "nothing")?.is_none());
        assert!(on_page("window.profilesData.achievements = [oops", "achievements").is_err());
        Ok(())
    }

    #[test]
    fn names_stay_inside_the_address() {
        assert!(is_name("Some_Name-1.x"));
        for bad in ["", "a/b", "a\nb"] {
            assert!(!is_name(bad));
        }
    }
}
