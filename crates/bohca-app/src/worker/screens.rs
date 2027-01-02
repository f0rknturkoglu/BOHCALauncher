//! The screen of a game, from the start until the game is over.
use super::{PathBuf, Settings};
use bohca_core::game_screen::GameScreen;
use bohca_platform_windows::screen_mode;

pub(super) struct Screens {
    note: PathBuf,
    /// The session that the screen was changed for.
    session: Option<String>,
    works: bool,
}

impl Screens {
    /// A note from before means that BOHCA went without putting the screen back.
    pub(super) fn new(root: &std::path::Path) -> Self {
        let screens = Self {
            note: screen_mode::note_in(root),
            session: None,
            works: !cfg!(test),
        };
        screens.put_back();
        screens
    }

    fn put_back(&self) {
        if let Err(error) = screen_mode::put_back(&self.note) {
            tracing::warn!(error = %format!("{error:#}"), "The screen could not be put back");
        }
    }

    pub(super) fn wanted(&self, settings: &Settings, game: &str) -> Option<GameScreen> {
        (settings.game_screens.get(game).copied()).filter(|screen| self.works && !screen.is_empty())
    }

    /// A game that starts while another one has changed the screen is left with that.
    pub(super) fn change(&mut self, wanted: GameScreen, session: &str) -> anyhow::Result<()> {
        if self.session.is_some() {
            return Ok(());
        }
        if screen_mode::change(wanted, &self.note)? {
            self.session = Some(session.to_owned());
            if let Err(error) = screen_mode::have_it_minded(&self.note) {
                tracing::warn!(error = %format!("{error:#}"), "Nobody minds the screen");
            }
        }
        Ok(())
    }

    /// The game of a session is over, or was never seen.
    pub(super) fn over(&mut self, session: &str) {
        if self.session.as_deref() == Some(session) {
            self.session = None;
            self.put_back();
        }
    }
}

impl Drop for Screens {
    fn drop(&mut self) {
        if self.session.is_some() {
            self.put_back();
        }
    }
}
