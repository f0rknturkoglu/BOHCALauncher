//! Looks into GOG Galaxy's database for games of EA, Ubisoft and Battle.net, once at the start and after
//! each scan of one of them.
use super::{JoinSet, Result, Task};
use bohca_connectors::{achievements::Galaxy, galaxy_library::SOURCES};
use bohca_core::{DiscoveredGame, Source};
use std::path::Path;

pub type Found = Vec<(Source, Vec<DiscoveredGame>)>;

pub(super) fn look(tasks: &mut JoinSet<Task>) {
    // The library of the person at this PC has no business in tests.
    if !cfg!(test) {
        tasks.spawn_blocking(|| Task::GalaxyLibrary(read()));
    }
}

fn read() -> Result<Found> {
    let folder = std::env::var_os("ProgramData");
    let Some(galaxy) = folder.and_then(|folder| Galaxy::find(Path::new(&folder))) else {
        return Ok(Vec::new());
    };
    (SOURCES.into_iter())
        .map(|source| Ok((source, galaxy.owned(source)?)))
        .collect()
}
