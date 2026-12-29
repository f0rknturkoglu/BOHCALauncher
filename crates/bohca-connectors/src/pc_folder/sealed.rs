//! Encrypted files. Each has its own key, made from the one of the folder and a random salt.
//! The content goes in parts, so that large saves do not have to fit into memory; a part that
//! is changed, moved, missing or from another file is noticed.
use anyhow::{Context, Result, ensure};
use aws_lc_rs::{
    aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey},
    hkdf, rand,
};
use bohca_core::t;
use std::io::{self, Read, Write};

const MAGIC: &[u8; 8] = b"BOHCAPC1";
const PART: usize = 1024 * 1024;
const TAG: usize = 16;
pub const KEY: usize = 32;

/// What a file is for. One cannot be passed off as another.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Library,
    Saves,
}

impl Kind {
    fn name(self) -> &'static [u8] {
        match self {
            Self::Library => b"bohca pc library",
            Self::Saves => b"bohca pc saves",
        }
    }
}

pub fn random<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0; N];
    rand::fill(&mut bytes)
        .ok()
        .context(t!("pc_sync.encryption_failed"))?;
    Ok(bytes)
}

struct Length;
impl hkdf::KeyType for Length {
    fn len(&self) -> usize {
        KEY
    }
}

fn file_key(folder_key: &[u8; KEY], salt: &[u8; KEY], kind: Kind) -> Result<LessSafeKey> {
    let mut key = [0; KEY];
    hkdf::Salt::new(hkdf::HKDF_SHA256, salt)
        .extract(folder_key)
        .expand(&[kind.name()], Length)
        .and_then(|key_material| key_material.fill(&mut key))
        .ok()
        .context(t!("pc_sync.encryption_failed"))?;
    cipher(&key)
}

pub fn cipher(key: &[u8; KEY]) -> Result<LessSafeKey> {
    let key = UnboundKey::new(&AES_256_GCM, key).ok();
    Ok(LessSafeKey::new(
        key.context(t!("pc_sync.encryption_failed"))?,
    ))
}

/// The place of a part, and whether it is the last one.
fn nonce(part: u64, last: bool) -> Nonce {
    let mut nonce = [0; 12];
    nonce[..8].copy_from_slice(&part.to_be_bytes());
    nonce[11] = u8::from(last);
    Nonce::assume_unique_for_key(nonce)
}

fn failed() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, t!("pc_sync.damaged_file"))
}

pub struct Sealing<W: Write> {
    to: W,
    key: LessSafeKey,
    part: u64,
    buffer: Vec<u8>,
}

impl<W: Write> Sealing<W> {
    pub fn new(mut to: W, folder_key: &[u8; KEY], kind: Kind) -> Result<Self> {
        let salt = random()?;
        to.write_all(MAGIC)?;
        to.write_all(&salt)?;
        Ok(Self {
            to,
            key: file_key(folder_key, &salt, kind)?,
            part: 0,
            buffer: Vec::with_capacity(PART + TAG),
        })
    }

    fn seal(&mut self, last: bool) -> io::Result<()> {
        self.key
            .seal_in_place_append_tag(nonce(self.part, last), Aad::empty(), &mut self.buffer)
            .map_err(|_| failed())?;
        self.to.write_all(&self.buffer)?;
        self.buffer.clear();
        self.part += 1;
        Ok(())
    }

    /// Without this the file counts as damaged.
    pub fn finish(mut self) -> io::Result<W> {
        self.seal(true)?;
        self.to.flush()?;
        Ok(self.to)
    }
}

impl<W: Write> Write for Sealing<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.buffer.len() == PART && !bytes.is_empty() {
            self.seal(false)?;
        }
        let taken = bytes.len().min(PART - self.buffer.len());
        self.buffer.extend_from_slice(&bytes[..taken]);
        Ok(taken)
    }

    fn flush(&mut self) -> io::Result<()> {
        // Parts are only written whole.
        Ok(())
    }
}

pub struct Opening<R: Read> {
    from: R,
    key: LessSafeKey,
    part: u64,
    /// The part after the current one; it tells whether that is the last.
    next: Vec<u8>,
    current: Vec<u8>,
    read: usize,
}

impl<R: Read> Opening<R> {
    pub fn new(mut from: R, folder_key: &[u8; KEY], kind: Kind) -> Result<Self> {
        let (mut magic, mut salt) = ([0; 8], [0; KEY]);
        from.read_exact(&mut magic)
            .and_then(|()| from.read_exact(&mut salt))
            .context(t!("pc_sync.damaged_file"))?;
        ensure!(&magic == MAGIC, t!("pc_sync.damaged_file"));
        let next = read_part(&mut from)?;
        Ok(Self {
            from,
            key: file_key(folder_key, &salt, kind)?,
            part: 0,
            next,
            current: Vec::new(),
            read: 0,
        })
    }
}

fn read_part(from: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut part = Vec::new();
    from.take((PART + TAG) as u64).read_to_end(&mut part)?;
    Ok(part)
}

impl<R: Read> Read for Opening<R> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        while self.read == self.current.len() {
            if self.next.is_empty() {
                // The end, unless even the first part is missing.
                return if self.part == 0 { Err(failed()) } else { Ok(0) };
            }
            let after = if self.next.len() == PART + TAG {
                read_part(&mut self.from)?
            } else {
                Vec::new()
            };
            let mut part = std::mem::replace(&mut self.next, after);
            let last = self.next.is_empty();
            let length = self
                .key
                .open_in_place(nonce(self.part, last), Aad::empty(), &mut part)
                .map_err(|_| failed())?
                .len();
            part.truncate(length);
            self.current = part;
            self.read = 0;
            self.part += 1;
        }
        let length = bytes.len().min(self.current.len() - self.read);
        bytes[..length].copy_from_slice(&self.current[self.read..self.read + length]);
        self.read += length;
        Ok(length)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOLDER_KEY: [u8; KEY] = [7; KEY];

    fn seal(content: &[u8]) -> Result<Vec<u8>> {
        let mut sealing = Sealing::new(Vec::new(), &FOLDER_KEY, Kind::Library)?;
        sealing.write_all(content)?;
        Ok(sealing.finish()?)
    }

    fn open(file: &[u8], key: &[u8; KEY], kind: Kind) -> Result<Vec<u8>> {
        let mut content = Vec::new();
        Opening::new(file, key, kind)?.read_to_end(&mut content)?;
        Ok(content)
    }

    #[test]
    fn files_of_every_length_come_back() -> Result<()> {
        for length in [0, 1, PART - 1, PART, PART + 1, 2 * PART, 2 * PART + 5] {
            let content: Vec<u8> = (0..length).map(|n| (n % 251) as u8).collect();
            let file = seal(&content)?;
            assert!(
                open(&file, &FOLDER_KEY, Kind::Library)? == content,
                "{length}"
            );
        }
        Ok(())
    }

    #[test]
    fn changed_cut_and_foreign_files_are_refused() -> Result<()> {
        let file = seal(&vec![1; 2 * PART + 5])?;
        let refused = |file: &[u8]| open(file, &FOLDER_KEY, Kind::Library).is_err();
        assert!(!refused(&file));
        let head = 8 + KEY;
        let whole = PART + TAG;
        for at in [0, 8, head, head + whole + 3, file.len() - 1] {
            let mut changed = file.clone();
            changed[at] ^= 1;
            assert!(refused(&changed), "{at}");
        }
        for length in [
            0,
            8,
            head,
            head + 10,
            head + whole,
            head + 2 * whole,
            file.len() - 1,
        ] {
            assert!(refused(&file[..length]), "{length}");
        }
        let mut swapped = file[..head].to_vec();
        swapped.extend(&file[head + whole..head + 2 * whole]);
        swapped.extend(&file[head..head + whole]);
        swapped.extend(&file[head + 2 * whole..]);
        assert!(refused(&swapped));
        assert!(open(&file, &[8; KEY], Kind::Library).is_err());
        assert!(open(&file, &FOLDER_KEY, Kind::Saves).is_err());
        assert_ne!(seal(b"same")?, seal(b"same")?);
        Ok(())
    }
}
