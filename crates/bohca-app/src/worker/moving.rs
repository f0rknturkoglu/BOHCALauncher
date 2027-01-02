//! The library in one file for another PC, and a look into such a file or a backup before it
//! takes the place of this library. Keys and sign-ins are in Windows and never in the file.
use super::{DataPaths, Path, PathBuf, Result};
use anyhow::{Context, ensure};
use bohca_core::{
    Game,
    restoring::{Changes, compare},
    t,
};
use bohca_database::Database;
use std::{
    fs::File,
    io::{BufReader, BufWriter, Read, Write},
};

/// The end of the name of the file.
pub const ENDING: &str = "bohca";
const MARK: &[u8; 12] = b"BOHCA MOVE1\n";
const LIBRARY: &str = "library.sqlite3";
const PICTURES: &str = "artwork/";
const LARGEST_LIBRARY: u64 = 8 * 1024 * 1024 * 1024;
const LARGEST_PICTURE: u64 = 512 * 1024 * 1024;

/// What a file would do to this library.
#[derive(Clone, Debug)]
pub struct Seen {
    pub file: PathBuf,
    /// It came from another PC.
    pub moving: bool,
    /// When the file was written, in seconds.
    pub at: Option<i64>,
    pub changes: Changes,
}

/// A library that can take the place of this one.
pub(super) struct Ready {
    pub file: PathBuf,
    /// Holds the unpacked library until it is in place.
    pub _folder: Option<tempfile::TempDir>,
}

fn is_moving(file: &Path) -> Result<bool> {
    let mut mark = [0; MARK.len()];
    let read = File::open(file)?.take(mark.len() as u64).read(&mut mark)?;
    Ok(read == mark.len() && &mark == MARK)
}

pub(super) fn look(file: PathBuf, paths: &DataPaths, now: &[Game]) -> Result<Seen> {
    let moving = is_moving(&file)?;
    let at = (file.metadata()?.modified().ok())
        .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|at| at.as_secs() as i64);
    let then = if moving {
        let folder = tempfile::tempdir_in(&paths.backups)?;
        let library = folder.path().join("moved.sqlite3");
        unpack(&file, &library, None)?;
        Database::games_in(&library, &paths.backups)?
    } else {
        Database::games_in(&file, &paths.backups)?
    };
    Ok(Seen {
        changes: compare(now, &then),
        file,
        moving,
        at,
    })
}

/// Unpacks what came from another PC; a backup of this one is ready as it is.
pub(super) fn ready(file: PathBuf, paths: &DataPaths) -> Result<Ready> {
    if !is_moving(&file)? {
        return Ok(Ready {
            file,
            _folder: None,
        });
    }
    let folder = tempfile::tempdir_in(&paths.backups)?;
    let library = folder.path().join("moved.sqlite3");
    unpack(&file, &library, Some(&paths.artwork))?;
    Database::validate_backup(&library)?;
    Database::move_in(&library, &paths.artwork)?;
    Ok(Ready {
        file: library,
        _folder: Some(folder),
    })
}

fn add(to: &mut impl Write, name: &str, file: &Path) -> Result<()> {
    let mut from = File::open(file)?;
    let size = from.metadata()?.len();
    to.write_all(&u16::try_from(name.len())?.to_le_bytes())?;
    to.write_all(&size.to_le_bytes())?;
    to.write_all(name.as_bytes())?;
    let written = std::io::copy(&mut (&mut from).take(size), to)?;
    ensure!(
        written == size,
        t!("moving.changed_meanwhile", file = file.display())
    );
    Ok(())
}

/// Writes the file; with an empty list of pictures it stays small.
pub(super) fn pack(paths: &DataPaths, pictures: &[PathBuf], to: &Path) -> Result<()> {
    let folder = tempfile::tempdir_in(&paths.backups)?;
    let library = folder.path().join(LIBRARY);
    Database::copy_for_another_pc(&paths.database, &library)?;
    let beside = to.parent().context(t!("moving.not_a_file"))?;
    let mut file = tempfile::NamedTempFile::new_in(beside)?;
    {
        let mut out = BufWriter::with_capacity(1 << 20, file.as_file_mut());
        out.write_all(MARK)?;
        add(&mut out, LIBRARY, &library)?;
        for picture in pictures {
            let name = picture.file_name().and_then(|name| name.to_str());
            if let Some(name) = name.filter(|name| is_plain(name))
                && picture.is_file()
            {
                add(&mut out, &format!("{PICTURES}{name}"), picture)?;
            }
        }
        // Says that nothing was cut off.
        out.write_all(&0u16.to_le_bytes())?;
        out.flush()?;
    }
    file.as_file().sync_all()?;
    file.persist(to)?;
    Ok(())
}

/// A name that cannot lead out of a folder.
fn is_plain(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 200
        && !name.starts_with('.')
        && (name.bytes()).all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// Reads the library into `library`, and the pictures too if there is a place for them.
fn unpack(file: &Path, library: &Path, pictures: Option<&Path>) -> Result<()> {
    let broken = || t!("moving.file_is_damaged");
    let mut from = BufReader::with_capacity(1 << 20, File::open(file)?);
    let mut mark = [0; MARK.len()];
    from.read_exact(&mut mark).context(broken())?;
    ensure!(&mark == MARK, broken());
    let mut first = true;
    loop {
        let mut length = [0; 2];
        from.read_exact(&mut length).context(broken())?;
        let length = usize::from(u16::from_le_bytes(length));
        if length == 0 {
            ensure!(!first, broken());
            return Ok(());
        }
        let mut size = [0; 8];
        from.read_exact(&mut size).context(broken())?;
        let size = u64::from_le_bytes(size);
        let mut name = vec![0; length];
        from.read_exact(&mut name).context(broken())?;
        let name = String::from_utf8(name).ok().context(broken())?;
        let to = if first {
            ensure!(name == LIBRARY && size <= LARGEST_LIBRARY, broken());
            library.to_owned()
        } else {
            let name = name.strip_prefix(PICTURES).filter(|name| is_plain(name));
            let name = name.context(broken())?;
            ensure!(size <= LARGEST_PICTURE, broken());
            let Some(folder) = pictures else {
                // Only the library was wanted.
                return Ok(());
            };
            folder.join(name)
        };
        first = false;
        let mut part = (&mut from).take(size);
        // A picture keeps its name for ever, so that one of the same name is the same.
        let read = if to.exists() {
            std::io::copy(&mut part, &mut std::io::sink())?
        } else {
            let folder = to.parent().context(broken())?;
            let mut new = tempfile::NamedTempFile::new_in(folder)?;
            let read = std::io::copy(&mut part, &mut new)?;
            ensure!(read == size, broken());
            new.persist(&to)?;
            read
        };
        ensure!(read == size, broken());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bohca_core::LaunchTarget;

    fn place(root: &Path) -> Result<DataPaths> {
        let paths = DataPaths::resolve(Some(root.to_owned()))?;
        paths.create()?;
        Ok(paths)
    }

    #[test]
    fn a_library_goes_to_another_pc_in_one_file() -> Result<()> {
        let root = tempfile::tempdir()?;
        let old = place(&root.path().join("old"))?;
        let new = place(&root.path().join("new"))?;
        let program = root.path().join("boxes.exe");
        std::fs::write(&program, "")?;
        let mut db = Database::open(&old.database)?;
        db.add_manual(
            "Boxes",
            LaunchTarget::Executable {
                path: program,
                args: Vec::new(),
                working_dir: None,
                env: Default::default(),
            },
        )?;
        let picture = old.artwork.join("a-1.png");
        std::fs::write(&picture, "picture")?;
        let file = root.path().join("move.bohca");
        // What is not there any more is left out.
        pack(&old, &[picture, old.artwork.join("gone.png")], &file)?;

        let mut here = Database::open(&new.database)?;
        let seen = look(file.clone(), &new, &here.library()?)?;
        assert!(seen.moving);
        assert_eq!(seen.changes.back, ["Boxes"]);
        // Looking brings nothing over.
        assert_eq!(std::fs::read_dir(&new.artwork)?.count(), 0);

        let ready = ready(file.clone(), &new)?;
        assert_eq!(std::fs::read(new.artwork.join("a-1.png"))?, b"picture");
        here.restore(&ready.file, &new.backups.join("before.sqlite3"))?;
        drop(ready);
        assert_eq!(here.library()?.len(), 1);
        assert_eq!(std::fs::read_dir(&new.backups)?.count(), 1);

        // One that was cut off is not taken.
        let all = std::fs::read(&file)?;
        std::fs::write(&file, &all[..all.len() - 1])?;
        assert!(super::ready(file, &new).is_err());
        Ok(())
    }

    #[test]
    fn a_file_cannot_write_anywhere_else() -> Result<()> {
        let root = tempfile::tempdir()?;
        let paths = place(&root.path().join("new"))?;
        for bad in [
            "artwork/../x",
            "artwork/a:b",
            "x",
            "artwork/.x",
            "artwork/a/b",
        ] {
            let file = root.path().join("bad.bohca");
            let mut bytes = MARK.to_vec();
            for name in [LIBRARY, bad] {
                bytes.extend((name.len() as u16).to_le_bytes());
                bytes.extend(1u64.to_le_bytes());
                bytes.extend(name.as_bytes());
                bytes.push(b'x');
            }
            bytes.extend([0, 0]);
            std::fs::write(&file, bytes)?;
            let library = root.path().join("out.sqlite3");
            assert!(unpack(&file, &library, Some(&paths.artwork)).is_err());
            std::fs::remove_file(library)?;
            assert_eq!(std::fs::read_dir(&paths.artwork)?.count(), 0, "{bad}");
        }
        Ok(())
    }
}
