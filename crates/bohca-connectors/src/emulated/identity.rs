//! Knows a game by what is in its file, in the way that emulators do for RetroAchievements.
//! Files are only read, and nothing of them leaves this PC.
use super::{
    disc::{Disc, number},
    ending, listed_in,
};
use bohca_core::emulation::Platform;
use md5::{Digest, Md5};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

pub type Identity = [u8; 16];

const SECTOR: u64 = 2048;
/// Emulators do not look further into a file either.
const MOST: u64 = 64 * 1024 * 1024;
/// Code that a game for the DS starts with.
const MOST_CODE: u32 = 16 * 1024 * 1024;
const LONGEST_ZIP_LIST: u64 = 4 * 1024 * 1024;
/// Folders in which arcade emulators look for games of other machines.
const WITH_ARCADE: [&str; 24] = [
    "channelf",
    "chf",
    "coleco",
    "colecovision",
    "fds",
    "gamegear",
    "genesis",
    "mastersystem",
    "megadriv",
    "megadrive",
    "msx",
    "msx1",
    "neocd",
    "nes",
    "ngp",
    "pce",
    "pcengine",
    "sg1000",
    "sgx",
    "sms",
    "spectrum",
    "supergrafx",
    "tg16",
    "zxspectrum",
];

/// Nothing for files that are packed in a way that BOHCA does not read, or that are damaged.
pub fn identity(platform: Platform, file: &Path) -> Option<Identity> {
    if platform == Platform::Arcade {
        // The parts inside differ between emulators, so the name is what counts.
        let name = file.file_stem()?.to_str()?;
        let folder = (file.parent().and_then(Path::file_name))
            .map(|folder| folder.to_string_lossy().to_ascii_lowercase());
        // Games of consoles that an arcade emulator plays have the console before their name.
        let console = folder.filter(|folder| WITH_ARCADE.contains(&folder.as_str()));
        return Some(match console {
            Some(console) => sum(&[console.as_bytes(), b"_", name.as_bytes()]),
            None => sum(&[name.as_bytes()]),
        });
    }
    if ending(file) == "m3u" {
        let first = listed_in(file).into_iter().next()?;
        return (ending(&first) != "m3u").then(|| identity(platform, &first))?;
    }
    match platform {
        Platform::Psp if ending(file) == "pbp" => Some(sum(&[&contents(platform, file)?])),
        Platform::PlayStation
        | Platform::PlayStation2
        | Platform::Psp
        | Platform::SegaCd
        | Platform::Saturn => of_disc(platform, file),
        Platform::GameCube => of_gamecube(file),
        // What starts these lies in other tracks or is encrypted.
        Platform::Dreamcast | Platform::Wii => None,
        Platform::PcEngine if matches!(ending(file).as_str(), "cue" | "chd" | "ccd") => None,
        _ => of_cartridge(platform, &contents(platform, file)?),
    }
}

fn sum(parts: &[&[u8]]) -> Identity {
    let mut sum = Md5::new();
    for part in parts {
        sum.update(part);
    }
    sum.finalize().into()
}

/// Leaves out what programs for copying cartridges put before the game.
fn of_cartridge(platform: Platform, bytes: &[u8]) -> Option<Identity> {
    let begins = |mark: &[u8]| bytes.starts_with(mark);
    let head = match platform {
        Platform::Nes if begins(b"NES\x1a") || begins(b"FDS\x1a") => 16,
        Platform::Snes if bytes.len() % 0x2000 == 512 => 512,
        Platform::PcEngine if bytes.len() & 512 != 0 => 512,
        Platform::Lynx if begins(b"LYNX\0") => 64,
        Platform::Atari7800 if bytes.get(1..10) == Some(b"ATARI7800") => 128,
        Platform::N64 => return of_n64(bytes),
        Platform::Ds => return of_ds(bytes),
        _ => 0,
    };
    let game = bytes.get(head..).filter(|game| !game.is_empty())?;
    Some(sum(&[game]))
}

/// Three kinds of files have the same bytes in another order.
fn of_n64(bytes: &[u8]) -> Option<Identity> {
    let order: [usize; 4] = match bytes.first()? {
        0x80 => return Some(sum(&[bytes])),
        0x37 => [1, 0, 3, 2],
        0x40 => [3, 2, 1, 0],
        _ => return None,
    };
    let mut bytes = bytes.to_vec();
    for part in bytes.as_chunks_mut::<4>().0 {
        let old = *part;
        for (new, from) in part.iter_mut().zip(order) {
            *new = old[from];
        }
    }
    Some(sum(&[&bytes]))
}

/// The head, the code for both processors, and the title with its picture.
fn of_ds(bytes: &[u8]) -> Option<Identity> {
    // Some copiers put their own head before that of the game.
    let copier = bytes.starts_with(&[0x2E, 0, 0, 0xEA])
        && bytes.get(0xB0..0xB4) == Some(&[0x44, 0x46, 0x96, 0]);
    let whole = bytes.len() as u64 == MOST;
    let bytes = if copier { bytes.get(512..)? } else { bytes };
    let code = |place: usize, length: usize| {
        let (from, length) = (number(bytes, place)?, number(bytes, length)?);
        (length <= MOST_CODE).then_some(())?;
        bytes.get(from as usize..(from as usize).checked_add(length as usize)?)
    };
    let title = number(bytes, 0x68)? as usize;
    let end = title.checked_add(0xA00)?;
    // What is missing at the end of a file counts as empty.
    if whole && end > bytes.len() {
        return None;
    }
    let mut icon = bytes.get(title..end.min(bytes.len()))?.to_vec();
    icon.resize(0xA00, 0);
    Some(sum(&[
        bytes.get(..0x160)?,
        code(0x20, 0x2C)?,
        code(0x30, 0x3C)?,
        &icon,
    ]))
}

/// The beginning of the file, or of the game inside an archive.
fn contents(platform: Platform, file: &Path) -> Option<Vec<u8>> {
    let kind = ending(file);
    let mut file = File::open(file).ok()?;
    if kind == "zip" {
        return unpacked(platform, &mut file);
    }
    if kind == "7z" {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MOST).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// The first file for this console in a zip archive.
fn unpacked(platform: Platform, file: &mut (impl Read + Seek)) -> Option<Vec<u8>> {
    // The end of the list of files, which a comment may follow.
    const END: usize = 22;
    let length = file.seek(SeekFrom::End(0)).ok()?;
    let tail = length.min(END as u64 + u64::from(u16::MAX));
    let bytes = part(file, length - tail, tail)?;
    let end = (bytes.windows(4).enumerate().rev())
        .find(|(_, mark)| *mark == b"PK\x05\x06")
        .and_then(|(at, _)| bytes.get(at..at + END))?;
    let (size, from) = (number(end, 12)?, number(end, 16)?);
    let list = part(file, u64::from(from), u64::from(size).min(LONGEST_ZIP_LIST))?;
    let mut at = 0;
    while list.get(at..at + 4) == Some(b"PK\x01\x02") {
        let entry = list.get(at..)?;
        let named = short(entry, 28)?;
        let name = String::from_utf8_lossy(entry.get(46..46 + named)?).into_owned();
        let kind = ending(Path::new(&name));
        if platform.takes(&kind) && !matches!(kind.as_str(), "zip" | "7z") {
            let (method, packed) = (short(entry, 10)?, u64::from(number(entry, 20)?));
            let from = u64::from(number(entry, 42)?);
            let head = part(file, from, 30)?;
            let from = from + 30 + (short(&head, 26)? + short(&head, 28)?) as u64;
            file.seek(SeekFrom::Start(from)).ok()?;
            let packed = file.take(packed);
            let mut bytes = Vec::new();
            match method {
                0 => packed.take(MOST).read_to_end(&mut bytes).ok()?,
                8 => (flate2::read::DeflateDecoder::new(packed).take(MOST))
                    .read_to_end(&mut bytes)
                    .ok()?,
                _ => return None,
            };
            return Some(bytes);
        }
        at += 46 + named + short(entry, 30)? + short(entry, 32)?;
    }
    None
}

fn short(bytes: &[u8], at: usize) -> Option<usize> {
    let part = bytes.get(at..at + 2)?;
    Some(usize::from(u16::from_le_bytes(part.try_into().ok()?)))
}

/// Nothing if the file ends before.
fn part(file: &mut (impl Read + Seek), from: u64, length: u64) -> Option<Vec<u8>> {
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut bytes = Vec::new();
    file.take(length).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 == length).then_some(bytes)
}

/// What starts the game, together with its name or its description.
fn of_disc(platform: Platform, file: &Path) -> Option<Identity> {
    let listed = listed_in(file).into_iter().next();
    let file = listed.as_deref().unwrap_or(file);
    if !matches!(ending(file).as_str(), "iso" | "bin" | "img" | "mdf") {
        return None;
    }
    let mut disc = Disc::open(file)?;
    let (starts, drive) = match platform {
        Platform::PlayStation => ("BOOT", "cdrom:"),
        Platform::PlayStation2 => ("BOOT2", "cdrom0:"),
        Platform::Psp => {
            let mut sum = Md5::new();
            for name in ["PSP_GAME\\PARAM.SFO", "PSP_GAME\\SYSDIR\\EBOOT.BIN"] {
                let entry = disc.find(name)?;
                add_file(&mut sum, &mut disc, &entry, None)?;
            }
            return Some(sum.finalize().into());
        }
        _ => {
            let first = disc.sector(0)?;
            let known =
                first.starts_with(b"SEGADISCSYSTEM  ") || first.starts_with(b"SEGA SEGASATURN ");
            return Some(sum(&[first.get(..512).filter(|_| known)?]));
        }
    };
    let about = disc.find("SYSTEM.CNF").and_then(|e| disc.extent(&e));
    let named = about.and_then(|text| started_by(&text, starts, drive));
    let (name, entry) = match named.and_then(|name| Some((disc.find(&name)?, name))) {
        Some((entry, name)) => (name, entry),
        None if platform == Platform::PlayStation => ("PSX.EXE".into(), disc.find("PSX.EXE")?),
        None => return None,
    };
    let mut length = None;
    if platform == Platform::PlayStation {
        let head = disc.sector(u64::from(number(&entry, 2)?))?;
        if head.starts_with(b"PS-X EX") {
            length = Some(number(&head, 28)?.checked_add(SECTOR as u32)?);
        }
    }
    let mut sum = Md5::new();
    sum.update(name.as_bytes());
    add_file(&mut sum, &mut disc, &entry, length)?;
    Some(sum.finalize().into())
}

/// The program in a line such as `BOOT = cdrom:\SLUS_000.00;1`.
fn started_by(text: &[u8], word: &str, drive: &str) -> Option<String> {
    let text = String::from_utf8_lossy(text);
    text.lines().find_map(|line| {
        let rest = line.strip_prefix(word)?.trim_start().strip_prefix('=')?;
        let rest = rest.trim_start();
        let rest = rest.strip_prefix(drive).unwrap_or(rest);
        let name = rest
            .trim_start_matches('\\')
            .split(|c: char| c.is_whitespace() || c == ';')
            .next()?;
        (!name.is_empty() && name.len() < 64).then(|| name.to_owned())
    })
}

fn add_file(sum: &mut Md5, disc: &mut Disc, entry: &[u8], length: Option<u32>) -> Option<()> {
    let from = u64::from(number(entry, 2)?);
    let length = u64::from(length.or_else(|| number(entry, 10))?).min(MOST);
    let mut left = length as usize;
    for sector in 0..length.div_ceil(SECTOR) {
        // A disc may end before what its list says.
        let Some(bytes) = disc.sector(from + sector) else {
            return (sector > 0).then_some(());
        };
        let part = &bytes[..bytes.len().min(left)];
        sum.update(part);
        left -= part.len();
    }
    Some(())
}

/// The head with the program that loads the game, and what the list of parts points to.
fn of_gamecube(file: &Path) -> Option<Identity> {
    if !matches!(ending(file).as_str(), "iso" | "gcm") {
        return None;
    }
    let mut file = File::open(file).ok()?;
    let mut read = |from, length| part(&mut file, from, length);
    let big = |bytes: &[u8], at: usize| -> Option<u32> {
        Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
    };
    const HEAD: u64 = 0x2440;
    let start = read(0, HEAD + 0x20)?;
    if start.get(0x1C..0x20)? != [0xC2, 0x33, 0x9F, 0x3D] {
        return None;
    }
    let loader = u64::from(big(&start, 0x2454)?) + u64::from(big(&start, 0x2458)?);
    let head = read(0, (HEAD + 0x20 + loader).min(1024 * 1024))?;
    let program = u64::from(big(&head, 0x420)?);
    let list = read(program, 0xD8)?;
    let mut sum = Md5::new();
    sum.update(&head);
    for part in 0..18 {
        let (from, length) = (big(&list, part * 4)?, big(&list, 0x90 + part * 4)?);
        if length > 0 {
            // Counted from the start of the disc, not of the program. That is not where the
            // parts are, but it is how these games were given their number.
            sum.update(read(u64::from(from), u64::from(length).min(MOST))?);
        }
    }
    Some(sum.finalize().into())
}

#[cfg(test)]
mod tests {
    use super::{super::disc::tests as made_up, *};
    use anyhow::{Context, Result};
    use std::io::Write;

    fn hex(identity: Identity) -> String {
        identity.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// A zip archive with a text and a game.
    fn zip(name: &str, game: &[u8], pack: bool) -> Result<Vec<u8>> {
        let (mut bytes, mut list) = (Vec::new(), Vec::new());
        for (name, content) in [("Read me.txt", &b"hello"[..]), (name, game)] {
            let packed = if pack {
                let mut packer = flate2::write::DeflateEncoder::new(Vec::new(), Default::default());
                packer.write_all(content)?;
                packer.finish()?
            } else {
                content.to_vec()
            };
            let method: u16 = if pack { 8 } else { 0 };
            let from = bytes.len() as u32;
            let sizes = [packed.len() as u32, content.len() as u32].map(u32::to_le_bytes);
            let about = |start: &[u8]| {
                let mut head = start.to_vec();
                head.extend([20, 0, 0, 0]);
                head.extend(method.to_le_bytes());
                head.extend([0; 8]);
                head.extend(sizes.concat());
                head.extend((name.len() as u16).to_le_bytes());
                head.extend([0, 0]);
                head
            };
            bytes.extend(about(b"PK\x03\x04"));
            bytes.extend(name.as_bytes());
            bytes.extend(&packed);
            list.extend(about(b"PK\x01\x02\x14\0"));
            list.extend([0; 10]);
            list.extend(from.to_le_bytes());
            list.extend(name.as_bytes());
        }
        let from = bytes.len() as u32;
        bytes.extend(&list);
        bytes.extend(b"PK\x05\x06");
        bytes.extend([0; 8]);
        bytes.extend((list.len() as u32).to_le_bytes());
        bytes.extend(from.to_le_bytes());
        bytes.extend([7, 0]);
        bytes.extend(b"comment");
        Ok(bytes)
    }

    #[test]
    fn a_cartridge_is_known_without_what_copiers_add() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let known = |platform, name: &str, bytes: &[u8]| -> Result<Option<String>> {
            let path = folder.path().join(name);
            std::fs::write(&path, bytes)?;
            Ok(identity(platform, &path).map(hex))
        };
        let with = |head: &[u8], length: usize, game: &[u8]| {
            let mut bytes = head.to_vec();
            bytes.resize(length, 0);
            bytes.extend(game);
            bytes
        };
        // The well-known sum of these letters.
        let abc = Some("900150983cd24fb0d6963f7d28e17f72".to_owned());
        assert_eq!(known(Platform::GameBoy, "a.gb", b"abc")?, abc);
        assert_eq!(
            known(Platform::Nes, "a.nes", &with(b"NES\x1a", 16, b"abc"))?,
            abc
        );
        assert_eq!(
            known(Platform::Lynx, "a.lnx", &with(b"LYNX\0", 64, b"abc"))?,
            abc
        );
        let atari = with(b"\x01ATARI7800", 128, b"abc");
        assert_eq!(known(Platform::Atari7800, "a.a78", &atari)?, abc);
        let game = vec![7; 0x2000];
        let plain = known(Platform::Snes, "a.sfc", &game)?;
        assert_eq!(
            known(Platform::Snes, "a.smc", &with(b"", 512, &game))?,
            plain
        );
        assert_eq!(
            known(Platform::PcEngine, "a.pce", &with(b"", 512, &game))?,
            plain
        );
        assert_eq!(known(Platform::GameBoy, "empty.gb", b"")?, None);
        for pack in [false, true] {
            let archive = zip("Game (USA).sfc", &game, pack)?;
            assert_eq!(known(Platform::Snes, "a.zip", &archive)?, plain);
            // Nothing in it is for this console.
            assert_eq!(known(Platform::N64, "b.zip", &archive)?, None);
            for length in (0..archive.len()).step_by(7) {
                known(Platform::Snes, "c.zip", &archive[..length])?;
            }
        }
        // Three orders of the same bytes.
        let n64 = known(
            Platform::N64,
            "a.z64",
            &[0x80, 0x37, 0x12, 0x40, 1, 2, 3, 4],
        )?;
        assert!(n64.is_some());
        for (name, bytes) in [
            ("a.v64", [0x37, 0x80, 0x40, 0x12, 2, 1, 4, 3]),
            ("a.n64", [0x40, 0x12, 0x37, 0x80, 4, 3, 2, 1]),
        ] {
            assert_eq!(known(Platform::N64, name, &bytes)?, n64);
        }
        // An arcade game is its name, whatever is in the file.
        assert_eq!(known(Platform::Arcade, "abc.zip", b"")?, abc);
        assert_eq!(known(Platform::Snes, "a.7z", &game)?, None);
        let of = |path: &str| identity(Platform::Arcade, Path::new(path)).map(hex);
        // Values from the tests of RetroAchievements.
        assert_eq!(
            of("C:\\roms\\game.zip").as_deref(),
            Some("c8d46d341bea4fd5bff866a65ff8aea9")
        );
        assert_eq!(
            of("C:\\roms\\NES\\game.zip").as_deref(),
            Some("9b7aad36b365712fc93728088de4c209")
        );
        Ok(())
    }

    #[test]
    fn a_ds_game_is_known_by_its_code() -> Result<()> {
        let mut game = vec![1; 0x2000];
        for (at, value) in [
            (0x20, 0x400_u32),
            (0x2C, 16),
            (0x30, 0x800),
            (0x3C, 32),
            (0x68, 0x1000),
        ] {
            game[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        let before = of_ds(&game).context("not known")?;
        game[0x300] = 9;
        assert_eq!(of_ds(&game), Some(before));
        game[0x401] = 9;
        assert_ne!(of_ds(&game), Some(before));
        game[0x2F] = 255;
        assert_eq!(of_ds(&game), None);
        assert_eq!(of_ds(&game[..0x40]), None);
        Ok(())
    }

    #[test]
    fn a_disc_is_known_by_what_it_starts() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let known = |platform, name: &str, bytes: &[u8]| -> Result<Option<Identity>> {
            let path = folder.path().join(name);
            std::fs::write(&path, bytes)?;
            Ok(identity(platform, &path))
        };
        // The made-up disc has another file at its very beginning, without contents.
        let disc = made_up::disc(b"PLAYSTATION", b"BOOT = cdrom:\\OTHER.BIN;1\r\nTCB = 4\r\n");
        let expected = Some(sum(&[b"OTHER.BIN"]));
        assert_eq!(known(Platform::PlayStation, "a.iso", &disc)?, expected);
        let raw = made_up::raw(&disc);
        assert_eq!(known(Platform::PlayStation, "a.bin", &raw)?, expected);
        std::fs::write(
            folder.path().join("a.cue"),
            "FILE \"a.bin\" BINARY\n  TRACK 01 MODE2/2352\n",
        )?;
        std::fs::write(folder.path().join("a.m3u"), "a.cue\n")?;
        for name in ["a.cue", "a.m3u"] {
            let path = folder.path().join(name);
            assert_eq!(identity(Platform::PlayStation, &path), expected);
        }
        // Nothing for the second PlayStation starts here.
        assert_eq!(known(Platform::PlayStation2, "b.iso", &disc)?, None);
        assert_eq!(known(Platform::PlayStation, "a.chd", &disc)?, None);
        let mut saturn = b"SEGA SEGASATURN ".to_vec();
        saturn.resize(4096, 3);
        let expected = Some(sum(&[&saturn[..512]]));
        assert_eq!(known(Platform::Saturn, "s.iso", &saturn)?, expected);
        assert_eq!(known(Platform::Saturn, "t.iso", &disc)?, None);
        for length in (0..disc.len()).step_by(997) {
            known(Platform::PlayStation, "c.iso", &disc[..length])?;
            known(Platform::GameCube, "d.iso", &disc[..length])?;
        }
        Ok(())
    }

    #[test]
    fn a_gamecube_disc_is_known_by_its_program() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("a.iso");
        let mut disc = vec![0; 0x4000];
        disc[0x1C..0x20].copy_from_slice(&[0xC2, 0x33, 0x9F, 0x3D]);
        for (at, value) in [
            (0x2454, 0x40_u32),
            (0x420, 0x3000),
            (0x3000, 0x100),
            (0x3090, 4),
        ] {
            disc[at..at + 4].copy_from_slice(&value.to_be_bytes());
        }
        disc[0x100..0x104].copy_from_slice(b"code");
        std::fs::write(&path, &disc)?;
        let expected = Some(sum(&[&disc[..0x24A0], b"code"]));
        assert_eq!(identity(Platform::GameCube, &path), expected);
        std::fs::write(&path, &disc[..0x3050])?;
        assert_eq!(identity(Platform::GameCube, &path), None);
        Ok(())
    }
}
