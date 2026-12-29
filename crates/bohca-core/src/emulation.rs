//! Consoles whose games BOHCA lists, and the emulators that play them.
//! Only names and rules are here; files are looked at elsewhere.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

macro_rules! platforms {
    ($($name:ident $key:literal $label:literal
       folders [$($folder:literal),*] files [$($file:literal),*]
       also [$($also:literal),*] cores [$($core:literal),*];)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        pub enum Platform {
            $(#[serde(rename = $key)] $name,)*
        }
        impl Platform {
            pub const ALL: &[Self] = &[$(Self::$name),*];
            pub fn key(self) -> &'static str {
                match self { $(Self::$name => $key,)* }
            }
            /// A product name, the same in every language.
            pub fn name(self) -> &'static str {
                match self { $(Self::$name => $label,)* }
            }
            /// Usual names of folders with its games, in small letters and digits only.
            fn folders(self) -> &'static [&'static str] {
                match self { $(Self::$name => &[$($folder),*],)* }
            }
            /// Endings that only this platform has.
            fn own_files(self) -> &'static [&'static str] {
                match self { $(Self::$name => &[$($file),*],)* }
            }
            /// Endings that it shares with others.
            fn shared_files(self) -> &'static [&'static str] {
                match self { $(Self::$name => &[$($also),*],)* }
            }
            /// Fitting cores of RetroArch, the best one first.
            pub fn cores(self) -> &'static [&'static str] {
                match self { $(Self::$name => &[$($core),*],)* }
            }
        }
    };
}
platforms! {
    Nes "nes" "NES"
        folders ["nes", "famicom", "fc", "entertainmentsystem", "nintendoentertainmentsystem"]
        files ["nes", "unf", "unif", "fds"] also ["zip", "7z"]
        cores ["mesen", "nestopia", "fceumm", "quicknes"];
    Snes "snes" "SNES"
        folders ["snes", "superfamicom", "sfc", "supernintendo", "superentertainmentsystem", "supernintendoentertainmentsystem"]
        files ["sfc", "smc"] also ["zip", "7z"]
        cores ["snes9x", "bsnes", "mesen-s", "bsnes_mercury_balanced"];
    N64 "n64" "Nintendo 64"
        folders ["n64", "64"]
        files ["n64", "z64", "v64"] also ["zip", "7z"]
        cores ["mupen64plus_next", "parallel_n64"];
    GameCube "gamecube" "GameCube"
        folders ["gamecube", "gc", "ngc"]
        files ["gcm"] also ["iso", "rvz", "wia", "gcz", "ciso", "m3u"]
        cores ["dolphin"];
    Wii "wii" "Wii"
        folders ["wii"]
        files ["wbfs", "wad"] also ["iso", "rvz", "wia", "gcz", "ciso"]
        cores ["dolphin"];
    GameBoy "gb" "Game Boy"
        folders ["gb", "gameboy"]
        files ["gb"] also ["zip", "7z"]
        cores ["gambatte", "sameboy", "mgba", "gearboy"];
    GameBoyColor "gbc" "Game Boy Color"
        folders ["gbc", "gameboycolor"]
        files ["gbc"] also ["zip", "7z"]
        cores ["gambatte", "sameboy", "mgba", "gearboy"];
    GameBoyAdvance "gba" "Game Boy Advance"
        folders ["gba", "gameboyadvance"]
        files ["gba"] also ["zip", "7z"]
        cores ["mgba", "vba_next", "vbam", "gpsp"];
    Ds "nds" "Nintendo DS"
        folders ["nds", "ds"]
        files ["nds"] also ["zip", "7z"]
        cores ["melondsds", "melonds", "desmume"];
    MasterSystem "mastersystem" "Master System"
        folders ["mastersystem", "sms", "mastersystemmarkiii"]
        files ["sms"] also ["zip", "7z"]
        cores ["genesis_plus_gx", "picodrive", "gearsystem"];
    GameGear "gamegear" "Game Gear"
        folders ["gamegear", "gg"]
        files ["gg"] also ["zip", "7z"]
        cores ["genesis_plus_gx", "gearsystem"];
    MegaDrive "megadrive" "Mega Drive"
        folders ["megadrive", "genesis", "md", "megadrivegenesis"]
        files ["gen", "smd"] also ["md", "bin", "zip", "7z"]
        cores ["genesis_plus_gx", "picodrive", "blastem"];
    SegaCd "segacd" "Mega-CD"
        folders ["segacd", "megacd", "scd", "megacdsegacd"]
        files [] also ["cue", "chd", "iso", "bin", "m3u"]
        cores ["genesis_plus_gx", "picodrive"];
    Saturn "saturn" "Saturn"
        folders ["saturn"]
        files [] also ["cue", "chd", "ccd", "mds", "iso", "bin", "m3u"]
        cores ["mednafen_saturn", "kronos", "yabasanshiro", "yabause"];
    Dreamcast "dreamcast" "Dreamcast"
        folders ["dreamcast", "dc"]
        files ["gdi", "cdi"] also ["cue", "chd", "m3u"]
        cores ["flycast"];
    PlayStation "ps1" "PlayStation"
        folders ["ps1", "psx", "psone", "playstation", "playstation1"]
        files ["ecm"] also ["cue", "chd", "bin", "img", "iso", "pbp", "ccd", "mds", "m3u"]
        cores ["swanstation", "mednafen_psx_hw", "mednafen_psx", "pcsx_rearmed"];
    PlayStation2 "ps2" "PlayStation 2"
        folders ["ps2", "playstation2"]
        files [] also ["iso", "chd", "cso", "zso", "gz", "bin", "cue", "img", "mdf"]
        cores ["pcsx2"];
    Psp "psp" "PSP"
        folders ["psp", "playstationportable"]
        files [] also ["iso", "cso", "chd", "pbp"]
        cores ["ppsspp"];
    PcEngine "pcengine" "PC Engine"
        folders ["pcengine", "tg16", "turbografx16", "turbografx", "pcengineturbografx16"]
        files ["pce"] also ["cue", "chd", "ccd", "m3u", "zip", "7z"]
        cores ["mednafen_pce", "mednafen_pce_fast", "geargrafx"];
    NeoGeoPocket "ngp" "Neo Geo Pocket"
        folders ["ngp", "ngpc", "neogeopocket", "neogeopocketcolor"]
        files ["ngp", "ngc"] also ["zip", "7z"]
        cores ["mednafen_ngp", "race"];
    WonderSwan "wonderswan" "WonderSwan"
        folders ["wonderswan", "wonderswancolor", "ws", "wsc"]
        files ["ws", "wsc"] also ["zip", "7z"]
        cores ["mednafen_wswan"];
    Atari2600 "atari2600" "Atari 2600"
        folders ["atari2600", "2600"]
        files ["a26"] also ["bin", "zip", "7z"]
        cores ["stella", "stella2014"];
    Atari7800 "atari7800" "Atari 7800"
        folders ["atari7800", "7800"]
        files ["a78"] also ["bin", "zip", "7z"]
        cores ["prosystem"];
    Lynx "lynx" "Atari Lynx"
        folders ["lynx", "atarilynx"]
        files ["lnx"] also ["zip", "7z"]
        cores ["handy", "mednafen_lynx"];
}

/// Makers that collections put before the name of a console, as in "Sony - PlayStation".
const MAKERS: [&str; 7] = ["nintendo", "sony", "sega", "nec", "snk", "bandai", "atari"];

impl Platform {
    pub fn parse(key: &str) -> Option<Self> {
        (Self::ALL.iter().copied()).find(|platform| platform.key() == key)
    }
    /// The one whose games a folder of this name usually has.
    pub fn of_folder(name: &str) -> Option<Self> {
        let name: String = (name.chars())
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .collect();
        let find = |name: &str| (Self::ALL.iter().copied()).find(|p| p.folders().contains(&name));
        find(&name).or_else(|| {
            MAKERS
                .iter()
                .find_map(|maker| find(name.strip_prefix(maker)?))
        })
    }
    /// The only one with files of this ending. `ending` is in small letters.
    pub fn of_ending(ending: &str) -> Option<Self> {
        (Self::ALL.iter().copied()).find(|platform| platform.own_files().contains(&ending))
    }
    pub fn takes(self, ending: &str) -> bool {
        self.own_files().contains(&ending) || self.shared_files().contains(&ending)
    }
    /// Its own emulators, before RetroArch.
    pub fn emulators(self) -> &'static [Emulator] {
        match self {
            Self::GameCube | Self::Wii => &[Emulator::Dolphin, Emulator::RetroArch],
            Self::PlayStation => &[Emulator::DuckStation, Emulator::RetroArch],
            Self::PlayStation2 => &[Emulator::Pcsx2, Emulator::RetroArch],
            Self::Psp => &[Emulator::Ppsspp, Emulator::RetroArch],
            _ => &[Emulator::RetroArch],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Emulator {
    RetroArch,
    Dolphin,
    Pcsx2,
    DuckStation,
    Ppsspp,
}
impl Emulator {
    pub const ALL: [Self; 5] = [
        Self::RetroArch,
        Self::Dolphin,
        Self::Pcsx2,
        Self::DuckStation,
        Self::Ppsspp,
    ];
    pub fn key(self) -> &'static str {
        match self {
            Self::RetroArch => "retroarch",
            Self::Dolphin => "dolphin",
            Self::Pcsx2 => "pcsx2",
            Self::DuckStation => "duckstation",
            Self::Ppsspp => "ppsspp",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::RetroArch => "RetroArch",
            Self::Dolphin => "Dolphin",
            Self::Pcsx2 => "PCSX2",
            Self::DuckStation => "DuckStation",
            Self::Ppsspp => "PPSSPP",
        }
    }
    /// Recognises a program by its name.
    pub fn of_program(program: &Path) -> Option<Self> {
        let name = program.file_name()?.to_str()?.to_ascii_lowercase();
        let name = name.strip_suffix(".exe")?;
        match name {
            "retroarch" => Some(Self::RetroArch),
            "dolphin" => Some(Self::Dolphin),
            "ppssppwindows" | "ppssppwindows64" | "ppssppwindowsarm64" => Some(Self::Ppsspp),
            _ if name.starts_with("pcsx2-qt") => Some(Self::Pcsx2),
            _ if name.starts_with("duckstation-qt") => Some(Self::DuckStation),
            _ => None,
        }
    }
    /// What it has to be told to start a game and to close when the game ends. Everything else,
    /// such as full screen, is left to its own settings.
    pub fn arguments(self, core: Option<&Path>, file: &Path) -> Vec<PathBuf> {
        let mut arguments: Vec<PathBuf> = match self {
            Self::RetroArch => (core.iter())
                .flat_map(|core| ["-L".into(), core.to_path_buf()])
                .collect(),
            Self::Dolphin => vec!["-b".into(), "-e".into()],
            Self::Pcsx2 | Self::DuckStation => vec!["-batch".into(), "--".into()],
            Self::Ppsspp => Vec::new(),
        };
        arguments.push(file.to_path_buf());
        arguments
    }
}

/// An emulator on this PC.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub emulator: Emulator,
    pub program: PathBuf,
    /// Those of RetroArch, by name, such as `snes9x`.
    pub cores: Vec<(String, PathBuf)>,
}

/// One way to play the games of a platform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Way {
    pub emulator: Emulator,
    pub program: PathBuf,
    pub core: Option<(String, PathBuf)>,
}
impl Way {
    /// Stays the same when the emulator moves.
    pub fn key(&self) -> String {
        match &self.core {
            Some((core, _)) => format!("{}/{core}", self.emulator.key()),
            None => self.emulator.key().into(),
        }
    }
    pub fn name(&self) -> String {
        match &self.core {
            Some((core, _)) => format!("{} · {core}", self.emulator.name()),
            None => self.emulator.name().into(),
        }
    }
}

/// All ways to play a platform with what is installed, the usual one first.
pub fn ways(platform: Platform, installed: &[Installed]) -> Vec<Way> {
    let mut ways = Vec::new();
    for emulator in platform.emulators() {
        let Some(found) = installed.iter().find(|i| i.emulator == *emulator) else {
            continue;
        };
        let way = |core| Way {
            emulator: *emulator,
            program: found.program.clone(),
            core,
        };
        if *emulator == Emulator::RetroArch {
            let cores = (platform.cores().iter())
                .filter_map(|name| found.cores.iter().find(|(core, _)| core == name));
            ways.extend(cores.map(|core| way(Some(core.clone()))));
        } else {
            ways.push(way(None));
        }
    }
    ways
}

/// The chosen way if it is still there, else the usual one.
pub fn chosen_way(ways: Vec<Way>, choice: Option<&String>) -> Option<Way> {
    let at = choice.and_then(|key| ways.iter().position(|way| way.key() == *key));
    ways.into_iter().nth(at.unwrap_or(0))
}

/// A folder with the person's own games.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RomFolder {
    pub path: PathBuf,
    /// Nothing means that BOHCA finds it out for each file.
    #[serde(default)]
    pub platform: Option<Platform>,
}

/// The name without "(Disc 2)", and the number of the disc.
pub fn without_disc(name: &str) -> (String, Option<u32>) {
    let small = name.to_ascii_lowercase();
    for word in ["disc", "disk", "cd"] {
        for (open, close) in [('(', ')'), ('[', ']')] {
            let Some(start) = small.find(&format!("{open}{word}")) else {
                continue;
            };
            let Some(end) = small[start..].find(close).map(|end| start + end) else {
                continue;
            };
            let said = small[start + 1 + word.len()..end].trim();
            let first = said.split_whitespace().next().unwrap_or_default();
            let number = match first.as_bytes() {
                [letter @ b'a'..=b'f'] => Some(u32::from(letter - b'a') + 1),
                _ => first.parse().ok(),
            };
            if let Some(number) = number {
                let rest = format!("{} {}", name[..start].trim_end(), name[end + 1..].trim());
                return (rest.trim().into(), Some(number));
            }
        }
    }
    (name.into(), None)
}

/// Turns the name of a file into that of the game: "Legend of Zelda, The - The Minish Cap (Europe)"
/// becomes "The Legend of Zelda: The Minish Cap".
pub fn title_of(name: &str) -> String {
    let mut name = name.trim();
    // Tools for the PlayStation 2 write the number of the disc first: "SLUS_203.12.Name".
    if let Some((serial, rest)) = name.split_at_checked(12)
        && serial.bytes().enumerate().all(|(i, b)| match i {
            0..=3 => b.is_ascii_alphabetic(),
            4 => b"_-".contains(&b),
            8 | 11 => b == b'.',
            _ => b.is_ascii_digit(),
        })
        && !rest.trim().is_empty()
    {
        name = rest;
    }
    let end = (name.char_indices())
        .find(|(at, c)| *at > 0 && "([".contains(*c))
        .map_or(name.len(), |(at, _)| at);
    let mut title = name[..end].trim().to_owned();
    if !title.contains(' ') {
        title = title.replace('_', " ");
    }
    let (main, sub) = match title.split_once(" - ") {
        Some((main, sub)) => (main.trim(), Some(sub.trim())),
        None => (title.trim(), None),
    };
    let main = ["The", "A", "An"]
        .iter()
        .find_map(|word| {
            Some(format!(
                "{word} {}",
                main.strip_suffix(&format!(", {word}"))?
            ))
        })
        .unwrap_or_else(|| main.into());
    let title = sub.map_or(main.clone(), |sub| format!("{main}: {sub}"));
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() { name.into() } else { title }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_files_become_titles() {
        for (file, title) in [
            (
                "Legend of Zelda, The - The Minish Cap (Europe) (En,Fr)",
                "The Legend of Zelda: The Minish Cap",
            ),
            ("Final_Fantasy_VII", "Final Fantasy VII"),
            ("SLUS_203.12.Some Game", "Some Game"),
            ("Spider-Man 2 [!]", "Spider-Man 2"),
            ("[Odd]", "[Odd]"),
            ("Şehir, The (Türkiye)", "The Şehir"),
        ] {
            assert_eq!(title_of(file), title);
        }
    }

    #[test]
    fn discs_of_one_game_share_a_name() {
        assert_eq!(
            without_disc("Some Game (USA) (Disc 2) (Rev 1)"),
            ("Some Game (USA) (Rev 1)".into(), Some(2))
        );
        assert_eq!(without_disc("Ş (Disk B)"), ("Ş".into(), Some(2)));
        assert_eq!(without_disc("Game (CD1 of 3)"), ("Game".into(), Some(1)));
        // A word that only begins alike says nothing.
        assert_eq!(without_disc("Game (Discovery)").1, None);
    }

    #[test]
    fn folders_and_endings_tell_the_platform() {
        for (name, platform) in [
            ("PS2", Some(Platform::PlayStation2)),
            ("Sony - PlayStation 2", Some(Platform::PlayStation2)),
            (
                "Nintendo - Game Boy Advance",
                Some(Platform::GameBoyAdvance),
            ),
            ("Nintendo - GameCube", Some(Platform::GameCube)),
            ("Atari - 2600", Some(Platform::Atari2600)),
            ("Games", None),
            ("Sony", None),
        ] {
            assert_eq!(Platform::of_folder(name), platform, "{name}");
        }
        assert_eq!(Platform::of_ending("sfc"), Some(Platform::Snes));
        assert_eq!(Platform::of_ending("iso"), None);
        let mut endings = std::collections::HashSet::new();
        let mut folders = std::collections::HashSet::new();
        for platform in Platform::ALL {
            assert_eq!(Platform::parse(platform.key()), Some(*platform));
            assert!(platform.own_files().iter().all(|e| endings.insert(*e)));
            assert!(platform.folders().iter().all(|f| folders.insert(*f)));
        }
        for platform in Platform::ALL {
            assert!(platform.shared_files().iter().all(|e| !endings.contains(e)));
        }
    }

    #[test]
    fn a_platform_is_played_with_what_is_installed() {
        let core = |name: &str| (name.to_owned(), PathBuf::from(format!("{name}.dll")));
        let installed = [
            Installed {
                emulator: Emulator::RetroArch,
                program: "r.exe".into(),
                cores: vec![core("snes9x"), core("swanstation"), core("bsnes")],
            },
            Installed {
                emulator: Emulator::DuckStation,
                program: "d.exe".into(),
                cores: vec![],
            },
        ];
        let keys =
            |platform| -> Vec<String> { ways(platform, &installed).iter().map(Way::key).collect() };
        assert_eq!(
            keys(Platform::Snes),
            ["retroarch/snes9x", "retroarch/bsnes"]
        );
        assert_eq!(
            keys(Platform::PlayStation),
            ["duckstation", "retroarch/swanstation"]
        );
        assert!(keys(Platform::Wii).is_empty());
        let pick = |choice: &str| {
            chosen_way(ways(Platform::Snes, &installed), Some(&choice.into())).map(|w| w.key())
        };
        assert_eq!(pick("retroarch/bsnes").as_deref(), Some("retroarch/bsnes"));
        assert_eq!(pick("gone").as_deref(), Some("retroarch/snes9x"));
    }

    #[test]
    fn programs_are_known_by_name_and_told_what_to_start() {
        for (name, emulator) in [
            ("retroarch.exe", Some(Emulator::RetroArch)),
            ("Dolphin.exe", Some(Emulator::Dolphin)),
            ("pcsx2-qtx64-avx2.exe", Some(Emulator::Pcsx2)),
            (
                "duckstation-qt-x64-ReleaseLTCG.exe",
                Some(Emulator::DuckStation),
            ),
            ("PPSSPPWindows64.exe", Some(Emulator::Ppsspp)),
            ("DolphinTool.exe", None),
            ("retroarch", None),
        ] {
            assert_eq!(Emulator::of_program(Path::new(name)), emulator, "{name}");
        }
        let line = |emulator: Emulator, core| -> Vec<String> {
            (emulator.arguments(core, Path::new("a b.iso")).iter())
                .map(|part| part.display().to_string())
                .collect()
        };
        let core = Some(Path::new("c.dll"));
        assert_eq!(line(Emulator::RetroArch, core), ["-L", "c.dll", "a b.iso"]);
        assert_eq!(line(Emulator::Dolphin, None), ["-b", "-e", "a b.iso"]);
        assert_eq!(line(Emulator::Pcsx2, None), ["-batch", "--", "a b.iso"]);
        assert_eq!(line(Emulator::Ppsspp, None), ["a b.iso"]);
    }
}
