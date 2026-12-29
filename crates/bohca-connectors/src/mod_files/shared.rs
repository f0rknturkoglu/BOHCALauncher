//! Profiles as mod managers hand them to each other: a list of mods and their settings, packed
//! and written as text.
use super::{Home, SETTINGS};
use crate::{
    game_files::{inside, key, walk},
    zipped,
};
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use bohca_core::{
    mods::{Profile, is_name, is_version, versioned},
    t,
};
use saphyr_parser::{Event, Parser, StrInput};
use serde_json::{Map, Value};
use std::{
    fs,
    io::{Cursor, Read},
};

const MARK: &str = "#r2modman";
const LIST: &str = "export.r2x";
const LARGEST_FILE: u64 = 4 * 1024 * 1024;
const LARGEST_ALL: u64 = 24 * 1024 * 1024;
const MOST_MODS: usize = 2000;
/// Only files that are read as settings. Programs of someone else come from Thunderstore alone.
const ENDINGS: [&str; 9] = [
    ".cfg", ".txt", ".json", ".yml", ".yaml", ".ini", ".toml", ".xml", ".csv",
];

/// Name, version, and whether it is switched on.
type Listed = (String, String, bool);

/// A profile from someone else.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shared {
    pub name: String,
    pub mods: Vec<Listed>,
    /// Below the folder for settings.
    pub settings: Vec<(String, Vec<u8>)>,
}

fn may_be_shared(name: &str) -> bool {
    !name.contains(':') && ENDINGS.iter().any(|ending| key(name).ends_with(ending))
}

impl Home {
    /// Writes a profile down for others.
    pub fn pack_profile(&self, profile: &Profile) -> Result<String> {
        // Text in JSON is also text in YAML.
        let mut list = format!(
            "profileName: {}\nmods:\n",
            serde_json::to_string(&profile.name)?
        );
        for m in &profile.mods {
            let (name, version) = versioned_parts(&m.name, &m.version)?;
            list += &format!(
                "  - name: {name}\n    version:\n      major: {}\n      minor: {}\n      patch: {}\n    enabled: {}\n",
                version[0], version[1], version[2], m.on
            );
        }
        if profile.mods.is_empty() {
            list = list.replace("mods:\n", "mods: []\n");
        }
        let mut files = vec![(LIST.to_owned(), list.into_bytes())];
        let settings = self.place(&profile.id).join(SETTINGS);
        let mut left = LARGEST_ALL;
        if settings.is_dir() {
            let mut found = walk(&settings)?;
            found.sort_by(|a, b| a.name.cmp(&b.name));
            for file in found {
                if file.size > LARGEST_FILE || file.size > left || !may_be_shared(&file.name) {
                    continue;
                }
                left -= file.size;
                files.push((format!("config/{}", file.name), fs::read(&file.path)?));
            }
        }
        let packed = STANDARD.encode(zipped::pack(&files)?);
        Ok(format!("{MARK}\n{packed}"))
    }

    /// Puts settings from someone else into a new profile.
    pub fn put_settings(&self, profile: &str, settings: &[(String, Vec<u8>)]) -> Result<()> {
        let place = self.place(profile).join(SETTINGS);
        for (name, bytes) in settings {
            let path = inside(&place, name).filter(|_| may_be_shared(name));
            let path = path.context(t!("mods.not_a_profile"))?;
            if let Some(around) = path.parent() {
                fs::create_dir_all(around)?;
            }
            fs::write(&path, bytes).with_context(|| path.display().to_string())?;
        }
        Ok(())
    }
}

fn versioned_parts<'a>(name: &'a str, version: &str) -> Result<(&'a str, [u32; 3])> {
    ensure!(
        is_name(name) && is_version(version),
        t!("mods.not_a_profile")
    );
    let mut parts = version.split('.').map(|part| part.parse().unwrap_or(0));
    Ok((name, std::array::from_fn(|_| parts.next().unwrap_or(0))))
}

/// Reads what someone else wrote down.
pub fn read(text: &str) -> Result<Shared> {
    let strange = || t!("mods.not_a_profile");
    let packed = text.trim().strip_prefix(MARK).with_context(strange)?;
    let packed: String = packed.split_whitespace().collect();
    let mut file = Cursor::new(STANDARD.decode(packed).with_context(strange)?);
    let entries = zipped::entries(&mut file).with_context(strange)?;
    let mut shared = Shared::default();
    let mut left = LARGEST_ALL;
    let mut is_listed = false;
    for entry in entries {
        let name = entry.name.replace('\\', "/");
        let settings = name
            .strip_prefix("config/")
            .or_else(|| name.strip_prefix("BepInEx/config/"));
        let wanted = name == LIST || settings.is_some_and(may_be_shared);
        if !wanted || name.ends_with('/') || entry.size > LARGEST_FILE {
            continue;
        }
        left = left.checked_sub(entry.size).with_context(strange)?;
        let mut bytes = Vec::new();
        (zipped::open(&mut file, &entry).with_context(strange)?)
            .take(entry.size + 1)
            .read_to_end(&mut bytes)
            .with_context(strange)?;
        ensure!(crc32fast::hash(&bytes) == entry.sum, strange());
        if let Some(name) = settings {
            shared.settings.push((name.to_owned(), bytes));
        } else {
            (shared.name, shared.mods) = list(&String::from_utf8_lossy(&bytes))?;
            is_listed = true;
        }
    }
    ensure!(is_listed, strange());
    Ok(shared)
}

fn list(text: &str) -> Result<(String, Vec<Listed>)> {
    let strange = || t!("mods.not_a_profile");
    let list = yaml(text)?;
    let name = list["profileName"].as_str().unwrap_or_default();
    let mods = list["mods"].as_array().with_context(strange)?;
    ensure!(mods.len() <= MOST_MODS, strange());
    let mods = mods.iter().map(|m| {
        let number = |part: &str| {
            let value = &m["version"][part];
            value.as_str().and_then(|value| value.parse::<u32>().ok())
        };
        let version = match m["version"].as_str() {
            Some(version) => version.to_owned(),
            None => format!(
                "{}.{}.{}",
                number("major").with_context(strange)?,
                number("minor").with_context(strange)?,
                number("patch").with_context(strange)?
            ),
        };
        let full = format!("{}-{version}", m["name"].as_str().with_context(strange)?);
        let (name, version) = versioned(&full).with_context(strange)?;
        let on = m["enabled"].as_str() != Some("false");
        Ok((name.to_owned(), version.to_owned(), on))
    });
    let name = name.chars().filter(|c| !c.is_control()).take(80).collect();
    Ok((name, mods.collect::<Result<_>>()?))
}

/// Reads plain YAML. All single values are texts.
fn yaml(text: &str) -> Result<Value> {
    let mut parser = Parser::new_from_str(text);
    loop {
        match next(&mut parser)? {
            Event::StreamStart | Event::DocumentStart(..) | Event::Nothing => {}
            first => return node(&mut parser, first, 0),
        }
    }
}

fn next<'a>(parser: &mut Parser<'a, StrInput<'a>>) -> Result<Event<'a>> {
    let strange = || t!("mods.not_a_profile");
    let (event, _) = parser.next().with_context(strange)?.with_context(strange)?;
    Ok(event)
}

fn node<'a>(
    parser: &mut Parser<'a, StrInput<'a>>,
    first: Event<'a>,
    depth: usize,
) -> Result<Value> {
    ensure!(depth < 12, t!("mods.not_a_profile"));
    Ok(match first {
        Event::Scalar(text, ..) => Value::String(text.into_owned()),
        Event::SequenceStart(..) => {
            let mut items = Vec::new();
            loop {
                match next(parser)? {
                    Event::SequenceEnd => break Value::Array(items),
                    event => items.push(node(parser, event, depth + 1)?),
                }
            }
        }
        Event::MappingStart(..) => {
            let mut entries = Map::new();
            loop {
                match next(parser)? {
                    Event::MappingEnd => break Value::Object(entries),
                    Event::Scalar(name, ..) => {
                        let event = next(parser)?;
                        entries.insert(name.into_owned(), node(parser, event, depth + 1)?);
                    }
                    _ => bail!(t!("mods.not_a_profile")),
                }
            }
        }
        _ => bail!(t!("mods.not_a_profile")),
    })
}
