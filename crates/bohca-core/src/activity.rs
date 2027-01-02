//! Days on which something was played, in the time of the place the person is in.

use crate::t;
use std::collections::BTreeMap;

const DAY: i64 = 86_400;
const HOUR: i64 = 3_600;
/// What claims to be longer was written by something else than a clock.
const LONGEST_SITTING: i64 = 7 * DAY;

/// A day of the local calendar, counted from 1970-01-01.
pub type Day = i32;

/// A session of one game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Played {
    pub game: String,
    /// Unix seconds.
    pub started_at: i64,
    /// The same moment on the clock on the wall, as if that were UTC.
    pub started_local: i64,
    pub seconds: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DayTotal {
    pub seconds: i64,
    /// Achievements of that day. They also show play from before BOHCA counted.
    pub unlocked: u32,
}

/// What was played over a stretch of time.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Activity {
    /// Today, where the person is.
    pub today: Day,
    pub days: BTreeMap<Day, DayTotal>,
    /// The newest first.
    pub sessions: Vec<Played>,
    /// What was unlocked, the newest first.
    pub unlocked: Vec<Unlock>,
}

/// An achievement and when it was unlocked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unlock {
    pub game: String,
    /// Unix seconds.
    pub at: i64,
    pub day: Day,
    pub name: String,
}

/// The last time a game was played.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LastTime<'a> {
    pub ended_at: i64,
    pub seconds: i64,
    /// The names of the achievements that came with it.
    pub unlocked: Vec<&'a str>,
}

/// Sessions this close to each other are one: the game crashed, or was started again.
const SAME_SITTING: i64 = 30 * 60;
/// Stores tell of an achievement a little late.
const LATE: i64 = 5 * 60;

/// A week or a month in a few numbers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recap {
    pub seconds: i64,
    /// The same for as many days of the stretch before.
    pub seconds_before: i64,
    pub days: usize,
    pub unlocked: usize,
    /// The most played first, with the seconds.
    pub games: Vec<(String, i64)>,
}

/// When the person plays, in seconds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rhythm {
    /// From Monday on.
    pub weekdays: [i64; 7],
    pub hours: [i64; 24],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Span {
    #[default]
    ThisWeek,
    LastWeek,
    ThisMonth,
    LastMonth,
}

impl Span {
    pub const ALL: [Self; 4] = [
        Self::ThisWeek,
        Self::LastWeek,
        Self::ThisMonth,
        Self::LastMonth,
    ];

    /// Its first and last day.
    pub fn days(self, today: Day) -> (Day, Day) {
        let monday = today - weekday(today);
        let first = first_of_month(today);
        match self {
            Self::ThisWeek => (monday, today),
            Self::LastWeek => (monday - 7, monday - 1),
            Self::ThisMonth => (first, today),
            Self::LastMonth => (first_of_month(first - 1), first - 1),
        }
    }

    /// The first day of the stretch before.
    fn before(self, first: Day) -> Day {
        match self {
            Self::ThisWeek | Self::LastWeek => first - 7,
            Self::ThisMonth | Self::LastMonth => first_of_month(first - 1),
        }
    }
}

fn first_of_month(of: Day) -> Day {
    of - date(of).2 as Day + 1
}

impl Activity {
    /// Adds a session. Playing past midnight counts for both days.
    pub fn add(&mut self, played: &Played) {
        let mut at = played.started_local;
        let end = at.saturating_add(played.seconds.max(0));
        while at < end {
            let midnight = (at.div_euclid(DAY) + 1) * DAY;
            let until = end.min(midnight);
            self.days.entry(day_of(at)).or_default().seconds += until - at;
            at = until;
        }
    }

    pub fn seconds(&self, days: std::ops::RangeInclusive<Day>) -> i64 {
        self.days.range(days).map(|(_, total)| total.seconds).sum()
    }

    /// When a game was played last, for how long, and what was unlocked then.
    pub fn last_time(&self, game: &str) -> Option<LastTime<'_>> {
        let mut sessions = self.sessions.iter().filter(|s| s.game == game);
        let last = sessions.next()?;
        let ended_at = last.started_at + last.seconds;
        let (mut began, mut seconds) = (last.started_at, last.seconds);
        for earlier in sessions {
            if began - (earlier.started_at + earlier.seconds) > SAME_SITTING {
                break;
            }
            began = earlier.started_at;
            seconds += earlier.seconds;
        }
        let unlocked = (self.unlocked.iter())
            .filter(|u| u.game == game && (began..=ended_at + LATE).contains(&u.at))
            .map(|u| u.name.as_str())
            .collect();
        Some(LastTime {
            ended_at,
            seconds,
            unlocked,
        })
    }

    /// On which days of the week and at which hours the sessions were.
    pub fn rhythm(&self) -> Rhythm {
        let mut rhythm = Rhythm::default();
        for played in &self.sessions {
            let mut at = played.started_local;
            let end = at.saturating_add(played.seconds.clamp(0, LONGEST_SITTING));
            while at < end {
                let until = end.min((at.div_euclid(HOUR) + 1) * HOUR);
                let hour = at.rem_euclid(DAY) / HOUR;
                rhythm.hours[hour as usize] += until - at;
                rhythm.weekdays[weekday(day_of(at)) as usize] += until - at;
                at = until;
            }
        }
        rhythm
    }

    pub fn recap(&self, span: Span) -> Recap {
        let (first, last) = span.days(self.today);
        let before = span.before(first);
        // A week that is not over is compared with as much of the one before.
        let until = (before + (last - first)).min(first - 1);
        let mut games: BTreeMap<&str, i64> = BTreeMap::new();
        for played in &self.sessions {
            if (first..=last).contains(&day_of(played.started_local)) {
                *games.entry(&played.game).or_default() += played.seconds;
            }
        }
        let mut games: Vec<_> = (games.into_iter())
            .map(|(game, seconds)| (game.to_owned(), seconds))
            .collect();
        games.sort_by_key(|(_, seconds)| std::cmp::Reverse(*seconds));
        let days = self.days.range(first..=last);
        Recap {
            seconds: self.seconds(first..=last),
            seconds_before: self.seconds(before..=until),
            days: days.clone().filter(|(_, total)| total.seconds > 0).count(),
            unlocked: days.map(|(_, total)| total.unlocked as usize).sum(),
            games,
        }
    }

    /// The most days in a row, and those up to today or yesterday.
    pub fn streaks(&self) -> (u32, u32) {
        let (mut longest, mut run, mut before) = (0, 0, None);
        for (&day, _) in self.days.range(..=self.today) {
            run = if before == Some(day - 1) { run + 1 } else { 1 };
            longest = longest.max(run);
            before = Some(day);
        }
        // A day that only just began does not end a streak.
        let current = if before.is_some_and(|day| day >= self.today - 1) {
            run
        } else {
            0
        };
        (longest, current)
    }
}

/// One calendar year, as far as BOHCA saw it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Review {
    pub year: i32,
    pub activity: Activity,
    /// The most played first, with the seconds.
    pub games: Vec<(String, i64)>,
    pub unlocked: u32,
    /// Games with the achievements unlocked in them, the most first.
    pub unlocked_in: Vec<(String, u32)>,
    pub rarest: Option<crate::achievements::Unlocked>,
}

impl Review {
    pub fn new(year: i32, activity: Activity) -> Self {
        let mut games: BTreeMap<&str, i64> = BTreeMap::new();
        for played in &activity.sessions {
            *games.entry(&played.game).or_default() += played.seconds;
        }
        let mut games: Vec<_> = (games.into_iter())
            .map(|(game, seconds)| (game.to_owned(), seconds))
            .collect();
        games.sort_by_key(|(_, seconds)| std::cmp::Reverse(*seconds));
        Self {
            year,
            unlocked: activity.days.values().map(|day| day.unlocked).sum(),
            games,
            activity,
            unlocked_in: Vec::new(),
            rarest: None,
        }
    }

    pub fn seconds(&self) -> i64 {
        self.activity.seconds(Day::MIN..=Day::MAX)
    }

    pub fn days_played(&self) -> usize {
        self.activity
            .days
            .values()
            .filter(|d| d.seconds > 0)
            .count()
    }

    /// The playtime of a month.
    pub fn month(&self, month: u32) -> i64 {
        let next = day(self.year, month, 1) + 31;
        let end = next - date(next).2 as Day;
        self.activity.seconds(day(self.year, month, 1)..=end)
    }

    /// The month with the most playtime, and how much that was.
    pub fn best_month(&self) -> Option<(u32, i64)> {
        (1..=12)
            .map(|month| (month, self.month(month)))
            .filter(|(_, seconds)| *seconds > 0)
            .max_by_key(|(_, seconds)| *seconds)
    }
}

pub fn day_of(local_seconds: i64) -> Day {
    i32::try_from(local_seconds.div_euclid(DAY)).unwrap_or_default()
}

/// How strongly a day is colored, from 0 for nothing to 4.
pub fn level(total: DayTotal) -> usize {
    match total.seconds {
        0 => usize::from(total.unlocked > 0),
        1..3_600 => 1,
        3_600..7_200 => 2,
        7_200..14_400 => 3,
        _ => 4,
    }
}

/// Days since Monday.
pub fn weekday(day: Day) -> i32 {
    (day + 3).rem_euclid(7)
}

/// Year, month and day of the month.
pub fn date(day: Day) -> (i32, u32, u32) {
    // Counted in eras of 400 years that begin on the first of March.
    let shifted = i64::from(day) + 719_468;
    let era = shifted.div_euclid(146_097);
    let of_era = shifted.rem_euclid(146_097);
    let year = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let of_month = of_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = year + era * 400 + i64::from(month <= 2);
    (year as i32, month as u32, of_month as u32)
}

/// The day of a date.
pub fn day(year: i32, month: u32, of_month: u32) -> Day {
    let year = i64::from(year) - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let of_year = (153 * ((i64::from(month) + 9) % 12) + 2) / 5 + i64::from(of_month) - 1;
    let of_era = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    (era * 146_097 + of_era - 719_468) as Day
}

pub fn month_name(month: u32) -> &'static str {
    match month {
        1 => t!("dates.january"),
        2 => t!("dates.february"),
        3 => t!("dates.march"),
        4 => t!("dates.april"),
        5 => t!("dates.may"),
        6 => t!("dates.june"),
        7 => t!("dates.july"),
        8 => t!("dates.august"),
        9 => t!("dates.september"),
        10 => t!("dates.october"),
        11 => t!("dates.november"),
        _ => t!("dates.december"),
    }
}

/// The first letters of a month, for narrow places.
pub fn short_month(month: u32) -> String {
    month_name(month).chars().take(3).collect()
}

/// A date the way people write it in their language.
pub fn written(day: Day) -> String {
    let (year, month, of_month) = date(day);
    t!(
        "dates.day_month_year",
        day = of_month,
        month = month_name(month),
        year = year
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_time_takes_together_what_was_one_evening() {
        let noon = 20_000 * DAY + DAY / 2;
        let played = |game: &str, started_at: i64, seconds: i64| Played {
            game: game.into(),
            started_at,
            started_local: started_at,
            seconds,
        };
        let unlock = |game: &str, at: i64, name: &str| Unlock {
            game: game.into(),
            at,
            day: day_of(at),
            name: name.into(),
        };
        let activity = Activity {
            today: 20_000,
            sessions: vec![
                played("a", noon + 4_000, 1_000),
                played("b", noon + 3_700, 100),
                played("a", noon, 3_600),
                played("a", noon - DAY, 3_600),
            ],
            unlocked: vec![
                unlock("a", noon + 5_100, "late"),
                unlock("b", noon + 3_750, "other"),
                unlock("a", noon + 10, "first"),
                unlock("a", noon - DAY + 10, "old"),
            ],
            ..Activity::default()
        };
        let last = activity.last_time("a");
        let expected = LastTime {
            ended_at: noon + 5_000,
            seconds: 4_600,
            unlocked: vec!["late", "first"],
        };
        assert_eq!(last, Some(expected));
        assert_eq!(activity.last_time("c"), None);
    }

    #[test]
    fn playing_is_spread_over_the_hours_it_took() {
        // From half past eleven on a Sunday evening until one o'clock.
        let sunday = i64::from(day(2027, 1, 3)) * DAY;
        let activity = Activity {
            sessions: vec![Played {
                game: "a".into(),
                started_at: 0,
                started_local: sunday + 23 * HOUR + 1_800,
                seconds: 5_400,
            }],
            ..Activity::default()
        };
        let rhythm = activity.rhythm();
        assert_eq!((rhythm.hours[23], rhythm.hours[0]), (1_800, 3_600));
        assert_eq!((rhythm.weekdays[6], rhythm.weekdays[0]), (1_800, 3_600));
        assert_eq!(rhythm.hours.iter().sum::<i64>(), 5_400);
    }

    #[test]
    fn a_week_is_compared_with_as_much_of_the_one_before() {
        // A Wednesday.
        let today = day(2026, 12, 30);
        assert_eq!(weekday(today), 2);
        assert_eq!(Span::ThisWeek.days(today), (today - 2, today));
        assert_eq!(Span::LastWeek.days(today), (today - 9, today - 3));
        let first = day(2026, 12, 1);
        assert_eq!(Span::ThisMonth.days(today), (first, today));
        assert_eq!(Span::LastMonth.days(today), (day(2026, 11, 1), first - 1));
        let mut activity = Activity {
            today,
            ..Activity::default()
        };
        for (ago, game, seconds) in [(0, "a", 100), (1, "b", 300), (3, "a", 50), (8, "a", 40)] {
            let started_local = i64::from(today - ago) * DAY + 100;
            let played = Played {
                game: game.into(),
                started_at: started_local,
                started_local,
                seconds,
            };
            activity.add(&played);
            activity.sessions.push(played);
        }
        activity.days.entry(today).or_default().unlocked = 2;
        let recap = activity.recap(Span::ThisWeek);
        // Yesterday a week ago counts, the Sunday after it does not.
        assert_eq!((recap.seconds, recap.seconds_before), (400, 40));
        assert_eq!((recap.days, recap.unlocked), (2, 2));
        assert_eq!(recap.games, [("b".into(), 300), ("a".into(), 100)]);
        assert_eq!(activity.recap(Span::LastWeek).seconds, 90);
        assert_eq!(activity.recap(Span::LastMonth), Recap::default());
    }

    #[test]
    fn days_and_dates_match() {
        assert_eq!((date(0), day(1970, 1, 1)), ((1970, 1, 1), 0));
        assert_eq!(day(2026, 12, 28), 20_815);
        assert_eq!(weekday(day(2026, 12, 28)), 0, "a Monday");
        for start in [-1_000_000, 0, 11_000, 20_000] {
            for at in start..start + 1_500 {
                let (y, m, d) = date(at);
                assert_eq!(day(y, m, d), at);
            }
        }
        assert_eq!(date(day(2028, 2, 29)), (2028, 2, 29));
    }

    fn played(started_local: i64, seconds: i64) -> Played {
        Played {
            game: "g".into(),
            started_at: started_local,
            started_local,
            seconds,
        }
    }

    #[test]
    fn a_night_counts_for_both_days() {
        let mut activity = Activity::default();
        activity.add(&played(DAY - 600, 1_800));
        activity.add(&played(DAY + 5_000, 60));
        activity.add(&played(9 * DAY, 0));
        let days: Vec<_> = (activity.days.iter())
            .map(|(d, t)| (*d, t.seconds))
            .collect();
        assert_eq!(days, [(0, 600), (1, 1_260)]);
        assert_eq!(activity.seconds(1..=5), 1_260);
    }

    #[test]
    fn streaks_last_until_a_day_is_missed() {
        let mut activity = Activity {
            today: 20,
            ..Default::default()
        };
        assert_eq!(activity.streaks(), (0, 0));
        for day in [3, 4, 5, 6, 18, 19] {
            activity.days.insert(day, DayTotal::default());
        }
        assert_eq!(activity.streaks(), (4, 2));
        activity.today = 21;
        assert_eq!(activity.streaks(), (4, 0));
    }

    #[test]
    fn a_year_knows_its_games_and_best_month() {
        let mut activity = Activity::default();
        let mut add = |month, of_month, game: &str, seconds| {
            let at = i64::from(day(2026, month, of_month)) * DAY + 3_600;
            let mut session = played(at, seconds);
            session.game = game.into();
            activity.add(&session);
            activity.sessions.push(session);
        };
        add(1, 31, "a", 50);
        add(2, 28, "b", 40);
        add(2, 1, "a", 30);
        add(12, 31, "b", 45);
        let review = Review::new(2026, activity);
        assert_eq!(review.games, [("b".into(), 85), ("a".into(), 80)]);
        assert_eq!((review.seconds(), review.days_played()), (165, 4));
        assert_eq!(review.best_month(), Some((2, 70)));
        assert_eq!(Review::default().best_month(), None);
    }

    #[test]
    fn levels_grow_with_time() {
        let of = |seconds, unlocked| level(DayTotal { seconds, unlocked });
        assert_eq!([of(0, 0), of(0, 2), of(59, 0)], [0, 1, 1]);
        assert_eq!([of(3_600, 0), of(7_200, 0), of(90_000, 0)], [2, 3, 4]);
    }
}
