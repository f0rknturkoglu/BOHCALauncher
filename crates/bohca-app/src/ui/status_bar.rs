use crate::{
    ui::{
        BohcaApp,
        assets::Icon,
        components::{btn_compact, icon_svg, pill, surface_elevated},
        state::Surface,
        theme::{RADIUS_PILL, SPACE_2, SPACE_3, SPACE_4, STATUS_BAR_HEIGHT, TEXT_SM, ThemeTokens},
    },
    worker::Command,
};
use gpui::{Context, FontWeight, MouseButton, div, prelude::*, px};

impl BohcaApp {
    pub(super) fn render_status_bar(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let total = self.data.games.len();
        let installed = self.summary.installed_count;
        let active_jobs = self.summary.active_jobs;
        let failed_jobs = self.summary.failed_jobs;
        let source_busy = self.summary.source_busy;
        let connection_alerts = self.summary.connection_alerts;
        let busy =
            source_busy || self.metadata_busy || !self.account_busy.is_empty() || active_jobs > 0;

        let left_area = if busy {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(SPACE_2)
                .min_w_0()
                .flex_1()
                .child(icon_svg(Icon::Refresh, 14.0, theme.accent_text))
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(TEXT_SM)
                        .text_color(theme.text)
                        .child(self.status.clone()),
                )
                .child(
                    btn_compact("status-cancel", theme, "Cancel", None, false).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.send(Command::Cancel);
                            cx.notify();
                        }),
                    ),
                )
        } else {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(SPACE_2)
                .text_size(TEXT_SM)
                .text_color(theme.text_muted)
                .child(format!("{total} games · {installed} installed"))
        };

        let bell_badge = if failed_jobs > 0 || connection_alerts > 0 {
            Some((
                (failed_jobs + connection_alerts).to_string(),
                theme.bell_error_bg,
            ))
        } else if active_jobs > 0 {
            Some((active_jobs.to_string(), theme.bell_active_bg))
        } else {
            None
        };

        let bell_btn = div()
            .id("status-bell")
            .flex()
            .flex_row()
            .items_center()
            .gap(px(5.0))
            .h(px(24.0))
            .px(SPACE_2)
            .rounded(px(6.0))
            .bg(if self.notifications_open {
                theme.selection_bg
            } else {
                theme.widget_weak_bg
            })
            .border_1()
            .border_color(if self.notifications_open {
                theme.accent
            } else {
                theme.border_subtle
            })
            .cursor_pointer()
            .hover({
                let hover = theme.widget_hover_weak_bg;
                let border = theme.border_hover;
                move |s| s.bg(hover).border_color(border)
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.notifications_open = !this.notifications_open;
                if this.notifications_open {
                    this.job_filter = if failed_jobs > 0 { "failed" } else { "all" }.into();
                }
                cx.notify();
            }))
            .child(icon_svg(
                Icon::Bell,
                14.0,
                if self.notifications_open {
                    theme.accent_text
                } else {
                    theme.text_muted
                },
            ))
            .when_some(bell_badge, |d, (count, badge_bg)| {
                d.child(
                    div()
                        .px(px(6.0))
                        .py(px(1.0))
                        .rounded(RADIUS_PILL)
                        .bg(badge_bg)
                        .text_size(px(10.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(gpui::rgb(0xffffff))
                        .child(count),
                )
            });

        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .flex_shrink_0()
            .gap(SPACE_2)
            .w_full()
            .h(px(STATUS_BAR_HEIGHT))
            .px(SPACE_4)
            .bg(theme.sidebar_bg)
            .border_t_1()
            .border_color(theme.border_subtle)
            .child(left_area)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_2)
                    .flex_shrink_0()
                    .when(self.settings.offline, |d| {
                        d.child(pill("Offline mode", theme.text_muted, theme.extreme_bg))
                    })
                    .when(self.settings.jobs_paused, |d| {
                        d.child(pill("Downloads paused", theme.text_muted, theme.extreme_bg))
                    })
                    .child(bell_btn)
                    .child(
                        btn_compact(
                            "status-connections",
                            theme,
                            "Connections",
                            Some(Icon::Connections),
                            self.surface == Surface::Sources,
                        )
                        .h(px(24.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.surface = Surface::Sources;
                            cx.notify();
                        })),
                    ),
            )
    }

    pub(super) fn render_error_toast(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Stateful<gpui::Div>> {
        let err = self.error.as_ref()?;
        Some(
            surface_elevated(theme)
                .id("floating-error-toast")
                .absolute()
                .left(SPACE_4)
                .bottom(px(STATUS_BAR_HEIGHT + 10.0))
                .max_w(px(520.0))
                .flex_row()
                .items_center()
                .gap(SPACE_3)
                .p(SPACE_3)
                .border_color(theme.error_text.opacity(0.45))
                .bg(theme.elevated_bg)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .size(px(8.0))
                        .rounded(px(4.0))
                        .bg(theme.error_text)
                        .flex_shrink_0(),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(TEXT_SM)
                        .text_color(theme.error_text)
                        .child(err.clone()),
                )
                .child(
                    btn_compact("dismiss-error", theme, "Dismiss", None, false).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.error = None;
                            cx.notify();
                        }),
                    ),
                ),
        )
    }
}
