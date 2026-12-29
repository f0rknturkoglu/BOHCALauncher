//! Copies of a game's saves, and putting them back.
use crate::save_places::{SavePlace, visit};
use anyhow::{Context, Result, bail, ensure};
use bohca_core::{i18n::decimal, t};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    time::SystemTime,
};

const DESCRIPTION: &str = "snapshot.json";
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
}

impl SaveSnapshot {
    pub fn formatted_size(&self) -> String {
        format_size(self.total_bytes)
    }

    /// Where each part of the backup lies and where it belongs.
    fn parts(&self) -> Vec<(PathBuf, &Path)> {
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
    };
    make_backup(game_id, title, places, backups_root, why)
}

struct Why {
    chosen: bool,
    before_restore: bool,
}

fn make_backup(
    game_id: &str,
    title: &str,
    places: &[SavePlace],
    backups_root: &Path,
    why: Why,
) -> Result<SaveSnapshot> {
    let first = places
        .first()
        .context(t!("windows.there_are_no_saves_to_back"))?;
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
        source_dir: first.folder.clone(),
        folders: places.iter().map(|place| place.folder.clone()).collect(),
        before_restore: why.before_restore,
        chosen: why.chosen,
        from: None,
    };
    finish_backup(snapshot, backups_root, |target, snapshot| {
        fill(target, places, snapshot)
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

fn fill(target: &Path, places: &[SavePlace], snapshot: &mut SaveSnapshot) -> Result<()> {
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
    ensure!(
        snapshot.file_count > 0,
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
    let safety = if current.is_empty() {
        None
    } else {
        let why = Why {
            chosen: false,
            before_restore: true,
        };
        let copy = make_backup(
            &snapshot.game_id,
            &snapshot.title,
            &current,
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
    Ok(safety)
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
}
