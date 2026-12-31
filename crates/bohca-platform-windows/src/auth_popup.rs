//! Windows that a sign-in page opens by itself, such as Epic's for Google. The page waits for an
//! answer from the window it opened, so that has to be a real one: it is shown in place of the
//! page until it closes.
use crate::gog_webview::{Controller, Environment, NewWindow, Registration, WaitingWindow};
use anyhow::Result;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::atomic::AtomicBool,
};
use windows_window::Window;

const MOST: usize = 3;
const EMPTY: &str = "about:blank";

struct Popup {
    controller: Controller,
    closed: Rc<Cell<bool>>,
    _registrations: Vec<Registration>,
}

impl Drop for Popup {
    fn drop(&mut self) {
        let _ = self.controller.close();
    }
}

/// Used on one thread only, the one of the sign-in window.
#[derive(Clone)]
pub struct Popups {
    allowed: Rc<dyn Fn(&str) -> bool>,
    refused: Rc<dyn Fn(&str)>,
    waiting: Rc<RefCell<Vec<WaitingWindow>>>,
    open: Rc<RefCell<Vec<Popup>>>,
    size: Rc<Cell<(i32, i32)>>,
}

impl Popups {
    /// `refused` is told the address that `allowed` did not want.
    pub fn new(allowed: impl Fn(&str) -> bool + 'static, refused: impl Fn(&str) + 'static) -> Self {
        Self {
            allowed: Rc::new(allowed),
            refused: Rc::new(refused),
            waiting: Rc::default(),
            open: Rc::default(),
            size: Rc::default(),
        }
    }

    /// The page wants a window. It gets it in [`Self::turn`]: none can be made in here.
    pub fn ask(&self, args: &NewWindow) {
        let _ = args.set_handled(true);
        let uri = args.uri();
        if uri != EMPTY && !(self.allowed)(&uri) {
            (self.refused)(&uri);
            return;
        }
        if self.waiting.borrow().len() + self.open.borrow().len() < MOST
            && let Ok(waiting) = args.wait()
        {
            self.waiting.borrow_mut().push(waiting);
        }
    }

    /// Opens what was asked for and takes away what has closed. Called over and over.
    pub fn turn(
        &self,
        environment: &Environment,
        window: &Window,
        page: &Controller,
        cancel: &AtomicBool,
    ) -> Result<()> {
        let before = self.open.borrow().len();
        // Closing one runs handlers of the others.
        let gone: Vec<_> = (self.open.borrow_mut())
            .extract_if(.., |popup| popup.closed.get())
            .collect();
        drop(gone);
        // Making one lets messages through, which may ask for another.
        while let Some(waiting) = { self.waiting.borrow_mut().pop() } {
            let popup = self.make(&waiting, environment, window, cancel)?;
            self.open.borrow_mut().push(popup);
        }
        let open = self.open.borrow();
        let size = window.client_size();
        if self.size.replace(size) != size {
            for popup in open.iter() {
                popup.controller.set_bounds(0, 0, size.0, size.1)?;
            }
        }
        if before != open.len() {
            // Only the last one is seen.
            page.set_visible(open.is_empty())?;
            for (index, popup) in open.iter().enumerate() {
                popup.controller.set_visible(index + 1 == open.len())?;
            }
        }
        Ok(())
    }

    fn make(
        &self,
        waiting: &WaitingWindow,
        environment: &Environment,
        window: &Window,
        cancel: &AtomicBool,
    ) -> Result<Popup> {
        let controller = environment.create_controller(window, cancel)?;
        let (width, height) = window.client_size();
        controller.set_bounds(0, 0, width, height)?;
        controller.set_allow_external_drop(false)?;
        let view = controller.webview()?;
        view.secure_settings()?;
        let closed = Rc::new(Cell::new(false));
        let (starting, asking, closing) = (self.clone(), self.clone(), closed.clone());
        let registrations = vec![
            view.on_navigation_starting(move |args| {
                let uri = args.uri();
                if uri != EMPTY && !(starting.allowed)(&uri) {
                    let _ = args.set_cancel(true);
                    (starting.refused)(&uri);
                }
            })?,
            view.on_new_window_requested(move |args| asking.ask(args))?,
            view.on_close_requested(move || closing.set(true))?,
            view.block_downloads()?,
            view.on_permission_requested(|args| {
                let _ = args.deny();
            })?,
        ];
        waiting.give(&view)?;
        Ok(Popup {
            controller,
            closed,
            _registrations: registrations,
        })
    }

    /// The popups hold on to this, and this to them.
    pub fn close(&self) {
        self.waiting.borrow_mut().clear();
        let open = std::mem::take(&mut *self.open.borrow_mut());
        drop(open);
    }
}

/// Closes them before the window goes, however that comes about.
pub struct ClosePopups(pub Popups);

impl Drop for ClosePopups {
    fn drop(&mut self) {
        self.0.close();
    }
}

/// The site of an address, for a message or the log. The rest of it may be secret.
pub fn site(uri: &str) -> String {
    (url::Url::parse(uri).ok())
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_else(|| "?".into())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::gog_webview::Apartment;
    use std::time::{Duration, Instant};

    /// Asks Epic and Google for their public sign-in pages, and signs nobody in.
    #[test]
    #[ignore = "opens a window and asks Epic and Google"]
    fn epics_page_reaches_googles_sign_in() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let cancel = AtomicBool::new(false);
        let _apartment = Apartment::new()?;
        let environment = Environment::create(&folder.path().to_string_lossy(), &cancel)?;
        let window = Window::new("BOHCA test").size(700, 700).create()?;
        let page = environment.create_controller(&window, &cancel)?;
        page.set_bounds(0, 0, 700, 700)?;
        let view = page.webview()?;
        view.secure_settings()?;
        let seen = Rc::new(RefCell::new(Vec::new()));
        let (noted, refused) = (seen.clone(), seen.clone());
        let popups = Popups::new(
            move |uri| {
                noted.borrow_mut().push(site(uri));
                crate::epic_auth::allowed_in_popup(uri)
            },
            move |uri| refused.borrow_mut().push(format!("refused {}", site(uri))),
        );
        let asked = popups.clone();
        let _window = view.on_new_window_requested(move |args| asked.ask(args))?;
        let loaded = Rc::new(Cell::new(false));
        let done = loaded.clone();
        let _loaded = view.on_navigation_completed(move |_| done.set(true))?;
        view.navigate("https://www.epicgames.com/id/login")?;
        let state = "eyJ0cmFja2luZ1V1aWQiOiIwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMCIsInJldHVyblRvIjoiaHR0cHM6Ly93d3cuZXBpY2dhbWVzLmNvbS9pZC9sb2dpbj8iLCJhdXRoQ29kZSI6bnVsbCwiaXNQb3B1cCI6dHJ1ZX0%253D";
        let deadline = Instant::now() + Duration::from_secs(40);
        let mut opened = false;
        while Instant::now() < deadline && !seen.borrow().iter().any(|s| s.contains("google")) {
            windows_window::pump();
            if loaded.get() && !opened {
                opened = true;
                view.execute_script(
                    &format!("window.open('https://www.epicgames.com/id/login/google/forward?extLoginState={state}&lang=en-US&externalNonce=abcdefgh','sandbox','width=400,height=600');0"),
                    |_| {},
                )?;
            }
            popups.turn(&environment, &window, &page, &cancel)?;
            std::thread::sleep(Duration::from_millis(20));
        }
        let had = popups.open.borrow().len();
        popups.close();
        page.close()?;
        assert_eq!(had, 1);
        let seen = seen.borrow();
        assert!(seen.iter().any(|s| s == "accounts.google.com"), "{seen:?}");
        assert!(!seen.iter().any(|s| s.starts_with("refused")), "{seen:?}");
        Ok(())
    }
}
