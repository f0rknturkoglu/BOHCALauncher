//! Parsed Playnite import DTOs, shared by the read-only parser and the
//! transactional database importer. No credential or authentication data is
//! represented here.
use crate::t;
use crate::{Source, edits::Status};
use std::path::PathBuf;

#[derive(Clone, Debug, Default)]
pub struct PlayniteGame {
    pub playnite_id: String,
    pub name: String,
    pub plugin_id: Option<String>,
    pub game_id: Option<String>,
    pub source_name: Option<String>,
    pub source: Option<Source>,
    pub install_directory: Option<PathBuf>,
    pub is_installed: bool,
    pub playtime_seconds: Option<i64>,
    pub last_activity: Option<i64>,
    pub favorite: bool,
    pub hidden: bool,
    pub description: Option<String>,
    pub release_date: Option<String>,
    pub developers: Vec<String>,
    pub publishers: Vec<String>,
    pub genres: Vec<String>,
    pub tags: Vec<String>,
    pub categories: Vec<String>,
    pub status: Option<Status>,
    pub notes: Option<String>,
    pub cover: Option<PathBuf>,
    pub background: Option<PathBuf>,
    pub icon: Option<PathBuf>,
    pub executable: Option<PathBuf>,
    pub working_dir: Option<PathBuf>,
    pub arguments: Vec<String>,
}
impl PlayniteGame {
    /// Stable BOHCA catalog identity for an imported Playnite copy.
    pub fn catalog_source_id(&self) -> String {
        format!("playnite:{}", self.playnite_id)
    }
}
#[derive(Clone, Debug, Default)]
pub struct PlayniteLibrary {
    pub games: Vec<PlayniteGame>,
    pub warnings: Vec<String>,
}

/// How a Playnite record maps onto an existing or new BOHCA copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayniteMapping {
    /// A matching source copy already exists and will receive metadata only.
    LinkExisting,
    /// A previous import already created this BOHCA copy; metadata is updated.
    AlreadyImported,
    /// A new manual BOHCA copy will be created.
    New,
}
impl PlayniteMapping {
    pub fn label(self) -> &'static str {
        match self {
            Self::LinkExisting => t!("core.link_to_existing_store_copy"),
            Self::AlreadyImported => t!("core.update_previous_import"),
            Self::New => t!("core.new_library_entry"),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct PlaynitePreview {
    pub total: usize,
    pub new_games: usize,
    pub linked: usize,
    pub already_imported: usize,
    pub with_playtime: usize,
    pub with_favorite: usize,
    pub with_artwork: usize,
    pub custom_executables: usize,
    pub warnings: Vec<String>,
}

#[derive(Clone, Copy, Debug)]
pub struct PlayniteImportOptions {
    pub favorites: bool,
    pub playtime: bool,
    pub last_played: bool,
    pub artwork: bool,
    pub description: bool,
    pub tags: bool,
    /// Completion status and notes, where BOHCA has none yet.
    pub status: bool,
    pub custom_executables: bool,
    pub hidden: bool,
}
impl Default for PlayniteImportOptions {
    fn default() -> Self {
        Self {
            favorites: true,
            playtime: true,
            last_played: true,
            artwork: true,
            description: true,
            tags: true,
            status: true,
            custom_executables: true,
            hidden: false,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct PlayniteApplyReport {
    pub created: usize,
    pub updated: usize,
    pub linked: usize,
    pub skipped: usize,
    /// Canonical BOHCA game id for each imported Playnite id, so artwork can be
    /// attached by the caller without a second lookup.
    pub games: std::collections::BTreeMap<String, String>,
}
