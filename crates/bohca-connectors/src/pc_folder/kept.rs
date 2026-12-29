//! What a PC remembers about sharing.
use anyhow::{Context, Result};
use bohca_core::pc_sync::{Pc, SharedSaves};
use serde::{Deserialize, Serialize};
use std::{
    io::Write,
    path::{Path, PathBuf},
};

/// Kept beside the database, not in it: a library that is copied to another PC must not make
/// that one pretend to be this one.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub pc: Pc,
    /// The shared folder and its id.
    pub folder: Option<(PathBuf, String)>,
    /// Whether saves are shared as well.
    pub saves: bool,
    pub synced_at: Option<i64>,
    /// What was written last, to see whether it changed.
    pub written: String,
    pub my_saves: Vec<SharedSaves>,
}

impl Kept {
    pub fn read(file: &Path, pc_name: &str) -> Self {
        let mut kept: Self = std::fs::read(file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        // A data folder that was copied to another PC is that PC's.
        if kept.pc.id.is_empty() || kept.pc.name != pc_name {
            kept.pc = Pc {
                id: uuid::Uuid::new_v4().to_string(),
                name: pc_name.to_owned(),
            };
            kept.written.clear();
            kept.my_saves.clear();
        }
        kept
    }

    pub fn write(&self, file: &Path) -> Result<()> {
        let folder = file.parent().context("folder")?;
        let mut new = tempfile::NamedTempFile::new_in(folder)?;
        new.write_all(&serde_json::to_vec(self)?)?;
        new.persist(file)?;
        Ok(())
    }
}
