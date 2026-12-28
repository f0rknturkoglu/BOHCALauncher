//! How the library is ordered and which columns its list shows.

use crate::{Game, t};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortBy {
    #[default]
    Title,
    LastPlayed,
    Playtime,
    Rating,
    Length,
    Release,
    Status,
    Store,
}

impl SortBy {
    pub const ALL: [Self; 8] = [
        Self::Title,
        Self::LastPlayed,
        Self::Playtime,
        Self::Rating,
        Self::Length,
        Self::Release,
        Self::Status,
        Self::Store,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Title => t!("common.title"),
            Self::LastPlayed => t!("common.last_played"),
            Self::Playtime => t!("common.playtime"),
            Self::Rating => t!("listing.your_rating"),
            Self::Length => t!("listing.time_to_beat"),
            Self::Release => t!("listing.released"),
            Self::Status => t!("common.status"),
            Self::Store => t!("listing.store"),
        }
    }

    /// The direction people expect first: A to Z, but the newest and the most.
    pub fn starts_ascending(self) -> bool {
        matches!(
            self,
            Self::Title | Self::Length | Self::Status | Self::Store
        )
    }

    /// Games without a value come last in both directions, and equal ones by title.
    pub fn compare(self, ascending: bool, a: &Game, b: &Game) -> Ordering {
        let order = match self {
            Self::Title => directed(ascending, Some(&a.sort_title), Some(&b.sort_title)),
            Self::LastPlayed => directed(ascending, a.last_played, b.last_played),
            Self::Playtime => {
                let played = |g: &Game| Some(g.playtime_seconds()).filter(|s| *s > 0);
                directed(ascending, played(a), played(b))
            }
            Self::Rating => directed(ascending, a.rating(), b.rating()),
            Self::Length => directed(ascending, a.main_story_seconds(), b.main_story_seconds()),
            Self::Release => directed(ascending, a.released(), b.released()),
            Self::Status => {
                let status = |g: &Game| g.status.map(|status| status as u8);
                directed(ascending, status(a), status(b))
            }
            Self::Store => directed(ascending, a.first_store(), b.first_store()),
        };
        order.then_with(|| a.sort_title.cmp(&b.sort_title))
    }
}

fn directed<T: Ord>(ascending: bool, a: Option<T>, b: Option<T>) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) if ascending => a.cmp(&b),
        (Some(a), Some(b)) => b.cmp(&a),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

/// A column of the list, beside the title that is always there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Column {
    Status,
    Playtime,
    LastPlayed,
    Length,
    Rating,
    Release,
    Store,
    Genres,
}

impl Column {
    pub const ALL: [Self; 8] = [
        Self::Status,
        Self::Playtime,
        Self::LastPlayed,
        Self::Length,
        Self::Rating,
        Self::Release,
        Self::Store,
        Self::Genres,
    ];
    pub const USUAL: [Self; 5] = [
        Self::Status,
        Self::Playtime,
        Self::LastPlayed,
        Self::Length,
        Self::Rating,
    ];

    /// Shows a column as the last one, or leaves it out.
    pub fn toggle(shown: &mut Vec<Self>, column: Self) {
        let before = shown.len();
        shown.retain(|c| *c != column);
        if shown.len() == before {
            shown.push(column);
        }
    }

    /// Puts a shown column where another one is; the ones between move up.
    pub fn move_to(shown: &mut Vec<Self>, column: Self, place: Self) {
        let at = |wanted| shown.iter().position(|c| *c == wanted);
        if let (Some(from), Some(to)) = (at(column), at(place)) {
            shown.remove(from);
            shown.insert(to, column);
        }
    }

    pub fn label(self) -> &'static str {
        match self.sort() {
            Some(sort) => sort.label(),
            None => t!("listing.genres"),
        }
    }

    pub fn sort(self) -> Option<SortBy> {
        Some(match self {
            Self::Status => SortBy::Status,
            Self::Playtime => SortBy::Playtime,
            Self::LastPlayed => SortBy::LastPlayed,
            Self::Length => SortBy::Length,
            Self::Rating => SortBy::Rating,
            Self::Release => SortBy::Release,
            Self::Store => SortBy::Store,
            Self::Genres => return None,
        })
    }
}

impl Game {
    /// Year, month and day; a part nobody wrote down is 0.
    pub fn released(&self) -> Option<(u16, u8, u8)> {
        parse_date(self.metadata.get("release_date")?)
    }

    pub fn first_store(&self) -> Option<&'static str> {
        self.records.iter().map(|record| record.source.name()).min()
    }
}

/// Stores write dates as `2000-11-01`, `1 Nov, 2000`, `Nov 1, 2000` or just a year.
fn parse_date(text: &str) -> Option<(u16, u8, u8)> {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let (mut year, mut month, mut day) = (None, 0, 0);
    for word in text.split(|c: char| !c.is_alphanumeric()) {
        if let Ok(number) = word.parse::<u16>() {
            if (1950..2200).contains(&number) {
                year.get_or_insert(number);
            } else if let Ok(number) = u8::try_from(number) {
                // Only the form that starts with the year names the month as a number.
                if month == 0 && year.is_some() && (1..=12).contains(&number) {
                    month = number;
                } else if day == 0 && (1..=31).contains(&number) {
                    day = number;
                }
            }
        } else if let Some(at) = word
            .get(..3)
            .and_then(|start| MONTHS.iter().position(|m| start.eq_ignore_ascii_case(m)))
        {
            month = u8::try_from(at + 1).unwrap_or(0);
        }
    }
    Some((year?, month, day))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_of_every_store_are_understood() {
        for (text, date) in [
            ("2000-11-01", Some((2000, 11, 1))),
            ("1 Nov, 2000", Some((2000, 11, 1))),
            ("Nov 13, 2000", Some((2000, 11, 13))),
            ("2017", Some((2017, 0, 0))),
            ("Q3 2026", Some((2026, 0, 0))),
            ("To be announced", None),
            ("", None),
        ] {
            assert_eq!(parse_date(text), date, "{text}");
        }
    }

    #[test]
    fn unknown_values_come_last_both_ways() -> Result<(), serde_json::Error> {
        let mut games = Vec::new();
        for (id, rating) in [("a", None), ("b", Some("3")), ("c", Some("9"))] {
            let mut game: Game = serde_json::from_value(serde_json::json!({
                "id": id, "title": id, "sort_title": id, "favorite": false, "tags": [],
                "records": [], "profiles": [], "description": "", "artwork": null,
                "thumbnail": null, "observed_seconds": 0, "last_played": null,
                "title_locked": false,
            }))?;
            if let Some(rating) = rating {
                game.metadata.insert("user_rating".into(), rating.into());
            }
            games.push(game);
        }
        let mut order = |ascending| {
            games.sort_by(|a, b| SortBy::Rating.compare(ascending, a, b));
            games.iter().map(|g| g.id.clone()).collect::<Vec<_>>()
        };
        assert_eq!(order(true), ["b", "c", "a"]);
        assert_eq!(order(false), ["c", "b", "a"]);
        Ok(())
    }

    #[test]
    fn columns_move_and_new_ones_come_last() {
        use Column::{Genres, Length, Playtime, Rating, Status};
        let mut shown = vec![Status, Playtime, Length, Rating];
        Column::move_to(&mut shown, Status, Length);
        assert_eq!(shown, [Playtime, Length, Status, Rating]);
        Column::move_to(&mut shown, Rating, Playtime);
        assert_eq!(shown, [Rating, Playtime, Length, Status]);
        Column::move_to(&mut shown, Genres, Playtime);
        Column::move_to(&mut shown, Length, Length);
        assert_eq!(shown, [Rating, Playtime, Length, Status]);
        Column::toggle(&mut shown, Playtime);
        Column::toggle(&mut shown, Genres);
        assert_eq!(shown, [Rating, Length, Status, Genres]);
    }

    #[test]
    fn every_column_sorts_by_itself_except_genres() {
        for column in Column::ALL {
            assert_eq!(column.sort().is_none(), column == Column::Genres);
        }
    }
}
