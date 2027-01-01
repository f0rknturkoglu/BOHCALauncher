//! Collections that fill themselves with every game their rules fit.

use crate::{
    CompletionStyle, Game, Source,
    edits::Status,
    emulation::Platform,
    facts::{PlayMode, Voice},
};
use serde::{Deserialize, Serialize};

const HOUR: i64 = 3600;
const DAY: i64 = 24 * HOUR;

/// One thing asked of a game. A side that turns the question around (`is`, `over`,
/// `within`) keeps it one kind of rule instead of two.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "about", rename_all = "snake_case")]
pub enum Rule {
    Store {
        store: Source,
        is: bool,
    },
    Console {
        console: Platform,
        is: bool,
    },
    Tag {
        tag: String,
        is: bool,
    },
    Genre {
        genre: String,
        is: bool,
    },
    /// `None` asks for games without a status.
    Status {
        status: Option<Status>,
        is: bool,
    },
    Installed {
        is: bool,
    },
    Favorite {
        is: bool,
    },
    Played {
        is: bool,
    },
    Playtime {
        over: bool,
        hours: u32,
    },
    /// Games never played count as not played within any time.
    LastPlayed {
        within: bool,
        days: u32,
    },
    /// The main story. Games without a known time never fit.
    TimeToBeat {
        over: bool,
        hours: u32,
    },
    /// The person's own rating, 1 to 10. Unrated games never fit.
    Rating {
        over: bool,
        rating: u8,
    },
    /// Games of which nobody told the languages never fit.
    Language {
        language: String,
        voice: Voice,
        is: bool,
    },
    /// Games of which nobody told how they are played never fit.
    Mode {
        mode: PlayMode,
        is: bool,
    },
    /// A kind of game by a part of its genres, as each store writes them in its own way.
    Kind {
        part: String,
        is: bool,
    },
    Series {
        name: String,
        is: bool,
    },
    /// Games whose size is not known, or that are not installed, never fit.
    Size {
        over: bool,
        gb: u32,
    },
    /// A user-defined custom field. Empty `value` checks whether the field is set.
    CustomField {
        field: String,
        value: String,
        is: bool,
    },
    /// Written by a newer BOHCA. It is left out, so that the settings stay readable.
    #[serde(other)]
    Unknown,
}

impl Rule {
    pub fn accepts(&self, game: &Game, now: i64) -> bool {
        match self {
            Self::Store { store, is } => game.records.iter().any(|r| r.source == *store) == *is,
            Self::Console { console, is } => (game.console() == Some(*console)) == *is,
            Self::Tag { tag, is } => game.tags.contains(tag) == *is,
            Self::Genre { genre, is } => game.genres().any(|g| same_word(g, genre)) == *is,
            Self::Status { status, is } => (game.status == *status) == *is,
            Self::Installed { is } => game.installed() == *is,
            Self::Favorite { is } => game.favorite == *is,
            Self::Played { is } => {
                (game.last_played.is_some() || game.playtime_seconds() > 0) == *is
            }
            Self::Playtime { over, hours } => {
                fits(*over, game.playtime_seconds(), i64::from(*hours) * HOUR)
            }
            Self::LastPlayed { within, days } => {
                game.last_played
                    .is_some_and(|at| now - at <= i64::from(*days) * DAY)
                    == *within
            }
            Self::TimeToBeat { over, hours } => game
                .main_story_seconds()
                .is_some_and(|seconds| fits(*over, seconds, i64::from(*hours) * HOUR)),
            Self::Rating { over, rating } => game
                .rating()
                .is_some_and(|own| fits(*over, i64::from(own), i64::from(*rating))),
            Self::Language {
                language,
                voice,
                is,
            } => game.speaks(language, *voice) == Some(*is),
            Self::Mode { mode, is } => game.is_played(*mode) == Some(*is),
            Self::Kind { part, is } => {
                let part = part.to_lowercase();
                game.genres().any(|g| g.to_lowercase().contains(&part)) == *is
            }
            Self::Series { name, is } => {
                game.series().is_some_and(|own| same_word(own, name)) == *is
            }
            Self::Size { over, gb } => game
                .size_on_disk()
                .and_then(|size| i64::try_from(size).ok())
                .is_some_and(|size| fits(*over, size, i64::from(*gb) << 30)),
            Self::CustomField { field, value, is } => {
                let wanted = value.trim();
                let matches = if wanted.is_empty() {
                    game.custom_field(field).is_some()
                } else {
                    game.custom_field(field)
                        .is_some_and(|actual| same_word(actual, wanted))
                };
                matches == *is
            }
            Self::Unknown => false,
        }
    }

    /// Whether everything it needs was chosen.
    pub fn is_complete(&self) -> bool {
        match self {
            Self::Tag { tag: name, .. }
            | Self::Genre { genre: name, .. }
            | Self::Kind { part: name, .. }
            | Self::Series { name, .. }
            | Self::CustomField { field: name, .. } => !name.trim().is_empty(),
            Self::Unknown => false,
            _ => true,
        }
    }
}

/// Both sides include the limit itself: "at least 10" and "at most 10".
fn fits(over: bool, value: i64, limit: i64) -> bool {
    if over { value >= limit } else { value <= limit }
}

fn same_word(a: &str, b: &str) -> bool {
    a == b || a.to_lowercase() == b.to_lowercase()
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SmartCollection {
    pub id: u32,
    pub name: String,
    /// One fitting rule is enough; otherwise all of them have to fit.
    pub any: bool,
    pub rules: Vec<Rule>,
}

impl SmartCollection {
    /// A collection without rules is empty, not the whole library.
    pub fn accepts(&self, game: &Game, now: i64) -> bool {
        let mut rules = self.rules.iter().filter(|r| r.is_complete()).peekable();
        if rules.peek().is_none() {
            return false;
        }
        if self.any {
            rules.any(|rule| rule.accepts(game, now))
        } else {
            rules.all(|rule| rule.accepts(game, now))
        }
    }

    /// Follows a tag to its new name. Returns whether a rule asked for it.
    pub fn rename_tag(&mut self, from: &str, to: &str) -> bool {
        let mut changed = false;
        for rule in &mut self.rules {
            if let Rule::Tag { tag, .. } = rule
                && tag == from
            {
                *tag = to.to_owned();
                changed = true;
            }
        }
        changed
    }
}

impl Game {
    /// The store and BOHCA often counted the same hours, so they are never added up.
    pub fn playtime_seconds(&self) -> i64 {
        let imported = self
            .records
            .iter()
            .filter_map(|r| r.imported_playtime_seconds)
            .max()
            .unwrap_or(0);
        self.observed_seconds.max(imported)
    }

    pub fn main_story_seconds(&self) -> Option<i64> {
        self.completion_times
            .iter()
            .find(|t| t.style == CompletionStyle::MainStory && t.seconds > 0)
            .map(|t| t.seconds)
    }

    /// The person's own rating, 1 to 10.
    pub fn rating(&self) -> Option<u8> {
        self.metadata
            .get("user_rating")
            .and_then(|v| v.parse().ok())
            .filter(|rating| *rating > 0)
    }

    pub fn genres(&self) -> impl Iterator<Item = &str> {
        self.metadata
            .get("genres")
            .map(String::as_str)
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|genre| !genre.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    fn game() -> serde_json::Result<Game> {
        let mut game: Game = serde_json::from_str(
            r#"{"id":"a","title":"A","sort_title":"a","favorite":false,"tags":["Co-op"],
                "records":[{"id":"r","source":"steam","source_id":"1","title":"A",
                    "installed":true,"owned":true,"subscription":false,
                    "imported_playtime_seconds":36000}],
                "profiles":[],"description":"","observed_seconds":7200,"title_locked":false,"status":"backlog",
                "metadata":{"genres":"Action, RPG","user_rating":"8"},
                "completion_times":[{"style":"main_story","seconds":43200,"source":"hltb",
                    "confidence":"confirmed","provided_by":"","updated_at":0}]}"#,
        )?;
        game.last_played = Some(NOW - 10 * DAY);
        Ok(game)
    }

    #[test]
    fn each_rule_and_its_other_side() -> serde_json::Result<()> {
        let game = game()?;
        let tag = |tag: &str, is| Rule::Tag {
            tag: tag.into(),
            is,
        };
        let genre = |genre: &str, is| Rule::Genre {
            genre: genre.into(),
            is,
        };
        let store = |store, is| Rule::Store { store, is };
        let console = |is| Rule::Console {
            console: Platform::Snes,
            is,
        };
        let status = |status, is| Rule::Status { status, is };
        for (rule, fits) in [
            (store(Source::Steam, true), true),
            (store(Source::Steam, false), false),
            (store(Source::Gog, true), false),
            (store(Source::Gog, false), true),
            (console(true), false),
            (console(false), true),
            (tag("Co-op", true), true),
            (tag("Backlog", false), true),
            (genre("rpg", true), true),
            (genre("RPG", false), false),
            (genre("Act", true), false),
            (status(Some(Status::Backlog), true), true),
            (status(Some(Status::Backlog), false), false),
            (status(Some(Status::Dropped), false), true),
            (status(None, true), false),
            (Rule::Installed { is: true }, true),
            (Rule::Installed { is: false }, false),
            (Rule::Favorite { is: false }, true),
            (Rule::Played { is: true }, true),
            (Rule::Played { is: false }, false),
            // The larger of the two counts, and the limit itself fits both sides.
            (
                Rule::Playtime {
                    over: true,
                    hours: 10,
                },
                true,
            ),
            (
                Rule::Playtime {
                    over: false,
                    hours: 10,
                },
                true,
            ),
            (
                Rule::Playtime {
                    over: true,
                    hours: 11,
                },
                false,
            ),
            (
                Rule::LastPlayed {
                    within: true,
                    days: 10,
                },
                true,
            ),
            (
                Rule::LastPlayed {
                    within: true,
                    days: 9,
                },
                false,
            ),
            (
                Rule::LastPlayed {
                    within: false,
                    days: 9,
                },
                true,
            ),
            (
                Rule::TimeToBeat {
                    over: false,
                    hours: 12,
                },
                true,
            ),
            (
                Rule::TimeToBeat {
                    over: false,
                    hours: 11,
                },
                false,
            ),
            (
                Rule::Rating {
                    over: true,
                    rating: 8,
                },
                true,
            ),
            (
                Rule::Rating {
                    over: false,
                    rating: 7,
                },
                false,
            ),
        ] {
            assert_eq!(rule.accepts(&game, NOW), fits, "{rule:?}");
        }
        Ok(())
    }

    #[test]
    fn what_is_not_known_fits_neither_side() -> serde_json::Result<()> {
        let mut unknown = game()?;
        unknown.metadata.clear();
        unknown.completion_times.clear();
        unknown.records.clear();
        unknown.observed_seconds = 0;
        unknown.last_played = None;
        for over in [true, false] {
            assert!(!Rule::TimeToBeat { over, hours: 10 }.accepts(&unknown, NOW));
            assert!(!Rule::Rating { over, rating: 5 }.accepts(&unknown, NOW));
        }
        assert!(
            Rule::LastPlayed {
                within: false,
                days: 30
            }
            .accepts(&unknown, NOW)
        );
        assert!(
            Rule::Playtime {
                over: false,
                hours: 1
            }
            .accepts(&unknown, NOW)
        );
        Ok(())
    }

    #[test]
    fn rules_are_joined_and_unfinished_ones_wait() -> serde_json::Result<()> {
        let game = game()?;
        let mut collection = SmartCollection::default();
        assert!(!collection.accepts(&game, NOW));
        collection.rules = vec![
            Rule::Installed { is: true },
            Rule::Favorite { is: true },
            Rule::Tag {
                tag: " ".into(),
                is: true,
            },
            Rule::Unknown,
        ];
        assert!(!collection.accepts(&game, NOW));
        collection.any = true;
        assert!(collection.accepts(&game, NOW));
        collection.rules.drain(..2);
        assert!(!collection.accepts(&game, NOW));
        Ok(())
    }

    #[test]
    fn a_rule_from_a_newer_version_does_not_break_the_settings() -> serde_json::Result<()> {
        let kept: SmartCollection = serde_json::from_str(
            r#"{"id":3,"name":"Evening","rules":[
                {"about":"time_to_beat","over":false,"hours":5},
                {"about":"weather","sunny":true}]}"#,
        )?;
        let short = Rule::TimeToBeat {
            over: false,
            hours: 5,
        };
        assert_eq!(kept.rules, [short, Rule::Unknown]);
        let again: SmartCollection = serde_json::from_str(&serde_json::to_string(&kept)?)?;
        assert_eq!(again, kept);
        Ok(())
    }

    #[test]
    fn a_renamed_tag_keeps_its_place() {
        let mut collection = SmartCollection {
            rules: vec![Rule::Tag {
                tag: "Co-op".into(),
                is: false,
            }],
            ..SmartCollection::default()
        };
        assert!(!collection.rename_tag("Coop", "Party"));
        assert!(collection.rename_tag("Co-op", "Party"));
        let renamed = Rule::Tag {
            tag: "Party".into(),
            is: false,
        };
        assert_eq!(collection.rules, [renamed]);
    }

    #[test]
    fn custom_field_rule_checks_presence_and_value() -> serde_json::Result<()> {
        let mut game = game()?;
        game.metadata
            .insert("custom.engine".into(), "Godot 4".into());
        assert!(
            Rule::CustomField {
                field: "engine".into(),
                value: String::new(),
                is: true,
            }
            .accepts(&game, NOW)
        );
        assert!(
            Rule::CustomField {
                field: "engine".into(),
                value: "godot 4".into(),
                is: true,
            }
            .accepts(&game, NOW)
        );
        assert!(
            Rule::CustomField {
                field: "engine".into(),
                value: "unity".into(),
                is: false,
            }
            .accepts(&game, NOW)
        );
        assert!(
            Rule::CustomField {
                field: "edition".into(),
                value: String::new(),
                is: false,
            }
            .accepts(&game, NOW)
        );
        assert!(
            !Rule::CustomField {
                field: String::new(),
                value: String::new(),
                is: true,
            }
            .is_complete()
        );
        Ok(())
    }
}
