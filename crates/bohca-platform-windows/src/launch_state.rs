//! Filesystem/registry checks are worker-only; rendering consumes immutable statuses.
use bohca_core::{Game, LaunchAvailability as State, LaunchProfile, LaunchTarget};
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
type Cache = HashMap<String, (Instant, State)>;
fn cache() -> &'static Mutex<Cache> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}
pub fn clear_launch_cache() {
    if let Ok(mut c) = cache().lock() {
        c.clear();
    }
}
pub fn cached_launch_availability(game: &Game, profile: &LaunchProfile) -> State {
    // Identity is always checked, even when the filesystem result is cached.
    if !game.launchable(profile) {
        return launch_availability(game, profile);
    }
    let key = format!(
        "{}:{:?}:{:?}",
        profile.id,
        profile.target,
        game.records
            .iter()
            .flat_map(|r| &r.installations)
            .collect::<Vec<_>>()
    );
    if let Ok(c) = cache().lock()
        && let Some((time, state)) = c.get(&key)
        && time.elapsed() < Duration::from_secs(5)
    {
        return *state;
    }
    let state = launch_availability(game, profile);
    if let Ok(mut c) = cache().lock() {
        if c.len() > 20_000 {
            c.clear();
        }
        c.insert(key, (Instant::now(), state));
    }
    state
}
pub fn launch_availability(game: &Game, profile: &LaunchProfile) -> State {
    if profile.target.validate().is_err() {
        return State::Invalid;
    }
    if !game.launchable(profile) {
        let matching = game
            .records
            .iter()
            .filter(|r| profile.target.matches_record(r))
            .collect::<Vec<_>>();
        return if matching.iter().any(|r| r.installed) || matching.is_empty() {
            State::Invalid
        } else {
            State::NotInstalled
        };
    }
    match &profile.target {
        LaunchTarget::Executable {
            path, working_dir, ..
        } => {
            if !path.is_file() {
                return State::MissingExecutable;
            }
            if working_dir.as_ref().is_some_and(|p| !p.is_dir()) {
                return State::MissingWorkingDirectory;
            }
        }
        LaunchTarget::Emulated {
            program,
            core,
            file,
            ..
        } => {
            if !program.is_file() || core.as_ref().is_some_and(|core| !core.is_file()) {
                return State::MissingEmulator;
            }
            if !file.is_file() {
                return State::MissingGameFile;
            }
        }
        target => {
            let source = match target {
                LaunchTarget::Steam { .. } => Some(bohca_core::Source::Steam),
                LaunchTarget::Epic { .. } => Some(bohca_core::Source::Epic),
                LaunchTarget::Ubisoft { .. } => Some(bohca_core::Source::Ubisoft),
                LaunchTarget::BattleNet { .. } => Some(bohca_core::Source::BattleNet),
                LaunchTarget::Ea { .. } => Some(bohca_core::Source::Ea),
                LaunchTarget::Rockstar { .. } => Some(bohca_core::Source::Rockstar),
                LaunchTarget::Amazon { .. } => Some(bohca_core::Source::Amazon),
                _ => None,
            };
            if let Some(source) = source {
                let paths: Vec<_> = game
                    .records
                    .iter()
                    .filter(|r| r.source == source && r.installed && target.matches_record(r))
                    .flat_map(|r| &r.installations)
                    .collect();
                if !paths.is_empty() && !paths.iter().any(|p| p.is_dir()) {
                    return State::MissingInstallation;
                }
            }
            let scheme = match target {
                LaunchTarget::Steam { .. } => Some("steam"),
                LaunchTarget::Epic { .. } => Some("com.epicgames.launcher"),
                LaunchTarget::Ubisoft { .. } => Some("uplay"),
                LaunchTarget::BattleNet { .. } => Some("battlenet"),
                LaunchTarget::Ea { .. } => Some("origin2"),
                LaunchTarget::Rockstar { .. } => Some("rockstar"),
                LaunchTarget::Amazon { .. } => Some("amazon-games"),
                _ => None,
            };
            if scheme.is_some_and(|s| !protocol_registered(s)) {
                return State::ClientUnavailable;
            }
        }
    }
    State::Ready
}
#[cfg(windows)]
pub(crate) fn protocol_registered(scheme: &str) -> bool {
    use winreg::{RegKey, enums::*};
    RegKey::predef(HKEY_CLASSES_ROOT)
        .open_subkey(format!("{scheme}\\shell\\open\\command"))
        .and_then(|key| key.get_value::<String, _>(""))
        .is_ok_and(|command| protocol_command_available(&command))
}
#[cfg(any(windows, test))]
fn protocol_command_available(command: &str) -> bool {
    let command = command.trim();
    if command.len() > 32768 {
        return false;
    }
    let executable = if let Some(quoted) = command.strip_prefix('"') {
        quoted.split_once('"').map(|(path, _)| path)
    } else {
        command
            .to_ascii_lowercase()
            .find(".exe")
            .map(|end| &command[..end + 4])
    };
    let Some(executable) = executable else {
        return false;
    };
    let mut executable = executable.to_owned();
    for _ in 0..16 {
        let Some(start) = executable.find('%') else {
            break;
        };
        let Some(end) = executable[start + 1..].find('%').map(|p| p + start + 1) else {
            break;
        };
        let Ok(value) = std::env::var(&executable[start + 1..end]) else {
            break;
        };
        executable.replace_range(start..=end, &value);
    }
    let path = std::path::Path::new(&executable);
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
    {
        return false;
    }
    if path.is_absolute() {
        path.is_file()
    } else {
        std::env::var_os("PATH")
            .is_some_and(|paths| std::env::split_paths(&paths).any(|p| p.join(path).is_file()))
    }
}
#[cfg(not(windows))]
pub(crate) fn protocol_registered(_scheme: &str) -> bool {
    false
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_executable_and_working_directory_are_not_ready() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let exe = temp.path().join("game.exe");
        std::fs::write(&exe, b"MZ")?;
        let game: Game = serde_json::from_value(
            serde_json::json!({"id":"g","title":"t","sort_title":"t","favorite":false,"tags":[],"records":[],"profiles":[],"description":"","artwork":null,"thumbnail":null,"observed_seconds":0,"last_played":null,"title_locked":false}),
        )?;
        let mut p = LaunchProfile {
            id: "p".into(),
            label: "Manual".into(),
            preferred: true,
            target: LaunchTarget::Executable {
                path: exe.clone(),
                args: vec![],
                working_dir: None,
            },
        };
        assert_eq!(launch_availability(&game, &p), State::Ready);
        let protocol_command = format!("\"{}\" \"%1\"", exe.display());
        assert!(protocol_command_available(&protocol_command));
        std::fs::remove_file(exe)?;
        assert!(!protocol_command_available(&protocol_command));
        assert_eq!(launch_availability(&game, &p), State::MissingExecutable);
        if let LaunchTarget::Executable {
            path, working_dir, ..
        } = &mut p.target
        {
            std::fs::write(path, b"MZ")?;
            *working_dir = Some(temp.path().join("gone"));
        }
        assert_eq!(
            launch_availability(&game, &p),
            State::MissingWorkingDirectory
        );
        Ok(())
    }
    #[test]
    fn a_console_game_needs_its_emulator_and_its_file() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let game: Game = serde_json::from_value(serde_json::json!({
            "id":"g","title":"t","sort_title":"t","favorite":false,"tags":[],"profiles":[],
            "records":[{"id":"r","source":"emulated","source_id":"psp:t","title":"t",
                "installed":true,"owned":false,"subscription":false}],
            "description":"","artwork":null,"thumbnail":null,"observed_seconds":0,
            "last_played":null,"title_locked":false
        }))?;
        let (program, file) = (
            temp.path().join("PPSSPPWindows64.exe"),
            temp.path().join("a game.iso"),
        );
        let profile = LaunchProfile {
            id: "p".into(),
            label: "Emulators".into(),
            preferred: true,
            target: LaunchTarget::Emulated {
                emulator: bohca_core::emulation::Emulator::Ppsspp,
                program: program.clone(),
                core: None,
                file: file.clone(),
            },
        };
        assert_eq!(launch_availability(&game, &profile), State::MissingEmulator);
        std::fs::write(&program, b"MZ")?;
        assert_eq!(launch_availability(&game, &profile), State::MissingGameFile);
        std::fs::write(&file, b"x")?;
        assert_eq!(launch_availability(&game, &profile), State::Ready);
        // Another program in its place is never started.
        let mut other = profile.target.clone();
        if let LaunchTarget::Emulated { program, .. } = &mut other {
            *program = temp.path().join("other.exe");
        }
        assert!(other.validate().is_err());
        Ok(())
    }
}
