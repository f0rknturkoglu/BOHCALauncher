//! Shortens the wait for the first picture, and covers what is left of it.
//!
//! On PCs with two graphics cards Windows wakes the sleeping one before any program can
//! draw with either of them, which takes about a second.
use std::{sync::mpsc, time::Duration};

/// A small window with the BOHCA emblem. It closes when this is dropped.
pub struct LaunchScreen {
    _open: mpsc::Sender<()>,
}

impl LaunchScreen {
    /// Appears only if the start takes longer than `after`.
    pub fn show_after(after: Duration) -> Self {
        let (open, closed) = mpsc::channel();
        in_background("bohca-launch", move || {
            if closed.recv_timeout(after) == Err(mpsc::RecvTimeoutError::Timeout)
                && let Err(error) = native::show_until(&closed)
            {
                tracing::debug!(error = %error, "The launch screen is not available");
            }
        });
        Self { _open: open }
    }
}

/// Wakes the graphics cards while the rest of the program starts.
pub fn wake_graphics() {
    in_background("bohca-graphics", native::wake_graphics);
}

/// The start goes on without these threads if Windows refuses one.
fn in_background(name: &str, work: impl FnOnce() + Send + 'static) {
    if let Err(error) = std::thread::Builder::new().name(name.into()).spawn(work) {
        tracing::debug!(error = %error, name, "A start-up thread is not available");
    }
}

#[cfg(not(windows))]
mod native {
    pub fn show_until(_: &std::sync::mpsc::Receiver<()>) -> anyhow::Result<()> {
        Ok(())
    }
    pub fn wake_graphics() {}
}

#[cfg(windows)]
mod native {
    use anyhow::{Context, Result};
    use bohca_core::t;
    use std::{
        sync::mpsc::{Receiver, RecvTimeoutError},
        time::Duration,
    };
    use windows::{
        Win32::{
            Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM},
            Graphics::{
                Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUNDSMALL, DwmSetWindowAttribute},
                Dxgi::{CreateDXGIFactory1, IDXGIFactory1},
                Gdi::{BeginPaint, CreateSolidBrush, EndPaint, PAINTSTRUCT},
            },
            System::LibraryLoader::GetModuleHandleW,
            UI::{
                HiDpi::GetDpiForSystem,
                WindowsAndMessaging::{
                    CreateWindowExW, DI_NORMAL, DefWindowProcW, DestroyWindow, DispatchMessageW,
                    DrawIconEx, GetClientRect, GetSystemMetrics, HICON, IDC_APPSTARTING,
                    IMAGE_ICON, LR_SHARED, LoadCursorW, LoadImageW, MSG, PM_REMOVE, PeekMessageW,
                    RegisterClassW, SM_CXSCREEN, SM_CYSCREEN, SW_SHOWNOACTIVATE, ShowWindow,
                    WM_PAINT, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
                    WS_POPUP,
                },
            },
        },
        core::{HSTRING, PCWSTR, w},
    };

    const WIDTH: i32 = 300;
    const HEIGHT: i32 = 200;
    const EMBLEM: i32 = 80;
    /// The dark canvas of the game page, as 0x00BBGGRR.
    const CANVAS: COLORREF = COLORREF(0x000F_0B0A);

    pub fn wake_graphics() {
        // SAFETY: takes no input. The factory is only made, not used.
        if let Err(error) = unsafe { CreateDXGIFactory1::<IDXGIFactory1>() } {
            tracing::debug!(error = %error, "Waking the graphics cards failed");
        }
    }

    pub fn show_until(closed: &Receiver<()>) -> Result<()> {
        // SAFETY: the window lives and dies on this thread, and its class is static. It never
        // takes the focus, so the main window still gets it.
        unsafe {
            let instance = HINSTANCE(GetModuleHandleW(None)?.0);
            let class = WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                hCursor: LoadCursorW(None, IDC_APPSTARTING).unwrap_or_default(),
                hbrBackground: CreateSolidBrush(CANVAS),
                lpszClassName: w!("BohcaLaunchScreen"),
                ..Default::default()
            };
            RegisterClassW(&class);
            let (width, height) = (scaled(WIDTH), scaled(HEIGHT));
            let window = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                class.lpszClassName,
                &HSTRING::from(t!("windows.bohca_is_starting")),
                WS_POPUP,
                (GetSystemMetrics(SM_CXSCREEN) - width) / 2,
                (GetSystemMetrics(SM_CYSCREEN) - height) / 2,
                width,
                height,
                None,
                None,
                Some(instance),
                None,
            )
            .context(t!("windows.create_the_launch_screen"))?;
            let corners = DWMWCP_ROUNDSMALL;
            // Square corners are fine where Windows does not know this.
            let _ = DwmSetWindowAttribute(
                window,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&raw const corners).cast(),
                std::mem::size_of_val(&corners) as u32,
            );
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            tracing::debug!("Launch screen shown");
            let mut message = MSG::default();
            loop {
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&message);
                }
                if closed.recv_timeout(Duration::from_millis(15)) != Err(RecvTimeoutError::Timeout)
                {
                    break;
                }
            }
            DestroyWindow(window).context(t!("windows.close_the_launch_screen"))
        }
    }

    fn scaled(size: i32) -> i32 {
        // SAFETY: takes no input.
        size * unsafe { GetDpiForSystem() } as i32 / 96
    }

    extern "system" fn window_proc(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if message != WM_PAINT {
            // SAFETY: passes on exactly what Windows handed over.
            return unsafe { DefWindowProcW(window, message, wparam, lparam) };
        }
        let mut paint = PAINTSTRUCT::default();
        let mut area = RECT::default();
        let side = scaled(EMBLEM);
        // SAFETY: called by Windows for this live window. Windows owns the shared icon.
        unsafe {
            let canvas = BeginPaint(window, &mut paint);
            let emblem = GetModuleHandleW(None).and_then(|module| {
                LoadImageW(
                    Some(HINSTANCE(module.0)),
                    PCWSTR(std::ptr::without_provenance(1)),
                    IMAGE_ICON,
                    side,
                    side,
                    LR_SHARED,
                )
            });
            if let Ok(emblem) = emblem
                && GetClientRect(window, &mut area).is_ok()
            {
                let _ = DrawIconEx(
                    canvas,
                    (area.right - side) / 2,
                    (area.bottom - side) / 2,
                    HICON(emblem.0),
                    side,
                    side,
                    0,
                    None,
                    DI_NORMAL,
                );
            }
            let _ = EndPaint(window, &paint);
        }
        LRESULT(0)
    }
}
