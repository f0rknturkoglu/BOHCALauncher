//! Measures how smoothly the games run, if the person wants that and Windows allows it.
use super::{Settings, sessions::Sessions};
use bohca_core::frames::{ENOUGH, GameRate};
use bohca_platform_windows::{
    frames::{Meter, allowed},
    overlay::front_program,
    process_monitor::is_program_of,
};

#[derive(Default)]
pub(super) struct Frames {
    meter: Option<Meter>,
    /// The program that was in front last.
    front: u32,
}

impl Frames {
    /// Follows what runs now and what the settings say.
    pub(super) fn follow(&mut self, settings: &Settings, sessions: &Sessions) {
        // Another game may have started, to which the same program belongs.
        self.front = 0;
        if !settings.measure_frames || !sessions.any() {
            self.meter = None;
        } else if self.meter.is_none() && allowed() {
            match Meter::start() {
                Ok(meter) => self.meter = Some(meter),
                Err(error) => {
                    tracing::warn!(error = %format!("{error:#}"), "Frame rates cannot be measured");
                }
            }
        }
    }

    /// Only the game in front is measured: in the background many hold themselves back.
    pub(super) fn look(&mut self, sessions: &Sessions) {
        let Some(meter) = &self.meter else { return };
        let front = front_program();
        if front == self.front {
            return;
        }
        self.front = front;
        let game = (sessions.running().into_iter())
            .find(|(_, folders)| is_program_of(front, folders))
            .map(|(game, _)| (front, game));
        meter.front(game);
    }

    pub(super) fn so_far(&self, game: &str) -> Option<GameRate> {
        self.meter.as_ref()?.so_far(game)
    }

    /// The game is over. Nothing if it was too short to say anything.
    pub(super) fn finish(&mut self, game: &str) -> Option<GameRate> {
        (self.meter.as_ref()?.finish(game)).filter(|rate| rate.seconds >= ENOUGH)
    }
}
