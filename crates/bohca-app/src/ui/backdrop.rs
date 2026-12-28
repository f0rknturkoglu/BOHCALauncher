//! Soft, blurred artwork behind the library and the game page.
//!
//! The artwork is reduced to a few hundred blurred pixels once; the GPU's own smoothing
//! turns those into a full-window glow, so nothing is blurred while drawing.

use crate::ui::{
    BohcaApp,
    state::{CardMeta, Surface},
    theme::ThemeTokens,
};
use bohca_core::Preset;
use gpui::{Div, ObjectFit, RenderImage, div, img, prelude::*, relative};
use image::{Frame, RgbaImage};
use smallvec::SmallVec;
use std::{path::PathBuf, sync::Arc};

const WIDTH: usize = 48;
const HEIGHT: usize = 27;
/// Source pixels read per result pixel and axis; plenty for a blur.
const SAMPLES: usize = 6;
const BLUR_PASSES: usize = 3;

pub(super) struct Backdrop {
    source: PathBuf,
    dark: bool,
    pub(super) image: Arc<RenderImage>,
}

impl BohcaApp {
    /// Artwork that lights the current page.
    fn backdrop_source(&self) -> Option<PathBuf> {
        let artwork = |meta: &CardMeta| meta.hero.clone().or_else(|| meta.thumbnail.clone());
        let of_game = |id: &String| {
            self.card_meta
                .iter()
                .find(|m| &m.id == id)
                .and_then(artwork)
        };
        match self.surface {
            Surface::GameDetails => self.selected.as_ref().and_then(of_game),
            // A game without artwork leaves the light of the last played one on.
            Surface::Library => self
                .quick_view
                .as_ref()
                .and_then(of_game)
                .or_else(|| {
                    let recent = self
                        .home
                        .shelves
                        .iter()
                        .find(|s| s.preset == Preset::Recent)?;
                    recent
                        .games
                        .iter()
                        .find_map(|&i| self.card_meta.get(i).and_then(artwork))
                })
                .or_else(|| self.home.spotlight.as_ref().and_then(of_game)),
            _ => None,
        }
    }

    /// Full-size layer with the blurred artwork, or nothing without artwork or ambience.
    pub(super) fn render_backdrop(&mut self, theme: &ThemeTokens) -> Option<Div> {
        let intensity = self.settings.game_ambience.intensity().clamp(0.0, 1.0);
        if intensity <= 0.01 || theme.contrast {
            return None;
        }
        let source = self.backdrop_source()?;
        if self
            .backdrop
            .as_ref()
            .is_none_or(|b| b.source != source || b.dark != theme.dark)
            && let Some(artwork) =
                self.images
                    .get_or_request(Some(&source), &self.worker.thumbnails, 1)
            && let Some(soft) = soften(&artwork, theme.dark)
            && let Some(old) = self.backdrop.replace(Backdrop {
                source,
                dark: theme.dark,
                image: Arc::new(soft),
            })
        {
            self.images.retire(old.image);
        }
        // Until the new artwork is ready, the previous glow stays instead of flashing.
        let image = self.backdrop.as_ref()?.image.clone();
        let strength = if theme.dark { 0.62 } else { 0.34 };
        Some(
            div().absolute().inset_0().overflow_hidden().child(
                // Reaches past the window, where smoothing would fade the outermost pixels.
                img(image)
                    .absolute()
                    .top(relative(-0.06))
                    .left(relative(-0.06))
                    .w(relative(1.12))
                    .h(relative(1.12))
                    .object_fit(ObjectFit::Cover)
                    .opacity(strength * (0.5 + 0.5 * intensity)),
            ),
        )
    }
}

fn soften(artwork: &RenderImage, dark: bool) -> Option<RenderImage> {
    let size = artwork.size(0);
    let (w, h) = (
        usize::try_from(i32::from(size.width)).ok()?,
        usize::try_from(i32::from(size.height)).ok()?,
    );
    let mut pixels = blurred_thumbnail(artwork.as_bytes(0)?, w, h)?;
    for pixel in pixels.as_chunks_mut::<4>().0 {
        tone(pixel, dark);
    }
    let buffer = RgbaImage::from_raw(WIDTH as u32, HEIGHT as u32, pixels)?;
    Some(RenderImage::new(SmallVec::from_buf([Frame::new(buffer)])))
}

/// Livelier colour at a brightness that text stays readable on: deep on dark, pale on light.
fn tone(pixel: &mut [u8], dark: bool) {
    let mean = pixel[..3].iter().map(|&c| f32::from(c)).sum::<f32>() / 3.0;
    let target = if dark {
        mean.min(70.0)
    } else {
        mean.max(200.0)
    };
    for channel in &mut pixel[..3] {
        let vivid = (f32::from(*channel) - mean) * if dark { 1.35 } else { 0.4 };
        let scale = if dark && mean > target {
            target / mean
        } else {
            1.0
        };
        *channel = (target + vivid * scale).round().clamp(0.0, 255.0) as u8;
    }
}

/// Shrinks four-channel pixels to `WIDTH` x `HEIGHT` and smooths them; opaque.
fn blurred_thumbnail(pixels: &[u8], w: usize, h: usize) -> Option<Vec<u8>> {
    if w == 0 || h == 0 || pixels.len() < w.checked_mul(h)?.checked_mul(4)? {
        return None;
    }
    let mut cells = vec![[0.0_f32; 3]; WIDTH * HEIGHT];
    for (index, cell) in cells.iter_mut().enumerate() {
        let (cx, cy) = (index % WIDTH, index / WIDTH);
        for sample in 0..SAMPLES * SAMPLES {
            let x = (cx * SAMPLES + sample % SAMPLES) * w / (WIDTH * SAMPLES);
            let y = (cy * SAMPLES + sample / SAMPLES) * h / (HEIGHT * SAMPLES);
            let at = (y * w + x) * 4;
            for channel in 0..3 {
                cell[channel] += f32::from(pixels[at + channel]) / (SAMPLES * SAMPLES) as f32;
            }
        }
    }
    for _ in 0..BLUR_PASSES {
        cells = box_blur(&cells, |x, y, d| {
            (x.saturating_add_signed(d).min(WIDTH - 1), y)
        });
        cells = box_blur(&cells, |x, y, d| {
            (x, y.saturating_add_signed(d).min(HEIGHT - 1))
        });
    }
    Some(
        cells
            .iter()
            .flat_map(|c| [c[0] as u8, c[1] as u8, c[2] as u8, 255])
            .collect(),
    )
}

fn box_blur(
    cells: &[[f32; 3]],
    neighbour: impl Fn(usize, usize, isize) -> (usize, usize),
) -> Vec<[f32; 3]> {
    const RADIUS: isize = 3;
    (0..cells.len())
        .map(|index| {
            let mut sum = [0.0_f32; 3];
            for d in -RADIUS..=RADIUS {
                let (x, y) = neighbour(index % WIDTH, index / WIDTH, d);
                for (total, value) in sum.iter_mut().zip(cells[y * WIDTH + x]) {
                    *total += value / (2 * RADIUS + 1) as f32;
                }
            }
            sum
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bright_artwork_never_washes_out_a_dark_window() {
        let mut white = [250, 250, 250, 255];
        tone(&mut white, true);
        assert_eq!(white, [70, 70, 70, 255]);
        let mut red = [200, 20, 20, 255];
        tone(&mut red, true);
        assert!(red[0] > 130 && red[1] < 30);
        let mut black = [0, 0, 0, 255];
        tone(&mut black, false);
        assert_eq!(black, [200, 200, 200, 255]);
    }

    #[test]
    fn backdrop_keeps_the_colours_but_not_the_detail() {
        // Left half red, right half blue, with a white one-pixel line in the middle.
        let (w, h) = (200, 100);
        let pixels: Vec<u8> = (0..w * h)
            .flat_map(|i| match i % w {
                100 => [255, 255, 255, 255],
                x if x < 100 => [200, 0, 0, 255],
                _ => [0, 0, 200, 255],
            })
            .collect();
        let small = blurred_thumbnail(&pixels, w, h).unwrap_or_default();
        assert_eq!(small.len(), WIDTH * HEIGHT * 4);
        let row = HEIGHT / 2 * WIDTH * 4;
        assert!(small[row] > 180 && small[row + 2] < 10);
        let last = row + (WIDTH - 1) * 4;
        assert!(small[last] < 10 && small[last + 2] > 180);
        let middle = row + WIDTH / 2 * 4;
        assert!((60..140).contains(&small[middle]) && small[middle + 1] < 40);
        assert!(blurred_thumbnail(&pixels, w, h + 1).is_none());
        assert!(blurred_thumbnail(&[], 0, 0).is_none());
    }
}
