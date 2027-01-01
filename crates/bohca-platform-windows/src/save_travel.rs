//! Where saves of this PC belong on another one: people and folders have other names there.
use crate::save_places::{Folders, SavePlace, visit};
use anyhow::{Context, Result, ensure};
use bohca_core::{Game, LaunchTarget, t};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    path::{Component, Path, PathBuf},
    time::UNIX_EPOCH,
};

/// The folder of the game itself, followed by the store it is from.
const GAME: &str = "game:";

/// A folder without what only this PC calls that way.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedPlace {
    /// Such as `documents`.
    pub root: String,
    /// The folders below it, with `/` between them.
    pub inside: String,
}

/// What the files are, to compare them without having them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Contents {
    pub digest: String,
    /// When one of them was last written.
    pub changed_at: i64,
}

impl SharedPlace {
    pub fn of(folder: &Path, game: &Game) -> Option<Self> {
        Self::among(folder, &roots(game, &Folders::of_this_pc()?))
    }

    fn among(folder: &Path, roots: &[(String, PathBuf)]) -> Option<Self> {
        let words = |path: &Path| -> Vec<String> {
            path.components()
                .filter(|c| *c != Component::RootDir)
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect()
        };
        let folder = words(folder);
        // The deepest folder says most: AppData is also in the person's own folder.
        let (length, name) = roots
            .iter()
            .filter_map(|(name, root)| {
                let root = words(root);
                let fits = !root.is_empty()
                    && root.len() <= folder.len()
                    && (root.iter().zip(&folder)).all(|(a, b)| a.eq_ignore_ascii_case(b));
                fits.then_some((root.len(), name))
            })
            .rev()
            .max_by_key(|(length, _)| *length)?;
        Some(Self {
            root: name.clone(),
            inside: folder[length..].join("/"),
        })
    }

    /// The same folder on this PC. It does not have to exist yet.
    pub fn here(&self, game: &Game) -> Result<PathBuf> {
        let folders = Folders::of_this_pc().context(t!("pc_sync.no_place_for_saves"))?;
        self.here_among(&roots(game, &folders))
    }

    fn here_among(&self, roots: &[(String, PathBuf)]) -> Result<PathBuf> {
        let inside = plain_path(&self.inside)?;
        let of_game = self.root.starts_with(GAME);
        let mut fitting = roots.iter().filter(|(name, _)| {
            // Another store puts the game elsewhere, but the same way inside.
            *name == self.root || (of_game && name.starts_with(GAME))
        });
        let exact = fitting.clone().find(|(name, _)| *name == self.root);
        let (_, root) = exact.or_else(|| fitting.next()).with_context(|| {
            if of_game {
                t!("pc_sync.install_the_game_first")
            } else {
                t!("pc_sync.no_place_for_saves")
            }
        })?;
        Ok(root.join(inside))
    }
}

/// Only names, so that nothing gets outside the folder it is for.
pub fn plain_path(path: &str) -> Result<PathBuf> {
    let made: PathBuf = path.split('/').filter(|part| !part.is_empty()).collect();
    let plain = made.components().all(|part| match part {
        Component::Normal(name) => {
            let name = name.to_string_lossy();
            !name.contains([':', '\\']) && !name.ends_with(['.', ' '])
        }
        _ => false,
    });
    ensure!(plain, t!("pc_sync.damaged_file"));
    Ok(made)
}

fn roots(game: &Game, folders: &Folders) -> Vec<(String, PathBuf)> {
    let mut roots = Vec::new();
    for record in &game.records {
        for folder in &record.installations {
            roots.push((format!("{GAME}{}", record.source.key()), folder.clone()));
        }
    }
    for profile in &game.profiles {
        // Saves of an emulator that has everything beside it.
        if let LaunchTarget::Emulated {
            emulator, program, ..
        } = &profile.target
            && let Some(folder) = program.parent()
        {
            roots.push((format!("emulator_{}", emulator.key()), folder.to_path_buf()));
        }
    }
    roots.extend(
        folders
            .steam
            .iter()
            .map(|root| ("steam".into(), root.clone())),
    );
    let home = &folders.home;
    roots.extend(
        [
            ("documents", folders.documents.clone()),
            ("saved_games", home.join("Saved Games")),
            ("roaming", folders.roaming.clone()),
            ("local", folders.local.clone()),
            ("local_low", home.join("AppData").join("LocalLow")),
            ("public", folders.public.clone()),
            ("program_data", folders.program_data.clone()),
            ("home", home.clone()),
        ]
        .map(|(name, folder)| (name.to_owned(), folder)),
    );
    roots.retain(|(_, folder)| !folder.as_os_str().is_empty());
    roots
}

/// Reads all files of the places. Nothing if a place only makes sense on this PC.
pub fn contents(places: &[SavePlace], game: &Game) -> Result<Option<Contents>> {
    let mut list = Vec::new();
    let mut changed_at = 0;
    for place in places {
        let Some(shared) = SharedPlace::of(&place.folder, game) else {
            return Ok(None);
        };
        visit(place, &mut |inside, _| {
            let mut file = File::open(place.folder.join(inside))?;
            changed_at = changed_at.max(written_at(&file));
            let mut hash = Sha256::new();
            std::io::copy(&mut file, &mut hash)?;
            list.push(entry(&shared, inside, &hash.finalize()));
            Ok(true)
        })?;
    }
    Ok(Some(Contents {
        digest: digest(list),
        changed_at,
    }))
}

pub fn written_at(file: &File) -> i64 {
    file.metadata()
        .and_then(|about| about.modified())
        .ok()
        .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |at| at.as_secs() as i64)
}

/// One file, for `digest`.
pub fn entry(place: &SharedPlace, inside: &Path, hash: &[u8]) -> String {
    // The same file lies in the game's folder whichever store that is from.
    let root = place.root.split(':').next().unwrap_or_default();
    let path = inside.to_string_lossy().replace('\\', "/");
    let hash: String = hash.iter().map(|b| format!("{b:02x}")).collect();
    format!("{root}/{}/{path}\n{hash}\n", place.inside).to_lowercase()
}

pub fn digest(mut entries: Vec<String>) -> String {
    entries.sort();
    let hash = Sha256::digest(entries.concat());
    hash.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roots_of(name: &str, game: &str) -> Vec<(String, PathBuf)> {
        let home = PathBuf::from(format!("C:\\Users\\{name}"));
        vec![
            ("game:steam".into(), PathBuf::from(game)),
            ("documents".into(), home.join("OneDrive").join("Documents")),
            ("local".into(), home.join("AppData").join("Local")),
            ("home".into(), home),
        ]
    }

    #[test]
    fn a_place_is_found_under_another_name_and_drive() -> Result<()> {
        let ada = roots_of("Ada", "D:\\Games\\Tower");
        let bob = roots_of("bob", "E:\\Steam\\Tower");
        for (from, to) in [
            (
                "c:\\users\\ada\\OneDrive\\Documents\\My Games\\Tower",
                "C:\\Users\\bob\\OneDrive\\Documents\\My Games\\Tower",
            ),
            (
                "C:\\Users\\Ada\\AppData\\Local\\Tower\\Saved",
                "C:\\Users\\bob\\AppData\\Local\\Tower\\Saved",
            ),
            ("C:\\Users\\Ada\\.tower", "C:\\Users\\bob\\.tower"),
            ("D:\\Games\\Tower\\save", "E:\\Steam\\Tower\\save"),
        ] {
            let place = SharedPlace::among(Path::new(from), &ada).context("place")?;
            assert_eq!(place.here_among(&bob)?, Path::new(to));
        }
        assert_eq!(SharedPlace::among(Path::new("F:\\Saves"), &ada), None);
        // The game may be from another store there, but it has to be there.
        let place = SharedPlace {
            root: "game:gog".into(),
            inside: "save".into(),
        };
        assert_eq!(place.here_among(&bob)?, Path::new("E:\\Steam\\Tower\\save"));
        assert!(place.here_among(&bob[1..]).is_err());
        Ok(())
    }

    #[test]
    fn paths_that_lead_elsewhere_are_refused() -> Result<()> {
        assert_eq!(plain_path("a/b c.sav")?, Path::new("a").join("b c.sav"));
        for bad in [
            "../a",
            "a/../../b",
            "C:/a",
            "a:stream",
            "a\\..\\b",
            "a/b.",
            "./a",
        ] {
            assert!(plain_path(bad).is_err(), "{bad}");
        }
        Ok(())
    }
}
