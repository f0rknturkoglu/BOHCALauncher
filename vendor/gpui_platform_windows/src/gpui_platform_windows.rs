#![cfg(target_os = "windows")]

mod clipboard;
mod destination_list;
mod dialog;
mod direct_manipulation;
mod direct_write;
mod dispatcher;
mod display;
mod events;
mod graphics;
mod keyboard;
mod platform;
mod system_notifications;
mod system_settings;
mod util;
mod vsync;
mod window;
mod wrapper;

pub(crate) use clipboard::*;
pub(crate) use destination_list::*;
pub(crate) use direct_write::*;
pub(crate) use dispatcher::*;
pub(crate) use display::*;
pub(crate) use events::*;
pub(crate) use keyboard::*;
pub(crate) use platform::*;
pub(crate) use system_notifications::*;
pub(crate) use system_settings::*;
pub(crate) use util::*;
pub(crate) use vsync::*;
pub(crate) use window::*;
pub(crate) use wrapper::*;

pub use platform::WindowsPlatform;

pub(crate) use windows::Win32::Foundation::HWND;

/// BOHCA: how much larger than usual everything is drawn, in thousandths.
static INTERFACE_SCALE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1000);

/// BOHCA: draws everything `scale` times as large, on top of the monitor's own scaling.
/// `window` is laid out again as soon as it handles its messages.
pub fn set_interface_scale(window: isize, scale: f32) {
    use gpui_util::ResultExt as _;
    use windows::Win32::{
        Foundation::{LPARAM, WPARAM},
        UI::WindowsAndMessaging::PostMessageW,
    };
    let thousandths = (scale.clamp(1.0, 2.0) * 1000.0).round() as u32;
    INTERFACE_SCALE.store(thousandths, std::sync::atomic::Ordering::Relaxed);
    // SAFETY: The message carries no pointer, and a handle that is not valid is reported.
    unsafe {
        PostMessageW(
            Some(HWND(window as *mut _)),
            WM_BOHCA_INTERFACE_SCALE,
            WPARAM(0),
            LPARAM(0),
        )
    }
    .log_err();
}

pub(crate) fn interface_scale() -> f32 {
    INTERFACE_SCALE.load(std::sync::atomic::Ordering::Relaxed) as f32 / 1000.0
}
