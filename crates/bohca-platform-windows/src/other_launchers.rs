//! Games of programs that have only a few of their own: Riot's client, HoYoPlay and the Minecraft
//! Launcher. Only what these wrote down on this PC is read; nobody is asked what is owned.
use std::path::{Path, PathBuf};

/// A game that one of these programs put on this PC.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OtherInstall {
    /// The program and the name it has for the game, like "riot:valorant.live".
    pub id: String,
    pub title: String,
    pub path: PathBuf,
    /// The game itself, for its icon.
    pub executable: Option<PathBuf>,
    pub start: Start,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Start {
    /// A program, which is told the game.
    Program(PathBuf, Vec<String>),
    /// An app from the Microsoft Store.
    App(String),
}

/// What HoYoPlay keeps in the registry about one game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HoyoGame {
    /// The game and its region, like "hk4e_global".
    pub name: String,
    pub path: PathBuf,
    pub launcher: PathBuf,
}

const MINECRAFT_APP: &str = "Microsoft.4297127D64EC6_8wekyb3d8bbwe!Minecraft";

/// The value of a line like `key: "value"`.
fn line_of<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|line| {
        let value = line.trim().strip_prefix(key)?.trim_start();
        let value = value.strip_prefix(':')?.trim().trim_matches(['"', '\'']);
        (!value.is_empty()).then_some(value)
    })
}

fn folder(text: &str) -> PathBuf {
    PathBuf::from(text.trim_end_matches(['/', '\\']).replace('/', "\\"))
}

/// Riot keeps these files also for games that are gone, so the game has to be there.
fn program_in(folder: &Path, names: &[&str]) -> Option<PathBuf> {
    let known = names.iter().map(|name| folder.join(name));
    known.into_iter().find(|path| path.is_file())
}

/// `data` is the folder "Riot Games" that all users share.
pub fn riot_games(data: &Path) -> Vec<OtherInstall> {
    let client = std::fs::read(data.join("RiotClientInstalls.json")).ok();
    let client = client
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|all| {
            (["rc_default", "rc_live"].iter()).find_map(|name| {
                let path = folder(all[*name].as_str()?);
                path.is_file().then_some(path)
            })
        });
    let Some(client) = client else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(data.join("Metadata")) else {
        return Vec::new();
    };
    let mut games = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some((product, line)) = name.rsplit_once('.') else {
            continue;
        };
        let (title, programs): (&str, &[&str]) = match product {
            "league_of_legends" => ("League of Legends", &["LeagueClient.exe"]),
            "valorant" => ("VALORANT", &["VALORANT.exe"]),
            "bacon" => ("Legends of Runeterra", &["LoR.exe"]),
            "lion" => ("2XKO", &["Lion.exe", "2XKO.exe"]),
            _ => continue,
        };
        let plain = |text: &str| text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !plain(line) {
            continue;
        }
        let settings = entry.path().join(format!("{name}.product_settings.yaml"));
        let Ok(settings) = std::fs::read_to_string(settings) else {
            continue;
        };
        let Some(path) = line_of(&settings, "product_install_full_path").map(folder) else {
            continue;
        };
        let executable = program_in(&path, programs);
        let holds_something =
            || std::fs::read_dir(&path).is_ok_and(|mut entries| entries.next().is_some());
        if executable.is_none() && !holds_something() {
            continue;
        }
        games.push(OtherInstall {
            title: if line == "live" {
                title.into()
            } else {
                format!("{title} ({})", line.to_uppercase())
            },
            id: format!("riot:{name}"),
            path,
            executable,
            start: Start::Program(
                client.clone(),
                vec![
                    format!("--launch-product={product}"),
                    format!("--launch-patchline={line}"),
                ],
            ),
        });
    }
    games.sort_by(|a, b| a.id.cmp(&b.id));
    games
}

/// HoYoPlay opens with the game chosen; the person presses its button there.
pub fn hoyo_games(found: Vec<HoyoGame>) -> Vec<OtherInstall> {
    let mut games: Vec<OtherInstall> = Vec::new();
    for game in found {
        let (title, programs): (&str, &[&str]) = match game.name.split('_').next() {
            Some("hk4e") => ("Genshin Impact", &["GenshinImpact.exe", "YuanShen.exe"]),
            Some("hkrpg") => ("Honkai: Star Rail", &["StarRail.exe"]),
            Some("nap") => ("Zenless Zone Zero", &["ZenlessZoneZero.exe"]),
            Some("bh3") => ("Honkai Impact 3rd", &["BH3.exe"]),
            _ => continue,
        };
        // The entry stays behind when the game goes.
        let Some(executable) = program_in(&game.path, programs) else {
            continue;
        };
        let id = format!("hoyo:{}", game.name);
        if games.iter().any(|known| known.id == id) || !game.launcher.is_file() {
            continue;
        }
        games.push(OtherInstall {
            id,
            title: title.into(),
            path: game.path,
            executable: Some(executable),
            start: Start::Program(game.launcher, vec![format!("--game={}", game.name)]),
        });
    }
    games
}

/// The Java edition. `data` is its folder, `old` where the launcher without the store is; `app`
/// tells whether the one from the store is there.
pub fn minecraft(data: &Path, old: &[PathBuf], app: bool) -> Option<OtherInstall> {
    let versions = std::fs::read_dir(data.join("versions")).ok()?;
    let is_there = versions.flatten().any(|entry| entry.path().is_dir());
    let launcher = old.iter().find(|path| path.is_file());
    let start = match launcher {
        _ if !is_there => return None,
        _ if app => Start::App(MINECRAFT_APP.into()),
        Some(program) => Start::Program(program.clone(), Vec::new()),
        None => return None,
    };
    Some(OtherInstall {
        id: "minecraft:java".into(),
        title: "Minecraft: Java Edition".into(),
        path: data.into(),
        executable: launcher.cloned(),
        start,
    })
}

#[cfg(windows)]
fn hoyo_registry() -> Vec<HoyoGame> {
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let mut found = Vec::new();
    for maker in ["Cognosphere", "miHoYo"] {
        let Ok(all) = user.open_subkey(format!("Software\\{maker}\\HYP")) else {
            continue;
        };
        for version in all.enum_keys().flatten() {
            let Ok(version) = all.open_subkey(version) else {
                continue;
            };
            let Ok(launcher) = version.get_value::<String, _>("InstallPath") else {
                continue;
            };
            let launcher = folder(&launcher).join("launcher.exe");
            for name in version.enum_keys().flatten() {
                let path = (version.open_subkey(&name))
                    .and_then(|game| game.get_value::<String, _>("GameInstallPath"));
                let plain = name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                if let Ok(path) = path
                    && plain
                    && !path.trim().is_empty()
                {
                    found.push(HoyoGame {
                        name,
                        path: folder(path.trim()),
                        launcher: launcher.clone(),
                    });
                }
            }
        }
    }
    found
}

#[cfg(windows)]
pub fn other_installs() -> Vec<OtherInstall> {
    use windows::{Management::Deployment::PackageManager, core::HSTRING};
    let place = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let mut games = Vec::new();
    if let Some(data) = place("ProgramData") {
        games.extend(riot_games(&data.join("Riot Games")));
    }
    games.extend(hoyo_games(hoyo_registry()));
    if let Some(data) = place("APPDATA").map(|data| data.join(".minecraft"))
        && data.is_dir()
    {
        let old: Vec<_> = ["ProgramFiles(x86)", "ProgramFiles"]
            .into_iter()
            .filter_map(place)
            .map(|programs| programs.join("Minecraft Launcher\\MinecraftLauncher.exe"))
            .collect();
        let family = MINECRAFT_APP.split('!').next().unwrap_or_default();
        let app = PackageManager::new()
            .and_then(|all| {
                all.FindPackagesByUserSecurityIdPackageFamilyName(
                    &HSTRING::new(),
                    &HSTRING::from(family),
                )
            })
            .is_ok_and(|found| found.into_iter().next().is_some());
        games.extend(minecraft(&data, &old, app));
    }
    games
}

#[cfg(not(windows))]
pub fn other_installs() -> Vec<OtherInstall> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::{Context, Result};
    use std::fs;

    #[test]
    fn riot_tells_what_is_there_and_who_starts_it() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let (data, games) = (temp.path().join("data"), temp.path().join("games"));
        let client = games.join("Riot Client/RiotClientServices.exe");
        for file in [&client, &games.join("VALORANT/live/VALORANT.exe")] {
            fs::create_dir_all(file.parent().context("no folder")?)?;
            fs::write(file, b"MZ")?;
        }
        let slashes = |path: &Path| path.display().to_string().replace('\\', "/");
        fs::create_dir_all(&data)?;
        // Without the client nothing can be started.
        assert!(riot_games(&data).is_empty());
        let clients = serde_json::json!({ "rc_default": slashes(&client) });
        fs::write(data.join("RiotClientInstalls.json"), clients.to_string())?;
        for (name, path) in [
            ("valorant.live", "VALORANT/live"),
            // Uninstalled.
            ("league_of_legends.live", "League of Legends"),
            ("Riot Client.", "Riot Client"),
        ] {
            let folder = data.join("Metadata").join(name);
            fs::create_dir_all(&folder)?;
            let path = slashes(&games.join(path));
            fs::write(
                folder.join(format!("{name}.product_settings.yaml")),
                format!("other: 1\nproduct_install_full_path: \"{path}/\"\n"),
            )?;
        }
        let found = riot_games(&data);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, "riot:valorant.live");
        assert_eq!(found[0].title, "VALORANT");
        assert!(found[0].executable.is_some());
        let Start::Program(program, args) = &found[0].start else {
            anyhow::bail!("no program");
        };
        assert!(program.ends_with("RiotClientServices.exe"));
        assert_eq!(
            args,
            &["--launch-product=valorant", "--launch-patchline=live"]
        );
        Ok(())
    }

    #[test]
    fn hoyoplay_and_minecraft_only_count_what_is_there() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let launcher = root.join("launcher.exe");
        fs::write(&launcher, b"MZ")?;
        fs::create_dir_all(root.join("genshin"))?;
        fs::write(root.join("genshin/GenshinImpact.exe"), b"MZ")?;
        let game = |name: &str, path: &str| HoyoGame {
            name: name.into(),
            path: root.join(path),
            launcher: launcher.clone(),
        };
        let found = hoyo_games(vec![
            game("hk4e_global", "genshin"),
            game("hkrpg_global", "gone"),
            game("something_else", "genshin"),
        ]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "Genshin Impact");

        let data = root.join(".minecraft");
        fs::create_dir_all(data.join("versions"))?;
        let old = [launcher.clone()];
        assert_eq!(minecraft(&data, &old, true), None);
        fs::create_dir_all(data.join("versions/1.21"))?;
        assert_eq!(minecraft(&data, &[], false), None);
        let store = minecraft(&data, &old, true).context("no game")?;
        assert_eq!(store.start, Start::App(MINECRAFT_APP.into()));
        let other = minecraft(&data, &old, false).context("no game")?;
        assert_eq!(other.start, Start::Program(launcher, Vec::new()));
        Ok(())
    }
}
