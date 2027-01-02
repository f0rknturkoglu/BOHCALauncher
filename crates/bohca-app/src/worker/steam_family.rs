//! The sign-in for the games that a Steam Family shares, and when its list is read again.
use super::{Arc, AtomicBool, Database, Duration, Event, Instant, JoinSet, PathBuf, Result, Task};
use bohca_connectors::steam_family::{self, Family};
use bohca_core::AccountFailure;

/// Each time an invisible browser starts.
const READ_EVERY: Duration = Duration::from_secs(24 * 3600);
const AFTER_FAILURE: Duration = Duration::from_secs(2 * 3600);
/// Not while BOHCA is still busy starting.
const AFTER_START: Duration = Duration::from_secs(40);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    SignIn,
    Read,
    SignOut,
}

/// What the window shows about it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Account {
    pub signed_in: bool,
    pub busy: bool,
    pub expired: bool,
    /// Signed in, but not in a family.
    pub alone: bool,
    pub games: usize,
    pub error: Option<String>,
}

pub(super) struct SteamFamily {
    /// The browser profile of this sign-in.
    profile: PathBuf,
    account: Account,
    next: Option<Instant>,
}

pub(super) enum Visited {
    Read(Family),
    SignedOut,
}

impl SteamFamily {
    pub(super) fn new(auth: PathBuf, db: &Database) -> Result<Self> {
        let profile = auth.join("steam-family");
        let signed_in = mark(&profile).exists();
        Ok(Self {
            account: Account {
                signed_in,
                games: db.shared_by_steam_family()?,
                ..Account::default()
            },
            next: signed_in.then(|| Instant::now() + AFTER_START),
            profile,
        })
    }

    pub(super) fn event(&self) -> Event {
        Event::SteamFamily(self.account.clone())
    }

    pub(super) fn is_due(&self) -> bool {
        !self.account.busy && self.next.is_some_and(|next| next <= Instant::now())
    }

    pub(super) fn visit(&mut self, action: Action, tasks: &mut JoinSet<Task>) {
        if self.account.busy {
            return;
        }
        self.account.busy = true;
        self.account.error = None;
        let profile = self.profile.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        tasks.spawn(async move {
            Task::SteamFamily(if action == Action::SignOut {
                let out = move || steam_family::sign_out(profile, cancel);
                (tokio::task::spawn_blocking(out).await)
                    .map_err(anyhow::Error::from)
                    .flatten()
                    .map(|()| Visited::SignedOut)
            } else {
                (steam_family::read(profile, action == Action::SignIn, cancel).await)
                    .map(Visited::Read)
            })
        });
    }

    /// Returns how many games are new, and whether the library is another one now.
    pub(super) fn visited(
        &mut self,
        db: &mut Database,
        result: Result<Visited>,
    ) -> Result<(usize, bool)> {
        self.account.busy = false;
        let games = match result {
            Ok(Visited::Read(family)) => {
                std::fs::create_dir_all(&self.profile)?;
                std::fs::write(mark(&self.profile), "")?;
                self.next = Some(Instant::now() + READ_EVERY);
                self.account.signed_in = true;
                self.account.expired = false;
                self.account.alone = !family.is_there;
                family.games
            }
            Ok(Visited::SignedOut) => {
                let _ = std::fs::remove_file(mark(&self.profile));
                self.next = None;
                self.account = Account::default();
                Vec::new()
            }
            Err(error) => {
                match error.downcast_ref::<AccountFailure>() {
                    // The person closed the window.
                    Some(AccountFailure::Cancelled) => {}
                    Some(AccountFailure::Expired) => {
                        self.account.expired = self.account.signed_in;
                        self.next = None;
                    }
                    _ => {
                        self.account.error = Some(format!("{error:#}"));
                        self.next = self.next.map(|_| Instant::now() + AFTER_FAILURE);
                    }
                }
                tracing::warn!(error = %format!("{error:#}"), "Steam did not tell about the family");
                return Ok((0, false));
            }
        };
        let before = self.account.games;
        let added = db.apply_steam_family(games)?;
        self.account.games = db.shared_by_steam_family()?;
        Ok((added, added > 0 || before != self.account.games))
    }
}

fn mark(profile: &std::path::Path) -> PathBuf {
    profile.join("bohca-signed-in")
}

#[cfg(test)]
mod tests {
    use super::*;
    use bohca_core::{DiscoveredGame, LaunchTarget, family::SHARED};

    #[test]
    fn a_failure_keeps_the_games_and_signing_out_takes_them_away() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let mut db = Database::open(&folder.path().join("library.sqlite3"))?;
        let mut family = SteamFamily::new(folder.path().into(), &db)?;
        assert!(!family.account.signed_in && !family.is_due());
        let games = vec![DiscoveredGame {
            identities: [(SHARED.into(), "yes".into())].into(),
            source_id: "10".into(),
            title: "Shared".into(),
            install_path: None,
            executable: None,
            launch: Some(LaunchTarget::Steam { app_id: 10 }),
            owned: false,
            subscription: false,
            imported_playtime_seconds: None,
        }];
        let read = Visited::Read(Family {
            is_there: true,
            games,
        });
        assert_eq!(family.visited(&mut db, Ok(read))?, (1, true));
        assert!(
            SteamFamily::new(folder.path().into(), &db)?
                .account
                .signed_in
        );
        let failed = family.visited(&mut db, Err(AccountFailure::Expired.into()))?;
        assert_eq!(failed, (0, false));
        assert!(family.account.expired && family.account.games == 1);
        assert_eq!(db.library()?.len(), 1);
        family.visited(&mut db, Ok(Visited::SignedOut))?;
        assert_eq!(family.account, Account::default());
        assert!(db.library()?.is_empty());
        assert!(
            !SteamFamily::new(folder.path().into(), &db)?
                .account
                .signed_in
        );
        Ok(())
    }
}
