//! How much room games take on the drives. Everything here only reads.
use bohca_core::Source;
use std::{
    fs,
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drive {
    /// `C:\`, or a shared folder of another computer.
    pub root: PathBuf,
    pub name: String,
    pub total: u64,
    pub free: u64,
}

/// Where a copy of a game is said to be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub game: String,
    pub source: Source,
    pub source_id: String,
    pub folder: PathBuf,
}

/// A folder with everything that belongs to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lot {
    /// More than one for copies that share a folder.
    pub places: Vec<Place>,
    /// Where the files really are, behind any link.
    pub folder: PathBuf,
    pub drive: PathBuf,
    /// Kept by the store beside the game: workshop items, shaders, an unfinished update.
    also: Vec<PathBuf>,
    /// Folders of other games within this one, which are counted there.
    without: Vec<PathBuf>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub size: u64,
    pub files: u64,
    /// Folders that Windows did not let BOHCA look into.
    pub closed: u64,
}

/// The real location without the prefix that Windows puts before long paths.
fn real(path: &Path) -> Option<PathBuf> {
    let path = path.canonicalize().ok()?;
    let text = path.to_str()?;
    Some(match text.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}").into(),
        None => text.strip_prefix(r"\\?\").unwrap_or(text).into(),
    })
}

fn root_of(path: &Path) -> Option<PathBuf> {
    let mut root = PathBuf::new();
    for part in path.components() {
        match part {
            Component::Prefix(_) | Component::RootDir => root.push(part),
            _ => return (!root.as_os_str().is_empty()).then_some(root),
        }
    }
    // A whole drive is never a game.
    None
}

fn kept_beside(place: &Place) -> Vec<PathBuf> {
    let id = &place.source_id;
    if place.source != Source::Steam || id.is_empty() || !id.bytes().all(|c| c.is_ascii_digit()) {
        return Vec::new();
    }
    let around = place.folder.parent().filter(|common| {
        (common.file_name()).is_some_and(|name| name.eq_ignore_ascii_case("common"))
    });
    let Some(apps) = around.and_then(Path::parent) else {
        return Vec::new();
    };
    ["workshop/content", "shadercache", "downloading"]
        .iter()
        .filter_map(|kind| real(&apps.join(kind).join(id)))
        .collect()
}

/// Finds the real folders. Those that are gone are left out and none is listed twice.
pub fn lots(places: Vec<Place>) -> Vec<Lot> {
    let mut lots: Vec<Lot> = Vec::new();
    for place in places {
        let Some(folder) = real(&place.folder).filter(|folder| folder.is_dir()) else {
            continue;
        };
        let Some(drive) = root_of(&folder) else {
            continue;
        };
        let also = kept_beside(&place);
        let at = match lots.iter().position(|lot| lot.folder == folder) {
            Some(at) => at,
            None => {
                lots.push(Lot {
                    places: Vec::new(),
                    folder,
                    drive,
                    also: Vec::new(),
                    without: Vec::new(),
                });
                lots.len() - 1
            }
        };
        let lot = &mut lots[at];
        lot.also.extend(also);
        lot.also.sort();
        lot.also.dedup();
        lot.places.push(place);
    }
    let folders: Vec<PathBuf> = lots.iter().map(|lot| lot.folder.clone()).collect();
    for lot in &mut lots {
        lot.without = (folders.iter())
            .filter(|other| **other != lot.folder && other.starts_with(&lot.folder))
            .cloned()
            .collect();
    }
    lots
}

impl Lot {
    /// A game of single files, such as one for a console, which lies among others. The first
    /// file is the game itself.
    pub fn of_files(place: Place, files: &[PathBuf]) -> Option<(Self, Usage)> {
        let folder = real(&place.folder)?;
        let drive = root_of(&folder)?;
        let mut usage = Usage::default();
        for file in files {
            if let Ok(about) = fs::metadata(file)
                && about.is_file()
            {
                usage.size += about.len();
                usage.files += 1;
            }
        }
        let lot = Self {
            places: vec![place],
            folder,
            drive,
            also: Vec::new(),
            without: Vec::new(),
        };
        (usage.files > 0).then_some((lot, usage))
    }

    /// Adds up all files, or gives up when told to stop. Links are not followed.
    pub fn measure(&self, stop: &AtomicBool) -> Option<Usage> {
        let mut usage = Usage::default();
        let mut open: Vec<PathBuf> = vec![self.folder.clone()];
        open.extend(self.also.iter().cloned());
        while let Some(folder) = open.pop() {
            if stop.load(Ordering::Relaxed) {
                return None;
            }
            let Ok(entries) = fs::read_dir(&folder) else {
                usage.closed += 1;
                continue;
            };
            for entry in entries.flatten() {
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_dir() {
                    let path = entry.path();
                    if !self.without.contains(&path) {
                        open.push(path);
                    }
                } else if kind.is_file()
                    && let Ok(about) = entry.metadata()
                {
                    usage.size += about.len();
                    usage.files += 1;
                }
            }
        }
        Some(usage)
    }
}

/// Which letters have a drive now, a bit for each. Costs nothing and wakes no drive up.
#[cfg(windows)]
pub fn drive_letters() -> u32 {
    // SAFETY: takes nothing and returns a number.
    unsafe { windows::Win32::Storage::FileSystem::GetLogicalDrives() }
}

#[cfg(not(windows))]
pub fn drive_letters() -> u32 {
    0
}

/// The drives that are built into this computer.
#[cfg(windows)]
pub fn fixed_drives() -> Vec<PathBuf> {
    use windows::{
        Win32::{Storage::FileSystem::GetDriveTypeW, System::WindowsProgramming::DRIVE_FIXED},
        core::HSTRING,
    };
    let letters = drive_letters();
    (0..26_u8)
        .filter(|at| letters & (1 << at) != 0)
        .map(|at| PathBuf::from(format!("{}:\\", char::from(b'A' + at))))
        // Others are only asked when a game is there: this can wake up a card reader.
        // SAFETY: the path lives until the call returns.
        .filter(|root| unsafe { GetDriveTypeW(&HSTRING::from(root.as_path())) } == DRIVE_FIXED)
        .collect()
}

/// The drives in this computer and those that hold one of the games.
#[cfg(windows)]
pub fn drives(lots: &[Lot]) -> Vec<Drive> {
    let mut roots = fixed_drives();
    roots.extend(lots.iter().map(|lot| lot.drive.clone()));
    roots.sort();
    roots.dedup();
    roots.into_iter().filter_map(drive).collect()
}

#[cfg(windows)]
fn drive(root: PathBuf) -> Option<Drive> {
    use windows::{
        Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetVolumeInformationW},
        core::HSTRING,
    };
    let path = HSTRING::from(root.as_path());
    let (mut total, mut free) = (0, 0);
    // SAFETY: the path lives until the call returns and both numbers are writable.
    unsafe { GetDiskFreeSpaceExW(&path, Some(&mut free), Some(&mut total), None) }.ok()?;
    let mut label = [0_u16; 261];
    // SAFETY: the path lives until the call returns and the name is written within its bounds.
    let named =
        unsafe { GetVolumeInformationW(&path, Some(&mut label), None, None, None, None) }.is_ok();
    let end = label.iter().position(|c| *c == 0).unwrap_or(0);
    let short = root.to_string_lossy().trim_end_matches('\\').to_owned();
    let name = match String::from_utf16_lossy(&label[..end]) {
        label if named && !label.trim().is_empty() => format!("{} ({short})", label.trim()),
        _ => short,
    };
    Some(Drive {
        root,
        name,
        total,
        free,
    })
}

#[cfg(not(windows))]
pub fn fixed_drives() -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(not(windows))]
pub fn drives(_: &[Lot]) -> Vec<Drive> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::{Context, Result};

    fn place(game: &str, source_id: &str, folder: PathBuf) -> Place {
        Place {
            game: game.into(),
            source: Source::Steam,
            source_id: source_id.into(),
            folder,
        }
    }

    fn file(path: &Path, size: usize) -> Result<()> {
        fs::create_dir_all(path.parent().context("no folder")?)?;
        Ok(fs::write(path, vec![7; size])?)
    }

    #[test]
    fn a_game_is_counted_with_what_steam_keeps_beside_it() -> Result<()> {
        let disk = tempfile::tempdir()?;
        let apps = disk.path().join("steamapps");
        file(&apps.join("common/One/game.exe"), 1000)?;
        file(&apps.join("common/One/data/deep/a.pak"), 5000)?;
        file(&apps.join("workshop/content/70/9/mod.vpk"), 300)?;
        file(&apps.join("workshop/content/71/9/mod.vpk"), 9999)?;
        file(&apps.join("shadercache/70/s.bin"), 40)?;
        let lots = lots(vec![place("one", "70", apps.join("common/One"))]);
        let usage = lots[0]
            .measure(&AtomicBool::new(false))
            .context("stopped")?;
        assert_eq!((usage.size, usage.files, usage.closed), (6340, 4, 0));
        assert!(lots[0].measure(&AtomicBool::new(true)).is_none());
        // An id that is no number never becomes part of a path.
        let odd = place("one", "../71", apps.join("common/One"));
        assert!(kept_beside(&odd).is_empty());
        Ok(())
    }

    #[test]
    fn a_game_of_files_does_not_count_its_neighbours() -> Result<()> {
        let disk = tempfile::tempdir()?;
        let [game, disc, other] =
            ["Game.cue", "Game.bin", "Other.iso"].map(|name| disk.path().join(name));
        file(&game, 10)?;
        file(&disc, 2000)?;
        file(&other, 9999)?;
        let gone = disk.path().join("Gone.bin");
        let (lot, usage) =
            Lot::of_files(place("one", "x", game.clone()), &[game.clone(), disc, gone])
                .context("not found")?;
        assert_eq!((usage.size, usage.files), (2010, 2));
        assert_eq!(lot.folder.file_name(), game.file_name());
        let gone = disk.path().join("Gone.iso");
        assert!(Lot::of_files(place("two", "y", gone.clone()), &[gone]).is_none());
        Ok(())
    }

    #[test]
    fn shared_and_nested_folders_are_counted_once() -> Result<()> {
        let disk = tempfile::tempdir()?;
        file(&disk.path().join("Outer/a"), 100)?;
        file(&disk.path().join("Outer/Inner/b"), 7)?;
        let lots = lots(vec![
            place("outer", "", disk.path().join("Outer")),
            place("same", "", disk.path().join("outer/")),
            place("inner", "", disk.path().join("Outer/Inner")),
            place("gone", "", disk.path().join("Gone")),
        ]);
        assert_eq!(lots.len(), 2);
        assert_eq!(lots[0].places.len(), 2);
        let sizes: Vec<u64> = (lots.iter())
            .filter_map(|lot| lot.measure(&AtomicBool::new(false)))
            .map(|usage| usage.size)
            .collect();
        assert_eq!(sizes, [100, 7]);
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn a_moved_game_is_counted_where_it_is_and_links_are_not_followed() -> Result<()> {
        let disk = tempfile::tempdir()?;
        let (old, new) = (disk.path().join("old"), disk.path().join("new/Game"));
        file(&new.join("game.bin"), 500)?;
        file(&disk.path().join("elsewhere/big.bin"), 9000)?;
        crate::game_setup::make_link(&old, &new)?;
        crate::game_setup::make_link(&new.join("link"), &disk.path().join("elsewhere"))?;
        let lots = lots(vec![place("game", "", old)]);
        assert!(lots[0].folder.ends_with("new/Game"));
        let usage = lots[0]
            .measure(&AtomicBool::new(false))
            .context("stopped")?;
        assert_eq!((usage.size, usage.files), (500, 1));
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn drives_have_a_size_and_a_whole_drive_is_no_game() -> Result<()> {
        assert!(lots(vec![place("all", "", "C:\\".into())]).is_empty());
        let disk = tempfile::tempdir()?;
        let lots = lots(vec![place("here", "", disk.path().into())]);
        let drives = drives(&lots);
        let here = (drives.iter())
            .find(|drive| drive.root == lots[0].drive)
            .context("the drive of the game is missing")?;
        assert!(here.total > here.free && here.free > 0);
        assert!(here.name.contains(':'));
        Ok(())
    }
}
