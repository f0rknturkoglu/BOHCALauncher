//! What a backup would change, the file for another PC, and the report for finding faults.
use super::{
    BohcaApp,
    assets::Icon,
    components::{
        btn_danger, btn_icon, btn_standard, checkbox, modal_backdrop, section_group,
        surface_elevated,
    },
    reach::Reach,
    state::format_relative_time,
    theme::{RADIUS_SM, SPACE_2, SPACE_3, SPACE_4, TEXT_BASE, TEXT_SM, ThemeTokens},
};
use crate::worker::{Command, library_backups, moving::Seen};
use bohca_core::t;
use gpui::{
    ClipboardItem, Context, Div, FontWeight, MouseButton, SharedString, Stateful, div, prelude::*,
    px, uniform_list,
};
use std::{collections::BTreeMap, rc::Rc};

/// More titles than these are only counted.
const SHOWN: usize = 6;

pub(super) struct Restoring {
    pub seen: Option<Seen>,
    /// The report, line by line.
    pub report: Option<Rc<[SharedString]>>,
    with_pictures: bool,
}

impl Default for Restoring {
    fn default() -> Self {
        Self {
            seen: None,
            report: None,
            with_pictures: true,
        }
    }
}

pub(super) fn some_of(titles: impl ExactSizeIterator<Item = String>) -> String {
    let more = titles.len().saturating_sub(SHOWN);
    let mut text = titles.take(SHOWN).collect::<Vec<_>>().join(", ");
    if more > 0 {
        text.push(' ');
        text.push_str(&t!("after.and_more", count = more));
    }
    text
}

fn card_title(theme: &ThemeTokens, title: impl Into<SharedString>, close: Stateful<Div>) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(SPACE_3)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(18.0))
                .font_weight(FontWeight::BOLD)
                .text_color(theme.text)
                .child(title.into()),
        )
        .child(close)
}

impl BohcaApp {
    pub(super) fn close_restoring(&mut self, cx: &mut Context<Self>) {
        self.restoring.seen = None;
        self.restoring.report = None;
        cx.notify();
    }

    /// The backups of each day and a file of the person's own choice.
    pub(super) fn render_restore_settings(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut days = div().flex().flex_row().flex_wrap().gap(SPACE_2);
        for (at, file) in library_backups::list(&self.paths.backups) {
            days = days.child(
                btn_standard(
                    SharedString::from(format!("restore-{at}")),
                    theme,
                    format_relative_time(at),
                    Some(Icon::Clock),
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.send(Command::LookInto(file.clone()));
                    cx.notify();
                })),
            );
        }
        section_group(
            theme,
            t!("settings.restore_a_library"),
            t!("restoring.note"),
        )
        .child(days)
        .child(
            div().flex().child(
                btn_standard(
                    "stor-restore-btn",
                    theme,
                    t!("settings.choose_backup_to_restore"),
                    None,
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.send(Command::Restore);
                    cx.notify();
                })),
            ),
        )
    }

    pub(super) fn render_moving_settings(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        section_group(theme, t!("moving.title"), t!("moving.note"))
            .child(
                checkbox(
                    "move-pictures",
                    theme,
                    t!("moving.with_pictures"),
                    self.restoring.with_pictures,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.restoring.with_pictures = !this.restoring.with_pictures;
                    cx.notify();
                })),
            )
            .child(div().flex().child(
                btn_standard("move-pack", theme, t!("moving.write"), None, false).on_click(
                    cx.listener(|this, _, _, cx| {
                        let pictures = this.restoring.with_pictures;
                        this.send(Command::PackForAnotherPc(pictures));
                        cx.notify();
                    }),
                ),
            ))
    }

    pub(super) fn render_report_settings(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        section_group(theme, t!("report.title"), t!("report.note")).child(
            div().flex().child(
                btn_standard("report-show", theme, t!("report.show"), None, false)
                    .on_click(cx.listener(|this, _, _, cx| this.ask_for_report(cx))),
            ),
        )
    }

    fn ask_for_report(&mut self, cx: &mut Context<Self>) {
        let mut stores: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
        for record in self.data.games.iter().flat_map(|game| &game.records) {
            let (all, installed) = stores.entry(record.source.name()).or_default();
            *all += 1;
            *installed += usize::from(record.installed);
        }
        let s = &self.settings;
        let mut facts = vec![
            format!("{} games", self.data.games.len()),
            format!("Language: {}", bohca_core::i18n::language().code()),
            format!(
                "Offline: {}, tray: {}, overlay: {}, clips: {}, frame rate measured: {}",
                s.offline, s.close_to_tray, s.game_overlay, s.game_clips, s.measure_frames
            ),
        ];
        for (store, (all, installed)) in stores {
            facts.push(format!("{store}: {all} games, {installed} installed"));
        }
        for account in &self.data.accounts {
            facts.push(format!(
                "{} sign-in: {:?}",
                account.source.name(),
                account.state
            ));
        }
        let mut health: Vec<_> = self.connection_health.values().collect();
        health.sort_by(|a, b| a.id.cmp(&b.id));
        for health in health {
            facts.push(format!(
                "{}: {:?} {}",
                health.id, health.status, health.message
            ));
        }
        let names = (self.data.accounts.iter())
            .flat_map(|account| [account.label.clone(), account.account_key.clone()])
            .chain([s.steam_id.clone(), s.retro_name.clone()])
            .collect();
        self.send(Command::WriteReport(facts, names));
        cx.notify();
    }

    pub(super) fn show_report(&mut self, text: &str) {
        let lines = text.lines().map(|line| SharedString::from(line.to_owned()));
        self.restoring.report = Some(lines.collect());
    }

    /// The one of the two dialogs that is open.
    pub(super) fn render_restoring(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let card = if let Some(seen) = &self.restoring.seen {
            self.render_seen(seen, theme, cx)
        } else {
            self.render_report(self.restoring.report.clone()?, theme, cx)
        };
        Some(
            modal_backdrop("restoring-modal")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| this.close_restoring(cx)),
                )
                .child(card.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())),
        )
    }

    fn close_cross(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> Stateful<Div> {
        btn_icon("restoring-close", theme, Icon::Close, 30.0, false)
            .named(t!("common.close"))
            .on_click(cx.listener(|this, _, _, cx| this.close_restoring(cx)))
    }

    fn render_seen(
        &self,
        seen: &Seen,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let changes = &seen.changes;
        let line = |title: String, names: String| {
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(
                    div()
                        .text_size(TEXT_BASE)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text)
                        .child(title),
                )
                .when(!names.is_empty(), |d| {
                    d.child(
                        div()
                            .text_size(TEXT_SM)
                            .line_height(px(18.0))
                            .text_color(theme.text_muted)
                            .child(names),
                    )
                })
        };
        let plain = |text: String| {
            div()
                .text_size(TEXT_SM)
                .line_height(px(18.0))
                .text_color(theme.text_muted)
                .child(text)
        };
        let when = seen.at.map(format_relative_time).unwrap_or_default();
        let name = (seen.file.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut body = div()
            .flex()
            .flex_col()
            .gap(SPACE_3)
            .child(plain(format!("{name} · {when}")))
            .child(plain(t!(
                "restoring.games",
                now = changes.games_now,
                then = changes.games_then
            )));
        if changes.is_empty() {
            body = body.child(line(t!("restoring.nothing_changes").into(), String::new()));
        }
        if !changes.gone.is_empty() {
            body = body.child(line(
                t!("restoring.would_go", count = changes.gone.len()),
                some_of(changes.gone.iter().cloned()),
            ));
        }
        if !changes.back.is_empty() {
            body = body.child(line(
                t!("restoring.would_come", count = changes.back.len()),
                some_of(changes.back.iter().cloned()),
            ));
        }
        if !changes.edited.is_empty() {
            let edited = changes.edited.iter().map(|(title, parts)| {
                let parts: Vec<_> = parts.iter().map(|part| part.label()).collect();
                format!("{title} ({})", parts.join(", "))
            });
            body = body.child(line(
                t!("restoring.would_change", count = changes.edited.len()),
                some_of(edited),
            ));
        }
        if changes.played_less >= 60 {
            let time = super::after_game::played(changes.played_less);
            body = body.child(line(
                t!("restoring.played_less", time = time),
                String::new(),
            ));
        }
        let file = seen.file.clone();
        surface_elevated(theme)
            .id("restoring-seen")
            .w(px(560.0))
            .max_w_full()
            .max_h_full()
            .overflow_y_scroll()
            .gap(SPACE_4)
            .child(card_title(
                theme,
                t!("restoring.title"),
                self.close_cross(theme, cx),
            ))
            .child(body)
            .child(plain(
                if seen.moving {
                    t!("restoring.about_moving")
                } else {
                    t!("restoring.about_the_rest")
                }
                .into(),
            ))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(SPACE_2)
                    .child(
                        btn_danger("restoring-go", theme, t!("restoring.go")).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.send(Command::RestoreNow(file.clone()));
                                this.close_restoring(cx);
                            }),
                        ),
                    )
                    .child(
                        btn_standard("restoring-not", theme, t!("common.cancel"), None, false)
                            .on_click(cx.listener(|this, _, _, cx| this.close_restoring(cx))),
                    ),
            )
    }

    fn render_report(
        &self,
        lines: Rc<[SharedString]>,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (to_save, to_copy) = (lines.clone(), lines.clone());
        let ink = theme.text;
        let count = lines.len();
        surface_elevated(theme)
            .id("report")
            .w(px(860.0))
            .max_w_full()
            .max_h_full()
            .gap(SPACE_3)
            .child(card_title(
                theme,
                t!("report.title"),
                self.close_cross(theme, cx),
            ))
            .child(
                div()
                    .text_size(TEXT_SM)
                    .line_height(px(18.0))
                    .text_color(theme.text_muted)
                    .child(t!("report.read_it_first")),
            )
            .child(
                div()
                    .h(px(420.0))
                    .w_full()
                    .p(SPACE_2)
                    .rounded(RADIUS_SM)
                    .bg(theme.glass)
                    .overflow_hidden()
                    .child(
                        uniform_list("report-lines", count, move |range, _, _| {
                            range
                                .filter_map(|at| lines.get(at))
                                .map(|line| {
                                    div()
                                        .h(px(18.0))
                                        .truncate()
                                        .font_family("Consolas")
                                        .text_size(px(12.0))
                                        .line_height(px(18.0))
                                        .text_color(ink)
                                        .child(line.clone())
                                })
                                .collect::<Vec<_>>()
                        })
                        .size_full(),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(SPACE_2)
                    .child(
                        btn_standard("report-save", theme, t!("report.save"), None, true).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.send(Command::SaveReport(to_save.join("\n")));
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        btn_standard("report-copy", theme, t!("settings.copy"), None, false)
                            .on_click(move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    to_copy.join("\n"),
                                ));
                            }),
                    ),
            )
    }
}
