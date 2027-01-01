//! While a game covers the window, BOHCA draws nothing and gives the memory of the graphics card
//! back. The pictures are on the disk, so they are there again within a moment.
use super::BohcaApp;
use gpui::{Context, Subscription, Task, Window};
use std::time::Duration;

const LOOK: Duration = Duration::from_millis(500);
/// Somebody who only looks away for a moment finds everything as it was.
const LOOKS: u32 = 10;

#[derive(Default)]
pub(super) struct Rest {
    pub now: bool,
    covered: u32,
    watch: Option<(Task<()>, Subscription)>,
}

/// Lets a test window rest without a game.
fn is_test() -> bool {
    cfg!(debug_assertions) && std::env::var_os("BOHCA_TEST_REST").is_some()
}

impl BohcaApp {
    /// Looks now and then for as long as something is played.
    pub(super) fn rest_while_playing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.rest.watch.is_some() || (self.playing.is_empty() && !is_test()) {
            return;
        }
        let task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(LOOK).await;
                let goes_on = this.update(cx, |app, cx| {
                    app.look_at_cover(cx);
                    let goes_on = !app.playing.is_empty() || is_test();
                    if !goes_on {
                        app.wake_up(cx);
                        app.rest.watch = None;
                    }
                    goes_on
                });
                if !matches!(goes_on, Ok(true)) {
                    break;
                }
            }
        });
        let seen = cx.observe_window_activation(window, |app, window, cx| {
            if window.is_window_active() {
                app.wake_up(cx);
            }
        });
        self.rest.watch = Some((task, seen));
    }

    fn look_at_cover(&mut self, cx: &mut Context<Self>) {
        // BOHCA's own panel lies over the game, which still covers this window.
        if self.overlay_window.is_some() {
            return;
        }
        if !bohca_platform_windows::overlay::is_covered(self.native_window) {
            return self.wake_up(cx);
        }
        self.rest.covered = (self.rest.covered + 1).min(LOOKS);
        if self.rest.covered == LOOKS && !self.rest.now {
            self.rest.now = true;
            cx.notify();
        }
    }

    fn wake_up(&mut self, cx: &mut Context<Self>) {
        self.rest.covered = 0;
        if std::mem::take(&mut self.rest.now) {
            cx.notify();
        }
    }
}
