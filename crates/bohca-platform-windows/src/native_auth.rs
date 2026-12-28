//! Isolated, cancellable provider OAuth surfaces; no credential DOM scraping.
use crate::gog_webview::{Apartment, Controller, Environment};
use anyhow::{Result, ensure};
use bohca_core::t;
use bohca_core::{AccountFailure, Source};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use url::Url;
use windows_window::Window;

pub fn allowed_navigation(source: Source, uri: &str) -> bool {
    if uri.len() > 16384 {
        return false;
    }
    Url::parse(uri).is_ok_and(|u| {
        u.scheme() == "https"
            && u.username().is_empty()
            && u.password().is_none()
            && u.port().is_none_or(|p| p == 443)
            && match source {
                Source::Xbox => matches!(
                    u.host_str(),
                    Some(
                        "login.live.com"
                            | "account.live.com"
                            | "consent.live.com"
                            | "login.microsoftonline.com"
                            | "login.microsoft.com"
                            | "account.microsoft.com"
                    )
                ),
                Source::Amazon => matches!(
                    u.host_str(),
                    Some(
                        "www.amazon.com"
                            | "amazon.com"
                            | "gaming.amazon.com"
                            | "www.amazon.co.uk"
                            | "www.amazon.de"
                            | "www.amazon.fr"
                            | "www.amazon.it"
                            | "www.amazon.es"
                            | "www.amazon.co.jp"
                            | "www.amazon.com.tr"
                    )
                ),
                Source::Steam => matches!(
                    u.host_str(),
                    Some(
                        "steamcommunity.com"
                            | "store.steampowered.com"
                            | "login.steampowered.com"
                            | "help.steampowered.com"
                    )
                ),
                _ => false,
            }
    })
}

/// The return target, state and duplicated query fields are validated by the
/// connector too, before any code exchange or authenticated-state transition.
pub fn is_callback(source: Source, uri: &str) -> bool {
    if uri.len() > 16384 {
        return false;
    }
    let Ok(u) = Url::parse(uri) else {
        return false;
    };
    if !u.username().is_empty()
        || u.password().is_some()
        || (u.fragment().is_some() && source != Source::Xbox)
    {
        return false;
    }
    match source {
        Source::Xbox => {
            allowed_navigation(source, uri)
                && u.host_str() == Some("login.live.com")
                && u.path() == "/oauth20_desktop.srf"
        }
        Source::Amazon => {
            allowed_navigation(source, uri)
                && u.host_str() == Some("www.amazon.com")
                && u.path() == "/"
                && u.query_pairs().any(|(k, v)| {
                    k == "openid.oa2.authorization_code" || k == "openid.mode" && v == "cancel"
                })
        }
        Source::Steam => {
            u.scheme() == "http"
                && u.host_str() == Some("127.0.0.1")
                && u.port() == Some(43821)
                && u.path() == "/bohca/steam"
        }
        _ => false,
    }
}

struct Close(Rc<Controller>);
impl Drop for Close {
    fn drop(&mut self) {
        let _ = self.0.close();
    }
}

pub fn run(
    source: Source,
    profile: PathBuf,
    start: Option<String>,
    cancel: Arc<AtomicBool>,
) -> Result<String> {
    ensure!(
        matches!(source, Source::Steam | Source::Xbox | Source::Amazon),
        t!("windows.unsupported_sign_in_source")
    );
    std::thread::Builder::new()
        .name(format!("bohca-{}-auth", source.key()))
        .spawn(move || surface(source, profile, start, cancel))?
        .join()
        .map_err(|_| anyhow::anyhow!(t!("windows.native_sign_in_thread_stopped")))?
}

fn surface(
    source: Source,
    profile: PathBuf,
    start: Option<String>,
    cancel: Arc<AtomicBool>,
) -> Result<String> {
    ensure!(
        profile.is_absolute(),
        t!("windows.absolute_bohca_session_profile")
    );
    ensure!(!cancel.load(Ordering::Relaxed), AccountFailure::Cancelled);
    if start.is_none() && !profile.exists() {
        return Ok(String::new());
    }
    std::fs::create_dir_all(&profile)?;
    let _apartment = Apartment::new()?;
    let environment = Environment::create(&profile.to_string_lossy(), &cancel)?;
    let closed = Rc::new(Cell::new(false));
    let closing = closed.clone();
    let resize = Rc::new(RefCell::new(None::<Rc<Controller>>));
    let resizing = resize.clone();
    let window = Window::new(&t!("windows.bohca_sign_in", source = source.name()))
        .size(1000, 760)
        .on_message(move |_, msg, _, _| {
            if msg == 0x10 {
                closing.set(true);
                Some(0)
            } else {
                None
            }
        })
        .on_resize(move |w, h| {
            if let Some(c) = resizing.borrow().as_ref() {
                let _ = c.set_bounds(0, 0, w, h);
            }
        })
        .create()?;
    crate::auth_window::set_icon(&window)?;
    if start.is_none() {
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(
                windows::Win32::Foundation::HWND(window.hwnd()),
                windows::Win32::UI::WindowsAndMessaging::SW_HIDE,
            );
        }
    }
    let controller = Rc::new(environment.create_controller(&window, &cancel)?);
    let _close = Close(controller.clone());
    *resize.borrow_mut() = Some(controller.clone());
    let (w, h) = window.client_size();
    controller.set_bounds(0, 0, w, h)?;
    controller.set_allow_external_drop(false)?;
    let browser = controller.webview()?;
    browser.secure_settings()?;
    let result = Rc::new(RefCell::new(None::<Result<String>>));
    let nav_result = result.clone();
    let popup_result = result.clone();
    let popup_browser = browser.clone();
    let _registrations = [
        browser.on_navigation_starting(move |args| {
            let uri = args.uri();
            if is_callback(source, &uri) {
                let _ = args.set_cancel(true);
                *nav_result.borrow_mut() = Some(Ok(uri));
            } else if !allowed_navigation(source, &uri) {
                let _ = args.set_cancel(true);
                *nav_result.borrow_mut() = Some(Err(anyhow::anyhow!(t!(
                    "windows.this_external_sign_in_redirect_is"
                ))));
            }
        })?,
        browser.on_new_window_requested(move |args| {
            let _ = args.set_handled(true);
            let uri = args.uri();
            if is_callback(source, &uri) {
                *popup_result.borrow_mut() = Some(Ok(uri));
            } else if allowed_navigation(source, &uri) {
                if popup_browser.navigate(&uri).is_err() {
                    *popup_result.borrow_mut() = Some(Err(AccountFailure::Unavailable.into()));
                }
            } else {
                *popup_result.borrow_mut() = Some(Err(anyhow::anyhow!(t!(
                    "windows.unsupported_external_sign_in_popup"
                ))));
            }
        })?,
        browser.block_downloads()?,
        browser.on_permission_requested(|args| {
            let _ = args.deny();
        })?,
    ];
    let timeout = if let Some(start) = start {
        ensure!(
            allowed_navigation(source, &start),
            t!("windows.invalid_provider_sign_in_url")
        );
        browser.navigate(&start)?;
        600
    } else {
        let done = result.clone();
        browser.clear(move |r| *done.borrow_mut() = Some(r.map(|()| String::new())))?;
        30
    };
    let deadline = Instant::now() + Duration::from_secs(timeout);
    loop {
        ensure!(
            !cancel.load(Ordering::Relaxed) && !closed.get(),
            AccountFailure::Cancelled
        );
        ensure!(Instant::now() < deadline, AccountFailure::Unavailable);
        if let Some(result) = result.borrow_mut().take() {
            return result;
        }
        ensure!(windows_window::pump(), AccountFailure::Cancelled);
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restrict_origins_and_callbacks() {
        for source in [Source::Steam, Source::Xbox, Source::Amazon] {
            for uri in [
                "https://evil.test/",
                "file:///C:/secret",
                "https://user@www.amazon.com/",
                "https://login.live.com:444/",
                "https://steamcommunity.com.evil.test/",
            ] {
                assert!(!allowed_navigation(source, uri));
            }
        }
        assert!(is_callback(
            Source::Steam,
            "http://127.0.0.1:43821/bohca/steam?state=fixture"
        ));
        assert!(!is_callback(
            Source::Steam,
            "http://localhost:43821/bohca/steam"
        ));
        assert!(!is_callback(
            Source::Xbox,
            "https://evil.test/oauth20_desktop.srf?code=fixture"
        ));
        assert!(is_callback(
            Source::Xbox,
            "https://login.live.com/oauth20_desktop.srf?error=access_denied"
        ));
        assert!(!is_callback(
            Source::Amazon,
            "https://www.amazon.com/ap/signin?openid.oa2.authorization_code=fixture"
        ));
    }
}
