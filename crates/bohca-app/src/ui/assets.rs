use crate::ui::ambience::AmbientColors;
use crate::worker::{DecodedImage, ThumbnailQueue};
use anyhow::Result;
use bohca_core::Source;
use gpui::{AssetSource, RenderImage, SharedString, Window};
use image::{Frame, RgbaImage};
use smallvec::SmallVec;
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

pub const MAX_GRID_TEXTURES: usize = 192;
/// Up to this size a picture is an icon, of which a page may show hundreds. Only their
/// bytes are limited.
const ICON_BYTES: usize = 64 * 64 * 4;
pub const MAX_TEXTURE_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_DETAIL_MEDIA_TEXTURES: usize = 32;
pub const MAX_DETAIL_MEDIA_BYTES: usize = 48 * 1024 * 1024;
pub const MAX_UPLOADS_PER_FRAME: usize = 6;

/// Icons up to this size use the bold drawing, whose strokes stay visible when small.
const BOLD_UP_TO: f32 = 16.0;

macro_rules! embedded {
    ($($path:literal),* $(,)?) => {
        &[$(($path, include_bytes!(concat!("../../assets/", $path)) as &[u8])),*]
    };
}

/// Every embedded drawing, sorted by path.
const EMBEDDED: &[(&str, &[u8])] = embedded![
    "brand/bohca-logo.svg",
    "icons/arrow-down-bold.svg",
    "icons/arrow-down.svg",
    "icons/arrow-left-bold.svg",
    "icons/arrow-left.svg",
    "icons/arrow-right-bold.svg",
    "icons/arrow-right.svg",
    "icons/arrow-square-out-bold.svg",
    "icons/arrow-square-out.svg",
    "icons/arrow-up-bold.svg",
    "icons/arrow-up.svg",
    "icons/arrows-clockwise-bold.svg",
    "icons/arrows-clockwise.svg",
    "icons/bell-bold.svg",
    "icons/bell.svg",
    "icons/bolt-fill.svg",
    "icons/bookmark-simple-bold.svg",
    "icons/bookmark-simple.svg",
    "icons/caret-down-bold.svg",
    "icons/caret-down.svg",
    "icons/caret-right-bold.svg",
    "icons/caret-right.svg",
    "icons/chart-bar-bold.svg",
    "icons/chart-bar-fill.svg",
    "icons/chart-bar.svg",
    "icons/check-bold.svg",
    "icons/check-circle-bold.svg",
    "icons/check-circle.svg",
    "icons/check.svg",
    "icons/clock-bold.svg",
    "icons/clock.svg",
    "icons/cpu-bold.svg",
    "icons/cpu.svg",
    "icons/dice-five-bold.svg",
    "icons/dice-five.svg",
    "icons/dots-three-bold.svg",
    "icons/dots-three.svg",
    "icons/download-simple-bold.svg",
    "icons/download-simple-fill.svg",
    "icons/download-simple.svg",
    "icons/flag-checkered-bold.svg",
    "icons/flag-checkered.svg",
    "icons/floppy-disk-bold.svg",
    "icons/floppy-disk.svg",
    "icons/folder-bold.svg",
    "icons/folder.svg",
    "icons/game-controller-bold.svg",
    "icons/game-controller-fill.svg",
    "icons/game-controller.svg",
    "icons/gear-six-bold.svg",
    "icons/gear-six-fill.svg",
    "icons/gear-six.svg",
    "icons/hard-drives-bold.svg",
    "icons/hard-drives.svg",
    "icons/heart-bold.svg",
    "icons/heart-fill.svg",
    "icons/heart.svg",
    "icons/heartbeat-bold.svg",
    "icons/heartbeat-fill.svg",
    "icons/heartbeat.svg",
    "icons/house-bold.svg",
    "icons/house-fill.svg",
    "icons/house.svg",
    "icons/image-bold.svg",
    "icons/image-fill.svg",
    "icons/image.svg",
    "icons/info-bold.svg",
    "icons/info.svg",
    "icons/joystick-bold.svg",
    "icons/joystick.svg",
    "icons/list-bold.svg",
    "icons/list.svg",
    "icons/lock-simple-bold.svg",
    "icons/lock-simple.svg",
    "icons/magnifying-glass-bold.svg",
    "icons/magnifying-glass.svg",
    "icons/minus-bold.svg",
    "icons/minus.svg",
    "icons/moon-bold.svg",
    "icons/moon.svg",
    "icons/music-note-bold.svg",
    "icons/music-note.svg",
    "icons/news-bold.svg",
    "icons/news.svg",
    "icons/pad-circle.svg",
    "icons/pad-cross.svg",
    "icons/pad-square.svg",
    "icons/pad-triangle.svg",
    "icons/pause-fill.svg",
    "icons/pencil-simple-bold.svg",
    "icons/pencil-simple.svg",
    "icons/play-fill.svg",
    "icons/plug-bold.svg",
    "icons/plug-fill.svg",
    "icons/plug.svg",
    "icons/plus-bold.svg",
    "icons/plus.svg",
    "icons/power-bold.svg",
    "icons/power.svg",
    "icons/push-pin-fill.svg",
    "icons/push-pin.svg",
    "icons/puzzle-bold.svg",
    "icons/puzzle.svg",
    "icons/sidebar-simple-bold.svg",
    "icons/sidebar-simple.svg",
    "icons/skip-back-fill.svg",
    "icons/skip-forward-fill.svg",
    "icons/sliders-horizontal-bold.svg",
    "icons/sliders-horizontal.svg",
    "icons/speaker-bold.svg",
    "icons/speaker.svg",
    "icons/squares-four-bold.svg",
    "icons/squares-four.svg",
    "icons/stack-bold.svg",
    "icons/stack.svg",
    "icons/star-bold.svg",
    "icons/star-fill.svg",
    "icons/star.svg",
    "icons/tag-bold.svg",
    "icons/tag-fill.svg",
    "icons/tag.svg",
    "icons/television-bold.svg",
    "icons/television.svg",
    "icons/trophy-bold.svg",
    "icons/trophy-fill.svg",
    "icons/trophy.svg",
    "icons/wifi-1-bold.svg",
    "icons/wifi-1.svg",
    "icons/wifi-2-bold.svg",
    "icons/wifi-2.svg",
    "icons/wifi-3-bold.svg",
    "icons/wifi-3.svg",
    "icons/window-close.svg",
    "icons/window-maximize.svg",
    "icons/window-minimize.svg",
    "icons/window-restore.svg",
    "icons/wrench-bold.svg",
    "icons/wrench.svg",
    "icons/x-bold.svg",
    "icons/x.svg",
    "providers/amazon.svg",
    "providers/battlenet.svg",
    "providers/ea.svg",
    "providers/epic.svg",
    "providers/gog.svg",
    "providers/itch.svg",
    "providers/rockstar.svg",
    "providers/steam.svg",
    "providers/steamgriddb.svg",
    "providers/twitch.svg",
    "providers/ubisoft.svg",
    "providers/xbox.svg",
];

/// Interface typeface, one file per weight.
pub fn interface_fonts() -> Vec<Cow<'static, [u8]>> {
    vec![
        Cow::Borrowed(include_bytes!("../../assets/fonts/Geist-Regular.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../../assets/fonts/Geist-Medium.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../../assets/fonts/Geist-SemiBold.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../../assets/fonts/Geist-Bold.ttf").as_slice()),
    ]
}

pub struct BohcaAssets;

impl AssetSource for BohcaAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(EMBEDDED
            .binary_search_by_key(&path, |(name, _)| name)
            .ok()
            .map(|index| Cow::Borrowed(EMBEDDED[index].1)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(EMBEDDED
            .iter()
            .filter(|(name, _)| {
                name.strip_prefix(path)
                    .is_some_and(|rest| rest.starts_with('/'))
            })
            .map(|(name, _)| SharedString::from(*name))
            .collect())
    }
}

/// Declares the icons with their regular and small-size drawings.
macro_rules! icons {
    ($($variant:ident => $regular:literal, $small:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Icon { $($variant),* }

        impl Icon {
            #[cfg(test)]
            const ALL: &[Self] = &[$(Self::$variant),*];

            /// Drawing suited to the size it is shown at.
            pub fn path(self, size: f32) -> &'static str {
                let (regular, small) = match self {
                    $(Self::$variant => (
                        concat!("icons/", $regular, ".svg"),
                        concat!("icons/", $small, ".svg"),
                    )),*
                };
                if size <= BOLD_UP_TO { small } else { regular }
            }
        }
    };
}

icons! {
    Play => "play-fill", "play-fill";
    Pause => "pause-fill", "pause-fill";
    Heart => "heart", "heart-bold";
    HeartFilled => "heart-fill", "heart-fill";
    Edit => "pencil-simple", "pencil-simple-bold";
    Back => "arrow-left", "arrow-left-bold";
    Forward => "arrow-right", "arrow-right-bold";
    ArrowUp => "arrow-up", "arrow-up-bold";
    ArrowDown => "arrow-down", "arrow-down-bold";
    Plus => "plus", "plus-bold";
    Minus => "minus", "minus-bold";
    Dice => "dice-five", "dice-five-bold";
    Bookmark => "bookmark-simple", "bookmark-simple-bold";
    Close => "x", "x-bold";
    Collapse => "sidebar-simple", "sidebar-simple-bold";
    Expand => "sidebar-simple", "sidebar-simple-bold";
    Search => "magnifying-glass", "magnifying-glass-bold";
    Filter => "sliders-horizontal", "sliders-horizontal-bold";
    Settings => "gear-six", "gear-six-bold";
    Library => "game-controller", "game-controller-bold";
    Collections => "stack", "stack-bold";
    External => "arrow-square-out", "arrow-square-out-bold";
    Check => "check", "check-bold";
    ChevronRight => "caret-right", "caret-right-bold";
    ChevronDown => "caret-down", "caret-down-bold";
    Refresh => "arrows-clockwise", "arrows-clockwise-bold";
    Download => "download-simple", "download-simple-bold";
    Installed => "check-circle", "check-circle-bold";
    Connections => "plug", "plug-bold";
    Health => "heartbeat", "heartbeat-bold";
    Grid => "squares-four", "squares-four-bold";
    List => "list", "list-bold";
    Clock => "clock", "clock-bold";
    Repair => "wrench", "wrench-bold";
    Bell => "bell", "bell-bold";
    Info => "info", "info-bold";
    Stats => "chart-bar", "chart-bar-bold";
    Home => "house", "house-bold";
    Star => "star", "star-bold";
    StarFilled => "star-fill", "star-fill";
    Save => "floppy-disk", "floppy-disk-bold";
    Folder => "folder", "folder-bold";
    Storage => "hard-drives", "hard-drives-bold";
    Joystick => "joystick", "joystick-bold";
    More => "dots-three", "dots-three-bold";
    Goal => "flag-checkered", "flag-checkered-bold";
    Requirements => "cpu", "cpu-bold";
    News => "news", "news-bold";
    Mods => "puzzle", "puzzle-bold";
    Wishes => "tag", "tag-bold";
    Trophy => "trophy", "trophy-bold";
    Pin => "push-pin", "push-pin";
    PinFilled => "push-pin-fill", "push-pin-fill";
    Lock => "lock-simple", "lock-simple-bold";
    Picture => "image", "image-bold";
    PadCross => "pad-cross", "pad-cross";
    PadCircle => "pad-circle", "pad-circle";
    PadSquare => "pad-square", "pad-square";
    PadTriangle => "pad-triangle", "pad-triangle";
    Volume => "speaker", "speaker-bold";
    SkipBack => "skip-back-fill", "skip-back-fill";
    SkipForward => "skip-forward-fill", "skip-forward-fill";
    Song => "music-note", "music-note-bold";
    Wifi1 => "wifi-1", "wifi-1-bold";
    Wifi2 => "wifi-2", "wifi-2-bold";
    Wifi3 => "wifi-3", "wifi-3-bold";
    Bolt => "bolt-fill", "bolt-fill";
    Moon => "moon", "moon-bold";
    Power => "power", "power-bold";
    Television => "television", "television-bold";
    WindowMinimize => "window-minimize", "window-minimize";
    WindowMaximize => "window-maximize", "window-maximize";
    WindowRestore => "window-restore", "window-restore";
    WindowClose => "window-close", "window-close";
}

impl Icon {
    /// Filled drawing for the page that is open.
    pub fn solid_path(self) -> &'static str {
        match self {
            Self::Settings => "icons/gear-six-fill.svg",
            Self::Library => "icons/game-controller-fill.svg",
            Self::Connections => "icons/plug-fill.svg",
            Self::Health => "icons/heartbeat-fill.svg",
            Self::Stats => "icons/chart-bar-fill.svg",
            Self::Home => "icons/house-fill.svg",
            Self::Trophy => "icons/trophy-fill.svg",
            Self::Picture => "icons/image-fill.svg",
            Self::Download => "icons/download-simple-fill.svg",
            Self::Wishes => "icons/tag-fill.svg",
            other => other.path(f32::MAX),
        }
    }
}

pub fn provider_logo_path(source: Source) -> Option<&'static str> {
    match source {
        Source::Steam => Some("providers/steam.svg"),
        Source::Epic => Some("providers/epic.svg"),
        Source::Gog => Some("providers/gog.svg"),
        Source::Amazon => Some("providers/amazon.svg"),
        Source::Xbox => Some("providers/xbox.svg"),
        Source::Ubisoft => Some("providers/ubisoft.svg"),
        Source::BattleNet => Some("providers/battlenet.svg"),
        Source::Itch => Some("providers/itch.svg"),
        Source::Ea => Some("providers/ea.svg"),
        Source::Rockstar => Some("providers/rockstar.svg"),
        Source::Manual | Source::Others | Source::Emulated => None,
    }
}

struct CachedImage {
    image: Arc<RenderImage>,
    last_used_frame: u64,
    bytes: usize,
    is_detail_media: bool,
}

#[derive(Default)]
pub struct ImageCache {
    entries: HashMap<PathBuf, CachedImage>,
    ambient_colors: HashMap<PathBuf, AmbientColors>,
    total_bytes: usize,
    detail_media_bytes: usize,
    detail_media_count: usize,
    icon_count: usize,
    pending_gpu_drops: Vec<Arc<RenderImage>>,
    pub pending: HashSet<PathBuf>,
    pub failed: HashSet<PathBuf>,
    pub clock: u64,
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
    pub uploads: u64,
    pub stale_dropped: u64,
}

impl ImageCache {
    fn drop_or_defer(&mut self, image: Arc<RenderImage>, window: Option<&mut Window>) {
        if let Some(win) = window {
            let _ = win.drop_image(image);
        } else {
            self.pending_gpu_drops.push(image);
        }
    }

    fn uncount(&mut self, entry: &CachedImage) {
        if entry.is_detail_media {
            self.detail_media_bytes = self.detail_media_bytes.saturating_sub(entry.bytes);
            self.detail_media_count = self.detail_media_count.saturating_sub(1);
        } else {
            self.total_bytes = self.total_bytes.saturating_sub(entry.bytes);
            if entry.bytes <= ICON_BYTES {
                self.icon_count = self.icon_count.saturating_sub(1);
            }
        }
    }

    /// Frees an image that is no longer drawn, with the next frame.
    pub fn retire(&mut self, image: Arc<RenderImage>) {
        self.pending_gpu_drops.push(image);
    }

    pub fn flush_gpu_drops(&mut self, window: &mut Window) {
        for img in self.pending_gpu_drops.drain(..) {
            let _ = window.drop_image(img);
        }
    }

    pub fn drop_all(&mut self, mut window: Option<&mut Window>) {
        let images: Vec<_> = self.entries.drain().map(|(_, e)| e.image).collect();
        self.total_bytes = 0;
        self.detail_media_bytes = 0;
        self.detail_media_count = 0;
        self.icon_count = 0;
        self.pending.clear();
        for img in images {
            self.drop_or_defer(img, window.as_deref_mut());
        }
    }

    pub fn drop_prefix(&mut self, prefix: &str, mut window: Option<&mut Window>) {
        let targets: Vec<PathBuf> = self
            .entries
            .keys()
            .filter(|p| p.to_string_lossy().starts_with(prefix))
            .cloned()
            .collect();
        for path in targets {
            if let Some(entry) = self.entries.remove(&path) {
                self.uncount(&entry);
                self.evictions += 1;
                self.drop_or_defer(entry.image, window.as_deref_mut());
            }
        }
        self.pending
            .retain(|p| !p.to_string_lossy().starts_with(prefix));
    }

    pub fn drop_originals_except(
        &mut self,
        keep_game_prefix: Option<&str>,
        mut window: Option<&mut Window>,
    ) {
        let targets: Vec<PathBuf> = self
            .entries
            .keys()
            .filter(|p| {
                p.extension().is_some_and(|e| e == "original")
                    && !keep_game_prefix.is_some_and(|gid| {
                        p.file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|name| name.contains(gid))
                    })
            })
            .cloned()
            .collect();
        for path in targets {
            if let Some(entry) = self.entries.remove(&path) {
                self.uncount(&entry);
                self.evictions += 1;
                self.drop_or_defer(entry.image, window.as_deref_mut());
            }
        }
    }

    pub fn begin_frame(&mut self, queue: &ThumbnailQueue) {
        self.clock = self.clock.wrapping_add(1);
        let mut evicted = Vec::new();
        self.stale_dropped = queue.begin_frame(self.clock, &mut evicted);
        for path in evicted {
            self.pending.remove(&path);
        }
    }

    pub fn get_or_request(
        &mut self,
        path: Option<&Path>,
        queue: &ThumbnailQueue,
        priority: u8,
    ) -> Option<Arc<RenderImage>> {
        let path = path?;
        if let Some(entry) = self.entries.get_mut(path) {
            entry.last_used_frame = self.clock;
            if priority == 0 {
                self.hits += 1;
            }
            return Some(entry.image.clone());
        }
        if priority == 0 {
            self.misses += 1;
        }
        if !self.failed.contains(path) {
            if self.pending.contains(path) {
                queue.refresh(path, self.clock, priority);
            } else {
                if let Some(evicted) = queue.request(path.to_path_buf(), self.clock, priority) {
                    self.pending.remove(&evicted);
                }
                self.pending.insert(path.to_path_buf());
            }
        }
        None
    }

    pub fn get_cached(&mut self, path: &Path) -> Option<Arc<RenderImage>> {
        let entry = self.entries.get_mut(path)?;
        entry.last_used_frame = self.clock;
        Some(entry.image.clone())
    }

    pub fn mark_failed(&mut self, path: PathBuf) {
        self.pending.remove(&path);
        if self.failed.len() >= 1024 {
            self.failed.clear();
        }
        self.failed.insert(path);
    }

    pub fn clear_failed(&mut self) {
        self.failed.clear();
    }

    pub fn get_ambient(&self, path: &Path) -> Option<AmbientColors> {
        self.ambient_colors.get(path).copied()
    }

    pub fn insert_decoded(
        &mut self,
        path: PathBuf,
        decoded: DecodedImage,
        window: Option<&mut Window>,
    ) {
        self.pending.remove(&path);
        if let Some(colors) = decoded.ambient {
            if self.ambient_colors.len() >= 2048 {
                self.ambient_colors.clear();
            }
            self.ambient_colors.insert(path.clone(), colors);
        }
        let is_detail_media = path.to_string_lossy().starts_with("detail-media-");
        let Some(buffer) = RgbaImage::from_raw(decoded.width, decoded.height, decoded.bgra) else {
            self.mark_failed(path);
            return;
        };
        let bytes = buffer.as_raw().len();
        let render_image = Arc::new(RenderImage::new(SmallVec::from_buf([Frame::new(buffer)])));
        if let Some(previous) = self.entries.insert(
            path,
            CachedImage {
                image: render_image,
                last_used_frame: self.clock,
                bytes,
                is_detail_media,
            },
        ) {
            self.uncount(&previous);
            self.drop_or_defer(previous.image, window);
        }
        if is_detail_media {
            self.detail_media_bytes += bytes;
            self.detail_media_count += 1;
        } else {
            self.total_bytes += bytes;
            self.icon_count += usize::from(bytes <= ICON_BYTES);
        }
        self.uploads += 1;
    }

    pub fn evict_if_needed(&mut self, mut window: Option<&mut Window>) {
        // Evict detail-media textures under their own budget so browsing screenshots
        // never flushes cached library cover thumbnails.
        while self.detail_media_count > MAX_DETAIL_MEDIA_TEXTURES
            || self.detail_media_bytes > MAX_DETAIL_MEDIA_BYTES
        {
            let Some(victim) = self
                .entries
                .iter()
                .filter(|(_, entry)| {
                    entry.is_detail_media && entry.last_used_frame + 1 < self.clock
                })
                .min_by_key(|(_, entry)| entry.last_used_frame)
                .map(|(path, _)| path.clone())
            else {
                break;
            };
            if let Some(entry) = self.entries.remove(&victim) {
                self.uncount(&entry);
                self.evictions += 1;
                self.drop_or_defer(entry.image, window.as_deref_mut());
            }
        }

        while (self.entries.len()).saturating_sub(self.detail_media_count + self.icon_count)
            > MAX_GRID_TEXTURES
            || self.total_bytes > MAX_TEXTURE_BYTES
        {
            let Some(victim) = self
                .entries
                .iter()
                .filter(|(_, entry)| {
                    !entry.is_detail_media && entry.last_used_frame + 1 < self.clock
                })
                .min_by_key(|(_, entry)| entry.last_used_frame)
                .map(|(path, _)| path.clone())
            else {
                break;
            };
            if let Some(entry) = self.entries.remove(&victim) {
                self.uncount(&entry);
                self.evictions += 1;
                self.drop_or_defer(entry.image, window.as_deref_mut());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_drawing_is_embedded() -> Result<()> {
        assert!(EMBEDDED.is_sorted_by_key(|(name, _)| *name));
        for icon in Icon::ALL {
            for path in [icon.path(12.0), icon.path(24.0), icon.solid_path()] {
                assert!(BohcaAssets.load(path)?.is_some(), "{path}");
            }
        }
        assert_eq!(BohcaAssets.list("brand")?.len(), 1);
        assert!(BohcaAssets.load("icons/missing.svg")?.is_none());
        Ok(())
    }
}
