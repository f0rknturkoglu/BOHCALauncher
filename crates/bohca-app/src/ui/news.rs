//! News of the games: a shelf on the home page, and a tab of each game with everything to read.

use crate::ui::reach::Reach;
use crate::{
    ui::{
        BohcaApp,
        assets::Icon,
        components::{btn_compact, btn_icon, btn_standard, icon_svg, section_title, spinner},
        details::{DetailTab, page_card},
        home::{SHELF_GAP, WIDE_CARD_MAX, excerpt, fit_box, grid_metrics},
        state::{format_relative_time, steam_app, unix_now},
        theme::{
            GUTTER, RADIUS_CARD, SPACE_2, SPACE_3, SPACE_4, SPACE_5, TEXT_BASE, TEXT_LG, TEXT_MD,
            TEXT_SM, ThemeTokens,
        },
    },
    worker::Command,
};
use bohca_core::{ArtworkKind, Game, i18n::language, t};
use bohca_metadata::{
    GameMediaBundle,
    news::{Block, Story},
};
use gpui::{
    AnyElement, Context, FontWeight, ObjectFit, Role, SharedString, Window, div, img, prelude::*,
    px,
};
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

/// So often the shop is asked at most, for the home page and for the page of a game.
const HOME_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
const GAME_EVERY: Duration = Duration::from_secs(60 * 60);
/// What the home page shows: only fresh news, and not everything from one game.
const HOME_STORIES: usize = 12;
const HOME_FROM_ONE: usize = 2;
const HOME_AGE: i64 = 60 * 24 * 60 * 60;
/// Small enough for two beside each other in a small window.
const CARD_TARGET: f32 = 280.0;
/// Lines get hard to read when they are longer.
const ARTICLE_WIDTH: f32 = 820.0;

#[derive(Default)]
pub(super) struct Page {
    pub stories: Vec<Story>,
    pub looking: bool,
    pub trouble: Option<String>,
}

#[derive(Default)]
pub(super) struct News {
    pages: HashMap<u32, Page>,
    /// When which ones were last asked for. Another language has other news.
    asked: HashMap<(u32, &'static str), Instant>,
    /// The story that is being read: its game and its page in the shop.
    open: Option<(u32, String)>,
    shelf_page: usize,
}

impl News {
    pub(super) fn arrived(&mut self, app: u32, page: Page) {
        self.pages.insert(app, page);
    }

    /// Returns whether a story was open.
    pub(super) fn close(&mut self) -> bool {
        self.open.take().is_some()
    }

    /// Those that were not asked for lately.
    fn due(&mut self, apps: impl Iterator<Item = u32>, every: Duration) -> Vec<u32> {
        let (now, language) = (Instant::now(), language().code());
        let mut apps: Vec<_> = apps
            .filter(|app| (self.asked.get(&(*app, language))).is_none_or(|at| now - *at >= every))
            .collect();
        apps.dedup();
        for app in &apps {
            self.asked.insert((*app, language), now);
        }
        apps
    }

    /// The newest stories of these games, as places in the two lists.
    fn for_home(&self, games: &[(usize, u32)], now: i64) -> Vec<(usize, u32, usize)> {
        let mut found: Vec<_> = (games.iter())
            .flat_map(|(game, app)| {
                let stories = self.pages.get(app).map_or(&[][..], |page| &page.stories);
                (stories.iter().enumerate())
                    .filter(|(_, story)| now - story.at <= HOME_AGE)
                    .take(HOME_FROM_ONE)
                    .map(|(place, story)| (story.at, (*game, *app, place)))
            })
            .collect();
        found.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        found.truncate(HOME_STORIES);
        found.into_iter().map(|(_, story)| story).collect()
    }
}

/// The number of a game in Steam's shop, which has news also of games that came from elsewhere.
pub(super) fn news_of(game: &Game, media: Option<&GameMediaBundle>) -> Option<u32> {
    if game.only_console().is_some() {
        return None;
    }
    steam_app(game).or_else(|| media?.steam_app_id)
}

impl BohcaApp {
    fn ask_for_news(&mut self, apps: impl Iterator<Item = u32>, every: Duration) {
        let apps = self.news.due(apps, every);
        if !apps.is_empty() {
            self.send(Command::LookForNews { apps, every });
        }
    }

    /// Asks for what the home page needs and tells whether there is anything to show.
    pub(super) fn home_has_news(&mut self) -> bool {
        if !self.settings.news {
            return false;
        }
        let games = self.home.news.clone();
        self.ask_for_news(games.iter().map(|(_, app)| *app), HOME_EVERY);
        !self.news.for_home(&games, unix_now()).is_empty()
    }

    pub(super) fn render_news_shelf(
        &mut self,
        theme: &ThemeTokens,
        left: f32,
        avail: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let stories = self.news.for_home(&self.home.news, unix_now());
        let (per_page, card_w) = grid_metrics(avail, CARD_TARGET, SHELF_GAP);
        let card_w = card_w.min(WIDE_CARD_MAX);
        let pages = stories.len().div_ceil(per_page).max(1);
        let page = self.news.shelf_page.min(pages - 1);
        let start = (page * per_page).min(stories.len().saturating_sub(per_page));
        let pager = (pages > 1).then(|| {
            let turn = |to: usize| {
                cx.listener(move |this, _: &gpui::ClickEvent, _, cx| {
                    this.news.shelf_page = to;
                    cx.notify();
                })
            };
            div()
                .flex()
                .flex_row()
                .gap(SPACE_2)
                .child(
                    btn_icon("news-newer", theme, Icon::Back, 32.0, false)
                        .named(t!("news.newer"))
                        .when(page == 0, |d| d.opacity(0.35))
                        .on_click(turn(page.saturating_sub(1))),
                )
                .child(
                    btn_icon("news-older", theme, Icon::Forward, 32.0, false)
                        .named(t!("news.older"))
                        .when(page + 1 >= pages, |d| d.opacity(0.35))
                        .on_click(turn((page + 1).min(pages - 1))),
                )
        });
        let mut row = div().flex().flex_row().gap(px(SHELF_GAP));
        for &(game, app, place) in stories.iter().skip(start).take(per_page) {
            row = row.children(self.render_news_card(game, app, place, card_w, theme, cx));
        }
        div()
            .flex()
            .flex_col()
            .w_full()
            .pl(px(left))
            .pr(px(GUTTER))
            .pt(px(26.0))
            .pb(px(14.0))
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .h(px(34.0))
                    .child(section_title(theme, t!("news.of_your_games")))
                    .children(pager),
            )
            .child(row)
            .into_any_element()
    }

    fn render_news_card(
        &mut self,
        game: usize,
        app: u32,
        place: usize,
        width: f32,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        let game = self.data.games.get(game)?;
        let (id, name) = (game.id.clone(), game.title.clone());
        let story = self.news.pages.get(&app)?.stories.get(place)?;
        let (title, link, at) = (story.title.clone(), story.link.clone(), story.at);
        let (picture, game) = (story.picture.clone(), game.clone());
        let picture = match picture {
            Some(url) => self.remote_image("news-home-", &url, 880, 500),
            None => self.detail_asset(&game, ArtworkKind::Hero),
        };
        Some(
            div()
                .id(SharedString::from(format!("news-{link}")))
                .reach(Role::Button, title.clone())
                .group("news-card")
                .flex()
                .flex_col()
                .flex_shrink_0()
                .w(px(width))
                .gap(px(10.0))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_game_details(id.clone(), cx);
                    this.detail_tab = DetailTab::News;
                    this.open_story(app, link.clone(), window, cx);
                }))
                .child(
                    news_picture(theme, picture, 28.0)
                        .w_full()
                        .h(px((width * 0.5).round())),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .child(
                            div()
                                .truncate()
                                .text_size(TEXT_SM)
                                .text_color(theme.text_muted)
                                .child(format!("{name} · {}", format_relative_time(at))),
                        )
                        .child(
                            div()
                                .line_clamp(2)
                                .text_ellipsis()
                                .text_size(TEXT_MD)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                .child(title),
                        ),
                ),
        )
    }

    fn open_story(&mut self, app: u32, link: String, window: &Window, cx: &mut Context<Self>) {
        self.news.open = Some((app, link));
        self.scroll_to_tab(window);
        cx.notify();
    }

    /// Goes back to the list. Returns whether a story was open.
    pub(super) fn close_story(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        let was_open = self.detail_tab == DetailTab::News && self.news.close();
        if was_open {
            self.scroll_to_tab(window);
            cx.notify();
        }
        was_open
    }

    /// The tab of a game: the list, or the story that is being read.
    pub(super) fn render_news_tab(
        &mut self,
        game: &Game,
        app: u32,
        width: f32,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        self.ask_for_news(std::iter::once(app), GAME_EVERY);
        // Taken out while it is drawn, so that nothing has to be copied.
        let page = self.news.pages.remove(&app).unwrap_or(Page {
            looking: true,
            ..Page::default()
        });
        let open = self.news.open.as_ref().filter(|(of, _)| *of == app);
        let open = open.and_then(|(_, link)| page.stories.iter().find(|s| &s.link == link));
        let drawn = match open {
            Some(story) => self.render_story(story, width, theme, cx),
            None => self.render_stories(game, app, &page, width, theme, cx),
        };
        self.news.pages.insert(app, page);
        drawn
    }

    fn render_stories(
        &mut self,
        game: &Game,
        app: u32,
        page: &Page,
        width: f32,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let mut card = page_card(theme)
            .flex()
            .flex_col()
            .p(SPACE_5)
            .gap(SPACE_4)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_3)
                    .child(section_title(theme, t!("news.news")))
                    .when(page.looking, |d| {
                        d.child(spinner("news-looking", 14.0, theme.text_muted))
                    }),
            );
        if let Some(trouble) = page.trouble.clone().filter(|_| !page.looking) {
            card = card.child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(SPACE_3)
                    .child(
                        div()
                            .text_size(TEXT_BASE)
                            .text_color(theme.warning_text)
                            .child(trouble),
                    )
                    .child(
                        btn_compact(
                            "news-again",
                            theme,
                            t!("downloads.try_again"),
                            Some(Icon::Refresh),
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.news.asked.remove(&(app, language().code()));
                            cx.notify();
                        })),
                    ),
            );
        } else if page.stories.is_empty() {
            let text = if page.looking {
                t!("news.looking")
            } else {
                t!("news.none")
            };
            card = card.child(
                div()
                    .text_size(TEXT_BASE)
                    .text_color(theme.text_muted)
                    .child(text),
            );
        }
        let narrow = width < 620.0;
        let of_the_game = self.detail_asset(game, ArtworkKind::Hero);
        for story in &page.stories {
            let picture = match &story.picture {
                Some(url) => self.remote_media_image("news", url, 480, 270),
                None => of_the_game.clone(),
            };
            let link = story.link.clone();
            let hover = theme.selection_bg;
            card = card.child(
                div()
                    .id(SharedString::from(format!("story-{link}")))
                    .reach(Role::Button, story.title.clone())
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_4)
                    .p(SPACE_2)
                    .rounded(RADIUS_CARD)
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_story(app, link.clone(), window, cx);
                    }))
                    .child(
                        news_picture(theme, picture, 20.0)
                            .flex_shrink_0()
                            .w(px(if narrow { 112.0 } else { 208.0 }))
                            .h(px(if narrow { 63.0 } else { 117.0 })),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .line_clamp(2)
                                    .text_ellipsis()
                                    .text_size(TEXT_MD)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text)
                                    .child(story.title.clone()),
                            )
                            .child(
                                div()
                                    .text_size(TEXT_SM)
                                    .text_color(theme.text_muted)
                                    .child(format_relative_time(story.at)),
                            )
                            .when_some(story.opening().filter(|_| !narrow), |d, text| {
                                d.child(
                                    div()
                                        .line_clamp(2)
                                        .text_ellipsis()
                                        .text_size(TEXT_BASE)
                                        .text_color(theme.text_muted)
                                        .child(excerpt(&text.replace('\n', " "), 260)),
                                )
                            }),
                    ),
            );
        }
        card.child(
            div()
                .text_size(TEXT_SM)
                .text_color(theme.text_muted)
                .child(t!("news.where_they_come_from")),
        )
    }

    fn render_story(
        &mut self,
        story: &Story,
        width: f32,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let inner = (width - 48.0).clamp(240.0, ARTICLE_WIDTH);
        let link = story.link.clone();
        let mut article = div()
            .flex()
            .flex_col()
            .w(px(inner))
            .gap(SPACE_4)
            .child(
                div()
                    .text_size(px(24.0))
                    .line_height(px(31.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme.text)
                    .child(story.title.clone()),
            )
            .child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(theme.text_muted)
                    .child(format_relative_time(story.at)),
            );
        let top = story.picture.iter().filter(|top| {
            // It may only come from the text itself.
            !(story.blocks.iter()).any(|block| matches!(block, Block::Picture(url) if url == *top))
        });
        for url in top {
            article = article.children(self.story_picture(url, inner));
        }
        for block in &story.blocks {
            article = match block {
                Block::Picture(url) => article.children(self.story_picture(url, inner)),
                Block::Heading(text) => article.child(
                    div()
                        .pt(SPACE_2)
                        .text_size(TEXT_LG)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text)
                        .child(text.clone()),
                ),
                Block::Text(text) => article.child(reading(theme).child(text.clone())),
                Block::Point(text) => article.child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(SPACE_3)
                        .pl(SPACE_2)
                        .child(reading(theme).flex_shrink_0().child("•"))
                        .child(reading(theme).flex_1().min_w_0().child(text.clone())),
                ),
            };
        }
        page_card(theme)
            .flex()
            .flex_col()
            .p(px(24.0))
            .gap(SPACE_5)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(SPACE_2)
                    .child(
                        btn_standard("news-all", theme, t!("news.all"), Some(Icon::Back), false)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_story(window, cx);
                            })),
                    )
                    .child(
                        btn_standard(
                            "news-browser",
                            theme,
                            t!("news.read_in_the_browser"),
                            Some(Icon::External),
                            false,
                        )
                        .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&link))),
                    ),
            )
            .child(article)
    }

    fn story_picture(&mut self, url: &str, width: f32) -> Option<impl IntoElement + use<>> {
        let image = self.remote_media_image("news", url, 1640, 1400)?;
        let (w, h) = fit_box(&image, width, 640.0);
        Some(
            img(image)
                .w(px(w))
                .h(px(h))
                .rounded(RADIUS_CARD)
                .object_fit(ObjectFit::Cover),
        )
    }
}

fn reading(theme: &ThemeTokens) -> gpui::Div {
    div()
        .text_size(TEXT_MD)
        .line_height(px(23.0))
        .text_color(theme.text)
}

/// A frame that shows a mark until the picture is there, and when there is none.
fn news_picture(
    theme: &ThemeTokens,
    picture: Option<std::sync::Arc<gpui::RenderImage>>,
    mark: f32,
) -> gpui::Div {
    div()
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .rounded(RADIUS_CARD)
        .bg(theme.faint_bg)
        .border_1()
        .border_color(theme.border_subtle)
        .map(|d| match picture {
            Some(image) => d.child(
                img(image)
                    .size_full()
                    .rounded(RADIUS_CARD)
                    .object_fit(ObjectFit::Cover),
            ),
            None => d.child(icon_svg(Icon::News, mark, theme.text_muted)),
        })
}

/// Games whose news belong on the home page, best first.
pub(super) fn games_with_news(
    games: &[Game],
    best_first: impl Iterator<Item = usize>,
) -> Vec<(usize, u32)> {
    const MOST: usize = 12;
    let mut seen = HashSet::new();
    best_first
        .filter_map(|place| Some((place, news_of(games.get(place)?, None)?)))
        .filter(|(_, app)| seen.insert(*app))
        .take(MOST)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(ages: &[i64]) -> Page {
        let stories = ages.iter().map(|age| Story {
            title: format!("{age} days old"),
            link: String::new(),
            at: -age * 24 * 60 * 60,
            picture: None,
            blocks: Vec::new(),
        });
        Page {
            stories: stories.collect(),
            ..Page::default()
        }
    }

    #[test]
    fn home_shows_fresh_news_of_several_games() {
        let mut news = News::default();
        news.arrived(10, page(&[1, 4, 5]));
        news.arrived(20, page(&[2, 90]));
        assert_eq!(
            news.for_home(&[(0, 10), (1, 20), (2, 30)], 0),
            [(0, 10, 0), (1, 20, 0), (0, 10, 1)]
        );
    }

    #[test]
    fn news_are_not_asked_for_again_at_once() {
        let mut news = News::default();
        assert_eq!(news.due([1, 2].into_iter(), HOME_EVERY), [1, 2]);
        assert!(news.due([1, 2].into_iter(), HOME_EVERY).is_empty());
        assert_eq!(news.due([3].into_iter(), HOME_EVERY), [3]);
        assert_eq!(news.due([1].into_iter(), Duration::ZERO), [1]);
    }
}
