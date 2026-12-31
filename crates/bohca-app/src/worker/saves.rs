//! Finding, copying and restoring saves, off the worker's own thread.
use super::pc_sync::Elsewhere;
use super::{Duration, HashSet, Instant, JoinSet, Path, PathBuf, Result, Task, ensure};
use anyhow::Context;
use bohca_connectors::pc_folder::{self, PcFolder};
use bohca_core::t;
use bohca_core::{Game, Source, pc_sync::SharedSaves};
use bohca_metadata::{Providers, save_locations};
use bohca_platform_windows::{
    self as platform, FoundBy, FoundSaves, SaveSnapshot, save_travel::contents,
};

/// The list of save locations grows daily, but a game's own entry hardly ever changes.
const REFRESH_AFTER: Duration = Duration::from_secs(7 * 24 * 3600);
const RETRY_AFTER: Duration = Duration::from_secs(3600);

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
    Restore(Box<SaveSnapshot>),
    Delete(Box<SaveSnapshot>),
    /// Takes the saves of another PC. Those that are here are backed up first.
    Bring(Box<Elsewhere>),
}

pub struct Outcome {
    pub notice: Option<String>,
    pub view: SavesView,
}

pub struct Saves {
    places: Places,
    /// Games whose saves are being copied right now.
    busy: HashSet<String>,
    asked: Option<Instant>,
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
        tasks.spawn_blocking(move || {
            let result = run(&game, work, &places, &others);
            Task::Saves {
                game: game.id,
                exclusive,
                result,
            }
        });
        Ok(())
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
                false,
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
        Work::AutoBack { keep } => {
            let view = look(game, places, others)?;
            if view.found.places.is_empty() && view.found.registry_keys.is_empty() {
                return Ok(Outcome { notice: None, view });
            }
            if let Some(latest) = view.backups.first()
                && platform::save_backup::matches_latest_backup(
                    &view.found.places,
                    &view.found.registry_keys,
                    latest,
                )
            {
                return Ok(Outcome { notice: None, view });
            }
            platform::save_backup::create_backup_with(
                &game.id,
                &game.title,
                &view.found.places,
                &view.found.registry_keys,
                false,
                true,
                backups,
            )?;
            let _ = platform::save_backup::prune_automatic_backups(&game.id, backups, keep.max(1));
            let view = look(game, places, others)?;
            return Ok(Outcome {
                notice: Some(t!("worker.auto_saves_backed_up", title = &game.title)),
                view,
            });
        }
        Work::Restore(snapshot) => Some(match platform::restore_backup(&snapshot, backups)? {
            Some(_) => t!("worker.saves_restored_what_they_replaced_is").into(),
            None => t!("worker.saves_restored").into(),
        }),
        Work::Delete(snapshot) => {
            platform::delete_backup(&snapshot, backups)?;
            Some(t!("worker.save_backup_deleted").into())
        }
        Work::Bring(from) => {
            let folder = (others.folder.as_ref()).context(t!("pc_sync.saves_not_there_yet"))?;
            let brought = pc_folder::unpack(folder, &from.saves, &from.pc, game, backups)?;
            platform::restore_backup(&brought, backups)?;
            Some(t!("pc_sync.saves_brought", pc = from.pc))
        }
    };
    Ok(Outcome {
        notice,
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
        platform::FoundSaves::default()
    } else {
        platform::find_saves(game, known.as_ref())
    };
    // A folder the user picked before is better than a guess, but not than a known place.
    if found.by != FoundBy::KnownLocation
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
