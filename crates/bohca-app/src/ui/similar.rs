//! Games of the own library that resemble the one whose page is open.
use super::{
    BohcaApp,
    components::section_title,
    details::page_card,
    reach::Reach,
    theme::{RADIUS_CARD, SPACE_2, SPACE_4, TEXT_BASE, TEXT_SM, ThemeTokens},
};
use bohca_core::{
    similar::{Common, Similar, Traits, similar},
    t,
};
use gpui::{Context, Div, FontWeight, Role, SharedString, div, prelude::*, px};

const MOST: usize = 6;
const NARROWEST: f32 = 92.0;
const WIDEST: f32 = 132.0;

#[derive(Default)]
pub(super) struct Found {
    /// The game they resemble.
    game: Option<String>,
    games: Vec<Similar>,
}

fn why(common: &Common) -> String {
    match common {
        Common::Maker(_) => t!("similar.same_maker").into(),
        Common::Genres(names) => names
            .iter()
            .map(|name| {
                if matches!(name.as_str(), "rpg" | "moba" | "mmo") {
                    return name.to_uppercase();
                }
                let mut letters = name.chars();
                (letters.next()).map_or_else(String::new, |first| {
                    first.to_uppercase().chain(letters).collect()
                })
            })
            .collect::<Vec<_>>()
            .join(", "),
        Common::Subject => t!("similar.same_subject").into(),
    }
}

impl BohcaApp {
    /// Compares the library with this game once, beside the window.
    pub(super) fn look_for_similar(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.similar.game.as_deref() == Some(id) {
            return;
        }
        self.similar = Found {
            game: Some(id.to_owned()),
            games: Vec::new(),
        };
        let games: Vec<Traits> = (self.data.games.iter())
            .filter(|game| game.id == id || !game.is_extra())
            .filter(|game| game.id == id || !self.hidden_duplicate_ids.contains(&game.id))
            .map(Traits::of)
            .collect();
        let id = id.to_owned();
        cx.spawn(async move |this, cx| {
            let (id, games) = (cx.background_executor())
                .spawn(async move {
                    let found = similar(&games, &id, MOST);
                    (id, found)
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                if app.similar.game.as_ref() == Some(&id) {
                    app.similar.games = games;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn render_similar(
        &mut self,
        width: f32,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let inside = width - 2.0 * f32::from(SPACE_4);
        let gap = f32::from(SPACE_4);
        let fit = (((inside + gap) / (NARROWEST + gap)) as usize).clamp(2, MOST);
        let each = ((inside + gap) / fit as f32 - gap).min(WIDEST).floor();
        let shown: Vec<_> = (self.similar.games.iter())
            .filter_map(|one| {
                let meta = self.card_meta.iter().find(|meta| meta.id == one.id)?;
                Some((meta.clone(), why(&one.common)))
            })
            .take(fit)
            .collect();
        if shown.is_empty() {
            return None;
        }
        let mut row = div().flex().flex_row().gap(SPACE_4);
        for (meta, why) in shown {
            let id = meta.id.clone();
            let cover = self.small_cover(&meta);
            let hover = theme.glass;
            row = row.child(
                div()
                    .id(SharedString::from(format!("similar-{id}")))
                    .reach(Role::Link, meta.title.clone())
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .w(px(each))
                    .rounded(RADIUS_CARD)
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover))
                    .child(div().w_full().h(px((each * 1.5).round())).child(cover))
                    .child(
                        div()
                            .pt(px(5.0))
                            .truncate()
                            .text_size(TEXT_BASE)
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.text)
                            .child(meta.title.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(TEXT_SM)
                            .text_color(theme.text_muted)
                            .child(why),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_game_details(id.clone(), cx);
                    })),
            );
        }
        Some(
            page_card(theme)
                .gap(SPACE_2)
                .child(section_title(theme, t!("similar.title")))
                .child(row.pt(px(6.0))),
        )
    }
}
