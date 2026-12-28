//! Apply the executable's BOHCA icon to native account windows.
use anyhow::{Context, Result};
use bohca_core::t;
use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{LoadIconW, SendMessageW, WM_SETICON},
    },
    core::PCWSTR,
};

pub(crate) fn set_icon(window: &windows_window::Window) -> Result<()> {
    // build.rs embeds the project ICO as resource 1. LoadIcon returns a shared
    // module-owned handle; it must not be destroyed while any window uses it.
    unsafe {
        let module = GetModuleHandleW(None).context(t!("windows.locate_bohca_icon_module"))?;
        let icon = LoadIconW(
            Some(HINSTANCE(module.0)),
            PCWSTR(std::ptr::without_provenance(1)),
        )
        .context(t!("windows.load_bohca_application_icon"))?;
        let hwnd = HWND(window.hwnd());
        SendMessageW(
            hwnd,
            WM_SETICON,
            Some(WPARAM(0)),
            Some(LPARAM(icon.0 as isize)),
        );
        SendMessageW(
            hwnd,
            WM_SETICON,
            Some(WPARAM(1)),
            Some(LPARAM(icon.0 as isize)),
        );
    }
    Ok(())
}
