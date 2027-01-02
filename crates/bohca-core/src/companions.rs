//! Programs that are opened together with games.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, path::PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Companion {
    pub id: String,
    pub name: String,
    pub program: PathBuf,
    /// As it would stand behind the program in a shortcut.
    pub arguments: String,
    /// Asks it to close when the game is over, if BOHCA opened it.
    pub close_after: bool,
    pub every_game: bool,
    /// The games it goes with, if not with every one.
    pub games: BTreeSet<String>,
}

impl Companion {
    pub fn goes_with(&self, game: &str) -> bool {
        self.every_game || self.games.contains(game)
    }

    /// Without any game it would only lie in the list.
    pub fn is_used(&self) -> bool {
        self.every_game || !self.games.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_companion_goes_with_its_games_or_with_all() {
        let mut companion = Companion::default();
        assert!(!companion.is_used() && !companion.goes_with("a"));
        companion.games.insert("a".into());
        assert!(companion.is_used() && companion.goes_with("a") && !companion.goes_with("b"));
        companion.every_game = true;
        assert!(companion.goes_with("b"));
    }
}
