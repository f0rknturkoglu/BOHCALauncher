//! Games the person would like to have, and what they cost in the shops.

use crate::{
    Game, Source,
    activity::{Day, date, day, month_name, written},
    i18n::{Language, language},
    t,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shop {
    Steam,
    Gog,
    Epic,
}

impl Shop {
    pub const ALL: [Self; 3] = [Self::Steam, Self::Gog, Self::Epic];

    pub const fn source(self) -> Source {
        match self {
            Self::Steam => Source::Steam,
            Self::Gog => Source::Gog,
            Self::Epic => Source::Epic,
        }
    }
    pub const fn name(self) -> &'static str {
        match self {
            Self::Steam => "Steam",
            Self::Gog => "GOG",
            Self::Epic => "Epic Games",
        }
    }
}

/// Always in hundredths, also for money that has none; the shops do the same.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Money {
    pub amount: i64,
    /// Its code, such as TRY.
    pub currency: String,
}

/// What one shop asks for a game now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    pub shop: Shop,
    pub now: Money,
    /// Without the discount, in the same currency.
    pub usual: i64,
    /// When the discount ends, if the shop tells.
    #[serde(default)]
    pub until: Option<i64>,
}

/// A game as one shop knows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub shop: Shop,
    /// Its number, or at Epic the space and the id of the offer with a colon between them.
    pub id: String,
    pub title: String,
    pub makers: Vec<String>,
    pub picture: Option<String>,
    /// The end of the address of its page.
    pub page: String,
    /// It cannot be bought yet.
    pub soon: bool,
    pub due: Option<Due>,
    pub offer: Option<Offer>,
}

/// How exactly the day is known on which a game comes out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Exact {
    Day,
    Month,
    Quarter,
    Year,
}

/// When a game comes out, as far as the shop says it. Only ever for one that is not out yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Due {
    /// The day itself, or any day of the month, quarter or year.
    pub day: Day,
    pub exact: Exact,
}

impl Due {
    /// In the words of the person's language.
    pub fn written(&self) -> String {
        let (year, month, _) = date(self.day);
        match self.exact {
            Exact::Day => written(self.day),
            Exact::Month => format!("{} {year}", month_name(month)),
            Exact::Quarter => t!("wishes.quarter", quarter = month.div_ceil(3), year = year),
            Exact::Year => year.to_string(),
        }
    }
    /// Nobody knows more before the last day of it, which is where it stands in a list.
    pub fn last_day(&self) -> Day {
        let (year, month, _) = date(self.day);
        let end_of = |month: u32| match month {
            ..=11 => day(year, month + 1, 1) - 1,
            _ => day(year + 1, 1, 1) - 1,
        };
        match self.exact {
            Exact::Day => self.day,
            Exact::Month => end_of(month),
            Exact::Quarter => end_of(month.div_ceil(3) * 3),
            Exact::Year => end_of(12),
        }
    }
}

/// A wished game that is not out yet stands in the calendar. Those without any date come last.
pub fn coming(wishes: &[Wish]) -> Vec<&Wish> {
    let mut coming: Vec<&Wish> = (wishes.iter()).filter(|w| w.soon && !w.dropped).collect();
    coming.sort_by_cached_key(|wish| {
        let day = wish.due.map_or(Day::MAX, |due| due.last_day());
        (day, crate::search::plain_words(&wish.title))
    });
    coming
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lowest {
    pub price: Money,
    pub shop: Shop,
    pub at: i64,
}

/// The lowest price that a game ever had anywhere, as IsThereAnyDeal knows it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Past {
    /// The name of the game there.
    pub id: String,
    pub price: Money,
    pub shop: String,
    pub at: i64,
}

impl Past {
    pub fn page(&self) -> String {
        format!("https://isthereanydeal.com/game/id:{}/", self.id)
    }
}

/// A change of the price at one shop. Without a price it stopped selling the game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PricePoint {
    pub at: i64,
    pub shop: u64,
    pub price: Option<Money>,
}

/// The lowest price at any shop within each of these spans, in the money of the newest change.
pub fn lowest_within(points: &[PricePoint], spans: &[(i64, i64)]) -> Vec<Option<Money>> {
    let mut points: Vec<_> = points.iter().collect();
    points.sort_by_key(|point| point.at);
    let money = (points.iter().rev()).find_map(|point| Some(&point.price.as_ref()?.currency));
    spans
        .iter()
        .map(|(from, until)| {
            // What each shop asked when it began, and every change within.
            let mut before: HashMap<u64, Option<&Money>> = HashMap::new();
            for point in points.iter().filter(|point| point.at <= *from) {
                before.insert(point.shop, point.price.as_ref());
            }
            let within = points.iter().filter(|p| p.at > *from && p.at < *until);
            (before.into_values())
                .chain(within.map(|point| point.price.as_ref()))
                .flatten()
                .filter(|price| Some(&price.currency) == money)
                .min_by_key(|price| price.amount)
                .cloned()
        })
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wish {
    pub id: String,
    pub title: String,
    pub makers: Vec<String>,
    pub steam: Option<u64>,
    pub gog: Option<u64>,
    pub gog_page: String,
    pub epic: Option<String>,
    pub epic_page: String,
    pub picture: Option<String>,
    pub added_at: i64,
    /// It is on the wish list at Steam.
    pub from_steam: bool,
    /// Taken off here. Kept, so that the list at Steam does not bring it back.
    pub dropped: bool,
    pub target: Option<Money>,
    pub soon: bool,
    pub due: Option<Due>,
    /// It was not out yet when BOHCA last looked, so its coming out is news.
    pub awaited: bool,
    pub offers: Vec<Offer>,
    /// The lowest price that BOHCA saw.
    pub lowest: Option<Lowest>,
    /// The lowest that it ever was, and when that was asked for.
    pub past: Option<Past>,
    pub past_at: Option<i64>,
    /// The prices that the person was told of last, one for each money.
    pub told: Vec<Money>,
    /// The end of the discount that the person was told is near.
    pub told_end: Option<i64>,
    pub read_at: Option<i64>,
    /// When the other shops were last searched for it.
    pub matched_at: Option<i64>,
}

/// What the PCs of one person tell each other about a wish. Prices are read by each itself.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SharedWish {
    pub title: String,
    pub makers: Vec<String>,
    pub steam: Option<u64>,
    pub gog: Option<u64>,
    pub gog_page: String,
    pub epic: Option<String>,
    pub epic_page: String,
    pub picture: Option<String>,
    pub added_at: i64,
    pub dropped: bool,
    pub target: Option<Money>,
}

/// Who gives games away.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Giver {
    Epic,
    Gog,
    /// Only for members of Amazon Prime.
    Prime,
}

impl Giver {
    pub const ALL: [Self; 3] = [Self::Epic, Self::Gog, Self::Prime];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Epic => "Epic Games",
            Self::Gog => "GOG",
            Self::Prime => "Amazon Prime",
        }
    }
}

/// A game that is given away.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gift {
    pub giver: Giver,
    pub title: String,
    pub picture: Option<String>,
    pub page: String,
    pub from: i64,
    pub until: i64,
}

/// A price worth telling the person about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deal {
    pub title: String,
    pub offer: Offer,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Order {
    #[default]
    Discount,
    Price,
    Title,
    Added,
}

/// Prices are read twice a day, so that the last reading before the end is never too late.
pub const SOON_OVER: i64 = 36 * 60 * 60;

/// Only letters and digits, so that signs and spaces make no difference.
pub fn title_key(title: &str) -> String {
    (title.chars().filter(|c| c.is_alphanumeric()))
        .flat_map(char::to_lowercase)
        .collect()
}

fn hundredths_unused(currency: &str) -> bool {
    const WHOLE: [&str; 9] = [
        "JPY", "KRW", "VND", "IDR", "CLP", "COP", "CRC", "UYU", "KZT",
    ];
    WHOLE.contains(&currency)
}

impl Money {
    pub fn new(amount: i64, currency: impl Into<String>) -> Self {
        Self {
            amount,
            currency: currency.into(),
        }
    }

    pub fn show(&self) -> String {
        self.show_in(language())
    }

    fn show_in(&self, language: Language) -> String {
        let (thousands, point) = if language.decimal_sign() == "," {
            ('.', ',')
        } else {
            (',', '.')
        };
        let whole = (self.amount / 100).to_string();
        let mut text = String::new();
        for (at, digit) in whole.chars().enumerate() {
            if at > 0 && (whole.len() - at).is_multiple_of(3) {
                text.push(thousands);
            }
            text.push(digit);
        }
        let rest = self.amount % 100;
        if rest != 0 || !hundredths_unused(&self.currency) {
            text.push_str(&format!("{point}{rest:02}"));
        }
        let sign = match self.currency.as_str() {
            "USD" => "$",
            "EUR" => "€",
            "GBP" => "£",
            "JPY" => "¥",
            "TRY" if language == Language::Turkish => "TL",
            "TRY" => "₺",
            "KRW" => "₩",
            "UAH" => "₴",
            other => other,
        };
        if language == Language::Turkish || sign.len() > 2 && sign.is_ascii() {
            format!("{text} {sign}")
        } else {
            format!("{sign}{text}")
        }
    }

    /// What the person typed, such as `12,50` or `1.250`.
    pub fn typed(text: &str, currency: &str) -> Option<Self> {
        let text: String = (text.chars().filter(|c| !c.is_whitespace())).collect();
        // The last sign is the point if one or two digits follow it; others part thousands.
        let point = (text.rfind(['.', ','])).filter(|at| (1..=2).contains(&(text.len() - at - 1)));
        let (whole, rest) = match point {
            Some(at) => (&text[..at], &text[at + 1..]),
            None => (text.as_str(), ""),
        };
        let whole: String = whole.chars().filter(|c| !matches!(c, '.' | ',')).collect();
        let digits = |text: &str| text.bytes().all(|b| b.is_ascii_digit());
        if whole.is_empty() || whole.len() > 9 || !digits(&whole) || !digits(rest) {
            return None;
        }
        let rest = format!("{rest:0<2}").parse::<i64>().ok()?;
        let amount = whole.parse::<i64>().ok()? * 100 + rest;
        (amount > 0).then(|| Self::new(amount, currency))
    }
}

impl SharedWish {
    /// The shops name the game in the language of the PC and find it on their own, so only
    /// what the person decided makes a difference.
    pub fn is_like(&self, other: &Self) -> bool {
        (self.dropped, &self.target) == (other.dropped, &other.target)
    }

    pub fn is_for(&self, wish: &Wish) -> bool {
        self.steam.is_some() && self.steam == wish.steam
            || self.gog.is_some() && self.gog == wish.gog
            || self.epic.is_some() && self.epic == wish.epic
    }

    /// Takes over what the person decided on another PC.
    pub fn put_into(self, wish: &mut Wish) {
        if wish.title.is_empty() {
            wish.title = self.title;
            wish.makers = self.makers;
            wish.picture = self.picture;
            wish.added_at = self.added_at;
        }
        wish.steam = wish.steam.or(self.steam);
        if wish.gog.is_none() {
            (wish.gog, wish.gog_page) = (self.gog, self.gog_page);
        }
        if wish.epic.is_none() {
            (wish.epic, wish.epic_page) = (self.epic, self.epic_page);
        }
        if wish.target != self.target {
            wish.told.clear();
        }
        // Someone put it on the list there, so it stays when it leaves the one at Steam.
        wish.from_steam &= self.dropped || self.target.is_some();
        (wish.dropped, wish.target) = (self.dropped, self.target);
    }
}

impl Offer {
    pub fn is_free(&self) -> bool {
        self.now.amount == 0
    }

    /// By how many percent it is cheaper now, as shops say it.
    pub fn percent(&self) -> i64 {
        if self.usual <= 0 || self.now.amount >= self.usual {
            return 0;
        }
        ((self.usual - self.now.amount) * 100 + self.usual / 2) / self.usual
    }
}

impl Item {
    /// Whether both shops mean the same game: the title and one of its makers agree.
    pub fn is_same(&self, title: &str, makers: &[String]) -> bool {
        let key = title_key(title);
        let same = |a: &String, b: &String| {
            let (a, b) = (maker_key(a), maker_key(b));
            !a.is_empty() && a == b
        };
        !key.is_empty()
            && key == title_key(&self.title)
            && (self.makers.iter()).any(|a| makers.iter().any(|b| same(a, b)))
    }
}

/// Companies are written with and without the kind of company.
fn maker_key(maker: &str) -> String {
    const KINDS: [&str; 12] = [
        "inc", "llc", "ltd", "gmbh", "corp", "co", "sa", "ab", "limited", "sro", "srl", "plc",
    ];
    let words = maker
        .split(|c: char| c.is_whitespace() || c == ',')
        .map(title_key)
        .filter(|word| !word.is_empty() && !KINDS.contains(&word.as_str()));
    words.collect()
}

impl Wish {
    /// `items` is one game in one or more shops.
    pub fn new(id: String, items: &[Item], now: i64) -> Self {
        let mut wish = Self {
            id,
            added_at: now,
            ..Default::default()
        };
        for item in items {
            wish.take(item, now);
        }
        wish
    }

    /// Takes over what a shop says about the game.
    pub fn take(&mut self, item: &Item, now: i64) {
        match item.shop {
            Shop::Steam => self.steam = item.id.parse().ok().or(self.steam),
            Shop::Gog => {
                self.gog = item.id.parse().ok().or(self.gog);
                if !item.page.is_empty() {
                    self.gog_page.clone_from(&item.page);
                }
            }
            Shop::Epic => {
                self.epic = Some(item.id.clone());
                if !item.page.is_empty() {
                    self.epic_page.clone_from(&item.page);
                }
            }
        }
        // The first shop that has it names it.
        let names_it = match item.shop {
            Shop::Steam => true,
            Shop::Gog => self.steam.is_none(),
            Shop::Epic => self.steam.is_none() && self.gog.is_none(),
        };
        if self.title.is_empty() || names_it && !item.title.is_empty() {
            self.title.clone_from(&item.title);
        }
        if self.makers.is_empty() || names_it && !item.makers.is_empty() {
            self.makers.clone_from(&item.makers);
        }
        if self.picture.is_none() || names_it && item.picture.is_some() {
            self.picture.clone_from(&item.picture);
        }
        if names_it {
            self.awaited |= item.soon;
            self.soon = item.soon;
            self.due = item.due.filter(|_| item.soon);
        }
        self.price(item.shop, item.offer.clone(), now);
    }

    /// The price at this shop now; nothing if it does not sell the game.
    pub fn price(&mut self, shop: Shop, offer: Option<Offer>, now: i64) {
        self.offers.retain(|offer| offer.shop != shop);
        self.read_at = Some(now);
        let Some(offer) = offer else { return };
        let is_lower = (self.lowest.as_ref()).is_none_or(|lowest| {
            // Someone who moved sees other money, which cannot be compared.
            lowest.price.currency != offer.now.currency || lowest.price.amount > offer.now.amount
        });
        if is_lower && (shop == Shop::Steam || self.is_comparable(&offer)) {
            self.lowest = Some(Lowest {
                price: offer.now.clone(),
                shop,
                at: now,
            });
        }
        self.offers.push(offer);
        self.offers.sort_by_key(|offer| offer.shop as u8);
    }

    fn is_comparable(&self, offer: &Offer) -> bool {
        let first = self.offers.first();
        first.is_none_or(|first| first.now.currency == offer.now.currency)
    }

    /// The cheapest of those in the same money.
    pub fn best(&self) -> Option<&Offer> {
        let first = self.offers.first()?;
        (self.offers.iter())
            .filter(|offer| offer.now.currency == first.now.currency)
            .min_by_key(|offer| offer.now.amount)
    }

    /// The largest discount in any shop.
    pub fn percent(&self) -> i64 {
        self.offers.iter().map(Offer::percent).max().unwrap_or(0)
    }

    /// Whether this price is what the person waits for: their own limit, else any discount.
    fn is_wanted(&self, offer: &Offer) -> bool {
        match &self.target {
            Some(target) => {
                target.currency == offer.now.currency && offer.now.amount <= target.amount
            }
            None => offer.percent() > 0,
        }
    }

    pub fn is_reached(&self) -> bool {
        self.offers.iter().any(|offer| self.is_wanted(offer))
    }

    /// Whether the person should hear that it came out. Says so once.
    pub fn came_out(&mut self) -> bool {
        let is_out = self.awaited && !self.soon;
        self.awaited &= self.soon;
        is_out && !self.dropped
    }

    /// Something to tell the person, once for each price that it falls to.
    pub fn news(&mut self) -> Option<Deal> {
        let mut told = Vec::new();
        let mut news: Option<Offer> = None;
        for offer in self.offers.iter().filter(|offer| self.is_wanted(offer)) {
            let same = |money: &&Money| money.currency == offer.now.currency;
            let before = self.told.iter().find(same);
            if before.is_none_or(|before| offer.now.amount < before.amount)
                && (news.as_ref()).is_none_or(|news| offer.percent() > news.percent())
            {
                news = Some(offer.clone());
            }
            told.push(offer.now.clone());
        }
        // Only the lowest of each money, also if it rose a little meanwhile.
        for before in &self.told {
            if told.iter().any(|money| money.currency == before.currency) {
                told.push(before.clone());
            }
        }
        told.sort_by(|a, b| (&a.currency, a.amount).cmp(&(&b.currency, b.amount)));
        told.dedup_by(|a, b| a.currency == b.currency);
        self.told = told;
        news.map(|offer| Deal {
            title: self.title.clone(),
            offer,
        })
    }

    /// A wanted price that is over soon, told once for each end. Call it after [`Self::news`].
    pub fn ends_soon(&mut self, now: i64) -> Option<Deal> {
        let ending = |offer: &&Offer| {
            (offer.until).is_some_and(|until| until > now && until - now <= SOON_OVER)
        };
        let offer = (self.offers.iter())
            .filter(|offer| offer.percent() > 0 && self.is_wanted(offer))
            .filter(ending)
            .max_by_key(|offer| offer.percent())?
            .clone();
        if self.told_end == offer.until {
            return None;
        }
        self.told_end = offer.until;
        Some(Deal {
            title: self.title.clone(),
            offer,
        })
    }

    /// Whether a shop's game is this one.
    pub fn is_for(&self, item: &Item) -> bool {
        match item.shop {
            Shop::Steam => self.steam.is_some() && self.steam == item.id.parse().ok(),
            Shop::Gog => self.gog.is_some() && self.gog == item.id.parse().ok(),
            Shop::Epic => self.epic.as_ref() == Some(&item.id),
        }
    }

    pub fn has(&self, shop: Shop) -> bool {
        match shop {
            Shop::Steam => self.steam.is_some(),
            Shop::Gog => self.gog.is_some(),
            Shop::Epic => self.epic.is_some(),
        }
    }

    /// Nothing if the person did nothing with it: every PC can read the list at Steam itself.
    pub fn shared(&self) -> Option<SharedWish> {
        let is_own = !self.from_steam || self.dropped || self.target.is_some();
        is_own.then(|| SharedWish {
            title: self.title.clone(),
            makers: self.makers.clone(),
            steam: self.steam,
            gog: self.gog,
            gog_page: self.gog_page.clone(),
            epic: self.epic.clone(),
            epic_page: self.epic_page.clone(),
            picture: self.picture.clone(),
            added_at: self.added_at,
            dropped: self.dropped,
            target: self.target.clone(),
        })
    }

    /// The name of the wish that is the same on every PC.
    pub fn key(&self) -> Option<String> {
        (self.steam.map(|id| format!("steam:{id}")))
            .or_else(|| self.gog.map(|id| format!("gog:{id}")))
            .or_else(|| self.epic.as_ref().map(|id| format!("epic:{id}")))
    }

    pub fn page(&self, shop: Shop) -> Option<String> {
        match shop {
            Shop::Steam => {
                let id = self.steam?;
                Some(format!("https://store.steampowered.com/app/{id}/"))
            }
            Shop::Gog => (self.gog.is_some() && is_slug(&self.gog_page))
                .then(|| format!("https://www.gog.com/game/{}", self.gog_page)),
            Shop::Epic => (self.epic.is_some() && is_slug(&self.epic_page))
                .then(|| format!("https://store.epicgames.com/p/{}", self.epic_page)),
        }
    }
}

/// What is in the library, to look wishes up in.
#[derive(Clone, Debug, Default)]
pub struct Owned {
    copies: HashMap<(Source, String), String>,
    titles: HashMap<String, String>,
}

impl Owned {
    pub fn new(games: &[Game]) -> Self {
        let mut owned = Self::default();
        for game in games {
            let mut has = false;
            for record in game.records.iter().filter(|record| is_had(record)) {
                has = true;
                let copy = (record.source, record.source_id.clone());
                owned.copies.insert(copy, game.id.clone());
            }
            // The one for an old console is another game.
            if has && game.only_console().is_none() {
                owned.titles.insert(title_key(&game.title), game.id.clone());
            }
        }
        owned
    }

    /// The game in the library that is this one.
    pub fn find(&self, wish: &Wish) -> Option<&str> {
        let copy = |source, id: Option<u64>| self.copies.get(&(source, id?.to_string()));
        let key = title_key(&wish.title);
        copy(Source::Steam, wish.steam)
            .or_else(|| copy(Source::Gog, wish.gog))
            .or_else(|| self.titles.get(&key).filter(|_| !key.is_empty()))
            .map(String::as_str)
    }
}

fn is_had(record: &crate::CatalogRecord) -> bool {
    (record.owned || record.installed) && !record.subscription && !record.is_shared()
}

/// Safe as a part of an address.
pub fn is_slug(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 200
        && (text.bytes()).all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

/// Puts what the shops found together, a game that several have only once.
pub fn together(shops: Vec<Vec<Item>>) -> Vec<Vec<Item>> {
    let mut found: Vec<Vec<Item>> = Vec::new();
    for item in shops.into_iter().flatten() {
        let same = found.iter_mut().find(|items| {
            items.iter().all(|other| other.shop != item.shop)
                && items
                    .iter()
                    .any(|other| item.is_same(&other.title, &other.makers))
        });
        match same {
            Some(items) => items.push(item),
            None => found.push(vec![item]),
        }
    }
    found
}

pub fn sort(wishes: &mut [Wish], order: Order) {
    wishes.sort_by_cached_key(|wish| {
        let title = crate::search::plain_words(&wish.title);
        let best = wish.best();
        // Those that cannot be bought come last.
        let missing = best.is_none();
        match order {
            Order::Discount => (missing, -wish.percent(), title),
            Order::Price => (missing, best.map_or(0, |offer| offer.now.amount), title),
            Order::Title => (false, 0, title),
            Order::Added => (false, -wish.added_at, title),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_price_holds_until_the_shop_changes_it() {
        let point = |at, shop, price: Option<(i64, &str)>| PricePoint {
            at,
            shop,
            price: price.map(|(amount, currency)| Money::new(amount, currency)),
        };
        let points = [
            // Not in order, as shops answer when they like.
            point(250, 2, Some((900, "TRY"))),
            point(50, 1, Some((1000, "TRY"))),
            point(210, 1, Some((400, "TRY"))),
            point(220, 1, Some((1000, "TRY"))),
            // Another money is not compared, and a shop may stop selling.
            point(120, 3, Some((5, "USD"))),
            point(350, 1, None),
            point(360, 2, None),
        ];
        let spans = [
            (0, 40),
            (0, 100),
            (100, 200),
            (200, 300),
            (300, 400),
            (400, 500),
        ];
        let lowest: Vec<_> = (lowest_within(&points, &spans).into_iter())
            .map(|price| price.map(|price| price.amount))
            .collect();
        assert_eq!(
            lowest,
            [None, Some(1000), Some(1000), Some(400), Some(900), None]
        );
        assert!(lowest_within(&[], &spans).iter().all(Option::is_none));
    }

    fn offer(shop: Shop, now: i64, usual: i64) -> Offer {
        Offer {
            shop,
            now: Money::new(now, "USD"),
            usual,
            until: None,
        }
    }

    fn item(shop: Shop, title: &str, maker: &str, offer: Option<Offer>) -> Item {
        Item {
            shop,
            id: "7".into(),
            title: title.into(),
            makers: vec![maker.into()],
            picture: None,
            page: "a_game".into(),
            soon: false,
            due: None,
            offer,
        }
    }

    #[test]
    fn money_is_shown_and_read_in_both_ways_of_writing() {
        let show =
            |amount, currency: &str, language| Money::new(amount, currency).show_in(language);
        assert_eq!(show(123_450, "USD", Language::English), "$1,234.50");
        assert_eq!(show(123_450, "TRY", Language::Turkish), "1.234,50 TL");
        assert_eq!(show(206, "USD", Language::Turkish), "2,06 $");
        assert_eq!(show(70_000, "JPY", Language::English), "¥700");
        assert_eq!(show(4_999, "PLN", Language::English), "49.99 PLN");
        let typed = |text| Money::typed(text, "TRY").map(|money| money.amount);
        assert_eq!(typed("12,5"), Some(1_250));
        assert_eq!(typed("12.50"), Some(1_250));
        assert_eq!(typed(" 1.250 "), Some(125_000));
        assert_eq!(typed("1.250,75"), Some(125_075));
        for wrong in ["", "abc", "0", "-3", "1e5", ",5", "ş,5", "12345678901"] {
            assert_eq!(typed(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn only_the_same_game_is_put_together() {
        let steam = vec![
            item(Shop::Steam, "Far Cry® 6", "Paper Team, Inc.", None),
            item(Shop::Steam, "Boxes", "Glue", None),
        ];
        let gog = vec![
            item(Shop::Gog, "Boxes", "Someone Else", None),
            item(Shop::Gog, "Far Cry 6", "Paper Team", None),
            item(Shop::Gog, "Boxes 2", "Glue", None),
        ];
        let found: Vec<_> = (together(vec![steam, gog]).iter())
            .map(|items| (items[0].title.clone(), items.len()))
            .collect();
        let expected = [
            ("Far Cry® 6", 2),
            ("Boxes", 1),
            ("Boxes", 1),
            ("Boxes 2", 1),
        ];
        assert_eq!(
            found,
            expected.map(|(title, count)| (title.to_owned(), count))
        );
    }

    #[test]
    fn the_person_is_told_once_for_each_lower_price() {
        let first = item(
            Shop::Steam,
            "Boxes",
            "Glue",
            Some(offer(Shop::Steam, 2_000, 2_000)),
        );
        let mut wish = Wish::new("w".into(), &[first], 10);
        assert!(wish.news().is_none());
        wish.price(Shop::Gog, Some(offer(Shop::Gog, 1_000, 2_000)), 20);
        assert_eq!(wish.percent(), 50);
        assert_eq!(wish.news().map(|deal| deal.offer.shop), Some(Shop::Gog));
        assert!(wish.news().is_none());
        wish.price(Shop::Steam, Some(offer(Shop::Steam, 500, 2_000)), 30);
        assert_eq!(wish.news().map(|deal| deal.offer.now.amount), Some(500));
        // Going up a little is no news, but the next sale is.
        wish.price(Shop::Steam, Some(offer(Shop::Steam, 2_000, 2_000)), 40);
        assert!(wish.news().is_none());
        wish.price(Shop::Gog, None, 50);
        assert!(wish.news().is_none());
        wish.price(Shop::Steam, Some(offer(Shop::Steam, 1_500, 2_000)), 60);
        assert!(wish.news().is_some());
        assert_eq!(
            wish.lowest.as_ref().map(|l| (l.price.amount, l.at)),
            Some((500, 30))
        );
    }

    #[test]
    fn the_end_of_a_sale_is_told_once_and_only_when_it_is_near() {
        let day = 24 * 60 * 60;
        let until = |percent_price, until| Offer {
            until: Some(until),
            ..offer(Shop::Steam, percent_price, 2_000)
        };
        let first = item(Shop::Steam, "Boxes", "Glue", Some(until(1_000, 10 * day)));
        let mut wish = Wish::new("w".into(), &[first], 10);
        assert!(wish.ends_soon(day).is_none());
        assert!(wish.ends_soon(9 * day).is_some());
        assert!(wish.ends_soon(9 * day + 60).is_none());
        // Nothing to say once it is over, and the next sale has an end of its own.
        assert!(wish.ends_soon(11 * day).is_none());
        wish.price(Shop::Steam, Some(until(1_000, 30 * day)), 20);
        assert!(wish.ends_soon(29 * day).is_some());
        // The usual price ends too, which is no news.
        wish.price(Shop::Steam, Some(until(2_000, 40 * day)), 30);
        assert!(wish.ends_soon(39 * day + 60).is_none());
    }

    #[test]
    fn a_limit_of_ones_own_counts_instead_of_any_discount() {
        let first = item(
            Shop::Steam,
            "Boxes",
            "Glue",
            Some(offer(Shop::Steam, 1_500, 2_000)),
        );
        let mut wish = Wish::new("w".into(), &[first], 10);
        wish.target = Some(Money::new(1_000, "USD"));
        assert!(wish.news().is_none());
        wish.price(Shop::Steam, Some(offer(Shop::Steam, 1_000, 2_000)), 20);
        assert!(wish.news().is_some());
        // Other money cannot be compared.
        let mut other = offer(Shop::Steam, 900, 900);
        other.now.currency = "TRY".into();
        wish.price(Shop::Steam, Some(other), 30);
        assert!(!wish.is_reached());
        assert_eq!(
            wish.lowest.as_ref().map(|l| l.price.currency.as_str()),
            Some("TRY")
        );
    }

    #[test]
    fn prices_in_other_money_are_not_compared() {
        let mut wish = Wish::new(
            "w".into(),
            &[item(
                Shop::Steam,
                "Boxes",
                "Glue",
                Some(offer(Shop::Steam, 900, 900)),
            )],
            10,
        );
        let mut other = offer(Shop::Gog, 500, 1_000);
        other.now.currency = "TRY".into();
        wish.price(Shop::Gog, Some(other), 20);
        // Each money has a lowest price of its own that the person was told of.
        assert_eq!(wish.news().map(|deal| deal.offer.shop), Some(Shop::Gog));
        wish.price(Shop::Steam, Some(offer(Shop::Steam, 800, 900)), 25);
        assert_eq!(wish.news().map(|deal| deal.offer.shop), Some(Shop::Steam));
        assert!(wish.news().is_none());
        assert_eq!(wish.told.len(), 2);
        assert_eq!(wish.best().map(|offer| offer.shop), Some(Shop::Steam));
        assert_eq!(wish.lowest.as_ref().map(|l| l.shop), Some(Shop::Steam));
        assert_eq!(
            wish.page(Shop::Steam).as_deref(),
            Some("https://store.steampowered.com/app/7/")
        );
        assert!(wish.page(Shop::Gog).is_none());
        wish.gog = Some(5);
        wish.gog_page = "../x".into();
        assert!(wish.page(Shop::Gog).is_none());
    }

    #[test]
    fn games_to_come_stand_by_their_day_and_are_told_when_out() {
        let due = |year, month, exact| {
            Some(Due {
                day: day(year, month, 10),
                exact,
            })
        };
        let wish = |title: &str, due: Option<Due>| {
            let mut game = item(Shop::Steam, title, "Glue", None);
            game.soon = true;
            game.due = due;
            Wish::new(title.into(), &[game], 1)
        };
        let all = [
            wish("Someday", None),
            wish("This Year", due(2027, 1, Exact::Year)),
            wish("Spring", due(2027, 2, Exact::Quarter)),
            wish("February", due(2027, 2, Exact::Month)),
            wish("Tenth", due(2027, 2, Exact::Day)),
        ];
        let titles: Vec<_> = coming(&all).iter().map(|w| w.title.clone()).collect();
        assert_eq!(
            titles,
            ["Tenth", "February", "Spring", "This Year", "Someday"]
        );
        let last = |due: Option<Due>| due.map(|due| date(due.last_day()));
        assert_eq!(last(due(2028, 2, Exact::Month)), Some((2028, 2, 29)));
        assert_eq!(last(due(2027, 11, Exact::Quarter)), Some((2027, 12, 31)));

        let [_, _, _, _, mut tenth] = all;
        assert!(!tenth.came_out());
        tenth.take(&item(Shop::Steam, "Tenth", "Glue", None), 2);
        assert!(tenth.came_out() && !tenth.came_out());
        // One that was out from the beginning is no news.
        let mut old = Wish::new("old".into(), &[item(Shop::Steam, "Old", "Glue", None)], 1);
        assert!(!old.came_out());
    }

    #[test]
    fn the_largest_discount_comes_first_and_what_is_not_sold_last() {
        let wish = |title: &str, price: Option<(i64, i64)>| {
            let offer = price.map(|(now, usual)| offer(Shop::Steam, now, usual));
            Wish::new(title.into(), &[item(Shop::Steam, title, "Glue", offer)], 1)
        };
        let mut all = [
            wish("Not sold", None),
            wish("Usual", Some((100, 100))),
            wish("Half", Some((500, 1_000))),
            wish("Most", Some((900, 9_000))),
        ];
        let titles = |all: &[Wish]| all.iter().map(|w| w.title.clone()).collect::<Vec<_>>();
        sort(&mut all, Order::Discount);
        assert_eq!(titles(&all), ["Most", "Half", "Usual", "Not sold"]);
        sort(&mut all, Order::Price);
        assert_eq!(titles(&all), ["Usual", "Half", "Most", "Not sold"]);
        sort(&mut all, Order::Title);
        assert_eq!(titles(&all), ["Half", "Most", "Not sold", "Usual"]);
    }
}
