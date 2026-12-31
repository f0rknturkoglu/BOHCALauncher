//! Friends at Xbox, through the sign-in of the library. Only asked when the person switched it
//! on. The address is the one the Xbox app uses; Microsoft describes it nowhere.
use super::*;
use achievements::xbox::small;
use bohca_core::{
    friends::{Friend, Playing, Presence, sort},
    i18n::Language,
};
use std::time::Instant;

const FRIENDS: &str =
    "https://peoplehub.xboxlive.com/users/me/people/friends/decoration/presenceDetail";
/// Xbox accepts a sign-in for longer than this.
const PASS_LASTS: Duration = Duration::from_secs(4 * 3600);

/// Lets BOHCA ask again without signing in each time. Only ever in memory, and deliberately
/// without `Debug`.
pub struct Pass {
    header: String,
    until: Instant,
}

/// The pass is given back to be used again.
pub async fn ask(
    profile: PathBuf,
    pass: Option<Pass>,
    language: Language,
    cancel: Arc<AtomicBool>,
) -> Result<(Pass, Vec<Friend>)> {
    let client = Client {
        http: reqwest::Client::builder()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .user_agent(concat!("BOHCA/", env!("CARGO_PKG_VERSION")))
            .build()?,
        cancel,
    };
    if let Some(pass) = pass.filter(|pass| Instant::now() < pass.until) {
        match read(&client, &pass, language).await {
            Ok(friends) => return Ok((pass, friends)),
            // It ran out earlier than thought.
            Err(error)
                if matches!(
                    error.downcast_ref::<AccountFailure>(),
                    Some(AccountFailure::Expired)
                ) => {}
            Err(error) => return Err(error),
        }
    }
    let pass = renew(&client, profile).await?;
    let friends = read(&client, &pass, language).await?;
    Ok((pass, friends))
}

async fn renew(client: &Client, profile: PathBuf) -> Result<Pass> {
    let slot = slot(Source::Xbox, &profile)?;
    let before = platform::read_secret(&slot)?.ok_or(AccountFailure::Expired)?;
    let saved: Saved = serde_json::from_str(&before).map_err(|_| AccountFailure::InvalidData)?;
    let session = xbox(client, profile, Some(&saved)).await?;
    ensure!(
        saved.id == session.identity.id,
        t!("connectors.provider_identity_changed_reconnect")
    );
    // The person may have signed out in the meantime, or a sync kept a newer one.
    if platform::read_secret(&slot)?.as_ref() == Some(&before) {
        platform::save_secret(
            &slot,
            &serde_json::to_string(&Saved {
                refresh: session.refresh,
                ..saved
            })?,
        )?;
    }
    Ok(Pass {
        header: session.header,
        until: Instant::now() + PASS_LASTS,
    })
}

async fn read(client: &Client, pass: &Pass, language: Language) -> Result<Vec<Friend>> {
    let request = client
        .http
        .get(FRIENDS)
        .header("x-xbl-contract-version", "7")
        .header("Accept-Language", language.code())
        .header("Authorization", pass.header.as_str());
    friends(&client.json(request).await?)
}

fn friends(answer: &Value) -> Result<Vec<Friend>> {
    let people =
        (answer.get("people").and_then(Value::as_array)).ok_or(AccountFailure::InvalidData)?;
    let mut friends: Vec<_> = people.iter().filter_map(friend).collect();
    sort(&mut friends);
    Ok(friends)
}

fn friend(person: &Value) -> Option<Friend> {
    let text = |value: Option<&Value>| {
        let text = value.and_then(Value::as_str).map(str::trim);
        let text = text.filter(|text| !text.is_empty() && text.len() <= 1000);
        text.map(str::to_owned)
    };
    let presence = match text(person.get("presenceState")).as_deref() {
        Some("Online") => Presence::Online,
        Some("Away") => Presence::Away,
        _ => Presence::Offline,
    };
    let playing = (person.get("presenceDetails").and_then(Value::as_array))
        .into_iter()
        .flatten()
        .filter(|_| presence != Presence::Offline)
        .filter(|detail| {
            detail.get("IsGame").and_then(Value::as_bool) == Some(true)
                && text(detail.get("State")).as_deref() == Some("Active")
        })
        // Another game may still rest in the background.
        .max_by_key(|detail| detail.get("IsPrimary").and_then(Value::as_bool) == Some(true))
        .and_then(|detail| {
            let told = text(detail.get("PresenceText"))?;
            let title = match text(detail.get("RichPresenceText")) {
                Some(rich) => told
                    .strip_suffix(&rich)
                    .map(|title| title.trim_end().trim_end_matches(['-', '–']).trim_end())
                    .filter(|title| !title.is_empty())
                    .unwrap_or(&told)
                    .to_owned(),
                None => told,
            };
            Some(Playing { app: None, title })
        });
    Some(Friend {
        source: Source::Xbox,
        id: text(person.get("xuid")).filter(|id| id.bytes().all(|b| b.is_ascii_digit()))?,
        name: text(person.get("gamertag")).or_else(|| text(person.get("displayName")))?,
        picture: text(person.get("displayPicRaw"))
            .map(|url| small(&url))
            .filter(|url| !url.is_empty()),
        presence,
        playing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friends_come_with_the_game_and_without_its_rich_words() -> Result<()> {
        let detail = |text: &str, rich: Value, game: bool, state: &str| {
            json!({"PresenceText":text,"RichPresenceText":rich,"IsGame":game,"State":state,
                "IsPrimary":true,"TitleId":"1"})
        };
        let found = friends(&json!({"people":[
            {"xuid":"3","gamertag":"Off","presenceState":"Offline",
                "presenceDetails":[detail("Boxes", Value::Null, true, "Active")]},
            {"xuid":"2","gamertag":"Home","presenceState":"Online",
                "presenceDetails":[detail("Home", Value::Null, false, "Active")]},
            {"xuid":"1","gamertag":"Player One","presenceState":"Online",
                "displayPicRaw":"http://images-eds.xboxlive.com/image?url=a",
                "presenceDetails":[
                    detail("Rest", Value::Null, true, "Inactive"),
                    detail("Boxes - In the menu", json!("In the menu"), true, "Active")]},
            {"xuid":"not a number","gamertag":"Broken"}]}))?;
        let names: Vec<_> = found.iter().map(|friend| friend.name.as_str()).collect();
        assert_eq!(names, ["Player One", "Home", "Off"]);
        assert_eq!(
            found[0].playing.as_ref().map(|p| p.title.as_str()),
            Some("Boxes")
        );
        assert_eq!(
            found[0].picture.as_deref(),
            Some("https://images-eds-ssl.xboxlive.com/image?url=a&w=128&h=128")
        );
        assert!(found[1].playing.is_none() && found[2].playing.is_none());
        assert!(friends(&json!({"code":1})).is_err());
        assert!(friends(&json!({"people":[]}))?.is_empty());
        Ok(())
    }
}
