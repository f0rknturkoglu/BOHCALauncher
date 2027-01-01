//! What RetroArch knows: its folders, how long games were played and the names of arcade games.
//! Its files are only read.
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{BufReader, ErrorKind, Read},
    path::{Path, PathBuf},
};

/// Its lists of arcade games. The first one that knows a game names it.
const ARCADE: [&str; 3] = ["FBNeo - Arcade Games.rdb", "MAME 2003-Plus.rdb", "MAME.rdb"];
/// A list begins with this and the place where its end is told.
const LIST: &[u8] = b"RARCHDB\0";
/// Nobody plays longer than this; the file is damaged.
const MOST_HOURS: i64 = 100_000;

pub struct RetroArch {
    home: PathBuf,
    settings: String,
}

impl RetroArch {
    pub fn of(program: &Path) -> Option<Self> {
        let home = program.parent()?.to_path_buf();
        Some(Self {
            settings: fs::read_to_string(home.join("retroarch.cfg")).unwrap_or_default(),
            home,
        })
    }

    fn value(&self, key: &str) -> Option<&str> {
        (self.settings.lines())
            .filter_map(|line| line.split_once('='))
            .find(|(name, _)| name.trim() == key)
            .map(|(_, value)| value.trim().trim_matches('"'))
    }

    /// A folder from its settings, if it is there.
    fn said(&self, key: &str) -> Option<PathBuf> {
        let value = self.value(key)?;
        // A colon stands for the folder of the program.
        let folder = match value.strip_prefix(':') {
            Some(rest) => self.home.join(rest.trim_start_matches(['\\', '/'])),
            None => value.into(),
        };
        (folder.is_absolute() && folder.is_dir()).then_some(folder)
    }

    fn folder(&self, key: &str, usual: &str) -> PathBuf {
        self.said(key).unwrap_or_else(|| self.home.join(usual))
    }

    /// Where its cores look for the programs of consoles.
    pub fn system(&self) -> PathBuf {
        self.folder("system_directory", "system")
    }

    /// Its cores by their short name, such as `snes9x`.
    pub fn cores(&self) -> Vec<(String, PathBuf)> {
        let folder = self.folder("libretro_directory", "cores");
        let mut cores: Vec<_> = (fs::read_dir(folder).into_iter().flatten().flatten())
            .filter_map(|entry| {
                let name = entry.file_name().to_str()?.to_ascii_lowercase();
                let name = name.strip_suffix("_libretro.dll")?.to_owned();
                Some((name, entry.path()))
            })
            .collect();
        cores.sort();
        cores
    }

    /// Folders with saves and with states of a game, and which of the files there are some.
    pub(crate) fn saves(&self, file: &Path) -> Vec<(PathBuf, IsSave)> {
        let beside = file.parent().map(Path::to_path_buf);
        let place = |key: &str, usual: &str, in_games: &str| {
            let with_games = self.value(in_games).is_some_and(|value| value == "true");
            let folder = self.folder(key, usual);
            if with_games || !folder.is_dir() {
                beside.clone()
            } else {
                Some(folder)
            }
        };
        let saves = place("savefile_directory", "saves", "savefiles_in_content_dir");
        let states = place("savestate_directory", "states", "savestates_in_content_dir");
        let mut all: Vec<(PathBuf, IsSave)> = Vec::new();
        all.extend(saves.map(|folder| (folder, is_save as fn(&str) -> bool)));
        all.extend(states.map(|folder| (folder, is_state as fn(&str) -> bool)));
        all
    }

    /// What a core is shown with. Folders that are only for it have this name.
    pub(crate) fn name_of_core(&self, core: &str) -> Option<String> {
        let about = self.folder("libretro_info_path", "info");
        let text = fs::read_to_string(about.join(format!("{core}_libretro.info"))).ok()?;
        let name = (text.lines())
            .filter_map(|line| line.split_once('='))
            .find(|(key, _)| key.trim() == "corename")
            .map(|(_, name)| name.trim().trim_matches('"').to_owned())?;
        let plain = !name.is_empty() && !name.contains(['/', '\\', ':']) && name != "..";
        plain.then_some(name)
    }

    /// Where the times of games are that were played with one of these cores.
    pub fn logs(&self, cores: &[&str]) -> Vec<PathBuf> {
        let logs = (self.said("runtime_log_directory"))
            .unwrap_or_else(|| self.folder("playlist_directory", "playlists").join("logs"));
        (cores.iter())
            .filter_map(|core| Some(logs.join(self.name_of_core(core)?)))
            .filter(|folder| folder.is_dir())
            .collect()
    }

    /// The names of arcade games, by the names of their files without the ending.
    pub fn arcade_names(&self, wanted: &HashSet<String>) -> HashMap<String, String> {
        let mut names = HashMap::new();
        let folder = self.folder("content_database_path", r"database\rdb");
        for list in ARCADE {
            if names.len() == wanted.len() {
                break;
            }
            let Ok(file) = fs::File::open(folder.join(list)) else {
                continue;
            };
            // What was read before a damaged place is still right.
            if let Err(error) = read_names(&mut BufReader::new(file), wanted, &mut names) {
                tracing::warn!(list, %error, "A list of arcade games is not readable");
            }
        }
        names
    }
}

/// Whether the end of a file name, behind that of the game, is one of its saves.
pub(crate) type IsSave = fn(&str) -> bool;

/// Endings of what a game wrote, not of games.
fn is_save(rest: &str) -> bool {
    const ENDINGS: [&str; 17] = [
        "srm", "sav", "sra", "eep", "fla", "mpk", "mcr", "mcd", "brm", "bkr", "bcr", "smpc", "rtc",
        "nvr", "nvram", "dsv", "hi",
    ];
    let ending = rest.rsplit('.').next().unwrap_or(rest);
    ENDINGS
        .iter()
        .any(|known| ending.eq_ignore_ascii_case(known))
}

/// `state`, `state3`, `state.auto` and their pictures.
fn is_state(rest: &str) -> bool {
    (rest.get(..5)).is_some_and(|start| start.eq_ignore_ascii_case("state"))
}

/// How long a file was played with the cores of these folders, in seconds.
pub fn played(logs: &[PathBuf], file: &Path) -> Option<i64> {
    let name = file.file_stem()?.to_string_lossy();
    let seconds = (logs.iter())
        .filter_map(|folder| fs::read(folder.join(format!("{name}.lrtl"))).ok())
        .filter_map(|text| {
            let about: serde_json::Value = serde_json::from_slice(&text).ok()?;
            let mut parts = about["runtime"].as_str()?.trim().splitn(3, ':');
            let mut next = || parts.next()?.parse::<u32>().ok().map(i64::from);
            let (hours, minutes, seconds) = (next()?, next()?, next()?);
            (hours <= MOST_HOURS).then_some(hours * 3600 + minutes * 60 + seconds)
        })
        .sum();
    (seconds > 0).then_some(seconds)
}

/// One value of a list. Only texts and the number of parts matter here.
enum Value {
    Text(String),
    Map(u32),
    Array(u32),
    Nothing,
    Other,
}

fn read_names(
    list: &mut impl Read,
    wanted: &HashSet<String>,
    names: &mut HashMap<String, String>,
) -> std::io::Result<()> {
    let mut head = [0; 16];
    list.read_exact(&mut head)?;
    if !head.starts_with(LIST) {
        return Err(ErrorKind::InvalidData.into());
    }
    loop {
        // Nothing stands after the last game.
        let Value::Map(count) = value(list)? else {
            return Ok(());
        };
        let (mut name, mut file) = (None, None);
        for _ in 0..count {
            let key = value(list)?;
            let said = value(list)?;
            match (key, said) {
                (Value::Text(key), Value::Text(said)) if key == "name" => name = Some(said),
                (Value::Text(key), Value::Text(said)) if key == "rom_name" => file = Some(said),
                (_, Value::Map(0) | Value::Array(0)) => {}
                // Games have no lists in them.
                (_, Value::Map(_) | Value::Array(_)) => return Err(ErrorKind::InvalidData.into()),
                _ => {}
            }
        }
        if let (Some(name), Some(file)) = (name, file) {
            let stem = file
                .rsplit_once('.')
                .map_or(file.as_str(), |(stem, _)| stem);
            let stem = stem.to_lowercase();
            if wanted.contains(&stem) && !name.trim().is_empty() {
                names.entry(stem).or_insert(name);
            }
        }
    }
}

/// The lists are written as MessagePack.
fn value(list: &mut impl Read) -> std::io::Result<Value> {
    fn number(list: &mut impl Read, bytes: usize) -> std::io::Result<u32> {
        let mut number = [0; 4];
        list.read_exact(&mut number[4 - bytes..])?;
        Ok(u32::from_be_bytes(number))
    }
    fn bytes(list: &mut impl Read, length: u32) -> std::io::Result<Vec<u8>> {
        // Damaged files may tell any length.
        if length > 1 << 20 {
            return Err(ErrorKind::InvalidData.into());
        }
        let mut bytes = vec![0; length as usize];
        list.read_exact(&mut bytes)?;
        Ok(bytes)
    }
    let kind = number(list, 1)?;
    let text = |bytes: Vec<u8>| Value::Text(String::from_utf8_lossy(&bytes).into_owned());
    Ok(match kind {
        0x00..=0x7f | 0xc2 | 0xc3 | 0xe0..=0xff => Value::Other,
        0x80..=0x8f => Value::Map(kind & 0x0f),
        0x90..=0x9f => Value::Array(kind & 0x0f),
        0xa0..=0xbf => text(bytes(list, kind & 0x1f)?),
        0xc0 => Value::Nothing,
        0xc4..=0xc6 => {
            let length = number(list, 1 << (kind - 0xc4))?;
            bytes(list, length)?;
            Value::Other
        }
        0xca | 0xce | 0xd2 => bytes(list, 4).map(|_| Value::Other)?,
        0xcb | 0xcf | 0xd3 => bytes(list, 8).map(|_| Value::Other)?,
        0xcc | 0xd0 => bytes(list, 1).map(|_| Value::Other)?,
        0xcd | 0xd1 => bytes(list, 2).map(|_| Value::Other)?,
        0xd9..=0xdb => {
            let length = number(list, 1 << (kind - 0xd9))?;
            text(bytes(list, length)?)
        }
        0xdc => Value::Array(number(list, 2)?),
        0xdd => Value::Array(number(list, 4)?),
        0xde => Value::Map(number(list, 2)?),
        0xdf => Value::Map(number(list, 4)?),
        _ => return Err(ErrorKind::InvalidData.into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::{Context, Result};

    fn put(path: &Path, bytes: &[u8]) -> Result<()> {
        fs::create_dir_all(path.parent().context("no folder")?)?;
        Ok(fs::write(path, bytes)?)
    }

    /// One game as RetroArch writes it, with a number and bytes among the texts.
    fn game(name: &str, file: &str) -> Vec<u8> {
        let mut bytes = vec![0x84];
        let mut text = |text: &str| {
            bytes.push(0xd9);
            bytes.push(text.len() as u8);
            bytes.extend(text.as_bytes());
        };
        text("name");
        text(name);
        text("rom_name");
        text(file);
        bytes.extend(b"\xa4size\xce\x00\x01\x71\x80");
        bytes.extend(b"\xa3crc\xc4\x04\xfe\xc5\x80\x46");
        bytes
    }

    #[test]
    fn arcade_games_get_their_real_names() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let folder = temp.path().join(r"database\rdb");
        let list = |games: &[Vec<u8>]| [b"RARCHDB\0\0\0\0\0\0\0\0\x99", &*games.concat()].concat();
        let mut first = list(&[
            game("Example Fighter (World 910522)", "exf2.zip"),
            game("Another", "another.zip"),
        ]);
        first.push(0xc0);
        first.extend(b"\x81\xa5count\x02");
        put(&folder.join(ARCADE[0]), &first)?;
        // This one ends in the middle of a game.
        let mut second = list(&[
            game("Not this name", "exf2.zip"),
            game("Örnek", "ornek.zip"),
            game("Lost", "lost.zip"),
        ]);
        second.truncate(second.len() - 40);
        put(&folder.join(ARCADE[1]), &second)?;
        put(&folder.join(ARCADE[2]), b"something else")?;
        let wanted = ["exf2", "ornek", "lost"].map(str::to_owned).into();
        let names = RetroArch::of(&temp.path().join("retroarch.exe"))
            .context("no folder")?
            .arcade_names(&wanted);
        assert_eq!(names.len(), 2, "{names:?}");
        assert_eq!(names["exf2"], "Example Fighter (World 910522)");
        assert_eq!(names["ornek"], "Örnek");
        Ok(())
    }

    #[test]
    fn times_are_read_for_the_cores_of_a_console() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let at = |path: &str| temp.path().join(path);
        put(
            &at("retroarch.cfg"),
            b"playlist_directory = \":\\lists\"\r\n",
        )?;
        for (core, name) in [("snes9x", "Snes9x"), ("bsnes", "bsnes"), ("mgba", "mGBA")] {
            let about = format!("display_name = \"X\"\ncorename = \"{name}\"\n");
            put(&at(&format!("info/{core}_libretro.info")), about.as_bytes())?;
            let time = r#"{"version":"1.0","runtime":"1:02:03","last_played":"2026-12-29"}"#;
            put(
                &at(&format!("lists/logs/{name}/Example.lrtl")),
                time.as_bytes(),
            )?;
        }
        put(&at("lists/logs/bsnes/Broken.lrtl"), b"{\"runtime\":\"x\"}")?;
        let retroarch = RetroArch::of(&at("retroarch.exe")).context("no folder")?;
        let logs = retroarch.logs(&["snes9x", "bsnes", "mesen-s"]);
        assert_eq!(logs.len(), 2);
        // The same file name on another console has its own time.
        assert_eq!(played(&logs, Path::new("Example.sfc")), Some(2 * 3723));
        assert_eq!(played(&logs, Path::new("Broken.sfc")), None);
        assert_eq!(played(&logs, Path::new("Never.sfc")), None);
        Ok(())
    }
}
