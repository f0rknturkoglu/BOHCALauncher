//! GOG writes the friends of the signed-in person into its profile pages. BOHCA opens the
//! person's own page in an invisible browser with the sign-in of the library; the sign-in itself
//! never leaves that browser. Who of them is online, GOG tells everyone who asks by number.
use super::{Account, client, json, text};
use anyhow::{Result, ensure};
use bohca_core::{
    AccountFailure, Source,
    friends::{Friend, Playing, Presence, sort},
};
use bohca_platform_windows::page_session::{self, Site};
use serde_json::Value;
use std::{
    collections::HashMap,
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant},
};

const STATUSES: &str = "https://presence.gog.com/statuses";
const PRODUCTS: &str = "https://api.gog.com/products/";
/// Each time an invisible browser starts.
const LIST_LASTS: Duration = Duration::from_secs(6 * 3600);
/// GOG allows 250 at a time; the address must not get too long.
const AT_ONCE: usize = 100;

const SITE: Site = Site {
    source: Source::Gog,
    domains: &["gog.com"],
    sign_in: "https://www.gog.com/account/",
    session: "https://www.gog.com/account/",
    read: "(()=>{try{const p=window.profilesData;if(!p||!p.currentUser)return '';const f=p.currentUserFriends;return JSON.stringify({id:String(p.currentUser.userId||p.currentUser.id||''),friends:Array.isArray(f)?f.map(x=>({id:String(x.id),username:x.username,avatar:x.avatar})):null})}catch{return ''}})()",
    go_on: None,
};
static LISTS: Site = SITE;

struct Person {
    id: String,
    name: String,
    picture: Option<String>,
}

pub struct List {
    client: reqwest::Client,
    until: Instant,
    people: Vec<Person>,
    /// What games are called, by GOG's numbers. Nothing where GOG did not say.
    titles: HashMap<String, Option<String>>,
}

fn is_number(id: &str) -> bool {
    !id.is_empty() && id.len() <= 20 && id.bytes().all(|b| b.is_ascii_digit())
}

pub(super) fn list(account: &Account, cancel: Arc<AtomicBool>) -> Result<List> {
    let mut page = url::Url::parse("https://www.gog.com/u/")?;
    page.path_segments_mut()
        .map_err(|()| AccountFailure::InvalidData)?
        .pop_if_empty()
        .push(&account.label);
    let answer = page_session::look_at(&LISTS, page.into(), account.profile.clone(), cancel)?;
    let answer = serde_json::from_str(&answer).map_err(|_| AccountFailure::InvalidData)?;
    Ok(List {
        client: client()?,
        until: Instant::now() + LIST_LASTS,
        people: people(&answer, &account.id)?,
        titles: HashMap::new(),
    })
}

fn people(answer: &Value, account: &str) -> Result<Vec<Person>> {
    // Another person signed in there in the meantime.
    if let Some(id) = text(answer.get("id")) {
        ensure!(id == account, AccountFailure::Expired);
    }
    let friends =
        (answer.get("friends").and_then(Value::as_array)).ok_or(AccountFailure::InvalidData)?;
    let person = |friend: &Value| {
        let picture = text(friend.get("avatar")).map(|url| match url.strip_prefix("//") {
            Some(rest) => format!("https://{rest}"),
            None => url,
        });
        Some(Person {
            id: text(friend.get("id")).filter(|id| is_number(id))?,
            name: text(friend.get("username"))?,
            picture: picture.filter(|url| url.starts_with("https://")),
        })
    };
    Ok(friends.iter().filter_map(person).collect())
}

/// Those who are online, each with the number of the game they play.
fn online(answer: &Value) -> Result<HashMap<String, Option<String>>> {
    let items =
        (answer.get("items").and_then(Value::as_array)).ok_or(AccountFailure::InvalidData)?;
    let person = |item: &Value| {
        let game = match item.get("game_id") {
            Some(Value::Number(number)) => Some(number.to_string()),
            other => text(other),
        };
        let id = text(item.get("user_id"))?;
        Some((id, game.filter(|game| is_number(game))))
    };
    Ok(items.iter().filter_map(person).collect())
}

impl List {
    pub(super) fn is_fresh(&self) -> bool {
        Instant::now() < self.until
    }

    pub(super) async fn read(&mut self) -> Result<Vec<Friend>> {
        let mut there = HashMap::new();
        for some in self.people.chunks(AT_ONCE) {
            let ids: Vec<_> = some.iter().map(|person| person.id.as_str()).collect();
            let request = self.client.get(STATUSES);
            let request = request.query(&[("user_id", ids.join(","))]);
            there.extend(online(&json(Source::Gog, request).await?)?);
        }
        for game in there.values().flatten() {
            if !self.titles.contains_key(game) {
                let request = self.client.get(format!("{PRODUCTS}{game}"));
                let answer = json(Source::Gog, request).await.ok();
                let title = answer.and_then(|answer| text(answer.get("title")));
                self.titles.insert(game.clone(), title);
            }
        }
        Ok(self.friends(&there))
    }

    fn friends(&self, there: &HashMap<String, Option<String>>) -> Vec<Friend> {
        let friend = |person: &Person| {
            let status = there.get(&person.id);
            let game = status.and_then(Option::as_ref);
            Friend {
                source: Source::Gog,
                id: person.id.clone(),
                name: person.name.clone(),
                picture: person.picture.clone(),
                presence: if status.is_some() {
                    Presence::Online
                } else {
                    Presence::Offline
                },
                playing: game.and_then(|game| {
                    Some(Playing {
                        app: Some(game.clone()),
                        title: self.titles.get(game)?.clone()?,
                    })
                }),
            }
        };
        let mut friends: Vec<_> = self.people.iter().map(friend).collect();
        sort(&mut friends);
        friends
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_page_gives_the_friends_and_the_statuses_who_is_there() -> Result<()> {
        let answer = json!({"id":"7","friends":[
            {"id":"11","username":"Ada","avatar":"//images.gog.com/a.jpg"},
            {"id":"12","username":"Bo","avatar":"javascript:1"},
            {"id":"13","username":"Cy","avatar":null},
            {"id":"1&x","username":"Bad"}]});
        let list = List {
            client: client()?,
            until: Instant::now(),
            people: people(&answer, "7")?,
            titles: HashMap::from([("1207658924".to_owned(), Some("Boxes".to_owned()))]),
        };
        assert!(!list.is_fresh());
        let there = online(&json!({"total_count":2,"limit":250,"items":[
            {"user_id":"13","client_id":"46899977096215655","data":{}},
            {"user_id":"12","game_id":1_207_658_924u64,"data":{}}]}))?;
        let friends = list.friends(&there);
        let short: Vec<_> = (friends.iter())
            .map(|f| (f.name.as_str(), f.presence, f.playing.is_some()))
            .collect();
        assert_eq!(
            short,
            [
                ("Bo", Presence::Online, true),
                ("Cy", Presence::Online, false),
                ("Ada", Presence::Offline, false),
            ]
        );
        assert_eq!(
            friends[2].picture.as_deref(),
            Some("https://images.gog.com/a.jpg")
        );
        assert!(friends[0].picture.is_none());
        // Somebody else is signed in, and a page without the list.
        assert!(people(&answer, "8").is_err());
        assert!(people(&json!({"id":"7","friends":null}), "7").is_err());
        assert!(online(&json!({"error":"x"})).is_err());
        Ok(())
    }

    /// Without a sign-in the page tells no friends, but it is the same page.
    #[test]
    #[ignore = "asks GOG; NAME is a person with a public profile, PROFILE an empty folder"]
    fn the_invisible_browser_reads_a_profile_page() -> Result<()> {
        static OPEN: Site = Site {
            read: "(()=>{const p=window.profilesData;return p&&p.profileUser?JSON.stringify([String(p.profileUser.userId),p.currentUser===null||p.currentUser===undefined]):''})()",
            ..SITE
        };
        let page = format!("https://www.gog.com/u/{}", std::env::var("NAME")?);
        let profile = std::path::PathBuf::from(std::env::var("PROFILE")?);
        let answer = page_session::look_at(&OPEN, page, profile.clone(), Arc::default())?;
        let (id, is_nobody): (String, bool) = serde_json::from_str(&answer)?;
        assert!(is_number(&id) && is_nobody, "{answer}");
        // Nobody is signed in, and that is what the person is told.
        let account = Account {
            profile,
            id: "7".into(),
            label: std::env::var("NAME")?,
        };
        let told = list(&account, Arc::default()).err();
        let told = told.as_ref().and_then(|error| error.downcast_ref());
        assert!(matches!(told, Some(AccountFailure::Expired)));
        Ok(())
    }
}
