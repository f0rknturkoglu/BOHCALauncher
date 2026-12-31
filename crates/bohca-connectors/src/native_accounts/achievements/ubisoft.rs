//! Ubisoft Connect: the person's games there and their achievements.
use super::*;

/// The public number of the Ubisoft Connect application; the list of games is only told to it.
/// It is no secret and none is used.
const APP: &str = "f68a4bb5-608a-4ff2-8123-be8ef797e0a6";
const SESSIONS: &str = "https://public-ubiservices.ubi.com/v3/profiles/sessions";
const GAMES: &str =
    "https://api-ubiservices.ubi.com/v1/profiles/me/global/ubiconnect/entitlement/api/entitlements";
const API: &str = "https://public-ubiservices.ubi.com/v1/profiles/me/uplay/graphql";
const LIST: &str = "query GetAchievements($spaceId: String!, $productId: Int) { game(spaceId: $spaceId) { viewer { meta { achievements(productId: $productId) { nodes { achievementId title description icon viewer { meta { completionDate isCompleted } } } } } } } }";

/// Ubisoft's page keeps the session of the person for other pages of Ubisoft. A session lasts
/// a few hours; if the person chose to be remembered, one button on the page renews it.
pub(super) static SITE: page_session::Site = page_session::Site {
    source: Source::Ubisoft,
    domains: &["ubisoft.com", "ubi.com"],
    sign_in: SIGN_IN,
    session: "https://connect.ubisoft.com/sdk.html",
    read: "(()=>{try{const s=JSON.parse(localStorage.getItem('PRODloginData'));if(!s||!s.ticket||!(Date.parse(s.expiration)>Date.now()+120000))return '';return JSON.stringify({ticket:s.ticket,sessionId:s.sessionId,userId:s.userId||s.profileId,nameOnPlatform:s.nameOnPlatform})}catch{return ''}})()",
    go_on: Some((
        SIGN_IN,
        "(()=>{try{const seen=e=>e.offsetParent!==null;if([...document.querySelectorAll('input[type=password]')].some(seen))return false;const b=[...document.querySelectorAll('button')].filter(e=>seen(e)&&!e.disabled);if(b.length!==1)return false;b[0].click();return true}catch{return false}})()",
    )),
};
const SIGN_IN: &str = "https://connect.ubisoft.com/login?appId=f68a4bb5-608a-4ff2-8123-be8ef797e0a6&genomeId=954e66a0-be1b-4aa0-9690-fb75201e4e9e&lang=en-US&nextUrl=https%3A%2F%2Fconnect.ubisoft.com%2Fsdk.html";

/// Deliberately without `Debug`. The ticket stays in memory.
pub(super) struct Session {
    pub identity: Identity,
    ticket: String,
    id: String,
}

fn parse(answer: &Value) -> Result<Session> {
    let ticket = field(answer, "/ticket")?;
    let id = field(answer, "/sessionId")?;
    let user = match words(answer.get("userId")) {
        user if user.is_empty() => words(answer.get("profileId")),
        user => user,
    };
    let name = words(answer.get("nameOnPlatform"));
    Ok(Session {
        identity: Identity {
            label: if name.is_empty() { user.clone() } else { name },
            id: user,
        },
        ticket,
        id,
    })
}

pub(super) async fn session(client: &Client, question: &Question) -> Result<Session> {
    let text = page_session::run(
        &SITE,
        question.profile.clone(),
        question.visit(),
        client.cancel.clone(),
    )?;
    let on_page = serde_json::from_str(&text).map_err(|_| AccountFailure::InvalidData)?;
    let mut session = parse(&on_page)?;
    // The page's session is not accepted for the list of games; this one is.
    let request = session
        .request(client, reqwest::Method::PUT, SESSIONS, "en-US")
        .header("Ubi-RequestedPlatformType", "uplay")
        .json(&json!({"rememberMe":false}));
    let renewed: Value = client.json(request).await?;
    let renewed = parse(&renewed)?;
    ensure!(
        renewed.identity.id == session.identity.id,
        AccountFailure::InvalidData
    );
    (session.ticket, session.id) = (renewed.ticket, renewed.id);
    Ok(session)
}

/// Ubisoft's two numbers of each game.
fn games(answer: &Value) -> HashMap<u64, String> {
    let mut found = HashMap::new();
    for entry in (answer.get("entitlements").and_then(Value::as_array))
        .into_iter()
        .flatten()
    {
        let space = words(entry.get("spaceId"));
        if let Some(product) = entry.get("productId").and_then(Value::as_u64)
            && words(entry.get("type")).eq_ignore_ascii_case("game")
            && !space.is_empty()
        {
            found.entry(product).or_insert(space);
        }
    }
    found
}

fn achievements(answer: &Value) -> Vec<Achievement> {
    (answer.pointer("/data/game/viewer/meta/achievements/nodes"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let key = words(entry.get("achievementId"));
            let name = words(entry.get("title"));
            let icon = words(entry.get("icon"));
            let own = entry.pointer("/viewer/meta");
            let unlocked = own.and_then(|own| own.get("isCompleted")?.as_bool()) == Some(true);
            (!key.is_empty()).then(|| Achievement {
                name: if name.is_empty() { key.clone() } else { name },
                key,
                description: words(entry.get("description")),
                icon: if icon.starts_with("https://") {
                    icon
                } else {
                    String::new()
                },
                unlocked,
                unlocked_at: own
                    .and_then(|own| moment(&words(own.get("completionDate"))))
                    .filter(|_| unlocked),
                ..Default::default()
            })
        })
        .collect()
}

impl Session {
    fn request(
        &self,
        client: &Client,
        method: reqwest::Method,
        address: &str,
        locale: &str,
    ) -> reqwest::RequestBuilder {
        client
            .http
            .request(method, address)
            .header("Ubi-AppId", APP)
            .header("Ubi-SessionId", self.id.as_str())
            .header("Ubi-LocaleCode", locale)
            .header("Authorization", format!("ubi_v1 t={}", self.ticket))
    }

    pub(super) async fn read(&self, client: &Client, question: &Question) -> Result<Vec<Found>> {
        if question.wanted.is_empty() {
            return Ok(Vec::new());
        }
        let locale = match question.language {
            Language::English => "en-US",
            Language::Turkish => "tr-TR",
            Language::German => "de-DE",
            Language::French => "fr-FR",
            Language::Spanish => "es-ES",
            Language::PortugueseBrazil => "pt-BR",
            Language::Italian => "it-IT",
            Language::Russian => "ru-RU",
            Language::Polish => "pl-PL",
            Language::Japanese => "ja-JP",
            Language::Korean => "ko-KR",
            Language::ChineseSimplified => "zh-CN",
            Language::ChineseTraditional => "zh-TW",
            Language::Dutch => "nl-NL",
            Language::Ukrainian => "uk-UA",
            Language::Czech => "cs-CZ",
            Language::Swedish => "sv-SE",
            Language::Hungarian => "hu-HU",
            Language::Romanian => "ro-RO",
            Language::Vietnamese => "vi-VN",
        };
        let request = self.request(client, reqwest::Method::GET, GAMES, "en-US");
        let owned = games(&client.json(request).await?);
        let mut all = Vec::new();
        for wanted in &question.wanted {
            let Some((product, space)) = (wanted.source_id.parse::<u64>().ok())
                .and_then(|product| Some((product, owned.get(&product)?)))
            else {
                continue;
            };
            pause().await;
            let request = self
                .request(client, reqwest::Method::POST, API, locale)
                .json(&json!({"operationName":"GetAchievements","query":LIST,"variables":{"spaceId":space,"productId":product}}));
            let Some(answer) = unless_over(client.json::<Value>(request).await)? else {
                continue;
            };
            let items = achievements(&answer);
            if !items.is_empty() {
                let set = question.set(wanted, Origin::Ubisoft, items);
                all.push(found(wanted, String::new(), set));
            }
        }
        Ok(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_needs_a_ticket_and_a_person() -> Result<()> {
        let session = parse(
            &json!({"ticket":"fixture","sessionId":"s","profileId":"p","nameOnPlatform":"Name"}),
        )?;
        assert_eq!(
            (&*session.identity.id, &*session.identity.label),
            ("p", "Name")
        );
        assert!(parse(&json!({"sessionId":"s","userId":"p"})).is_err());
        let nobody = parse(&json!({"ticket":"fixture","sessionId":"s"}))?;
        assert!(validate(&nobody.identity).is_err());
        Ok(())
    }

    #[test]
    fn games_and_their_achievements_are_read() {
        let owned = games(&json!({"entitlements":[
            {"productId":6100,"type":"Game","spaceId":"a"},{"productId":6100,"type":"game","spaceId":"b"},
            {"productId":7,"type":"dlc","spaceId":"c"},{"productId":8,"type":"game","spaceId":null}]}));
        assert_eq!(owned, HashMap::from([(6100, "a".to_owned())]));
        let items = achievements(
            &json!({"data":{"game":{"viewer":{"meta":{"achievements":{"nodes":[
            {"achievementId":1,"title":"First","description":"Do it","icon":"https://x/a.png","viewer":{"meta":{"completionDate":"2024-03-01T10:00:00.000Z","isCompleted":true}}},
            {"achievementId":2,"title":"Second","icon":"a.png","viewer":{"meta":{"completionDate":null,"isCompleted":false}}}]}}}}}}),
        );
        assert_eq!(
            (&*items[0].key, items[0].unlocked_at),
            ("1", Some(1_709_287_200))
        );
        assert!(!items[1].unlocked && items[1].icon.is_empty());
        assert!(achievements(&json!({"data":{"game":null}})).is_empty());
    }
}
