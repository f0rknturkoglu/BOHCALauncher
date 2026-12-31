//! Achievements from stores that only tell them to the signed-in person: Xbox, EA and
//! Ubisoft Connect. The sign-in is separate from the library's, is only used for this, and
//! nothing is asked before the person made it. All of this is unofficial and may stop working
//! when a store changes; lists that were read before stay.
use super::*;
use bohca_core::{
    achievements::{Achievement, AchievementSet, Origin},
    i18n::Language,
    saves::title_key,
};
use bohca_platform_windows::page_session::{self, Visit};
use std::collections::HashMap;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

mod ea;
mod ubisoft;
pub(super) mod xbox;

/// The stores with such a sign-in.
pub const SOURCES: [Source; 3] = [Source::Xbox, Source::Ea, Source::Ubisoft];

/// A store copy whose achievements are wanted.
#[derive(Clone, Debug)]
pub struct Wanted {
    pub copy: String,
    pub source_id: String,
    pub title: String,
    /// What was told about the known list, to leave out what did not change.
    pub stamp: Option<String>,
}

#[derive(Debug)]
pub struct Found {
    pub copy: String,
    pub stamp: String,
    pub set: AchievementSet,
}

pub struct Answer {
    pub identity: Identity,
    pub found: Vec<Found>,
}

pub struct Question {
    pub source: Source,
    /// The folder for the browser profile of this sign-in.
    pub profile: PathBuf,
    /// Shows the store's sign-in page, otherwise the earlier sign-in is used.
    pub interactive: bool,
    /// The country of the Microsoft Store, in two letters.
    pub market: String,
    pub language: Language,
    pub now: i64,
    pub wanted: Vec<Wanted>,
}

/// What is kept in Windows' credential store. EA and Ubisoft keep their session in the
/// browser profile and have nothing to renew here.
#[derive(Serialize, Deserialize)]
struct Kept {
    id: String,
    label: String,
    #[serde(default)]
    refresh: String,
}

fn place(source: Source, profile: &std::path::Path) -> Result<String> {
    Ok(slot(source, profile)?.replacen("native_refresh_", "achievements_", 1))
}

fn kept(source: Source, profile: &std::path::Path) -> Result<Option<Kept>> {
    let Some(text) = platform::read_secret(&place(source, profile)?)? else {
        return Ok(None);
    };
    Ok(Some(
        serde_json::from_str(&text).map_err(|_| AccountFailure::InvalidData)?,
    ))
}

/// Who is signed in for achievements, without asking the store.
pub fn account(source: Source, profile: &std::path::Path) -> Result<Option<Identity>> {
    Ok(kept(source, profile)?.map(|kept| Identity {
        id: kept.id,
        label: kept.label,
    }))
}

pub fn sign_out(source: Source, profile: PathBuf, cancel: Arc<AtomicBool>) -> Result<()> {
    ensure!(
        SOURCES.contains(&source),
        t!("common.unsupported_native_account")
    );
    platform::remove_secret(&place(source, &profile)?)?;
    // Xbox shares its browser profile with the sign-in of the library, which stays.
    match source {
        Source::Ea => drop(page_session::run(
            &ea::SITE,
            profile,
            Visit::SignOut,
            cancel,
        )?),
        Source::Ubisoft => drop(page_session::run(
            &ubisoft::SITE,
            profile,
            Visit::SignOut,
            cancel,
        )?),
        _ => {}
    }
    Ok(())
}

pub fn ask(question: Question, cancel: Arc<AtomicBool>) -> Result<Answer> {
    let source = question.source;
    ensure!(
        SOURCES.contains(&source) && question.profile.is_absolute(),
        t!("common.unsupported_native_account")
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(1800), async {
            let client = Client {
                http: reqwest::Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .connect_timeout(Duration::from_secs(10))
                    .timeout(Duration::from_secs(30))
                    .user_agent(concat!("BOHCA/", env!("CARGO_PKG_VERSION")))
                    .build()?,
                cancel: cancel.clone(),
            };
            let before = if question.interactive {
                None
            } else {
                Some(kept(source, &question.profile)?.ok_or(AccountFailure::Expired)?)
            };
            let keep = |identity: &Identity, refresh: &str| -> Result<()> {
                validate(identity)?;
                if let Some(before) = &before {
                    ensure!(
                        before.id == identity.id,
                        t!("connectors.provider_identity_changed_reconnect")
                    );
                }
                ensure!(!cancel.load(Ordering::Relaxed), AccountFailure::Cancelled);
                platform::save_secret(
                    &place(source, &question.profile)?,
                    &serde_json::to_string(&Kept {
                        id: identity.id.clone(),
                        label: identity.label.clone(),
                        refresh: refresh.to_owned(),
                    })?,
                )
            };
            // The sign-in is kept as soon as it worked, whatever happens to the lists.
            match source {
                Source::Xbox => {
                    let saved = before.as_ref().map(|kept| Saved {
                        refresh: kept.refresh.clone(),
                        id: kept.id.clone(),
                        serial: String::new(),
                    });
                    let session =
                        super::xbox(&client, question.profile.clone(), saved.as_ref()).await?;
                    keep(&session.identity, &session.refresh)?;
                    let found = xbox::read(&client, &session, &question).await?;
                    Ok(Answer {
                        identity: session.identity,
                        found,
                    })
                }
                Source::Ea => {
                    let session = ea::session(&client, &question).await?;
                    keep(&session.identity, "")?;
                    let found = session.read(&client, &question).await?;
                    Ok(Answer {
                        identity: session.identity,
                        found,
                    })
                }
                _ => {
                    let session = ubisoft::session(&client, &question).await?;
                    keep(&session.identity, "")?;
                    let found = session.read(&client, &question).await?;
                    Ok(Answer {
                        identity: session.identity,
                        found,
                    })
                }
            }
        })
        .await
        .map_err(|_| AccountFailure::Unavailable)?
    })
}

impl Question {
    fn visit(&self) -> Visit {
        if self.interactive {
            Visit::SignIn
        } else {
            Visit::Quiet
        }
    }

    fn set(&self, wanted: &Wanted, origin: Origin, items: Vec<Achievement>) -> AchievementSet {
        AchievementSet {
            source: self.source,
            source_id: wanted.source_id.clone(),
            origin,
            read_at: self.now,
            items,
        }
    }
}

fn found(wanted: &Wanted, stamp: String, set: AchievementSet) -> Found {
    Found {
        copy: wanted.copy.clone(),
        stamp,
        set,
    }
}

/// One game that cannot be read does not spoil the others, but a lost sign-in or a stop does.
fn unless_over<T>(result: Result<T>) -> Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) => match error.downcast_ref::<AccountFailure>() {
            Some(AccountFailure::Expired | AccountFailure::Cancelled) => Err(error),
            _ => Ok(None),
        },
    }
}

/// Stores write "never" as the first day of the calendar.
fn moment(text: &str) -> Option<i64> {
    OffsetDateTime::parse(text, &Rfc3339)
        .ok()
        .map(OffsetDateTime::unix_timestamp)
        .filter(|time| *time > 0)
}

fn words(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.trim().to_owned(),
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    }
}

/// Between two questions about games.
async fn pause() {
    tokio::time::sleep(Duration::from_millis(250)).await;
}
