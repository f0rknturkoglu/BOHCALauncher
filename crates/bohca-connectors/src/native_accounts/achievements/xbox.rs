//! Xbox network: the games the person played and their achievements.
use super::*;

const HISTORY: &str = "https://titlehub.xboxlive.com/users/xuid(";
const ACHIEVEMENTS: &str = "https://achievements.xboxlive.com/users/xuid(";
const CATALOG: &str = "https://displaycatalog.mp.microsoft.com/v7.0/products";
const MOST_PAGES: usize = 20;

/// A game in the person's history.
#[derive(Debug, PartialEq, Eq)]
struct Played {
    id: String,
    package: String,
    name: String,
    /// Changes when the game was played or something was unlocked.
    stamp: String,
}

/// What Microsoft's store knows about a game that BOHCA only has the store's number of.
#[derive(Debug, Default)]
struct Product {
    title_id: String,
    package: String,
}

fn history(answer: &Value) -> Vec<Played> {
    (answer.get("titles").and_then(Value::as_array))
        .into_iter()
        .flatten()
        .filter_map(|title| {
            let id = words(title.get("titleId"));
            (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())).then(|| Played {
                package: words(title.get("pfn")).to_lowercase(),
                name: title_key(&words(title.get("name"))),
                stamp: format!(
                    "{} {}/{}",
                    words(title.pointer("/titleHistory/lastTimePlayed")),
                    words(title.pointer("/achievement/currentAchievements")),
                    words(title.pointer("/achievement/currentGamerscore")),
                ),
                id,
            })
        })
        .collect()
}

fn products(answer: &Value) -> HashMap<String, Product> {
    (answer.get("Products").and_then(Value::as_array))
        .into_iter()
        .flatten()
        .map(|product| {
            let title_id = (product.get("AlternateIds").and_then(Value::as_array))
                .into_iter()
                .flatten()
                .find(|id| words(id.get("IdType")).eq_ignore_ascii_case("XboxTitleId"))
                .map(|id| words(id.get("Value")))
                .unwrap_or_default();
            let known = Product {
                title_id,
                package: words(product.pointer("/Properties/PackageFamilyName")).to_lowercase(),
            };
            (words(product.get("ProductId")).to_uppercase(), known)
        })
        .collect()
}

/// By Xbox' number, by the installed package, or by a name that only one game has.
fn matching<'a>(
    wanted: &Wanted,
    product: Option<&Product>,
    history: &'a [Played],
) -> Option<&'a Played> {
    let package = match wanted.source_id.split_once('!') {
        Some((package, _)) => package.to_lowercase(),
        None => product.map(|p| p.package.clone()).unwrap_or_default(),
    };
    let title_id = product.map(|p| p.title_id.as_str()).unwrap_or_default();
    if let Some(played) = history.iter().find(|played| {
        (!title_id.is_empty() && played.id == title_id)
            || (!package.is_empty() && played.package == package)
    }) {
        return Some(played);
    }
    // The store calls the same game "X Standard Edition".
    let name = title_key(&wanted.title);
    let mut same = history.iter().filter(|played| {
        !played.name.is_empty()
            && (name.strip_prefix(&played.name))
                .is_some_and(|rest| rest.is_empty() || rest == "standardedition")
    });
    same.next().filter(|_| same.next().is_none())
}

fn achievements(answer: &Value) -> Vec<Achievement> {
    (answer.get("achievements").and_then(Value::as_array))
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let key = words(entry.get("id"));
            let unlocked = words(entry.get("progressState")) == "Achieved";
            let hidden = entry.get("isSecret").and_then(Value::as_bool) == Some(true);
            let mut texts = [
                words(entry.get("description")),
                words(entry.get("lockedDescription")),
            ];
            if !unlocked && !hidden {
                texts.reverse();
            }
            let [first, second] = texts;
            let name = words(entry.get("name"));
            let icon = (entry.get("mediaAssets").and_then(Value::as_array))
                .into_iter()
                .flatten()
                .find(|asset| words(asset.get("type")) == "Icon")
                .map(|asset| small(&words(asset.get("url"))))
                .unwrap_or_default();
            (!key.is_empty()).then(|| Achievement {
                name: if name.is_empty() { key.clone() } else { name },
                key,
                description: if first.is_empty() { second } else { first },
                hidden,
                icon,
                icon_locked: String::new(),
                unlocked,
                unlocked_at: moment(&words(entry.pointer("/progression/timeUnlocked")))
                    .filter(|_| unlocked),
                rarity: None,
                mark: None,
            })
        })
        .collect()
}

/// The pictures are as large as a screen unless a size is asked for.
pub(in crate::native_accounts) fn small(url: &str) -> String {
    let url = url.replacen("http://", "https://", 1);
    // The other name of the server has no certificate of its own.
    let url = url.replacen("//images-eds.", "//images-eds-ssl.", 1);
    let known = Url::parse(&url).is_ok_and(|u| {
        u.scheme() == "https" && u.host_str().is_some_and(|h| h.ends_with(".xboxlive.com"))
    });
    match (known, url.contains('?')) {
        (true, true) => format!("{url}&w=128&h=128"),
        (true, false) => format!("{url}?w=128&h=128"),
        (false, _) if url.starts_with("https://") => url,
        _ => String::new(),
    }
}

async fn get(
    client: &Client,
    session: &XboxSession,
    language: Language,
    address: String,
    query: &[(&str, &str)],
) -> Result<Value> {
    let languages = if language == Language::English {
        "en-US".to_owned()
    } else {
        format!("{},en-US;q=0.5", language.code())
    };
    client
        .json(
            client
                .http
                .get(address)
                .query(query)
                .header("x-xbl-contract-version", "2")
                .header("Accept-Language", languages)
                .header("Authorization", session.header.as_str()),
        )
        .await
}

pub(super) async fn read(
    client: &Client,
    session: &XboxSession,
    question: &Question,
) -> Result<Vec<Found>> {
    if question.wanted.is_empty() {
        return Ok(Vec::new());
    }
    let person = &session.identity.id;
    let answer = get(
        client,
        session,
        // Names are only compared with the store's English ones.
        Language::English,
        format!("{HISTORY}{person})/titles/titlehistory/decoration/achievement"),
        &[],
    )
    .await?;
    let history = history(&answer);
    // Installed packages name themselves; for the rest the store has to be asked. It gets
    // the numbers of the games and no sign-in.
    let mut known = HashMap::new();
    let numbers: Vec<_> = (question.wanted.iter())
        .map(|wanted| wanted.source_id.as_str())
        .filter(|id| id.len() == 12 && id.bytes().all(|b| b.is_ascii_alphanumeric()))
        .collect();
    for some in numbers.chunks(20) {
        let request = client.http.get(CATALOG).query(&[
            ("bigIds", some.join(",").as_str()),
            ("market", &question.market),
            ("languages", "en-US"),
            ("fieldsTemplate", "details"),
        ]);
        if let Some(answer) = unless_over(client.json(request).await)? {
            known.extend(products(&answer));
        }
        pause().await;
    }
    let mut all = Vec::new();
    for wanted in &question.wanted {
        let product = known.get(&wanted.source_id.to_uppercase());
        let Some(played) = matching(wanted, product, &history) else {
            continue;
        };
        if wanted.stamp.as_ref() == Some(&played.stamp) {
            continue;
        }
        let Some(items) = unless_over(list(client, session, question, &played.id).await)? else {
            continue;
        };
        let set = question.set(wanted, Origin::Xbox, items);
        all.push(found(wanted, played.stamp.clone(), set));
        pause().await;
    }
    Ok(all)
}

async fn list(
    client: &Client,
    session: &XboxSession,
    question: &Question,
    title: &str,
) -> Result<Vec<Achievement>> {
    let address = format!("{ACHIEVEMENTS}{})/achievements", session.identity.id);
    let mut items = Vec::new();
    let mut next = String::new();
    for _ in 0..MOST_PAGES {
        let mut query = vec![("titleId", title), ("maxItems", "1000")];
        if !next.is_empty() {
            query.push(("continuationToken", &next));
        }
        let answer = get(client, session, question.language, address.clone(), &query).await?;
        items.extend(achievements(&answer));
        let token = words(answer.pointer("/pagingInfo/continuationToken"));
        if token.is_empty() || token == next {
            break;
        }
        next = token;
    }
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wanted(source_id: &str, title: &str) -> Wanted {
        Wanted {
            copy: "c".into(),
            source_id: source_id.into(),
            title: title.into(),
            stamp: None,
        }
    }

    #[test]
    fn games_are_found_by_number_package_or_a_name_of_their_own() {
        let played = history(&json!({"titles":[
            {"titleId":"1717113201","pfn":"Microsoft.SeaofThieves_8wekyb3d8bbwe","name":"Sea of Thieves","achievement":{"currentAchievements":5,"currentGamerscore":50},"titleHistory":{"lastTimePlayed":"2026-01-01T10:00:00Z"}},
            {"titleId":"2","pfn":null,"name":"Forza Horizon 5"},
            {"titleId":"3","name":"Twice"},{"titleId":"4","name":"Twice"},
            {"titleId":"x","name":"Broken"}]}));
        assert_eq!(played.len(), 4);
        assert_eq!(played[0].stamp, "2026-01-01T10:00:00Z 5/50");
        let known = products(&json!({"Products":[
            {"ProductId":"9P2N57MC619K","AlternateIds":[{"IdType":"XboxTitleId","Value":"1717113201"}],"Properties":{"PackageFamilyName":"Other_1"}},
            {"ProductId":"9NKX70BBCDRN","AlternateIds":[],"Properties":{}}]}));
        let id = |id: &str, title: &str| {
            matching(&wanted(id, title), known.get(id), &played).map(|p| p.id.as_str())
        };
        assert_eq!(
            id("9P2N57MC619K", "Sea of Thieves: 2026 Edition"),
            Some("1717113201")
        );
        assert_eq!(
            id("Microsoft.SeaOfThieves_8wekyb3d8bbwe!App", "x"),
            Some("1717113201")
        );
        assert_eq!(
            id("9NKX70BBCDRN", "Forza Horizon 5 Standard Edition"),
            Some("2")
        );
        assert_eq!(id("9NKX70BBCDRN", "Forza Horizon 5 Premium Add-Ons"), None);
        assert_eq!(id("9ZZZZZZZZZZZ", "Twice"), None);
        assert_eq!(id("9ZZZZZZZZZZZ", "Broken"), None);
    }

    #[test]
    fn achievements_are_read_with_small_pictures() {
        let items = achievements(&json!({"achievements":[
            {"id":"1","name":"First","progressState":"Achieved","isSecret":false,"description":"Done","lockedDescription":"Do it","progression":{"timeUnlocked":"2024-03-01T10:00:00.1234567Z"},"mediaAssets":[{"type":"Art","url":"https://x/y"},{"type":"Icon","url":"http://images-eds.xboxlive.com/image?url=a"}]},
            {"id":"2","name":"Second","progressState":"NotStarted","isSecret":false,"description":"Done","lockedDescription":"Do it","progression":{"timeUnlocked":"0001-01-01T00:00:00Z"}},
            {"id":"3","name":"Third","progressState":"InProgress","isSecret":true,"description":"What it is","lockedDescription":"Keep playing"},
            {"name":"no number"}]}));
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].unlocked_at, Some(1_709_287_200));
        assert_eq!(
            items[0].icon,
            "https://images-eds-ssl.xboxlive.com/image?url=a&w=128&h=128"
        );
        assert_eq!(items[0].description, "Done");
        assert_eq!(
            (&*items[1].description, items[1].unlocked),
            ("Do it", false)
        );
        assert!(items[2].is_secret() && items[2].description == "What it is");
        assert_eq!(small("ftp://x"), "");
    }
}
