//! How smoothly a game ran.

/// Shorter measurements are mostly menus and loading.
pub const ENOUGH: u32 = 120;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GameRate {
    /// Pictures a second.
    pub average: f32,
    /// The same for the slowest hundredth of the pictures.
    pub low: f32,
    /// For how long it was measured.
    pub seconds: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ran {
    Smoothly,
    /// Fine to play, with visible stutter or few pictures.
    Fairly,
    Badly,
}

impl GameRate {
    /// Games may be held at 30 pictures a second on purpose, which is then not bad.
    pub fn ran(self) -> Ran {
        if self.average >= 50.0 && self.low >= 35.0 {
            Ran::Smoothly
        } else if self.average >= 27.0 && self.low >= 18.0 {
            Ran::Fairly
        } else {
            Ran::Badly
        }
    }
}

/// One session that was measured.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measured {
    pub started_at: i64,
    pub rate: GameRate,
}

/// Tenths of a millisecond; the last place also holds everything slower.
const PLACES: usize = 5000;
const UNIT: i64 = 1000;
/// Longer without a picture is loading, or the game waits in the background.
const PAUSE: i64 = 10_000_000;

/// Counts pictures by how long each of them took, in a memory that does not grow.
#[derive(Clone, Debug)]
pub struct Counter {
    places: Vec<u32>,
    last: i64,
    time: i64,
    pictures: u32,
}

impl Default for Counter {
    fn default() -> Self {
        Self {
            places: vec![0; PLACES],
            last: 0,
            time: 0,
            pictures: 0,
        }
    }
}

impl Counter {
    /// A picture appeared, at a time in steps of 100 nanoseconds.
    pub fn picture(&mut self, at: i64) {
        let took = at - self.last;
        if self.last != 0 && took <= 0 {
            return;
        }
        let first = self.last == 0;
        self.last = at;
        if first || took >= PAUSE {
            return;
        }
        self.places[((took / UNIT) as usize).min(PLACES - 1)] += 1;
        self.time += took;
        self.pictures += 1;
    }

    /// What comes next does not follow on what was there.
    pub fn pause(&mut self) {
        self.last = 0;
    }

    pub fn pictures(&self) -> u32 {
        self.pictures
    }

    pub fn rate(&self) -> Option<GameRate> {
        if self.pictures < 100 || self.time == 0 {
            return None;
        }
        let slowest = self.pictures.div_ceil(100);
        let (mut left, mut time) = (slowest, 0.0);
        for (place, &count) in self.places.iter().enumerate().rev() {
            let some = count.min(left);
            time += f64::from(some) * (place as f64 + 0.5) * UNIT as f64;
            left -= some;
            if left == 0 {
                break;
            }
        }
        let second = 10_000_000.0;
        let average = f64::from(self.pictures) * second / self.time as f64;
        Some(GameRate {
            average: average as f32,
            // A place is a little coarse, and the slowest are never faster than all.
            low: (f64::from(slowest) * second / time).min(average) as f32,
            seconds: u32::try_from(self.time / 10_000_000).unwrap_or(u32::MAX),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slow_pictures_show_in_the_low_rate_and_pauses_do_not_count() -> anyhow::Result<()> {
        use anyhow::Context;
        let mut counter = Counter::default();
        let mut at = 1_000;
        assert_eq!(counter.rate(), None);
        for n in 0..10_000 {
            at += if n % 100 == 0 { 500_000 } else { 166_667 };
            counter.picture(at);
            // The same time again, and one from before.
            counter.picture(at);
            counter.picture(at - 5);
        }
        at += 600_000_000;
        counter.picture(at);
        counter.pause();
        counter.picture(at + 3_000_000);
        let rate = counter.rate().context("rate")?;
        assert!((rate.average - 58.8).abs() < 0.2, "{rate:?}");
        assert!((rate.low - 20.0).abs() < 0.3, "{rate:?}");
        assert!((168..=171).contains(&rate.seconds), "{rate:?}");
        assert_eq!(counter.pictures(), 9_999);
        Ok(())
    }

    #[test]
    fn a_rate_becomes_a_word() {
        let ran = |average, low| {
            GameRate {
                average,
                low,
                seconds: 600,
            }
            .ran()
        };
        assert_eq!(ran(60.0, 48.0), Ran::Smoothly);
        assert_eq!(ran(144.0, 30.0), Ran::Fairly);
        assert_eq!(ran(30.0, 28.0), Ran::Fairly);
        assert_eq!(ran(24.0, 20.0), Ran::Badly);
        assert_eq!(ran(60.0, 9.0), Ran::Badly);
    }
}
