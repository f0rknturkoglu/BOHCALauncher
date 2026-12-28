//! Tells about a newer BOHCA: a button in the title bar, a card under the bell and the
//! group in Settings.
use crate::{
    ui::{
        BohcaApp,
        assets::Icon,
        components::{btn_compact, btn_primary_md, btn_standard, checkbox, section_group},
        theme::{RADIUS_MD, SPACE_1, SPACE_2, SPACE_3, TEXT_BASE, TEXT_SM, ThemeTokens},
    },
    worker::{Command, updates::State},
};
use gpui::{AnyElement, Context, FontWeight, div, prelude::*};

impl BohcaApp {
    pub(super) fn render_update_button(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let label = match &self.update {
            State::Available { version, .. } => format!("Update {version}"),
            State::Installing(_) => "Updating…".into(),
            _ => return None,
        };
        Some(
            btn_compact("title-update", theme, label, Some(Icon::Download), true)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.notifications_open = true;
                    cx.notify();
                }))
                .into_any_element(),
        )
    }

    /// The card at the top of the activity list.
    pub(super) fn render_update_card(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !matches!(self.update, State::Available { .. } | State::Installing(_)) {
            return None;
        }
        Some(
            div()
                .flex()
                .flex_col()
                .gap(SPACE_2)
                .p(SPACE_3)
                .rounded(RADIUS_MD)
                .bg(theme.glass)
                .child(self.render_update_state(theme, "notif", cx))
                .into_any_element(),
        )
    }

    pub(super) fn render_update_settings(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        section_group(
            theme,
            "Updates",
            "BOHCA only asks GitHub for the newest version. Nothing about your library is sent",
        )
        .child(
            checkbox(
                "set-updates",
                theme,
                "Look for a new version once a day",
                self.settings.check_for_updates,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings.check_for_updates = !this.settings.check_for_updates;
                this.send(Command::Settings(this.settings.clone()));
                cx.notify();
            })),
        )
        .child(self.render_update_state(theme, "set", cx))
    }

    fn render_update_state(
        &self,
        theme: &ThemeTokens,
        place: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let running = env!("CARGO_PKG_VERSION");
        let (title, detail) = match &self.update {
            State::NotChecked => (format!("BOHCA {running}"), None),
            State::Checking => (format!("BOHCA {running}"), Some("Looking…".to_owned())),
            State::Newest => (
                format!("BOHCA {running}"),
                Some("This is the newest version.".into()),
            ),
            State::Available {
                version, by_setup, ..
            } => (
                format!("BOHCA {version} is available"),
                Some(if *by_setup {
                    format!("You have {running}. BOHCA closes, updates and opens again.")
                } else {
                    format!("You have {running}. Download the new one from its page.")
                }),
            ),
            State::Installing(version) => (
                format!("Updating to BOHCA {version}"),
                Some("BOHCA closes by itself when the download is ready.".into()),
            ),
            State::Failed(_) => (format!("BOHCA {running}"), None),
        };
        let problem = match &self.update {
            State::Failed(error) => Some(format!("Looking for a new version failed: {error}")),
            State::Available {
                problem: Some(error),
                ..
            } => Some(format!("Not updated: {error}")),
            _ => None,
        };
        let buttons = div().flex().flex_row().flex_wrap().gap(SPACE_2);
        let buttons = match &self.update {
            State::Available { page, by_setup, .. } => {
                let page = page.clone();
                buttons
                    .when(*by_setup, |d| {
                        d.child(
                            btn_primary_md(
                                (place, 1usize),
                                theme,
                                "Update now",
                                Some(Icon::Download),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.send(Command::InstallUpdate);
                                cx.notify();
                            })),
                        )
                    })
                    .child(
                        btn_standard((place, 2usize), theme, "What's new", None, false)
                            .on_click(move |_, _, cx| cx.open_url(&page)),
                    )
            }
            State::Checking | State::Installing(_) => buttons,
            _ => buttons.child(
                btn_standard((place, 3usize), theme, "Check now", None, false)
                    .when(self.settings.offline, |b| b.opacity(0.45))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if !this.settings.offline {
                            this.send(Command::CheckForUpdates);
                            cx.notify();
                        }
                    })),
            ),
        };
        div()
            .flex()
            .flex_col()
            .gap(SPACE_1)
            .child(
                div()
                    .text_size(TEXT_BASE)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child(title),
            )
            .when_some(detail, |d, text| {
                d.child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(theme.text_muted)
                        .child(text),
                )
            })
            .when_some(problem, |d, text| {
                d.child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(theme.error_text)
                        .child(text),
                )
            })
            .child(buttons.pt(SPACE_1))
            .into_any_element()
    }
}
