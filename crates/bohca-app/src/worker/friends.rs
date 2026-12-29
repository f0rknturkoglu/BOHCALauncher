//! Asks Steam every few minutes who of the person's friends is there. Only if the person
//! switched it on, and nothing of it is kept.
use super::{Duration, Instant, JoinSet, Result, Settings, Task, secret};
use bohca_core::{friends::Friend, t};
use bohca_metadata::friends::{Friends as Steam, Hidden, is_wrong_key};

const EVERY: Duration = Duration::from_secs(2 * 60);
/// Someone new is seen after this time.
const LIST_AGAIN: Duration = Duration::from_secs(60 * 60);
const AFTER_TROUBLE: Duration = Duration::from_secs(10 * 60);

/// What the interface shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// Everybody, those who play first.
    pub friends: Vec<Friend>,
    /// They were read at least once.
    pub known: bool,
    pub trouble: Option<String>,
}

pub struct Answer {
    /// If it was asked for.
    list: Option<Vec<String>>,
    friends: Vec<Friend>,
}

#[derive(Default)]
pub(super) struct Friends {
    state: State,
    told: State,
    ids: Vec<String>,
    listed: Option<Instant>,
    next: Option<Instant>,
    asking: bool,
    /// Answers for another account are not taken over.
    round: usize,
}

fn stand_in() -> Option<String> {
    let address = std::env::var("BOHCA_TEST_SHOPS").ok()?;
    (cfg!(debug_assertions) && address.starts_with("http://127.0.0.1:")).then_some(address)
}

/// A window for tests has no business with the key of the person.
fn is_held() -> bool {
    cfg!(test) || std::env::args().any(|arg| arg.starts_with("--smoke")) && stand_in().is_none()
}

impl Friends {
    /// After the account, the key or the switch changed.
    pub(super) fn start_over(&mut self) {
        *self = Self {
            told: std::mem::take(&mut self.told),
            round: self.round + 1,
            ..Default::default()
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

    /// Called often; asks when it is time.
    pub(super) fn turn(&mut self, settings: &Settings, tasks: &mut JoinSet<Task>) {
        let is_time = self.next.is_none_or(|at| Instant::now() >= at);
        if !settings.friends || settings.offline || self.asking || !is_time || is_held() {
            return;
        }
        self.next = Some(Instant::now() + EVERY);
        if settings.steam_id.is_empty() {
            self.state.trouble = Some(t!("wishes.no_steam_id").into());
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
                self.state.trouble = Some(t!("friends.no_key").into());
                return;
            }
        };
        let is_old = self.listed.is_none_or(|at| at.elapsed() >= LIST_AGAIN);
        let known = (!is_old).then(|| self.ids.clone());
        let (round, account) = (self.round, settings.steam_id.clone());
        self.asking = true;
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
                Ok(Answer { list, friends })
            };
            let result = result.await;
            Task::Friends { round, result }
        });
    }

    pub(super) fn answered(&mut self, round: usize, result: Result<Answer>) {
        if round != self.round {
            return;
        }
        self.asking = false;
        match result {
            Ok(Answer { list, friends }) => {
                if let Some(list) = list {
                    self.ids = list;
                    self.listed = Some(Instant::now());
                }
                self.state = State {
                    friends,
                    known: true,
                    trouble: None,
                };
            }
            Err(error) => {
                tracing::warn!(error = %format!("{error:#}"), "Friends could not be read");
                self.next = Some(Instant::now() + AFTER_TROUBLE);
                self.state.trouble = Some(if is_wrong_key(&error) {
                    t!("friends.key_is_refused").into()
                } else {
                    format!("{error:#}")
                });
                // What someone did a while ago is not what they do now.
                self.state.friends.clear();
                self.state.known &= !error.is::<Hidden>();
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
                friends: vec![friend(name)],
            })
        };
        let mut friends = Friends::default();
        assert!(friends.news().is_none());
        friends.answered(0, answer("Ada"));
        let state = friends.news().unwrap_or_default();
        assert_eq!(state.friends, [friend("Ada")]);
        friends.answered(0, answer("Ada"));
        assert!(friends.news().is_none());
        // Another account.
        friends.start_over();
        assert!(friends.news().is_some_and(|state| state.friends.is_empty()));
        friends.answered(0, answer("Someone else's"));
        assert!(friends.news().is_none());
        friends.answered(1, answer("Bo"));
        friends.answered(1, Err(Hidden.into()));
        let state = friends.news().unwrap_or_default();
        assert!(state.friends.is_empty() && state.trouble.is_some());
    }
}
