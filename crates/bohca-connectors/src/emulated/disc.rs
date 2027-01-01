//! Tells from the beginning of a file for which console it was made. Reads little and keeps nothing.
use bohca_core::emulation::Platform;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

const SECTOR: u64 = 2048;
/// Sectors of a CD copied with everything around the data.
const RAW_SECTOR: u64 = 2352;
const SYNC: [u8; 12] = [0, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 0];
/// No list of files that is asked for is longer than this.
const MOST: usize = 64 * 1024;

pub fn platform_of(path: &Path) -> Option<Platform> {
    let mut disc = Disc::open(path)?;
    let start = disc.read(0, 0x200)?;
    match start.get(..4)? {
        b"RVZ\x01" | b"WIA\x01" => return nintendo(&start, 0x58),
        b"WBFS" => return Some(Platform::Wii),
        [0x01, 0xC0, 0x0B, 0xB1] => {
            return match start.get(4)? {
                0 => Some(Platform::GameCube),
                _ => Some(Platform::Wii),
            };
        }
        // Dolphin and the PSP each have a format that begins like this.
        b"CISO" => return nintendo(&disc.read(0x8000, 0x20)?, 0),
        b"\0PBP" => return playstation_package(&mut disc, &start),
        _ => {}
    }
    if start.get(0x100..0x104) == Some(b"SEGA") {
        return Some(Platform::MegaDrive);
    }
    nintendo(&start, 0).or_else(|| cd(&mut disc))
}

/// The marks of GameCube and Wii discs, in a copy of the beginning of the disc.
fn nintendo(bytes: &[u8], at: usize) -> Option<Platform> {
    if bytes.get(at + 0x18..at + 0x1C) == Some(&[0x5D, 0x1C, 0x9E, 0xA3]) {
        Some(Platform::Wii)
    } else if bytes.get(at + 0x1C..at + 0x20) == Some(&[0xC2, 0x33, 0x9F, 0x3D]) {
        Some(Platform::GameCube)
    } else {
        None
    }
}

/// Packages hold a game for the PSP, or one for the first PlayStation made to run on it.
fn playstation_package(disc: &mut Disc, start: &[u8]) -> Option<Platform> {
    let info = u64::from(number(start, 8)?);
    Some(match value_of(&disc.read(info, 4096)?, b"CATEGORY")? {
        b"ME" => Platform::PlayStation,
        _ => Platform::Psp,
    })
}

/// A text from the list that describes a game for the PSP.
pub(super) fn value_of<'a>(bytes: &'a [u8], name: &[u8]) -> Option<&'a [u8]> {
    if bytes.get(..4) != Some(b"\0PSF") {
        return None;
    }
    let (keys, values) = (number(bytes, 8)? as usize, number(bytes, 12)? as usize);
    for entry in 0..(number(bytes, 16)?.min(64) as usize) {
        let entry = 20 + entry * 16;
        let key = keys
            + usize::from(u16::from_le_bytes([
                *bytes.get(entry)?,
                *bytes.get(entry + 1)?,
            ]));
        let named = bytes.get(key..)?.split(|b| *b == 0).next()?;
        if named == name {
            let value = values + number(bytes, entry + 12)? as usize;
            return bytes.get(value..)?.split(|b| *b == 0).next();
        }
    }
    None
}

fn cd(disc: &mut Disc) -> Option<Platform> {
    let first = disc.sector(0)?;
    if first.starts_with(b"SEGA SEGASATURN") {
        return Some(Platform::Saturn);
    }
    if first.starts_with(b"SEGA SEGAKATANA") {
        return Some(Platform::Dreamcast);
    }
    if first.starts_with(b"SEGADISCSYSTEM") || first.starts_with(b"SEGABOOTDISC") {
        return Some(Platform::SegaCd);
    }
    let volume = disc.sector(16)?;
    if volume.get(1..6) != Some(b"CD001") {
        return None;
    }
    let system = volume.get(8..40)?;
    if system.starts_with(b"PSP GAME") {
        return Some(Platform::Psp);
    }
    if !system.starts_with(b"PLAYSTATION") {
        return None;
    }
    // Both consoles name themselves alike. The file that says what to start tells them apart.
    let second = (disc.find("SYSTEM.CNF"))
        .and_then(|entry| disc.extent(&entry))
        .is_some_and(|text| text.windows(5).any(|part| part == b"BOOT2"));
    Some(if second {
        Platform::PlayStation2
    } else {
        Platform::PlayStation
    })
}

pub(super) fn number(bytes: &[u8], at: usize) -> Option<u32> {
    let part = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(part.try_into().ok()?))
}

/// The entry of this name in the list that a folder is.
fn entry_in<'a>(folder: &'a [u8], name: &[u8]) -> Option<&'a [u8]> {
    let mut at = 0;
    while at < folder.len() {
        let length = usize::from(folder[at]);
        if length == 0 {
            // Entries do not go over the end of a sector.
            at = (at / SECTOR as usize + 1) * SECTOR as usize;
            continue;
        }
        let entry = folder.get(at..at + length)?;
        let named = usize::from(*entry.get(32)?);
        let own = entry.get(33..33 + named)?;
        // Files have the number of their version behind them.
        let own = own.split(|b| *b == b';').next().unwrap_or(own);
        if own.eq_ignore_ascii_case(name) {
            return Some(entry);
        }
        at += length;
    }
    None
}

pub(super) struct Disc {
    file: File,
    /// Size of a sector, and where its data begins.
    sector: (u64, u64),
}

impl Disc {
    pub(super) fn open(path: &Path) -> Option<Self> {
        let mut disc = Self {
            file: File::open(path).ok()?,
            sector: (SECTOR, 0),
        };
        if let Some(start) = disc.read(0, 16)
            && start.starts_with(&SYNC)
        {
            // The first kind has its data right behind the head, the second one a bit later.
            disc.sector = (RAW_SECTOR, if start.get(15) == Some(&2) { 24 } else { 16 });
        }
        Some(disc)
    }

    fn read(&mut self, at: u64, length: usize) -> Option<Vec<u8>> {
        self.file.seek(SeekFrom::Start(at)).ok()?;
        let mut bytes = Vec::with_capacity(length.min(MOST));
        (&mut self.file)
            .take(length.min(MOST) as u64)
            .read_to_end(&mut bytes)
            .ok()?;
        (!bytes.is_empty()).then_some(bytes)
    }

    /// The code of a GameCube or Wii game, such as `GALE01`.
    pub(super) fn nintendo_id(&mut self) -> Option<[u8; 6]> {
        let start = self.read(0, 0x200)?;
        let (from, at) = match start.get(..4)? {
            b"RVZ\x01" | b"WIA\x01" => (0, 0x58),
            // The disc begins behind a list of its parts.
            b"WBFS" => (1 << start.get(8)?.min(&20), 0),
            b"CISO" => (0x8000, 0),
            _ => (0, 0),
        };
        let bytes = self.read(from, 0x200)?;
        nintendo(&bytes, at)?;
        bytes.get(at..at + 6)?.try_into().ok()
    }

    /// A text about a package for the PSP.
    pub(super) fn package_value(&mut self, name: &[u8]) -> Option<Vec<u8>> {
        let info = u64::from(number(&self.read(0, 64)?, 8)?);
        Some(value_of(&self.read(info, 4096)?, name)?.to_vec())
    }

    pub(super) fn sector(&mut self, number: u64) -> Option<Vec<u8>> {
        let (size, data) = self.sector;
        self.read(number * size + data, SECTOR as usize)
    }

    /// The entry of a file, whose place is written like `FOLDER\\FILE.EXT`.
    pub(super) fn find(&mut self, path: &str) -> Option<Vec<u8>> {
        let volume = self.sector(16)?;
        if volume.get(1..6) != Some(b"CD001") {
            return None;
        }
        let mut entry = volume.get(156..)?.to_vec();
        for name in path.split('\\') {
            let mut folder = self.extent(&entry)?;
            if folder.is_empty() {
                // Not every tool writes how long a folder is.
                folder = self.sector(u64::from(number(&entry, 2)?))?;
            }
            entry = entry_in(&folder, name.as_bytes())?.to_vec();
        }
        Some(entry)
    }

    /// The contents that an entry of a folder points to.
    pub(super) fn extent(&mut self, entry: &[u8]) -> Option<Vec<u8>> {
        let (from, length) = (u64::from(number(entry, 2)?), number(entry, 10)? as usize);
        let length = length.min(MOST);
        let mut bytes = Vec::with_capacity(length);
        for sector in 0..length.div_ceil(SECTOR as usize) as u64 {
            bytes.extend(self.sector(from + sector)?);
        }
        bytes.truncate(length);
        Some(bytes)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use anyhow::Result;

    fn put(bytes: &mut [u8], at: usize, part: &[u8]) {
        bytes[at..at + part.len()].copy_from_slice(part);
    }

    fn entry(name: &[u8], sector: u32, length: u32) -> Vec<u8> {
        let size = 33 + name.len() + (name.len() + 1) % 2;
        let mut entry = vec![0; size];
        entry[0] = size as u8;
        entry[32] = name.len() as u8;
        put(&mut entry, 2, &sector.to_le_bytes());
        put(&mut entry, 10, &length.to_le_bytes());
        put(&mut entry, 33, name);
        entry
    }

    /// A made-up disc with nothing but the marks that are looked for.
    pub fn disc(system: &[u8], starts: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0; 20 * 2048];
        put(&mut bytes, 16 * 2048 + 1, b"CD001");
        put(&mut bytes, 16 * 2048 + 8, system);
        put(&mut bytes, 16 * 2048 + 156, &entry(b"\0", 18, 2048));
        let mut folder = entry(b"\0", 18, 2048);
        folder.extend(entry(b"OTHER.BIN;1", 0, 0));
        if !starts.is_empty() {
            folder.extend(entry(b"SYSTEM.CNF;1", 19, starts.len() as u32));
        }
        put(&mut bytes, 18 * 2048, &folder);
        put(&mut bytes, 19 * 2048, starts);
        bytes
    }

    /// The same disc with everything around the data, as in a `.bin` file.
    pub fn raw(disc: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        for sector in disc.chunks(2048) {
            bytes.extend(SYNC);
            bytes.extend([0, 0, 0, 2]);
            bytes.extend([0; 8]);
            bytes.extend(sector);
            bytes.extend([0; 280]);
        }
        bytes
    }

    #[test]
    fn a_disc_tells_its_console() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("disc");
        let ps1 = disc(b"PLAYSTATION", b"BOOT = cdrom:\\SLUS_000.00;1");
        let ps2 = disc(b"PLAYSTATION", b"BOOT2 = cdrom0:\\SLUS_200.00;1");
        let marked = |at: usize, mark: &[u8]| {
            let mut bytes = vec![0; 0x9000];
            put(&mut bytes, at, mark);
            bytes
        };
        let with_start = |start: &[u8], at: usize, mark: &[u8]| {
            let mut bytes = marked(at, mark);
            put(&mut bytes, 0, start);
            bytes
        };
        let (gamecube, wii) = ([0xC2, 0x33, 0x9F, 0x3D], [0x5D, 0x1C, 0x9E, 0xA3]);
        for (bytes, platform) in [
            (raw(&ps1), Some(Platform::PlayStation)),
            (ps1, Some(Platform::PlayStation)),
            (disc(b"PLAYSTATION", b""), Some(Platform::PlayStation)),
            (raw(&ps2), Some(Platform::PlayStation2)),
            (ps2, Some(Platform::PlayStation2)),
            (disc(b"PSP GAME", b""), Some(Platform::Psp)),
            (disc(b"WINDOWS", b""), None),
            (marked(0x1C, &gamecube), Some(Platform::GameCube)),
            (marked(0x18, &wii), Some(Platform::Wii)),
            (with_start(b"RVZ\x01", 0x70, &wii), Some(Platform::Wii)),
            (
                with_start(b"CISO", 0x801C, &gamecube),
                Some(Platform::GameCube),
            ),
            (with_start(b"CISO", 0x100, b"x"), None),
            (marked(0x100, b"SEGA MEGA DRIVE"), Some(Platform::MegaDrive)),
            (marked(0, b"SEGA SEGASATURN "), Some(Platform::Saturn)),
            (b"# Read me".to_vec(), None),
            (Vec::new(), None),
        ] {
            std::fs::write(&path, bytes)?;
            assert_eq!(platform_of(&path), platform);
        }
        Ok(())
    }

    #[test]
    fn damaged_discs_are_only_unknown() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("disc");
        let whole = disc(b"PLAYSTATION", b"BOOT2 = x");
        // Cut off anywhere, or with nonsense in the places that say where to go on.
        for length in (0..whole.len()).step_by(997) {
            std::fs::write(&path, &whole[..length])?;
            platform_of(&path);
        }
        for at in [16 * 2048 + 158, 16 * 2048 + 166, 18 * 2048, 18 * 2048 + 32] {
            let mut bytes = whole.clone();
            put(&mut bytes, at, &[255; 4]);
            std::fs::write(&path, bytes)?;
            platform_of(&path);
        }
        Ok(())
    }

    #[test]
    fn packages_tell_the_first_playstation_from_the_psp() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("EBOOT.PBP");
        for (category, platform) in [(b"ME", Platform::PlayStation), (b"MG", Platform::Psp)] {
            let mut bytes = vec![0; 256];
            put(&mut bytes, 0, b"\0PBP");
            put(&mut bytes, 8, &40_u32.to_le_bytes());
            put(&mut bytes, 40, b"\0PSF");
            for (at, value) in [(48, 36_u32), (52, 48), (56, 1)] {
                put(&mut bytes, at, &value.to_le_bytes());
            }
            put(&mut bytes, 76, b"CATEGORY\0");
            put(&mut bytes, 88, category);
            std::fs::write(&path, bytes)?;
            assert_eq!(platform_of(&path), Some(platform));
        }
        Ok(())
    }
}
