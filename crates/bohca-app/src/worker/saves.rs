//! Finding, copying and restoring saves, off the worker's own thread.
use super::{Duration, HashSet, Instant, JoinSet, Path, PathBuf, Result, Task, ensure};
use bohca_core::t;
use bohca_core::{Game, Source};
use bohca_metadata::{Providers, save_locations};
use bohca_platform_windows::{self as platform, FoundBy, FoundSaves, SaveSnapshot};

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
}

pub enum Work {
    Look,
    Back { folder: Option<PathBuf> },
    Restore(Box<SaveSnapshot>),
    Delete(Box<SaveSnapshot>),
}

pub struct Outcome {
    pub notice: Option<String>,
    pub view: SavesView,
}

pub struct Saves {
    index: PathBuf,
    backups: PathBuf,
    /// Games whose saves are being copied right now.
    busy: HashSet<String>,
    asked: Option<Instant>,
}

impl Saves {
    pub(super) fn new(root: &Path, backups: &Path) -> Self {
        Self {
            index: root.join("save-locations.jsonl"),
            backups: backups.to_path_buf(),
            busy: HashSet::new(),
            asked: None,
        }
    }

    pub(super) fn start(
        &mut self,
        game: Box<Game>,
        work: Work,
        tasks: &mut JoinSet<Task>,
    ) -> Result<()> {
        let exclusive = !matches!(work, Work::Look);
        if exclusive {
            ensure!(
                self.busy.insert(game.id.clone()),
                t!("worker.bohca_is_still_working_on_this")
            );
        }
        let (index, backups) = (self.index.clone(), self.backups.clone());
        tasks.spawn_blocking(move || {
            let result = run(&game, work, &index, &backups);
            Task::Saves {
                game: game.id,
                exclusive,
                result,
            }
        });
        Ok(())
    }

    pub(super) fn finished(&mut self, game: &str) {
        self.busy.remove(game);
    }

    /// Fetches the list of save locations when it is missing or old.
    pub(super) fn refresh_list(&mut self, providers: &Providers, tasks: &mut JoinSet<Task>) {
        if self.asked.is_some_and(|t| t.elapsed() < RETRY_AFTER)
            || !save_locations::is_outdated(&self.index, REFRESH_AFTER)
        {
            return;
        }
        self.asked = Some(Instant::now());
        let (providers, index) = (providers.clone(), self.index.clone());
        tasks.spawn(
            async move { Task::SaveLocations(providers.update_save_locations(&index).await) },
        );
    }
}

fn run(game: &Game, work: Work, index: &Path, backups: &Path) -> Result<Outcome> {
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
                None => look(game, index, backups)?.found,
            };
            ensure!(
                !found.places.is_empty(),
                t!("worker.no_saves_were_found_for_this")
            );
            let made =
                platform::create_backup(&game.id, &game.title, &found.places, chosen, backups)?;
            Some(t!(
                "worker.saves_backed_up_files",
                files = made.file_count,
                size = made.formatted_size()
            ))
        }
        Work::Restore(snapshot) => Some(match platform::restore_backup(&snapshot, backups)? {
            Some(_) => t!("worker.saves_restored_what_they_replaced_is").into(),
            None => t!("worker.saves_restored").into(),
        }),
        Work::Delete(snapshot) => {
            platform::delete_backup(&snapshot, backups)?;
            Some(t!("worker.save_backup_deleted").into())
        }
    };
    Ok(Outcome {
        notice,
        view: look(game, index, backups)?,
    })
}

fn look(game: &Game, index: &Path, backups: &Path) -> Result<SavesView> {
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
        found = platform::chosen_saves(folder);
        found.registry = registry;
    }
    Ok(SavesView {
        found,
        backups,
        has_list: index.is_file(),
    })
}
