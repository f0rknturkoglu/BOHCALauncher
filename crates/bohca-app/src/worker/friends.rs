//! Asks the stores every few minutes who of the person's friends is there. Only where the
//! person switched it on, and nothing of it is kept.
use super::{Database, Duration, Instant, JoinSet, Path, Result, Settings, Task, secret};
use bohca_connectors::friends::{Account, Session};
use bohca_core::{
    AccountFailure, AccountState, Source,
    friends::{Friend, STORES, sort, store_name},
    i18n::language,
    t,
};
use bohca_metadata::friends::{Friends as Steam, Hidden, is_wrong_key};
use std::sync::{Arc, atomic::AtomicBool};

const EVERY: Duration = Duration::from_secs(2 * 60);
/// Someone new is seen after this time.
const LIST_AGAIN: Duration = Duration::from_secs(60 * 60);
const AFTER_TROUBLE: Duration = Duration::from_secs(10 * 60);
/// The store's sign-in is busy with something else.
const AFTER_OTHERS: Duration = Duration::from_secs(15);

/// What one of the stores told.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Side {
    /// Everybody, those who play first.
    pub friends: Vec<Friend>,
    /// They were read at least once.
    pub known: bool,
    pub trouble: Option<String>,
}

/// The place of a store in the lists here; the first for all that has no friends.
fn place(source: Source) -> usize {
    STORES.iter().position(|s| *s == source).unwrap_or(0)
}

/// What the interface shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State([Side; STORES.len()]);

impl State {
    /// Those of all stores, those who play first.
    pub fn friends(&self) -> Vec<Friend> {
        let mut all: Vec<_> = self.0.iter().flat_map(|s| s.friends.clone()).collect();
        sort(&mut all);
        all
    }

    pub fn side(&self, source: Source) -> &Side {
        &self.0[place(source)]
    }

    pub fn side_mut(&mut self, source: Source) -> &mut Side {
        &mut self.0[place(source)]
    }
}

pub struct Answer {
    /// The numbers at Steam, if they were asked for.
    list: Option<Vec<String>>,
    /// To ask again without the sign-in.
    session: Option<Session>,
    friends: Vec<Friend>,
}

/// When a store is asked again, and with what.
#[derive(Default)]
struct Turn {
    next: Option<Instant>,
    asking: bool,
    /// Answers for another account are not taken over.
    round: usize,
    session: Option<Session>,
    /// The session that is asked with now is an earlier one, which may have run out.
    is_earlier: bool,
}

impl Turn {
    fn is_time(&self) -> bool {
        !self.asking && self.next.is_none_or(|at| Instant::now() >= at)
    }

    fn over(&self) -> Self {
        Self {
            round: self.round + 1,
            ..Default::default()
        }
    }
}

#[derive(Default)]
pub(super) struct Friends {
    state: State,
    told: State,
    turns: [Turn; STORES.len()],
    ids: Vec<String>,
    listed: Option<Instant>,
}

fn stand_in() -> Option<String> {
    let address = std::env::var("BOHCA_TEST_SHOPS").ok()?;
    (cfg!(debug_assertions) && address.starts_with("http://127.0.0.1:")).then_some(address)
}

/// A window for tests has no business with the keys and sign-ins of the person.
fn is_test() -> bool {
    cfg!(test) || std::env::args().any(|arg| arg.starts_with("--smoke"))
}

/// Asks Steam what a friend has there.
pub(super) fn ask_for_games(friend: String, settings: &Settings, tasks: &mut JoinSet<Task>) {
    let (stand_in, offline) = (stand_in(), settings.offline);
    tasks.spawn(async move {
        let games = async {
            anyhow::ensure!(!offline, t!("friends.offline"));
            let key = match &stand_in {
                Some(_) => "made-up".to_owned(),
                None if is_test() => anyhow::bail!(t!("friends.no_key")),
                None => secret("steam_key").map_err(|_| anyhow::anyhow!(t!("friends.no_key")))?,
            };
            Steam::new(key, stand_in)?.games_of(&friend).await
        };
        let games = games.await;
        Task::GamesOfFriend { friend, games }
    });
}

impl Friends {
    fn of(&mut self, source: Source) -> &mut Turn {
        &mut self.turns[place(source)]
    }

    /// After an account, the key or a switch changed.
    pub(super) fn start_over(&mut self, source: Source) {
        if !STORES.contains(&source) {
            return;
        }
        if source == Source::Steam {
            self.ids.clear();
            self.listed = None;
        }
        *self.of(source) = self.of(source).over();
        *self.state.side_mut(source) = Side::default();
    }

    pub(super) fn settings_changed(&mut self, before: &Settings, after: &Settings) {
        for source in STORES {
            let is_other = source == Source::Steam && before.steam_id != after.steam_id
                // Going offline may have cut a question short.
                || before.offline && !after.offline;
            if is_other || before.shows_friends(source) != after.shows_friends(source) {
                self.start_over(source);
            }
        }
    }

    /// The library just used the sign-in there, which may be a new one or another person's.
    pub(super) fn signed_in(&mut self, source: Source) {
        if !STORES.contains(&source) {
            return;
        }
        let is_fine = self.state.side(source).trouble.is_none();
        let turn = self.of(source);
        let next = turn.next.filter(|_| is_fine);
        *turn = Turn {
            next,
            ..turn.over()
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

    /// Called often; asks when it is time. `accounts` is where the sign-ins are, `is_busy` tells
    /// whether something else uses one. Returns the sign-ins that are used from now on.
    pub(super) fn turn(
        &mut self,
        settings: &Settings,
        db: &Database,
        accounts: &Path,
        is_busy: impl Fn(Source) -> bool,
        tasks: &mut JoinSet<Task>,
    ) -> Result<Vec<(Source, Arc<AtomicBool>)>> {
        let mut used = Vec::new();
        if settings.offline {
            return Ok(used);
        }
        for source in STORES {
            if !settings.shows_friends(source) || !self.of(source).is_time() {
                continue;
            }
            if source == Source::Steam {
                if !is_test() || stand_in().is_some() {
                    self.ask_steam(settings, tasks);
                }
            } else if !is_test() {
                used.extend(self.ask(source, db, accounts, &is_busy, tasks)?);
            }
        }
        Ok(used)
    }

    fn ask(
        &mut self,
        source: Source,
        db: &Database,
        accounts: &Path,
        is_busy: impl Fn(Source) -> bool,
        tasks: &mut JoinSet<Task>,
    ) -> Result<Option<(Source, Arc<AtomicBool>)>> {
        let earlier = self.of(source).session.take().filter(Session::is_fresh);
        let mut account = None;
        if earlier.is_none() {
            if is_busy(source) {
                self.of(source).next = Some(Instant::now() + AFTER_OTHERS);
                return Ok(None);
            }
            let known = (db.store_accounts()?.into_iter())
                .find(|a| a.source == source && a.state != AccountState::NotConnected);
            let Some(known) = known else {
                self.signed_out(source);
                return Ok(None);
            };
            let id = known.account_key.split_once(':').map(|(_, id)| id);
            account = Some(Account {
                profile: accounts.join(source.key()),
                id: id.unwrap_or(&known.account_key).to_owned(),
                label: known.label,
            });
        }
        let turn = self.of(source);
        turn.next = Some(Instant::now() + EVERY);
        turn.asking = true;
        turn.is_earlier = earlier.is_some();
        let round = turn.round;
        let guarded = account.is_some();
        let cancel = Arc::new(AtomicBool::new(false));
        let used = guarded.then(|| (source, cancel.clone()));
        tasks.spawn(async move {
            let result = async {
                let mut session = match (earlier, account) {
                    (Some(earlier), _) => earlier,
                    (None, Some(account)) => Session::open(source, account, cancel).await?,
                    (None, None) => return Err(AccountFailure::Expired.into()),
                };
                let friends = session.read(language()).await?;
                Ok(Answer {
                    list: None,
                    session: Some(session),
                    friends,
                })
            };
            let result = result.await;
            Task::Friends {
                source,
                round,
                guarded,
                result,
            }
        });
        Ok(used)
    }

    fn signed_out(&mut self, source: Source) {
        self.of(source).next = Some(Instant::now() + LIST_AGAIN);
        *self.state.side_mut(source) = Side {
            trouble: Some(t!("friends.no_sign_in", store = store_name(source))),
            ..Default::default()
        };
    }

    fn ask_steam(&mut self, settings: &Settings, tasks: &mut JoinSet<Task>) {
        self.of(Source::Steam).next = Some(Instant::now() + EVERY);
        if settings.steam_id.is_empty() {
            self.state.side_mut(Source::Steam).trouble = Some(t!("wishes.no_steam_id").into());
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
                self.state.side_mut(Source::Steam).trouble = Some(t!("friends.no_key").into());
                return;
            }
        };
        let is_old = self.listed.is_none_or(|at| at.elapsed() >= LIST_AGAIN);
        let known = (!is_old).then(|| self.ids.clone());
        let (round, account) = (self.of(Source::Steam).round, settings.steam_id.clone());
        self.of(Source::Steam).asking = true;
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
                    session: None,
                    friends,
                })
            };
            let result = result.await;
            Task::Friends {
                source: Source::Steam,
                round,
                guarded: false,
                result,
            }
        });
    }

    pub(super) fn answered(&mut self, source: Source, round: usize, result: Result<Answer>) {
        let turn = self.of(source);
        if round != turn.round {
            return;
        }
        turn.asking = false;
        let is_earlier = std::mem::take(&mut turn.is_earlier);
        match result {
            Ok(answer) => {
                turn.session = answer.session;
                if let Some(list) = answer.list {
                    self.ids = list;
                    self.listed = Some(Instant::now());
                }
                *self.state.side_mut(source) = Side {
                    friends: answer.friends,
                    known: true,
                    trouble: None,
                };
            }
            Err(error) => {
                let is_over = matches!(
                    error.downcast_ref::<AccountFailure>(),
                    Some(AccountFailure::Expired)
                );
                if matches!(
                    error.downcast_ref::<AccountFailure>(),
                    Some(AccountFailure::Cancelled)
                ) {
                    // The person wanted that.
                    turn.next = Some(Instant::now() + AFTER_TROUBLE);
                    return;
                }
                if is_over && is_earlier {
                    // Only the pass ran out. The sign-in gives a new one.
                    turn.next = None;
                    return;
                }
                tracing::warn!(source = source.key(), error = %format!("{error:#}"), "Friends could not be read");
                if is_over && source != Source::Steam {
                    self.signed_out(source);
                    return;
                }
                turn.next = Some(Instant::now() + AFTER_TROUBLE);
                let side = self.state.side_mut(source);
                side.trouble = Some(if is_wrong_key(&error) {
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
                session: None,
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
        friends.start_over(Source::Steam);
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
        assert!(state.friends().is_empty() && state.side(Source::Steam).trouble.is_some());
    }

    #[test]
    fn trouble_at_one_side_leaves_the_other_alone() {
        let answer = |name: &str, source| {
            Ok(Answer {
                list: None,
                session: None,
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
        let told = t!("friends.no_sign_in", store = "Xbox");
        assert_eq!(state.side(Source::Xbox).trouble.as_ref(), Some(&told));
        assert!(state.side(Source::Steam).trouble.is_none());
    }

    #[test]
    fn a_new_sign_in_at_xbox_is_used_at_once_and_an_old_answer_is_not() {
        let mut friends = Friends::default();
        friends.answered(Source::Xbox, 0, Err(AccountFailure::Expired.into()));
        assert!(!friends.of(Source::Xbox).is_time());
        friends.signed_in(Source::Xbox);
        assert!(friends.of(Source::Xbox).is_time() && friends.of(Source::Steam).round == 0);
        let old = Answer {
            list: None,
            session: None,
            friends: vec![Friend::default()],
        };
        friends.answered(Source::Xbox, 0, Ok(old));
        assert!(friends.state.friends().is_empty());
    }

    #[test]
    fn a_pass_that_ran_out_is_no_trouble_and_the_next_one_is() {
        let mut friends = Friends::default();
        let turn = friends.of(Source::Epic);
        (turn.asking, turn.is_earlier) = (true, true);
        turn.next = Some(Instant::now() + EVERY);
        friends.answered(Source::Epic, 0, Err(AccountFailure::Expired.into()));
        assert!(friends.of(Source::Epic).is_time() && friends.news().is_none());
        friends.answered(Source::Epic, 0, Err(AccountFailure::Expired.into()));
        assert!(!friends.of(Source::Epic).is_time());
        let state = friends.news().unwrap_or_default();
        assert!(state.side(Source::Epic).trouble.is_some());
    }

    #[test]
    fn a_question_that_was_cancelled_is_no_trouble() {
        let mut friends = Friends::default();
        let gone = AccountFailure::Cancelled.into();
        friends.answered(Source::Gog, 0, Err(gone));
        assert!(friends.news().is_none() && !friends.of(Source::Gog).is_time());
    }

    #[test]
    fn only_the_store_whose_switch_changed_starts_over() {
        let mut friends = Friends::default();
        let before = Settings::default();
        let mut after = before.clone();
        after.show_friends(Source::Gog, true);
        friends.settings_changed(&before, &after);
        let rounds: Vec<_> = friends.turns.iter().map(|turn| turn.round).collect();
        assert_eq!(rounds, [0, 0, 0, 1]);
        let mut before = after.clone();
        before.offline = true;
        friends.settings_changed(&before, &after);
        let rounds: Vec<_> = friends.turns.iter().map(|turn| turn.round).collect();
        assert_eq!(rounds, [1, 1, 1, 2]);
    }
}
