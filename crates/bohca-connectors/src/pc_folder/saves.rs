//! Saves in the shared folder. A file holds a list of the files and then all their contents.
use super::{Kind, Opening, PcFolder, SAVES};
use anyhow::{Context, Result, ensure};
use bohca_core::{
    Game,
    pc_sync::{FORMAT, SharedSaves},
    t,
};
use bohca_platform_windows::{
    self as platform, Received, SavePlace, SaveSnapshot,
    save_places::visit,
    save_travel::{SharedPlace, digest, entry, plain_path, written_at},
};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{BufReader, BufWriter, Read, Write},
    path::Path,
    time::{Duration, UNIX_EPOCH},
};

/// Larger ones would fill a cloud drive after a few evenings.
const LARGEST: u64 = 1024 * 1024 * 1024;
const MOST_FILES: usize = 100_000;
const LONGEST_LIST: u32 = 64 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct List {
    format: u32,
    places: Vec<SharedPlace>,
    files: Vec<Packed>,
}

#[derive(Serialize, Deserialize)]
struct Packed {
    place: usize,
    path: String,
    bytes: u64,
    changed_at: i64,
}

/// Puts the saves of a game into the folder. `copies` are the names other PCs know it by.
pub fn pack(
    folder: &PcFolder,
    game: &Game,
    copies: Vec<String>,
    places: &[SavePlace],
    now: i64,
) -> Result<SharedSaves> {
    folder.is_there()?;
    let mut list = List {
        format: FORMAT,
        places: Vec::new(),
        files: Vec::new(),
    };
    let mut open = Vec::new();
    let mut total = 0;
    for (index, place) in places.iter().enumerate() {
        let shared = SharedPlace::of(&place.folder, game);
        (list.places).push(shared.context(t!("pc_sync.saves_only_make_sense_here"))?);
        visit(place, &mut |inside, bytes| {
            total += bytes;
            ensure!(
                total <= LARGEST && list.files.len() < MOST_FILES,
                t!("pc_sync.saves_too_large")
            );
            let path = place.folder.join(inside);
            list.files.push(Packed {
                place: index,
                path: inside.to_string_lossy().replace('\\', "/"),
                bytes,
                changed_at: written_at(&File::open(&path)?),
            });
            open.push(path);
            Ok(true)
        })?;
    }
    ensure!(!open.is_empty(), t!("windows.the_save_folder_is_empty"));
    let id = uuid::Uuid::new_v4().to_string();
    let mut entries = Vec::new();
    folder.write(&folder.file(SAVES, &id)?, Kind::Saves, |to| {
        let mut to = GzEncoder::new(to, Compression::default());
        let json = serde_json::to_vec(&list)?;
        to.write_all(&u32::try_from(json.len())?.to_be_bytes())?;
        to.write_all(&json)?;
        for (packed, path) in list.files.iter().zip(&open) {
            let mut both = Both(&mut to, Sha256::new());
            let copied = std::io::copy(&mut File::open(path)?.take(packed.bytes), &mut both)?;
            // The game is still writing.
            ensure!(
                copied == packed.bytes,
                t!("pc_sync.saves_changed_meanwhile")
            );
            let place = &list.places[packed.place];
            entries.push(entry(place, Path::new(&packed.path), &both.1.finalize()));
        }
        Ok(to.finish().map(drop)?)
    })?;
    Ok(SharedSaves {
        file: id,
        copies,
        title: game.title.clone(),
        made_at: now,
        changed_at: list.files.iter().map(|f| f.changed_at).max().unwrap_or(0),
        files: list.files.len(),
        bytes: total,
        digest: digest(entries),
    })
}

struct Both<'a, W: Write>(&'a mut W, Sha256);
impl<W: Write> Write for Both<'_, W> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let written = self.0.write(bytes)?;
        self.1.update(&bytes[..written]);
        Ok(written)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

/// Puts saves of another PC among the backups of the game. The game's own files stay as they
/// are until the person restores that backup.
pub fn unpack(
    folder: &PcFolder,
    saves: &SharedSaves,
    from: &str,
    game: &Game,
    backups: &Path,
) -> Result<SaveSnapshot> {
    let path = folder.file(SAVES, &saves.file)?;
    let file = File::open(path).context(t!("pc_sync.saves_not_there_yet"))?;
    let sealed = Opening::new(BufReader::new(file), &folder.key, Kind::Saves)?;
    let mut content = GzDecoder::new(sealed);
    let mut length = [0; 4];
    let damaged = || t!("pc_sync.damaged_file");
    content.read_exact(&mut length).with_context(damaged)?;
    let length = u32::from_be_bytes(length);
    ensure!(length <= LONGEST_LIST, damaged());
    let mut json = Vec::new();
    (&mut content)
        .take(u64::from(length))
        .read_to_end(&mut json)
        .with_context(damaged)?;
    let list: List = serde_json::from_slice(&json).with_context(damaged)?;
    ensure!(list.format <= FORMAT, t!("pc_sync.newer_bohca"));
    ensure!(
        list.files.len() <= MOST_FILES && list.files.iter().all(|f| f.place < list.places.len()),
        damaged()
    );
    let folders = (list.places.iter())
        .map(|place| place.here(game))
        .collect::<Result<_>>()?;
    let received = Received {
        game_id: &game.id,
        title: &game.title,
        from,
        made_at: saves.made_at,
        folders,
    };
    platform::receive_backup(received, backups, |target| {
        let mut total = 0;
        for packed in &list.files {
            let path = plain_path(&packed.path)?;
            let to = target.join(packed.place.to_string()).join(path);
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut file = BufWriter::new(File::create_new(&to)?);
            let copied = std::io::copy(&mut (&mut content).take(packed.bytes), &mut file)
                .with_context(damaged)?;
            ensure!(copied == packed.bytes, damaged());
            total += copied;
            let file = file.into_inner().map_err(|error| error.into_error())?;
            // Games and BOHCA tell by it which saves are newer.
            let at = Duration::from_secs(packed.changed_at.max(0) as u64);
            file.set_modified(UNIX_EPOCH + at)?;
        }
        // Reads to the end, where a damaged file shows.
        ensure!(
            std::io::copy(&mut content, &mut std::io::sink())? == 0,
            damaged()
        );
        Ok((list.files.len(), total))
    })
}

impl PcFolder {
    /// Removes saves that this PC put there and that newer ones replace.
    pub fn remove_saves(&self, saves: &SharedSaves) -> Result<()> {
        match std::fs::remove_file(self.file(SAVES, &saves.file)?) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                Err(error).context(t!("pc_sync.cannot_write"))
            }
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bohca_core::{CatalogRecord, Source};
    use bohca_platform_windows::save_travel::contents;

    /// A game in a made-up folder, so that nothing of the person is touched.
    fn game(folder: &Path) -> Result<Game> {
        std::fs::create_dir_all(folder)?;
        let record = serde_json::from_value::<CatalogRecord>(serde_json::json!({
            "id": "r", "source": "steam", "source_id": "1", "title": "Tower",
            "installed": true, "owned": true, "subscription": false,
            "imported_playtime_seconds": null, "installations": [folder],
        }))?;
        assert_eq!(record.source, Source::Steam);
        Ok(Game {
            id: "game-1".into(),
            title: "Tower".into(),
            records: vec![record],
            ..Default::default()
        })
    }

    #[test]
    fn saves_reach_another_pc_and_only_replace_something_when_restored() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let folder = PcFolder::create(temp.path(), "a good password")?;
        let (here, there) = (temp.path().join("Ada"), temp.path().join("Bob"));
        let (mine, theirs) = (game(&here)?, game(&there)?);
        std::fs::create_dir_all(here.join("save/slot"))?;
        let large = vec![9; 3 * 1024 * 1024];
        std::fs::write(here.join("save/slot/1.sav"), &large)?;
        std::fs::write(here.join("save/empty.cfg"), "")?;
        let place = |root: &Path| SavePlace {
            folder: root.join("save"),
            only: vec![],
        };
        let shared = pack(&folder, &mine, vec!["steam:1".into()], &[place(&here)], 777)?;
        assert_eq!((shared.files, shared.bytes), (2, large.len() as u64));
        let same = contents(&[place(&here)], &mine)?.context("contents")?;
        assert_eq!(
            (same.digest, same.changed_at),
            (shared.digest.clone(), shared.changed_at)
        );

        std::fs::create_dir_all(there.join("save/slot"))?;
        std::fs::write(there.join("save/slot/1.sav"), "old")?;
        let backups = temp.path().join("Backups");
        let backup = unpack(&folder, &shared, "Ada's PC", &theirs, &backups)?;
        assert_eq!(backup.from.as_deref(), Some("Ada's PC"));
        assert_eq!((backup.timestamp, backup.file_count), (777, 2));
        assert_eq!(std::fs::read(there.join("save/slot/1.sav"))?, b"old");
        assert!(platform::restore_backup(&backup, &backups)?.is_some());
        assert!(std::fs::read(there.join("save/slot/1.sav"))? == large);
        let same = contents(&[place(&there)], &theirs)?.context("contents")?;
        assert_eq!(
            (same.digest, same.changed_at),
            (shared.digest.clone(), shared.changed_at)
        );

        // A damaged file leaves no backup behind.
        let path = folder.file(SAVES, &shared.file)?;
        let mut bytes = std::fs::read(&path)?;
        let last = bytes.len() - 1;
        bytes[last] ^= 1;
        std::fs::write(&path, bytes)?;
        let before = platform::list_backups(&theirs.id, &backups)?.len();
        assert!(unpack(&folder, &shared, "Ada's PC", &theirs, &backups).is_err());
        assert_eq!(platform::list_backups(&theirs.id, &backups)?.len(), before);
        folder.remove_saves(&shared)?;
        folder.remove_saves(&shared)?;
        assert!(!path.exists());
        Ok(())
    }
}
