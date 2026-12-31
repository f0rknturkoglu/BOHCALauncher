//! EA app: the person's games there and their achievements.
use super::*;

const API: &str = "https://service-aggregation-layer.juno.ea.com/graphql";
const PLAYER: &str = "query { me { player { pd psd displayName } } }";
const GAMES: &str = "query GetOwnedGameProducts($locale: Locale!, $next: String) { me { ownedGameProducts(locale: $locale entitlementEnabled: true storefronts: [EA, STEAM, EPIC] type: [DIGITAL_FULL_GAME, PACKAGED_FULL_GAME] platforms: [PC] paging: { limit: 500, next: $next }) { next items { originOfferId product { name } } } } }";
const LIST: &str = "query GetAchievements($offerId: String!, $playerPsd: String!, $locale: Locale!) { achievements(offerId: $offerId, playerPsd: $playerPsd, showHidden: true, locale: $locale) { id achievements { id name description awardCount date } } }";

/// EA's own page for pages in a browser answers with a token when the person is signed in,
/// and with an error otherwise. The client belongs to EA's website and has no secret.
pub(super) static SITE: page_session::Site = page_session::Site {
    source: Source::Ea,
    domains: &["ea.com", "origin.com"],
    // The page of the person's own account; EA asks for the sign-in first.
    sign_in: "https://myaccount.ea.com/am/ui/account-information",
    session: "https://accounts.ea.com/connect/auth?client_id=ORIGIN_JS_SDK&response_type=token&redirect_uri=nucleus:rest&prompt=none",
    read: "(()=>{try{return JSON.parse(document.body.innerText).access_token||''}catch{return ''}})()",
    go_on: None,
};

/// Deliberately without `Debug`. The token stays in memory.
pub(super) struct Session {
    pub identity: Identity,
    token: String,
    player: String,
}

pub(super) async fn session(client: &Client, question: &Question) -> Result<Session> {
    let token = page_session::run(
        &SITE,
        question.profile.clone(),
        question.visit(),
        client.cancel.clone(),
    )?;
    ensure!(
        !token.chars().any(char::is_whitespace),
        AccountFailure::InvalidData
    );
    let answer = ask(client, &token, PLAYER, json!({})).await?;
    let player = answer
        .pointer("/me/player")
        .ok_or(AccountFailure::InvalidData)?;
    let (id, own) = (words(player.get("pd")), words(player.get("psd")));
    ensure!(!own.is_empty(), AccountFailure::InvalidData);
    Ok(Session {
        identity: Identity {
            id,
            label: words(player.get("displayName")),
        },
        token,
        player: own,
    })
}

async fn ask(client: &Client, token: &str, query: &str, variables: Value) -> Result<Value> {
    let mut answer: Value = client
        .json(
            client
                .http
                .post(API)
                .bearer_auth(token)
                .json(&json!({"query":query,"variables":variables})),
        )
        .await?;
    let failed = (answer.get("errors").and_then(Value::as_array)).is_some_and(|e| !e.is_empty());
    ensure!(!failed, AccountFailure::Unavailable);
    Ok(answer["data"].take())
}

/// EA's number and the name of each game.
fn games(answer: &Value) -> Vec<(String, String)> {
    (answer.pointer("/me/ownedGameProducts/items"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|game| {
            (
                words(game.get("originOfferId")),
                title_key(&words(game.pointer("/product/name"))),
            )
        })
        .filter(|(offer, _)| !offer.is_empty())
        .collect()
}

/// An installed game may be known by another number than the person's copy, but its name fits.
fn offers<'a>(wanted: &'a Wanted, games: &'a [(String, String)]) -> Vec<&'a str> {
    let name = title_key(&wanted.title);
    let mut found: Vec<&str> = (games.iter())
        .filter(|(offer, _)| *offer == wanted.source_id)
        .chain(games.iter().filter(|(_, n)| !name.is_empty() && *n == name))
        .map(|(offer, _)| offer.as_str())
        .collect();
    if found.is_empty() && wanted.source_id.contains(':') {
        found.push(&wanted.source_id);
    }
    found.dedup();
    found
}

fn achievements(answer: &Value) -> Vec<Achievement> {
    (answer.get("achievements").and_then(Value::as_array))
        .into_iter()
        .flatten()
        .filter_map(|set| Some((words(set.get("id")), set.get("achievements")?.as_array()?)))
        .flat_map(|(set, list)| list.iter().map(move |entry| (set.clone(), entry)))
        .filter_map(|(set, entry)| {
            let id = words(entry.get("id"));
            let name = words(entry.get("name"));
            let unlocked = entry.get("awardCount").and_then(Value::as_i64) > Some(0);
            (!id.is_empty()).then(|| Achievement {
                // Extensions count from one again.
                key: format!("{set}/{id}"),
                name: if name.is_empty() { id } else { name },
                description: words(entry.get("description")),
                unlocked,
                unlocked_at: moment(&words(entry.get("date"))).filter(|_| unlocked),
                ..Default::default()
            })
        })
        .collect()
}

impl Session {
    pub(super) async fn read(&self, client: &Client, question: &Question) -> Result<Vec<Found>> {
        if question.wanted.is_empty() {
            return Ok(Vec::new());
        }
        let locale = match question.language {
            Language::English => "US",
            Language::Turkish => "TR",
            Language::German => "DE",
            Language::French => "FR",
            Language::Spanish => "ES",
            Language::PortugueseBrazil => "BR",
            Language::Italian => "IT",
            Language::Russian => "RU",
            Language::Polish => "PL",
            Language::Japanese => "JP",
            Language::Korean => "KR",
            Language::ChineseSimplified => "CN",
            Language::ChineseTraditional => "TW",
            Language::Dutch => "NL",
            Language::Ukrainian => "UA",
            Language::Czech => "CZ",
            Language::Swedish => "SE",
            Language::Hungarian => "HU",
            Language::Romanian => "RO",
            Language::Vietnamese => "VN",
        };
        let mut owned = Vec::new();
        let mut next = Value::Null;
        for _ in 0..20 {
            let page = ask(
                client,
                &self.token,
                GAMES,
                json!({"locale":"US","next":next}),
            )
            .await?;
            owned.extend(games(&page));
            let following = page["me"]["ownedGameProducts"]["next"].clone();
            if words(Some(&following)).is_empty() || following == next {
                break;
            }
            next = following;
        }
        let mut all = Vec::new();
        for wanted in &question.wanted {
            for offer in offers(wanted, &owned) {
                pause().await;
                let variables = json!({"offerId":offer,"playerPsd":self.player,"locale":locale});
                let answer = ask(client, &self.token, LIST, variables).await;
                let items = unless_over(answer)?
                    .map(|answer| achievements(&answer))
                    .unwrap_or_default();
                if !items.is_empty() {
                    let set = question.set(wanted, Origin::Ea, items);
                    all.push(found(wanted, String::new(), set));
                    break;
                }
            }
        }
        Ok(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_fit_by_number_or_name() {
        let owned = games(&json!({"me":{"ownedGameProducts":{"next":null,"items":[
            {"originOfferId":"Origin.OFR.50.1","product":{"name":"Dead Space™"}},
            {"originOfferId":"Origin.OFR.50.2","product":{"name":"Mirror's Edge"}},
            {"originOfferId":null,"product":null}]}}}));
        assert_eq!(owned.len(), 2);
        let wanted = |id: &str, title: &str| Wanted {
            copy: "c".into(),
            source_id: id.into(),
            title: title.into(),
            stamp: None,
        };
        assert_eq!(
            offers(&wanted("Origin.OFR.50.2", "?"), &owned),
            ["Origin.OFR.50.2"]
        );
        assert_eq!(
            offers(&wanted("1234", "Dead Space"), &owned),
            ["Origin.OFR.50.1"]
        );
        assert!(offers(&wanted("1234", "Unknown"), &owned).is_empty());
    }

    #[test]
    fn unlocked_ones_have_an_award() {
        let items = achievements(&json!({"achievements":[{"id":"set1","achievements":[
            {"id":"1","name":"First","description":"Do it","awardCount":1,"date":"2024-03-01T10:00:00Z"},
            {"id":"2","name":"","description":null,"awardCount":0,"date":"1970-01-01T00:00:00Z"}]},
            {"id":"set2","achievements":[{"id":"1","name":"Other","awardCount":0}]}]}));
        assert_eq!(items.len(), 3);
        assert_eq!(
            (&*items[0].key, items[0].unlocked_at),
            ("set1/1", Some(1_709_287_200))
        );
        assert_eq!((&*items[1].name, items[1].unlocked), ("2", false));
        assert_eq!(items[2].key, "set2/1");
        assert!(achievements(&json!({"achievements":null})).is_empty());
    }
}
