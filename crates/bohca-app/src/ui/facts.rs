//! Filters for what a game speaks, how it is played, and what a friend has as well.
use super::{
    BohcaApp,
    assets::Icon,
    components::btn_compact,
    library::filter_label,
    state::Surface,
    theme::{SPACE_1, TEXT_SM, ThemeTokens},
};
use crate::worker::Command;
use bohca_core::{
    Game, Source,
    facts::{Voice, language_name},
    friends::Friend,
    t,
};
use gpui::{Context, Div, SharedString, div, prelude::*};
use std::{collections::HashSet, sync::Arc};

/// As many as fit into two lines or so.
const FEW: usize = 9;

/// A friend at Steam, with the numbers of their games there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Together {
    pub id: String,
    pub name: String,
    apps: Arc<HashSet<String>>,
}

impl Together {
    pub fn accepts(&self, game: &Game) -> bool {
        (game.records.iter())
            .any(|record| record.source == Source::Steam && self.apps.contains(&record.source_id))
    }
}

/// Which of the long rows show everything, and whose games are being asked for.
#[derive(Default)]
pub(super) struct FactRows {
    all_languages: bool,
    all_friends: bool,
    asking: Option<String>,
}

fn row(theme: &ThemeTokens, label: &'static str) -> Div {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(SPACE_1)
        .child(filter_label(theme, label))
}

impl BohcaApp {
    pub(super) fn language_row(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> Option<Div> {
        let chosen = self.filters.language.clone();
        if self.facts.languages.is_empty() && chosen.is_none() {
            return None;
        }
        let own = bohca_core::i18n::language().code();
        let mut known: Vec<(&str, usize)> = (self.facts.languages.iter())
            .map(|(code, count)| (code.as_str(), *count))
            .collect();
        // The person's own language first, as it is the one most look for.
        known.sort_by_key(|(code, _)| *code != own);
        let mut row = row(theme, t!("facts.language")).child(
            btn_compact(
                "flt-lang-all",
                theme,
                t!("common.all"),
                None,
                chosen.is_none(),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.filters.language = None;
                this.refilter();
                cx.notify();
            })),
        );
        let voice = chosen.as_ref().map(|(_, voice)| *voice);
        for (place, (code, count)) in known.iter().enumerate() {
            let selected = chosen.as_ref().is_some_and(|(chosen, _)| chosen == code);
            if place >= FEW && !self.fact_rows.all_languages && !selected {
                continue;
            }
            let code = (*code).to_owned();
            row = row.child(
                btn_compact(
                    ("flt-lang", place),
                    theme,
                    format!("{} · {count}", language_name(&code)),
                    None,
                    selected,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.filters.language =
                        (!selected).then(|| (code.clone(), voice.unwrap_or_default()));
                    this.refilter();
                    cx.notify();
                })),
            );
        }
        if known.len() > FEW {
            row = row.child(
                self.more("flt-lang-more", self.fact_rows.all_languages, theme, cx, {
                    |rows| rows.all_languages = !rows.all_languages
                }),
            );
        }
        if let Some((code, chosen)) = chosen {
            for voice in Voice::ALL {
                let code = code.clone();
                row = row.child(
                    btn_compact(
                        ("flt-voice", voice as usize),
                        theme,
                        voice.label(),
                        None,
                        voice == chosen,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.filters.language = Some((code.clone(), voice));
                        this.refilter();
                        cx.notify();
                    })),
                );
            }
            row = row.child(self.steam_only(theme));
        }
        Some(row)
    }

    pub(super) fn mode_row(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> Option<Div> {
        let chosen = self.filters.mode;
        if self.facts.modes.is_empty() && chosen.is_none() {
            return None;
        }
        let mut row = row(theme, t!("facts.mode")).child(
            btn_compact(
                "flt-mode-all",
                theme,
                t!("common.all"),
                None,
                chosen.is_none(),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.filters.mode = None;
                this.refilter();
                cx.notify();
            })),
        );
        for (mode, count) in self.facts.modes.clone() {
            let selected = chosen == Some(mode);
            row = row.child(
                btn_compact(
                    ("flt-mode", mode as usize),
                    theme,
                    format!("{} · {count}", mode.label()),
                    None,
                    selected,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.filters.mode = (!selected).then_some(mode);
                    this.refilter();
                    cx.notify();
                })),
            );
        }
        Some(row.when(chosen.is_some(), |d| d.child(self.steam_only(theme))))
    }

    fn steam_only(&self, theme: &ThemeTokens) -> Div {
        div()
            .text_size(TEXT_SM)
            .text_color(theme.text_muted)
            .child(t!("facts.only_steam_tells"))
    }

    fn more(
        &self,
        id: &'static str,
        is_open: bool,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
        toggle: fn(&mut FactRows),
    ) -> impl IntoElement + use<> {
        let icon = if is_open {
            Icon::ArrowUp
        } else {
            Icon::ArrowDown
        };
        btn_compact(id, theme, "", Some(icon), is_open).on_click(cx.listener(
            move |this, _, _, cx| {
                toggle(&mut this.fact_rows);
                cx.notify();
            },
        ))
    }

    /// Friends at Steam, to see what both have.
    pub(super) fn friend_row(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> Option<Div> {
        let friends = &self.friends.state.side(Source::Steam).friends;
        let chosen = self
            .filters
            .friend
            .as_ref()
            .map(|friend| friend.id.as_str());
        if friends.is_empty() && chosen.is_none() {
            return None;
        }
        let mut row = row(theme, t!("facts.friend")).child(
            btn_compact(
                "flt-friend-all",
                theme,
                t!("common.all"),
                None,
                chosen.is_none(),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.filters.friend = None;
                this.refilter();
                cx.notify();
            })),
        );
        for (place, friend) in friends.iter().enumerate() {
            let selected = chosen == Some(friend.id.as_str());
            if place >= FEW && !self.fact_rows.all_friends && !selected {
                continue;
            }
            let asking = self.fact_rows.asking.as_deref() == Some(friend.id.as_str());
            let label = if asking {
                format!("{} …", friend.name)
            } else {
                friend.name.clone()
            };
            let friend = friend.clone();
            row = row.child(
                btn_compact(
                    SharedString::from(format!("flt-friend-{}", friend.id)),
                    theme,
                    label,
                    None,
                    selected,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if selected {
                        this.filters.friend = None;
                        this.refilter();
                    } else {
                        this.ask_for_games_of(&friend);
                    }
                    cx.notify();
                })),
            );
        }
        if friends.len() > FEW {
            row = row.child(
                self.more("flt-friend-more", self.fact_rows.all_friends, theme, cx, {
                    |rows| rows.all_friends = !rows.all_friends
                }),
            );
        }
        Some(row)
    }

    pub(super) fn ask_for_games_of(&mut self, friend: &Friend) {
        self.fact_rows.asking = Some(friend.id.clone());
        self.send(Command::GamesOfFriend(friend.id.clone()));
    }

    /// The games of a friend came. Nothing means that Steam does not show them.
    pub(super) fn on_games_of_friend(
        &mut self,
        id: &str,
        games: Result<Option<Vec<String>>, String>,
        cx: &mut Context<Self>,
    ) {
        if self.fact_rows.asking.as_deref() != Some(id) {
            return;
        }
        self.fact_rows.asking = None;
        let friends = &self.friends.state.side(Source::Steam).friends;
        let Some(name) = (friends.iter().find(|f| f.id == id)).map(|f| f.name.clone()) else {
            return;
        };
        match games {
            Ok(Some(apps)) => {
                self.filters.friend = Some(Together {
                    id: id.to_owned(),
                    name,
                    apps: Arc::new(apps.into_iter().collect()),
                });
                self.library_filter_open = true;
                self.refilter();
                self.go_to(Surface::Library, cx);
            }
            Ok(None) => self.show_toast(t!("facts.games_are_hidden", name = name), None, cx),
            Err(error) => self.show_toast(error, None, cx),
        }
    }
}
