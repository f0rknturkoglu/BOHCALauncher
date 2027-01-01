//! The icon beside the Windows clock: a click opens BOHCA, a right click offers to quit.

/// What the user asked for through the icon, or with a second start of BOHCA.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayEvent {
    Open,
    Quit,
    /// The id of a game.
    Play(String),
    Couch,
}

impl TrayEvent {
    /// How it travels from one BOHCA to the other.
    fn to_text(&self) -> String {
        match self {
            Self::Open => "open".into(),
            Self::Quit => "quit".into(),
            Self::Play(game) => format!("play {game}"),
            Self::Couch => "couch".into(),
        }
    }

    /// Any program can send one, so nothing but these is understood. Quitting has its own way.
    fn from_text(text: &str) -> Option<Self> {
        match text {
            "open" => Some(Self::Open),
            "couch" => Some(Self::Couch),
            _ => {
                let game = text.strip_prefix("play ")?;
                let plain = |c: char| c.is_ascii_alphanumeric() || c == '-';
                (!game.is_empty() && game.len() <= 64 && game.chars().all(plain))
                    .then(|| Self::Play(game.into()))
            }
        }
    }
}

#[cfg(windows)]
pub(crate) use native::WINDOW_CLASS;
#[cfg(windows)]
pub use native::{TrayIcon, tell_running};

#[cfg(not(windows))]
pub struct TrayIcon;

#[cfg(not(windows))]
impl TrayIcon {
    pub fn new(_: impl Fn(TrayEvent) + Send + 'static) -> anyhow::Result<Self> {
        Ok(Self)
    }
    pub fn is_shown(&self) -> bool {
        false
    }
    pub fn show_notification(&self, _: &str, _: &str) {}
    pub fn set_recent(&self, _: Vec<(String, String)>) {}
}

#[cfg(not(windows))]
pub fn tell_running(_: &TrayEvent) -> bool {
    false
}

#[cfg(windows)]
mod native {
    use super::TrayEvent;
    use anyhow::{Context, Result};
    use bohca_core::t;
    use std::{
        cell::RefCell,
        sync::{
            Arc, Mutex, PoisonError,
            atomic::{AtomicBool, AtomicIsize, Ordering},
        },
        thread::JoinHandle,
    };
    use windows::{
        Win32::{
            Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM},
            System::{DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW},
            UI::{
                Shell::{
                    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE,
                    NIM_MODIFY, NIN_BALLOONUSERCLICK, NOTIFYICONDATAW, Shell_NotifyIconW,
                },
                WindowsAndMessaging::{
                    AllowSetForegroundWindow, AppendMenuW, CreatePopupMenu, CreateWindowExW,
                    DefWindowProcW, DestroyMenu, DestroyWindow, DispatchMessageW, FindWindowExW,
                    GetCursorPos, GetMessageW, GetWindowThreadProcessId, IDI_APPLICATION,
                    LoadIconW, MF_SEPARATOR, MF_STRING, MSG, PostMessageW, PostQuitMessage,
                    RegisterClassW, RegisterWindowMessageW, SMTO_ABORTIFHUNG, SendMessageTimeoutW,
                    SetForegroundWindow, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
                    TrackPopupMenu, WINDOW_EX_STYLE, WM_APP, WM_CLOSE, WM_COPYDATA, WM_DESTROY,
                    WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WNDCLASSW, WS_POPUP,
                },
            },
        },
        core::{HSTRING, PCWSTR, w},
    };

    pub(crate) const WINDOW_CLASS: PCWSTR = w!("BohcaTrayIcon");
    const ICON_ID: u32 = 1001;
    const ICON_USED: u32 = WM_APP + 1;
    const NOTIFY: u32 = WM_APP + 2;
    const REMOVE: u32 = WM_APP + 3;
    const MENU_OPEN: usize = 1;
    const MENU_QUIT: usize = 2;
    const MENU_COUCH: usize = 3;
    /// The games come after this, in their order.
    const MENU_GAMES: usize = 100;
    /// Marks a message as one of BOHCA.
    const TOLD: usize = 0x424F_4843;

    #[derive(Default)]
    struct Shared {
        /// The icon's hidden window; 0 until it exists.
        window: AtomicIsize,
        shown: AtomicBool,
        notification: Mutex<Option<(String, String)>>,
        /// The games played last: id and title.
        recent: Mutex<Vec<(String, String)>>,
    }

    struct State {
        icon: NOTIFYICONDATAW,
        /// Sent by Windows when the taskbar starts, or starts again after a crash.
        taskbar_created: u32,
        shared: Arc<Shared>,
        on_event: Box<dyn Fn(TrayEvent)>,
    }

    thread_local! {
        static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    }

    /// Lives on its own thread, because Windows reports clicks to the thread that made it.
    pub struct TrayIcon {
        shared: Arc<Shared>,
        thread: Option<JoinHandle<()>>,
    }

    impl TrayIcon {
        /// `on_event` is called on the icon's thread and must not block.
        pub fn new(on_event: impl Fn(TrayEvent) + Send + 'static) -> Result<Self> {
            let shared = Arc::new(Shared::default());
            let for_thread = shared.clone();
            let thread = std::thread::Builder::new()
                .name("bohca-tray".into())
                .spawn(move || {
                    if let Err(error) = run(for_thread, Box::new(on_event)) {
                        tracing::warn!(error = %error, "The tray icon is not available");
                    }
                })
                .context(t!("windows.start_the_tray_icon_thread"))?;
            Ok(Self {
                shared,
                thread: Some(thread),
            })
        }

        /// Whether Windows shows the icon. Without it a hidden window could not be reopened.
        pub fn is_shown(&self) -> bool {
            self.shared.shown.load(Ordering::Acquire)
        }

        pub fn show_notification(&self, title: &str, message: &str) {
            *self
                .shared
                .notification
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = Some((title.into(), message.into()));
            self.post(NOTIFY);
        }

        /// The games that the menu of the icon offers.
        pub fn set_recent(&self, games: Vec<(String, String)>) {
            *(self.shared.recent.lock()).unwrap_or_else(PoisonError::into_inner) = games;
        }

        fn post(&self, message: u32) {
            let window = self.shared.window.load(Ordering::Acquire);
            if window != 0 {
                // SAFETY: only posts a message; a window that is already gone is an error.
                let _ = unsafe {
                    PostMessageW(Some(HWND(window as *mut _)), message, WPARAM(0), LPARAM(0))
                };
            }
        }
    }

    impl Drop for TrayIcon {
        fn drop(&mut self) {
            if self.shared.window.load(Ordering::Acquire) != 0
                && let Some(thread) = self.thread.take()
            {
                self.post(REMOVE);
                let _ = thread.join();
            }
        }
    }

    fn run(shared: Arc<Shared>, on_event: Box<dyn Fn(TrayEvent)>) -> Result<()> {
        // SAFETY: plain window setup on this thread. The class name and procedure are static,
        // and the window is destroyed before the message loop ends.
        unsafe {
            let module = GetModuleHandleW(None)?;
            let instance = HINSTANCE(module.0);
            let class = WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                lpszClassName: WINDOW_CLASS,
                ..Default::default()
            };
            // Fails when an earlier icon registered it already, which is fine.
            RegisterClassW(&class);
            // A hidden top-level window: message-only ones do not hear about a new taskbar.
            let window = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                WINDOW_CLASS,
                w!("BOHCA tray icon"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance),
                None,
            )
            .context(t!("windows.create_the_tray_icon_window"))?;

            let mut icon = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: window,
                uID: ICON_ID,
                uFlags: NIF_TIP | NIF_ICON | NIF_MESSAGE,
                uCallbackMessage: ICON_USED,
                ..Default::default()
            };
            icon.hIcon = LoadIconW(Some(instance), PCWSTR(std::ptr::without_provenance(1)))
                .or_else(|_| LoadIconW(None, IDI_APPLICATION))
                .unwrap_or_default();
            set_text(&mut icon.szTip, "BOHCA Launcher");
            STATE.set(Some(State {
                icon,
                taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
                shared: shared.clone(),
                on_event,
            }));
            with_state(add_icon);
            shared.window.store(window.0 as isize, Ordering::Release);

            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                DispatchMessageW(&message);
            }
        }
        STATE.set(None);
        Ok(())
    }

    /// What another BOHCA that was just started has to say.
    fn told(lparam: LPARAM) -> Option<TrayEvent> {
        let data = lparam.0 as *const COPYDATASTRUCT;
        // SAFETY: Windows hands over a copy of the sender's data that is valid during the
        // message, with the length that it tells.
        let bytes = unsafe {
            let data = data.as_ref()?;
            if data.dwData != TOLD || data.lpData.is_null() || data.cbData > 256 {
                return None;
            }
            std::slice::from_raw_parts(data.lpData.cast::<u8>(), data.cbData as usize)
        };
        TrayEvent::from_text(std::str::from_utf8(bytes).ok()?)
    }

    /// Hands it over to the BOHCA that is running. Returns whether one took it.
    pub fn tell_running(event: &TrayEvent) -> bool {
        let text = event.to_text();
        let data = COPYDATASTRUCT {
            dwData: TOLD,
            cbData: text.len() as u32,
            lpData: text.as_ptr() as *mut _,
        };
        // SAFETY: looks up a top-level window; the text and `data` outlive the message, which
        // is given up when nobody answers.
        unsafe {
            let Ok(window) = FindWindowExW(None, None, WINDOW_CLASS, None) else {
                return false;
            };
            let mut pid = 0;
            GetWindowThreadProcessId(window, Some(&mut pid));
            // Only the program that was used last may put another one in front.
            let _ = AllowSetForegroundWindow(pid);
            let mut answer = 0;
            SendMessageTimeoutW(
                window,
                WM_COPYDATA,
                WPARAM(0),
                LPARAM(std::ptr::from_ref(&data) as isize),
                SMTO_ABORTIFHUNG,
                5000,
                Some(&mut answer),
            );
            answer == 1
        }
    }

    fn with_state<T>(use_state: impl FnOnce(&mut State) -> T) -> Option<T> {
        STATE.with(|state| state.try_borrow_mut().ok()?.as_mut().map(use_state))
    }

    fn add_icon(state: &mut State) {
        // SAFETY: `icon` is complete and belongs to a live window of this thread.
        let added = unsafe { Shell_NotifyIconW(NIM_ADD, &state.icon) }.as_bool();
        state.shared.shown.store(added, Ordering::Release);
    }

    fn report(event: TrayEvent) {
        with_state(|state| (state.on_event)(event));
    }

    extern "system" fn window_proc(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match message {
            ICON_USED => match lparam.0 as u32 {
                WM_LBUTTONUP | NIN_BALLOONUSERCLICK => report(TrayEvent::Open),
                WM_RBUTTONUP => {
                    if let Some(event) = ask(window) {
                        report(event);
                    }
                }
                _ => {}
            },
            NOTIFY => {
                with_state(|state| {
                    let pending = state
                        .shared
                        .notification
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .take();
                    if let Some((title, text)) = pending {
                        let mut icon = state.icon;
                        icon.uFlags |= NIF_INFO;
                        icon.dwInfoFlags = NIIF_INFO;
                        set_text(&mut icon.szInfoTitle, &title);
                        set_text(&mut icon.szInfo, &text);
                        // SAFETY: `icon` is a complete copy that outlives the call.
                        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &icon) };
                    }
                });
            }
            WM_COPYDATA => {
                if let Some(event) = told(lparam) {
                    report(event);
                    return LRESULT(1);
                }
            }
            // Nobody can close this window by hand: a newer BOHCA is being installed, or
            // Windows wants the program gone.
            WM_CLOSE => report(TrayEvent::Quit),
            REMOVE => {
                // SAFETY: called on the thread that created the window.
                let _ = unsafe { DestroyWindow(window) };
            }
            WM_DESTROY => {
                with_state(|state| {
                    state.shared.window.store(0, Ordering::Release);
                    state.shared.shown.store(false, Ordering::Release);
                    // SAFETY: `icon` still names this window.
                    let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &state.icon) };
                });
                // SAFETY: ends this thread's own message loop.
                unsafe { PostQuitMessage(0) };
            }
            other => {
                if with_state(|state| {
                    let restarted = other == state.taskbar_created && other != 0;
                    if restarted {
                        add_icon(state);
                    }
                    restarted
                }) != Some(true)
                {
                    // SAFETY: passes on exactly what Windows handed over.
                    return unsafe { DefWindowProcW(window, message, wparam, lparam) };
                }
            }
        }
        LRESULT(0)
    }

    /// Shows the right-click menu. Other messages arrive meanwhile, so no state is held.
    fn ask(window: HWND) -> Option<TrayEvent> {
        // SAFETY: the menu is created, used and destroyed here, on the window's own thread.
        unsafe {
            let menu = CreatePopupMenu().ok()?;
            let games = with_state(|state| {
                (state.shared.recent.lock())
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone()
            })
            .unwrap_or_default();
            let add = |number: usize, text: &str| {
                // In a menu, & underlines the next letter.
                AppendMenuW(
                    menu,
                    MF_STRING,
                    number,
                    &HSTRING::from(text.replace('&', "&&")),
                )
            };
            let line = || AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let ready = (|| {
                for (at, (_, title)) in games.iter().enumerate() {
                    add(MENU_GAMES + at, title)?;
                }
                if !games.is_empty() {
                    line()?;
                }
                add(MENU_OPEN, t!("windows.open_bohca"))?;
                add(MENU_COUCH, t!("couch.mode"))?;
                line()?;
                add(MENU_QUIT, t!("windows.quit"))
            })();
            let mut at = POINT::default();
            let mut chosen = 0;
            if ready.is_ok() && GetCursorPos(&mut at).is_ok() {
                // Without this the menu would stay open after a click elsewhere.
                let _ = SetForegroundWindow(window);
                let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
                chosen = TrackPopupMenu(menu, flags, at.x, at.y, None, window, None).0;
                let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
            }
            let _ = DestroyMenu(menu);
            match chosen as usize {
                MENU_OPEN => Some(TrayEvent::Open),
                MENU_QUIT => Some(TrayEvent::Quit),
                MENU_COUCH => Some(TrayEvent::Couch),
                number => (games.into_iter())
                    .nth(number.checked_sub(MENU_GAMES)?)
                    .map(|(game, _)| TrayEvent::Play(game)),
            }
        }
    }

    fn set_text<const N: usize>(buffer: &mut [u16; N], text: &str) {
        buffer.fill(0);
        for (slot, unit) in buffer[..N - 1].iter_mut().zip(text.encode_utf16()) {
            *slot = unit;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_bohca_says_is_understood() {
        for event in [
            TrayEvent::Open,
            TrayEvent::Couch,
            TrayEvent::Play("a1-b2".into()),
        ] {
            assert_eq!(TrayEvent::from_text(&event.to_text()), Some(event));
        }
        for text in ["", "quit", "play ", "play a b", "play ..\\x", "run calc"] {
            assert_eq!(TrayEvent::from_text(text), None, "{text}");
        }
    }
}
