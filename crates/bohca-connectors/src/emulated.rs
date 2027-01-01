//! The person's own console games: looks through the folders they chose and says which emulator
//! starts each game. Files are only read, never changed, and nothing is asked from the internet.
mod code;
mod disc;
pub mod identity;

use super::*;
use bohca_core::emulation::{
    Emulator, Installed, Platform, RomFolder, chosen_way, title_of, ways, without_disc,
};
use bohca_platform_windows::retroarch::{RetroArch, played};
pub use code::code;
use std::{
    collections::{BTreeMap, HashMap},
    fs,
};

const MOST_FILES: usize = 200_000;
const DEEPEST: usize = 8;
/// Files that only list others are short.
const LONGEST_LIST: u64 = 256 * 1024;
/// Endings of discs. If nothing tells their console, the person is asked to.
const DISCS: [&str; 16] = [
    "m3u", "cue", "gdi", "ccd", "mds", "chd", "iso", "cso", "zso", "ciso", "gcz", "rvz", "wia",
    "pbp", "img", "bin",
];
/// Folders that emulators keep other things in.
const NOT_GAMES: [&str; 14] = [
    "bios",
    "firmware",
    "system",
    "saves",
    "savestates",
    "states",
    "sstates",
    "memcards",
    "cheats",
    "textures",
    "screenshots",
    "covers",
    "media",
    "downloadedmedia",
];

/// Parts of arcade machines, which others need but nobody plays.
const NOT_ARCADE_GAMES: [&str; 32] = [
    "acpsx",
    "aleck64",
    "atpsx",
    "awbios",
    "bubsys",
    "cpzn1",
    "cpzn2",
    "cvs",
    "decocass",
    "f355bios",
    "hng64",
    "hod2bios",
    "isgsm",
    "konamigx",
    "megaplay",
    "megatech",
    "midssio",
    "naomi",
    "naomi2",
    "neocdz",
    "neogeo",
    "nmk004",
    "nss",
    "pgm",
    "playch10",
    "qsound",
    "qsound_hle",
    "skns",
    "stvbios",
    "sys573",
    "taitofx1",
    "ym2608",
];

pub struct Emulated {
    pub folders: Vec<RomFolder>,
    pub installed: Vec<Installed>,
    /// Chosen ways to play, by platform.
    pub ways: BTreeMap<String, String>,
}

impl Emulated {
    pub fn of(settings: &Settings) -> Self {
        Self {
            folders: settings.rom_folders.clone(),
            installed: bohca_platform_windows::emulators::emulators(&settings.emulator_programs),
            ways: settings.emulator_ways.clone(),
        }
    }
}

struct Found {
    platform: Platform,
    file: PathBuf,
    /// The name without the disc, also used to tell the game from others.
    name: String,
    disc: u32,
    rank: usize,
}

impl Connector for Emulated {
    fn source(&self) -> Source {
        Source::Emulated
    }
    fn capabilities(&self) -> Capabilities {
        capabilities(self.source())
    }
    fn discover(&self, cancel: &AtomicBool) -> Result<Snapshot> {
        let mut snapshot = Snapshot {
            source: Source::Emulated,
            scope: SnapshotScope::Local,
            games: vec![],
            complete: true,
            warnings: vec![],
        };
        // One game may be there with several discs or in several formats.
        let mut games: BTreeMap<String, Found> = BTreeMap::new();
        for folder in &self.folders {
            if !folder.path.is_dir() {
                // The drive may only be unplugged, so nothing is taken from the library.
                snapshot.complete = false;
                snapshot.warnings.push(t!(
                    "connectors.the_folder_of_games_is_gone",
                    folder = folder.path.display()
                ));
                continue;
            }
            let look = look_through(folder, &self.folders, cancel)?;
            if look.unread > 0 {
                snapshot.complete = false;
                snapshot.warnings.push(t!(
                    "connectors.folders_of_games_could_not_be_read",
                    count = look.unread,
                    folder = folder.path.display()
                ));
            }
            if let Some(example) = look.unknown.first() {
                snapshot.warnings.push(t!(
                    "connectors.discs_of_unknown_consoles",
                    count = look.unknown.len(),
                    file = example.display()
                ));
            }
            for found in look.found {
                let key = format!("{}:{}", found.platform.key(), found.name.to_lowercase());
                let better = (games.get(&key))
                    .is_none_or(|known| (found.disc, found.rank) < (known.disc, known.rank));
                if better {
                    games.insert(key, found);
                }
            }
        }
        let retroarch = (self.installed.iter())
            .find(|installed| installed.emulator == Emulator::RetroArch)
            .and_then(|installed| RetroArch::of(&installed.program));
        // Arcade games are files with short names, such as "sf2".
        let short: HashSet<String> = (games.values())
            .filter(|found| found.platform == Platform::Arcade)
            .map(|found| found.name.to_lowercase())
            .collect();
        let names = (retroarch.as_ref())
            .filter(|_| !short.is_empty())
            .map_or_else(HashMap::new, |retroarch| retroarch.arcade_names(&short));
        let mut logs = HashMap::new();
        let mut chosen = HashMap::new();
        for (source_id, found) in games {
            let way = chosen.entry(found.platform).or_insert_with(|| {
                chosen_way(
                    ways(found.platform, &self.installed),
                    self.ways.get(found.platform.key()),
                )
            });
            let launch = way.as_ref().map(|way| LaunchTarget::Emulated {
                emulator: way.emulator,
                program: way.program.clone(),
                core: way.core.as_ref().map(|(_, core)| core.clone()),
                file: found.file.clone(),
            });
            let name = (names.get(&found.name.to_lowercase()))
                .filter(|_| found.platform == Platform::Arcade)
                .unwrap_or(&found.name);
            if found.platform == Platform::Arcade && name.ends_with("BIOS") {
                continue;
            }
            // RetroArch counts too, also when BOHCA is not running.
            let logs = logs.entry(found.platform).or_insert_with(|| {
                let cores = found.platform.cores();
                (retroarch.as_ref()).map_or_else(Vec::new, |retroarch| retroarch.logs(cores))
            });
            snapshot.games.push(DiscoveredGame {
                imported_playtime_seconds: played(logs, &found.file),
                identities: BTreeMap::from([("platform".into(), found.platform.key().into())]),
                source_id,
                title: title_of(name),
                install_path: Some(found.file),
                executable: None,
                launch: launch.filter(|target| target.validate().is_ok()),
                owned: false,
                subscription: false,
            });
        }
        Ok(snapshot)
    }
}

#[derive(Default)]
struct Look {
    found: Vec<Found>,
    /// Discs whose console nothing tells.
    unknown: Vec<PathBuf>,
    /// Folders that Windows did not let BOHCA look into.
    unread: usize,
}

fn look_through(root: &RomFolder, all: &[RomFolder], cancel: &AtomicBool) -> Result<Look> {
    let mut look = Look::default();
    let mut left = MOST_FILES;
    let of_root = (root.path.file_name())
        .and_then(|name| Platform::of_folder(&name.to_string_lossy()))
        .filter(|_| root.platform.is_none());
    let mut open = vec![(root.path.clone(), of_root, 0)];
    while let Some((folder, usual, depth)) = open.pop() {
        check_cancel(cancel)?;
        let Ok(entries) = fs::read_dir(&folder) else {
            look.unread += 1;
            continue;
        };
        let mut files = Vec::new();
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            if kind.is_symlink() || name.starts_with('.') {
                continue;
            }
            if kind.is_dir() {
                let plain: String = (name.chars().filter(|c| c.is_ascii_alphanumeric()))
                    .map(|c| c.to_ascii_lowercase())
                    .collect();
                // A folder that has its own entry is looked through with that.
                let own = all.iter().any(|folder| folder.path == entry.path());
                if depth < DEEPEST && !own && !NOT_GAMES.contains(&plain.as_str()) {
                    let of_folder = Platform::of_folder(&name).or(usual);
                    open.push((entry.path(), of_folder, depth + 1));
                }
            } else if left > 0 {
                left -= 1;
                files.push(entry.path());
            } else {
                look.unread += 1;
                return Ok(look);
            }
        }
        sort_files(files, root.platform, usual, &mut look, cancel)?;
    }
    Ok(look)
}

/// Finds the games among the files of one folder.
fn sort_files(
    files: Vec<PathBuf>,
    said: Option<Platform>,
    usual: Option<Platform>,
    look: &mut Look,
    cancel: &AtomicBool,
) -> Result<()> {
    let small = |path: &Path| path.to_string_lossy().to_lowercase();
    // Parts of a disc are listed in another file, which is the one to start.
    let mut parts = HashSet::new();
    let mut first_parts = HashMap::new();
    for file in &files {
        check_cancel(cancel)?;
        let listed = listed_in(file);
        if let Some(first) = listed.first() {
            first_parts.insert(file.clone(), first.clone());
        }
        parts.extend(listed.iter().map(|part| small(part)));
    }
    for file in files {
        check_cancel(cancel)?;
        let ending = ending(&file);
        let Some(name) = file.file_stem().map(|name| name.to_string_lossy()) else {
            continue;
        };
        if parts.contains(&small(&file)) || name.to_ascii_lowercase().contains("[bios]") {
            continue;
        }
        let platform = said
            .filter(|platform| platform.takes(&ending) && !is_text(&file, &ending))
            .or_else(|| Platform::of_ending(&ending))
            .or_else(|| {
                let may_be = DISCS.contains(&ending.as_str()) || ending == "md";
                (may_be.then(|| inside(&file, &first_parts))).flatten()
            })
            .or_else(|| {
                usual.filter(|platform| platform.takes(&ending) && !is_text(&file, &ending))
            })
            // Nearly all discs that were made smaller in this way are for the PSP.
            .or_else(|| (ending == "cso").then_some(Platform::Psp));
        let of_arcade = said.or(usual) == Some(Platform::Arcade);
        if platform == Some(Platform::Arcade)
            && NOT_ARCADE_GAMES.contains(&name.to_ascii_lowercase().as_str())
        {
            continue;
        }
        let Some(platform) = platform else {
            // Arcade games may have a hard disk beside them. Lists of music and single `.bin` files are too often something else.
            if DISCS.contains(&ending.as_str())
                && !["m3u", "bin", "img"].contains(&ending.as_str())
                && !of_arcade
            {
                look.unknown.push(file);
            }
            continue;
        };
        // Packages from the PlayStation shop all have the same name; the folder has the game's.
        let of_folder = (file.parent().and_then(Path::file_name))
            .filter(|_| name.eq_ignore_ascii_case("eboot"))
            .map(|name| name.to_string_lossy());
        let (name, disc) = without_disc(&of_folder.unwrap_or(name));
        look.found.push(Found {
            platform,
            name,
            disc: disc.unwrap_or(0),
            rank: (DISCS.iter())
                .position(|known| *known == ending)
                .unwrap_or(DISCS.len()),
            file,
        });
    }
    Ok(())
}

/// Everything that belongs to each of these games: other discs, their parts and what else lies
/// beside them with the same name.
pub fn belongings(games: &[PathBuf]) -> Vec<Vec<PathBuf>> {
    let name_of = |file: &Path| {
        let name = file.file_stem()?.to_string_lossy().to_lowercase();
        Some(without_disc(&name).0)
    };
    let mut folders: HashMap<&Path, HashMap<String, Vec<PathBuf>>> = HashMap::new();
    let mut all = Vec::new();
    let known: HashSet<&PathBuf> = games.iter().collect();
    for game in games {
        let mut files = vec![game.clone()];
        if let (Some(folder), Some(name)) = (game.parent(), name_of(game)) {
            let beside = folders.entry(folder).or_insert_with(|| {
                let mut names: HashMap<String, Vec<PathBuf>> = HashMap::new();
                for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
                    let file = entry.path();
                    if entry.file_type().is_ok_and(|kind| kind.is_file())
                        && let Some(name) = name_of(&file)
                    {
                        names.entry(name).or_default().push(file);
                    }
                }
                names
            });
            files.extend(beside.get(&name).into_iter().flatten().cloned());
        }
        let mut at = 0;
        while at < files.len() {
            files.extend(listed_in(&files[at]));
            let mut seen = HashSet::new();
            files.retain(|file| {
                let first = seen.insert(file.to_string_lossy().to_lowercase());
                // The same name on another console is another game.
                first && (file == game || !known.contains(file))
            });
            at += 1;
        }
        all.push(files);
    }
    all
}

fn ending(file: &Path) -> String {
    (file.extension()).map_or_else(String::new, |e| e.to_string_lossy().to_ascii_lowercase())
}

/// Notes have the ending of Mega Drive games.
fn is_text(file: &Path, ending: &str) -> bool {
    ending == "md" && disc::platform_of(file) != Some(Platform::MegaDrive)
}

/// What the disc itself says. For a list of discs the first one is asked.
fn inside(file: &Path, first_parts: &HashMap<PathBuf, PathBuf>) -> Option<Platform> {
    let mut file = file;
    for _ in 0..3 {
        match first_parts.get(file) {
            Some(part) => file = part,
            None => break,
        }
    }
    // A list in a list may be of another folder.
    let listed = listed_in(file);
    disc::platform_of(listed.first().map_or(file, PathBuf::as_path))
}

/// The files that another one names as its parts, or that always go with it.
fn listed_in(file: &Path) -> Vec<PathBuf> {
    let ending = ending(file);
    let Some(folder) = file.parent() else {
        return Vec::new();
    };
    let beside = |endings: &[&str]| -> Vec<PathBuf> {
        endings.iter().map(|e| file.with_extension(e)).collect()
    };
    match ending.as_str() {
        "ccd" => return beside(&["img", "sub"]),
        "mds" => return beside(&["mdf"]),
        "cue" | "gdi" | "m3u" => {}
        _ => return Vec::new(),
    }
    if (file.metadata()).is_ok_and(|about| about.len() > LONGEST_LIST) {
        return Vec::new();
    }
    let Ok(bytes) = fs::read(file) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    (text.trim_start_matches('\u{feff}').lines())
        .filter_map(|line| {
            let line = line.trim();
            let name = match ending.as_str() {
                "m3u" => (!line.is_empty() && !line.starts_with('#')).then_some(line)?,
                "cue" => {
                    let rest = (line.split_at_checked(5))
                        .filter(|(word, _)| word.eq_ignore_ascii_case("FILE "))?
                        .1;
                    match rest.trim().strip_prefix('"') {
                        Some(quoted) => quoted.split('"').next()?,
                        None => rest.trim().rsplit_once(' ')?.0,
                    }
                }
                // Number, place, kind, size of a sector, name and offset.
                _ => match line.split_once('"') {
                    Some((_, quoted)) => quoted.split('"').next()?,
                    None => line.split_whitespace().nth(4)?,
                },
            };
            Some(folder.join(name.trim()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(path: PathBuf, bytes: &[u8]) -> Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        Ok(fs::write(path, bytes)?)
    }

    fn scan(root: &Path, platform: Option<Platform>) -> Result<Snapshot> {
        Emulated {
            folders: vec![RomFolder {
                path: root.into(),
                platform,
            }],
            installed: vec![],
            ways: BTreeMap::new(),
        }
        .discover(&AtomicBool::new(false))
    }

    fn found(snapshot: &Snapshot) -> Vec<(String, String, String)> {
        (snapshot.games.iter())
            .map(|game| {
                let file = (game.install_path.as_ref())
                    .and_then(|path| path.file_name())
                    .map(|name| name.to_string_lossy().into_owned());
                (
                    game.identities["platform"].clone(),
                    game.title.clone(),
                    file.unwrap_or_default(),
                )
            })
            .collect()
    }

    fn row(platform: &str, title: &str, file: &str) -> (String, String, String) {
        (platform.into(), title.into(), file.into())
    }

    #[test]
    fn games_are_found_with_their_console() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let at = |path: &str| temp.path().join(path);
        let ps1 = disc::tests::disc(b"PLAYSTATION", b"BOOT = x");
        let ps2 = disc::tests::disc(b"PLAYSTATION", b"BOOT2 = x");
        put(at("Example, The (Europe).sfc"), b"x")?;
        put(at("mixed/Second Example.iso"), &ps2)?;
        put(at("mixed/Unknown.iso"), b"nothing")?;
        put(at("mixed/notes.txt"), b"x")?;
        put(at("mixed/README.md"), b"# Read me")?;
        put(at("bios/scph.bin"), &disc::tests::raw(&ps1))?;
        put(at("Nintendo - Game Boy Advance/Third.zip"), b"x")?;
        put(at("Nintendo - Game Boy Advance/[BIOS] Console.gba"), b"x")?;
        put(at("mixed/Fourth.zip"), b"x")?;
        let snapshot = scan(temp.path(), None)?;
        assert_eq!(
            found(&snapshot),
            [
                row("gba", "Third", "Third.zip"),
                row("ps2", "Second Example", "Second Example.iso"),
                row("snes", "The Example", "Example, The (Europe).sfc"),
            ]
        );
        assert!(snapshot.complete);
        assert_eq!(snapshot.warnings.len(), 1, "{:?}", snapshot.warnings);
        assert_eq!(snapshot.games[2].source_id, "snes:example, the (europe)");
        // Without an emulator the game is listed but cannot be started.
        assert!(snapshot.games.iter().all(|game| game.launch.is_none()));
        Ok(())
    }

    #[test]
    fn a_game_on_many_discs_and_files_is_one_game() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let at = |path: &str| temp.path().join(path);
        let disc = disc::tests::raw(&disc::tests::disc(b"PLAYSTATION", b"BOOT = x"));
        for number in [2, 1] {
            let name = format!("Example (Disc {number})");
            put(
                at(&format!("{name}.cue")),
                format!("FILE \"{name}.bin\" BINARY\n  TRACK 01 MODE2/2352\n").as_bytes(),
            )?;
            put(at(&format!("{name}.bin")), &disc)?;
        }
        assert_eq!(
            found(&scan(temp.path(), None)?),
            [row("ps1", "Example", "Example (Disc 1).cue")]
        );
        put(
            at("Example.m3u"),
            b"#EXTM3U\r\nExample (Disc 1).cue\r\nExample (Disc 2).cue\r\n",
        )?;
        let snapshot = scan(temp.path(), None)?;
        assert_eq!(found(&snapshot), [row("ps1", "Example", "Example.m3u")]);
        // The game stays the same one for the library.
        assert_eq!(snapshot.games[0].source_id, "ps1:example");
        Ok(())
    }

    #[test]
    fn a_game_has_all_its_files() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let at = |path: &str| temp.path().join(path);
        for number in [1, 2] {
            let cue = format!("FILE \"tracks/{number}.bin\" BINARY\n");
            put(at(&format!("Example (Disc {number}).cue")), cue.as_bytes())?;
            put(at(&format!("tracks/{number}.bin")), b"x")?;
        }
        for name in ["Same.gb", "Same.nes", "Same.png", "Other.gb"] {
            put(at(name), b"x")?;
        }
        let games = ["Example (Disc 1).cue", "Same.gb", "Same.nes"].map(at);
        let names: Vec<Vec<String>> = (belongings(&games).iter())
            .map(|files| {
                let mut names: Vec<String> = (files.iter())
                    .filter_map(|file| Some(file.file_name()?.to_string_lossy().into_owned()))
                    .collect();
                names.sort();
                names
            })
            .collect();
        assert_eq!(
            names,
            [
                vec![
                    "1.bin",
                    "2.bin",
                    "Example (Disc 1).cue",
                    "Example (Disc 2).cue"
                ],
                vec!["Same.gb", "Same.png"],
                vec!["Same.nes", "Same.png"],
            ]
        );
        Ok(())
    }

    #[test]
    fn arcade_games_leave_out_what_only_machines_need() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let at = |path: &str| temp.path().join(path);
        for name in ["exf2.zip", "neogeo.zip", "exf2/disk.chd", "notes.txt"] {
            put(at(&format!("MAME/{name}")), b"x")?;
        }
        let mut list = b"RARCHDB\0\0\0\0\0\0\0\0\x01\x82\xa4name".to_vec();
        list.extend(b"\xbeExample Fighter (World 910522)\xa8rom_name\xa8exf2.zip\xc0");
        put(at("retroarch/database/rdb/MAME.rdb"), &list)?;
        let mut look = Emulated {
            folders: vec![RomFolder {
                path: at("MAME"),
                platform: None,
            }],
            installed: vec![],
            ways: BTreeMap::new(),
        };
        let snapshot = look.discover(&AtomicBool::new(false))?;
        assert_eq!(found(&snapshot), [row("arcade", "exf2", "exf2.zip")]);
        assert!(snapshot.warnings.is_empty(), "{:?}", snapshot.warnings);
        look.installed = vec![Installed {
            emulator: Emulator::RetroArch,
            program: at("retroarch/retroarch.exe"),
            cores: vec![],
        }];
        let named = look.discover(&AtomicBool::new(false))?;
        assert_eq!(
            found(&named),
            [row("arcade", "Example Fighter", "exf2.zip")]
        );
        // It stays the same game when its name becomes known.
        assert_eq!(named.games[0].source_id, snapshot.games[0].source_id);
        Ok(())
    }

    #[test]
    fn the_person_can_say_which_console_a_folder_is_for() -> Result<()> {
        let temp = tempfile::tempdir()?;
        put(temp.path().join("Some Game.chd"), b"MComprHD")?;
        put(temp.path().join("Other.gba"), b"x")?;
        let snapshot = scan(temp.path(), None)?;
        assert_eq!(found(&snapshot), [row("gba", "Other", "Other.gba")]);
        assert_eq!(snapshot.warnings.len(), 1);
        let snapshot = scan(temp.path(), Some(Platform::Saturn))?;
        assert_eq!(
            found(&snapshot),
            [
                row("gba", "Other", "Other.gba"),
                row("saturn", "Some Game", "Some Game.chd")
            ]
        );
        Ok(())
    }

    #[test]
    fn a_folder_that_is_gone_takes_nothing_away() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let snapshot = scan(&temp.path().join("gone"), None)?;
        assert!(!snapshot.complete && snapshot.games.is_empty());
        assert_eq!(snapshot.warnings.len(), 1);
        Ok(())
    }

    #[test]
    fn a_game_knows_how_it_is_started() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let file = temp.path().join("Example.sfc");
        put(file.clone(), b"x")?;
        let (program, core) = (
            temp.path().join("retroarch.exe"),
            temp.path().join("bsnes_libretro.dll"),
        );
        let snapshot = Emulated {
            folders: vec![RomFolder {
                path: temp.path().into(),
                platform: None,
            }],
            installed: vec![Installed {
                emulator: Emulator::RetroArch,
                program: program.clone(),
                cores: vec![("bsnes".into(), core.clone())],
            }],
            ways: BTreeMap::new(),
        }
        .discover(&AtomicBool::new(false))?;
        assert_eq!(
            snapshot.games[0].launch,
            Some(LaunchTarget::Emulated {
                emulator: Emulator::RetroArch,
                program,
                core: Some(core),
                file,
            })
        );
        Ok(())
    }
}
