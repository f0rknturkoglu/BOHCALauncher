//! The part of the health page that says which packages the installed games lack.
use super::{
    BohcaApp,
    assets::Icon,
    components::{btn_compact, btn_standard, surface_card},
    theme::{SPACE_2, SPACE_3, TEXT_BASE, TEXT_LG, TEXT_SM, ThemeTokens},
};
use crate::worker::Command;
use bohca_core::t;
use bohca_platform_windows::why_not::Fix;
use gpui::{Context, Div, FontWeight, SharedString, div, prelude::*};

impl BohcaApp {
    pub(super) fn render_missing_packages(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let small = |text: SharedString| {
            div()
                .text_size(TEXT_SM)
                .text_color(theme.text_muted)
                .child(text)
        };
        let mut card = surface_card(theme)
            .gap(SPACE_3)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(SPACE_2)
                    .child(
                        div()
                            .text_size(TEXT_LG)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(t!("packages.title")),
                    )
                    .child(
                        btn_standard(
                            "packages-check",
                            theme,
                            if self.checking_packages {
                                t!("packages.looking")
                            } else {
                                t!("packages.look")
                            },
                            Some(Icon::Search),
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            if !this.checking_packages {
                                this.checking_packages = true;
                                this.send(Command::CheckPackages);
                                cx.notify();
                            }
                        })),
                    ),
            )
            .child(small(t!("packages.note").into()));
        let Some(all) = &self.missing_packages else {
            return card;
        };
        if all.is_empty() {
            return card.child(small(t!("packages.nothing_is_missing").into()));
        }
        for (at, package) in all.iter().enumerate() {
            let button = |label: &'static str, icon| {
                btn_compact(("package-help", at), theme, label, Some(icon), false)
            };
            let help = match package.installer.clone() {
                Some(installer) => button(t!("why.set_it_up"), Icon::Download).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.send(Command::Fix(Fix::Installer(installer.clone())));
                        cx.notify();
                    }),
                ),
                None => {
                    let page = package.runtime.page();
                    button(t!("why.open_the_page"), Icon::External)
                        .on_click(move |_, _, cx| cx.open_url(page))
                }
            };
            card = card.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(SPACE_3)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .flex_1()
                            .child(
                                div()
                                    .text_size(TEXT_BASE)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text)
                                    .child(package.runtime.name()),
                            )
                            .child(small(
                                super::restoring::some_of(package.games.iter().cloned()).into(),
                            )),
                    )
                    .child(help),
            );
        }
        card
    }
}
