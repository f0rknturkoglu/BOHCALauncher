//! Friends at Steam and Xbox: a shelf on the home page with those who are there, and on the page of a
//! game a word about who plays it.
use super::{
    BohcaApp,
    components::{provider_mark, section_title, tip},
    home::{SHELF_GAP, grid_metrics},
    reach::Reach,
    theme::{GUTTER, RADIUS_CARD, SPACE_2, SPACE_3, TEXT_BASE, TEXT_SM, ThemeTokens},
};
use crate::worker::friends::{Side, State};
use bohca_core::{
    Game, Source,
    friends::{Friend, Presence},
    saves::title_key,
    t,
};
use gpui::{
    AnyElement, Context, Div, FontWeight, ObjectFit, Role, SharedString, Stateful, div, img,
    prelude::*, px,
};
use std::collections::HashMap;

const CARD_TARGET: f32 = 250.0;
const ROWS: usize = 2;
const PICTURE: f32 = 40.0;

#[derive(Default)]
pub(super) struct FriendsShelf {
    pub(super) state: State,
    /// Those who are there, each with the game of the library they play.
    there: Vec<(Friend, Option<String>)>,
    /// The library by the numbers of Steam.
    games: HashMap<u64, String>,
    /// And by their names, for Xbox. Nothing where two games are called the same.
    named: HashMap<String, Option<String>>,
}

impl FriendsShelf {
    fn compare(&mut self) {
        let friends = self.state.friends();
        self.there = (friends.into_iter())
            .filter(Friend::is_there)
            .map(|friend| {
                let game = friend.playing.as_ref().and_then(|playing| {
                    if friend.source == Source::Xbox {
                        self.named.get(&title_key(&playing.title)).cloned()?
                    } else {
                        self.games.get(&playing.app?).cloned()
                    }
                });
                (friend, game)
            })
            .collect();
    }

    pub(super) fn library_changed(&mut self, games: &[Game]) {
        self.games = (games.iter())
            .flat_map(|game| game.records.iter().map(move |record| (game, record)))
            .filter(|(_, record)| record.source == Source::Steam)
            .filter_map(|(game, record)| Some((record.source_id.parse().ok()?, game.id.clone())))
            .collect();
        self.named.clear();
        for game in games {
            let key = title_key(&game.title);
            if !key.is_empty() {
                (self.named.entry(key))
                    .and_modify(|known| *known = None)
                    .or_insert_with(|| Some(game.id.clone()));
            }
        }
        self.compare();
    }

    pub(super) fn told(&mut self, state: State) {
        self.state = state;
        self.compare();
    }

    pub(super) fn is_shown(&self) -> bool {
        !self.there.is_empty()
    }

    /// The names of those who play this game now.
    pub(super) fn who_plays(&self, game: &str) -> Option<String> {
        let names = (self.there.iter()).filter(|(_, played)| played.as_deref() == Some(game));
        let names: Vec<_> = names.map(|(friend, _)| friend.name.as_str()).collect();
        match names.as_slice() {
            [] => None,
            [name] => Some(t!("friends.one_plays_this", name = name)),
            [name, others @ ..] => Some(t!(
                "friends.several_play_this",
                name = name,
                count = others.len()
            )),
        }
    }
}

/// A name as a part of an address.
fn in_address(name: &str) -> String {
    let mut text = String::new();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            text.push(char::from(byte));
        } else {
            text.push_str(&format!("%{byte:02X}"));
        }
    }
    text
}

impl BohcaApp {
    /// Below a switch: how many there are, or why nobody can be seen.
    pub(super) fn friends_note(
        &self,
        side: &Side,
        asking: &'static str,
        theme: &ThemeTokens,
    ) -> Div {
        let (told, colour) = match &side.trouble {
            Some(trouble) => (trouble.clone(), theme.warning_text),
            None if self.settings.offline => (t!("wishes.offline").into(), theme.text_muted),
            None if !side.known => (asking.into(), theme.text_muted),
            None => {
                let count = side.friends.len();
                (t!("friends.know_so_many", count = count), theme.text_muted)
            }
        };
        div()
            .px(SPACE_2)
            .text_size(px(13.0))
            .text_color(colour)
            .child(told)
    }

    pub(super) fn render_friends_shelf(
        &mut self,
        theme: &ThemeTokens,
        left: f32,
        avail: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let there = self.friends.there.clone();
        let (per_row, width) = grid_metrics(avail, CARD_TARGET, SHELF_GAP);
        let mut cards = div().flex().flex_row().flex_wrap().gap(px(SHELF_GAP));
        let room = per_row * ROWS;
        for (friend, game) in there.iter().take(room) {
            cards = cards.child(self.render_friend(friend, game.clone(), width, theme, cx));
        }
        let more = there.len().saturating_sub(room);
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
                    .child(section_title(theme, t!("friends.friends")))
                    .child(div().text_size(TEXT_SM).text_color(theme.text_muted).child(
                        if more > 0 {
                            t!(
                                "friends.are_there_and_more",
                                count = there.len(),
                                more = more
                            )
                        } else {
                            t!("friends.are_there", count = there.len())
                        },
                    )),
            )
            .child(cards)
            .into_any_element()
    }

    fn render_friend(
        &mut self,
        friend: &Friend,
        game: Option<String>,
        width: f32,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let picture =
            (friend.picture.as_deref()).and_then(|url| self.remote_image("friend-", url, 96, 96));
        let plays = friend.playing.as_ref().map(|playing| playing.title.clone());
        let colour = match (&plays, friend.presence) {
            (Some(_), _) => theme.accent,
            (None, Presence::Online) => theme.status_active,
            _ => theme.text_muted,
        };
        let does = plays.clone().unwrap_or_else(|| {
            match friend.presence {
                Presence::Away => t!("friends.away"),
                _ => t!("friends.online"),
            }
            .into()
        });
        let first = friend.name.chars().next().unwrap_or('?').to_uppercase();
        let frame = div()
            .relative()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .size(px(PICTURE))
            .rounded(px(8.0))
            .bg(theme.glass)
            .text_color(theme.text_muted)
            .font_weight(FontWeight::BOLD);
        let frame = match picture {
            Some(picture) => frame.child(
                img(picture)
                    .size_full()
                    .rounded(px(8.0))
                    .object_fit(ObjectFit::Cover),
            ),
            None => frame.child(first.to_string()),
        };
        let frame = frame.child(
            div()
                .absolute()
                .right(px(-3.0))
                .bottom(px(-3.0))
                .size(px(12.0))
                .rounded_full()
                .border_2()
                .border_color(theme.extreme_bg)
                .bg(colour),
        );
        let is_playing = plays.is_some();
        let label = SharedString::from(format!("{}: {does}", friend.name));
        let hover = theme.glass_hover;
        let (open, page) = if friend.source == Source::Xbox {
            let page = format!(
                "https://www.xbox.com/play/user/{}",
                in_address(&friend.name)
            );
            (t!("friends.open_at_xbox"), page)
        } else {
            let page = format!("https://steamcommunity.com/profiles/{}", friend.id);
            (t!("friends.open_at_steam"), page)
        };
        let open = if game.is_some() {
            t!("friends.open_the_game")
        } else {
            open
        };
        div()
            .id(SharedString::from(format!(
                "friend-{}-{}",
                friend.source.key(),
                friend.id
            )))
            .reach(Role::Button, label)
            .flex()
            .flex_row()
            .items_center()
            .w(px(width))
            .p(SPACE_2)
            .gap(SPACE_3)
            .rounded(RADIUS_CARD)
            .bg(theme.glass)
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .tooltip(tip(open))
            .on_click(cx.listener(move |this, _, _, cx| match &game {
                Some(game) => this.open_game_details(game.clone(), cx),
                None => cx.open_url(&page),
            }))
            .child(frame)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(TEXT_BASE)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text)
                                    .child(friend.name.clone()),
                            )
                            .child(provider_mark(friend.source, 12.0, theme.text_muted)),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(TEXT_SM)
                            .text_color(if is_playing {
                                theme.accent_text
                            } else {
                                theme.text_muted
                            })
                            .child(does),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bohca_core::friends::Playing;

    #[test]
    fn names_with_spaces_and_signs_fit_into_an_address() {
        assert_eq!(in_address("Ada 7/ü#1"), "Ada%207%2F%C3%BC%231");
    }

    #[test]
    fn a_game_at_xbox_is_found_by_a_name_that_only_one_has() {
        let mut shelf = FriendsShelf {
            named: HashMap::from([
                (title_key("Sea of Thieves"), Some("sea".to_owned())),
                (title_key("Twice"), None),
            ]),
            ..Default::default()
        };
        let friend = |name: &str, title: &str| Friend {
            source: Source::Xbox,
            name: name.into(),
            playing: Some(Playing {
                app: None,
                title: title.into(),
            }),
            ..Default::default()
        };
        shelf.told(State {
            xbox: Side {
                friends: vec![
                    friend("Ada", "Sea of Thieves"),
                    friend("Bo", "Twice"),
                    friend("Cy", "Unknown"),
                ],
                ..Default::default()
            },
            ..Default::default()
        });
        let games: Vec<_> = shelf
            .there
            .iter()
            .map(|(_, game)| game.as_deref())
            .collect();
        assert_eq!(games, [Some("sea"), None, None]);
        assert!(
            shelf
                .who_plays("sea")
                .is_some_and(|told| told.contains("Ada"))
        );
    }
}
