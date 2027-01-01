//! Looks whether an emulator has the program of the console that it needs. Files are only
//! recognised, never brought, changed or moved.
use crate::{retroarch::RetroArch, save_places::Folders};
use anyhow::{Context, Result};
use bohca_core::{
    emulation::{Emulator, Platform},
    firmware::{Content, needed},
    t,
};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

/// What an emulator needs and does not have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Missing {
    /// The names it looks for, one of which is enough. Empty where the name does not matter.
    pub names: Vec<&'static str>,
    pub folder: PathBuf,
}

/// A whole folder of other files would take long to look through.
const MANY: usize = 200;

/// `ending` is that of the game, in small letters; without one every kind of file counts that
/// most games of the console have.
pub fn missing(
    platform: Platform,
    emulator: Emulator,
    program: &Path,
    core: Option<&str>,
    ending: Option<&str>,
) -> Option<Missing> {
    let firmware = needed(platform, emulator, core)?;
    if !firmware.is_needed_for(ending.unwrap_or_default()) {
        return None;
    }
    let folder = match emulator {
        Emulator::RetroArch => RetroArch::of(program)?.system(),
        Emulator::DuckStation => duckstation(program)?,
        Emulator::Pcsx2 => pcsx2(program)?,
        _ => return None,
    };
    let places = firmware.files.iter().map(|name| folder.join(name));
    if firmware.by_content.is_none() {
        let mut places = places;
        let there = places.any(|place| place.is_file());
        return (!there).then(|| Missing {
            names: firmware.files.to_vec(),
            folder,
        });
    }
    // The folder in which the file with the first name would lie.
    let folder = (places.into_iter().next()?).parent()?.to_path_buf();
    let content = firmware.by_content?;
    let there = (fs::read_dir(&folder).into_iter().flatten().flatten())
        .take(MANY)
        .any(|entry| is(&entry.path(), content));
    (!there).then_some(Missing {
        names: Vec::new(),
        folder,
    })
}

/// Whether a file is the program of this console. Each names itself near its beginning or end.
fn is(path: &Path, content: Content) -> bool {
    let Ok(size) = path.metadata().map(|about| about.len()) else {
        return false;
    };
    let (sizes, words): (_, &[&[u8]]) = match content {
        Content::PlayStation => (
            512 * 1024..=4 * 1024 * 1024,
            &[b"Sony Computer Entertainment"],
        ),
        Content::PlayStation2 => (1024 * 1024..=16 * 1024 * 1024, &[b"RESET\0", b"ROMVER"]),
    };
    if !sizes.contains(&size) {
        return false;
    }
    let mut bytes = Vec::new();
    let read = fs::File::open(path).and_then(|file| file.take(size).read_to_end(&mut bytes));
    read.is_ok() && (words.iter()).all(|word| bytes.windows(word.len()).any(|part| part == *word))
}

/// Opens the folder, or the nearest one that is there: it is not made before its emulator does.
pub fn open_folder(folder: &Path) -> Result<()> {
    let there = (folder.ancestors()).find(|folder| folder.is_absolute() && folder.is_dir());
    crate::captures::show_folder(there.context(t!("firmware.no_folder"))?)
}

/// A value of an INI file.
pub(crate) fn said(text: &str, section: &str, key: &str) -> Option<String> {
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            inside = name.eq_ignore_ascii_case(section);
        } else if inside
            && let Some((name, value)) = line.split_once('=')
            && name.trim().eq_ignore_ascii_case(key)
        {
            return Some(value.trim().to_owned()).filter(|value| !value.is_empty());
        }
    }
    None
}

fn bios_folder(home: &Path, settings: &Path, section: &str, key: &str) -> PathBuf {
    let text = fs::read_to_string(settings).unwrap_or_default();
    // A full path replaces the home of the emulator.
    home.join(said(&text, section, key).unwrap_or_else(|| "bios".into()))
}

fn duckstation(program: &Path) -> Option<PathBuf> {
    let home = duckstation_home(program)?;
    let settings = home.join("settings.ini");
    Some(bios_folder(&home, &settings, "BIOS", "SearchDirectory"))
}

/// The folder with its settings, cards and everything else it keeps.
pub(crate) fn duckstation_home(program: &Path) -> Option<PathBuf> {
    let beside = program.parent()?;
    let is_portable = ["portable.txt", "settings.ini"]
        .iter()
        .any(|name| beside.join(name).is_file());
    Some(if is_portable {
        beside.to_path_buf()
    } else {
        let folders = Folders::of_this_pc()?;
        let local = folders.local.join("DuckStation");
        let documents = folders.documents.join("DuckStation");
        // Newer versions keep everything in the first one, if there is none from before.
        if documents.is_dir() && !local.is_dir() {
            documents
        } else {
            local
        }
    })
}

fn pcsx2(program: &Path) -> Option<PathBuf> {
    let home = pcsx2_home(program)?;
    let settings = home.join(r"inis\PCSX2.ini");
    Some(bios_folder(&home, &settings, "Folders", "Bios"))
}

pub(crate) fn pcsx2_home(program: &Path) -> Option<PathBuf> {
    let beside = program.parent()?;
    let is_portable = ["portable.ini", "portable.txt"]
        .iter()
        .any(|name| beside.join(name).is_file());
    Some(if is_portable {
        beside.to_path_buf()
    } else {
        Folders::of_this_pc()?.documents.join("PCSX2")
    })
}

pub(crate) fn dolphin_home(program: &Path) -> Option<PathBuf> {
    let beside = program.parent()?;
    if beside.join("portable.txt").is_file() {
        return Some(beside.join("User"));
    }
    #[cfg(windows)]
    {
        let said = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
            .open_subkey(r"Software\Dolphin Emulator")
            .and_then(|key| key.get_value::<String, _>("UserConfigPath"));
        if let Some(folder) = said.ok().map(PathBuf::from).filter(|f| f.is_dir()) {
            return Some(folder);
        }
    }
    let folders = Folders::of_this_pc()?;
    let documents = folders.documents.join("Dolphin Emulator");
    // Newer versions use the second one, if there is none from before.
    Some(if documents.is_dir() {
        documents
    } else {
        folders.roaming.join("Dolphin Emulator")
    })
}

/// What stands for the memory stick of a PSP.
pub(crate) fn ppsspp_home(program: &Path) -> Option<PathBuf> {
    let beside = program.parent()?;
    let Ok(named) = fs::read_to_string(beside.join("installed.txt")) else {
        return Some(beside.join("memstick"));
    };
    let named = named.trim_start_matches('\u{feff}').trim();
    if Path::new(named).is_absolute() {
        return Some(named.into());
    }
    Some(Folders::of_this_pc()?.documents.join("PPSSPP"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_file_is_named_with_its_folder() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let program = dir.path().join("retroarch.exe");
        fs::write(&program, b"")?;
        fs::create_dir(dir.path().join("firmware"))?;
        fs::write(
            dir.path().join("retroarch.cfg"),
            "system_directory = \":\\firmware\"\n",
        )?;
        let look = |platform, core, ending| {
            missing(platform, Emulator::RetroArch, &program, Some(core), ending)
        };
        let cd = look(Platform::SegaCd, "genesis_plus_gx", Some("cue"));
        assert!(cd.is_some_and(|m| m.folder.ends_with("firmware") && m.names.len() == 3));
        // One for any part of the world is enough.
        fs::write(dir.path().join(r"firmware\bios_CD_E.bin"), b"x")?;
        assert!(look(Platform::SegaCd, "genesis_plus_gx", Some("cue")).is_none());
        assert!(look(Platform::Snes, "snes9x", Some("sfc")).is_none());
        assert!(look(Platform::PcEngine, "mednafen_pce", Some("pce")).is_none());
        assert!(look(Platform::PcEngine, "mednafen_pce", Some("cue")).is_some());
        Ok(())
    }

    #[test]
    fn any_name_will_do_where_the_emulator_reads_the_file() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let program = dir.path().join("pcsx2-qt.exe");
        fs::write(&program, b"")?;
        fs::write(dir.path().join("portable.txt"), b"")?;
        let look = || {
            missing(
                Platform::PlayStation2,
                Emulator::Pcsx2,
                &program,
                None,
                None,
            )
        };
        let bios = dir.path().join("bios");
        assert_eq!(look().map(|m| m.folder), Some(bios.clone()));
        fs::create_dir(&bios)?;
        fs::write(bios.join("holiday.bin"), vec![7; 4 * 1024 * 1024])?;
        assert!(look().is_some());
        let mut made_up = vec![0; 4 * 1024 * 1024];
        made_up[4096..4102].copy_from_slice(b"RESET\0");
        made_up[8192..8198].copy_from_slice(b"ROMVER");
        fs::write(bios.join("mine.bin"), made_up)?;
        assert!(look().is_none());
        Ok(())
    }

    #[test]
    fn a_folder_of_ones_own_is_followed() {
        let text = "[Main]\nBios = no\n[Folders]\nBios = D:\\Things\n";
        assert_eq!(said(text, "folders", "bios").as_deref(), Some("D:\\Things"));
        assert_eq!(said(text, "folders", "snaps"), None);
    }
}
