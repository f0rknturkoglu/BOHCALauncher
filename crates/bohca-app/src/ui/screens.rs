//! What the main screen is like while a game runs, in the window where a game is edited.
use super::{
    BohcaApp,
    components::btn_compact,
    theme::{RADIUS_MD, SPACE_2, SPACE_3, TEXT_SM, ThemeTokens},
};
use crate::worker::Command;
use bohca_core::{
    Game,
    game_screen::{GameScreen, nearest},
    t,
};
use bohca_platform_windows::screen_mode;
use gpui::{Context, Div, FontWeight, SharedString, div, prelude::*, px};

/// Smaller ones are of no use to a game on today's Windows.
const SMALLEST: (u32, u32) = (1024, 720);

impl BohcaApp {
    /// Asks Windows what the screen can show, while nothing waits for it.
    pub(super) fn look_at_the_screen(&mut self, cx: &mut Context<Self>) {
        let look = cx
            .background_executor()
            .spawn(async { (screen_mode::modes(), screen_mode::now()) });
        cx.spawn(async move |this, cx| {
            let found = look.await;
            let _ = this.update(cx, |app, cx| {
                app.screen = Some(found);
                cx.notify();
            });
        })
        .detach();
    }

    fn set_game_screen(&mut self, game: &str, screen: GameScreen, cx: &mut Context<Self>) {
        if screen.is_empty() {
            self.settings.game_screens.remove(game);
        } else {
            self.settings.game_screens.insert(game.to_owned(), screen);
        }
        self.send(Command::Settings(Box::new(self.settings.clone())));
        cx.notify();
    }

    pub(super) fn render_game_screen(
        &self,
        game: &Game,
        theme: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let chosen = (self.settings.game_screens.get(&game.id).copied()).unwrap_or_default();
        let small = |text: &'static str| {
            div()
                .text_size(TEXT_SM)
                .text_color(theme.text_muted)
                .child(text)
        };
        let row = || div().flex().flex_row().flex_wrap().gap(px(6.0));
        let choice =
            |id: String, label: SharedString, screen: GameScreen, cx: &mut Context<Self>| {
                let game = game.id.clone();
                btn_compact(SharedString::from(id), theme, label, None, screen == chosen).on_click(
                    cx.listener(move |this, _, _, cx| this.set_game_screen(&game, screen, cx)),
                )
            };
        let card = div()
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .p(SPACE_3)
            .rounded(RADIUS_MD)
            .bg(theme.faint_bg)
            .border_1()
            .border_color(theme.border_subtle)
            .child(
                div()
                    .text_size(px(13.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child(t!("screen.title")),
            )
            .child(small(t!("screen.note")));
        let Some((modes, now)) = &self.screen else {
            return card;
        };
        let rate = chosen.mode.or(now.mode).map_or(60, |mode| mode.hz);
        let mut sizes: Vec<(u32, u32)> = modes.iter().map(|mode| mode.size()).collect();
        sizes.dedup();
        sizes.retain(|size| {
            size.0 >= SMALLEST.0 && size.1 >= SMALLEST.1
                || chosen.mode.is_some_and(|mode| mode.size() == *size)
        });
        let mut all = row().child(choice(
            "screen-same".into(),
            t!("screen.as_it_is").into(),
            GameScreen {
                mode: None,
                ..chosen
            },
            cx,
        ));
        for size in sizes {
            // The one that is chosen keeps its rate.
            let mode = (chosen.mode)
                .filter(|mode| mode.size() == size)
                .or_else(|| nearest(modes, size, rate));
            all = all.child(choice(
                format!("screen-{}-{}", size.0, size.1),
                format!("{} × {}", size.0, size.1).into(),
                GameScreen { mode, ..chosen },
                cx,
            ));
        }
        let mut card = card.child(small(t!("screen.size"))).child(all);
        if let Some(mode) = chosen.mode {
            let mut rates = row();
            for other in modes.iter().filter(|other| other.size() == mode.size()) {
                rates = rates.child(choice(
                    format!("screen-hz-{}", other.hz),
                    format!("{} Hz", other.hz).into(),
                    GameScreen {
                        mode: Some(*other),
                        ..chosen
                    },
                    cx,
                ));
            }
            card = card.child(small(t!("screen.rate"))).child(rates);
        }
        if now.hdr.is_some() || chosen.hdr.is_some() {
            let mut hdr = row();
            for (id, label, value) in [
                ("same", t!("screen.as_it_is"), None),
                ("on", t!("couch.on"), Some(true)),
                ("off", t!("couch.off"), Some(false)),
            ] {
                hdr = hdr.child(choice(
                    format!("screen-hdr-{id}"),
                    label.into(),
                    GameScreen {
                        hdr: value,
                        ..chosen
                    },
                    cx,
                ));
            }
            card = card.child(small("HDR")).child(hdr);
        }
        card
    }
}
