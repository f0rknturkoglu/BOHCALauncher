//! Native Windows XInput gamepad reader for couch and handheld navigation.
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavDirection {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct GamepadState {
    pub connected: bool,
    pub dpad_up: bool,
    pub dpad_down: bool,
    pub dpad_left: bool,
    pub dpad_right: bool,
    pub a: bool,
    pub b: bool,
    pub x: bool,
    pub y: bool,
    pub left_shoulder: bool,
    pub right_shoulder: bool,
    pub start: bool,
    pub back: bool,
    pub thumb_lx: f32,
    pub thumb_ly: f32,
}

impl GamepadState {
    pub fn is_any_input(&self) -> bool {
        self.dpad_up
            || self.dpad_down
            || self.dpad_left
            || self.dpad_right
            || self.a
            || self.b
            || self.x
            || self.y
            || self.left_shoulder
            || self.right_shoulder
            || self.start
            || self.back
            || self.thumb_lx.abs() > 0.4
            || self.thumb_ly.abs() > 0.4
    }

    pub fn raw_direction(&self) -> Option<NavDirection> {
        if self.dpad_up || self.thumb_ly > 0.5 {
            Some(NavDirection::Up)
        } else if self.dpad_down || self.thumb_ly < -0.5 {
            Some(NavDirection::Down)
        } else if self.dpad_left || self.thumb_lx < -0.5 {
            Some(NavDirection::Left)
        } else if self.dpad_right || self.thumb_lx > 0.5 {
            Some(NavDirection::Right)
        } else {
            None
        }
    }
}

#[derive(Default)]
pub struct GamepadNavigator {
    last_state: GamepadState,
    last_nav: Option<NavDirection>,
    nav_held_since: Option<Instant>,
    last_repeat: Option<Instant>,
    last_a: bool,
    last_b: bool,
    last_x: bool,
    last_y: bool,
    last_lb: bool,
    last_rb: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GamepadAction {
    Navigate(NavDirection),
    Select,    // A
    Back,      // B
    ToggleFav, // X
    Search,    // Y
    PrevTab,   // LB
    NextTab,   // RB
}

impl GamepadNavigator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Polls XInput controller index 0 and produces single-shot or repeating actions.
    pub fn update(&mut self) -> Option<GamepadAction> {
        let current = poll_controller(0);
        let action = self.process_state(&current);
        self.last_state = current;
        action
    }

    pub fn last_state(&self) -> &GamepadState {
        &self.last_state
    }

    fn process_state(&mut self, state: &GamepadState) -> Option<GamepadAction> {
        if !state.connected {
            return None;
        }

        // Edge detection for action buttons
        if state.a && !self.last_a {
            self.last_a = true;
            return Some(GamepadAction::Select);
        }
        self.last_a = state.a;

        if state.b && !self.last_b {
            self.last_b = true;
            return Some(GamepadAction::Back);
        }
        self.last_b = state.b;

        if state.x && !self.last_x {
            self.last_x = true;
            return Some(GamepadAction::ToggleFav);
        }
        self.last_x = state.x;

        if state.y && !self.last_y {
            self.last_y = true;
            return Some(GamepadAction::Search);
        }
        self.last_y = state.y;

        if state.left_shoulder && !self.last_lb {
            self.last_lb = true;
            return Some(GamepadAction::PrevTab);
        }
        self.last_lb = state.left_shoulder;

        if state.right_shoulder && !self.last_rb {
            self.last_rb = true;
            return Some(GamepadAction::NextTab);
        }
        self.last_rb = state.right_shoulder;

        // Navigation (D-Pad or Stick) with auto-repeat
        let dir = state.raw_direction();
        let now = Instant::now();

        if let Some(d) = dir {
            if self.last_nav != Some(d) {
                // Initial press
                self.last_nav = Some(d);
                self.nav_held_since = Some(now);
                self.last_repeat = Some(now);
                return Some(GamepadAction::Navigate(d));
            } else if let (Some(held), Some(last_rep)) = (self.nav_held_since, self.last_repeat) {
                // Held down: wait 250ms for repeat, then repeat every 100ms
                if held.elapsed() > Duration::from_millis(250)
                    && last_rep.elapsed() > Duration::from_millis(100)
                {
                    self.last_repeat = Some(now);
                    return Some(GamepadAction::Navigate(d));
                }
            }
        } else {
            self.last_nav = None;
            self.nav_held_since = None;
            self.last_repeat = None;
        }

        None
    }
}

/// Whether any button, trigger or stick is being used; `None` when nothing is connected.
pub(crate) fn controller_in_use(user_index: u32) -> Option<bool> {
    #[cfg(windows)]
    {
        use windows::Win32::UI::Input::XboxController::{XINPUT_STATE, XInputGetState};
        // Well above the drift of a worn stick, which would otherwise look like play.
        const STICK: u16 = 12_000;
        const TRIGGER: u8 = 60;
        let mut state = XINPUT_STATE::default();
        // SAFETY: `state` is live and writable for the duration of the call.
        if unsafe { XInputGetState(user_index, &mut state) } != 0 {
            return None;
        }
        let pad = state.Gamepad;
        Some(
            pad.wButtons.0 != 0
                || pad.bLeftTrigger > TRIGGER
                || pad.bRightTrigger > TRIGGER
                || [pad.sThumbLX, pad.sThumbLY, pad.sThumbRX, pad.sThumbRY]
                    .iter()
                    .any(|axis| axis.unsigned_abs() > STICK),
        )
    }
    #[cfg(not(windows))]
    {
        let _ = user_index;
        None
    }
}

pub fn poll_controller(user_index: u32) -> GamepadState {
    #[cfg(windows)]
    {
        use windows::Win32::UI::Input::XboxController::{
            XINPUT_GAMEPAD_A, XINPUT_GAMEPAD_B, XINPUT_GAMEPAD_BACK, XINPUT_GAMEPAD_DPAD_DOWN,
            XINPUT_GAMEPAD_DPAD_LEFT, XINPUT_GAMEPAD_DPAD_RIGHT, XINPUT_GAMEPAD_DPAD_UP,
            XINPUT_GAMEPAD_LEFT_SHOULDER, XINPUT_GAMEPAD_RIGHT_SHOULDER, XINPUT_GAMEPAD_START,
            XINPUT_GAMEPAD_X, XINPUT_GAMEPAD_Y, XINPUT_STATE, XInputGetState,
        };

        let mut state = XINPUT_STATE::default();
        let result = unsafe { XInputGetState(user_index, &mut state) };
        if result != 0 {
            return GamepadState::default();
        }

        let buttons = state.Gamepad.wButtons;
        let deadzone: u16 = 7849; // XINPUT_GAMEPAD_LEFT_THUMB_DEADZONE

        let lx = state.Gamepad.sThumbLX;
        let ly = state.Gamepad.sThumbLY;

        let norm_lx = if lx.unsigned_abs() > deadzone {
            lx as f32 / 32767.0
        } else {
            0.0
        };

        let norm_ly = if ly.unsigned_abs() > deadzone {
            ly as f32 / 32767.0
        } else {
            0.0
        };

        GamepadState {
            connected: true,
            dpad_up: buttons.contains(XINPUT_GAMEPAD_DPAD_UP),
            dpad_down: buttons.contains(XINPUT_GAMEPAD_DPAD_DOWN),
            dpad_left: buttons.contains(XINPUT_GAMEPAD_DPAD_LEFT),
            dpad_right: buttons.contains(XINPUT_GAMEPAD_DPAD_RIGHT),
            a: buttons.contains(XINPUT_GAMEPAD_A),
            b: buttons.contains(XINPUT_GAMEPAD_B),
            x: buttons.contains(XINPUT_GAMEPAD_X),
            y: buttons.contains(XINPUT_GAMEPAD_Y),
            left_shoulder: buttons.contains(XINPUT_GAMEPAD_LEFT_SHOULDER),
            right_shoulder: buttons.contains(XINPUT_GAMEPAD_RIGHT_SHOULDER),
            start: buttons.contains(XINPUT_GAMEPAD_START),
            back: buttons.contains(XINPUT_GAMEPAD_BACK),
            thumb_lx: norm_lx,
            thumb_ly: norm_ly,
        }
    }

    #[cfg(not(windows))]
    {
        let _ = user_index;
        GamepadState::default()
    }
}
