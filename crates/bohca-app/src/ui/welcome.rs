//! Welcomes a new person: language, look, games on this PC, accounts, keys and habits. It fills
//! the whole window, every step may be left out, and Settings opens it again.
use super::{
    BohcaApp,
    assets::Icon,
    components::{
        btn_compact, btn_hero, btn_primary, btn_standard, checkbox, display_text, icon_svg,
        provider_mark, spinner, surface_card, text_input::TextInput, tip,
    },
    reach::Reach,
    settings::{CREDENTIAL_SLOTS, CredentialSlot},
    sources::{account_state, key_id},
    state::Surface,
    theme::{
        RADIUS_CONTROL, RADIUS_PILL, RADIUS_SURFACE, SPACE_1, SPACE_2, SPACE_3, SPACE_4, SPACE_5,
        SPACE_6, TEXT_BASE, TEXT_MD, TEXT_SM, TITLEBAR_HEIGHT, ThemeTokens,
    },
};
use crate::worker::Command;
use bohca_core::{
    AccountState, InterfaceSize, Settings, Source, ThemeMode, ThemePalette,
    i18n::{LanguageChoice, text},
    t,
};
use gpui::{
    Animation, AnimationExt, AnyElement, Context, Div, Entity, FontWeight, ObjectFit, Role,
    SharedString, Stateful, Window, WindowAppearance, WindowControlArea, div, ease_out_quint, img,
    linear_color_stop, linear_gradient, prelude::*, px,
};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Hello,
    Look,
    Games,
    Accounts,
    Keys,
    Habits,
    Ready,
}

impl Step {
    const ALL: [Self; 7] = [
        Self::Hello,
        Self::Look,
        Self::Games,
        Self::Accounts,
        Self::Keys,
        Self::Habits,
        Self::Ready,
    ];

    fn at(index: usize) -> Self {
        Self::ALL[index.min(Self::ALL.len() - 1)]
    }

    fn index(self) -> usize {
        self as usize
    }

    fn icon(self) -> Icon {
        match self {
            Self::Hello => Icon::Home,
            Self::Look => Icon::Picture,
            Self::Games => Icon::Library,
            Self::Accounts => Icon::Connections,
            Self::Keys => Icon::Lock,
            Self::Habits => Icon::Filter,
            Self::Ready => Icon::Goal,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Hello => t!("welcome.greeting"),
            Self::Look => t!("welcome.look"),
            Self::Games => t!("welcome.games"),
            Self::Accounts => t!("welcome.accounts"),
            Self::Keys => t!("welcome.keys"),
            Self::Habits => t!("welcome.habits"),
            Self::Ready => t!("welcome.ready"),
        }
    }

    /// The heading and what the step is good for.
    fn told(self) -> (&'static str, &'static str) {
        match self {
            Self::Hello => (t!("welcome.hello"), t!("welcome.hello_note")),
            Self::Look => (t!("welcome.look_title"), t!("welcome.look_note")),
            Self::Games => (t!("welcome.games_title"), t!("welcome.games_note")),
            Self::Accounts => (t!("welcome.accounts_title"), t!("welcome.accounts_note")),
            Self::Keys => (t!("welcome.keys_title"), t!("welcome.keys_note")),
            Self::Habits => (t!("welcome.habits_title"), t!("welcome.habits_note")),
            Self::Ready => (t!("welcome.ready_title"), t!("welcome.ready_note")),
        }
    }
}

/// The stores whose games lie on this PC and can be found without an account.
const LOCAL: [Source; 9] = [
    Source::Steam,
    Source::Epic,
    Source::Gog,
    Source::Amazon,
    Source::Ubisoft,
    Source::BattleNet,
    Source::Ea,
    Source::Rockstar,
    Source::Itch,
];
const ACCOUNTS: [Source; 6] = [
    Source::Steam,
    Source::Epic,
    Source::Gog,
    Source::Xbox,
    Source::Amazon,
    Source::Itch,
];
/// From here on the heading stands beside the content.
const WIDE: f32 = 1120.0;

pub(super) struct Welcome {
    step: Step,
    /// One field for each of `CREDENTIAL_SLOTS`.
    keys: Vec<Entity<TextInput>>,
}

/// What a key is good for, and the picture that stands for it.
fn about_key(slot: &str) -> (&'static str, Option<&'static str>) {
    match slot {
        "steamgriddb" => (t!("welcome.for_covers"), Some("providers/steamgriddb.svg")),
        "igdb_client_id" => (t!("welcome.for_details"), Some("providers/twitch.svg")),
        "igdb_token" => (t!("welcome.for_details_too"), Some("providers/twitch.svg")),
        "steam_key" => (t!("welcome.for_steam"), Some("providers/steam.svg")),
        "itch_key" => (t!("welcome.for_itch"), Some("providers/itch.svg")),
        _ => (t!("welcome.for_retro"), None),
    }
}

fn is_connected(state: AccountState) -> bool {
    matches!(
        state,
        AccountState::Connected | AccountState::Refreshing | AccountState::AuthenticatedLimited
    )
}

fn tile(theme: &ThemeTokens) -> Div {
    div()
        .flex()
        .flex_1()
        .min_w_0()
        .rounded(RADIUS_CONTROL)
        .bg(theme.faint_bg)
        .border_1()
        .border_color(if theme.contrast {
            theme.border
        } else {
            theme.border_subtle
        })
}

fn strong(theme: &ThemeTokens, label: impl Into<SharedString>) -> Div {
    div()
        .text_size(TEXT_MD)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text)
        .child(label.into())
}

fn quiet(theme: &ThemeTokens, label: impl Into<SharedString>) -> Div {
    div()
        .text_size(TEXT_SM)
        .text_color(theme.text_muted)
        .child(label.into())
}

/// Tiles of one width, as many side by side as there is room for.
fn grid(width: f32, least: f32, tiles: Vec<AnyElement>) -> Div {
    let gap = 12.0;
    let columns = ((width + gap) / (least + gap)).floor().max(1.0);
    let each = ((width - gap * (columns - 1.0)) / columns).floor();
    div().flex().flex_row().flex_wrap().gap(px(gap)).children(
        tiles
            .into_iter()
            .map(move |tile| div().flex().w(px(each)).child(tile)),
    )
}

impl BohcaApp {
    /// Opens it where it was left, or at the start.
    pub(super) fn open_setup(&mut self, cx: &mut Context<Self>) {
        let app = cx.entity().downgrade();
        let keys = CREDENTIAL_SLOTS.map(|CredentialSlot { id: slot, .. }| {
            let app = app.clone();
            cx.new(|cx| {
                TextInput::new(cx, "app.paste_api_key_or_token")
                    .masked(true)
                    .on_submit(move |_, window, cx| {
                        // The field is still busy with the key that was pressed.
                        let app = app.clone();
                        window.defer(cx, move |window, cx| {
                            let _ = app.update(cx, |app, cx| app.save_typed_key(slot, window, cx));
                        });
                    })
            })
        });
        let keys = keys.into();
        let step = if self.settings.setup_complete {
            0
        } else {
            self.settings.setup_step
        };
        self.welcome = Some(Welcome {
            step: Step::at(step),
            keys,
        });
        cx.notify();
    }

    /// At the first start. Whoever has a library already is only offered it.
    pub(super) fn welcome_if_due(&mut self, cx: &mut Context<Self>) {
        if self.welcome_due && self.loaded && self.settings_initialized {
            self.welcome_due = false;
            let is_new = self.data.games.is_empty() || self.settings.setup_step > 0;
            if !self.settings.setup_complete && is_new {
                // Prices and licences depend on it, so begin with the country Windows is set to.
                if self.settings.setup_step == 0
                    && let Some(country) = bohca_platform_windows::system_country()
                {
                    self.settings.store_market.clone_from(&country);
                    (self.store_market_input).update(cx, |i, cx| i.set_text(country, cx));
                    self.send(Command::Settings(self.settings.clone()));
                }
                self.open_setup(cx);
            }
        }
    }

    pub(super) fn step_welcome(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(welcome) = &self.welcome else { return };
        let index = welcome.step.index();
        if forward && index + 1 == Step::ALL.len() {
            self.finish_welcome(cx);
        } else if forward {
            self.show_welcome_step(Step::at(index + 1), cx);
        } else {
            self.show_welcome_step(Step::at(index.saturating_sub(1)), cx);
        }
    }

    fn show_welcome_step(&mut self, step: Step, cx: &mut Context<Self>) {
        if let Some(welcome) = &mut self.welcome {
            welcome.step = step;
            self.welcome_scroll.set_offset(gpui::Point::default());
            if !self.settings.setup_complete {
                self.settings.setup_step = step.index();
                self.send(Command::Settings(self.settings.clone()));
            }
            cx.notify();
        }
    }

    fn finish_welcome(&mut self, cx: &mut Context<Self>) {
        self.welcome = None;
        self.settings.setup_complete = true;
        self.settings.setup_step = 0;
        self.send(Command::Settings(self.settings.clone()));
        // The key may have come after the sign-in, and only both together show what is owned.
        if !self.settings.steam_id.is_empty() && self.has_key("steam_key") && !self.settings.offline
        {
            self.send(Command::SteamOwned);
        }
        self.go_to(Surface::Home, cx);
        cx.notify();
    }

    fn has_key(&self, slot: &str) -> bool {
        self.credentials.get(slot).copied().unwrap_or(false)
    }

    fn save_typed_key(&mut self, slot: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let place = CREDENTIAL_SLOTS.iter().position(|s| s.id == slot);
        let field = (self.welcome.as_ref()).and_then(|w| w.keys.get(place?).cloned());
        let Some(field) = field else { return };
        let value = field.read(cx).text().trim().to_owned();
        // The names that belong to a key are kept with the same click.
        let name = self.retro_name_input.read(cx).text().trim().to_owned();
        let steam = self.steam_id_input.read(cx).text().trim().to_owned();
        let kept = (
            self.settings.retro_name.clone(),
            self.settings.steam_id.clone(),
        );
        match slot {
            "retro_key" => self.settings.retro_name = name,
            "steam_key" => self.settings.steam_id = steam,
            _ => {}
        }
        if kept.0 != self.settings.retro_name || kept.1 != self.settings.steam_id {
            self.send(Command::Settings(self.settings.clone()));
        }
        // After the names, because the key is tried out at once.
        if !value.is_empty() {
            self.send(Command::Secret {
                slot: slot.into(),
                value,
            });
            field.update(cx, |field, cx| field.clear(window, cx));
        }
        cx.notify();
    }

    pub(super) fn render_welcome(
        &self,
        theme: &ThemeTokens,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let welcome = self.welcome.as_ref()?;
        let step = welcome.step;
        let view = window.viewport_size();
        let (width, height): (f32, f32) = (view.width.into(), view.height.into());
        let is_low = height < 760.0;
        let is_first = step == Step::Hello;
        // The first step greets without the list of what is to come.
        let is_wide = width >= WIDE && !is_first;
        let edge = if width >= WIDE { 56.0 } else { 32.0 };
        let side = if is_wide { 320.0 } else { 0.0 };
        let room = width - 2.0 * edge - if is_wide { side + 64.0 } else { 0.0 };
        let room = room.min(if is_first { 760.0 } else { 980.0 });

        let body = match step {
            Step::Hello => self.welcome_hello(theme, room, cx),
            Step::Look => self.welcome_look(theme, room, cx),
            Step::Games => self.welcome_games(theme, room, cx),
            Step::Accounts => self.welcome_accounts(theme, room, cx),
            Step::Keys => self.welcome_keys(theme, welcome, room, cx),
            Step::Habits => self.welcome_habits(theme, cx),
            Step::Ready => self.welcome_ready(theme, room),
        };
        let (title, note) = step.told();
        let greeting = is_first.then(|| {
            let logo = img(SharedString::from("brand/bohca-logo.svg"))
                .size(px(if is_low { 72.0 } else { 124.0 }))
                .object_fit(ObjectFit::Contain);
            div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .items_center()
                .gap(SPACE_4)
                .child(logo)
                .child(
                    display_text(if is_low { 40.0 } else { 52.0 }, theme.text, title).text_center(),
                )
                .child(
                    div()
                        .max_w(px(560.0))
                        .text_center()
                        .text_size(px(17.0))
                        .line_height(px(26.0))
                        .text_color(theme.text_muted)
                        .child(note),
                )
        });
        let heading = greeting.unwrap_or_else(|| {
            div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .gap(SPACE_3)
                .child(
                    div()
                        .text_size(TEXT_BASE)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.accent_text)
                        .child(t!(
                            "welcome.step_of",
                            step = step.index() + 1,
                            steps = Step::ALL.len()
                        )),
                )
                .child(display_text(
                    if is_wide { 38.0 } else { 32.0 },
                    theme.text,
                    title,
                ))
                .child(
                    div()
                        .max_w(px(620.0))
                        .text_size(px(15.0))
                        .line_height(px(23.0))
                        .text_color(theme.text_muted)
                        .child(note),
                )
        });
        let content = div()
            .id("welcome-scroll")
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_y_scroll()
            .track_scroll(&self.welcome_scroll)
            // In the middle, unless there is more than fits.
            .when(is_first, |d| d.flex().flex_col().items_center())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w(px(room))
                    .flex_shrink_0()
                    .pb(SPACE_6)
                    .gap(if is_first && !is_low {
                        px(40.0)
                    } else {
                        SPACE_6
                    })
                    .when(is_first, |d| d.my_auto())
                    .child(heading)
                    .child(body)
                    .with_animation(
                        ("welcome-step", step.index()),
                        Animation::new(Duration::from_millis(320)).with_easing(ease_out_quint()),
                        |el, delta| el.opacity(delta).pt(px(14.0 * (1.0 - delta))),
                    ),
            );

        Some(
            div()
                .id("welcome")
                .occlude()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .bg(theme.panel_fill)
                .child(div().absolute().inset_0().bg(linear_gradient(
                    155.0,
                    linear_color_stop(
                        theme.accent.opacity(if is_first { 0.16 } else { 0.08 }),
                        0.0,
                    ),
                    linear_color_stop(theme.accent.opacity(0.0), 0.6),
                )))
                .child(self.welcome_bar(theme, window, cx))
                .child(
                    div()
                        .relative()
                        .flex()
                        .flex_row()
                        .flex_1()
                        .min_h_0()
                        .px(px(edge))
                        .pt(px(if is_wide { 28.0 } else { 12.0 }))
                        .gap(px(64.0))
                        .when(is_wide, |d| {
                            d.child(self.welcome_steps(theme, step, side, cx))
                        })
                        .child(content),
                )
                .child(self.welcome_footer(theme, step, edge, is_wide, cx)),
        )
    }

    /// Moves the window and closes it, like the title bar that it stands for.
    fn welcome_bar(&self, theme: &ThemeTokens, window: &Window, cx: &mut Context<Self>) -> Div {
        div()
            .relative()
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .h(px(TITLEBAR_HEIGHT))
            .child(
                div()
                    .id("welcome-drag")
                    .flex_1()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag),
            )
            .child(
                btn_compact(
                    "welcome-skip",
                    theme,
                    if self.settings.setup_complete {
                        t!("welcome.close")
                    } else {
                        t!("welcome.skip")
                    },
                    None,
                    false,
                )
                .self_start()
                .mt(px(5.0))
                .mr(SPACE_3)
                .on_click(cx.listener(|this, _, _, cx| this.finish_welcome(cx))),
            )
            .child(self.window_controls(theme, window))
    }

    /// The steps one below the other. Any of them can be opened at any time.
    fn welcome_steps(
        &self,
        theme: &ThemeTokens,
        now: Step,
        width: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let steps = Step::ALL.map(|step| {
            let is_now = step == now;
            let is_done = step.index() < now.index();
            let ink = if is_now {
                theme.accent_text
            } else {
                theme.text_muted
            };
            let hover = theme.glass;
            div()
                .id(("welcome-step-to", step.index()))
                .reach(Role::Tab, step.name())
                .aria_selected(is_now)
                .flex()
                .flex_row()
                .items_center()
                .gap(SPACE_3)
                .h(px(46.0))
                .px(SPACE_3)
                .rounded(RADIUS_CONTROL)
                .cursor_pointer()
                .when(is_now, |d| d.bg(theme.selection_bg))
                .when(!is_now, |d| d.hover(move |s| s.bg(hover)))
                .on_click(cx.listener(move |this, _, _, cx| this.show_welcome_step(step, cx)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .size(px(28.0))
                        .rounded(RADIUS_PILL)
                        .bg(if is_done { theme.accent } else { theme.glass })
                        .child(icon_svg(
                            if is_done { Icon::Check } else { step.icon() },
                            14.0,
                            if is_done { theme.accent_contrast } else { ink },
                        )),
                )
                .child(
                    div()
                        .text_size(TEXT_MD)
                        .font_weight(if is_now {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(if is_now { theme.text } else { theme.text_muted })
                        .child(step.name()),
                )
        });
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(px(width))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(SPACE_3)
                    .px(SPACE_3)
                    .pb(px(28.0))
                    .child(
                        img(SharedString::from("brand/bohca-logo.svg"))
                            .size(px(44.0))
                            .object_fit(ObjectFit::Contain),
                    )
                    .child(display_text(24.0, theme.text, "BOHCA")),
            )
            .child(div().flex().flex_col().gap(SPACE_1).children(steps))
    }

    fn welcome_footer(
        &self,
        theme: &ThemeTokens,
        now: Step,
        edge: f32,
        is_wide: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let dots = Step::ALL.map(|step| {
            div()
                .id(("welcome-dot", step.index()))
                .reach(Role::Tab, step.name())
                .aria_selected(step == now)
                .flex()
                .items_center()
                .h(px(24.0))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| this.show_welcome_step(step, cx)))
                .child(
                    div()
                        .w(px(if step == now { 26.0 } else { 10.0 }))
                        .h(px(6.0))
                        .rounded(RADIUS_PILL)
                        .bg(if step.index() <= now.index() {
                            theme.accent
                        } else {
                            theme.glass_hover
                        }),
                )
        });
        let busy = self.is_busy() && !self.status.is_empty();
        div()
            .relative()
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .gap(SPACE_4)
            .h(px(84.0))
            .px(px(edge))
            .border_t_1()
            .border_color(theme.border_subtle)
            .when(!is_wide, |d| {
                d.child(div().flex().flex_row().gap(px(6.0)).children(dots))
            })
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(SPACE_2)
                    .when(busy, |d| {
                        d.child(spinner("welcome-busy", 14.0, theme.accent_text))
                            .child(quiet(theme, self.status.clone()).min_w_0().truncate())
                    }),
            )
            .when(now != Step::Hello, |d| {
                d.child(
                    btn_standard(
                        "welcome-back",
                        theme,
                        t!("settings.back"),
                        Some(Icon::Back),
                        false,
                    )
                    .h(px(50.0))
                    .px(SPACE_5)
                    .on_click(cx.listener(|this, _, _, cx| this.step_welcome(false, cx))),
                )
            })
            .child(
                btn_hero(
                    "welcome-next",
                    theme,
                    match now {
                        Step::Hello => t!("welcome.start"),
                        Step::Ready => t!("welcome.to_the_library"),
                        _ => t!("welcome.next"),
                    },
                    Some(if now == Step::Ready {
                        Icon::Library
                    } else {
                        Icon::Forward
                    }),
                )
                .on_click(cx.listener(|this, _, _, cx| this.step_welcome(true, cx))),
            )
    }

    fn welcome_hello(&self, theme: &ThemeTokens, room: f32, cx: &mut Context<Self>) -> Div {
        let languages = LanguageChoice::ALL.map(|choice| {
            let is_chosen = self.settings.language == choice;
            let hover = theme.glass;
            tile(theme)
                .id(("welcome-language", choice as usize))
                .reach(Role::RadioButton, choice.label())
                .aria_selected(is_chosen)
                .items_center()
                .justify_between()
                .h(px(44.0))
                .px(SPACE_3)
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .when(is_chosen, |d| {
                    d.bg(theme.selection_bg).border_color(theme.accent)
                })
                .on_click(cx.listener(move |this, _, _, cx| this.choose_language(choice, cx)))
                .child(strong(theme, choice.label()))
                .when(is_chosen, |d| {
                    d.child(icon_svg(Icon::Installed, 18.0, theme.accent_text))
                })
                .into_any_element()
        });
        let promises = [
            (
                Icon::Library,
                t!("welcome.one_place"),
                t!("welcome.one_place_note"),
            ),
            (
                Icon::Lock,
                t!("welcome.stays_here"),
                t!("welcome.stays_here_note"),
            ),
            (
                Icon::Goal,
                t!("welcome.no_duty"),
                t!("welcome.no_duty_note"),
            ),
        ]
        .map(|(icon, title, note)| {
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .flex_col()
                .items_center()
                .text_center()
                .gap(SPACE_2)
                .px(SPACE_3)
                .child(icon_svg(icon, 24.0, theme.accent_text))
                .child(strong(theme, title))
                .child(
                    quiet(theme, note)
                        .text_size(TEXT_BASE)
                        .line_height(px(20.0)),
                )
                .into_any_element()
        });
        div()
            .flex()
            .flex_col()
            .gap(px(28.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(SPACE_3)
                    .child(strong(theme, t!("welcome.choose_a_language")).text_center())
                    .child(grid(room, 165.0, languages.into())),
            )
            .child(grid(room, 200.0, promises.into()))
    }

    fn welcome_look(&self, theme: &ThemeTokens, room: f32, cx: &mut Context<Self>) -> Div {
        let modes = ThemeMode::ALL.map(|mode| {
            btn_standard(
                ("welcome-mode", mode as usize),
                theme,
                mode.label(),
                None,
                self.settings.theme_mode == mode,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.settings.theme_mode = mode;
                this.settings.dark_mode = mode != ThemeMode::Light;
                this.refresh_theme(window.appearance(), cx);
                this.send(Command::Settings(this.settings.clone()));
                cx.notify();
            }))
        });
        let (shown_as, appearance) = if theme.dark {
            (ThemeMode::Dark, WindowAppearance::Dark)
        } else {
            (ThemeMode::Light, WindowAppearance::Light)
        };
        let palettes = ThemePalette::ALL.iter().enumerate().map(|(n, &palette)| {
            let is_chosen = self.settings.theme_palette == palette;
            let colours =
                ThemeTokens::resolve_with_system(shown_as, palette, appearance, &self.system_theme);
            let line = |width: f32, colour| {
                div()
                    .w(px(width))
                    .h(px(7.0))
                    .rounded(RADIUS_PILL)
                    .bg(colour)
            };
            tile(theme)
                .id(("welcome-palette", n))
                .reach(Role::RadioButton, palette.label())
                .aria_selected(is_chosen)
                .flex_col()
                .overflow_hidden()
                .cursor_pointer()
                .hover(|s| s.border_color(theme.border_hover))
                .when(is_chosen, |d| d.border_color(theme.accent))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.settings.theme_palette = palette;
                    this.refresh_theme(window.appearance(), cx);
                    this.send(Command::Settings(this.settings.clone()));
                    cx.notify();
                }))
                // A small BOHCA in these colours.
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .h(px(78.0))
                        .bg(colours.panel_fill)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(7.0))
                                .w(px(46.0))
                                .p(px(10.0))
                                .bg(colours.faint_bg)
                                .child(line(20.0, colours.accent))
                                .child(line(26.0, colours.text_muted.opacity(0.5)))
                                .child(line(22.0, colours.text_muted.opacity(0.5))),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .justify_end()
                                .gap(px(8.0))
                                .p(px(12.0))
                                .child(line(70.0, colours.text))
                                .child(line(38.0, colours.accent)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .h(px(38.0))
                        .px(SPACE_3)
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(TEXT_BASE)
                                .text_color(theme.text)
                                .child(palette.label()),
                        )
                        .when(is_chosen, |d| {
                            d.child(icon_svg(Icon::Installed, 16.0, theme.accent_text))
                        }),
                )
                .into_any_element()
        });
        let palettes = palettes.collect();
        let sizes = InterfaceSize::ALL.map(|size| {
            let label: SharedString = match size {
                InterfaceSize::System => t!("core.same_as_windows").into(),
                _ => t!("settings.percent", percent = size.percent(100)).into(),
            };
            btn_standard(
                ("welcome-size", size as usize),
                theme,
                label,
                None,
                self.settings.interface_size == size,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings.interface_size = size;
                this.keep_assists(cx);
            }))
        });
        let row = || div().flex().flex_row().flex_wrap().gap(SPACE_2);
        let part = |title: &'static str, content: Div| {
            div()
                .flex()
                .flex_col()
                .gap(SPACE_3)
                .child(strong(theme, title))
                .child(content)
        };
        div()
            .flex()
            .flex_col()
            .gap(SPACE_6)
            .child(part(t!("settings.theme_mode"), row().children(modes)))
            .child(part(
                t!("settings.color_palette"),
                grid(room, 180.0, palettes),
            ))
            .child(part(t!("settings.interface_size"), row().children(sizes)))
    }

    fn welcome_games(&self, theme: &ThemeTokens, room: f32, cx: &mut Context<Self>) -> Div {
        let is_running = |source: Source| {
            (self.data.sources.iter()).any(|s| s.source == source.key() && s.state == "running")
        };
        let anything_runs = LOCAL.into_iter().any(is_running);
        let stores = LOCAL.map(|source| {
            let looks = is_running(source);
            let installed = (self.data.counts.get(source.key())).map_or(0, |counts| counts.1);
            let was_looked = (self.data.sources.iter())
                .any(|s| s.source == source.key() && s.last_local.is_some());
            let error = (self.data.sources.iter())
                .find(|s| s.source == source.key())
                .and_then(|s| s.error.clone());
            let (told, ink) = if looks {
                (t!("welcome.is_looking").into(), theme.accent_text)
            } else if installed > 0 {
                (
                    t!("welcome.so_many_games", count = installed),
                    theme.installed_green,
                )
            } else if error.is_some() {
                (t!("welcome.could_not_read").into(), theme.warning_text)
            } else if was_looked {
                (t!("welcome.nothing_there").into(), theme.text_muted)
            } else {
                (t!("welcome.not_looked_yet").into(), theme.text_muted)
            };
            tile(theme)
                .id(("welcome-store", source as usize))
                .when_some(error, |d, error| d.tooltip(tip(error)))
                .items_center()
                .gap(SPACE_3)
                .h(px(68.0))
                .px(SPACE_4)
                .child(provider_mark(source, 28.0, theme.text_muted))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(strong(theme, source.name()).truncate())
                        .child(quiet(theme, told).text_color(ink)),
                )
                .when(looks, |d| {
                    d.child(spinner(
                        ("welcome-looks", source as usize),
                        15.0,
                        theme.accent_text,
                    ))
                })
                .into_any_element()
        });
        div()
            .flex()
            .flex_col()
            .gap(SPACE_5)
            .child(
                div().flex().child(
                    btn_primary(
                        "welcome-look",
                        theme,
                        t!("welcome.look_on_this_pc"),
                        Some(Icon::Search),
                    )
                    .when(anything_runs, |d| d.opacity(0.5))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !anything_runs {
                            for source in LOCAL {
                                this.send(Command::Scan(source));
                            }
                            cx.notify();
                        }
                    })),
                ),
            )
            .child(grid(room, 220.0, stores.into()))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(SPACE_3)
                    .child(strong(theme, t!("welcome.other_ways")))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap(SPACE_2)
                            .child(
                                btn_standard(
                                    "welcome-packages",
                                    theme,
                                    t!("common.choose_installed_windows_apps"),
                                    None,
                                    false,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.send(Command::Packages);
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                btn_standard(
                                    "welcome-playnite",
                                    theme,
                                    t!("welcome.from_playnite"),
                                    Some(Icon::Download),
                                    false,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.send(Command::ImportPlayniteFolder);
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                btn_standard(
                                    "welcome-add",
                                    theme,
                                    t!("home.add_game"),
                                    Some(Icon::Plus),
                                    false,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.send(Command::PickExecutable(None));
                                        cx.notify();
                                    },
                                )),
                            ),
                    ),
            )
    }

    fn welcome_accounts(&self, theme: &ThemeTokens, room: f32, cx: &mut Context<Self>) -> Div {
        let cards = ACCOUNTS.map(|source| {
            let account = self.data.accounts.iter().find(|a| a.source == source);
            let is_there = account.is_some_and(|a| is_connected(self.told_account(a)));
            let has_key = source == Source::Itch && self.has_key("itch_key");
            let busy = self.account_busy.contains(&source);
            let brings = match source {
                Source::Steam => t!("welcome.steam_brings"),
                Source::Xbox => t!("welcome.xbox_brings"),
                Source::Itch => t!("welcome.itch_brings"),
                _ => t!("welcome.store_brings"),
            };
            let state: Option<(SharedString, _)> = match (account, busy) {
                (_, true) => Some((
                    (self.account_progress.get(&source)).map_or_else(
                        || t!("sources.connecting").into(),
                        |progress| progress.message.clone().into(),
                    ),
                    theme.accent_text,
                )),
                (Some(account), _) => {
                    let (told, ink) = account_state(theme, self.told_account(account));
                    let told = if is_there && !account.label.is_empty() {
                        format!("{} · {told}", account.label).into()
                    } else {
                        told.into()
                    };
                    Some((told, ink))
                }
                (None, _) if has_key => {
                    Some((t!("welcome.key_is_there").into(), theme.installed_green))
                }
                _ => None,
            };
            let button = if busy {
                btn_standard(
                    ("welcome-cancel", source as usize),
                    theme,
                    t!("common.cancel"),
                    None,
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.send(Command::CancelSource(source));
                    cx.notify();
                }))
            } else if source == Source::Itch && !has_key {
                btn_standard(
                    "welcome-to-the-key",
                    theme,
                    t!("welcome.with_a_key"),
                    None,
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| this.show_welcome_step(Step::Keys, cx)))
            } else {
                let label = match (is_there, has_key) {
                    (_, true) => t!("sources.sync_library"),
                    (true, _) => t!("welcome.sign_in_again"),
                    _ => t!("sources.sign_in"),
                };
                let button = if is_there {
                    btn_standard(
                        ("welcome-sign-in", source as usize),
                        theme,
                        label,
                        None,
                        false,
                    )
                } else {
                    btn_primary(("welcome-sign-in", source as usize), theme, label, None)
                        .h(px(36.0))
                };
                button.on_click(cx.listener(move |this, _, _, cx| {
                    if !this.settings.offline {
                        this.send(if source == Source::Steam {
                            Command::NativeAccount {
                                source,
                                interactive: Some(true),
                            }
                        } else {
                            Command::ConnectAccount {
                                source,
                                interactive: !has_key,
                            }
                        });
                    }
                    cx.notify();
                }))
            };
            tile(theme)
                .flex_col()
                .justify_between()
                .gap(SPACE_4)
                .min_h(px(148.0))
                .p(SPACE_4)
                .when(is_there || has_key, |d| {
                    d.border_color(theme.installed_green.opacity(0.5))
                })
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(SPACE_3)
                        .child(provider_mark(source, 34.0, theme.text_muted))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .gap(px(3.0))
                                .child(strong(theme, source.name()))
                                .child(quiet(theme, brings).line_height(px(18.0))),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(SPACE_3)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(TEXT_SM)
                                .children(
                                    state.map(|(told, ink)| div().text_color(ink).child(told)),
                                ),
                        )
                        .when(source == Source::Gog && busy, |d| {
                            d.child(
                                btn_primary(
                                    "welcome-gog",
                                    theme,
                                    t!("sources.signed_in_verify"),
                                    None,
                                )
                                .h(px(36.0))
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.send(Command::VerifyGog);
                                        cx.notify();
                                    },
                                )),
                            )
                        })
                        .child(button),
                )
                .into_any_element()
        });
        div()
            .flex()
            .flex_col()
            .gap(SPACE_5)
            .child(grid(room, 300.0, cards.into()))
            .child(self.render_market_selector(theme, "welcome", cx))
            .child(self.welcome_lock(theme, t!("welcome.sign_in_is_theirs")))
    }

    /// A plain word about what happens with what is typed here.
    fn welcome_lock(&self, theme: &ThemeTokens, told: &'static str) -> Div {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(SPACE_3)
            .child(icon_svg(Icon::Lock, 16.0, theme.text_muted).flex_shrink_0())
            .child(
                quiet(theme, told)
                    .min_w_0()
                    .text_size(TEXT_BASE)
                    .line_height(px(20.0)),
            )
    }

    fn welcome_keys(
        &self,
        theme: &ThemeTokens,
        welcome: &Welcome,
        room: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let rows = (CREDENTIAL_SLOTS.into_iter().zip(&welcome.keys)).map(|(slot, field)| {
            let CredentialSlot {
                id: slot,
                label,
                url,
                how,
            } = slot;
            let (brings, logo) = about_key(slot);
            let saved = self.has_key(slot);
            // Some keys work only together with a name.
            let name = match slot {
                "retro_key" => Some(&self.retro_name_input),
                "steam_key" if self.settings.steam_id.is_empty() => Some(&self.steam_id_input),
                _ => None,
            };
            surface_card(theme)
                .flex_1()
                .min_w_0()
                .p(SPACE_4)
                .gap(SPACE_3)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(SPACE_3)
                        .child(match logo {
                            Some(path) => img(SharedString::from(path))
                                .size(px(28.0))
                                .object_fit(ObjectFit::Contain)
                                .flex_shrink_0()
                                .into_any_element(),
                            None => {
                                icon_svg(Icon::Trophy, 28.0, theme.accent_text).into_any_element()
                            }
                        })
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .gap(px(2.0))
                                .child(strong(theme, text(label)))
                                .child(quiet(theme, brings).line_height(px(18.0))),
                        )
                        .when(saved, |d| {
                            d.child(self.render_connection_badge(theme, key_id(slot)))
                                .child(icon_svg(Icon::Installed, 20.0, theme.installed_green))
                        }),
                )
                .when(!saved, |d| {
                    d.child(
                        quiet(theme, text(how))
                            .text_size(TEXT_BASE)
                            .line_height(px(20.0)),
                    )
                })
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(SPACE_2)
                        .children(name.map(|name| div().w(px(210.0)).child(name.clone())))
                        .child(div().flex_1().min_w(px(180.0)).child(field.clone()))
                        .child(
                            btn_standard(
                                SharedString::from(format!("welcome-save-{slot}")),
                                theme,
                                if saved {
                                    t!("welcome.replace")
                                } else {
                                    t!("welcome.save")
                                },
                                None,
                                false,
                            )
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    this.save_typed_key(slot, window, cx);
                                },
                            )),
                        )
                        .child(
                            btn_standard(
                                SharedString::from(format!("welcome-get-{slot}")),
                                theme,
                                t!("settings.get_key"),
                                Some(Icon::External),
                                false,
                            )
                            .on_click(cx.listener(move |_, _, _, cx| cx.open_url(url))),
                        ),
                )
                .into_any_element()
        });
        let rows = rows.collect();
        div()
            .flex()
            .flex_col()
            .gap(SPACE_5)
            .child(grid(room, room, rows))
            .child(self.welcome_lock(theme, t!("welcome.keys_are_safe")))
    }

    fn welcome_switch(
        &self,
        id: &'static str,
        theme: &ThemeTokens,
        label: &'static str,
        of: fn(&mut Settings) -> &mut bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let is_on = *of(&mut self.settings.clone());
        checkbox(id, theme, label, is_on).on_click(cx.listener(move |this, _, _, cx| {
            let value = of(&mut this.settings);
            *value = !*value;
            this.send(Command::Settings(this.settings.clone()));
            cx.notify();
        }))
    }

    fn welcome_habits(&self, theme: &ThemeTokens, cx: &mut Context<Self>) -> Div {
        let card = |title: &'static str| {
            surface_card(theme)
                .gap(SPACE_1)
                .child(strong(theme, title).pb(SPACE_2))
        };
        let library = card(t!("welcome.your_library"))
            .child(self.welcome_switch(
                "welcome-metadata",
                theme,
                t!("welcome.fetch_pictures"),
                |s| &mut s.automatic_metadata,
                cx,
            ))
            .child(self.welcome_switch(
                "welcome-hltb",
                theme,
                t!("welcome.fetch_times"),
                |s| &mut s.automatic_hltb,
                cx,
            ))
            .child(self.welcome_switch(
                "welcome-news",
                theme,
                t!("news.show_on_the_home_page"),
                |s| &mut s.news,
                cx,
            ))
            .child(self.welcome_switch(
                "welcome-friends",
                theme,
                t!("friends.show_on_the_home_page"),
                |s| &mut s.friends,
                cx,
            ))
            .child(self.welcome_switch(
                "welcome-outside",
                theme,
                t!("settings.count_playtime_of_games_started"),
                |s| &mut s.track_outside_games,
                cx,
            ));
        let program = card("BOHCA")
            .child(
                checkbox(
                    "welcome-autostart",
                    theme,
                    t!("settings.start_with_windows_hidden_beside_the"),
                    self.starts_with_windows,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.send(Command::StartWithWindows(!this.starts_with_windows));
                    cx.notify();
                })),
            )
            .child(self.welcome_switch(
                "welcome-tray",
                theme,
                t!("welcome.stay_beside_the_clock"),
                |s| &mut s.close_to_tray,
                cx,
            ))
            .child(self.welcome_switch(
                "welcome-updates",
                theme,
                t!("welcome.look_for_updates"),
                |s| &mut s.check_for_updates,
                cx,
            ));
        div()
            .flex()
            .flex_col()
            .gap(SPACE_4)
            .child(library)
            .child(program)
    }

    fn welcome_ready(&self, theme: &ThemeTokens, room: f32) -> Div {
        let accounts = (self.data.accounts.iter())
            .filter(|account| is_connected(self.told_account(account)))
            .count();
        let keys = (CREDENTIAL_SLOTS.iter())
            .filter(|slot| self.has_key(slot.id))
            .count();
        let counts = [
            (Icon::Library, self.data.games.len(), t!("welcome.games")),
            (Icon::Connections, accounts, t!("welcome.accounts")),
            (Icon::Lock, keys, t!("welcome.keys")),
        ]
        .map(|(icon, count, label)| {
            tile(theme)
                .flex_col()
                .gap(SPACE_2)
                .p(SPACE_5)
                .child(icon_svg(icon, 22.0, theme.accent_text))
                .child(display_text(40.0, theme.text, count.to_string()))
                .child(quiet(theme, label).text_size(TEXT_MD))
                .into_any_element()
        });
        let hints = [
            (Icon::Search, t!("welcome.hint_search")),
            (Icon::Television, t!("welcome.hint_couch")),
            (Icon::Settings, t!("welcome.hint_again")),
        ]
        .map(|(icon, hint)| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(SPACE_3)
                .child(icon_svg(icon, 18.0, theme.text_muted).flex_shrink_0())
                .child(
                    div()
                        .min_w_0()
                        .text_size(TEXT_MD)
                        .text_color(theme.text)
                        .child(hint),
                )
        });
        div()
            .flex()
            .flex_col()
            .gap(px(32.0))
            .child(grid(room, 200.0, counts.into()))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(SPACE_4)
                    .p(SPACE_5)
                    .rounded(RADIUS_SURFACE)
                    .bg(theme.faint_bg)
                    .children(hints),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_are_in_order_and_an_old_place_is_still_one() {
        for (n, step) in Step::ALL.into_iter().enumerate() {
            assert_eq!(step.index(), n);
            assert_eq!(Step::at(n), step);
        }
        // The guide before this one had eleven steps.
        assert_eq!(Step::at(10), Step::Ready);
    }
}
