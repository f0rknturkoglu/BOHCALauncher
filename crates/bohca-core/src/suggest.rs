//! "What should I play?": picks from the person's own library, by the time they have.
//! Nothing leaves the computer and nothing is learned beyond what the library shows.

use crate::{Game, edits::Status};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
};

const HOUR: i64 = 3600;
const DAY: i64 = 24 * HOUR;

/// How long finishing the game may take.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FreeTime {
    Evening,
    Weekend,
    Weeks,
    #[default]
    Any,
}

impl FreeTime {
    pub const ALL: [Self; 4] = [Self::Evening, Self::Weekend, Self::Weeks, Self::Any];

    pub fn hours(self) -> Option<i64> {
        match self {
            Self::Evening => Some(5),
            Self::Weekend => Some(15),
            Self::Weeks => Some(40),
            Self::Any => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wish {
    pub time: FreeTime,
    pub installed: bool,
    pub never_played: bool,
}

/// Why a game was picked, the strongest first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    Playing,
    Backlog,
    /// Seconds until the main story ends.
    Left(i64),
    /// Seconds the main story takes.
    Length(i64),
    YourRating(u8),
    Critics(u8),
    Favorite,
    Genre(String),
    /// Days since it was played last.
    LongAgo(i64),
    NeverPlayed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pick {
    pub index: usize,
    pub reasons: Vec<Reason>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picks {
    pub games: Vec<Pick>,
    /// Games left out only because nobody knows how long they take.
    pub unknown_length: usize,
}

/// The fitting games, best first. The same `seed` gives the same order; another one
/// shuffles games that suit about equally well.
pub fn suggest<'a>(
    games: impl Iterator<Item = (usize, &'a Game)> + Clone,
    wish: Wish,
    now: i64,
    seed: u64,
) -> Picks {
    let liked = liked_genres(games.clone().map(|(_, game)| game));
    let mut unknown_length = 0;
    let mut scored: Vec<(i64, Pick)> = games
        .filter(|(_, game)| {
            !game.status.is_some_and(Status::is_over)
                && (!wish.installed || game.installed())
                && (!wish.never_played || !was_played(game))
        })
        .filter(|(_, game)| match (wish.time.hours(), left(game)) {
            (None, _) => true,
            (Some(hours), Some(left)) => left > 0 && left <= hours * HOUR,
            (Some(_), None) => {
                unknown_length += 1;
                false
            }
        })
        .map(|(index, game)| {
            let (score, reasons) = weigh(game, &liked, now);
            let mut chance = DefaultHasher::new();
            (seed, &game.id).hash(&mut chance);
            let chance = i64::try_from(chance.finish() % 24).unwrap_or(0);
            (score + chance, Pick { index, reasons })
        })
        .collect();
    scored.sort_by_key(|(score, pick)| (-score, pick.index));
    Picks {
        games: scored.into_iter().map(|(_, pick)| pick).collect(),
        unknown_length,
    }
}

fn was_played(game: &Game) -> bool {
    game.last_played.is_some() || game.playtime_seconds() > 0
}

/// Seconds until the main story ends; none or less when it should be over by now.
fn left(game: &Game) -> Option<i64> {
    (game.main_story_seconds()).map(|story| story - game.playtime_seconds())
}

/// The genres most of the playtime went to.
fn liked_genres<'a>(games: impl Iterator<Item = &'a Game>) -> Vec<String> {
    let mut played: HashMap<String, i64> = HashMap::new();
    for game in games {
        let seconds = game.playtime_seconds();
        if seconds > 0 {
            for genre in game.genres() {
                *played.entry(genre.to_owned()).or_default() += seconds;
            }
        }
    }
    let mut genres: Vec<(String, i64)> = (played.into_iter())
        .filter(|(_, seconds)| *seconds >= 5 * HOUR)
        .collect();
    genres.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    genres.into_iter().take(3).map(|(genre, _)| genre).collect()
}

fn weigh(game: &Game, liked: &[String], now: i64) -> (i64, Vec<Reason>) {
    let mut found: Vec<(i64, Reason)> = Vec::new();
    let played = was_played(game);
    let left = left(game);
    match game.status {
        Some(Status::Playing) => found.push((30, Reason::Playing)),
        Some(Status::Backlog) => found.push((28, Reason::Backlog)),
        _ => {}
    }
    match left {
        Some(left) if played && left > 0 => found.push((8, Reason::Left(left))),
        Some(left) if left > 0 => found.push((4, Reason::Length(left))),
        _ => {}
    }
    let mut score = 0;
    match game.rating() {
        Some(rating) if rating >= 7 => {
            found.push((i64::from(rating) * 2, Reason::YourRating(rating)));
        }
        Some(rating) if rating <= 4 => score -= 40,
        _ => {}
    }
    let critics = (game.metadata.get("rating"))
        .and_then(|value| value.trim().parse::<u8>().ok())
        .filter(|score| (1..=100).contains(score));
    if let Some(critics) = critics {
        if critics >= 75 {
            found.push((i64::from(critics - 70) / 2, Reason::Critics(critics)));
        } else if critics < 55 {
            score -= 10;
        }
    }
    if game.favorite {
        found.push((12, Reason::Favorite));
    }
    if let Some(genre) = game.genres().find(|genre| liked.iter().any(|l| l == genre)) {
        found.push((10, Reason::Genre(genre.to_owned())));
    }
    if !played {
        found.push((9, Reason::NeverPlayed));
    } else if let Some(last) = game.last_played {
        let days = (now - last) / DAY;
        if days >= 60 {
            found.push((6, Reason::LongAgo(days)));
        }
    }
    if game.installed() {
        score += 10;
    }
    // The story should be over by now, though nobody said so.
    if left.is_some_and(|left| left <= 0) && game.status != Some(Status::Playing) {
        score -= 25;
    }
    // Tools and launchers in a store library come without any details.
    if left.is_none() && game.genres().next().is_none() && game.description.trim().is_empty() {
        score -= 30;
    }
    found.sort_by_key(|(weight, _)| -weight);
    score += found.iter().map(|(weight, _)| weight).sum::<i64>();
    (score, found.into_iter().map(|(_, reason)| reason).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CompletionStyle;

    const NOW: i64 = 1_800_000_000;

    fn game(id: &str, change: impl FnOnce(&mut Game)) -> Result<Game, serde_json::Error> {
        let mut game: Game = serde_json::from_value(serde_json::json!({
            "id": id, "title": id, "sort_title": id, "favorite": false, "tags": [],
            "records": [], "profiles": [], "description": "A game", "artwork": null,
            "thumbnail": null, "observed_seconds": 0, "last_played": null,
            "title_locked": false,
        }))?;
        change(&mut game);
        Ok(game)
    }

    fn takes(game: &mut Game, hours: i64) {
        game.completion_times.push(crate::CompletionTime {
            style: CompletionStyle::MainStory,
            seconds: hours * HOUR,
            source: "manual".into(),
            source_url: None,
            confidence: "manual".into(),
            provided_by: "test".into(),
            updated_at: NOW,
        });
    }

    fn ids<'a>(picks: &Picks, games: &'a [Game]) -> Vec<&'a str> {
        (picks.games.iter())
            .map(|pick| games[pick.index].id.as_str())
            .collect()
    }

    #[test]
    fn time_left_counts_what_was_played() -> Result<(), serde_json::Error> {
        let games = [
            game("short", |g| takes(g, 4))?,
            game("long", |g| takes(g, 60))?,
            game("nearly done", |g| {
                takes(g, 30);
                g.observed_seconds = 27 * HOUR;
            })?,
            game("unknown", |_| {})?,
        ];
        let wish = Wish {
            time: FreeTime::Evening,
            ..Wish::default()
        };
        let picks = suggest(games.iter().enumerate(), wish, NOW, 1);
        let mut found = ids(&picks, &games);
        found.sort_unstable();
        assert_eq!(found, ["nearly done", "short"]);
        assert_eq!(picks.unknown_length, 1);
        let nearly = picks.games.iter().find(|pick| pick.index == 2);
        assert!(nearly.is_some_and(|pick| pick.reasons.contains(&Reason::Left(3 * HOUR))));
        let any = suggest(games.iter().enumerate(), Wish::default(), NOW, 1);
        assert_eq!((any.games.len(), any.unknown_length), (4, 0));
        Ok(())
    }

    #[test]
    fn what_is_over_is_not_suggested_and_plans_come_first() -> Result<(), serde_json::Error> {
        let games = [
            game("done", |g| g.status = Some(Status::Completed))?,
            game("dropped", |g| g.status = Some(Status::Dropped))?,
            game("plain", |_| {})?,
            game("planned", |g| {
                g.status = Some(Status::Backlog);
                g.favorite = true;
            })?,
            game("disliked", |g| {
                g.metadata.insert("user_rating".into(), "2".into());
            })?,
        ];
        for seed in 0..20 {
            let picks = suggest(games.iter().enumerate(), Wish::default(), NOW, seed);
            let found = ids(&picks, &games);
            assert_eq!(found.first(), Some(&"planned"));
            assert_eq!(found.last(), Some(&"disliked"));
            assert_eq!(found.len(), 3);
            assert_eq!(picks.games[0].reasons[0], Reason::Backlog);
        }
        Ok(())
    }

    #[test]
    fn wishes_are_kept_and_another_seed_changes_the_order() -> Result<(), serde_json::Error> {
        let mut games = Vec::new();
        for number in 0..12 {
            games.push(game(&format!("g{number}"), |g| {
                if number % 2 == 0 {
                    g.last_played = Some(NOW - 90 * DAY);
                }
            })?);
        }
        let fresh = Wish {
            never_played: true,
            ..Wish::default()
        };
        let picks = suggest(games.iter().enumerate(), fresh, NOW, 1);
        assert_eq!(picks.games.len(), 6);
        assert!(picks.games.iter().all(|pick| pick.index % 2 == 1));
        let again = suggest(games.iter().enumerate(), fresh, NOW, 1);
        assert_eq!(picks, again);
        assert!((2..20).any(|seed| {
            suggest(games.iter().enumerate(), fresh, NOW, seed).games[0].index
                != picks.games[0].index
        }));
        let installed = Wish {
            installed: true,
            ..Wish::default()
        };
        let none = suggest(games.iter().enumerate(), installed, NOW, 1);
        assert!(none.games.is_empty());
        Ok(())
    }
}
