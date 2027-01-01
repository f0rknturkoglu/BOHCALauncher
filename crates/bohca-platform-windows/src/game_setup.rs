//! Runs the installer and uninstaller that a store made for a game, and links folders.
use anyhow::{Context, Result, bail, ensure};
use bohca_core::t;
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

/// What an installer was made with. Each kind has options of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Maker {
    /// All installers of GOG are.
    Inno,
    Nsis,
}

/// Looks into a program for the marks that these leave near its start. `None`: it is not an
/// installer, as far as can be told.
pub fn maker(program: &Path) -> Result<Option<Maker>> {
    use std::io::Read;
    let mut start = Vec::new();
    std::fs::File::open(program)?
        .take(4 * 1024 * 1024)
        .read_to_end(&mut start)?;
    let has = |mark: &str| {
        let wide: Vec<u8> = mark.encode_utf16().flat_map(u16::to_le_bytes).collect();
        [mark.as_bytes(), &wide]
            .iter()
            .any(|mark| start.windows(mark.len()).any(|part| part == *mark))
    };
    Ok(if has("Inno Setup") {
        Some(Maker::Inno)
    } else if has("Nullsoft") {
        Some(Maker::Nsis)
    } else {
        None
    })
}

fn options(folder: &Path, maker: Maker, quiet: bool) -> Result<String> {
    let folder = folder.to_string_lossy();
    let folder = folder.trim_end_matches(['\\', '/']);
    ensure!(!folder.contains('"'), t!("setup.start"));
    if maker == Maker::Nsis {
        // The folder has to come last and without quotes, even with spaces in it.
        let quiet = if quiet { "/S " } else { "" };
        return Ok(format!("{quiet}/D={folder}"));
    }
    let place = format!("/DIR=\"{folder}\"");
    Ok(if quiet {
        format!("/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /NOGUI /SP- {place}")
    } else {
        format!("/NORESTART {place}")
    })
}

/// What the exit code of the installer means.
fn outcome(code: u32) -> Result<()> {
    match code {
        // 8: done, but Windows should be restarted some time.
        0 | 8 | 3010 => Ok(()),
        2 | 5 => bail!(t!("setup.cancelled")),
        code => bail!(t!("setup.failed", code = code)),
    }
}

/// Waits until the installer has finished. Windows asks the person for permission when the
/// installer needs it. `leave` stops the waiting, not the installer.
pub fn install(
    setup: &Path,
    folder: &Path,
    maker: Maker,
    quiet: bool,
    leave: &AtomicBool,
) -> Result<()> {
    outcome(run(setup, &options(folder, maker, quiet)?, leave)?)
}

/// Whether a store's installer left its uninstaller in the folder of a game, and which kind.
pub fn uninstaller(folder: &Path) -> Option<(PathBuf, Maker)> {
    let all = bohca_core::downloads::uninstallers(folder)?;
    let kind = |program: &Path| {
        let name = program.file_stem()?.to_str()?.to_lowercase();
        // `unins000.exe`; its data has the same name.
        let number = name.strip_prefix("unins")?;
        if !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) {
            return Some(Maker::Inno);
        }
        maker(program).ok().flatten()
    };
    // An add-on goes before the game that it belongs to.
    (all.into_iter().rev()).find_map(|program| kind(&program).map(|kind| (program, kind)))
}

/// Runs all of them without windows, except for the permission that Windows may ask for. They
/// keep what the game made by itself.
pub fn uninstall(folder: &Path, leave: &AtomicBool) -> Result<()> {
    let mut next = Some(uninstaller(folder).context(t!("setup.no_uninstaller"))?);
    // Each one has deleted itself before the next is looked for.
    while let Some((program, maker)) = next {
        uninstall_one(folder, &program, maker, leave)?;
        next = uninstaller(folder);
    }
    Ok(())
}

fn uninstall_one(folder: &Path, program: &Path, maker: Maker, leave: &AtomicBool) -> Result<()> {
    let place = folder.to_string_lossy();
    let options = match maker {
        Maker::Inno => "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART".to_owned(),
        // Told its folder like this, it does not hand over to a copy of itself. It has to come
        // last and without quotes.
        Maker::Nsis => format!("/S _?={}", place.trim_end_matches(['\\', '/'])),
    };
    outcome(run(program, &options, leave)?)?;
    if maker == Maker::Nsis {
        // It cannot delete itself this way.
        if program.exists() {
            std::fs::remove_file(program).context(t!("setup.not_uninstalled"))?;
        }
        return Ok(());
    }
    // It hands over to a copy of itself, and is the last to be deleted.
    let since = std::time::Instant::now();
    while program.exists() {
        ensure!(!leave.load(Ordering::Relaxed), t!("setup.cancelled"));
        ensure!(since.elapsed().as_secs() < 180, t!("setup.not_uninstalled"));
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    Ok(())
}

/// Where a link to a folder leads. `None`: it is a folder itself, or nothing.
pub fn link_target(folder: &Path) -> Option<PathBuf> {
    let there = std::fs::read_link(folder).ok()?;
    let text = there.to_str()?;
    let bare = [r"\\?\", r"\??\"].iter().find_map(|p| text.strip_prefix(p));
    Some(bare.map_or_else(|| there.clone(), PathBuf::from))
}

/// Makes a folder that leads to another one, on any drive of this computer. Unlike with other
/// links, Windows does not ask for permission.
#[cfg(windows)]
pub fn make_link(link: &Path, target: &Path) -> Result<()> {
    use std::os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle};
    use windows::Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT},
        System::{IO::DeviceIoControl, Ioctl::FSCTL_SET_REPARSE_POINT},
    };
    const MOUNT_POINT: u32 = 0xA000_0003;
    ensure!(target.is_absolute(), t!("setup.link"));
    // Windows takes the name as it is, and there only a backslash parts folders.
    let [slash, backslash] = br"/\".map(u16::from);
    let shown: Vec<u16> = (target.as_os_str().encode_wide())
        .map(|unit| if unit == slash { backslash } else { unit })
        .collect();
    let real: Vec<u16> = r"\??\"
        .encode_utf16()
        .chain(shown.iter().copied())
        .collect();
    let (real_size, shown_size) = (real.len() * 2, shown.len() * 2);
    // Two names, each with a zero at its end, after four numbers that tell where they are.
    let size = u16::try_from(8 + real_size + 2 + shown_size + 2).context(t!("setup.link"))?;
    let mut data: Vec<u8> = Vec::new();
    data.extend(MOUNT_POINT.to_le_bytes());
    data.extend(size.to_le_bytes());
    data.extend([0; 2]);
    for number in [0, real_size, real_size + 2, shown_size] {
        data.extend((number as u16).to_le_bytes());
    }
    for name in [real, shown] {
        data.extend(name.into_iter().chain([0]).flat_map(u16::to_le_bytes));
    }
    std::fs::create_dir(link).context(t!("setup.link"))?;
    let set = || -> Result<()> {
        let folder = std::fs::OpenOptions::new()
            .write(true)
            .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0)
            .open(link)?;
        // SAFETY: the folder is open and the data lives until the call returns.
        unsafe {
            DeviceIoControl(
                HANDLE(folder.as_raw_handle()),
                FSCTL_SET_REPARSE_POINT,
                Some(data.as_ptr().cast()),
                data.len() as u32,
                None,
                0,
                None,
                None,
            )?;
        }
        Ok(())
    };
    let result = set();
    if result.is_err() {
        let _ = std::fs::remove_dir(link);
    }
    result.context(t!("setup.link"))
}
#[cfg(not(windows))]
pub fn make_link(_: &Path, _: &Path) -> Result<()> {
    bail!(t!("setup.link"))
}

/// Starts a program with its options, waits, and returns its exit code.
#[cfg(windows)]
pub(crate) fn run(setup: &Path, options: &str, leave: &AtomicBool) -> Result<u32> {
    use windows::{
        Win32::{
            Foundation::{CloseHandle, ERROR_CANCELLED, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
            System::Threading::{GetExitCodeProcess, WaitForSingleObject},
            UI::{
                Shell::{
                    SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
                },
                WindowsAndMessaging::SW_SHOWNORMAL,
            },
        },
        core::{HSTRING, PCWSTR},
    };
    struct Process(HANDLE);
    impl Drop for Process {
        fn drop(&mut self) {
            // SAFETY: the handle came with the process and is closed once.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
    ensure!(setup.is_absolute() && setup.is_file(), t!("setup.start"));
    let file = HSTRING::from(setup);
    let place = HSTRING::from(setup.parent().unwrap_or(setup));
    let options = HSTRING::from(options);
    let mut start = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(options.as_ptr()),
        lpDirectory: PCWSTR(place.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: all texts live until the call returns, and the size is set.
    if let Err(error) = unsafe { ShellExecuteExW(&mut start) } {
        ensure!(
            error.code() != ERROR_CANCELLED.to_hresult(),
            t!("setup.declined")
        );
        return Err(error).context(t!("setup.start"));
    }
    ensure!(!start.hProcess.is_invalid(), t!("setup.start"));
    let process = Process(start.hProcess);
    loop {
        // SAFETY: the handle is open for as long as `process` lives.
        match unsafe { WaitForSingleObject(process.0, 300) } {
            WAIT_OBJECT_0 => break,
            WAIT_TIMEOUT if !leave.load(Ordering::Relaxed) => {}
            WAIT_TIMEOUT => bail!(t!("setup.cancelled")),
            _ => return Err(windows::core::Error::from_thread()).context(t!("setup.start")),
        }
    }
    let mut code = 0;
    // SAFETY: the same open handle and a live, writable number.
    unsafe { GetExitCodeProcess(process.0, &mut code)? };
    Ok(code)
}
#[cfg(not(windows))]
fn run(_: &Path, _: &str, _: &AtomicBool) -> Result<u32> {
    bail!(t!("setup.start"))
}

/// Bytes that can still be written to the drive of a folder, which need not exist yet.
#[cfg(windows)]
pub fn free_space(folder: &Path) -> Result<u64> {
    use windows::{Win32::Storage::FileSystem::GetDiskFreeSpaceExW, core::HSTRING};
    let there = folder
        .ancestors()
        .find(|place| place.is_dir())
        .context(t!("setup.free_space"))?;
    let mut free = 0;
    // SAFETY: the path lives until the call returns and the number is writable.
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(there), Some(&mut free), None, None) }
        .context(t!("setup.free_space"))?;
    Ok(free)
}
#[cfg(not(windows))]
pub fn free_space(_: &Path) -> Result<u64> {
    bail!(t!("setup.free_space"))
}

/// Where games go until the person chooses a place: beside those of GOG's own program.
pub fn usual_library() -> std::path::PathBuf {
    let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    format!("{drive}\\GOG Games").into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_installer_is_told_the_folder() -> Result<()> {
        let quiet = options(Path::new(r"D:\My Games\Örnek - 2"), Maker::Inno, true)?;
        assert!(quiet.ends_with(r#"/DIR="D:\My Games\Örnek - 2""#));
        assert!(quiet.starts_with("/VERYSILENT "));
        // A backslash before the quote would swallow it.
        assert!(options(Path::new("D:\\"), Maker::Inno, false)?.ends_with("/DIR=\"D:\""));
        assert!(options(Path::new("D:\\a\" /X"), Maker::Inno, true).is_err());
        Ok(())
    }

    #[test]
    fn nsis_wants_the_folder_last_and_bare() -> Result<()> {
        let quiet = options(Path::new(r"D:\My Games\Örnek"), Maker::Nsis, true)?;
        assert_eq!(quiet, r"/S /D=D:\My Games\Örnek");
        Ok(())
    }

    #[test]
    fn installers_are_told_from_games() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let file = folder.path().join("a.exe");
        let wide: Vec<u8> = "Inno Setup"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        for (inside, kind) in [
            (wide.as_slice(), Some(Maker::Inno)),
            (b"MZ..Nullsoft Install System v3", Some(Maker::Nsis)),
            (b"MZ just a game", None),
        ] {
            std::fs::write(&file, inside)?;
            assert_eq!(maker(&file)?, kind);
        }
        Ok(())
    }

    #[test]
    fn a_cancelled_installation_is_no_success() {
        assert!(outcome(0).is_ok() && outcome(8).is_ok());
        assert!(
            [1, 2, 3, 5, 7]
                .into_iter()
                .all(|code| outcome(code).is_err())
        );
    }

    #[test]
    fn the_newest_uninstaller_is_found_by_its_kind() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let put = |name: &str, inside: &str| std::fs::write(folder.path().join(name), inside);
        put("game.exe", "MZ")?;
        put("uninstructed.exe", "MZ a game that is called like this")?;
        assert!(uninstaller(folder.path()).is_none());
        put("Uninstall.exe", "MZ Nullsoft Install System")?;
        let found = uninstaller(folder.path()).map(|(_, maker)| maker);
        assert_eq!(found, Some(Maker::Nsis));
        std::fs::remove_file(folder.path().join("Uninstall.exe"))?;
        put("unins000.exe", "MZ")?;
        put("unins001.exe", "MZ")?;
        let (program, maker) = uninstaller(folder.path()).context("found")?;
        assert!(program.ends_with("unins001.exe") && maker == Maker::Inno);
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn a_link_leads_to_a_folder_and_goes_alone() -> Result<()> {
        let place = tempfile::tempdir()?;
        let (link, target) = (place.path().join("Bağ"), place.path().join("Oyun 1"));
        std::fs::create_dir(&target)?;
        std::fs::write(target.join("a.txt"), "x")?;
        make_link(&link, &target)?;
        assert_eq!(link_target(&link), Some(target.clone()));
        assert_eq!(link_target(&target), None);
        assert_eq!(std::fs::read(link.join("a.txt"))?, b"x");
        assert!(make_link(&link, &target).is_err());
        std::fs::remove_dir(&link)?;
        assert!(target.join("a.txt").exists());
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn free_space_is_known_before_the_folder_exists() -> Result<()> {
        let folder = tempfile::tempdir()?;
        assert!(free_space(&folder.path().join("not/yet/there"))? > 0);
        Ok(())
    }
}
