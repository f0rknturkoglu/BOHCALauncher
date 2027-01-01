//! What is kept in memory, and what of it goes into a clip. All times are in units of 100 ns on
//! the clock that Windows uses for pictures and sound alike.
use crate::store::{Bytes, Store};
use std::{collections::VecDeque, path::Path, sync::Arc};

pub const SECOND: i64 = 10_000_000;
/// Up to this length all of it is kept in memory; longer ones would take it from the game.
const IN_MEMORY: i64 = 60 * SECOND;
pub const PICTURES_A_SECOND: u32 = 60;
/// 16 bit, two channels.
pub const SOUND_RATE: u32 = 48_000;
pub const SOUND_FRAME: usize = 4;
/// Sound packets follow each other without a gap if their times differ by less than this.
const JITTER: i64 = SECOND / 25;

/// An encoded picture.
#[derive(Clone)]
pub struct Picture {
    pub time: i64,
    /// Can be shown without the ones before it.
    pub whole: bool,
    pub data: Bytes,
}

#[derive(Clone)]
pub struct Sound {
    pub time: i64,
    pub data: Arc<[u8]>,
}

/// The newest pictures, beginning with a whole one.
pub struct Pictures {
    all: VecDeque<Picture>,
    length: i64,
    /// Where the pictures of long clips lie.
    store: Option<Store>,
}

impl Pictures {
    /// Long clips are kept in `folder`, in files that vanish by themselves.
    pub fn new(length: i64, folder: &Path) -> Self {
        Self {
            all: VecDeque::new(),
            length,
            store: (length > IN_MEMORY).then(|| Store::new(folder)),
        }
    }

    pub fn push(&mut self, time: i64, whole: bool, data: Arc<[u8]>) -> anyhow::Result<()> {
        if self.all.is_empty() && !whole {
            return Ok(());
        }
        let from = time - self.length;
        // An encoder that never gives a whole picture again must not fill the memory.
        let most = (self.length / SECOND + 60) as usize * PICTURES_A_SECOND as usize;
        if self.all.len() > most {
            self.all.clear();
            return Ok(());
        }
        let data = match &mut self.store {
            Some(store) => store.keep(&data)?,
            None => Bytes::Here(data),
        };
        self.all.push_back(Picture { time, whole, data });
        // Up to the last whole picture from which the clip still has its full length.
        let whole = (self.all.iter().enumerate())
            .take_while(|(_, p)| p.time <= from)
            .filter(|(_, p)| p.whole)
            .last();
        if let Some((count, _)) = whole {
            self.all.drain(..count);
        }
        Ok(())
    }

    pub fn clip(&self) -> Vec<Picture> {
        self.all.iter().cloned().collect()
    }
}

/// The newest sound, a little longer than the pictures.
pub struct Sounds {
    all: VecDeque<Sound>,
    length: i64,
}

impl Sounds {
    pub fn new(length: i64) -> Self {
        Self {
            all: VecDeque::new(),
            length,
        }
    }

    pub fn push(&mut self, sound: Sound) {
        let from = sound.time - self.length - 5 * SECOND;
        self.all.push_back(sound);
        while self.all.front().is_some_and(|s| s.time < from) {
            self.all.pop_front();
        }
    }

    pub fn clip(&self) -> Vec<Sound> {
        self.all.iter().cloned().collect()
    }
}

/// Lets through as many pictures a second as the clip has, whatever the screen shows.
#[derive(Default)]
pub struct Pace(i64);

impl Pace {
    pub fn lets(&mut self, time: i64) -> bool {
        let step = SECOND / i64::from(PICTURES_A_SECOND);
        // A screen with nearly the same rate must not lose every other picture.
        if time + step / 4 < self.0 {
            return false;
        }
        self.0 = (self.0 + step).max(time);
        true
    }
}

/// When a clip that ends at `now` begins, and when each picture is shown, counted from there.
/// A screen on which nothing moves gives no pictures, so the first ones may be far older than
/// the clip; they are shown at its very beginning, because later ones are built on them.
pub fn times(pictures: &[Picture], now: i64, length: i64) -> (i64, Vec<i64>) {
    let first = pictures.first().map_or(now, |p| p.time);
    let start = first.max(now - length - 2 * SECOND);
    let mut before = -SECOND / 1000;
    let shown = (pictures.iter())
        .map(|picture| {
            before = (picture.time - start).max(before + SECOND / 1000);
            before
        })
        .collect();
    (start, shown)
}

fn frames(time: i64) -> usize {
    usize::try_from(time.max(0) * i64::from(SOUND_RATE) / SECOND).unwrap_or(0)
}

/// One stretch of sound from `start` to `end`, silent where nothing was heard.
pub fn lay(sounds: &[Sound], start: i64, end: i64) -> Vec<u8> {
    let length = frames(end - start) * SOUND_FRAME;
    let mut all = vec![0; length];
    // Where the packet before ended, in the stretch and by the clock.
    let mut before: Option<(i64, i64)> = None;
    for sound in sounds {
        let count = (sound.data.len() / SOUND_FRAME) as i64;
        let lasts = count * SECOND / i64::from(SOUND_RATE);
        let by_clock = (sound.time - start) * i64::from(SOUND_RATE) / SECOND;
        let at = match before {
            Some((next, ended)) if (sound.time - ended).abs() < JITTER => next,
            _ => by_clock,
        };
        before = Some((at + count, sound.time + lasts));
        // The part that lies within the stretch.
        let skip = (-at).clamp(0, count) as usize * SOUND_FRAME;
        let to = at.max(0) as usize * SOUND_FRAME;
        let data = &sound.data[skip..count as usize * SOUND_FRAME];
        if to < length {
            let fits = data.len().min(length - to);
            all[to..to + fits].copy_from_slice(&data[..fits]);
        }
    }
    all
}

/// The size of a clip: at most 1920x1080, in the shape of the window and with even sides.
pub fn size(width: u32, height: u32) -> (u32, u32) {
    let (w, h) = (f64::from(width.max(2)), f64::from(height.max(2)));
    let scale = (1920.0 / w).min(1080.0 / h).min(1.0);
    let even = |side: f64| ((side * scale).round() as u32 & !1).max(2);
    (even(w), even(h))
}

/// Bits a second: 20 million for 1920x1080, which a clip with much movement needs.
pub fn bits(width: u32, height: u32) -> u32 {
    let share = f64::from(width) * f64::from(height) / (1920.0 * 1080.0);
    (20_000_000.0 * share).clamp(5_000_000.0, 20_000_000.0) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clip_begins_with_a_whole_picture_and_has_its_length() {
        let step = SECOND / 60;
        for wanted in [15 * SECOND, 30 * SECOND] {
            let mut pictures = Pictures::new(wanted, Path::new("none"));
            for n in 1..60 * 60 {
                let pushed = pictures.push(n * step, n % 60 == 0, Arc::from([0]));
                assert!(pushed.is_ok());
            }
            let clip = pictures.clip();
            assert!(clip[0].whole);
            let length = clip[clip.len() - 1].time - clip[0].time;
            assert!((wanted..wanted + SECOND + step).contains(&length));
        }
    }

    #[test]
    fn a_long_clip_lies_on_the_disk_and_leaves_nothing_there() -> anyhow::Result<()> {
        let folder = tempfile::tempdir()?;
        let files = || -> anyhow::Result<usize> { Ok(std::fs::read_dir(folder.path())?.count()) };
        let mut pictures = Pictures::new(120 * SECOND, folder.path());
        for n in 0..180_i64 {
            pictures.push(n * SECOND, true, vec![n as u8; 1_000_000].into())?;
        }
        // No more than the clip and the files it begins and ends in.
        assert!((2..=5).contains(&files()?), "{}", files()?);
        let clip = pictures.clip();
        drop(pictures);
        assert_eq!(clip.len(), 121);
        for (picture, n) in clip.iter().zip(59_u8..) {
            assert!(picture.data.read()?.iter().all(|b| *b == n));
        }
        drop(clip);
        assert_eq!(files()?, 0);
        Ok(())
    }

    #[test]
    fn a_screen_of_any_rate_gives_sixty_pictures() {
        for (rate, expected) in [
            (60, 60),
            (59, 59),
            (119, 60),
            (144, 60),
            (165, 60),
            (30, 30),
        ] {
            let mut pace = Pace::default();
            let count = (0..rate * 10)
                .filter(|n| pace.lets(SECOND + n * SECOND / rate))
                .count() as i64;
            assert!((count / 10 - expected).abs() <= 1, "{rate}: {count}");
        }
    }

    #[test]
    fn a_screen_that_stood_still_does_not_make_a_clip_longer() {
        let at = |seconds: i64| Picture {
            time: seconds * SECOND,
            whole: true,
            data: Bytes::Here(Arc::from([0])),
        };
        // Nothing moved for five minutes, then the game went on.
        let (start, shown) = times(
            &[at(10), at(11), at(320), at(321)],
            330 * SECOND,
            30 * SECOND,
        );
        assert_eq!(start, 298 * SECOND);
        assert_eq!(shown, [0, SECOND / 1000, 22 * SECOND, 23 * SECOND]);
        // A game that began a moment ago.
        let (start, shown) = times(&[at(10), at(11)], 12 * SECOND, 30 * SECOND);
        assert_eq!((start, shown), (10 * SECOND, vec![0, SECOND]));
    }

    #[test]
    fn sound_lies_where_it_was_heard() {
        let packet = |time, value: u8, frames: usize| Sound {
            time,
            data: vec![value; frames * SOUND_FRAME].into(),
        };
        let ten = SECOND / 100;
        // The second comes 1 ms late, which is no gap; the third is after a pause.
        let all = [
            packet(SECOND - ten / 2, 1, 480),
            packet(SECOND + ten / 2 + 10_000, 2, 480),
            packet(SECOND * 2, 3, 480),
        ];
        let laid = lay(&all, SECOND, SECOND * 2 + ten / 2);
        let at = |frame: usize| laid[frame * SOUND_FRAME];
        assert_eq!(laid.len(), 48_240 * SOUND_FRAME);
        assert_eq!((at(0), at(239), at(240), at(719)), (1, 1, 2, 2));
        assert_eq!((at(720), at(47_999), at(48_000), at(48_239)), (0, 0, 3, 3));
        assert!(lay(&[], 0, SECOND).iter().all(|b| *b == 0));
    }

    #[test]
    fn a_clip_keeps_the_shape_of_the_window() {
        assert_eq!(size(1920, 1080), (1920, 1080));
        assert_eq!(size(3840, 2160), (1920, 1080));
        assert_eq!(size(3440, 1440), (1920, 804));
        assert_eq!(size(1283, 721), (1282, 720));
        assert_eq!(bits(1920, 1080), 20_000_000);
        assert_eq!(bits(640, 360), 5_000_000);
    }
}
