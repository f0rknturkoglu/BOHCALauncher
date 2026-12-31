//! Finds screenshots and clips, and draws them for the screen.
use crate::ui::gallery::{LARGE, SMALL};
use anyhow::Result;
use bohca_core::captures::{Capture, Owners};
use bohca_platform_windows::captures;
use std::path::Path;

pub(super) fn find(owners: &Owners, bohca: &Path) -> Vec<Capture> {
    // Lets a development build show sample folders in place of those of this PC.
    #[cfg(debug_assertions)]
    if let Some(folder) = std::env::var_os("BOHCA_SAMPLE_CAPTURES").map(std::path::PathBuf::from) {
        let (steam, game_bar, own) = (
            folder.join("steam"),
            folder.join("game-bar"),
            folder.join("bohca"),
        );
        return captures::find(&[steam], Some(&game_bar), Some(&own), owners);
    }
    let game_bar = captures::game_bar_folder();
    captures::find(
        &bohca_platform_windows::steam_roots(),
        game_bar.as_deref(),
        Some(bohca),
        owners,
    )
}

/// The picture for a key of the gallery; nothing for any other path.
pub(super) fn picture(key: &Path) -> Option<Result<(usize, usize, Vec<u8>)>> {
    let key = key.to_str()?;
    let (path, width, height) = if let Some(path) = key.strip_prefix(SMALL) {
        (Path::new(path), 480, 270)
    } else {
        (Path::new(key.strip_prefix(LARGE)?), 1920, 1080)
    };
    // Windows keeps small pictures of its own, for clips and HDR screenshots too.
    let own = || {
        let pixels = captures::thumbnail(path, width, height)?;
        // Red and blue change places, as they do again for the screen.
        let rgba = super::rgba_to_bgra(pixels.bgra);
        Ok((pixels.width as usize, pixels.height as usize, rgba))
    };
    let decoded = || bohca_metadata::decode_picture(path, width, height);
    Some(if width < 1_000 {
        own().or_else(|_| decoded())
    } else {
        decoded().or_else(|_| own())
    })
}
