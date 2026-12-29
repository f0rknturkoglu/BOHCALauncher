//! Reads zip files, and tells whether what came out of one is what its maker put in. butler does
//! not look at that.
use anyhow::{Context, Result, ensure};
use bohca_core::t;
use std::{
    collections::HashSet,
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

const END: [u8; 4] = [0x50, 0x4b, 5, 6];
const END_64: [u8; 4] = [0x50, 0x4b, 6, 6];
const ENTRY: [u8; 4] = [0x50, 0x4b, 1, 2];
/// The end of the list, with the longest comment that may follow it.
const TAIL: u64 = 22 + u16::MAX as u64;
const LONGEST_LIST: u64 = 256 * 1024 * 1024;

/// Compares the checksum of every file in the folder with those that the archive lists. Names
/// are not compared: old archives write them in many ways.
pub(crate) fn fits(archive: &Path, folder: &Path, leave: &AtomicBool) -> Result<bool> {
    let Some(sums) = File::open(archive)
        .ok()
        .and_then(|mut file| entries(&mut file))
    else {
        return Ok(false);
    };
    let sums: HashSet<u32> = sums.iter().map(|entry| entry.sum).collect();
    let mut folders = vec![folder.to_path_buf()];
    let mut buffer = vec![0; 1024 * 1024];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_dir() {
                folders.push(entry.path());
            } else if kind.is_file() {
                let mut file =
                    File::open(entry.path()).with_context(|| entry.path().display().to_string())?;
                let mut sum = crc32fast::Hasher::new();
                loop {
                    ensure!(!leave.load(Ordering::Relaxed), t!("setup.cancelled"));
                    match file.read(&mut buffer)? {
                        0 => break,
                        count => sum.update(&buffer[..count]),
                    }
                }
                if !sums.contains(&sum.finalize()) {
                    return Ok(false);
                }
            }
        }
    }
    Ok(true)
}

/// A file in an archive.
pub(crate) struct Entry {
    pub name: String,
    pub sum: u32,
    pub size: u64,
    method: u16,
    packed: u64,
    at: u64,
}

/// What the list at the end of the archive tells. Nothing if there is no sound list.
pub(crate) fn entries(file: &mut (impl Read + Seek)) -> Option<Vec<Entry>> {
    let length = file.seek(SeekFrom::End(0)).ok()?;
    let from = length.saturating_sub(TAIL);
    let tail = read(file, from, length - from)?;
    let at = (0..tail.len().checked_sub(21)?)
        .rev()
        .find(|at| tail[*at..].starts_with(&END))?;
    let mut end = from + at as u64;
    let mut size = u64::from(number(&tail, at + 12)?);
    if size == u64::from(u32::MAX) || number(&tail, at + 16)? == u32::MAX {
        // A large archive. Its true end record stands 20 bytes before, after its own position.
        let pointer = read(file, end.checked_sub(20)?, 20)?;
        end = u64::from_le_bytes(pointer.get(8..16)?.try_into().ok()?);
        let record = read(file, end, 56)?;
        if !record.starts_with(&END_64) {
            return None;
        }
        size = u64::from_le_bytes(record.get(40..48)?.try_into().ok()?);
    }
    if size > LONGEST_LIST {
        return None;
    }
    let list = read(file, end.checked_sub(size)?, size)?;
    let (mut entries, mut at) = (Vec::new(), 0);
    while at < list.len() {
        if !list[at..].starts_with(&ENTRY) {
            return None;
        }
        let name = 46 + usize::from(short(&list, at + 28)?);
        entries.push(Entry {
            name: String::from_utf8_lossy(list.get(at + 46..at + name)?).into_owned(),
            sum: number(&list, at + 16)?,
            size: u64::from(number(&list, at + 24)?),
            method: short(&list, at + 10)?,
            packed: u64::from(number(&list, at + 20)?),
            at: u64::from(number(&list, at + 42)?),
        });
        at += name + usize::from(short(&list, at + 30)?) + usize::from(short(&list, at + 32)?);
    }
    (at == list.len()).then_some(entries)
}

/// The contents of a file in an archive. Nothing if it is packed in a way that is not known here
/// or too large for the plain list.
pub(crate) fn open<'a>(
    file: &'a mut (impl Read + Seek),
    entry: &Entry,
) -> Option<Box<dyn Read + 'a>> {
    const LARGE: u64 = u32::MAX as u64;
    if entry.at == LARGE || entry.packed == LARGE || entry.size == LARGE {
        return None;
    }
    let head = read(file, entry.at, 30)?;
    let names = u64::from(short(&head, 26)?) + u64::from(short(&head, 28)?);
    file.seek(SeekFrom::Start(entry.at + 30 + names)).ok()?;
    let packed = file.take(entry.packed);
    match entry.method {
        0 => Some(Box::new(packed)),
        8 => Some(Box::new(flate2::read::DeflateDecoder::new(packed))),
        _ => None,
    }
}

/// Makes an archive of a few small files.
pub fn pack(files: &[(String, Vec<u8>)]) -> Result<Vec<u8>> {
    use std::io::Write;
    let (mut all, mut list) = (Vec::new(), Vec::new());
    for (name, bytes) in files {
        let mut deflate =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        deflate.write_all(bytes)?;
        let packed = deflate.finish()?;
        // Version 2.0, names in UTF-8, deflated, on 1 January 1980.
        let mut about = vec![20, 0, 0, 8, 8, 0, 0, 0, 0x21, 0];
        about.extend(crc32fast::hash(bytes).to_le_bytes());
        about.extend(u32::try_from(packed.len())?.to_le_bytes());
        about.extend(u32::try_from(bytes.len())?.to_le_bytes());
        about.extend(u16::try_from(name.len())?.to_le_bytes());
        about.extend([0, 0]);
        list.extend(ENTRY);
        list.extend([20, 0]);
        list.extend(&about);
        list.extend([0; 10]);
        list.extend(u32::try_from(all.len())?.to_le_bytes());
        list.extend(name.bytes());
        all.extend(b"PK\x03\x04");
        all.extend(&about);
        all.extend(name.bytes());
        all.extend(packed);
    }
    let start = u32::try_from(all.len())?;
    all.extend(&list);
    all.extend(END);
    all.extend([0; 4]);
    all.extend([u16::try_from(files.len())?.to_le_bytes(); 2].concat());
    all.extend(u32::try_from(list.len())?.to_le_bytes());
    all.extend(start.to_le_bytes());
    all.extend([0, 0]);
    Ok(all)
}

fn read(file: &mut (impl Read + Seek), from: u64, count: u64) -> Option<Vec<u8>> {
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut bytes = vec![0; usize::try_from(count).ok()?];
    file.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

fn short(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn number(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only the parts of an archive that are read here.
    fn archive(files: &[&[u8]], large: bool) -> Vec<u8> {
        let mut all = b"packed data".to_vec();
        let start = all.len();
        for (index, content) in files.iter().enumerate() {
            let mut entry = vec![0; 46];
            entry[..4].copy_from_slice(&ENTRY);
            entry[16..20].copy_from_slice(&crc32fast::hash(content).to_le_bytes());
            entry[28] = 3;
            entry[30] = 2;
            entry.extend(format!("f{index:02}xx").bytes());
            all.extend(entry);
        }
        let (end, size) = (all.len(), all.len() - start);
        if large {
            let mut record = vec![0; 56 + 20];
            record[..4].copy_from_slice(&END_64);
            record[40..48].copy_from_slice(&(size as u64).to_le_bytes());
            record[56 + 8..56 + 16].copy_from_slice(&(end as u64).to_le_bytes());
            all.extend(record);
        }
        let mut last = vec![0; 22];
        last[..4].copy_from_slice(&END);
        let size = if large { u32::MAX } else { size as u32 };
        last[12..16].copy_from_slice(&size.to_le_bytes());
        all.extend(last);
        all.extend(b"a comment");
        all
    }

    #[test]
    fn damaged_files_are_noticed() -> Result<()> {
        let place = tempfile::tempdir()?;
        let (packed, folder) = (place.path().join("game.zip"), place.path().join("game"));
        std::fs::create_dir_all(folder.join("inner"))?;
        std::fs::write(folder.join("game.exe"), b"one")?;
        std::fs::write(folder.join("inner").join("veri.bin"), b"two")?;
        let stay = AtomicBool::new(false);
        for large in [false, true] {
            std::fs::write(&packed, archive(&[b"one", b"two", b"left out"], large))?;
            assert!(fits(&packed, &folder, &stay)?, "large: {large}");
            std::fs::write(&packed, archive(&[b"one", b"three"], large))?;
            assert!(!fits(&packed, &folder, &stay)?, "large: {large}");
        }
        for not_an_archive in [&b""[..], b"PK", &[b'x'; 200]] {
            std::fs::write(&packed, not_an_archive)?;
            assert!(!fits(&packed, &folder, &stay)?);
        }
        Ok(())
    }
}
