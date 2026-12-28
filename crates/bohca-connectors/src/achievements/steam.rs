//! Steam's own files: one with every achievement of a game in all languages, and one for
//! each account that played it. Steam writes them when a game starts or ends.
use super::stamp;
use anyhow::{Context, Result, bail, ensure};
use bohca_core::{
    Source,
    achievements::{Achievement, AchievementSet, Origin},
    i18n::Language,
    t,
};
use std::path::{Path, PathBuf};

const LARGEST_FILE: u64 = 16 * 1024 * 1024;
const MOST_ENTRIES: usize = 400_000;
const DEEPEST: usize = 24;
const FIRST_ACCOUNT: u64 = 76_561_197_960_265_728;
const ICONS: &str = "https://shared.steamstatic.com/community_assets/images/apps";

pub struct SteamFiles {
    folder: PathBuf,
    account: u32,
}

impl SteamFiles {
    /// `steam_id` is the one from the settings; without it, whoever signed in to Steam last.
    pub fn find(root: &Path, steam_id: &str) -> Option<Self> {
        let folder = root.join("appcache").join("stats");
        let account = account_of(steam_id).or_else(|| last_account(root))?;
        folder.is_dir().then_some(Self { folder, account })
    }

    fn files(&self, app: &str) -> Option<(PathBuf, PathBuf)> {
        (!app.is_empty() && app.bytes().all(|b| b.is_ascii_digit())).then(|| {
            let of_game = format!("UserGameStatsSchema_{app}.bin");
            let of_person = format!("UserGameStats_{}_{app}.bin", self.account);
            (self.folder.join(of_game), self.folder.join(of_person))
        })
    }

    /// Nothing when this account did not start the game on this PC.
    pub fn stamp(&self, app: &str) -> Option<String> {
        let (of_game, of_person) = self.files(app)?;
        Some(format!("{}/{}", stamp(&of_game)?, stamp(&of_person)?))
    }

    pub fn read(&self, app: &str, language: Language, now: i64) -> Result<AchievementSet> {
        let (of_game, of_person) = self
            .files(app)
            .context(t!("connectors.steam_achievements_unreadable"))?;
        let schema = parse(&load(&of_game)?)?;
        let person = parse(&load(&of_person)?)?;
        Ok(AchievementSet {
            source: Source::Steam,
            source_id: app.to_owned(),
            origin: Origin::SteamClient,
            read_at: now,
            items: achievements(&schema, &person, app, language),
        })
    }
}

fn account_of(steam_id: &str) -> Option<u32> {
    let id: u64 = steam_id.trim().parse().ok()?;
    u32::try_from(id.checked_sub(FIRST_ACCOUNT)?).ok()
}

fn last_account(root: &Path) -> Option<u32> {
    let path = root.join("config").join("loginusers.vdf");
    if std::fs::metadata(&path).ok()?.len() > LARGEST_FILE {
        return None;
    }
    let users = crate::vdf::parse(&std::fs::read_to_string(path).ok()?).ok()?;
    let users = users.get("users")?.entries();
    let last = users
        .iter()
        .find(|(_, user)| user.get("MostRecent").and_then(crate::vdf::Value::text) == Some("1"));
    match (last, users) {
        (Some((id, _)), _) | (None, [(id, _)]) => account_of(id),
        _ => None,
    }
}

fn load(path: &Path) -> Result<Vec<u8>> {
    ensure!(
        std::fs::metadata(path)?.len() <= LARGEST_FILE,
        t!("connectors.steam_achievements_unreadable")
    );
    std::fs::read(path).context(t!("connectors.steam_achievements_unreadable"))
}

/// Valve's binary KeyValues.
#[derive(Debug)]
enum Value {
    Text(String),
    Number(i64),
    Object(Vec<(String, Value)>),
}

impl Value {
    fn get(&self, key: &str) -> Option<&Self> {
        self.entries()
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .map(|(_, value)| value)
    }
    fn entries(&self) -> &[(String, Self)] {
        match self {
            Self::Object(entries) => entries,
            _ => &[],
        }
    }
    fn number(&self) -> Option<i64> {
        match self {
            Self::Number(number) => Some(*number),
            Self::Text(text) => text.trim().parse().ok(),
            Self::Object(_) => None,
        }
    }
    fn text(&self) -> &str {
        match self {
            Self::Text(text) => text,
            _ => "",
        }
    }
    /// Texts come once, or as an object with one entry for each language.
    fn told_in(&self, language: Language) -> &str {
        let wanted = match language {
            Language::English => "english",
            Language::Turkish => "turkish",
        };
        [wanted, "english"]
            .into_iter()
            .filter_map(|name| self.get(name))
            .map(Self::text)
            .find(|text| !text.is_empty())
            .unwrap_or_else(|| self.text())
    }
}

fn parse(bytes: &[u8]) -> Result<Value> {
    let mut reader = Reader { bytes, entries: 0 };
    // The file holds one named object: "cache", or the number of the game.
    let root = reader.object(0)?;
    match root {
        Value::Object(mut entries) if !entries.is_empty() => Ok(entries.swap_remove(0).1),
        _ => bail!(t!("connectors.steam_achievements_unreadable")),
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    entries: usize,
}

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N]> {
        let (taken, rest) = self
            .bytes
            .split_first_chunk::<N>()
            .context(t!("connectors.steam_achievements_unreadable"))?;
        self.bytes = rest;
        Ok(*taken)
    }

    fn text(&mut self) -> Result<String> {
        let end = (self.bytes.iter().position(|b| *b == 0))
            .context(t!("connectors.steam_achievements_unreadable"))?;
        let text = String::from_utf8_lossy(&self.bytes[..end]).into_owned();
        self.bytes = &self.bytes[end + 1..];
        Ok(text)
    }

    fn object(&mut self, depth: usize) -> Result<Value> {
        ensure!(
            depth <= DEEPEST,
            t!("connectors.steam_achievements_unreadable")
        );
        let mut entries = Vec::new();
        while !self.bytes.is_empty() {
            let [kind] = self.take()?;
            if matches!(kind, 8 | 11) {
                break;
            }
            self.entries += 1;
            ensure!(
                self.entries <= MOST_ENTRIES,
                t!("connectors.steam_achievements_unreadable")
            );
            let name = self.text()?;
            let value = match kind {
                0 => self.object(depth + 1)?,
                1 => Value::Text(self.text()?),
                2 | 4 | 6 => Value::Number(i32::from_le_bytes(self.take()?).into()),
                3 => Value::Number(f32::from_le_bytes(self.take()?) as i64),
                7 | 10 => Value::Number(i64::from_le_bytes(self.take()?)),
                _ => bail!(t!("connectors.steam_achievements_unreadable")),
            };
            entries.push((name, value));
        }
        Ok(Value::Object(entries))
    }
}

/// Achievements come in groups of up to 32. The person's file has a number for each group
/// whose bits say what is unlocked, and the times beside it.
fn achievements(schema: &Value, person: &Value, app: &str, language: Language) -> Vec<Achievement> {
    let groups = schema.get("stats").map_or(&[][..], Value::entries);
    let mut found = Vec::new();
    for (group, stat) in groups {
        let state = person.get(group);
        let unlocked_bits = state
            .and_then(|s| s.get("data"))
            .and_then(Value::number)
            .unwrap_or(0) as u32;
        let times = state.and_then(|s| s.get("AchievementTimes"));
        for (bit, entry) in stat.get("bits").map_or(&[][..], Value::entries) {
            let Some(key) = entry.get("name").map(Value::text).filter(|k| !k.is_empty()) else {
                continue;
            };
            let time = (times.and_then(|t| t.get(bit)))
                .and_then(Value::number)
                .filter(|time| *time > 0);
            let is_set = (bit.parse::<u32>().ok())
                .and_then(|bit| unlocked_bits.checked_shr(bit))
                .is_some_and(|bits| bits & 1 == 1);
            let display = entry.get("display");
            let shown = |name| display.and_then(|d| d.get(name));
            let icon = |name| {
                shown(name)
                    .map(Value::text)
                    .filter(|file| !file.is_empty() && !file.contains(['/', '\\', '?', '#', '%']))
                    .map_or_else(String::new, |file| format!("{ICONS}/{app}/{file}"))
            };
            let told = |name| shown(name).map_or("", |v| v.told_in(language)).to_owned();
            let name = told("name");
            found.push(Achievement {
                key: key.to_owned(),
                name: if name.is_empty() {
                    key.to_owned()
                } else {
                    name
                },
                description: told("desc"),
                hidden: shown("hidden").and_then(Value::number) == Some(1),
                icon: icon("icon"),
                icon_locked: icon("icon_gray"),
                unlocked: is_set || time.is_some(),
                unlocked_at: time,
                rarity: None,
            });
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(out: &mut Vec<u8>, name: &str, value: &str) {
        out.push(1);
        for part in [name, value] {
            out.extend(part.as_bytes());
            out.push(0);
        }
    }
    fn number(out: &mut Vec<u8>, name: &str, value: i32) {
        out.push(2);
        out.extend(name.as_bytes());
        out.push(0);
        out.extend(value.to_le_bytes());
    }
    fn object(out: &mut Vec<u8>, name: &str, inside: impl FnOnce(&mut Vec<u8>)) {
        out.push(0);
        out.extend(name.as_bytes());
        out.push(0);
        inside(out);
        out.push(8);
    }

    fn write(root: &Path) -> Result<()> {
        let stats = root.join("appcache/stats");
        std::fs::create_dir_all(&stats)?;
        std::fs::create_dir_all(root.join("config"))?;
        std::fs::write(
            root.join("config/loginusers.vdf"),
            r#""users" { "76561197960265729" { "MostRecent" "0" } "76561197960265735" { "MostRecent" "1" } }"#,
        )?;
        let mut game = Vec::new();
        object(&mut game, "48700", |o| {
            object(o, "stats", |o| {
                object(o, "1", |o| text(o, "type", "INT"));
                object(o, "39", |o| {
                    text(o, "type", "ACHIEVEMENTS");
                    object(o, "bits", |o| {
                        for (bit, key) in [("0", "FIRST"), ("5", "SECOND"), ("31", "LAST")] {
                            object(o, bit, |o| {
                                text(o, "name", key);
                                object(o, "display", |o| {
                                    object(o, "name", |o| {
                                        text(o, "english", &format!("{key} in English"));
                                        if key != "LAST" {
                                            text(o, "turkish", &format!("{key} Türkçe"));
                                        }
                                    });
                                    text(o, "desc", "One text for all");
                                    text(o, "hidden", if key == "LAST" { "1" } else { "0" });
                                    text(o, "icon", "abc.jpg");
                                    text(o, "icon_gray", "../abc.jpg");
                                });
                            });
                        }
                    });
                });
            });
        });
        std::fs::write(stats.join("UserGameStatsSchema_48700.bin"), game)?;
        let mut person = Vec::new();
        object(&mut person, "cache", |o| {
            number(o, "crc", 0);
            object(o, "39", |o| {
                number(o, "data", i32::MIN | 1);
                object(o, "AchievementTimes", |o| number(o, "0", 1_691_396_829));
            });
        });
        std::fs::write(stats.join("UserGameStats_7_48700.bin"), person)?;
        Ok(())
    }

    #[test]
    fn steam_files_tell_names_and_what_is_unlocked() -> Result<()> {
        let dir = tempfile::tempdir()?;
        write(dir.path())?;
        let steam = SteamFiles::find(dir.path(), "").context("the last account")?;
        assert_eq!(steam.account, 7);
        assert!(steam.stamp("48700").is_some());
        assert!(steam.stamp("240").is_none());
        assert!(steam.stamp("../48700").is_none());

        let set = steam.read("48700", Language::Turkish, 5)?;
        assert_eq!((set.progress().unlocked, set.progress().total), (2, 3));
        let [first, second, last] = &set.items[..] else {
            bail!("three achievements");
        };
        assert_eq!(first.name, "FIRST Türkçe");
        assert_eq!(first.unlocked_at, Some(1_691_396_829));
        assert_eq!(first.icon, format!("{ICONS}/48700/abc.jpg"));
        assert!(first.icon_locked.is_empty(), "a file name, not a path");
        assert!(!second.unlocked);
        assert_eq!(last.name, "LAST in English");
        assert!(last.hidden && last.unlocked && last.unlocked_at.is_none());

        // Another account has not played it.
        let other = SteamFiles::find(dir.path(), "76561197960265729").context("another")?;
        assert!(other.stamp("48700").is_none());
        Ok(())
    }

    #[test]
    fn broken_files_are_refused() {
        for bytes in [
            &b""[..],
            b"\x00cache",
            b"\x00cache\x00\x02crc\x00\x01",
            b"\x00cache\x00\x63x\x00",
        ] {
            assert!(parse(bytes).is_err(), "{bytes:?}");
        }
        let deep = b"\x00a\x00".repeat(DEEPEST + 5);
        assert!(parse(&deep).is_err());
    }
}
