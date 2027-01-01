//! Says why a game did not open, as far as it is known, with a button that helps.
use super::{
    BohcaApp,
    assets::Icon,
    components::{
        btn_compact, btn_icon, btn_primary_md, btn_standard, modal_backdrop, surface_elevated,
    },
    reach::Reach,
    theme::{SPACE_2, SPACE_3, SPACE_4, TEXT_BASE, TEXT_SM, ThemeTokens},
};
use crate::worker::{Command, care::Act};
use bohca_core::{LaunchTarget, Source, t};
use bohca_platform_windows::why_not::{Fix, Reason};
use gpui::{Context, Div, FontWeight, MouseButton, SharedString, Stateful, div, prelude::*, px};

pub(super) struct WhyNot {
    game: String,
    profile: String,
    title: String,
    reasons: Vec<Reason>,
}

/// What went wrong, and what that means for the person.
fn told(reason: &Reason) -> (String, String) {
    match reason {
        Reason::Runtime { runtime, installer } => (
            t!("why.runtime_is_missing", name = runtime.name()),
            if installer.is_some() {
                t!("why.the_installer_came_along")
            } else {
                t!("why.its_maker_has_it")
            }
            .into(),
        ),
        Reason::Files(names) => (
            t!("why.files_are_missing", names = names.join(", ")),
            t!("why.about_missing_files").into(),
        ),
        Reason::Graphics { module } => (
            t!("why.the_driver_failed", module = module),
            t!("why.about_the_driver").into(),
        ),
        Reason::Crashed { program, module } => (
            t!("why.it_crashed", program = program, module = module),
            t!("why.about_a_crash").into(),
        ),
    }
}

fn driver_page(module: &str) -> &'static str {
    let low = module.to_lowercase();
    if low.starts_with("nv") {
        "https://www.nvidia.com/drivers/"
    } else if low.starts_with("am") || low.starts_with("ati") {
        "https://www.amd.com/support/download/drivers.html"
    } else {
        "https://www.intel.com/content/www/us/en/download-center/home.html"
    }
}

impl BohcaApp {
    pub(super) fn on_why_not(
        &mut self,
        game: String,
        profile: String,
        reasons: Vec<Reason>,
        cx: &mut Context<Self>,
    ) {
        if self.couch.is_some() || self.in_tray {
            let lines: Vec<_> = reasons.iter().map(|reason| told(reason).0).collect();
            return self.show_toast(lines.join("\n"), None, cx);
        }
        let title = (self.data.games.iter())
            .find(|known| known.id == game)
            .map_or_else(String::new, |known| known.title.clone());
        self.why_not = Some(WhyNot {
            game,
            profile,
            title,
            reasons,
        });
        cx.notify();
    }

    /// Checks the files of the copy that was started, where BOHCA or Steam can do that.
    fn check_files_of(&mut self, game: &str, profile: &str) -> Option<Command> {
        let game = self.data.games.iter().find(|known| known.id == game)?;
        if let Some(placed) = self.placed_of(game) {
            return Some(Command::Care {
                source: placed.source,
                source_id: placed.source_id.clone(),
                act: Act::Repair,
            });
        }
        let profile = game.profiles.iter().find(|known| known.id == profile)?;
        match profile.target {
            LaunchTarget::Steam { app_id } => Some(Command::Fix(Fix::Check {
                source: Source::Steam,
                source_id: app_id.to_string(),
            })),
            _ => None,
        }
    }

    pub(super) fn render_why_not(
        &mut self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let (game, profile) = {
            let why = self.why_not.as_ref()?;
            (why.game.clone(), why.profile.clone())
        };
        let can_check = self.check_files_of(&game, &profile).is_some();
        let why = self.why_not.as_ref()?;
        let close = |this: &mut Self, cx: &mut Context<Self>| {
            this.why_not = None;
            cx.notify();
        };
        let mut card = surface_elevated(theme)
            .id("why-not")
            .w(px(560.0))
            .max_w_full()
            .max_h_full()
            .overflow_y_scroll()
            .gap(SPACE_4)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_3)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(18.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.text)
                            .child(t!("why.title", title = why.title)),
                    )
                    .child(
                        btn_icon("why-close", theme, Icon::Close, 30.0, false)
                            .named(t!("common.close"))
                            .on_click(cx.listener(move |this, _, _, cx| close(this, cx))),
                    ),
            );
        for (place, reason) in why.reasons.iter().enumerate() {
            let (what, then) = told(reason);
            let button = |label: &'static str, icon| {
                btn_compact(
                    SharedString::from(format!("why-help-{place}")),
                    theme,
                    label,
                    Some(icon),
                    false,
                )
            };
            let help =
                match reason {
                    Reason::Runtime {
                        installer: Some(installer),
                        ..
                    } => {
                        let installer = installer.clone();
                        Some(
                            button(t!("why.set_it_up"), Icon::Download).on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.send(Command::Fix(Fix::Installer(installer.clone())));
                                    cx.notify();
                                },
                            )),
                        )
                    }
                    Reason::Runtime { runtime, .. } => {
                        let page = runtime.page();
                        Some(
                            button(t!("why.open_the_page"), Icon::External)
                                .on_click(move |_, _, cx| cx.open_url(page)),
                        )
                    }
                    Reason::Graphics { module } => {
                        let page = driver_page(module);
                        Some(
                            button(t!("why.open_the_drivers"), Icon::External)
                                .on_click(move |_, _, cx| cx.open_url(page)),
                        )
                    }
                    Reason::Files(_) | Reason::Crashed { .. } if can_check => {
                        let (game, profile) = (game.clone(), profile.clone());
                        Some(button(t!("why.check_the_files"), Icon::Refresh).on_click(
                            cx.listener(move |this, _, _, cx| {
                                if let Some(command) = this.check_files_of(&game, &profile) {
                                    this.why_not = None;
                                    this.send(command);
                                }
                                cx.notify();
                            }),
                        ))
                    }
                    _ => None,
                };
            card = card.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(TEXT_BASE)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(what),
                    )
                    .child(
                        div()
                            .text_size(TEXT_SM)
                            .line_height(px(18.0))
                            .text_color(theme.text_muted)
                            .child(then),
                    )
                    .children(help.map(|help| div().flex().pt(SPACE_2).child(help))),
            );
        }
        let card = card.child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(SPACE_2)
                .child(
                    btn_primary_md("why-again", theme, t!("why.try_again"), Some(Icon::Play))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(why) = this.why_not.take() {
                                this.send(Command::Launch {
                                    game: why.game,
                                    profile: why.profile,
                                    anyway: false,
                                });
                            }
                            cx.notify();
                        })),
                )
                .child(
                    btn_standard("why-done", theme, t!("common.close"), None, false)
                        .on_click(cx.listener(move |this, _, _, cx| close(this, cx))),
                ),
        );
        Some(
            modal_backdrop("why-not-modal")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| close(this, cx)),
                )
                .child(card),
        )
    }
}
