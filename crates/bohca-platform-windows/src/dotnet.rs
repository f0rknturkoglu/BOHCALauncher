//! Which .NET a program needs, and whether it is here. Programs that bring it along need none.
use crate::why_not::Runtime;
use serde_json::Value;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

const DESKTOP: &str = "Microsoft.WindowsDesktop.App";
const PLAIN: &str = "Microsoft.NETCore.App";

/// `is_64` is what the program is made for.
pub(crate) fn missing(program: &Path, is_64: bool) -> Option<Runtime> {
    let shared = || places(is_64).into_iter().map(|place| place.join("shared"));
    if let Some(needed) = needed(program) {
        let here = shared().any(|shared| needed.is_in(&shared));
        return (!here).then_some(Runtime::DotNet {
            major: needed.major,
            desktop: needed.desktop,
        });
    }
    // Every Windows that BOHCA runs on has the 4.x that is part of it.
    (is_for_35(program)? && !has_35()).then_some(Runtime::DotNet35)
}

#[derive(Debug, PartialEq, Eq)]
struct Needed {
    desktop: bool,
    major: u32,
    minor: u32,
    /// A later one will do as well.
    or_later: bool,
}

impl Needed {
    fn is_in(&self, shared: &Path) -> bool {
        let name = if self.desktop { DESKTOP } else { PLAIN };
        let Ok(versions) = std::fs::read_dir(shared.join(name)) else {
            return false;
        };
        (versions.flatten())
            .filter_map(|version| numbers(&version.file_name().to_string_lossy()))
            .any(|(major, minor)| {
                major == self.major && minor >= self.minor || self.or_later && major > self.major
            })
    }
}

fn numbers(version: &str) -> Option<(u32, u32)> {
    let mut parts = version.split('.');
    let mut part = || parts.next()?.parse().ok();
    Some((part()?, part()?))
}

/// From the note that lies beside each program for the newer .NET.
fn needed(program: &Path) -> Option<Needed> {
    let mut text = String::new();
    File::open(program.with_extension("runtimeconfig.json"))
        .ok()?
        .take(1 << 20)
        .read_to_string(&mut text)
        .ok()?;
    let note: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let options = &note["runtimeOptions"];
    let several = options["frameworks"].as_array();
    let all: Vec<&Value> = match several {
        Some(all) => all.iter().collect(),
        // Nothing is named here if the program brings its own.
        None => vec![options.get("framework")?],
    };
    let named =
        |name: &str| (all.iter()).find(|framework| framework["name"].as_str() == Some(name));
    // The one for windows holds the plain one.
    let (framework, desktop) = named(DESKTOP)
        .map(|found| (found, true))
        .or_else(|| named(PLAIN).map(|found| (found, false)))?;
    let (major, minor) = numbers(framework["version"].as_str()?)?;
    let or_later =
        (options["rollForward"].as_str()).is_some_and(|how| matches!(how, "Major" | "LatestMajor"));
    Some(Needed {
        desktop,
        major,
        minor,
        or_later,
    })
}

fn places(is_64: bool) -> Vec<PathBuf> {
    let of = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let programs = if is_64 {
        of("ProgramW6432").or_else(|| of("ProgramFiles"))
    } else {
        of("ProgramFiles(x86)")
    };
    (programs.map(|folder| folder.join("dotnet")).into_iter())
        .chain(of(if is_64 {
            "DOTNET_ROOT"
        } else {
            "DOTNET_ROOT(x86)"
        }))
        .collect()
}

/// Whether a program was made for .NET 2.0 to 3.5 and does not say that a later one will do.
fn is_for_35(program: &Path) -> Option<bool> {
    if !made_with(program)?.starts_with("v2.") {
        return Some(false);
    }
    let mut note = program.as_os_str().to_owned();
    note.push(".config");
    let note = std::fs::read_to_string(note).unwrap_or_default();
    Some(!note.contains("supportedRuntime") || !note.contains("v4.0"))
}

/// The .NET that a program names in itself, such as `v4.0.30319`; nothing for other programs.
fn made_with(program: &Path) -> Option<String> {
    let mut file = File::open(program).ok()?;
    let mut read = |at: u64, length: usize| -> Option<Vec<u8>> {
        let mut data = vec![0; length];
        file.seek(SeekFrom::Start(at)).ok()?;
        file.read_exact(&mut data).ok()?;
        Some(data)
    };
    let number = |data: &[u8], at: usize| -> Option<u32> {
        Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
    };
    let first = read(0, 64)?;
    let start = u64::from(number(&first, 60)?);
    let head = read(start, 24)?;
    if first.get(..2)? != b"MZ" || head.get(..4)? != b"PE\0\0" {
        return None;
    }
    let sections = u16::from_le_bytes(head.get(6..8)?.try_into().ok()?);
    let size = u16::from_le_bytes(head.get(20..22)?.try_into().ok()?);
    let optional = read(start + 24, usize::from(size))?;
    let directories = match optional.get(..2)? {
        [0x0b, 0x02] => 112,
        [0x0b, 0x01] => 96,
        _ => return None,
    };
    // The fifteenth entry is the one of .NET.
    let header = number(&optional, directories + 14 * 8).filter(|at| *at != 0)?;
    let table = read(
        start + 24 + u64::from(size),
        usize::from(sections.min(96)) * 40,
    )?;
    let place = |address: u32| -> Option<u64> {
        table.as_chunks::<40>().0.iter().find_map(|section| {
            let (length, begins) = (number(section, 8)?, number(section, 12)?);
            let (raw, at) = (number(section, 16)?, number(section, 20)?);
            let inside = address.checked_sub(begins)?;
            (inside < length.max(raw)).then(|| u64::from(at) + u64::from(inside))
        })
    };
    let header = read(place(header)?, 16)?;
    let about = read(place(number(&header, 8)?)?, 16)?;
    if about.get(..4)? != b"BSJB" {
        return None;
    }
    let length = number(&about, 12)?.min(255) as usize;
    let at = place(number(&header, 8)?)? + 16;
    let version = read(at, length)?;
    let end = version.iter().position(|&letter| letter == 0);
    String::from_utf8(version[..end.unwrap_or(length)].to_vec()).ok()
}

#[cfg(windows)]
fn has_35() -> bool {
    use winreg::{RegKey, enums::HKEY_LOCAL_MACHINE};
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\NET Framework Setup\NDP\v3.5")
        .and_then(|key| key.get_value::<u32, _>("Install"))
        .is_ok_and(|installed| installed == 1)
}

#[cfg(not(windows))]
fn has_35() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_note_beside_a_program_says_what_it_needs() -> std::io::Result<()> {
        let folder = tempfile::tempdir()?;
        let program = folder.path().join("game.exe");
        let note = folder.path().join("game.runtimeconfig.json");
        assert_eq!(needed(&program), None);
        std::fs::write(
            &note,
            r#"{"runtimeOptions":{"frameworks":[{"name":"Microsoft.NETCore.App","version":"8.0.0"},
            {"name":"Microsoft.WindowsDesktop.App","version":"8.0.0"}]}}"#,
        )?;
        let wanted = needed(&program);
        assert_eq!(
            wanted,
            Some(Needed {
                desktop: true,
                major: 8,
                minor: 0,
                or_later: false
            })
        );
        let shared = folder.path().join("shared");
        for (version, fits) in [("7.0.20", false), ("9.0.1", false), ("8.0.11", true)] {
            std::fs::create_dir_all(shared.join(DESKTOP).join(version))?;
            let is_here = wanted.as_ref().is_some_and(|wanted| wanted.is_in(&shared));
            assert_eq!(is_here, fits, "{version}");
        }
        // One that brings its own names no framework that it needs.
        std::fs::write(
            &note,
            r#"{"runtimeOptions":{"includedFrameworks":[{"name":"Microsoft.NETCore.App","version":"8.0.0"}]}}"#,
        )?;
        assert_eq!(needed(&program), None);
        Ok(())
    }

    #[test]
    fn a_program_names_its_own_dotnet() {
        let windows = std::env::var("SystemRoot").unwrap_or_default();
        let net = Path::new(&windows).join(r"Microsoft.NET\Framework64\v4.0.30319");
        let compiler = net.join("MSBuild.exe");
        if compiler.exists() {
            assert!(made_with(&compiler).is_some_and(|version| version.starts_with("v4.")));
            assert_eq!(is_for_35(&compiler), Some(false));
            assert_eq!(missing(&compiler, true), None);
        }
        // This test is no program of .NET.
        let own = std::env::current_exe().unwrap_or_default();
        assert_eq!(made_with(&own), None);
    }
}
