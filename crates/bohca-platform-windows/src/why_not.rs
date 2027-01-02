//! Looks for the reason when a game did not open or closed at once: a file of Windows that is
//! missing, or what Windows noted about the crash. Nothing is changed by looking.
use anyhow::{Result, bail, ensure};
use bohca_core::{LaunchTarget, Source, t};
use std::{
    collections::{BTreeSet, HashSet, VecDeque},
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

/// A set of files that games expect Windows to have, and that an installer brings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Runtime {
    /// With the years that Microsoft gives it.
    VisualC(&'static str),
    DirectX,
    OpenAl,
    PhysX,
    DotNet {
        major: u32,
        desktop: bool,
    },
    DotNet35,
}

impl Runtime {
    pub fn name(self) -> String {
        match self {
            Self::VisualC(years) => format!("Microsoft Visual C++ {years}"),
            Self::DirectX => "DirectX 9.0c".into(),
            Self::OpenAl => "OpenAL".into(),
            Self::PhysX => "NVIDIA PhysX".into(),
            Self::DotNet {
                major,
                desktop: true,
            } => format!(".NET Desktop Runtime {major}"),
            Self::DotNet { major, .. } => format!(".NET Runtime {major}"),
            Self::DotNet35 => ".NET Framework 3.5".into(),
        }
    }

    /// Where its maker has it.
    pub fn page(self) -> &'static str {
        match self {
            Self::VisualC(_) => {
                "https://learn.microsoft.com/cpp/windows/latest-supported-vc-redist"
            }
            Self::DirectX => "https://www.microsoft.com/download/details.aspx?id=8109",
            Self::OpenAl => "https://www.openal.org/downloads/",
            Self::PhysX => "https://www.nvidia.com/drivers/physx/",
            Self::DotNet { .. } => "https://dotnet.microsoft.com/download/dotnet",
            Self::DotNet35 => {
                "https://learn.microsoft.com/dotnet/framework/install/dotnet-35-windows"
            }
        }
    }

    fn of(dll: &str) -> Option<Self> {
        let starts = |names: &[&str]| names.iter().any(|name| dll.starts_with(name));
        let years = |number: &str| {
            [
                "msvcr",
                "msvcp",
                "vcomp",
                "mfc",
                "vcruntime",
                "concrt",
                "vcamp",
            ]
            .iter()
            .any(|name| dll.starts_with(&format!("{name}{number}")))
        };
        Some(if years("140") {
            Self::VisualC("2015–2022")
        } else if years("120") {
            Self::VisualC("2013")
        } else if years("110") {
            Self::VisualC("2012")
        } else if years("100") {
            Self::VisualC("2010")
        } else if starts(&[
            "d3dx9_",
            "d3dx10_",
            "d3dx11_",
            "d3dcsx_",
            "xinput1_1",
            "xinput1_2",
        ]) || starts(&[
            "xinput1_3",
            "xaudio2_7",
            "xaudio2_6",
            "x3daudio1_",
            "xactengine",
        ]) || dll == "d3dcompiler_43.dll"
        {
            Self::DirectX
        } else if dll == "openal32.dll" {
            Self::OpenAl
        } else if dll.starts_with("physxloader") {
            Self::PhysX
        } else {
            return None;
        })
    }

    /// Whether a file is the installer of it, for programs of 64 or 32 bits.
    fn is_installer(self, path: &Path, is_64: bool) -> bool {
        let name = |path: Option<&std::ffi::OsStr>| {
            path.map(|name| name.to_string_lossy().to_lowercase())
                .unwrap_or_default()
        };
        let file = name(path.file_name());
        let around = name(path.parent().and_then(Path::file_name));
        match self {
            Self::DirectX => file == "dxsetup.exe",
            Self::OpenAl => file == "oalinst.exe",
            Self::PhysX => file.starts_with("physx") && file.ends_with(".exe"),
            Self::DotNet { major, desktop } => {
                let name = if desktop { "windowsdesktop" } else { "dotnet" };
                file.starts_with(&format!("{name}-runtime-{major}."))
                    && file.contains(if is_64 { "x64" } else { "x86" })
            }
            // Windows brings it itself.
            Self::DotNet35 => false,
            Self::VisualC(years) => {
                let bits = if is_64 { "x64" } else { "x86" };
                // Installers of several years lie side by side, in a folder for each.
                let all: &[&str] = match years {
                    "2015–2022" => &["2022", "2019", "2017", "2015"],
                    "2013" => &["2013"],
                    "2012" => &["2012"],
                    _ => &["2010"],
                };
                let year = (all.iter()).any(|year| around.contains(year) || file.contains(year));
                // This name has only been used since 2015.
                let newest = file.starts_with("vc_redist") && years == "2015–2022";
                (file.starts_with("vc_redist") || file.starts_with("vcredist"))
                    && file.contains(bits)
                    && (year || newest)
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Files that an installer of Microsoft or others brings. The installer may lie with the game.
    Runtime {
        runtime: Runtime,
        installer: Option<PathBuf>,
    },
    /// Files of the game itself, or ones nobody knows.
    Files(Vec<String>),
    /// The driver of the graphics card was where it went wrong.
    Graphics { module: String },
    /// It crashed, and nothing more is known.
    Crashed { program: String, module: String },
}

const MOST_PROGRAMS: usize = 12;
const MOST_LIBRARIES: usize = 60;

/// Packages that are not here, each with the installer that came along with the game.
pub type Missing = Vec<(Runtime, Option<PathBuf>)>;

/// The packages that the programs of an installed game need and that are not on this PC.
pub fn missing_packages(target: Option<&LaunchTarget>, folders: &[PathBuf]) -> Missing {
    needs(target, folders).0
}

/// Missing packages, other missing files, and the folders of the game.
fn needs(
    target: Option<&LaunchTarget>,
    folders: &[PathBuf],
) -> (Missing, Vec<String>, Vec<PathBuf>) {
    let mut programs = Vec::new();
    let mut sure = false;
    if let Some(LaunchTarget::Executable { path, .. }) = target {
        programs.push(path.clone());
        sure = true;
    } else {
        for folder in folders {
            files(folder, 3, &mut |path| {
                if programs.len() < MOST_PROGRAMS && may_be_the_game(path) {
                    programs.push(path.to_owned());
                }
            });
        }
    }
    let mut places: Vec<PathBuf> = folders.to_vec();
    places.extend(
        programs
            .iter()
            .filter_map(|p| p.parent().map(Path::to_owned)),
    );
    let mut runtimes = BTreeSet::new();
    let mut unknown = BTreeSet::new();
    for program in &programs {
        for (dll, is_64) in missing(program) {
            match Runtime::of(&dll) {
                Some(runtime) => {
                    runtimes.insert((runtime, is_64));
                }
                None if sure => {
                    unknown.insert(dll);
                }
                None => {}
            }
        }
        if let Some((is_64, _)) = needed_by(program)
            && let Some(runtime) = crate::dotnet::missing(program, is_64)
        {
            runtimes.insert((runtime, is_64));
        }
    }
    let runtimes = (runtimes.into_iter())
        .map(|(runtime, is_64)| (runtime, installer(runtime, is_64, &places)))
        .collect();
    (runtimes, unknown.into_iter().collect(), places)
}

/// What is known about a game that did not open. `seconds_ago` is how long ago it was started.
pub fn look(target: &LaunchTarget, folders: &[PathBuf], seconds_ago: u64) -> Vec<Reason> {
    let (runtimes, unknown, places) = needs(Some(target), folders);
    let mut found: Vec<Reason> = (runtimes.into_iter())
        .map(|(runtime, installer)| Reason::Runtime { runtime, installer })
        .collect();
    if !unknown.is_empty() {
        found.push(Reason::Files(unknown));
    }
    // A missing file explains the crash too.
    if found.is_empty() {
        found.extend(crash(&places, seconds_ago));
    }
    found
}

/// Looks through a folder, not far, as some games have a hundred thousand files.
fn files(folder: &Path, deep: usize, tell: &mut impl FnMut(&Path)) {
    let Ok(all) = std::fs::read_dir(folder) else {
        return;
    };
    let mut inside = Vec::new();
    for file in all.flatten().take(2_000) {
        match file.file_type() {
            Ok(kind) if kind.is_dir() => inside.push(file.path()),
            Ok(kind) if kind.is_file() => tell(&file.path()),
            _ => {}
        }
    }
    if deep > 0 {
        for folder in inside {
            files(&folder, deep - 1, tell);
        }
    }
}

fn may_be_the_game(path: &Path) -> bool {
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase());
    name.is_some_and(|name| {
        name.ends_with(".exe")
            && ![
                "unins", "setup", "redist", "crash", "report", "install", "helper", "dotnet",
            ]
            .iter()
            .any(|other| name.contains(other))
    })
}

fn installer(runtime: Runtime, is_64: bool, places: &[PathBuf]) -> Option<PathBuf> {
    let mut all: Vec<PathBuf> = places.to_vec();
    // Steam keeps those of all its games in one place beside them.
    all.extend(places.iter().filter_map(|place| {
        let games = (place.ancestors()).find(|at| {
            at.file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("common"))
        })?;
        Some(games.join("Steamworks Shared").join("_CommonRedist"))
    }));
    let mut found = None;
    for place in all {
        files(&place, 4, &mut |path| {
            if found.is_none() && runtime.is_installer(path, is_64) {
                found = Some(path.to_owned());
            }
        });
        if found.is_some() {
            break;
        }
    }
    found
}

/// The files that a program needs right at its start and that are nowhere, in small letters,
/// with whether it is a program of 64 bits.
fn missing(program: &Path) -> Vec<(String, bool)> {
    let Some(folder) = program.parent() else {
        return Vec::new();
    };
    let windows =
        std::env::var_os("SystemRoot").map_or_else(|| r"C:\Windows".into(), PathBuf::from);
    let mut left = VecDeque::from([program.to_owned()]);
    let mut seen = HashSet::new();
    let mut gone = Vec::new();
    while let Some(file) = left.pop_front() {
        let Some((is_64, needed)) = needed_by(&file) else {
            continue;
        };
        let system = windows.join(if is_64 { "System32" } else { "SysWOW64" });
        for dll in needed {
            if !seen.insert(dll.clone()) || is_elsewhere(&dll) {
                continue;
            }
            let own = folder.join(&dll);
            if own.is_file() {
                // What the game brings needs files of Windows too.
                if seen.len() < MOST_LIBRARIES {
                    left.push_back(own);
                }
                continue;
            }
            let on_path = || {
                std::env::var_os("PATH").is_some_and(|all| {
                    std::env::split_paths(&all).any(|place| place.join(&dll).is_file())
                })
            };
            if !system.join(&dll).is_file() && !windows.join(&dll).is_file() && !on_path() {
                gone.push((dll, is_64));
            }
        }
    }
    gone
}

/// Names that Windows itself gives a meaning to, so that no file has to be there.
fn is_elsewhere(dll: &str) -> bool {
    dll.starts_with("api-ms-")
        || dll.starts_with("ext-ms-")
        // These lie in a store of their own, by version.
        || ["msvcr80", "msvcp80", "msvcm80", "mfc80", "msvcr90", "msvcp90", "msvcm90", "mfc90"]
            .iter()
            .any(|name| dll.starts_with(name))
}

/// The libraries that a program or library names, in small letters, and whether it has 64 bits.
fn needed_by(file: &Path) -> Option<(bool, Vec<String>)> {
    let mut file = File::open(file).ok()?;
    let mut read = |at: u64, length: usize| -> Option<Vec<u8>> {
        let mut data = vec![0; length];
        file.seek(SeekFrom::Start(at)).ok()?;
        let mut got = 0;
        while got < length {
            match file.read(&mut data[got..]).ok()? {
                0 => break,
                n => got += n,
            }
        }
        data.truncate(got);
        Some(data)
    };
    let small = |data: &[u8], at: usize| -> Option<u16> {
        Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
    };
    let large = |data: &[u8], at: usize| -> Option<u32> {
        Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
    };
    let first = read(0, 64)?;
    if first.get(..2)? != b"MZ" {
        return None;
    }
    let start = u64::from(large(&first, 60)?);
    let head = read(start, 24 + 240)?;
    if head.get(..4)? != b"PE\0\0" {
        return None;
    }
    let (sections, optional) = (small(&head, 6)?, small(&head, 20)?);
    let is_64 = match small(&head, 24)? {
        0x20b => true,
        0x10b => false,
        _ => return None,
    };
    // The second directory is the one of the libraries.
    let imports = large(&head, 24 + if is_64 { 112 } else { 96 } + 8)?;
    let table = read(
        start + 24 + u64::from(optional),
        usize::from(sections.min(96)) * 40,
    )?;
    let place = |address: u32| -> Option<u64> {
        table.as_chunks::<40>().0.iter().find_map(|section| {
            let (size, begins) = (large(section, 8)?, large(section, 12)?);
            let (raw, at) = (large(section, 16)?, large(section, 20)?);
            let inside = address.checked_sub(begins)?;
            (inside < size.max(raw)).then(|| u64::from(at) + u64::from(inside))
        })
    };
    let mut all = Vec::new();
    if imports == 0 {
        return Some((is_64, all));
    }
    let list = read(place(imports)?, 20 * 256)?;
    for entry in list.as_chunks::<20>().0 {
        let name = large(entry, 12)?;
        if name == 0 {
            break;
        }
        let text = read(place(name)?, 128)?;
        let end = text.iter().position(|&letter| letter == 0)?;
        let text = std::str::from_utf8(&text[..end]).ok()?.to_lowercase();
        // Only a plain name; nothing else is looked for in folders.
        if !text.is_empty() && !text.contains(['/', '\\', ':']) {
            all.push(text);
        }
    }
    Some((is_64, all))
}

/// What Windows noted: the program, where in it, and the path.
fn crash(places: &[PathBuf], seconds_ago: u64) -> Option<Reason> {
    let noted = noted_crashes(seconds_ago);
    let crash = noted.iter().find_map(|note| {
        let fields = fields(note);
        let path = fields.get(10)?.to_lowercase();
        let is_ours = (places.iter())
            .map(|place| place.to_string_lossy().to_lowercase())
            .any(|place| !place.is_empty() && Path::new(&path).starts_with(place));
        is_ours.then(|| (fields[0].clone(), fields[3].clone()))
    });
    crash.map(|(program, module)| reason_of(program, module))
}

fn reason_of(program: String, module: String) -> Reason {
    let low = module.to_lowercase();
    let drivers = [
        "nvwgf",
        "nvogl",
        "nvd3d",
        "nvgpucomp",
        "atidxx",
        "amdxx",
        "amdxn",
        "amdxc",
        "atio6",
        "atig6",
        "amdvlk",
        "igd",
        "igxelp",
        "igvk",
        "intelocl",
    ];
    if drivers.iter().any(|name| low.starts_with(name)) {
        Reason::Graphics { module }
    } else {
        Reason::Crashed { program, module }
    }
}

/// The values of a note in their order.
fn fields(xml: &str) -> Vec<String> {
    (xml.split("<Data").skip(1))
        .filter_map(|rest| {
            let (head, rest) = rest.split_once('>')?;
            if head.ends_with('/') {
                return Some(String::new());
            }
            let (value, _) = rest.split_once("</Data>")?;
            Some(
                value
                    .replace("&lt;", "<")
                    .replace("&gt;", ">")
                    .replace("&apos;", "'")
                    .replace("&quot;", "\"")
                    .replace("&amp;", "&"),
            )
        })
        .collect()
}

#[cfg(not(windows))]
fn noted_crashes(_: u64) -> Vec<String> {
    Vec::new()
}

/// The newest notes of Windows about programs that crashed.
#[cfg(windows)]
fn noted_crashes(seconds_ago: u64) -> Vec<String> {
    use windows::{
        Win32::System::EventLog::{
            EVT_HANDLE, EvtClose, EvtNext, EvtQuery, EvtQueryChannelPath, EvtQueryReverseDirection,
            EvtRender, EvtRenderEventXml,
        },
        core::{HSTRING, w},
    };
    let asked = HSTRING::from(format!(
        "*[System[Provider[@Name='Application Error'] and (EventID=1000) and \
         TimeCreated[timediff(@SystemTime) <= {}]]]",
        seconds_ago.saturating_mul(1_000)
    ));
    let mut all = Vec::new();
    // SAFETY: every handle is closed once, and each buffer is as long as it says.
    unsafe {
        let flags = EvtQueryChannelPath.0 | EvtQueryReverseDirection.0;
        let Ok(query) = EvtQuery(None, w!("Application"), &asked, flags) else {
            return all;
        };
        let mut events = [0_isize; 16];
        let mut count = 0;
        if EvtNext(query, &mut events, 2_000, 0, &mut count).is_ok() {
            for &event in events.iter().take(count as usize) {
                let event = EVT_HANDLE(event);
                let mut text = vec![0_u16; 16 * 1024];
                let (mut used, mut values) = (0, 0);
                let drawn = EvtRender(
                    None,
                    event,
                    EvtRenderEventXml.0,
                    (text.len() * 2) as u32,
                    Some(text.as_mut_ptr().cast()),
                    &mut used,
                    &mut values,
                );
                if drawn.is_ok() {
                    let end = (used as usize / 2).min(text.len());
                    all.push(
                        String::from_utf16_lossy(&text[..end])
                            .trim_end_matches('\0')
                            .to_owned(),
                    );
                }
                let _ = EvtClose(event);
            }
        }
        let _ = EvtClose(query);
    }
    all
}

/// What the person may have done about it.
#[derive(Clone, Debug)]
pub enum Fix {
    /// Starts an installer that lies with a game. Windows asks the person for permission.
    Installer(PathBuf),
    /// Lets a store check the files of its game.
    Check { source: Source, source_id: String },
}

impl Fix {
    pub fn run(&self) -> Result<()> {
        match self {
            Self::Installer(path) => {
                ensure!(
                    path.is_file(),
                    t!("windows.executable_is_missing", path = path.display())
                );
                super::start_and_ask(path, "", path.parent())
            }
            Self::Check {
                source: Source::Steam,
                source_id,
            } => {
                let app: u32 = source_id.parse()?;
                super::launch_uri(&format!("steam://validate/{app}"))
            }
            Self::Check { .. } => bail!(t!("files.not_available")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context;

    #[test]
    fn a_program_tells_what_it_needs() -> Result<()> {
        let own = std::env::current_exe()?;
        let (is_64, needed) = needed_by(&own).context("not read")?;
        assert_eq!(is_64, cfg!(target_pointer_width = "64"));
        assert!(needed.iter().any(|dll| dll == "kernel32.dll"), "{needed:?}");
        // This test runs, so nothing of it can be missing.
        assert_eq!(missing(&own), []);

        let folder = tempfile::tempdir()?;
        let broken = folder.path().join("broken.exe");
        std::fs::write(&broken, b"MZ and nothing else")?;
        assert!(needed_by(&broken).is_none());
        // The same program, asking for a file that is nowhere.
        let mut data = std::fs::read(&own)?;
        let name = needed.iter().find(|dll| dll.len() >= 12).context("name")?;
        let at = (data.windows(name.len()))
            .position(|part| part.eq_ignore_ascii_case(name.as_bytes()))
            .context("not found")?;
        let other = format!("d3dx9_{:0>1$}", "", name.len() - 6);
        data[at..at + other.len()].copy_from_slice(other.as_bytes());
        let game = folder.path().join("game.exe");
        std::fs::write(&game, data)?;
        assert_eq!(missing(&game), [(other, is_64)]);

        let installer = folder.path().join("_CommonRedist/DirectX/DXSETUP.exe");
        std::fs::create_dir_all(installer.parent().context("folder")?)?;
        std::fs::write(&installer, "x")?;
        let target = LaunchTarget::Executable {
            path: game,
            args: vec![],
            working_dir: None,
            env: vec![],
        };
        assert_eq!(
            look(&target, &[], 1),
            [Reason::Runtime {
                runtime: Runtime::DirectX,
                installer: Some(installer),
            }]
        );
        Ok(())
    }

    #[test]
    fn files_are_known_by_what_brings_them() {
        let of = Runtime::of;
        assert_eq!(
            of("vcruntime140_1.dll"),
            Some(Runtime::VisualC("2015–2022"))
        );
        assert_eq!(of("msvcp100.dll"), Some(Runtime::VisualC("2010")));
        assert_eq!(of("xinput1_3.dll"), Some(Runtime::DirectX));
        assert_eq!(of("steam_api64.dll"), None);
        let newest = Runtime::VisualC("2015–2022");
        assert!(newest.is_installer(Path::new("vcredist/2019/vc_redist.x64.exe"), true));
        assert!(!newest.is_installer(Path::new("vcredist/2019/vc_redist.x64.exe"), false));
        assert!(!newest.is_installer(Path::new("vcredist/2010/vcredist_x64.exe"), true));
        let old = Runtime::VisualC("2010");
        assert!(old.is_installer(Path::new("vcredist/2010/vcredist_x86.exe"), false));
    }

    #[test]
    fn a_note_of_windows_is_read() {
        let note = r#"<Event><EventData><Data Name='AppName'>game.exe</Data>
            <Data>1.0</Data><Data>5f</Data><Data>nvwgf2umx.dll</Data><Data/>
            <Data>5f</Data><Data>c0000005</Data><Data>1</Data><Data>2</Data><Data>3</Data>
            <Data>D:\Games\A &amp; B\game.exe</Data></EventData></Event>"#;
        let all = fields(note);
        assert_eq!(all[10], r"D:\Games\A & B\game.exe");
        assert_eq!(
            reason_of(all[0].clone(), all[3].clone()),
            Reason::Graphics {
                module: "nvwgf2umx.dll".into()
            }
        );
        // Asking works on this PC, whatever there is.
        let _ = noted_crashes(60);
    }
}
