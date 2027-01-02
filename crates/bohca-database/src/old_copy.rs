//! A library from a backup or from another PC, opened beside the one in use.
use super::*;
use std::path::PathBuf;

pub(super) struct OldCopy {
    pub library: Database,
    pub path: PathBuf,
    /// Goes last, with everything that bringing the copy up to date has left there.
    _folder: tempfile::TempDir,
}

impl OldCopy {
    /// Copies the file and brings the copy to the present form; the file itself is only read.
    pub fn open(file: &Path, beside: &Path) -> Result<Self> {
        Database::validate_backup(file)?;
        let folder = tempfile::tempdir_in(beside)?;
        let path = folder.path().join("library.sqlite3");
        Database::copy(file, &path)?;
        Ok(Self {
            library: Database::open(&path)?,
            path,
            _folder: folder,
        })
    }
}

impl Database {
    /// The games in a backup. `beside` holds a copy for a moment.
    pub fn games_in(file: &Path, beside: &Path) -> Result<Vec<Game>> {
        OldCopy::open(file, beside)?.library.library()
    }

    /// A copy of the library in use, without what only makes sense on this PC.
    pub fn copy_for_another_pc(library: &Path, to: &Path) -> Result<()> {
        Self::copy(library, to)?;
        let conn = Connection::open(to)?;
        conn.execute_batch("DELETE FROM downloads; DELETE FROM jobs; VACUUM;")?;
        Ok(())
    }

    /// The pictures that the library uses, each once.
    pub fn pictures(&self) -> Result<Vec<PathBuf>> {
        let mut rows = (self.conn).prepare(
            "SELECT path FROM artwork_assets UNION SELECT thumbnail FROM artwork_assets",
        )?;
        let rows = rows.query_map([], |row| row.get::<_, String>(0))?;
        rows.map(|path| Ok(path?.into())).collect()
    }

    /// Makes a library that came from another PC right for this one: pictures are in `artwork`
    /// now, and a game counts as installed only if its folder is here.
    pub fn move_in(file: &Path, artwork: &Path) -> Result<()> {
        let mut library = Self::open(file)?;
        let tx = library.conn.transaction()?;
        {
            let mut rows = tx.prepare("SELECT rowid,path,thumbnail FROM artwork_assets")?;
            let rows = rows.query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })?;
            let here = |old: &str| {
                let name = Path::new(old).file_name()?;
                Some(artwork.join(name)).filter(|path| path.is_file())
            };
            for row in rows {
                let (row, path, thumbnail) = row?;
                match here(&path) {
                    // A missing small picture is made again from the large one.
                    Some(path) => {
                        let name = Path::new(&thumbnail).file_name().unwrap_or_default();
                        tx.execute(
                            "UPDATE artwork_assets SET path=?2,thumbnail=?3 WHERE rowid=?1",
                            params![
                                row,
                                path.to_string_lossy(),
                                artwork.join(name).to_string_lossy()
                            ],
                        )?;
                    }
                    None => {
                        tx.execute("DELETE FROM artwork_assets WHERE rowid=?1", [row])?;
                    }
                }
            }
            let mut rows =
                tx.prepare("SELECT id,path,executable FROM installations WHERE present=1")?;
            let rows = rows.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                ))
            })?;
            for row in rows {
                let (id, path, program) = row?;
                // A folder of that name may be here without the game in it.
                let is_here = |path: &str| Path::new(path).exists();
                if !is_here(&path) || program.is_some_and(|program| !is_here(&program)) {
                    tx.execute("UPDATE installations SET present=0 WHERE id=?1", [id])?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bohca_core::restoring::compare;

    #[test]
    fn a_library_moves_to_another_pc() -> Result<()> {
        let (old, new) = (tempfile::tempdir()?, tempfile::tempdir()?);
        let library = old.path().join("library.sqlite3");
        let mut db = Database::open(&library)?;
        let game = old.path().join("game.exe");
        std::fs::write(&game, "")?;
        db.add_manual(
            "Boxes",
            LaunchTarget::Executable {
                path: game.clone(),
                args: Vec::new(),
                working_dir: None,
                env: Default::default(),
            },
        )?;
        let id = db.library()?[0].id.clone();
        db.conn.execute(
            "INSERT INTO artwork_assets VALUES(?1,'grid','steam',?2,?3,'',0)",
            params![id, r"C:\old\artwork\a.original", r"C:\old\artwork\a.png"],
        )?;
        db.conn.execute(
            "INSERT INTO artwork_assets VALUES(?1,'hero','steam',?2,?2,'',0)",
            params![id, r"C:\old\artwork\gone.png"],
        )?;
        assert_eq!(db.pictures()?.len(), 3);

        let moved = new.path().join("moved.sqlite3");
        Database::copy_for_another_pc(&library, &moved)?;
        let then = Database::games_in(&moved, new.path())?;
        assert!(compare(&db.library()?, &then).is_empty());

        std::fs::write(new.path().join("a.original"), "")?;
        std::fs::remove_file(&game)?;
        Database::move_in(&moved, new.path())?;
        let moved = Database::open(&moved)?;
        let pictures = moved.pictures()?;
        assert!(pictures.contains(&new.path().join("a.png")), "{pictures:?}");
        assert_eq!(pictures.len(), 2);
        assert!(!moved.library()?[0].installed());
        // Nothing was written beside the backup but what was asked for.
        assert_eq!(
            std::fs::read_dir(new.path())?
                .flatten()
                .filter(|f| f.path().is_dir())
                .count(),
            0
        );
        Ok(())
    }
}
