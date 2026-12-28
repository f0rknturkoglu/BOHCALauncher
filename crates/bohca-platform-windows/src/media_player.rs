//! Isolated in-app WebView2 theater player for game trailers.
use crate::gog_webview::{Apartment, Controller, Environment};
use anyhow::{Result, ensure};
use bohca_core::t;
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    sync::{Arc, atomic::AtomicBool},
    time::Duration,
};
use url::Url;
use windows_window::Window;

pub(crate) fn allowed_video_host(host: &str) -> bool {
    let lower = host.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "video.fastly.steamstatic.com"
            | "video.akamai.steamstatic.com"
            | "cdn.akamai.steamstatic.com"
            | "cdn.cloudflare.steamstatic.com"
            | "store.akamai.steamstatic.com"
            | "shared.fastly.steamstatic.com"
            | "shared.akamai.steamstatic.com"
            | "video.cloudflare.steamstatic.com"
    ) || lower.ends_with(".steamstatic.com")
        || lower.ends_with(".steamcontent.com")
        || lower.ends_with(".gog-statics.com")
}

pub fn validate_video_url(raw: &str) -> Result<String> {
    let url = Url::parse(raw.trim())?;
    ensure!(
        url.scheme() == "https"
            && url.username().is_empty()
            && url.password().is_none()
            && url.port().is_none_or(|p| p == 443),
        t!("windows.trailer_video_must_use_an_ordinary")
    );
    ensure!(
        url.host_str().is_some_and(allowed_video_host),
        t!("windows.unsupported_trailer_video_host")
    );
    Ok(url.into())
}

fn validate_poster_url(raw: &str) -> Option<String> {
    let url = Url::parse(raw.trim()).ok()?;
    let host = url.host_str()?;
    let valid_host = allowed_video_host(host) || host == "i.ytimg.com";
    (url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none_or(|p| p == 443)
        && valid_host)
        .then(|| url.into())
}

fn validate_youtube_id(raw: &str) -> Result<String> {
    let id = raw.trim();
    ensure!(
        id.len() == 11
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
        t!("windows.invalid_youtube_video_id")
    );
    Ok(id.to_owned())
}

fn escape_attr(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn open_trailer_player(
    profile_dir: PathBuf,
    title: String,
    video_url: Option<String>,
    youtube_id: Option<String>,
    poster_url: Option<String>,
) -> Result<()> {
    let validated_video = video_url.as_deref().map(validate_video_url).transpose()?;
    let validated_yt = youtube_id.as_deref().map(validate_youtube_id).transpose()?;
    ensure!(
        validated_video.is_some() || validated_yt.is_some(),
        t!("windows.no_supported_trailer_source_available")
    );
    let validated_poster = poster_url.as_deref().and_then(validate_poster_url);

    let html = if let Some(src) = validated_video {
        let poster_attr = validated_poster
            .map(|p| format!(r#" poster="{}""#, escape_attr(&p)))
            .unwrap_or_default();
        format!(
            r#"<!doctype html><html><head><meta charset="utf-8"><style>
html,body{{margin:0;padding:0;width:100%;height:100%;background:#0b0e14;overflow:hidden;display:flex;align-items:center;justify-content:center}}
video{{width:100%;height:100%;max-width:100%;max-height:100%;background:#000;object-fit:contain;outline:none}}
</style></head><body><video controls autoplay playsinline{poster_attr}><source src="{}"></video></body></html>"#,
            escape_attr(&src)
        )
    } else if let Some(yt) = validated_yt {
        let embed_src = format!(
            "https://www.youtube-nocookie.com/embed/{}?autoplay=1&rel=0",
            escape_attr(&yt)
        );
        format!(
            r#"<!doctype html><html><head><meta charset="utf-8"><style>
html,body{{margin:0;padding:0;width:100%;height:100%;background:#0b0e14;overflow:hidden}}
iframe{{width:100%;height:100%;border:0}}
</style></head><body><iframe src="{embed_src}" allow="autoplay; encrypted-media; fullscreen" allowfullscreen></iframe></body></html>"#
        )
    } else {
        unreachable!()
    };

    let clean_title: String = title.chars().filter(|c| !c.is_control()).take(80).collect();
    std::thread::Builder::new()
        .name("bohca-trailer".into())
        .spawn(move || {
            let _ = run_player_window(profile_dir, clean_title, html);
        })?;
    Ok(())
}

fn run_player_window(profile_dir: PathBuf, title: String, html: String) -> Result<()> {
    ensure!(
        profile_dir.is_absolute(),
        t!("windows.trailer_webview_profile_path_must_be")
    );
    std::fs::create_dir_all(&profile_dir)?;
    let _apartment = Apartment::new()?;
    let cancel = Arc::new(AtomicBool::new(false));
    let environment = Environment::create(&profile_dir.to_string_lossy(), &cancel)?;
    let closed = Rc::new(Cell::new(false));
    let close = closed.clone();
    let resize = Rc::new(RefCell::new(None::<Rc<Controller>>));
    let on_resize = resize.clone();
    let win_title = if title.is_empty() {
        "BOHCA Media".to_owned()
    } else {
        format!("BOHCA Media — {title}")
    };
    let window = Window::new(&win_title)
        .size(1120, 660)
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
    let _ = crate::auth_window::set_icon(&window);
    let controller = Rc::new(environment.create_controller(&window, &cancel)?);
    *resize.borrow_mut() = Some(controller.clone());
    let (width, height) = window.client_size();
    controller.set_bounds(0, 0, width, height)?;
    let view = controller.webview()?;
    let _ = view.secure_settings();
    let _ = controller.set_allow_external_drop(false);
    let _regs = [
        view.block_downloads()?,
        view.on_permission_requested(|args| {
            let _ = args.deny();
        })?,
        view.on_new_window_requested(|args| {
            let _ = args.set_handled(true);
        })?,
    ];
    view.navigate_to_string(&html)?;
    while !closed.get() && windows_window::pump() {
        std::thread::sleep(Duration::from_millis(15));
    }
    let _ = controller.close();
    Ok(())
}
