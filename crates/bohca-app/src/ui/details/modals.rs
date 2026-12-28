use crate::ui::{
    BohcaApp,
    assets::Icon,
    components::{
        btn_compact, btn_primary_md, btn_standard, modal_backdrop, provider_mark, surface_elevated,
    },
    state::{format_relative_time, record_status},
    theme::{
        RADIUS_MD, RADIUS_SURFACE, SPACE_2, SPACE_3, SPACE_4, TEXT_BASE, TEXT_LG, ThemeTokens,
        rgba_u8,
    },
};
use bohca_core::t;
use gpui::{Context, FontWeight, MouseButton, ObjectFit, Window, div, img, prelude::*, px};

impl BohcaApp {
    pub(in crate::ui) fn render_screenshot_lightbox(
        &mut self,
        theme: &ThemeTokens,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        let ss_idx = self.detail_lightbox_index?;
        let game_id = self.selected.as_ref()?;
        let media = self.game_media.get(game_id)?;
        let total = media.screenshots.len();
        if total == 0 {
            return None;
        }
        let clamped = ss_idx.min(total - 1);
        let shot = media.screenshots[clamped].clone();
        // High-resolution 1920×1080 preview for lightbox, falling back smoothly while loading.
        let full_img = self
            .remote_media_image("stage-ss-hi", &shot.full_url, 1920, 1080)
            .or_else(|| self.remote_media_image("stage-ss", &shot.full_url, 1280, 720))
            .or_else(|| self.remote_media_image("thumb", &shot.thumbnail_url, 320, 180));

        let viewport = window.viewport_size();
        let vw: f32 = viewport.width.into();
        let vh: f32 = viewport.height.into();
        let modal_w = (vw * 0.90).clamp(480.0, 1480.0);
        let image_h = (vh * 0.78).clamp(300.0, 960.0);

        let prev_idx = clamped.checked_sub(1);
        let next_idx = (clamped + 1 < total).then_some(clamped + 1);
        let ext_url = shot.full_url.clone();

        Some(
            modal_backdrop("screenshot-lightbox-backdrop")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.detail_lightbox_index = None;
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .w(px(modal_w))
                        .max_w_full()
                        .flex()
                        .flex_col()
                        .gap(SPACE_3)
                        .p(SPACE_4)
                        .rounded(RADIUS_SURFACE)
                        .bg(theme.elevated_bg)
                        .border_1()
                        .border_color(theme.border_hover)
                        .shadow_xl()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .flex_wrap()
                                .gap(SPACE_2)
                                .child(
                                    div()
                                        .text_size(TEXT_LG)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.text)
                                        .child(t!(
                                            "modals.screenshot_of",
                                            index = clamped + 1,
                                            total = total
                                        )),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(SPACE_2)
                                        .child(
                                            btn_compact(
                                                "lb-open-orig",
                                                theme,
                                                t!("modals.open_full_image"),
                                                Some(Icon::External),
                                                false,
                                            )
                                            .on_click(
                                                cx.listener(move |_, _, _, cx| {
                                                    cx.open_url(&ext_url);
                                                }),
                                            ),
                                        )
                                        .child(
                                            btn_compact(
                                                "lb-prev",
                                                theme,
                                                t!("modals.prev"),
                                                Some(Icon::Back),
                                                false,
                                            )
                                            .when(prev_idx.is_none(), |b| b.opacity(0.4))
                                            .when_some(prev_idx, |b, i| {
                                                b.on_click(cx.listener(move |this, _, _, cx| {
                                                    this.detail_lightbox_index = Some(i);
                                                    cx.notify();
                                                }))
                                            }),
                                        )
                                        .child(
                                            btn_compact(
                                                "lb-next",
                                                theme,
                                                t!("modals.next"),
                                                Some(Icon::Forward),
                                                false,
                                            )
                                            .when(next_idx.is_none(), |b| b.opacity(0.4))
                                            .when_some(next_idx, |b, i| {
                                                b.on_click(cx.listener(move |this, _, _, cx| {
                                                    this.detail_lightbox_index = Some(i);
                                                    cx.notify();
                                                }))
                                            }),
                                        )
                                        .child(
                                            btn_primary_md(
                                                "lb-close",
                                                theme,
                                                t!("common.close"),
                                                None,
                                            )
                                            .on_click(
                                                cx.listener(|this, _, _, cx| {
                                                    this.detail_lightbox_index = None;
                                                    cx.notify();
                                                }),
                                            ),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(px(image_h))
                                .rounded(RADIUS_MD)
                                .overflow_hidden()
                                .bg(rgba_u8(8, 10, 14, 255))
                                .child(if let Some(render_img) = full_img {
                                    img(render_img)
                                        .size_full()
                                        .object_fit(ObjectFit::Contain)
                                        .into_any_element()
                                } else {
                                    div()
                                        .size_full()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(TEXT_BASE)
                                        .text_color(theme.cinema_muted)
                                        .child(t!("modals.loading_high_resolution_screenshot"))
                                        .into_any_element()
                                }),
                        ),
                ),
        )
    }

    pub(in crate::ui) fn render_copy_info_modal(
        &self,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        let record_id = self.copy_info.as_ref()?;
        let record = self
            .data
            .games
            .iter()
            .flat_map(|g| &g.records)
            .find(|r| &r.id == record_id)?;

        let mut body = div()
            .id("copy-info-scroll")
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .max_h(px(360.0))
            .overflow_y_scroll()
            .child(
                div()
                    .text_size(px(13.5))
                    .text_color(theme.text)
                    .child(record_status(record)),
            )
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(theme.text_muted)
                    .child(t!("modals.source_id", source_id = record.source_id)),
            );

        for (key, value) in &record.identities {
            body = body.child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme.text_muted)
                    .child(format!("{key}: {value}")),
            );
        }
        for obs in &record.observations {
            body = body.child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme.text_muted)
                    .child(format!(
                        "{} · {} · {}",
                        obs.kind,
                        obs.label(),
                        format_relative_time(obs.last_observed)
                    )),
            );
        }
        for path in &record.installations {
            body = body.child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme.text)
                    .child(path.display().to_string()),
            );
        }
        if let Some(secs) = record.imported_playtime_seconds {
            body = body.child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme.text_muted)
                    .child(t!(
                        "modals.store_reported_h_min",
                        hours = secs / 3600,
                        minutes = (secs % 3600) / 60
                    )),
            );
        }

        Some(
            modal_backdrop("copy-info-backdrop")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.copy_info = None;
                        cx.notify();
                    }),
                )
                .child(
                    surface_elevated(theme)
                        .w(px(440.0))
                        .max_w_full()
                        .gap(SPACE_3)
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(SPACE_2)
                                .child(provider_mark(record.source, 26.0, theme.text_muted))
                                .child(
                                    div()
                                        .text_size(px(17.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(theme.text)
                                        .child(t!(
                                            "modals.copy_information",
                                            source = record.source.name()
                                        )),
                                ),
                        )
                        .child(body)
                        .child(
                            div().flex().justify_end().child(
                                btn_standard(
                                    "copy-info-close",
                                    theme,
                                    t!("common.close"),
                                    None,
                                    false,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.copy_info = None;
                                        cx.notify();
                                    },
                                )),
                            ),
                        ),
                ),
        )
    }
}
