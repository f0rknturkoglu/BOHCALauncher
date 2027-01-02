//! What Steam, GOG and Epic ask for games, the wish list at Steam, and what is given away. Only
//! public pages of the shops are read; nothing is sent but the games, the country and a language.

use crate::Told as _;
use crate::{bounded_response, safe_http};
use anyhow::{Context, Result, ensure};
use bohca_core::{
    activity::{Day, day},
    i18n::Language,
    t,
    wishes::{Due, Exact, Gift, Giver, Item, Money, Offer, Shop, is_slug, together},
};
use reqwest::Client;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
    time::Duration,
};

const LARGEST: usize = 8 * 1024 * 1024;
const AT_ONCE: usize = 50;
const FOUND: usize = 10;
/// Between two questions, so that a long list does not press a shop.
const PAUSE: Duration = Duration::from_millis(300);

const API: &str = "https://api.steampowered.com";
const STEAM: &str = "https://store.steampowered.com";
const GOG_API: &str = "https://api.gog.com";
const GOG_LIST: &str = "https://catalog.gog.com";
const GOG_PARTS: &str = "https://sections.gog.com";
const GOG_FIRST_PAGE: &str = "/v1/pages/2f";
const PRIME_LIST: &str = "https://feed.eikowagenknecht.com";
const PRIME_FEED: &str = "/lootscraper_amazon_game.xml";
const ATOM: &str = "http://www.w3.org/2005/Atom";
const MOST_GIFTS: usize = 24;
const EPIC: &str = "https://store-site-backend-static.ak.epicgames.com";
/// Answers plain questions. Should it stop doing so, Epic's prices are left out: BOHCA does not
/// pretend to be a browser.
const EPIC_SHOP: &str = "https://store.epicgames.com";
const EPIC_AT_ONCE: usize = 20;
const EPIC_OFFER: &str = "fragment O on CatalogOffer{title id namespace productSlug \
    releaseDate developerDisplayName seller{name} keyImages{type url} \
    catalogNs{mappings(pageType:\"productHome\"){pageSlug}} offerMappings{pageSlug} \
    price(country:$c){totalPrice{discountPrice originalPrice currencyCode currencyInfo{decimals}} \
    lineOffers{appliedRules{endDate}}}}";
/// Marks of sexual content at Steam.
const ONLY_FOR_ADULTS: [u64; 2] = [3, 4];
/// Discounted games that are read at a time.
pub const PAGE: usize = 24;

pub struct Shops {
    client: Client,
    /// A server on this PC that stands in for all shops.
    stand_in: Option<String>,
    country: String,
    language: Language,
    /// Steam says the money of a country only beside a single price.
    currency: Mutex<Option<String>>,
}

impl Shops {
    /// `country` has two letters.
    pub fn new(country: &str, language: Language) -> Result<Self> {
        #[cfg(debug_assertions)]
        if let Ok(address) = std::env::var("BOHCA_TEST_SHOPS")
            && address.starts_with("http://127.0.0.1:")
        {
            return Self::at(Some(address), country, language);
        }
        Self::at(None, country, language)
    }

    fn at(stand_in: Option<String>, country: &str, language: Language) -> Result<Self> {
        ensure!(is_country(country), t!("wishes.not_a_country"));
        Ok(Self {
            client: Client::builder()
                .https_only(stand_in.is_none())
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(30))
                .user_agent("BOHCA")
                .build()?,
            stand_in,
            country: country.to_owned(),
            language,
            currency: Mutex::new(None),
        })
    }

    async fn ask(&self, shop: &str, path: &str, query: &[(&str, &str)]) -> Result<Value> {
        let base = self.stand_in.as_deref().unwrap_or(shop);
        let request = self.client.get(format!("{base}{path}")).query(query);
        Self::answer(request).await
    }

    pub(crate) fn address<'a>(&'a self, shop: &'a str) -> &'a str {
        self.stand_in.as_deref().unwrap_or(shop)
    }

    pub(crate) fn client(&self) -> &Client {
        &self.client
    }

    pub(crate) fn country(&self) -> &str {
        &self.country
    }

    async fn answer(request: reqwest::RequestBuilder) -> Result<Value> {
        Self::read(request.send_told().await.map_err(safe_http)?).await
    }

    pub(crate) async fn read(response: reqwest::Response) -> Result<Value> {
        let status = response.status();
        ensure!(
            status.is_success(),
            t!("wishes.shop_said", status = status.as_u16())
        );
        let bytes = bounded_response(response, LARGEST).await?;
        serde_json::from_slice(&bytes).context(t!("wishes.unknown_answer"))
    }

    /// `variables` always come with the country.
    async fn ask_epic(&self, query: &str, mut variables: Value) -> Result<Value> {
        let base = self.stand_in.as_deref().unwrap_or(EPIC_SHOP);
        variables["c"] = json!(self.country);
        let body = json!({ "query": format!("{EPIC_OFFER}{query}"), "variables": variables });
        let request = self.client.post(format!("{base}/graphql")).json(&body);
        let mut answer = Self::answer(request).await?;
        // An offer that is gone is an error beside the others.
        let catalog = answer["data"]["Catalog"].take();
        ensure!(catalog.is_object(), t!("wishes.unknown_answer"));
        Ok(catalog)
    }

    fn steam_language(&self) -> &'static str {
        self.language.steam_name()
    }

    /// The numbers and days of a public wish list. One that is private looks empty.
    pub async fn steam_list(&self, steam_id: &str) -> Result<Vec<(u64, i64)>> {
        ensure!(
            steam_id.len() == 17 && steam_id.bytes().all(|b| b.is_ascii_digit()),
            t!("wishes.no_steam_id")
        );
        let query = [("steamid", steam_id)];
        let answer = self
            .ask(API, "/IWishlistService/GetWishlist/v1/", &query)
            .await?;
        ensure!(answer["response"].is_object(), t!("wishes.unknown_answer"));
        let items = answer["response"]["items"].as_array();
        Ok((items.into_iter().flatten())
            .filter_map(|item| {
                let id = item["appid"].as_u64().filter(|id| *id > 0)?;
                Some((id, item["date_added"].as_i64().unwrap_or(0)))
            })
            .collect())
    }

    async fn steam_currency(&self, priced: u64) -> Result<String> {
        let known = |known: &Mutex<Option<String>>| {
            (known.lock().unwrap_or_else(PoisonError::into_inner)).clone()
        };
        if let Some(currency) = known(&self.currency) {
            return Ok(currency);
        }
        let id = priced.to_string();
        let query = [
            ("appids", id.as_str()),
            ("filters", "price_overview"),
            ("cc", &self.country),
        ];
        let answer = self.ask(STEAM, "/api/appdetails", &query).await?;
        let currency = answer[&id]["data"]["price_overview"]["currency"].as_str();
        let currency = currency
            .filter(|code| is_currency(code))
            .context(t!("wishes.unknown_answer"))?
            .to_owned();
        *self.currency.lock().unwrap_or_else(PoisonError::into_inner) = Some(currency.clone());
        Ok(currency)
    }

    fn steam_details(&self) -> Value {
        json!({
            "context": { "language": self.steam_language(), "country_code": self.country },
            "data_request": {
                "include_release": true, "include_basic_info": true, "include_assets": true
            },
        })
    }

    /// What Steam says about these games. Those that it does not sell or show are left out.
    pub async fn steam(&self, ids: &[u64]) -> Result<Vec<Item>> {
        let mut found = Vec::new();
        for (at, asked) in ids.chunks(AT_ONCE).enumerate() {
            if at > 0 {
                tokio::time::sleep(PAUSE).await;
            }
            let ids: Vec<_> = asked.iter().map(|id| json!({ "appid": id })).collect();
            let mut question = self.steam_details();
            question["ids"] = json!(ids);
            let question = question.to_string();
            let query = [("input_json", question.as_str())];
            let answer = self
                .ask(API, "/IStoreBrowseService/GetItems/v1/", &query)
                .await?;
            ensure!(answer["response"].is_object(), t!("wishes.unknown_answer"));
            found.extend(self.steam_items(&answer, Some(asked)).await?);
        }
        Ok(found)
    }

    async fn steam_items(&self, answer: &Value, asked: Option<&[u64]>) -> Result<Vec<Item>> {
        let items = answer["response"]["store_items"].as_array();
        let items: Vec<_> = (items.into_iter().flatten())
            .filter(|item| {
                let is_shown = item["visible"].as_bool() == Some(true);
                let is_asked = |id: u64| asked.is_none_or(|asked| asked.contains(&id));
                item["success"].as_u64() == Some(1)
                    && is_shown
                    && item["appid"].as_u64().is_some_and(is_asked)
            })
            .collect();
        let priced = (items.iter())
            .find(|item| item["best_purchase_option"]["final_price_in_cents"].is_string());
        let currency = match priced.and_then(|item| item["appid"].as_u64()) {
            Some(id) => self.steam_currency(id).await?,
            None => String::new(),
        };
        let items = items.into_iter();
        Ok(items
            .filter_map(|item| steam_item(item, &currency))
            .collect())
    }

    /// Prices at GOG, in this money if GOG takes it. A game without one is not sold.
    pub async fn gog(&self, ids: &[u64], currency: Option<&str>) -> Result<HashMap<u64, Offer>> {
        // What Steam just said counts more than what was known before.
        let known = self.known_currency();
        let currency = known.as_deref().or(currency);
        let mut found = HashMap::new();
        for (at, ids) in ids.chunks(AT_ONCE).enumerate() {
            if at > 0 {
                tokio::time::sleep(PAUSE).await;
            }
            let ids: Vec<_> = ids.iter().map(u64::to_string).collect();
            let ids = ids.join(",");
            let query = [("ids", ids.as_str()), ("countryCode", &self.country)];
            let answer = self.ask(GOG_API, "/products/prices", &query).await?;
            let items = answer["_embedded"]["items"].as_array();
            for item in items.context(t!("wishes.unknown_answer"))? {
                let embedded = &item["_embedded"];
                let Some(id) = embedded["product"]["id"].as_u64() else {
                    continue;
                };
                let offers = embedded["prices"].as_array().into_iter().flatten();
                let offers: Vec<_> = offers.filter_map(gog_offer).collect();
                let wanted = (offers.iter())
                    .find(|offer| Some(offer.now.currency.as_str()) == currency)
                    .or(offers.first());
                if let Some(offer) = wanted {
                    found.insert(id, offer.clone());
                }
            }
        }
        Ok(found)
    }

    async fn search_steam(&self, words: &str) -> Result<Vec<Item>> {
        let query = [
            ("term", words),
            ("l", self.steam_language()),
            ("cc", &self.country),
        ];
        let answer = self.ask(STEAM, "/api/storesearch/", &query).await?;
        let items = answer["items"].as_array();
        let ids: Vec<_> = (items.context(t!("wishes.unknown_answer"))?.iter())
            .filter(|item| item["type"].as_str() == Some("app"))
            .filter_map(|item| item["id"].as_u64())
            .take(FOUND)
            .collect();
        let mut items = self.steam(&ids).await?;
        // In the order of the search.
        items.sort_by_key(|item| ids.iter().position(|id| id.to_string() == item.id));
        Ok(items)
    }

    async fn search_gog(&self, words: &str, currency: Option<&str>) -> Result<Vec<Item>> {
        // Signs have a meaning of their own there, or keep a title from being found.
        let words = words.replace(|c: char| !c.is_alphanumeric() && c != '\'', " ");
        let words: Vec<_> = words.split_whitespace().collect();
        let like = format!("like:{}", words.join(" "));
        let question = [("query", like.as_str()), ("order", "desc:score")];
        self.gog_list(&question, FOUND, currency).await
    }

    async fn gog_list(
        &self,
        question: &[(&str, &str)],
        limit: usize,
        currency: Option<&str>,
    ) -> Result<Vec<Item>> {
        let limit = limit.to_string();
        let mut query = vec![
            ("limit", limit.as_str()),
            // Some games are only sold as a pack there.
            ("productType", "in:game,pack"),
            ("countryCode", &self.country),
            ("currencyCode", currency.unwrap_or("USD")),
            ("locale", "en-US"),
        ];
        query.extend(question);
        let answer = self.ask(GOG_LIST, "/v1/catalog", &query).await?;
        let products = answer["products"].as_array();
        let mut items: Vec<_> = (products.context(t!("wishes.unknown_answer"))?.iter())
            .filter_map(gog_item)
            .collect();
        let ids: Vec<u64> = items.iter().filter_map(|i| i.id.parse().ok()).collect();
        if !ids.is_empty() {
            let mut prices = self.gog(&ids, currency).await?;
            for item in &mut items {
                item.offer = item.id.parse().ok().and_then(|id| prices.remove(&id));
            }
        }
        Ok(items)
    }

    /// `question` is what is asked of the list of Epic's shop.
    async fn epic_list(&self, mut variables: Value) -> Result<Vec<Item>> {
        const QUERY: &str = "query s($c:String!,$l:String,$k:String,$sale:Boolean,$by:String,\
            $n:Int,$from:Int){Catalog{searchStore(country:$c,locale:$l,keywords:$k,onSale:$sale,\
            sortBy:$by,sortDir:\"DESC\",count:$n,start:$from,category:\"games/edition/base\")\
            {elements{...O}}}}";
        variables["l"] = json!(self.language.code());
        let answer = self.ask_epic(QUERY, variables).await?;
        let items = answer["searchStore"]["elements"].as_array();
        let items = items.context(t!("wishes.unknown_answer"))?;
        Ok(items.iter().filter_map(epic_item).collect())
    }

    /// What Epic says about these offers. Those that are gone are left out.
    pub async fn epic(&self, ids: &[String]) -> Result<Vec<Item>> {
        let ids: Vec<_> = (ids.iter())
            .filter_map(|id| id.split_once(':'))
            .filter(|(space, id)| is_slug(space) && is_slug(id))
            .collect();
        let mut found = Vec::new();
        for (at, ids) in ids.chunks(EPIC_AT_ONCE).enumerate() {
            if at > 0 {
                tokio::time::sleep(PAUSE).await;
            }
            let asked = ids.iter().enumerate().map(|(at, (space, id))| {
                format!("a{at}:catalogOffer(namespace:\"{space}\",id:\"{id}\"){{...O}}")
            });
            let asked: Vec<_> = asked.collect();
            let query = format!("query p($c:String!){{Catalog{{{}}}}}", asked.join(" "));
            let answer = self.ask_epic(&query, json!({})).await?;
            let offers = answer.as_object().into_iter().flat_map(|all| all.values());
            found.extend(offers.filter_map(epic_item));
        }
        Ok(found)
    }

    /// Discounted games of one shop, beginning after the first `from`: those that many buy, and
    /// at Epic, which does not tell that, the larger ones first.
    pub async fn deals(
        &self,
        shop: Shop,
        from: usize,
        currency: Option<&str>,
    ) -> Result<Vec<Item>> {
        match shop {
            Shop::Steam => {
                const MOST_BOUGHT: u32 = 11;
                let mut question = self.steam_details();
                question["query"] = json!({
                    "start": from, "count": PAGE, "sort": MOST_BOUGHT,
                    "filters": {
                        "released_only": true,
                        "type_filters": { "include_games": true },
                        "price_filters": {
                            "exclude_free_items": true, "min_discount_percent": 10
                        },
                    },
                });
                let question = question.to_string();
                let query = [("input_json", question.as_str())];
                let path = "/IStoreQueryService/Query/v1/";
                let answer = self.ask(API, path, &query).await?;
                ensure!(answer["response"].is_object(), t!("wishes.unknown_answer"));
                let mut items = self.steam_items(&answer, None).await?;
                // Steam shows games that are only for adults to nobody who did not ask for them.
                let shown = answer["response"]["store_items"].as_array();
                let is_hidden = |item: &Value| {
                    let marks = item["content_descriptorids"].as_array();
                    (marks.into_iter().flatten())
                        .any(|mark| mark.as_u64().is_some_and(|m| ONLY_FOR_ADULTS.contains(&m)))
                };
                let hidden: Vec<_> = (shown.into_iter().flatten())
                    .filter(|item| is_hidden(item))
                    .filter_map(|item| item["appid"].as_u64())
                    .map(|id| id.to_string())
                    .collect();
                items.retain(|item| !hidden.contains(&item.id));
                Ok(items)
            }
            Shop::Gog => {
                let page = (from / PAGE + 1).to_string();
                let question = [
                    ("page", page.as_str()),
                    ("discounted", "eq:true"),
                    ("order", "desc:trending"),
                ];
                self.gog_list(&question, PAGE, currency).await
            }
            Shop::Epic => {
                let question = json!({
                    "sale": true, "by": "currentPrice", "n": PAGE, "from": from
                });
                self.epic_list(question).await
            }
        }
    }

    fn known_currency(&self) -> Option<String> {
        (self.currency.lock().unwrap_or_else(PoisonError::into_inner)).clone()
    }

    /// Looks in all shops. One that does not answer does not keep the others back.
    pub async fn search(&self, words: &str) -> Result<Vec<Vec<Item>>> {
        // GOG is asked last: only then it is known in which money.
        let (steam, epic) = tokio::join!(
            self.search_steam(words),
            self.epic_list(json!({ "k": words, "n": FOUND }))
        );
        let currency = self.known_currency();
        let gog = self.search_gog(words, currency.as_deref()).await;
        let mut found = Vec::new();
        let mut trouble = None;
        for answer in [steam, gog, epic] {
            match answer {
                Ok(items) => found.push(items),
                Err(error) => {
                    tracing::warn!(error = %format!("{error:#}"), "A shop could not be searched");
                    trouble.get_or_insert(error);
                }
            }
        }
        match trouble {
            Some(error) if found.is_empty() => Err(error),
            _ => Ok(together(found)),
        }
    }

    /// The same game in another shop: only one with this title and maker.
    pub async fn same_at(
        &self,
        shop: Shop,
        title: &str,
        makers: &[String],
        currency: Option<&str>,
    ) -> Result<Option<Item>> {
        tokio::time::sleep(PAUSE).await;
        let found = match shop {
            Shop::Steam => self.search_steam(title).await?,
            Shop::Gog => self.search_gog(title, currency).await?,
            Shop::Epic => self.epic_list(json!({ "k": title, "n": FOUND })).await?,
        };
        Ok(found.into_iter().find(|item| item.is_same(title, makers)))
    }

    /// What a shop gives away now or next.
    pub async fn gifts(&self, giver: Giver, now: i64) -> Result<Vec<Gift>> {
        match giver {
            Giver::Epic => self.epic_gifts(now).await,
            Giver::Gog => self.gog_gift(now).await,
            Giver::Prime => self.prime_gifts(now).await,
        }
    }

    /// GOG shows its gift on its first page, in a part of its own.
    async fn gog_gift(&self, now: i64) -> Result<Vec<Gift>> {
        let query = [
            ("locale", "en-US"),
            ("countryCode", self.country.as_str()),
            ("currencyCode", "USD"),
        ];
        let page = self.ask(GOG_PARTS, GOG_FIRST_PAGE, &query).await?;
        let parts = page["sections"].as_array();
        let parts = parts.context(t!("wishes.unknown_answer"))?;
        let part = (parts.iter())
            .find(|part| part["sectionType"].as_str() == Some("GIVEAWAY_SECTION"))
            .and_then(|part| part["sectionId"].as_str())
            .filter(|id| is_slug(id));
        // Most of the time there is none.
        let Some(part) = part else {
            return Ok(Vec::new());
        };
        let path = format!("{GOG_FIRST_PAGE}/sections/{part}");
        let part = self.ask(GOG_PARTS, &path, &query).await?;
        Ok(gog_gift(&part["properties"], now).into_iter().collect())
    }

    /// Amazon has no list for others; this one is made by the free project LootScraper.
    async fn prime_gifts(&self, now: i64) -> Result<Vec<Gift>> {
        let base = self.address(PRIME_LIST);
        let request = self.client.get(format!("{base}{PRIME_FEED}"));
        let response = request.send_told().await.map_err(safe_http)?;
        let status = response.status();
        ensure!(
            status.is_success(),
            t!("wishes.shop_said", status = status.as_u16())
        );
        let feed = bounded_response(response, LARGEST).await?;
        let feed = std::str::from_utf8(&feed).context(t!("wishes.unknown_answer"))?;
        prime_gifts(feed, now)
    }

    async fn epic_gifts(&self, now: i64) -> Result<Vec<Gift>> {
        let query = [
            ("locale", self.language.code()),
            ("country", self.country.as_str()),
            ("allowCountries", self.country.as_str()),
        ];
        let answer = self.ask(EPIC, "/freeGamesPromotions", &query).await?;
        let items = answer["data"]["Catalog"]["searchStore"]["elements"].as_array();
        let items = items.context(t!("wishes.unknown_answer"))?;
        let mut gifts: Vec<_> = (items.iter()).filter_map(|item| gift(item, now)).collect();
        gifts.sort_by_key(|gift| gift.from);
        Ok(gifts)
    }
}

pub fn is_country(code: &str) -> bool {
    code.len() == 2 && code.bytes().all(|b| b.is_ascii_uppercase())
}

fn is_currency(code: &str) -> bool {
    code.len() == 3 && code.bytes().all(|b| b.is_ascii_uppercase())
}

fn text(value: &Value) -> Option<String> {
    let text = value.as_str()?.trim();
    (!text.is_empty() && text.len() <= 512).then(|| text.to_owned())
}

fn cents(value: &Value) -> Option<i64> {
    let cents = value.as_str()?.parse::<i64>().ok()?;
    (0..=100_000_000_000).contains(&cents).then_some(cents)
}

fn steam_item(item: &Value, currency: &str) -> Option<Item> {
    let id = item["appid"].as_u64().filter(|id| *id > 0)?;
    let option = &item["best_purchase_option"];
    let offer = |now, usual, until, currency: &str| Offer {
        shop: Shop::Steam,
        now: Money::new(now, currency),
        usual,
        until,
    };
    let soon = item["release"]["is_coming_soon"].as_bool() == Some(true);
    let offer = match cents(&option["final_price_in_cents"]) {
        Some(now) if !currency.is_empty() => {
            // Without a discount Steam leaves the usual price out.
            let usual = cents(&option["original_price_in_cents"]).unwrap_or(now);
            let ends = option["active_discounts"].as_array().into_iter().flatten();
            let until = ends.filter_map(|d| d["discount_end_date"].as_i64()).min();
            Some(offer(now, usual.max(now), until, currency))
        }
        _ if item["is_free"].as_bool() == Some(true) && !soon => Some(offer(0, 0, None, "")),
        _ => None,
    };
    let assets = &item["assets"];
    let picture = (assets["asset_url_format"].as_str())
        .zip(assets["header"].as_str())
        .filter(|(form, _)| form.contains("${FILENAME}"))
        .map(|(form, file)| {
            let path = form.replace("${FILENAME}", file);
            format!("https://shared.akamai.steamstatic.com/store_item_assets/{path}")
        });
    let makers = item["basic_info"]["developers"].as_array();
    Some(Item {
        shop: Shop::Steam,
        id: id.to_string(),
        title: text(&item["name"])?,
        makers: (makers.into_iter().flatten())
            .filter_map(|maker| text(&maker["name"]))
            .take(16)
            .collect(),
        picture,
        page: String::new(),
        soon,
        due: soon.then(|| steam_due(&item["release"])).flatten(),
        offer,
    })
}

/// Steam says how much of the date is meant: a game for "2027" has one in it, too.
fn steam_due(release: &Value) -> Option<Due> {
    let exact = match release["coming_soon_display"].as_str()? {
        "date_full" => Exact::Day,
        "date_month" => Exact::Month,
        "date_quarter" => Exact::Quarter,
        "date_year" => Exact::Year,
        _ => return None,
    };
    let seconds = (release["steam_release_date"].as_i64()).filter(|at| *at > 0)?;
    let day = Day::try_from(seconds.div_euclid(86_400)).ok()?;
    Some(Due { day, exact })
}

fn gog_item(product: &Value) -> Option<Item> {
    let id = &product["id"];
    let id = (id.as_u64()).or_else(|| id.as_str()?.parse().ok());
    let makers = product["developers"].as_array();
    let page = product["storeLink"].as_str().unwrap_or_default();
    let page = page.trim_end_matches('/').rsplit('/').next();
    Some(Item {
        shop: Shop::Gog,
        id: id.filter(|id| *id > 0)?.to_string(),
        title: text(&product["title"])?,
        makers: (makers.into_iter().flatten())
            .filter_map(text)
            .take(16)
            .collect(),
        picture: text(&product["coverHorizontal"]),
        page: page.filter(|page| is_slug(page))?.to_owned(),
        soon: matches!(product["productState"].as_str(), Some("coming-soon")),
        due: product["releaseDate"].as_str().and_then(|text| {
            // `2027.03.01`
            let mut parts = text.split(['.', '-']).map(|part| part.parse::<u32>().ok());
            let mut next = || parts.next().flatten();
            let (year, month, of_month) = (next()?, next()?, next()?);
            let is_right = (1..=12).contains(&month) && (1..=31).contains(&of_month);
            is_right.then(|| Due {
                day: day(year as i32, month, of_month),
                exact: Exact::Day,
            })
        }),
        offer: None,
    })
}

/// `5159 TRY`, always in hundredths.
fn gog_money(value: &Value) -> Option<Money> {
    let (amount, currency) = value.as_str()?.split_once(' ')?;
    let amount = amount.parse::<i64>().ok().filter(|amount| *amount >= 0)?;
    is_currency(currency).then(|| Money::new(amount, currency))
}

fn gog_offer(price: &Value) -> Option<Offer> {
    let now = gog_money(&price["finalPrice"])?;
    let usual = gog_money(&price["basePrice"]).filter(|usual| usual.currency == now.currency);
    Some(Offer {
        shop: Shop::Gog,
        usual: usual.map_or(now.amount, |usual| usual.amount.max(now.amount)),
        now,
        until: None,
    })
}

/// `2026-12-29T16:00:00.000Z` in seconds.
pub(crate) fn seconds_of(time: &str) -> Option<i64> {
    let number = |range: std::ops::Range<usize>| time.get(range)?.parse::<u32>().ok();
    let year = i32::try_from(number(0..4)?).ok()?;
    let (month, of_month) = (number(5..7)?, number(8..10)?);
    let clock = (number(11..13)?, number(14..16)?, number(17..19)?);
    let is_right = (1..=12).contains(&month) && (1..=31).contains(&of_month) && clock.0 < 24;
    let seconds = clock.0 * 3600 + clock.1 * 60 + clock.2;
    is_right.then(|| i64::from(day(year, month, of_month)) * 86_400 + i64::from(seconds))
}

/// The end of the address of the page of an offer.
fn epic_page(item: &Value) -> Option<String> {
    let own = item["productSlug"].as_str();
    let slugs = [
        item["offerMappings"][0]["pageSlug"].as_str(),
        item["catalogNs"]["mappings"][0]["pageSlug"].as_str(),
        own.map(|slug| slug.trim_end_matches("/home")),
    ];
    (slugs.into_iter().flatten())
        .find(|slug| is_slug(slug))
        .map(str::to_owned)
}

fn epic_picture(item: &Value) -> Option<String> {
    let pictures = item["keyImages"].as_array();
    let picture = |kind: &str| {
        (pictures.into_iter().flatten())
            .find(|picture| picture["type"].as_str() == Some(kind))
            .and_then(|picture| text(&picture["url"]))
    };
    picture("OfferImageWide").or_else(|| picture("DieselStoreFrontWide"))
}

fn epic_item(item: &Value) -> Option<Item> {
    let (space, id) = (item["namespace"].as_str()?, item["id"].as_str()?);
    let is_known = is_slug(space) && is_slug(id);
    let price = &item["price"]["totalPrice"];
    let currency = price["currencyCode"].as_str().filter(|c| is_currency(c));
    // Money without hundredths is told in whole ones there.
    let decimals = price["currencyInfo"]["decimals"].as_u64().unwrap_or(2);
    let hundredths = |value: &Value| {
        let value = value
            .as_i64()
            .filter(|v| (0..100_000_000_000).contains(v))?;
        match decimals {
            0 => Some(value * 100),
            1 => Some(value * 10),
            2 => Some(value),
            _ => None,
        }
    };
    let now = hundredths(&price["discountPrice"]);
    let usual = hundredths(&price["originalPrice"]);
    let rules = item["price"]["lineOffers"].as_array().into_iter().flatten();
    let rules = rules.filter_map(|line| line["appliedRules"].as_array());
    let until = (rules.flatten())
        .filter_map(|rule| seconds_of(rule["endDate"].as_str()?))
        .min();
    // What cannot be bought yet costs nothing there. Years after 2090 stand for no date.
    let released = item["releaseDate"].as_str().and_then(seconds_of);
    let today = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let today = today.map_or(0, |time| time.as_secs() as i64);
    let soon = usual == Some(0) && released.is_some_and(|at| at > today);
    let offer =
        (now.zip(usual).zip(currency).filter(|_| !soon)).map(|((now, usual), money)| Offer {
            shop: Shop::Epic,
            now: Money::new(now, money),
            usual: usual.max(now),
            until: until.filter(|_| usual > now),
        });
    let due = (released.filter(|_| soon))
        .and_then(|at| Day::try_from(at.div_euclid(86_400)).ok())
        .filter(|at| *at < day(2090, 1, 1))
        .map(|day| Due {
            day,
            exact: Exact::Day,
        });
    let makers = [&item["developerDisplayName"], &item["seller"]["name"]];
    Some(Item {
        shop: Shop::Epic,
        id: is_known.then(|| format!("{space}:{id}"))?,
        title: text(&item["title"])?,
        makers: makers.into_iter().filter_map(text).collect(),
        picture: epic_picture(item),
        page: epic_page(item).unwrap_or_default(),
        soon,
        due,
        offer,
    })
}

fn gog_gift(part: &Value, now: i64) -> Option<Gift> {
    let (until, product) = (part["endDate"].as_str()?, &part["product"]);
    let until = with_offset(until).filter(|until| *until > now)?;
    Some(Gift {
        giver: Giver::Gog,
        title: text(&product["title"])?,
        picture: text(&product["coverHorizontal"]),
        // It is claimed on the first page, not on that of the game.
        page: "https://www.gog.com/#giveaway".into(),
        from: 0,
        until,
    })
}

/// A time such as `2027-01-02T16:00:59.000+02:00`.
fn with_offset(time: &str) -> Option<i64> {
    let at = seconds_of(time)?;
    let rest = time.get(19..)?;
    let Some(sign) = rest.find(['+', '-']) else {
        return Some(at);
    };
    let (hours, minutes) = rest.get(sign + 1..)?.split_once(':')?;
    let ahead = hours.parse::<i64>().ok()? * 3600 + minutes.parse::<i64>().ok()? * 60;
    Some(if rest[sign..].starts_with('+') {
        at - ahead
    } else {
        at + ahead
    })
}

fn prime_gifts(feed: &str, now: i64) -> Result<Vec<Gift>> {
    let feed = roxmltree::Document::parse(feed)
        .ok()
        .context(t!("wishes.unknown_answer"))?;
    let entries = (feed.descendants()).filter(|node| node.has_tag_name((ATOM, "entry")));
    let mut gifts: Vec<_> = (entries.filter_map(|entry| prime_gift(entry, now))).collect();
    // What is over first is claimed first.
    gifts.sort_by_key(|gift| gift.until);
    gifts.truncate(MOST_GIFTS);
    Ok(gifts)
}

fn prime_gift(entry: roxmltree::Node, now: i64) -> Option<Gift> {
    let part = |name| {
        let mut parts = entry.children();
        parts.find(|node| node.has_tag_name((ATOM, name)))
    };
    // "Amazon Prime (Game, PC) - Boxes"
    let (_, title) = part("title")?.text()?.split_once(" - ")?;
    // The days are only in the words: a line for each, such as "Offer valid to: 2027-01-06 00:00".
    let time = |name: &str| {
        (entry.descendants())
            .filter(|node| node.tag_name().name() == "li")
            .find_map(|line| {
                let words: String = (line.descendants())
                    .filter(|node| node.is_text())
                    .filter_map(|node| node.text())
                    .collect();
                seconds_of(&format!("{}:00", words.trim().strip_prefix(name)?.trim()))
            })
    };
    let until = time("Offer valid to:").filter(|until| *until > now)?;
    let picture = (entry.descendants())
        .find(|node| node.tag_name().name() == "img")
        .and_then(|node| node.attribute("src"));
    let page = part("link").and_then(|link| reqwest::Url::parse(link.attribute("href")?).ok());
    let page = page.filter(|page| {
        page.scheme() == "https"
            && matches!(
                page.host_str(),
                Some("luna.amazon.com" | "gaming.amazon.com")
            )
    });
    Some(Gift {
        giver: Giver::Prime,
        title: text(&Value::from(title))?,
        picture: picture.map(str::to_owned),
        page: page.map_or_else(
            || "https://luna.amazon.com/claims/home".into(),
            |mut page| {
                // Without the marks that tell Amazon where somebody came from.
                page.set_query(None);
                page.set_fragment(None);
                page.into()
            },
        ),
        from: time("Offer valid from:").unwrap_or(0),
        until,
    })
}

fn gift(item: &Value, now: i64) -> Option<Gift> {
    let promotions = &item["promotions"];
    let times = ["promotionalOffers", "upcomingPromotionalOffers"].into_iter();
    let times = times
        .filter_map(|when| promotions[when].as_array())
        .flatten()
        .filter_map(|group| group["promotionalOffers"].as_array())
        .flatten()
        // Nothing of the price is left.
        .filter(|offer| offer["discountSetting"]["discountPercentage"].as_i64() == Some(0))
        .filter_map(|offer| {
            let from = seconds_of(offer["startDate"].as_str()?)?;
            Some((from, seconds_of(offer["endDate"].as_str()?)?))
        });
    let (from, until) = times.filter(|(_, until)| *until > now).min()?;
    Some(Gift {
        giver: Giver::Epic,
        title: text(&item["title"])?,
        picture: epic_picture(item),
        // What is still a secret has no page yet.
        page: match epic_page(item) {
            Some(slug) => format!("https://store.epicgames.com/p/{slug}"),
            None => "https://store.epicgames.com/free-games".into(),
        },
        from,
        until,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        sync::Arc,
    };

    pub type Asked = Arc<Mutex<Vec<String>>>;

    /// Answers with the first body whose name is in the question.
    pub fn serve(answers: Vec<(&'static str, Value)>) -> Result<(Shops, Asked)> {
        let server = TcpListener::bind("127.0.0.1:0")?;
        let address = format!("http://{}", server.local_addr()?);
        let asked = Asked::default();
        let notes = asked.clone();
        std::thread::spawn(move || {
            for stream in server.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut request = [0; 16_384];
                let length = stream.read(&mut request).unwrap_or(0);
                let request = String::from_utf8_lossy(&request[..length]).into_owned();
                let path = request.split(' ').nth(1).unwrap_or_default().to_owned();
                let found = answers.iter().find(|(name, _)| path.contains(name));
                if let Ok(mut notes) = notes.lock() {
                    notes.push(path);
                }
                let (status, body) = match found {
                    Some((_, body)) => (200, body.to_string()),
                    None => (404, String::new()),
                };
                let head = format!(
                    "HTTP/1.1 {status} Test\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(&[head.as_bytes(), body.as_bytes()].concat());
            }
        });
        Ok((Shops::at(Some(address), "TR", Language::Turkish)?, asked))
    }

    fn steam_answers() -> Vec<(&'static str, Value)> {
        let game = |id: u64, name: &str, more: Value| {
            let mut game = json!({
                "appid": id, "success": 1, "visible": true, "name": name,
                "basic_info": { "developers": [{ "name": "Paper Team" }] },
                "assets": {
                    "asset_url_format": format!("steam/apps/{id}/${{FILENAME}}?t=5"),
                    "header": "ab/header.jpg"
                },
            });
            if let (Some(game), Some(more)) = (game.as_object_mut(), more.as_object()) {
                game.extend(more.clone());
            }
            game
        };
        let sale = json!({ "best_purchase_option": {
            "final_price_in_cents": "206", "original_price_in_cents": "825",
            "active_discounts": [{ "discount_end_date": 1_799_085_600 }]
        }});
        let usual = json!({ "best_purchase_option": { "final_price_in_cents": "1999" } });
        vec![
            (
                "GetItems",
                json!({ "response": { "store_items": [
                    game(1, "Boxes", sale), game(2, "More Boxes", usual),
                    game(3, "Free Boxes", json!({ "is_free": true })),
                    game(4, "Next Boxes", json!({ "release": { "is_coming_soon": true } })),
                    { "appid": 0, "success": 15, "visible": false, "name": "" },
                ]}}),
            ),
            (
                "price_overview",
                json!({ "1": { "success": true, "data": {
                    "price_overview": { "currency": "USD" }
                }}}),
            ),
        ]
    }

    #[tokio::test]
    async fn steam_says_what_games_cost() -> Result<()> {
        let (shops, asked) = serve(steam_answers())?;
        let items = shops.steam(&[1, 2, 3, 4, 5]).await?;
        let short: Vec<_> = (items.iter())
            .map(|item| {
                let offer = item.offer.as_ref();
                let price = offer.map(|o| (o.now.amount, o.usual, o.percent()));
                (item.title.as_str(), price, item.soon)
            })
            .collect();
        let expected = [
            ("Boxes", Some((206, 825, 75)), false),
            ("More Boxes", Some((1999, 1999, 0)), false),
            ("Free Boxes", Some((0, 0, 0)), false),
            ("Next Boxes", None, true),
        ];
        assert_eq!(short, expected);
        let first = items[0].offer.as_ref().context("no price")?;
        assert_eq!(
            (first.now.currency.as_str(), first.until),
            ("USD", Some(1_799_085_600))
        );
        let picture = "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1/ab/header.jpg?t=5";
        assert_eq!(items[0].picture.as_deref(), Some(picture));
        assert!(crate::asset_url(picture).is_ok());
        // The money of the country is asked for once.
        shops.steam(&[1]).await?;
        let asked = asked.lock().unwrap_or_else(PoisonError::into_inner);
        let count = asked
            .iter()
            .filter(|a| a.contains("price_overview"))
            .count();
        assert_eq!(count, 1);
        assert!(
            asked[0].contains("%22country_code%22%3A%22TR%22"),
            "{}",
            asked[0]
        );
        Ok(())
    }

    #[tokio::test]
    async fn the_shops_are_searched_and_put_together() -> Result<()> {
        let mut answers = steam_answers();
        let price = |id: u64| {
            json!({ "_embedded": { "product": { "id": id }, "prices": [
                { "currency": { "code": "TRY" }, "basePrice": "34399 TRY", "finalPrice": "5159 TRY" },
                { "currency": { "code": "USD" }, "basePrice": "749 USD", "finalPrice": "109 USD" },
            ]}})
        };
        let product = |id: &str, title: &str, page: &str| {
            json!({ "id": id, "title": title, "developers": ["Paper Team"],
                "storeLink": page, "productState": "default" })
        };
        answers.extend([
            (
                "storesearch",
                json!({ "items": [
                    { "type": "app", "id": 2 }, { "type": "sub", "id": 9 }, { "type": "app", "id": 1 },
                ]}),
            ),
            ("/products/prices", json!({ "_embedded": { "items": [price(70), price(71)] } })),
            (
                "/v1/catalog",
                json!({ "products": [
                    product("70", "BOXES", "https://www.gog.com/en/game/boxes"),
                    product("71", "Bags", "https://www.gog.com/en/game/bags"),
                    product("72", "Bad", "https://www.gog.com/en/game/a?b=c"),
                ]}),
            ),
        ]);
        let (shops, asked) = serve(answers)?;
        let found = shops.search("boxes: more").await?;
        let short: Vec<Vec<_>> = (found.iter())
            .map(|items| {
                items
                    .iter()
                    .map(|item| (item.shop, item.id.as_str()))
                    .collect()
            })
            .collect();
        assert_eq!(short[0], [(Shop::Steam, "2")]);
        assert_eq!(short[1], [(Shop::Steam, "1"), (Shop::Gog, "70")]);
        assert_eq!(
            short.last().map(Vec::as_slice),
            Some(&[(Shop::Gog, "71")][..])
        );
        // GOG's price is taken in Steam's money.
        let offer = found[1][1].offer.as_ref().context("no price")?;
        assert_eq!((&offer.now, offer.usual), (&Money::new(109, "USD"), 749));
        assert!(
            (asked.lock().unwrap_or_else(PoisonError::into_inner).iter())
                .any(|a| a.contains("query=like%3Aboxes+more"))
        );
        let makers = ["Paper Team".to_owned()];
        assert!(
            shops
                .same_at(Shop::Gog, "Boxes", &makers, None)
                .await?
                .is_some()
        );
        assert!(
            shops
                .same_at(Shop::Gog, "Boxes", &["Glue".into()], None)
                .await?
                .is_none()
        );
        Ok(())
    }

    fn at_epic(id: &str, title: &str, price: Value, more: Value) -> Value {
        let mut offer = json!({
            "namespace": "space", "id": id, "title": title, "developerDisplayName": "Paper Team",
            "seller": { "name": "Glue Ltd" }, "releaseDate": "2020-01-01T00:00:00.000Z",
            "catalogNs": { "mappings": [{ "pageSlug": format!("{id}-page") }] },
            "keyImages": [{ "type": "OfferImageWide", "url": "https://cdn1.epicgames.com/a.jpg" }],
            "price": { "totalPrice": price, "lineOffers": [{ "appliedRules": [
                { "endDate": "2027-01-07T16:00:00.000Z" }
            ]}]},
        });
        if let (Some(offer), Some(more)) = (offer.as_object_mut(), more.as_object()) {
            offer.extend(more.clone());
        }
        offer
    }

    #[tokio::test]
    async fn epic_says_what_games_cost_in_its_own_money() -> Result<()> {
        let price = |now: i64, usual: i64, currency: &str, decimals: u64| {
            json!({ "discountPrice": now, "originalPrice": usual, "currencyCode": currency,
                "currencyInfo": { "decimals": decimals } })
        };
        let far = json!({ "releaseDate": "2099-01-01T00:00:00.000Z" });
        let (shops, _) = serve(vec![(
            "/graphql",
            // What is gone is an error beside the others.
            json!({ "errors": [{ "message": "not found" }], "data": { "Catalog": {
                "a0": at_epic("boxes", "Boxes", price(34_160, 48_800, "TRY", 2), json!({})),
                "a1": at_epic("bags", "Bags", price(2080, 2080, "JPY", 0), json!({})),
                "a2": at_epic("next", "Next", price(0, 0, "TRY", 2), far),
                "a3": null,
                "a4": at_epic("a?b", "Bad", price(1, 1, "TRY", 2), json!({})),
            }}}),
        )])?;
        let ids: Vec<_> = ["space:boxes", "space:bags", "bad", "a\"b:c"]
            .map(String::from)
            .into();
        let mut items = shops.epic(&ids).await?;
        items.sort_by(|a, b| a.id.cmp(&b.id));
        let short: Vec<_> = (items.iter())
            .map(|item| {
                let offer = item.offer.as_ref();
                let price = offer.map(|o| (o.now.clone(), o.percent(), o.until.is_some()));
                (item.id.as_str(), price, item.soon)
            })
            .collect();
        let expected = [
            (
                "space:bags",
                Some((Money::new(208_000, "JPY"), 0, false)),
                false,
            ),
            (
                "space:boxes",
                Some((Money::new(34_160, "TRY"), 30, true)),
                false,
            ),
            ("space:next", None, true),
        ];
        assert_eq!(short, expected);
        assert_eq!(items[1].page, "boxes-page");
        assert!(items[1].is_same("BOXES", &["Paper Team".into()]));
        // A shop that refuses is an error, not an empty answer.
        let (shops, _) = serve(vec![])?;
        assert!(shops.epic(&ids).await.is_err());
        assert!(shops.deals(Shop::Epic, 0, None).await.is_err());
        Ok(())
    }

    #[tokio::test]
    async fn sales_are_read_in_parts() -> Result<()> {
        let game = |id: u64, marks: Value| {
            json!({ "appid": id, "success": 1, "visible": true, "name": format!("Game {id}"),
            "content_descriptorids": marks,
            "best_purchase_option": {
                "final_price_in_cents": "500", "original_price_in_cents": "1000"
            }})
        };
        let mut answers = steam_answers();
        answers.push((
            "IStoreQueryService",
            json!({ "response": { "store_items": [game(1, json!([2, 5])), game(2, json!([1, 3]))] } }),
        ));
        let (shops, asked) = serve(answers)?;
        let items = shops.deals(Shop::Steam, 2 * PAGE, None).await?;
        let ids: Vec<_> = items.iter().map(|item| item.id.as_str()).collect();
        assert_eq!(ids, ["1"]);
        let asked = asked.lock().unwrap_or_else(PoisonError::into_inner);
        assert!(asked[0].contains("%22start%22%3A48"), "{}", asked[0]);
        Ok(())
    }

    #[tokio::test]
    async fn a_private_wish_list_looks_empty() -> Result<()> {
        let id = "70000000000000001";
        let (shops, _) = serve(vec![(
            "GetWishlist",
            json!({ "response": { "items": [
                { "appid": 1, "priority": 2, "date_added": 50 }, { "appid": 0 }, { "appid": 2 },
            ]}}),
        )])?;
        assert_eq!(shops.steam_list(id).await?, [(1, 50), (2, 0)]);
        assert!(shops.steam_list("x&y=1").await.is_err());
        let (shops, _) = serve(vec![("GetWishlist", json!({ "response": {} }))])?;
        assert!(shops.steam_list(id).await?.is_empty());
        let (shops, _) = serve(vec![("GetWishlist", json!([]))])?;
        assert!(shops.steam_list(id).await.is_err());
        Ok(())
    }

    #[tokio::test]
    async fn gifts_are_told_with_their_days() -> Result<()> {
        let offer = |from: &str, until: &str, left: i64| {
            json!([{ "promotionalOffers": [{
                "startDate": from, "endDate": until,
                "discountSetting": { "discountPercentage": left }
            }]}])
        };
        let (shops, _) = serve(vec![(
            "freeGamesPromotions",
            json!({ "data": { "Catalog": { "searchStore": { "elements": [
                { "title": "Secret", "offerMappings": [], "promotions": {
                    "promotionalOffers": [],
                    "upcomingPromotionalOffers":
                        offer("1970-01-03T00:00:00.000Z", "1970-01-04T00:00:00.000Z", 0) } },
                { "title": "Boxes", "productSlug": "boxes-1/home", "promotions": {
                    "promotionalOffers":
                        offer("1970-01-01T16:00:00.000Z", "1970-01-02T16:00:00.000Z", 0),
                    "upcomingPromotionalOffers": [] },
                  "keyImages": [{ "type": "OfferImageWide", "url": "https://cdn1.epicgames.com/a.png" }] },
                { "title": "Only cheaper", "productSlug": "cheap", "promotions": {
                    "promotionalOffers":
                        offer("1970-01-01T16:00:00.000Z", "1970-01-05T16:00:00.000Z", 20) } },
                { "title": "Over", "productSlug": "over", "promotions": {
                    "promotionalOffers":
                        offer("1970-01-01T00:00:00.000Z", "1970-01-01T00:00:05.000Z", 0) } },
                { "title": "Nothing", "promotions": null },
            ]}}}}),
        )])?;
        let gifts = shops.gifts(Giver::Epic, 60_000).await?;
        let short: Vec<_> = (gifts.iter())
            .map(|gift| {
                (
                    gift.title.as_str(),
                    gift.page.as_str(),
                    gift.from,
                    gift.until,
                )
            })
            .collect();
        let expected = [
            (
                "Boxes",
                "https://store.epicgames.com/p/boxes-1",
                57_600,
                144_000,
            ),
            (
                "Secret",
                "https://store.epicgames.com/free-games",
                172_800,
                259_200,
            ),
        ];
        assert_eq!(short, expected);
        let picture = gifts[0].picture.as_deref().context("no picture")?;
        assert!(crate::asset_url(picture).is_ok());
        Ok(())
    }

    /// Only reads public pages.
    #[tokio::test]
    #[ignore = "asks the real shops"]
    async fn the_real_shops_are_understood() -> Result<()> {
        let shops = Shops::at(None, "TR", Language::Turkish)?;
        let found = shops.search("cyberpunk 2077").await?;
        let both = found.iter().find(|items| items.len() == Shop::ALL.len());
        for items in &found {
            let line: Vec<_> = (items.iter())
                .map(|i| {
                    (
                        i.shop,
                        &i.title,
                        i.offer.as_ref().map(|o| (o.now.show(), o.percent())),
                    )
                })
                .collect();
            println!("{line:?}");
        }
        let both = both.context("no game in all shops")?;
        assert!(
            both.iter()
                .all(|item| item.offer.is_some() && item.picture.is_some())
        );
        for shop in Shop::ALL {
            for from in [0, PAGE] {
                let items = shops.deals(shop, from, None).await?;
                let titles: Vec<_> = items.iter().map(|item| item.title.as_str()).collect();
                println!("{shop:?} {from}: {titles:?}");
                assert!(
                    items
                        .iter()
                        .any(|i| i.offer.as_ref().is_some_and(|o| o.percent() > 0))
                );
            }
        }
        for giver in Giver::ALL {
            println!("{:?}", shops.gifts(giver, 1_798_000_000).await?);
        }
        Ok(())
    }

    #[tokio::test]
    async fn gog_gives_one_game_away_or_none() -> Result<()> {
        let page = json!({ "sections": [
            { "sectionId": "5fc1d634-cb15", "sectionType": "GIVEAWAY_SECTION" }
        ]});
        let gift = json!({ "properties": {
            "endDate": "1970-01-02T02:00:00.000+02:00",
            "product": { "title": "Boxes",
                "coverHorizontal": "https://images.gog-statics.com/ab.png" }
        }});
        let (shops, _) = serve(vec![("/sections/", gift), ("/v1/pages/2f", page)])?;
        let gifts = shops.gifts(Giver::Gog, 60).await?;
        assert_eq!((gifts.len(), gifts[0].until), (1, 86_400));
        assert_eq!(gifts[0].title, "Boxes");
        assert!(crate::asset_url(gifts[0].picture.as_deref().unwrap_or_default()).is_ok());
        assert!(shops.gifts(Giver::Gog, 86_400).await?.is_empty());
        let (shops, _) = serve(vec![("/v1/pages/2f", json!({ "sections": [] }))])?;
        assert!(shops.gifts(Giver::Gog, 60).await?.is_empty());
        Ok(())
    }

    #[test]
    fn the_list_for_prime_is_understood() -> Result<()> {
        let entry = |title: &str, until: &str, link: &str| {
            format!(
                r#"<entry><title>Amazon Prime (Game, PC) - {title}</title>
                <content type="xhtml"><div xmlns="http://www.w3.org/1999/xhtml">
                <img src="https://m.media-amazon.com/images/I/a.jpg" /><ul>
                <li><b>Offer valid from:</b> 1970-01-01 18:00</li>
                <li><b>Offer valid to:</b> {until}</li></ul></div></content>
                <link href="{link}"/></entry>"#
            )
        };
        let feed = format!(
            r#"<?xml version="1.0"?><feed xmlns="http://www.w3.org/2005/Atom">{}{}{}</feed>"#,
            entry(
                "Boxes - Second Part",
                "1970-01-03 00:00",
                "https://luna.amazon.com/claims/boxes/dp/a.b?ingress=amzn&amp;ref_=x"
            ),
            entry("Bags", "1970-01-02 00:00", "https://example.com/"),
            entry("Over", "1970-01-01 00:10", "https://luna.amazon.com/"),
        );
        let gifts = prime_gifts(&feed, 3600)?;
        let short: Vec<_> = (gifts.iter())
            .map(|gift| (gift.title.as_str(), gift.page.as_str(), gift.until))
            .collect();
        let expected = [
            ("Bags", "https://luna.amazon.com/claims/home", 86_400),
            (
                "Boxes - Second Part",
                "https://luna.amazon.com/claims/boxes/dp/a.b",
                172_800,
            ),
        ];
        assert_eq!(short, expected);
        assert_eq!(gifts[0].from, 64_800);
        assert!(crate::asset_url(gifts[0].picture.as_deref().unwrap_or_default()).is_ok());
        assert!(prime_gifts("no list", 0).is_err());
        Ok(())
    }
}
