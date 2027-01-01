//! Finding, copying and restoring saves, off the worker's own thread.
use super::before_start::Concern;
use super::pc_sync::Elsewhere;
use super::{Duration, HashMap, HashSet, Instant, JoinSet, Path, PathBuf, Result, Task, ensure};
use anyhow::Context;
use bohca_connectors::{
    emulated,
    pc_folder::{self, PcFolder},
};
use bohca_core::t;
use bohca_core::{Game, LaunchProfile, LaunchTarget, Source, pc_sync::SharedSaves};
use bohca_metadata::{Providers, save_locations};
use bohca_platform_windows::{
    self as platform, FoundBy, FoundSaves, SaveSnapshot,
    emulator_saves::{self, Played},
    save_backup::Made,
    save_travel::contents,
};

/// The list of save locations grows daily, but a game's own entry hardly ever changes.
const REFRESH_AFTER: Duration = Duration::from_secs(7 * 24 * 3600);
const RETRY_AFTER: Duration = Duration::from_secs(3600);
/// Saves that changed a moment ago may be only half written.
const STILL: Duration = Duration::from_secs(10);
/// How long a game gets to finish writing them.
const SOON: Duration = Duration::from_secs(30);

/// Everything the Saves tab shows.
#[derive(Clone, Debug, Default)]
pub struct SavesView {
    pub found: FoundSaves,
    pub backups: Vec<SaveSnapshot>,
    /// Whether the list of known locations has been downloaded.
    pub has_list: bool,
    /// Other saves on other PCs, the newest first.
    pub elsewhere: Vec<Elsewhere>,
}

/// What other PCs shared.
#[derive(Clone, Default)]
pub struct FromOthers {
    pub folder: Option<PcFolder>,
    pub saves: Vec<(String, SharedSaves)>,
}

/// Where to look for saves.
#[derive(Clone)]
pub struct Places {
    index: PathBuf,
    backups: PathBuf,
}

impl Places {
    pub fn find(&self, game: &Game) -> Result<FoundSaves> {
        Ok(look(game, self, &FromOthers::default())?.found)
    }
}

pub enum Work {
    Look,
    Back {
        folder: Option<PathBuf>,
    },
    /// Automatic backup after a play session ends, pruned to `keep` copies.
    AutoBack {
        keep: usize,
    },
    /// The same while the game runs, and never in the middle of its writing.
    PlayBack {
        keep: usize,
    },
    /// Gives a backup a name or a pin.
    Mark {
        backup: Box<SaveSnapshot>,
        name: Option<String>,
        pinned: bool,
    },
    Restore(Box<SaveSnapshot>),
    Delete(Box<SaveSnapshot>),
    /// Takes the saves of another PC. Those that are here are backed up first.
    Bring {
        from: Box<Elsewhere>,
        /// The profile to play with as soon as they are here.
        play: Option<String>,
    },
}

pub struct Outcome {
    pub notice: Option<String>,
    /// The game was writing; it has to be tried again.
    pub later: bool,
    pub view: SavesView,
}

pub struct Saves {
    places: Places,
    /// Games whose saves are being copied right now.
    busy: HashSet<String>,
    asked: Option<Instant>,
    /// When the saves of the running games are copied next.
    playing: HashMap<String, Instant>,
}

impl Saves {
    pub(super) fn new(root: &Path, backups: &Path) -> Self {
        Self {
            places: Places {
                index: root.join("save-locations.jsonl"),
                backups: backups.to_path_buf(),
            },
            busy: HashSet::new(),
            asked: None,
            playing: HashMap::new(),
        }
    }

    /// The running games whose saves are to be copied now.
    pub(super) fn due(&mut self, running: &[String], minutes: u32, now: Instant) -> Vec<String> {
        if minutes == 0 {
            self.playing.clear();
            return Vec::new();
        }
        let every = Duration::from_secs(u64::from(minutes) * 60);
        self.playing.retain(|game, _| running.contains(game));
        let mut due = Vec::new();
        for game in running {
            let next = (self.playing.entry(game.clone())).or_insert(now + every);
            // Somebody who chose a shorter time does not wait for the end of the longer one.
            *next = (*next).min(now + every);
            if *next <= now && !self.busy.contains(game) {
                *next = now + every;
                due.push(game.clone());
            }
        }
        due
    }

    /// The game was writing its saves just then.
    pub(super) fn try_soon(&mut self, game: &str) {
        if let Some(next) = self.playing.get_mut(game) {
            *next = Instant::now() + SOON;
        }
    }

    pub(super) fn start(
        &mut self,
        game: Box<Game>,
        work: Work,
        others: FromOthers,
        tasks: &mut JoinSet<Task>,
    ) -> Result<()> {
        let exclusive = !matches!(work, Work::Look);
        if exclusive {
            ensure!(
                self.busy.insert(game.id.clone()),
                t!("worker.bohca_is_still_working_on_this")
            );
        }
        let places = self.places.clone();
        let play = match &work {
            Work::Bring { play, .. } => play.clone(),
            _ => None,
        };
        tasks.spawn_blocking(move || {
            let result = run(&game, work, &places, &others);
            Task::Saves {
                game: game.id,
                exclusive,
                play,
                result,
            }
        });
        Ok(())
    }

    /// Looks at other PCs before a game starts. The start goes on with the answer.
    pub(super) fn look_elsewhere(
        &self,
        game: Box<Game>,
        profile: String,
        mut concerns: Vec<Concern>,
        others: FromOthers,
        tasks: &mut JoinSet<Task>,
    ) {
        let places = self.places();
        tasks.spawn_blocking(move || {
            match look(&game, &places, &others) {
                Ok(view) => {
                    let newest = view.elsewhere.into_iter().find(|saves| saves.newer);
                    // What matters most comes first.
                    if let Some(newest) = newest {
                        concerns.insert(0, Concern::SavesElsewhere(Box::new(newest), game.clone()));
                    }
                }
                Err(error) => {
                    tracing::warn!(error = %format!("{error:#}"), "Saves were not compared");
                }
            }
            Task::MayStart {
                game: game.id,
                profile,
                concerns,
            }
        });
    }

    pub(super) fn places(&self) -> Places {
        self.places.clone()
    }

    pub(super) fn finished(&mut self, game: &str) {
        self.busy.remove(game);
    }

    /// Fetches the list of save locations when it is missing or old.
    pub(super) fn refresh_list(&mut self, providers: &Providers, tasks: &mut JoinSet<Task>) {
        if self.asked.is_some_and(|t| t.elapsed() < RETRY_AFTER)
            || !save_locations::is_outdated(&self.places.index, REFRESH_AFTER)
        {
            return;
        }
        self.asked = Some(Instant::now());
        let (providers, index) = (providers.clone(), self.places.index.clone());
        tasks.spawn(
            async move { Task::SaveLocations(providers.update_save_locations(&index).await) },
        );
    }
}

fn run(game: &Game, work: Work, places: &Places, others: &FromOthers) -> Result<Outcome> {
    let backups = places.backups.as_path();
    let during = matches!(work, Work::PlayBack { .. });
    let notice = match work {
        Work::Look => None,
        Work::Back { folder } => {
            let chosen = folder.is_some();
            let found = match folder {
                Some(folder) => {
                    ensure!(
                        folder.is_absolute() && folder.is_dir(),
                        t!(
                            "worker.this_folder_does_not_exist",
                            folder = folder.display()
                        )
                    );
                    // Written the way Windows writes it, however it was typed.
                    platform::chosen_saves(folder.components().collect())
                }
                None => places.find(game)?,
            };
            ensure!(
                !found.places.is_empty() || !found.registry_keys.is_empty(),
                t!("worker.no_saves_were_found_for_this")
            );
            let made = platform::save_backup::create_backup_with(
                &game.id,
                &game.title,
                &found.places,
                &found.registry_keys,
                chosen,
                Made::ByHand,
                backups,
            )?;
            Some(if made.registry_entries > 0 {
                t!(
                    "worker.saves_backed_up_with_registry",
                    files = made.file_count,
                    entries = made.registry_entries,
                    size = made.formatted_size()
                )
            } else {
                t!(
                    "worker.saves_backed_up_files",
                    files = made.file_count,
                    size = made.formatted_size()
                )
            })
        }
        Work::AutoBack { keep } | Work::PlayBack { keep } => {
            let view = look(game, places, others)?;
            if view.found.places.is_empty() && view.found.registry_keys.is_empty() {
                return Ok(Outcome {
                    notice: None,
                    later: false,
                    view,
                });
            }
            if let Some(latest) = view.backups.first()
                && platform::save_backup::matches_latest_backup(
                    &view.found.places,
                    &view.found.registry_keys,
                    latest,
                )
            {
                return Ok(Outcome {
                    notice: None,
                    later: false,
                    view,
                });
            }
            let writes =
                || platform::save_backup::changed_within(&view.found.places, STILL).unwrap_or(true);
            if during && writes() {
                return Ok(Outcome {
                    notice: None,
                    later: true,
                    view,
                });
            }
            let copy = platform::save_backup::create_backup_with(
                &game.id,
                &game.title,
                &view.found.places,
                &view.found.registry_keys,
                false,
                if during {
                    Made::WhilePlaying
                } else {
                    Made::AfterPlaying
                },
                backups,
            );
            // The game may have begun to write in the meantime, or may hold a file closed.
            if during && (copy.is_err() || writes()) {
                if let Ok(copy) = &copy {
                    platform::delete_backup(copy, backups)?;
                }
                return Ok(Outcome {
                    notice: None,
                    later: true,
                    view,
                });
            }
            copy?;
            let _ = platform::save_backup::prune_automatic_backups(&game.id, backups, keep.max(1));
            let view = look(game, places, others)?;
            return Ok(Outcome {
                // Nobody wants to read that every few minutes.
                notice: (!during).then(|| t!("worker.auto_saves_backed_up", title = &game.title)),
                later: false,
                view,
            });
        }
        Work::Restore(snapshot) => Some(match platform::restore_backup(&snapshot, backups)? {
            Some(_) => t!("worker.saves_restored_what_they_replaced_is").into(),
            None => t!("worker.saves_restored").into(),
        }),
        Work::Mark {
            backup,
            name,
            pinned,
        } => {
            platform::save_backup::mark_backup(&backup, name, pinned, backups)?;
            None
        }
        Work::Delete(snapshot) => {
            platform::delete_backup(&snapshot, backups)?;
            Some(t!("worker.save_backup_deleted").into())
        }
        Work::Bring { from, .. } => {
            let folder = (others.folder.as_ref()).context(t!("pc_sync.saves_not_there_yet"))?;
            let brought = pc_folder::unpack(folder, &from.saves, &from.pc, game, backups)?;
            platform::restore_backup(&brought, backups)?;
            Some(t!("pc_sync.saves_brought", pc = from.pc))
        }
    };
    Ok(Outcome {
        notice,
        later: false,
        view: look(game, places, others)?,
    })
}

fn look(game: &Game, places: &Places, others: &FromOthers) -> Result<SavesView> {
    let Places { index, backups } = places;
    let ids = |source: Source| -> Vec<u64> {
        let records = game.records.iter().filter(|r| r.source == source);
        records.filter_map(|r| r.source_id.parse().ok()).collect()
    };
    let mut titles: Vec<&str> = vec![&game.title];
    titles.extend(game.records.iter().map(|r| r.title.as_str()));
    let known = save_locations::find(index, &ids(Source::Steam), &ids(Source::Gog), &titles)
        .unwrap_or_else(|error| {
            tracing::warn!(error = %error, "The list of save locations is not readable");
            None
        });
    let backups = platform::list_backups(&game.id, backups)?;
    // Emulators keep saves in their own way. Another game of the same name on this PC may have
    // some, which are not from here.
    let mut found = if game.only_console().is_some() {
        of_emulator(game).unwrap_or_default()
    } else {
        platform::find_saves(game, known.as_ref())
    };
    // A folder the user picked before is better than a guess, but not than a known place.
    if !matches!(found.by, FoundBy::KnownLocation | FoundBy::Emulator)
        && let Some(folder) = backups
            .iter()
            .find(|b| b.chosen && b.source_dir.is_dir())
            .map(|b| b.source_dir.clone())
    {
        let registry = found.registry;
        let registry_keys = found.registry_keys;
        let registry_entries = found.registry_entries;
        found = platform::chosen_saves(folder);
        found.registry = registry;
        found.registry_keys = registry_keys;
        found.registry_entries = registry_entries;
    }
    let elsewhere = elsewhere(game, &found, &others.saves)?;
    Ok(SavesView {
        found,
        backups,
        elsewhere,
        has_list: index.is_file(),
    })
}

/// The saves that the emulator keeps with which the game is started.
fn of_emulator(game: &Game) -> Option<FoundSaves> {
    let emulated =
        |profile: &&LaunchProfile| matches!(profile.target, LaunchTarget::Emulated { .. });
    let mut ways = game.profiles.iter().filter(emulated);
    let profile = (ways.clone().find(|profile| profile.preferred)).or_else(|| ways.next())?;
    let LaunchTarget::Emulated {
        emulator,
        program,
        core,
        file,
    } = &profile.target
    else {
        return None;
    };
    let core = core_name(core.as_deref());
    let code = game
        .console()
        .and_then(|console| emulated::code(console, file));
    let played = Played {
        title: &game.title,
        file,
        core: core.as_deref(),
        code: code.as_deref(),
    };
    Some(emulator_saves::find(*emulator, program, &played))
}

/// The short name of a core of RetroArch, such as `snes9x`.
pub(super) fn core_name(core: Option<&Path>) -> Option<String> {
    let name = core?.file_stem()?.to_str()?;
    Some(name.trim_end_matches("_libretro").to_ascii_lowercase())
}

/// The saves of other PCs that are not the same as those here.
fn elsewhere(
    game: &Game,
    found: &FoundSaves,
    shared: &[(String, SharedSaves)],
) -> Result<Vec<Elsewhere>> {
    if shared.is_empty() {
        return Ok(Vec::new());
    }
    let here = contents(&found.places, game)?.unwrap_or_default();
    let mut others: Vec<_> = (shared.iter())
        .filter(|(_, saves)| saves.digest != here.digest)
        .map(|(pc, saves)| Elsewhere {
            pc: pc.clone(),
            saves: saves.clone(),
            newer: saves.changed_at > here.changed_at,
        })
        .collect();
    others.sort_by_key(|other| -other.saves.changed_at);
    Ok(others)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_games_have_their_turn_again_and_again() {
        let mut saves = Saves::new(Path::new("root"), Path::new("backups"));
        let (start, minute) = (Instant::now(), Duration::from_secs(60));
        let games = ["a".to_owned()];
        assert!(saves.due(&games, 10, start).is_empty());
        assert!(saves.due(&games, 10, start + 9 * minute).is_empty());
        assert_eq!(saves.due(&games, 10, start + 10 * minute), ["a"]);
        assert!(saves.due(&games, 10, start + 11 * minute).is_empty());
        // A shorter time counts at once.
        assert!(saves.due(&games, 2, start + 12 * minute).is_empty());
        assert_eq!(saves.due(&games, 2, start + 14 * minute), ["a"]);
        saves.busy.insert("a".into());
        assert!(saves.due(&games, 2, start + 20 * minute).is_empty());
        assert!(saves.due(&games, 0, start + 30 * minute).is_empty());
        assert!(saves.playing.is_empty());
    }

    #[test]
    fn saves_are_not_copied_while_they_are_written() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let saved = temp.path().join("Some Saves");
        std::fs::create_dir(&saved)?;
        let file = saved.join("slot.sav");
        std::fs::write(&file, "one")?;
        let places = Places {
            index: temp.path().join("none.jsonl"),
            backups: temp.path().join("backups"),
        };
        let game = Game {
            id: "game".into(),
            title: "No Such Game Anywhere 7313".into(),
            ..Game::default()
        };
        let others = FromOthers::default();
        let folder = Some(saved);
        run(&game, Work::Back { folder }, &places, &others)?;
        std::fs::write(&file, "two")?;
        let again = run(&game, Work::PlayBack { keep: 3 }, &places, &others)?;
        assert!(again.later && again.view.backups.len() == 1);
        let long_ago = std::time::SystemTime::now() - 2 * STILL;
        let open = std::fs::OpenOptions::new().append(true).open(&file)?;
        open.set_modified(long_ago)?;
        drop(open);
        let again = run(&game, Work::PlayBack { keep: 3 }, &places, &others)?;
        assert!(!again.later && again.notice.is_none());
        assert_eq!(again.view.backups.len(), 2);
        assert!(again.view.backups.iter().any(|b| b.while_playing));
        // Nothing new, nothing to copy.
        let again = run(&game, Work::PlayBack { keep: 3 }, &places, &others)?;
        assert_eq!(again.view.backups.len(), 2);
        Ok(())
    }
}
