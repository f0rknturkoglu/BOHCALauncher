//! Only unreferenced, old BOHCA-managed files in the flat cache may be evicted.
use anyhow::{Context, Result};
use bohca_core::t;
use bohca_core::{ArtworkKind, Uuid};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

#[derive(Clone, Debug, Default)]
pub struct CacheReport {
    pub bytes: u64,
    pub removed: u64,
    pub removed_bytes: u64,
    pub protected_bytes: u64,
}

fn managed(path: &Path) -> bool {
    if !matches!(
        path.extension().and_then(|v| v.to_str()),
        Some("png" | "original")
    ) {
        return false;
    }
    let Some(stem) = path.file_stem().and_then(|v| v.to_str()) else {
        return false;
    };
    if stem.len() < 73 {
        return false;
    }
    let Some(first) = stem.get(..36) else {
        return false;
    };
    let Some(last) = stem.get(stem.len() - 36..) else {
        return false;
    };
    let Some(middle) = stem.get(36..stem.len() - 36) else {
        return false;
    };
    Uuid::parse_str(first).is_ok()
        && Uuid::parse_str(last).is_ok()
        && (middle == "-"
            || ArtworkKind::ALL
                .iter()
                .any(|k| middle == format!("-{}-", k.key())))
}

pub fn clean(
    root: &Path,
    references: &HashSet<PathBuf>,
    quota: u64,
    remove_unused: bool,
) -> Result<CacheReport> {
    if !root.exists() {
        return Ok(CacheReport::default());
    }
    let root = root
        .canonicalize()
        .context(t!("metadata.resolve_owned_artwork_cache"))?;
    let references: HashSet<_> = references
        .iter()
        .filter_map(|p| p.canonicalize().ok())
        .collect();
    let mut report = CacheReport::default();
    let mut candidates = vec![];
    for entry in std::fs::read_dir(&root)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() || !managed(&entry.path()) {
            continue;
        }
        let metadata = entry.metadata()?;
        report.bytes = report.bytes.saturating_add(metadata.len());
        if references.contains(&entry.path()) {
            report.protected_bytes = report.protected_bytes.saturating_add(metadata.len());
            continue;
        }
        let modified = metadata.modified()?;
        if SystemTime::now()
            .duration_since(modified)
            .unwrap_or_default()
            >= Duration::from_secs(300)
        {
            candidates.push((modified, entry.path(), metadata.len()));
        }
    }
    candidates.sort_by_key(|v| v.0);
    for (_, path, size) in candidates {
        if !remove_unused && report.bytes <= quota {
            break;
        }
        // Non-recursive deletion of a validated BOHCA filename directly in the owned root.
        std::fs::remove_file(&path).context(t!("metadata.remove_unused_cached_artwork"))?;
        report.bytes = report.bytes.saturating_sub(size);
        report.removed += 1;
        report.removed_bytes = report.removed_bytes.saturating_add(size);
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quota_cleanup_preserves_selected_unmanaged_and_recent_files() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let key = Uuid::new_v4();
        let selected = dir
            .path()
            .join(format!("{key}-grid-{}.png", Uuid::new_v4()));
        let old = dir
            .path()
            .join(format!("{key}-hero-{}.original", Uuid::new_v4()));
        let recent = dir
            .path()
            .join(format!("{key}-icon-{}.png", Uuid::new_v4()));
        let unrelated = dir.path().join("user-file.png");
        for path in [&selected, &old, &recent, &unrelated] {
            std::fs::write(path, [1u8; 32])?;
        }
        let old_time = SystemTime::now() - Duration::from_secs(600);
        for path in [&selected, &old, &unrelated] {
            std::fs::File::options()
                .write(true)
                .open(path)?
                .set_times(std::fs::FileTimes::new().set_modified(old_time))?;
        }
        let report = clean(dir.path(), &HashSet::from([selected.clone()]), 0, true)?;
        assert_eq!(report.removed, 1);
        assert!(!old.exists());
        assert!(selected.exists() && recent.exists() && unrelated.exists());
        assert_eq!(report.protected_bytes, 32);
        assert_eq!(report.bytes, 64);
        Ok(())
    }
}
