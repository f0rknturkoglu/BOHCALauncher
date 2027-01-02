//! Measures how long a game really runs, whatever started it.
//!
//! Store launches return no process handle, and many games begin with a short-lived
//! starter (launcher, anti-cheat, bootstrapper). So a session follows every process that
//! runs from the game's folders and ends only once none has been seen for a while.
use crate::activity::InputWatch;
use anyhow::Result;
use std::{
    path::{Component, Path, PathBuf},
    process::Child,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::Duration,
};

const POLL: Duration = Duration::from_secs(1);
/// How long a game may take to appear after a store launch; stores often update first.
const START_WAIT: Duration = Duration::from_secs(180);
/// Longest pause between a starter closing and the game itself opening.
const HANDOVER: Duration = Duration::from_secs(20);
/// A larger step between two looks means the PC slept, which is not play.
const MAX_STEP: Duration = Duration::from_secs(5);
/// This long without any input means the player left. Long enough for a cutscene.
const IDLE_AFTER: Duration = Duration::from_secs(600);

/// Seconds counted so far, readable while the game is still running.
#[derive(Debug, Default)]
pub struct PlayProgress {
    played: AtomicU64,
    idle: AtomicU64,
    closed: AtomicBool,
    paused: AtomicBool,
    absent: AtomicU64,
}

impl PlayProgress {
    /// Continues a session that already counted this much.
    pub fn resumed(played: i64, idle: i64) -> Self {
        Self {
            played: AtomicU64::new(played.max(0) as u64),
            idle: AtomicU64::new(idle.max(0) as u64),
            ..Self::default()
        }
    }
    /// The person closed the game, so nothing of it is going to follow.
    pub fn close(&self) {
        self.closed.store(true, Ordering::Relaxed);
    }
    /// The person does not want the time counted for now.
    pub fn pause(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }
    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }
    /// For how many seconds no program of the game has been running, after there was one.
    pub fn absent(&self) -> i64 {
        self.absent.load(Ordering::Relaxed) as i64
    }
    pub fn played(&self) -> i64 {
        self.played.load(Ordering::Relaxed) as i64
    }
    /// The part of `played` during which nobody touched the PC.
    pub fn idle(&self) -> i64 {
        self.idle.load(Ordering::Relaxed) as i64
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Step {
    Continue,
    Finished(Duration),
    NeverSeen,
}

/// Adds up the time during which a game was seen running.
#[derive(Debug, Default)]
struct PlayClock {
    played: Duration,
    idle: Duration,
    /// Play since the last input; it only turns into idle time once it is long enough.
    untouched: Duration,
    absent: Duration,
    seen: bool,
    running: bool,
    paused: bool,
}

impl PlayClock {
    fn resume(progress: &PlayProgress) -> Self {
        Self {
            played: Duration::from_secs(progress.played() as u64),
            idle: Duration::from_secs(progress.idle() as u64),
            seen: progress.played() > 0,
            ..Self::default()
        }
    }

    /// `touched`: whether there was any input since the last look.
    fn observe(&mut self, elapsed: Duration, running: bool, touched: bool) -> Step {
        let step = elapsed.min(MAX_STEP);
        if running {
            // The interval counts when it began with the game already running.
            if self.running && !self.paused {
                self.played += step;
                self.untouched += step;
            }
            self.seen = true;
            self.absent = Duration::ZERO;
        } else {
            self.absent += step;
        }
        self.running = running;
        if touched || !running {
            self.idle = self.idle_so_far();
            self.untouched = Duration::ZERO;
        }
        match (self.seen, running) {
            (true, false) if self.absent >= HANDOVER => Step::Finished(self.played),
            (false, false) if self.absent >= START_WAIT => Step::NeverSeen,
            _ => Step::Continue,
        }
    }

    fn idle_so_far(&self) -> Duration {
        if self.untouched >= IDLE_AFTER {
            self.idle + self.untouched
        } else {
            self.idle
        }
    }

    fn report(&self, progress: &PlayProgress) {
        progress
            .played
            .store(self.played.as_secs(), Ordering::Relaxed);
        progress
            .idle
            .store(self.idle_so_far().as_secs(), Ordering::Relaxed);
        let absent = if self.seen {
            self.absent
        } else {
            Duration::ZERO
        };
        progress.absent.store(absent.as_secs(), Ordering::Relaxed);
    }
}

/// Follows a launched game until it closes and returns the seconds it ran, or `None` when
/// no process of the game ever appeared. `progress` is kept up to date meanwhile, and what it
/// already holds is continued.
pub async fn observe_game(
    child: Option<Child>,
    folders: Vec<PathBuf>,
    progress: &PlayProgress,
) -> Result<Option<i64>> {
    let folders = game_folders(&folders);
    if child.is_none() && folders.is_empty() {
        return Ok(None);
    }
    let mut child = child;
    let mut known = Vec::new();
    let mut clock = PlayClock::resume(progress);
    let mut input = InputWatch::default();
    let mut last = std::time::Instant::now();
    loop {
        let child_alive = match child.as_mut().map(Child::try_wait) {
            Some(Ok(None)) => true,
            Some(_) => {
                child = None;
                false
            }
            None => false,
        };
        let running = child_alive || {
            // Checking the processes already found is far cheaper than looking at all of them.
            known.retain(|&pid| runs_from(pid, &folders));
            if known.is_empty() && !folders.is_empty() {
                known = processes_in(&folders);
            }
            !known.is_empty()
        };
        let now = std::time::Instant::now();
        let elapsed = now.duration_since(last);
        clock.paused = progress.is_paused();
        let step = clock.observe(elapsed, running, input.touched_within(elapsed));
        clock.report(progress);
        last = now;
        if !running && clock.seen && progress.closed.load(Ordering::Relaxed) {
            return Ok(Some((clock.played.as_secs() as i64).max(1)));
        }
        match step {
            Step::Finished(played) => return Ok(Some((played.as_secs() as i64).max(1))),
            Step::NeverSeen => return Ok(None),
            // Nothing but the child can be followed, so there is no handover to wait for.
            Step::Continue if child.is_none() && folders.is_empty() => {
                return Ok(Some((clock.played.as_secs() as i64).max(1)));
            }
            Step::Continue => tokio::time::sleep(POLL).await,
        }
    }
}

/// Whether a program of the game that was already running at `seen_at` (Unix seconds) still
/// runs. Then the game was open all along, and the PC has not been restarted since.
pub fn runs_since(folders: &[PathBuf], seen_at: i64) -> bool {
    processes_in(&game_folders(folders))
        .into_iter()
        .filter_map(process_started)
        .any(|started| started <= seen_at)
}

/// What to follow for a manually added program: its folder, or only the program itself when
/// that folder also holds unrelated ones, such as Downloads.
pub fn place_of_executable(executable: &Path) -> PathBuf {
    folder_of_executable(executable).unwrap_or_else(|| executable.to_path_buf())
}

fn folder_of_executable(executable: &Path) -> Option<PathBuf> {
    const SHARED: [&str; 9] = [
        "desktop",
        "downloads",
        "documents",
        "windows",
        "system32",
        "program files",
        "program files (x86)",
        "games",
        "bin",
    ];
    let folder = executable.parent()?;
    let depth = folder
        .components()
        .filter(|c| matches!(c, Component::Normal(_)))
        .count();
    let name = folder.file_name()?.to_string_lossy().to_lowercase();
    (depth >= 2 && !SHARED.contains(&name.as_str())).then(|| folder.to_path_buf())
}

/// Lower-case path prefixes, as Windows reports process paths: folders end in a separator,
/// a single program is its complete path.
pub(crate) fn game_folders(folders: &[PathBuf]) -> Vec<String> {
    let mut prefixes = Vec::new();
    for folder in folders {
        // The recorded folder may be a link; processes report the real location.
        for path in [Some(folder.clone()), folder.canonicalize().ok()]
            .into_iter()
            .flatten()
        {
            let text = path.to_string_lossy().replace('/', "\\").to_lowercase();
            let text = text
                .strip_prefix(r"\\?\")
                .unwrap_or(&text)
                .trim_end_matches('\\');
            // A drive root would match everything that runs from it.
            if text.len() > 3 {
                let prefix = if text.ends_with(".exe") {
                    text.to_owned()
                } else {
                    format!("{text}\\")
                };
                if !prefixes.contains(&prefix) {
                    prefixes.push(prefix);
                }
            }
        }
    }
    prefixes
}

/// Programs in a game's folder that are not the game and may outlive it; `path` is lower case.
pub(crate) fn is_helper(path: &str) -> bool {
    const HELPERS: [&str; 6] = ["crash", "report", "redist", "installer", "unins", "setup"];
    let name = path.rsplit('\\').next().unwrap_or(path);
    !name.ends_with(".exe") || HELPERS.iter().any(|helper| name.contains(helper))
}

fn is_game_process(executable: &str, folders: &[String]) -> bool {
    let path = executable.to_lowercase();
    let path = path.strip_prefix(r"\\?\").unwrap_or(&path);
    folders
        .iter()
        .any(|folder| path.starts_with(folder.as_str()))
        && !is_helper(path)
}

/// Whether a process is a program of the game with these folders.
pub fn is_program_of(pid: u32, folders: &[PathBuf]) -> bool {
    pid > 4 && runs_from(pid, &game_folders(folders))
}

/// The file of a running program, in lower case.
pub fn program_file(pid: u32) -> Option<String> {
    (pid > 4)
        .then(|| process_path(pid))?
        .map(|path| path.to_lowercase())
}

fn runs_from(pid: u32, folders: &[String]) -> bool {
    process_path(pid).is_some_and(|path| is_game_process(&path, folders))
}

pub(crate) fn processes_in(folders: &[String]) -> Vec<u32> {
    process_ids()
        .into_iter()
        .filter(|&pid| pid > 4 && runs_from(pid, folders))
        .collect()
}

#[cfg(windows)]
pub(crate) fn process_ids() -> Vec<u32> {
    use windows::Win32::System::ProcessStatus::EnumProcesses;
    let mut ids = vec![0u32; 1024];
    loop {
        let capacity = std::mem::size_of_val(ids.as_slice()) as u32;
        let mut written = 0u32;
        // SAFETY: the pointer and byte size describe the live, writable `ids` buffer.
        if unsafe { EnumProcesses(ids.as_mut_ptr(), capacity, &mut written) }.is_err() {
            return Vec::new();
        }
        // A completely filled buffer may have been too small.
        if written < capacity || ids.len() >= 65_536 {
            ids.truncate(written as usize / std::mem::size_of::<u32>());
            return ids;
        }
        ids.resize(ids.len() * 2, 0);
    }
}

/// Executable path of a running process; `None` once it has exited.
#[cfg(windows)]
pub(crate) fn process_path(pid: u32) -> Option<String> {
    use windows::Win32::{
        Foundation::CloseHandle,
        System::Threading::{
            GetExitCodeProcess, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
    };
    const STILL_ACTIVE: u32 = 259;
    // SAFETY: requests a handle with query rights only; it is closed below.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut exit_code = 0u32;
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    // SAFETY: `handle` is open, and `length` is the capacity of the live `buffer`.
    let found = unsafe {
        GetExitCodeProcess(handle, &mut exit_code).is_ok()
            && exit_code == STILL_ACTIVE
            && QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                windows::core::PWSTR(buffer.as_mut_ptr()),
                &mut length,
            )
            .is_ok()
    };
    // SAFETY: `handle` came from OpenProcess above and is closed exactly once.
    unsafe {
        let _ = CloseHandle(handle);
    }
    found.then(|| String::from_utf16_lossy(&buffer[..length as usize]))
}

/// When a running process started, in Unix seconds.
#[cfg(windows)]
fn process_started(pid: u32) -> Option<i64> {
    use windows::Win32::{
        Foundation::{CloseHandle, FILETIME},
        System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
    };
    /// Seconds from 1601, where Windows starts counting, to 1970.
    const EPOCH: i64 = 11_644_473_600;
    // SAFETY: requests a handle with query rights only; it is closed below.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut started = FILETIME::default();
    let (mut ended, mut kernel, mut user) = (started, started, started);
    // SAFETY: `handle` is open and all four values are live and writable.
    let known =
        unsafe { GetProcessTimes(handle, &mut started, &mut ended, &mut kernel, &mut user) };
    // SAFETY: `handle` came from OpenProcess above and is closed exactly once.
    unsafe {
        let _ = CloseHandle(handle);
    }
    known.ok()?;
    let ticks = (i64::from(started.dwHighDateTime) << 32) | i64::from(started.dwLowDateTime);
    Some(ticks / 10_000_000 - EPOCH)
}

#[cfg(not(windows))]
fn process_started(_: u32) -> Option<i64> {
    None
}

#[cfg(not(windows))]
pub(crate) fn process_ids() -> Vec<u32> {
    Vec::new()
}

#[cfg(not(windows))]
pub(crate) fn process_path(_: u32) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const TICK: Duration = Duration::from_secs(1);

    fn run(clock: &mut PlayClock, seconds: u64, running: bool) -> Step {
        for _ in 0..seconds {
            let step = clock.observe(TICK, running, true);
            if step != Step::Continue {
                return step;
            }
        }
        Step::Continue
    }

    #[test]
    fn a_starter_that_hands_over_does_not_end_the_session() {
        let mut clock = PlayClock::default();
        assert_eq!(run(&mut clock, 5, false), Step::Continue);
        assert_eq!(run(&mut clock, 11, true), Step::Continue);
        assert_eq!(run(&mut clock, 15, false), Step::Continue);
        assert_eq!(run(&mut clock, 61, true), Step::Continue);
        // 10 s of starter and 60 s of game; the gap between them is not play.
        assert_eq!(
            run(&mut clock, 60, false),
            Step::Finished(Duration::from_secs(70))
        );
    }

    #[test]
    fn a_game_that_never_appears_is_not_a_session() {
        let mut clock = PlayClock::default();
        assert_eq!(run(&mut clock, 179, false), Step::Continue);
        assert_eq!(run(&mut clock, 1, false), Step::NeverSeen);
    }

    #[test]
    fn sleeping_is_not_counted_as_play() {
        let mut clock = PlayClock::default();
        run(&mut clock, 11, true);
        clock.observe(Duration::from_secs(8 * 3600), true, true);
        assert_eq!(clock.played, Duration::from_secs(10) + MAX_STEP);
    }

    #[test]
    fn nothing_is_counted_while_the_person_paused_it() {
        let progress = PlayProgress::default();
        let mut clock = PlayClock::default();
        run(&mut clock, 11, true);
        clock.paused = true;
        for _ in 0..700 {
            assert_eq!(clock.observe(TICK, true, false), Step::Continue);
        }
        clock.paused = false;
        run(&mut clock, 5, true);
        assert_eq!(clock.played, Duration::from_secs(15));
        assert_eq!(clock.idle_so_far(), Duration::ZERO);
        clock.report(&progress);
        assert_eq!(progress.absent(), 0);
        // A paused game that closes is over like any other.
        clock.paused = true;
        run(&mut clock, 4, false);
        clock.report(&progress);
        assert_eq!(progress.absent(), 4);
        assert_eq!(
            run(&mut clock, 60, false),
            Step::Finished(Duration::from_secs(15))
        );
    }

    #[test]
    fn only_a_long_pause_without_input_is_idle() {
        let mut clock = PlayClock::default();
        run(&mut clock, 61, true);
        for _ in 0..599 {
            clock.observe(TICK, true, false);
        }
        assert_eq!(clock.idle_so_far(), Duration::ZERO);
        // The whole pause counts once it is long enough, and it stays part of the playtime.
        clock.observe(TICK, true, false);
        assert_eq!(clock.idle_so_far(), Duration::from_secs(600));
        run(&mut clock, 60, true);
        assert_eq!(clock.idle_so_far(), Duration::from_secs(601));
        assert_eq!(clock.played, Duration::from_secs(720));
    }

    #[test]
    fn a_resumed_session_adds_to_what_it_had() {
        let progress = PlayProgress::resumed(100, 30);
        let mut clock = PlayClock::resume(&progress);
        run(&mut clock, 11, true);
        clock.report(&progress);
        assert_eq!((progress.played(), progress.idle()), (110, 30));
        // Already closed again: the earlier time is kept, not reported as never seen.
        let mut closed = PlayClock::resume(&progress);
        assert_eq!(
            run(&mut closed, 60, false),
            Step::Finished(Duration::from_secs(110))
        );
    }

    #[test]
    fn only_the_games_own_processes_match() {
        let folders = game_folders(&[PathBuf::from("D:/Games/Portal 2/")]);
        assert_eq!(folders, [r"d:\games\portal 2\"]);
        assert!(is_game_process(
            r"D:\Games\Portal 2\bin\portal2.exe",
            &folders
        ));
        assert!(!is_game_process(
            r"D:\Games\Portal 2 Mods\tool.exe",
            &folders
        ));
        assert!(!is_game_process(
            r"D:\Games\Portal 2\UnityCrashHandler64.exe",
            &folders
        ));
        assert!(game_folders(&[PathBuf::from("D:\\")]).is_empty());
    }

    #[test]
    fn shared_folders_are_not_mistaken_for_a_game() {
        let folder = |path: &str| folder_of_executable(Path::new(path));
        assert_eq!(
            folder("D:/Games/Celeste/Celeste.exe"),
            Some(PathBuf::from("D:/Games/Celeste"))
        );
        assert_eq!(folder("C:/Users/me/Downloads/game.exe"), None);
        assert_eq!(folder("D:/game.exe"), None);
        assert_eq!(folder("D:/Games/game.exe"), None);

        let place = place_of_executable(Path::new("D:/Games/game.exe"));
        let only = game_folders(&[place]);
        assert!(is_game_process(r"D:\Games\Game.exe", &only));
        assert!(!is_game_process(r"D:\Games\other.exe", &only));
    }

    /// Runs a copy of a system tool from a temporary "game folder" that hands over to a
    /// second process, the way launchers and anti-cheat starters do.
    #[cfg(windows)]
    #[tokio::test]
    async fn follows_a_real_process_after_its_starter_exits() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let system = PathBuf::from(std::env::var("SystemRoot")?).join("System32");
        let game = dir.path().join("game.exe");
        std::fs::copy(system.join("PING.EXE"), &game)?;
        let spawn = |count: &str| {
            std::process::Command::new(&game)
                .args(["-n", count, "127.0.0.1"])
                .stdout(std::process::Stdio::null())
                .spawn()
        };
        let starter = spawn("2")?;
        let mut real = spawn("5")?;
        let played = observe_game(
            Some(starter),
            vec![dir.path().to_path_buf()],
            &PlayProgress::default(),
        )
        .await?;
        real.wait()?;
        // The game runs about 4 s, the starter only 1 s.
        assert!(
            played.is_some_and(|seconds| (2..=8).contains(&seconds)),
            "{played:?}"
        );
        Ok(())
    }
}
