//! Small STA-only safe boundary around WebView2's statically linked loader.
//! All COM objects are created, pumped and released on one dedicated thread.
use anyhow::{Result, ensure};
use bohca_core::AccountFailure;
use std::{
    cell::RefCell,
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{
        Foundation::{HWND, RECT},
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
    },
    core::{BOOL, HSTRING, Interface, PWSTR},
};

pub struct Apartment;
impl Apartment {
    pub fn new() -> Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        }
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}
fn wait<T>(slot: &RefCell<Option<windows::core::Result<T>>>, cancel: &AtomicBool) -> Result<T> {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        ensure!(!cancel.load(Ordering::Relaxed), AccountFailure::Cancelled);
        ensure!(Instant::now() < deadline, AccountFailure::Unavailable);
        if let Some(result) = slot.borrow_mut().take() {
            return Ok(result?);
        }
        ensure!(windows_window::pump(), AccountFailure::Cancelled);
        std::thread::sleep(Duration::from_millis(10));
    }
}
pub struct Environment(ICoreWebView2Environment);
impl Environment {
    pub fn create(profile: &str, cancel: &AtomicBool) -> Result<Self> {
        let options = CoreWebView2EnvironmentOptions::default();
        // SAFETY: freshly owned options are accessed only on this STA.
        unsafe {
            options.set_allow_single_sign_on_using_os_primary_account(false);
            options.set_are_browser_extensions_enabled(false);
        }
        let options: ICoreWebView2EnvironmentOptions = options.into();
        let slot = Rc::new(RefCell::new(None));
        let sink = slot.clone();
        let callback = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
            move |status, value| {
                *sink.borrow_mut() =
                    Some(status.and_then(|()| value.ok_or_else(windows::core::Error::empty)));
                Ok(())
            },
        ));
        unsafe {
            CreateCoreWebView2EnvironmentWithOptions(
                None,
                &HSTRING::from(profile),
                &options,
                &callback,
            )?;
        }
        Ok(Self(wait(&slot, cancel)?))
    }
    pub fn create_controller(
        &self,
        window: &windows_window::Window,
        cancel: &AtomicBool,
    ) -> Result<Controller> {
        self.create_controller_in(HWND(window.hwnd()), cancel)
    }

    /// `window` is a live window of this thread that outlives the controller.
    pub fn create_controller_in(&self, window: HWND, cancel: &AtomicBool) -> Result<Controller> {
        let slot = Rc::new(RefCell::new(None));
        let sink = slot.clone();
        let callback =
            CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |status, value| {
                *sink.borrow_mut() =
                    Some(status.and_then(|()| value.ok_or_else(windows::core::Error::empty)));
                Ok(())
            }));
        // SAFETY: the window outlives its controller and is a live HWND.
        unsafe {
            self.0.CreateCoreWebView2Controller(window, &callback)?;
        }
        Ok(Controller(wait(&slot, cancel)?))
    }
}
pub struct Controller(ICoreWebView2Controller);
impl Controller {
    pub fn set_visible(&self, visible: bool) -> Result<()> {
        unsafe {
            self.0.SetIsVisible(visible)?;
        }
        Ok(())
    }
    pub fn close(&self) -> Result<()> {
        unsafe {
            self.0.Close()?;
        }
        Ok(())
    }
    pub fn set_bounds(&self, x: i32, y: i32, w: i32, h: i32) -> Result<()> {
        unsafe {
            self.0.SetBounds(RECT {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            })?;
        }
        Ok(())
    }
    pub fn set_allow_external_drop(&self, allowed: bool) -> Result<()> {
        unsafe {
            self.0
                .cast::<ICoreWebView2Controller4>()?
                .SetAllowExternalDrop(allowed)?;
        }
        Ok(())
    }
    pub fn webview(&self) -> Result<WebView> {
        unsafe {
            self.0.SetIsVisible(true)?;
            Ok(WebView(self.0.CoreWebView2()?))
        }
    }
}
#[derive(Clone)]
pub struct WebView(ICoreWebView2);
pub struct Registration(Option<Box<dyn FnOnce()>>);
impl Drop for Registration {
    fn drop(&mut self) {
        if let Some(remove) = self.0.take() {
            remove();
        }
    }
}
fn text(read: impl FnOnce(&mut PWSTR) -> windows::core::Result<()>) -> String {
    let mut raw = PWSTR::null();
    let result = read(&mut raw);
    let owned = CoTaskMemPWSTR::from(raw);
    if result.is_ok() {
        owned.to_string()
    } else {
        String::new()
    }
}
impl WebView {
    pub fn navigate(&self, url: &str) -> Result<()> {
        unsafe {
            self.0.Navigate(&HSTRING::from(url))?;
        }
        Ok(())
    }
    pub fn navigate_to_string(&self, html: &str) -> Result<()> {
        unsafe {
            self.0.NavigateToString(&HSTRING::from(html))?;
        }
        Ok(())
    }
    pub fn source(&self) -> String {
        text(|p| unsafe { self.0.Source(p) })
    }
    pub fn secure_settings(&self) -> Result<()> {
        unsafe {
            let s = self.0.Settings()?;
            s.SetAreDevToolsEnabled(false)?;
            s.SetAreHostObjectsAllowed(false)?;
            s.SetIsWebMessageEnabled(false)?;
            s.SetAreDefaultContextMenusEnabled(false)?;
            let s4 = s.cast::<ICoreWebView2Settings4>()?;
            s4.SetIsPasswordAutosaveEnabled(false)?;
            s4.SetIsGeneralAutofillEnabled(false)?;
        }
        Ok(())
    }
    pub fn execute_script(
        &self,
        script: &str,
        handler: impl FnOnce(Result<String>) + 'static,
    ) -> Result<()> {
        let callback = ExecuteScriptCompletedHandler::create(Box::new(move |status, value| {
            handler(status.map(|()| value).map_err(Into::into));
            Ok(())
        }));
        unsafe {
            self.0.ExecuteScript(&HSTRING::from(script), &callback)?;
        }
        Ok(())
    }
    pub fn clear(&self, handler: impl FnOnce(Result<()>) + 'static) -> Result<()> {
        let callback = ClearBrowsingDataCompletedHandler::create(Box::new(move |status| {
            handler(status.map_err(Into::into));
            Ok(())
        }));
        unsafe {
            self.0
                .cast::<ICoreWebView2_13>()?
                .Profile()?
                .cast::<ICoreWebView2Profile2>()?
                .ClearBrowsingDataAll(&callback)?;
        }
        Ok(())
    }
}
macro_rules! event {
    ($method:ident,$handler:ident,$arg:ident,$iface:ident,$add:ident,$remove:ident) => {
        pub struct $arg($iface);
        impl WebView {
            pub fn $method(&self, mut f: impl FnMut(&$arg) + 'static) -> Result<Registration> {
                let callback = $handler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        f(&$arg(args));
                    }
                    Ok(())
                }));
                let mut token = 0i64;
                unsafe {
                    self.0.$add(&callback, &mut token)?;
                }
                let web = self.0.clone();
                Ok(Registration(Some(Box::new(move || {
                    let _ = unsafe { web.$remove(token) };
                }))))
            }
        }
    };
}
event!(
    on_navigation_starting,
    NavigationStartingEventHandler,
    Starting,
    ICoreWebView2NavigationStartingEventArgs,
    add_NavigationStarting,
    remove_NavigationStarting
);
event!(
    on_navigation_completed,
    NavigationCompletedEventHandler,
    Completed,
    ICoreWebView2NavigationCompletedEventArgs,
    add_NavigationCompleted,
    remove_NavigationCompleted
);
event!(
    on_new_window_requested,
    NewWindowRequestedEventHandler,
    NewWindow,
    ICoreWebView2NewWindowRequestedEventArgs,
    add_NewWindowRequested,
    remove_NewWindowRequested
);
event!(
    on_permission_requested,
    PermissionRequestedEventHandler,
    Permission,
    ICoreWebView2PermissionRequestedEventArgs,
    add_PermissionRequested,
    remove_PermissionRequested
);
impl Starting {
    /// Stays the same while a page is sent on to other addresses.
    pub fn id(&self) -> u64 {
        let mut id = 0;
        let _ = unsafe { self.0.NavigationId(&mut id) };
        id
    }
    pub fn uri(&self) -> String {
        text(|p| unsafe { self.0.Uri(p) })
    }
    pub fn set_cancel(&self, value: bool) -> Result<()> {
        unsafe {
            self.0.SetCancel(value)?;
        }
        Ok(())
    }
}
impl Completed {
    pub fn id(&self) -> u64 {
        let mut id = 0;
        let _ = unsafe { self.0.NavigationId(&mut id) };
        id
    }
    pub fn status(&self) -> u16 {
        let mut status = 0i32;
        if let Ok(args) = self.0.cast::<ICoreWebView2NavigationCompletedEventArgs2>() {
            let _ = unsafe { args.HttpStatusCode(&mut status) };
        }
        u16::try_from(status).unwrap_or(0)
    }
    pub fn is_success(&self) -> bool {
        let mut value = BOOL(0);
        unsafe { self.0.IsSuccess(&mut value).is_ok() && value.as_bool() }
    }
}
impl NewWindow {
    pub fn uri(&self) -> String {
        text(|p| unsafe { self.0.Uri(p) })
    }
    pub fn set_handled(&self, value: bool) -> Result<()> {
        unsafe {
            self.0.SetHandled(value)?;
        }
        Ok(())
    }
}
/// A window that a page asked for. The page goes on once this is given one, or dropped.
pub struct WaitingWindow {
    args: ICoreWebView2NewWindowRequestedEventArgs,
    page: ICoreWebView2Deferral,
}
impl NewWindow {
    pub fn wait(&self) -> Result<WaitingWindow> {
        // SAFETY: the arguments stay valid until the deferral is completed.
        let page = unsafe { self.0.GetDeferral()? };
        Ok(WaitingWindow {
            args: self.0.clone(),
            page,
        })
    }
}
impl WaitingWindow {
    /// `view` belongs to the same environment and has not been anywhere yet.
    pub fn give(&self, view: &WebView) -> Result<()> {
        unsafe {
            self.args.SetNewWindow(&view.0)?;
        }
        Ok(())
    }
}
impl Drop for WaitingWindow {
    fn drop(&mut self) {
        let _ = unsafe { self.page.Complete() };
    }
}
impl WebView {
    /// The page closes itself.
    pub fn on_close_requested(&self, mut f: impl FnMut() + 'static) -> Result<Registration> {
        let callback = WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
            f();
            Ok(())
        }));
        let mut token = 0i64;
        unsafe {
            self.0.add_WindowCloseRequested(&callback, &mut token)?;
        }
        let web = self.0.clone();
        Ok(Registration(Some(Box::new(move || {
            let _ = unsafe { web.remove_WindowCloseRequested(token) };
        }))))
    }
}
impl Permission {
    pub fn deny(&self) -> Result<()> {
        unsafe {
            self.0.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
        }
        Ok(())
    }
}
impl WebView {
    pub fn block_downloads(&self) -> Result<Registration> {
        let web = self.0.cast::<ICoreWebView2_4>()?;
        let callback = DownloadStartingEventHandler::create(Box::new(|_, args| {
            if let Some(args) = args {
                unsafe {
                    args.SetCancel(true)?;
                }
            }
            Ok(())
        }));
        let mut token = 0i64;
        unsafe {
            web.add_DownloadStarting(&callback, &mut token)?;
        }
        Ok(Registration(Some(Box::new(move || {
            let _ = unsafe { web.remove_DownloadStarting(token) };
        }))))
    }
}
