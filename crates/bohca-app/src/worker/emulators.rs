//! Installs and updates emulators for the person, one at a time. It only does what was asked
//! for: nothing is replaced by itself.
use super::{Arc, Duration, Instant, JoinSet, Ordering, PathBuf, Result, Task};
use anyhow::ensure;
use bohca_connectors::{emulator_files::Home, game_files::Pace};
use bohca_core::{
    emulation::{Emulator, Installed, Platform, Version, missing_cores},
    t,
};
use bohca_metadata::{
    emulators::Makers,
    fetch::{Lost, Watch},
};
use std::{collections::BTreeMap, path::Path, sync::atomic::AtomicU8};

/// How often BOHCA asks by itself whether there is a newer version, while the page is open.
const BETWEEN_LOOKS: Duration = Duration::from_secs(12 * 60 * 60);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// Installs it, or brings the newest version. RetroArch gets the cores for these consoles.
    Install(Vec<Platform>),
    /// Only brings the cores that are missing.
    Cores(Vec<Platform>),
    GoBack,
    Remove,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Asking,
    Fetching,
    Checking,
    Unpacking,
    /// Files are being replaced: this cannot be stopped halfway.
    Placing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Work {
    pub emulator: Emulator,
    pub phase: Phase,
    pub done: u64,
    pub size: u64,
}

/// An emulator that BOHCA installed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Own {
    pub program: PathBuf,
    pub version: Version,
    pub before: Option<Version>,
    pub newer: Option<Version>,
    /// Whether Windows still needs Microsoft's runtime for it.
    pub needs_runtime: bool,
}

/// What the page shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub own: BTreeMap<Emulator, Own>,
    pub work: Option<Work>,
    pub trouble: BTreeMap<Emulator, String>,
    /// Whether the makers are being asked for newer versions.
    pub looking: bool,
}

/// How work on an emulator ended.
pub enum Ended {
    Installed(Version),
    CoresAdded,
    WentBack(Version),
    Removed {
        /// Whether saves or settings are still there.
        left: bool,
    },
    Stopped,
}

#[derive(Default)]
struct Shared {
    phase: AtomicU8,
    pace: Pace,
}

impl Shared {
    fn phase(&self, phase: Phase) {
        self.pace.done.store(0, Ordering::Relaxed);
        self.pace.size.store(0, Ordering::Relaxed);
        self.phase.store(phase as u8, Ordering::Relaxed);
    }
    fn now(&self) -> Phase {
        match self.phase.load(Ordering::Relaxed) {
            0 => Phase::Asking,
            1 => Phase::Fetching,
            2 => Phase::Checking,
            3 => Phase::Unpacking,
            _ => Phase::Placing,
        }
    }
    fn is_stopped(&self) -> bool {
        self.pace.cancel.load(Ordering::Relaxed)
    }
}

impl Watch for Shared {
    fn stop(&self) -> bool {
        self.is_stopped()
    }
    fn at(&self, bytes: u64) {
        self.pace.done.store(bytes, Ordering::Relaxed);
    }
    fn checking(&self, now: bool) {
        let phase = if now {
            Phase::Checking
        } else {
            Phase::Fetching
        };
        self.phase.store(phase as u8, Ordering::Relaxed);
    }
}

pub(super) struct Emulators {
    folder: PathBuf,
    state: State,
    /// Nothing for the emulator while interrupted work is put in order.
    running: Option<(Option<Emulator>, Arc<Shared>)>,
    newest: BTreeMap<Emulator, Version>,
    looked: Option<Instant>,
    /// Test windows on copies of real libraries ask nobody by themselves.
    held: bool,
}

impl Drop for Emulators {
    fn drop(&mut self) {
        self.stop();
    }
}

fn wait_for<T>(work: impl Future<Output = Result<T>>) -> Result<T> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(work)
}

fn own(folder: &Path) -> BTreeMap<Emulator, Own> {
    (Emulator::ALL.into_iter())
        .filter_map(|emulator| {
            let own = Home::of(folder, emulator).own()?;
            let own = Own {
                program: own.program,
                version: own.version,
                before: own.before,
                newer: None,
                needs_runtime: !super::platform::emulators::has_runtime(emulator),
            };
            Some((emulator, own))
        })
        .collect()
}

impl Emulators {
    pub(super) fn new(root: &Path, tasks: &mut JoinSet<Task>) -> Self {
        let folder = root.join("emulators");
        let homes = Emulator::ALL.map(|emulator| Home::of(&folder, emulator));
        let unfinished: Vec<_> = (homes.into_iter()).filter(Home::is_unfinished).collect();
        let tidying = !unfinished.is_empty();
        if tidying {
            tasks.spawn_blocking(move || {
                // One that fails does not keep the others from being done.
                let done = unfinished.iter().map(Home::recover);
                Task::EmulatorsTidied(done.fold(Ok(()), Result::and))
            });
        }
        let is_test = cfg!(debug_assertions) && std::env::var_os("BOHCA_TEST_EMULATORS").is_some();
        Self {
            state: State::default(),
            running: tidying.then(Default::default),
            newest: BTreeMap::new(),
            looked: None,
            held: !is_test && std::env::args().any(|arg| arg.starts_with("--smoke")),
            folder,
        }
    }

    /// Looks for all emulators on this PC. Those from BOHCA come before others that are found,
    /// but after those that the person named.
    pub(super) fn find(&self, named: Vec<PathBuf>, tasks: &mut JoinSet<Task>) {
        let folder = self.folder.clone();
        tasks.spawn_blocking(move || {
            let own = own(&folder);
            let mut first = named;
            first.extend(own.values().map(|own| own.program.clone()));
            Task::Emulators(super::platform::emulators::emulators(&first), own)
        });
    }

    /// Returns whether these are the first ones that are known.
    pub(super) fn found(&mut self, own: BTreeMap<Emulator, Own>) -> bool {
        let first = self.state.own.is_empty() && !own.is_empty();
        self.state.own = own;
        self.compare();
        first
    }

    /// Keeps the list of programs that games are started with in step: those that BOHCA
    /// installed are in it unless the person chose another. Returns whether it changed.
    pub(super) fn name_in(&self, programs: &mut Vec<PathBuf>) -> bool {
        let before = programs.clone();
        let own = |path: &PathBuf| self.state.own.values().any(|own| own.program == *path);
        programs.retain(|path| !path.starts_with(&self.folder) || own(path));
        for (emulator, own) in &self.state.own {
            let is_named = programs.contains(&own.program)
                || (programs.iter())
                    .any(|path| Emulator::of_program(path) == Some(*emulator) && path.is_file());
            if !is_named {
                programs.push(own.program.clone());
            }
        }
        *programs != before
    }

    fn compare(&mut self) {
        for (emulator, own) in &mut self.state.own {
            own.newer = (self.newest.get(emulator))
                .filter(|newest| newest.released > own.version.released)
                .cloned();
        }
    }

    /// Asks the makers of the installed ones whether there is something newer.
    pub(super) fn look(&mut self, asked: bool, tasks: &mut JoinSet<Task>) {
        let is_due = self.looked.is_none_or(|at| at.elapsed() >= BETWEEN_LOOKS);
        if self.state.looking || self.state.own.is_empty() || !asked && (self.held || !is_due) {
            return;
        }
        self.looked = Some(Instant::now());
        self.state.looking = true;
        let wanted: Vec<_> = self.state.own.keys().copied().collect();
        tasks.spawn(async move {
            let mut found = Vec::new();
            for emulator in wanted {
                let newest = async { Makers::new()?.newest(emulator).await };
                found.push((emulator, newest.await.map(|newest| newest.version)));
            }
            Task::EmulatorsLooked { asked, found }
        });
    }

    pub(super) fn looked(&mut self, asked: bool, found: Vec<(Emulator, Result<Version>)>) {
        self.state.looking = false;
        for (emulator, newest) in found {
            match newest {
                Ok(version) => {
                    self.state.trouble.remove(&emulator);
                    self.newest.insert(emulator, version);
                }
                Err(error) => {
                    tracing::warn!(emulator = emulator.key(), error = %format!("{error:#}"), "No answer about newer versions");
                    if asked {
                        self.state.trouble.insert(emulator, format!("{error:#}"));
                    }
                }
            }
        }
        self.compare();
    }

    pub(super) fn act(
        &mut self,
        emulator: Emulator,
        act: Act,
        offline: bool,
        found: &[Installed],
        tasks: &mut JoinSet<Task>,
    ) -> Result<()> {
        ensure!(self.running.is_none(), t!("emulators.one_at_a_time"));
        let online = matches!(act, Act::Install(_) | Act::Cores(_));
        ensure!(!(online && offline), t!("emulators.offline"));
        self.state.trouble.remove(&emulator);
        let shared = Arc::new(Shared::default());
        self.running = Some((Some(emulator), shared.clone()));
        let home = Home::of(&self.folder, emulator);
        let present: Vec<String> = (found.iter())
            .filter(|installed| installed.emulator == emulator)
            .flat_map(|installed| installed.cores.iter().map(|(core, _)| core.clone()))
            .collect();
        tasks.spawn_blocking(move || {
            let result = carry_out(&home, emulator, act, &present, &shared);
            home.tidy();
            let result = match result {
                Err(_) if shared.is_stopped() => Ok(Ended::Stopped),
                result => result,
            };
            Task::EmulatorDone { emulator, result }
        });
        Ok(())
    }

    /// Stops what can still be stopped. What was fetched stays for the next try.
    pub(super) fn stop(&self) {
        if let Some((_, shared)) = &self.running
            && shared.now() != Phase::Placing
        {
            shared.pace.cancel.store(true, Ordering::Relaxed);
        }
    }

    pub(super) fn tidied(&mut self, result: Result<()>) {
        self.running = None;
        if let Err(error) = result {
            tracing::warn!(error = %format!("{error:#}"), "Interrupted work on an emulator could not be finished");
        }
    }

    /// Returns what the person should be told.
    pub(super) fn done(&mut self, emulator: Emulator, result: Result<Ended>) -> Option<String> {
        self.running = None;
        let name = emulator.name();
        match result {
            Ok(Ended::Installed(version)) => {
                let text = t!(
                    "emulators.is_installed",
                    name = name,
                    version = version.name
                );
                self.newest.insert(emulator, version);
                Some(text)
            }
            Ok(Ended::CoresAdded) => Some(t!("emulators.cores_added").into()),
            Ok(Ended::WentBack(version)) => Some(t!(
                "emulators.went_back",
                name = name,
                version = version.name
            )),
            Ok(Ended::Removed { left }) => Some(if left {
                t!("emulators.removed_but_saves_stay", name = name)
            } else {
                t!("emulators.removed", name = name)
            }),
            Ok(Ended::Stopped) => None,
            Err(error) => {
                tracing::warn!(emulator = emulator.key(), error = %format!("{error:#}"), "Work on an emulator failed");
                self.state.trouble.insert(emulator, format!("{error:#}"));
                None
            }
        }
    }

    /// What to show, if that changed since it was last asked.
    pub(super) fn news(&mut self, told: &mut State) -> Option<State> {
        self.state.work = (self.running.as_ref()).and_then(|(emulator, shared)| {
            Some(Work {
                emulator: (*emulator)?,
                phase: shared.now(),
                done: shared.pace.done.load(Ordering::Relaxed),
                size: shared.pace.size.load(Ordering::Relaxed),
            })
        });
        (self.state != *told).then(|| {
            told.clone_from(&self.state);
            told.clone()
        })
    }
}

fn carry_out(
    home: &Home,
    emulator: Emulator,
    act: Act,
    present: &[String],
    shared: &Shared,
) -> Result<Ended> {
    home.recover()?;
    match act {
        Act::Install(consoles) => {
            home.ensure_closed()?;
            let makers = Makers::new()?;
            let newest = wait_for(makers.newest(emulator))?;
            let folder = home.downloads();
            let whole = |size| shared.pace.size.store(size, Ordering::Relaxed);
            shared.phase(Phase::Fetching);
            let Some(file) = wait_for(makers.fetch(&newest.archive, &folder, shared, whole))?
            else {
                return Ok(Ended::Stopped);
            };
            shared.phase(Phase::Unpacking);
            home.unpack(&file, &shared.pace)?;
            if emulator == Emulator::RetroArch {
                let mut cores = home.cores();
                cores.extend(
                    missing_cores(&consoles, present)
                        .into_iter()
                        .map(String::from),
                );
                bring_cores(home, &makers, &cores, true, shared)?;
            }
            shared.phase(Phase::Placing);
            // From here on it is seen through.
            home.put(newest.version.clone(), &Pace::default())?;
            // Older downloads of other versions go with it.
            let _ = std::fs::remove_dir_all(folder);
            Ok(Ended::Installed(newest.version))
        }
        Act::Cores(consoles) => {
            let cores = missing_cores(&consoles, present);
            let cores: Vec<_> = cores.into_iter().map(String::from).collect();
            home.tidy();
            bring_cores(home, &Makers::new()?, &cores, false, shared)?;
            shared.phase(Phase::Placing);
            home.add_cores(&Pace::default())?;
            Ok(Ended::CoresAdded)
        }
        Act::GoBack => {
            shared.phase(Phase::Placing);
            home.go_back()?;
            let own = home.own();
            let own = anyhow::Context::context(own, t!("emulators.no_version_before"))?;
            Ok(Ended::WentBack(own.version))
        }
        Act::Remove => {
            shared.phase(Phase::Placing);
            Ok(Ended::Removed {
                left: home.remove()?,
            })
        }
    }
}

/// Fetches cores and puts them beside what was unpacked. `keep` those that are there already if
/// the server has none; a core that is new here has to come from it.
fn bring_cores(
    home: &Home,
    makers: &Makers,
    cores: &[String],
    keep: bool,
    shared: &Shared,
) -> Result<()> {
    if cores.is_empty() {
        return Ok(());
    }
    let there = home.cores();
    let sums = wait_for(makers.cores())?;
    for core in cores {
        let Some(sum) = sums.get(core) else {
            ensure!(
                keep && there.contains(core),
                t!("emulators.core_not_offered", core = core)
            );
            home.keep_core(core)?;
            continue;
        };
        shared.phase(Phase::Fetching);
        let whole = |size| shared.pace.size.store(size, Ordering::Relaxed);
        let (archive, folder) = (makers.core(core), home.downloads().join("cores"));
        // The name is the same for every version of a core.
        let _ = std::fs::remove_dir_all(&folder);
        let file = wait_for(makers.fetch(&archive, &folder, shared, whole))?;
        let file = anyhow::Context::context(file, Lost)?;
        home.unpack_core(&file, core, *sum, &shared.pace)?;
        let _ = std::fs::remove_dir_all(&folder);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_are_started_with_what_the_person_chose() -> Result<()> {
        let place = tempfile::tempdir()?;
        let mut tasks = JoinSet::new();
        let mut emulators = Emulators::new(place.path(), &mut tasks);
        let own_program = place
            .path()
            .join("emulators/ppsspp/app/PPSSPPWindows64.exe");
        let version = |released: i64| Version {
            name: released.to_string(),
            released,
        };
        let own = Own {
            program: own_program.clone(),
            version: version(2),
            before: None,
            newer: None,
            needs_runtime: false,
        };
        assert!(emulators.found(BTreeMap::from([(Emulator::Ppsspp, own)])));
        let mut programs = Vec::new();
        assert!(emulators.name_in(&mut programs));
        assert_eq!(programs, std::slice::from_ref(&own_program));
        assert!(!emulators.name_in(&mut programs));

        // One of their own stays, as long as it is there.
        let theirs = place.path().join("PPSSPPWindows.exe");
        std::fs::write(&theirs, "")?;
        let mut programs = vec![theirs.clone()];
        assert!(!emulators.name_in(&mut programs));
        std::fs::remove_file(&theirs)?;
        assert!(emulators.name_in(&mut programs));
        assert!(programs.contains(&own_program));

        for (newest, is_newer) in [(1, false), (2, false), (3, true)] {
            emulators.looked(true, vec![(Emulator::Ppsspp, Ok(version(newest)))]);
            let own = &emulators.state.own[&Emulator::Ppsspp];
            assert_eq!(own.newer.is_some(), is_newer);
        }

        // It was removed.
        emulators.found(BTreeMap::new());
        let mut programs = vec![own_program, theirs.clone()];
        assert!(emulators.name_in(&mut programs));
        assert_eq!(programs, [theirs]);
        Ok(())
    }
}
