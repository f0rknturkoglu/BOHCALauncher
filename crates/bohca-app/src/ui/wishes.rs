//! The wish list: what the games cost in the shops now, and what Epic gives away. Buying is
//! done in the shop itself; BOHCA only opens its page.
use super::{
    BohcaApp,
    assets::Icon,
    components::{
        btn_compact, btn_icon, btn_primary_md, btn_standard, checkbox, icon_svg, page_header, pill,
        provider_mark, section_title, segment, segmented, spinner, text_input::TextInput, tip,
    },
    details::page_card,
    reach::Reach,
    state::{format_relative_time, unix_now},
    theme::{
        GUTTER, RADIUS_MD, RADIUS_SM, SPACE_1, SPACE_2, SPACE_3, SPACE_4, SPACE_5, TEXT_BASE,
        TEXT_LG, TEXT_SM, TITLEBAR_HEIGHT, ThemeTokens,
    },
};
use crate::worker::{
    Command,
    wishes::{Ask, PAST_YEARS, PastPrices, Sale, State},
};
use bohca_core::{
    Source,
    activity::{date, day, day_of, month_name},
    now, t,
    wishes::{
        Exact, Gift, Item, Money, Offer, Order, Owned, Past, Shop, Wish, coming, lowest_within,
        sort,
    },
};
use bohca_metadata::shops::is_country;
use gpui::{
    AnyElement, Context, Div, Entity, Focusable, FontWeight, ObjectFit, Role, SharedString,
    Stateful, Window, div, img, prelude::*, px, relative,
};

/// Games that are shown at first, and added with each click for more.
const STEP: usize = 40;
const PICTURE: (f32, f32) = (150.0, 70.0);
const SMALL_PICTURE: (f32, f32) = (86.0, 40.0);
/// Games to come that are shown before the person asks for all.
const SOON: usize = 5;

pub(super) struct WishPage {
    state: State,
    /// The shop whose sale is shown in place of the list.
    sale: Option<Shop>,
    at_least_half: bool,
    hide_owned: bool,
    /// In the order of the page, each with the game in the library.
    rows: Vec<(Wish, Option<String>)>,
    owned: Owned,
    order: Order,
    only_cheaper: bool,
    /// Whether all games that are not out yet are shown.
    all_coming: bool,
    shown: usize,
    words: Entity<TextInput>,
    /// The wish whose limit is being typed.
    limiting: Option<String>,
    limit: Entity<TextInput>,
    pub(super) country: Entity<TextInput>,
}

impl WishPage {
    pub(super) fn new(cx: &mut Context<BohcaApp>) -> Self {
        let field =
            |cx: &mut Context<BohcaApp>, hint, act: fn(&mut BohcaApp, &mut Context<BohcaApp>)| {
                let app = cx.entity().downgrade();
                cx.new(|cx| {
                    TextInput::new(cx, hint).on_submit(move |_, _, cx| {
                        let _ = app.update(cx, act);
                    })
                })
            };
        Self {
            state: State::default(),
            sale: None,
            at_least_half: false,
            hide_owned: false,
            rows: Vec::new(),
            owned: Owned::default(),
            order: Order::default(),
            only_cheaper: false,
            all_coming: false,
            shown: STEP,
            words: field(cx, "wishes.search", BohcaApp::search_shops),
            limiting: None,
            limit: field(cx, "wishes.limit", BohcaApp::set_limit),
            country: field(cx, "", BohcaApp::set_price_country),
        }
    }

    fn sort(&mut self) {
        let mut wishes = self.state.wishes.clone();
        sort(&mut wishes, self.order);
        self.rows = (wishes.into_iter())
            .filter(|wish| !self.only_cheaper || wish.percent() > 0)
            .map(|wish| {
                let game = self.owned.find(&wish).map(str::to_owned);
                (wish, game)
            })
            .collect();
    }

    pub(super) fn library_changed(&mut self, games: &[bohca_core::Game]) {
        self.owned = Owned::new(games);
        self.sort();
    }

    pub(super) fn told(&mut self, state: State) {
        self.state = state;
        self.sort();
    }
}

/// How long until then, without the person having to count.
fn time_left(seconds: i64) -> String {
    let hours = seconds.max(0) / 3600;
    match hours {
        0 => t!("wishes.less_than_an_hour").into(),
        1..48 => t!("wishes.hours", count = hours),
        _ => t!("wishes.days", count = hours / 24),
    }
}

fn row() -> Div {
    div().flex().flex_row().items_center()
}

fn note(theme: &ThemeTokens) -> Div {
    div().text_size(TEXT_SM).text_color(theme.text_muted)
}

fn price_text(offer: &Offer) -> String {
    if offer.is_free() {
        t!("wishes.free").into()
    } else {
        offer.now.show()
    }
}

impl BohcaApp {
    pub(super) fn open_wishes(&mut self) {
        self.send(Command::Wishes(Ask::Open));
        if let Some(shop) = self.wishes.sale {
            self.send(Command::Wishes(Ask::Sale(shop)));
        }
    }

    fn show_sale(&mut self, shop: Option<Shop>, cx: &mut Context<Self>) {
        self.wishes.sale = shop;
        if let Some(shop) = shop {
            self.send(Command::Wishes(Ask::Sale(shop)));
        }
        cx.notify();
    }

    fn search_shops(&mut self, cx: &mut Context<Self>) {
        let words = self.wishes.words.read(cx).text().to_owned();
        self.send(Command::Wishes(Ask::Search(words)));
        cx.notify();
    }

    fn close_search(&mut self, cx: &mut Context<Self>) {
        self.wishes
            .words
            .update(cx, |field, cx| field.set_text("", cx));
        self.search_shops(cx);
    }

    fn set_price_country(&mut self, cx: &mut Context<Self>) {
        let code = self.wishes.country.read(cx).text().trim().to_uppercase();
        if code.is_empty() || is_country(&code) {
            self.settings.price_country = code;
            self.send(Command::Settings(Box::new(self.settings.clone())));
        } else {
            self.error = Some(t!("wishes.not_a_country").into());
        }
        cx.notify();
    }

    fn start_limiting(&mut self, wish: &Wish, window: &mut Window, cx: &mut Context<Self>) {
        let text = wish.target.as_ref().map(|target| {
            // As it is typed, without the sign of the money.
            let shown = target.show();
            let shown = shown.trim_matches(|c: char| !c.is_ascii_digit());
            shown.to_owned()
        });
        self.wishes.limiting = Some(wish.id.clone());
        self.wishes.limit.update(cx, |field, cx| {
            field.set_text(text.unwrap_or_default(), cx);
        });
        let field = self.wishes.limit.focus_handle(cx);
        window.focus(&field, cx);
        cx.notify();
    }

    fn set_limit(&mut self, cx: &mut Context<Self>) {
        let text = self.wishes.limit.read(cx).text().trim().to_owned();
        let Some(id) = self.wishes.limiting.clone() else {
            return;
        };
        let money = (self.wishes.state.wishes.iter())
            .find(|wish| wish.id == id)
            .and_then(money_of);
        let target = money.and_then(|money| Money::typed(&text, &money));
        if target.is_none() && !text.is_empty() {
            self.error = Some(t!("wishes.not_a_price").into());
        } else {
            self.wishes.limiting = None;
            self.send(Command::Wishes(Ask::Target(id, target)));
        }
        cx.notify();
    }

    pub(super) fn render_wishes(
        &mut self,
        theme: &ThemeTokens,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let viewport: f32 = window.viewport_size().width.into();
        let width = (viewport - self.rail_width() - 2.0 * GUTTER).clamp(320.0, 1280.0);
        let page = &self.wishes;
        let looking = page.state.looking;
        let state = match (looking, page.state.read_at) {
            (true, _) => t!("wishes.looking").into(),
            (false, Some(at)) => t!("wishes.read", when = format_relative_time(at)),
            (false, None) => String::new(),
        };
        let header = page_header(theme, t!("wishes.wish_list"), t!("wishes.explained")).when(
            self.wishes.sale.is_none(),
            |d| {
                d.child(
                    row()
                        .gap(SPACE_3)
                        .when(looking, |d| {
                            d.child(spinner("wishes-busy", 16.0, theme.text_muted))
                        })
                        .when(!state.is_empty(), |d| d.child(note(theme).child(state)))
                        .child(
                            btn_standard(
                                "wishes-again",
                                theme,
                                t!("wishes.look_again"),
                                Some(Icon::Refresh),
                                false,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.send(Command::Wishes(Ask::Refresh));
                                cx.notify();
                            })),
                        ),
                )
            },
        );
        let trouble = (page.state.trouble.clone()).map(|trouble| {
            div()
                .text_size(TEXT_SM)
                .text_color(theme.warning_text)
                .child(t!("wishes.not_all_answered", error = trouble))
        });
        let on_sale = self.wishes.sale;
        let sides = segmented(theme)
            .child(
                segment(
                    "wishes-list",
                    theme,
                    t!("wishes.my_list"),
                    None,
                    on_sale.is_none(),
                )
                .on_click(cx.listener(|this, _, _, cx| this.show_sale(None, cx))),
            )
            .child(
                segment(
                    "wishes-sale",
                    theme,
                    t!("wishes.on_sale"),
                    None,
                    on_sale.is_some(),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let shop = this.wishes.sale.unwrap_or(Shop::Steam);
                    this.show_sale(Some(shop), cx);
                })),
            );
        let mut content = div()
            .flex()
            .flex_col()
            .w(px(width))
            .gap(SPACE_5)
            .child(header)
            .child(row().child(sides));
        content = match on_sale {
            Some(shop) => content.child(self.render_sale(shop, width, theme, cx)),
            None => content
                .children(trouble)
                .child(self.render_shop_search(theme, cx))
                .children(self.render_coming(theme, cx))
                .child(self.render_wish_list(theme, cx))
                .children(self.render_gifts(width, theme, cx))
                .child(self.render_wish_sources(theme, cx)),
        };
        div()
            .id("wishes-scroll")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .pt(px(TITLEBAR_HEIGHT + 12.0))
                    .px(px(GUTTER))
                    .pb(px(64.0))
                    .child(content),
            )
            .into_any_element()
    }

    fn render_shop_search(&mut self, theme: &ThemeTokens, cx: &mut Context<Self>) -> Div {
        let field = row()
            .w_full()
            .gap(SPACE_2)
            .child(div().flex_1().min_w_0().child(self.wishes.words.clone()))
            .child(
                btn_primary_md(
                    "wishes-search",
                    theme,
                    t!("wishes.look_in_the_shops"),
                    Some(Icon::Search),
                )
                .on_click(cx.listener(|this, _, _, cx| this.search_shops(cx))),
            );
        let Some(search) = self.wishes.state.search.clone() else {
            return div().w_full().child(field);
        };
        let told = match (&search.trouble, search.looking, search.found.is_empty()) {
            (_, true, _) => t!("wishes.looking_in_the_shops").into(),
            (Some(error), ..) => t!("wishes.not_all_answered", error = error),
            (None, false, true) => t!("wishes.nothing_found", words = search.words),
            (None, false, false) => t!("wishes.found", words = search.words),
        };
        let mut card = page_card(theme).p(SPACE_4).gap(SPACE_2).child(
            row()
                .w_full()
                .gap(SPACE_3)
                .when(search.looking, |d| {
                    d.child(spinner("wishes-searching", 16.0, theme.accent_text))
                })
                .child(note(theme).flex_1().min_w_0().child(told))
                .child(
                    btn_icon("wishes-search-close", theme, Icon::Close, 28.0, false)
                        .tooltip(tip(t!("common.close")))
                        .on_click(cx.listener(|this, _, _, cx| this.close_search(cx))),
                ),
        );
        for (at, items) in search.found.into_iter().enumerate() {
            card = card.child(self.render_found(at, items, theme, cx));
        }
        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(SPACE_3)
            .child(field)
            .child(card)
    }

    fn render_found(
        &mut self,
        at: usize,
        items: Vec<Item>,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        // Shown as it would be on the list.
        let wish = Wish::new(String::new(), &items, 0);
        let there = (self.wishes.state.wishes.iter())
            .any(|other| items.iter().any(|item| other.is_for(item)));
        let game = self.wishes.owned.find(&wish).map(str::to_owned);
        let picture = self.render_wish_picture(&wish.picture, (112.0, 52.0), theme);
        row()
            .w_full()
            .flex_wrap()
            .gap(SPACE_3)
            .py(SPACE_1)
            .child(picture)
            .child(self.render_wish_words(&wish, game, format!("found-{at}"), theme, cx))
            .child(self.render_offers(&wish, format!("found-{at}"), theme, cx))
            .child(if there {
                row()
                    .gap(px(5.0))
                    .h(px(32.0))
                    .text_size(TEXT_SM)
                    .text_color(theme.accent_text)
                    .child(icon_svg(Icon::Check, 14.0, theme.accent_text))
                    .child(t!("wishes.is_there"))
                    .into_any_element()
            } else {
                btn_compact(
                    SharedString::from(format!("wish-add-{at}")),
                    theme,
                    t!("wishes.add"),
                    Some(Icon::Plus),
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.send(Command::Wishes(Ask::Add(items.clone())));
                    cx.notify();
                }))
                .into_any_element()
            })
    }

    fn render_wish_picture(
        &mut self,
        url: &Option<String>,
        (w, h): (f32, f32),
        theme: &ThemeTokens,
    ) -> Div {
        let picture = (url.as_deref())
            .and_then(|url| self.remote_image("wish-", url, w as u32 * 2, h as u32 * 2));
        let frame = div()
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .w(px(w))
            .h(px(h))
            .rounded(RADIUS_SM)
            .overflow_hidden()
            .bg(theme.glass);
        match picture {
            Some(picture) => frame.child(
                img(picture)
                    .size_full()
                    .rounded(RADIUS_SM)
                    .object_fit(ObjectFit::Cover),
            ),
            None => frame.child(icon_svg(Icon::Wishes, 20.0, theme.text_muted)),
        }
    }

    /// The name of the game and what there is to say about its price.
    fn render_wish_words(
        &self,
        wish: &Wish,
        game: Option<String>,
        id: String,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let now = unix_now();
        let ends = wish.best().filter(|offer| offer.percent() > 0);
        let ends = ends.and_then(|offer| offer.until).filter(|at| *at > now);
        let mut notes: Vec<String> = Vec::new();
        if let Some(at) = ends {
            notes.push(t!("wishes.ends_in", time = time_left(at - now)));
        }
        if let Some(target) = &wish.target {
            let works = money_of(wish).is_none_or(|money| money == target.currency);
            notes.push(if works {
                t!("wishes.waits_for", price = target.show())
            } else {
                t!("wishes.limit_in_other_money", price = target.show())
            });
        }
        if let Some(past) = wish.past.as_ref().filter(|past| past.price.amount > 0) {
            let best = (wish.best()).filter(|best| best.now.currency == past.price.currency);
            notes.push(
                if best.is_some_and(|best| best.now.amount <= past.price.amount) {
                    t!("wishes.never_cheaper").into()
                } else {
                    t!(
                        "wishes.lowest_ever",
                        price = past.price.show(),
                        shop = past.shop,
                        when = format_relative_time(past.at)
                    )
                },
            );
        } else if let Some(lowest) = wish.lowest.as_ref().filter(|l| l.price.amount > 0) {
            let is_now = (wish.best()).is_some_and(|best| best.now == lowest.price);
            if !is_now {
                notes.push(t!(
                    "wishes.lowest_seen",
                    price = lowest.price.show(),
                    when = format_relative_time(lowest.at)
                ));
            }
        }
        if notes.is_empty() {
            notes.push(wish.makers.join(", "));
        }
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(200.0))
            .gap(px(3.0))
            .child(
                row()
                    .gap(SPACE_2)
                    .min_w_0()
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(TEXT_BASE)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(wish.title.clone()),
                    )
                    .when_some(game, |d, game| {
                        let label = t!("wishes.in_your_library");
                        d.child(
                            pill(label, theme.accent_text, theme.glass)
                                .id(SharedString::from(format!("wish-own-{id}")))
                                .reach(Role::Button, label)
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_game_details(game.clone(), cx);
                                })),
                        )
                    }),
            )
            .child(note(theme).truncate().child(notes.join("  ·  ")))
    }

    /// One price for each shop. A click opens the page of the game there.
    fn render_offers(
        &self,
        wish: &Wish,
        id: String,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut prices = row().flex_wrap().flex_shrink_0().gap(SPACE_2);
        if wish.offers.is_empty() {
            return prices.child(note(theme).child(match wish.due {
                Some(due) if wish.soon => t!("wishes.comes_out", when = due.written()),
                _ if wish.soon => t!("wishes.not_out_yet").into(),
                _ => t!("wishes.not_sold").into(),
            }));
        }
        for offer in &wish.offers {
            let others = wish.offers.iter().filter(|other| other.shop != offer.shop);
            let mut others = others.filter(|other| other.now.currency == offer.now.currency);
            let is_best = others
                .next()
                .is_some_and(|other| other.now.amount > offer.now.amount);
            prices = prices.child(render_offer(
                offer,
                wish.page(offer.shop),
                is_best,
                &id,
                theme,
                cx,
            ));
        }
        prices
    }

    /// What is still to come, by its day.
    fn render_coming(&mut self, theme: &ThemeTokens, cx: &mut Context<Self>) -> Option<Div> {
        let wishes: Vec<Wish> = coming(&self.wishes.state.wishes)
            .into_iter()
            .cloned()
            .collect();
        if wishes.is_empty() {
            return None;
        }
        let (year, month, of_month, ..) = bohca_platform_windows::overlay::local_datetime();
        let today = day(year, month, of_month);
        let open = self.wishes.all_coming;
        let most = if open { usize::MAX } else { SOON };
        let mut list = page_card(theme).p(SPACE_4).gap(SPACE_2).child(
            row()
                .w_full()
                .justify_between()
                .child(section_title(theme, t!("wishes.still_to_come")))
                .when(wishes.len() > SOON, |d| {
                    let label = if open {
                        t!("wishes.show_fewer").to_owned()
                    } else {
                        t!("wishes.show_all_coming", count = wishes.len())
                    };
                    d.child(
                        btn_standard("wishes-coming", theme, label, None, open).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.wishes.all_coming = !this.wishes.all_coming;
                                cx.notify();
                            }),
                        ),
                    )
                }),
        );
        for wish in wishes.iter().take(most) {
            let when = (wish.due).map_or_else(|| t!("wishes.no_day_yet").into(), |d| d.written());
            let left = (wish.due)
                .filter(|due| due.exact == Exact::Day && due.day >= today)
                .map(|due| match due.day - today {
                    0 => t!("wishes.today").to_owned(),
                    1 => t!("wishes.tomorrow").to_owned(),
                    days => t!("wishes.in_days", count = days),
                });
            let picture = self.render_wish_picture(&wish.picture, SMALL_PICTURE, theme);
            list = list.child(
                row()
                    .w_full()
                    .gap(SPACE_3)
                    .child(picture)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(theme.text)
                            .child(wish.title.clone()),
                    )
                    .children(left.map(|left| pill(left, theme.accent_text, theme.glass)))
                    .child(note(theme).flex_shrink_0().child(when)),
            );
        }
        Some(list)
    }

    fn render_wish_list(&mut self, theme: &ThemeTokens, cx: &mut Context<Self>) -> Div {
        let count = self.wishes.state.wishes.len();
        let mut list = div().flex().flex_col().w_full().gap(SPACE_2);
        if count == 0 {
            return list.child(
                div()
                    .max_w(px(620.0))
                    .text_size(px(15.0))
                    .line_height(px(24.0))
                    .text_color(theme.text_muted)
                    .child(t!("wishes.nothing_yet")),
            );
        }
        let mut orders = segmented(theme);
        for (id, label, order) in [
            (
                "wishes-by-discount",
                t!("wishes.by_discount"),
                Order::Discount,
            ),
            ("wishes-by-price", t!("wishes.by_price"), Order::Price),
            ("wishes-by-title", t!("wishes.by_title"), Order::Title),
            ("wishes-by-day", t!("wishes.by_day"), Order::Added),
        ] {
            let selected = self.wishes.order == order;
            orders = orders.child(
                segment(id, theme, label, None, selected).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.wishes.order = order;
                        this.wishes.sort();
                        cx.notify();
                    },
                )),
            );
        }
        let only = self.wishes.only_cheaper;
        list = list.child(
            row()
                .w_full()
                .flex_wrap()
                .justify_between()
                .gap(SPACE_3)
                .child(section_title(theme, t!("wishes.games", count = count)))
                .child(
                    row()
                        .flex_wrap()
                        .gap(SPACE_3)
                        .child(
                            checkbox(
                                "wishes-only-cheaper",
                                theme,
                                t!("wishes.only_cheaper"),
                                only,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.wishes.only_cheaper = !this.wishes.only_cheaper;
                                this.wishes.sort();
                                cx.notify();
                            })),
                        )
                        .child(orders),
                ),
        );
        let rows: Vec<_> = (self.wishes.rows.iter())
            .take(self.wishes.shown)
            .cloned()
            .collect();
        if rows.is_empty() {
            return list.child(note(theme).child(t!("wishes.none_is_cheaper")));
        }
        for (wish, game) in rows {
            list = list.child(self.render_wish(&wish, game, theme, cx));
        }
        list.when(self.wishes.rows.len() > self.wishes.shown, |d| {
            d.child(div().flex().justify_center().child(
                btn_standard("wishes-more", theme, t!("mods.show_more"), None, false).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.wishes.shown += STEP;
                        cx.notify();
                    }),
                ),
            ))
        })
    }

    fn render_wish(
        &mut self,
        wish: &Wish,
        game: Option<String>,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let key = |what: &str| SharedString::from(format!("wish-{what}-{}", wish.id));
        let limiting = self.wishes.limiting.as_ref() == Some(&wish.id);
        let picture = self.render_wish_picture(&wish.picture, PICTURE, theme);
        let (id, own) = (wish.id.clone(), wish.clone());
        let has_limit = wish.target.is_some();
        let reached = has_limit && wish.is_reached();
        let past = (self.wishes.state.past.as_ref())
            .filter(|past| past.wish == wish.id)
            .map(|past| render_past(past, wish, theme));
        let has_past = past.is_some();
        page_card(theme)
            .p(SPACE_3)
            .gap(SPACE_3)
            .when(reached, |d| d.border_color(theme.accent))
            .child(
                row()
                    .w_full()
                    .flex_wrap()
                    .gap(SPACE_3)
                    .child(picture)
                    .child(self.render_wish_words(wish, game, wish.id.clone(), theme, cx))
                    .child(self.render_offers(wish, wish.id.clone(), theme, cx))
                    .child(
                        row()
                            .flex_shrink_0()
                            .gap(px(4.0))
                            .when(money_of(wish).is_some(), |d| {
                                d.child(
                                    btn_icon(key("limit"), theme, Icon::Goal, 30.0, has_limit)
                                        .tooltip(tip(t!("wishes.set_a_limit")))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            if this.wishes.limiting.as_ref() == Some(&own.id) {
                                                this.wishes.limiting = None;
                                                cx.notify();
                                            } else {
                                                this.start_limiting(&own, window, cx);
                                            }
                                        })),
                                )
                            })
                            .when(wish.past.is_some(), |d| {
                                let id = wish.id.clone();
                                d.child(
                                    btn_icon(key("past"), theme, Icon::Clock, 30.0, has_past)
                                        .tooltip(tip(t!("wishes.past_prices")))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.send(Command::Wishes(Ask::Past(id.clone())));
                                            cx.notify();
                                        })),
                                )
                            })
                            .child(
                                btn_icon(key("drop"), theme, Icon::Close, 30.0, false)
                                    .tooltip(tip(t!("wishes.take_off")))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.send(Command::Wishes(Ask::Drop(id.clone())));
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .children(past)
            .when(limiting, |d| {
                let field = self.wishes.limit.clone();
                let id = wish.id.clone();
                d.child(
                    row()
                        .w_full()
                        .flex_wrap()
                        .gap(SPACE_2)
                        .child(note(theme).child(t!("wishes.tell_me_at")))
                        .child(div().w(px(130.0)).child(field))
                        .child(
                            btn_primary_md(key("limit-save"), theme, t!("modals.save"), None)
                                .on_click(cx.listener(|this, _, _, cx| this.set_limit(cx))),
                        )
                        .when(has_limit, |d| {
                            d.child(
                                btn_standard(
                                    key("limit-clear"),
                                    theme,
                                    t!("wishes.any_discount"),
                                    None,
                                    false,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.wishes.limiting = None;
                                        this.send(Command::Wishes(Ask::Target(id.clone(), None)));
                                        cx.notify();
                                    },
                                )),
                            )
                        }),
                )
            })
    }

    fn render_sale(
        &mut self,
        shop: Shop,
        width: f32,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut shops = segmented(theme);
        for other in Shop::ALL {
            shops = shops.child(
                segment(other.name(), theme, other.name(), None, other == shop)
                    .on_click(cx.listener(move |this, _, _, cx| this.show_sale(Some(other), cx))),
            );
        }
        let (half, hide) = (self.wishes.at_least_half, self.wishes.hide_owned);
        let head = row()
            .w_full()
            .flex_wrap()
            .justify_between()
            .gap(SPACE_3)
            .child(shops)
            .child(
                row()
                    .flex_wrap()
                    .gap(SPACE_3)
                    .child(
                        checkbox("sale-half", theme, t!("wishes.at_least_half"), half).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.wishes.at_least_half = !this.wishes.at_least_half;
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        checkbox("sale-hide", theme, t!("wishes.hide_owned"), hide).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.wishes.hide_owned = !this.wishes.hide_owned;
                                cx.notify();
                            }),
                        ),
                    ),
            );
        let body = div().flex().flex_col().w_full().gap(SPACE_4).child(head);
        let sales = &self.wishes.state.sales;
        let Some(sale) = sales.iter().find(|sale| sale.shop == shop).cloned() else {
            return body;
        };
        let Sale {
            items,
            looking,
            trouble,
            is_all,
            ..
        } = sale;
        let read = items.len();
        let items: Vec<_> = (items.into_iter())
            .map(|item| {
                let wish = Wish::new(String::new(), std::slice::from_ref(&item), 0);
                let game = self.wishes.owned.find(&wish).map(str::to_owned);
                (item, wish, game)
            })
            .filter(|(_, wish, game)| (!half || wish.percent() >= 50) && (!hide || game.is_none()))
            .collect();
        let told = match (items.is_empty(), read) {
            (true, 0) if looking || trouble.is_some() => None,
            (true, 0) => Some(t!("wishes.no_sale")),
            (true, _) => Some(t!("wishes.nothing_fits")),
            (false, _) if shop == Shop::Epic => Some(t!("wishes.largest_first")),
            (false, _) => Some(t!("wishes.most_bought")),
        };
        let gap = 14.0;
        let columns = ((width + gap) / (250.0 + gap)).floor().max(1.0);
        let tile = ((width + gap) / columns - gap).floor();
        let mut tiles = div().flex().flex_row().flex_wrap().w_full().gap(px(gap));
        for (item, wish, game) in items {
            tiles = tiles.child(self.render_on_sale(item, wish, game, tile, theme, cx));
        }
        body.children(told.map(|told| note(theme).child(told)))
            .child(tiles)
            .children(trouble.map(|error| {
                div()
                    .text_size(TEXT_SM)
                    .text_color(theme.warning_text)
                    .child(t!(
                        "wishes.this_shop_is_silent",
                        shop = shop.name(),
                        error = error
                    ))
            }))
            .when(looking, |d| {
                d.child(
                    row()
                        .gap(SPACE_2)
                        .child(spinner("sale-busy", 16.0, theme.accent_text))
                        .child(note(theme).child(t!("wishes.reading_the_sale"))),
                )
            })
            .when(!looking && !is_all, |d| {
                d.child(div().flex().justify_center().child(
                    btn_standard("sale-more", theme, t!("mods.show_more"), None, false).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.send(Command::Wishes(Ask::MoreOfSale(shop)));
                            cx.notify();
                        }),
                    ),
                ))
            })
    }

    fn render_on_sale(
        &mut self,
        item: Item,
        wish: Wish,
        game: Option<String>,
        width: f32,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = format!("{}-{}", item.shop.name(), item.id);
        let picture =
            self.render_wish_picture(&wish.picture, (width, (width * 0.47).round()), theme);
        let on_list = (self.wishes.state.wishes.iter())
            .find(|other| other.is_for(&item))
            .map(|other| other.id.clone());
        let is_there = on_list.is_some();
        let (icon, tells) = if is_there {
            (Icon::Check, t!("wishes.take_off"))
        } else {
            (Icon::Plus, t!("wishes.add"))
        };
        let ask = match on_list {
            Some(id) => Ask::Drop(id),
            None => Ask::Add(vec![item]),
        };
        let title = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_size(TEXT_BASE)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.text)
            .child(wish.title.clone());
        let own = game.map(|game| {
            let label = t!("wishes.in_your_library");
            pill(label, theme.accent_text, theme.glass)
                .id(SharedString::from(format!("sale-own-{id}")))
                .reach(Role::Button, label)
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_game_details(game.clone(), cx);
                }))
        });
        div()
            .flex()
            .flex_col()
            .w(px(width))
            .gap(SPACE_2)
            .pb(SPACE_2)
            .child(picture)
            .child(
                row()
                    .w_full()
                    .px(SPACE_1)
                    .gap(SPACE_2)
                    .child(title)
                    .children(own),
            )
            .child(
                row()
                    .w_full()
                    .justify_between()
                    .gap(SPACE_2)
                    .child(self.render_offers(&wish, format!("sale-{id}"), theme, cx))
                    .child(
                        btn_icon(
                            SharedString::from(format!("sale-add-{id}")),
                            theme,
                            icon,
                            30.0,
                            is_there,
                        )
                        .tooltip(tip(tells))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.send(Command::Wishes(ask.clone()));
                            cx.notify();
                        })),
                    ),
            )
    }

    fn render_gifts(
        &mut self,
        width: f32,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let now = unix_now();
        let gifts: Vec<_> = (self.wishes.state.gifts.iter())
            .filter(|gift| gift.until > now)
            .cloned()
            .collect();
        if gifts.is_empty() {
            return None;
        }
        let gap = 14.0;
        let columns = ((width + gap) / (270.0 + gap)).floor().max(1.0);
        let tile = ((width + gap) / columns - gap).floor();
        let mut tiles = div().flex().flex_row().flex_wrap().w_full().gap(px(gap));
        for (at, gift) in gifts.iter().enumerate() {
            tiles = tiles.child(self.render_gift(at, gift, tile, now, theme, cx));
        }
        Some(
            div()
                .flex()
                .flex_col()
                .w_full()
                .gap(SPACE_3)
                .child(section_title(theme, t!("wishes.given_away")))
                .child(tiles),
        )
    }

    fn render_gift(
        &mut self,
        at: usize,
        gift: &Gift,
        width: f32,
        now: i64,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let picture =
            self.render_wish_picture(&gift.picture, (width, (width * 9.0 / 16.0).round()), theme);
        let is_open = gift.from <= now;
        let when = if is_open {
            t!("wishes.still_free", time = time_left(gift.until - now))
        } else {
            t!("wishes.free_in", time = time_left(gift.from - now))
        };
        let page = gift.page.clone();
        let (fg, bg) = if is_open {
            (theme.accent_contrast, theme.accent)
        } else {
            (theme.text_muted, theme.glass)
        };
        let hover = theme.glass_hover;
        div()
            .id(SharedString::from(format!("gift-{at}")))
            .reach(Role::Button, SharedString::from(gift.title.clone()))
            .flex()
            .flex_col()
            .w(px(width))
            .gap(SPACE_2)
            .pb(SPACE_2)
            .rounded(RADIUS_MD)
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .tooltip(tip(t!("wishes.open_at", shop = gift.giver.name())))
            .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&page)))
            .child(picture)
            .child(
                div()
                    .px(SPACE_1)
                    .truncate()
                    .text_size(TEXT_BASE)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child(gift.title.clone()),
            )
            .child(
                row()
                    .px(SPACE_1)
                    .gap(SPACE_2)
                    .child(pill(when, fg, bg))
                    .child(note(theme).child(gift.giver.name())),
            )
    }

    fn render_wish_sources(&mut self, theme: &ThemeTokens, cx: &mut Context<Self>) -> Div {
        let on = self.settings.steam_wishes;
        let told = if self.settings.steam_id.is_empty() {
            Some(t!("wishes.no_steam_id"))
        } else if on && self.wishes.state.steam_is_empty {
            Some(t!("wishes.steam_shows_nothing"))
        } else {
            None
        };
        page_card(theme)
            .p(SPACE_4)
            .gap(SPACE_3)
            .child(
                div()
                    .text_size(TEXT_LG)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child(t!("wishes.where_from")),
            )
            .child(
                checkbox("wishes-from-steam", theme, t!("wishes.from_steam"), on).on_click(
                    cx.listener(|this, _, _, cx| {
                        if this.settings.steam_id.is_empty() && !this.settings.steam_wishes {
                            this.error = Some(t!("wishes.no_steam_id").into());
                        } else {
                            this.settings.steam_wishes = !this.settings.steam_wishes;
                            this.send(Command::Settings(Box::new(this.settings.clone())));
                        }
                        cx.notify();
                    }),
                ),
            )
            .children(told.map(|told| note(theme).px(SPACE_2).child(told)))
            .child(
                checkbox(
                    "wishes-prime",
                    theme,
                    t!("wishes.with_prime"),
                    self.settings.prime_gifts,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.prime_gifts = !this.settings.prime_gifts;
                    this.send(Command::Settings(Box::new(this.settings.clone())));
                    cx.notify();
                })),
            )
            .child(note(theme).px(SPACE_2).child(t!("wishes.about_prime")))
            .child(
                row()
                    .w_full()
                    .flex_wrap()
                    .gap(SPACE_2)
                    .px(SPACE_2)
                    .child(note(theme).child(t!("wishes.country")))
                    .child(div().w(px(72.0)).child(self.wishes.country.clone()))
                    .child(
                        btn_standard("wishes-country", theme, t!("modals.save"), None, false)
                            .on_click(cx.listener(|this, _, _, cx| this.set_price_country(cx))),
                    )
                    .child(note(theme).child(t!(
                        "wishes.country_now",
                        country = self.wishes.state.country
                    ))),
            )
            .child(note(theme).px(SPACE_2).child(t!("wishes.what_is_sent")))
    }
}

/// The money that a limit is set in.
fn money_of(wish: &Wish) -> Option<String> {
    let best = wish.best().map(|offer| &offer.now);
    (best.or(wish.target.as_ref()))
        .map(|money| money.currency.clone())
        .filter(|currency| !currency.is_empty())
}

fn render_offer(
    offer: &Offer,
    page: Option<String>,
    is_best: bool,
    id: &str,
    theme: &ThemeTokens,
    cx: &mut Context<BohcaApp>,
) -> Stateful<Div> {
    let source: Source = offer.shop.source();
    let percent = offer.percent();
    let price = price_text(offer);
    let hover = theme.glass_hover;
    let label = t!("wishes.price_at", shop = offer.shop.name(), price = price);
    row()
        .id(SharedString::from(format!(
            "offer-{}-{id}",
            offer.shop.name()
        )))
        .reach(Role::Button, SharedString::from(label))
        .gap(px(7.0))
        .h(px(34.0))
        .px(px(10.0))
        .rounded(RADIUS_SM)
        .bg(theme.glass)
        .border_1()
        .border_color(if is_best {
            theme.accent
        } else {
            theme.glass.opacity(0.0)
        })
        .cursor_pointer()
        .whitespace_nowrap()
        .hover(move |s| s.bg(hover))
        .tooltip(tip(t!("wishes.open_at", shop = offer.shop.name())))
        .when_some(page, |d, page| {
            d.on_click(cx.listener(move |_, _, _, cx| cx.open_url(&page)))
        })
        .child(provider_mark(source, 15.0, theme.text_muted))
        .when(percent > 0, |d| {
            let usual = Money::new(offer.usual, offer.now.currency.clone());
            d.child(
                div()
                    .px(px(5.0))
                    .rounded(px(4.0))
                    .bg(theme.accent)
                    .text_size(TEXT_SM)
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme.accent_contrast)
                    .child(t!("wishes.percent", percent = percent)),
            )
            .child(
                div()
                    .text_size(TEXT_SM)
                    .line_through()
                    .text_color(theme.text_muted)
                    .child(usual.show()),
            )
        })
        .child(
            div()
                .text_size(TEXT_BASE)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text)
                .child(price),
        )
}

/// A bar for the lowest price of each month. The lowest of all stand out.
fn render_past(past: &PastPrices, wish: &Wish, theme: &ThemeTokens) -> Div {
    let words = |text: String| div().w_full().child(note(theme).child(text));
    if past.looking {
        return words(t!("wishes.reading_past_prices").into());
    }
    if let Some(trouble) = &past.trouble {
        return words(trouble.clone());
    }
    let (year, month, _) = date(day_of(now()));
    let count = PAST_YEARS * 12 + 1;
    let first = year * 12 + month as i32 - count;
    let start = |month: i32| i64::from(day(month / 12, (month % 12) as u32 + 1, 1)) * 86_400;
    let months: Vec<i32> = (first..first + count).collect();
    let spans: Vec<_> = (months.iter())
        .map(|month| (start(*month), start(month + 1).min(now() + 1)))
        .collect();
    let prices = lowest_within(&past.points, &spans);
    let amounts = || prices.iter().flatten().map(|price| price.amount);
    let (Some(least), Some(most)) = (amounts().min(), amounts().max()) else {
        return words(t!("wishes.no_past_prices").into());
    };
    let mut bars = div()
        .flex()
        .flex_row()
        .items_end()
        .gap(px(3.0))
        .w_full()
        .h(px(72.0));
    for (place, (month, price)) in months.iter().zip(&prices).enumerate() {
        let name = month_name((month % 12) as u32 + 1);
        let label = match price {
            Some(price) => format!("{name} {}: {}", month / 12, price.show()),
            None => format!("{name} {}: –", month / 12),
        };
        let share = price
            .as_ref()
            .map_or(0.0, |price| price.amount as f32 / most.max(1) as f32);
        let is_least = price.as_ref().is_some_and(|price| price.amount == least);
        bars = bars.child(
            div()
                .id(("past-month", place))
                .tooltip(tip(label))
                .flex()
                .items_end()
                .flex_1()
                .h_full()
                .child(
                    div()
                        .w_full()
                        .h(relative(share.max(0.03)))
                        .rounded(px(2.0))
                        .bg(if is_least {
                            theme.accent
                        } else {
                            theme.text_muted.opacity(0.45)
                        }),
                ),
        );
    }
    let show = |amount: i64| {
        let price = prices.iter().flatten().find(|price| price.amount == amount);
        price.map(Money::show).unwrap_or_default()
    };
    let page = wish.past.as_ref().map(Past::page);
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(SPACE_2)
        .child(bars)
        .child(
            row()
                .w_full()
                .flex_wrap()
                .justify_between()
                .gap(SPACE_2)
                .child(note(theme).child(t!(
                    "wishes.between",
                    least = show(least),
                    most = show(most)
                )))
                .children(page.map(|page| {
                    btn_standard(
                        "past-page",
                        theme,
                        "IsThereAnyDeal",
                        Some(Icon::External),
                        false,
                    )
                    .on_click(move |_, _, cx| cx.open_url(&page))
                })),
        )
}
