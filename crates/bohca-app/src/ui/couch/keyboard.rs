//! The keyboard on the screen: which keys there are and how the arrows move between them.
use bohca_core::i18n::Language;
use bohca_platform_windows::NavDirection;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Key {
    Letter(char),
    Space,
    Delete,
    Clear,
}

impl Key {
    /// How wide it is, in letters.
    pub(super) fn width(self) -> f32 {
        match self {
            Self::Letter(_) => 1.0,
            Self::Space => 5.0,
            Self::Delete | Self::Clear => 2.5,
        }
    }

    /// Changes what is typed.
    pub(super) fn press(self, text: &mut String) {
        const LONGEST: usize = 60;
        match self {
            Self::Letter(letter) if text.chars().count() < LONGEST => text.push(letter),
            // A name never begins with a space, and two in a row are a slip.
            Self::Space if !text.is_empty() && !text.ends_with(' ') => text.push(' '),
            Self::Letter(_) | Self::Space => {}
            Self::Delete => {
                text.pop();
            }
            Self::Clear => text.clear(),
        }
    }
}

pub(super) fn rows(language: Language) -> Vec<Vec<Key>> {
    let letters = match language {
        Language::Turkish => ["1234567890", "qwertyuıopğü", "asdfghjklşi", "zxcvbnmöç"],
        Language::English => ["1234567890", "qwertyuiop", "asdfghjkl", "zxcvbnm"],
    };
    letters
        .iter()
        .map(|row| row.chars().map(Key::Letter).collect())
        .chain([vec![Key::Clear, Key::Space, Key::Delete]])
        .collect()
}

/// The place of a key: its row and its number in it.
pub(super) type Place = (usize, usize);

pub(super) fn key(rows: &[Vec<Key>], (row, column): Place) -> Option<Key> {
    rows.get(row)?.get(column).copied()
}

/// Where the arrows lead, or nothing at the edge of the keyboard.
pub(super) fn step(rows: &[Vec<Key>], (row, column): Place, way: NavDirection) -> Option<Place> {
    let here = rows.get(row)?;
    match way {
        NavDirection::Left => Some((row, column.checked_sub(1)?)),
        NavDirection::Right => (column + 1 < here.len()).then_some((row, column + 1)),
        NavDirection::Up => nearest(rows, (row, column), row.checked_sub(1)?),
        NavDirection::Down => nearest(rows, (row, column), row + 1),
    }
}

/// The rows are equally wide, so the key above may have another number.
fn nearest(rows: &[Vec<Key>], from: Place, row: usize) -> Option<Place> {
    let middle = middle(rows.get(from.0)?, from.1);
    let there = rows.get(row)?;
    let far = |column: &usize| (self::middle(there, *column) - middle).abs();
    (0..there.len())
        .min_by(|a, b| far(a).total_cmp(&far(b)))
        .map(|column| (row, column))
}

/// How far along its row the middle of a key is, from 0 to 1.
fn middle(row: &[Key], column: usize) -> f32 {
    let all: f32 = row.iter().map(|key| key.width()).sum();
    let before: f32 = row.iter().take(column).map(|key| key.width()).sum();
    let own = row.get(column).map_or(0.0, |key| key.width());
    (before + own / 2.0) / all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_can_be_reached_with_the_arrows() {
        for language in [Language::English, Language::Turkish] {
            let rows = rows(language);
            let mut seen = vec![(0, 0)];
            let mut next = 0;
            while let Some(&place) = seen.get(next) {
                next += 1;
                for way in [
                    NavDirection::Up,
                    NavDirection::Down,
                    NavDirection::Left,
                    NavDirection::Right,
                ] {
                    if let Some(to) = step(&rows, place, way)
                        && !seen.contains(&to)
                    {
                        seen.push(to);
                    }
                }
            }
            assert_eq!(seen.len(), rows.iter().map(Vec::len).sum::<usize>());
        }
    }

    #[test]
    fn up_and_down_stay_below_each_other() {
        let rows = rows(Language::English);
        assert_eq!(step(&rows, (1, 0), NavDirection::Down), Some((2, 0)));
        assert_eq!(step(&rows, (1, 9), NavDirection::Down), Some((2, 8)));
        assert_eq!(key(&rows, (4, 1)), Some(Key::Space));
        assert_eq!(step(&rows, (3, 3), NavDirection::Down), Some((4, 1)));
        assert_eq!(step(&rows, (0, 4), NavDirection::Up), None);
        assert_eq!(step(&rows, (0, 9), NavDirection::Right), None);
    }

    #[test]
    fn typing_keeps_a_name_tidy() {
        let mut text = String::new();
        Key::Space.press(&mut text);
        Key::Letter('a').press(&mut text);
        Key::Space.press(&mut text);
        Key::Space.press(&mut text);
        Key::Letter('ğ').press(&mut text);
        assert_eq!(text, "a ğ");
        Key::Delete.press(&mut text);
        assert_eq!(text, "a ");
        Key::Clear.press(&mut text);
        assert!(text.is_empty());
    }
}
