//! What the main screen is like while one game runs.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ScreenMode {
    pub width: u32,
    pub height: u32,
    pub hz: u32,
}

impl ScreenMode {
    pub fn size(self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn show(self) -> String {
        format!("{} × {}, {} Hz", self.width, self.height, self.hz)
    }
}

/// Nothing means that it stays as it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameScreen {
    pub mode: Option<ScreenMode>,
    pub hdr: Option<bool>,
}

impl GameScreen {
    pub fn is_empty(self) -> bool {
        self == Self::default()
    }

    /// What has to change on a screen that is like `now`. HDR is left out where there is none.
    pub fn changes(self, now: Self) -> Self {
        Self {
            mode: self.mode.filter(|mode| now.mode != Some(*mode)),
            hdr: (self.hdr).filter(|hdr| now.hdr.is_some_and(|now| now != *hdr)),
        }
    }
}

/// The rate for another size: the nearest to the one before, the higher of two.
pub fn nearest(modes: &[ScreenMode], size: (u32, u32), hz: u32) -> Option<ScreenMode> {
    (modes.iter().copied())
        .filter(|mode| mode.size() == size)
        .min_by_key(|mode| (mode.hz.abs_diff(hz), std::cmp::Reverse(mode.hz)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_differs_is_changed() {
        let mode = |width, hz| ScreenMode {
            width,
            height: 1080,
            hz,
        };
        let now = GameScreen {
            mode: Some(mode(1920, 144)),
            hdr: None,
        };
        let wanted = GameScreen {
            mode: Some(mode(1920, 144)),
            hdr: Some(true),
        };
        assert!(wanted.changes(now).is_empty());
        let now = GameScreen {
            hdr: Some(false),
            ..now
        };
        assert_eq!(wanted.changes(now).hdr, Some(true));
        let modes = [mode(1920, 60), mode(1280, 60), mode(1280, 120)];
        assert_eq!(nearest(&modes, (1280, 1080), 144), Some(modes[2]));
        assert_eq!(nearest(&modes, (1280, 1080), 90), Some(modes[2]));
        assert_eq!(nearest(&modes, (800, 600), 60), None);
    }
}
