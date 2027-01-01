//! Keeps the achievements up to date: from files of other launchers on this PC, online from
//! Steam, Epic and GOG where those files do not know a game, and from the stores that only
//! tell them to the signed-in person.
mod accounts;

use super::{
    Database, Duration, HashMap, HashSet, Instant, JoinSet, Path, Result, Task, now, secret,
};
pub use accounts::{Account, Accounts, Action, Visited};
use bohca_connectors::{
    achievements::{Galaxy, SteamFiles},
    emulated::identity::identity,
};
use bohca_core::{
    Settings, Source,
    achievements::{AchievementSet, Origin},
    emulation::{Platform, title_of},
    i18n::{Language, language},
};
use bohca_database::achievements::{Copy, KnownSet};
use bohca_metadata::{
    Providers,
    achievements::{ConsoleFile, retro_set},
};
use std::{path::PathBuf, time::UNIX_EPOCH};

/// Looking only compares dates of files unless something changed.
const LOOK_EVERY: Duration = Duration::from_secs(5 * 60);
/// Launchers write their files a moment after the game closed.
const AFTER_GAME: Duration = Duration::from_secs(8);
const AFTER_FAILURE: Duration = Duration::from_secs(3600);
/// One game may have no answer. When this many in a row have none, it is the store.
const STORE_IS_AWAY: u8 = 4;
const SHARES_AGE: i64 = 14 * 24 * 3600;
/// Games may also be played where BOHCA does not see it.
const LIST_AGE: i64 = 7 * 24 * 3600;
/// Games seldom get achievements later.
const NONE_AGE: i64 = 30 * 24 * 3600;
const BETWEEN_CONSOLE_GAMES: Duration = Duration::from_secs(2);

pub struct Achievements {
    next_look: Instant,
    looking: bool,
    galaxy: String,
    next_question: Instant,
    asking: bool,
    /// What was asked since the start, so that an answer without use is not asked again.
    asked: HashSet<String>,
    /// Those that got no answer, and when they have another turn.
    failed: Vec<(String, Instant)>,
    /// How many questions in a row a store left without an answer.
    silent: HashMap<Source, u8>,
    /// Whose achievements were asked for, to notice that it is another person now.
    people: HashMap<Source, String>,
    /// Stores that did not answer: until when they are left alone, and why.
    trouble: HashMap<Source, (Instant, String)>,
    /// Where the lists of all games of a console are kept.
    lists: PathBuf,
}

/// A list that was read, for one store copy.
pub struct Found {
    pub copy: String,
    pub language: Language,
    pub stamp: String,
    pub set: AchievementSet,
}

pub struct Looked {
    galaxy: String,
    found: Vec<Found>,
}

pub enum Answer {
    Shares {
        copy: String,
        shares: HashMap<String, f32>,
    },
    List(Box<Found>),
}

/// What came back from a store.
pub struct Asked {
    source: Source,
    question: String,
    answer: Result<Answer>,
}

impl Achievements {
    pub fn new(lists: PathBuf) -> Self {
        Self {
            next_look: Instant::now(),
            looking: false,
            galaxy: String::new(),
            next_question: Instant::now(),
            asking: false,
            asked: HashSet::new(),
            failed: Vec::new(),
            silent: HashMap::new(),
            people: HashMap::new(),
            trouble: HashMap::new(),
            lists,
        }
    }

    /// Something new is known to be there.
    pub fn look_now(&mut self) {
        self.next_look = Instant::now();
    }

    /// A game closed; `copies` are its copies in stores.
    pub fn soon(&mut self, copies: &[(String, Source)]) {
        self.next_look = self.next_look.min(Instant::now() + AFTER_GAME);
        self.next_question = self.next_question.min(Instant::now() + AFTER_GAME);
        self.asked
            .retain(|question| !copies.iter().any(|(copy, _)| question.ends_with(copy)));
    }

    /// The sign-ins, and the stores that are asked without one and do not answer.
    pub fn with_trouble(&self, accounts: &Accounts) -> Vec<Account> {
        let mut list = accounts.list();
        for source in [Source::Epic, Source::Gog, Source::Emulated] {
            if let Some((_, why)) = self.trouble.get(&source) {
                list.push(Account {
                    source,
                    label: None,
                    busy: false,
                    expired: false,
                    error: Some(why.clone()),
                });
            }
        }
        list
    }

    /// The language, the account or the whole library may be another one now.
    pub fn start_over(&mut self) {
        self.next_look = Instant::now();
        self.next_question = Instant::now();
        self.asked.clear();
        self.failed.clear();
        self.silent.clear();
        self.trouble.clear();
        self.galaxy.clear();
    }

    /// The people signed in for the libraries of Epic and GOG.
    fn people(&mut self, db: &mut Database) -> Result<People> {
        let mut found = People::default();
        for account in db.store_accounts()? {
            // The key starts with how the account was connected.
            let id = account.account_key.rsplit(':').next().unwrap_or_default();
            match account.source {
                Source::Epic if id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()) => {
                    found.epic = Some(id.to_owned());
                }
                Source::Gog if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) => {
                    found.gog = Some((id.to_owned(), account.label));
                }
                _ => {}
            }
        }
        let ids = [
            (Source::Epic, found.epic.as_ref()),
            (Source::Gog, found.gog.as_ref().map(|(id, _)| id)),
        ];
        for (source, id) in ids {
            let Some(id) = id else { continue };
            let before = self.people.insert(source, id.clone());
            if before.is_some_and(|before| before != *id) {
                // Another person's achievements are not kept as this one's.
                db.forget_achievements(source)?;
                self.start_over();
            }
        }
        Ok(found)
    }

    pub(super) fn look_if_due(
        &mut self,
        db: &Database,
        settings: &Settings,
        tasks: &mut JoinSet<Task>,
    ) -> Result<()> {
        if self.looking || Instant::now() < self.next_look {
            return Ok(());
        }
        self.next_look = Instant::now() + LOOK_EVERY;
        let copies = db.copies_with_achievements()?;
        if copies.is_empty() {
            return Ok(());
        }
        let known = db.known_achievements(None)?;
        let mut roots = settings.steam_roots.clone();
        if roots.is_empty() {
            roots = bohca_platform_windows::steam_roots();
        }
        let steam_id = settings.steam_id.clone();
        let galaxy = self.galaxy.clone();
        self.looking = true;
        tasks.spawn_blocking(move || {
            let steam = (roots.iter()).find_map(|root| SteamFiles::find(root, &steam_id));
            let places = Places {
                steam,
                galaxy: std::env::var_os("ProgramData")
                    .and_then(|folder| Galaxy::find(Path::new(&folder))),
            };
            Task::Achievements(places.look(&copies, &known, galaxy, language()))
        });
        Ok(())
    }

    /// Returns whether anything changed for the person.
    pub fn looked(&mut self, db: &mut Database, looked: Looked) -> Result<bool> {
        self.looking = false;
        self.galaxy = looked.galaxy;
        let mut changed = false;
        for found in looked.found {
            changed |= store(db, &found)?;
        }
        Ok(changed)
    }

    /// One question at a time.
    pub(super) fn ask_if_due(
        &mut self,
        db: &mut Database,
        settings: &Settings,
        providers: &Providers,
        tasks: &mut JoinSet<Task>,
    ) -> Result<()> {
        if self.asking || self.looking || Instant::now() < self.next_question {
            return Ok(());
        }
        let people = self.people(db)?;
        self.trouble.retain(|_, (until, _)| *until > Instant::now());
        let known = db.known_achievements(None)?;
        let key = (!settings.steam_id.is_empty())
            .then(|| secret("steam_key").ok())
            .flatten();
        // Without the name nobody's achievements can be asked for.
        let retro_key = (!settings.retro_name.is_empty())
            .then(|| secret("retro_key").ok())
            .flatten();
        let next = (db.copies_with_achievements()?.into_iter())
            .filter(|copy| !self.trouble.contains_key(&copy.source))
            .find_map(|copy| {
                let known = known.get(&copy.id);
                let question = match copy.source {
                    Source::Steam => question(&copy, known, key.is_some())?,
                    Source::Emulated => {
                        let key = retro_key.clone()?;
                        let (platform, file) = copy.console.clone()?;
                        if !is_due(&copy, known, language(), now()) {
                            return None;
                        }
                        Question::Retro {
                            key,
                            platform,
                            file,
                            before: known.map(|known| known.stamp.clone()),
                        }
                    }
                    _ => people.question(&copy, known, language(), now())?,
                };
                let read_at = known.map_or(0, |known| known.read_at);
                let name = format!("{} {read_at} {}", question.name(), copy.id);
                (self.asked.insert(name.clone())).then_some((copy, question, name))
            });
        let Some((copy, question, name)) = next else {
            let asked = &mut self.asked;
            self.failed.retain(|(question, until)| {
                let waits = *until > Instant::now();
                if !waits {
                    asked.remove(question);
                }
                waits
            });
            self.next_question = Instant::now() + LOOK_EVERY;
            return Ok(());
        };
        self.asking = true;
        let (client, steam_id, language) =
            (providers.clone(), settings.steam_id.clone(), language());
        let source = copy.source;
        let (person, lists) = (settings.retro_name.clone(), self.lists.clone());
        if source == Source::Emulated {
            // There may be many of them, and nobody waits for them.
            self.next_question = Instant::now() + BETWEEN_CONSOLE_GAMES;
        }
        tasks.spawn(async move {
            let answer = async {
                Ok(match question {
                    Question::Epic { sandbox, account } => {
                        let app = &copy.source_id;
                        let set = client
                            .epic_achievements(&sandbox, &account, app, language, now())
                            .await?;
                        Answer::List(Box::new(Found {
                            stamp: String::new(),
                            copy: copy.id,
                            language,
                            set,
                        }))
                    }
                    Question::Gog { person, name } => {
                        let set = client
                            .gog_achievements(&person, &name, &copy.source_id, now())
                            .await?;
                        Answer::List(Box::new(Found {
                            stamp: String::new(),
                            copy: copy.id,
                            language,
                            set,
                        }))
                    }
                    Question::Retro {
                        key,
                        platform,
                        file,
                        before,
                    } => {
                        let name = (file.file_stem())
                            .map(|name| title_of(&name.to_string_lossy()))
                            .unwrap_or_default();
                        let stamp =
                            tokio::task::spawn_blocking(move || of_file(platform, &file, before))
                                .await?;
                        let game = ConsoleFile {
                            platform,
                            identity: sum_in(&stamp),
                            names: [&name, &copy.title],
                        };
                        let items = match client.retro_game(&key, &lists, &game).await? {
                            Some(game) => client.retro_achievements(&key, &person, game).await?,
                            None => Vec::new(),
                        };
                        Answer::List(Box::new(Found {
                            set: retro_set(&copy.source_id, items, now()),
                            copy: copy.id,
                            language,
                            stamp,
                        }))
                    }
                    Question::Shares => Answer::Shares {
                        shares: client.achievement_shares(&copy.source_id).await?,
                        copy: copy.id,
                    },
                    Question::List(stamp) => {
                        let key = key.unwrap_or_default();
                        let set = client
                            .steam_achievements(&key, &steam_id, &copy.source_id, language, now())
                            .await?;
                        Answer::List(Box::new(Found {
                            copy: copy.id,
                            language,
                            stamp,
                            set,
                        }))
                    }
                })
            };
            Task::AchievementAnswer(Asked {
                source,
                question: name,
                answer: answer.await,
            })
        });
        Ok(())
    }

    /// Returns whether a list changed.
    pub fn answered(&mut self, db: &mut Database, asked: Asked) -> Result<bool> {
        self.asking = false;
        let source = asked.source;
        match asked.answer {
            Ok(Answer::Shares { copy, shares }) => {
                self.silent.remove(&source);
                db.save_achievement_shares(&copy, &shares)?;
                Ok(false)
            }
            Ok(Answer::List(found)) => {
                self.silent.remove(&source);
                store(db, &found)
            }
            Err(error) => {
                // Not worth a message: it is tried again later.
                let why = format!("{error:#}");
                let until = Instant::now() + AFTER_FAILURE;
                let silent = self.silent.entry(source).or_default();
                *silent = silent.saturating_add(1);
                let away = *silent >= STORE_IS_AWAY;
                tracing::warn!(source=source.key(), question=%asked.question, away, error=%why, "A store did not answer about achievements");
                self.failed.push((asked.question, until));
                if away {
                    self.silent.remove(&source);
                    self.trouble.insert(source, (until, why));
                }
                Ok(false)
            }
        }
    }
}

fn store(db: &mut Database, found: &Found) -> Result<bool> {
    // The game may have been removed in the meantime.
    if !db.has_copy(&found.copy)? {
        return Ok(false);
    }
    db.save_achievements(&found.copy, &found.set, found.language.code(), &found.stamp)
}

#[derive(Debug, PartialEq, Eq)]
enum Question {
    Shares,
    /// With what makes the answer outdated.
    List(String),
    Epic {
        sandbox: String,
        account: String,
    },
    Gog {
        person: String,
        name: String,
    },
    Retro {
        key: String,
        platform: Platform,
        file: PathBuf,
        /// The stamp of the list that is there.
        before: Option<String>,
    },
}

impl Question {
    /// Tells questions apart. No key is in it.
    fn name(&self) -> String {
        match self {
            Self::Retro { .. } => "Retro".into(),
            other => format!("{other:?}"),
        }
    }
}

/// The size, the date and the sum of a file, which is only read again when it changed.
fn of_file(platform: Platform, file: &Path, before: Option<String>) -> String {
    let about = file.metadata().ok();
    let date = (about.as_ref())
        .and_then(|about| about.modified().ok()?.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |date| date.as_secs());
    let start = format!("{} {date} ", about.map_or(0, |about| about.len()));
    if let Some(before) = before.filter(|before| before.starts_with(&start)) {
        return before;
    }
    let sum = identity(platform, file).map_or("-".into(), |sum| {
        sum.iter().map(|b| format!("{b:02x}")).collect::<String>()
    });
    start + &sum
}

/// The sum in the text of `of_file`.
fn sum_in(stamp: &str) -> Option<&str> {
    stamp.rsplit(' ').next().filter(|sum| sum.len() == 32)
}

#[derive(Default)]
struct People {
    epic: Option<String>,
    /// The number and the name of the profile.
    gog: Option<(String, String)>,
}

impl People {
    fn question(
        &self,
        copy: &Copy,
        known: Option<&KnownSet>,
        language: Language,
        now: i64,
    ) -> Option<Question> {
        if !is_due(copy, known, language, now) {
            return None;
        }
        match copy.source {
            Source::Epic => Some(Question::Epic {
                sandbox: copy.namespace.clone()?,
                account: self.epic.clone()?,
            }),
            Source::Gog => {
                let (person, name) = self.gog.clone()?;
                Some(Question::Gog { person, name })
            }
            _ => None,
        }
    }
}

/// Whether a list that a store tells online should be read again.
fn is_due(copy: &Copy, known: Option<&KnownSet>, language: Language, now: i64) -> bool {
    let Some(known) = known else {
        return true;
    };
    let age = if known.progress.total == 0 {
        NONE_AGE
    } else {
        LIST_AGE
    };
    known.language != language.code()
        || copy.last_played.is_some_and(|time| time > known.read_at)
        || known.read_at < now - age
}

fn question(copy: &Copy, known: Option<&KnownSet>, has_key: bool) -> Option<Question> {
    // Unlocking takes playing, so nothing changes while the playtime stays the same.
    let played = copy.played.unwrap_or(0);
    let stamp = format!("played {played} {}", language().code());
    let from_web = known.is_none_or(|known| known.origin != Origin::SteamClient);
    if has_key && played > 0 && from_web && known.is_none_or(|known| known.stamp != stamp) {
        return Some(Question::List(stamp));
    }
    let known = known.filter(|known| known.progress.total > 0)?;
    (known.origin != Origin::Galaxy && known.rarity_at.is_none_or(|at| at < now() - SHARES_AGE))
        .then_some(Question::Shares)
}

struct Places {
    steam: Option<SteamFiles>,
    galaxy: Option<Galaxy>,
}

impl Places {
    fn look(
        &self,
        copies: &[Copy],
        known: &HashMap<String, KnownSet>,
        galaxy_before: String,
        language: Language,
    ) -> Looked {
        let mut found = Vec::new();
        // Steam's own files come first; Galaxy only fills in what they do not have.
        let mut others = Vec::new();
        for copy in copies {
            let steam = (self.steam.as_ref()).filter(|_| copy.source == Source::Steam);
            let Some((steam, stamp)) =
                steam.and_then(|steam| Some((steam, steam.stamp(&copy.source_id)?)))
            else {
                others.push(copy);
                continue;
            };
            let is_known = known.get(&copy.id).is_some_and(|known| {
                known.origin == Origin::SteamClient
                    && known.stamp == stamp
                    && known.language == language.code()
            });
            if is_known {
                continue;
            }
            match steam.read(&copy.source_id, language, now()) {
                Ok(set) => found.push(Found {
                    copy: copy.id.clone(),
                    language,
                    stamp,
                    set,
                }),
                Err(error) => {
                    tracing::warn!(app=%copy.source_id, error=%format!("{error:#}"), "Steam's achievements are not readable");
                }
            }
        }
        let Some((galaxy, stamp)) = (self.galaxy.as_ref()).and_then(|g| Some((g, g.stamp()?)))
        else {
            return Looked {
                galaxy: galaxy_before,
                found,
            };
        };
        let stamp = format!("{stamp} {} {}", others.len(), language.code());
        if stamp == galaxy_before {
            return Looked {
                galaxy: stamp,
                found,
            };
        }
        let ids: Vec<_> = (others.iter())
            .map(|copy| (copy.source, copy.source_id.clone()))
            .collect();
        match galaxy.read(&ids, language, now()) {
            Ok(sets) => {
                for (place, set) in sets {
                    let copy = &others[place];
                    let content = content(&set);
                    if (known.get(&copy.id)).is_some_and(|known| {
                        known.origin == Origin::Galaxy
                            && known.stamp == content
                            && known.language == language.code()
                    }) {
                        continue;
                    }
                    found.push(Found {
                        copy: copy.id.clone(),
                        language,
                        stamp: content,
                        set,
                    });
                }
            }
            Err(error) => {
                tracing::warn!(error=%format!("{error:#}"), "GOG Galaxy's achievements are not readable");
            }
        }
        Looked {
            galaxy: stamp,
            found,
        }
    }
}

/// Galaxy's database changes all the time; this only does when a list did.
fn content(set: &AchievementSet) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hash = DefaultHasher::new();
    for a in &set.items {
        (&a.key, &a.name, a.unlocked, a.unlocked_at).hash(&mut hash);
        a.rarity.map(|share| share.round() as i32).hash(&mut hash);
    }
    format!("{:016x}", hash.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    use bohca_core::achievements::Progress;

    const DAY: i64 = 24 * 3600;

    fn copy(source: Source, namespace: Option<&str>, last_played: Option<i64>) -> Copy {
        Copy {
            id: "copy".into(),
            source,
            source_id: "1".into(),
            played: None,
            title: "Fixture".into(),
            namespace: namespace.map(Into::into),
            last_played,
            console: None,
        }
    }

    fn known(total: u32, read_at: i64) -> KnownSet {
        KnownSet {
            origin: Origin::EpicStore,
            language: "en".into(),
            stamp: String::new(),
            read_at,
            rarity_at: None,
            progress: Progress { unlocked: 0, total },
        }
    }

    #[test]
    fn a_list_is_read_again_after_playing_with_time_or_in_another_language() {
        let now = 100 * DAY;
        let due = |played, set: Option<&KnownSet>, language| {
            is_due(&copy(Source::Epic, None, played), set, language, now)
        };
        assert!(due(None, None, Language::English));
        assert!(!due(None, Some(&known(5, now - DAY)), Language::English));
        assert!(!due(
            Some(now - 2 * DAY),
            Some(&known(5, now - DAY)),
            Language::English
        ));
        assert!(due(
            Some(now),
            Some(&known(5, now - DAY)),
            Language::English
        ));
        assert!(due(None, Some(&known(5, now - 8 * DAY)), Language::English));
        assert!(!due(
            None,
            Some(&known(0, now - 8 * DAY)),
            Language::English
        ));
        assert!(due(
            None,
            Some(&known(0, now - 31 * DAY)),
            Language::English
        ));
        assert!(due(None, Some(&known(5, now - DAY)), Language::Turkish));
    }

    #[test]
    fn stores_are_only_asked_with_a_connected_account() {
        let nobody = People::default();
        let both = People {
            epic: Some("a".into()),
            gog: Some(("7".into(), "Name".into())),
        };
        let epic = copy(Source::Epic, Some("space"), None);
        let gog = copy(Source::Gog, None, None);
        let ask = |people: &People, copy: &Copy| people.question(copy, None, Language::English, 0);
        assert_eq!(ask(&nobody, &epic), None);
        assert_eq!(ask(&nobody, &gog), None);
        assert!(matches!(ask(&both, &epic), Some(Question::Epic { .. })));
        assert!(matches!(ask(&both, &gog), Some(Question::Gog { .. })));
        assert_eq!(ask(&both, &copy(Source::Epic, None, None)), None);
        assert_eq!(ask(&both, &copy(Source::Xbox, None, None)), None);
    }

    #[test]
    fn a_console_game_is_only_read_again_when_its_file_changed() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("a.gb");
        std::fs::write(&file, "abc")?;
        let first = of_file(Platform::GameBoy, &file, None);
        assert_eq!(sum_in(&first), Some("900150983cd24fb0d6963f7d28e17f72"));
        // What is known is believed as long as the file looks the same.
        let marked = first.replace("9001", "0000");
        assert_eq!(
            of_file(Platform::GameBoy, &file, Some(marked.clone())),
            marked
        );
        std::fs::write(&file, "abcd")?;
        let next = of_file(Platform::GameBoy, &file, Some(marked));
        assert!(sum_in(&next).is_some() && !next.contains("0000501509"));
        // Without a sum the name has to do.
        let packed = of_file(Platform::GameBoy, &dir.path().join("a.7z"), None);
        assert_eq!(sum_in(&packed), None);
        let question = Question::Retro {
            key: "private".into(),
            platform: Platform::GameBoy,
            file,
            before: None,
        };
        assert!(!question.name().contains("private"));
        Ok(())
    }

    #[test]
    fn one_store_without_an_answer_does_not_stop_the_others() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut db = Database::open(&dir.path().join("a.db"))?;
        let mut all = Achievements::new(dir.path().join("lists"));
        let silent = |question: &str| Asked {
            source: Source::Gog,
            question: question.into(),
            answer: Err(anyhow::anyhow!("private")),
        };
        // One game without an answer says nothing about the store.
        assert!(!all.answered(&mut db, silent("a"))?);
        assert!(all.trouble.is_empty());
        let shares = Asked {
            source: Source::Gog,
            question: "b".into(),
            answer: Ok(Answer::Shares {
                copy: "none".into(),
                shares: HashMap::new(),
            }),
        };
        all.answered(&mut db, shares)?;
        for question in ["c", "d", "e"] {
            all.answered(&mut db, silent(question))?;
        }
        assert!(all.trouble.is_empty());
        all.answered(&mut db, silent("f"))?;
        assert_eq!(all.trouble.len(), 1);
        assert_eq!(all.failed.len(), 5);
        let shown = all.with_trouble(&Accounts::new(dir.path().join("auth")));
        let error =
            |source| (shown.iter().find(|a| a.source == source)).and_then(|a| a.error.as_deref());
        assert_eq!(error(Source::Gog), Some("private"));
        assert_eq!(error(Source::Epic), None);
        assert_eq!(error(Source::Xbox), None);
        Ok(())
    }
}
