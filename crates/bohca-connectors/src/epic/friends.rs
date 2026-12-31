//! Friends at Epic, through the sign-in of the library: the list, their names, and what the
//! launcher and games say about them now. Asked in turns, without a connection that stays open.
use super::oauth;
use crate::friends::{Account, client, json, text};
use anyhow::{Result, ensure};
use bohca_core::{
    AccountFailure, Source,
    friends::{Friend, Playing, Presence, sort},
};
use serde_json::Value;
use std::{
    collections::HashMap,
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant},
};

const FRIENDS: &str = "https://friends-public-service-prod.ol.epicgames.com/friends/api/v1";
const PRESENCE: &str = "https://presence-public-service-prod.ol.epicgames.com/presence/api/v1/_";
/// Someone new is seen after this time.
const LIST_LASTS: Duration = Duration::from_secs(3600);
const PASS_LASTS: Duration = Duration::from_secs(4 * 3600);
/// Epic does not take more names at a time.
const AT_ONCE: usize = 100;

/// Deliberately without `Debug`.
pub struct Pass {
    client: reqwest::Client,
    token: String,
    account: String,
    until: Instant,
    /// Numbers and names.
    people: Vec<(String, String)>,
    listed: Option<Instant>,
}

fn is_account(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

pub(crate) async fn renew(account: Account, cancel: Arc<AtomicBool>) -> Result<Pass> {
    let (token, id, lasts) = oauth::renew(&account.profile, cancel).await?;
    ensure!(
        id.eq_ignore_ascii_case(&account.id) && is_account(&id),
        AccountFailure::Expired
    );
    Ok(Pass {
        client: client()?,
        token,
        account: id,
        until: Instant::now() + lasts.min(PASS_LASTS),
        people: Vec::new(),
        listed: None,
    })
}

impl Pass {
    pub(crate) fn is_fresh(&self) -> bool {
        Instant::now() < self.until
    }

    async fn ask(&self, address: String, query: &[(&str, &str)]) -> Result<Value> {
        let request = self.client.get(address).query(query);
        json(Source::Epic, request.bearer_auth(&self.token)).await
    }

    pub(crate) async fn read(&mut self) -> Result<Vec<Friend>> {
        if self.listed.is_none_or(|at| at.elapsed() >= LIST_LASTS) {
            let address = format!("{FRIENDS}/{}/summary", self.account);
            let ids = ids(&self.ask(address, &[]).await?)?;
            let mut people = Vec::new();
            for some in ids.chunks(AT_ONCE) {
                let query: Vec<_> = some.iter().map(|id| ("accountId", id.as_str())).collect();
                let address = format!("{}/public/account", oauth::ACCOUNT);
                people.extend(names(&self.ask(address, &query).await?)?);
            }
            self.people = people;
            self.listed = Some(Instant::now());
        }
        if self.people.is_empty() {
            return Ok(Vec::new());
        }
        let address = format!("{PRESENCE}/{}/presence", self.account);
        let answer = self.ask(address, &[("circle", "friends")]).await?;
        friends(&self.people, &answer)
    }
}

fn ids(answer: &Value) -> Result<Vec<String>> {
    let friends =
        (answer.get("friends").and_then(Value::as_array)).ok_or(AccountFailure::InvalidData)?;
    let ids = (friends.iter()).filter_map(|friend| text(friend.get("accountId")));
    Ok(ids.filter(|id| is_account(id)).collect())
}

fn names(answer: &Value) -> Result<Vec<(String, String)>> {
    let accounts = answer.as_array().ok_or(AccountFailure::InvalidData)?;
    let person = |account: &Value| {
        let id = text(account.get("id")).filter(|id| is_account(id))?;
        // Who only plays on a console has a name only there.
        let elsewhere = || {
            let others = account.get("externalAuths")?.as_object()?;
            (others.values()).find_map(|other| text(other.get("externalDisplayName")))
        };
        let name = text(account.get("displayName")).or_else(elsewhere)?;
        Some((id, name))
    };
    Ok(accounts.iter().filter_map(person).collect())
}

fn friends(people: &[(String, String)], answer: &Value) -> Result<Vec<Friend>> {
    let circles = answer.as_array().ok_or(AccountFailure::InvalidData)?;
    let there: HashMap<_, _> = (circles.iter())
        .filter(|circle| circle.get("circle").and_then(Value::as_str) == Some("friends"))
        .filter_map(|circle| circle.get("presences")?.as_array())
        .flatten()
        .filter_map(|presence| Some((text(presence.get("accountId"))?, presence)))
        .collect();
    let friend = |(id, name): &(String, String)| {
        let told = there.get(id);
        let presence = match told.and_then(|told| text(told.get("status"))).as_deref() {
            Some("online") => Presence::Online,
            None | Some("offline") => Presence::Offline,
            // Away, away for long and "do not disturb".
            Some(_) => Presence::Away,
        };
        Friend {
            source: Source::Epic,
            id: id.clone(),
            name: name.clone(),
            picture: None,
            presence,
            playing: told
                .filter(|_| presence != Presence::Offline)
                .and_then(|told| playing(told)),
        }
    };
    let mut friends: Vec<_> = people.iter().map(friend).collect();
    sort(&mut friends);
    Ok(friends)
}

/// The launcher names the game it started; games with Epic's services name themselves.
fn playing(told: &Value) -> Option<Playing> {
    let spaces = told.get("perNs")?.as_array()?;
    let started = (spaces.iter())
        .filter_map(|space| space.get("conns")?.as_array())
        .flatten()
        .find_map(|connection| {
            let app = connection.get("runningApp")?;
            Some(Playing {
                app: text(app.get("id")),
                title: text(app.get("displayName"))?,
            })
        });
    started.or_else(|| {
        (spaces.iter())
            .filter(|space| space.get("ns").and_then(Value::as_str) != Some("_"))
            .find_map(|space| {
                Some(Playing {
                    app: None,
                    title: text(space.pointer("/props/EOS_ProductName"))?,
                })
            })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn friends_come_with_names_and_the_running_game() -> Result<()> {
        let id = |n: u8| format!("{n:032x}");
        let found = ids(&json!({"friends":[
            {"accountId":id(1),"alias":""},{"accountId":id(2)},{"accountId":id(3)},
            {"accountId":id(4)},{"accountId":"../x"}],"incoming":[{"accountId":id(9)}]}))?;
        assert_eq!(found, [id(1), id(2), id(3), id(4)]);
        let people = names(&json!([
            {"id":id(1),"displayName":"Ada"},
            {"id":id(2),"externalAuths":{"psn":{"externalDisplayName":"Bo"}}},
            {"id":id(3),"displayName":"Cy"},
            {"id":id(4),"displayName":"Di"},
            {"id":id(5)}]))?;
        assert_eq!(people.len(), 4);
        let answer = json!([
            {"circle":"self","presences":[{"accountId":id(4),"status":"online"}]},
            {"circle":"friends","presences":[
                {"accountId":id(1),"status":"online","perNs":[{"ns":"_","conns":[
                    {"id":"a","props":{}}]}]},
                {"accountId":id(2),"status":"xa","perNs":[{"ns":"62a9","props":{"EOS_ProductName":"Fortnite"},"conns":[]}]},
                {"accountId":id(3),"status":"online","perNs":[{"ns":"_","conns":[
                    {"props":{}},{"runningApp":{"id":"Fixture","displayName":"Boxes"}}]}]}]}]);
        let found = friends(&people, &answer)?;
        let short: Vec<_> = (found.iter())
            .map(|f| {
                let playing = f.playing.as_ref();
                (
                    f.name.as_str(),
                    f.presence,
                    playing.map(|p| (p.title.as_str(), p.app.as_deref())),
                )
            })
            .collect();
        assert_eq!(
            short,
            [
                ("Cy", Presence::Online, Some(("Boxes", Some("Fixture")))),
                ("Bo", Presence::Away, Some(("Fortnite", None))),
                ("Ada", Presence::Online, None),
                ("Di", Presence::Offline, None),
            ]
        );
        assert!(friends(&people, &json!({"errorCode":"x"})).is_err());
        assert!(ids(&json!([])).is_err());
        Ok(())
    }
}
