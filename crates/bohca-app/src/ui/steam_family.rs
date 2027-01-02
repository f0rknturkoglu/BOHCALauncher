//! The part of Steam's window about the games that its family shares.
use super::{
    BohcaApp,
    assets::Icon,
    components::{btn_compact, surface_card},
    theme::{SPACE_2, TEXT_BASE, TEXT_SM, ThemeTokens},
};
use crate::worker::{Command, steam_family::Action};
use bohca_core::t;
use gpui::{Context, Div, FontWeight, div, prelude::*};

impl BohcaApp {
    pub(super) fn render_steam_family(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> Div {
        let account = &self.steam_family;
        let (text, is_problem) = if account.busy {
            (t!("family.asked").to_owned(), false)
        } else if let Some(error) = &account.error {
            (
                t!("achievements.store_does_not_answer", error = error),
                true,
            )
        } else if account.expired {
            (t!("achievements.sign_in_again").to_owned(), true)
        } else if account.alone {
            (t!("family.none").to_owned(), false)
        } else if account.signed_in {
            (t!("family.games", count = account.games), false)
        } else {
            (t!("family.note").to_owned(), false)
        };
        let button = |id: &'static str, label: &'static str, icon, action: Action| {
            btn_compact(id, theme, label, Some(icon), false).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.send(Command::SteamFamily(action));
                    cx.notify();
                },
            ))
        };
        let mut row = div().flex().flex_row().flex_wrap().gap(SPACE_2);
        if !account.busy {
            if !account.signed_in || account.expired {
                row = row.child(button(
                    "family-sign-in",
                    t!("sources.sign_in"),
                    Icon::External,
                    Action::SignIn,
                ));
            } else {
                row = row.child(button(
                    "family-read",
                    t!("family.read_again"),
                    Icon::Refresh,
                    Action::Read,
                ));
            }
            if account.signed_in {
                row = row.child(button(
                    "family-sign-out",
                    t!("achievements.sign_out"),
                    Icon::Close,
                    Action::SignOut,
                ));
            }
        }
        surface_card(theme)
            .gap(SPACE_2)
            .child(
                div()
                    .text_size(TEXT_BASE)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child(t!("family.title")),
            )
            .child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(if is_problem {
                        theme.warning_text
                    } else {
                        theme.text_muted
                    })
                    .child(text),
            )
            .child(row)
    }
}
