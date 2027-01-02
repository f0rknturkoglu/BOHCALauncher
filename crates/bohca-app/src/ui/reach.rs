//! Using BOHCA without a mouse and with a screen reader: names and roles for what can be
//! clicked, the ring around what the keyboard is on, moving with Tab and the arrow keys, and
//! the settings that follow Windows' accessibility options.

use super::{
    BohcaApp, FocusNext, FocusPrev, MoveDown, MoveUp, NextMedia, OpenRinged, PageDown, PageUp,
    PrevMedia, RingedMenu, ToggleMediaPlay,
    components::tip,
    state::Surface,
    theme::{RADIUS_CONTROL, TITLEBAR_HEIGHT},
};
use bohca_platform_windows::{GamepadAction, NavDirection};
use gpui::{
    AnyElement, App, Bounds, Context, Div, FocusHandle, Hsla, IntoElement, Pixels, PlatformInput,
    Point, Role, ScrollDelta, ScrollEvent, SharedString, Stateful, StrikethroughStyle, Window,
    canvas, point, prelude::*, px, quad, size, transparent_black,
};
use std::cell::Cell;

/// The smallest window everything fits in.
pub const MIN_WINDOW: (f32, f32) = (880.0, 600.0);
/// Free space kept between what the keyboard is on and the edge of what scrolls.
const MARGIN: f32 = 20.0;
/// More controls than any page has.
const MOST_STOPS: usize = 600;

#[derive(Clone, Copy)]
struct Spot {
    bounds: Bounds<Pixels>,
    /// What is visible of the part of the page that holds it.
    visible: Bounds<Pixels>,
    ring: bool,
}

thread_local! {
    /// Where the element with the keyboard was laid out in this frame.
    static SPOT: Cell<Option<Spot>> = const { Cell::new(None) };
}

/// A line through text that draws nothing. An element passes text styles on to its children,
/// so this tells the mark inside it that the keyboard is on it.
fn focus_sign() -> StrikethroughStyle {
    StrikethroughStyle {
        thickness: px(0.0),
        color: Some(transparent_black()),
    }
}

pub(super) trait Reach: Sized {
    /// Lets Tab stop here and tells screen readers what this is. Enter and Space click it.
    fn reach(self, role: Role, label: impl Into<SharedString>) -> Self;
    /// A tooltip that is also the name screen readers say, for controls without text.
    fn named(self, label: impl Into<SharedString>) -> Self;
}

impl Reach for Stateful<Div> {
    fn reach(self, role: Role, label: impl Into<SharedString>) -> Self {
        self.role(role)
            .aria_label(label)
            .tab_index(0)
            .focus_visible(|mut style| {
                style.text.strikethrough = Some(focus_sign());
                style
            })
            .child(mark(None))
    }

    fn named(self, label: impl Into<SharedString>) -> Self {
        let label = label.into();
        self.aria_label(label.clone()).tooltip(tip(label))
    }
}

/// Notes where a text field is while it is being typed in. It draws its own border.
pub(super) fn field_mark() -> impl IntoElement {
    mark(Some(false))
}

fn mark(known: Option<bool>) -> impl IntoElement {
    canvas(
        move |bounds, window, _| {
            let ring = known.unwrap_or(true);
            if known.is_none() && window.text_style().strikethrough != Some(focus_sign()) {
                return;
            }
            // An element comes before the ones inside it, which get its text style too.
            if SPOT.get().is_none() {
                SPOT.set(Some(Spot {
                    bounds,
                    visible: window.content_mask().bounds,
                    ring,
                }));
            }
        },
        |_, (), _, _| {},
    )
    .absolute()
    .inset_0()
}

/// How far to scroll so that `from..to` lies inside `low..high`; negative moves content back.
fn into_view(from: f32, to: f32, low: f32, high: f32) -> f32 {
    if to - from > high - low {
        // Too large to fit: its beginning is what matters, unless it fills the view already.
        if from <= low && to >= high {
            0.0
        } else {
            low - from
        }
    } else if from < low {
        low - from
    } else if to > high {
        high - to
    } else {
        0.0
    }
}

fn scroll_for(spot: Spot) -> Option<ScrollEvent> {
    let (at, view) = (spot.bounds, spot.visible);
    let f = |p: Pixels| -> f32 { p.into() };
    let (top, bottom) = (f(view.top()), f(view.bottom()));
    // Pages scroll below the title bar.
    let covered = if top < TITLEBAR_HEIGHT {
        TITLEBAR_HEIGHT - top
    } else {
        0.0
    };
    let room = (bottom - top - covered) * 0.25;
    let margin = MARGIN.min(room.max(0.0));
    let y = into_view(
        f(at.top()),
        f(at.bottom()),
        top + covered + margin,
        bottom - margin,
    );
    let side = MARGIN.min(f(view.size.width) * 0.25);
    let x = into_view(
        f(at.left()),
        f(at.right()),
        f(view.left()) + side,
        f(view.right()) - side,
    );
    (x.abs() > 1.0 || y.abs() > 1.0).then(|| scroll_event(view.center(), x, y))
}

fn scroll_event(position: Point<Pixels>, x: f32, y: f32) -> ScrollEvent {
    ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(x), px(y))),
        ..Default::default()
    }
}

/// What the keyboard works on: a dialog keeps it away from the page behind.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Layer {
    Page,
    Dialog,
    Menu,
    Palette,
}

/// Where the keyboard is and was.
pub(super) struct Keyboard {
    layer: Layer,
    dialog: FocusHandle,
    menu: FocusHandle,
    /// The covers or rows of the library, one stop for all of them.
    pub(super) games: FocusHandle,
    /// Gets the keyboard back when the last dialog closes.
    before: Option<FocusHandle>,
    /// Had the keyboard but was not drawn last time.
    missing: Option<FocusHandle>,
    /// Scroll to the element with the keyboard, at most this many times.
    follow: u8,
}

impl Keyboard {
    pub(super) fn new(cx: &mut App) -> Self {
        Self {
            layer: Layer::Page,
            dialog: cx.focus_handle(),
            menu: cx.focus_handle(),
            games: cx.focus_handle().tab_stop(true),
            before: None,
            missing: None,
            follow: 0,
        }
    }
}

impl BohcaApp {
    fn layer(&self) -> Layer {
        if self.palette.is_some() {
            Layer::Palette
        } else if self.context_menu.is_some() {
            Layer::Menu
        } else if self.has_open_modal() {
            Layer::Dialog
        } else {
            Layer::Page
        }
    }

    /// No control and no text field has the keyboard, so plain keys are for the page.
    fn at_rest(&self, window: &Window, cx: &App) -> bool {
        window.focused(cx).is_none_or(|focused| {
            [
                &self.focus_handle,
                &self.keyboard.games,
                &self.keyboard.dialog,
                &self.keyboard.menu,
            ]
            .contains(&&focused)
                || !focused.is_rendered(window)
        })
    }

    /// Moves the keyboard into a dialog that opened and back when it closes. `was` had the
    /// keyboard before this frame.
    pub(super) fn follow_layers(
        &mut self,
        was: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focused = window.focused(cx);
        let layer = self.layer();
        if layer != self.keyboard.layer {
            if self.keyboard.layer == Layer::Page && layer != Layer::Palette {
                self.keyboard.before = was.clone();
            }
            // Whoever opened it may have chosen a field in it already.
            let untouched = focused == was;
            match layer {
                Layer::Dialog if untouched => {
                    let handle = self.keyboard.dialog.clone();
                    window.focus(&handle, cx);
                }
                Layer::Menu if untouched => {
                    let handle = self.keyboard.menu.clone();
                    window.focus(&handle, cx);
                }
                Layer::Page if untouched && self.keyboard.layer != Layer::Palette => {
                    let back = self
                        .keyboard
                        .before
                        .take()
                        .filter(|handle| handle.is_rendered(window))
                        .unwrap_or_else(|| self.focus_handle.clone());
                    window.focus(&back, cx);
                }
                _ => {}
            }
            self.keyboard.layer = layer;
            self.keyboard.missing = None;
            return;
        }
        // The button that had the keyboard may be gone. Without this, shortcuts would be too.
        let missing = focused.filter(|handle| !handle.is_rendered(window));
        if missing.is_some() && missing == self.keyboard.missing {
            let home = self.layer_home();
            window.focus(&home, cx);
            self.keyboard.missing = None;
        } else {
            if missing.is_some() {
                cx.on_next_frame(window, |_, _, cx| cx.notify());
            }
            self.keyboard.missing = missing;
        }
    }

    fn layer_home(&self) -> FocusHandle {
        match self.layer() {
            Layer::Dialog => self.keyboard.dialog.clone(),
            Layer::Menu => self.keyboard.menu.clone(),
            Layer::Page | Layer::Palette => self.focus_handle.clone(),
        }
    }

    /// A click leaves the keyboard with the page, or with the text field that was clicked.
    /// Otherwise Space and Enter would repeat the click.
    pub(super) fn after_mouse_down(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typing = window
            .context_stack()
            .iter()
            .any(|context| context.contains("TextInput"));
        if !typing {
            let home = self.layer_home();
            window.focus(&home, cx);
        }
    }

    pub(super) fn on_focus_next(
        &mut self,
        _: &FocusNext,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_focus(true, window, cx);
    }

    pub(super) fn on_focus_prev(
        &mut self,
        _: &FocusPrev,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_focus(false, window, cx);
    }

    fn move_focus(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let within = match self.layer() {
            Layer::Palette => return,
            Layer::Page => None,
            Layer::Dialog => Some(self.keyboard.dialog.clone()),
            Layer::Menu => Some(self.keyboard.menu.clone()),
        };
        for _ in 0..MOST_STOPS {
            if forward {
                window.focus_next(cx);
            } else {
                window.focus_prev(cx);
            }
            let Some(within) = &within else { break };
            if within.contains_focused(window, cx) {
                break;
            }
        }
        if let Some(within) = within
            && !within.contains_focused(window, cx)
        {
            window.focus(&within, cx);
        }
        self.gamepad_active = self.keyboard.games.is_focused(window);
        if self.gamepad_active && !self.grid_games().is_empty() {
            let at = self.gamepad_focus_index.unwrap_or(0);
            self.gamepad_focus_index = Some(at.min(self.grid_games().len() - 1));
        }
        self.keyboard.follow = 3;
        cx.notify();
    }

    /// The arrow keys choose a game on Home and in the library.
    fn choose_game(
        &mut self,
        direction: NavDirection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !matches!(self.surface, Surface::Home | Surface::Library)
            || self.has_open_modal()
            || self.grid_games().is_empty()
        {
            return false;
        }
        if !self.at_rest(window, cx) {
            let home = self.focus_handle.clone();
            window.focus(&home, cx);
        }
        // The first key only shows where the choice is.
        if self.gamepad_active || self.gamepad_focus_index.is_none() {
            let start = self.gamepad_focus_index.is_none();
            self.gamepad_focus_index.get_or_insert(0);
            if !start {
                self.handle_gamepad_action(GamepadAction::Navigate(direction), cx);
            }
        }
        self.gamepad_active = true;
        cx.notify();
        true
    }

    pub(super) fn on_left(&mut self, _: &PrevMedia, window: &mut Window, cx: &mut Context<Self>) {
        if !self.choose_game(NavDirection::Left, window, cx) {
            self.previous_media(cx);
        }
    }

    pub(super) fn on_right(&mut self, _: &NextMedia, window: &mut Window, cx: &mut Context<Self>) {
        if !self.choose_game(NavDirection::Right, window, cx) {
            self.next_media(cx);
        }
    }

    pub(super) fn on_up(&mut self, _: &MoveUp, window: &mut Window, cx: &mut Context<Self>) {
        if !self.choose_game(NavDirection::Up, window, cx) {
            self.scroll_page(90.0, window, cx);
        }
    }

    pub(super) fn on_down(&mut self, _: &MoveDown, window: &mut Window, cx: &mut Context<Self>) {
        if !self.choose_game(NavDirection::Down, window, cx) {
            self.scroll_page(-90.0, window, cx);
        }
    }

    pub(super) fn on_page_up(&mut self, _: &PageUp, window: &mut Window, cx: &mut Context<Self>) {
        let height: f32 = window.viewport_size().height.into();
        self.scroll_page(height * 0.75, window, cx);
    }

    pub(super) fn on_page_down(
        &mut self,
        _: &PageDown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let height: f32 = window.viewport_size().height.into();
        self.scroll_page(-height * 0.75, window, cx);
    }

    /// Scrolls whatever lies in the middle of the page or dialog, as the wheel would.
    fn scroll_page(&mut self, by: f32, window: &mut Window, cx: &mut Context<Self>) {
        let area = window.viewport_size();
        let (width, height): (f32, f32) = (area.width.into(), area.height.into());
        let left = if self.has_open_modal() {
            0.0
        } else {
            self.rail_width()
        };
        let middle = point(px((left + width) * 0.5), px(height * 0.55));
        window.defer(cx, move |window, cx| {
            window.dispatch_event(PlatformInput::Scroll(scroll_event(middle, 0.0, by)), cx);
        });
    }

    /// Enter opens the game that the arrow keys chose. On a button it clicks that button.
    pub(super) fn on_open_ringed(
        &mut self,
        _: &OpenRinged,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.gamepad_active
            && matches!(self.surface, Surface::Home | Surface::Library)
            && !self.has_open_modal()
            && self.at_rest(window, cx)
        {
            self.handle_gamepad_action(GamepadAction::Select, cx);
        } else {
            cx.propagate();
        }
    }

    /// The menu key opens the menu of the chosen game.
    pub(super) fn on_ringed_menu(
        &mut self,
        _: &RingedMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.gamepad_active || self.has_open_modal() {
            return;
        }
        if let Some(position) = self.gamepad_focus_index
            && let Some(&game) = self.grid_games().get(position)
            && let Some(meta) = self.card_meta.get(game)
        {
            let area = window.viewport_size();
            let at = point(area.width * 0.45, area.height * 0.3);
            self.context_menu = Some((meta.id.clone(), at));
            cx.notify();
        }
    }

    pub(super) fn on_space(
        &mut self,
        _: &ToggleMediaPlay,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.at_rest(window, cx) {
            self.toggle_media_play(cx);
        } else {
            cx.propagate();
        }
    }

    /// Wraps everything of one layer, so that Tab can stay inside it.
    pub(super) fn dialog_layer(&self, children: Vec<AnyElement>) -> Option<Div> {
        (!children.is_empty()).then(|| layer_box(&self.keyboard.dialog).children(children))
    }

    pub(super) fn menu_layer(&self, menu: Option<AnyElement>) -> Option<Div> {
        menu.map(|menu| layer_box(&self.keyboard.menu).child(menu))
    }

    /// The ring around what the keyboard is on, above everything else. It also scrolls there.
    pub(super) fn focus_ring(&mut self, ring: Hsla, cx: &mut Context<Self>) -> impl IntoElement {
        ring_around(ring, cx, |app| &mut app.keyboard.follow)
    }

    /// Applies what the settings and Windows say about size, contrast and motion.
    pub(super) fn apply_assists(&mut self, window: &Window, cx: &mut Context<Self>) {
        cx.set_reduce_motion(self.less_motion());
        let wanted = self
            .settings
            .interface_size
            .percent(self.system_theme.text_percent);
        // Larger than the monitor can show would push buttons out of the window.
        let most = window.display(cx).map_or(1.5, |display| {
            let area = display.bounds().size;
            let (width, height): (f32, f32) = (area.width.into(), area.height.into());
            // The taskbar and the window's frame need some of it.
            (width / MIN_WINDOW.0).min((height - 60.0) / MIN_WINDOW.1)
        });
        let scale = (wanted as f32 / 100.0).min(most).max(1.0);
        if (scale - self.interface_scale).abs() > 0.004 {
            self.interface_scale = scale;
            gpui_platform_windows::set_interface_scale(self.native_window, scale);
        }
    }

    pub(super) fn less_motion(&self) -> bool {
        self.settings
            .reduce_motion
            .resolve(self.system_theme.reduce_motion)
    }
}

/// Draws the ring in the window of `V`. While the number that `follow` gives is not 0, it also
/// scrolls to what the keyboard is on.
pub(super) fn ring_around<V: 'static>(
    ring: Hsla,
    cx: &mut Context<V>,
    follow: impl Fn(&mut V) -> &mut u8 + 'static,
) -> impl IntoElement {
    let view = cx.weak_entity();
    SPOT.set(None);
    canvas(
        move |_, window, cx| {
            let spot = SPOT.take()?;
            view.update(cx, |view, cx| {
                let left = follow(view);
                if *left == 0 {
                    return;
                }
                *left -= 1;
                if let Some(event) = scroll_for(spot) {
                    window.defer(cx, move |window, cx| {
                        window.dispatch_event(PlatformInput::Scroll(event), cx);
                    });
                    cx.notify();
                }
            })
            .ok();
            Some(spot)
        },
        move |_, spot, window, _| {
            let Some(spot) = spot.filter(|spot| spot.ring) else {
                return;
            };
            let seen = spot.bounds.intersect(&spot.visible);
            if seen.is_empty() {
                return;
            }
            // The dark line keeps the ring visible on artwork of its own colour.
            for (gap, width, color) in [
                (4.0, 1.0, gpui::black().opacity(0.7)),
                (3.0, 2.0, ring.alpha(1.0)),
            ] {
                let around = Bounds::new(
                    seen.origin - point(px(gap), px(gap)),
                    seen.size + size(px(2.0 * gap), px(2.0 * gap)),
                );
                window.paint_quad(quad(
                    around,
                    RADIUS_CONTROL + px(gap),
                    transparent_black(),
                    px(width),
                    color,
                    Default::default(),
                ));
            }
        },
    )
    .absolute()
    .inset_0()
}

fn layer_box(handle: &FocusHandle) -> Div {
    gpui::div().absolute().inset_0().track_focus(handle)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spot(top: f32, height: f32) -> Spot {
        Spot {
            bounds: Bounds::new(point(px(300.0), px(top)), size(px(100.0), px(height))),
            visible: Bounds::new(point(px(200.0), px(0.0)), size(px(1000.0), px(800.0))),
            ring: true,
        }
    }

    fn moved(spot: Spot) -> f32 {
        scroll_for(spot).map_or(0.0, |event| match event.delta {
            ScrollDelta::Pixels(by) => by.y.into(),
            ScrollDelta::Lines(_) => f32::NAN,
        })
    }

    #[test]
    fn what_tab_reaches_is_scrolled_into_view() {
        assert_eq!(moved(spot(300.0, 40.0)), 0.0);
        assert_eq!(moved(spot(900.0, 40.0)), 780.0 - 940.0);
        // Not below the title bar, which covers the top of the page.
        assert_eq!(moved(spot(-100.0, 40.0)), TITLEBAR_HEIGHT + MARGIN + 100.0);
        // Larger than the page: already in view, or shown from its beginning.
        assert_eq!(moved(spot(-50.0, 2000.0)), 0.0);
        assert_eq!(moved(spot(500.0, 2000.0)), TITLEBAR_HEIGHT + MARGIN - 500.0);
    }
}
