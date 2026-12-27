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
