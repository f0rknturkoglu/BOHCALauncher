//! Controllers for couch and handheld navigation. Xbox-compatible ones are read through
//! XInput, all others through Windows' own list of controllers. Several can be used at once.
use bohca_core::panel::PadKey;
use std::time::{Duration, Instant};

/// Asking XInput for a controller that is not there is slow, so new ones are looked for rarely.
const LOOK_EVERY: Duration = Duration::from_secs(2);
const REPEAT_AFTER: Duration = Duration::from_millis(320);
const REPEAT_EVERY: Duration = Duration::from_millis(95);
/// Someone who holds a direction this long wants to get far.
const HURRY_AFTER: Duration = Duration::from_millis(1500);
const HURRY_EVERY: Duration = Duration::from_millis(45);
const STICK: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavDirection {
    Up,
    Down,
    Left,
    Right,
}

/// Which signs are printed on the buttons.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PadFamily {
    #[default]
    Xbox,
    PlayStation,
    Nintendo,
}

/// Buttons by what they do in BOHCA, so by their place, except for Nintendo's, where
/// people confirm with A on the right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub enum PadButton {
    Confirm = 1,
    Back = 1 << 1,
    Left = 1 << 2,
    Top = 1 << 3,
    LeftShoulder = 1 << 4,
    RightShoulder = 1 << 5,
    LeftTrigger = 1 << 6,
    RightTrigger = 1 << 7,
    Menu = 1 << 8,
    View = 1 << 9,
}

/// What is held on one controller, or on all of them together.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PadState {
    buttons: u16,
    pub direction: Option<NavDirection>,
    pub family: PadFamily,
}

impl PadState {
    pub fn holds(&self, button: PadButton) -> bool {
        self.buttons & button as u16 != 0
    }

    fn press(&mut self, button: PadButton) {
        self.buttons |= button as u16;
    }

    fn is_used(&self) -> bool {
        self.buttons != 0 || self.direction.is_some()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GamepadAction {
    Navigate(NavDirection),
    Select,
    /// The button of `Select` was let go.
    Selected,
    Back,
    ToggleFav,
    Search,
    PrevTab,
    NextTab,
    PrevPage,
    NextPage,
    Menu,
    View,
}

const PRESSES: [(PadButton, GamepadAction); 10] = [
    (PadButton::Confirm, GamepadAction::Select),
    (PadButton::Back, GamepadAction::Back),
    (PadButton::Left, GamepadAction::ToggleFav),
    (PadButton::Top, GamepadAction::Search),
    (PadButton::LeftShoulder, GamepadAction::PrevTab),
    (PadButton::RightShoulder, GamepadAction::NextTab),
    (PadButton::LeftTrigger, GamepadAction::PrevPage),
    (PadButton::RightTrigger, GamepadAction::NextPage),
    (PadButton::Menu, GamepadAction::Menu),
    (PadButton::View, GamepadAction::View),
];

/// Turns what is held into single steps, and repeats a direction that stays held.
#[derive(Default)]
pub struct GamepadNavigator {
    pads: Pads,
    before: PadState,
    held_since: Option<Instant>,
    repeated: Option<Instant>,
    arrivals: Arrivals,
    home_held: bool,
    /// What was held when somebody last asked for two buttons at once.
    pair: PadState,
}

/// How long a controller has to be away before it counts as new. Batteries and radio make them
/// drop out for a moment.
const AWAY: Duration = Duration::from_secs(20);
/// Windows needs a moment to tell which controllers were there all along.
const SETTLES: Duration = Duration::from_secs(5);

/// Notices a controller that was just switched on or plugged in.
#[derive(Default)]
struct Arrivals {
    began: Option<Instant>,
    connected: bool,
    gone: Option<Instant>,
}

impl Arrivals {
    fn look(&mut self, connected: bool, now: Instant) -> bool {
        let began = *self.began.get_or_insert(now);
        let before = std::mem::replace(&mut self.connected, connected);
        if before && !connected {
            self.gone = Some(now);
        }
        !before
            && connected
            && now - began > SETTLES
            && self.gone.take().is_none_or(|gone| now - gone >= AWAY)
    }
}

impl GamepadNavigator {
    /// Whether a controller was switched on since the last time.
    pub fn arrived(&mut self) -> bool {
        self.arrivals.look(self.pads.is_connected(), Instant::now())
    }

    /// Whether the button with the sign of the maker was pressed since the last time. This
    /// reads nothing else, so it may be asked while another program is in front.
    pub fn home_pressed(&mut self) -> bool {
        let held = self.pads.home_held();
        let before = std::mem::replace(&mut self.home_held, held);
        held && !before
    }

    /// The button that was pressed while View was held, since the last time. Like the one
    /// above, this may be asked while a game is in front. Controllers that are not
    /// Xbox-compatible tell only the program in front what they do.
    pub fn pressed_with_view(&mut self) -> Option<PadKey> {
        let state = self.pads.read();
        let before = std::mem::replace(&mut self.pair, state);
        second_button(&before, &state)
    }

    pub fn new() -> Self {
        Self::default()
    }

    /// Reads all controllers and tells what was done since the last time.
    pub fn update(&mut self) -> Vec<GamepadAction> {
        let state = self.pads.read();
        self.process(state, Instant::now())
    }

    pub fn is_connected(&self) -> bool {
        self.pads.is_connected()
    }

    /// The signs on the controller that was used last.
    pub fn family(&self) -> PadFamily {
        self.before.family
    }

    /// What is held now was meant for another program.
    pub fn skip_held(&mut self) {
        let state = self.pads.read();
        self.before = PadState {
            family: self.before.family,
            ..state
        };
        // A direction that stays held does not start to move here either.
        self.held_since = None;
    }

    fn process(&mut self, mut state: PadState, now: Instant) -> Vec<GamepadAction> {
        if !state.is_used() {
            state.family = self.before.family;
        }
        let mut done = Vec::new();
        for (button, action) in PRESSES {
            if state.holds(button) && !self.before.holds(button) {
                done.push(action);
            }
        }
        if self.before.holds(PadButton::Confirm) && !state.holds(PadButton::Confirm) {
            done.push(GamepadAction::Selected);
        }
        if state.direction != self.before.direction {
            self.held_since = state.direction.map(|_| now);
            self.repeated = self.held_since;
            done.extend(state.direction.map(GamepadAction::Navigate));
        } else if let (Some(direction), Some(since), Some(last)) =
            (state.direction, self.held_since, self.repeated)
        {
            let held = now.duration_since(since);
            let every = if held > HURRY_AFTER {
                HURRY_EVERY
            } else {
                REPEAT_EVERY
            };
            if held > REPEAT_AFTER && now.duration_since(last) >= every {
                self.repeated = Some(now);
                done.push(GamepadAction::Navigate(direction));
            }
        }
        self.before = state;
        done
    }
}

/// Someone who already held the other button did something in the game and then pressed View.
fn second_button(before: &PadState, now: &PadState) -> Option<PadKey> {
    let button = |key| match key {
        PadKey::LeftShoulder => PadButton::LeftShoulder,
        PadKey::RightShoulder => PadButton::RightShoulder,
        PadKey::Bottom => PadButton::Confirm,
        PadKey::Right => PadButton::Back,
        PadKey::Left => PadButton::Left,
        PadKey::Top => PadButton::Top,
    };
    (PadKey::ALL.into_iter())
        .filter(|_| now.holds(PadButton::View))
        .find(|key| now.holds(button(*key)) && !before.holds(button(*key)))
}

/// The controllers that are connected now.
#[derive(Default)]
struct Pads {
    xbox: [bool; 4],
    #[cfg(windows)]
    others: Vec<other::Pad>,
    looked: Option<Instant>,
}

impl Pads {
    fn is_connected(&self) -> bool {
        #[cfg(windows)]
        let others = !self.others.is_empty();
        #[cfg(not(windows))]
        let others = false;
        others || self.xbox.contains(&true)
    }

    /// Whether it is time to look for new controllers.
    fn look(&mut self) -> bool {
        let look = self.looked.is_none_or(|t| t.elapsed() >= LOOK_EVERY);
        if look {
            self.looked = Some(Instant::now());
            #[cfg(windows)]
            other::find(&mut self.others);
        }
        look
    }

    fn home_held(&mut self) -> bool {
        let look = self.look();
        let mut held = false;
        for (index, connected) in (0u32..).zip(&mut self.xbox) {
            if *connected || look {
                let home = xbox_home(index);
                *connected = home.is_some();
                held |= home == Some(true);
            }
        }
        #[cfg(windows)]
        for pad in &mut self.others {
            held |= pad.home_held();
        }
        held
    }

    fn read(&mut self) -> PadState {
        let look = self.look();
        let mut all = PadState::default();
        for (index, connected) in (0u32..).zip(&mut self.xbox) {
            if *connected || look {
                let state = read_xbox(index);
                *connected = state.is_some();
                merge(&mut all, state);
            }
        }
        #[cfg(windows)]
        for pad in &mut self.others {
            merge(&mut all, pad.read());
        }
        all
    }
}

fn merge(all: &mut PadState, one: Option<PadState>) {
    if let Some(one) = one.filter(PadState::is_used) {
        all.buttons |= one.buttons;
        all.direction = all.direction.or(one.direction);
        all.family = one.family;
    }
}

/// The arrows win over the stick, and of the stick the way it is pushed more.
fn direction(
    up: bool,
    down: bool,
    left: bool,
    right: bool,
    x: f32,
    y: f32,
) -> Option<NavDirection> {
    if up {
        Some(NavDirection::Up)
    } else if down {
        Some(NavDirection::Down)
    } else if left {
        Some(NavDirection::Left)
    } else if right {
        Some(NavDirection::Right)
    } else if y.abs().max(x.abs()) <= STICK {
        None
    } else if y.abs() >= x.abs() {
        Some(if y > 0.0 {
            NavDirection::Up
        } else {
            NavDirection::Down
        })
    } else {
        Some(if x > 0.0 {
            NavDirection::Right
        } else {
            NavDirection::Left
        })
    }
}

/// How full the battery of a controller is. Most of them know no more than this.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Charge {
    Empty,
    Low,
    Medium,
    Full,
}

impl Charge {
    /// From what Windows tells in thousandths of a watt-hour.
    #[cfg_attr(not(windows), allow(dead_code))]
    fn of(left: i32, full: i32) -> Option<Self> {
        if full <= 0 || left < 0 {
            return None;
        }
        Some(match i64::from(left) * 100 / i64::from(full) {
            0..10 => Self::Empty,
            10..35 => Self::Low,
            35..70 => Self::Medium,
            _ => Self::Full,
        })
    }
}

/// The batteries of the controllers that are connected without a cable and tell about them.
pub fn charges() -> Vec<Charge> {
    #[cfg(windows)]
    {
        let told = other::charges();
        if told.is_empty() {
            (0..4).filter_map(xbox_charge).collect()
        } else {
            told
        }
    }
    #[cfg(not(windows))]
    Vec::new()
}

/// Whether a controller without a cable is about to turn itself off.
pub fn is_battery_low() -> bool {
    #[cfg(windows)]
    {
        (0..4).any(|index| xbox_charge(index).is_some_and(|charge| charge <= Charge::Low))
    }
    #[cfg(not(windows))]
    false
}

/// Only for one that has a battery in use and tells it.
#[cfg(windows)]
fn xbox_charge(index: u32) -> Option<Charge> {
    use windows::Win32::UI::Input::XboxController::{
        BATTERY_DEVTYPE_GAMEPAD, BATTERY_LEVEL_EMPTY, BATTERY_LEVEL_LOW, BATTERY_LEVEL_MEDIUM,
        BATTERY_TYPE_ALKALINE, BATTERY_TYPE_NIMH, XINPUT_BATTERY_INFORMATION,
        XInputGetBatteryInformation,
    };
    let mut battery = XINPUT_BATTERY_INFORMATION::default();
    // SAFETY: `battery` is live and writable for the duration of the call.
    let answer =
        unsafe { XInputGetBatteryInformation(index, BATTERY_DEVTYPE_GAMEPAD, &mut battery) };
    if answer != 0 || ![BATTERY_TYPE_ALKALINE, BATTERY_TYPE_NIMH].contains(&battery.BatteryType) {
        return None;
    }
    Some(match battery.BatteryLevel {
        BATTERY_LEVEL_EMPTY => Charge::Empty,
        BATTERY_LEVEL_LOW => Charge::Low,
        BATTERY_LEVEL_MEDIUM => Charge::Medium,
        _ => Charge::Full,
    })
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

#[cfg(windows)]
fn read_xbox(index: u32) -> Option<PadState> {
    use windows::Win32::UI::Input::XboxController::{
        XINPUT_GAMEPAD_A, XINPUT_GAMEPAD_B, XINPUT_GAMEPAD_BACK, XINPUT_GAMEPAD_DPAD_DOWN,
        XINPUT_GAMEPAD_DPAD_LEFT, XINPUT_GAMEPAD_DPAD_RIGHT, XINPUT_GAMEPAD_DPAD_UP,
        XINPUT_GAMEPAD_LEFT_SHOULDER, XINPUT_GAMEPAD_RIGHT_SHOULDER, XINPUT_GAMEPAD_START,
        XINPUT_GAMEPAD_X, XINPUT_GAMEPAD_Y, XINPUT_STATE, XInputGetState,
    };
    const TRIGGER: u8 = 100;
    let mut state = XINPUT_STATE::default();
    // SAFETY: `state` is live and writable for the duration of the call.
    if unsafe { XInputGetState(index, &mut state) } != 0 {
        return None;
    }
    let pad = state.Gamepad;
    let held = |button| pad.wButtons.contains(button);
    let mut found = PadState {
        direction: direction(
            held(XINPUT_GAMEPAD_DPAD_UP),
            held(XINPUT_GAMEPAD_DPAD_DOWN),
            held(XINPUT_GAMEPAD_DPAD_LEFT),
            held(XINPUT_GAMEPAD_DPAD_RIGHT),
            f32::from(pad.sThumbLX) / 32767.0,
            f32::from(pad.sThumbLY) / 32767.0,
        ),
        ..Default::default()
    };
    for (is_held, button) in [
        (held(XINPUT_GAMEPAD_A), PadButton::Confirm),
        (held(XINPUT_GAMEPAD_B), PadButton::Back),
        (held(XINPUT_GAMEPAD_X), PadButton::Left),
        (held(XINPUT_GAMEPAD_Y), PadButton::Top),
        (held(XINPUT_GAMEPAD_LEFT_SHOULDER), PadButton::LeftShoulder),
        (
            held(XINPUT_GAMEPAD_RIGHT_SHOULDER),
            PadButton::RightShoulder,
        ),
        (pad.bLeftTrigger > TRIGGER, PadButton::LeftTrigger),
        (pad.bRightTrigger > TRIGGER, PadButton::RightTrigger),
        (held(XINPUT_GAMEPAD_START), PadButton::Menu),
        (held(XINPUT_GAMEPAD_BACK), PadButton::View),
    ] {
        if is_held {
            found.press(button);
        }
    }
    Some(found)
}

#[cfg(not(windows))]
fn read_xbox(_: u32) -> Option<PadState> {
    None
}

/// Whether the Xbox button is held; `None` when nothing is connected.
///
/// The documented function leaves this button out. The one with the number 100 in the same
/// library tells it; it is as old as the library and is what other launchers use as well.
#[cfg(windows)]
fn xbox_home(index: u32) -> Option<bool> {
    use std::sync::OnceLock;
    use windows::{
        Win32::{
            System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
            UI::Input::XboxController::{XINPUT_STATE, XInputGetState},
        },
        core::{PCSTR, w},
    };
    type Read = unsafe extern "system" fn(u32, *mut XINPUT_STATE) -> u32;
    const HOME: u16 = 0x0400;
    static READ: OnceLock<Option<Read>> = OnceLock::new();
    let read = READ.get_or_init(|| {
        // SAFETY: the library is Windows' own and stays loaded. The function with this number
        // takes the same as `XInputGetState`; a number instead of a name is passed this way.
        unsafe {
            let library =
                LoadLibraryExW(w!("xinput1_4.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let found = GetProcAddress(library, PCSTR(100 as *const u8))?;
            Some(std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                Read,
            >(found))
        }
    });
    let mut state = XINPUT_STATE::default();
    // SAFETY: `state` is live and writable, and as large as both functions expect.
    let answer = unsafe {
        match read {
            Some(read) => read(index, &mut state),
            None => XInputGetState(index, &mut state),
        }
    };
    (answer == 0).then_some(state.Gamepad.wButtons.0 & HOME != 0)
}

#[cfg(not(windows))]
fn xbox_home(_: u32) -> Option<bool> {
    None
}

/// Whether a controller is connected that only tells the program in front what it does.
pub(crate) fn has_silent_controller() -> bool {
    #[cfg(windows)]
    {
        let mut found = Vec::new();
        other::find(&mut found);
        !found.is_empty()
    }
    #[cfg(not(windows))]
    false
}

/// PlayStation, Nintendo and other controllers that XInput does not know.
#[cfg(windows)]
mod other {
    use super::{Charge, PadButton, PadFamily, PadState, direction};
    use windows::Gaming::Input::{
        GameControllerButtonLabel as Label, GameControllerSwitchPosition as Switch, Gamepad,
        RawGameController,
    };

    const SONY: u16 = 0x054c;
    const NINTENDO: u16 = 0x057e;
    /// More than any controller has; protects against nonsense from a driver.
    const MOST: i32 = 128;

    pub(super) struct Pad {
        controller: RawGameController,
        family: PadFamily,
        map: Vec<Option<PadButton>>,
        buttons: Vec<bool>,
        switches: Vec<Switch>,
        axes: Vec<f64>,
        /// Where the stick was at first. Until it moved, some drivers report a corner.
        rest: Option<(f64, f64)>,
        moved: bool,
    }

    /// From every controller, also those that are read through XInput.
    pub(super) fn charges() -> Vec<Charge> {
        let Ok(list) = RawGameController::RawGameControllers() else {
            return Vec::new();
        };
        (0..list.Size().unwrap_or(0))
            .filter_map(|i| charge(&list.GetAt(i).ok()?))
            .collect()
    }

    fn charge(controller: &RawGameController) -> Option<Charge> {
        // One with a cable says that it has no battery.
        if !controller.IsWireless().ok()? {
            return None;
        }
        let report = controller.TryGetBatteryReport().ok()?;
        Charge::of(
            report
                .RemainingCapacityInMilliwattHours()
                .ok()?
                .Value()
                .ok()?,
            report
                .FullChargeCapacityInMilliwattHours()
                .ok()?
                .Value()
                .ok()?,
        )
    }

    /// Keeps the ones that are still there and adds new ones.
    pub(super) fn find(pads: &mut Vec<Pad>) {
        let Ok(list) = RawGameController::RawGameControllers() else {
            pads.clear();
            return;
        };
        let count = list.Size().unwrap_or(0);
        let now: Vec<_> = (0..count).filter_map(|i| list.GetAt(i).ok()).collect();
        pads.retain(|pad| now.contains(&pad.controller));
        for controller in now {
            // Those that work like an Xbox controller are read through XInput already.
            if pads.iter().any(|pad| pad.controller == controller)
                || Gamepad::FromGameController(&controller).is_ok()
            {
                continue;
            }
            pads.extend(Pad::new(controller));
        }
    }

    impl Pad {
        fn new(controller: RawGameController) -> Option<Self> {
            let count = |n: windows::core::Result<i32>| {
                n.ok()
                    .filter(|n| (0..=MOST).contains(n))
                    .and_then(|n| usize::try_from(n).ok())
            };
            let buttons = count(controller.ButtonCount())?;
            // Wheels, pedals and media remotes also call themselves controllers.
            let axes = count(controller.AxisCount())?;
            let switches = count(controller.SwitchCount())?;
            if buttons < 4 || (axes < 2 && switches == 0) {
                return None;
            }
            let family = family(controller.HardwareVendorId().unwrap_or(0));
            let labels: Vec<_> = (0..buttons)
                .map(|i| {
                    i32::try_from(i)
                        .ok()
                        .and_then(|i| controller.GetButtonLabel(i).ok())
                        .unwrap_or(Label::None)
                })
                .collect();
            Some(Self {
                family,
                map: map(family, &labels),
                buttons: vec![false; buttons],
                switches: vec![Switch::Center; switches],
                axes: vec![0.5; axes],
                controller,
                rest: None,
                moved: false,
            })
        }

        /// Whether the PlayStation button is held. Windows has no label for it, but it has the
        /// same place on the controllers of the PS4 and the PS5.
        pub(super) fn home_held(&mut self) -> bool {
            const PLACE: usize = 12;
            self.family == PadFamily::PlayStation
                && (self.controller)
                    .GetCurrentReading(&mut self.buttons, &mut self.switches, &mut self.axes)
                    .is_ok_and(|time| time != 0)
                && self.buttons.get(PLACE) == Some(&true)
        }

        pub(super) fn read(&mut self) -> Option<PadState> {
            let time = self
                .controller
                .GetCurrentReading(&mut self.buttons, &mut self.switches, &mut self.axes)
                .ok()?;
            // Nothing arrived yet, so the values mean nothing.
            if time == 0 {
                return None;
            }
            let stick = match self.axes.as_slice() {
                [x, y, ..] => Some((*x, *y)),
                _ => None,
            };
            let rest = *self.rest.get_or_insert(stick.unwrap_or((0.5, 0.5)));
            self.moved |=
                stick.is_some_and(|(x, y)| (x - rest.0).abs() > 0.05 || (y - rest.1).abs() > 0.05);
            let centered = |v: f64| (v - 0.5).abs() < 0.2;
            let stick = stick
                .filter(|_| self.moved || (centered(rest.0) && centered(rest.1)))
                .unwrap_or((0.5, 0.5));
            Some(state(
                self.family,
                &self.map,
                &self.buttons,
                self.switches.first().copied(),
                stick,
            ))
        }
    }

    pub(super) fn family(vendor: u16) -> PadFamily {
        match vendor {
            SONY => PadFamily::PlayStation,
            NINTENDO => PadFamily::Nintendo,
            _ => PadFamily::Xbox,
        }
    }

    /// What each button does. Drivers that name their buttons are believed. The others
    /// nearly all follow the order of Sony's.
    pub(super) fn map(family: PadFamily, labels: &[Label]) -> Vec<Option<PadButton>> {
        use PadButton::*;
        let named: Vec<_> = labels
            .iter()
            .map(|label| by_label(family, *label))
            .collect();
        if named.contains(&Some(Confirm)) && named.contains(&Some(Back)) {
            return named;
        }
        let order = match family {
            // B, A, Y, X: people confirm with A.
            PadFamily::Nintendo => [Back, Confirm, Left, Top],
            _ => [Left, Confirm, Back, Top],
        };
        (order.into_iter())
            .chain([
                LeftShoulder,
                RightShoulder,
                LeftTrigger,
                RightTrigger,
                View,
                PadButton::Menu,
            ])
            .map(Some)
            .chain(std::iter::repeat(None))
            .take(labels.len())
            .collect()
    }

    fn by_label(family: PadFamily, label: Label) -> Option<PadButton> {
        use PadButton::*;
        // Nintendo has X at the top and Y on the left.
        let swapped = family == PadFamily::Nintendo;
        Some(match label {
            Label::XboxA | Label::LetterA | Label::Cross => Confirm,
            Label::XboxB | Label::LetterB | Label::Circle => Back,
            Label::XboxX | Label::LetterX if !swapped => Left,
            Label::XboxY | Label::LetterY if !swapped => Top,
            Label::LetterY | Label::Square => Left,
            Label::LetterX | Label::Triangle => Top,
            Label::XboxLeftBumper | Label::LeftBumper | Label::Left1 | Label::LetterL => {
                LeftShoulder
            }
            Label::XboxRightBumper | Label::RightBumper | Label::Right1 | Label::LetterR => {
                RightShoulder
            }
            Label::XboxLeftTrigger | Label::LeftTrigger | Label::Left2 => LeftTrigger,
            Label::XboxRightTrigger | Label::RightTrigger | Label::Right2 => RightTrigger,
            Label::XboxStart
            | Label::XboxMenu
            | Label::Start
            | Label::Menu
            | Label::Options
            | Label::Plus => PadButton::Menu,
            Label::XboxBack
            | Label::XboxView
            | Label::Back
            | Label::View
            | Label::Select
            | Label::Share
            | Label::Minus => View,
            _ => return None,
        })
    }

    pub(super) fn state(
        family: PadFamily,
        map: &[Option<PadButton>],
        held: &[bool],
        arrows: Option<Switch>,
        (x, y): (f64, f64),
    ) -> PadState {
        let arrows = arrows.unwrap_or(Switch::Center);
        let is = |any: &[Switch]| any.contains(&arrows);
        let mut found = PadState {
            direction: direction(
                is(&[Switch::Up, Switch::UpLeft, Switch::UpRight]),
                is(&[Switch::Down, Switch::DownLeft, Switch::DownRight]),
                is(&[Switch::Left]),
                is(&[Switch::Right]),
                // From 0 to 1, and down is more.
                (x * 2.0 - 1.0) as f32,
                (1.0 - y * 2.0) as f32,
            ),
            family,
            ..Default::default()
        };
        for (button, held) in map.iter().zip(held) {
            if let (Some(button), true) = (button, held) {
                found.press(*button);
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn holding(button: PadButton) -> PadState {
        let mut state = PadState::default();
        state.press(button);
        state
    }

    #[test]
    fn two_buttons_count_when_the_second_comes_while_view_is_held() {
        let both = {
            let mut state = holding(PadButton::View);
            state.press(PadButton::LeftShoulder);
            state
        };
        let (none, view) = (PadState::default(), holding(PadButton::View));
        let shoulder = holding(PadButton::LeftShoulder);
        assert_eq!(second_button(&view, &both), Some(PadKey::LeftShoulder));
        // Both between two looks.
        assert_eq!(second_button(&none, &both), Some(PadKey::LeftShoulder));
        // Held on, let go, or the game's own.
        assert_eq!(second_button(&both, &both), None);
        assert_eq!(second_button(&both, &view), None);
        assert_eq!(second_button(&none, &shoulder), None);
        assert_eq!(second_button(&shoulder, &both), None);
        assert_eq!(second_button(&none, &view), None);
    }

    #[test]
    fn the_charge_of_a_controller_has_four_steps() {
        let of = |left| Charge::of(left, 1000);
        assert_eq!(of(50), Some(Charge::Empty));
        assert_eq!(of(200), Some(Charge::Low));
        assert_eq!(of(500), Some(Charge::Medium));
        assert_eq!(of(1000), Some(Charge::Full));
        assert_eq!(of(-1), None);
        assert_eq!(Charge::of(10, 0), None);
        assert!(Charge::Low < Charge::Medium);
    }

    #[test]
    fn a_controller_that_drops_out_for_a_moment_is_not_new() {
        let (start, second) = (Instant::now(), Duration::from_secs(1));
        let mut arrivals = Arrivals::default();
        let mut look = |connected, at: u32| arrivals.look(connected, start + at * second);
        // It was there all along; Windows only told a little later.
        assert!(!look(false, 0) && !look(true, 1));
        assert!(!look(false, 60) && !look(true, 70));
        assert!(!look(false, 100) && look(true, 130));
        assert!(!look(true, 131));
    }

    #[test]
    fn a_controller_switched_on_for_the_first_time_is_new() {
        let (start, second) = (Instant::now(), Duration::from_secs(1));
        let mut arrivals = Arrivals::default();
        assert!(!arrivals.look(false, start));
        assert!(arrivals.look(true, start + 30 * second));
    }

    #[test]
    fn a_button_counts_once_and_only_confirm_tells_when_it_is_let_go() {
        let mut nav = GamepadNavigator::new();
        let now = Instant::now();
        let confirm = holding(PadButton::Confirm);
        assert_eq!(nav.process(confirm, now), [GamepadAction::Select]);
        assert!(nav.process(confirm, now).is_empty());
        let back = holding(PadButton::Back);
        assert_eq!(
            nav.process(back, now),
            [GamepadAction::Back, GamepadAction::Selected]
        );
        assert!(nav.process(PadState::default(), now).is_empty());
    }

    #[test]
    fn a_held_direction_repeats_and_then_hurries() {
        let mut nav = GamepadNavigator::new();
        let start = Instant::now();
        let right = PadState {
            direction: Some(NavDirection::Right),
            ..Default::default()
        };
        let steps = |nav: &mut GamepadNavigator, from: u64, to: u64| -> usize {
            (from..to)
                .step_by(10)
                .map(|ms| nav.process(right, start + Duration::from_millis(ms)).len())
                .sum()
        };
        assert_eq!(steps(&mut nav, 0, 320), 1);
        let calm = steps(&mut nav, 320, 1320);
        assert!((9..=11).contains(&calm), "{calm}");
        steps(&mut nav, 1320, 1520);
        assert!(steps(&mut nav, 1520, 2520) > calm + 5);
        nav.process(PadState::default(), start + Duration::from_secs(3));
        assert_eq!(nav.process(right, start + Duration::from_secs(4)).len(), 1);
    }

    #[test]
    fn the_signs_stay_those_of_the_controller_used_last() {
        let mut nav = GamepadNavigator::new();
        let now = Instant::now();
        let mut pressed = holding(PadButton::Confirm);
        pressed.family = PadFamily::PlayStation;
        nav.process(pressed, now);
        nav.process(PadState::default(), now);
        assert_eq!(nav.family(), PadFamily::PlayStation);
        nav.process(holding(PadButton::Back), now);
        assert_eq!(nav.family(), PadFamily::Xbox);
    }

    #[test]
    fn a_stick_goes_where_it_is_pushed_most_and_drift_is_ignored() {
        let stick = |x, y| direction(false, false, false, false, x, y);
        assert_eq!(stick(0.2, -0.3), None);
        assert_eq!(stick(0.9, 0.6), Some(NavDirection::Right));
        assert_eq!(stick(-0.6, -0.9), Some(NavDirection::Down));
        assert_eq!(
            direction(true, false, false, false, 0.9, 0.0),
            Some(NavDirection::Up)
        );
    }

    #[cfg(windows)]
    mod others {
        use super::super::{other::*, *};
        use windows::Gaming::Input::{
            GameControllerButtonLabel as Label, GameControllerSwitchPosition as Switch,
        };

        #[test]
        fn a_playstation_controller_works_by_the_place_of_its_buttons() {
            let map = map(family(0x054c), &[Label::None; 14]);
            let press = |index: usize| {
                let mut held = [false; 14];
                held[index] = true;
                state(PadFamily::PlayStation, &map, &held, None, (0.5, 0.5))
            };
            assert!(press(1).holds(PadButton::Confirm), "cross");
            assert!(press(2).holds(PadButton::Back), "circle");
            assert!(press(0).holds(PadButton::Left), "square");
            assert!(press(3).holds(PadButton::Top), "triangle");
            assert!(press(9).holds(PadButton::Menu), "options");
            assert!(!press(12).is_used(), "the PS button belongs to the system");
            let arrows = state(
                PadFamily::PlayStation,
                &map,
                &[],
                Some(Switch::DownLeft),
                (0.5, 0.5),
            );
            assert_eq!(arrows.direction, Some(NavDirection::Down));
            let stick = state(PadFamily::PlayStation, &map, &[], None, (0.5, 0.0));
            assert_eq!(stick.direction, Some(NavDirection::Up));
        }

        #[test]
        fn named_buttons_are_believed_and_nintendo_confirms_with_a() {
            let labels = [
                Label::LetterB,
                Label::LetterA,
                Label::LetterX,
                Label::LetterY,
            ];
            assert_eq!(
                map(PadFamily::Nintendo, &labels),
                [
                    PadButton::Back,
                    PadButton::Confirm,
                    PadButton::Top,
                    PadButton::Left
                ]
                .map(Some)
            );
            let unnamed = map(family(0x057e), &[Label::None; 4]);
            assert_eq!(unnamed[1], Some(PadButton::Confirm));
            let xbox = map(PadFamily::Xbox, &labels);
            assert_eq!(xbox[2], Some(PadButton::Left));
        }

        #[test]
        fn looking_for_controllers_never_fails() {
            let mut pads = Vec::new();
            find(&mut pads);
            find(&mut pads);
        }
    }
}
