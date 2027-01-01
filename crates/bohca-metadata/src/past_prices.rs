//! What games once cost anywhere, as IsThereAnyDeal knows it. It is only asked with the person's
//! own key, for the games on the wish list.
use super::shops::{Shops, seconds_of};
use crate::Told as _;
use crate::safe_http;
use anyhow::{Context, Result, ensure};
use bohca_core::{
    saves::title_key,
    t,
    wishes::{Money, Past, PricePoint},
};
use serde_json::{Value, json};
use std::collections::HashMap;

const ITAD: &str = "https://api.isthereanydeal.com";
/// The number that Steam has there.
const STEAM: u32 = 61;
/// It answers for so many games at once.
const AT_ONCE: usize = 200;
/// Games without a number at Steam are asked for one by one.
const BY_NAME: usize = 25;

/// A game whose price is asked for.
#[derive(Clone, Debug)]
pub struct Wanted {
    /// The wish it is for.
    pub wish: String,
    pub title: String,
    pub steam: Option<u64>,
    /// The name it has there, if that is known already.
    pub known: Option<String>,
}

fn money(value: &Value) -> Option<Money> {
    let amount = value["amount"]
        .as_f64()
        .filter(|a| (0.0..1e9).contains(a))?;
    let currency = value["currency"].as_str().filter(|c| c.len() == 3)?;
    Some(Money {
        amount: (amount * 100.0).round() as i64,
        currency: currency.to_owned(),
    })
}

/// Only what may stand in an address.
fn plain_id(id: &str) -> Option<String> {
    let plain = id.len() == 36 && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-');
    plain.then(|| id.to_owned())
}

impl Shops {
    async fn itad(&self, request: reqwest::RequestBuilder, key: &str) -> Result<Value> {
        let response = request.header("ITAD-API-Key", key).send_told().await;
        let response = response.map_err(safe_http)?;
        ensure!(
            !matches!(response.status().as_u16(), 401 | 403),
            t!("wishes.key_refused")
        );
        Self::read(response).await
    }

    fn itad_post(&self, path: &str, body: &Value) -> reqwest::RequestBuilder {
        let address = format!("{}{path}", self.address(ITAD));
        (self.client().post(address))
            .query(&[("country", self.country())])
            .json(body)
    }

    fn itad_get(&self, path: &str, query: &[(&str, &str)]) -> reqwest::RequestBuilder {
        let address = format!("{}{path}", self.address(ITAD));
        self.client().get(address).query(query)
    }

    pub async fn check_past_key(&self, key: &str) -> Result<()> {
        let request = self.itad_get("/games/lookup/v1", &[("appid", "220")]);
        let answer = self.itad(request, key).await?;
        ensure!(answer["found"].is_boolean(), t!("wishes.unknown_answer"));
        Ok(())
    }

    /// The lowest price that each game ever had. Games that are not known there are missing.
    pub async fn lowest_ever(&self, key: &str, games: &[Wanted]) -> Result<Vec<(String, Past)>> {
        let mut ids: Vec<(String, String)> = (games.iter())
            .filter_map(|game| Some((plain_id(game.known.as_deref()?)?, game.wish.clone())))
            .collect();
        let new: Vec<_> = (games.iter().filter(|game| game.known.is_none())).collect();
        let numbers: HashMap<String, &String> = (new.iter())
            .filter_map(|game| Some((format!("app/{}", game.steam?), &game.wish)))
            .collect();
        let asked: Vec<_> = numbers.keys().collect();
        for part in asked.chunks(AT_ONCE) {
            let request = self.itad_post(&format!("/lookup/id/shop/{STEAM}/v1"), &json!(part));
            let answer = self.itad(request, key).await?;
            for (number, id) in answer.as_object().into_iter().flatten() {
                if let (Some(wish), Some(id)) =
                    (numbers.get(number), id.as_str().and_then(plain_id))
                {
                    ids.push((id, (*wish).clone()));
                }
            }
        }
        for game in new.iter().filter(|g| g.steam.is_none()).take(BY_NAME) {
            let request = self.itad_get("/games/lookup/v1", &[("title", &game.title)]);
            let answer = self.itad(request, key).await?;
            let there = &answer["game"];
            // It guesses, but another game's price helps nobody.
            let is_same = (there["title"].as_str())
                .is_some_and(|title| title_key(title) == title_key(&game.title));
            if let Some(id) = (there["id"].as_str().and_then(plain_id)).filter(|_| is_same) {
                ids.push((id, game.wish.clone()));
            }
        }
        let mut all = Vec::new();
        for part in ids.chunks(AT_ONCE) {
            let names: Vec<_> = part.iter().map(|(id, _)| id).collect();
            let request = self.itad_post("/games/historylow/v1", &json!(names));
            let answer = self.itad(request, key).await?;
            for row in answer.as_array().context(t!("wishes.unknown_answer"))? {
                let found = part.iter().find(|(id, _)| row["id"].as_str() == Some(id));
                let low = &row["low"];
                if let (Some((id, wish)), Some(price)) = (found, money(&low["price"])) {
                    all.push((
                        wish.clone(),
                        Past {
                            id: id.clone(),
                            price,
                            shop: low["shop"]["name"].as_str().unwrap_or_default().into(),
                            at: low["timestamp"].as_str().and_then(seconds_of).unwrap_or(0),
                        },
                    ));
                }
            }
        }
        Ok(all)
    }

    /// Every change of the price of a game since a day such as `2025-01-31`.
    pub async fn past_prices(&self, key: &str, id: &str, since: &str) -> Result<Vec<PricePoint>> {
        let id = plain_id(id).context(t!("wishes.unknown_answer"))?;
        let since = format!("{since}T00:00:00Z");
        let query = [
            ("id", id.as_str()),
            ("country", self.country()),
            ("since", &since),
        ];
        let answer = self
            .itad(self.itad_get("/games/history/v2", &query), key)
            .await?;
        let rows = answer.as_array().context(t!("wishes.unknown_answer"))?;
        Ok((rows.iter())
            .filter_map(|row| {
                Some(PricePoint {
                    at: row["timestamp"].as_str().and_then(seconds_of)?,
                    shop: row["shop"]["id"].as_u64()?,
                    // Without one the shop stopped selling it.
                    price: money(&row["deal"]["price"]),
                })
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shops::tests::serve;

    const ONE: &str = "018d937f-07fc-72ed-8517-d8e24cb1eb22";
    const TWO: &str = "018d937f-6ee4-73f5-858c-2fde3407462f";

    #[tokio::test]
    async fn the_lowest_price_ever_is_found_for_each_wish() -> Result<()> {
        let low = |id: &str, amount: f64| {
            json!({"id": id, "low": {"shop": {"id": 6, "name": "Fanatical"},
                "price": {"amount": amount, "currency": "EUR"},
                "timestamp": "2024-07-01T17:15:49+02:00"}})
        };
        let (shops, asked) = serve(vec![
            (
                "/lookup/id/shop/61/v1",
                json!({"app/220": ONE, "app/5": null}),
            ),
            (
                "/games/lookup/v1",
                json!({"found": true, "game": {"id": TWO, "title": "Some Game"}}),
            ),
            (
                "/games/historylow/v1",
                json!([low(ONE, 3.99), low(TWO, 10.0)]),
            ),
        ])?;
        let wanted = |wish: &str, title: &str, steam| Wanted {
            wish: wish.into(),
            title: title.into(),
            steam,
            known: None,
        };
        let games = [
            wanted("a", "Half-Life 2", Some(220)),
            wanted("b", "Nobody knows", Some(5)),
            wanted("c", "Some Game™", None),
            wanted("d", "Another", None),
        ];
        let mut found = shops.lowest_ever("key", &games).await?;
        found.sort_by(|a, b| a.0.cmp(&b.0));
        let told: Vec<_> = (found.iter())
            .map(|(wish, past)| (wish.as_str(), past.price.amount, past.shop.as_str()))
            .collect();
        assert_eq!(told, [("a", 399, "Fanatical"), ("c", 1000, "Fanatical")]);
        assert_eq!(found[0].1.id, ONE);
        // The key is never a part of an address.
        let asked = asked.lock().map_err(|_| anyhow::anyhow!("poisoned"))?;
        assert!(asked.iter().all(|path| !path.contains("key")));
        Ok(())
    }

    #[tokio::test]
    async fn the_past_is_read_with_its_gaps() -> Result<()> {
        let (shops, _) = serve(vec![(
            "/games/history/v2",
            json!([
                {"timestamp": "2022-12-27T11:21:08+01:00", "shop": {"id": 61, "name": "Steam"},
                 "deal": {"price": {"amount": 9.99, "currency": "EUR"}}},
                {"timestamp": "2022-12-14T00:12:29+01:00", "shop": {"id": 61, "name": "Steam"},
                 "deal": null}
            ]),
        )])?;
        let points = shops.past_prices("key", ONE, "2022-01-01").await?;
        assert_eq!(points.len(), 2);
        assert_eq!(points[0].price.as_ref().map(|p| p.amount), Some(999));
        assert!(points[1].price.is_none());
        assert!(
            shops
                .past_prices("key", "../x", "2022-01-01")
                .await
                .is_err()
        );
        Ok(())
    }
}
