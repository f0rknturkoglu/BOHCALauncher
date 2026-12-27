//! Native Windows system tray integration and notifications.
#[cfg(windows)]
use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Shell::{
                NIF_ICON, NIF_INFO, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY,
                NOTIFYICONDATAW, Shell_NotifyIconW,
            },
            WindowsAndMessaging::{IDI_APPLICATION, LoadIconW},
        },
    },
    core::PCWSTR,
};

pub struct TrayIcon {
    #[cfg(windows)]
    added: bool,
    #[cfg(windows)]
    nid: NOTIFYICONDATAW,
}

impl Default for TrayIcon {
    fn default() -> Self {
        Self::new()
    }
}

impl TrayIcon {
    pub fn new() -> Self {
        #[cfg(windows)]
        {
            let mut nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: HWND::default(),
                uID: 1001,
                uFlags: NIF_TIP | NIF_ICON,
                ..Default::default()
            };

            unsafe {
                let embedded = GetModuleHandleW(None).ok().and_then(|module| {
                    LoadIconW(
                        Some(HINSTANCE(module.0)),
                        PCWSTR(std::ptr::without_provenance(1)),
                    )
                    .ok()
                });
                if let Some(icon) = embedded {
                    nid.hIcon = icon;
                } else if let Ok(icon) = LoadIconW(None, IDI_APPLICATION) {
                    nid.hIcon = icon;
                }
            }

            set_utf16_buf(&mut nid.szTip, "BOHCA Launcher");

            Self { added: false, nid }
        }

        #[cfg(not(windows))]
        Self {}
    }

    /// Displays the icon in the Windows taskbar tray.
    pub fn show(&mut self) {
        #[cfg(windows)]
        {
            if !self.added {
                unsafe {
                    let _ = Shell_NotifyIconW(NIM_ADD, &self.nid);
                }
                self.added = true;
            }
        }
    }

    /// Updates tooltip text.
    pub fn set_tooltip(&mut self, text: &str) {
        #[cfg(windows)]
        {
            set_utf16_buf(&mut self.nid.szTip, text);
            self.nid.uFlags |= NIF_TIP;
            if self.added {
                unsafe {
                    let _ = Shell_NotifyIconW(NIM_MODIFY, &self.nid);
                }
            }
        }
        #[cfg(not(windows))]
        {
            let _ = text;
        }
    }

    /// Displays a system balloon notification in the Windows notification center.
    pub fn show_notification(&mut self, title: &str, message: &str) {
        #[cfg(windows)]
        {
            set_utf16_buf(&mut self.nid.szInfoTitle, title);
            set_utf16_buf(&mut self.nid.szInfo, message);
            self.nid.uFlags |= NIF_INFO;
            self.nid.dwInfoFlags = NIIF_INFO;

            if self.added {
                unsafe {
                    let _ = Shell_NotifyIconW(NIM_MODIFY, &self.nid);
                }
            } else {
                self.show();
            }
        }
        #[cfg(not(windows))]
        {
            let _ = (title, message);
        }
    }

    /// Removes the icon from the Windows system tray.
    pub fn remove(&mut self) {
        #[cfg(windows)]
        {
            if self.added {
                unsafe {
                    let _ = Shell_NotifyIconW(NIM_DELETE, &self.nid);
                }
                self.added = false;
            }
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        self.remove();
    }
}

#[cfg(windows)]
fn set_utf16_buf<const N: usize>(buf: &mut [u16; N], text: &str) {
    let mut i = 0;
    for c in text.encode_utf16().take(N - 1) {
        buf[i] = c;
        i += 1;
    }
    buf[i] = 0;
}
