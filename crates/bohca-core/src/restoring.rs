//! What a library from a backup would change, told before it takes the place of this one.
use crate::{Game, edits::FINISHED_ON, t};
use std::collections::{BTreeSet, HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Title,
    Status,
    Favorite,
    Collections,
    Rating,
    Notes,
    Finished,
    Playtime,
}

impl Part {
    pub fn label(self) -> &'static str {
        match self {
            Self::Title => t!("common.title"),
            Self::Status => t!("common.status"),
            Self::Favorite => t!("common.favorite"),
            Self::Collections => t!("sidebar.collections"),
            Self::Rating => t!("listing.your_rating"),
            Self::Notes => t!("overlay.tab_notes"),
            Self::Finished => t!("goal.finished_on"),
            Self::Playtime => t!("common.playtime"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub games_now: usize,
    pub games_then: usize,
    /// Titles that only this library has.
    pub gone: Vec<String>,
    /// Titles that only the backup has.
    pub back: Vec<String>,
    /// What the person set or played, by title.
    pub edited: Vec<(String, Vec<Part>)>,
    /// How many seconds of play the backup does not know.
    pub played_less: i64,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.gone.is_empty() && self.back.is_empty() && self.edited.is_empty()
    }
}

fn parts(now: &Game, then: &Game) -> Vec<Part> {
    let tags = |game: &Game| game.tags.iter().cloned().collect::<BTreeSet<_>>();
    let day = |game: &Game| game.metadata.get(FINISHED_ON).cloned();
    [
        // A store may write a name anew; only one's own counts.
        (
            (now.title_locked || then.title_locked) && now.title != then.title,
            Part::Title,
        ),
        (now.status != then.status, Part::Status),
        (now.favorite != then.favorite, Part::Favorite),
        (tags(now) != tags(then), Part::Collections),
        (now.rating() != then.rating(), Part::Rating),
        (now.notes != then.notes, Part::Notes),
        (
            now.finished_on != then.finished_on || day(now) != day(then),
            Part::Finished,
        ),
        // Less than a minute is no difference that anybody sees.
        (
            (now.playtime_seconds() - then.playtime_seconds()).abs() >= 60,
            Part::Playtime,
        ),
    ]
    .into_iter()
    .filter_map(|(differs, part)| differs.then_some(part))
    .collect()
}

pub fn compare(now: &[Game], then: &[Game]) -> Changes {
    let by_id: HashMap<&str, &Game> = then.iter().map(|game| (game.id.as_str(), game)).collect();
    // A game that was merged or taken apart meanwhile is found by its copies.
    let by_copy: HashMap<_, &Game> = (then.iter())
        .flat_map(|game| {
            (game.records.iter())
                .map(move |record| ((record.source, record.source_id.as_str()), game))
        })
        .collect();
    let mut known = HashSet::new();
    let mut changes = Changes {
        games_now: now.len(),
        games_then: then.len(),
        ..Default::default()
    };
    for game in now {
        let same = by_id.get(game.id.as_str()).or_else(|| {
            (game.records.iter())
                .find_map(|record| by_copy.get(&(record.source, record.source_id.as_str())))
        });
        let Some(same) = same else {
            changes.gone.push(game.title.clone());
            continue;
        };
        known.insert(same.id.as_str());
        let parts = parts(game, same);
        changes.played_less += (game.playtime_seconds() - same.playtime_seconds()).max(0);
        if !parts.is_empty() {
            changes.edited.push((game.title.clone(), parts));
        }
    }
    changes.back = (then.iter())
        .filter(|game| !known.contains(game.id.as_str()))
        .map(|game| game.title.clone())
        .collect();
    changes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edits::Status;

    fn game(id: &str) -> Game {
        Game {
            id: id.into(),
            title: id.to_uppercase(),
            ..Default::default()
        }
    }

    #[test]
    fn says_what_would_go_come_back_and_change() {
        let now = [
            game("new"),
            Game {
                status: Some(Status::Completed),
                tags: vec!["b".into(), "a".into()],
                observed_seconds: 7_200,
                ..game("same")
            },
        ];
        let then = [
            Game {
                tags: vec!["a".into(), "b".into()],
                observed_seconds: 3_600,
                ..game("same")
            },
            game("old"),
        ];
        let changes = compare(&now, &then);
        assert_eq!(changes.gone, ["NEW"]);
        assert_eq!(changes.back, ["OLD"]);
        assert_eq!(
            changes.edited,
            [("SAME".to_owned(), vec![Part::Status, Part::Playtime])]
        );
        assert_eq!(changes.played_less, 3_600);
        assert!(compare(&now, &now).is_empty());
    }
}
