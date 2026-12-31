//! BOHCA-owned OAuth surface. Codes never enter a console, URL log or database.
use crate::{
    auth_popup::{ClosePopups, Popups, site},
    gog_webview::{Apartment, Controller, Environment},
};
use anyhow::{Context, Result, ensure};
use bohca_core::t;
use bohca_core::{AccountFailure, AccountProgress, AccountState, Source};
use sha2::{Digest, Sha256};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use windows_window::Window;
pub const CLIENT_ID: &str = "34a02cf8f4414e29b15921876da36f9a";
const CODE_SCRIPT: &str = r#"(()=>{try{const t=document.body.innerText;if(t.length>16384)return null;const a=JSON.parse(t);return typeof a.authorizationCode==='string'?a.authorizationCode:null}catch{return null}})()"#;
fn slot(profile: &Path) -> Result<String> {
    ensure!(
        profile.is_absolute(),
        t!("common.absolute_bohca_epic_profile_required")
    );
    let normalized = profile.to_string_lossy().replace('/', "\\").to_lowercase();
    Ok(format!(
        "epic_refresh_{:x}",
        Sha256::digest(normalized.as_bytes())
    ))
}
pub fn refresh(profile: &Path) -> Result<Option<String>> {
    crate::read_secret(&slot(profile)?)
}
pub fn save_refresh(profile: &Path, token: &str) -> Result<()> {
    crate::save_secret(&slot(profile)?, token)
}
pub fn clear_refresh(profile: &Path) -> Result<()> {
    crate::remove_secret(&slot(profile)?)
}
pub fn allowed_navigation(uri: &str) -> bool {
    if uri.len() > 16384 {
        return false;
    }
    url::Url::parse(uri).is_ok_and(|u| {
        u.scheme() == "https"
            && u.username().is_empty()
            && u.password().is_none()
            && u.port().is_none_or(|p| p == 443)
            && matches!(
                u.host_str(),
                Some(
                    "www.epicgames.com"
                        | "epicgames.com"
                        | "accounts.epicgames.com"
                        | "store.epicgames.com"
                )
            )
    })
}
/// The windows Epic opens for signing in through Google.
pub(crate) fn allowed_in_popup(uri: &str) -> bool {
    allowed_navigation(uri)
        || uri.len() <= 16384
            && url::Url::parse(uri).is_ok_and(|u| {
                u.scheme() == "https"
                    && u.username().is_empty()
                    && u.password().is_none()
                    && u.port().is_none_or(|p| p == 443)
                    && crate::gog_navigation::google_page(&u)
            })
}
fn code_page(uri: &str) -> bool {
    allowed_navigation(uri)
        && url::Url::parse(uri).is_ok_and(|u| {
            u.host_str() == Some("www.epicgames.com") && u.path() == "/id/api/redirect" && {
                let clients: Vec<_> = u.query_pairs().filter(|(k, _)| k == "clientId").collect();
                clients.len() == 1 && clients[0].1 == CLIENT_ID
            }
        })
}

fn valid_code(code: &str) -> bool {
    (16..=2048).contains(&code.len())
        && code
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
}
struct Close(Rc<Controller>);
impl Drop for Close {
    fn drop(&mut self) {
        let _ = self.0.close();
    }
}
pub type Progress = Arc<dyn Fn(AccountProgress) + Send + Sync>;
pub fn sign_in(profile: PathBuf, cancel: Arc<AtomicBool>, progress: Progress) -> Result<String> {
    std::thread::Builder::new()
        .name("bohca-epic-auth".into())
        .spawn(move || surface(profile, cancel, progress, false))?
        .join()
        .map_err(|_| anyhow::anyhow!(t!("windows.epic_authentication_thread_stopped")))?
        .context(t!("windows.epic_authorization_did_not_return_a"))
}
pub fn clear(profile: PathBuf, cancel: Arc<AtomicBool>) -> Result<()> {
    clear_refresh(&profile)?;
    if !profile.exists() {
        return Ok(());
    }
    std::thread::Builder::new()
        .name("bohca-epic-clear".into())
        .spawn(move || surface(profile, cancel, Arc::new(|_| {}), true))?
        .join()
        .map_err(|_| anyhow::anyhow!(t!("windows.epic_session_cleanup_thread_stopped")))??;
    Ok(())
}
fn surface(
    profile: PathBuf,
    cancel: Arc<AtomicBool>,
    progress: Progress,
    clear: bool,
) -> Result<String> {
    ensure!(
        profile.is_absolute(),
        t!("common.absolute_bohca_epic_profile_required")
    );
    ensure!(!cancel.load(Ordering::Relaxed), AccountFailure::Cancelled);
    std::fs::create_dir_all(&profile)?;
    let _apartment = Apartment::new()?;
    let environment = Environment::create(&profile.to_string_lossy(), &cancel)
        .context(t!("windows.epic_sign_in_requires_microsoft"))?;
    let closed = Rc::new(Cell::new(false));
    let closing = closed.clone();
    let resize = Rc::new(RefCell::new(None::<Rc<Controller>>));
    let resizing = resize.clone();
    let window = Window::new(t!("windows.bohca_epic_account_sign_in"))
        .size(1000, 760)
        .on_message(move |_, message, _, _| {
            if message == 0x10 {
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
    if clear {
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
    if clear {
        let done = result.clone();
        browser.clear(move |r| *done.borrow_mut() = Some(r.map(|()| String::new())))?;
    }
    let nav_result = result.clone();
    let complete_result = result.clone();
    let web = browser.clone();
    let popup_result = result.clone();
    let popups = Popups::new(allowed_in_popup, move |uri| {
        *popup_result.borrow_mut() = Some(Err(anyhow::anyhow!(
            "{} ({})",
            t!("windows.epic_sign_in_popup_is_unsupported"),
            site(uri)
        )));
    });
    let _popups = ClosePopups(popups.clone());
    let asked = popups.clone();
    let registrations = vec![
        browser.on_navigation_starting(move |args| {
            let uri = args.uri();
            if url::Url::parse(&uri).is_ok_and(|u| {
                u.scheme() == "https"
                    && u.host_str() == Some("localhost")
                    && u.path() == "/launcher/authorized"
                    && u.username().is_empty()
                    && u.password().is_none()
                    && u.port().is_none_or(|p| p == 443)
            }) {
                let _ = args.set_cancel(true);
                let code = url::Url::parse(&uri)
                    .ok()
                    .and_then(|u| {
                        u.query_pairs()
                            .find(|(k, _)| k == "code")
                            .map(|(_, v)| v.into_owned())
                    })
                    .filter(|v| valid_code(v));
                *nav_result.borrow_mut() =
                    Some(code.ok_or_else(|| AccountFailure::InvalidData.into()));
            } else if !allowed_navigation(&uri) {
                let _ = args.set_cancel(true);
                *nav_result.borrow_mut() = Some(Err(anyhow::anyhow!(
                    "{} ({})",
                    t!("windows.epic_sign_in_redirect_is_unsupported"),
                    site(&uri)
                )));
            }
        })?,
        browser.on_new_window_requested(move |args| asked.ask(args))?,
        browser.block_downloads()?,
        browser.on_permission_requested(|args| {
            let _ = args.deny();
        })?,
        browser.on_navigation_completed(move |args| {
            if complete_result.borrow().is_some() || !code_page(&web.source()) {
                return;
            }
            if !args.is_success() || matches!(args.status(), 401 | 403 | 429 | 503) {
                *complete_result.borrow_mut() = Some(Err(AccountFailure::Unavailable.into()));
                return;
            }
            let done = complete_result.clone();
            let failed = complete_result.clone();
            if web
                .execute_script(CODE_SCRIPT, move |json| {
                    let parsed = json
                        .ok()
                        .and_then(|j| serde_json::from_str::<Option<String>>(&j).ok())
                        .flatten()
                        .filter(|v| valid_code(v));
                    *done.borrow_mut() = Some(parsed.ok_or_else(|| AccountFailure::Expired.into()));
                })
                .is_err()
            {
                *failed.borrow_mut() = Some(Err(AccountFailure::Unavailable.into()));
            }
        })?,
    ];
    if !clear {
        let redirect = format!(
            "https://www.epicgames.com/id/api/redirect?clientId={CLIENT_ID}&responseType=code"
        );
        let mut login = url::Url::parse("https://www.epicgames.com/id/login")?;
        login
            .query_pairs_mut()
            .append_pair("redirectUrl", &redirect);
        progress(AccountProgress {
            source: Source::Epic,
            state: AccountState::NeedsUserAction,
            message: t!("windows.sign_in_on_epics_official_page").into(),
        });
        browser.navigate(login.as_str())?;
    }
    let deadline = Instant::now() + Duration::from_secs(if clear { 30 } else { 600 });
    loop {
        ensure!(
            !cancel.load(Ordering::Relaxed) && !closed.get(),
            AccountFailure::Cancelled
        );
        ensure!(Instant::now() < deadline, AccountFailure::Unavailable);
        if let Some(result) = result.borrow_mut().take() {
            drop(registrations);
            return result;
        }
        ensure!(windows_window::pump(), AccountFailure::Cancelled);
        popups.turn(&environment, &window, &controller, &cancel)?;
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_expected_epic_code_origin_and_own_refresh_slot_are_used() -> Result<()> {
        assert!(code_page(&format!(
            "https://www.epicgames.com/id/api/redirect?clientId={CLIENT_ID}&responseType=code"
        )));
        for url in [
            "https://www.epicgames.com.evil.test/id/api/redirect",
            "https://user:pass@www.epicgames.com/",
            "file:///C:/code",
            "https://www.epicgames.com:444/",
            "https://evil.test/",
        ] {
            assert!(!allowed_navigation(url));
        }
        assert!(!code_page(
            "https://www.epicgames.com/id/api/redirect?clientId=other"
        ));
        assert!(valid_code("fixture-auth-code-0123456789"));
        assert!(!valid_code("short"));
        assert!(!valid_code("code-with-a-query?secret=not-a-real-secret"));
        assert_eq!(
            slot(Path::new("C:/bohca/auth/epic"))?,
            slot(Path::new("c:\\bohca\\auth\\epic"))?
        );
        assert_ne!(
            slot(Path::new("C:/bohca/auth/epic"))?,
            slot(Path::new("C:/copy/auth/epic"))?
        );
        Ok(())
    }
}
