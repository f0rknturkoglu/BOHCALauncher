//! Where emulators keep the saves of a game: files named after it, or a memory card that may hold
//! those of other games as well. Only their usual folders and their own settings are read.
use crate::{
    firmware::{dolphin_home, duckstation_home, pcsx2_home, ppsspp_home, said},
    retroarch::RetroArch,
    save_places::{FoundBy, FoundSaves, SavePlace, measure},
};
use bohca_core::{emulation::Emulator, saves::title_key};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

/// A game as its emulator knows it.
pub struct Played<'a> {
    pub title: &'a str,
    pub file: &'a Path,
    /// Short name of RetroArch's core, such as `snes9x`.
    pub core: Option<&'a str>,
    /// The maker's code, such as `SLUS-01234` or `GALE01`.
    pub code: Option<&'a str>,
}

/// Places by their folder, and whether saves of other games lie there too.
#[derive(Default)]
struct Found {
    places: BTreeMap<PathBuf, Vec<String>>,
    with_others: bool,
}

impl Found {
    fn file(&mut self, path: &Path) {
        if let (Some(folder), Some(name)) = (path.parent(), path.file_name()) {
            let names = self.places.entry(folder.to_path_buf()).or_default();
            let name = name.to_string_lossy().into_owned();
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }

    /// A folder that belongs to this game alone.
    fn folder(&mut self, path: PathBuf) {
        self.places.insert(path, Vec::new());
    }
}

/// Nothing is found when the emulator was never used for the game.
pub fn find(emulator: Emulator, program: &Path, game: &Played) -> FoundSaves {
    let mut found = Found::default();
    match emulator {
        Emulator::RetroArch => retroarch(program, game, &mut found),
        Emulator::Dolphin => dolphin(program, game, &mut found),
        Emulator::Pcsx2 => pcsx2(program, game, &mut found),
        Emulator::DuckStation => duckstation(program, game, &mut found),
        Emulator::Ppsspp => ppsspp(program, game, &mut found),
    };
    if found.places.is_empty() {
        return FoundSaves::default();
    }
    let places: Vec<SavePlace> = (found.places.into_iter())
        .map(|(folder, mut only)| {
            only.sort();
            SavePlace { folder, only }
        })
        .collect();
    let (files, bytes) = measure(&places);
    FoundSaves {
        by: FoundBy::Emulator,
        places,
        files,
        bytes,
        with_others: found.with_others,
        ..FoundSaves::default()
    }
}

/// Files and folders in a folder, with their names.
fn inside(folder: &Path) -> Vec<(String, PathBuf)> {
    (fs::read_dir(folder).into_iter().flatten().flatten())
        .map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            (name, entry.path())
        })
        .collect()
}

fn starts_with(name: &str, start: &str) -> bool {
    (name.get(..start.len())).is_some_and(|begins| begins.eq_ignore_ascii_case(start))
}

/// It names saves and states after the file of the game, often in a folder for each core.
fn retroarch(program: &Path, game: &Played, found: &mut Found) {
    let (Some(retroarch), Some(stem)) = (RetroArch::of(program), game.file.file_stem()) else {
        return;
    };
    let start = format!("{}.", stem.to_string_lossy());
    let core = game.core.and_then(|core| retroarch.name_of_core(core));
    for (folder, is_save) in retroarch.saves(game.file) {
        let fits = |folder: &Path| -> Vec<PathBuf> {
            (inside(folder).into_iter())
                .filter(|(name, path)| {
                    let rest = name.get(start.len()..).unwrap_or_default();
                    starts_with(name, &start) && is_save(rest) && path.is_file()
                })
                .map(|(_, path)| path)
                .collect()
        };
        // The same game may have been tried with another core, which has its own saves.
        let own = core.as_ref().map(|core| fits(&folder.join(core)));
        let mut files = own.unwrap_or_default();
        if files.is_empty() {
            files = fits(&folder);
        }
        if files.is_empty() {
            let sorted = inside(&folder)
                .into_iter()
                .filter(|(_, path)| path.is_dir());
            files = sorted.flat_map(|(_, path)| fits(&path)).collect();
        }
        for file in files {
            found.file(&file);
        }
    }
}

fn dolphin(program: &Path, game: &Played, found: &mut Found) {
    let (Some(home), Some(code)) = (dolphin_home(program), game.code.filter(|c| c.len() == 6))
    else {
        return;
    };
    let (own, maker) = code.split_at(4);
    // A Wii game has a folder whose name is its code, written in numbers.
    let number: String = own.bytes().map(|b| format!("{b:02x}")).collect();
    for kind in ["00010000", "00010001", "00010004"] {
        let folder = home
            .join("Wii")
            .join("title")
            .join(kind)
            .join(&number)
            .join("data");
        if !inside(&folder).is_empty() {
            found.folder(folder);
        }
    }
    let region = match own.as_bytes()[3] {
        b'E' => "USA",
        b'J' => "JAP",
        _ => "EUR",
    };
    let settings = fs::read_to_string(home.join("Config").join("Dolphin.ini")).unwrap_or_default();
    for (slot, key) in [("A", "SlotA"), ("B", "SlotB")] {
        // A single file with all games, as on the console, is an older way.
        let card = home
            .join("GC")
            .join(format!("MemoryCard{slot}.{region}.raw"));
        if said(&settings, "Core", key).as_deref() == Some("1") && card.is_file() {
            found.file(&card);
            found.with_others = true;
            continue;
        }
        let folder = home.join("GC").join(region).join(format!("Card {slot}"));
        for (name, path) in inside(&folder) {
            if starts_with(&name, &format!("{maker}-{own}-")) {
                found.file(&path);
            }
        }
    }
}

fn pcsx2(program: &Path, game: &Played, found: &mut Found) {
    let Some(home) = pcsx2_home(program) else {
        return;
    };
    let main = fs::read_to_string(home.join(r"inis\PCSX2.ini")).unwrap_or_default();
    let cards = home.join(said(&main, "Folders", "MemoryCards").unwrap_or("memcards".into()));
    // Settings that are only for this game lie in a file with its code.
    let own = game.code.and_then(|code| {
        let mut all = inside(&home.join("gamesettings")).into_iter();
        let (_, file) = all.find(|(name, _)| starts_with(name, code))?;
        fs::read_to_string(file).ok()
    });
    for slot in ["1", "2"] {
        let key = format!("Slot{slot}_Filename");
        let for_game = (own.as_deref()).and_then(|own| said(own, "MemoryCards", &key));
        let is_own = for_game.is_some();
        let enabled = said(&main, "MemoryCards", &format!("Slot{slot}_Enable"));
        if !is_own && enabled.is_some_and(|on| on.eq_ignore_ascii_case("false")) {
            continue;
        }
        let name = (for_game.or_else(|| said(&main, "MemoryCards", &key)))
            .unwrap_or_else(|| format!("Mcd00{slot}.ps2"));
        let card = cards.join(name);
        if card.is_file() {
            found.file(&card);
            found.with_others |= !is_own;
        } else if let Some(code) = game.code {
            // A card may also be a folder, with one folder for each game.
            for (name, path) in inside(&card) {
                if name.to_ascii_uppercase().contains(code) && path.is_dir() {
                    found.folder(path);
                }
            }
        }
    }
}

fn duckstation(program: &Path, game: &Played, found: &mut Found) {
    let Some(home) = duckstation_home(program) else {
        return;
    };
    let settings = fs::read_to_string(home.join("settings.ini")).unwrap_or_default();
    let said = |key: &str| said(&settings, "MemoryCards", key);
    let cards = home.join(said("Directory").unwrap_or("memcards".into()));
    // "Game (USA)" is the game as well.
    let plain = |name: &str| title_key(name.split(" (").next().unwrap_or(name));
    let names = [
        game.code.map(plain),
        Some(plain(game.title)),
        (game.file.file_stem()).map(|stem| plain(&stem.to_string_lossy())),
    ];
    for slot in ["1", "2"] {
        let kind = said(&format!("Card{slot}Type"));
        if kind.as_deref() == Some("Shared") {
            let name = said(&format!("Card{slot}Path"));
            let card = cards.join(name.unwrap_or_else(|| format!("shared_card_{slot}.mcd")));
            if card.is_file() {
                found.file(&card);
                found.with_others = true;
            }
            continue;
        }
        for (name, path) in inside(&cards) {
            let Some(name) = name.strip_suffix(&format!("_{slot}.mcd")) else {
                continue;
            };
            if names.contains(&Some(plain(name))) && !name.starts_with("shared_card") {
                found.file(&path);
            }
        }
    }
}

fn ppsspp(program: &Path, game: &Played, found: &mut Found) {
    let (Some(home), Some(code)) = (ppsspp_home(program), game.code) else {
        return;
    };
    let code = code.replace('-', "");
    for (name, path) in inside(&home.join("PSP").join("SAVEDATA")) {
        if starts_with(&name, &code) && path.is_dir() {
            found.folder(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Result;

    fn put(path: PathBuf, text: &str) -> Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        Ok(fs::write(path, text)?)
    }

    /// The files by their place below the folder of the emulator.
    fn names(home: &Path, found: &FoundSaves) -> Vec<String> {
        let mut all = Vec::new();
        for place in &found.places {
            let folder = place.folder.strip_prefix(home).unwrap_or(&place.folder);
            let folder = folder.to_string_lossy().replace('\\', "/");
            if place.only.is_empty() {
                all.push(folder);
            } else {
                all.extend(place.only.iter().map(|name| format!("{folder}/{name}")));
            }
        }
        all
    }

    #[test]
    fn retroarch_names_saves_after_the_file() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let home = dir.path();
        let program = home.join("retroarch.exe");
        put(
            home.join("info/snes9x_libretro.info"),
            "corename = \"Snes9x\"\n",
        )?;
        for name in [
            "saves/Snes9x/Star (USA).srm",
            "saves/bsnes/Star (USA).srm",
            "saves/Snes9x/Star (USA) Two.srm",
            "states/Star (USA).state1",
            "states/Star (USA).state1.png",
            "roms/Star (USA).sfc",
        ] {
            put(home.join(name), "x")?;
        }
        let game = Played {
            title: "Star",
            file: &home.join("roms/Star (USA).sfc"),
            core: Some("snes9x"),
            code: None,
        };
        let found = find(Emulator::RetroArch, &program, &game);
        assert_eq!(found.by, FoundBy::Emulator);
        assert!(!found.with_others);
        assert_eq!(
            names(home, &found),
            [
                "saves/Snes9x/Star (USA).srm",
                "states/Star (USA).state1",
                "states/Star (USA).state1.png"
            ]
        );
        // The game itself is never taken for a save, also if both lie in one folder.
        put(
            home.join("retroarch.cfg"),
            "savefiles_in_content_dir = \"true\"\n",
        )?;
        put(home.join("roms/Star (USA).srm"), "x")?;
        let found = find(Emulator::RetroArch, &program, &game);
        assert!(names(home, &found).contains(&"roms/Star (USA).srm".into()));
        assert!(!names(home, &found).contains(&"roms/Star (USA).sfc".into()));
        Ok(())
    }

    #[test]
    fn a_card_for_all_games_is_told_apart() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let home = dir.path();
        put(home.join("portable.txt"), "")?;
        put(home.join("memcards/Mcd001.ps2"), "x")?;
        put(home.join("memcards/Mine.ps2"), "x")?;
        put(home.join("memcards/Folder.ps2/BASLUS-20312GAME/icon"), "x")?;
        put(home.join("memcards/Folder.ps2/BASLUS-11111GAME/icon"), "x")?;
        let program = home.join("pcsx2-qt.exe");
        let game = |code| Played {
            title: "Game",
            file: Path::new("game.iso"),
            core: None,
            code,
        };
        let found = find(Emulator::Pcsx2, &program, &game(Some("SLUS-20312")));
        assert!(found.with_others);
        assert_eq!(names(home, &found), ["memcards/Mcd001.ps2"]);
        let own = home.join("gamesettings/SLUS-20312_ABCD.ini");
        put(own.clone(), "[MemoryCards]\nSlot1_Filename = Mine.ps2\n")?;
        let found = find(Emulator::Pcsx2, &program, &game(Some("SLUS-20312")));
        assert!(!found.with_others);
        assert_eq!(names(home, &found), ["memcards/Mine.ps2"]);
        put(own, "[MemoryCards]\nSlot1_Filename = Folder.ps2\n")?;
        let found = find(Emulator::Pcsx2, &program, &game(Some("SLUS-20312")));
        assert_eq!(
            names(home, &found),
            ["memcards/Folder.ps2/BASLUS-20312GAME"]
        );
        Ok(())
    }

    #[test]
    fn consoles_with_codes_have_their_own_files() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let home = dir.path();
        put(home.join("portable.txt"), "")?;
        put(home.join("User/GC/USA/Card A/01-GALE-Melee.gci"), "x")?;
        put(home.join("User/GC/USA/Card A/01-GZLE-Wind.gci"), "x")?;
        put(
            home.join("User/Wii/title/00010000/52534245/data/save.bin"),
            "x",
        )?;
        put(home.join("memcards/Crash Bandicoot (USA)_1.mcd"), "x")?;
        put(home.join("memcards/Other_1.mcd"), "x")?;
        put(home.join("memcards/shared_card_1.mcd"), "x")?;
        put(
            home.join("memstick/PSP/SAVEDATA/ULUS10041DATA/PARAM.SFO"),
            "x",
        )?;
        put(
            home.join("memstick/PSP/SAVEDATA/ULUS10042DATA/PARAM.SFO"),
            "x",
        )?;
        let look = |emulator, title, code| {
            let game = Played {
                title,
                file: Path::new("file.iso"),
                core: None,
                code,
            };
            names(home, &find(emulator, &home.join("program.exe"), &game))
        };
        use Emulator::{Dolphin, DuckStation, Ppsspp};
        assert_eq!(
            look(Dolphin, "", Some("GALE01")),
            ["User/GC/USA/Card A/01-GALE-Melee.gci"]
        );
        assert_eq!(
            look(Dolphin, "", Some("RSBE01")),
            ["User/Wii/title/00010000/52534245/data"]
        );
        assert!(look(Dolphin, "", None).is_empty());
        assert_eq!(
            look(DuckStation, "Crash Bandicoot", None),
            ["memcards/Crash Bandicoot (USA)_1.mcd"]
        );
        assert!(look(DuckStation, "Another", Some("SLUS-00001")).is_empty());
        assert_eq!(
            look(Ppsspp, "", Some("ULUS-10041")),
            ["memstick/PSP/SAVEDATA/ULUS10041DATA"]
        );
        Ok(())
    }
}
