//! The dialog with the picture of a year.
use super::{
    BohcaApp,
    assets::Icon,
    components::{
        btn_icon, btn_primary, btn_standard, modal_backdrop, segment, segmented, spinner,
        surface_elevated,
    },
    reach::Reach,
    theme::{
        RADIUS_MD, SPACE_2, SPACE_3, SPACE_4, SPACE_5, TEXT_LG, TEXT_MD, TEXT_SM, ThemeTokens,
    },
};
use crate::worker::{Command, DecodedImage, review};
use bohca_core::t;
use gpui::{
    AnyElement, ClipboardItem, Context, Div, FontWeight, Image, ImageFormat, MouseButton,
    RenderImage, Stateful, div, img, prelude::*, px,
};
use image::{Frame, RgbaImage};
use smallvec::SmallVec;
use std::sync::Arc;

/// Height of everything in the dialog besides the picture.
const AROUND: f32 = 250.0;
const MOST_YEARS: usize = 5;

#[derive(Default)]
pub(super) struct ReviewDialog {
    year: Option<i32>,
    years: Vec<i32>,
    picture: Option<(Arc<RenderImage>, Arc<Vec<u8>>)>,
    pub(super) story: Vec<review::Slide>,
    drawing: bool,
    copied: bool,
}

fn texture(decoded: DecodedImage) -> Option<Arc<RenderImage>> {
    let buffer = RgbaImage::from_raw(decoded.width, decoded.height, decoded.bgra)?;
    let frames = SmallVec::from_buf([Frame::new(buffer)]);
    Some(Arc::new(RenderImage::new(frames)))
}

impl BohcaApp {
    pub(super) fn open_review(&mut self, year: Option<i32>, cx: &mut Context<Self>) {
        let dialog = self.review.get_or_insert_default();
        dialog.drawing = true;
        dialog.copied = false;
        dialog.year = year.or(dialog.year);
        self.send(Command::Review(year));
        cx.notify();
    }

    pub(super) fn close_review(&mut self, cx: &mut Context<Self>) {
        if let Some((picture, _)) = self.review.take().and_then(|dialog| dialog.picture) {
            self.images.retire(picture);
        }
        self.focus_next = Some(self.focus_handle.clone());
        cx.notify();
    }

    pub(super) fn on_review(&mut self, picture: Option<review::Picture>) {
        // It may have been closed while the picture was drawn.
        let Some(dialog) = &mut self.review else {
            return;
        };
        dialog.drawing = false;
        let old = dialog.picture.take();
        if let Some(picture) = picture {
            dialog.year = Some(picture.year);
            dialog.years = picture.years;
            dialog.story = picture.story;
            dialog.picture =
                (picture.drawn).and_then(|drawn| Some((texture(drawn.preview)?, drawn.png)));
        }
        if let Some((old, _)) = old {
            self.images.retire(old);
        }
    }

    pub(super) fn render_review(
        &self,
        theme: &ThemeTokens,
        viewport_h: f32,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        // Its story hides it, or the ring of the keyboard would shine through.
        let dialog = (self.review.as_ref()).filter(|_| self.story.is_none())?;
        let head = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(SPACE_3)
            .child(
                div()
                    .text_size(TEXT_LG)
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme.text)
                    .child(t!("review.your_year")),
            )
            .child(
                btn_icon("review-close", theme, Icon::Close, 32.0, false)
                    .named(t!("common.close"))
                    .on_click(cx.listener(|this, _, _, cx| this.close_review(cx))),
            );

        let mut years = segmented(theme);
        for &year in dialog.years.iter().take(MOST_YEARS) {
            years = years.child(
                segment(
                    ("review-year", year as usize),
                    theme,
                    year.to_string(),
                    None,
                    dialog.year == Some(year),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.open_review(Some(year), cx))),
            );
        }

        let height = (viewport_h - AROUND).clamp(240.0, 860.0);
        let frame = div()
            .flex()
            .items_center()
            .justify_center()
            .h(px(height))
            .w(px((height * 0.8).round()))
            .rounded(RADIUS_MD)
            .overflow_hidden()
            .bg(theme.glass);
        let picture: AnyElement = match &dialog.picture {
            Some((picture, _)) => frame
                .when(dialog.drawing, |d| d.opacity(0.5))
                .child(img(picture.clone()).size_full().rounded(RADIUS_MD))
                .into_any_element(),
            None if dialog.drawing => frame
                .child(spinner("review-drawing", 26.0, theme.text_muted))
                .into_any_element(),
            None => frame
                .p(SPACE_5)
                .text_center()
                .text_size(TEXT_MD)
                .text_color(theme.text_muted)
                .child(t!("review.nothing_played"))
                .into_any_element(),
        };

        let actions = dialog.picture.as_ref().map(|(_, png)| {
            let year = dialog.year.unwrap_or_default();
            let (save, copy) = (png.clone(), png.clone());
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .justify_center()
                .gap(SPACE_2)
                .when(!dialog.story.is_empty(), |d| {
                    d.child(
                        btn_primary("review-story", theme, t!("story.watch"), Some(Icon::Play))
                            .on_click(cx.listener(|this, _, _, cx| this.open_year_story(cx))),
                    )
                })
                .child(
                    btn_standard(
                        "review-save",
                        theme,
                        t!("review.save_picture"),
                        Some(Icon::Download),
                        false,
                    )
                    .on_click(cx.listener(move |this, _, _, _| {
                        this.send(Command::SaveReview {
                            year,
                            png: save.clone(),
                        });
                    })),
                )
                .child(
                    btn_standard(
                        "review-copy",
                        theme,
                        if dialog.copied {
                            t!("review.copied")
                        } else {
                            t!("review.copy")
                        },
                        Some(if dialog.copied {
                            Icon::Check
                        } else {
                            Icon::Picture
                        }),
                        false,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let picture = Image::from_bytes(ImageFormat::Png, copy.to_vec());
                        cx.write_to_clipboard(ClipboardItem::new_image(&picture));
                        if let Some(dialog) = &mut this.review {
                            dialog.copied = true;
                        }
                        cx.notify();
                    })),
                )
        });

        let card = surface_elevated(theme)
            .p(SPACE_5)
            .gap(SPACE_4)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(head)
            .when(dialog.years.len() > 1, |d| {
                d.child(div().flex().justify_center().child(years))
            })
            .child(div().flex().justify_center().child(picture))
            .children(actions)
            .child(
                div()
                    .text_center()
                    .text_size(TEXT_SM)
                    .text_color(theme.text_muted)
                    .child(t!("review.stays_on_this_pc")),
            );
        Some(
            modal_backdrop("review-modal")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| this.close_review(cx)),
                )
                .child(card),
        )
    }
}
