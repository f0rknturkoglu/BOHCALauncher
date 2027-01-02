//! What several PCs of one person tell each other about their libraries, and which of two
//! different values counts.
//!
//! Every PC writes all it knows, never only what it changed. So the files of the others can
//! arrive late, twice or in any order, and everybody still ends up with the same.
use serde::{Deserialize, Serialize};

/// A PC that writes something older ones would misread uses a higher number.
pub const FORMAT: u32 = 1;
/// Values from before a PC took part. Nobody knows when they were entered.
pub const FROM_BEFORE: i64 = 1;
/// Room for notes from several PCs that were put together.
const LONGEST_VALUE: usize = 256 * 1024;
/// The year 5138. A clock that is wrong by more is not believed.
const LAST_STAMP: i64 = 100_000_000_000_000;
const NOTES: &str = "notes";

/// The fields of a game that belong to the person and not to the PC or a store.
pub const OVERRIDES: [&str; 14] = [
    "status",
    crate::edits::FINISHED_ON,
    NOTES,
    "hidden",
    "title",
    "description",
    "genres",
    "platforms",
    "developers",
    "publishers",
    "release_date",
    "rating",
    "user_rating",
    "trailer_url",
];
pub const FAVORITE: &str = "favorite";
pub const TAG: &str = "tag:";
pub const TIME: &str = "time:";
pub const COLLECTION: &str = "collection:";
pub const FILTER: &str = "filter:";
/// A game on the wish list, with the shop and its number there.
pub const WISH: &str = "wish:";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pc {
    pub id: String,
    pub name: String,
}

/// One field of one store copy, or of the library if `copy` is empty.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Value {
    /// The store and its id, such as `steam:440`. It is the same on every PC.
    pub copy: String,
    pub field: String,
    /// Nothing means that the person took it away.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// Milliseconds since 1970, or `FROM_BEFORE`. Always more than that of the value before.
    pub stamp: i64,
    /// The PC it was entered on.
    pub pc: String,
}

/// Time that a PC counted.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub copies: Vec<String>,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    pub seconds: i64,
    #[serde(default)]
    pub idle: i64,
}

/// Saves of one game that a PC put into the shared folder.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedSaves {
    /// The name of the encrypted file.
    pub file: String,
    pub copies: Vec<String>,
    pub title: String,
    pub made_at: i64,
    /// When the game last wrote one of them.
    pub changed_at: i64,
    pub files: usize,
    pub bytes: u64,
    /// The same for the same files, wherever they are.
    pub digest: String,
}

/// All that one PC knows.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shared {
    pub format: u32,
    pub pc: Pc,
    pub values: Vec<Value>,
    pub sessions: Vec<Session>,
    /// Only the PC's own.
    #[serde(default)]
    pub saves: Vec<SharedSaves>,
}

impl Value {
    /// Whether this is something this version understands and can use.
    pub fn is_sound(&self) -> bool {
        let known = if self.copy.is_empty() {
            [COLLECTION, FILTER, WISH]
                .iter()
                .any(|kind| named(&self.field, kind))
        } else {
            self.field == FAVORITE
                || OVERRIDES.contains(&self.field.as_str())
                || named(&self.field, TAG)
                || named(&self.field, TIME)
        };
        known
            && self.copy.len() <= 600
            && self.field.len() <= 600
            && (FROM_BEFORE..LAST_STAMP).contains(&self.stamp)
            && !self.pc.is_empty()
            && self.pc.len() <= 64
            && (self.value.as_ref()).is_none_or(|v| v.len() <= LONGEST_VALUE)
    }

    /// The one that counts of two values of the same field. It does not matter who asks or in
    /// which order. Notes from before the PCs knew each other are put together, not lost.
    pub fn or(self, other: Self) -> Self {
        if self.field == NOTES
            && self.stamp < 1000
            && other.stamp < 1000
            && let (Some(a), Some(b)) = (&self.value, &other.value)
            && a != b
        {
            let (first, second) = if a < b { (a, b) } else { (b, a) };
            let stamp = self.stamp.max(other.stamp);
            let (value, stamp) = if first.contains(second.as_str()) {
                (first.clone(), stamp)
            } else if second.contains(first.as_str()) {
                (second.clone(), stamp)
            } else {
                (format!("{first}\n\n{second}"), stamp + 1)
            };
            if value.len() <= LONGEST_VALUE {
                return Self {
                    pc: self.pc.clone().max(other.pc.clone()),
                    value: Some(value),
                    stamp,
                    ..self
                };
            }
        }
        let rank = |v: &Self| (v.stamp, v.pc.clone(), v.value.clone());
        if rank(&other) > rank(&self) {
            other
        } else {
            self
        }
    }
}

impl Session {
    pub fn is_sound(&self) -> bool {
        const YEAR: i64 = 366 * 86_400;
        uuid::Uuid::parse_str(&self.id).is_ok()
            && !self.copies.is_empty()
            && self.started_at > 0
            && (1..=YEAR).contains(&self.seconds)
            && (0..=self.seconds).contains(&self.idle)
            && self.ended_at.is_none_or(|at| at >= self.started_at)
    }
}

fn named(field: &str, kind: &str) -> bool {
    field
        .strip_prefix(kind)
        .is_some_and(|name| !name.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(field: &str, value: Option<&str>, stamp: i64, pc: &str) -> Value {
        Value {
            copy: "steam:1".into(),
            field: field.into(),
            value: value.map(str::to_owned),
            stamp,
            pc: pc.into(),
        }
    }

    #[test]
    fn the_newer_value_counts_whoever_asks() {
        let old = value("status", Some("playing"), 5000, "b");
        let new = value("status", None, 6000, "a");
        assert_eq!(old.clone().or(new.clone()), new);
        assert_eq!(new.clone().or(old), new);
        let same_time = value("status", Some("completed"), 6000, "b");
        assert_eq!(new.clone().or(same_time.clone()), same_time);
        assert_eq!(same_time.clone().or(new), same_time);
    }

    #[test]
    fn notes_from_before_are_put_together_and_later_ones_replace_them() {
        let a = value(NOTES, Some("Finish the tower"), FROM_BEFORE, "a");
        let b = value(NOTES, Some("Ask Ada"), FROM_BEFORE, "b");
        let both = a.clone().or(b.clone());
        assert_eq!(both.value.as_deref(), Some("Ask Ada\n\nFinish the tower"));
        assert_eq!(both, b.clone().or(a.clone()));
        // Hearing one of them again changes nothing.
        assert_eq!(both.clone().or(a), both);
        assert_eq!(b.or(both.clone()), both);
        let later = value(NOTES, Some("Done"), 5000, "a");
        assert_eq!(both.or(later.clone()), later);
    }

    #[test]
    fn only_known_and_possible_things_are_accepted() {
        assert!(value("tag:RPG", Some("1"), 5, "a").is_sound());
        assert!(!value("tag:", Some("1"), 5, "a").is_sound());
        assert!(!value("install_path", Some("C:\\"), 5, "a").is_sound());
        assert!(!value("status", None, 0, "a").is_sound());
        let mut session = Session {
            id: "6f1c1f0e-4b5e-4f0c-9d3f-0a4f6c1b2d3e".into(),
            copies: vec!["steam:1".into()],
            started_at: 100,
            ended_at: Some(400),
            seconds: 300,
            idle: 20,
        };
        assert!(session.is_sound());
        session.idle = 301;
        assert!(!session.is_sound());
    }
}
