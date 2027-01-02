//! The list under the bell: what happened, what was not read yet, and where it leads.
use crate::{
    ui::{
        BohcaApp,
        assets::Icon,
        components::{btn_compact, checkbox, icon_svg, section_group, segment, segmented, tip},
        reach::Reach,
        state::{Surface, format_relative_time},
        theme::{
            RADIUS_MD, RADIUS_PILL, SPACE_1, SPACE_2, SPACE_3, TEXT_BASE, TEXT_SM, ThemeTokens,
        },
    },
    worker::{Command, noticing::Act},
};
use bohca_core::{
    ConnectionHealth, ConnectionStatus,
    notices::{NewNotice, Notice, NoticeKind, sign_in_key},
    t,
};
use gpui::{AnyElement, Context, Div, FontWeight, Hsla, Role, div, prelude::*, px};

#[derive(Default)]
pub(super) struct Bell {
    pub list: Vec<Notice>,
    only_unread: bool,
    /// The other side: what BOHCA is doing.
    pub shows_work: bool,
    /// What came while a game ran and was not shown.
    held: usize,
}

impl Bell {
    /// How many there are, and whether one of them asks for something to be done.
    pub fn unread(&self) -> (usize, bool) {
        let unread = || self.list.iter().filter(|notice| !notice.read);
        (unread().count(), unread().any(|n| n.kind.is_alarm()))
    }
}

/// Where an entry leads, besides the page of its game.
fn page(kind: NoticeKind) -> Option<Surface> {
    match kind {
        NoticeKind::Achievement => Some(Surface::Achievements),
        NoticeKind::Deal => Some(Surface::Wishes),
        NoticeKind::Game => Some(Surface::Downloads),
        NoticeKind::Clip => Some(Surface::Gallery),
        NoticeKind::Library => Some(Surface::Library),
        NoticeKind::SignIn => Some(Surface::Sources),
        NoticeKind::Problem => None,
    }
}

fn look(kind: NoticeKind, theme: &ThemeTokens) -> (Icon, Hsla) {
    match kind {
        NoticeKind::Achievement => (Icon::Trophy, theme.warning_text),
        NoticeKind::Deal => (Icon::Wishes, theme.installed_green),
        NoticeKind::Game => (Icon::Download, theme.accent_text),
        NoticeKind::Clip => (Icon::Picture, theme.accent_text),
        NoticeKind::Library => (Icon::Library, theme.accent_text),
        NoticeKind::SignIn => (Icon::Connections, theme.warning_text),
        NoticeKind::Problem => (Icon::Info, theme.error_text),
    }
}

impl BohcaApp {
    /// Shows news for a moment, unless the person does not want them, or not now.
    pub(super) fn tell_of(&mut self, notice: &NewNotice, cx: &mut Context<Self>) {
        if self.settings.muted.contains(&notice.kind) {
            return;
        }
        if self.settings.quiet_in_game && !self.playing.is_empty() && !notice.kind.is_alarm() {
            self.bell.held += 1;
            return;
        }
        self.show_toast(notice.text.clone(), None, cx);
    }

    pub(super) fn tell_what_was_held(&mut self, cx: &mut Context<Self>) {
        if !self.playing.is_empty() || self.bell.held == 0 {
            return;
        }
        let count = std::mem::take(&mut self.bell.held);
        // Couch mode sums up the game there.
        if self.couch.is_none() {
            self.show_toast(t!("notices.came_in_game", count = count), None, cx);
        }
    }

    pub(super) fn render_notice_settings(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut kinds = div().flex().flex_row().flex_wrap().gap(SPACE_2);
        for kind in NoticeKind::NEWS {
            let wanted = !self.settings.muted.contains(&kind);
            kinds = kinds.child(
                btn_compact(
                    ("notice-kind", kind as usize),
                    theme,
                    kind.label(),
                    wanted.then_some(Icon::Check),
                    wanted,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let muted = &mut this.settings.muted;
                    if wanted {
                        muted.push(kind);
                    } else {
                        muted.retain(|other| *other != kind);
                    }
                    this.send(Command::Settings(Box::new(this.settings.clone())));
                    cx.notify();
                })),
            );
        }
        section_group(theme, t!("notices.title"), t!("notices.note"))
            .child(kinds)
            .child(
                checkbox(
                    "set-quiet-in-game",
                    theme,
                    t!("notices.quiet_in_game"),
                    self.settings.quiet_in_game,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.quiet_in_game = !this.settings.quiet_in_game;
                    this.send(Command::Settings(Box::new(this.settings.clone())));
                    cx.notify();
                })),
            )
    }

    pub(super) fn keep_notice(&mut self, notice: NewNotice) {
        self.send(Command::Notices(Act::Keep(notice)));
    }

    /// A sign-in that ran out is told once; the word goes away when it works again.
    pub(super) fn note_connection(&mut self, health: &ConnectionHealth) {
        match health.status {
            ConnectionStatus::NeedsLogin => self.keep_notice(NewNotice::sign_in(
                &health.id,
                t!("notifications.sign_in_again", name = health.label),
            )),
            ConnectionStatus::Active => {
                let key = sign_in_key(&health.id);
                if (self.bell.list.iter()).any(|notice| notice.key.as_ref() == Some(&key)) {
                    self.send(Command::Notices(Act::Settle(key)));
                }
            }
            _ => {}
        }
    }

    fn open_notice(&mut self, notice: &Notice, cx: &mut Context<Self>) {
        if !notice.read {
            self.send(Command::Notices(Act::Read(Some(notice.id))));
        }
        let game = (notice.game.as_ref())
            .filter(|id| self.data.games.iter().any(|game| game.id == **id))
            .cloned();
        if let Some(game) = game {
            self.notifications_open = false;
            self.open_game_details(game, cx);
        } else if let Some(page) = page(notice.kind) {
            self.notifications_open = false;
            self.go_to(page, cx);
        }
        cx.notify();
    }

    /// What happened on one side, what is going on on the other.
    pub(super) fn render_bell_tabs(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (unread, _) = self.bell.unread();
        let news = if unread > 0 {
            format!("{} · {unread}", t!("notifications.notifications"))
        } else {
            t!("notifications.notifications").to_owned()
        };
        let tab = |id: &'static str, label: String, icon, work: bool, cx: &mut Context<Self>| {
            segment(id, theme, label, Some(icon), self.bell.shows_work == work).on_click(
                cx.listener(move |this, _, _, cx| {
                    this.bell.shows_work = work;
                    cx.notify();
                }),
            )
        };
        segmented(theme)
            .child(tab("bell-news", news, Icon::Bell, false, cx))
            .child(tab(
                "bell-work",
                t!("common.activity").to_owned(),
                Icon::Refresh,
                true,
                cx,
            ))
    }

    pub(super) fn render_notices(
        &mut self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.bell.list.is_empty() {
            return nothing(theme, Some(t!("notifications.what_comes_here")));
        }
        let (unread, _) = self.bell.unread();
        let only_unread = self.bell.only_unread;
        let shown: Vec<_> = (self.bell.list.iter())
            .filter(|notice| !only_unread || !notice.read)
            .cloned()
            .collect();
        let choice =
            |id: &'static str, label: &'static str, unread: bool, cx: &mut Context<Self>| {
                btn_compact(id, theme, label, None, only_unread == unread).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.bell.only_unread = unread;
                        cx.notify();
                    },
                ))
            };
        let row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(SPACE_1)
            .child(choice("bell-all", t!("common.all"), false, cx))
            .child(choice("bell-unread", t!("notifications.unread"), true, cx))
            .child(div().flex_1())
            .when(unread > 0, |d| {
                d.child(
                    btn_compact(
                        "bell-read-all",
                        theme,
                        t!("notifications.mark_all_read"),
                        Some(Icon::Check),
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.send(Command::Notices(Act::Read(None)));
                        cx.notify();
                    })),
                )
            })
            .when(unread == 0, |d| {
                d.child(
                    btn_compact(
                        "bell-remove-read",
                        theme,
                        t!("notifications.remove_read"),
                        Some(Icon::Close),
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.send(Command::Notices(Act::Remove(None)));
                        cx.notify();
                    })),
                )
            });
        let list = if shown.is_empty() {
            nothing(theme, None)
        } else {
            let rows: Vec<_> = (shown.into_iter())
                .map(|notice| self.render_notice(notice, theme, cx))
                .collect();
            div()
                .flex()
                .flex_col()
                .gap(SPACE_1)
                .children(rows)
                .into_any_element()
        };
        div()
            .flex()
            .flex_col()
            .gap(SPACE_3)
            .child(row)
            .child(list)
            .into_any_element()
    }

    fn render_notice(
        &mut self,
        notice: Notice,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (icon, color) = look(notice.kind, theme);
        let (id, read, at) = (notice.id, notice.read, notice.at);
        let game = (notice.game.as_ref())
            .and_then(|id| self.card_meta.iter().find(|meta| meta.id == *id))
            .cloned();
        let mark = match &game {
            Some(meta) => self.game_icon(meta, 36.0),
            None => div()
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .size(px(36.0))
                .rounded(RADIUS_MD)
                .bg(color.opacity(0.14))
                .child(icon_svg(icon, 18.0, color))
                .into_any_element(),
        };
        let group = gpui::SharedString::from(format!("notice-{id}"));
        let small = |name: &'static str, icon, label: &'static str| {
            div()
                .id((name, id as usize))
                .reach(Role::Button, label)
                .tooltip(tip(label))
                .flex()
                .items_center()
                .justify_center()
                .size(px(26.0))
                .rounded(RADIUS_PILL)
                .cursor_pointer()
                .hover(|s| s.bg(theme.glass_hover))
                .child(icon_svg(icon, 13.0, theme.text_muted))
        };
        let hover = theme.glass_hover;
        let text = notice.text.clone();
        div()
            .id(("notice", id as usize))
            .group(group.clone())
            .reach(Role::Button, text.clone())
            .flex()
            .flex_row()
            .items_center()
            .gap(SPACE_3)
            .p(SPACE_2)
            .rounded(RADIUS_MD)
            .cursor_pointer()
            .when(!read, |d| d.bg(theme.glass))
            .hover(move |s| s.bg(hover))
            .on_click(cx.listener(move |this, _, _, cx| this.open_notice(&notice, cx)))
            .child(mark)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(TEXT_BASE)
                            .when(!read, |d| d.font_weight(FontWeight::MEDIUM))
                            .text_color(if read { theme.text_muted } else { theme.text })
                            .child(text),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(5.0))
                            .text_size(TEXT_SM)
                            .text_color(theme.text_muted)
                            .when(game.is_some(), |d| d.child(icon_svg(icon, 12.0, color)))
                            .child(format_relative_time(at)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_shrink_0()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .opacity(0.0)
                            .group_hover(group, |s| s.opacity(1.0))
                            .when(!read, |d| {
                                d.child(
                                    small(
                                        "notice-read",
                                        Icon::Check,
                                        t!("notifications.mark_read"),
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.send(Command::Notices(Act::Read(Some(id))));
                                            cx.notify();
                                        },
                                    )),
                                )
                            })
                            .child(
                                small("notice-remove", Icon::Close, t!("settings.remove"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.send(Command::Notices(Act::Remove(Some(id))));
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .size(px(8.0))
                            .rounded(RADIUS_PILL)
                            .when(!read, |d| d.bg(theme.accent)),
                    ),
            )
            .into_any_element()
    }
}

fn nothing(theme: &ThemeTokens, note: Option<&'static str>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(SPACE_2)
        .py(px(56.0))
        .px(px(28.0))
        .child(icon_svg(Icon::Bell, 34.0, theme.text_muted))
        .child(
            div()
                .text_size(TEXT_BASE)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text)
                .child(t!("notifications.nothing_new")),
        )
        .when_some(note, |d, note| {
            d.child(
                div()
                    .text_center()
                    .text_size(TEXT_SM)
                    .text_color(theme.text_muted)
                    .child(note),
            )
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_badge_counts_only_what_was_not_read() {
        let notice = |id, kind, read| Notice {
            id,
            kind,
            text: String::new(),
            game: None,
            key: None,
            at: 0,
            read,
        };
        let mut bell = Bell::default();
        assert_eq!(bell.unread(), (0, false));
        bell.list = vec![
            notice(1, NoticeKind::Deal, false),
            notice(2, NoticeKind::Problem, true),
        ];
        assert_eq!(bell.unread(), (1, false));
        bell.list.push(notice(3, NoticeKind::SignIn, false));
        assert_eq!(bell.unread(), (2, true));
    }
}
