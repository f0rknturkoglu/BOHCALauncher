//! What GOG offers for a game the signed-in person owns, and where its installers lie now.
//!
//! Both are asked in BOHCA's own GOG browser profile, by an invisible page. Its cookies stay
//! there. GOG sends every download on to a temporary address of its file servers; the page is
//! kept from following it, and only that address is handed on.
use crate::{
    gog_webview::{Apartment, Environment, WebView},
    page_session::{Close, Hidden},
};
use anyhow::{Result, bail, ensure};
use bohca_core::{AccountFailure, t};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    sync::{Arc, atomic::AtomicBool, atomic::Ordering},
    time::{Duration, Instant},
};
use url::Url;

pub const GOG: &str = "https://www.gog.com";
const LARGEST_ANSWER: usize = 4 * 1024 * 1024;

/// Only these fields leave the page. In particular the serial numbers do not.
const DETAILS: &str = r#"(()=>{try{const text=document.body.innerText;if(text.length>8388608)return null;const files=d=>(Array.isArray(d)?d:[]).map(([language,systems])=>({language,windows:((systems||{}).windows||[]).map(f=>({page:f.manualUrl,name:f.name,size:f.size,version:f.version}))}));const game=(g,depth)=>({title:g.title,downloads:files(g.downloads),dlcs:depth<3?(g.dlcs||[]).map(d=>game(d,depth+1)):[]});const all=JSON.parse(text);return Array.isArray(all)?{empty:true}:game(all,0)}catch{return null}})()"#;

/// How an open page ended.
#[derive(Debug, PartialEq, Eq)]
enum Came {
    /// Sent on to a file server.
    Sent(String),
    Loaded(u16),
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    Follow,
    /// GOG wants a sign-in.
    SignIn,
    /// To a file.
    Hand,
    Block,
}

fn way(shop: &str, uri: &str) -> Way {
    let Ok(url) = Url::parse(uri) else {
        return Way::Block;
    };
    if uri.len() > 16384 || !url.username().is_empty() || url.password().is_some() {
        return Way::Block;
    }
    let shop_url = Url::parse(shop).ok();
    if shop_url.is_some_and(|shop| shop.origin() == url.origin()) {
        return if url.path().starts_with("/login") {
            Way::SignIn
        } else {
            Way::Follow
        };
    }
    match (url.scheme(), url.host_str()) {
        ("https", Some("login.gog.com" | "auth.gog.com" | "embed.gog.com" | "gog.com")) => {
            Way::SignIn
        }
        ("https", Some(_)) if url.port().is_none() => Way::Hand,
        // The test server is not reachable any other way.
        ("http", Some("127.0.0.1")) if shop.starts_with("http://127.0.0.1:") => Way::Hand,
        _ => Way::Block,
    }
}

/// Pages where GOG hands out files, exactly as it lists them.
fn is_file_page(page: &str) -> bool {
    (page.starts_with("/downlink/") || page.starts_with("/downloads/"))
        && page.len() <= 512
        && !page.contains("..")
        && page
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/_-.".contains(&b))
}

struct Page {
    view: WebView,
    came: Rc<RefCell<Option<Came>>>,
    sign_in: Rc<Cell<bool>>,
    /// The page that is being opened. A stopped one still reports its end, some time later.
    current: Rc<Cell<u64>>,
}

impl Page {
    fn open(&self, address: &str, cancel: &AtomicBool) -> Result<Came> {
        self.came.borrow_mut().take();
        self.current.set(0);
        self.view.navigate(address)?;
        let deadline = Instant::now() + Duration::from_secs(45);
        loop {
            wait(cancel, deadline)?;
            ensure!(!self.sign_in.get(), AccountFailure::Expired);
            if let Some(came) = self.came.borrow_mut().take() {
                return Ok(came);
            }
        }
    }

    fn read(&self, script: &str, cancel: &AtomicBool) -> Result<String> {
        let answer = Rc::new(RefCell::new(None));
        let sink = answer.clone();
        self.view
            .execute_script(script, move |value| *sink.borrow_mut() = Some(value))?;
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            wait(cancel, deadline)?;
            if let Some(value) = answer.borrow_mut().take() {
                let text = value?;
                ensure!(text.len() <= LARGEST_ANSWER, AccountFailure::InvalidData);
                return Ok(text);
            }
        }
    }
}

fn wait(cancel: &AtomicBool, deadline: Instant) -> Result<()> {
    ensure!(!cancel.load(Ordering::Relaxed), AccountFailure::Cancelled);
    ensure!(Instant::now() < deadline, AccountFailure::Unavailable);
    ensure!(windows_window::pump(), AccountFailure::Cancelled);
    std::thread::sleep(Duration::from_millis(15));
    Ok(())
}

fn on_page<T: Send + 'static>(
    shop: String,
    profile: PathBuf,
    cancel: Arc<AtomicBool>,
    work: impl FnOnce(&Page, &AtomicBool) -> Result<T> + Send + 'static,
) -> Result<T> {
    std::thread::Builder::new()
        .name("bohca-gog-files".into())
        .spawn(move || {
            ensure!(
                profile.is_absolute(),
                t!("windows.absolute_bohca_session_profile")
            );
            // Nobody signed in here yet.
            ensure!(profile.exists() || shop != GOG, AccountFailure::Expired);
            let _apartment = Apartment::new()?;
            let environment = Environment::create(&profile.to_string_lossy(), &cancel)?;
            let hidden = Hidden::new()?;
            let controller = Rc::new(environment.create_controller_in(hidden.0, &cancel)?);
            let _close = Close(controller.clone());
            controller.set_bounds(0, 0, Hidden::WIDTH, Hidden::HEIGHT)?;
            controller.set_visible(false)?;
            controller.set_allow_external_drop(false)?;
            let page = Page {
                view: controller.webview()?,
                came: Rc::default(),
                sign_in: Rc::default(),
                current: Rc::default(),
            };
            page.view.secure_settings()?;
            let (came, sign_in) = (page.came.clone(), page.sign_in.clone());
            let current = page.current.clone();
            let starting = page.view.on_navigation_starting(move |args| {
                current.set(args.id());
                let uri = args.uri();
                let way = way(&shop, &uri);
                if way != Way::Follow {
                    let _ = args.set_cancel(true);
                }
                match way {
                    Way::Follow => {}
                    Way::SignIn => sign_in.set(true),
                    Way::Hand => *came.borrow_mut() = Some(Came::Sent(uri)),
                    Way::Block => *came.borrow_mut() = Some(Came::Failed),
                }
            })?;
            let (came, current) = (page.came.clone(), page.current.clone());
            let completed = page.view.on_navigation_completed(move |args| {
                if args.id() != current.get() {
                    return;
                }
                // A page that was sent on is done already.
                came.borrow_mut().get_or_insert(match args.status() {
                    0 => Came::Failed,
                    status => Came::Loaded(status),
                });
            })?;
            let popups = page.view.on_new_window_requested(|args| {
                let _ = args.set_handled(true);
            })?;
            let downloads = page.view.block_downloads()?;
            let permissions = page.view.on_permission_requested(|args| {
                let _ = args.deny();
            })?;
            let result = work(&page, &cancel);
            drop((starting, completed, popups, downloads, permissions));
            result
        })?
        .join()
        .map_err(|_| anyhow::anyhow!(t!("windows.gog_authentication_thread_stopped")))?
}

fn refused(status: u16) -> anyhow::Error {
    match status {
        401 | 403 => AccountFailure::Expired.into(),
        404 | 410 => anyhow::anyhow!(t!("files.not_available")),
        429 | 500.. => AccountFailure::Unavailable.into(),
        _ => anyhow::anyhow!(t!("files.unexpected_answer")),
    }
}

/// The installers of a game and its owned add-ons, as JSON. `shop` is `GOG`, except in tests.
pub fn details(shop: &str, profile: PathBuf, id: &str, cancel: Arc<AtomicBool>) -> Result<String> {
    ensure!(
        (1..=20).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit()),
        t!("files.not_available")
    );
    let address = format!("{shop}/account/gameDetails/{id}.json");
    on_page(shop.to_owned(), profile, cancel, move |page, cancel| {
        match page.open(&address, cancel)? {
            // GOG's front page takes the place of the answer when nobody is signed in.
            Came::Loaded(200) if page.view.source() == address => page.read(DETAILS, cancel),
            Came::Loaded(200) => Err(AccountFailure::Expired.into()),
            Came::Loaded(status) => Err(refused(status)),
            Came::Sent(_) => bail!(t!("files.unexpected_answer")),
            Came::Failed => Err(AccountFailure::Unavailable.into()),
        }
    })
}

/// The temporary addresses of files, in the same order. They are good for a few hours.
pub fn addresses(
    shop: &str,
    profile: PathBuf,
    pages: Vec<String>,
    cancel: Arc<AtomicBool>,
) -> Result<Vec<String>> {
    ensure!(
        pages.iter().all(|page| is_file_page(page)),
        t!("files.unexpected_answer")
    );
    let origin = shop.to_owned();
    on_page(shop.to_owned(), profile, cancel, move |page, cancel| {
        let mut all = Vec::with_capacity(pages.len());
        for path in &pages {
            all.push(match page.open(&format!("{origin}{path}"), cancel)? {
                Came::Sent(address) => address,
                Came::Loaded(200) => return Err(AccountFailure::Expired.into()),
                Came::Loaded(status) => return Err(refused(status)),
                Came::Failed => return Err(AccountFailure::Unavailable.into()),
            });
        }
        Ok(all)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_file_server_gets_the_address_handed_on() {
        for (uri, expected) in [
            (
                "https://www.gog.com/downlink/game/en1installer0",
                Way::Follow,
            ),
            ("https://www.gog.com/login", Way::SignIn),
            ("https://login.gog.com/auth?client_id=1", Way::SignIn),
            ("https://cdn.example.net/token=a/setup_game.exe", Way::Hand),
            ("http://cdn.example.net/setup_game.exe", Way::Block),
            ("http://127.0.0.1:9/setup_game.exe", Way::Block),
            ("https://a:b@cdn.example.net/setup_game.exe", Way::Block),
            ("https://cdn.example.net:444/setup_game.exe", Way::Block),
            ("file:///C:/setup.exe", Way::Block),
        ] {
            assert_eq!(way(GOG, uri), expected, "{uri}");
        }
    }

    #[test]
    fn file_pages_are_taken_as_listed_only() {
        assert!(is_file_page("/downlink/beneath_a_steel_sky/en1installer0"));
        assert!(is_file_page("/downloads/game/en1installer1"));
        for bad in [
            "https://evil.example/x",
            "/account",
            "/downlink/../account",
            "/downlink/a?b=c",
            "//evil.example/downlink/",
        ] {
            assert!(!is_file_page(bad), "{bad}");
        }
    }
}
