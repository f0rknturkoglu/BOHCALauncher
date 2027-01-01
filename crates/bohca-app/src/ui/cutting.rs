//! Takes the beginning and the end off a clip, and keeps the rest as a new one.
use super::{
    BohcaApp,
    assets::Icon,
    components::{btn_compact, btn_primary_md, btn_standard, spinner},
    theme::{
        RADIUS_MD, RADIUS_SM, SPACE_1, SPACE_2, SPACE_3, TEXT_BASE, TEXT_MD, TEXT_SM, ThemeTokens,
        rgba_u8,
    },
};
use bohca_clips::Still;
use bohca_core::t;
use gpui::{
    AnyElement, Context, Div, FontWeight, ObjectFit, RenderImage, Role, SharedString, div, img,
    prelude::*, px,
};
use image::{Frame, RgbaImage};
use smallvec::SmallVec;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

/// Pictures in the row below.
const PIECES: u64 = 16;
/// What is left is at least this long, in milliseconds.
const SHORTEST: u64 = 1_000;
const SMALL: u32 = 200;
const LARGE: u32 = 960;

pub(super) struct Cutting {
    path: PathBuf,
    length: u64,
    from: u64,
    to: u64,
    row: Vec<Arc<RenderImage>>,
    first: Option<Arc<RenderImage>>,
    last: Option<Arc<RenderImage>>,
    writing: bool,
    trouble: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Edge {
    First,
    Last,
}

fn texture(still: Still) -> Option<Arc<RenderImage>> {
    let buffer = RgbaImage::from_raw(still.width, still.height, still.bgra)?;
    Some(Arc::new(RenderImage::new(SmallVec::from_buf([
        Frame::new(buffer),
    ]))))
}

/// "1:04.5"
fn clock(ms: u64) -> String {
    let (seconds, tenth) = (ms / 1_000, ms % 1_000 / 100);
    format!("{}:{:02}.{tenth}", seconds / 60, seconds % 60)
}

/// Moves an edge, but never past the other one or out of the clip.
fn moved((from, to): (u64, u64), edge: Edge, at: u64, length: u64) -> (u64, u64) {
    match edge {
        Edge::First => (at.min(to.saturating_sub(SHORTEST)), to),
        Edge::Last => (from, at.clamp((from + SHORTEST).min(length), length)),
    }
}

/// Beside the clip, with the seconds it holds. The gallery still knows the game by this name.
fn name_of(path: &Path, from: u64, to: u64) -> PathBuf {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!(
        "{name} {}-{}.mp4",
        from / 1_000,
        to.div_ceil(1_000)
    ))
}

impl BohcaApp {
    pub(super) fn can_cut(path: &Path) -> bool {
        path.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("mp4"))
    }

    pub(super) fn is_cutting(&self, path: &Path) -> bool {
        self.cutting
            .as_ref()
            .is_some_and(|cutting| cutting.path == path)
    }

    pub(super) fn open_cutting(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.close_cutting(cx);
        self.cutting = Some(Cutting {
            path: path.clone(),
            length: 0,
            from: 0,
            to: 0,
            row: Vec::new(),
            first: None,
            last: None,
            writing: false,
            trouble: None,
        });
        let read = cx.background_executor().spawn({
            let path = path.clone();
            async move {
                let length = bohca_clips::length(&path)?;
                let times: Vec<u64> = (0..PIECES).map(|n| length * n / PIECES).collect();
                anyhow::Ok((length, bohca_clips::stills(&path, &times, SMALL)?))
            }
        });
        cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |app, cx| {
                let Some(cutting) = app.cutting.as_mut().filter(|c| c.path == path) else {
                    return;
                };
                match read {
                    Ok((length, row)) => {
                        cutting.length = length;
                        cutting.to = length;
                        cutting.row = row.into_iter().filter_map(texture).collect();
                        app.look_at_edge(Edge::First, cx);
                        app.look_at_edge(Edge::Last, cx);
                    }
                    Err(error) => {
                        tracing::warn!(error = %format!("{error:#}"), "A clip cannot be cut");
                        cutting.trouble = Some(t!("cutting.not_this_one").into());
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn close_cutting(&mut self, cx: &mut Context<Self>) {
        if let Some(cutting) = self.cutting.take() {
            let all = (cutting.row.into_iter())
                .chain(cutting.first)
                .chain(cutting.last);
            for picture in all {
                self.images.retire(picture);
            }
            cx.notify();
        }
    }

    /// Shows the picture at which the cut begins or ends.
    fn look_at_edge(&mut self, edge: Edge, cx: &mut Context<Self>) {
        let Some(cutting) = &self.cutting else {
            return;
        };
        let at = match edge {
            Edge::First => cutting.from,
            // The very end has no picture any more.
            Edge::Last => cutting.to.saturating_sub(60),
        };
        let edges = (cutting.from, cutting.to);
        let path = cutting.path.clone();
        let read = cx.background_executor().spawn({
            let path = path.clone();
            async move { bohca_clips::stills(&path, &[at], LARGE) }
        });
        cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |app, cx| {
                // It may have been moved on meanwhile.
                let Some(cutting) =
                    (app.cutting.as_mut()).filter(|c| c.path == path && (c.from, c.to) == edges)
                else {
                    return;
                };
                let Some(new) = (read.ok())
                    .and_then(|all| all.into_iter().next())
                    .and_then(texture)
                else {
                    return;
                };
                let place = match edge {
                    Edge::First => &mut cutting.first,
                    Edge::Last => &mut cutting.last,
                };
                if let Some(old) = place.replace(new) {
                    app.images.retire(old);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn move_edge(&mut self, edge: Edge, at: u64, cx: &mut Context<Self>) {
        if let Some(cutting) = self.cutting.as_mut().filter(|c| c.length > 0 && !c.writing) {
            let edges = moved((cutting.from, cutting.to), edge, at, cutting.length);
            if edges != (cutting.from, cutting.to) {
                (cutting.from, cutting.to) = edges;
                cutting.trouble = None;
                self.look_at_edge(edge, cx);
            }
        }
        cx.notify();
    }

    fn write_cut(&mut self, cx: &mut Context<Self>) {
        let Some(cutting) = self.cutting.as_mut().filter(|c| c.length > 0 && !c.writing) else {
            return;
        };
        cutting.writing = true;
        let (path, edges) = (cutting.path.clone(), (cutting.from, cutting.to));
        let written = cx.background_executor().spawn({
            let path = path.clone();
            async move { bohca_clips::cut(&path, edges, &name_of(&path, edges.0, edges.1)) }
        });
        cx.spawn(async move |this, cx| {
            let written = written.await;
            let _ = this.update(cx, |app, cx| match written {
                Ok(begins) => {
                    if app.is_cutting(&path) {
                        app.close_cutting(cx);
                    }
                    app.captures_changed();
                    let told: String = match edges.0.saturating_sub(begins) / 1000 {
                        0 | 1 => t!("cutting.saved").into(),
                        seconds => t!("cutting.saved_earlier", seconds = seconds),
                    };
                    app.show_toast(told, None, cx);
                }
                Err(error) => {
                    if let Some(cutting) = app.cutting.as_mut().filter(|c| c.path == path) {
                        cutting.writing = false;
                        cutting.trouble = Some(format!("{error:#}"));
                    }
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn render_cutting(
        &self,
        theme: &ThemeTokens,
        height: f32,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let cutting = self.cutting.as_ref()?;
        let light = rgba_u8(244, 245, 248, 255);
        let dim = rgba_u8(190, 196, 208, 255);
        let trouble = cutting.trouble.clone().map(|text| {
            div()
                .text_size(TEXT_BASE)
                .text_color(theme.error_text)
                .child(text)
        });
        if cutting.length == 0 {
            return Some(
                div()
                    .h(px(height))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(SPACE_3)
                    .map(|d| match trouble {
                        Some(trouble) => d.child(trouble),
                        None => d.child(spinner("cutting-reads", 28.0, dim)),
                    }),
            );
        }
        let side = |edge: Edge, cx: &mut Context<Self>| {
            let (label, at, picture, key) = match edge {
                Edge::First => (
                    t!("cutting.begins", at = clock(cutting.from)),
                    cutting.from,
                    &cutting.first,
                    "first",
                ),
                Edge::Last => (
                    t!("cutting.ends", at = clock(cutting.to)),
                    cutting.to,
                    &cutting.last,
                    "last",
                ),
            };
            let picture: AnyElement = match picture {
                Some(picture) => img(picture.clone())
                    .size_full()
                    .object_fit(ObjectFit::Contain)
                    .into_any_element(),
                None => spinner(SharedString::from(format!("cutting-{key}")), 22.0, dim)
                    .into_any_element(),
            };
            let mut steps = div().flex().flex_row().flex_wrap().gap(SPACE_1);
            for by in [-5_000_i64, -1_000, -100, 100, 1_000, 5_000] {
                let label = match by.abs() {
                    100 => format!("{}0.1", if by < 0 { "−" } else { "+" }),
                    _ => format!("{}{}", if by < 0 { "−" } else { "+" }, by.abs() / 1_000),
                };
                steps = steps.child(
                    btn_compact(
                        SharedString::from(format!("cutting-{key}{by}")),
                        theme,
                        t!("cutting.step", by = label),
                        None,
                        false,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.move_edge(edge, at.saturating_add_signed(by), cx);
                    })),
                );
            }
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(SPACE_2)
                .child(
                    div()
                        .text_size(TEXT_MD)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(light)
                        .child(label),
                )
                .child(
                    div()
                        .h(px((height - 250.0).max(120.0)))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(RADIUS_MD)
                        .overflow_hidden()
                        .bg(rgba_u8(0, 0, 0, 120))
                        .child(picture),
                )
                .child(steps)
        };
        let first = side(Edge::First, cx);
        let last = side(Edge::Last, cx);

        let mut row = div().flex().flex_row().gap(px(2.0)).w_full().h(px(62.0));
        let count = cutting.row.len().max(1) as u64;
        for (n, picture) in cutting.row.iter().enumerate() {
            let (begins, ends) = (
                cutting.length * n as u64 / count,
                cutting.length * (n as u64 + 1) / count,
            );
            let stays = ends > cutting.from && begins < cutting.to;
            // A click moves the edge that is nearer.
            let middle = (begins + ends) / 2;
            let edge = if middle.abs_diff(cutting.from) <= middle.abs_diff(cutting.to) {
                Edge::First
            } else {
                Edge::Last
            };
            let at = if edge == Edge::First { begins } else { ends };
            row = row.child(
                div()
                    .id(("cutting-piece", n))
                    .role(Role::Button)
                    .aria_label(clock(begins))
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .cursor_pointer()
                    .rounded(RADIUS_SM)
                    .overflow_hidden()
                    .border_2()
                    .border_color(if stays {
                        theme.accent
                    } else {
                        rgba_u8(255, 255, 255, 20)
                    })
                    .when(!stays, |d| d.opacity(0.3))
                    .child(
                        img(picture.clone())
                            .size_full()
                            .object_fit(ObjectFit::Cover),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.move_edge(edge, at, cx))),
            );
        }
        let is_whole = cutting.from == 0 && cutting.to == cutting.length;
        let left = clock(cutting.to - cutting.from);
        Some(
            div()
                .flex()
                .flex_col()
                .gap(SPACE_3)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(SPACE_3)
                        .child(first)
                        .child(last),
                )
                .child(row)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(SPACE_2)
                        .child(
                            btn_primary_md(
                                "cutting-save",
                                theme,
                                if cutting.writing {
                                    t!("cutting.saving").to_owned()
                                } else {
                                    t!("cutting.save", length = left)
                                },
                                Some(Icon::Save),
                            )
                            .when(is_whole || cutting.writing, |d| d.opacity(0.5))
                            .when(!is_whole && !cutting.writing, |d| {
                                d.on_click(cx.listener(|this, _, _, cx| this.write_cut(cx)))
                            }),
                        )
                        .child(
                            btn_standard("cutting-stop", theme, t!("common.cancel"), None, false)
                                .on_click(cx.listener(|this, _, _, cx| this.close_cutting(cx))),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(200.0))
                                .text_size(TEXT_SM)
                                .text_color(dim)
                                .child(t!("cutting.note")),
                        ),
                )
                .children(trouble),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edge_stays_within_the_clip_and_before_the_other() {
        let first = |at| moved((2_000, 8_000), Edge::First, at, 10_000);
        assert_eq!(first(0), (0, 8_000));
        assert_eq!(first(9_500), (7_000, 8_000));
        let last = |at| moved((2_000, 8_000), Edge::Last, at, 10_000);
        assert_eq!(last(99_000), (2_000, 10_000));
        assert_eq!(last(100), (2_000, 3_000));
        // A clip that is shorter than the shortest one.
        assert_eq!(moved((0, 500), Edge::Last, 100, 500), (0, 500));
        assert_eq!(moved((0, 500), Edge::First, 100, 500), (0, 500));
        assert_eq!(clock(64_560), "1:04.5");
    }

    #[test]
    fn a_cut_still_belongs_to_its_game() {
        let clip = Path::new("C:/clips/Portal 2 2026-01-02 03-04-05.mp4");
        let new = name_of(clip, 4_200, 12_100);
        assert_eq!(
            new,
            Path::new("C:/clips/Portal 2 2026-01-02 03-04-05 4-13.mp4")
        );
        let game = bohca_core::Game {
            id: "portal".into(),
            title: "Portal 2".into(),
            ..Default::default()
        };
        let owners = bohca_core::captures::Owners::new(&[game], &[]);
        let name = new.file_stem().unwrap_or_default().to_string_lossy();
        assert_eq!(
            owners.of_file(&name),
            Some((Some("portal".into()), "Portal 2".into()))
        );
    }
}
