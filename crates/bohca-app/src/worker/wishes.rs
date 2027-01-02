//! Keeps the wish list and asks the shops for prices: by itself twice a day, more often while
//! the page is open. Nothing is asked for as long as the list is empty.
use super::{Database, Duration, Instant, JoinSet, Result, Settings, Task, Uuid, now, platform};
use anyhow::{Context, ensure};
use bohca_core::{
    Game,
    activity::{date, day_of},
    i18n::language,
    t,
    wishes::{Deal, Gift, Giver, Item, Money, Offer, Owned, Past, PricePoint, Shop, Wish},
};
use bohca_metadata::{
    past_prices::Wanted,
    shops::{PAGE, Shops, is_country},
};
use std::collections::HashMap;

const BY_ITSELF: i64 = 12 * 60 * 60;
const WHILE_OPEN: i64 = 30 * 60;
const AFTER_TROUBLE: Duration = Duration::from_secs(60 * 60);
/// Games that are looked for in the other shops at a time, when a missing one is tried again,
/// and when one that a shop did not answer for.
const MATCHES: usize = 10;
const MATCH_AGAIN: i64 = 14 * DAY;
const DAY: i64 = 24 * 60 * 60;
/// Lowest prices of all time change rarely.
const PAST_AGAIN: i64 = 3 * DAY;
/// How far back the prices of one game are shown.
pub const PAST_YEARS: i32 = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// The page is shown.
    Open,
    Refresh,
    /// Looks in the shops; nothing closes the results.
    Search(String),
    Add(Vec<Item>),
    Drop(String),
    Target(String, Option<Money>),
    /// Shows what is cheaper at a shop.
    Sale(Shop),
    MoreOfSale(Shop),
    /// What a wish cost before. Asked again, it is put away.
    Past(String),
}

/// What one wish cost in the last months.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PastPrices {
    pub wish: String,
    pub looking: bool,
    pub points: Vec<PricePoint>,
    pub trouble: Option<String>,
}

/// What a shop sells for less now, as far as it was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sale {
    pub shop: Shop,
    pub items: Vec<Item>,
    pub looking: bool,
    pub trouble: Option<String>,
    /// There is nothing more to read.
    pub is_all: bool,
    pages: usize,
    read_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Search {
    pub words: String,
    pub looking: bool,
    pub found: Vec<Vec<Item>>,
    pub trouble: Option<String>,
}

/// What the page shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub wishes: Vec<Wish>,
    pub gifts: Vec<Gift>,
    pub sales: Vec<Sale>,
    pub search: Option<Search>,
    pub looking: bool,
    pub read_at: Option<i64>,
    pub trouble: Option<String>,
    pub country: String,
    /// The list at Steam was read, but there was nothing in it.
    pub steam_is_empty: bool,
    pub past: Option<PastPrices>,
}

/// The numbers and days of what is on the list at Steam.
type Listed = Vec<(u64, i64)>;
/// What was asked for, and what there is.
type Items = (Vec<u64>, Vec<Item>);
type Prices = (Vec<u64>, HashMap<u64, Offer>);
type EpicItems = (Vec<String>, Vec<Item>);

/// Each part is missing if it was not asked for.
#[derive(Default)]
pub struct Answers {
    list: Option<Result<Listed>>,
    steam: Option<Result<Items>>,
    gog: Option<Result<Prices>>,
    epic: Option<Result<EpicItems>>,
    gifts: Vec<(Giver, Result<Vec<Gift>>)>,
    /// What was asked for, and the lowest prices that are known.
    past: Option<Result<Lowest>>,
}

/// The games that were asked for, and those of them with a price.
type Lowest = (Vec<String>, Vec<(String, Past)>);

/// What the other shops have for a wish.
pub struct Match {
    wish: String,
    items: Vec<Item>,
    /// Every shop answered.
    is_whole: bool,
}

/// The country for prices.
pub fn country(settings: &Settings) -> String {
    let chosen = settings.price_country.to_uppercase();
    if is_country(&chosen) {
        return chosen;
    }
    platform::system_country().unwrap_or_else(|| "US".into())
}

pub(super) struct Wishes {
    /// Also those that were taken off.
    all: Vec<Wish>,
    state: State,
    changed: bool,
    matching: bool,
    searches: usize,
    /// Answers for another country or account are not taken over.
    round: usize,
    sale_round: usize,
    tried: Option<Instant>,
    trouble_at: Option<Instant>,
    gifts_at: Option<i64>,
    /// Prices of another country are no news.
    moved: bool,
    held: bool,
    /// Games that came out since the person was told last.
    out: Vec<String>,
    /// Discounts that are over soon.
    ending: Vec<Deal>,
}

fn is_test() -> bool {
    cfg!(debug_assertions) && std::env::var_os("BOHCA_TEST_SHOPS").is_some()
}

impl Wishes {
    pub(super) fn load(db: &Database, settings: &Settings) -> Self {
        let mut wishes = Self {
            all: Vec::new(),
            state: State::default(),
            changed: true,
            matching: false,
            searches: 0,
            round: 0,
            sale_round: 0,
            tried: None,
            trouble_at: None,
            gifts_at: None,
            moved: false,
            out: Vec::new(),
            ending: Vec::new(),
            held: cfg!(test)
                || !is_test() && std::env::args().any(|arg| arg.starts_with("--smoke")),
        };
        wishes.load_again(db, settings);
        wishes
    }

    /// After another library took the place of this one.
    pub(super) fn load_again(&mut self, db: &Database, settings: &Settings) {
        self.all = db.wishes().unwrap_or_else(|error| {
            tracing::warn!(error = %format!("{error:#}"), "The wish list could not be read");
            Vec::new()
        });
        self.start_over(settings);
    }

    fn start_over(&mut self, settings: &Settings) {
        self.round += 1;
        self.state.looking = false;
        self.state.trouble = None;
        self.state.steam_is_empty = false;
        self.state.country = country(settings);
        self.matching = false;
        self.trouble_at = None;
        self.tried = None;
        self.changed = true;
    }

    pub(super) fn settings_changed(
        &mut self,
        before: &Settings,
        settings: &Settings,
        db: &mut Database,
        tasks: &mut JoinSet<Task>,
    ) -> Result<()> {
        let account = |s: &Settings| (s.steam_wishes, s.steam_id.clone());
        let other_list = account(before) != account(settings);
        let place = |s: &Settings| (country(s), s.language);
        let prime_changed = before.prime_gifts != settings.prime_gifts;
        if !settings.prime_gifts && prime_changed {
            self.state.gifts.retain(|gift| gift.giver != Giver::Prime);
            self.changed = true;
        }
        if !other_list && place(before) == place(settings) {
            if settings.prime_gifts && prime_changed && !settings.offline {
                self.read(settings, true, tasks);
            }
            return Ok(());
        }
        if other_list && before.steam_wishes {
            // Those with a limit of the person's own stay.
            // What was taken off is remembered, also for the other PCs.
            let gone: Vec<_> = (self.all.iter())
                .filter(|wish| wish.from_steam && wish.target.is_none() && !wish.dropped)
                .map(|wish| wish.id.clone())
                .collect();
            self.forget(&gone, db)?;
            for wish in &mut self.all {
                wish.from_steam = false;
            }
            db.save_wishes(&self.all)?;
        }
        let with_gifts = self.gifts_at.is_some();
        if place(before) != place(settings) {
            self.state.gifts.clear();
            self.gifts_at = None;
        }
        let sales = if place(before) == place(settings) {
            Vec::new()
        } else {
            self.sale_round += 1;
            std::mem::take(&mut self.state.sales)
        };
        if country(before) != country(settings) {
            self.moved = true;
            for wish in &mut self.all {
                wish.offers.clear();
            }
        }
        self.start_over(settings);
        if !settings.offline {
            self.read(settings, with_gifts, tasks);
            for sale in sales {
                self.read_sale(sale.shop, tasks);
            }
        }
        Ok(())
    }

    fn forget(&mut self, gone: &[String], db: &Database) -> Result<()> {
        for id in gone {
            db.delete_wish(id)?;
        }
        self.all.retain(|wish| !gone.contains(&wish.id));
        self.changed |= !gone.is_empty();
        Ok(())
    }

    /// What changed for the page.
    pub(super) fn news(&mut self) -> Option<State> {
        if !std::mem::take(&mut self.changed) {
            return None;
        }
        self.state.wishes = self.all.iter().filter(|w| !w.dropped).cloned().collect();
        self.state.read_at = self.state.wishes.iter().filter_map(|w| w.read_at).max();
        Some(self.state.clone())
    }

    fn is_older(&self, seconds: i64) -> bool {
        // The time of the last try counts too, so that a shop is not asked again and again.
        let tried = (self.tried).is_none_or(|at| at.elapsed().as_secs() as i64 >= seconds);
        let oldest = (self.all.iter().filter(|wish| !wish.dropped))
            .map(|wish| wish.read_at.unwrap_or(0))
            .min();
        tried && oldest.is_none_or(|at| now() - at >= seconds)
    }

    /// Called often; does what is due.
    pub(super) fn turn(&mut self, settings: &Settings, tasks: &mut JoinSet<Task>) {
        if self.held || settings.offline || self.state.looking {
            return;
        }
        if (self.trouble_at).is_some_and(|at| at.elapsed() < AFTER_TROUBLE) {
            return;
        }
        let is_used = settings.steam_wishes || self.all.iter().any(|wish| !wish.dropped);
        if is_used && self.is_older(BY_ITSELF) {
            self.read(settings, false, tasks);
        } else if !self.matching {
            self.look_in_the_other_shops(settings, tasks);
        }
    }

    pub(super) fn ask(
        &mut self,
        ask: Ask,
        settings: &Settings,
        db: &mut Database,
        tasks: &mut JoinSet<Task>,
    ) -> Result<()> {
        match ask {
            Ask::Open => {
                let gifts_old = self.gifts_at.is_none_or(|at| now() - at >= WHILE_OPEN);
                let due = self.is_older(WHILE_OPEN) || gifts_old;
                if due && !settings.offline {
                    self.read(settings, true, tasks);
                }
            }
            Ask::Refresh => {
                ensure!(!settings.offline, t!("wishes.offline"));
                self.read(settings, true, tasks);
            }
            Ask::Search(words) => {
                let words = words.trim().to_owned();
                self.searches += 1;
                self.changed = true;
                self.state.search = None;
                if words.is_empty() {
                    return Ok(());
                }
                ensure!(!settings.offline, t!("wishes.offline"));
                ensure!(words.len() <= 200, t!("metadata.search_title_is_too_long"));
                let shops = Shops::new(&self.state.country, language())?;
                self.state.search = Some(Search {
                    words: words.clone(),
                    looking: true,
                    ..Default::default()
                });
                let number = self.searches;
                tasks.spawn(async move {
                    let result = shops.search(&words).await;
                    Task::WishesFound { number, result }
                });
            }
            Ask::Add(items) => self.add(&items, db)?,
            Ask::Drop(id) => {
                let Some(wish) = self.all.iter_mut().find(|wish| wish.id == id) else {
                    return Ok(());
                };
                if settings.steam_wishes && wish.steam.is_some() {
                    wish.dropped = true;
                    wish.target = None;
                    db.save_wishes(std::slice::from_ref(wish))?;
                    self.changed = true;
                } else {
                    self.forget(&[id], db)?;
                }
            }
            Ask::Target(id, target) => {
                if let Some(wish) = self.all.iter_mut().find(|wish| wish.id == id) {
                    wish.target = target;
                    wish.told.clear();
                    // The person sees the price now; only a change is news.
                    wish.news();
                    db.save_wishes(std::slice::from_ref(wish))?;
                    self.changed = true;
                }
            }
            Ask::Sale(shop) => {
                let is_new = |sale: &Sale| {
                    sale.shop == shop
                        && (sale.looking || now() - sale.read_at < WHILE_OPEN)
                        && sale.trouble.is_none()
                };
                if !self.state.sales.iter().any(is_new) {
                    ensure!(!settings.offline, t!("wishes.offline"));
                    self.state.sales.retain(|sale| sale.shop != shop);
                    self.read_sale(shop, tasks);
                }
            }
            Ask::Past(id) => {
                let open = self.state.past.take().is_some_and(|past| past.wish == id);
                self.changed = true;
                let wish = self.all.iter().find(|wish| wish.id == id);
                let Some(past) = wish.and_then(|wish| wish.past.as_ref()).filter(|_| !open) else {
                    return Ok(());
                };
                ensure!(!settings.offline, t!("wishes.offline"));
                let key = platform::read_secret("itad_key")?.context(t!("wishes.key_refused"))?;
                let shops = Shops::new(&self.state.country, language())?;
                let (year, month, _) = date(day_of(now()));
                let since = format!("{:04}-{month:02}-01", year - PAST_YEARS);
                let name = past.id.clone();
                self.state.past = Some(PastPrices {
                    wish: id.clone(),
                    looking: true,
                    points: Vec::new(),
                    trouble: None,
                });
                tasks.spawn(async move {
                    let result = shops.past_prices(&key, &name, &since).await;
                    Task::PastPrices { wish: id, result }
                });
            }
            Ask::MoreOfSale(shop) => {
                ensure!(!settings.offline, t!("wishes.offline"));
                self.read_sale(shop, tasks);
            }
        }
        Ok(())
    }

    pub(super) fn past_read(&mut self, wish: &str, result: Result<Vec<PricePoint>>) {
        if let Some(past) = self.state.past.as_mut().filter(|past| past.wish == wish) {
            past.looking = false;
            match result {
                Ok(points) => past.points = points,
                Err(error) => past.trouble = Some(format!("{error:#}")),
            }
            self.changed = true;
        }
    }

    /// The wishes whose lowest price was not asked for lately, and the key for it.
    fn past_wanted(&self) -> Option<(String, Vec<Wanted>)> {
        if is_test() {
            return None;
        }
        let wanted: Vec<_> = (self.all.iter())
            .filter(|wish| !wish.dropped && !wish.soon)
            .filter(|wish| wish.past_at.is_none_or(|at| now() - at >= PAST_AGAIN))
            .map(|wish| Wanted {
                wish: wish.id.clone(),
                title: wish.title.clone(),
                steam: wish.steam,
                known: wish.past.as_ref().map(|past| past.id.clone()),
            })
            .collect();
        if wanted.is_empty() {
            return None;
        }
        let key = platform::read_secret("itad_key").ok().flatten()?;
        Some((key, wanted))
    }

    /// Wished games that can be bought since the last look.
    pub(super) fn tell_out(&mut self) -> Option<String> {
        let out = std::mem::take(&mut self.out);
        match out.as_slice() {
            [] => None,
            [title] => Some(t!("wishes.is_out", title = title)),
            titles => Some(t!("wishes.are_out", titles = titles.join(", "))),
        }
    }

    /// Wanted prices that are over soon.
    pub(super) fn tell_ending(&mut self, games: &[Game]) -> Option<String> {
        let ending = std::mem::take(&mut self.ending);
        let ending = not_owned(&ending, games);
        match ending.as_slice() {
            [] => None,
            [deal] => Some(t!(
                "wishes.ends_soon",
                title = deal.title,
                price = price_of(deal),
                shop = deal.offer.shop.name(),
                percent = deal.offer.percent()
            )),
            [first, ..] => Some(t!(
                "wishes.several_end_soon",
                count = ending.len(),
                title = first.title
            )),
        }
    }

    /// The next games of a sale.
    fn read_sale(&mut self, shop: Shop, tasks: &mut JoinSet<Task>) {
        let shops = match Shops::new(&self.state.country, language()) {
            Ok(shops) if !self.held => shops,
            _ => return,
        };
        let sales = &mut self.state.sales;
        if !sales.iter().any(|sale| sale.shop == shop) {
            sales.push(Sale {
                shop,
                items: Vec::new(),
                looking: false,
                trouble: None,
                is_all: false,
                pages: 0,
                read_at: now(),
            });
        }
        let Some(sale) = sales.iter_mut().find(|sale| sale.shop == shop) else {
            return;
        };
        if sale.looking || sale.is_all {
            return;
        }
        sale.looking = true;
        sale.trouble = None;
        self.changed = true;
        let (round, page) = (self.sale_round, sale.pages);
        let money = self.usual_money();
        tasks.spawn(async move {
            let result = shops.deals(shop, page * PAGE, money.as_deref()).await;
            Task::WishesOnSale {
                round,
                shop,
                page,
                result,
            }
        });
    }

    pub(super) fn on_sale(
        &mut self,
        round: usize,
        shop: Shop,
        page: usize,
        result: Result<Vec<Item>>,
    ) {
        let sale = (self.state.sales.iter_mut()).find(|s| s.shop == shop && s.pages == page);
        let Some(sale) = sale.filter(|_| round == self.sale_round) else {
            return;
        };
        self.changed = true;
        sale.looking = false;
        match result {
            Ok(items) => {
                sale.pages += 1;
                sale.is_all = items.is_empty();
                for item in items {
                    // The order may have changed between two pages.
                    let is_new = sale.items.iter().all(|other| other.id != item.id);
                    let is_cheaper = item.offer.as_ref().is_some_and(|o| o.percent() > 0);
                    if is_new && is_cheaper {
                        sale.items.push(item);
                    }
                }
            }
            Err(error) => {
                tracing::warn!(error = %format!("{error:#}"), "A sale could not be read");
                sale.trouble = Some(format!("{error:#}"));
            }
        }
    }

    fn add(&mut self, items: &[Item], db: &mut Database) -> Result<()> {
        ensure!(!items.is_empty(), t!("wishes.unknown_answer"));
        let known = (self.all.iter_mut()).find(|w| items.iter().any(|item| w.is_for(item)));
        let wish = match known {
            Some(wish) => {
                ensure!(wish.dropped, t!("wishes.is_on_the_list"));
                wish.dropped = false;
                for item in items {
                    wish.take(item, now());
                }
                wish
            }
            None => {
                let id = Uuid::new_v4().to_string();
                self.all.push(Wish::new(id, items, now()));
                self.all.last_mut().context(t!("wishes.unknown_answer"))?
            }
        };
        wish.news();
        db.save_wishes(std::slice::from_ref(wish))?;
        self.changed = true;
        Ok(())
    }

    fn read(&mut self, settings: &Settings, with_gifts: bool, tasks: &mut JoinSet<Task>) {
        if self.held || self.state.looking {
            return;
        }
        let shops = match Shops::new(&self.state.country, language()) {
            Ok(shops) => shops,
            Err(error) => {
                self.state.trouble = Some(format!("{error:#}"));
                self.changed = true;
                return;
            }
        };
        self.tried = Some(Instant::now());
        self.state.looking = true;
        self.changed = true;
        let round = self.round;
        let account = settings.steam_wishes.then(|| settings.steam_id.clone());
        let ids = |id: fn(&Wish) -> Option<u64>| -> Vec<u64> {
            let mut ids: Vec<_> = self.all.iter().filter_map(id).collect();
            ids.sort_unstable();
            ids.dedup();
            ids
        };
        let mut steam = ids(|wish| wish.steam.filter(|_| !wish.dropped));
        let gog = ids(|wish| wish.gog.filter(|_| !wish.dropped));
        let dropped = ids(|wish| wish.steam.filter(|_| wish.dropped));
        let epic = (self.all.iter()).filter(|wish| !wish.dropped);
        let epic: Vec<_> = epic.filter_map(|wish| wish.epic.clone()).collect();
        let money = self.usual_money();
        let past = self.past_wanted();
        let prime = settings.prime_gifts;
        tasks.spawn(async move {
            let mut answers = Answers::default();
            if let Some((key, wanted)) = past {
                let found = shops.lowest_ever(&key, &wanted).await;
                let asked = wanted.into_iter().map(|wanted| wanted.wish).collect();
                answers.past = Some(found.map(|found| (asked, found)));
            }
            if let Some(account) = account {
                let list = shops.steam_list(&account).await;
                if let Ok(list) = &list {
                    let new = list.iter().map(|(id, _)| *id);
                    let new: Vec<_> = new
                        .filter(|id| !steam.contains(id) && !dropped.contains(id))
                        .collect();
                    steam.extend(new);
                }
                answers.list = Some(list);
            }
            if !steam.is_empty() {
                let items = shops.steam(&steam).await;
                answers.steam = Some(items.map(|items| (steam, items)));
            }
            if !gog.is_empty() {
                let offers = shops.gog(&gog, money.as_deref()).await;
                answers.gog = Some(offers.map(|offers| (gog, offers)));
            }
            if !epic.is_empty() {
                let items = shops.epic(&epic).await;
                answers.epic = Some(items.map(|items| (epic, items)));
            }
            if with_gifts {
                for giver in Giver::ALL {
                    if giver != Giver::Prime || prime {
                        answers.gifts.push((giver, shops.gifts(giver, now()).await));
                    }
                }
            }
            Task::WishesRead {
                round,
                answers: Box::new(answers),
            }
        });
    }

    /// The money that prices are in here, if it is known.
    fn usual_money(&self) -> Option<String> {
        let sales = self.state.sales.iter().flat_map(|sale| &sale.items);
        (self.all.iter().flat_map(|wish| &wish.offers))
            .chain(sales.filter_map(|item| item.offer.as_ref()))
            // Epic takes the money of the country more often than the others.
            .filter(|offer| offer.shop != Shop::Epic && !offer.now.currency.is_empty())
            .min_by_key(|offer| offer.shop as u8)
            .map(|offer| offer.now.currency.clone())
    }

    /// Returns what the person should be told of.
    pub(super) fn answered(
        &mut self,
        round: usize,
        answers: Answers,
        db: &mut Database,
    ) -> Result<Vec<Deal>> {
        if round != self.round {
            return Ok(Vec::new());
        }
        self.state.looking = false;
        self.state.trouble = None;
        self.changed = true;
        if let Some(Ok(list)) = &answers.list {
            self.state.steam_is_empty = list.is_empty();
        }
        fn error<T>(answer: &Option<Result<T>>) -> Option<&anyhow::Error> {
            answer.as_ref().and_then(|answer| answer.as_ref().err())
        }
        let troubles = [
            (Shop::Steam, error(&answers.list)),
            (Shop::Steam, error(&answers.steam)),
            (Shop::Gog, error(&answers.gog)),
            (Shop::Epic, error(&answers.epic)),
        ];
        let gifts =
            (answers.gifts.iter()).map(|(giver, gifts)| (giver.name(), gifts.as_ref().err()));
        let trouble = (troubles.into_iter())
            .map(|(shop, error)| (shop.name(), error))
            .chain(gifts)
            .find_map(|(name, error)| Some(format!("{name}: {:#}", error?)))
            .or_else(|| Some(format!("IsThereAnyDeal: {:#}", error(&answers.past)?)));
        if let Some(error) = trouble {
            tracing::warn!(%error, "A shop did not answer");
            self.state.trouble = Some(error);
            self.trouble_at = Some(Instant::now());
        } else {
            self.trouble_at = None;
        }
        let Answers {
            list,
            steam,
            gog,
            epic,
            gifts,
            past,
        } = answers;
        if let Some(Ok((asked, found))) = past {
            for wish in self.all.iter_mut().filter(|wish| asked.contains(&wish.id)) {
                wish.past_at = Some(now());
                let new = found.iter().find(|(id, _)| *id == wish.id);
                wish.past = new.map(|(_, past)| past.clone());
            }
        }
        for (giver, gifts) in gifts {
            self.gifts_at = Some(now());
            // What one of them does not say now stays as it was.
            if let Ok(gifts) = gifts {
                self.state.gifts.retain(|gift| gift.giver != giver);
                self.state.gifts.extend(gifts);
            }
        }
        // Each stays together, in the same order.
        self.state.gifts.sort_by_key(|gift| gift.giver as u8);
        let (gone, deals) = take_over(
            &mut self.all,
            list.and_then(Result::ok),
            steam.and_then(Result::ok),
            gog.and_then(Result::ok),
            epic.and_then(Result::ok),
            now(),
        );
        self.forget(&gone, db)?;
        for wish in self.all.iter_mut() {
            if wish.came_out() {
                self.out.push(wish.title.clone());
            }
            let is_told = deals.iter().any(|deal| deal.title == wish.title);
            if !wish.dropped
                && let Some(deal) = wish.ends_soon(now()).filter(|_| !is_told)
            {
                self.ending.push(deal);
            }
        }
        db.save_wishes(&self.all)?;
        let is_quiet = self.moved && self.state.trouble.is_none();
        self.moved &= !is_quiet;
        Ok(if is_quiet { Vec::new() } else { deals })
    }

    fn look_in_the_other_shops(&mut self, settings: &Settings, tasks: &mut JoinSet<Task>) {
        let missing = |wish: &Wish| -> Vec<Shop> {
            let shops = Shop::ALL.into_iter();
            shops.filter(|shop| !wish.has(*shop)).collect()
        };
        let due = |wish: &&Wish| {
            !wish.dropped
                && !wish.makers.is_empty()
                && !missing(wish).is_empty()
                && (wish.matched_at).is_none_or(|at| now() - at >= MATCH_AGAIN)
        };
        let wanted: Vec<_> = (self.all.iter().filter(due).take(MATCHES))
            .map(|wish| {
                let (title, makers) = (wish.title.clone(), wish.makers.clone());
                (wish.id.clone(), missing(wish), title, makers)
            })
            .collect();
        if wanted.is_empty() || settings.offline {
            return;
        }
        let Ok(shops) = Shops::new(&self.state.country, language()) else {
            return;
        };
        let (round, money) = (self.round, self.usual_money());
        self.matching = true;
        tasks.spawn(async move {
            let mut matches = Vec::new();
            let mut trouble = None;
            // One that does not answer is not asked for the next games, but the others are.
            let mut silent = Vec::new();
            for (wish, missing, title, makers) in wanted {
                let mut found = Match {
                    wish,
                    items: Vec::new(),
                    is_whole: true,
                };
                let mut answered = false;
                for shop in missing {
                    if silent.contains(&shop) {
                        found.is_whole = false;
                        continue;
                    }
                    match (shops.same_at(shop, &title, &makers, money.as_deref())).await {
                        Ok(item) => {
                            answered = true;
                            found.items.extend(item);
                        }
                        Err(error) => {
                            found.is_whole = false;
                            silent.push(shop);
                            trouble = Some(error);
                        }
                    }
                }
                if answered || silent.len() < Shop::ALL.len() - 1 {
                    matches.push(found);
                }
            }
            Task::WishesMatched {
                round,
                matches,
                trouble,
            }
        });
    }

    pub(super) fn matched(
        &mut self,
        round: usize,
        matches: Vec<Match>,
        trouble: Option<anyhow::Error>,
        db: &mut Database,
    ) -> Result<()> {
        if round != self.round {
            return Ok(());
        }
        self.matching = false;
        if let Some(error) = trouble {
            tracing::warn!(error = %format!("{error:#}"), "Another shop did not answer");
            self.trouble_at = Some(Instant::now());
        }
        for found in matches {
            let Some(wish) = self.all.iter_mut().find(|wish| wish.id == found.wish) else {
                continue;
            };
            wish.matched_at = Some(if found.is_whole {
                now()
            } else {
                now() - MATCH_AGAIN + DAY
            });
            for item in &found.items {
                wish.take(item, now());
                self.changed = true;
            }
            // The person is not told of what was only found now.
            wish.news();
            db.save_wishes(std::slice::from_ref(wish))?;
        }
        Ok(())
    }

    pub(super) fn found(&mut self, number: usize, result: Result<Vec<Vec<Item>>>) {
        if number != self.searches {
            return;
        }
        if let Some(search) = &mut self.state.search {
            search.looking = false;
            match result {
                Ok(found) => search.found = found,
                Err(error) => search.trouble = Some(format!("{error:#}")),
            }
            self.changed = true;
        }
    }
}

/// Puts what the shops said into the list. Returns what is not on the list at Steam anymore,
/// and what became cheaper.
fn take_over(
    all: &mut Vec<Wish>,
    list: Option<Listed>,
    steam: Option<Items>,
    gog: Option<Prices>,
    epic: Option<EpicItems>,
    now: i64,
) -> (Vec<String>, Vec<Deal>) {
    // A list that is private now looks empty.
    let list = list.filter(|list| !list.is_empty());
    let gone = list.as_ref().map(|list| {
        let is_listed = |wish: &&Wish| list.iter().any(|(id, _)| wish.steam == Some(*id));
        (all.iter())
            .filter(|wish| wish.from_steam && !is_listed(wish))
            .map(|wish| wish.id.clone())
            .collect::<Vec<_>>()
    });
    let gone = gone.unwrap_or_default();
    all.retain(|wish| !gone.contains(&wish.id));
    let mut new = Vec::new();
    if let Some((asked, items)) = steam {
        for wish in all.iter_mut().filter(|wish| !wish.dropped) {
            let Some(id) = wish.steam.filter(|id| asked.contains(id)) else {
                continue;
            };
            match items.iter().find(|item| item.id == id.to_string()) {
                Some(item) => wish.take(item, now),
                None => wish.price(Shop::Steam, None, now),
            }
        }
        for (id, added) in list.into_iter().flatten() {
            let item = items.iter().find(|item| item.id == id.to_string());
            let is_known = all.iter().any(|wish| wish.steam == Some(id));
            if let Some(item) = item.filter(|_| !is_known) {
                let id = Uuid::new_v4().to_string();
                let mut wish = Wish::new(id, std::slice::from_ref(item), now);
                wish.from_steam = true;
                if added > 0 {
                    wish.added_at = added;
                }
                wish.news();
                new.push(wish);
            }
        }
    }
    if let Some((asked, offers)) = gog {
        for wish in all.iter_mut().filter(|wish| !wish.dropped) {
            if let Some(id) = wish.gog.filter(|id| asked.contains(id)) {
                wish.price(Shop::Gog, offers.get(&id).cloned(), now);
            }
        }
    }
    if let Some((asked, items)) = epic {
        for wish in all.iter_mut().filter(|wish| !wish.dropped) {
            let Some(id) = wish.epic.clone().filter(|id| asked.contains(id)) else {
                continue;
            };
            match items.iter().find(|item| item.id == id) {
                Some(item) => wish.take(item, now),
                None => wish.price(Shop::Epic, None, now),
            }
        }
    }
    let deals = (all.iter_mut().filter(|wish| !wish.dropped))
        .filter_map(Wish::news)
        .collect();
    all.extend(new);
    (gone, deals)
}

fn not_owned<'a>(deals: &'a [Deal], games: &[Game]) -> Vec<&'a Deal> {
    let owned = Owned::new(games);
    let has = |deal: &Deal| {
        let wish = Wish {
            title: deal.title.clone(),
            ..Default::default()
        };
        owned.find(&wish).is_some()
    };
    deals.iter().filter(|deal| !has(deal)).collect()
}

fn price_of(deal: &Deal) -> String {
    if deal.offer.is_free() {
        t!("wishes.free").to_owned()
    } else {
        deal.offer.now.show()
    }
}

/// One line for all of them. What the person has already is not worth a word.
pub(super) fn tell(deals: &[Deal], games: &[Game]) -> Option<String> {
    let deals = not_owned(deals, games);
    match deals.as_slice() {
        [] => None,
        [deal] => {
            let (shop, percent) = (deal.offer.shop.name(), deal.offer.percent());
            let price = price_of(deal);
            Some(if percent > 0 {
                t!(
                    "wishes.is_cheaper",
                    title = deal.title,
                    price = price,
                    shop = shop,
                    percent = percent
                )
            } else {
                t!(
                    "wishes.reached_the_limit",
                    title = deal.title,
                    price = price,
                    shop = shop
                )
            })
        }
        [first, ..] => Some(t!(
            "wishes.several_are_cheaper",
            count = deals.len(),
            title = first.title
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: u64, title: &str, now: i64, usual: i64) -> Item {
        Item {
            shop: Shop::Steam,
            id: id.to_string(),
            title: title.into(),
            makers: vec!["Paper Team".into()],
            picture: None,
            page: String::new(),
            soon: false,
            due: None,
            offer: Some(Offer {
                shop: Shop::Steam,
                now: Money::new(now, "USD"),
                usual,
                until: None,
            }),
        }
    }

    #[test]
    fn the_list_at_steam_is_followed_and_tells_only_of_changes() {
        let mut all = vec![Wish::new("own".into(), &[item(1, "Boxes", 900, 900)], 5)];
        let read = |all: &mut Vec<Wish>, list: &[u64], items: Vec<Item>| {
            let list = list.iter().map(|id| (*id, 7)).collect();
            let asked = items
                .iter()
                .filter_map(|item| item.id.parse().ok())
                .collect();
            take_over(all, Some(list), Some((asked, items)), None, None, 10)
        };
        // What is new is not told, even when it is cheap already.
        let items = vec![item(1, "Boxes", 900, 900), item(2, "Bags", 100, 900)];
        let (gone, deals) = read(&mut all, &[1, 2, 3], items);
        assert!(gone.is_empty() && deals.is_empty());
        let short: Vec<_> = (all.iter())
            .map(|w| (w.steam, w.from_steam, w.added_at))
            .collect();
        assert_eq!(short, [(Some(1), false, 5), (Some(2), true, 7)]);
        // A list that looks empty takes nothing away.
        let items = vec![item(1, "Boxes", 450, 900), item(2, "Bags", 100, 900)];
        let (gone, deals) = read(&mut all, &[], items);
        assert!(gone.is_empty());
        assert_eq!(deals.len(), 1);
        let told = tell(&deals, &[]).unwrap_or_default();
        assert!(told.contains("Boxes") && told.contains("50"), "{told}");
        // One taken off here stays off as long as it is on the list there.
        all[1].dropped = true;
        read(&mut all, &[2], vec![item(2, "Bags", 50, 900)]);
        assert!(all.len() == 2 && all[1].dropped);
        let (gone, _) = read(&mut all, &[9], Vec::new());
        assert_eq!((gone.len(), all.len()), (1, 1));
    }

    #[test]
    fn a_game_that_a_shop_no_longer_sells_loses_only_that_price() {
        let mut wish = Wish::new("w".into(), &[item(1, "Boxes", 900, 900)], 5);
        wish.gog = Some(4);
        let mut offer = item(1, "", 800, 900).offer;
        if let Some(offer) = &mut offer {
            offer.shop = Shop::Gog;
        }
        let offers: HashMap<_, _> = offer.into_iter().map(|offer| (4, offer)).collect();
        let mut all = vec![wish];
        let steam = Some((vec![1], Vec::new()));
        let (_, deals) = take_over(&mut all, None, steam, Some((vec![4], offers)), None, 9);
        let shops: Vec<_> = all[0].offers.iter().map(|offer| offer.shop).collect();
        assert_eq!(shops, [Shop::Gog]);
        assert_eq!(deals.len(), 1);
    }

    #[test]
    fn another_country_or_no_list_from_steam_is_no_news() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut db = Database::open(&dir.path().join("library.sqlite3"))?;
        let settings = |country: &str, steam_wishes| Settings {
            price_country: country.into(),
            steam_wishes,
            ..Default::default()
        };
        let mut wishes = Wishes::load(&db, &settings("DE", true));
        let mut tasks = JoinSet::new();
        for (id, title) in [(1, "Boxes"), (2, "Bags"), (3, "Own")] {
            let mut wish = Wish::new(title.into(), &[item(id, title, 900, 900)], 5);
            wish.from_steam = id != 3;
            wish.target = (id == 2).then(|| Money::new(100, "USD"));
            wishes.all.push(wish);
        }
        let (before, after) = (settings("DE", true), settings("JP", true));
        wishes.settings_changed(&before, &after, &mut db, &mut tasks)?;
        assert!(wishes.all.iter().all(|wish| wish.offers.is_empty()));
        let answers = |price| Answers {
            steam: Some(Ok((vec![1], vec![item(1, "Boxes", price, 900)]))),
            ..Default::default()
        };
        // An answer to a question from before the change does not count.
        let round = wishes.round;
        assert!(wishes.answered(round - 1, answers(50), &mut db)?.is_empty());
        assert!(wishes.all[0].offers.is_empty());
        assert!(wishes.answered(round, answers(500), &mut db)?.is_empty());
        assert_eq!(wishes.answered(round, answers(400), &mut db)?.len(), 1);
        wishes.settings_changed(&after, &settings("JP", false), &mut db, &mut tasks)?;
        let left: Vec<_> = wishes.all.iter().map(|wish| wish.title.as_str()).collect();
        assert_eq!(left, ["Bags", "Own"]);
        assert_eq!(db.wishes()?.len(), 2);
        Ok(())
    }

    #[test]
    fn a_sale_grows_page_by_page_and_survives_silence() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = Database::open(&dir.path().join("library.sqlite3"))?;
        let mut wishes = Wishes::load(&db, &Settings::default());
        wishes.state.sales.push(Sale {
            shop: Shop::Steam,
            items: Vec::new(),
            looking: true,
            trouble: None,
            is_all: false,
            pages: 0,
            read_at: 0,
        });
        let first = vec![item(1, "Boxes", 500, 900), item(2, "Not cheaper", 900, 900)];
        wishes.on_sale(0, Shop::Steam, 0, Ok(first));
        // The first page came twice, and the second overlaps with it.
        wishes.on_sale(0, Shop::Steam, 0, Ok(vec![item(9, "Late", 1, 900)]));
        wishes.on_sale(
            9,
            Shop::Steam,
            1,
            Ok(vec![item(9, "Other country", 1, 900)]),
        );
        wishes.on_sale(0, Shop::Steam, 1, Err(anyhow::anyhow!("silence")));
        assert!(wishes.state.sales[0].trouble.is_some());
        let next = vec![item(1, "Boxes", 500, 900), item(3, "Bags", 100, 900)];
        wishes.on_sale(0, Shop::Steam, 1, Ok(next));
        wishes.on_sale(0, Shop::Steam, 2, Ok(Vec::new()));
        let sale = &wishes.state.sales[0];
        let titles: Vec<_> = sale.items.iter().map(|item| item.title.as_str()).collect();
        assert_eq!(titles, ["Boxes", "Bags"]);
        assert!(sale.is_all && !sale.looking);
        // Money of what is on sale is that of the list, too.
        assert_eq!(wishes.usual_money().as_deref(), Some("USD"));
        Ok(())
    }

    #[test]
    fn wishes_are_added_once_and_can_be_taken_off() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut db = Database::open(&dir.path().join("library.sqlite3"))?;
        let mut settings = Settings::default();
        let mut tasks = JoinSet::new();
        let mut wishes = Wishes::load(&db, &settings);
        let add = Ask::Add(vec![item(1, "Boxes", 900, 900)]);
        wishes.ask(add.clone(), &settings, &mut db, &mut tasks)?;
        assert!(
            wishes
                .ask(add.clone(), &settings, &mut db, &mut tasks)
                .is_err()
        );
        let state = wishes.news().context("nothing changed")?;
        assert_eq!(state.wishes.len(), 1);
        assert!(wishes.news().is_none());
        let id = state.wishes[0].id.clone();
        let limit = Some(Money::new(500, "USD"));
        let ask = Ask::Target(id.clone(), limit.clone());
        wishes.ask(ask, &settings, &mut db, &mut tasks)?;
        assert_eq!(db.wishes()?[0].target, limit);
        // With the list at Steam it has to be remembered that this one is not wanted.
        settings.steam_wishes = true;
        wishes.ask(Ask::Drop(id), &settings, &mut db, &mut tasks)?;
        assert!(wishes.news().is_some_and(|state| state.wishes.is_empty()));
        assert!(db.wishes()?[0].dropped);
        wishes.ask(add, &settings, &mut db, &mut tasks)?;
        let id = db.wishes()?[0].id.clone();
        settings.steam_wishes = false;
        wishes.ask(Ask::Drop(id), &settings, &mut db, &mut tasks)?;
        assert!(db.wishes()?.is_empty());
        assert!(tasks.is_empty());
        Ok(())
    }
}
