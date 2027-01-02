//! What the bell keeps: things that happened while nobody may have looked.
use crate::t;
use serde::{Deserialize, Serialize};

/// Older ones make room for new ones.
pub const MOST_KEPT: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoticeKind {
    Achievement,
    /// A wished game became cheaper.
    Deal,
    /// Something was done with an installed game, or can be.
    Game,
    /// A clip of a game was saved.
    Clip,
    /// The library grew or was filled in.
    Library,
    SignIn,
    Problem,
}

impl NoticeKind {
    /// Those that the person can do without.
    pub const NEWS: [Self; 5] = [
        Self::Achievement,
        Self::Deal,
        Self::Game,
        Self::Clip,
        Self::Library,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Achievement => t!("achievements.achievements"),
            Self::Deal => t!("notices.deals"),
            Self::Game => t!("notices.games"),
            Self::Clip => t!("notices.clips"),
            Self::Library => t!("notices.library"),
            Self::SignIn => t!("sources.sign_in"),
            Self::Problem => t!("notices.problems"),
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Achievement => "achievement",
            Self::Deal => "deal",
            Self::Game => "game",
            Self::Clip => "clip",
            Self::Library => "library",
            Self::SignIn => "sign_in",
            Self::Problem => "problem",
        }
    }
    pub fn from_key(key: &str) -> Option<Self> {
        [
            Self::Achievement,
            Self::Deal,
            Self::Game,
            Self::Clip,
            Self::Library,
            Self::SignIn,
            Self::Problem,
        ]
        .into_iter()
        .find(|kind| kind.key() == key)
    }
    /// Whether the person has to do something about it.
    pub fn is_alarm(self) -> bool {
        matches!(self, Self::SignIn | Self::Problem)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub id: i64,
    pub kind: NoticeKind,
    pub text: String,
    pub game: Option<String>,
    pub key: Option<String>,
    pub at: i64,
    pub read: bool,
}

/// One that is not kept yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewNotice {
    pub kind: NoticeKind,
    pub text: String,
    pub game: Option<String>,
    /// Only one of the same key is kept.
    pub key: Option<String>,
}

impl NewNotice {
    pub fn new(kind: NoticeKind, text: impl Into<String>) -> Self {
        Self {
            kind,
            text: text.into(),
            game: None,
            key: None,
        }
    }
    pub fn about(mut self, game: Option<String>) -> Self {
        self.game = game;
        self
    }
    /// The same problem again is not a second entry.
    pub fn problem(text: impl Into<String>) -> Self {
        let text = text.into();
        Self {
            key: Some(format!("problem:{text}")),
            ..Self::new(NoticeKind::Problem, text)
        }
    }
    pub fn sign_in(connection: &str, text: impl Into<String>) -> Self {
        Self {
            key: Some(sign_in_key(connection)),
            ..Self::new(NoticeKind::SignIn, text)
        }
    }
}

pub fn sign_in_key(connection: &str) -> String {
    format!("sign_in:{connection}")
}
