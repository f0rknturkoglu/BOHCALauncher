//! What the other people of a Steam Family share. Steam only tells the signed-in person, so
//! BOHCA asks with a sign-in of its own, in its own browser profile. Shared is not owned.
use crate::{friends, vdf};
use anyhow::{Result, ensure};
use bohca_core::{
    AccountFailure, DiscoveredGame, LaunchTarget, STEAM_NO_GAMES, Source, family::SHARED,
};
use bohca_platform_windows::page_session::{self, Site, Visit};
use serde_json::Value;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool},
};

const SERVICE: &str = "https://api.steampowered.com/IFamilyGroupsService";
/// The number of games among Steam's kinds of apps.
const GAME: u64 = 1;

/// Steam's store tells its own pages a pass for a day when the person is signed in.
static SITE: Site = Site {
    source: Source::Steam,
    domains: &["steampowered.com", "steamcommunity.com"],
    sign_in: "https://store.steampowered.com/login/",
    session: "https://store.steampowered.com/pointssummary/ajaxgetasyncconfig",
    read: "(()=>{try{return JSON.parse(document.body.innerText).data.webapi_token||''}catch{return ''}})()",
    // After that day Steam makes a new one for whoever it remembers, and goes back.
    go_on: Some((
        "https://login.steampowered.com/jwt/refresh?redir=https%3A%2F%2Fstore.steampowered.com%2Fpointssummary%2Fajaxgetasyncconfig",
        "(()=>location.host==='store.steampowered.com')()",
    )),
};

#[derive(Debug, Default)]
pub struct Family {
    /// The person may have an account without being in a family.
    pub is_there: bool,
    pub games: Vec<DiscoveredGame>,
}

/// The sign-in window opens only if the person asked for it.
pub async fn read(profile: PathBuf, sign_in: bool, cancel: Arc<AtomicBool>) -> Result<Family> {
    let visit = if sign_in { Visit::SignIn } else { Visit::Quiet };
    let token =
        tokio::task::spawn_blocking(move || page_session::run(&SITE, profile, visit, cancel))
            .await??;
    ensure!(
        !token.is_empty() && !token.chars().any(|c| c.is_whitespace() || c.is_control()),
        AccountFailure::InvalidData
    );
    let client = friends::client()?;
    let group = ask(client
        .get(format!("{SERVICE}/GetFamilyGroupForUser/v1/"))
        .query(&[
            ("access_token", token.as_str()),
            ("include_family_group_response", "false"),
        ]))
    .await?;
    let Some(group) = group_of(&group)? else {
        return Ok(Family::default());
    };
    let apps = ask(client
        .get(format!("{SERVICE}/GetSharedLibraryApps/v1/"))
        .query(&[
            ("access_token", token.as_str()),
            ("family_groupid", group.as_str()),
            ("include_own", "false"),
            ("include_excluded", "false"),
            ("include_non_games", "false"),
            ("language", "english"),
        ]))
    .await?;
    Ok(Family {
        is_there: true,
        games: games(&apps)?,
    })
}

pub fn sign_out(profile: PathBuf, cancel: Arc<AtomicBool>) -> Result<()> {
    page_session::run(&SITE, profile, Visit::SignOut, cancel).map(drop)
}

async fn ask(request: reqwest::RequestBuilder) -> Result<Value> {
    // Neither the address, which has the pass in it, nor the words about friends are for anyone.
    friends::json(Source::Steam, request)
        .await
        .map_err(|error| {
            let failure = error.downcast_ref::<AccountFailure>().copied();
            failure.unwrap_or(AccountFailure::Unavailable).into()
        })
}

/// Steam writes large numbers as texts.
fn number(value: Option<&Value>) -> Option<u64> {
    match value? {
        Value::String(text) => text.parse().ok(),
        value => value.as_u64(),
    }
}

/// Nothing for a person without a family.
fn group_of(answer: &Value) -> Result<Option<String>> {
    let answer =
        (answer.get("response").filter(|v| v.is_object())).ok_or(AccountFailure::InvalidData)?;
    let group = number(answer.get("family_groupid")).filter(|group| *group != 0);
    let alone = answer
        .get("is_not_member_of_any_group")
        .and_then(Value::as_bool)
        == Some(true);
    ensure!(group.is_some() || alone, AccountFailure::InvalidData);
    Ok(group.filter(|_| !alone).map(|group| group.to_string()))
}

fn games(answer: &Value) -> Result<Vec<DiscoveredGame>> {
    let answer =
        (answer.get("response").filter(|v| v.is_object())).ok_or(AccountFailure::InvalidData)?;
    let own = number(answer.get("owner_steamid"));
    // A family that shares nothing leaves the list out.
    let apps = answer.get("apps").and_then(Value::as_array);
    let mut seen = HashSet::new();
    let game = |app: &Value| {
        let app_id = u32::try_from(number(app.get("appid"))?).ok()?;
        let title = friends::text(app.get("name"))?;
        let owners = app.get("owner_steamids").and_then(Value::as_array);
        let is_own = own.is_some_and(|own| {
            owners.is_some_and(|all| all.iter().any(|owner| number(Some(owner)) == Some(own)))
        });
        let is_game = number(app.get("app_type")).is_none_or(|kind| kind == GAME)
            && number(app.get("exclude_reason")).unwrap_or_default() == 0
            && app_id != 0
            && !STEAM_NO_GAMES.contains(&app_id);
        (is_game && !is_own && seen.insert(app_id)).then(|| DiscoveredGame {
            identities: [(SHARED.into(), "yes".into())].into(),
            source_id: app_id.to_string(),
            title,
            install_path: None,
            executable: None,
            launch: Some(LaunchTarget::Steam { app_id }),
            owned: false,
            subscription: false,
            imported_playtime_seconds: None,
        })
    };
    Ok(apps.into_iter().flatten().filter_map(game).collect())
}

/// The accounts that have signed in to Steam on this PC.
pub(crate) fn own_accounts(root: &Path) -> HashSet<String> {
    let read = || -> Result<HashSet<String>> {
        let users = vdf::parse(&crate::read_bounded(&root.join("config/loginusers.vdf"))?)?;
        let users = users.get("users").map(vdf::Value::entries);
        Ok((users.unwrap_or_default().iter())
            .map(|(id, _)| id.clone())
            .collect())
    };
    read().unwrap_or_default()
}

/// Whose an installed game is: `None` if Steam does not say or the accounts are not known.
pub(crate) fn is_shared(last_owner: Option<&str>, own: &HashSet<String>) -> Option<bool> {
    let owner = last_owner.filter(|owner| !matches!(*owner, "" | "0"))?;
    (!own.is_empty()).then(|| !own.contains(owner))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_family_and_its_games_are_read() -> Result<()> {
        let group = json!({"response": {"family_groupid": "4711", "role": 1}});
        assert_eq!(group_of(&group)?.as_deref(), Some("4711"));
        let alone = json!({"response": {"is_not_member_of_any_group": true}});
        assert_eq!(group_of(&alone)?, None);
        // An answer that says neither must not empty the list.
        assert!(group_of(&json!({"response": {}})).is_err());
        assert!(group_of(&json!([])).is_err());

        let app = |id: u32, name: &str, more: Value| {
            let mut app = json!({"appid": id, "name": name, "app_type": 1, "exclude_reason": 0,
                "owner_steamids": ["76561197960265730"]});
            if let (Some(app), Some(more)) = (app.as_object_mut(), more.as_object()) {
                app.extend(more.clone());
            }
            app
        };
        let found = games(
            &json!({"response": {"owner_steamid": "76561197960265729", "apps": [
                app(10, "Shared", json!({})),
                app(10, "Shared again", json!({})),
                app(20, "Not for families", json!({"exclude_reason": 3})),
                app(30, "A tool", json!({"app_type": 4})),
                app(40, "Mine too", json!({"owner_steamids": ["76561197960265729", "76561197960265730"]})),
                app(228_980, "Redistributables", json!({})),
                app(50, " ", json!({})),
            ]}}),
        )?;
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].source_id.as_str(), found[0].owned), ("10", false));
        assert_eq!(
            found[0].identities.get(SHARED).map(String::as_str),
            Some("yes")
        );
        assert!(games(&json!({"response": {}}))?.is_empty());
        assert!(games(&json!({"error": 1})).is_err());
        Ok(())
    }

    #[test]
    fn an_installed_game_of_another_account_is_shared() {
        let own: HashSet<String> = ["1".to_owned()].into();
        assert_eq!(is_shared(Some("1"), &own), Some(false));
        assert_eq!(is_shared(Some("2"), &own), Some(true));
        assert_eq!(is_shared(Some("0"), &own), None);
        assert_eq!(is_shared(None, &own), None);
        assert_eq!(is_shared(Some("2"), &HashSet::new()), None);
    }
}
