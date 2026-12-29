//! Which stores tell BOHCA about achievements, and the sign-ins that some of them need.
use super::{
    BohcaApp,
    assets::Icon,
    components::{btn_compact, provider_mark, section_title, surface_card},
    theme::{SPACE_2, SPACE_3, TEXT_BASE, TEXT_SM, ThemeTokens},
};
use crate::worker::{
    Command,
    achievements::{Account, Action},
};
use bohca_core::{Source, t};
use gpui::{Context, Div, FontWeight, div, prelude::*, px};

/// In the order of the page. Some have a sign-in of their own, console games a key.
const STORES: [Source; 7] = [
    Source::Steam,
    Source::Epic,
    Source::Gog,
    Source::Xbox,
    Source::Ea,
    Source::Ubisoft,
    Source::Emulated,
];
/// The tab of the settings with all keys.
const KEYS_TAB: usize = 2;

impl BohcaApp {
    fn achievement_account(&self, source: Source) -> Option<&Account> {
        (self.achievement_accounts.iter()).find(|account| account.source == source)
    }

    /// What is told about a store, and whether it is a problem.
    fn achievement_source_text(&self, source: Source) -> (String, bool) {
        let own = self.achievement_account(source);
        if let Some(error) = own.and_then(|account| account.error.as_ref()) {
            return (
                t!("achievements.store_does_not_answer", error = error),
                true,
            );
        }
        let library = (self.data.accounts.iter()).find(|account| account.source == source);
        let text = match (source, own) {
            (Source::Steam, _) => t!("achievements.steam_by_itself").to_owned(),
            (Source::Epic, _) => match library {
                Some(account) => t!("achievements.epic_connected", name = account.label),
                None => t!("achievements.epic_not_connected").to_owned(),
            },
            (Source::Gog, _) => match library {
                Some(account) => t!("achievements.gog_connected", name = account.label),
                None => t!("achievements.gog_not_connected").to_owned(),
            },
            (Source::Emulated, _) => match self.settings.retro_name.as_str() {
                name if !name.is_empty() && self.has_retro_key() => {
                    t!("achievements.retro_achievements_of", name = name)
                }
                _ => t!("achievements.retro_achievements_needs_a_key").to_owned(),
            },
            (_, Some(account)) if account.busy => t!("achievements.store_is_asked").to_owned(),
            (_, Some(account)) if account.expired => {
                return (t!("achievements.sign_in_again").to_owned(), true);
            }
            (_, Some(account)) if account.label.is_some() => {
                let name = account.label.as_deref().unwrap_or_default();
                let games = (self.data.counts.get(source.key()))
                    .map_or(0, |(owned, installed, _)| (*owned).max(*installed));
                if games == 0 {
                    t!("achievements.signed_in_without_games", name = name)
                } else {
                    t!("achievements.signed_in_as", name = name)
                }
            }
            (Source::Xbox, _) => t!("achievements.xbox_needs_a_sign_in").to_owned(),
            _ => t!("achievements.store_needs_a_sign_in").to_owned(),
        };
        (text, false)
    }

    fn has_retro_key(&self) -> bool {
        self.credentials.get("retro_key").copied().unwrap_or(false)
    }

    fn achievement_source_buttons(
        &self,
        theme: &ThemeTokens,
        source: Source,
        cx: &mut Context<Self>,
    ) -> Div {
        let row = div().flex().flex_shrink_0().gap(SPACE_2);
        if source == Source::Emulated {
            return row.child(
                btn_compact(
                    "achievements-retro",
                    theme,
                    t!("sources.set_up"),
                    Some(Icon::Settings),
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.secret_slot = "retro_key".into();
                    this.open_settings_tab(KEYS_TAB, cx);
                })),
            );
        }
        let Some(account) = self
            .achievement_account(source)
            .filter(|_| matches!(source, Source::Xbox | Source::Ea | Source::Ubisoft))
        else {
            return row;
        };
        let button = |id: &str, label: &'static str, icon: Icon, command: fn(Source) -> Command| {
            btn_compact(
                gpui::SharedString::from(format!("achievements-{id}-{}", source.key())),
                theme,
                label,
                Some(icon),
                false,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.send(command(source));
                cx.notify();
            }))
        };
        if account.busy {
            return row.child(button(
                "cancel",
                t!("common.cancel"),
                Icon::Close,
                Command::CancelSource,
            ));
        }
        let sign_in = |label| {
            button("sign-in", label, Icon::Connections, |source| {
                Command::AchievementAccount {
                    source,
                    action: Action::SignIn,
                }
            })
        };
        let sign_out = button(
            "sign-out",
            t!("achievements.sign_out"),
            Icon::Close,
            |source| Command::AchievementAccount {
                source,
                action: Action::SignOut,
            },
        );
        if account.label.is_none() {
            row.child(sign_in(t!("sources.sign_in")))
        } else if account.expired {
            row.child(sign_in(t!("sources.sign_in"))).child(sign_out)
        } else {
            row.child(button(
                "read",
                t!("achievements.read_now"),
                Icon::Refresh,
                |source| Command::AchievementAccount {
                    source,
                    action: Action::ReadAll,
                },
            ))
            .child(sign_out)
        }
    }

    pub(super) fn render_achievement_sources(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut card = surface_card(theme).gap(SPACE_3).child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(section_title(theme, t!("achievements.achievements")))
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(theme.text_muted)
                        .child(t!("achievements.about_the_sources")),
                ),
        );
        for source in STORES {
            let (text, problem) = self.achievement_source_text(source);
            card = card.child(
                div()
                    .flex()
                    .items_center()
                    .gap(SPACE_3)
                    .min_h(px(44.0))
                    .child(provider_mark(source, 30.0, theme.text_muted))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(TEXT_BASE)
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(match source {
                                        Source::Emulated => "RetroAchievements",
                                        _ => source.name(),
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(TEXT_SM)
                                    .text_color(if problem {
                                        theme.warning_text
                                    } else {
                                        theme.text_muted
                                    })
                                    .child(text),
                            ),
                    )
                    .child(self.achievement_source_buttons(theme, source, cx)),
            );
        }
        card
    }
}
