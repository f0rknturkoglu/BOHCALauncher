//! The folder through which PCs of one person share their library: in a cloud drive, on a
//! network drive or on a stick. BOHCA only reads and writes files there.
//!
//! `folder.json` holds the key of the folder, locked with the password. Every PC writes only its
//! own file in `pcs`, so nobody overwrites another, however late a cloud drive brings the files.
mod kept;
mod saves;
mod sealed;

pub use kept::Kept;
pub use saves::{pack, unpack};

use anyhow::{Context, Result, bail, ensure};
use argon2::{Algorithm, Argon2, Params, Version};
use aws_lc_rs::aead::{Aad, Nonce};
use bohca_core::{
    pc_sync::{FORMAT, Shared},
    t,
};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use sealed::{KEY, Kind, Opening, Sealing, cipher, random};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::File,
    io::{BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// Made in the chosen folder, which often holds other things too.
const NAME: &str = "BOHCA Sync";
const DESCRIPTION: &str = "folder.json";
const PCS: &str = "pcs";
const SAVES: &str = "saves";
const ENDING: &str = "bohca";
pub const SHORTEST_PASSWORD: usize = 8;
/// A library with a hundred thousand sessions is far smaller.
const LARGEST_LIBRARY: u64 = 512 * 1024 * 1024;

/// How hard it is to try passwords: 64 MiB and three passes for each.
const MEMORY_KIB: u32 = 64 * 1024;
const PASSES: u32 = 3;

#[derive(Serialize, Deserialize)]
struct Description {
    format: u32,
    id: String,
    /// The password is made into a key with Argon2id and these.
    memory_kib: u32,
    passes: u32,
    salt: String,
    /// The key of the folder, locked with that key.
    nonce: String,
    key: String,
}

#[derive(Clone)]
pub struct PcFolder {
    pub path: PathBuf,
    pub id: String,
    key: [u8; KEY],
}

impl std::fmt::Debug for PcFolder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PcFolder({})", self.path.display())
    }
}

/// A file of a PC and when it was written.
#[derive(Debug)]
pub struct Written {
    pub at: i64,
    pub shared: Shared,
}

/// Files that were read already: their time and size.
pub type Seen = HashMap<PathBuf, (SystemTime, u64)>;

/// Where a shared folder already is, if the person means that one.
pub fn find(chosen: &Path) -> Option<PathBuf> {
    [chosen.to_path_buf(), chosen.join(NAME)]
        .into_iter()
        .find(|folder| folder.join(DESCRIPTION).is_file())
}

impl PcFolder {
    /// Makes a new shared folder in the chosen one.
    pub fn create(chosen: &Path, password: &str) -> Result<Self> {
        ensure!(
            chosen.is_absolute() && chosen.is_dir(),
            t!("pc_sync.folder_not_there", folder = chosen.display())
        );
        ensure!(
            password.chars().count() >= SHORTEST_PASSWORD,
            t!("pc_sync.password_too_short", letters = SHORTEST_PASSWORD)
        );
        ensure!(find(chosen).is_none(), t!("pc_sync.folder_exists_already"));
        let folder = Self {
            path: chosen.join(NAME),
            id: uuid::Uuid::new_v4().to_string(),
            key: random()?,
        };
        let (salt, nonce) = (random::<16>()?, random::<12>()?);
        let password_key = password_key(password, &salt, MEMORY_KIB, PASSES)?;
        let mut key = folder.key.to_vec();
        cipher(&password_key)?
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(folder.id.as_bytes()),
                &mut key,
            )
            .ok()
            .context(t!("pc_sync.encryption_failed"))?;
        let description = Description {
            format: FORMAT,
            id: folder.id.clone(),
            memory_kib: MEMORY_KIB,
            passes: PASSES,
            salt: hex(&salt),
            nonce: hex(&nonce),
            key: hex(&key),
        };
        std::fs::create_dir_all(&folder.path).context(t!("pc_sync.cannot_write"))?;
        let mut file = tempfile::NamedTempFile::new_in(&folder.path)?;
        file.write_all(&serde_json::to_vec_pretty(&description)?)?;
        file.as_file().sync_all()?;
        // Another PC may just have done the same.
        file.persist_noclobber(folder.path.join(DESCRIPTION))
            .context(t!("pc_sync.folder_exists_already"))?;
        Ok(folder)
    }

    /// Opens a shared folder with its password.
    pub fn open(chosen: &Path, password: &str) -> Result<Self> {
        let path = find(chosen).context(t!("pc_sync.not_a_shared_folder"))?;
        let description = describe(&path)?;
        // What another program wrote here cannot make this take all the memory.
        ensure!(
            (8..=1024 * 1024).contains(&description.memory_kib)
                && (1..=100).contains(&description.passes),
            t!("pc_sync.damaged_file")
        );
        let nonce: [u8; 12] = sized(&description.nonce)?;
        let password_key = password_key(
            password,
            &unhex(&description.salt)?,
            description.memory_kib,
            description.passes,
        )?;
        let mut key = unhex(&description.key)?;
        let key = cipher(&password_key)?
            .open_in_place(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(description.id.as_bytes()),
                &mut key,
            )
            .ok()
            .context(t!("pc_sync.wrong_password"))?;
        Ok(Self {
            path,
            id: description.id,
            key: (&*key).try_into().context(t!("pc_sync.damaged_file"))?,
        })
    }

    /// Opens it with what `secret` returned before.
    pub fn open_again(path: &Path, id: &str, secret: &str) -> Result<Self> {
        let folder = Self {
            path: path.to_path_buf(),
            id: id.to_owned(),
            key: sized(secret)?,
        };
        folder.is_there()?;
        Ok(folder)
    }

    /// The key, for a place that only the person can read.
    pub fn secret(&self) -> String {
        hex(&self.key)
    }

    /// A drive may be missing, and another shared folder may be in its place.
    pub fn is_there(&self) -> Result<()> {
        ensure!(
            self.path.join(DESCRIPTION).is_file(),
            t!("pc_sync.folder_not_there", folder = self.path.display())
        );
        ensure!(
            describe(&self.path)?.id == self.id,
            t!("pc_sync.another_shared_folder")
        );
        Ok(())
    }

    /// The files of the PCs that changed since `read`. One that is not whole yet is skipped and
    /// read the next time; the first such trouble is told.
    pub fn read_pcs(&self, read: &mut Seen) -> Result<(Vec<Written>, Option<anyhow::Error>)> {
        self.is_there()?;
        let folder = self.path.join(PCS);
        let (mut found, mut trouble) = (Vec::new(), None);
        if !folder.is_dir() {
            return Ok((found, trouble));
        }
        for entry in std::fs::read_dir(&folder)?.flatten() {
            let path = entry.path();
            // A cloud drive may add copies such as "name (1).bohca". They only repeat things.
            if path.extension().is_none_or(|e| e != ENDING) {
                continue;
            }
            let result = (|| {
                let about = entry.metadata()?;
                let state = (about.modified()?, about.len());
                if read.get(&path) == Some(&state) {
                    return Ok(None);
                }
                let shared = self.read_library(&path)?;
                read.insert(path.clone(), state);
                let at = state.0.duration_since(UNIX_EPOCH).unwrap_or_default();
                Ok(Some(Written {
                    at: at.as_secs() as i64,
                    shared,
                }))
            })();
            match result {
                Ok(written) => found.extend(written),
                Err(error) => trouble = trouble.or(Some(error)),
            }
        }
        Ok((found, trouble))
    }

    fn read_library(&self, path: &Path) -> Result<Shared> {
        #[derive(Deserialize)]
        struct Format {
            format: u32,
        }
        let file = BufReader::new(File::open(path)?);
        let content = GzDecoder::new(Opening::new(file, &self.key, Kind::Library)?);
        let mut json = Vec::new();
        content
            .take(LARGEST_LIBRARY)
            .read_to_end(&mut json)
            .context(t!("pc_sync.damaged_file"))?;
        let damaged = || t!("pc_sync.damaged_file");
        let Format { format } = serde_json::from_slice(&json).with_context(damaged)?;
        ensure!(format <= FORMAT, t!("pc_sync.newer_bohca"));
        serde_json::from_slice(&json).with_context(damaged)
    }

    /// Replaces the file of this PC.
    pub fn write_pc(&self, shared: &Shared) -> Result<()> {
        self.is_there()?;
        self.write(&self.pc_file(&shared.pc.id)?, Kind::Library, |to| {
            let mut to = GzEncoder::new(to, Compression::default());
            serde_json::to_writer(&mut to, shared)?;
            Ok(to.finish().map(drop)?)
        })
    }

    pub fn has_pc(&self, id: &str) -> bool {
        self.pc_file(id).is_ok_and(|file| file.is_file())
    }

    fn pc_file(&self, id: &str) -> Result<PathBuf> {
        self.file(PCS, id)
    }

    /// Names come from other PCs too, so only ids are accepted.
    fn file(&self, folder: &str, id: &str) -> Result<PathBuf> {
        let id = uuid::Uuid::parse_str(id).context(t!("pc_sync.damaged_file"))?;
        Ok(self.path.join(folder).join(format!("{id}.{ENDING}")))
    }

    /// Writes beside the file and then puts it in its place, so that nobody sees half of it.
    fn write(
        &self,
        path: &Path,
        kind: Kind,
        fill: impl FnOnce(&mut dyn Write) -> Result<()>,
    ) -> Result<()> {
        let folder = path.parent().context(t!("pc_sync.cannot_write"))?;
        std::fs::create_dir_all(folder).context(t!("pc_sync.cannot_write"))?;
        let file = tempfile::NamedTempFile::new_in(folder).context(t!("pc_sync.cannot_write"))?;
        let mut sealing = Sealing::new(BufWriter::new(file), &self.key, kind)?;
        fill(&mut sealing)?;
        let file = sealing.finish()?;
        let file = file.into_inner().map_err(|error| error.into_error())?;
        file.as_file().sync_all()?;
        file.persist(path).context(t!("pc_sync.cannot_write"))?;
        Ok(())
    }
}

/// Where the key is kept on this PC. Another library on it has its own place.
pub fn secret_slot(library: &Path, folder_id: &str) -> String {
    let library = library.to_string_lossy();
    let name = Sha256::digest(format!("{folder_id}\n{library}"));
    format!("pc_sync_{}", hex(&name))
}

/// The same for the same content.
pub fn digest(shared: &Shared) -> Result<String> {
    Ok(hex(&Sha256::digest(serde_json::to_vec(shared)?)))
}

fn describe(path: &Path) -> Result<Description> {
    let bytes = std::fs::read(path.join(DESCRIPTION)).context(t!("pc_sync.damaged_file"))?;
    let description: Description =
        serde_json::from_slice(&bytes).context(t!("pc_sync.damaged_file"))?;
    ensure!(description.format <= FORMAT, t!("pc_sync.newer_bohca"));
    Ok(description)
}

fn password_key(password: &str, salt: &[u8], memory_kib: u32, passes: u32) -> Result<[u8; KEY]> {
    let mut key = [0; KEY];
    let made = Params::new(memory_kib, passes, 1, Some(KEY)).and_then(|params| {
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params).hash_password_into(
            password.as_bytes(),
            salt,
            &mut key,
        )
    });
    if let Err(error) = made {
        bail!("{}: {error}", t!("pc_sync.encryption_failed"));
    }
    Ok(key)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Result<Vec<u8>> {
    let digits: Option<Vec<u32>> = text.chars().map(|c| c.to_digit(16)).collect();
    let digits = digits
        .filter(|digits| digits.len() % 2 == 0)
        .context(t!("pc_sync.damaged_file"))?;
    let pairs = digits.chunks(2);
    Ok(pairs.map(|pair| (pair[0] * 16 + pair[1]) as u8).collect())
}

fn sized<const N: usize>(text: &str) -> Result<[u8; N]> {
    unhex(text)?
        .try_into()
        .ok()
        .context(t!("pc_sync.damaged_file"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bohca_core::pc_sync::{Pc, Value};

    fn library(name: &str) -> Shared {
        Shared {
            format: FORMAT,
            pc: Pc {
                id: uuid::Uuid::new_v4().to_string(),
                name: name.into(),
            },
            values: vec![Value {
                copy: "steam:440".into(),
                field: "notes".into(),
                value: Some("A secret note".into()),
                stamp: 5000,
                pc: "x".into(),
            }],
            ..Default::default()
        }
    }

    #[test]
    fn two_pcs_find_each_other_with_the_same_password() -> Result<()> {
        let temp = tempfile::tempdir()?;
        assert!(PcFolder::create(temp.path(), "short").is_err());
        assert!(PcFolder::open(temp.path(), "a good password").is_err());
        let one = PcFolder::create(temp.path(), "a good password")?;
        assert!(PcFolder::create(temp.path(), "a good password").is_err());
        assert!(PcFolder::open(temp.path(), "a bad password").is_err());
        // The inner folder is as good as the one that was chosen.
        let two = PcFolder::open(&one.path, "a good password")?;
        assert_eq!((&two.path, &two.id, two.key), (&one.path, &one.id, one.key));

        let mine = library("Desk");
        one.write_pc(&mine)?;
        let mut read = Seen::new();
        let (found, trouble) = two.read_pcs(&mut read)?;
        assert!(trouble.is_none());
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].shared, mine);
        assert!(found[0].at > 1_700_000_000);
        // It is not read again until it changes.
        assert!(two.read_pcs(&mut read)?.0.is_empty());

        // Nothing readable lies in the folder, not even the name of the PC.
        let file = std::fs::read(one.pc_file(&mine.pc.id)?)?;
        for word in ["A secret note", "Desk", "steam"] {
            let word = word.as_bytes();
            assert!(!file.windows(word.len()).any(|part| part == word));
        }
        let again = PcFolder::open_again(&one.path, &one.id, &one.secret())?;
        assert_eq!(again.key, one.key);
        assert!(PcFolder::open_again(&one.path, "other", &one.secret()).is_err());
        assert!(!format!("{one:?}").contains(&one.secret()));
        Ok(())
    }

    #[test]
    fn files_that_are_not_whole_yet_are_read_later() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let folder = PcFolder::create(temp.path(), "a good password")?;
        let (one, two) = (library("One"), library("Two"));
        folder.write_pc(&one)?;
        folder.write_pc(&two)?;
        let path = folder.pc_file(&two.pc.id)?;
        let whole = std::fs::read(&path)?;
        std::fs::write(&path, &whole[..whole.len() - 9])?;
        std::fs::write(folder.path.join(PCS).join("notes.txt"), "not BOHCA's")?;
        let mut read = Seen::new();
        let (found, trouble) = folder.read_pcs(&mut read)?;
        assert!(found.len() == 1 && trouble.is_some());
        std::fs::write(&path, &whole)?;
        let (found, trouble) = folder.read_pcs(&mut read)?;
        assert!(found.len() == 1 && trouble.is_none());
        assert_eq!(found[0].shared, two);

        let mut newer = library("Three");
        newer.format = FORMAT + 1;
        folder.write_pc(&newer)?;
        let (found, trouble) = folder.read_pcs(&mut read)?;
        assert!(found.is_empty() && trouble.is_some());
        // Without the folder nothing is made up.
        std::fs::remove_file(folder.path.join(DESCRIPTION))?;
        assert!(folder.write_pc(&one).is_err() && folder.read_pcs(&mut read).is_err());
        Ok(())
    }
}
