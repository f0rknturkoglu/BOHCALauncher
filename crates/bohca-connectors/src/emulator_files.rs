//! The files of an emulator that BOHCA installed. A new version takes the place of the old one
//! file by file, because some emulators keep saves and settings in their own folder. What it
//! replaces is kept, so that the version before can come back.
use crate::{
    game_files::{Pace, Receipt, delete, inside, key, read, rename, walk, write},
    zipped,
};
use anyhow::{Context, Result, bail, ensure};
use bohca_core::{
    emulation::{Emulator, Version},
    t,
};
use bohca_platform_windows::{emulators::recognise, game_setup::free_space};
use sevenz_rust2::{ArchiveReader, Password};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::Ordering,
};

/// The emulator itself.
const APP: &str = "app";
/// What the version before had and this one has not.
const BEFORE: &str = "before";
/// A version that was unpacked but is not in its place yet.
const FRESH: &str = "new";
/// What is being replaced right now.
const OLD: &str = "old";
const KEPT: &str = "installed.json";
const JOURNAL: &str = "change.json";
const CORES: &str = "cores";
/// No emulator is larger than this.
const LARGEST: u64 = 8 * 1024 * 1024 * 1024;
const LARGEST_CORE: u64 = 512 * 1024 * 1024;
/// Kept free for Windows and everything else.
const MARGIN: u64 = 512 * 1024 * 1024;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct Put {
    version: Version,
    came: Receipt,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct Kept {
    now: Put,
    before: Option<Put>,
}

/// Written down before files are moved, so that a power cut does not leave half of each version.
#[derive(serde::Serialize, serde::Deserialize)]
struct Change {
    /// The folder that the arriving files come from.
    from: String,
    arriving: Vec<String>,
    /// Whether what is replaced can come back later.
    keep_old: bool,
    /// All files are in their place; only tidying up is left.
    done: bool,
    next: Kept,
}

/// An emulator that BOHCA installed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Own {
    pub program: PathBuf,
    pub version: Version,
    pub before: Option<Version>,
}

/// The place for one emulator in BOHCA's folder.
#[derive(Clone, Debug)]
pub struct Home {
    folder: PathBuf,
    emulator: Emulator,
}

impl Home {
    /// `emulators` is BOHCA's folder for all of them.
    pub fn of(emulators: &Path, emulator: Emulator) -> Self {
        Self {
            folder: emulators.join(emulator.key()),
            emulator,
        }
    }

    fn at(&self, name: &str) -> PathBuf {
        self.folder.join(name)
    }

    /// Where its archive is stored until it is unpacked.
    pub fn downloads(&self) -> PathBuf {
        self.at("fetched")
    }

    fn kept(&self) -> Option<Kept> {
        read(&self.at(KEPT))
    }

    fn program_in(&self, folder: &Path) -> Option<PathBuf> {
        let mut programs: Vec<_> = (fs::read_dir(folder).ok()?.flatten())
            .map(|entry| entry.path())
            .filter(|path| recognise(path) == Some(self.emulator))
            .collect();
        programs.sort();
        programs.into_iter().next()
    }

    pub fn own(&self) -> Option<Own> {
        let kept = self.kept()?;
        Some(Own {
            program: self.program_in(&self.at(APP))?,
            version: kept.now.version,
            before: kept.before.map(|before| before.version),
        })
    }

    /// Unpacks an archive of the emulator. It is not in its place yet.
    pub fn unpack(&self, archive: &Path, pace: &Pace) -> Result<()> {
        let fresh = self.at(FRESH);
        delete(&fresh)?;
        fs::create_dir_all(&fresh)?;
        let seven = archive.extension().is_some_and(|end| end == "7z");
        let unpacked = if seven {
            unpack_7z(archive, &fresh, pace)
        } else {
            unpack_zip(archive, &fresh, pace)
        };
        let complete = unpacked.and_then(|()| {
            let program = self.program_in(&fresh);
            program.with_context(|| t!("emulators.not_in_archive", name = self.emulator.name()))
        });
        if complete.is_err() {
            let _ = delete(&fresh);
        }
        complete.map(|_| ())
    }

    /// Whether the program runs is told by Windows: it lets nobody write into one that does.
    pub fn ensure_closed(&self) -> Result<()> {
        let Some(program) = self.program_in(&self.at(APP)) else {
            return Ok(());
        };
        let opened = fs::OpenOptions::new().write(true).open(program);
        ensure!(
            opened.is_ok(),
            t!("emulators.close_it_first", name = self.emulator.name())
        );
        Ok(())
    }

    /// Puts what was unpacked in the place of what is there.
    pub fn put(&self, version: Version, pace: &Pace) -> Result<()> {
        self.ensure_closed()?;
        let mut came = Receipt::of(&self.at(FRESH), pace)?;
        came.folder = self.at(APP);
        let now = Put { version, came };
        let before = self.kept().map(|kept| kept.now);
        self.swap(FRESH, Kept { now, before }, true, &mut || Ok(()))
    }

    /// Brings the version before back. The newer one is not kept.
    pub fn go_back(&self) -> Result<()> {
        self.ensure_closed()?;
        let now = (self.kept().and_then(|kept| kept.before))
            .context(t!("emulators.no_version_before"))?;
        let next = Kept { now, before: None };
        self.swap(BEFORE, next, false, &mut || Ok(()))
    }

    fn swap(
        &self,
        from: &str,
        next: Kept,
        keep_old: bool,
        step: &mut dyn FnMut() -> Result<()>,
    ) -> Result<()> {
        let swapped = self.carry_out(from, next, keep_old, step);
        self.recover()?;
        swapped
    }

    fn carry_out(
        &self,
        from: &str,
        next: Kept,
        keep_old: bool,
        step: &mut dyn FnMut() -> Result<()>,
    ) -> Result<()> {
        let (app, old, source) = (self.at(APP), self.at(OLD), self.at(from));
        let sums = |receipt: &Receipt| -> HashMap<String, u32> {
            (receipt.files.iter())
                .map(|entry| (key(&entry.path), entry.sum))
                .collect()
        };
        let came = self.kept().map(|kept| kept.now.came).unwrap_or_default();
        let (was, is) = (sums(&came), sums(&next.now.came));
        // The same in both versions. If the person changed it, it stays changed.
        let stays = |name: &str| {
            let name = key(name);
            was.contains_key(&name) && was.get(&name) == is.get(&name)
        };
        let there = |name: &str| inside(&app, name).is_some_and(|path| path.exists());
        let leaving: Vec<_> = (came.files.iter())
            .map(|entry| entry.path.clone())
            .filter(|name| !stays(name))
            .collect();
        let arriving: Vec<_> = (walk(&source)?.into_iter())
            .map(|file| file.name)
            .filter(|name| !(stays(name) && there(name)))
            .collect();
        delete(&old)?;
        fs::create_dir_all(&old)?;
        fs::create_dir_all(&app)?;
        let mut change = Change {
            from: from.into(),
            arriving,
            keep_old,
            done: false,
            next,
        };
        write(&self.at(JOURNAL), &change)?;
        step()?;
        for name in leaving.iter().chain(&change.arriving) {
            // Files of the person that are called like new ones are replaced too, but kept.
            if there(name) {
                shift(&app, &old, name).context(t!("care.files_in_use"))?;
                step()?;
            }
        }
        for name in &change.arriving {
            shift(&source, &app, name)?;
            step()?;
        }
        change.done = true;
        write(&self.at(JOURNAL), &change)?;
        step()
    }

    /// Finishes a change that got to its end, and takes back any other.
    pub fn recover(&self) -> Result<()> {
        let journal = self.at(JOURNAL);
        let (app, old, before) = (self.at(APP), self.at(OLD), self.at(BEFORE));
        if let Some(change) = read::<Change>(&journal) {
            if change.done {
                write(&self.at(KEPT), &change.next)?;
                if old.is_dir() {
                    prune(&app, &old)?;
                    delete(&before)?;
                    if change.keep_old {
                        rename(&old, &before)?;
                    }
                }
            } else {
                let source = self.at(&change.from);
                for name in &change.arriving {
                    let is_back = inside(&source, name).is_none_or(|path| path.exists());
                    if !is_back && inside(&app, name).is_some_and(|path| path.exists()) {
                        shift(&app, &source, name)?;
                    }
                }
                if old.is_dir() {
                    for file in walk(&old)? {
                        shift(&old, &app, &file.name)?;
                    }
                }
            }
            delete(&old)?;
        }
        // Also what was only unpacked. Its archive stays, so that trying again is quick.
        delete(&self.at(FRESH))?;
        if journal.exists() {
            fs::remove_file(journal)?;
        }
        Ok(())
    }

    /// Whether a change was interrupted.
    pub fn is_unfinished(&self) -> bool {
        self.at(JOURNAL).exists() || self.at(FRESH).exists()
    }

    /// Deletes everything that came with the emulator. What it wrote itself stays: saves and
    /// settings. Returns whether there was any of that.
    pub fn remove(&self) -> Result<bool> {
        self.ensure_closed()?;
        if let Some(kept) = self.kept() {
            kept.now.came.delete(&self.at(APP))?;
        }
        for name in [BEFORE, FRESH, OLD] {
            delete(&self.at(name))?;
        }
        delete(&self.downloads())?;
        for name in [KEPT, JOURNAL] {
            let file = self.at(name);
            if file.exists() {
                fs::remove_file(file)?;
            }
        }
        // Fails while something is in it, as it should.
        let _ = fs::remove_dir(&self.folder);
        Ok(self.folder.exists())
    }

    /// The cores that BOHCA brought to RetroArch.
    pub fn cores(&self) -> Vec<String> {
        let files = self.kept().map(|kept| kept.now.came.files);
        (files.iter().flatten())
            .filter_map(|entry| {
                let name = entry.path.strip_prefix("cores/")?;
                Some(name.strip_suffix("_libretro.dll")?.to_owned())
            })
            .collect()
    }

    /// Puts a core out of its archive beside a version that was unpacked. `sum` is what the
    /// makers say about it.
    pub fn unpack_core(&self, archive: &Path, core: &str, sum: u32, pace: &Pace) -> Result<()> {
        let damaged = || t!("fetch.damaged", name = core);
        let wanted = core_file(core)?;
        let mut file = File::open(archive)?;
        let entry = (zipped::entries(&mut file)
            .with_context(damaged)?
            .into_iter())
        .find(|entry| entry.name.eq_ignore_ascii_case(&wanted))
        .filter(|entry| entry.sum == sum && entry.size <= LARGEST_CORE)
        .with_context(damaged)?;
        let folder = self.at(FRESH).join(CORES);
        fs::create_dir_all(&folder)?;
        let mut contents = zipped::open(&mut file, &entry).with_context(damaged)?;
        let place = folder.join(wanted);
        let stored = store(&mut *contents, &place, entry.size, pace)?;
        if stored != sum {
            fs::remove_file(place)?;
            bail!(damaged());
        }
        Ok(())
    }

    /// Takes a core as it is into the version that was unpacked.
    pub fn keep_core(&self, core: &str) -> Result<()> {
        let file = core_file(core)?;
        let (from, to) = (self.at(APP).join(CORES), self.at(FRESH).join(CORES));
        fs::create_dir_all(&to)?;
        if from.join(&file).is_file() {
            fs::copy(from.join(&file), to.join(&file))?;
        }
        Ok(())
    }

    /// Adds the unpacked cores to the version that is there.
    pub fn add_cores(&self, pace: &Pace) -> Result<()> {
        let (app, fresh) = (self.at(APP), self.at(FRESH));
        let mut kept = self.kept().context(t!("emulators.not_from_bohca"))?;
        for mut entry in Receipt::of(&fresh.join(CORES), pace)?.files {
            entry.path = format!("{CORES}/{}", entry.path);
            let taken = inside(&app, &entry.path).is_none_or(|place| place.exists());
            if !taken {
                shift(&fresh, &app, &entry.path)?;
                kept.now.came.files.push(entry);
            }
        }
        write(&self.at(KEPT), &kept)?;
        delete(&fresh)
    }

    /// Deletes what was unpacked but not used.
    pub fn tidy(&self) {
        let _ = delete(&self.at(FRESH));
    }
}

fn core_file(core: &str) -> Result<String> {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    ensure!(
        !core.is_empty() && core.chars().all(plain),
        t!("fetch.unexpected_file")
    );
    Ok(format!("{core}_libretro.dll"))
}

/// Moves a file from one folder to the same place in another on the same drive.
fn shift(from: &Path, to: &Path, name: &str) -> Result<()> {
    let places = inside(from, name).zip(inside(to, name));
    let (from, to) = places.context(t!("care.unreadable_name"))?;
    if let Some(around) = to.parent() {
        fs::create_dir_all(around)?;
    }
    rename(&from, &to).with_context(|| from.display().to_string())
}

/// Deletes folders that are in `gone` too and have nothing left in them.
fn prune(app: &Path, gone: &Path) -> Result<()> {
    for entry in fs::read_dir(gone)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            let folder = app.join(entry.file_name());
            prune(&folder, &entry.path())?;
            // Fails while something is in it, as it should.
            let _ = fs::remove_dir(folder);
        }
    }
    Ok(())
}

/// Writes a file and returns its checksum. It may not be larger than announced.
fn store(from: &mut dyn Read, place: &Path, size: u64, pace: &Pace) -> Result<u32> {
    let mut file = File::create(place).with_context(|| place.display().to_string())?;
    let mut sum = crc32fast::Hasher::new();
    let mut buffer = vec![0; 256 * 1024];
    let mut left = size;
    loop {
        pace.go_on()?;
        match from.read(&mut buffer)? {
            0 => break,
            count => {
                left = (left.checked_sub(count as u64)).context(t!("emulators.archive_damaged"))?;
                file.write_all(&buffer[..count])?;
                sum.update(&buffer[..count]);
                pace.add(count as u64);
            }
        }
    }
    ensure!(left == 0, t!("emulators.archive_damaged"));
    Ok(sum.finalize())
}

/// Where the files of an archive go. Many archives have everything in one folder; that one is
/// left out.
struct Layout {
    folder: PathBuf,
    skip: String,
}

impl Layout {
    fn new<'a>(
        folder: &Path,
        files: impl Iterator<Item = (&'a str, u64)>,
        pace: &Pace,
    ) -> Result<Self> {
        let mut first: Option<String> = None;
        let mut shared = true;
        let mut size = 0u64;
        for (name, bytes) in files {
            size = size.saturating_add(bytes);
            let name = name.replace('\\', "/");
            let around = name.split_once('/').map(|(around, _)| format!("{around}/"));
            shared &= around.is_some() && first.as_ref().is_none_or(|f| Some(f) == around.as_ref());
            first = around.or(first);
        }
        ensure!(size > 0 && size <= LARGEST, t!("emulators.archive_damaged"));
        let free = free_space(folder)?;
        ensure!(free >= size + MARGIN, t!("emulators.no_room"));
        pace.done.store(0, Ordering::Relaxed);
        pace.size.store(size, Ordering::Relaxed);
        Ok(Self {
            folder: folder.to_owned(),
            skip: first.filter(|_| shared).unwrap_or_default(),
        })
    }

    fn place(&self, name: &str) -> Result<PathBuf> {
        let name = name.replace('\\', "/");
        let name = name.strip_prefix(&self.skip).unwrap_or(&name);
        // Nothing in an archive may lead out of the folder, nor into a stream of a file.
        let place = (!name.contains(':')).then(|| inside(&self.folder, name));
        let place = place.flatten().context(t!("emulators.archive_damaged"))?;
        if let Some(around) = place.parent() {
            fs::create_dir_all(around)?;
        }
        Ok(place)
    }
}

fn unpack_zip(archive: &Path, folder: &Path, pace: &Pace) -> Result<()> {
    let damaged = || t!("emulators.archive_damaged");
    let mut file = File::open(archive)?;
    let entries: Vec<_> = (zipped::entries(&mut file)
        .with_context(damaged)?
        .into_iter())
    .filter(|entry| !entry.name.ends_with(['/', '\\']))
    .collect();
    let files = entries
        .iter()
        .map(|entry| (entry.name.as_str(), entry.size));
    let layout = Layout::new(folder, files, pace)?;
    for entry in &entries {
        let place = layout.place(&entry.name)?;
        let mut contents = zipped::open(&mut file, entry).with_context(damaged)?;
        let sum = store(&mut *contents, &place, entry.size, pace)?;
        ensure!(sum == entry.sum, damaged());
    }
    Ok(())
}

fn unpack_7z(archive: &Path, folder: &Path, pace: &Pace) -> Result<()> {
    let damaged = || t!("emulators.archive_damaged");
    let mut reader = ArchiveReader::open(archive, Password::empty()).with_context(damaged)?;
    let files = (reader.archive().files.iter())
        .filter(|entry| !entry.is_directory)
        .map(|entry| (entry.name.as_str(), entry.size));
    let layout = Layout::new(folder, files, pace)?;
    let mut trouble = None;
    let unpacked = reader.for_each_entries(|entry, contents| {
        if entry.is_directory || entry.is_anti_item {
            return Ok(true);
        }
        let stored = (layout.place(&entry.name))
            .and_then(|place| store(contents, &place, entry.size, pace))
            .and_then(|sum| {
                ensure!(!entry.has_crc || u64::from(sum) == entry.crc, damaged());
                Ok(())
            });
        trouble = stored.err();
        Ok(trouble.is_none())
    });
    trouble.map_or(Ok(()), Err)?;
    unpacked.with_context(damaged)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeMap, io::Cursor};

    type Files = BTreeMap<String, String>;

    fn put(folder: &Path, files: &[(&str, &str)]) -> Result<()> {
        for (name, text) in files {
            let file = folder.join(name);
            fs::create_dir_all(file.parent().context("no folder")?)?;
            fs::write(file, text)?;
        }
        Ok(())
    }

    fn files(folder: &Path) -> Result<Files> {
        if !folder.exists() {
            return Ok(Files::new());
        }
        (walk(folder)?.into_iter())
            .map(|file| {
                let text = fs::read_to_string(folder.join(&file.name))?;
                Ok((file.name, text))
            })
            .collect()
    }

    fn version(number: i64) -> Version {
        Version {
            name: format!("{number}.0"),
            released: number,
        }
    }

    const ONE: [(&str, &str); 4] = [
        ("PPSSPPWindows64.exe", "program 1"),
        ("assets/same.txt", "same"),
        ("assets/old/gone.txt", "gone in 2"),
        ("assets/list.ini", "list 1"),
    ];
    const TWO: [(&str, &str); 4] = [
        ("PPSSPPWindows64.exe", "program 2"),
        ("assets/same.txt", "same"),
        ("assets/list.ini", "list 2"),
        ("assets/new.txt", "only in 2"),
    ];
    /// Written by the emulator and the person after the first version came.
    const THEIRS: [(&str, &str); 3] = [
        ("memstick/save.bin", "my save"),
        ("assets/same.txt", "same, but mine"),
        ("assets/new.txt", "mine of the same name"),
    ];

    fn home(place: &Path) -> Result<Home> {
        let home = Home::of(place, Emulator::Ppsspp);
        put(&home.at(FRESH), &ONE)?;
        home.put(version(1), &Pace::default())?;
        put(&home.at(APP), &THEIRS)?;
        Ok(home)
    }

    fn with_theirs(files: &[(&str, &str)], theirs: &[(&str, &str)]) -> Files {
        (files.iter().chain(theirs))
            .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
            .collect()
    }

    #[test]
    fn an_update_keeps_what_the_person_made_and_can_be_taken_back() -> Result<()> {
        let place = tempfile::tempdir()?;
        let home = home(place.path())?;
        let own = home.own().context("nothing installed")?;
        assert_eq!((own.version, own.before), (version(1), None));

        put(&home.at(FRESH), &TWO)?;
        home.put(version(2), &Pace::default())?;
        assert_eq!(files(&home.at(APP))?, with_theirs(&TWO, &THEIRS[..2]));
        assert!(!home.at(APP).join("assets/old").exists());
        let own = home.own().context("nothing installed")?;
        assert_eq!((own.version, own.before), (version(2), Some(version(1))));

        put(&home.at(APP), &[("memstick/save.bin", "a newer save")])?;
        home.go_back()?;
        let mut expected = with_theirs(&ONE, &THEIRS);
        expected.insert("memstick/save.bin".into(), "a newer save".into());
        assert_eq!(files(&home.at(APP))?, expected);
        let own = home.own().context("nothing installed")?;
        assert_eq!((own.version, own.before), (version(1), None));
        assert!(home.go_back().is_err());
        for name in [BEFORE, OLD, FRESH, JOURNAL] {
            assert!(!home.at(name).exists(), "{name}");
        }

        // Only what came with it goes.
        assert!(home.remove()?);
        let left = with_theirs(&[], &[THEIRS[0], THEIRS[2]]);
        assert_eq!(files(&home.at(APP))?, {
            let mut left = left;
            left.insert("memstick/save.bin".into(), "a newer save".into());
            left
        });
        assert_eq!(home.own(), None);
        Ok(())
    }

    #[test]
    fn a_power_cut_leaves_one_whole_version() -> Result<()> {
        for back in [false, true] {
            let mut finished = false;
            for cut in 0..100 {
                let place = tempfile::tempdir()?;
                let home = home(place.path())?;
                put(&home.at(FRESH), &TWO)?;
                let two = Put {
                    version: version(2),
                    came: Receipt::of(&home.at(FRESH), &Pace::default())?,
                };
                let one = home.kept().context("nothing installed")?.now;
                let (from, next, whole) = if back {
                    home.put(version(2), &Pace::default())?;
                    let now = home.kept().and_then(|kept| kept.before);
                    let now = now.context("nothing before")?;
                    (BEFORE, Kept { now, before: None }, 1)
                } else {
                    let before = Some(one);
                    (FRESH, Kept { now: two, before }, 2)
                };
                let start = files(&home.at(APP))?;
                let mut steps = 0;
                let done = home.carry_out(from, next, !back, &mut || {
                    steps += 1;
                    ensure!(steps <= cut, "the lights went out");
                    Ok(())
                });
                // This is all that the next start knows.
                let home = Home::of(place.path(), Emulator::Ppsspp);
                assert!(home.is_unfinished());
                home.recover()?;
                assert!(!home.is_unfinished());
                let now = home.own().context("nothing installed")?.version;
                if now == version(whole) {
                    let expected = if back {
                        with_theirs(&ONE, &THEIRS)
                    } else {
                        with_theirs(&TWO, &THEIRS[..2])
                    };
                    assert_eq!(files(&home.at(APP))?, expected, "after {cut} steps");
                } else {
                    assert_eq!(files(&home.at(APP))?, start, "after {cut} steps");
                    // Another try works.
                    if back {
                        home.go_back()?;
                        assert_eq!(files(&home.at(APP))?, with_theirs(&ONE, &THEIRS));
                    }
                }
                if done.is_ok() {
                    finished = true;
                    break;
                }
            }
            assert!(finished);
        }
        Ok(())
    }

    #[test]
    #[cfg(windows)]
    fn nothing_is_replaced_while_the_program_runs() -> Result<()> {
        use std::os::windows::fs::OpenOptionsExt;
        let place = tempfile::tempdir()?;
        let home = home(place.path())?;
        let program = home.own().context("nothing installed")?.program;
        // Like Windows does it for programs that run: others may read and rename, but not write.
        let runs = fs::OpenOptions::new()
            .read(true)
            .share_mode(1 | 4)
            .open(program)?;
        put(&home.at(FRESH), &TWO)?;
        assert!(home.put(version(2), &Pace::default()).is_err());
        assert!(home.remove().is_err());
        drop(runs);
        home.put(version(2), &Pace::default())
    }

    /// Makes an archive with files that are not packed.
    fn zip(files: &[(&str, &str)]) -> Vec<u8> {
        let (mut all, mut list) = (Vec::new(), Vec::new());
        for (name, text) in files {
            let mut about = Vec::new();
            about.extend([10, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            about.extend(crc32fast::hash(text.as_bytes()).to_le_bytes());
            about.extend((text.len() as u32).to_le_bytes());
            about.extend((text.len() as u32).to_le_bytes());
            about.extend((name.len() as u16).to_le_bytes());
            about.extend([0, 0]);
            list.extend(b"PK\x01\x02\x0a\x00");
            list.extend(&about);
            list.extend([0; 10]);
            list.extend((all.len() as u32).to_le_bytes());
            list.extend(name.bytes());
            all.extend(b"PK\x03\x04");
            all.extend(&about);
            all.extend(name.bytes());
            all.extend(text.bytes());
        }
        let start = all.len() as u32;
        all.extend(&list);
        all.extend(b"PK\x05\x06\0\0\0\0");
        all.extend([(files.len() as u16).to_le_bytes(); 2].concat());
        all.extend((list.len() as u32).to_le_bytes());
        all.extend(start.to_le_bytes());
        all.extend([0, 0]);
        all
    }

    fn seven(files: &[(&str, &str)]) -> Result<Vec<u8>> {
        let mut archive = sevenz_rust2::ArchiveWriter::new(Cursor::new(Vec::new()))?;
        for (name, text) in files {
            let entry = sevenz_rust2::ArchiveEntry::new_file(name);
            archive.push_archive_entry(entry, Some(text.as_bytes()))?;
        }
        Ok(archive.finish()?.into_inner())
    }

    #[test]
    fn archives_are_unpacked_without_the_folder_around_everything() -> Result<()> {
        let place = tempfile::tempdir()?;
        let home = Home::of(place.path(), Emulator::Ppsspp);
        let around: Vec<_> = (ONE.iter())
            .map(|(name, text)| (format!("PPSSPP/{name}"), *text))
            .collect();
        let around: Vec<_> = around.iter().map(|(n, t)| (n.as_str(), *t)).collect();
        for files_in in [&ONE[..], &around] {
            for (name, bytes) in [("a.zip", zip(files_in)), ("a.7z", seven(files_in)?)] {
                let archive = place.path().join(name);
                fs::write(&archive, &bytes)?;
                home.unpack(&archive, &Pace::default())?;
                assert_eq!(files(&home.at(FRESH))?, with_theirs(&ONE, &[]), "{name}");
                // Half of it is no emulator.
                fs::write(&archive, &bytes[..bytes.len() / 2])?;
                assert!(home.unpack(&archive, &Pace::default()).is_err(), "{name}");
                assert!(!home.at(FRESH).exists());
            }
        }
        Ok(())
    }

    #[test]
    fn archives_may_not_reach_out_of_their_folder() -> Result<()> {
        let place = tempfile::tempdir()?;
        let home = Home::of(place.path(), Emulator::Ppsspp);
        for name in [
            "../out.txt",
            "a/../../out.txt",
            "C:/out.txt",
            "/out.txt",
            "a.txt:b",
        ] {
            let bad = [ONE[0], (name, "out")];
            for (archive, bytes) in [("a.zip", zip(&bad)), ("a.7z", seven(&bad)?)] {
                let archive = place.path().join(archive);
                fs::write(&archive, bytes)?;
                assert!(home.unpack(&archive, &Pace::default()).is_err(), "{name}");
            }
            assert!(!place.path().join("out.txt").exists());
        }
        // Something else than what was asked for.
        let archive = place.path().join("a.zip");
        fs::write(&archive, zip(&[("retroarch.exe", "another one")]))?;
        assert!(home.unpack(&archive, &Pace::default()).is_err());
        Ok(())
    }

    #[test]
    fn cores_belong_to_the_version() -> Result<()> {
        let place = tempfile::tempdir()?;
        let home = Home::of(place.path(), Emulator::RetroArch);
        let pace = Pace::default();
        let core = |text: &str| -> Result<(PathBuf, u32)> {
            let archive = place.path().join("core.zip");
            fs::write(&archive, zip(&[("mgba_libretro.dll", text)]))?;
            Ok((archive, crc32fast::hash(text.as_bytes())))
        };
        put(&home.at(FRESH), &[("retroarch.exe", "1")])?;
        home.put(version(1), &pace)?;
        assert!(home.cores().is_empty());

        let (archive, sum) = core("core 1")?;
        assert!(home.unpack_core(&archive, "mgba", sum ^ 1, &pace).is_err());
        assert!(home.unpack_core(&archive, "../mgba", sum, &pace).is_err());
        home.unpack_core(&archive, "mgba", sum, &pace)?;
        // The person got this one in RetroArch.
        put(&home.at(APP), &[("cores/snes9x_libretro.dll", "theirs")])?;
        home.add_cores(&pace)?;
        assert_eq!(home.cores(), ["mgba"]);

        put(&home.at(FRESH), &[("retroarch.exe", "2")])?;
        let (archive, sum) = core("core 2")?;
        home.unpack_core(&archive, "mgba", sum, &pace)?;
        home.put(version(2), &pace)?;
        let now = |name: &str| fs::read_to_string(home.at(APP).join("cores").join(name));
        assert_eq!(now("mgba_libretro.dll")?, "core 2");
        assert_eq!(now("snes9x_libretro.dll")?, "theirs");
        home.go_back()?;
        assert_eq!(now("mgba_libretro.dll")?, "core 1");
        assert_eq!(now("snes9x_libretro.dll")?, "theirs");
        Ok(())
    }

    /// With the archives that the makers hand out, in the folder `BOHCA_TEST_ARCHIVES`.
    #[test]
    #[ignore = "needs the archives of the emulators"]
    fn real_archives_are_installed_updated_and_taken_back() -> Result<()> {
        let archives = PathBuf::from(std::env::var("BOHCA_TEST_ARCHIVES")?);
        std::thread::scope(|scope| {
            let runs = [
                (Emulator::RetroArch, "retroarch.7z"),
                (Emulator::Dolphin, "dolphin.7z"),
                (Emulator::Pcsx2, "pcsx2.7z"),
                (Emulator::DuckStation, "duckstation.zip"),
                (Emulator::Ppsspp, "ppsspp.zip"),
            ]
            .map(|(emulator, name)| {
                let archive = archives.join(name);
                scope.spawn(move || -> Result<()> {
                    let place = tempfile::tempdir_in(archive.parent().context("no folder")?)?;
                    let home = Home::of(place.path(), emulator);
                    let pace = Pace::default();
                    let start = std::time::Instant::now();
                    home.unpack(&archive, &pace)?;
                    let unpacked = start.elapsed();
                    home.put(version(1), &pace)?;
                    let program = home.own().context("nothing installed")?.program;
                    let bytes = fs::read(&program)?;
                    put(&home.at(APP), &[("saves/mine.srm", "my save")])?;
                    // The same archive with another program stands in for the next version.
                    let start = std::time::Instant::now();
                    home.unpack(&archive, &pace)?;
                    let name = program.file_name().context("no name")?;
                    fs::write(home.at(FRESH).join(name), "the next one")?;
                    home.put(version(2), &pace)?;
                    assert_eq!(fs::read(&program)?, b"the next one");
                    let kept = walk(&home.at(BEFORE))?.len();
                    assert_eq!(kept, 1, "only what differs is kept");
                    home.go_back()?;
                    assert!(fs::read(&program)? == bytes);
                    let count = walk(&home.at(APP))?.len();
                    println!(
                        "{}: {count} files, unpacked in {unpacked:?}, updated in {:?}",
                        emulator.name(),
                        start.elapsed()
                    );
                    assert!(home.remove()?);
                    let left = files(&home.at(APP))?;
                    assert_eq!(left, with_theirs(&[], &[("saves/mine.srm", "my save")]));
                    Ok(())
                })
            });
            for run in runs {
                run.join()
                    .map_err(|_| anyhow::anyhow!("a test stopped"))??;
            }
            Ok(())
        })
    }
}
