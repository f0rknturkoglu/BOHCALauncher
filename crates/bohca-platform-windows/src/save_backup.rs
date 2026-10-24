//! Save game backup, snapshot discovery, and restoration manager.
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    time::SystemTime,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SaveSnapshot {
    pub id: String,
    pub game_id: String,
    pub title: String,
    pub timestamp: i64,
    pub file_count: usize,
    pub total_bytes: u64,
    pub source_dir: PathBuf,
    pub backup_dir: PathBuf,
}

impl SaveSnapshot {
    pub fn formatted_size(&self) -> String {
        if self.total_bytes < 1024 {
            format!("{} B", self.total_bytes)
        } else if self.total_bytes < 1024 * 1024 {
            format!("{:.1} KB", self.total_bytes as f64 / 1024.0)
        } else if self.total_bytes < 1024 * 1024 * 1024 {
            format!("{:.1} MB", self.total_bytes as f64 / (1024.0 * 1024.0))
        } else {
            format!(
                "{:.2} GB",
                self.total_bytes as f64 / (1024.0 * 1024.0 * 1024.0)
            )
        }
    }
}

/// Heuristically searches common Windows game save directories for a folder matching `title`.
pub fn detect_save_path(title: &str) -> Option<PathBuf> {
    let clean_title = title.trim();
    if clean_title.is_empty() {
        return None;
    }

    let user_profile = std::env::var_os("USERPROFILE").map(PathBuf::from)?;
    let local_app_data = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let app_data = std::env::var_os("APPDATA").map(PathBuf::from);

    // Common search locations
    let mut search_roots = vec![
        user_profile.join("Saved Games"),
        user_profile.join("Documents").join("My Games"),
        user_profile.join("Documents"),
    ];

    if let Some(lad) = local_app_data {
        search_roots.push(lad);
    }
    if let Some(ad) = app_data {
        search_roots.push(ad);
    }

    let normalized_title: String = clean_title
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ')
        .collect();

    for root in search_roots {
        if !root.is_dir() {
            continue;
        }

        // Direct exact match
        let candidate = root.join(clean_title);
        if candidate.is_dir() {
            return Some(candidate);
        }

        // Normalized match
        if !normalized_title.is_empty() {
            let candidate_norm = root.join(&normalized_title);
            if candidate_norm.is_dir() {
                return Some(candidate_norm);
            }
        }
    }

    None
}

/// Creates a new snapshot of `source_dir` under `backups_root/<game_id>/<snapshot_id>/`.
pub fn create_backup(
    game_id: &str,
    title: &str,
    source_dir: &Path,
    backups_root: &Path,
) -> Result<SaveSnapshot> {
    ensure!(source_dir.is_dir(), "Source save directory does not exist");

    let timestamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;

    let snapshot_id = format!("snap_{timestamp}");
    let game_backup_root = backups_root.join(game_id);
    let snapshot_dir = game_backup_root.join(&snapshot_id);
    let files_dir = snapshot_dir.join("files");

    std::fs::create_dir_all(&files_dir)
        .with_context(|| format!("Create directory: {}", files_dir.display()))?;

    let (file_count, total_bytes) = copy_recursive(source_dir, &files_dir)?;

    let snapshot = SaveSnapshot {
        id: snapshot_id,
        game_id: game_id.to_string(),
        title: title.to_string(),
        timestamp,
        file_count,
        total_bytes,
        source_dir: source_dir.to_path_buf(),
        backup_dir: snapshot_dir.clone(),
    };

    let meta_file = snapshot_dir.join("snapshot.json");
    let json_bytes =
        serde_json::to_vec_pretty(&snapshot).context("Serialize snapshot metadata to JSON")?;
    std::fs::write(&meta_file, json_bytes)
        .with_context(|| format!("Write {}", meta_file.display()))?;

    Ok(snapshot)
}

/// Lists all available save snapshots for a game, ordered from newest to oldest.
pub fn list_backups(game_id: &str, backups_root: &Path) -> Result<Vec<SaveSnapshot>> {
    let game_backup_root = backups_root.join(game_id);
    if !game_backup_root.is_dir() {
        return Ok(Vec::new());
    }

    let mut snapshots = Vec::new();
    let entries = std::fs::read_dir(&game_backup_root)
        .with_context(|| format!("Read directory: {}", game_backup_root.display()))?;

    for entry in entries.flatten() {
        let meta_file = entry.path().join("snapshot.json");
        if meta_file.is_file()
            && let Ok(bytes) = std::fs::read(&meta_file)
            && let Ok(snap) = serde_json::from_slice::<SaveSnapshot>(&bytes)
        {
            snapshots.push(snap);
        }
    }

    snapshots.sort_by_key(|a| std::cmp::Reverse(a.timestamp));
    Ok(snapshots)
}

/// Restores the snapshot's files over the original source directory.
pub fn restore_backup(snapshot: &SaveSnapshot) -> Result<()> {
    let files_dir = snapshot.backup_dir.join("files");
    ensure!(files_dir.is_dir(), "Backup files directory is missing");

    if !snapshot.source_dir.exists() {
        std::fs::create_dir_all(&snapshot.source_dir).with_context(|| {
            format!(
                "Create destination directory: {}",
                snapshot.source_dir.display()
            )
        })?;
    }

    copy_recursive(&files_dir, &snapshot.source_dir)?;
    Ok(())
}

/// Deletes a backup snapshot from disk.
pub fn delete_backup(snapshot: &SaveSnapshot) -> Result<()> {
    if snapshot.backup_dir.is_dir() {
        std::fs::remove_dir_all(&snapshot.backup_dir).with_context(|| {
            format!(
                "Remove snapshot directory: {}",
                snapshot.backup_dir.display()
            )
        })?;
    }
    Ok(())
}

fn copy_recursive(src: &Path, dst: &Path) -> Result<(usize, u64)> {
    let mut count = 0;
    let mut total_bytes = 0;

    if !dst.exists() {
        std::fs::create_dir_all(dst)?;
    }

    let entries = std::fs::read_dir(src)?;
    for entry in entries.flatten() {
        let path = entry.path();
        let target = dst.join(entry.file_name());

        if path.is_dir() {
            let (c, b) = copy_recursive(&path, &target)?;
            count += c;
            total_bytes += b;
        } else if path.is_file() {
            let bytes = std::fs::copy(&path, &target)
                .with_context(|| format!("Copy {} to {}", path.display(), target.display()))?;
            count += 1;
            total_bytes += bytes;
        }
    }

    Ok((count, total_bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_backup_and_restore_roundtrip() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let save_dir = temp.path().join("OriginalSave");
        let backups_root = temp.path().join("Backups");
        let restore_target = temp.path().join("RestoredSave");

        std::fs::create_dir_all(&save_dir)?;
        std::fs::write(save_dir.join("save1.dat"), b"SAVEGAME_DATA_CHUNK")?;
        std::fs::write(save_dir.join("profile.bin"), b"PLAYER_PROFILE_BYTES")?;

        let snapshot = create_backup("game_123", "Epic RPG", &save_dir, &backups_root)?;
        assert_eq!(snapshot.file_count, 2);
        assert_eq!(snapshot.total_bytes, 39);

        let list = list_backups("game_123", &backups_root)?;
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, snapshot.id);

        let mut restore_snap = snapshot.clone();
        restore_snap.source_dir = restore_target.clone();
        restore_backup(&restore_snap)?;

        assert_eq!(
            std::fs::read(restore_target.join("save1.dat"))?,
            b"SAVEGAME_DATA_CHUNK"
        );
        assert_eq!(
            std::fs::read(restore_target.join("profile.bin"))?,
            b"PLAYER_PROFILE_BYTES"
        );

        delete_backup(&snapshot)?;
        let after_delete = list_backups("game_123", &backups_root)?;
        assert!(after_delete.is_empty());

        Ok(())
    }
}
