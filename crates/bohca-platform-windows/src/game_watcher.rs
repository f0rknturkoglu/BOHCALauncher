//! Notices library games that were started from a store, a shortcut or another launcher.
use crate::process_monitor::{game_folders, is_helper, process_ids, process_path};
use std::{
    collections::{BTreeSet, HashSet},
    path::PathBuf,
};

/// Every so many looks all processes are examined again, because Windows reuses their ids.
const FULL_LOOK_EVERY: u32 = 12;

/// Looks for processes that run from the folder of a known game. Between two looks only
/// new processes are examined, which keeps the watcher cheap enough to run all day.
#[derive(Debug, Default)]
pub struct GameWatcher {
    known: Vec<(String, PathBuf)>,
    folders: Vec<(String, String)>,
    unrelated: HashSet<u32>,
    previous: BTreeSet<String>,
    looks: u32,
}

impl GameWatcher {
    /// Replaces the watched games; each entry is a game id and one of its folders.
    pub fn watch(&mut self, games: Vec<(String, PathBuf)>) {
        if games == self.known {
            return;
        }
        self.folders = games
            .iter()
            .flat_map(|(game, folder)| {
                game_folders(std::slice::from_ref(folder))
                    .into_iter()
                    .map(move |prefix| (prefix, game.clone()))
            })
            .collect();
        self.known = games;
        self.unrelated.clear();
    }

    /// Games seen both now and at the previous look, so a brief helper is not a game.
    pub fn look(&mut self) -> Vec<String> {
        if self.folders.is_empty() {
            self.previous.clear();
            return Vec::new();
        }
        self.looks = self.looks.wrapping_add(1);
        if self.looks.is_multiple_of(FULL_LOOK_EVERY) {
            self.unrelated.clear();
        }
        let ids = process_ids();
        let mut unrelated = HashSet::with_capacity(ids.len());
        let mut running = BTreeSet::new();
        for pid in ids {
            if self.unrelated.contains(&pid) {
                unrelated.insert(pid);
                continue;
            }
            let path = process_path(pid);
            match path.as_deref().and_then(|p| owner(p, &self.folders)) {
                Some(game) => {
                    running.insert(game.to_owned());
                }
                None => {
                    unrelated.insert(pid);
                }
            }
        }
        self.unrelated = unrelated;
        let confirmed = running.intersection(&self.previous).cloned().collect();
        self.previous = running;
        confirmed
    }
}

/// The game whose folder holds an executable. The innermost folder wins; a folder shared
/// by several games says nothing about which of them is running, so nobody gets the time.
fn owner<'a>(executable: &str, folders: &'a [(String, String)]) -> Option<&'a str> {
    let path = executable.to_lowercase();
    let path = path.strip_prefix(r"\\?\").unwrap_or(&path);
    if is_helper(path) {
        return None;
    }
    let mut best: Option<(&str, &str)> = None;
    let mut shared = false;
    for (prefix, game) in folders {
        if !path.starts_with(prefix.as_str()) {
            continue;
        }
        match best {
            Some((held, _)) if held.len() > prefix.len() => {}
            Some((held, other)) if held.len() == prefix.len() => shared |= other != game,
            _ => {
                best = Some((prefix, game));
                shared = false;
            }
        }
    }
    best.filter(|_| !shared).map(|(_, game)| game)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folders(entries: &[(&str, &str)]) -> Vec<(String, String)> {
        entries
            .iter()
            .map(|(folder, game)| ((*folder).to_owned(), (*game).to_owned()))
            .collect()
    }

    #[test]
    fn the_innermost_folder_decides_and_shared_folders_do_not() {
        let known = folders(&[
            (r"d:\games\collection\", "collection"),
            (r"d:\games\collection\two\", "two"),
            (r"d:\steam\common\half-life\", "half-life"),
            (r"d:\steam\common\half-life\", "counter-strike"),
        ]);
        assert_eq!(
            owner(r"D:\Games\Collection\Two\bin\two.exe", &known),
            Some("two")
        );
        assert_eq!(
            owner(r"D:\Games\Collection\start.exe", &known),
            Some("collection")
        );
        assert_eq!(owner(r"D:\Steam\common\Half-Life\hl.exe", &known), None);
        assert_eq!(owner(r"D:\Games\Other\game.exe", &known), None);
        assert_eq!(
            owner(r"D:\Games\Collection\UnityCrashHandler64.exe", &known),
            None
        );
    }

    #[test]
    fn the_same_game_may_list_a_folder_twice() {
        let known = folders(&[(r"d:\games\a\", "a"), (r"d:\games\a\", "a")]);
        assert_eq!(owner(r"D:\Games\A\a.exe", &known), Some("a"));
    }

    #[cfg(windows)]
    #[test]
    fn a_real_process_is_reported_from_the_second_look_until_it_ends() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let system = PathBuf::from(std::env::var("SystemRoot")?).join("System32");
        let game = dir.path().join("game.exe");
        std::fs::copy(system.join("PING.EXE"), &game)?;
        let mut watcher = GameWatcher::default();
        watcher.watch(vec![("game".into(), dir.path().to_path_buf())]);
        assert!(watcher.look().is_empty());
        let mut child = std::process::Command::new(&game)
            .args(["-n", "20", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()?;
        let seen = (watcher.look(), watcher.look(), watcher.look());
        child.kill()?;
        child.wait()?;
        assert!(seen.0.is_empty());
        assert_eq!(seen.1, ["game"]);
        assert_eq!(seen.2, ["game"]);
        assert!(watcher.look().is_empty());
        Ok(())
    }
}
