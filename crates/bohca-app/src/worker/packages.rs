//! Packages such as Visual C++ that the installed games need and this PC does not have.
use super::{PathBuf, platform};
use bohca_core::{Game, LaunchTarget, Source};
use platform::why_not::{Runtime, missing_packages};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct MissingPackage {
    pub runtime: Runtime,
    /// The one that came along with a game.
    pub installer: Option<PathBuf>,
    pub games: Vec<String>,
}

pub(super) fn missing(games: &[Game]) -> Vec<MissingPackage> {
    let mut all: BTreeMap<Runtime, MissingPackage> = BTreeMap::new();
    for game in games {
        let folders: Vec<PathBuf> = (game.records.iter())
            .filter(|record| !matches!(record.source, Source::Manual | Source::Emulated))
            .flat_map(|record| record.installations.clone())
            .filter(|folder| folder.is_dir())
            .collect();
        let own = (game.profiles.iter()).find_map(|profile| match &profile.target {
            LaunchTarget::Executable { path, .. } if folders.is_empty() && path.is_file() => {
                Some(&profile.target)
            }
            _ => None,
        });
        if folders.is_empty() && own.is_none() {
            continue;
        }
        for (runtime, installer) in missing_packages(own, &folders) {
            let package = all.entry(runtime).or_insert_with(|| MissingPackage {
                runtime,
                installer: None,
                games: Vec::new(),
            });
            package.installer = package.installer.take().or(installer);
            // One program may be there for 32 and for 64 bits.
            if package.games.last() != Some(&game.title) {
                package.games.push(game.title.clone());
            }
        }
    }
    all.into_values().collect()
}
