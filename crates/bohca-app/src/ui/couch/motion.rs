//! Numbers that glide to where they should be.
use std::time::{Duration, Instant};

const GLIDE: Duration = Duration::from_millis(280);

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Glide {
    from: f32,
    to: f32,
    since: Option<Instant>,
}

impl Glide {
    /// Is there at once.
    pub(super) fn jump(&mut self, to: f32) {
        *self = Self {
            from: to,
            to,
            since: None,
        };
    }

    /// Sets out from wherever it is now.
    pub(super) fn aim(&mut self, to: f32, now: Instant) {
        if self.to != to {
            *self = Self {
                from: self.at(now),
                to,
                since: Some(now),
            };
        }
    }

    pub(super) fn at(&self, now: Instant) -> f32 {
        let Some(since) = self.since else {
            return self.to;
        };
        let along = now.duration_since(since).as_secs_f32() / GLIDE.as_secs_f32();
        if along >= 1.0 {
            return self.to;
        }
        self.to + (self.from - self.to) * (1.0 - along).powi(4)
    }

    pub(super) fn moves(&self, now: Instant) -> bool {
        self.since.is_some_and(|t| now.duration_since(t) < GLIDE)
    }
}

/// The first of `shown` items so that `at` is one of them, moving as little as possible.
pub(super) fn first_shown(first: usize, at: usize, shown: usize, count: usize) -> usize {
    let shown = shown.max(1);
    first
        .clamp((at + 1).saturating_sub(shown), at)
        .min(count.saturating_sub(shown))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_glide_ends_where_it_should_and_can_turn_around() {
        let start = Instant::now();
        let mut glide = Glide::default();
        glide.aim(10.0, start);
        assert_eq!(glide.at(start), 0.0);
        let middle = start + GLIDE / 3;
        let there = glide.at(middle);
        assert!(there > 5.0 && there < 10.0, "{there}");
        glide.aim(0.0, middle);
        assert_eq!(glide.at(middle), there);
        assert!(glide.moves(middle));
        assert_eq!(glide.at(middle + GLIDE), 0.0);
        assert!(!glide.moves(middle + GLIDE));
    }

    #[test]
    fn the_view_moves_no_further_than_it_must() {
        assert_eq!(first_shown(0, 3, 5, 20), 0);
        assert_eq!(first_shown(0, 5, 5, 20), 1);
        assert_eq!(first_shown(8, 6, 5, 20), 6);
        assert_eq!(first_shown(8, 19, 5, 20), 15);
        assert_eq!(first_shown(4, 2, 5, 3), 0);
        assert_eq!(first_shown(0, 0, 0, 0), 0);
    }
}
