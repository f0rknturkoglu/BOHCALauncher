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
pub const MAX_TEXTURE_BYTES: usize = 96 * 1024 * 1024;
pub const MAX_DETAIL_MEDIA_TEXTURES: usize = 32;
pub const MAX_DETAIL_MEDIA_BYTES: usize = 48 * 1024 * 1024;
pub const MAX_UPLOADS_PER_FRAME: usize = 6;

const CHECK_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><polyline points="20 6 9 17 4 12"/></svg>"#;

const HEART_FILLED_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M2 9.5a5.5 5.5 0 0 1 9.591-3.676.56.56 0 0 0 .818 0A5.49 5.49 0 0 1 22 9.5c0 2.29-1.5 4-3 5.5l-5.492 5.313a2 2 0 0 1-3 .019L5 15c-1.5-1.5-3-3.2-3-5.5"/></svg>"#;

const BAR_CHART_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M3 3v16a2 2 0 0 0 2 2h16"/><path d="M18 17V9"/><path d="M13 17V5"/><path d="M8 17v-3"/></svg>"#;

const GAMEPAD_OFF_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><line x1="6" x2="10" y1="12" y2="12"/><line x1="8" x2="8" y1="10" y2="14"/><line x1="15" x2="15.01" y1="13" y2="13"/><line x1="18" x2="18.01" y1="11" y2="11"/><rect width="20" height="12" x="2" y="6" rx="2"/><line x1="3" x2="21" y1="20" y2="4"/></svg>"#;

const HOME_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M4 10.6 12 4l8 6.6V19a1.6 1.6 0 0 1-1.6 1.6H5.6A1.6 1.6 0 0 1 4 19z"/><path d="M9.5 20.6V14h5v6.6"/></svg>"#;

const SORT_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M5 7h14"/><path d="M8 12h8"/><path d="M10.5 17h3"/></svg>"#;

pub struct BohcaAssets;

impl AssetSource for BohcaAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let bytes: Option<&'static [u8]> = match path {
            "brand/bohca-logo.svg" => Some(include_bytes!("../../assets/brand/bohca-logo.svg")),

            "icons/activity.svg" => Some(include_bytes!("../../assets/icons/activity.svg")),
            "icons/arrow-down.svg" => Some(include_bytes!("../../assets/icons/arrow-down.svg")),
            "icons/arrow-left.svg" => Some(include_bytes!("../../assets/icons/arrow-left.svg")),
            "icons/arrow-right.svg" => Some(include_bytes!("../../assets/icons/arrow-right.svg")),
            "icons/arrow-up.svg" => Some(include_bytes!("../../assets/icons/arrow-up.svg")),
            "icons/bell.svg" => Some(include_bytes!("../../assets/icons/bell.svg")),
            "icons/check.svg" => Some(CHECK_SVG),
            "icons/chevron-down.svg" => Some(include_bytes!("../../assets/icons/chevron-down.svg")),
            "icons/chevron-right.svg" => {
                Some(include_bytes!("../../assets/icons/chevron-right.svg"))
            }
            "icons/circle-check.svg" => Some(include_bytes!("../../assets/icons/circle-check.svg")),
            "icons/circle-question-mark.svg" => Some(include_bytes!(
                "../../assets/icons/circle-question-mark.svg"
            )),
            "icons/clock.svg" => Some(include_bytes!("../../assets/icons/clock.svg")),
            "icons/download.svg" => Some(include_bytes!("../../assets/icons/download.svg")),
            "icons/ellipsis.svg" => Some(include_bytes!("../../assets/icons/ellipsis.svg")),
            "icons/external-link.svg" => {
                Some(include_bytes!("../../assets/icons/external-link.svg"))
            }
            "icons/grid-2x2.svg" => Some(include_bytes!("../../assets/icons/grid-2x2.svg")),
            "icons/heart.svg" => Some(include_bytes!("../../assets/icons/heart.svg")),
            "icons/heart-filled.svg" => Some(HEART_FILLED_SVG),
            "icons/info.svg" => Some(include_bytes!("../../assets/icons/info.svg")),
            "icons/layers.svg" => Some(include_bytes!("../../assets/icons/layers.svg")),
            "icons/library.svg" => Some(include_bytes!("../../assets/icons/library.svg")),
            "icons/list.svg" => Some(include_bytes!("../../assets/icons/list.svg")),
            "icons/panel-left-close.svg" => {
                Some(include_bytes!("../../assets/icons/panel-left-close.svg"))
            }
            "icons/panel-left-open.svg" => {
                Some(include_bytes!("../../assets/icons/panel-left-open.svg"))
            }
            "icons/pause.svg" => Some(include_bytes!("../../assets/icons/pause.svg")),
            "icons/pencil.svg" => Some(include_bytes!("../../assets/icons/pencil.svg")),
            "icons/play.svg" => Some(include_bytes!("../../assets/icons/play.svg")),
            "icons/plug.svg" => Some(include_bytes!("../../assets/icons/plug.svg")),
            "icons/plus.svg" => Some(include_bytes!("../../assets/icons/plus.svg")),
            "icons/refresh-cw.svg" => Some(include_bytes!("../../assets/icons/refresh-cw.svg")),
            "icons/search.svg" => Some(include_bytes!("../../assets/icons/search.svg")),
            "icons/settings.svg" => Some(include_bytes!("../../assets/icons/settings.svg")),
            "icons/sliders-horizontal.svg" => {
                Some(include_bytes!("../../assets/icons/sliders-horizontal.svg"))
            }
            "icons/window-close.svg" => Some(include_bytes!("../../assets/icons/window-close.svg")),
            "icons/window-maximize.svg" => {
                Some(include_bytes!("../../assets/icons/window-maximize.svg"))
            }
            "icons/window-minimize.svg" => {
                Some(include_bytes!("../../assets/icons/window-minimize.svg"))
            }
            "icons/window-restore.svg" => {
                Some(include_bytes!("../../assets/icons/window-restore.svg"))
            }
            "icons/wrench.svg" => Some(include_bytes!("../../assets/icons/wrench.svg")),
            "icons/x.svg" => Some(include_bytes!("../../assets/icons/x.svg")),
            "icons/bar-chart-3.svg" => Some(BAR_CHART_SVG),
            "icons/gamepad-off.svg" => Some(GAMEPAD_OFF_SVG),
            "icons/home.svg" => Some(HOME_SVG),
            "icons/sort.svg" => Some(SORT_SVG),

            "providers/steam.svg" => Some(include_bytes!("../../assets/providers/steam.svg")),
            "providers/epic.svg" => Some(include_bytes!("../../assets/providers/epic.svg")),
            "providers/gog.svg" => Some(include_bytes!("../../assets/providers/gog.svg")),
            "providers/amazon.svg" => Some(include_bytes!("../../assets/providers/amazon.svg")),
            "providers/xbox.svg" => Some(include_bytes!("../../assets/providers/xbox.svg")),
            "providers/ubisoft.svg" => Some(include_bytes!("../../assets/providers/ubisoft.svg")),
            "providers/battlenet.svg" => {
                Some(include_bytes!("../../assets/providers/battlenet.svg"))
            }
            "providers/itch.svg" => Some(include_bytes!("../../assets/providers/itch.svg")),
            "providers/ea.svg" => Some(include_bytes!("../../assets/providers/ea.svg")),
            "providers/rockstar.svg" => Some(include_bytes!("../../assets/providers/rockstar.svg")),
            "providers/steamgriddb.svg" => {
                Some(include_bytes!("../../assets/providers/steamgriddb.svg"))
            }
            "providers/twitch.svg" => Some(include_bytes!("../../assets/providers/twitch.svg")),
            _ => None,
        };
        Ok(bytes.map(Cow::Borrowed))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let entries: &[&str] = match path {
            "brand" => &["brand/bohca-logo.svg"],
            "icons" => &[
                "icons/activity.svg",
                "icons/arrow-down.svg",
                "icons/arrow-left.svg",
                "icons/arrow-right.svg",
                "icons/arrow-up.svg",
                "icons/bar-chart-3.svg",
                "icons/bell.svg",
                "icons/check.svg",
                "icons/chevron-down.svg",
                "icons/chevron-right.svg",
                "icons/circle-check.svg",
                "icons/circle-question-mark.svg",
                "icons/clock.svg",
                "icons/download.svg",
                "icons/ellipsis.svg",
                "icons/external-link.svg",
                "icons/gamepad-off.svg",
                "icons/grid-2x2.svg",
                "icons/heart.svg",
                "icons/heart-filled.svg",
                "icons/home.svg",
                "icons/info.svg",
                "icons/layers.svg",
                "icons/library.svg",
                "icons/list.svg",
                "icons/panel-left-close.svg",
                "icons/panel-left-open.svg",
                "icons/pause.svg",
                "icons/pencil.svg",
                "icons/play.svg",
                "icons/plug.svg",
                "icons/plus.svg",
                "icons/refresh-cw.svg",
                "icons/search.svg",
                "icons/settings.svg",
                "icons/sliders-horizontal.svg",
                "icons/sort.svg",
                "icons/window-close.svg",
                "icons/window-maximize.svg",
                "icons/window-minimize.svg",
                "icons/window-restore.svg",
                "icons/wrench.svg",
                "icons/x.svg",
            ],
            "providers" => &[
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
            ],
            _ => &[],
        };
        Ok(entries.iter().map(|&s| SharedString::from(s)).collect())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Play,
    Pause,
    Heart,
    HeartFilled,
    Edit,
    Back,
    Forward,
    ArrowUp,
    ArrowDown,
    Plus,
    Close,
    WindowMinimize,
    WindowMaximize,
    WindowRestore,
    WindowClose,
    Collapse,
    Expand,
    Search,
    Filter,
    Settings,
    Library,
    Collections,
    External,
    Check,
    ChevronRight,
    ChevronDown,
    Refresh,
    Download,
    Installed,
    Connections,
    Health,
    Grid,
    List,
    Clock,
    Repair,
    Bell,
    Info,
    Stats,
    SlashedController,
    Home,
    Sort,
}

impl Icon {
    pub fn path(self) -> &'static str {
        match self {
            Self::Play => "icons/play.svg",
            Self::Pause => "icons/pause.svg",
            Self::Heart => "icons/heart.svg",
            Self::HeartFilled => "icons/heart-filled.svg",
            Self::Edit => "icons/pencil.svg",
            Self::Back => "icons/arrow-left.svg",
            Self::Forward => "icons/arrow-right.svg",
            Self::ArrowUp => "icons/arrow-up.svg",
            Self::ArrowDown => "icons/arrow-down.svg",
            Self::Plus => "icons/plus.svg",
            Self::Close => "icons/x.svg",
            Self::WindowMinimize => "icons/window-minimize.svg",
            Self::WindowMaximize => "icons/window-maximize.svg",
            Self::WindowRestore => "icons/window-restore.svg",
            Self::WindowClose => "icons/window-close.svg",
            Self::Collapse => "icons/panel-left-close.svg",
            Self::Expand => "icons/panel-left-open.svg",
            Self::Search => "icons/search.svg",
            Self::Filter => "icons/sliders-horizontal.svg",
            Self::Settings => "icons/settings.svg",
            Self::Library => "icons/library.svg",
            Self::Collections => "icons/layers.svg",
            Self::External => "icons/external-link.svg",
            Self::Check => "icons/check.svg",
            Self::ChevronRight => "icons/chevron-right.svg",
            Self::ChevronDown => "icons/chevron-down.svg",
            Self::Refresh => "icons/refresh-cw.svg",
            Self::Download => "icons/download.svg",
            Self::Installed => "icons/circle-check.svg",
            Self::Connections => "icons/plug.svg",
            Self::Health => "icons/activity.svg",
            Self::Grid => "icons/grid-2x2.svg",
            Self::List => "icons/list.svg",
            Self::Clock => "icons/clock.svg",
            Self::Repair => "icons/wrench.svg",
            Self::Bell => "icons/bell.svg",
            Self::Info => "icons/info.svg",
            Self::Stats => "icons/bar-chart-3.svg",
            Self::SlashedController => "icons/gamepad-off.svg",
            Self::Home => "icons/home.svg",
            Self::Sort => "icons/sort.svg",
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
        Source::Manual => None,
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
                if entry.is_detail_media {
                    self.detail_media_bytes = self.detail_media_bytes.saturating_sub(entry.bytes);
                    self.detail_media_count = self.detail_media_count.saturating_sub(1);
                } else {
                    self.total_bytes = self.total_bytes.saturating_sub(entry.bytes);
                }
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
                if entry.is_detail_media {
                    self.detail_media_bytes = self.detail_media_bytes.saturating_sub(entry.bytes);
                    self.detail_media_count = self.detail_media_count.saturating_sub(1);
                } else {
                    self.total_bytes = self.total_bytes.saturating_sub(entry.bytes);
                }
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
            if previous.is_detail_media {
                self.detail_media_bytes = self.detail_media_bytes.saturating_sub(previous.bytes);
                self.detail_media_count = self.detail_media_count.saturating_sub(1);
            } else {
                self.total_bytes = self.total_bytes.saturating_sub(previous.bytes);
            }
            self.drop_or_defer(previous.image, window);
        }
        if is_detail_media {
            self.detail_media_bytes += bytes;
            self.detail_media_count += 1;
        } else {
            self.total_bytes += bytes;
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
                self.detail_media_bytes = self.detail_media_bytes.saturating_sub(entry.bytes);
                self.detail_media_count = self.detail_media_count.saturating_sub(1);
                self.evictions += 1;
                self.drop_or_defer(entry.image, window.as_deref_mut());
            }
        }

        while (self.entries.len().saturating_sub(self.detail_media_count)) > MAX_GRID_TEXTURES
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
                self.total_bytes = self.total_bytes.saturating_sub(entry.bytes);
                self.evictions += 1;
                self.drop_or_defer(entry.image, window.as_deref_mut());
            }
        }
    }
}
