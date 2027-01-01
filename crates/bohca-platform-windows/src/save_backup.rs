//! Copies of a game's saves, and putting them back.
use crate::{
    save_places::{SavePlace, visit},
    save_registry::{self, RegistryTree},
};
use anyhow::{Context, Result, bail, ensure};
use bohca_core::{i18n::decimal, t};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    time::SystemTime,
};

const DESCRIPTION: &str = "snapshot.json";
const REGISTRY_FILE: &str = "registry.json";
/// A copy that is still being made, or was cut off. Never offered for restoring.
const UNFINISHED: &str = ".unfinished-";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SaveSnapshot {
    pub id: String,
    pub game_id: String,
    pub title: String,
    pub timestamp: i64,
    pub file_count: usize,
    pub total_bytes: u64,
    /// The first folder; the only one in backups made before 0.7.
    pub source_dir: PathBuf,
    pub backup_dir: PathBuf,
    /// Folders the copies `files/0`, `files/1`… came from. Empty in backups made before 0.7,
    /// which keep the content of `source_dir` directly in `files`.
    #[serde(default)]
    pub folders: Vec<PathBuf>,
    /// Made by BOHCA just before restoring another backup.
    #[serde(default)]
    pub before_restore: bool,
    /// The user picked the folder, so it is used again next time.
    #[serde(default)]
    pub chosen: bool,
    /// The name of the PC these saves are from, if not this one.
    #[serde(default)]
    pub from: Option<String>,
    /// Exported Windows registry keys stored in `registry.json`.
    #[serde(default)]
    pub registry_keys: Vec<String>,
    /// Number of registry values stored in `registry.json`.
    #[serde(default)]
    pub registry_entries: usize,
    /// Created automatically after a play session ended.
    #[serde(default)]
    pub automatic: bool,
    /// Created automatically while the game was still running.
    #[serde(default)]
    pub while_playing: bool,
    /// What the person calls it.
    #[serde(default)]
    pub name: Option<String>,
    /// Is never deleted, not even by hand, until the person takes the pin off.
    #[serde(default)]
    pub pinned: bool,
}

/// How a backup came to be.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Made {
    #[default]
    ByHand,
    AfterPlaying,
    WhilePlaying,
}

impl SaveSnapshot {
    /// The person wants to keep this one.
    pub fn is_kept(&self) -> bool {
        self.pinned || self.name.is_some()
    }

    pub fn formatted_size(&self) -> String {
        format_size(self.total_bytes)
    }

    /// Where each part of the backup lies and where it belongs.
    fn parts(&self) -> Vec<(PathBuf, &Path)> {
        if self.file_count == 0 && self.folders.is_empty() {
            return Vec::new();
        }
        let files = self.backup_dir.join("files");
        if self.folders.is_empty() {
            return vec![(files, &self.source_dir)];
        }
        self.folders
            .iter()
            .enumerate()
            .map(|(index, folder)| (files.join(index.to_string()), folder.as_path()))
            .collect()
    }
}

pub fn format_size(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    let size = bytes as f64;
    if size < KIB {
        format!("{bytes} B")
    } else if size < KIB * KIB {
        format!("{} KB", decimal(size / KIB, 1))
    } else if size < KIB * KIB * KIB {
        format!("{} MB", decimal(size / (KIB * KIB), 1))
    } else {
        format!("{} GB", decimal(size / (KIB * KIB * KIB), 2))
    }
}

/// Copies `places` into a new backup. It either becomes complete or leaves nothing behind.
pub fn create_backup(
    game_id: &str,
    title: &str,
    places: &[SavePlace],
    chosen: bool,
    backups_root: &Path,
) -> Result<SaveSnapshot> {
    let why = Why {
        chosen,
        before_restore: false,
        made: Made::ByHand,
    };
    make_backup(game_id, title, places, &[], backups_root, why)
}

/// Copies `places` and/or `registry_keys` into a new backup.
pub fn create_backup_with(
    game_id: &str,
    title: &str,
    places: &[SavePlace],
    registry_keys: &[String],
    chosen: bool,
    made: Made,
    backups_root: &Path,
) -> Result<SaveSnapshot> {
    let why = Why {
        chosen,
        before_restore: false,
        made,
    };
    make_backup(game_id, title, places, registry_keys, backups_root, why)
}

struct Why {
    chosen: bool,
    before_restore: bool,
    made: Made,
}

fn make_backup(
    game_id: &str,
    title: &str,
    places: &[SavePlace],
    registry_keys: &[String],
    backups_root: &Path,
    why: Why,
) -> Result<SaveSnapshot> {
    ensure!(
        !places.is_empty() || !registry_keys.is_empty(),
        t!("windows.there_are_no_saves_to_back")
    );
    for place in places {
        ensure!(
            place.folder.is_dir(),
            t!(
                "windows.save_folder_does_not_exist",
                folder = place.folder.display()
            )
        );
        ensure!(
            !is_inside(backups_root, &place.folder),
            t!(
                "windows.the_save_folder_contains_bohcas_own",
                folder = place.folder.display()
            )
        );
    }
    let snapshot = SaveSnapshot {
        id: String::new(),
        backup_dir: PathBuf::new(),
        game_id: game_id.into(),
        title: title.into(),
        timestamp: now(),
        file_count: 0,
        total_bytes: 0,
        source_dir: places.first().map(|p| p.folder.clone()).unwrap_or_default(),
        folders: places.iter().map(|place| place.folder.clone()).collect(),
        before_restore: why.before_restore,
        chosen: why.chosen,
        from: None,
        registry_keys: Vec::new(),
        registry_entries: 0,
        automatic: why.made != Made::ByHand,
        while_playing: why.made == Made::WhilePlaying,
        name: None,
        pinned: false,
    };
    finish_backup(snapshot, backups_root, |target, snapshot| {
        fill(target, places, registry_keys, snapshot)
    })
}

/// Saves that another PC made.
pub struct Received<'a> {
    pub game_id: &'a str,
    pub title: &'a str,
    pub from: &'a str,
    pub made_at: i64,
    /// Where each part belongs on this PC.
    pub folders: Vec<PathBuf>,
}

/// Puts saves of another PC among the backups, where they can be restored like any other.
/// `write` puts the files of each part into a folder with its number and tells how many files
/// and bytes that were.
pub fn receive_backup(
    saves: Received,
    backups_root: &Path,
    write: impl FnOnce(&Path) -> Result<(usize, u64)>,
) -> Result<SaveSnapshot> {
    let first = saves
        .folders
        .first()
        .context(t!("windows.there_are_no_saves_to_back"))?;
    let snapshot = SaveSnapshot {
        id: String::new(),
        backup_dir: PathBuf::new(),
        game_id: saves.game_id.into(),
        title: saves.title.into(),
        timestamp: saves.made_at,
        file_count: 0,
        total_bytes: 0,
        source_dir: first.clone(),
        folders: saves.folders.clone(),
        before_restore: false,
        chosen: false,
        from: Some(saves.from.into()),
        registry_keys: Vec::new(),
        registry_entries: 0,
        automatic: false,
        while_playing: false,
        name: None,
        pinned: false,
    };
    finish_backup(snapshot, backups_root, |target, snapshot| {
        let files = target.join("files");
        for index in 0..saves.folders.len() {
            std::fs::create_dir_all(files.join(index.to_string()))?;
        }
        (snapshot.file_count, snapshot.total_bytes) = write(&files)?;
        describe(target, snapshot)
    })
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

fn finish_backup(
    mut snapshot: SaveSnapshot,
    backups_root: &Path,
    fill: impl FnOnce(&Path, &mut SaveSnapshot) -> Result<()>,
) -> Result<SaveSnapshot> {
    let game_root = game_folder(backups_root, &snapshot.game_id)?;
    std::fs::create_dir_all(&game_root)
        .with_context(|| t!("windows.create_game_root", game_root = game_root.display()))?;
    let timestamp = now();
    let id = (0..1000)
        .map(|n| match n {
            0 => format!("snap_{timestamp}"),
            n => format!("snap_{timestamp}_{n}"),
        })
        .find(|id| !game_root.join(id).exists())
        .context(t!("windows.too_many_backups_were_made_at"))?;
    snapshot.backup_dir = game_root.join(&id);
    snapshot.id = id;
    let unfinished = game_root.join(format!("{UNFINISHED}{}", snapshot.id));
    let result = fill(&unfinished, &mut snapshot).and_then(|()| {
        std::fs::rename(&unfinished, &snapshot.backup_dir)
            .context(t!("windows.finish_the_save_backup"))
    });
    if let Err(error) = result {
        // Only what this call wrote; the saves themselves were just read.
        let _ = std::fs::remove_dir_all(&unfinished);
        return Err(error);
    }
    Ok(snapshot)
}

fn fill(
    target: &Path,
    places: &[SavePlace],
    registry_keys: &[String],
    snapshot: &mut SaveSnapshot,
) -> Result<()> {
    std::fs::create_dir_all(target)
        .with_context(|| t!("windows.create_folder", folder = target.display()))?;
    for (index, place) in places.iter().enumerate() {
        let part = target.join("files").join(index.to_string());
        std::fs::create_dir_all(&part)
            .with_context(|| t!("windows.create_part", part = part.display()))?;
        visit(place, &mut |inside, _| {
            snapshot.total_bytes += copy(&place.folder.join(inside), &part.join(inside))?;
            snapshot.file_count += 1;
            Ok(true)
        })
        .with_context(|| t!("windows.back_up_folder", folder = place.folder.display()))?;
    }
    let mut exported = Vec::new();
    for key in registry_keys {
        if let Some(tree) = save_registry::export_key(key)? {
            snapshot.registry_keys.push(tree.path.clone());
            exported.push(tree);
        }
    }
    if !exported.is_empty() {
        let (entries, bytes) = save_registry::count_entries(&exported);
        snapshot.registry_entries = entries;
        snapshot.total_bytes += bytes;
        let data = serde_json::to_vec_pretty(&exported)?;
        std::fs::write(target.join(REGISTRY_FILE), data)
            .context(t!("windows.describe_the_save_backup"))?;
    }
    ensure!(
        snapshot.file_count > 0 || snapshot.registry_entries > 0,
        t!("windows.the_save_folder_is_empty")
    );
    describe(target, snapshot)
}

fn describe(target: &Path, snapshot: &SaveSnapshot) -> Result<()> {
    let description = serde_json::to_vec_pretty(snapshot)?;
    std::fs::write(target.join(DESCRIPTION), description)
        .context(t!("windows.describe_the_save_backup"))
}

fn copy(from: &Path, to: &Path) -> Result<u64> {
    if let Some(folder) = to.parent() {
        std::fs::create_dir_all(folder)
            .with_context(|| t!("windows.create_folder", folder = folder.display()))?;
    }
    std::fs::copy(from, to).with_context(|| {
        t!(
            "windows.copy_from_to_to",
            from = from.display(),
            to = to.display()
        )
    })
}

/// Backups of a game, newest first.
pub fn list_backups(game_id: &str, backups_root: &Path) -> Result<Vec<SaveSnapshot>> {
    let game_root = game_folder(backups_root, game_id)?;
    if !game_root.is_dir() {
        return Ok(Vec::new());
    }
    let mut snapshots = Vec::new();
    for entry in std::fs::read_dir(&game_root)
        .with_context(|| t!("windows.read_game_root", game_root = game_root.display()))?
        .flatten()
    {
        if entry.file_name().to_string_lossy().starts_with(UNFINISHED) {
            continue;
        }
        if let Ok(bytes) = std::fs::read(entry.path().join(DESCRIPTION))
            && let Ok(mut snapshot) = serde_json::from_slice::<SaveSnapshot>(&bytes)
        {
            // Where it really is, not where the file claims: this folder can be deleted.
            snapshot.backup_dir = entry.path();
            snapshots.push(snapshot);
        }
    }
    snapshots.sort_by(|a, b| (b.timestamp, &b.id).cmp(&(a.timestamp, &a.id)));
    Ok(snapshots)
}

/// Puts the files of a backup back. What they would replace is backed up first; files that
/// the backup does not know stay. Returns that safety copy, if there was anything to copy.
pub fn restore_backup(
    snapshot: &SaveSnapshot,
    backups_root: &Path,
) -> Result<Option<SaveSnapshot>> {
    let parts = snapshot.parts();
    for (part, folder) in &parts {
        ensure!(
            part.is_dir(),
            t!("windows.the_backup_is_incomplete", part = part.display())
        );
        ensure!(
            folder.is_absolute(),
            t!("windows.the_backup_does_not_say_where")
        );
    }
    let reg_file = snapshot.backup_dir.join(REGISTRY_FILE);
    let trees: Vec<RegistryTree> = if reg_file.is_file() {
        let bytes = std::fs::read(&reg_file)?;
        serde_json::from_slice(&bytes)?
    } else {
        Vec::new()
    };
    let mut current = Vec::new();
    for (part, folder) in &parts {
        let mut only = Vec::new();
        visit(&whole(part), &mut |inside, _| {
            if folder.join(inside).is_file() {
                only.push(inside.to_string_lossy().into_owned());
            }
            Ok(true)
        })?;
        if !only.is_empty() {
            current.push(SavePlace {
                folder: folder.to_path_buf(),
                only,
            });
        }
    }
    let current_reg = save_registry::existing_keys(&snapshot.registry_keys);
    let safety = if current.is_empty() && current_reg.is_empty() {
        None
    } else {
        let why = Why {
            chosen: false,
            before_restore: true,
            made: Made::ByHand,
        };
        let copy = make_backup(
            &snapshot.game_id,
            &snapshot.title,
            &current,
            &current_reg,
            backups_root,
            why,
        );
        Some(copy.context(t!("windows.nothing_was_restored_because_the"))?)
    };
    for (part, folder) in &parts {
        visit(&whole(part), &mut |inside, _| {
            copy(&part.join(inside), &folder.join(inside))?;
            Ok(true)
        })?;
    }
    for tree in &trees {
        save_registry::import_tree(tree)?;
    }
    Ok(safety)
}

/// Gives a backup a name, or a pin that keeps it from being deleted.
pub fn mark_backup(
    snapshot: &SaveSnapshot,
    name: Option<String>,
    pinned: bool,
    backups_root: &Path,
) -> Result<()> {
    let listed = list_backups(&snapshot.game_id, backups_root)?;
    let mut marked = (listed.into_iter().find(|b| b.id == snapshot.id))
        .context(t!("windows.the_backup_is_gone"))?;
    marked.name = name
        .map(|name| name.trim().chars().take(80).collect::<String>())
        .filter(|name| !name.is_empty());
    marked.pinned = pinned;
    // Beside it first: without its description a backup is lost.
    let new = marked.backup_dir.join("snapshot.json.new");
    std::fs::write(&new, serde_json::to_vec_pretty(&marked)?)
        .and_then(|()| std::fs::rename(&new, marked.backup_dir.join(DESCRIPTION)))
        .context(t!("windows.describe_the_save_backup"))
}

/// Whether any of these files changed within this time: the game may be in the middle of it.
pub fn changed_within(places: &[SavePlace], time: std::time::Duration) -> Result<bool> {
    let mut fresh = false;
    for place in places {
        visit(place, &mut |inside, _| {
            let changed = std::fs::metadata(place.folder.join(inside))?.modified()?;
            // A time that lies ahead says nothing.
            fresh = changed.elapsed().is_ok_and(|past| past < time);
            Ok(!fresh)
        })?;
        if fresh {
            break;
        }
    }
    Ok(fresh)
}

/// Removes the oldest automatic backups beyond `keep`; those made while playing are counted
/// apart, or they would soon push out the others. Manual backups, named and pinned ones,
/// safety copies from before a restore and backups from other PCs are never removed.
pub fn prune_automatic_backups(game_id: &str, backups_root: &Path, keep: usize) -> Result<usize> {
    let list = list_backups(game_id, backups_root)?;
    let mut removed = 0usize;
    let mut seen = [0usize; 2];
    for snap in list {
        if !snap.automatic || snap.before_restore || snap.from.is_some() || snap.is_kept() {
            continue;
        }
        let seen = &mut seen[usize::from(snap.while_playing)];
        *seen += 1;
        if *seen > keep {
            delete_backup(&snap, backups_root)?;
            removed += 1;
        }
    }
    Ok(removed)
}

fn digest_places(places: &[SavePlace]) -> Result<Vec<u8>> {
    let mut hasher = Sha256::new();
    for (idx, place) in places.iter().enumerate() {
        let mut files = Vec::new();
        visit(place, &mut |inside, _| {
            files.push(inside.to_path_buf());
            Ok(true)
        })?;
        files.sort();
        hasher.update((idx as u64).to_le_bytes());
        for rel in files {
            let text = rel.to_string_lossy().replace('\\', "/");
            hasher.update((text.len() as u64).to_le_bytes());
            hasher.update(text.as_bytes());
            let bytes = std::fs::read(place.folder.join(&rel))?;
            hasher.update((bytes.len() as u64).to_le_bytes());
            hasher.update(&bytes);
        }
    }
    Ok(hasher.finalize().to_vec())
}

fn digest_snapshot_files(snapshot: &SaveSnapshot) -> Result<Vec<u8>> {
    let mut hasher = Sha256::new();
    for (idx, (part, _)) in snapshot.parts().into_iter().enumerate() {
        let mut files = Vec::new();
        visit(&whole(&part), &mut |inside, _| {
            files.push(inside.to_path_buf());
            Ok(true)
        })?;
        files.sort();
        hasher.update((idx as u64).to_le_bytes());
        for rel in files {
            let text = rel.to_string_lossy().replace('\\', "/");
            hasher.update((text.len() as u64).to_le_bytes());
            hasher.update(text.as_bytes());
            let bytes = std::fs::read(part.join(&rel))?;
            hasher.update((bytes.len() as u64).to_le_bytes());
            hasher.update(&bytes);
        }
    }
    Ok(hasher.finalize().to_vec())
}

/// Returns whether the live save files and registry keys are byte-identical to `latest`.
pub fn matches_latest_backup(
    places: &[SavePlace],
    registry_keys: &[String],
    latest: &SaveSnapshot,
) -> bool {
    if places.len() != latest.folders.len() && !(places.is_empty() && latest.file_count == 0) {
        return false;
    }
    if digest_places(places).ok() != digest_snapshot_files(latest).ok() {
        return false;
    }
    let reg_file = latest.backup_dir.join(REGISTRY_FILE);
    let saved_trees: Vec<RegistryTree> = if reg_file.is_file() {
        std::fs::read(&reg_file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let mut live_trees = Vec::new();
    for key in registry_keys {
        if let Ok(Some(tree)) = save_registry::export_key(key) {
            live_trees.push(tree);
        }
    }
    live_trees == saved_trees
}

fn whole(folder: &Path) -> SavePlace {
    SavePlace {
        folder: folder.to_path_buf(),
        only: vec![],
    }
}

/// Deletes one backup, and only if it lies among the backups.
pub fn delete_backup(snapshot: &SaveSnapshot, backups_root: &Path) -> Result<()> {
    let folder = game_folder(backups_root, &snapshot.game_id)?;
    ensure!(
        snapshot.backup_dir.parent() == Some(folder.as_path())
            && snapshot.backup_dir.join(DESCRIPTION).is_file(),
        t!(
            "windows.this_is_not_a_save_backup",
            backup_dir = snapshot.backup_dir.display()
        )
    );
    // What is on the disk counts, not what the list showed a while ago.
    let pinned = std::fs::read(snapshot.backup_dir.join(DESCRIPTION))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<SaveSnapshot>(&bytes).ok())
        .is_some_and(|now| now.pinned);
    ensure!(!pinned, t!("windows.the_backup_is_pinned"));
    std::fs::remove_dir_all(&snapshot.backup_dir).with_context(|| {
        t!(
            "windows.delete_backup_dir",
            backup_dir = snapshot.backup_dir.display()
        )
    })
}

fn game_folder(backups_root: &Path, game_id: &str) -> Result<PathBuf> {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    if game_id.is_empty() || !game_id.chars().all(plain) {
        bail!(t!("windows.invalid_game_id"));
    }
    Ok(backups_root.join(game_id))
}

fn is_inside(path: &Path, folder: &Path) -> bool {
    match (path.canonicalize(), folder.canonicalize()) {
        (Ok(path), Ok(folder)) => path.starts_with(folder),
        _ => path.starts_with(folder),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) -> Result<()> {
        std::fs::create_dir_all(path.parent().context("folder")?)?;
        Ok(std::fs::write(path, text)?)
    }

    #[test]
    fn saves_from_several_places_go_back_to_where_they_were() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let (saves, game) = (temp.path().join("Saves"), temp.path().join("Game"));
        let backups = temp.path().join("Backups");
        write(&saves.join("deep/one.sav"), "old one")?;
        write(&game.join("slot.sav"), "old slot")?;
        write(&game.join("game.exe"), "program")?;
        let places = [
            whole(&saves),
            SavePlace {
                folder: game.clone(),
                only: vec!["slot.sav".into()],
            },
        ];
        let first = create_backup("game-1", "Game", &places, false, &backups)?;
        assert_eq!((first.file_count, first.total_bytes), (2, 15));

        write(&saves.join("deep/one.sav"), "new one")?;
        write(&saves.join("later.sav"), "later")?;
        std::fs::remove_file(game.join("slot.sav"))?;
        let safety = restore_backup(&first, &backups)?.context("safety copy")?;
        let read = |path: PathBuf| std::fs::read_to_string(path);
        assert_eq!(read(saves.join("deep/one.sav"))?, "old one");
        assert_eq!(read(game.join("slot.sav"))?, "old slot");
        assert_eq!(
            read(saves.join("later.sav"))?,
            "later",
            "unknown files stay"
        );

        // The restore itself can be undone.
        assert!(safety.before_restore);
        assert_eq!(safety.file_count, 1);
        let listed = list_backups("game-1", &backups)?;
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].id, safety.id, "newest first");
        restore_backup(&safety, &backups)?;
        assert_eq!(read(saves.join("deep/one.sav"))?, "new one");

        delete_backup(&first, &backups)?;
        assert!(
            list_backups("game-1", &backups)?
                .iter()
                .all(|s| s.id != first.id)
        );
        assert!(saves.is_dir());
        Ok(())
    }

    #[test]
    fn named_and_pinned_backups_stay() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let (saves, backups) = (temp.path().join("Saves"), temp.path().join("Backups"));
        write(&saves.join("one.sav"), "one")?;
        let places = [whole(&saves)];
        let make = |made| create_backup_with("g", "Game", &places, &[], false, made, &backups);
        let (named, pinned) = (make(Made::AfterPlaying)?, make(Made::AfterPlaying)?);
        mark_backup(&named, Some("  Before the boss ".into()), false, &backups)?;
        mark_backup(&pinned, Some(" ".into()), true, &backups)?;
        for made in [Made::AfterPlaying, Made::WhilePlaying] {
            for _ in 0..3 {
                make(made)?;
            }
        }
        assert_eq!(prune_automatic_backups("g", &backups, 1)?, 4);
        let list = list_backups("g", &backups)?;
        assert_eq!(list.len(), 4);
        assert_eq!(list.iter().filter(|b| b.while_playing).count(), 1);
        let of = |id: &str| list.iter().find(|b| b.id == id).context("backup");
        assert_eq!(of(&named.id)?.name.as_deref(), Some("Before the boss"));
        assert_eq!(of(&pinned.id)?.name, None);
        assert!(delete_backup(&pinned, &backups).is_err());
        mark_backup(&pinned, None, false, &backups)?;
        delete_backup(&pinned, &backups)?;

        let second = std::time::Duration::from_secs(1);
        assert!(changed_within(&places, second * 60)?);
        std::thread::sleep(second / 10);
        assert!(!changed_within(&places, second / 20)?);
        Ok(())
    }

    #[test]
    fn backups_from_earlier_versions_can_be_restored() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let backups = temp.path().join("Backups");
        let saves = temp.path().join("Saves");
        let folder = backups.join("game-1").join("snap_1");
        write(&folder.join("files/a.sav"), "from 0.6")?;
        let old = serde_json::json!({
            "id": "snap_1", "game_id": "game-1", "title": "Game", "timestamp": 1,
            "file_count": 1, "total_bytes": 8, "source_dir": saves,
            "backup_dir": "C:/somewhere/else",
        });
        write(&folder.join(DESCRIPTION), &old.to_string())?;
        let listed = list_backups("game-1", &backups)?;
        assert_eq!(listed[0].backup_dir, folder);
        assert!(restore_backup(&listed[0], &backups)?.is_none());
        assert_eq!(std::fs::read_to_string(saves.join("a.sav"))?, "from 0.6");
        Ok(())
    }

    #[test]
    fn a_failed_backup_leaves_nothing_and_only_backups_are_deleted() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let backups = temp.path().join("Backups");
        let saves = temp.path().join("Saves");
        write(&saves.join("a.sav"), "a")?;
        let missing = SavePlace {
            folder: saves.clone(),
            only: vec!["a.sav".into(), "gone.sav".into()],
        };
        assert!(create_backup("game-1", "Game", &[missing], false, &backups).is_err());
        assert_eq!(std::fs::read_dir(backups.join("game-1"))?.count(), 0);
        assert!(create_backup("game-1", "Game", &[], false, &backups).is_err());
        assert!(create_backup("..", "Game", &[whole(&saves)], false, &backups).is_err());
        assert!(create_backup("game-1", "Game", &[whole(temp.path())], false, &backups).is_err());

        let mut forged = create_backup("game-1", "Game", &[whole(&saves)], false, &backups)?;
        forged.backup_dir = saves.clone();
        assert!(delete_backup(&forged, &backups).is_err());
        assert!(saves.join("a.sav").is_file());
        Ok(())
    }

    #[test]
    fn prune_keeps_only_newest_automatic_backups() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let backups = temp.path().join("Backups");
        let saves = temp.path().join("Saves");
        write(&saves.join("a.sav"), "v0")?;
        let manual = create_backup_with(
            "g",
            "Game",
            &[whole(&saves)],
            &[],
            false,
            Made::ByHand,
            &backups,
        )?;
        for n in 1..=5 {
            write(&saves.join("a.sav"), &format!("v{n}"))?;
            create_backup_with(
                "g",
                "Game",
                &[whole(&saves)],
                &[],
                false,
                Made::AfterPlaying,
                &backups,
            )?;
        }
        let safety = restore_backup(&manual, &backups)?.context("safety copy")?;
        let deleted = prune_automatic_backups("g", &backups, 3)?;
        assert_eq!(deleted, 2);
        let remaining = list_backups("g", &backups)?;
        assert!(remaining.iter().any(|s| s.id == manual.id));
        assert!(remaining.iter().any(|s| s.id == safety.id));
        assert_eq!(
            remaining
                .iter()
                .filter(|s| s.automatic && !s.before_restore)
                .count(),
            3
        );
        Ok(())
    }

    #[test]
    fn matches_latest_backup_detects_changes() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let backups = temp.path().join("Backups");
        let saves = temp.path().join("Saves");
        write(&saves.join("a.sav"), "same")?;
        let snap = create_backup("g", "Game", &[whole(&saves)], false, &backups)?;
        assert!(matches_latest_backup(&[whole(&saves)], &[], &snap));
        write(&saves.join("a.sav"), "changed")?;
        assert!(!matches_latest_backup(&[whole(&saves)], &[], &snap));
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn registry_only_backup_and_restore_round_trip() -> Result<()> {
        use winreg::{
            RegKey,
            enums::{HKEY_CURRENT_USER, KEY_ALL_ACCESS},
        };
        struct Guard(String);
        impl Drop for Guard {
            fn drop(&mut self) {
                let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(&self.0);
            }
        }
        let temp = tempfile::tempdir()?;
        let backups = temp.path().join("Backups");
        let subkey = format!(
            "Software\\BOHCA_Backup_Test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        );
        let full = format!("HKEY_CURRENT_USER\\{subkey}");
        let _guard = Guard(subkey.clone());
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (key, _) = hkcu.create_subkey_with_flags(&subkey, KEY_ALL_ACCESS)?;
        key.set_value("Stage", &7u32)?;

        let snap = create_backup_with(
            "reg-game",
            "Reg Game",
            &[],
            std::slice::from_ref(&full),
            false,
            Made::AfterPlaying,
            &backups,
        )?;
        assert_eq!(snap.registry_entries, 1);
        assert_eq!(snap.file_count, 0);
        assert!(matches_latest_backup(
            &[],
            std::slice::from_ref(&full),
            &snap
        ));

        key.set_value("Stage", &99u32)?;
        assert!(!matches_latest_backup(
            &[],
            std::slice::from_ref(&full),
            &snap
        ));
        let safety = restore_backup(&snap, &backups)?.context("expected safety copy")?;
        assert_eq!(safety.registry_entries, 1);
        let restored: u32 = hkcu.open_subkey(&subkey)?.get_value("Stage")?;
        assert_eq!(restored, 7);
        Ok(())
    }
}
