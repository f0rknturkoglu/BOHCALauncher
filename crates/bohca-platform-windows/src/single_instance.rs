//! Windows single-instance guard and window activation.
#[cfg(windows)]
use anyhow::Result;
#[cfg(windows)]
use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE},
        System::Threading::CreateMutexW,
        UI::WindowsAndMessaging::{FindWindowW, SW_RESTORE, SetForegroundWindow, ShowWindow},
    },
    core::HSTRING,
};

#[derive(Debug)]
pub struct SingleInstanceGuard {
    #[cfg(windows)]
    handle: HANDLE,
}

#[derive(Debug)]
pub enum SingleInstanceStatus {
    Acquired(SingleInstanceGuard),
    AlreadyRunning,
}

#[cfg(windows)]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.handle.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.handle);
            }
        }
    }
}

/// Attempts to acquire the named mutex. If already running, attempts to activate
/// the existing "BOHCA Launcher" window and returns `SingleInstanceStatus::AlreadyRunning`.
pub fn acquire_single_instance(name: &str) -> Result<SingleInstanceStatus> {
    #[cfg(windows)]
    {
        let wide_name = HSTRING::from(name);
        let handle = unsafe { CreateMutexW(None, true, &wide_name)? };
        let last_err = unsafe { GetLastError() };

        if last_err == ERROR_ALREADY_EXISTS {
            // Another instance is already running.
            // Bring existing window to foreground.
            activate_existing_window("BOHCA Launcher");
            unsafe {
                let _ = CloseHandle(handle);
            }
            return Ok(SingleInstanceStatus::AlreadyRunning);
        }

        Ok(SingleInstanceStatus::Acquired(SingleInstanceGuard {
            handle,
        }))
    }

    #[cfg(not(windows))]
    {
        let _ = name;
        Ok(SingleInstanceStatus::Acquired(SingleInstanceGuard {}))
    }
}

/// Looks for a top-level window by title and restores + focuses it.
pub fn activate_existing_window(title: &str) {
    #[cfg(windows)]
    unsafe {
        let wide_title = HSTRING::from(title);
        if let Ok(hwnd) = FindWindowW(None, &wide_title)
            && !hwnd.is_invalid()
        {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = title;
    }
}

/// Hides a window completely; only the tray icon or a second start brings it back.
pub fn hide_window(handle: isize) {
    #[cfg(windows)]
    {
        use windows::Win32::{
            Foundation::HWND,
            UI::WindowsAndMessaging::{SW_HIDE, ShowWindowAsync},
        };
        // SAFETY: only queues a request; an invalid handle is reported, not used.
        let _ = unsafe { ShowWindowAsync(HWND(handle as *mut _), SW_HIDE) };
    }
    #[cfg(not(windows))]
    let _ = handle;
}

/// Shows a hidden or minimized window again.
pub fn show_window(handle: isize) {
    #[cfg(windows)]
    {
        use windows::Win32::{
            Foundation::HWND,
            UI::WindowsAndMessaging::{IsIconic, SW_RESTORE, SW_SHOW, ShowWindowAsync},
        };
        let window = HWND(handle as *mut _);
        // SAFETY: both calls accept any handle and only query or queue a request.
        unsafe {
            let how = if IsIconic(window).as_bool() {
                SW_RESTORE
            } else {
                SW_SHOW
            };
            let _ = ShowWindowAsync(window, how);
        }
    }
    #[cfg(not(windows))]
    let _ = handle;
}

/// Puts the window in front of the others, although another program was used last.
pub fn bring_to_front(handle: isize) {
    #[cfg(windows)]
    {
        use windows::Win32::{
            Foundation::HWND,
            UI::{
                Input::KeyboardAndMouse::{INPUT, INPUT_MOUSE, SendInput},
                WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow},
            },
        };
        show_window(handle);
        let window = HWND(handle as *mut _);
        // SAFETY: calls that accept any handle, and an input that moves nothing.
        unsafe {
            if !SetForegroundWindow(window).as_bool() || GetForegroundWindow() != window {
                // Windows only lets the program that got the last input do this.
                let nothing = INPUT {
                    r#type: INPUT_MOUSE,
                    ..Default::default()
                };
                SendInput(&[nothing], std::mem::size_of::<INPUT>() as i32);
                let _ = SetForegroundWindow(window);
            }
        }
    }
    #[cfg(not(windows))]
    let _ = handle;
}

/// Puts the mouse pointer into the corner of the window, where it covers nothing.
pub fn park_pointer(handle: isize) {
    #[cfg(windows)]
    {
        use windows::Win32::{
            Foundation::{HWND, RECT},
            UI::WindowsAndMessaging::{GetWindowRect, SetCursorPos},
        };
        let mut area = RECT::default();
        // SAFETY: the rectangle is live and writable; any handle is accepted.
        unsafe {
            if GetWindowRect(HWND(handle as *mut _), &mut area).is_ok() {
                let _ = SetCursorPos(area.right - 1, area.bottom - 1);
            }
        }
    }
    #[cfg(not(windows))]
    let _ = handle;
}

pub fn window_is_visible(handle: isize) -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::IsWindowVisible};
        // SAFETY: a query that accepts any handle.
        unsafe { IsWindowVisible(HWND(handle as *mut _)) }.as_bool()
    }
    #[cfg(not(windows))]
    {
        let _ = handle;
        true
    }
}

/// Asks every running BOHCA that was started from this very file to quit, and waits for it.
/// Other copies are left alone. Returns false when one is still running afterwards.
#[cfg(windows)]
pub fn quit_running_copies(patience: std::time::Duration) -> Result<bool> {
    use windows::Win32::{
        Foundation::{LPARAM, WAIT_OBJECT_0, WPARAM},
        System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
        UI::WindowsAndMessaging::{
            FindWindowExW, GetWindowThreadProcessId, PostMessageW, WM_CLOSE,
        },
    };

    let own_path = std::env::current_exe()?.canonicalize()?;
    let deadline = std::time::Instant::now() + patience;
    let mut all_gone = true;
    let mut previous = None;
    // SAFETY: only looks up a top-level window by its class name.
    while let Ok(window) = unsafe { FindWindowExW(None, previous, crate::tray::WINDOW_CLASS, None) }
    {
        previous = Some(window);
        let mut pid = 0;
        // SAFETY: `pid` is writable; a window that is gone leaves it at zero.
        unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
        let same_file = crate::process_monitor::process_path(pid)
            .and_then(|path| std::path::Path::new(&path).canonicalize().ok())
            .is_some_and(|path| path == own_path);
        if !same_file {
            continue;
        }
        // SAFETY: the handle only allows waiting and is closed below. Posting to a window
        // that is already gone is an error, not a fault.
        unsafe {
            let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else {
                continue;
            };
            let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            all_gone &= WaitForSingleObject(process, left.as_millis() as u32) == WAIT_OBJECT_0;
            let _ = CloseHandle(process);
        }
        // The list of windows changed.
        if !all_gone {
            break;
        }
        previous = None;
    }
    Ok(all_gone)
}

#[cfg(not(windows))]
pub fn quit_running_copies(_: std::time::Duration) -> anyhow::Result<bool> {
    Ok(true)
}

/// A plain Windows message, for when BOHCA has no window of its own.
pub fn show_error(title: &str, text: &str) {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
        // SAFETY: both texts outlive the call, which returns when the user closes it.
        unsafe {
            MessageBoxW(
                None,
                &HSTRING::from(text),
                &HSTRING::from(title),
                MB_OK | MB_ICONERROR,
            );
        }
    }
    #[cfg(not(windows))]
    let _ = (title, text);
}
