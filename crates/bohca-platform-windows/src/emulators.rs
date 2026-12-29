//! Finds the emulators on this PC. Only looks for programs, never runs or changes them.
use bohca_core::emulation::{Emulator, Installed};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

/// Names that begin the folders of the emulators.
const FOLDERS: [&str; 5] = ["retroarch", "dolphin", "pcsx2", "duckstation", "ppsspp"];
/// Folders with more programs than this are not where emulators are kept.
const MANY: usize = 5_000;

/// Those named by the person come first, then those that are found. One of each kind.
pub fn emulators(named: &[PathBuf]) -> Vec<Installed> {
    let mut programs: Vec<PathBuf> = named.to_vec();
    programs.extend(registered());
    for place in places() {
        programs.extend(within(&place));
    }
    sort_out(programs)
}

/// The emulator that a program is, if it is one and complete.
pub fn recognise(program: &Path) -> Option<Emulator> {
    let emulator = Emulator::of_program(program)?;
    // A file manager is called Dolphin too; only the emulator brings this folder.
    let complete = emulator != Emulator::Dolphin
        || program.parent().is_some_and(|dir| dir.join("Sys").is_dir());
    (complete && program.is_absolute() && program.is_file()).then_some(emulator)
}

fn sort_out(programs: Vec<PathBuf>) -> Vec<Installed> {
    let mut found: Vec<Installed> = Vec::new();
    for program in programs {
        let Some(emulator) = recognise(&program) else {
            continue;
        };
        let cores = if emulator == Emulator::RetroArch {
            cores(&program)
        } else {
            Vec::new()
        };
        match found.iter_mut().find(|known| known.emulator == emulator) {
            // A copy that can play something is better than one without cores.
            Some(known) if known.cores.is_empty() && !cores.is_empty() => {
                known.program = program;
                known.cores = cores;
            }
            Some(_) => {}
            None => found.push(Installed {
                emulator,
                program,
                cores,
            }),
        }
    }
    found.sort_by_key(|installed| installed.emulator);
    found
}

/// The programs of emulators in a folder and in the folders in it that are named after one.
fn within(place: &Path) -> Vec<PathBuf> {
    let mut programs = Vec::new();
    let mut open = vec![(place.to_path_buf(), 0)];
    while let Some((folder, depth)) = open.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten().take(MANY) {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            let path = entry.path();
            if path.is_dir() {
                // Archives often hold one more folder, and Scoop keeps programs in "current".
                let fits = FOLDERS.iter().any(|known| name.contains(known))
                    || depth > 0 && ["current", "app", "emulator"].contains(&name.as_str());
                if fits && depth < 3 {
                    open.push((path, depth + 1));
                }
            } else if Emulator::of_program(&path).is_some() {
                programs.push(path);
            }
        }
    }
    programs.sort();
    programs
}

/// Where RetroArch keeps its cores: beside itself, or where its settings say.
fn cores(program: &Path) -> Vec<(String, PathBuf)> {
    let Some(home) = program.parent() else {
        return Vec::new();
    };
    let mut folder = home.join("cores");
    if let Ok(settings) = fs::read_to_string(home.join("retroarch.cfg")) {
        let said = (settings.lines())
            .filter_map(|line| line.split_once('='))
            .find(|(key, _)| key.trim() == "libretro_directory")
            .map(|(_, value)| value.trim().trim_matches('"').to_owned());
        if let Some(said) = said {
            // A colon stands for the folder of the program.
            let said = match said.strip_prefix(':') {
                Some(rest) => home.join(rest.trim_start_matches(['\\', '/'])),
                None => said.into(),
            };
            if said.is_absolute() && said.is_dir() {
                folder = said;
            }
        }
    }
    let mut cores: Vec<_> = (fs::read_dir(folder).into_iter().flatten().flatten())
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_ascii_lowercase();
            let name = name.strip_suffix("_libretro.dll")?.to_owned();
            Some((name, entry.path()))
        })
        .collect();
    cores.sort();
    cores
}

fn places() -> Vec<PathBuf> {
    let folder = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let mut places = Vec::new();
    let mut add = |place: Option<PathBuf>| places.extend(place.filter(|p| p.is_absolute()));
    for name in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
        add(folder(name));
    }
    let local = folder("LOCALAPPDATA");
    add(local.clone());
    add(local.as_ref().map(|dir| dir.join("Programs")));
    add((local.as_ref()).map(|dir| dir.join(r"Microsoft\WinGet\Packages")));
    add(folder("APPDATA").map(|dir| dir.join(r"EmuDeck\Emulators")));
    add(folder("USERPROFILE").map(|dir| dir.join(r"scoop\apps")));
    add(folder("ProgramData").map(|dir| dir.join(r"scoop\apps")));
    for root in crate::steam_roots() {
        add(Some(root.join(r"steamapps\common")));
    }
    for drive in crate::storage::fixed_drives() {
        for name in ["Emulators", "Emulation", r"Emulation\Emulators", "Games"] {
            add(Some(drive.join(name)));
        }
        add(Some(drive));
    }
    let mut seen = HashSet::new();
    places.retain(|place| seen.insert(place.to_string_lossy().to_ascii_lowercase()));
    places
}

/// Programs in Windows' list of apps.
#[cfg(windows)]
fn registered() -> Vec<PathBuf> {
    use winreg::{RegKey, enums::*};
    let mut programs = Vec::new();
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        for flag in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
            let Ok(list) = RegKey::predef(hive).open_subkey_with_flags(
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
                KEY_READ | flag,
            ) else {
                continue;
            };
            for entry in list.enum_keys().flatten() {
                let Ok(entry) = list.open_subkey(entry) else {
                    continue;
                };
                let text = |name: &str| entry.get_value::<String, _>(name).unwrap_or_default();
                let name = text("DisplayName").to_ascii_lowercase();
                if !FOLDERS.iter().any(|known| name.contains(known)) {
                    continue;
                }
                let icon = text("DisplayIcon");
                let icon = icon.split(',').next().unwrap_or_default().trim_matches('"');
                let near = Path::new(icon).parent().map(Path::to_path_buf);
                let told = PathBuf::from(text("InstallLocation").trim_matches('"'));
                for folder in [Some(told), near].into_iter().flatten() {
                    if folder.is_absolute() {
                        programs.extend(within(&folder));
                    }
                }
            }
        }
    }
    programs
}
#[cfg(not(windows))]
fn registered() -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Result;

    fn put(path: &Path) -> Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        Ok(fs::write(path, "")?)
    }

    #[test]
    fn emulators_are_found_in_folders_named_after_them() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let at = |path: &str| temp.path().join(path);
        for file in [
            r"RetroArch-Win64\retroarch.exe",
            r"RetroArch-Win64\cores\snes9x_libretro.dll",
            r"RetroArch-Win64\cores\readme.txt",
            r"Dolphin-x64\Dolphin.exe",
            r"Dolphin-x64\Sys\codehandler.bin",
            r"pcsx2\current\pcsx2-qt.exe",
            // Not named after an emulator, so nobody looks in there.
            r"Other\PPSSPPWindows64.exe",
        ] {
            put(&at(file))?;
        }
        let found = sort_out(within(temp.path()));
        let names: Vec<_> = found.iter().map(|f| f.emulator).collect();
        assert_eq!(
            names,
            [Emulator::RetroArch, Emulator::Dolphin, Emulator::Pcsx2]
        );
        let core = at(r"RetroArch-Win64\cores\snes9x_libretro.dll");
        assert_eq!(found[0].cores, [("snes9x".to_owned(), core)]);
        Ok(())
    }

    #[test]
    fn another_program_called_dolphin_is_left_alone() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let program = temp.path().join("dolphin.exe");
        put(&program)?;
        assert_eq!(recognise(&program), None);
        fs::create_dir(temp.path().join("Sys"))?;
        assert_eq!(recognise(&program), Some(Emulator::Dolphin));
        assert_eq!(recognise(&temp.path().join("retroarch.exe")), None);
        Ok(())
    }

    #[test]
    fn retroarch_says_where_its_cores_are() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let program = temp.path().join("retroarch.exe");
        put(&program)?;
        put(&temp.path().join(r"own\mgba_libretro.dll"))?;
        assert!(cores(&program).is_empty());
        let settings = temp.path().join("retroarch.cfg");
        fs::write(&settings, "a = \"b\"\nlibretro_directory = \":\\own\"\n")?;
        assert_eq!(cores(&program).len(), 1);
        // The copy with cores wins over the one that comes first.
        let empty = temp.path().join(r"empty\retroarch.exe");
        put(&empty)?;
        assert_eq!(sort_out(vec![empty, program.clone()])[0].program, program);
        Ok(())
    }
}
