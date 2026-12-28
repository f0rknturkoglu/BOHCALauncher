//! Achievements that other launchers keep on this PC. Everything here only reads.
mod galaxy;
mod steam;

pub use galaxy::Galaxy;
pub use steam::SteamFiles;

use std::{path::Path, time::UNIX_EPOCH};

/// What a file looked like, to notice that it changed.
fn stamp(path: &Path) -> Option<String> {
    let file = std::fs::metadata(path).ok()?;
    let changed = file.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(format!("{}-{}", changed.as_millis(), file.len()))
}
