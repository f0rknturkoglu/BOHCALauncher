//! Looks for a newer BOHCA now and then, and installs it when the user asks for it.
use super::{Duration, Instant, JoinSet, Path, PathBuf, Result, Task, platform};
use anyhow::bail;
use bohca_core::t;
use bohca_metadata::updates::{Update, Updates};

/// The start is busy enough; the first look can wait.
const FIRST_LOOK: Duration = Duration::from_secs(10);
const EVERY: Duration = Duration::from_secs(24 * 60 * 60);
const AFTER_FAILURE: Duration = Duration::from_secs(60 * 60);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    NotChecked,
    Checking,
    /// This is the newest version.
    Newest,
    Available {
        version: String,
        page: String,
        /// Only a copy made by Setup can be updated by Setup.
        by_setup: bool,
        problem: Option<String>,
    },
    Installing(String),
    Failed(String),
}

pub(super) struct Watch {
    client: Updates,
    next: Instant,
    busy: bool,
    found: Option<Update>,
    folder: PathBuf,
    /// Named again when Setup starts the new version.
    custom_library: Option<PathBuf>,
}

impl Watch {
    pub(super) fn new(root: &Path, custom_library: Option<&Path>) -> Result<Self> {
        let folder = root.join("updates");
        // Holds only the installer of the update that just ended, if there was one.
        if folder.exists()
            && let Err(error) = std::fs::remove_dir_all(&folder)
        {
            tracing::info!(%error, "An old installer could not be deleted yet");
        }
        Ok(Self {
            client: Updates::new()?,
            next: Instant::now() + FIRST_LOOK,
            busy: false,
            found: None,
            folder,
            custom_library: custom_library.map(Path::to_path_buf),
        })
    }

    pub(super) fn is_due(&self) -> bool {
        !self.busy && Instant::now() >= self.next
    }

    /// Returns what to show, or nothing when something is already going on.
    pub(super) fn check(&mut self, tasks: &mut JoinSet<Task>) -> Option<State> {
        if self.busy {
            return None;
        }
        self.busy = true;
        let client = self.client.clone();
        tasks.spawn(
            async move { Task::UpdateChecked(client.check(env!("CARGO_PKG_VERSION")).await) },
        );
        // A found update stays on screen while BOHCA looks again.
        Some(self.available(None).unwrap_or(State::Checking))
    }

    pub(super) fn checked(&mut self, result: Result<Option<Update>>) -> State {
        self.busy = false;
        self.next = Instant::now() + if result.is_ok() { EVERY } else { AFTER_FAILURE };
        match result {
            Ok(found) => {
                self.found = found;
                self.available(None).unwrap_or(State::Newest)
            }
            Err(error) => {
                tracing::warn!(error = %format!("{error:#}"), "Looking for an update failed");
                self.available(None)
                    .unwrap_or_else(|| State::Failed(format!("{error:#}")))
            }
        }
    }

    pub(super) fn install(&mut self, tasks: &mut JoinSet<Task>) -> Option<State> {
        let update = self.found.clone()?;
        if self.busy || !platform::is_installed_by_setup() {
            return None;
        }
        self.busy = true;
        let version = update.version.clone();
        let (client, folder) = (self.client.clone(), self.folder.clone());
        let library = self.custom_library.clone();
        tasks.spawn(async move {
            let stopped = async {
                let installer = client.download(&update, &folder).await?;
                let mut setup = platform::start_setup(&installer, library.as_deref())?;
                // Setup asks BOHCA to quit, which ends this loop with the program. Waiting in
                // steps keeps it from holding up the way out.
                loop {
                    if let Some(status) = setup.try_wait()? {
                        bail!(t!(
                            "worker.setup_ended_without_updating_bohca",
                            status = status
                        ));
                    }
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
            };
            let result: Result<std::convert::Infallible> = stopped.await;
            match result {
                Ok(never) => match never {},
                Err(error) => Task::UpdateStopped(error),
            }
        });
        Some(State::Installing(version))
    }

    pub(super) fn stopped(&mut self, error: &anyhow::Error) -> State {
        self.busy = false;
        let error = format!("{error:#}");
        tracing::warn!(error, "The update was not installed");
        self.available(Some(error.clone()))
            .unwrap_or(State::Failed(error))
    }

    fn available(&self, problem: Option<String>) -> Option<State> {
        self.found.as_ref().map(|update| State::Available {
            version: update.version.clone(),
            page: update.page(),
            by_setup: platform::is_installed_by_setup(),
            problem,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn update() -> Update {
        Update {
            version: "9.0.0".into(),
            size: 1,
            sha256: "00".repeat(32),
        }
    }

    #[test]
    fn a_found_update_survives_a_failed_look() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let mut watch = Watch::new(folder.path(), None)?;
        assert!(!watch.is_due(), "not while BOHCA is starting");
        assert_eq!(watch.checked(Ok(None)), State::Newest);
        assert!(matches!(
            watch.checked(Err(anyhow::anyhow!("offline"))),
            State::Failed(_)
        ));
        assert!(matches!(
            watch.checked(Ok(Some(update()))),
            State::Available { .. }
        ));
        assert!(matches!(
            watch.checked(Err(anyhow::anyhow!("offline"))),
            State::Available { .. }
        ));
        assert!(matches!(
            watch.stopped(&anyhow::anyhow!("damaged")),
            State::Available {
                problem: Some(_),
                ..
            }
        ));
        Ok(())
    }

    #[test]
    fn old_installers_are_deleted_at_the_start() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let updates = folder.path().join("updates");
        std::fs::create_dir(&updates)?;
        std::fs::write(updates.join("BOHCA-0.6.3-windows-x64-setup.exe"), "old")?;
        std::fs::write(folder.path().join("library.sqlite3"), "keep")?;
        Watch::new(folder.path(), None)?;
        assert!(!updates.exists());
        assert!(folder.path().join("library.sqlite3").exists());
        Ok(())
    }
}
