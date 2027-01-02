//! Keeps the moment in which an achievement is unlocked. Only Steam writes it down on this PC
//! while the game runs; the other stores tell it later.
use super::{Database, HashMap, HashSet, Instant, JoinSet, PathBuf, Result, Task, find_game, now};
use super::{Settings, sessions::Sessions};
use anyhow::Context;
use bohca_connectors::achievements::SteamFiles;
use bohca_core::{Moment, Source, achievements::AchievementSet, i18n::language, t};
use bohca_platform_windows::{overlay, process_monitor::is_program_of};
use std::{path::Path, time::Duration};

const LOOK_EVERY: Duration = Duration::from_secs(3);
/// Later the picture would show something else.
const FRESH: i64 = 15;
/// The clock of the store may be a little ahead.
const AHEAD: i64 = 60;

#[derive(Clone)]
struct Watched {
    title: String,
    app: String,
    folders: Vec<PathBuf>,
}

#[derive(Clone)]
struct Seen {
    stamp: String,
    unlocked: HashSet<String>,
}

/// An achievement that was unlocked just now.
pub struct Fresh {
    pub title: String,
    pub name: String,
    pub folders: Vec<PathBuf>,
    /// Unix seconds.
    at: i64,
}

pub struct Looked {
    seen: HashMap<String, Seen>,
    fresh: Vec<Fresh>,
}

pub(super) struct Moments {
    next: Instant,
    looking: bool,
    watched: Vec<Watched>,
    /// By the number of the game at Steam.
    seen: HashMap<String, Seen>,
}

impl Moments {
    pub(super) fn new() -> Self {
        Self {
            next: Instant::now(),
            looking: false,
            watched: Vec::new(),
            seen: HashMap::new(),
        }
    }

    /// Follows what runs now and what the settings say.
    pub(super) fn follow(&mut self, settings: &Settings, sessions: &Sessions, db: &Database) {
        self.watched.clear();
        if settings.achievement_moment != Moment::Nothing {
            for (game, folders) in sessions.running() {
                let Ok(game) = find_game(db, &game) else {
                    continue;
                };
                self.watched.extend(
                    (game.records.iter())
                        .filter(|copy| copy.source == Source::Steam)
                        .map(|copy| Watched {
                            title: game.title.clone(),
                            app: copy.source_id.clone(),
                            folders: folders.clone(),
                        }),
                );
            }
        }
        let watched = &self.watched;
        self.seen
            .retain(|app, _| watched.iter().any(|w| w.app == *app));
    }

    pub(super) fn look_if_due(&mut self, settings: &Settings, tasks: &mut JoinSet<Task>) {
        if self.watched.is_empty() || self.looking || Instant::now() < self.next {
            return;
        }
        self.next = Instant::now() + LOOK_EVERY;
        self.looking = true;
        let (watched, seen) = (self.watched.clone(), self.seen.clone());
        let (mut roots, person) = (settings.steam_roots.clone(), settings.steam_id.clone());
        tasks.spawn_blocking(move || {
            if roots.is_empty() {
                roots = bohca_platform_windows::steam_roots();
            }
            let steam = (roots.iter()).find_map(|root| SteamFiles::find(root, &person));
            Task::Moments(look(steam.as_ref(), &watched, seen))
        });
    }

    /// What was unlocked just now, and is not yet too long ago for a picture or a clip.
    pub(super) fn looked(&mut self, looked: Looked, settings: &Settings) -> Vec<Fresh> {
        self.looking = false;
        let watched = &self.watched;
        self.seen = looked.seen;
        self.seen
            .retain(|app, _| watched.iter().any(|w| w.app == *app));
        let oldest = match settings.achievement_moment {
            Moment::Nothing => return Vec::new(),
            Moment::Clip if settings.game_clips => i64::from(settings.clip_seconds) - 5,
            _ => FRESH,
        };
        let now = now();
        (looked.fresh.into_iter())
            .filter(|fresh| (-AHEAD..=oldest).contains(&(now - fresh.at)))
            .collect()
    }
}

fn look(steam: Option<&SteamFiles>, watched: &[Watched], seen: HashMap<String, Seen>) -> Looked {
    let mut looked = Looked {
        seen,
        fresh: Vec::new(),
    };
    let Some(steam) = steam else { return looked };
    for game in watched {
        let before = looked.seen.get(&game.app);
        let Some(stamp) = steam.stamp(&game.app) else {
            continue;
        };
        if before.is_some_and(|before| before.stamp == stamp) {
            continue;
        }
        // Steam may be writing it at this moment. Then the next look finds it.
        let Ok(set) = steam.read(&game.app, language(), now()) else {
            continue;
        };
        if let Some(before) = before {
            looked.fresh.extend(new_ones(&before.unlocked, &set, game));
        }
        let unlocked = (set.items.into_iter())
            .filter(|item| item.unlocked)
            .map(|item| item.key)
            .collect();
        looked
            .seen
            .insert(game.app.clone(), Seen { stamp, unlocked });
    }
    looked
}

fn new_ones(before: &HashSet<String>, set: &AchievementSet, game: &Watched) -> Vec<Fresh> {
    (set.items.iter())
        .filter(|item| item.unlocked && !before.contains(&item.key))
        .filter_map(|item| {
            Some(Fresh {
                title: game.title.clone(),
                name: item.name.clone(),
                folders: game.folders.clone(),
                at: item.unlocked_at?,
            })
        })
        .collect()
}

/// Takes a picture of the game if it is in front and may be looked at.
pub fn picture(title: &str, folders: &[PathBuf], folder: &Path) -> Result<PathBuf> {
    let front = overlay::inspect_foreground();
    anyhow::ensure!(
        is_program_of(front.pid, folders),
        t!("pad_keys.not_in_front")
    );
    anyhow::ensure!(!front.exclusive_fullscreen, t!("clips.full_screen"));
    if let Some(name) = overlay::active_anticheat(folders) {
        anyhow::bail!(t!("clips.anticheat", name = name));
    }
    save_picture(title, front.window_rect, folder)
}

/// The same for whichever of the running games is in front. Gives its title.
pub fn picture_of_any(running: &[(String, Vec<PathBuf>)], folder: &Path) -> Result<String> {
    let front = overlay::inspect_foreground();
    let (title, folders) = (running.iter())
        .find(|(_, folders)| is_program_of(front.pid, folders))
        .context(t!("pad_keys.not_in_front"))?;
    picture(title, folders, folder)?;
    Ok(title.clone())
}

/// Writes what is on that part of the screen into the folder for pictures.
pub fn save_picture(title: &str, rect: (i32, i32, i32, i32), folder: &Path) -> Result<PathBuf> {
    let (width, height, rgba) = overlay::capture_region(rect)?;
    std::fs::create_dir_all(folder)?;
    let name = bohca_core::captures::screenshot_filename(title, overlay::local_datetime());
    let path = folder.join(name);
    image::save_buffer_with_format(
        &path,
        &rgba,
        width,
        height,
        image::ColorType::Rgba8,
        image::ImageFormat::Png,
    )?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bohca_core::achievements::{Achievement, Origin};

    #[test]
    fn only_what_was_unlocked_just_now_is_a_moment() {
        let item = |key: &str, unlocked_at: Option<i64>| Achievement {
            key: key.into(),
            name: format!("The {key}"),
            unlocked: unlocked_at.is_some() || key == "timeless",
            unlocked_at,
            ..Default::default()
        };
        let now = now();
        let set = AchievementSet {
            source: Source::Steam,
            source_id: "1".into(),
            origin: Origin::SteamClient,
            read_at: now,
            items: vec![
                item("known", Some(now - 2)),
                item("new", Some(now - 2)),
                item("earlier", Some(now - 25)),
                item("old", Some(now - 9000)),
                item("locked", None),
                item("timeless", None),
            ],
        };
        let game = Watched {
            title: "Game".into(),
            app: "1".into(),
            folders: Vec::new(),
        };
        let found = || Looked {
            seen: HashMap::new(),
            fresh: new_ones(&HashSet::from(["known".to_owned()]), &set, &game),
        };
        let mut settings = Settings {
            achievement_moment: Moment::Picture,
            ..Default::default()
        };
        let mut moments = Moments::new();
        let mut names = |settings: &Settings| -> Vec<String> {
            let fresh = moments.looked(found(), settings);
            fresh.into_iter().map(|fresh| fresh.name).collect()
        };
        assert_eq!(names(&settings), ["The new"]);
        // A clip reaches further back, but only where clips are recorded.
        settings.achievement_moment = Moment::Clip;
        assert_eq!(names(&settings), ["The new"]);
        settings.game_clips = true;
        assert_eq!(names(&settings), ["The new", "The earlier"]);
        settings.achievement_moment = Moment::Nothing;
        assert!(names(&settings).is_empty());
    }
}
