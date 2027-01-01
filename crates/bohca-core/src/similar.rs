//! Games of the person's own library that resemble one of them: by genre, by the words of their
//! descriptions and by who made them. Nothing is asked of anybody.
use crate::{Game, search::plain_words};
use std::collections::{HashMap, HashSet};

/// What two games are compared by, apart from the library, so that it can be done beside the window.
#[derive(Clone, Debug, Default)]
pub struct Traits {
    id: String,
    name: String,
    series: Option<String>,
    genres: HashSet<String>,
    makers: HashSet<String>,
    description: String,
    critics: f64,
}

/// What the two have in common, the more telling first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Common {
    Maker(String),
    /// As the sources write them.
    Genres(Vec<String>),
    Subject,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Similar {
    pub id: String,
    pub common: Common,
}

/// Below this, only a genre that half of the library has is shared.
const LEAST: f64 = 0.95;
const WORDS_WEIGH: f64 = 5.0;
const MAKER_WEIGHS: f64 = 0.25;
/// Between two that are equally near, the better known one is the better hint.
const CRITICS_WEIGH: f64 = 0.004;
const UNKNOWN_SCORE: f64 = 45.0;

/// Words that say nothing about a game.
const EMPTY_WORDS: [&str; 42] = [
    "game", "games", "this", "that", "with", "your", "from", "they", "have", "will", "which",
    "their", "there", "into", "when", "where", "what", "than", "then", "them", "these", "those",
    "been", "being", "more", "most", "each", "every", "also", "only", "over", "after", "before",
    "between", "through", "while", "about", "other", "some", "player", "players", "world",
];

/// Sources have different names for the same genre.
fn genre(name: &str) -> String {
    let name = name.trim().to_lowercase();
    match name.as_str() {
        "role-playing (rpg)" => "rpg".into(),
        "simulator" => "simulation".into(),
        "sport" => "sports".into(),
        "turn-based strategy (tbs)" => "turn-based strategy".into(),
        "real time strategy (rts)" => "real time strategy".into(),
        _ => name,
    }
}

fn listed(game: &Game, field: &str) -> Vec<String> {
    let all = game.metadata.get(field).map(String::as_str);
    (all.unwrap_or_default().split(','))
        .map(|name| name.trim().to_lowercase())
        .filter(|name| !name.is_empty())
        .collect()
}

/// The beginnings of the telling words, which stand for their other forms too.
fn words(description: &str) -> HashSet<String> {
    let mut in_tag = false;
    let text: String = (description.chars())
        .map(|letter| {
            match letter {
                '<' => in_tag = true,
                '>' => in_tag = false,
                letter if !in_tag && letter.is_alphabetic() => {
                    return letter.to_lowercase().next().unwrap_or(letter);
                }
                _ => {}
            }
            ' '
        })
        .collect();
    (text.split_whitespace())
        .filter(|word| word.chars().count() > 3 && !EMPTY_WORDS.contains(word))
        .map(|word| word.chars().take(6).collect())
        .collect()
}

impl Traits {
    pub fn of(game: &Game) -> Self {
        Self {
            id: game.id.clone(),
            name: plain_words(&game.title),
            series: game.series().map(str::to_lowercase),
            genres: game.genres().map(genre).collect(),
            makers: listed(game, "developers").into_iter().collect(),
            description: game.description.clone(),
            critics: (game.metadata.get("rating"))
                .and_then(|score| score.parse().ok())
                .filter(|score| (0.0..=100.0).contains(score))
                .unwrap_or(UNKNOWN_SCORE),
        }
    }
}

/// How telling each word is: the fewer games have it, the more.
fn weights<'a>(all: impl Iterator<Item = &'a HashSet<String>>) -> HashMap<&'a str, f64> {
    let (mut counts, mut sets) = (HashMap::<&str, f64>::new(), 0.0);
    for set in all {
        sets += 1.0;
        for word in set {
            *counts.entry(word).or_default() += 1.0;
        }
    }
    (counts.into_iter())
        .map(|(word, count)| (word, (sets / count).ln()))
        .collect()
}

/// From 0 for nothing in common to 1 for the same.
fn nearness(a: &HashSet<String>, b: &HashSet<String>, weights: &HashMap<&str, f64>) -> f64 {
    let sum = |words: &mut dyn Iterator<Item = &String>| -> f64 {
        words
            .map(|word| weights.get(word.as_str()).copied().unwrap_or(0.0).powi(2))
            .sum()
    };
    let size = (sum(&mut a.iter()) * sum(&mut b.iter())).sqrt();
    if size > 0.0 {
        sum(&mut a.intersection(b)) / size
    } else {
        0.0
    }
}

/// The games most like the one with this id, the nearest first. Each title comes once, and the
/// parts of the same series are left out: they have their own place.
pub fn similar(games: &[Traits], id: &str, most: usize) -> Vec<Similar> {
    let Some(at) = games.iter().position(|game| game.id == id) else {
        return Vec::new();
    };
    let words: Vec<_> = games.iter().map(|game| words(&game.description)).collect();
    let word_weights = weights(words.iter());
    let genre_weights = weights(games.iter().map(|game| &game.genres));
    let this = &games[at];
    let mut found: Vec<(f64, usize)> = (games.iter().enumerate())
        .filter(|(_, other)| other.name != this.name)
        .filter(|(_, other)| other.series.is_none() || other.series != this.series)
        .filter_map(|(place, other)| {
            let genres = nearness(&this.genres, &other.genres, &genre_weights);
            let subject = nearness(&words[at], &words[place], &word_weights);
            let maker = !this.makers.is_disjoint(&other.makers);
            let near = genres + WORDS_WEIGH * subject + if maker { MAKER_WEIGHS } else { 0.0 };
            (near >= LEAST).then_some((near + CRITICS_WEIGH * other.critics, place))
        })
        .collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut names = HashSet::new();
    (found.into_iter())
        .map(|(_, place)| &games[place])
        .filter(|other| names.insert(other.name.as_str()))
        .take(most)
        .map(|other| Similar {
            id: other.id.clone(),
            common: common(this, other, &genre_weights),
        })
        .collect()
}

fn common(this: &Traits, other: &Traits, weights: &HashMap<&str, f64>) -> Common {
    if let Some(maker) = this.makers.intersection(&other.makers).min() {
        return Common::Maker(maker.clone());
    }
    let mut genres: Vec<&String> = this.genres.intersection(&other.genres).collect();
    let weight = |genre: &str| weights.get(genre).copied().unwrap_or(0.0);
    genres.sort_by(|a, b| weight(b).total_cmp(&weight(a)).then(a.cmp(b)));
    if genres.is_empty() {
        return Common::Subject;
    }
    Common::Genres(genres.into_iter().take(2).cloned().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(id: &str, genres: &[&str], maker: &str, description: &str) -> Traits {
        Traits {
            id: id.into(),
            name: id.into(),
            genres: genres.iter().map(|name| genre(name)).collect(),
            makers: (!maker.is_empty())
                .then(|| maker.to_lowercase())
                .into_iter()
                .collect(),
            description: description.into(),
            critics: UNKNOWN_SCORE,
            ..Traits::default()
        }
    }

    fn library() -> Vec<Traits> {
        let city = "Build a <b>city</b> with roads, trains and taxes.";
        vec![
            game("city", &["Simulator", "Strategy"], "Roads Inc", city),
            game(
                "town",
                &["Simulation", "Strategy"],
                "",
                "Roads and taxes of a small town",
            ),
            game(
                "farm",
                &["Simulation"],
                "Roads Inc",
                "Grow corn and raise cows",
            ),
            game("ghosts", &["Adventure"], "", "An old house full of ghosts"),
            game("city 2", &["Simulation", "Strategy"], "Roads Inc", city),
            game("shots", &["Shooter"], "", "Fast arenas"),
        ]
    }

    fn ids(found: &[Similar]) -> Vec<&str> {
        found.iter().map(|one| one.id.as_str()).collect()
    }

    #[test]
    fn the_nearest_come_first_and_strangers_not_at_all() {
        let found = similar(&library(), "city", 6);
        // The farm has the same makers, but that alone is not enough.
        assert_eq!(ids(&found), ["city 2", "town"]);
        assert_eq!(found[0].common, Common::Maker("roads inc".into()));
        assert!(matches!(&found[1].common, Common::Genres(names) if names.len() == 2));
        assert_eq!(similar(&library(), "city", 1).len(), 1);
        assert!(similar(&library(), "nothing", 6).is_empty());
    }

    #[test]
    fn the_series_and_other_copies_are_left_out() {
        let mut games = library();
        games[0].series = Some("cities".into());
        games[4].series = Some("cities".into());
        games[1].name = "city".into();
        games[2].genres.insert("strategy".into());
        assert_eq!(ids(&similar(&games, "city", 6)), ["farm"]);
    }

    #[test]
    fn a_game_nothing_is_known_of_resembles_none() {
        let mut games = library();
        games.push(game("unknown", &[], "", ""));
        assert!(similar(&games, "unknown", 6).is_empty());
    }

    #[test]
    fn markup_is_not_read_as_words() {
        let found = words("<strong class=\"headline\">Dragons</strong> of this game");
        assert_eq!(found, HashSet::from(["dragon".to_owned()]));
    }
}
