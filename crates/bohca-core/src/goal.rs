//! How many games the person wants to finish in a year, and how that is going.

use crate::activity::{Day, date, day};

pub const MOST_A_YEAR: u32 = 366;

/// How many games are done, compared with an even pace over the year.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    Reached,
    /// By so many games.
    Ahead(u32),
    OnTrack,
    Behind(u32),
}

pub fn pace(goal: u32, done: u32, today: Day) -> Pace {
    if done >= goal {
        return Pace::Reached;
    }
    let year = date(today).0;
    let first = day(year, 1, 1);
    let long = day(year + 1, 1, 1) - first;
    // A game is only late once its share of the year is over.
    let due = (i64::from(goal) * i64::from(today - first) / i64::from(long)) as u32;
    match done.cmp(&due) {
        std::cmp::Ordering::Greater => Pace::Ahead(done - due),
        std::cmp::Ordering::Equal => Pace::OnTrack,
        std::cmp::Ordering::Less => Pace::Behind(due - done),
    }
}

/// A date as the library keeps it: 2027-01-31.
pub fn write_day(of: Day) -> String {
    let (year, month, of_month) = date(of);
    format!("{year:04}-{month:02}-{of_month:02}")
}

/// Reads what `write_day` wrote, and dates with the day first: 31.01.2027 or 31/1/2027.
pub fn read_day(text: &str) -> Option<Day> {
    let parts: Vec<&str> = text.trim().split(['-', '.', '/']).map(str::trim).collect();
    let &[a, b, c] = parts.as_slice() else {
        return None;
    };
    let (year, month, of_month) = if a.len() == 4 { (a, b, c) } else { (c, b, a) };
    if year.len() != 4 {
        return None;
    }
    let (year, month, of_month): (i32, u32, u32) = (
        year.parse().ok()?,
        month.parse().ok()?,
        of_month.parse().ok()?,
    );
    if !(1970..=2200).contains(&year) || !(1..=12).contains(&month) || of_month == 0 {
        return None;
    }
    let found = day(year, month, of_month.min(31));
    // The 30th of February is another day.
    (date(found) == (year, month, of_month)).then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_goal_is_compared_with_the_day_of_the_year() {
        let at = |month, of_month| day(2027, month, of_month);
        assert_eq!(pace(12, 0, at(1, 1)), Pace::OnTrack);
        assert_eq!(pace(12, 1, at(1, 2)), Pace::Ahead(1));
        assert_eq!(pace(12, 6, at(7, 3)), Pace::OnTrack);
        assert_eq!(pace(12, 2, at(7, 3)), Pace::Behind(4));
        assert_eq!(pace(12, 11, at(12, 31)), Pace::OnTrack);
        assert_eq!(pace(12, 12, at(3, 1)), Pace::Reached);
    }

    #[test]
    fn only_real_days_are_read() {
        let last = day(2027, 1, 31);
        assert_eq!(write_day(last), "2027-01-31");
        for text in ["2027-01-31", " 31.01.2027 ", "31/1/2027"] {
            assert_eq!(read_day(text), Some(last), "{text}");
        }
        for text in [
            "",
            "2027",
            "30.02.2027",
            "2027-13-01",
            "1-2-27",
            "0.1.2027",
            "a-b-c",
        ] {
            assert_eq!(read_day(text), None, "{text}");
        }
    }
}
