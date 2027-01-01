//! The code that a maker gave a game, such as `SLUS-01234`. Emulators name saves after it.
use super::{
    disc::{Disc, value_of},
    ending,
    identity::started_by,
    listed_in,
};
use bohca_core::emulation::Platform;
use std::path::Path;

/// Nothing for files that are packed in a way that BOHCA does not read.
pub fn code(platform: Platform, file: &Path) -> Option<String> {
    let listed = listed_in(file).into_iter().next();
    if ending(file) == "m3u" {
        let first = listed.filter(|first| ending(first) != "m3u")?;
        return code(platform, &first);
    }
    let file = listed.as_deref().unwrap_or(file);
    let mut disc = Disc::open(file)?;
    let text = match platform {
        Platform::GameCube | Platform::Wii => {
            let id = disc.nintendo_id()?;
            return id
                .iter()
                .all(u8::is_ascii_alphanumeric)
                .then(|| String::from_utf8_lossy(&id).into_owned());
        }
        Platform::Psp if ending(file) == "pbp" => disc.package_value(b"DISC_ID")?,
        Platform::Psp => {
            let entry = disc.find("PSP_GAME\\PARAM.SFO")?;
            value_of(&disc.extent(&entry)?, b"DISC_ID")?.to_vec()
        }
        Platform::PlayStation | Platform::PlayStation2 => {
            let (word, drive) = match platform {
                Platform::PlayStation => ("BOOT", "cdrom:"),
                _ => ("BOOT2", "cdrom0:"),
            };
            let entry = disc.find("SYSTEM.CNF")?;
            started_by(&disc.extent(&entry)?, word, drive)?.into_bytes()
        }
        _ => return None,
    };
    // `SLUS_012.34`, `SLUS01234` and `EXE\SLUS_012.34` are all the same one.
    let text = String::from_utf8_lossy(&text).to_ascii_uppercase();
    let name = text.rsplit('\\').next()?;
    let plain: String = name.chars().filter(char::is_ascii_alphanumeric).collect();
    let (letters, digits) = plain.split_at_checked(4)?;
    (letters.chars().all(|c| c.is_ascii_uppercase())
        && digits.len() == 5
        && digits.chars().all(|c| c.is_ascii_digit()))
    .then(|| format!("{letters}-{digits}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emulated::disc::tests as made_up;
    use anyhow::Result;

    #[test]
    fn a_disc_tells_its_code() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let known = |platform, name: &str, bytes: &[u8]| -> Result<Option<String>> {
            let path = folder.path().join(name);
            std::fs::write(&path, bytes)?;
            Ok(code(platform, &path))
        };
        let disc = made_up::disc(b"PLAYSTATION", b"BOOT = cdrom:\\SLUS_012.34;1\r\n");
        let expected = Some("SLUS-01234".to_owned());
        assert_eq!(known(Platform::PlayStation, "a.iso", &disc)?, expected);
        known(Platform::PlayStation, "a.bin", &made_up::raw(&disc))?;
        std::fs::write(
            folder.path().join("a.cue"),
            "FILE \"a.bin\" BINARY\n  TRACK 01 MODE2/2352\n",
        )?;
        let cue = folder.path().join("a.cue");
        assert_eq!(code(Platform::PlayStation, &cue), expected);
        assert_eq!(known(Platform::PlayStation2, "b.iso", &disc)?, None);
        let other = made_up::disc(b"PLAYSTATION", b"BOOT = cdrom:\\MAIN.EXE;1\r\n");
        assert_eq!(known(Platform::PlayStation, "c.iso", &other)?, None);

        let mut cube = vec![0; 0x200];
        cube[..6].copy_from_slice(b"GALE01");
        cube[0x1C..0x20].copy_from_slice(&[0xC2, 0x33, 0x9F, 0x3D]);
        let expected = Some("GALE01".to_owned());
        assert_eq!(known(Platform::GameCube, "m.iso", &cube)?, expected);
        let mut packed = vec![0; 0x58];
        packed[..4].copy_from_slice(b"RVZ\x01");
        packed.extend(&cube);
        assert_eq!(known(Platform::GameCube, "m.rvz", &packed)?, expected);
        for length in (0..disc.len()).step_by(997) {
            known(Platform::PlayStation, "d.iso", &disc[..length])?;
            known(Platform::Psp, "e.pbp", &disc[..length])?;
            known(Platform::Wii, "f.wbfs", &disc[..length])?;
        }
        Ok(())
    }
}
