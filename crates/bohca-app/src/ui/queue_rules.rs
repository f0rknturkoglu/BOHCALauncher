//! How fast and when games are fetched, and what the PC does after the last one.
use super::{
    BohcaApp,
    assets::Icon,
    components::{
        btn_compact, btn_primary_md, checkbox, modal_backdrop, section_group, surface_elevated,
    },
    reach::Reach,
    theme::{SPACE_2, SPACE_3, SPACE_4, TEXT_BASE, TEXT_SM, ThemeTokens},
};
use crate::worker::{Command, downloads::Rule};
use bohca_core::{
    downloads::{Rules, WhenDone},
    t,
};
use gpui::{
    AnyElement, Context, Div, FontWeight, SharedString, Stateful, Window, div, prelude::*, px,
};

/// In MB a second; 0 is as fast as possible.
const LIMITS: [u32; 6] = [0, 1, 2, 5, 10, 25];
/// At night, when nobody needs the line.
const USUAL_HOURS: (u8, u8) = (2, 8);

pub(super) fn hour_text(hour: u8) -> String {
    format!("{hour:02}:00")
}

fn ending_text(rules: Rules) -> String {
    let seconds = rules.ends_in.unwrap_or_default();
    match rules.when_done {
        WhenDone::ShutDown => t!("queue.shuts_down_in", seconds = seconds),
        _ => t!("queue.sleeps_in", seconds = seconds),
    }
}

fn labelled(label: &'static str, theme: &ThemeTokens, content: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(SPACE_3)
        .child(
            div()
                .w(px(190.0))
                .flex_shrink_0()
                .text_size(TEXT_SM)
                .text_color(theme.text_muted)
                .child(label),
        )
        .child(content)
}

fn chips() -> Div {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(SPACE_2)
}

impl BohcaApp {
    fn queue_rule(&mut self, rule: Rule, cx: &mut Context<Self>) {
        self.send(Command::DownloadRule(rule));
        cx.notify();
    }

    fn save_settings(&mut self, cx: &mut Context<Self>) {
        self.send(Command::Settings(Box::new(self.settings.clone())));
        cx.notify();
    }

    pub(super) fn render_queue_rules(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> Div {
        let rules = self.downloads.rules;
        let mut limits = chips();
        for limit in LIMITS {
            let label: SharedString = match limit {
                0 => t!("queue.as_fast_as_possible").into(),
                limit => format!("{limit} MB/s").into(),
            };
            let active = self.settings.download_limit == limit;
            limits = limits.child(
                btn_compact(("queue-limit", limit as usize), theme, label, None, active).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.settings.download_limit = limit;
                        this.save_settings(cx);
                    }),
                ),
            );
        }
        limits = limits.child(
            btn_compact(
                "queue-slow",
                theme,
                t!("queue.slow_for_an_hour"),
                Some(Icon::Clock),
                rules.slow,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.queue_rule(Rule::Slow(!rules.slow), cx);
            })),
        );

        let hours = self.settings.download_hours;
        let mut times = chips().child(
            checkbox(
                "queue-hours",
                theme,
                t!("queue.only_at_these_hours"),
                hours.is_some(),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings.download_hours = match this.settings.download_hours {
                    Some(_) => None,
                    None => Some(USUAL_HOURS),
                };
                this.save_settings(cx);
            })),
        );
        if let Some((from, to)) = hours {
            times = times
                .child(self.hour_stepper("queue-from", from, false, theme, cx))
                .child(div().text_color(theme.text_muted).child("–"))
                .child(self.hour_stepper("queue-to", to, true, theme, cx));
        }

        let mut endings = chips();
        for (at, (what, label)) in [
            (WhenDone::Nothing, t!("couch.off")),
            (WhenDone::Sleep, t!("couch.sleep")),
            (WhenDone::ShutDown, t!("couch.shut_down")),
        ]
        .into_iter()
        .enumerate()
        {
            endings = endings.child(
                btn_compact(
                    ("queue-when-done", at),
                    theme,
                    label,
                    None,
                    rules.when_done == what,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.queue_rule(Rule::WhenDone(what), cx);
                })),
            );
        }
        section_group(theme, t!("queue.title"), t!("queue.note"))
            .max_w(px(980.0))
            .child(labelled(t!("queue.speed"), theme, limits))
            .child(labelled(t!("queue.when"), theme, times))
            .child(labelled(t!("queue.when_done"), theme, endings))
    }

    fn hour_stepper(
        &self,
        id: &'static str,
        hour: u8,
        is_end: bool,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let step = |by: u8| {
            cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _, cx| {
                if let Some((from, to)) = &mut this.settings.download_hours {
                    let hour = if is_end { to } else { from };
                    *hour = (*hour + by) % 24;
                }
                this.save_settings(cx);
            })
        };
        chips()
            .gap(px(4.0))
            .child(
                btn_compact((id, 0_usize), theme, "−", None, false)
                    .named(t!("queue.an_hour_earlier"))
                    .on_click(step(23)),
            )
            .child(
                div()
                    .w(px(46.0))
                    .text_center()
                    .text_size(TEXT_BASE)
                    .text_color(theme.text)
                    .child(hour_text(hour)),
            )
            .child(
                btn_compact((id, 1_usize), theme, "+", None, false)
                    .named(t!("queue.an_hour_later"))
                    .on_click(step(1)),
            )
    }

    /// The queue told how it goes on.
    pub(super) fn on_queue_rules(
        &mut self,
        rules: Rules,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let before = std::mem::replace(&mut self.downloads.rules, rules);
        if before.ends_in.is_none() && rules.ends_in.is_some() {
            if let Some(tray) = &self.tray {
                tray.show_notification(t!("queue.all_is_done"), &ending_text(rules));
            }
            // Whoever is at the PC has to see it to be able to say no.
            if let Some(window) = window {
                self.leave_tray(window, cx);
            }
        }
        cx.notify();
    }

    /// Leaves the PC on, if it was about to sleep or shut down.
    pub(super) fn keep_pc_on(&mut self, cx: &mut Context<Self>) -> bool {
        let soon = self.downloads.rules.ends_in.is_some();
        if soon {
            self.downloads.rules.ends_in = None;
            self.queue_rule(Rule::WhenDone(WhenDone::Nothing), cx);
        }
        soon
    }

    pub(super) fn render_power_warning(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let rules = self.downloads.rules;
        rules.ends_in?;
        let card: AnyElement = surface_elevated(theme)
            .id("power-warning")
            .w(px(460.0))
            .max_w_full()
            .gap(SPACE_4)
            .child(
                div()
                    .text_size(px(18.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme.text)
                    .child(t!("queue.all_is_done")),
            )
            .child(
                div()
                    .text_size(px(15.0))
                    .line_height(px(22.0))
                    .text_color(theme.text)
                    .child(ending_text(rules)),
            )
            .child(div().flex().flex_row().child(
                btn_primary_md("keep-pc-on", theme, t!("queue.leave_it_on"), None).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.keep_pc_on(cx);
                    }),
                ),
            ))
            .into_any_element();
        Some(modal_backdrop("power-warning-behind").child(card))
    }
}
