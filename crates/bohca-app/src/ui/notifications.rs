use crate::{
    ui::{
        BohcaApp,
        assets::Icon,
        components::{
            accordion_header, btn_compact, btn_primary_md, btn_standard, surface_elevated,
        },
        state::Surface,
        theme::{
            RADIUS_MD, SPACE_1, SPACE_2, SPACE_3, SPACE_4, STATUS_BAR_HEIGHT, TEXT_BASE, TEXT_MD,
            TEXT_SM, ThemeTokens,
        },
    },
    worker::Command,
};
use gpui::{Context, FontWeight, MouseButton, div, prelude::*, px};

impl BohcaApp {
    pub(super) fn render_notifications_popover(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Stateful<gpui::Div>> {
        if !self.notifications_open {
            return None;
        }

        let filtered_ids: Vec<String> = self
            .filtered
            .iter()
            .filter_map(|&i| self.data.games.get(i).map(|g| g.id.clone()))
            .collect();
        let can_fill = self.loaded && !self.settings.offline && !filtered_ids.is_empty();

        let mut inner = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w_full()
            .gap(SPACE_3);

        // 1. Live activity summary
        let mut activity = div()
            .flex()
            .flex_col()
            .gap(SPACE_1)
            .p(SPACE_3)
            .rounded(RADIUS_MD)
            .bg(theme.faint_bg)
            .border_1()
            .border_color(theme.border_subtle)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(SPACE_2)
                    .child(
                        div()
                            .text_size(TEXT_BASE)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child("Activity"),
                    )
                    .when(self.error.is_some(), |d| {
                        d.child(
                            btn_compact("notif-dismiss-err", theme, "Dismiss error", None, false)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.error = None;
                                    cx.notify();
                                })),
                        )
                    }),
            )
            .child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(theme.text_muted)
                    .child(self.status.clone()),
            );
        if let Some(error) = &self.error {
            activity = activity.child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(theme.error_text)
                    .child(error.clone()),
            );
        }
        inner = inner.child(activity);

        // 2. Quick metadata & management actions
        let fill_ids = filtered_ids.clone();
        inner = inner.child(
            div()
                .flex()
                .flex_col()
                .gap(SPACE_2)
                .p(SPACE_3)
                .rounded(RADIUS_MD)
                .bg(theme.faint_bg)
                .border_1()
                .border_color(theme.border_subtle)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(SPACE_2)
                        .child(
                            div()
                                .text_size(TEXT_BASE)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                .child("Library care"),
                        )
                        .child(div().text_size(TEXT_SM).text_color(theme.text_muted).child(
                            format!(
                                "{} missing art · {} missing info",
                                self.missing_artwork_count, self.need_information_count
                            ),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap(SPACE_2)
                        .child(
                            btn_primary_md(
                                "notif-fill-missing",
                                theme,
                                format!("Fill missing ({})", filtered_ids.len()),
                                Some(Icon::Download),
                            )
                            .when(!can_fill, |b| b.opacity(0.45))
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    if this.loaded && !this.settings.offline && !fill_ids.is_empty()
                                    {
                                        this.fill_missing(fill_ids.clone(), true);
                                        cx.notify();
                                    }
                                },
                            )),
                        )
                        .child(
                            btn_standard("notif-auto-meta", theme, "Exact match", None, false)
                                .when(self.settings.offline || self.metadata_busy, |b| {
                                    b.opacity(0.45)
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if !this.settings.offline && !this.metadata_busy {
                                        this.send(Command::AutoMetadata);
                                        cx.notify();
                                    }
                                })),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap(SPACE_2)
                        .child(
                            btn_compact("notif-open-keys", theme, "Keys & metadata", None, false)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.surface = Surface::Settings;
                                    this.settings_section = 2;
                                    this.notifications_open = false;
                                    cx.notify();
                                })),
                        )
                        .child(
                            btn_compact(
                                "notif-open-jobs",
                                theme,
                                "All background jobs",
                                None,
                                false,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.surface = Surface::Settings;
                                this.settings_section = 4;
                                this.notifications_open = false;
                                cx.notify();
                            })),
                        ),
                ),
        );

        // 3. Collapsible connection alerts
        inner = inner.child(
            div()
                .flex()
                .flex_col()
                .gap(SPACE_2)
                .child(
                    accordion_header(
                        "notif-conn-acc",
                        theme,
                        "Connection alerts",
                        self.notifications_conn_open,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.notifications_conn_open = !this.notifications_conn_open;
                        cx.notify();
                    })),
                )
                .when(self.notifications_conn_open, |d| {
                    d.child(self.render_connection_overview(theme, false, "notif-conn", cx))
                }),
        );

        // 4. Compact recent background jobs
        inner = inner
            .child(div().h(px(1.0)).w_full().bg(theme.border_subtle))
            .child(self.render_jobs_browser(theme, true, cx));

        let body = div()
            .id("notifications-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(SPACE_3)
            .child(inner);

        let popover = surface_elevated(theme)
            .id("notif-popover")
            .absolute()
            .right(SPACE_4)
            .bottom(px(STATUS_BAR_HEIGHT + 8.0))
            .w(px(410.0))
            .max_h(px(540.0))
            .p(px(0.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .px(SPACE_4)
                    .py(SPACE_3)
                    .border_b_1()
                    .border_color(theme.border_subtle)
                    .child(
                        div()
                            .text_size(TEXT_MD)
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.text)
                            .child("Notifications & Activity"),
                    )
                    .child(
                        btn_compact("notif-close", theme, "Close", None, false).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.notifications_open = false;
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .child(body);

        Some(
            div()
                .id("notif-backdrop")
                .absolute()
                .inset_0()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.notifications_open = false;
                        cx.notify();
                    }),
                )
                .child(popover),
        )
    }
}
