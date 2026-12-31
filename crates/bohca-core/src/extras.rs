//! Stores also list what belongs to a game: soundtracks, art books, additions, editors. They are
//! kept apart from the games, never removed.
use crate::{CatalogRecord, Game, Source, search::plain_words};

/// What stores call things that nobody plays by themselves.
const KINDS: [&str; 7] = [
    "dlc",
    "soundtrack",
    "book",
    "comic",
    "assets",
    "game_mod",
    "physical_game",
];

/// How the names of such things end, with how many words have to come before.
const ENDINGS: [(&str, usize); 15] = [
    ("soundtrack", 1),
    ("ost", 1),
    ("artbook", 1),
    ("art book", 1),
    ("digital comic", 1),
    ("wallpaper", 1),
    ("season pass", 1),
    ("expansion pack", 1),
    ("resource archiver", 1),
    ("public testing", 1),
    ("ptr", 1),
    ("tech beta", 1),
    ("common redistributables", 0),
    ("editor", 2),
    ("content", 2),
];

impl CatalogRecord {
    fn is_extra(&self) -> bool {
        // What is on this PC or was played is something to play, whatever it is called.
        if self.installed
            || self.imported_playtime_seconds.is_some_and(|time| time > 0)
            || matches!(self.source, Source::Manual | Source::Emulated)
        {
            return false;
        }
        let kind = self.identities.get("content_type").map(String::as_str);
        kind.is_some_and(|kind| KINDS.contains(&kind)) || is_named_like_an_extra(&self.title)
    }
}

fn is_named_like_an_extra(title: &str) -> bool {
    // A game together with its addition: "Besiege + The Splintered Sea DLC".
    if title.contains(" + ") {
        return false;
    }
    if title.to_lowercase().ends_with(" - content") {
        return true;
    }
    let plain = plain_words(title);
    let words: Vec<&str> = plain.split_whitespace().collect();
    ENDINGS.iter().any(|(ending, before)| {
        let ending: Vec<&str> = ending.split(' ').collect();
        words.ends_with(&ending) && words.len() >= ending.len() + before
    })
}

impl Game {
    /// Whether this only belongs to a game. Whoever plays it, marks it or gives it a status
    /// says that it is one.
    pub fn is_extra(&self) -> bool {
        !self.records.is_empty()
            && !self.favorite
            && self.status.is_none()
            && self.last_played.is_none()
            && self.records.iter().all(CatalogRecord::is_extra)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_belongs_to_a_game_is_known_by_its_name() {
        for name in [
            "Blasphemous - OST",
            "Blasphemous - Content",
            "DEATH STRANDING DIGITAL SOUNDTRACK",
            "Observer: System Redux Art Book",
            "SELECTIONS OF TITAN ART BOOK",
            "HD Wallpaper",
            "Football Manager 2023 Pre-Game Editor",
            "Football Manager 2022 Resource Archiver",
            "Chivalry 2 - Public Testing",
            "MythForce PTR",
            "Mortal Shell Tech Beta",
            "The Forgotten City Content",
            "Steamworks Common Redistributables",
            "Wolfenstein® II: The Freedom Chronicles Season Pass",
        ] {
            assert!(is_named_like_an_extra(name), "{name}");
        }
        for name in [
            "Wallpaper Engine",
            "El Ninja (Beta)",
            "Next Up Hero Beta",
            "XCOM: Enemy Unknown Complete Pack",
            "Marc Eckō's Getting Up: Contents Under Pressure",
            "Besiege + The Splintered Sea DLC",
            "Talisman: Prologue",
            "Ghost",
            "Content",
            "Lost",
        ] {
            assert!(!is_named_like_an_extra(name), "{name}");
        }
    }
}
