//! Keeps the newest moments of a running game and makes a clip of it on request.
//!
//! Only the game's own window and sound are recorded, and nothing is put into the game.
#[cfg(windows)]
mod cut;
#[cfg(windows)]
mod file;
#[cfg(windows)]
mod picture;
#[cfg(windows)]
mod recorder;
#[cfg(windows)]
mod ring;
#[cfg(windows)]
mod sound;
#[cfg(windows)]
mod store;

#[cfg(windows)]
pub use cut::{Still, cut, length, stills};
#[cfg(windows)]
pub use recorder::{Recorder, possible};

use std::path::PathBuf;

/// A game that runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Running {
    pub title: String,
    pub folders: Vec<PathBuf>,
}

/// The lengths to choose from, in seconds.
pub const LENGTHS: [u32; 5] = [15, 30, 60, 120, 300];

/// What became of a wish for a clip.
#[derive(Debug)]
pub enum News {
    Saved { path: PathBuf, title: String },
    Failed(anyhow::Error),
}

#[cfg(not(windows))]
mod elsewhere {
    use super::{News, Running};
    use anyhow::{Result, bail};
    use bohca_core::t;
    use std::path::{Path, PathBuf};

    pub struct Recorder;
    impl Recorder {
        pub fn start(_: PathBuf, _: u32, _: impl Fn(News) + Send + Sync + 'static) -> Result<Self> {
            possible().map(|()| Self)
        }
        pub fn games(&self, _: Vec<Running>) {}
        pub fn save(&self) {}
    }
    pub fn possible() -> Result<()> {
        bail!(t!("clips.old_windows"))
    }

    #[derive(Clone, Debug)]
    pub struct Still {
        pub width: u32,
        pub height: u32,
        pub bgra: Vec<u8>,
    }
    pub fn length(_: &Path) -> Result<u64> {
        bail!(t!("clips.could_not_be_read"))
    }
    pub fn stills(_: &Path, _: &[u64], _: u32) -> Result<Vec<Still>> {
        bail!(t!("clips.could_not_be_read"))
    }
    pub fn cut(_: &Path, _: (u64, u64), _: &Path) -> Result<u64> {
        bail!(t!("clips.could_not_be_read"))
    }
}
#[cfg(not(windows))]
pub use elsewhere::{Recorder, Still, cut, length, possible, stills};
