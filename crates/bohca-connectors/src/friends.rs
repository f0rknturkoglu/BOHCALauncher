//! Friends at the stores that only tell the signed-in person: Xbox, Epic and GOG. Only asked
//! where the person switched it on. All of this is unofficial and may stop working when a store
//! changes. Passes and lists stay in memory.
use crate::{epic::friends as epic, native_accounts::friends as xbox};
use anyhow::{Context, Result, ensure};
use bohca_core::{
    AccountFailure, Source,
    friends::{Friend, store_name},
    i18n::Language,
    t,
};
use bohca_metadata::Told as _;
use serde_json::Value;
use std::{
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool},
    time::Duration,
};

mod gog;

const LARGEST: usize = 8 * 1024 * 1024;

/// The account of the library.
pub struct Account {
    /// Where its sign-in is.
    pub profile: PathBuf,
    pub id: String,
    pub label: String,
}

/// What lets BOHCA ask again without using the sign-in each time. Deliberately without `Debug`.
pub enum Session {
    Xbox(xbox::Pass),
    Epic(epic::Pass),
    Gog(gog::List),
}

impl Session {
    /// Uses the sign-in of the library. Nothing else may use it at the same time.
    pub async fn open(source: Source, account: Account, cancel: Arc<AtomicBool>) -> Result<Self> {
        match source {
            Source::Xbox => Ok(Self::Xbox(xbox::renew(account.profile, cancel).await?)),
            Source::Epic => Ok(Self::Epic(epic::renew(account, cancel).await?)),
            Source::Gog => {
                let list = tokio::task::spawn_blocking(move || gog::list(&account, cancel));
                Ok(Self::Gog(list.await.context(t!("friends.no_answer"))??))
            }
            _ => Err(AccountFailure::Unavailable.into()),
        }
    }

    /// Whether it can still be used. A store may end it earlier, which `read` tells as
    /// `AccountFailure::Expired`.
    pub fn is_fresh(&self) -> bool {
        match self {
            Self::Xbox(pass) => pass.is_fresh(),
            Self::Epic(pass) => pass.is_fresh(),
            Self::Gog(list) => list.is_fresh(),
        }
    }

    pub async fn read(&mut self, language: Language) -> Result<Vec<Friend>> {
        match self {
            Self::Xbox(pass) => xbox::read(pass, language).await,
            Self::Epic(pass) => pass.read().await,
            Self::Gog(list) => list.read().await,
        }
    }
}

pub(crate) fn client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .user_agent(concat!("BOHCA/", env!("CARGO_PKG_VERSION")))
        .build()?)
}

/// Errors never carry the address: it may name the person's friends.
pub(crate) async fn json(source: Source, request: reqwest::RequestBuilder) -> Result<Value> {
    let gone = || anyhow::Error::from(AccountFailure::Unavailable);
    let mut response = request.send_told().await.map_err(|_| gone())?;
    let status = response.status().as_u16();
    ensure!(status != 401, AccountFailure::Expired);
    if status == 403 {
        return Err(gone().context(t!("friends.not_told", store = store_name(source))));
    }
    if !response.status().is_success() {
        return Err(gone().context(t!("connectors.provider_http", status = status)));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| gone())? {
        ensure!(
            bytes.len() + chunk.len() <= LARGEST,
            AccountFailure::InvalidData
        );
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| AccountFailure::InvalidData.into())
}

/// A text that is there and not absurdly long.
pub(crate) fn text(value: Option<&Value>) -> Option<String> {
    let text = value.and_then(Value::as_str).map(str::trim);
    let text = text.filter(|text| !text.is_empty() && text.len() <= 1000);
    text.map(str::to_owned)
}
