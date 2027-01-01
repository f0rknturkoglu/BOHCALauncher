//! Support for BOHCA's own window over windowed and borderless games.
//!
//! Nothing is ever put into a game's process: no DLL injection, no graphics hook, no
//! global input hook. A kernel-delivered `RegisterHotKey` wakes the panel only while
//! a game is running, and anti-cheat software or exclusive full screen keeps it closed.
use anyhow::{Context, Result, ensure};
use bohca_core::{OverlayHotkey, t};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

/// Information about the window in front of the player when the overlay is asked for.
/// Rects are `(left, top, width, height)` in physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ForegroundTarget {
    pub hwnd: isize,
    pub pid: u32,
    pub monitor_rect: (i32, i32, i32, i32),
    pub window_rect: (i32, i32, i32, i32),
    pub dpi: u32,
    pub exclusive_fullscreen: bool,
}

/// Computes the right-docked overlay window rect `(x, y, width, height)` in physical pixels,
/// clamped so it always fits inside `monitor_rect`.
pub fn compute_panel_rect(monitor_rect: (i32, i32, i32, i32), dpi: u32) -> (i32, i32, i32, i32) {
    let (mon_x, mon_y, mon_w, mon_h) = monitor_rect;
    let mon_w = mon_w.max(320);
    let mon_h = mon_h.max(240);
    let scale = (dpi.max(96) as f32) / 96.0;
    let margin = (20.0 * scale).round() as i32;
    let desired_w = (436.0 * scale).round() as i32;
    let desired_h = (mon_h - margin * 2).min((920.0 * scale).round() as i32);

    let max_w = (mon_w - margin * 2).max(280).min(mon_w);
    let max_h = (mon_h - margin * 2).max(200).min(mon_h);
    let width = desired_w.min(max_w);
    let height = desired_h.min(max_h);
    let x = mon_x + (mon_w - width - margin).max(0);
    let y = mon_y + ((mon_h - height) / 2).max(0);
    (x, y, width, height)
}

const ANTICHEAT_PROCESSES: &[(&str, &str)] = &[
    ("easyanticheat.exe", "Easy Anti-Cheat"),
    ("easyanticheat_eos.exe", "Easy Anti-Cheat"),
    ("easyanticheat_launcher.exe", "Easy Anti-Cheat"),
    ("start_protected_game.exe", "Easy Anti-Cheat"),
    ("beservice.exe", "BattlEye"),
    ("beloader.exe", "BattlEye"),
    ("beclient.exe", "BattlEye"),
    ("beclient_x64.exe", "BattlEye"),
    ("battleye.exe", "BattlEye"),
    ("vgc.exe", "Riot Vanguard"),
    ("vgtray.exe", "Riot Vanguard"),
    ("eaanticheat.gameservice.exe", "EA AntiCheat"),
    ("eaanticheat.gameservicelauncher.exe", "EA AntiCheat"),
    ("faceitclient.exe", "FACEIT Anti-Cheat"),
    ("faceitservice.exe", "FACEIT Anti-Cheat"),
    ("gamemon.des", "nProtect GameGuard"),
    ("gamemon64.des", "nProtect GameGuard"),
    ("npggnt.des", "nProtect GameGuard"),
    ("xigncode.exe", "XIGNCODE3"),
    ("xxd-0.xem", "XIGNCODE3"),
    ("pnkbstra.exe", "PunkBuster"),
    ("pnkbstrb.exe", "PunkBuster"),
    ("sguard64.exe", "Tencent ACE"),
    ("sguardsvc64.exe", "Tencent ACE"),
    ("ace-tray.exe", "Tencent ACE"),
    ("denuvo-anti-cheat.exe", "Denuvo Anti-Cheat"),
];

const ANTICHEAT_DIRS: &[(&str, &str)] = &[
    ("easyanticheat", "Easy Anti-Cheat"),
    ("easyanticheat_eos", "Easy Anti-Cheat"),
    ("battleye", "BattlEye"),
    ("eaanticheat", "EA AntiCheat"),
    ("gameguard", "nProtect GameGuard"),
    ("xigncode", "XIGNCODE3"),
    ("punkbuster", "PunkBuster"),
    ("nprotect", "nProtect GameGuard"),
];

const ANTICHEAT_FILES: &[(&str, &str)] = &[
    ("easyanticheat_x64.dll", "Easy Anti-Cheat"),
    ("easyanticheat_x86.dll", "Easy Anti-Cheat"),
    ("beclient_x64.dll", "BattlEye"),
    ("beclient.dll", "BattlEye"),
    ("eaanticheat.gameservicelauncher.exe", "EA AntiCheat"),
    ("start_protected_game.exe", "Easy Anti-Cheat"),
];

fn lookup(table: &[(&str, &'static str)], name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    table
        .iter()
        .find_map(|&(needle, label)| (lower == needle).then_some(label))
}

fn check_entry(path: &Path) -> Option<&'static str> {
    let name = path.file_name()?.to_str()?;
    if path.is_dir() {
        lookup(ANTICHEAT_DIRS, name)
    } else {
        lookup(ANTICHEAT_FILES, name)
    }
}

/// Checks running executable paths and the running game's folders (root + one level deep)
/// for known anti-cheat software. Returns the anti-cheat name if found.
pub fn detect_anticheat(
    running_executables: &[String],
    game_folders: &[PathBuf],
) -> Option<&'static str> {
    for exe in running_executables {
        let name = exe.rsplit(['\\', '/']).next().unwrap_or(exe);
        if let Some(found) = lookup(ANTICHEAT_PROCESSES, name) {
            return Some(found);
        }
    }
    for folder in game_folders {
        let root = if folder.is_file() {
            folder.parent()
        } else {
            Some(folder.as_path())
        };
        let Some(root) = root else {
            continue;
        };
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if let Some(found) = check_entry(&path) {
                return Some(found);
            }
            if path.is_dir()
                && let Ok(children) = fs::read_dir(&path)
            {
                for child in children.flatten() {
                    if let Some(found) = check_entry(&child.path()) {
                        return Some(found);
                    }
                }
            }
        }
    }
    None
}

/// Inspects live processes (read-only `PROCESS_QUERY_LIMITED_INFORMATION`) and the given
/// game folders for known anti-cheat software.
pub fn active_anticheat(game_folders: &[PathBuf]) -> Option<&'static str> {
    #[cfg(windows)]
    let running: Vec<String> = crate::process_monitor::process_ids()
        .into_iter()
        .filter(|&pid| pid > 4)
        .filter_map(crate::process_monitor::process_path)
        .collect();
    #[cfg(not(windows))]
    let running: Vec<String> = Vec::new();
    detect_anticheat(&running, game_folders)
}

#[cfg(windows)]
pub use native::{
    OverlayHotKey, capture_region, front_program, inspect_foreground, is_covered, local_datetime,
    position_overlay_window, restore_focus, screen_is_taken, tone,
};

#[cfg(not(windows))]
pub struct OverlayHotKey;

#[cfg(not(windows))]
impl OverlayHotKey {
    pub fn new(_: Arc<dyn Fn() + Send + Sync>) -> Self {
        Self
    }
    pub fn arm(&mut self, _: Option<OverlayHotkey>) -> Result<()> {
        Ok(())
    }
}

#[cfg(not(windows))]
pub fn screen_is_taken() -> bool {
    false
}

#[cfg(not(windows))]
pub fn front_program() -> u32 {
    0
}

#[cfg(not(windows))]
pub fn is_covered(_: isize) -> bool {
    false
}

#[cfg(not(windows))]
pub fn inspect_foreground() -> ForegroundTarget {
    ForegroundTarget {
        dpi: 96,
        monitor_rect: (0, 0, 1920, 1080),
        window_rect: (0, 0, 1920, 1080),
        ..Default::default()
    }
}

#[cfg(not(windows))]
pub fn position_overlay_window(_: isize, _: i32, _: i32, _: i32, _: i32) {}

#[cfg(not(windows))]
pub fn restore_focus(_: isize) {}

#[cfg(not(windows))]
pub fn tone(_: bool) {}

#[cfg(not(windows))]
pub fn local_datetime() -> (i32, u32, u32, u32, u32, u32) {
    (2026, 1, 1, 0, 0, 0)
}

#[cfg(not(windows))]
pub fn capture_region(_: (i32, i32, i32, i32)) -> Result<(u32, u32, Vec<u8>)> {
    anyhow::bail!(t!(
        "overlay.screenshot_failed",
        error = "unsupported platform"
    ))
}

#[cfg(windows)]
mod native {
    use super::{Arc, Context, ForegroundTarget, OverlayHotkey, Result, ensure, t};
    use std::{
        cell::RefCell,
        sync::{
            atomic::{AtomicIsize, Ordering},
            mpsc,
        },
        thread::JoinHandle,
    };
    use windows::{
        Win32::{
            Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM},
            Graphics::{
                Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
                Gdi::{
                    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap,
                    CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits,
                    GetMonitorInfoW, HBITMAP, HDC, HGDIOBJ, MONITOR_DEFAULTTONEAREST, MONITORINFO,
                    MonitorFromWindow, ReleaseDC, SRCCOPY, SelectObject,
                },
            },
            System::{
                Diagnostics::Debug::MessageBeep, LibraryLoader::GetModuleHandleW,
                SystemInformation::GetLocalTime,
            },
            UI::{
                HiDpi::GetDpiForWindow,
                Input::KeyboardAndMouse::{
                    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT,
                    RegisterHotKey, UnregisterHotKey, VK_F6, VK_F7, VK_F8, VK_F9,
                },
                Shell::{
                    QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
                    SHQueryUserNotificationState,
                },
                WindowsAndMessaging::{
                    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GW_HWNDPREV,
                    GWL_EXSTYLE, GetForegroundWindow, GetMessageW, GetWindow, GetWindowLongPtrW,
                    GetWindowRect, GetWindowThreadProcessId, HWND_MESSAGE, HWND_TOPMOST, IsIconic,
                    IsWindow, MB_ICONERROR, MB_OK, MSG, PostMessageW, PostQuitMessage,
                    RegisterClassW, SWP_SHOWWINDOW, SetForegroundWindow, SetWindowPos,
                    WINDOW_EX_STYLE, WM_CLOSE, WM_DESTROY, WM_HOTKEY, WNDCLASSW, WS_EX_LAYERED,
                    WS_EX_TRANSPARENT, WS_POPUP,
                },
            },
        },
        core::{PCWSTR, w},
    };

    const HOTKEY_CLASS: PCWSTR = w!("BohcaOverlayHotKey");
    const HOTKEY_ID: i32 = 1;

    struct ActiveHotKey {
        key: OverlayHotkey,
        window: Arc<AtomicIsize>,
        thread: Option<JoinHandle<()>>,
    }

    impl Drop for ActiveHotKey {
        fn drop(&mut self) {
            let hwnd = self.window.load(Ordering::Acquire);
            if hwnd != 0 {
                // SAFETY: posts WM_CLOSE to the hotkey message-only window owned by our thread.
                let _ = unsafe {
                    PostMessageW(Some(HWND(hwnd as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0))
                };
            }
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    /// Owns an optional global hotkey listener thread. While disarmed, no thread exists.
    pub struct OverlayHotKey {
        callback: Arc<dyn Fn() + Send + Sync>,
        active: Option<ActiveHotKey>,
    }

    impl OverlayHotKey {
        pub fn new(callback: Arc<dyn Fn() + Send + Sync>) -> Self {
            Self {
                callback,
                active: None,
            }
        }

        /// Arms the given shortcut, or tears down the thread entirely when `None`.
        pub fn arm(&mut self, hotkey: Option<OverlayHotkey>) -> Result<()> {
            if self.active.as_ref().map(|a| a.key) == hotkey {
                return Ok(());
            }
            self.active = None;
            let Some(key) = hotkey else {
                return Ok(());
            };
            let window = Arc::new(AtomicIsize::new(0));
            let thread_window = window.clone();
            let callback = self.callback.clone();
            let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<()>>(1);
            let thread = std::thread::Builder::new()
                .name("bohca-overlay-key".into())
                .spawn(move || {
                    run_hotkey(key, thread_window, callback, ready_tx);
                })
                .with_context(|| t!("overlay.hotkey_unavailable", key = key.label()))?;
            match ready_rx.recv() {
                Ok(Ok(())) => {
                    self.active = Some(ActiveHotKey {
                        key,
                        window,
                        thread: Some(thread),
                    });
                    Ok(())
                }
                Ok(Err(error)) => {
                    let _ = thread.join();
                    Err(error)
                }
                Err(_) => {
                    let _ = thread.join();
                    Err(anyhow::anyhow!(t!(
                        "overlay.hotkey_unavailable",
                        key = key.label()
                    )))
                }
            }
        }
    }

    thread_local! {
        static HOTKEY_CALLBACK: RefCell<Option<Arc<dyn Fn() + Send + Sync>>> = const { RefCell::new(None) };
    }

    fn hotkey_spec(key: OverlayHotkey) -> (HOT_KEY_MODIFIERS, u32) {
        match key {
            OverlayHotkey::ShiftF9 => (MOD_SHIFT | MOD_NOREPEAT, u32::from(VK_F9.0)),
            OverlayHotkey::AltShiftB => (MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, u32::from(b'B')),
            OverlayHotkey::CtrlShiftB => (MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, u32::from(b'B')),
            OverlayHotkey::ShiftF8 => (MOD_SHIFT | MOD_NOREPEAT, u32::from(VK_F8.0)),
            OverlayHotkey::ShiftF7 => (MOD_SHIFT | MOD_NOREPEAT, u32::from(VK_F7.0)),
            OverlayHotkey::ShiftF6 => (MOD_SHIFT | MOD_NOREPEAT, u32::from(VK_F6.0)),
            OverlayHotkey::AltShiftC => (MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, u32::from(b'C')),
            OverlayHotkey::CtrlShiftC => (MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, u32::from(b'C')),
        }
    }

    fn run_hotkey(
        key: OverlayHotkey,
        shared_window: Arc<AtomicIsize>,
        callback: Arc<dyn Fn() + Send + Sync>,
        ready: mpsc::SyncSender<Result<()>>,
    ) {
        let (modifiers, vk) = hotkey_spec(key);
        // SAFETY: creates a private message-only window on this thread, registers one
        // hotkey bound to it, pumps messages until WM_CLOSE, then unregisters and cleans up.
        unsafe {
            let Ok(module) = GetModuleHandleW(None) else {
                let _ = ready.send(Err(anyhow::anyhow!(t!(
                    "overlay.hotkey_unavailable",
                    key = key.label()
                ))));
                return;
            };
            let instance = HINSTANCE(module.0);
            let class = WNDCLASSW {
                lpfnWndProc: Some(hotkey_proc),
                hInstance: instance,
                lpszClassName: HOTKEY_CLASS,
                ..Default::default()
            };
            RegisterClassW(&class);
            let Ok(hwnd) = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                HOTKEY_CLASS,
                w!("BOHCA overlay hotkey"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(instance),
                None,
            ) else {
                let _ = ready.send(Err(anyhow::anyhow!(t!(
                    "overlay.hotkey_unavailable",
                    key = key.label()
                ))));
                return;
            };
            if RegisterHotKey(Some(hwnd), HOTKEY_ID, modifiers, vk).is_err() {
                let _ = DestroyWindow(hwnd);
                let _ = ready.send(Err(anyhow::anyhow!(t!(
                    "overlay.hotkey_unavailable",
                    key = key.label()
                ))));
                return;
            }
            HOTKEY_CALLBACK.set(Some(callback));
            shared_window.store(hwnd.0 as isize, Ordering::Release);
            let _ = ready.send(Ok(()));

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                DispatchMessageW(&msg);
            }
            let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ID);
            shared_window.store(0, Ordering::Release);
            HOTKEY_CALLBACK.set(None);
        }
    }

    extern "system" fn hotkey_proc(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match message {
            WM_HOTKEY if wparam.0 as i32 == HOTKEY_ID => {
                HOTKEY_CALLBACK.with(|slot| {
                    if let Some(callback) = slot.borrow().as_ref() {
                        callback();
                    }
                });
                LRESULT(0)
            }
            WM_CLOSE => {
                // SAFETY: destroys the window created by `run_hotkey`.
                let _ = unsafe { DestroyWindow(window) };
                LRESULT(0)
            }
            WM_DESTROY => {
                // SAFETY: stops the message loop on this thread.
                unsafe { PostQuitMessage(0) };
                LRESULT(0)
            }
            _ => {
                // SAFETY: standard fallback for unhandled window messages.
                unsafe { DefWindowProcW(window, message, wparam, lparam) }
            }
        }
    }

    fn rect_to_tuple(r: RECT) -> (i32, i32, i32, i32) {
        (
            r.left,
            r.top,
            (r.right - r.left).max(0),
            (r.bottom - r.top).max(0),
        )
    }

    fn clamp_rect(
        rect: (i32, i32, i32, i32),
        bounds: (i32, i32, i32, i32),
    ) -> (i32, i32, i32, i32) {
        let left = rect.0.max(bounds.0);
        let top = rect.1.max(bounds.1);
        let right = (rect.0 + rect.2).min(bounds.0 + bounds.2);
        let bottom = (rect.1 + rect.3).min(bounds.1 + bounds.3);
        if right > left && bottom > top {
            (left, top, right - left, bottom - top)
        } else {
            bounds
        }
    }

    /// Whether a game, a film or a presentation fills the screen.
    pub fn screen_is_taken() -> bool {
        // SAFETY: only asks Windows.
        matches!(
            unsafe { SHQueryUserNotificationState() },
            Ok(QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE)
        )
    }

    /// The number of the program in front.
    pub fn front_program() -> u32 {
        let mut program = 0;
        // SAFETY: a question about a window that may be none, answered into a local.
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut program)) };
        program
    }

    /// Whether nobody can see this window: it is minimized, or the one in front lies all over it.
    pub fn is_covered(handle: isize) -> bool {
        let window = HWND(handle as *mut _);
        // SAFETY: read-only queries that accept any handle, with live local structs.
        unsafe {
            if IsIconic(window).as_bool() {
                return true;
            }
            let front = GetForegroundWindow();
            if front.is_invalid() || front == window {
                return false;
            }
            // After a click on the desktop that one is "in front", although it lies behind all.
            let mut above = GetWindow(window, GW_HWNDPREV).ok();
            while above.is_some_and(|above| above != front) {
                above = above.and_then(|above| GetWindow(above, GW_HWNDPREV).ok());
            }
            if above.is_none() {
                return false;
            }
            // One that lets others shine through, such as a tool for screenshots.
            let style = GetWindowLongPtrW(front, GWL_EXSTYLE) as u32;
            if style & (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) != 0 {
                return false;
            }
            let bounds = |window| {
                let mut raw = RECT::default();
                DwmGetWindowAttribute(
                    window,
                    DWMWA_EXTENDED_FRAME_BOUNDS,
                    (&raw mut raw).cast(),
                    std::mem::size_of::<RECT>() as u32,
                )
                .ok()
                .map(|()| raw)
            };
            let (Some(over), Some(under)) = (bounds(front), bounds(window)) else {
                return false;
            };
            over.left <= under.left
                && over.top <= under.top
                && over.right >= under.right
                && over.bottom >= under.bottom
        }
    }

    /// Queries the foreground window, its monitor bounds, DPI, and exclusive fullscreen state.
    pub fn inspect_foreground() -> ForegroundTarget {
        // SAFETY: read-only Win32 queries on live local structs and handles.
        unsafe {
            let exclusive_fullscreen = matches!(
                SHQueryUserNotificationState(),
                Ok(QUNS_RUNNING_D3D_FULL_SCREEN)
            );
            let hwnd = GetForegroundWindow();
            let mut pid = 0u32;
            if !hwnd.is_invalid() {
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
            }
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let monitor_rect = if GetMonitorInfoW(monitor, &mut info).as_bool() {
                rect_to_tuple(info.rcMonitor)
            } else {
                (0, 0, 1920, 1080)
            };
            let dpi = if !hwnd.is_invalid() {
                GetDpiForWindow(hwnd).max(96)
            } else {
                96
            };
            let mut raw = RECT::default();
            let got_bounds = !hwnd.is_invalid()
                && (DwmGetWindowAttribute(
                    hwnd,
                    DWMWA_EXTENDED_FRAME_BOUNDS,
                    (&raw mut raw).cast(),
                    std::mem::size_of::<RECT>() as u32,
                )
                .is_ok()
                    || GetWindowRect(hwnd, &mut raw).is_ok());
            let window_rect = if got_bounds {
                clamp_rect(rect_to_tuple(raw), monitor_rect)
            } else {
                monitor_rect
            };
            ForegroundTarget {
                hwnd: hwnd.0 as isize,
                pid,
                monitor_rect,
                window_rect,
                dpi,
                exclusive_fullscreen,
            }
        }
    }

    /// Moves and sizes the overlay window above borderless/windowed games.
    pub fn position_overlay_window(hwnd: isize, x: i32, y: i32, width: i32, height: i32) {
        if hwnd == 0 {
            return;
        }
        // SAFETY: positions an existing window owned by BOHCA; errors are ignored safely.
        let _ = unsafe {
            SetWindowPos(
                HWND(hwnd as *mut _),
                Some(HWND_TOPMOST),
                x,
                y,
                width,
                height,
                SWP_SHOWWINDOW,
            )
        };
    }

    /// One of Windows' own sounds: whether what was asked for while a game covers the screen
    /// worked.
    pub fn tone(worked: bool) {
        let kind = if worked { MB_OK } else { MB_ICONERROR };
        // SAFETY: plays in the background and takes no pointers.
        let _ = unsafe { MessageBeep(kind) };
    }

    /// Returns keyboard focus to the game window after closing the overlay.
    pub fn restore_focus(hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        let target = HWND(hwnd as *mut _);
        // SAFETY: checks validity before requesting focus restoration.
        unsafe {
            if IsWindow(Some(target)).as_bool() {
                let _ = SetForegroundWindow(target);
            }
        }
    }

    /// Current wall-clock date and time for screenshot filenames.
    pub fn local_datetime() -> (i32, u32, u32, u32, u32, u32) {
        // SAFETY: fills a local SYSTEMTIME value.
        let now = unsafe { GetLocalTime() };
        (
            i32::from(now.wYear),
            u32::from(now.wMonth),
            u32::from(now.wDay),
            u32::from(now.wHour),
            u32::from(now.wMinute),
            u32::from(now.wSecond),
        )
    }

    struct ScreenDc(HDC);
    impl Drop for ScreenDc {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                // SAFETY: matches `GetDC(None)`.
                unsafe {
                    let _ = ReleaseDC(None, self.0);
                }
            }
        }
    }

    struct MemDc(HDC);
    impl Drop for MemDc {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                // SAFETY: matches `CreateCompatibleDC`.
                unsafe {
                    let _ = DeleteDC(self.0);
                }
            }
        }
    }

    struct Bitmap(HBITMAP);
    impl Drop for Bitmap {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                // SAFETY: matches `CreateCompatibleBitmap`.
                unsafe {
                    let _ = DeleteObject(self.0.into());
                }
            }
        }
    }

    struct SelectedObject(HDC, HGDIOBJ);
    impl Drop for SelectedObject {
        fn drop(&mut self) {
            if !self.0.is_invalid() && !self.1.is_invalid() {
                // SAFETY: restores the previous GDI object before bitmap/DC teardown.
                unsafe {
                    SelectObject(self.0, self.1);
                }
            }
        }
    }

    /// Captures a screen region from the desktop DWM composition surface without touching any
    /// game process. Returns `(width, height, rgba)`.
    pub fn capture_region(rect: (i32, i32, i32, i32)) -> Result<(u32, u32, Vec<u8>)> {
        let (x, y, raw_w, raw_h) = rect;
        ensure!(
            (1..=8_192).contains(&raw_w) && (1..=8_192).contains(&raw_h),
            "invalid capture dimensions: {raw_w}x{raw_h}"
        );
        let width = raw_w as u32;
        let height = raw_h as u32;

        // SAFETY: all GDI handles are owned by RAII guards dropped in reverse order,
        // and the pixel buffer size matches the BITMAPINFO dimensions.
        unsafe {
            let screen = ScreenDc(GetDC(None));
            ensure!(!screen.0.is_invalid(), "could not acquire desktop DC");
            let mem = MemDc(CreateCompatibleDC(Some(screen.0)));
            ensure!(!mem.0.is_invalid(), "could not create memory DC");
            let bitmap = Bitmap(CreateCompatibleBitmap(screen.0, raw_w, raw_h));
            ensure!(!bitmap.0.is_invalid(), "could not create capture bitmap");
            let old = SelectedObject(mem.0, SelectObject(mem.0, bitmap.0.into()));
            BitBlt(mem.0, 0, 0, raw_w, raw_h, Some(screen.0), x, y, SRCCOPY)
                .context("desktop bit-block transfer failed")?;
            drop(old);

            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: raw_w,
                    // Negative height yields top-down rows.
                    biHeight: -raw_h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut pixels = vec![0u8; width as usize * height as usize * 4];
            let rows = GetDIBits(
                mem.0,
                bitmap.0,
                0,
                height,
                Some(pixels.as_mut_ptr().cast()),
                &mut info,
                DIB_RGB_COLORS,
            );
            ensure!(rows as u32 == height, "could not read captured bitmap rows");
            for pixel in pixels.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
                pixel[3] = 255;
            }
            Ok((width, height, pixels))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_known_anticheat_processes_case_insensitively() {
        let running = vec![
            r"C:\Windows\explorer.exe".to_owned(),
            r"C:\Program Files (x86)\EasyAntiCheat_EOS\EasyAntiCheat_EOS.exe".to_owned(),
        ];
        assert_eq!(detect_anticheat(&running, &[]), Some("Easy Anti-Cheat"));
        assert_eq!(
            detect_anticheat(&[r"C:\Riot Vanguard\VGC.EXE".to_owned()], &[]),
            Some("Riot Vanguard")
        );
        assert_eq!(
            detect_anticheat(&[r"C:\Common\BattlEye\BEService.exe".to_owned()], &[]),
            Some("BattlEye")
        );
        assert_eq!(
            detect_anticheat(
                &[r"C:\Program Files\EA\AC\EAAntiCheat.GameService.exe".to_owned()],
                &[]
            ),
            Some("EA AntiCheat")
        );
        assert_eq!(
            detect_anticheat(&[r"C:\Games\Hades\Hades.exe".to_owned()], &[]),
            None
        );
    }

    #[test]
    fn detects_anticheat_markers_in_game_folders() -> Result<()> {
        let clean = tempfile::tempdir()?;
        fs::create_dir_all(clean.path().join("bin"))?;
        fs::write(clean.path().join("bin/game.exe"), b"")?;
        assert_eq!(detect_anticheat(&[], &[clean.path().to_path_buf()]), None);

        let with_dir = tempfile::tempdir()?;
        fs::create_dir_all(with_dir.path().join("BattlEye"))?;
        assert_eq!(
            detect_anticheat(&[], &[with_dir.path().to_path_buf()]),
            Some("BattlEye")
        );

        let with_nested_dll = tempfile::tempdir()?;
        fs::create_dir_all(with_nested_dll.path().join("Game"))?;
        fs::write(
            with_nested_dll.path().join("Game/EasyAntiCheat_x64.dll"),
            b"",
        )?;
        assert_eq!(
            detect_anticheat(&[], &[with_nested_dll.path().to_path_buf()]),
            Some("Easy Anti-Cheat")
        );
        Ok(())
    }

    #[test]
    fn compute_panel_rect_stays_within_monitor_bounds() {
        for (monitor, dpi) in [
            ((0, 0, 1920, 1080), 96),
            ((1920, 0, 3840, 2160), 144),
            ((0, 0, 800, 600), 96),
            ((-1280, 0, 1280, 720), 120),
        ] {
            let (x, y, w, h) = compute_panel_rect(monitor, dpi);
            assert!(w > 0 && h > 0, "empty rect for {monitor:?} dpi={dpi}");
            assert!(x >= monitor.0 && y >= monitor.1);
            assert!(x + w <= monitor.0 + monitor.2);
            assert!(y + h <= monitor.1 + monitor.3);
        }
    }
}
