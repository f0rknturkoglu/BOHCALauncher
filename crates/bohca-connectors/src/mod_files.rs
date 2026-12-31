//! The mods of a game. They live in a folder of BOHCA, apart from the game, so that the game
//! itself stays as its store installed it. Only what loads them goes beside the game's program:
//! switched off if it can be, otherwise only while the game runs with mods. A start without mods
//! is still the plain game.
use crate::{
    game_files::{Pace, delete, inside, key, read, rename, write},
    zipped,
};
use anyhow::{Context, Result, bail, ensure};
use bohca_core::{
    mods::{Get, LoaderKind, Mod, Profile, Rule},
    t,
};
use bohca_platform_windows::game_setup::free_space;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::Ordering,
};

pub mod shared;

const STATE: &str = "mods.json";
/// Unpacked, but not in its place yet.
const FRESH: &str = "new";
/// Where mods wait that are switched off.
const OFF: &str = "off";
const LARGEST: u64 = 8 * 1024 * 1024 * 1024;
const MOST_FILES: usize = 100_000;
/// Kept free for Windows and everything else.
const MARGIN: u64 = 512 * 1024 * 1024;
const CONFIG: &str = "doorstop_config.ini";
const SETTINGS: &str = "BepInEx/config";
/// What a package says about itself. In a loader these are not part of it.
const ABOUT: [&str; 4] = ["manifest.json", "icon.png", "readme.md", "changelog.md"];

/// Files that BOHCA put beside a game.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Placed {
    folder: PathBuf,
    /// With the checksums of all that was put there under this name.
    files: BTreeMap<String, Vec<String>>,
    /// They load with every start of the game, not only with the command of BOHCA.
    #[serde(default)]
    always_loads: bool,
}

/// What there is for one game.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub profiles: Vec<Profile>,
    /// The profile that is used.
    pub active: String,
    /// Whether the game starts with it.
    pub on: bool,
    placed: Vec<Placed>,
    /// Mods are being switched on or off right now.
    moving: bool,
}

impl State {
    pub fn profile(&self) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == self.active)
    }

    /// Whether something of BOHCA lies beside the game.
    pub fn is_in_game(&self) -> bool {
        !self.placed.is_empty()
    }

    /// Whether the game would start with mods now.
    pub fn is_modded(&self) -> bool {
        self.on
            && (self.profile()).is_some_and(|p| p.mods.iter().any(|m| m.on && m.whole && !m.loader))
    }

    fn get(&mut self, profile: &str) -> Result<&mut Profile> {
        let found = self.profiles.iter_mut().find(|p| p.id == profile);
        found.context(t!("mods.no_profile"))
    }
}

/// How the packages of a game are laid out.
pub struct Layout<'a> {
    pub rules: &'a [Rule],
    pub loaders: &'a BTreeMap<String, String>,
}

/// The folder of BOHCA for the mods of one game.
#[derive(Clone, Debug)]
pub struct Home {
    folder: PathBuf,
}

impl Home {
    /// `mods` is the folder for all games.
    pub fn of(mods: &Path, game: &str) -> Self {
        Self {
            folder: mods.join(game),
        }
    }

    pub fn downloads(&self) -> PathBuf {
        self.folder.join("downloads")
    }

    pub fn place(&self, profile: &str) -> PathBuf {
        self.folder.join(profile)
    }

    /// Finishes what was interrupted.
    pub fn load(&self) -> Result<State> {
        let file = self.folder.join(STATE);
        if !file.exists() {
            return Ok(State::default());
        }
        let mut state: State = read(&file).context(t!("mods.state_unreadable"))?;
        if state.moving {
            self.arrange(&mut state)?;
        }
        Ok(state)
    }

    /// Only looks, while something else is being done with it.
    pub fn look(&self) -> State {
        read(&self.folder.join(STATE)).unwrap_or_default()
    }

    fn save(&self, state: &State) -> Result<()> {
        write(&self.folder.join(STATE), state)
    }

    /// Makes a profile and uses it from now on.
    pub fn add_profile(&self, state: &mut State, name: &str) -> Result<String> {
        let free = |id: &String| {
            !self.place(id).exists() && state.profiles.iter().all(|profile| profile.id != *id)
        };
        // Short, because some games cannot read files with long paths.
        let id = (1..10_000).map(|n| format!("p{n}")).find(free);
        let id = id.context(t!("mods.no_profile"))?;
        fs::create_dir_all(self.place(&id))?;
        state.profiles.push(Profile {
            id: id.clone(),
            name: name.trim().to_owned(),
            mods: Vec::new(),
        });
        state.active.clone_from(&id);
        self.save(state)?;
        Ok(id)
    }

    pub fn rename_profile(&self, state: &mut State, id: &str, name: &str) -> Result<()> {
        state.get(id)?.name = name.trim().to_owned();
        self.save(state)
    }

    pub fn delete_profile(&self, state: &mut State, id: &str) -> Result<()> {
        state.get(id)?;
        delete(&self.place(id))?;
        state.profiles.retain(|profile| profile.id != id);
        if state.active == id {
            state.active = (state.profiles.first()).map_or_else(String::new, |p| p.id.clone());
        }
        self.save(state)
    }

    pub fn use_profile(&self, state: &mut State, id: &str) -> Result<()> {
        state.get(id)?;
        id.clone_into(&mut state.active);
        self.save(state)
    }

    pub fn turn(&self, state: &mut State, on: bool) -> Result<()> {
        state.on = on;
        self.save(state)
    }

    /// Installs a local `.zip` mod archive into `profile`. Reads optional `manifest.json`
    /// metadata inside the archive and stores the mod as `Local-<sanitized_name>`.
    pub fn put_local_zip(
        &self,
        state: &mut State,
        profile: &str,
        archive: &Path,
        layout: &Layout,
        pace: &Pace,
    ) -> Result<String> {
        let fallback_name = archive
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Mod");
        let (raw_name, version, about) = read_local_manifest(archive, fallback_name);
        let name = format!("Local-{}", sanitize_local_name(&raw_name));
        let get = Get {
            name: name.clone(),
            version,
            size: 0,
            about,
            needs: Vec::new(),
            chosen: true,
        };
        self.put(state, profile, &get, archive, layout, pace)?;
        Ok(name)
    }

    /// Unpacks a mod and puts it in the place of an older version of it.
    pub fn put(
        &self,
        state: &mut State,
        profile: &str,
        get: &Get,
        archive: &Path,
        layout: &Layout,
        pace: &Pace,
    ) -> Result<()> {
        let fresh = self.folder.join(FRESH);
        delete(&fresh)?;
        let files = self.unpack(&fresh, get, archive, layout, pace);
        let done = files.and_then(|files| self.place_fresh(state, profile, get, files, layout));
        delete(&fresh)?;
        done
    }

    fn unpack(
        &self,
        fresh: &Path,
        get: &Get,
        archive: &Path,
        layout: &Layout,
        pace: &Pace,
    ) -> Result<Vec<String>> {
        let damaged = || t!("mods.archive_damaged", name = get.name);
        let mut file = File::open(archive)?;
        let entries = zipped::entries(&mut file).with_context(damaged)?;
        let mut taken = HashSet::new();
        let mut wanted = Vec::new();
        let mut size = 0u64;
        for entry in entries {
            let name = entry.name.replace('\\', "/");
            if name.ends_with('/') {
                continue;
            }
            // Nothing in an archive may lead out of the folder, nor into a stream of a file.
            ensure!(
                !name.contains(':') && inside(fresh, &name).is_some(),
                damaged()
            );
            if let Some(place) = layout.place(&get.name, &name)
                && taken.insert(key(&place))
            {
                size = size.saturating_add(entry.size);
                wanted.push((entry, place));
            }
        }
        ensure!(
            size <= LARGEST && wanted.len() <= MOST_FILES && !wanted.is_empty(),
            damaged()
        );
        ensure!(
            free_space(&self.folder)? >= size + MARGIN,
            t!("mods.no_room")
        );
        pace.done.store(0, Ordering::Relaxed);
        pace.size.store(size, Ordering::Relaxed);
        for (entry, place) in &wanted {
            let target = inside(fresh, place).with_context(damaged)?;
            if let Some(around) = target.parent() {
                fs::create_dir_all(around)?;
            }
            let mut contents = zipped::open(&mut file, entry).with_context(damaged)?;
            let mut out = File::create(&target)?;
            let mut sum = crc32fast::Hasher::new();
            let mut buffer = vec![0; 256 * 1024];
            let mut left = entry.size;
            loop {
                pace.go_on()?;
                let count = contents.read(&mut buffer).with_context(damaged)?;
                if count == 0 {
                    break;
                }
                left = left.checked_sub(count as u64).with_context(damaged)?;
                out.write_all(&buffer[..count])?;
                sum.update(&buffer[..count]);
                pace.add(count as u64);
            }
            ensure!(left == 0 && sum.finalize() == entry.sum, damaged());
        }
        Ok(wanted.into_iter().map(|(_, place)| place).collect())
    }

    fn place_fresh(
        &self,
        state: &mut State,
        profile: &str,
        get: &Get,
        files: Vec<String>,
        layout: &Layout,
    ) -> Result<()> {
        let place = self.place(profile);
        let fresh = self.folder.join(FRESH);
        let (stay, files): (Vec<_>, Vec<_>) =
            files.into_iter().partition(|file| layout.stays(file));
        let mods = &mut state.get(profile)?.mods;
        let at = mods.iter().position(|m| m.name == get.name);
        let old = at.map(|at| mods[at].clone());
        let mut new = Mod {
            name: get.name.clone(),
            version: get.version.clone(),
            about: get.about.clone(),
            needs: get.needs.clone(),
            on: old.as_ref().is_none_or(|old| old.on),
            chosen: get.chosen,
            loader: layout.loaders.contains_key(&get.name),
            whole: false,
            files: files.clone(),
        };
        let old_files = old.map(|old| old.files).unwrap_or_default();
        // Known before they move, so that nothing is left over after an interruption.
        let known: HashSet<String> = files.iter().map(|file| key(file)).collect();
        let gone = |file: &&String| !known.contains(&key(file));
        new.files.extend(old_files.iter().filter(gone).cloned());
        let at = at.unwrap_or(mods.len());
        mods.truncate(mods.len().max(at));
        if at == mods.len() {
            mods.push(new);
        } else {
            mods[at] = new;
        }
        self.save(state)?;
        self.delete_files(profile, &get.name, &old_files)?;
        for (file, may_stay) in
            (files.iter().map(|f| (f, false))).chain(stay.iter().map(|f| (f, true)))
        {
            let (Some(from), Some(to)) = (inside(&fresh, file), inside(&place, file)) else {
                bail!(t!("mods.archive_damaged", name = get.name));
            };
            // Settings that are there already are the person's.
            if may_stay && to.exists() {
                continue;
            }
            if let Some(around) = to.parent() {
                fs::create_dir_all(around)?;
            }
            rename(&from, &to).with_context(|| to.display().to_string())?;
        }
        let placed = &mut state.get(profile)?.mods[at];
        placed.files = files;
        placed.whole = true;
        let is_off = !placed.on;
        state.moving = is_off;
        self.save(state)?;
        if is_off {
            self.arrange(state)?;
        }
        Ok(())
    }

    fn delete_files(&self, profile: &str, name: &str, files: &[String]) -> Result<()> {
        let place = self.place(profile);
        let off = place.join(OFF).join(name);
        for root in [&place, &off] {
            for file in files {
                let Some(path) = inside(root, file) else {
                    continue;
                };
                match fs::remove_file(&path) {
                    Err(error) if path.exists() => {
                        return Err(error).with_context(|| path.display().to_string());
                    }
                    _ => {}
                }
                without_empty(&place, &path);
            }
        }
        Ok(())
    }

    /// Takes mods out. Their settings stay, as does what they wrote themselves.
    pub fn remove(&self, state: &mut State, profile: &str, names: &[String]) -> Result<()> {
        for m in &mut state.get(profile)?.mods {
            m.whole &= !names.contains(&m.name);
        }
        self.save(state)?;
        for name in names {
            let found = state.get(profile)?.get(name).map(|m| m.files.clone());
            self.delete_files(profile, name, &found.unwrap_or_default())?;
            state.get(profile)?.mods.retain(|m| m.name != *name);
            self.save(state)?;
        }
        Ok(())
    }

    pub fn switch(
        &self,
        state: &mut State,
        profile: &str,
        names: &[String],
        on: bool,
    ) -> Result<()> {
        for m in &mut state.get(profile)?.mods {
            if names.contains(&m.name) {
                m.on = on;
            }
        }
        state.moving = true;
        self.save(state)?;
        self.arrange(state)
    }

    /// Moves the files of all mods to where they belong, on or off.
    fn arrange(&self, state: &mut State) -> Result<()> {
        for profile in &state.profiles {
            let place = self.place(&profile.id);
            for m in &profile.mods {
                let off = place.join(OFF).join(&m.name);
                let (from, to) = if m.on { (&off, &place) } else { (&place, &off) };
                if m.on && !off.exists() {
                    continue;
                }
                for file in &m.files {
                    let (Some(from), Some(to)) = (inside(from, file), inside(to, file)) else {
                        continue;
                    };
                    if !from.is_file() {
                        continue;
                    }
                    if let Some(around) = to.parent() {
                        fs::create_dir_all(around)?;
                    }
                    rename(&from, &to).with_context(|| to.display().to_string())?;
                    without_empty(&place, &from);
                }
            }
        }
        state.moving = false;
        self.save(state)
    }

    /// Puts what loads the mods beside the program of the game. Returns what has to be added to
    /// its command, without which it does nothing.
    pub fn ready(
        &self,
        state: &mut State,
        loader_kind: LoaderKind,
        installed: &Path,
    ) -> Result<Vec<String>> {
        let profile = state.profile().context(t!("mods.no_profile"))?;
        let loader = (profile.mods.iter())
            .find(|m| m.loader && m.on && m.whole)
            .context(t!("mods.no_loader"))?;
        let place = self.place(&profile.id);
        let mut wanted = Vec::new();
        for file in loader.files.iter().filter(|file| !file.contains('/')) {
            if key(file).ends_with(".dll") {
                wanted.push((file.clone(), fs::read(place.join(file))?));
            }
        }
        ensure!(!wanted.is_empty(), t!("mods.no_loader"));
        let folder = program_folder_for(installed, loader_kind).context(t!("mods.no_program"))?;
        let always_loads = !loader_kind.waits_for_command();
        let place_str = place.to_str().context(t!("mods.no_loader"))?;
        match loader_kind {
            LoaderKind::BepInEx => {
                const STARTS: [&str; 4] = [
                    "BepInEx.Unity.Mono.Preloader.dll",
                    "BepInEx.Unity.IL2CPP.dll",
                    "BepInEx.Preloader.dll",
                    "BepInEx.IL2CPP.dll",
                ];
                let core = place.join("BepInEx").join("core");
                let start = (STARTS.iter().map(|name| core.join(name)))
                    .find(|path| path.is_file())
                    .context(t!("mods.no_loader"))?;
                let version =
                    fs::read_to_string(place.join(".doorstop_version")).unwrap_or_default();
                let version = version
                    .trim()
                    .split('.')
                    .next()
                    .and_then(|n| n.parse().ok());
                let is_new = version.is_some_and(|version: u32| version >= 4);
                let config = fs::read(place.join(CONFIG)).unwrap_or_default();
                wanted.push((CONFIG.to_owned(), switched_off(&config, &place)));
                self.place_beside(state, folder, wanted, always_loads)?;
                let (on, target) = if is_new {
                    ("--doorstop-enabled", "--doorstop-target-assembly")
                } else {
                    ("--doorstop-enable", "--doorstop-target")
                };
                let start = start.to_str().context(t!("mods.no_loader"))?;
                Ok([on, "true", target, start].map(str::to_owned).into())
            }
            LoaderKind::MelonLoader => {
                self.place_beside(state, folder, wanted, always_loads)?;
                Ok(vec![
                    "--melonloader.basedir".to_owned(),
                    place_str.to_owned(),
                ])
            }
            LoaderKind::Shimloader => {
                self.place_beside(state, folder, wanted, always_loads)?;
                let root = place.join("shimloader");
                Ok(vec![
                    "--mod-dir".to_owned(),
                    root.join("mod").to_string_lossy().into_owned(),
                    "--pak-dir".to_owned(),
                    root.join("pak").to_string_lossy().into_owned(),
                    "--cfg-dir".to_owned(),
                    root.join("cfg").to_string_lossy().into_owned(),
                ])
            }
            LoaderKind::ReturnOfModding => {
                self.place_beside(state, folder, wanted, always_loads)?;
                Ok(vec![
                    "--rom_modding_root_folder".to_owned(),
                    place.join("ReturnOfModding").to_string_lossy().into_owned(),
                ])
            }
            LoaderKind::GdWeave => {
                self.place_beside(state, folder, wanted, always_loads)?;
                Ok(vec![format!(
                    "--gdweave-folder-override={}",
                    place.join("GDWeave").to_string_lossy()
                )])
            }
            LoaderKind::Lovely => {
                self.place_beside(state, folder, wanted, always_loads)?;
                Ok(vec![
                    "--mod-dir".to_owned(),
                    place.join("Mods").to_string_lossy().into_owned(),
                ])
            }
        }
    }

    fn place_beside(
        &self,
        state: &mut State,
        folder: PathBuf,
        wanted: Vec<(String, Vec<u8>)>,
        always_loads: bool,
    ) -> Result<()> {
        let at = state.placed.iter().position(|p| p.folder == folder);
        let mut record = at.map_or_else(Placed::default, |at| state.placed.remove(at));
        record.folder.clone_from(&folder);
        record.always_loads = always_loads;
        let mut missing = Vec::new();
        for (name, bytes) in wanted {
            let target = folder.join(&name);
            let sum = sum_of(&bytes);
            let own = record.files.entry(name.clone()).or_default();
            let there = target.exists().then(|| fs::read(&target)).transpose()?;
            let there = there.map(|there| sum_of(&there));
            match there {
                Some(there) if there == sum => {}
                // Someone else's. Settings of another manager do no harm: the command wins.
                Some(there) if !own.contains(&there) => {
                    ensure!(name == CONFIG, t!("mods.foreign_file", name = name));
                }
                _ => {
                    if !own.contains(&sum) {
                        own.push(sum);
                    }
                    missing.push((target, bytes));
                }
            }
        }
        record.files.retain(|_, sums| !sums.is_empty());
        if !record.files.is_empty() {
            state.placed.push(record);
            self.save(state)?;
        }
        for (target, bytes) in missing {
            fs::write(&target, bytes).with_context(|| target.display().to_string())?;
        }
        Ok(())
    }

    /// Takes everything out of the folders of the game again. Returns how many files are no
    /// longer as BOHCA put them; those stay.
    pub fn take_back(&self, state: &mut State) -> Result<usize> {
        self.take_out(state, |_| true)
    }

    /// Takes out only what would load without being asked for, so that a start from the store is
    /// the plain game. What waits for the command of BOHCA stays. Returns the same as `take_back`.
    pub fn take_back_active(&self, state: &mut State) -> Result<usize> {
        if !state.placed.iter().any(|placed| placed.always_loads) {
            return Ok(0);
        }
        self.take_out(state, |placed| placed.always_loads)
    }

    fn take_out(&self, state: &mut State, goes: impl Fn(&Placed) -> bool) -> Result<usize> {
        let mut changed = 0;
        for placed in state.placed.iter().filter(|placed| goes(placed)) {
            for (name, sums) in &placed.files {
                let Some(path) = inside(&placed.folder, name).filter(|path| path.is_file()) else {
                    continue;
                };
                if sums.contains(&sum_of(&fs::read(&path)?)) {
                    fs::remove_file(&path).with_context(|| path.display().to_string())?;
                } else {
                    changed += 1;
                }
            }
        }
        state.placed.retain(|placed| !goes(placed));
        self.save(state)?;
        Ok(changed)
    }
}

impl Layout<'_> {
    /// Where a file of a package goes in the profile.
    fn place(&self, own: &str, name: &str) -> Option<String> {
        let parts: Vec<&str> = (name.split('/'))
            .filter(|part| !part.is_empty() && *part != ".")
            .collect();
        let (file, folders) = parts.split_last()?;
        if let Some(root) = self.loaders.get(own) {
            return if root.is_empty() {
                let about = folders.is_empty() && ABOUT.contains(&key(file).as_str());
                (!about).then(|| parts.join("/"))
            } else {
                let (first, rest) = parts.split_first()?;
                (first.eq_ignore_ascii_case(root) && !rest.is_empty()).then(|| rest.join("/"))
            };
        }
        let into = |rule: &Rule, rest: &[&str]| {
            let rest = rest.join("/");
            if rule.apart {
                format!("{}/{own}/{rest}", rule.folder)
            } else {
                format!("{}/{rest}", rule.folder)
            }
        };
        for (at, folder) in folders.iter().enumerate() {
            let named = |rule: &&Rule| {
                let last = rule.folder.rsplit('/').next().unwrap_or_default();
                last.eq_ignore_ascii_case(folder)
            };
            if let Some(rule) = self.rules.iter().find(named) {
                return Some(into(rule, &parts[at + 1..]));
            }
        }
        // Folders that say nothing about where they belong are left out.
        let longest = |rule: &&Rule| {
            let fits = |ending: &&String| key(file).ends_with(&key(ending));
            rule.endings.iter().filter(fits).map(String::len).max()
        };
        let by_ending = self.rules.iter().filter(|rule| longest(rule).is_some());
        let rule = by_ending
            .max_by_key(longest)
            .or_else(|| self.rules.iter().find(|rule| rule.rest))?;
        Some(into(rule, &[file]))
    }

    fn stays(&self, file: &str) -> bool {
        let file = key(file);
        (self.rules.iter()).any(|r| r.stays && file.starts_with(&format!("{}/", key(&r.folder))))
    }
}

/// Deletes the folders around a deleted file that hold nothing now, up to this one.
fn without_empty(root: &Path, file: &Path) {
    for folder in file.ancestors().skip(1) {
        if folder == root || !folder.starts_with(root) || fs::remove_dir(folder).is_err() {
            return;
        }
    }
}

fn sum_of(bytes: &[u8]) -> String {
    (Sha256::digest(bytes).iter())
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn sanitize_local_name(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_underscore = true;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_underscore = false;
        } else if !prev_underscore {
            out.push('_');
            prev_underscore = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    if out.is_empty() {
        "Mod".to_owned()
    } else if out.len() > 100 {
        out[..100].trim_end_matches('_').to_owned()
    } else {
        out
    }
}

fn read_local_manifest(archive: &Path, fallback_name: &str) -> (String, String, String) {
    #[derive(Deserialize)]
    struct Manifest {
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        version_number: Option<String>,
        #[serde(default)]
        description: Option<String>,
    }
    const MAX_MANIFEST: u64 = 64 * 1024;
    let parsed = (|| -> Option<Manifest> {
        let mut file = File::open(archive).ok()?;
        let entries = zipped::entries(&mut file)?;
        let manifest = entries.into_iter().find(|entry| {
            let norm = entry.name.replace('\\', "/");
            let depth = norm.trim_matches('/').split('/').count();
            depth <= 2
                && entry.size <= MAX_MANIFEST
                && norm
                    .rsplit('/')
                    .next()
                    .is_some_and(|n| n.eq_ignore_ascii_case("manifest.json"))
        })?;
        let mut reader = zipped::open(&mut file, &manifest)?.take(MAX_MANIFEST);
        let mut buf = Vec::new();
        reader.read_to_end(&mut buf).ok()?;
        let text = String::from_utf8_lossy(&buf);
        let text = text.trim_start_matches('\u{feff}');
        serde_json::from_str::<Manifest>(text).ok()
    })();
    match parsed {
        Some(m) => {
            let name = m
                .name
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| fallback_name.to_owned());
            let version = m
                .version_number
                .map(|s| s.trim().to_owned())
                .filter(|s| bohca_core::mods::is_version(s))
                .unwrap_or_else(|| "1.0.0".to_owned());
            let about = m
                .description
                .map(|s| s.trim().chars().take(260).collect())
                .unwrap_or_default();
            (name, version, about)
        }
        None => (fallback_name.to_owned(), "1.0.0".to_owned(), String::new()),
    }
}

fn program_folder_for(installed: &Path, loader_kind: LoaderKind) -> Option<PathBuf> {
    if let Some(found) = program_folder(installed) {
        return Some(found);
    }
    if loader_kind == LoaderKind::BepInEx {
        return None;
    }
    let has_exe = |folder: &Path| {
        (fs::read_dir(folder).into_iter().flatten().flatten()).any(|entry| {
            let path = entry.path();
            path.is_file()
                && (path.extension()).is_some_and(|e| e.eq_ignore_ascii_case("exe"))
                && !path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .is_some_and(|stem| {
                        let lower = stem.to_ascii_lowercase();
                        lower.starts_with("unins") || lower.starts_with("setup")
                    })
        })
    };
    let mut folders = vec![installed.to_path_buf()];
    for _ in 0..3 {
        if let Some(found) = folders.iter().find(|folder| has_exe(folder)) {
            return Some(found.clone());
        }
        folders = (folders.iter())
            .flat_map(|folder| fs::read_dir(folder).into_iter().flatten().flatten())
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .map(|entry| entry.path())
            .take(500)
            .collect();
    }
    None
}

/// The folder with the program of a Unity game: `Name.exe` lies beside `Name_Data`.
fn program_folder(installed: &Path) -> Option<PathBuf> {
    let is_it = |folder: &Path| {
        (fs::read_dir(folder).into_iter().flatten().flatten()).any(|entry| {
            let path = entry.path();
            let is_program = (path.extension()).is_some_and(|e| e.eq_ignore_ascii_case("exe"));
            is_program
                && (path.file_stem()).is_some_and(|name| {
                    let mut data = name.to_owned();
                    data.push("_Data");
                    folder.join(data).is_dir()
                })
        })
    };
    let mut folders = vec![installed.to_path_buf()];
    for _ in 0..3 {
        if let Some(found) = folders.iter().find(|folder| is_it(folder)) {
            return Some(found.clone());
        }
        folders = (folders.iter())
            .flat_map(|folder| fs::read_dir(folder).into_iter().flatten().flatten())
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .map(|entry| entry.path())
            .take(500)
            .collect();
    }
    None
}

/// The settings of the loader, so that it does nothing unless the command says so. Paths in it
/// lead to the profile, because the loader stands beside the game.
fn switched_off(config: &[u8], profile: &Path) -> Vec<u8> {
    const PATHS: [&str; 6] = [
        "dll_search_path_override",
        "dllsearchpathoverride",
        "coreclr_path",
        "corlib_dir",
        "coreclrpath",
        "corlibdir",
    ];
    let text = String::from_utf8_lossy(config);
    let text = text.trim_start_matches('\u{feff}');
    let mut lines = Vec::new();
    let mut is_told = false;
    for line in text.lines() {
        let Some((name, value)) = line.split_once('=') else {
            lines.push(line.to_owned());
            continue;
        };
        let (name, value) = (name.trim(), value.trim());
        if name.eq_ignore_ascii_case("enabled") {
            is_told = true;
            lines.push(format!("{name}=false"));
        } else if PATHS.contains(&key(name).as_str()) && !value.is_empty() {
            let there = (value.split(';'))
                .map(|part| match inside(profile, part.trim()) {
                    Some(path) if path.exists() => path.display().to_string(),
                    _ => part.to_owned(),
                })
                .collect::<Vec<_>>();
            lines.push(format!("{name}={}", there.join(";")));
        } else {
            lines.push(line.to_owned());
        }
    }
    if !is_told {
        // The first is read by newer loaders, the second by older ones.
        lines = [
            "[General]",
            "enabled=false",
            "[UnityDoorstop]",
            "enabled=false",
        ]
        .map(str::to_owned)
        .into();
    }
    let text = lines.join("\r\n") + "\r\n";
    if text.is_ascii() {
        return text.into_bytes();
    }
    // Windows only reads other letters right when the file is written this way.
    let wide = std::iter::once(0xfeff).chain(text.encode_utf16());
    wide.flat_map(u16::to_le_bytes).collect()
}

#[cfg(test)]
mod tests;
