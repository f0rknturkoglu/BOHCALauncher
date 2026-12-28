//! The frames of animated covers: WebP and PNG files that contain more than one picture.
use anyhow::{Result, ensure};
use bohca_core::t;
use image::{
    AnimationDecoder, Frame, ImageDecoder, Limits,
    codecs::{png::PngDecoder, webp::WebPDecoder},
};
use std::{
    io::{Cursor, Read},
    path::Path,
    time::Duration,
};

/// A cover is drawn no larger than this.
const SIZE: (u32, u32) = (300, 450);
/// All frames of one cover together take at most this much graphics memory.
const MOST_BYTES: usize = 24 * 1024 * 1024;
/// Films have more frames than a cover needs.
const MOST_READ: usize = 300;
/// Some files say 0, which players show as this.
const SHORTEST: Duration = Duration::from_millis(20);
const USUAL: Duration = Duration::from_millis(100);

pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub delay: Duration,
}

/// Whether the beginning of a file says that it moves.
pub fn is_animated(bytes: &[u8]) -> bool {
    let webp = bytes.starts_with(b"RIFF")
        && bytes.get(8..16) == Some(b"WEBPVP8X")
        && bytes.get(20).is_some_and(|flags| flags & 0b10 != 0);
    // An animated PNG says so before its picture begins.
    let png = bytes.starts_with(b"\x89PNG") && {
        let place = |name: &[u8]| bytes.windows(4).position(|w| w == name);
        place(b"acTL").is_some_and(|at| place(b"IDAT").is_none_or(|data| at < data))
    };
    webp || png
}

/// All frames, small enough for the graphics card; `None` for a cover that does not move.
/// Reading takes a while, so it ends early once nobody wants the result any more.
pub fn frames(path: &Path, wanted: &dyn Fn() -> bool) -> Result<Option<Vec<Picture>>> {
    let mut file = std::fs::File::open(path)?;
    let mut bytes = Vec::new();
    file.by_ref().take(4096).read_to_end(&mut bytes)?;
    if !is_animated(&bytes) {
        return Ok(None);
    }
    file.take(20 * 1024 * 1024).read_to_end(&mut bytes)?;
    let pictures = read(&bytes, wanted)?;
    Ok(wanted().then_some(pictures))
}

fn read(bytes: &[u8], wanted: &dyn Fn() -> bool) -> Result<Vec<Picture>> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    limits.max_alloc = Some(64 * 1024 * 1024);
    let input = Cursor::new(bytes);
    if bytes.starts_with(b"RIFF") {
        let mut decoder = WebPDecoder::new(input)?;
        let (width, height) = decoder.dimensions();
        decoder.set_limits(limits)?;
        let frames = decoder.into_frames().take_while(|_| wanted());
        shrink(frames, width, height)
    } else {
        let decoder = PngDecoder::with_limits(input, limits)?;
        let (width, height) = decoder.dimensions();
        let frames = decoder.apng()?.into_frames().take_while(|_| wanted());
        shrink(frames, width, height)
    }
}

fn shrink(
    frames: impl Iterator<Item = image::ImageResult<Frame>>,
    width: u32,
    height: u32,
) -> Result<Vec<Picture>> {
    ensure!(
        width > 0 && height > 0 && width <= 2048 && height <= 2048,
        t!("metadata.artwork_is_not_a_supported_safely")
    );
    let scale = (SIZE.0 as f32 / width as f32)
        .min(SIZE.1 as f32 / height as f32)
        .min(1.0);
    let small = |side: u32| ((side as f32 * scale).round() as u32).max(1);
    let (small_width, small_height) = (small(width), small(height));
    let most = (MOST_BYTES / (small_width as usize * small_height as usize * 4)).max(2);
    let mut kept: Vec<Picture> = Vec::new();
    // Only every so many frames are kept. When there are too many, every second one goes.
    let mut every = 1;
    for (number, frame) in frames.take(MOST_READ).enumerate() {
        let frame = frame?;
        let delay = match Duration::from(frame.delay()) {
            zero if zero < SHORTEST => USUAL,
            delay => delay,
        };
        if number % every != 0 {
            if let Some(last) = kept.last_mut() {
                last.delay += delay;
            }
            continue;
        }
        if kept.len() >= most {
            every *= 2;
            let mut thinned: Vec<Picture> = Vec::with_capacity(most);
            for (place, picture) in kept.drain(..).enumerate() {
                match thinned.last_mut() {
                    Some(last) if place % 2 == 1 => last.delay += picture.delay,
                    _ => thinned.push(picture),
                }
            }
            kept = thinned;
            if number % every != 0 {
                if let Some(last) = kept.last_mut() {
                    last.delay += delay;
                }
                continue;
            }
        }
        let buffer = frame.into_buffer();
        let rgba = if (small_width, small_height) == buffer.dimensions() {
            buffer
        } else {
            image::imageops::thumbnail(&buffer, small_width, small_height)
        };
        kept.push(Picture {
            width: small_width,
            height: small_height,
            rgba: rgba.into_raw(),
            delay,
        });
    }
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Delay, RgbaImage};

    fn film(count: usize, width: u32, height: u32) -> Vec<image::ImageResult<Frame>> {
        (0..count)
            .map(|n| {
                let color = image::Rgba([n as u8, 0, 0, 255]);
                let picture = RgbaImage::from_pixel(width, height, color);
                let delay = Delay::from_numer_denom_ms(40, 1);
                Ok(Frame::from_parts(picture, 0, 0, delay))
            })
            .collect()
    }

    #[test]
    fn a_long_film_stays_within_its_memory_and_keeps_its_length() -> Result<()> {
        let all = shrink(film(100, 300, 450).into_iter(), 300, 450)?;
        let bytes: usize = all.iter().map(|p| p.rgba.len()).sum();
        assert!(bytes <= MOST_BYTES && bytes > MOST_BYTES / 3, "{bytes}");
        assert_eq!((all[0].width, all[0].height), SIZE);
        let length: Duration = all.iter().map(|p| p.delay).sum();
        assert_eq!(length, Duration::from_millis(100 * 40));
        // Evenly spread: the red value counts the frames.
        let step = all[1].rgba[0] - all[0].rgba[0];
        assert!(
            all.windows(2)
                .all(|w| w[1].rgba[0].wrapping_sub(w[0].rgba[0]) == step)
        );
        Ok(())
    }

    #[test]
    fn a_short_one_is_kept_whole_and_never_enlarged() -> Result<()> {
        let all = shrink(film(8, 60, 90).into_iter(), 60, 90)?;
        assert_eq!(all.len(), 8);
        assert_eq!((all[0].width, all[0].height), (60, 90));
        let large = shrink(film(2, 600, 900).into_iter(), 600, 900)?;
        assert_eq!((large[1].width, large[1].height), SIZE);
        Ok(())
    }

    #[test]
    fn files_that_move_say_so() {
        let webp = |flags: u8| {
            let mut file = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0".to_vec();
            file.push(flags);
            file
        };
        assert!(is_animated(&webp(0b0001_0010)));
        assert!(!is_animated(&webp(0b0001_0000)));
        assert!(is_animated(b"\x89PNG\r\n\x1a\n....IHDR....acTL....IDAT"));
        assert!(!is_animated(b"\x89PNG\r\n\x1a\n....IHDR....IDAT....acTL"));
        assert!(!is_animated(b"\xff\xd8\xff"));
        assert!(!is_animated(b""));
    }
}
