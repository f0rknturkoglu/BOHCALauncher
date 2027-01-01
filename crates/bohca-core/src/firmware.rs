//! Which consoles need the program of the real one to start, and how those files are called.
//! BOHCA only says that one is missing and where emulators look for it. It does not bring one,
//! and it does not say where one is found.
use crate::emulation::{Emulator, Platform};

/// Files of which one is enough: each belongs to the consoles of one part of the world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Firmware {
    /// Seen from the folder in which the emulator looks.
    pub files: &'static [&'static str],
    /// The emulator knows it by what is in it, whatever it is called.
    pub by_content: Option<Content>,
    /// Only files with these endings need it; empty for all.
    only: &'static [&'static str],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Content {
    PlayStation,
    PlayStation2,
}

impl Firmware {
    pub fn is_needed_for(&self, ending: &str) -> bool {
        self.only.is_empty() || self.only.contains(&ending)
    }
}

const DISCS: &[&str] = &["cue", "chd", "ccd", "m3u"];

/// What a console needs to be played this way. Nothing where the emulator can do without, as
/// most can today. Follows what the makers of RetroArch's cores write about them.
pub fn needed(platform: Platform, emulator: Emulator, core: Option<&str>) -> Option<Firmware> {
    let of = |files, by_content, only| {
        Some(Firmware {
            files,
            by_content,
            only,
        })
    };
    const PLAYSTATION: &[&str] = &[
        "scph5500.bin",
        "scph5501.bin",
        "scph5502.bin",
        "ps1_rom.bin",
        "psxonpsp660.bin",
    ];
    match (emulator, core) {
        (Emulator::DuckStation, _) => of(&["scph5501.bin"], Some(Content::PlayStation), &[]),
        (Emulator::Pcsx2, _) => of(&["ps2.bin"], Some(Content::PlayStation2), &[]),
        (Emulator::RetroArch, Some(core)) => match (platform, core) {
            (Platform::PlayStation, "swanstation") => {
                of(PLAYSTATION, Some(Content::PlayStation), &[])
            }
            (Platform::PlayStation, "mednafen_psx" | "mednafen_psx_hw") => {
                of(PLAYSTATION, None, &[])
            }
            (Platform::PlayStation2, "pcsx2") => {
                of(&["pcsx2/bios/ps2.bin"], Some(Content::PlayStation2), &[])
            }
            (Platform::SegaCd, _) => of(
                &["bios_CD_U.bin", "bios_CD_E.bin", "bios_CD_J.bin"],
                None,
                &[],
            ),
            (Platform::Saturn, "mednafen_saturn") => {
                of(&["sega_101.bin", "mpr-17933.bin"], None, &[])
            }
            (Platform::Saturn, "kronos") => of(&["kronos/saturn_bios.bin"], None, &[]),
            (Platform::Saturn, "yabasanshiro") => of(&["saturn_bios.bin"], None, &[]),
            (Platform::PcEngine, _) => of(&["syscard3.pce"], None, DISCS),
            (Platform::Nes, _) => of(&["disksys.rom"], None, &["fds"]),
            (Platform::Lynx, "mednafen_lynx") => of(&["lynxboot.img"], None, &[]),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_cannot_do_without_asks_for_a_file() {
        let retro = |platform, core| needed(platform, Emulator::RetroArch, Some(core));
        assert!(retro(Platform::PlayStation, "mednafen_psx_hw").is_some());
        assert!(retro(Platform::PlayStation, "pcsx_rearmed").is_none());
        assert!(retro(Platform::Snes, "snes9x").is_none());
        assert!(needed(Platform::GameCube, Emulator::Dolphin, None).is_none());
        let disk = retro(Platform::Nes, "mesen");
        assert!(disk.is_some_and(|f| f.is_needed_for("fds") && !f.is_needed_for("nes")));
    }
}
