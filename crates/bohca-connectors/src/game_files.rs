//! The files of games that BOHCA installed: which of them came with the game, how a folder is
//! moved, and how one version takes the place of another without losing saves.
use anyhow::{Context, Result, bail, ensure};
use bohca_core::{
    downloads::{Why, link_aside},
    t,
};
use bohca_platform_windows::game_setup;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::HashMap,
    fs::{self, File, FileTimes},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, UNIX_EPOCH},
};

/// How far work on files has come, and whether it shall stop.
#[derive(Default)]
pub struct Pace {
    pub cancel: Arc<AtomicBool>,
    pub done: AtomicU64,
    pub size: AtomicU64,
}

impl Pace {
    pub(crate) fn go_on(&self) -> Result<()> {
        ensure!(!self.cancel.load(Ordering::Relaxed), t!("setup.cancelled"));
        Ok(())
    }

    pub(crate) fn add(&self, bytes: u64) {
        self.done.fetch_add(bytes, Ordering::Relaxed);
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Entry {
    /// With `/` between the folders.
    pub(crate) path: String,
    size: u64,
    pub(crate) sum: u32,
    /// Seconds since 1970.
    time: u64,
}

/// What came with a game that BOHCA unpacked. Everything else in its folder was made later, by
/// the game or by the person.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Receipt {
    pub folder: PathBuf,
    pub(crate) files: Vec<Entry>,
}

/// A file below a folder, and its name in there.
pub(crate) struct Found {
    pub(crate) path: PathBuf,
    pub(crate) name: String,
    pub(crate) size: u64,
    time: u64,
}

/// All files of a folder. Links are not followed: what they lead to is not part of the game.
pub(crate) fn walk(folder: &Path) -> Result<Vec<Found>> {
    let mut found = Vec::new();
    let mut folders = vec![(folder.to_path_buf(), String::new())];
    while let Some((folder, before)) = folders.pop() {
        for entry in fs::read_dir(&folder).with_context(|| folder.display().to_string())? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let name = entry.file_name();
            let name = name.to_str().context(t!("care.unreadable_name"))?;
            let name = format!("{before}{name}");
            if kind.is_dir() {
                folders.push((entry.path(), format!("{name}/")));
            } else if kind.is_file() {
                let about = entry.metadata()?;
                found.push(Found {
                    path: entry.path(),
                    name,
                    size: about.len(),
                    time: seconds(&about),
                });
            }
        }
    }
    Ok(found)
}

fn seconds(about: &fs::Metadata) -> u64 {
    (about.modified().ok())
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |time| time.as_secs())
}

/// The bytes of all files in a folder.
pub fn size_of(folder: &Path) -> Result<u64> {
    Ok(walk(folder)?.iter().map(|file| file.size).sum())
}

/// How many files are in a folder.
pub fn count(folder: &Path) -> Result<usize> {
    Ok(walk(folder)?.len())
}

fn sum_of(file: &Path, pace: &Pace) -> Result<u32> {
    let mut file = File::open(file).with_context(|| file.display().to_string())?;
    let mut buffer = vec![0; 1024 * 1024];
    let mut sum = crc32fast::Hasher::new();
    loop {
        pace.go_on()?;
        match file.read(&mut buffer)? {
            0 => return Ok(sum.finalize()),
            read => {
                sum.update(&buffer[..read]);
                pace.add(read as u64);
            }
        }
    }
}

/// Windows does not tell `A.txt` from `a.txt`.
pub(crate) fn key(name: &str) -> String {
    name.to_lowercase()
}

/// Receipts are read from a file: nothing in one may lead out of the folder of its game.
pub(crate) fn inside(folder: &Path, name: &str) -> Option<PathBuf> {
    let plain = |part: Component| matches!(part, Component::Normal(_));
    let path = Path::new(name);
    (!name.is_empty() && path.components().all(plain)).then(|| folder.join(path))
}

impl Entry {
    /// Whether a file is still as it came. Reads it only when its time differs.
    fn fits(&self, file: &Found, pace: &Pace) -> Result<bool> {
        Ok(file.size == self.size
            && (file.time == self.time || sum_of(&file.path, pace)? == self.sum))
    }
}

/// How a game differs from what was installed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Checked {
    pub files: usize,
    pub damaged: usize,
}

impl Receipt {
    pub fn of(folder: &Path, pace: &Pace) -> Result<Self> {
        let mut files = Vec::new();
        for file in walk(folder)? {
            files.push(Entry {
                sum: sum_of(&file.path, pace)?,
                path: file.name,
                size: file.size,
                time: file.time,
            });
        }
        files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(Self {
            folder: folder.to_owned(),
            files,
        })
    }

    pub fn load(path: &Path) -> Option<Self> {
        read(path)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        write(path, self)
    }

    /// For a game that was uninstalled while some of its files stayed: the folder is known, but
    /// nothing in it belongs to the game any more.
    pub fn left_behind(folder: &Path) -> Self {
        Self {
            folder: folder.to_owned(),
            files: Vec::new(),
        }
    }

    pub fn is_left_behind(&self) -> bool {
        self.files.is_empty()
    }

    /// Reads every file that came with the game.
    pub fn check(&self, folder: &Path, pace: &Pace) -> Result<Checked> {
        let size = self.files.iter().map(|file| file.size).sum();
        pace.size.store(size, Ordering::Relaxed);
        let mut checked = Checked::default();
        for entry in &self.files {
            checked.files += 1;
            let right = inside(folder, &entry.path).is_some_and(|path| {
                let size = path.metadata().map(|about| about.len());
                size.is_ok_and(|size| size == entry.size)
                    && sum_of(&path, pace).is_ok_and(|sum| sum == entry.sum)
            });
            pace.go_on()?;
            if !right {
                checked.damaged += 1;
            }
        }
        Ok(checked)
    }

    /// Deletes what came with the game.
    pub fn delete(&self, folder: &Path) -> Result<()> {
        for entry in &self.files {
            if let Some(path) = inside(folder, &entry.path)
                && path.is_file()
            {
                fs::remove_file(&path).with_context(|| path.display().to_string())?;
            }
        }
        delete_empty(folder)
    }
}

/// Deletes the folders in it that hold nothing, and then the folder itself if that is empty.
pub fn delete_empty(folder: &Path) -> Result<()> {
    if !folder.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            delete_empty(&entry.path())?;
        }
    }
    // Fails while something is in it, as it should.
    let _ = fs::remove_dir(folder);
    Ok(())
}

/// Brings into a freshly unpacked version what the old folder has beyond the old version: saves
/// and settings of the person. The old folder stays as it is.
///
/// An update keeps files that the person changed as long as their makers did not change them
/// too. A repair is asked for because files are wrong, so there everything that comes with the
/// game wins.
pub fn carry_over(
    old: &Path,
    came: Option<&Receipt>,
    fresh: &Path,
    comes: &Receipt,
    why: Why,
    pace: &Pace,
) -> Result<()> {
    let by_name = |receipt: &Receipt| -> HashMap<String, Entry> {
        (receipt.files.iter())
            .map(|entry| (key(&entry.path), entry.clone()))
            .collect()
    };
    let came = came.map(by_name).unwrap_or_default();
    let comes = by_name(comes);
    for file in walk(old)? {
        pace.go_on()?;
        let name = key(&file.name);
        let keep = match (came.get(&name), comes.get(&name)) {
            (None, None) => true,
            (None, Some(_)) => false,
            (Some(was), None) => !was.fits(&file, pace)?,
            (Some(was), Some(is)) => {
                why == Why::Update && was.sum == is.sum && !was.fits(&file, pace)?
            }
        };
        if keep {
            let place = inside(fresh, &file.name).context(t!("care.unreadable_name"))?;
            if let Some(around) = place.parent() {
                fs::create_dir_all(around)?;
            }
            fs::copy(&file.path, &place).with_context(|| file.path.display().to_string())?;
        }
    }
    Ok(())
}

pub(crate) fn read<T: DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// Written beside its place first: half a file would be worse than an old one.
pub(crate) fn write(path: &Path, what: &impl Serialize) -> Result<()> {
    if let Some(around) = path.parent() {
        fs::create_dir_all(around)?;
    }
    let new = path.with_extension("new");
    let mut file = File::create(&new)?;
    file.write_all(&serde_json::to_vec(what)?)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&new, path)?;
    Ok(())
}

/// Virus scanners like to hold on to new files for a moment.
pub(crate) fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut tries = 0;
    loop {
        match fs::rename(from, to) {
            Err(error)
                if tries < 20
                    && from.exists()
                    && error.kind() != std::io::ErrorKind::CrossesDevices =>
            {
                tries += 1;
                std::thread::sleep(Duration::from_millis(if cfg!(test) { 5 } else { 250 }));
            }
            result => return result,
        }
    }
}

/// Deletes a folder, or only the link if it is one.
pub(crate) fn delete(folder: &Path) -> Result<()> {
    let deleted = match folder.symlink_metadata() {
        Err(_) => return Ok(()),
        Ok(_) if game_setup::link_target(folder).is_some() => fs::remove_dir(folder),
        Ok(_) => fs::remove_dir_all(folder),
    };
    deleted.with_context(|| folder.display().to_string())
}

/// What is being done with a folder, written down before it begins. So BOHCA can finish it or
/// take it back when the computer went off in the middle.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    /// Where the files of the game are.
    from: PathBuf,
    /// What they are called until the new ones are in their place.
    aside: PathBuf,
    /// Where they go; nothing for another version in the same place.
    to: Option<PathBuf>,
    /// The place that others know the game by. A link leads from there to its files.
    link: Option<PathBuf>,
    /// Half a copy.
    copy: Option<PathBuf>,
    /// Tests have only one drive.
    #[serde(skip)]
    never_rename: bool,
}

/// A name beside a folder that is still free.
fn aside(folder: &Path) -> Result<PathBuf> {
    let name = folder.file_name().context(t!("care.no_game_folder"))?;
    (1..100)
        .map(|n| folder.with_file_name(format!("{}.bohca-old{n}", name.to_string_lossy())))
        .find(|path| path.symlink_metadata().is_err())
        .context(t!("care.no_game_folder"))
}

impl Change {
    /// Puts a new version in the place of the old one. Returns with the old one deleted.
    pub fn replace(journal: &Path, place: &Path, fresh: &Path) -> Result<()> {
        Self::recover(journal, &[])?;
        let change = Self {
            from: place.to_owned(),
            aside: aside(place)?,
            to: None,
            link: None,
            copy: None,
            never_rename: false,
        };
        write(journal, &change)?;
        let done = rename(place, &change.aside)
            .context(t!("care.files_in_use"))
            .and_then(|()| rename(fresh, place).context(t!("itch.unpack")));
        change.end(journal, &[], done)
    }

    /// Prepares a move of the game that is known at `place` into another folder of games. With
    /// `linked`, a link stays at `place` for the store's installer and uninstaller, which know
    /// no other.
    pub fn moving(place: &Path, library: &Path, linked: bool) -> Result<Self> {
        ensure!(place.is_dir(), t!("care.no_game_folder"));
        let from = game_setup::link_target(place).unwrap_or_else(|| place.to_owned());
        let to = library.join(place.file_name().context(t!("care.no_game_folder"))?);
        ensure!(key_of(&from) != key_of(&to), t!("care.already_there"));
        // Into itself, or into what lies in it.
        ensure!(
            !key_of(&to).starts_with(&format!("{}\\", key_of(&from))),
            t!("downloads.choose_another_folder")
        );
        let home = game_setup::link_target(place).is_some() && key_of(place) == key_of(&to);
        ensure!(
            home || !crate::itch_downloads::is_taken(&to),
            t!("itch.folder_is_taken", folder = to.display())
        );
        Ok(Self {
            aside: aside(&from)?,
            from,
            to: Some(to),
            link: linked.then(|| place.to_owned()),
            copy: Some(library.join(bohca_core::downloads::FOLDER).join("moving")),
            never_rename: false,
        })
    }

    pub fn to(&self) -> Option<&Path> {
        self.to.as_deref()
    }

    /// Moves the files. Afterwards the old ones lie aside until `finish`, unless they are on the
    /// same drive, where nothing has to be copied.
    pub fn carry_out(
        &self,
        journal: &Path,
        pace: &Pace,
        mut step: impl FnMut() -> Result<()>,
    ) -> Result<()> {
        let to = self.to.as_ref().context(t!("care.no_game_folder"))?;
        write(journal, self)?;
        step()?;
        if let Some(around) = to.parent() {
            fs::create_dir_all(around)?;
        }
        // An empty folder may lie there, or the link of an earlier move that leads here.
        let home = self
            .link
            .as_deref()
            .is_some_and(|l| key_of(l) == key_of(to));
        let make_room = || {
            if to.symlink_metadata().is_ok() {
                fs::remove_dir(to).context(t!("care.could_not_move"))?;
            }
            Ok::<_, anyhow::Error>(())
        };
        make_room()?;
        step()?;
        let same_drive = !self.never_rename && fs::rename(&self.from, to).is_ok();
        step()?;
        if !same_drive {
            if home {
                // The game stays where it is for as long as the copy takes.
                game_setup::make_link(to, &self.from)?;
            }
            let copy = self.copy.as_ref().context(t!("care.no_game_folder"))?;
            delete(copy)?;
            copy_checked(&self.from, copy, pace)?;
            step()?;
            rename(&self.from, &self.aside).context(t!("care.files_in_use"))?;
            step()?;
            if home {
                make_room()?;
                step()?;
            }
            rename(copy, to).context(t!("care.could_not_move"))?;
            step()?;
        }
        if let Some(link) = self.link.as_ref().filter(|_| !home) {
            if link.symlink_metadata().is_ok() {
                fs::remove_dir(link).context(t!("care.could_not_move"))?;
                step()?;
            }
            game_setup::make_link(link, to)?;
        }
        Ok(())
    }

    /// Ends the change: deletes what is not needed any more, or puts everything back when it did
    /// not get that far. `known` are the folders where BOHCA remembers games.
    fn settle(&self, known: &[&Path]) -> Result<bool> {
        let leads = |link: &Path, to: &Path| {
            game_setup::link_target(link).is_some_and(|there| key_of(&there) == key_of(to))
        };
        let real = |folder: &Path| folder.is_dir() && game_setup::link_target(folder).is_none();
        let settled = match (&self.to, &self.link) {
            (None, _) => real(&self.from),
            (Some(to), Some(link)) => real(to) && (key_of(link) == key_of(to) || leads(link, to)),
            (Some(to), None) => real(to) && known.iter().any(|k| key_of(k) == key_of(to)),
        };
        if settled {
            delete(&self.aside)?;
        } else {
            if self.aside.is_dir() {
                // Whatever is at the new place is a copy.
                if let Some(to) = &self.to {
                    delete(to)?;
                }
                if self.from.symlink_metadata().is_err() {
                    rename(&self.aside, &self.from)?;
                }
            } else if let Some(to) = &self.to
                && self.from.symlink_metadata().is_err()
                && real(to)
            {
                rename(to, &self.from)?;
            }
            if let Some(link) = &self.link
                && key_of(link) != key_of(&self.from)
                && !leads(link, &self.from)
                && self.from.is_dir()
            {
                delete(link)?;
                game_setup::make_link(link, &self.from)?;
            }
        }
        if let Some(copy) = &self.copy {
            delete(copy)?;
            if let Some(around) = copy.parent() {
                // Fails while downloads are in it.
                let _ = fs::remove_dir(around);
            }
        }
        Ok(settled)
    }

    /// `result` is how the change went. Its own error counts more than one from cleaning up.
    pub fn end(&self, journal: &Path, known: &[&Path], result: Result<()>) -> Result<()> {
        let settled = self.settle(known);
        if settled.is_ok() {
            let _ = fs::remove_file(journal);
        }
        result?;
        ensure!(settled?, t!("care.could_not_move"));
        Ok(())
    }

    /// After a start: looks whether something was left in the middle.
    pub fn recover(journal: &Path, known: &[&Path]) -> Result<()> {
        if !journal.exists() {
            return Ok(());
        }
        if let Some(change) = read::<Self>(journal) {
            // Drives may not be there yet. Then the next start does it.
            change.settle(known)?;
        }
        fs::remove_file(journal)?;
        Ok(())
    }
}

/// What an uninstaller reads. Everything else is only a name to it.
fn is_read_by_uninstaller(name: &str) -> bool {
    let name = key(name);
    !name.contains('/') && (name.starts_with("unins") || name.starts_with("goggame-"))
}

/// Uninstalls a game that was moved. Its uninstaller knows only the old place, and new ones
/// refuse to follow the link there. So `run` finds a folder in the old place that has the same
/// names in it, but nothing in the files. What it deletes there is then deleted from the game.
/// The link is gone afterwards; if `run` fails, everything is as before.
pub fn uninstall_moved(place: &Path, run: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    put_link_back(place)?;
    let files = game_setup::link_target(place).context(t!("care.no_game_folder"))?;
    let link = link_aside(place).context(t!("care.no_game_folder"))?;
    let all = walk(&files)?;
    rename(place, &link).context(t!("care.files_in_use"))?;
    let stand_in = || -> Result<()> {
        copy_folders(&files, place)?;
        for file in &all {
            let name = inside(place, &file.name).context(t!("care.unreadable_name"))?;
            if is_read_by_uninstaller(&file.name) {
                fs::copy(&file.path, name)?;
            } else {
                File::create(name)?;
            }
        }
        run(place)
    };
    if let Err(error) = stand_in() {
        put_link_back(place)?;
        return Err(error);
    }
    for file in &all {
        let kept = inside(place, &file.name).is_some_and(|name| name.exists());
        if !kept && file.path.exists() {
            fs::remove_file(&file.path).with_context(|| file.path.display().to_string())?;
        }
    }
    delete(place)?;
    delete(&link)
}

/// Where the files of a game are, even if others know it by a link.
pub fn real_folder(place: &Path) -> PathBuf {
    (link_aside(place).and_then(|link| game_setup::link_target(&link)))
        .or_else(|| game_setup::link_target(place))
        .unwrap_or_else(|| place.to_owned())
}

/// Takes back an uninstallation that was interrupted.
pub fn put_link_back(place: &Path) -> Result<()> {
    let Some(link) = link_aside(place).filter(|link| game_setup::link_target(link).is_some())
    else {
        return Ok(());
    };
    if place.is_dir() && game_setup::link_target(place).is_none() {
        // Only what BOHCA put there may go.
        let own = |file: &Found| file.size == 0 || is_read_by_uninstaller(&file.name);
        ensure!(walk(place)?.iter().all(own), t!("care.files_in_use"));
    }
    delete(place)?;
    rename(&link, place).context(t!("care.files_in_use"))
}

/// To compare folders as Windows does.
fn key_of(path: &Path) -> String {
    let text = path.to_string_lossy().replace('/', "\\");
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    text.trim_end_matches('\\').to_lowercase()
}

pub fn is_same_place(one: &Path, other: &Path) -> bool {
    key_of(one) == key_of(other)
}

/// Copies a folder and reads every copy again.
fn copy_checked(from: &Path, to: &Path, pace: &Pace) -> Result<()> {
    let files = walk(from)?;
    let size: u64 = files.iter().map(|file| file.size).sum();
    // Each byte is written and read.
    pace.size.store(size * 2, Ordering::Relaxed);
    pace.done.store(0, Ordering::Relaxed);
    let free = game_setup::free_space(to)?;
    if free < size + SPARE {
        bail!(t!(
            "downloads.not_enough_space",
            needed = bohca_platform_windows::save_backup::format_size(size + SPARE),
            free = bohca_platform_windows::save_backup::format_size(free)
        ));
    }
    copy_folders(from, to)?;
    let mut buffer = vec![0; 1024 * 1024];
    for file in files {
        let place = inside(to, &file.name).context(t!("care.unreadable_name"))?;
        let mut old = File::open(&file.path).with_context(|| file.path.display().to_string())?;
        let mut new = File::create(&place).with_context(|| place.display().to_string())?;
        let mut sum = crc32fast::Hasher::new();
        loop {
            pace.go_on()?;
            let read = old.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            sum.update(&buffer[..read]);
            new.write_all(&buffer[..read])
                .with_context(|| place.display().to_string())?;
            pace.add(read as u64);
        }
        if let Ok(time) = old.metadata().and_then(|about| about.modified()) {
            new.set_times(FileTimes::new().set_modified(time))?;
        }
        new.sync_all()?;
        drop(new);
        ensure!(
            sum_of(&place, pace)? == sum.finalize(),
            t!("care.copy_differs", file = file.name)
        );
    }
    Ok(())
}

/// Some games miss even their empty folders.
fn copy_folders(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            copy_folders(&entry.path(), &to.join(entry.file_name()))?;
        }
    }
    Ok(())
}

/// Kept free for Windows and everything else.
const SPARE: u64 = 512 * 1024 * 1024;

#[cfg(test)]
mod tests {
    use super::*;

    fn put(folder: &Path, files: &[(&str, &str)]) -> Result<()> {
        for (name, text) in files {
            let path = folder.join(name);
            if let Some(around) = path.parent() {
                fs::create_dir_all(around)?;
            }
            fs::write(path, text)?;
        }
        Ok(())
    }

    fn texts(folder: &Path) -> Result<Vec<(String, String)>> {
        let mut all = Vec::new();
        for file in walk(folder)? {
            all.push((file.name, fs::read_to_string(file.path)?));
        }
        all.sort();
        Ok(all)
    }

    fn is(folder: &Path, files: &[(&str, &str)]) -> Result<bool> {
        let there = texts(folder)?;
        Ok(there.len() == files.len()
            && (there.iter().zip(files)).all(|((a, b), (c, d))| a == c && b == d))
    }

    #[test]
    fn uninstalling_leaves_what_the_game_did_not_bring() -> Result<()> {
        let place = tempfile::tempdir()?;
        let folder = place.path().join("Game");
        put(&folder, &[("game.exe", "MZ"), ("data/a.pak", "aaa")])?;
        let receipt = Receipt::of(&folder, &Pace::default())?;
        put(&folder, &[("data/saves/1.sav", "mine")])?;
        receipt.delete(&folder)?;
        assert_eq!(count(&folder)?, 1);
        assert!(is(&folder, &[("data/saves/1.sav", "mine")])?);
        fs::remove_file(folder.join("data/saves/1.sav"))?;
        receipt.delete(&folder)?;
        assert!(!folder.exists() && place.path().exists());
        Ok(())
    }

    #[test]
    fn a_receipt_cannot_lead_out_of_its_folder() -> Result<()> {
        let place = tempfile::tempdir()?;
        let folder = place.path().join("Game");
        put(
            place.path(),
            &[("Game/game.exe", "MZ"), ("other.txt", "keep")],
        )?;
        let mut receipt = Receipt::of(&folder, &Pace::default())?;
        for path in [
            "../other.txt",
            "..\\other.txt",
            "C:\\Windows\\x",
            "/x",
            "",
            ".",
        ] {
            assert!(inside(&folder, path).is_none(), "{path}");
        }
        receipt.files[0].path = "../other.txt".into();
        receipt.delete(&folder)?;
        assert!(place.path().join("other.txt").exists());
        Ok(())
    }

    #[test]
    fn damage_is_found() -> Result<()> {
        let place = tempfile::tempdir()?;
        put(place.path(), &[("a", "one"), ("b/c", "two"), ("d", "six")])?;
        let receipt = Receipt::of(place.path(), &Pace::default())?;
        let good = receipt.check(place.path(), &Pace::default())?;
        assert_eq!((good.files, good.damaged), (3, 0));
        put(place.path(), &[("b/c", "TWO"), ("new.sav", "x")])?;
        fs::remove_file(place.path().join("d"))?;
        assert_eq!(receipt.check(place.path(), &Pace::default())?.damaged, 2);
        let stopped = Pace::default();
        stopped.cancel.store(true, Ordering::Relaxed);
        assert!(receipt.check(place.path(), &stopped).is_err());
        Ok(())
    }

    /// Of every kind of file one: made by the game, changed by the person, dropped, new.
    fn versions(place: &Path) -> Result<(PathBuf, Receipt, PathBuf, Receipt)> {
        let (old, new) = (place.join("Game"), place.join("new"));
        let first = [
            ("game.exe", "v1"),
            ("same.ini", "usual"),
            ("both.ini", "v1"),
            ("gone.dll", "v1"),
        ];
        put(&old, &first)?;
        let came = Receipt::of(&old, &Pace::default())?;
        // Another size, so that the time does not matter.
        put(&old, &[("same.ini", "changed"), ("both.ini", "changed")])?;
        put(&old, &[("saves/1.sav", "mine")])?;
        put(
            &new,
            &[
                ("game.exe", "v2"),
                ("Same.ini", "usual"),
                ("both.ini", "v2"),
                ("new.dll", "v2"),
            ],
        )?;
        let comes = Receipt::of(&new, &Pace::default())?;
        Ok((old, came, new, comes))
    }

    #[test]
    fn an_update_keeps_saves_and_settings() -> Result<()> {
        let place = tempfile::tempdir()?;
        let (old, came, new, comes) = versions(place.path())?;
        carry_over(
            &old,
            Some(&came),
            &new,
            &comes,
            Why::Update,
            &Pace::default(),
        )?;
        let journal = place.path().join("journal.json");
        Change::replace(&journal, &old, &new)?;
        assert!(is(
            &old,
            &[
                ("Same.ini", "changed"),
                ("both.ini", "v2"),
                ("game.exe", "v2"),
                ("new.dll", "v2"),
                ("saves/1.sav", "mine")
            ]
        )?);
        assert!(!journal.exists() && !new.exists());
        assert_eq!(fs::read_dir(place.path())?.count(), 1);
        Ok(())
    }

    #[test]
    fn a_repair_brings_back_what_the_game_came_with() -> Result<()> {
        let place = tempfile::tempdir()?;
        let (old, came, new, comes) = versions(place.path())?;
        carry_over(
            &old,
            Some(&came),
            &new,
            &comes,
            Why::Repair,
            &Pace::default(),
        )?;
        assert_eq!(fs::read_to_string(new.join("same.ini"))?, "usual");
        assert_eq!(fs::read_to_string(new.join("saves/1.sav"))?, "mine");
        assert!(!new.join("gone.dll").exists());
        Ok(())
    }

    #[test]
    fn an_interrupted_update_leaves_one_whole_version() -> Result<()> {
        for renamed in [false, true] {
            let place = tempfile::tempdir()?;
            let (old, new) = (place.path().join("Game"), place.path().join("new"));
            put(&old, &[("game.exe", "v1")])?;
            put(&new, &[("game.exe", "v2")])?;
            let change = Change {
                from: old.clone(),
                aside: aside(&old)?,
                to: None,
                link: None,
                copy: None,
                never_rename: false,
            };
            let journal = place.path().join("journal.json");
            write(&journal, &change)?;
            fs::rename(&old, &change.aside)?;
            if renamed {
                fs::rename(&new, &old)?;
            }
            Change::recover(&journal, &[])?;
            let version = if renamed { "v2" } else { "v1" };
            assert!(is(&old, &[("game.exe", version)])?);
            assert!(!change.aside.exists() && !journal.exists());
        }
        Ok(())
    }

    const GAME: [(&str, &str); 2] = [("data/a.pak", "aaa"), ("game.exe", "MZ")];

    /// Where the game is now, by the place it is known by.
    fn whole(change: &Change, place: &Path, linked: bool, moved: bool) -> Result<bool> {
        let to = change.to().context("to")?;
        let known = if moved && !linked { to } else { place };
        let left = [&change.aside, change.copy.as_ref().context("copy")?];
        Ok(is(known, &GAME)? && left.iter().all(|path| !path.exists()))
    }

    #[cfg(windows)]
    #[test]
    fn a_move_that_is_interrupted_anywhere_loses_nothing() -> Result<()> {
        // First away, then home again.
        for linked in [false, true] {
            for steps in 0..24 {
                // The second half goes over a copy.
                let (steps, never_rename) = (steps % 12, steps >= 12);
                let disk = tempfile::tempdir()?;
                let journal = disk.path().join("journal.json");
                let place = disk.path().join("one").join("Game");
                put(&place, &GAME)?;
                let mut known = place.clone();
                for library in ["two", "one"] {
                    let library = disk.path().join(library);
                    let mut change = Change::moving(&known, &library, linked)?;
                    change.never_rename = never_rename;
                    let mut left = steps;
                    let result = change.carry_out(&journal, &Pace::default(), || {
                        ensure!(left > 0, "power cut");
                        left -= 1;
                        Ok(())
                    });
                    let moved = result.is_ok();
                    let to = change.to().context("to")?.to_owned();
                    let now = if moved && !linked { to } else { known.clone() };
                    Change::recover(&journal, &[&now])?;
                    assert!(
                        whole(&change, &known, linked, moved)?,
                        "linked {linked}, {steps} steps, to {}",
                        library.display()
                    );
                    if !moved {
                        break;
                    }
                    known = now;
                }
            }
        }
        Ok(())
    }

    #[test]
    fn a_copy_has_the_times_and_empty_folders_of_the_original() -> Result<()> {
        let place = tempfile::tempdir()?;
        let (from, to) = (place.path().join("a"), place.path().join("b"));
        put(&from, &GAME)?;
        fs::create_dir(from.join("empty"))?;
        let old = UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        File::options()
            .write(true)
            .open(from.join("game.exe"))?
            .set_times(FileTimes::new().set_modified(old))?;
        let pace = Pace::default();
        copy_checked(&from, &to, &pace)?;
        assert!(is(&to, &GAME)? && to.join("empty").is_dir());
        assert_eq!(to.join("game.exe").metadata()?.modified()?, old);
        assert_eq!(
            pace.done.load(Ordering::Relaxed),
            pace.size.load(Ordering::Relaxed)
        );
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn a_moved_game_is_uninstalled_at_its_old_place() -> Result<()> {
        let disk = tempfile::tempdir()?;
        let (files, place) = (disk.path().join("new/Game"), disk.path().join("old/Game"));
        let game = [
            ("a/level.bin", "level"),
            ("game.exe", "MZ"),
            ("save.sav", "mine"),
            ("unins000.dat", "list"),
        ];
        fs::create_dir_all(disk.path().join("old"))?;
        put(&files, &game)?;
        game_setup::make_link(&place, &files)?;

        // It fails, and nothing has happened.
        let failed = uninstall_moved(&place, |place| {
            fs::remove_file(place.join("game.exe"))?;
            bail!("cancelled")
        });
        assert!(failed.is_err());
        assert!(is(&files, &game)? && is_same_place(&real_folder(&place), &files));

        // The computer goes off while it runs.
        let link = link_aside(&place).context("a name")?;
        fs::rename(&place, &link)?;
        put(&place, &[("game.exe", ""), ("unins000.dat", "list")])?;
        assert!(is_same_place(&real_folder(&place), &files));
        put_link_back(&place)?;
        assert!(is(&place, &game)? && !link.exists());

        // Something else in its place is left alone.
        fs::rename(&place, &link)?;
        put(&place, &[("letter.txt", "dear")])?;
        assert!(put_link_back(&place).is_err() && place.join("letter.txt").exists());
        fs::remove_dir_all(&place)?;

        uninstall_moved(&place, |place| {
            assert_eq!(fs::read_to_string(place.join("unins000.dat"))?, "list");
            assert_eq!(fs::metadata(place.join("a/level.bin"))?.len(), 0);
            for name in ["a/level.bin", "game.exe", "unins000.dat"] {
                fs::remove_file(place.join(name))?;
            }
            Ok(())
        })?;
        delete_empty(&files)?;
        assert!(is(&files, &[("save.sav", "mine")])?);
        assert!(place.symlink_metadata().is_err() && link.symlink_metadata().is_err());
        Ok(())
    }

    #[test]
    fn a_game_does_not_move_into_itself_or_onto_another() -> Result<()> {
        let disk = tempfile::tempdir()?;
        let place = disk.path().join("Game");
        put(&place, &GAME)?;
        put(disk.path(), &[("taken/Game/other.txt", "x")])?;
        for library in ["", "Game", "Game/data", "taken"] {
            assert!(
                Change::moving(&place, &disk.path().join(library), false).is_err(),
                "{library}"
            );
        }
        assert!(Change::moving(&place, &disk.path().join("free"), false).is_ok());
        Ok(())
    }
}
