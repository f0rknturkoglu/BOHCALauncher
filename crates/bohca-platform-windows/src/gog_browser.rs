//! Dedicated GOG-only browser transport. No cookie/token extraction or host objects.
use crate::{
    auth_popup::{ClosePopups, Popups, site},
    gog_webview::{Apartment, Controller, Environment},
};
use anyhow::{Context, Result, ensure};
use bohca_core::t;
use bohca_core::{AccountFailure, AccountProgress, AccountState, Source};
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
use windows_window::Window;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Account,
    Products(u32),
    HiddenProducts(u32),
}
impl Request {
    fn url(self) -> String {
        match self {
            Self::Account => "https://menu.gog.com/v1/account/basic".into(),
            Self::Products(page) => format!(
                "https://www.gog.com/account/getFilteredProducts?hiddenFlag=0&mediaType=1&page={page}&sortBy=title"
            ),
            Self::HiddenProducts(page) => format!(
                "https://www.gog.com/account/getFilteredProducts?hiddenFlag=1&mediaType=1&page={page}&sortBy=title"
            ),
        }
    }
    fn script(self) -> &'static str {
        match self {
            Self::Account => ACCOUNT_PROJECTION,
            Self::Products(_) | Self::HiddenProducts(_) => PRODUCTS_PROJECTION,
        }
    }
}
// Project ONLY non-secret fields inside the authenticated browser. In particular the
// account endpoint's accessToken never crosses into Rust, SQLite, events or logs.
const ACCOUNT_PROJECTION: &str = r#"(()=>{const status=performance.getEntriesByType('navigation')[0]?.responseStatus||0;try{const text=document.body.innerText;if(text.length>8388608)return{status,error:'limit'};const a=JSON.parse(text);return{status,data:{isLoggedIn:a.isLoggedIn,userId:a.userId,username:a.username}}}catch{return{status,error:'schema'}}})()"#;
const PRODUCTS_PROJECTION: &str = r#"(()=>{const status=performance.getEntriesByType('navigation')[0]?.responseStatus||0;try{const text=document.body.innerText;if(text.length>8388608)return{status,error:'limit'};const p=JSON.parse(text);return{status,data:{page:p.page,totalPages:p.totalPages,totalProducts:p.totalProducts,products:Array.isArray(p.products)?p.products.map(g=>({id:g.id,title:g.title,isGame:g.isGame,isMovie:g.isMovie,category:g.category})):null}}}catch{return{status,error:'schema'}}})()"#;
pub fn allowed_navigation(uri: &str) -> bool {
    url::Url::parse(uri).is_ok_and(|u| {
        u.scheme() == "https"
            && u.username().is_empty()
            && u.password().is_none()
            && u.port().is_none_or(|p| p == 443)
            && matches!(
                u.host_str(),
                Some("www.gog.com" | "gog.com" | "auth.gog.com" | "login.gog.com" | "menu.gog.com")
            )
    })
}
struct CloseController(Rc<Controller>);
impl Drop for CloseController {
    fn drop(&mut self) {
        let _ = self.0.close();
    }
}
pub type Progress = Arc<dyn Fn(AccountProgress) + Send + Sync>;
struct LoginWatch {
    waiting: bool,
    next_probe: Instant,
}
impl LoginWatch {
    fn new(interactive: bool) -> Self {
        Self {
            waiting: interactive,
            next_probe: Instant::now(),
        }
    }
    fn probe_due(&mut self, at: Instant, busy: bool) -> bool {
        if self.waiting && !busy && at >= self.next_probe {
            self.next_probe = at + Duration::from_secs(5);
            true
        } else {
            false
        }
    }
    fn verified(&mut self) {
        self.waiting = false;
    }
}
pub fn run<F>(
    profile: PathBuf,
    interactive: bool,
    clear: bool,
    verify: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    progress: Progress,
    handler: F,
) -> Result<()>
where
    F: FnMut(Request, &str) -> Result<Option<Request>> + Send + 'static,
{
    std::thread::Builder::new()
        .name("bohca-gog-auth".into())
        .spawn(move || {
            session(
                profile,
                interactive,
                clear,
                verify,
                cancel,
                progress,
                handler,
            )
        })?
        .join()
        .map_err(|_| anyhow::anyhow!(t!("windows.gog_authentication_thread_stopped")))?
}
fn session<F>(
    profile: PathBuf,
    interactive: bool,
    clear: bool,
    verify: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    progress: Progress,
    handler: F,
) -> Result<()>
where
    F: FnMut(Request, &str) -> Result<Option<Request>> + 'static,
{
    ensure!(
        profile.is_absolute(),
        t!("windows.gog_session_directory_must_be_absolute")
    );
    std::fs::create_dir_all(&profile)?;
    ensure!(!cancel.load(Ordering::Relaxed), AccountFailure::Cancelled);
    let _apartment = Apartment::new()?;
    let environment = Environment::create(&profile.to_string_lossy(), &cancel)
        .context(t!("windows.create_isolated_gog_browser_check"))?;
    let closed = Rc::new(Cell::new(false));
    let close = closed.clone();
    let resize = Rc::new(RefCell::new(None::<Rc<Controller>>));
    let on_resize = resize.clone();
    let window = Window::new(if interactive {
        t!("windows.bohca_gog_sign_in_automatic_session")
    } else {
        t!("windows.bohca_verifying_gog_library")
    })
    .size(1000, 760)
    .on_message(move |_, msg, _, _| {
        if msg == 0x0010 {
            close.set(true);
            Some(0)
        } else {
            None
        }
    })
    .on_resize(move |w, h| {
        if let Some(controller) = on_resize.borrow().as_ref() {
            let _ = controller.set_bounds(0, 0, w, h);
        }
    })
    .create()?;
    crate::auth_window::set_icon(&window)?;
    if !interactive {
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(
                windows::Win32::Foundation::HWND(window.hwnd()),
                windows::Win32::UI::WindowsAndMessaging::SW_HIDE,
            );
        }
    }
    let controller = Rc::new(environment.create_controller(&window, &cancel)?);
    let _close = CloseController(controller.clone());
    *resize.borrow_mut() = Some(controller.clone());
    let (width, height) = window.client_size();
    controller.set_bounds(0, 0, width, height)?;
    let browser = controller.webview()?;
    browser.secure_settings()?;
    controller.set_allow_external_drop(false)?;
    let complete = Rc::new(Cell::new(false));
    let failure = Rc::new(RefCell::new(None::<anyhow::Error>));
    let policy = Rc::new(RefCell::new(crate::gog_navigation::NavigationPolicy::new(
        interactive,
    )));
    let navigation_policy = policy.clone();
    let nav_failure = failure.clone();
    let popup_policy = policy.clone();
    let popup_failure = failure.clone();
    let popups = Popups::new(
        move |uri| popup_policy.borrow_mut().allow(uri),
        move |uri| {
            *popup_failure.borrow_mut() = Some(anyhow::anyhow!(
                "{} ({})",
                t!("windows.gog_sign_in_popup_blocked_unsupported"),
                site(uri)
            ));
        },
    );
    let _popups = ClosePopups(popups.clone());
    let asked = popups.clone();
    let mut registrations = vec![
        browser.on_navigation_starting(move |args| {
            let uri = args.uri();
            if !navigation_policy.borrow_mut().allow(&uri) {
                let _ = args.set_cancel(true);
                *nav_failure.borrow_mut() = Some(anyhow::anyhow!(
                    "{} ({})",
                    t!("windows.gog_sign_in_redirect_blocked_use"),
                    site(&uri)
                ));
            }
        })?,
        browser.on_new_window_requested(move |args| asked.ask(args))?,
        browser.block_downloads()?,
        browser.on_permission_requested(|args| {
            let _ = args.deny();
        })?,
    ];
    if clear {
        let done = complete.clone();
        let error = failure.clone();
        browser.clear(move |result| {
            if result.is_err() {
                *error.borrow_mut() = Some(AccountFailure::Unavailable.into());
            }
            done.set(true);
        })?;
    } else {
        // A second, invisible view shares ONLY this BOHCA environment's cookie
        // jar. Probing it never navigates away from an inline login/MFA form.
        let probe_controller = if interactive {
            Some(Rc::new(environment.create_controller(&window, &cancel)?))
        } else {
            None
        };
        let _probe_close = probe_controller
            .as_ref()
            .map(|c| CloseController(c.clone()));
        let transport = if let Some(probe) = &probe_controller {
            probe.set_bounds(0, 0, width, height)?;
            let view = probe.webview()?;
            probe.set_visible(false)?;
            probe.set_allow_external_drop(false)?;
            view.secure_settings()?;
            registrations.push(view.on_navigation_starting(|args| {
                if !allowed_navigation(&args.uri()) {
                    let _ = args.set_cancel(true);
                }
            })?);
            registrations.push(view.block_downloads()?);
            registrations.push(view.on_permission_requested(|args| {
                let _ = args.deny();
            })?);
            registrations.push(view.on_new_window_requested(|args| {
                let _ = args.set_handled(true);
            })?);
            view
        } else {
            browser.clone()
        };
        let request = Rc::new(Cell::new(None::<Request>));
        let response = Rc::new(RefCell::new(None::<(Request, String)>));
        let requested = request.clone();
        let received = response.clone();
        let web = transport.clone();
        let error = failure.clone();
        registrations.push(transport.on_navigation_completed(move |args| {
            let Some(current) = requested.get() else {
                return;
            };
            let status = args.status();
            if matches!(status, 401 | 403 | 429 | 503) {
                requested.set(None);
                *received.borrow_mut() =
                    Some((current, serde_json::json!({"status":status}).to_string()));
                return;
            }
            if !args.is_success() {
                if matches!(current, Request::HiddenProducts(_)) {
                    requested.set(None);
                    *received.borrow_mut() =
                        Some((current, serde_json::json!({"status":502}).to_string()));
                } else {
                    *error.borrow_mut() = Some(AccountFailure::Unavailable.into());
                }
                return;
            }
            if web.source() != current.url() {
                if matches!(current, Request::HiddenProducts(_))
                    || (interactive && current == Request::Account)
                {
                    requested.set(None);
                    *received.borrow_mut() =
                        Some((current, serde_json::json!({"status":401}).to_string()));
                } else {
                    *error.borrow_mut() = Some(AccountFailure::Expired.into());
                }
                return;
            }
            requested.set(None);
            let sink = received.clone();
            let script_error = error.clone();
            if web
                .execute_script(current.script(), move |value| match value {
                    Ok(json) if json.len() <= 8 * 1024 * 1024 => {
                        let projected =
                            serde_json::from_str::<serde_json::Value>(&json).map(|mut value| {
                                if status != 0 {
                                    value["status"] = status.into();
                                }
                                value.to_string()
                            });
                        match projected {
                            Ok(value) => *sink.borrow_mut() = Some((current, value)),
                            Err(_) => {
                                *script_error.borrow_mut() =
                                    Some(AccountFailure::InvalidData.into())
                            }
                        }
                    }
                    _ => *script_error.borrow_mut() = Some(AccountFailure::InvalidData.into()),
                })
                .is_err()
            {
                *error.borrow_mut() = Some(AccountFailure::Unavailable.into());
            }
        })?);
        if interactive {
            browser.navigate("https://www.gog.com/account/")?;
            progress(AccountProgress {
                source: Source::Gog,
                state: AccountState::NeedsUserAction,
                message: t!("windows.sign_in_on_gog_bohca_checks").into(),
            });
        } else {
            verify.store(true, Ordering::Relaxed);
        }
        let mut handler = handler;
        let mut retry = None::<(Request, Instant)>;
        let mut retries = 0u32;
        let mut requested_at = Instant::now();
        let mut login = LoginWatch::new(interactive);
        let deadline = Instant::now() + Duration::from_secs(if interactive { 600 } else { 300 });
        while !complete.get() {
            ensure!(
                !cancel.load(Ordering::Relaxed) && !closed.get(),
                AccountFailure::Cancelled
            );
            ensure!(Instant::now() < deadline, AccountFailure::Unavailable);
            if let Some(error) = failure.borrow_mut().take() {
                return Err(error);
            }
            if !windows_window::pump() {
                return Err(AccountFailure::Cancelled.into());
            }
            popups.turn(&environment, &window, &controller, &cancel)?;
            if request.get().is_some() && requested_at.elapsed() > Duration::from_secs(45) {
                if let Some(current @ Request::HiddenProducts(_)) = request.take() {
                    *response.borrow_mut() =
                        Some((current, serde_json::json!({"status":504}).to_string()));
                } else {
                    return Err(AccountFailure::Unavailable.into());
                }
            }
            if login.probe_due(
                Instant::now(),
                request.get().is_some() || response.borrow().is_some() || retry.is_some(),
            ) {
                verify.store(true, Ordering::Relaxed);
            }
            if request.get().is_none()
                && response.borrow().is_none()
                && retry.is_none()
                && verify.swap(false, Ordering::Relaxed)
            {
                request.set(Some(Request::Account));
                requested_at = Instant::now();
                transport.navigate(&Request::Account.url())?;
            }
            let next_response = response.borrow_mut().take();
            if let Some((current, json)) = next_response {
                #[derive(serde::Deserialize)]
                struct Status {
                    #[serde(default)]
                    status: u16,
                }
                let status: Status =
                    serde_json::from_str(&json).map_err(|_| AccountFailure::InvalidData)?;
                if matches!(status.status, 429 | 503)
                    && retries < 2
                    && !matches!(current, Request::HiddenProducts(_))
                {
                    retries += 1;
                    retry = Some((current, Instant::now() + Duration::from_secs(60)));
                    progress(AccountProgress {
                        source: Source::Gog,
                        state: AccountState::TemporarilyUnavailable,
                        message: t!("windows.gog_requested_a_delayed_retry_waiting").into(),
                    });
                } else if login.waiting
                    && current == Request::Account
                    && matches!(status.status, 401 | 403)
                {
                    // Not signed in yet. Keep the visible login/MFA page intact.
                    continue;
                } else if matches!(status.status, 401 | 403)
                    && !matches!(current, Request::HiddenProducts(_))
                {
                    return Err(AccountFailure::Expired.into());
                } else {
                    retries = 0;
                    let handled = handler(current, &json);
                    if login.waiting
                        && matches!(current, Request::Account)
                        && handled
                            .as_ref()
                            .err()
                            .and_then(|e| e.downcast_ref::<AccountFailure>())
                            .is_some_and(|e| matches!(e, AccountFailure::Expired))
                    {
                        // The account page may show an inline login before authentication.
                        // A failed probe is never success; leave the user-controlled flow open.
                        continue;
                    }
                    match handled? {
                        Some(next) => {
                            if current == Request::Account && login.waiting {
                                login.verified();
                                // Identity has been validated by the collector;
                                // inventory/final identity checks continue hidden.
                                unsafe {
                                    let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(
                                        windows::Win32::Foundation::HWND(window.hwnd()),
                                        windows::Win32::UI::WindowsAndMessaging::SW_HIDE,
                                    );
                                }
                            }
                            request.set(Some(next));
                            requested_at = Instant::now();
                            transport.navigate(&next.url())?;
                        }
                        None => complete.set(true),
                    }
                }
            }
            if retry.is_some_and(|(_, time)| Instant::now() >= time)
                && let Some((next, _)) = retry.take()
            {
                request.set(Some(next));
                requested_at = Instant::now();
                transport.navigate(&next.url())?;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    let deadline = Instant::now() + Duration::from_secs(30);
    while !complete.get() {
        ensure!(!cancel.load(Ordering::Relaxed), AccountFailure::Cancelled);
        ensure!(Instant::now() < deadline, AccountFailure::Unavailable);
        if !windows_window::pump() {
            return Err(AccountFailure::Cancelled.into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    drop(registrations);
    if let Some(error) = failure.borrow_mut().take() {
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inline_login_is_probed_without_a_navigation_return_and_stops_after_verification() {
        let mut login = LoginWatch::new(true);
        let at = Instant::now();
        assert!(login.probe_due(at, false));
        assert!(!login.probe_due(at + Duration::from_secs(1), false));
        assert!(!login.probe_due(at + Duration::from_secs(5), true));
        assert!(login.probe_due(at + Duration::from_secs(5), false));
        login.verified();
        assert!(!login.probe_due(at + Duration::from_secs(20), false));
        assert!(!LoginWatch::new(false).probe_due(at + Duration::from_secs(20), false));
    }
    #[test]
    fn authentication_navigation_is_strictly_scoped() {
        for good in [
            "https://www.gog.com/account/",
            "https://auth.gog.com/login",
            "https://menu.gog.com/v1/account/basic",
        ] {
            assert!(allowed_navigation(good));
        }
        for bad in [
            "http://www.gog.com/",
            "https://gog.com.evil.example/",
            "https://user:secret@www.gog.com/",
            "file:///C:/a.html",
            "https://www.gog.com:444/",
        ] {
            assert!(!allowed_navigation(bad));
        }
    }
}
