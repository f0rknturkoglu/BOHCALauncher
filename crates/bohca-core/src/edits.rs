//! What a person decides about their games: status, notes, rating, favorite, tags, hiding.
//! One edit can go to many games, and whoever makes it gets back what undoes it.

use crate::{ArtworkKind, CompletionStyle, CompletionTime, LaunchTarget, i18n};
use serde::{Deserialize, Serialize};

pub const LONGEST_NOTES: usize = 65_536;
/// The field with the day a game was finished, as `goal::write_day` writes it.
pub const FINISHED_ON: &str = "finished_on";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Playing,
    Backlog,
    Completed,
    Dropped,
}

impl Status {
    pub const ALL: [Self; 4] = [Self::Playing, Self::Backlog, Self::Completed, Self::Dropped];

    /// The name in the library file.
    pub fn key(self) -> &'static str {
        match self {
            Self::Playing => "playing",
            Self::Backlog => "backlog",
            Self::Completed => "completed",
            Self::Dropped => "dropped",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|status| status.key() == key)
    }

    pub fn label(self) -> &'static str {
        i18n::text(self.label_key())
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Playing => "core.playing",
            Self::Backlog => "core.backlog",
            Self::Completed => "core.completed",
            Self::Dropped => "core.dropped",
        }
    }

    /// The person is done with the game, so it is not suggested any more.
    pub fn is_over(self) -> bool {
        matches!(self, Self::Completed | Self::Dropped)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    Status(Option<Status>),
    /// Empty for none.
    Notes(String),
    /// 1 to 10.
    Rating(Option<u8>),
    Favorite(bool),
    AddTag(String),
    RemoveTag(String),
    /// Exactly these tags.
    Tags(Vec<String>),
    Hidden(bool),
    /// Title, description, the day it was finished or a metadata field. Nothing leaves it to the stores again.
    Field {
        field: String,
        value: Option<String>,
    },
    Completion {
        style: CompletionStyle,
        time: Option<CompletionTime>,
    },
    /// A locked picture is not replaced by an automatic one.
    Artwork {
        kind: ArtworkKind,
        picture: Option<Picture>,
        locked: bool,
    },
    UnlockArtwork(ArtworkKind),
    /// The launch profile that Play uses.
    Prefer(Option<String>),
    AddProfile(UserProfile),
    RemoveProfile(String),
    /// Takes over the store copies, sessions and details of this other game.
    Merge(String),
    Unmerge(Box<Merged>),
    /// Makes a game of its own out of one store copy.
    Split(String),
}

/// A chosen picture as it is stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub provider: String,
    pub path: String,
    pub thumbnail: String,
    pub source_url: String,
}

/// A launch profile the person added.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserProfile {
    pub id: String,
    pub label: String,
    pub target: LaunchTarget,
}

/// What a merge changed, so that it can be taken apart again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Merged {
    pub other: String,
    /// Tables and the ids of the rows that came over.
    pub moved: Vec<(&'static str, Vec<String>)>,
    /// Tables and the keys of the rows that were copied.
    pub copied: Vec<(&'static str, Vec<String>)>,
    /// Earlier decisions about where a store copy belongs.
    pub decisions: Vec<(String, String)>,
    pub favorite: bool,
    pub notes: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub games: Vec<String>,
    pub edit: Edit,
}
