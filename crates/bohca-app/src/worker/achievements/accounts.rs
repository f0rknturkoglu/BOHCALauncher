//! The sign-ins that are only for achievements: Xbox, EA and Ubisoft Connect.
use super::{AFTER_FAILURE, Found, is_due, store};
use crate::worker::{Database, Duration, Instant, JoinSet, Path, Result, Task, now};
use bohca_connectors::native_accounts::achievements as stores;
use bohca_core::{AccountFailure, Settings, Source, achievements::Origin, i18n::language};
use std::{
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool},
};

/// Without a game that BOHCA saw ending. Each time an invisible browser may start.
const VISIT_EVERY: Duration = Duration::from_secs(12 * 3600);
/// Stores need a moment to learn what a game told them.
const AFTER_GAME: Duration = Duration::from_secs(45);
/// Not while BOHCA is still busy starting.
const AFTER_START: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    SignIn,
    /// Everything, because the person asked for it.
    ReadAll,
    /// Only where something may be new.
    ReadNew,
    SignOut,
}

/// What the page of connections shows about one store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub source: Source,
    pub label: Option<String>,
    pub busy: bool,
    /// The store wants the person to sign in again.
    pub expired: bool,
    pub error: Option<String>,
}

struct State {
    account: Account,
    id: String,
    next: Option<Instant>,
}

pub struct Accounts {
    folder: PathBuf,
    states: Vec<State>,
}

pub enum Visited {
    Answered(stores::Answer),
    SignedOut,
}

/// What an answer changed.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Changed {
    pub lists: bool,
    /// Lists that were known before are gone, also those from other launchers.
    pub person: bool,
}

impl Accounts {
    /// `folder` is where the browser profiles of all sign-ins are.
    pub fn new(folder: PathBuf) -> Self {
        let states = (stores::SOURCES.into_iter())
            .map(|source| {
                let known = stores::account(source, &profile(&folder, source));
                let (known, error) = match known {
                    Ok(known) => (known, None),
                    Err(error) => (None, Some(format!("{error:#}"))),
                };
                State {
                    next: known.is_some().then(|| Instant::now() + AFTER_START),
                    id: known.as_ref().map(|k| k.id.clone()).unwrap_or_default(),
                    account: Account {
                        source,
                        label: known.map(|known| known.label),
                        busy: false,
                        expired: false,
                        error,
                    },
                }
            })
            .collect();
        Self { folder, states }
    }

    pub fn list(&self) -> Vec<Account> {
        self.states.iter().map(|s| s.account.clone()).collect()
    }

    /// A game closed; `copies` are its copies in stores.
    pub fn soon(&mut self, copies: &[(String, Source)]) {
        for state in &mut self.states {
            if copies
                .iter()
                .any(|(_, source)| *source == state.account.source)
            {
                let soon = Instant::now() + AFTER_GAME;
                state.next = state.next.map(|next| next.min(soon));
            }
        }
    }

    /// The language or the whole library may be another one now.
    pub fn start_over(&mut self) {
        for state in &mut self.states {
            state.next = state.next.map(|_| Instant::now() + AFTER_START);
        }
    }

    /// A store whose turn it is.
    pub fn due(&self) -> Option<Source> {
        (self.states.iter())
            .find(|s| !s.account.busy && s.next.is_some_and(|next| next <= Instant::now()))
            .map(|s| s.account.source)
    }

    /// Returns whether something was started.
    pub(in crate::worker) fn visit(
        &mut self,
        source: Source,
        action: Action,
        (db, settings): (&Database, &Settings),
        cancel: Arc<AtomicBool>,
        tasks: &mut JoinSet<Task>,
    ) -> Result<bool> {
        let folder = profile(&self.folder, source);
        let Some(state) = self.states.iter_mut().find(|s| s.account.source == source) else {
            return Ok(false);
        };
        state.next = state.next.map(|_| Instant::now() + VISIT_EVERY);
        let wanted = if action == Action::SignOut {
            Vec::new()
        } else {
            wanted(db, source, action)?
        };
        // Nothing to ask about. Signing in and trying it is still possible.
        if wanted.is_empty() && action == Action::ReadNew {
            return Ok(false);
        }
        state.account.busy = true;
        state.account.error = None;
        let market = settings.store_market.clone();
        tasks.spawn_blocking(move || {
            let result = if action == Action::SignOut {
                stores::sign_out(source, folder, cancel).map(|()| Visited::SignedOut)
            } else {
                let question = stores::Question {
                    source,
                    profile: folder,
                    interactive: action == Action::SignIn,
                    market,
                    language: language(),
                    now: now(),
                    wanted,
                };
                stores::ask(question, cancel).map(Visited::Answered)
            };
            Task::AchievementAccount { source, result }
        });
        Ok(true)
    }

    pub fn visited(
        &mut self,
        db: &mut Database,
        source: Source,
        result: Result<Visited>,
    ) -> Result<Changed> {
        let Some(state) = self.states.iter_mut().find(|s| s.account.source == source) else {
            return Ok(Changed::default());
        };
        state.account.busy = false;
        match result {
            Ok(Visited::SignedOut) => {
                state.next = None;
                state.id.clear();
                state.account.label = None;
                state.account.expired = false;
                Ok(Changed::default())
            }
            Ok(Visited::Answered(answer)) => {
                let person = state.id != answer.identity.id;
                if person {
                    // Another person's achievements are not kept as this one's.
                    db.forget_achievements(source)?;
                }
                let mut lists = person;
                state.id = answer.identity.id;
                state.account.label = Some(answer.identity.label);
                state.account.expired = false;
                state.next = Some(Instant::now() + VISIT_EVERY);
                for found in answer.found {
                    let found = Found {
                        copy: found.copy,
                        language: language(),
                        stamp: found.stamp,
                        set: found.set,
                    };
                    lists |= store(db, &found)?;
                }
                Ok(Changed { lists, person })
            }
            Err(error) => {
                match error.downcast_ref::<AccountFailure>() {
                    // The person closed the window.
                    Some(AccountFailure::Cancelled) => {}
                    Some(AccountFailure::Expired) => {
                        state.account.expired = true;
                        // Asking again does not help before the person signs in.
                        state.next = None;
                    }
                    _ => {
                        state.account.error = Some(format!("{error:#}"));
                        state.next = state.next.map(|_| Instant::now() + AFTER_FAILURE);
                    }
                }
                tracing::warn!(source=source.key(), error=%format!("{error:#}"), "A store did not tell the achievements");
                Ok(Changed::default())
            }
        }
    }
}

fn profile(folder: &Path, source: Source) -> PathBuf {
    folder.join(source.key())
}

fn wanted(db: &Database, source: Source, action: Action) -> Result<Vec<stores::Wanted>> {
    let origin = match source {
        Source::Xbox => Origin::Xbox,
        Source::Ea => Origin::Ea,
        _ => Origin::Ubisoft,
    };
    let known = db.known_achievements(None)?;
    let wanted = (db.copies_with_achievements()?.into_iter())
        .filter(|copy| copy.source == source)
        .filter_map(|copy| {
            let known = known.get(&copy.id);
            // Xbox tells by itself what changed. The others are asked game by game, so
            // only where something may be new.
            if source != Source::Xbox
                && action == Action::ReadNew
                && !is_due(&copy, known, language(), now())
            {
                return None;
            }
            // Whoever signs in may be another person, so nothing is left out then.
            let stamp = known
                .filter(|_| action != Action::SignIn)
                .filter(|known| known.origin == origin && known.language == language().code())
                .map(|known| known.stamp.clone());
            Some(stores::Wanted {
                copy: copy.id,
                source_id: copy.source_id,
                title: copy.title,
                stamp,
            })
        })
        .collect();
    Ok(wanted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context;
    use bohca_core::{
        DiscoveredGame, NativeAccountIdentity, Snapshot, SnapshotScope,
        achievements::{Achievement, AchievementSet},
    };

    fn library(folder: &Path) -> Result<Database> {
        let mut db = Database::open(&folder.join("a.db"))?;
        let games = [("6100", "Fixture"), ("6200", "Other")].map(|(id, title)| DiscoveredGame {
            identities: Default::default(),
            source_id: id.into(),
            title: title.into(),
            install_path: None,
            executable: None,
            launch: None,
            owned: false,
            subscription: false,
            imported_playtime_seconds: None,
        });
        let run = db.begin_sync(Source::Ubisoft, SnapshotScope::Local)?;
        db.apply_snapshot(
            run,
            &Snapshot {
                source: Source::Ubisoft,
                scope: SnapshotScope::Local,
                complete: true,
                warnings: vec![],
                games: games.into(),
            },
        )?;
        Ok(db)
    }

    fn answer(person: &str, copy: &str, unlocked: bool) -> Result<Visited> {
        Ok(Visited::Answered(stores::Answer {
            identity: NativeAccountIdentity {
                id: person.into(),
                label: format!("Name of {person}"),
            },
            found: vec![stores::Found {
                copy: copy.into(),
                stamp: String::new(),
                set: AchievementSet {
                    source: Source::Ubisoft,
                    source_id: "6100".into(),
                    origin: Origin::Ubisoft,
                    read_at: now(),
                    items: vec![Achievement {
                        key: "1".into(),
                        name: "First".into(),
                        unlocked,
                        ..Default::default()
                    }],
                },
            }],
        }))
    }

    #[test]
    fn answers_belong_to_one_person_and_only_the_rest_is_asked_again() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut db = library(dir.path())?;
        let mut accounts = Accounts::new(dir.path().join("auth"));
        let source = Source::Ubisoft;
        assert!(accounts.due().is_none(), "nobody signed in");
        assert_eq!(wanted(&db, Source::Ea, Action::ReadAll)?.len(), 0);
        let all = wanted(&db, source, Action::ReadNew)?;
        assert_eq!(all.len(), 2);
        let copy = (all.iter().find(|w| w.source_id == "6100"))
            .context("copy")?
            .copy
            .clone();

        let changed = accounts.visited(&mut db, source, answer("a", &copy, true))?;
        assert_eq!((changed.lists, changed.person), (true, true));
        assert_eq!(wanted(&db, source, Action::ReadNew)?.len(), 1);
        let again = wanted(&db, source, Action::ReadAll)?;
        assert_eq!(again.iter().filter(|w| w.stamp.is_some()).count(), 1);
        let sign_in = wanted(&db, source, Action::SignIn)?;
        assert!(sign_in.iter().all(|w| w.stamp.is_none()));

        let changed = accounts.visited(&mut db, source, answer("a", &copy, true))?;
        assert!(!changed.person);
        // Someone else has not unlocked it.
        accounts.visited(&mut db, source, answer("b", &copy, false))?;
        assert_eq!(db.known_achievements(None)?[&copy].progress.unlocked, 0);
        Ok(())
    }

    #[test]
    fn an_ended_sign_in_waits_for_the_person_and_a_closed_window_is_no_error() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut db = library(dir.path())?;
        let mut accounts = Accounts::new(dir.path().join("auth"));
        let source = Source::Ubisoft;
        let shown = |accounts: &Accounts| -> Result<Account> {
            (accounts.list().into_iter())
                .find(|a| a.source == source)
                .context("account")
        };
        let closed = Err(AccountFailure::Cancelled.into());
        accounts.visited(&mut db, source, closed)?;
        assert_eq!(
            (shown(&accounts)?.error, shown(&accounts)?.label),
            (None, None)
        );
        accounts.visited(&mut db, source, answer("a", "gone", true))?;
        assert_eq!(shown(&accounts)?.label.as_deref(), Some("Name of a"));
        accounts.visited(&mut db, source, Err(AccountFailure::Expired.into()))?;
        assert!(shown(&accounts)?.expired && accounts.due().is_none());
        accounts.visited(&mut db, source, Err(AccountFailure::Unavailable.into()))?;
        assert!(shown(&accounts)?.error.is_some());
        accounts.visited(&mut db, source, Ok(Visited::SignedOut))?;
        assert_eq!(
            (shown(&accounts)?.label, shown(&accounts)?.expired),
            (None, false)
        );
        Ok(())
    }
}
