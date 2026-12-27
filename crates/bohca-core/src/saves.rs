//! What is known about where a game keeps its saves.
use serde::{Deserialize, Serialize};

/// One place, as a path with placeholders such as `<winDocuments>` and with wildcards.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SaveRule {
    pub path: String,
    /// Only for copies from this store, named as in the Ludusavi manifest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct GameSaves {
    /// Every name the game is known by, reduced by [`title_key`].
    pub titles: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steam: Vec<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gog: Vec<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<SaveRule>,
    /// Some or all saves lie in the Windows registry.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub registry: bool,
}

/// Reduces a title to its letters and digits, so that punctuation and ™ do not matter.
pub fn title_key(title: &str) -> String {
    title
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
