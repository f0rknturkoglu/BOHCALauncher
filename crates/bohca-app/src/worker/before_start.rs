//! A short look before a game starts. It finds what would spoil the start, or nothing at all.
use super::pc_sync::Elsewhere;
use super::platform::{firmware, game_setup::free_space};
use bohca_core::{Game, LaunchProfile, LaunchTarget, Source, downloads::Placed};
use std::path::{Path, PathBuf};

/// Less than this is too little for saves and the files that games write while they run.
const LITTLE: u64 = 1024 * 1024 * 1024;

#[derive(Clone, Debug)]
pub enum Concern {
    /// Another PC has newer saves of this game.
    SavesElsewhere(Box<Elsewhere>, Box<Game>),
    Full {
        drive: PathBuf,
        free: u64,
    },
    /// The store brings its update first, and the game waits for it.
    StoreUpdates(Source),
    /// What BOHCA installed is older than what the store has.
    Newer(Option<String>),
    Firmware {
        names: Vec<&'static str>,
        folder: PathBuf,
    },
}

fn root(path: &Path) -> Option<PathBuf> {
    path.ancestors().last().map(Path::to_path_buf)
}

/// Whether Steam has an update for a game that has to come first.
fn steam_updates(folder: &Path, app: &str) -> bool {
    // …/steamapps/common/Game, and the note about it is two folders up.
    let Some(library) = folder.parent().and_then(Path::parent) else {
        return false;
    };
    let note = std::fs::read_to_string(library.join(format!("appmanifest_{app}.acf")));
    note.is_ok_and(|note| {
        let flags = (note.lines())
            .find_map(|line| line.trim().strip_prefix("\"StateFlags\""))
            .and_then(|rest| rest.trim().trim_matches('"').parse::<u32>().ok());
        // 4 is installed, 2 is that something newer is needed.
        flags.is_some_and(|flags| flags & 4 != 0 && flags & 2 != 0)
    })
}

pub(super) fn look(game: &Game, profile: &LaunchProfile, placed: &[Placed]) -> Vec<Concern> {
    let mut found = Vec::new();
    let target = &profile.target;
    let copies = (game.records.iter()).filter(|record| target.matches_record(record));
    let mut drives: Vec<PathBuf> = Vec::new();
    for copy in copies {
        for folder in &copy.installations {
            drives.extend(root(folder));
            if copy.source == Source::Steam && steam_updates(folder, &copy.source_id) {
                found.push(Concern::StoreUpdates(Source::Steam));
            }
        }
        let newer = (placed.iter())
            .find(|p| p.is(copy.source, &copy.source_id))
            .and_then(|placed| placed.newer.as_ref());
        if let Some(newer) = newer {
            found.push(Concern::Newer(newer.name.clone()));
        }
    }
    if let LaunchTarget::Emulated {
        emulator,
        program,
        core,
        file,
    } = target
    {
        let core = super::saves::core_name(core.as_deref());
        let ending = (file.extension()).map(|e| e.to_string_lossy().to_ascii_lowercase());
        let missing = game.console().and_then(|console| {
            firmware::missing(
                console,
                *emulator,
                program,
                core.as_deref(),
                ending.as_deref(),
            )
        });
        found.extend(missing.map(|missing| Concern::Firmware {
            names: missing.names,
            folder: missing.folder,
        }));
    }
    // Saves go to the drive of Windows.
    drives.extend(std::env::var_os("SystemDrive").map(|drive| {
        let mut drive = PathBuf::from(drive);
        drive.push("\\");
        drive
    }));
    drives.sort();
    drives.dedup();
    for drive in drives {
        if let Ok(free) = free_space(&drive)
            && free < LITTLE
        {
            found.push(Concern::Full { drive, free });
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Result;

    #[test]
    fn an_update_that_steam_still_has_to_bring_is_seen() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let game = dir.path().join(r"common\Boxes");
        let note = |flags: u32| {
            std::fs::write(
                dir.path().join("appmanifest_10.acf"),
                format!(
                    "\"AppState\"\n{{\n\t\"appid\"\t\t\"10\"\n\t\"StateFlags\"\t\t\"{flags}\"\n}}"
                ),
            )
        };
        assert!(!steam_updates(&game, "10"));
        for (flags, waits) in [(4, false), (6, true), (1026, false), (1030, true)] {
            note(flags)?;
            assert_eq!(steam_updates(&game, "10"), waits, "{flags}");
        }
        Ok(())
    }
}
