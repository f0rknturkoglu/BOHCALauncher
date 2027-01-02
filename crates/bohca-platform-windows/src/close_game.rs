//! Closes a game that runs: first the way its own window would be closed, and only when the
//! person says so by ending its programs.
use crate::process_monitor::{game_folders, processes_in};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

/// How long a game may take to save and go after it was asked.
const PATIENCE: Duration = Duration::from_secs(8);

/// The programs of one game.
#[derive(Clone, Debug, Default)]
pub struct Programs {
    pub folders: Vec<PathBuf>,
    /// The program that BOHCA started itself. Console games have nothing else to go by.
    pub child: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    Gone,
    /// It was asked, or has no window to ask, and still runs.
    StillOpen,
}

impl Programs {
    fn running(&self) -> Vec<u32> {
        let mut found = processes_in(&game_folders(&self.folders));
        if let Some(child) = self.child
            && crate::process_monitor::process_path(child).is_some()
            && !found.contains(&child)
        {
            found.push(child);
        }
        found
    }

    fn wait(&self, patience: Duration) -> Closed {
        let until = Instant::now() + patience;
        loop {
            if self.running().is_empty() {
                return Closed::Gone;
            }
            if Instant::now() >= until {
                return Closed::StillOpen;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
}

/// Does what a click on the window's X would, and waits a moment for it. May block.
pub fn ask_to_close(programs: &Programs) -> Closed {
    let running = programs.running();
    if running.is_empty() {
        return Closed::Gone;
    }
    let asked = system::close_windows(&running);
    // Without a window there is nobody to wait for.
    programs.wait(if asked { PATIENCE } else { Duration::ZERO })
}

/// Ends the programs at once. What the game has not saved is lost. May block.
pub fn end_programs(programs: &Programs) -> Closed {
    for pid in programs.running() {
        system::end(pid);
    }
    programs.wait(Duration::from_secs(3))
}

/// Does what a click on the X of each window would. Returns whether there was one to ask.
pub(crate) fn close_windows(programs: &[u32]) -> bool {
    system::close_windows(programs)
}

#[cfg(windows)]
mod system {
    use windows::{
        Win32::{
            Foundation::{CloseHandle, HWND, LPARAM, WPARAM},
            System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess},
            UI::WindowsAndMessaging::{
                EnumWindows, GW_OWNER, GetWindow, GetWindowThreadProcessId, IsWindowVisible,
                PostMessageW, WM_CLOSE,
            },
        },
        core::BOOL,
    };

    struct Search<'a> {
        pids: &'a [u32],
        found: Vec<HWND>,
    }

    /// Returns whether any window could be asked.
    pub(super) fn close_windows(pids: &[u32]) -> bool {
        let mut search = Search {
            pids,
            found: Vec::new(),
        };
        // SAFETY: the callback runs only during this call, and `search` outlives it.
        unsafe {
            let _ = EnumWindows(Some(look), LPARAM(std::ptr::from_mut(&mut search) as isize));
        }
        let mut asked = false;
        for window in search.found {
            // SAFETY: only posts a message; a window that is gone or forbidden is an error.
            asked |= unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok();
        }
        asked
    }

    unsafe extern "system" fn look(window: HWND, search: LPARAM) -> BOOL {
        // SAFETY: `search` is the pointer that `close_windows` passed and is alive.
        let search = unsafe { &mut *(search.0 as *mut Search) };
        let mut pid = 0;
        // SAFETY: queries that accept any window; `pid` is writable.
        unsafe {
            GetWindowThreadProcessId(window, Some(&mut pid));
            let main = GetWindow(window, GW_OWNER).map_or(true, |owner| owner.is_invalid());
            if search.pids.contains(&pid) && main && IsWindowVisible(window).as_bool() {
                search.found.push(window);
            }
        }
        true.into()
    }

    pub(super) fn end(pid: u32) {
        // SAFETY: the handle only allows ending the program and is closed right after.
        unsafe {
            match OpenProcess(PROCESS_TERMINATE, false, pid) {
                Ok(process) => {
                    if let Err(error) = TerminateProcess(process, 1) {
                        tracing::warn!(%error, "A program of the game could not be ended");
                    }
                    let _ = CloseHandle(process);
                }
                Err(error) => tracing::warn!(%error, "Windows protects a program of the game"),
            }
        }
    }
}

#[cfg(not(windows))]
mod system {
    pub(super) fn close_windows(_: &[u32]) -> bool {
        false
    }
    pub(super) fn end(_: u32) {}
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use anyhow::Result;

    /// A program without a window, in a folder of its own.
    fn sleeper(folder: &std::path::Path) -> Result<std::process::Child> {
        let program = folder.join("game.exe");
        let windows = std::env::var("SystemRoot")?;
        std::fs::copy(format!(r"{windows}\System32\ping.exe"), &program)?;
        Ok(std::process::Command::new(program)
            .args(["-n", "60", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()?)
    }

    #[test]
    fn a_game_is_ended_only_when_that_was_asked_for() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let other = tempfile::tempdir()?;
        let (mut game, mut stranger) = (sleeper(folder.path())?, sleeper(other.path())?);
        let programs = Programs {
            folders: vec![folder.path().to_owned()],
            child: None,
        };
        assert_eq!(ask_to_close(&programs), Closed::StillOpen);
        assert!(game.try_wait()?.is_none());
        assert_eq!(end_programs(&programs), Closed::Gone);
        game.wait()?;
        assert!(stranger.try_wait()?.is_none(), "other programs stay");
        let by_itself = Programs {
            folders: vec![],
            child: Some(stranger.id()),
        };
        assert_eq!(end_programs(&by_itself), Closed::Gone);
        stranger.wait()?;
        assert_eq!(ask_to_close(&programs), Closed::Gone);
        Ok(())
    }
}
