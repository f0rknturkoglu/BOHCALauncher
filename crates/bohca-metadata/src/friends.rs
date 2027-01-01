//! Asks Steam for the person's friends, with the person's own key.
use crate::Told as _;
use crate::{AuthorizationError, bounded_response, safe_http};
use anyhow::{Context, Result, ensure};
use bohca_core::{
    Source,
    friends::{Friend, Playing, Presence, sort},
    t,
};
use reqwest::{Client, StatusCode};
use serde_json::Value;
use std::{fmt, time::Duration};

const STEAM: &str = "https://api.steampowered.com";
const LARGEST: usize = 4 * 1024 * 1024;
/// Steam does not take more at a time.
const AT_ONCE: usize = 100;

/// Steam shows the friends of this account to nobody else.
#[derive(Debug)]
pub struct Hidden;

impl fmt::Display for Hidden {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(t!("friends.are_hidden"))
    }
}

impl std::error::Error for Hidden {}

pub struct Friends {
    client: Client,
    base: String,
    key: String,
}

impl Friends {
    /// `stand_in` is a server on this PC in place of Steam, for tests.
    pub fn new(key: String, stand_in: Option<String>) -> Result<Self> {
        Ok(Self {
            client: Client::builder()
                .https_only(stand_in.is_none())
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(30))
                .user_agent("BOHCA")
                .build()?,
            base: stand_in.unwrap_or_else(|| STEAM.into()),
            key,
        })
    }

    async fn ask(&self, path: &str, query: &[(&str, &str)]) -> Result<Value> {
        let request = self.client.get(format!("{}{path}", self.base));
        let request = request.query(&[("key", self.key.as_str())]).query(query);
        let response = request.send_told().await.map_err(safe_http)?;
        // A wrong key is refused with 403.
        if response.status() == StatusCode::UNAUTHORIZED {
            return Err(Hidden.into());
        }
        let bytes = bounded_response(response, LARGEST).await?;
        serde_json::from_slice(&bytes).context(t!("wishes.unknown_answer"))
    }

    /// The numbers of the friends of this account.
    pub async fn list(&self, account: &str) -> Result<Vec<String>> {
        ensure!(
            is_account(account),
            t!("metadata.set_a_valid_steamid64_before_checking")
        );
        let query = [("steamid", account), ("relationship", "friend")];
        let answer = self.ask("/ISteamUser/GetFriendList/v1/", &query).await?;
        let friends = answer["friendslist"]["friends"].as_array();
        let ids = friends.into_iter().flatten();
        let ids = ids.filter_map(|friend| friend["steamid"].as_str());
        Ok(ids.filter(|id| is_account(id)).map(str::to_owned).collect())
    }

    /// The games of a friend by their numbers. Nothing if the friend shows them to nobody.
    pub async fn games_of(&self, friend: &str) -> Result<Option<Vec<String>>> {
        ensure!(
            is_account(friend),
            t!("metadata.set_a_valid_steamid64_before_checking")
        );
        let query = [("steamid", friend), ("include_played_free_games", "true")];
        let path = "/IPlayerService/GetOwnedGames/v1/";
        let answer = self.ask(path, &query).await?;
        ensure!(answer["response"].is_object(), t!("wishes.unknown_answer"));
        let games = answer["response"]["games"].as_array();
        Ok(games.map(|games| {
            let numbers = games.iter().filter_map(|game| game["appid"].as_u64());
            numbers.map(|number| number.to_string()).collect()
        }))
    }

    /// Who these are and what they do now, those who play first.
    pub async fn people(&self, ids: &[String]) -> Result<Vec<Friend>> {
        let mut friends = Vec::new();
        for ids in ids.chunks(AT_ONCE) {
            let ids = ids.join(",");
            let query = [("steamids", ids.as_str())];
            let path = "/ISteamUser/GetPlayerSummaries/v2/";
            let answer = self.ask(path, &query).await?;
            let players = answer["response"]["players"].as_array();
            let players = players.context(t!("wishes.unknown_answer"))?;
            friends.extend(players.iter().filter_map(friend));
        }
        sort(&mut friends);
        Ok(friends)
    }
}

/// Whether the key was refused.
pub fn is_wrong_key(error: &anyhow::Error) -> bool {
    error.is::<AuthorizationError>()
}

fn is_account(id: &str) -> bool {
    id.len() == 17 && id.bytes().all(|b| b.is_ascii_digit())
}

fn friend(player: &Value) -> Option<Friend> {
    let text = |name: &str| {
        let text = player[name].as_str().map(str::trim);
        let text = text.filter(|text| !text.is_empty() && text.len() <= 1000);
        text.map(str::to_owned)
    };
    let presence = match player["personastate"].as_u64() {
        None | Some(0) => Presence::Offline,
        // Busy, away and asleep.
        Some(2..=4) => Presence::Away,
        Some(_) => Presence::Online,
    };
    let playing = text("gameextrainfo").map(|title| Playing {
        app: text("gameid")
            // Added programs have numbers of their own that say nothing here.
            .filter(|id| id.parse::<u32>().is_ok_and(|id| id > 0)),
        title,
    });
    Some(Friend {
        source: Source::Steam,
        id: text("steamid").filter(|id| is_account(id))?,
        name: text("personaname")?,
        picture: text("avatarmedium"),
        presence,
        playing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };

    /// Answers with the first status and body whose name is in the question.
    fn serve(answers: Vec<(&'static str, u16, Value)>) -> Result<Friends> {
        let server = TcpListener::bind("127.0.0.1:0")?;
        let address = format!("http://{}", server.local_addr()?);
        std::thread::spawn(move || {
            for stream in server.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut request = [0; 16_384];
                let length = stream.read(&mut request).unwrap_or(0);
                let request = String::from_utf8_lossy(&request[..length]).into_owned();
                let found = answers.iter().find(|(name, ..)| request.contains(name));
                let (status, body) = match found {
                    Some((_, status, body)) => (*status, body.to_string()),
                    None => (404, String::new()),
                };
                let head = format!(
                    "HTTP/1.1 {status} Test\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(&[head.as_bytes(), body.as_bytes()].concat());
            }
        });
        Friends::new("made-up-key".into(), Some(address))
    }

    const ME: &str = "70000000000000001";

    #[tokio::test]
    async fn friends_come_with_what_they_play() -> Result<()> {
        let id = |n: u64| format!("7000000000000001{n}");
        let steam = serve(vec![
            (
                "GetFriendList",
                200,
                json!({ "friendslist": { "friends": [
                    { "steamid": id(1), "relationship": "friend" },
                    { "steamid": id(2), "relationship": "friend" },
                    { "steamid": "1&key=2" },
                ]}}),
            ),
            (
                "GetPlayerSummaries",
                200,
                json!({ "response": { "players": [
                    { "steamid": id(1), "personaname": "Ada", "personastate": 1,
                      "avatarmedium": "https://avatars.steamstatic.com/a_medium.jpg" },
                    { "steamid": id(2), "personaname": "Bo", "personastate": 3,
                      "gameid": "620", "gameextrainfo": "Portal 2" },
                    { "steamid": id(3), "personaname": "Cy", "personastate": 1,
                      "gameid": "12345678901234567890", "gameextrainfo": "Own thing" },
                    // A private profile says no more than this.
                    { "steamid": id(4), "personaname": "Di" },
                    { "steamid": "nobody", "personaname": "Bad" },
                ]}}),
            ),
        ])?;
        assert_eq!(steam.list(ME).await?, [id(1), id(2)]);
        assert!(steam.list("1&key=2").await.is_err());
        let friends = steam.people(&[id(1)]).await?;
        let short: Vec<_> = (friends.iter())
            .map(|f| {
                let playing = f.playing.as_ref();
                (
                    f.name.as_str(),
                    playing.map(|p| (p.title.as_str(), p.app.as_deref())),
                )
            })
            .collect();
        let expected = [
            ("Cy", Some(("Own thing", None))),
            ("Bo", Some(("Portal 2", Some("620")))),
            ("Ada", None),
            ("Di", None),
        ];
        assert_eq!(short, expected);
        assert!(!friends[3].is_there());
        let picture = friends[2].picture.as_deref().context("no picture")?;
        assert!(crate::asset_url(picture).is_ok());
        Ok(())
    }

    #[tokio::test]
    async fn hidden_games_are_not_the_same_as_none() -> Result<()> {
        let answer = |body| serve(vec![("GetOwnedGames", 200, json!({ "response": body }))]);
        let games = json!({ "game_count": 2, "games": [{ "appid": 620 }, { "appid": 70 }] });
        let games = answer(games)?.games_of(ME).await?;
        assert_eq!(games, Some(vec!["620".into(), "70".into()]));
        assert_eq!(answer(json!({}))?.games_of(ME).await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn a_hidden_list_and_a_wrong_key_are_told_apart() -> Result<()> {
        let steam = serve(vec![("GetFriendList", 401, json!({}))])?;
        let error = steam.list(ME).await.err().context("no error")?;
        assert!(error.is::<Hidden>() && !is_wrong_key(&error));
        let steam = serve(vec![("GetFriendList", 403, json!({}))])?;
        let error = steam.list(ME).await.err().context("no error")?;
        assert!(is_wrong_key(&error));
        assert!(!format!("{error:#}").contains("made-up-key"));
        Ok(())
    }
}
