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
use bohca_core::t;
use gpui::{AnyElement, Context, FontWeight, div, prelude::*};

impl BohcaApp {
    pub(super) fn render_update_button(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let label = match &self.update {
            State::Available { version, .. } => t!("updates.update_version", version = version),
            State::Installing(_) => t!("updates.updating").into(),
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
            t!("updates.updates"),
            t!("updates.bohca_only_asks_github_for_the"),
        )
        .child(
            checkbox(
                "set-updates",
                theme,
                t!("updates.look_for_a_new_version_once"),
                self.settings.check_for_updates,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings.check_for_updates = !this.settings.check_for_updates;
                this.send(Command::Settings(Box::new(this.settings.clone())));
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
            State::Checking => (
                format!("BOHCA {running}"),
                Some(t!("updates.looking").to_owned()),
            ),
            State::Newest => (
                format!("BOHCA {running}"),
                Some(t!("updates.this_is_the_newest_version").into()),
            ),
            State::Available {
                version, by_setup, ..
            } => (
                t!("updates.bohca_is_available", version = version),
                Some(if *by_setup {
                    t!(
                        "updates.you_have_bohca_closes_updates_and",
                        running = running
                    )
                } else {
                    t!("updates.you_have_download_the_new_one", running = running)
                }),
            ),
            State::Installing(version) => (
                t!("updates.updating_to_bohca", version = version),
                Some(t!("updates.bohca_closes_by_itself_when_the").into()),
            ),
            State::Failed(_) => (format!("BOHCA {running}"), None),
        };
        let problem = match &self.update {
            State::Failed(error) => Some(t!(
                "updates.looking_for_a_new_version_failed",
                error = error
            )),
            State::Available {
                problem: Some(error),
                ..
            } => Some(t!("updates.not_updated", error = error)),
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
                                t!("updates.update_now"),
                                Some(Icon::Download),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.send(Command::InstallUpdate);
                                cx.notify();
                            })),
                        )
                    })
                    .child(
                        btn_standard((place, 2usize), theme, t!("updates.whats_new"), None, false)
                            .on_click(move |_, _, cx| cx.open_url(&page)),
                    )
            }
            State::Checking | State::Installing(_) => buttons,
            _ => buttons.child(
                btn_standard((place, 3usize), theme, t!("common.check_now"), None, false)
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
