//! Games that run, and the ways to start one without opening BOHCA first.
use super::{BohcaApp, assets::Icon, edits::Offer};
use crate::worker::Command;
use bohca_core::{OnController, panel::PadKey, t};
use bohca_platform_windows::{close_game::Closed, shortcuts::Place};
use gpui::{Context, Window};
use std::{
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};

/// How long a first click waits for the second.
const SURE: Duration = Duration::from_secs(5);
/// As many as Windows shows without a longer list.
const RECENT: usize = 5;

/// How far closing a game is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Closing {
    /// Clicked once; not everything may be saved yet.
    Unsure(Instant),
    Asked,
    /// It was asked and stayed open.
    Refused,
}

/// What the thread that reads the controllers saw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PadNews {
    /// One was switched on.
    Arrived,
    /// The Xbox or PlayStation button was pressed.
    Home,
    /// Pressed while View was held.
    Key(PadKey),
}

/// What the thread that reads the controllers has to look out for.
#[derive(Default)]
pub(super) struct PadWants {
    /// The button of the maker.
    pub home: AtomicBool,
    /// Two buttons at once, while a game runs.
    pub keys: AtomicBool,
    /// The in-game panel is open and wants everything.
    pub panel: AtomicBool,
}

impl BohcaApp {
    /// A controller was switched on, or asks for couch mode. Never while something is played or
    /// fills the screen: then it is meant for that.
    pub(super) fn on_pad_news(
        &mut self,
        news: PadNews,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let PadNews::Key(key) = news {
            self.on_pad_key(key, cx);
            return;
        }
        if self.couch.is_some() && !self.in_tray && window.is_window_active()
            || !self.playing.is_empty()
            || self.smoke.enabled
        {
            return;
        }
        let in_front = !self.in_tray && window.is_window_active();
        let opens = match (news, self.settings.couch_on_controller) {
            (PadNews::Home, _) | (PadNews::Arrived, OnController::Open) => true,
            (PadNews::Key(_), _) | (PadNews::Arrived, OnController::Nothing) => false,
            (PadNews::Arrived, OnController::Offer) => {
                if in_front && self.couch.is_none() {
                    let text = t!("couch.a_controller_is_there").into();
                    self.show_toast(text, Some(Offer::CouchMode), cx);
                }
                false
            }
        };
        if opens && (in_front || !bohca_platform_windows::overlay::screen_is_taken()) {
            self.leave_tray(window, cx);
            self.couch_due = self.couch.is_none();
        }
    }
    pub(super) fn close_label(&self, game: &str) -> &'static str {
        match self.closing.get(game) {
            None => t!("running.close_game"),
            Some(Closing::Unsure(_)) => t!("running.click_again"),
            Some(Closing::Asked) => t!("running.closing"),
            Some(Closing::Refused) => t!("running.force"),
        }
    }

    pub(super) fn pause_label(&self, game: &str) -> (&'static str, Icon) {
        if self.paused.iter().any(|id| id == game) {
            (t!("running.count_again"), Icon::Play)
        } else {
            (t!("running.pause_count"), Icon::Pause)
        }
    }

    /// Stops counting the time of a running game, or counts it again.
    pub(super) fn pause_count(&mut self, game: &str) {
        self.send(Command::PauseCount {
            game: game.to_owned(),
            paused: !self.paused.iter().any(|id| id == game),
        });
    }

    pub(super) fn on_paused(&mut self, paused: Vec<String>, cx: &mut Context<Self>) {
        self.paused = paused;
        let on = (self.overlay_game_id.as_ref()).is_some_and(|game| self.paused.contains(game));
        if let Some(panel) = self.overlay_window {
            let _ = panel.update(cx, |panel, _, cx| panel.set_paused(on, cx));
        }
        cx.notify();
    }

    /// One step further in closing a game.
    pub(super) fn close_running_game(&mut self, game: &str, cx: &mut Context<Self>) {
        if !self.playing.iter().any(|id| id == game) {
            return;
        }
        let next = match self.closing.get(game) {
            None => Closing::Unsure(Instant::now()),
            Some(Closing::Asked) => return,
            Some(before) => {
                let force = *before == Closing::Refused;
                self.send(Command::CloseGame {
                    game: game.to_owned(),
                    force,
                });
                Closing::Asked
            }
        };
        self.closing.insert(game.to_owned(), next);
        if let Closing::Unsure(_) = next {
            let game = game.to_owned();
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SURE).await;
                let _ = this.update(cx, |app, cx| {
                    if app.closing.get(&game) == Some(&next) {
                        app.closing.remove(&game);
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        cx.notify();
    }

    pub(super) fn on_game_close(&mut self, game: String, closed: Closed, cx: &mut Context<Self>) {
        if closed == Closed::Gone {
            self.closing.remove(&game);
        } else if self.playing.contains(&game) {
            let title = (self.data.games.iter())
                .find(|known| known.id == game)
                .map(|known| known.title.clone())
                .unwrap_or_default();
            self.show_toast(t!("running.still_open", title = title), None, cx);
            self.closing.insert(game, Closing::Refused);
        }
        cx.notify();
    }

    pub(super) fn make_shortcut(&mut self, game: &str, place: Place, cx: &mut Context<Self>) {
        self.context_menu = None;
        self.send(Command::Shortcut {
            game: game.to_owned(),
            place,
        });
        cx.notify();
    }

    /// The games played last go into the menus of the tray icon and of the taskbar.
    pub(super) fn show_recent_games(&mut self) {
        if self.smoke.enabled {
            return;
        }
        let mut played: Vec<_> = (self.data.games.iter())
            .filter(|game| game.last_played.is_some() && self.preferred_ready(game))
            .collect();
        played.sort_by_key(|game| std::cmp::Reverse(game.last_played));
        let recent: Vec<_> = (played.into_iter().take(RECENT))
            .map(|game| (game.id.clone(), game.title.clone()))
            .collect();
        if self.recent_games.as_ref() == Some(&recent) {
            return;
        }
        if let Some(tray) = &self.tray {
            tray.set_recent(recent.clone());
        }
        self.send(Command::ShowRecent(
            recent.iter().map(|(id, _)| id.clone()).collect(),
        ));
        self.recent_games = Some(recent);
    }

    /// A shortcut, the taskbar or the tray icon asked for this game. BOHCA itself only comes
    /// up when it cannot be started.
    pub(super) fn play_from_outside(
        &mut self,
        game: String,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if !self.loaded {
            self.play_due = Some(game);
            return;
        }
        let known = self.data.games.iter().find(|known| known.id == game);
        if known.is_some_and(|known| self.preferred_ready(known)) {
            self.played_outside = Some(Instant::now());
            self.launch_game(&game);
            return;
        }
        let known = known.is_some();
        self.leave_tray(window, cx);
        if known {
            self.open_game_details(game, cx);
        } else {
            self.error = Some(t!("common.game_no_longer_exists").into());
        }
    }

    /// The window is not there to show why a shortcut did nothing.
    pub(super) fn tell_outside(&self, error: &str) {
        let recent = (self.played_outside).is_some_and(|at| at.elapsed() < Duration::from_secs(10));
        if self.in_tray
            && recent
            && let Some(tray) = &self.tray
        {
            tray.show_notification("BOHCA", error);
        }
    }
}
