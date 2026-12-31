//! Asks Steam and Xbox every few minutes who of the person's friends is there. Only where the
//! person switched it on, and nothing of it is kept.
use super::{Duration, Instant, JoinSet, Path, Result, Settings, Task, secret};
use bohca_connectors::native_accounts::friends::{self as xbox, Pass};
use bohca_core::{
    AccountFailure, Source,
    friends::{Friend, sort},
    i18n::language,
    t,
};
use bohca_metadata::friends::{Friends as Steam, Hidden, is_wrong_key};
use std::sync::{Arc, atomic::AtomicBool};

const EVERY: Duration = Duration::from_secs(2 * 60);
/// Someone new is seen after this time.
const LIST_AGAIN: Duration = Duration::from_secs(60 * 60);
const AFTER_TROUBLE: Duration = Duration::from_secs(10 * 60);

/// What one of the two told.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Side {
    /// Everybody, those who play first.
    pub friends: Vec<Friend>,
    /// They were read at least once.
    pub known: bool,
    pub trouble: Option<String>,
}

/// What the interface shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub steam: Side,
    pub xbox: Side,
}

impl State {
    /// Those of both, those who play first.
    pub fn friends(&self) -> Vec<Friend> {
        let mut all = [self.steam.friends.as_slice(), &self.xbox.friends].concat();
        sort(&mut all);
        all
    }

    fn side(&mut self, source: Source) -> &mut Side {
        if source == Source::Xbox {
            &mut self.xbox
        } else {
            &mut self.steam
        }
    }
}

pub struct Answer {
    /// The numbers at Steam, if they were asked for.
    list: Option<Vec<String>>,
    pass: Option<Pass>,
    friends: Vec<Friend>,
}

/// When one of them is asked again.
#[derive(Default)]
struct Clock {
    next: Option<Instant>,
    asking: bool,
    /// Answers for another account are not taken over.
    round: usize,
}

impl Clock {
    fn over(&self) -> Self {
        Self {
            round: self.round + 1,
            ..Default::default()
        }
    }

    fn is_time(&self) -> bool {
        !self.asking && self.next.is_none_or(|at| Instant::now() >= at)
    }
}

#[derive(Default)]
pub(super) struct Friends {
    state: State,
    told: State,
    ids: Vec<String>,
    listed: Option<Instant>,
    pass: Option<Pass>,
    steam: Clock,
    xbox: Clock,
}

fn stand_in() -> Option<String> {
    let address = std::env::var("BOHCA_TEST_SHOPS").ok()?;
    (cfg!(debug_assertions) && address.starts_with("http://127.0.0.1:")).then_some(address)
}

/// A window for tests has no business with the keys and sign-ins of the person.
fn is_test() -> bool {
    cfg!(test) || std::env::args().any(|arg| arg.starts_with("--smoke"))
}

impl Friends {
    /// After an account, the key or a switch changed.
    pub(super) fn start_over(&mut self) {
        *self = Self {
            told: std::mem::take(&mut self.told),
            steam: self.steam.over(),
            xbox: self.xbox.over(),
            ..Default::default()
        };
    }

    /// The library just used the sign-in at Xbox, which may be a new one or another person's.
    pub(super) fn xbox_signed_in(&mut self) {
        self.pass = None;
        let next = self.xbox.next.filter(|_| self.state.xbox.trouble.is_none());
        self.xbox = Clock {
            next,
            ..self.xbox.over()
        };
    }

    /// What changed for the interface.
    pub(super) fn news(&mut self) -> Option<State> {
        if self.state == self.told {
            return None;
        }
        self.told = self.state.clone();
        Some(self.state.clone())
    }

    /// Called often; asks when it is time. `accounts` is where the sign-ins are.
    pub(super) fn turn(&mut self, settings: &Settings, accounts: &Path, tasks: &mut JoinSet<Task>) {
        if settings.offline {
            return;
        }
        if settings.friends && self.steam.is_time() && (!is_test() || stand_in().is_some()) {
            self.ask_steam(settings, tasks);
        }
        if settings.xbox_friends && self.xbox.is_time() && !is_test() {
            self.ask_xbox(accounts, tasks);
        }
    }

    fn ask_xbox(&mut self, accounts: &Path, tasks: &mut JoinSet<Task>) {
        self.xbox.next = Some(Instant::now() + EVERY);
        self.xbox.asking = true;
        let (round, pass) = (self.xbox.round, self.pass.take());
        let profile = accounts.join(Source::Xbox.key());
        tasks.spawn(async move {
            let cancel = Arc::new(AtomicBool::new(false));
            let result = xbox::ask(profile, pass, language(), cancel).await;
            let result = result.map(|(pass, friends)| Answer {
                list: None,
                pass: Some(pass),
                friends,
            });
            Task::Friends {
                source: Source::Xbox,
                round,
                result,
            }
        });
    }

    fn ask_steam(&mut self, settings: &Settings, tasks: &mut JoinSet<Task>) {
        self.steam.next = Some(Instant::now() + EVERY);
        if settings.steam_id.is_empty() {
            self.state.steam.trouble = Some(t!("wishes.no_steam_id").into());
            return;
        }
        let stand_in = stand_in();
        let key = if stand_in.is_some() {
            Ok("made-up".to_owned())
        } else {
            secret("steam_key")
        };
        let steam = match key {
            Ok(key) => Steam::new(key, stand_in),
            Err(_) => {
                self.state.steam.trouble = Some(t!("friends.no_key").into());
                return;
            }
        };
        let is_old = self.listed.is_none_or(|at| at.elapsed() >= LIST_AGAIN);
        let known = (!is_old).then(|| self.ids.clone());
        let (round, account) = (self.steam.round, settings.steam_id.clone());
        self.steam.asking = true;
        tasks.spawn(async move {
            let result = async {
                let steam = steam?;
                let list = match &known {
                    Some(_) => None,
                    None => Some(steam.list(&account).await?),
                };
                let ids = list.as_ref().or(known.as_ref());
                let friends = match ids.filter(|ids| !ids.is_empty()) {
                    Some(ids) => steam.people(ids).await?,
                    None => Vec::new(),
                };
                Ok(Answer {
                    list,
                    pass: None,
                    friends,
                })
            };
            let result = result.await;
            Task::Friends {
                source: Source::Steam,
                round,
                result,
            }
        });
    }

    pub(super) fn answered(&mut self, source: Source, round: usize, result: Result<Answer>) {
        let clock = if source == Source::Xbox {
            &mut self.xbox
        } else {
            &mut self.steam
        };
        if round != clock.round {
            return;
        }
        clock.asking = false;
        match result {
            Ok(Answer {
                list,
                pass,
                friends,
            }) => {
                if let Some(list) = list {
                    self.ids = list;
                    self.listed = Some(Instant::now());
                }
                self.pass = pass.or(self.pass.take());
                *self.state.side(source) = Side {
                    friends,
                    known: true,
                    trouble: None,
                };
            }
            Err(error) => {
                tracing::warn!(source = source.key(), error = %format!("{error:#}"), "Friends could not be read");
                let signed_out = source == Source::Xbox
                    && matches!(
                        error.downcast_ref::<AccountFailure>(),
                        Some(AccountFailure::Expired)
                    );
                let wait = if signed_out {
                    LIST_AGAIN
                } else {
                    AFTER_TROUBLE
                };
                clock.next = Some(Instant::now() + wait);
                let side = self.state.side(source);
                side.trouble = Some(if signed_out {
                    t!("friends.no_xbox").into()
                } else if source == Source::Steam && is_wrong_key(&error) {
                    t!("friends.key_is_refused").into()
                } else {
                    format!("{error:#}")
                });
                // What someone did a while ago is not what they do now.
                side.friends.clear();
                side.known &= !error.is::<Hidden>();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_answers_and_silence_leave_nothing_wrong_behind() {
        let friend = |name: &str| Friend {
            name: name.into(),
            ..Default::default()
        };
        let answer = |name: &str| {
            Ok(Answer {
                list: Some(vec!["1".into()]),
                pass: None,
                friends: vec![friend(name)],
            })
        };
        let mut friends = Friends::default();
        assert!(friends.news().is_none());
        friends.answered(Source::Steam, 0, answer("Ada"));
        let state = friends.news().unwrap_or_default();
        assert_eq!(state.friends(), [friend("Ada")]);
        friends.answered(Source::Steam, 0, answer("Ada"));
        assert!(friends.news().is_none());
        // Another account.
        friends.start_over();
        assert!(
            friends
                .news()
                .is_some_and(|state| state.friends().is_empty())
        );
        friends.answered(Source::Steam, 0, answer("Someone else's"));
        assert!(friends.news().is_none());
        friends.answered(Source::Steam, 1, answer("Bo"));
        friends.answered(Source::Steam, 1, Err(Hidden.into()));
        let state = friends.news().unwrap_or_default();
        assert!(state.friends().is_empty() && state.steam.trouble.is_some());
    }

    #[test]
    fn trouble_at_one_side_leaves_the_other_alone() {
        let answer = |name: &str, source| {
            Ok(Answer {
                list: None,
                pass: None,
                friends: vec![Friend {
                    source,
                    name: name.into(),
                    ..Default::default()
                }],
            })
        };
        let mut friends = Friends::default();
        friends.answered(Source::Steam, 0, answer("Bo", Source::Steam));
        friends.answered(Source::Xbox, 0, answer("Ada", Source::Xbox));
        let state = friends.news().unwrap_or_default();
        let names: Vec<_> = state.friends().into_iter().map(|f| f.name).collect();
        assert_eq!(names, ["Ada", "Bo"]);
        friends.answered(Source::Xbox, 0, Err(AccountFailure::Expired.into()));
        let state = friends.news().unwrap_or_default();
        assert_eq!(state.friends().len(), 1);
        assert_eq!(state.xbox.trouble.as_deref(), Some(t!("friends.no_xbox")));
        assert!(state.steam.trouble.is_none());
    }

    #[test]
    fn a_new_sign_in_at_xbox_is_used_at_once_and_an_old_answer_is_not() {
        let mut friends = Friends::default();
        friends.answered(Source::Xbox, 0, Err(AccountFailure::Expired.into()));
        assert!(!friends.xbox.is_time());
        friends.xbox_signed_in();
        assert!(friends.xbox.is_time() && friends.steam.round == 0);
        let old = Answer {
            list: None,
            pass: None,
            friends: vec![Friend::default()],
        };
        friends.answered(Source::Xbox, 0, Ok(old));
        assert!(friends.state.friends().is_empty());
    }
}
