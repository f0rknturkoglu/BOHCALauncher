//! Copies of the library itself that BOHCA makes on its own, once a day.
use super::{Path, PathBuf, Result};
use bohca_database::Database;
use std::time::{Duration, Instant};

const EVERY: i64 = 24 * 60 * 60;
/// A week is long enough to notice that something went wrong.
const KEEP: usize = 7;
const START: &str = "library-";
const END: &str = ".sqlite3";

pub(super) struct Backups {
    database: PathBuf,
    folder: PathBuf,
    /// When the newest one was made; nothing until the folder was looked at.
    last: Option<i64>,
    looked: Option<Instant>,
}

/// The automatic ones in the folder, newest first, by the time in their names. Those that
/// the person or an update made have other names and are never touched.
pub fn list(folder: &Path) -> Vec<(i64, PathBuf)> {
    let Ok(files) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut found: Vec<_> = (files.flatten())
        .filter_map(|file| {
            let name = file.file_name();
            let at = (name.to_str()?.strip_prefix(START)?).strip_suffix(END)?;
            Some((at.parse().ok()?, file.path()))
        })
        .collect();
    found.sort_by(|a, b| b.cmp(a));
    found
}

impl Backups {
    pub(super) fn new(database: &Path, folder: &Path) -> Self {
        Self {
            database: database.to_owned(),
            folder: folder.to_owned(),
            last: None,
            looked: None,
        }
    }

    /// The copy to make now, if it is time for one.
    pub(super) fn due(&mut self, now: i64) -> Option<impl FnOnce() -> Result<()> + Send + use<>> {
        const LOOK_EVERY: Duration = Duration::from_secs(300);
        if (self.looked).is_some_and(|looked| looked.elapsed() < LOOK_EVERY) {
            return None;
        }
        self.looked = Some(Instant::now());
        let last = (self.last).or_else(|| list(&self.folder).first().map(|(at, _)| *at));
        // A clock that was set back must not stop them for good.
        if last.is_some_and(|last| (0..EVERY).contains(&(now - last))) {
            self.last = last;
            return None;
        }
        self.last = Some(now);
        let (database, folder) = (self.database.clone(), self.folder.clone());
        Some(move || make(&database, &folder, now))
    }
}

fn make(database: &Path, folder: &Path, now: i64) -> Result<()> {
    Database::copy(database, &folder.join(format!("{START}{now}{END}")))?;
    for (_, old) in list(folder).into_iter().skip(KEEP) {
        std::fs::remove_file(old)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context;

    #[test]
    fn one_a_day_and_only_the_last_seven_of_its_own() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let database = folder.path().join("library.sqlite3");
        let _open = Database::open(&database)?;
        let copies = folder.path().join("backups");
        std::fs::create_dir(&copies)?;
        std::fs::write(copies.join("bohca-5.sqlite3"), "by hand")?;
        for day in 1..=9 {
            let mut backups = Backups::new(&database, &copies);
            let make = backups.due(day * EVERY).context("a day has passed")?;
            make()?;
            let mut again = Backups::new(&database, &copies);
            assert!(again.due(day * EVERY + 60).is_none());
        }
        let left: Vec<_> = list(&copies)
            .into_iter()
            .map(|(at, _)| at / EVERY)
            .collect();
        assert_eq!(left, [9, 8, 7, 6, 5, 4, 3]);
        assert!(copies.join("bohca-5.sqlite3").exists());
        Database::validate_backup(&list(&copies)[0].1)?;
        Ok(())
    }
}
