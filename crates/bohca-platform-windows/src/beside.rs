//! Opens other programs together with a game, and asks them to close after it.
use crate::{
    close_game::close_windows,
    process_monitor::{process_ids, process_path},
};
use anyhow::{Context, Result, ensure};
use bohca_core::t;
use std::{
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

/// A program that was opened for a game.
#[derive(Debug)]
pub struct Beside {
    program: PathBuf,
    /// Not there when Windows had to ask for more rights.
    child: Option<Child>,
}

/// Opens the program, unless it runs already. May block.
pub fn open(program: &Path, arguments: &str) -> Result<Option<Beside>> {
    ensure!(
        program.is_file(),
        t!("windows.executable_is_missing", path = program.display())
    );
    if !running(program).is_empty() {
        return Ok(None);
    }
    let mut command = Command::new(program);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    if !arguments.trim().is_empty() {
        use std::os::windows::process::CommandExt;
        command.raw_arg(arguments.trim());
    }
    if let Some(folder) = program.parent() {
        command.current_dir(folder);
    }
    let child = match command.spawn() {
        #[cfg(windows)]
        Err(error) if error.raw_os_error() == Some(crate::NEEDS_MORE_RIGHTS) => {
            crate::start_and_ask(program, arguments.trim(), program.parent())?;
            None
        }
        started => Some(started.context(t!("windows.windows_could_not_start_the_executable"))?),
    };
    Ok(Some(Beside {
        program: program.to_owned(),
        child,
    }))
}

impl Beside {
    /// Does what a click on the X of its windows would. Nothing is ended by force: it may be
    /// writing a recording.
    pub fn ask_to_close(mut self) {
        let own = (self.child.as_mut())
            .and_then(|child| matches!(child.try_wait(), Ok(None)).then(|| child.id()));
        // Some only start another program and go.
        let programs = own.map_or_else(|| running(&self.program), |pid| vec![pid]);
        if !close_windows(&programs) {
            tracing::info!("A program that was opened with the game has no window to close");
        }
    }
}

/// Many programs that update themselves, such as Discord, are started by an `Update.exe` beside
/// them. It has to be told what to start: their name and that.
pub fn started_by_its_updater(program: &Path) -> Option<(String, String)> {
    if !is_updater(program) {
        return None;
    }
    let folder = program.parent()?;
    let name = folder.file_name()?.to_string_lossy().into_owned();
    let file = format!("{name}.exe");
    let there = (std::fs::read_dir(folder).ok()?.flatten())
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("app-"))
        .any(|entry| entry.path().join(&file).is_file());
    there.then(|| (name, format!("--processStart \"{file}\"")))
}

fn is_updater(program: &Path) -> bool {
    (program.file_name()).is_some_and(|name| name.eq_ignore_ascii_case("Update.exe"))
}

fn running(program: &Path) -> Vec<u32> {
    let wanted = program.to_string_lossy().to_lowercase();
    // The folder of an updater holds nothing but its program.
    let folder = (is_updater(program).then(|| program.parent()).flatten())
        .map(|folder| format!("{}\\", folder.to_string_lossy().to_lowercase()));
    (process_ids().into_iter())
        .filter(|&pid| pid > 4)
        .filter(|&pid| {
            process_path(pid).is_some_and(|path| {
                let path = path.to_lowercase();
                path == wanted || folder.as_ref().is_some_and(|f| path.starts_with(f))
            })
        })
        .collect()
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_opened_once_and_never_ended_by_force() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let program = folder.path().join("recorder.exe");
        assert!(open(&program, "").is_err());
        let windows = std::env::var("SystemRoot")?;
        std::fs::copy(format!(r"{windows}\System32\ping.exe"), &program)?;
        let opened = open(&program, " -n 60 127.0.0.1")?.context("It was not opened")?;
        assert!(
            open(&program, "-n 60 127.0.0.1")?.is_none(),
            "it runs already"
        );
        let pids = running(&program);
        assert_eq!(pids.len(), 1);
        opened.ask_to_close();
        assert_eq!(running(&program), pids);
        // Only the test ends it.
        let all = crate::close_game::Programs {
            folders: vec![folder.path().to_owned()],
            child: None,
        };
        crate::close_game::end_programs(&all);
        Ok(())
    }

    #[test]
    fn an_updater_is_told_what_to_start() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let place = folder.path().join("Chatter");
        std::fs::create_dir_all(place.join("app-1.0.2"))?;
        let updater = place.join("Update.exe");
        std::fs::write(&updater, "")?;
        assert_eq!(started_by_its_updater(&updater), None);
        std::fs::write(place.join("app-1.0.2").join("Chatter.exe"), "")?;
        assert_eq!(
            started_by_its_updater(&updater),
            Some(("Chatter".into(), "--processStart \"Chatter.exe\"".into()))
        );
        assert_eq!(started_by_its_updater(&place.join("Other.exe")), None);
        Ok(())
    }
}
