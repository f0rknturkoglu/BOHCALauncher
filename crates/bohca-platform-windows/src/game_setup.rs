//! Runs the installer that a store made for a game.
use anyhow::{Result, bail, ensure};
use bohca_core::t;
use std::{
    path::Path,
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
#[cfg(windows)]
pub fn install(
    setup: &Path,
    folder: &Path,
    maker: Maker,
    quiet: bool,
    leave: &AtomicBool,
) -> Result<()> {
    use anyhow::Context;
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
    let options = HSTRING::from(options(folder, maker, quiet)?);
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
    outcome(code)
}
#[cfg(not(windows))]
pub fn install(_: &Path, _: &Path, _: Maker, _: bool, _: &AtomicBool) -> Result<()> {
    bail!(t!("setup.start"))
}

/// Bytes that can still be written to the drive of a folder, which need not exist yet.
#[cfg(windows)]
pub fn free_space(folder: &Path) -> Result<u64> {
    use anyhow::Context;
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

    #[cfg(windows)]
    #[test]
    fn free_space_is_known_before_the_folder_exists() -> Result<()> {
        let folder = tempfile::tempdir()?;
        assert!(free_space(&folder.path().join("not/yet/there"))? > 0);
        Ok(())
    }
}
