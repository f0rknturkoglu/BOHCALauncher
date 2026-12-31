//! Sign-in to stores whose own web page knows the session: a window of BOHCA with a browser
//! profile of its own. The person signs in there on the store's page; a second, invisible
//! page of the same profile tells when that worked. Nothing is read from the sign-in page.
use crate::gog_webview::{Apartment, Controller, Environment, WebView};
use anyhow::{Result, ensure};
use bohca_core::{AccountFailure, Source, t};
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
use windows::{
    Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP},
    },
    core::w,
};
use windows_window::Window;

/// Where people of these stores may sign in with an account from somewhere else.
const OTHER_ACCOUNTS: [&str; 15] = [
    "accounts.google.com",
    "accounts.youtube.com",
    "appleid.apple.com",
    "www.facebook.com",
    "m.facebook.com",
    "login.live.com",
    "account.live.com",
    "steamcommunity.com",
    "store.steampowered.com",
    "login.steampowered.com",
    "my.account.sony.com",
    "ca.account.sony.com",
    "auth.api.sonyentertainmentnetwork.com",
    "accounts.nintendo.com",
    "id.twitch.tv",
];
const LARGEST_ANSWER: usize = 1024 * 1024;

pub struct Site {
    pub source: Source,
    /// The domains of the store itself, with everything below them.
    pub domains: &'static [&'static str],
    pub sign_in: &'static str,
    /// The page that knows the session, and what to run there: it returns an empty text
    /// while nobody is signed in.
    pub session: &'static str,
    pub read: &'static str,
    /// When the session is over but the store remembers the person: a page and what to run
    /// there until it returns `true`. The store then goes back to `session` by itself.
    pub go_on: Option<(&'static str, &'static str)>,
}

impl Site {
    fn allows(&self, uri: &str) -> bool {
        uri.len() <= 16384
            && Url::parse(uri).is_ok_and(|url| {
                url.scheme() == "https"
                    && url.username().is_empty()
                    && url.password().is_none()
                    && url.port().is_none()
                    && url.host_str().is_some_and(|host| {
                        OTHER_ACCOUNTS.contains(&host)
                            || self.domains.iter().any(|domain| {
                                host == *domain
                                    || (host.strip_suffix(domain))
                                        .is_some_and(|rest| rest.ends_with('.'))
                            })
                    })
            })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visit {
    /// The person signs in.
    SignIn,
    /// Only looks whether the earlier sign-in still counts. Nothing is shown.
    Quiet,
    /// Forgets the sign-in.
    SignOut,
}

/// What the store's page answered. Empty after signing out.
pub fn run(
    site: &'static Site,
    profile: PathBuf,
    visit: Visit,
    cancel: Arc<AtomicBool>,
) -> Result<String> {
    start(site, site.session.to_owned(), profile, visit, cancel)
}

/// Like a quiet visit, but to another page of the store.
pub fn look_at(
    site: &'static Site,
    address: String,
    profile: PathBuf,
    cancel: Arc<AtomicBool>,
) -> Result<String> {
    start(site, address, profile, Visit::Quiet, cancel)
}

fn start(
    site: &'static Site,
    session: String,
    profile: PathBuf,
    visit: Visit,
    cancel: Arc<AtomicBool>,
) -> Result<String> {
    std::thread::Builder::new()
        .name(format!("bohca-{}-session", site.source.key()))
        .spawn(move || surface(site, &session, profile, visit, &cancel))?
        .join()
        .map_err(|_| anyhow::anyhow!(t!("windows.native_sign_in_thread_stopped")))?
}

pub(crate) struct Close(pub(crate) Rc<Controller>);
impl Drop for Close {
    fn drop(&mut self) {
        let _ = self.0.close();
    }
}

/// A window that is never shown and never takes the focus, for example from a game.
pub(crate) struct Hidden(pub(crate) HWND);
impl Hidden {
    pub(crate) const WIDTH: i32 = 1000;
    pub(crate) const HEIGHT: i32 = 760;

    pub(crate) fn new() -> Result<Self> {
        // SAFETY: a system class without a parent, menu or data; all texts are static.
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!(""),
                WS_POPUP,
                0,
                0,
                Self::WIDTH,
                Self::HEIGHT,
                None,
                None,
                None,
                None,
            )?
        };
        Ok(Self(window))
    }
}
impl Drop for Hidden {
    fn drop(&mut self) {
        // SAFETY: created by `new` on this same thread and destroyed only here.
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

/// A page that runs a script when asked and keeps the answer.
struct Page {
    view: WebView,
    loaded: Rc<Cell<bool>>,
    running: Rc<Cell<bool>>,
    answer: Rc<RefCell<Option<String>>>,
}

impl Page {
    fn open(&self, address: &str) -> Result<()> {
        self.loaded.set(false);
        self.view.navigate(address)
    }

    fn ask(&self, script: &str) -> Result<()> {
        if !self.loaded.get() || self.running.replace(true) {
            return Ok(());
        }
        let (running, answer) = (self.running.clone(), self.answer.clone());
        self.view.execute_script(script, move |value| {
            running.set(false);
            // Asking while the page changes fails, and means "not yet".
            *answer.borrow_mut() = value
                .ok()
                .filter(|text| text.len() <= LARGEST_ANSWER)
                .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
                .map(|value| {
                    value
                        .as_str()
                        .map_or_else(|| value.to_string(), str::to_owned)
                })
                .filter(|text| !matches!(text.as_str(), "" | "null" | "false"));
        })
    }

    fn answer(&self) -> Option<String> {
        self.answer.borrow_mut().take()
    }
}

fn surface(
    site: &'static Site,
    session: &str,
    profile: PathBuf,
    visit: Visit,
    cancel: &AtomicBool,
) -> Result<String> {
    ensure!(
        profile.is_absolute(),
        t!("windows.absolute_bohca_session_profile")
    );
    ensure!(!cancel.load(Ordering::Relaxed), AccountFailure::Cancelled);
    if visit != Visit::SignIn && !profile.exists() {
        ensure!(visit == Visit::SignOut, AccountFailure::Expired);
        return Ok(String::new());
    }
    std::fs::create_dir_all(&profile)?;
    let _apartment = Apartment::new()?;
    let environment = Environment::create(&profile.to_string_lossy(), cancel)?;
    let closed = Rc::new(Cell::new(false));
    let hidden = Hidden::new()?;
    let mut registrations = Vec::new();

    let quiet = Rc::new(environment.create_controller_in(hidden.0, cancel)?);
    let _close_quiet = Close(quiet.clone());
    quiet.set_bounds(0, 0, Hidden::WIDTH, Hidden::HEIGHT)?;
    quiet.set_visible(false)?;
    quiet.set_allow_external_drop(false)?;
    let page = Page {
        view: quiet.webview()?,
        loaded: Rc::default(),
        running: Rc::default(),
        answer: Rc::default(),
    };
    page.view.secure_settings()?;
    let loaded = page.loaded.clone();
    registrations.push(page.view.on_navigation_starting(move |args| {
        if !site.allows(&args.uri()) {
            let _ = args.set_cancel(true);
        }
    })?);
    registrations.push(page.view.on_navigation_completed(move |args| {
        loaded.set(args.is_success());
    })?);
    registrations.push(page.view.on_new_window_requested(|args| {
        let _ = args.set_handled(true);
    })?);
    registrations.push(page.view.block_downloads()?);
    registrations.push(page.view.on_permission_requested(|args| {
        let _ = args.deny();
    })?);

    if visit == Visit::SignOut {
        let done = Rc::new(RefCell::new(None::<Result<()>>));
        let sink = done.clone();
        page.view
            .clear(move |result| *sink.borrow_mut() = Some(result))?;
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            turn(cancel, &closed, deadline)?;
            if let Some(result) = done.borrow_mut().take() {
                return result.map(|()| String::new());
            }
        }
    }
    if visit == Visit::Quiet {
        return look(site, session, &page, cancel, &closed);
    }

    let closing = closed.clone();
    let shown = Rc::new(RefCell::new(None::<Rc<Controller>>));
    let resizing = shown.clone();
    let window = Window::new(&t!("windows.bohca_sign_in", source = site.source.name()))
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
            if let Some(controller) = resizing.borrow().as_ref() {
                let _ = controller.set_bounds(0, 0, w, h);
            }
        })
        .create()?;
    crate::auth_window::set_icon(&window)?;
    let (width, height) = window.client_size();
    let failure = Rc::new(RefCell::new(None::<anyhow::Error>));
    let controller = Rc::new(environment.create_controller(&window, cancel)?);
    let _close = Close(controller.clone());
    *shown.borrow_mut() = Some(controller.clone());
    controller.set_bounds(0, 0, width, height)?;
    controller.set_allow_external_drop(false)?;
    let browser = controller.webview()?;
    browser.secure_settings()?;
    let blocked = failure.clone();
    registrations.push(browser.on_navigation_starting(move |args| {
        if !site.allows(&args.uri()) {
            let _ = args.set_cancel(true);
            *blocked.borrow_mut() = Some(anyhow::anyhow!(t!(
                "windows.this_external_sign_in_redirect_is"
            )));
        }
    })?);
    let popup = browser.clone();
    registrations.push(browser.on_new_window_requested(move |args| {
        let _ = args.set_handled(true);
        let uri = args.uri();
        // Links to help pages and the like open nothing.
        if site.allows(&uri) {
            let _ = popup.navigate(&uri);
        }
    })?);
    registrations.push(browser.block_downloads()?);
    registrations.push(browser.on_permission_requested(|args| {
        let _ = args.deny();
    })?);
    browser.navigate(site.sign_in)?;

    let deadline = Instant::now() + Duration::from_secs(600);
    let mut next_look = Instant::now() + Duration::from_secs(4);
    let mut asked = true;
    loop {
        turn(cancel, &closed, deadline)?;
        if let Some(error) = failure.borrow_mut().take() {
            return Err(error);
        }
        if let Some(answer) = page.answer() {
            return Ok(answer);
        }
        if Instant::now() >= next_look {
            next_look = Instant::now() + Duration::from_secs(4);
            asked = false;
            page.open(session)?;
        }
        if !asked && page.loaded.get() {
            asked = true;
            page.ask(site.read)?;
        }
    }
}

fn turn(cancel: &AtomicBool, closed: &Cell<bool>, deadline: Instant) -> Result<()> {
    ensure!(
        !cancel.load(Ordering::Relaxed) && !closed.get(),
        AccountFailure::Cancelled
    );
    ensure!(Instant::now() < deadline, AccountFailure::Unavailable);
    ensure!(windows_window::pump(), AccountFailure::Cancelled);
    std::thread::sleep(Duration::from_millis(20));
    Ok(())
}

/// Runs a script twice a second until it has an answer.
fn wait_for(
    page: &Page,
    script: &str,
    patience: Duration,
    cancel: &AtomicBool,
    closed: &Cell<bool>,
) -> Result<Option<String>> {
    let deadline = Instant::now() + Duration::from_secs(45);
    let mut opened = None;
    let mut next = Instant::now();
    loop {
        turn(cancel, closed, deadline)?;
        if let Some(answer) = page.answer() {
            return Ok(Some(answer));
        }
        if !page.loaded.get() {
            continue;
        }
        if opened.get_or_insert_with(Instant::now).elapsed() > patience {
            return Ok(None);
        }
        if Instant::now() >= next {
            next = Instant::now() + Duration::from_millis(500);
            page.ask(script)?;
        }
    }
}

fn look(
    site: &Site,
    session: &str,
    page: &Page,
    cancel: &AtomicBool,
    closed: &Cell<bool>,
) -> Result<String> {
    page.open(session)?;
    let short = Duration::from_secs(3);
    if let Some(answer) = wait_for(page, site.read, short, cancel, closed)? {
        return Ok(answer);
    }
    let (address, script) = site.go_on.ok_or(AccountFailure::Expired)?;
    page.open(address)?;
    let long = Duration::from_secs(12);
    wait_for(page, script, long, cancel, closed)?.ok_or(AccountFailure::Expired)?;
    Ok(wait_for(page, site.read, long, cancel, closed)?.ok_or(AccountFailure::Expired)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    static SITE: Site = Site {
        source: Source::Ea,
        domains: &["ea.com"],
        sign_in: "https://myaccount.ea.com/",
        session: "https://accounts.ea.com/",
        read: "''",
        go_on: None,
    };

    #[test]
    fn only_the_store_and_known_sign_ins_open() {
        for good in [
            "https://www.ea.com/login",
            "https://ea.com/",
            "https://signin.ea.com/p/juno/login?x=1",
            "https://accounts.google.com/o/oauth2/auth",
        ] {
            assert!(SITE.allows(good), "{good}");
        }
        for bad in [
            "http://www.ea.com/",
            "https://evilea.com/",
            "https://ea.com.evil.test/",
            "https://user@ea.com/",
            "https://ea.com:444/",
            "https://google.com/",
            "file:///C:/x",
            "",
        ] {
            assert!(!SITE.allows(bad), "{bad}");
        }
    }

    #[test]
    fn without_an_earlier_sign_in_no_browser_starts() -> Result<()> {
        let folder = std::env::temp_dir().join("bohca-fixture-that-does-not-exist");
        let cancel = Arc::new(AtomicBool::new(false));
        let quiet = run(&SITE, folder.clone(), Visit::Quiet, cancel.clone());
        assert!(matches!(
            quiet
                .err()
                .and_then(|e| e.downcast::<AccountFailure>().ok()),
            Some(AccountFailure::Expired)
        ));
        assert_eq!(run(&SITE, folder.clone(), Visit::SignOut, cancel)?, "");
        assert!(!folder.exists());
        Ok(())
    }
}
