//! Tells a folder that was deleted from one whose drive is not connected.
use crate::t;
use std::path::{Component, Path, PathBuf, Prefix};

/// What cannot be reached right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Away {
    Drive(char),
    Network,
}

impl Away {
    pub fn label(self) -> String {
        match self {
            Self::Drive(letter) => t!("drives.not_connected", drive = letter),
            Self::Network => t!("drives.network_not_reached").into(),
        }
    }
}

/// What this path lies on, if that is away. A folder that leads to another drive lies there.
/// Asks Windows, and a network takes its time to answer.
pub fn away(path: &Path) -> Option<Away> {
    root_away(path).or_else(|| {
        (path.ancestors())
            .find_map(|folder| std::fs::read_link(folder).ok())
            .and_then(|target| root_away(&target))
    })
}

fn root_away(path: &Path) -> Option<Away> {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return None;
    };
    let (away, root) = match prefix.kind() {
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
            let letter = char::from(letter).to_ascii_uppercase();
            (Away::Drive(letter), PathBuf::from(format!("{letter}:\\")))
        }
        Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
            let mut root = PathBuf::from(r"\\");
            root.push(server);
            root.push(share);
            (Away::Network, root)
        }
        _ => return None,
    };
    (!root.exists()).then_some(away)
}

/// A letter without a drive, for tests.
#[doc(hidden)]
pub fn free_letter() -> Option<char> {
    // B was for a second floppy drive.
    ('B'..='Z')
        .rev()
        .find(|c| !Path::new(&format!("{c}:\\")).exists())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn a_deleted_folder_is_not_on_a_drive_that_is_away() {
        let here = std::env::temp_dir().join("bohca-was-never-here");
        assert_eq!(away(&here), None);
        if let Some(free) = free_letter() {
            let there = PathBuf::from(format!("{}:\\Games\\Boxes", free.to_ascii_lowercase()));
            assert_eq!(away(&there), Some(Away::Drive(free)));
        }
        assert_eq!(away(Path::new("Games")), None);
    }
}
