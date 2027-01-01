//! Reads the folders of screenshots and clips. Nothing in them is ever changed.
use anyhow::{Context, Result, ensure};
use bohca_core::{
    captures::{Capture, Origin, Owners},
    t,
};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

const PICTURES: [&str; 6] = ["png", "jpg", "jpeg", "webp", "bmp", "jxr"];
const VIDEOS: [&str; 2] = ["mp4", "mkv"];
/// A folder with more than this is not one of captures.
const MOST: usize = 20_000;

/// A picture as it goes to the screen: blue, green, red and an opaque alpha.
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

fn entries(folder: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
}

fn kind(path: &Path) -> Option<bool> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    if VIDEOS.contains(&extension.as_str()) {
        Some(true)
    } else {
        PICTURES.contains(&extension.as_str()).then_some(false)
    }
}

fn changed_at(path: &Path) -> Option<i64> {
    let info = fs::metadata(path).ok()?;
    // Clips that are still being recorded may be empty.
    if !info.is_file() || info.len() == 0 {
        return None;
    }
    let age = info.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    i64::try_from(age.as_secs()).ok()
}

/// Everything there is, the newest first.
pub fn find(
    steam: &[PathBuf],
    game_bar: Option<&Path>,
    bohca: Option<&Path>,
    owners: &Owners,
) -> Vec<Capture> {
    let mut found = Vec::new();
    // The registry has the same folder twice, not always spelled the same.
    let mut seen = HashSet::new();
    for account in steam
        .iter()
        .filter(|root| seen.insert(root.to_string_lossy().to_lowercase().replace('/', r"\")))
        .flat_map(|root| entries(&root.join("userdata")))
    {
        for app in entries(&account.join("760/remote")) {
            let Some((game, title)) = (app.file_name())
                .and_then(|name| name.to_str())
                .and_then(|name| owners.of_steam(name))
            else {
                continue;
            };
            for path in entries(&app.join("screenshots")) {
                if let (Some(video), Some(taken_at)) = (kind(&path), changed_at(&path)) {
                    found.push(Capture {
                        path,
                        game: game.clone(),
                        title: title.clone(),
                        origin: Origin::Steam,
                        video,
                        taken_at,
                        taken_local: taken_at,
                    });
                }
            }
        }
    }
    for path in game_bar.into_iter().flat_map(entries).take(MOST) {
        let (Some(video), Some(taken_at)) = (kind(&path), changed_at(&path)) else {
            continue;
        };
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        // HDR screenshots come twice, and only the plain one can be shown everywhere.
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("jxr"))
            && path.with_extension("png").is_file()
        {
            continue;
        }
        if let Some((game, title)) = owners.of_file(&name) {
            found.push(Capture {
                path,
                game,
                title,
                origin: Origin::GameBar,
                video,
                taken_at,
                taken_local: taken_at,
            });
        }
    }
    for path in bohca.into_iter().flat_map(entries).take(MOST) {
        let (Some(video), Some(taken_at)) = (kind(&path), changed_at(&path)) else {
            continue;
        };
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        if let Some((game, title)) = owners.of_file(&name) {
            found.push(Capture {
                path,
                game,
                title,
                origin: Origin::Bohca,
                video,
                taken_at,
                taken_local: taken_at,
            });
        }
    }
    found.sort_by(|a, b| (b.taken_at, &b.path).cmp(&(a.taken_at, &a.path)));
    found
}

fn openable(path: &Path) -> Result<()> {
    ensure!(
        kind(path).is_some() && path.is_file(),
        t!("gallery.file_is_gone", path = path.display())
    );
    Ok(())
}

#[cfg(windows)]
mod shell {
    use super::{Context, Path, PathBuf, Pixels, Result, ensure, openable, t};
    use std::ffi::c_void;
    use windows::{
        Win32::{
            Foundation::SIZE,
            Graphics::Gdi::{
                BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC,
                GetDIBits, GetObjectW, HBITMAP, ReleaseDC,
            },
            System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize},
            UI::{
                Shell::{
                    Common::ITEMIDLIST, ExtractIconExW, FOLDERID_AppCaptures, ILCreateFromPathW,
                    ILFree, IShellItemImageFactory, KF_FLAG_DEFAULT, SHCreateItemFromParsingName,
                    SHGetKnownFolderPath, SHOpenFolderAndSelectItems, SIIGBF, SIIGBF_ICONONLY,
                    SIIGBF_THUMBNAILONLY, ShellExecuteW,
                },
                WindowsAndMessaging::SW_SHOWNORMAL,
            },
        },
        core::{HSTRING, w},
    };

    /// The shell only knows paths with backslashes, and Steam writes them the other way.
    fn shell_path(path: &Path) -> HSTRING {
        HSTRING::from(path.to_string_lossy().replace('/', r"\"))
    }

    /// COM on this thread for as long as it lives.
    struct Com;
    impl Com {
        fn start() -> Option<Self> {
            // SAFETY: balanced by the drop below, which only runs when this succeeded.
            unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
                .is_ok()
                .then_some(Self)
        }
    }
    impl Drop for Com {
        fn drop(&mut self) {
            // SAFETY: `start` succeeded on this thread.
            unsafe { CoUninitialize() }
        }
    }

    struct Bitmap(HBITMAP);
    impl Drop for Bitmap {
        fn drop(&mut self) {
            // SAFETY: the handle was given to this process and is used nowhere else.
            let _ = unsafe { DeleteObject(self.0.into()) };
        }
    }

    pub fn game_bar_folder() -> Option<PathBuf> {
        // SAFETY: the text is copied before the memory that Windows gave is freed.
        unsafe {
            let text = SHGetKnownFolderPath(&FOLDERID_AppCaptures, KF_FLAG_DEFAULT, None).ok()?;
            let path = text.to_string().ok().map(PathBuf::from);
            CoTaskMemFree(Some(text.0 as *const c_void));
            path
        }
    }

    /// The picture that Explorer shows for a file, made to fit the given size.
    pub fn thumbnail(path: &Path, width: u32, height: u32) -> Result<Pixels> {
        openable(path)?;
        let mut picture = picture(path, width, height, SIIGBF_THUMBNAILONLY)?;
        for pixel in picture.bgra.as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }
        Ok(picture)
    }

    /// The icon in a program. Those without one all look the same in Explorer, so they have none.
    pub fn program_icon(path: &Path) -> Result<Pixels> {
        ensure!(
            path.is_absolute() && path.is_file(),
            t!("gallery.file_is_gone", path = path.display())
        );
        // SAFETY: with this index, Windows only counts.
        let count = unsafe { ExtractIconExW(&shell_path(path), -1, None, None, 0) };
        ensure!((1..u32::MAX).contains(&count), t!("gallery.no_preview"));
        let mut icon = picture(path, 256, 256, SIIGBF_ICONONLY)?;
        // The colours come multiplied with how much is seen of them.
        for pixel in icon.bgra.as_chunks_mut::<4>().0 {
            let alpha = u32::from(pixel[3]);
            for part in &mut pixel[..3] {
                *part = (u32::from(*part) * 255)
                    .checked_div(alpha)
                    .map_or(0, |full| full.min(255) as u8);
            }
        }
        ensure!(
            icon.bgra
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[3] > 0),
            t!("gallery.no_preview")
        );
        Ok(icon)
    }

    fn picture(path: &Path, width: u32, height: u32, kind: SIIGBF) -> Result<Pixels> {
        let _com = Com::start();
        // SAFETY: every pointer is to a local that outlives its call, and the
        // buffer is as large as the header that is given with it says.
        unsafe {
            let item: IShellItemImageFactory =
                SHCreateItemFromParsingName(&shell_path(path), None)?;
            let size = SIZE {
                cx: i32::try_from(width)?,
                cy: i32::try_from(height)?,
            };
            let bitmap = Bitmap(item.GetImage(size, kind)?);
            let mut info = BITMAP::default();
            let read = GetObjectW(
                bitmap.0.into(),
                size_of::<BITMAP>() as i32,
                Some((&raw mut info).cast()),
            );
            ensure!(
                read != 0
                    && (1..=8_192).contains(&info.bmWidth)
                    && (1..=8_192).contains(&info.bmHeight),
                t!("gallery.no_preview")
            );
            let mut header = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: info.bmWidth,
                    // Negative: the first row is the top one.
                    biHeight: -info.bmHeight,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let (width, height) = (info.bmWidth as u32, info.bmHeight as u32);
            let mut bgra = vec![0_u8; width as usize * height as usize * 4];
            let screen = GetDC(None);
            let rows = GetDIBits(
                screen,
                bitmap.0,
                0,
                height,
                Some(bgra.as_mut_ptr().cast()),
                &raw mut header,
                DIB_RGB_COLORS,
            );
            ReleaseDC(None, screen);
            ensure!(rows as u32 == height, t!("gallery.no_preview"));
            Ok(Pixels {
                width,
                height,
                bgra,
            })
        }
    }

    /// Opens a folder in the Explorer.
    pub(crate) fn show_folder(folder: &Path) -> Result<()> {
        // SAFETY: the texts live until the call returns.
        let result = unsafe {
            ShellExecuteW(
                None,
                w!("explore"),
                &shell_path(folder),
                None,
                None,
                SW_SHOWNORMAL,
            )
        };
        ensure!(
            result.0 as isize > 32,
            t!("gallery.could_not_open", path = folder.display())
        );
        Ok(())
    }

    /// With the program that Windows has for such files.
    pub fn open(path: &Path) -> Result<()> {
        openable(path)?;
        // SAFETY: the texts live until the call returns.
        let result = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                &shell_path(path),
                None,
                None,
                SW_SHOWNORMAL,
            )
        };
        ensure!(
            result.0 as isize > 32,
            t!("gallery.could_not_open", path = path.display())
        );
        Ok(())
    }

    pub fn show_in_folder(path: &Path) -> Result<()> {
        openable(path)?;
        let _com = Com::start();
        // SAFETY: the list is freed after its only use.
        unsafe {
            let list: *mut ITEMIDLIST = ILCreateFromPathW(&shell_path(path));
            ensure!(
                !list.is_null(),
                t!("gallery.could_not_open", path = path.display())
            );
            let shown = SHOpenFolderAndSelectItems(list, None, 0);
            ILFree(Some(list));
            shown.with_context(|| t!("gallery.could_not_open", path = path.display()))
        }
    }
}

#[cfg(windows)]
pub(crate) use shell::show_folder;
#[cfg(windows)]
pub use shell::{game_bar_folder, open, program_icon, show_in_folder, thumbnail};

#[cfg(test)]
mod tests {
    use super::*;
    use bohca_core::Game;

    #[test]
    fn both_folders_are_read() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let steam = dir.path().join("steam");
        let shots = steam.join("userdata/1/760/remote/620/screenshots");
        fs::create_dir_all(shots.join("thumbnails"))?;
        fs::write(shots.join("20260105201105_1.jpg"), "x")?;
        fs::write(shots.join("thumbnails/20260105201105_1.jpg"), "x")?;
        fs::write(shots.join("notes.txt"), "x")?;
        let bar = dir.path().join("bar");
        fs::create_dir_all(&bar)?;
        fs::write(bar.join("Portal 2 2026-01-05 20-11-05.mp4"), "x")?;
        fs::write(bar.join("Portal 2 2026-01-05 20-12-05.jxr"), "x")?;
        fs::write(bar.join("Portal 2 2026-01-05 20-12-05.png"), "x")?;
        fs::write(bar.join("Portal 2 2026-01-05 20-13-05.mp4"), "")?;

        let bohca = dir.path().join("bohca");
        fs::create_dir_all(&bohca)?;
        fs::write(bohca.join("Portal 2 2026-12-29 23-05-09.png"), "x")?;
        fs::write(bohca.join("Portal 2 2026-12-29 23-06-09.mp4"), "x")?;
        // One that is still being written.
        fs::write(bohca.join("Portal 2 2026-12-29 23-07-09.mp4.part"), "x")?;

        // Windows does not mind how the letters of a folder are written.
        let same = PathBuf::from(steam.to_string_lossy().to_uppercase().replace('\\', "/"));
        let owners = Owners::new(
            &[Game {
                id: "one".into(),
                title: "Portal 2".into(),
                records: vec![serde_json::from_value(serde_json::json!({
                    "id": "copy", "source": "steam", "source_id": "620", "title": "Portal 2",
                    "installed": true, "owned": true, "subscription": false,
                }))?],
                ..Game::default()
            }],
            &[],
        );
        let found = find(&[steam, same], Some(&bar), Some(&bohca), &owners);
        assert_eq!(found.len(), 5);
        assert!(found.iter().all(|c| c.game.as_deref() == Some("one")));
        assert_eq!(found.iter().filter(|c| c.video).count(), 2);
        assert_eq!(
            found.iter().filter(|c| c.origin == Origin::Steam).count(),
            1
        );
        assert_eq!(
            found.iter().filter(|c| c.origin == Origin::Bohca).count(),
            2
        );
        Ok(())
    }

    #[test]
    #[ignore = "asks Windows for a small picture; CAPTURE names a screenshot or clip"]
    fn windows_draws_small_pictures() -> Result<()> {
        let path = std::env::var("CAPTURE")?;
        let pixels = thumbnail(Path::new(&path), 480, 270)?;
        assert!((1..=480).contains(&pixels.width) && (1..=480).contains(&pixels.height));
        let size = pixels.width as usize * pixels.height as usize * 4;
        assert_eq!(pixels.bgra.len(), size);
        assert!(pixels.bgra.iter().step_by(4).any(|blue| *blue > 0));
        Ok(())
    }

    #[test]
    fn only_captures_are_opened() {
        assert!(openable(Path::new("C:/Windows/System32/cmd.exe")).is_err());
        assert!(openable(Path::new("C:/nowhere/clip.mp4")).is_err());
    }
}
