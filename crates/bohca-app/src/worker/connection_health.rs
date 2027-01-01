use super::*;
use bohca_core::{i18n::language, t};
use bohca_metadata::shops::Shops;

const MAX_CONCURRENT_CHECKS: usize = 3;
const ACTIVE_SECONDS: i64 = 15 * 60;
const HLTB_SECONDS: i64 = 6 * 60 * 60;

pub(super) enum Request<'a> {
    Automatic,
    Manual(Option<&'a str>),
}
struct Pending {
    generation: u64,
    invalidated: bool,
    cancel: Arc<AtomicBool>,
}
#[derive(Default)]
struct Schedule {
    failures: u8,
    next_check: i64,
}
/// Session-only scheduling; a saved credential never counts as verified access.
#[derive(Default)]
pub(super) struct State {
    pending: HashMap<String, Pending>,
    schedule: HashMap<String, Schedule>,
    results: HashMap<String, ConnectionHealth>,
    requested: HashSet<String>,
}
impl State {
    pub(super) fn results(&self) -> &HashMap<String, ConnectionHealth> {
        &self.results
    }
    pub(super) fn has_requested(&self) -> bool {
        !self.requested.is_empty()
    }
    pub(super) fn invalidate(&mut self, id: &str) {
        if let Some(pending) = self.pending.get_mut(id) {
            pending.invalidated = true;
            pending.cancel.store(true, Ordering::Relaxed);
        }
        self.results.remove(id);
        self.schedule.remove(id);
        self.requested.insert(id.into());
    }
    pub(super) fn suspend(&mut self) {
        for pending in self.pending.values_mut() {
            pending.invalidated = true;
            pending.cancel.store(true, Ordering::Relaxed);
        }
        self.schedule.clear();
        self.results.clear();
        self.requested.clear();
    }
    pub(super) fn owns(&self, id: &str, generation: u64) -> bool {
        self.pending
            .get(id)
            .is_some_and(|p| p.generation == generation)
    }
    pub(super) fn finish(&mut self, health: &mut ConnectionHealth, generation: u64) -> bool {
        if !self.owns(&health.id, generation) {
            return false;
        }
        if self
            .pending
            .remove(&health.id)
            .is_some_and(|p| p.invalidated)
        {
            return false;
        }
        self.record(health);
        true
    }
    /// A successful inventory operation also proves the saved connection works.
    pub(super) fn observe(&mut self, mut health: ConnectionHealth) {
        self.invalidate(&health.id);
        self.requested.remove(&health.id);
        self.record(&mut health);
    }
    fn record(&mut self, health: &mut ConnectionHealth) {
        let schedule = self.schedule.entry(health.id.clone()).or_default();
        match health.status {
            ConnectionStatus::Active => {
                schedule.failures = 0;
                schedule.next_check = health.checked_at + active_seconds(&health.id);
            }
            ConnectionStatus::Unavailable => {
                schedule.failures = schedule.failures.saturating_add(1);
                let delay = retry_seconds(schedule.failures);
                schedule.next_check = health.checked_at + delay;
                health.message.push_str(&t!(
                    "worker.automatic_retry_in_min_you_can",
                    delay = delay / 60
                ));
            }
            ConnectionStatus::NeedsLogin | ConnectionStatus::Unchecked => {
                // Rejected/incomplete credentials cannot improve by repeating them.
                schedule.next_check = i64::MAX;
            }
            ConnectionStatus::Checking | ConnectionStatus::Offline => {
                schedule.next_check = health.checked_at + 60;
            }
        }
        self.results.insert(health.id.clone(), health.clone());
    }
    fn due(&self, id: &str, time: i64) -> bool {
        !self.pending.contains_key(id)
            && (self.requested.contains(id)
                || self.schedule.get(id).is_none_or(|s| time >= s.next_check))
    }
}
fn active_seconds(id: &str) -> i64 {
    if id == "hltb" {
        HLTB_SECONDS
    } else {
        ACTIVE_SECONDS
    }
}
fn retry_seconds(failures: u8) -> i64 {
    match failures {
        0 | 1 => 60,
        2 => 2 * 60,
        3 => 5 * 60,
        4 => 15 * 60,
        _ => 30 * 60,
    }
}

enum Probe {
    Hltb,
    Sgdb(String),
    Igdb(String, String),
    Steam(String, String),
    Itch(String),
    Retro(String, String),
    PastPrices(String),
    Account(Source, PathBuf, String),
    Configuration(&'static str),
    SecretUnavailable,
}
type NamedProbe = (String, String, Option<Source>, Probe);
fn key_probe(
    probes: &mut Vec<NamedProbe>,
    id: &str,
    label: &str,
    source: Option<Source>,
    probe: Result<Option<Probe>>,
) {
    let probe = match probe {
        Ok(Some(probe)) => probe,
        Ok(None) => return,
        Err(_) => Probe::SecretUnavailable,
    };
    probes.push((id.into(), label.into(), source, probe));
}
pub(super) fn start(
    config: (&DataPaths, &Settings),
    db: &Database,
    tasks: &mut JoinSet<Task>,
    scans: &mut HashMap<Source, Arc<AtomicBool>>,
    resources: (&Providers, &SyncSender<Event>, &super::Wakeup),
    state: &mut State,
    request: Request<'_>,
) -> Result<()> {
    let (paths, settings) = config;
    let (client, events, ctx) = resources;
    if settings.offline {
        state.suspend();
        return Ok(());
    }
    let mut probes = Vec::new();
    key_probe(
        &mut probes,
        "steamgriddb",
        "SteamGridDB",
        None,
        platform::read_secret("steamgriddb").map(|v| v.map(Probe::Sgdb)),
    );
    let igdb = platform::read_secret("igdb_client_id").and_then(|id| {
        platform::read_secret("igdb_token").map(|token| match (id, token) {
            (Some(id), Some(token)) if !id.trim().is_empty() && !token.trim().is_empty() => {
                Some(Probe::Igdb(id, token))
            }
            (None, None) => None,
            _ => Some(Probe::Configuration(t!(
                "worker.add_both_the_igdb_client_id"
            ))),
        })
    });
    key_probe(&mut probes, "igdb", "IGDB", None, igdb);
    key_probe(
        &mut probes,
        "steam_key",
        "Steam API",
        Some(Source::Steam),
        platform::read_secret("steam_key").map(|v| {
            v.map(|key| {
                if settings.steam_id.len() == 17
                    && settings.steam_id.bytes().all(|b| b.is_ascii_digit())
                {
                    Probe::Steam(key, settings.steam_id.clone())
                } else {
                    Probe::Configuration(t!("worker.add_your_steamid64_in_metadata_keys"))
                }
            })
        }),
    );
    key_probe(
        &mut probes,
        "itch_key",
        "itch.io",
        Some(Source::Itch),
        platform::read_secret("itch_key").map(|v| v.map(Probe::Itch)),
    );
    key_probe(
        &mut probes,
        "retro_key",
        "RetroAchievements",
        None,
        platform::read_secret("retro_key").map(|v| {
            v.map(|key| {
                if settings.retro_name.is_empty() {
                    Probe::Configuration(t!("worker.add_your_retro_achievements_name"))
                } else {
                    Probe::Retro(key, settings.retro_name.clone())
                }
            })
        }),
    );
    key_probe(
        &mut probes,
        "itad_key",
        "IsThereAnyDeal",
        None,
        platform::read_secret("itad_key").map(|v| v.map(Probe::PastPrices)),
    );
    for account in db.store_accounts()? {
        if matches!(
            account.source,
            // Xbox is left out: Microsoft's store sign-in ends with its window, so there is
            // nothing kept that could be checked, only the last look at the library.
            Source::Epic | Source::Gog | Source::Amazon
        ) && account.state != AccountState::NotConnected
        {
            probes.push((
                account.source.key().into(),
                account.source.name().into(),
                Some(account.source),
                Probe::Account(
                    account.source,
                    paths.root.join("auth").join(account.source.key()),
                    account.account_key,
                ),
            ));
        }
    }
    if settings.automatic_hltb
        || matches!(request, Request::Manual(None | Some("hltb")))
        || state.requested.contains("hltb")
    {
        probes.push(("hltb".into(), "HowLongToBeat".into(), None, Probe::Hltb));
    }
    if let Request::Manual(only) = request {
        for (id, _, _, _) in &probes {
            if only.is_none_or(|wanted| wanted == id) {
                state.requested.insert(id.clone());
            }
        }
    }
    // Removed credentials must not leave a permanent pending request.
    state
        .requested
        .retain(|id| probes.iter().any(|p| p.0 == *id));
    let time = now();
    for (id, label, source, probe) in probes {
        if state.pending.len() >= MAX_CONCURRENT_CHECKS {
            break;
        }
        if !state.due(&id, time)
            || (!settings.check_connections_on_start && !state.requested.contains(&id))
        {
            continue;
        }
        let guarded = matches!(probe, Probe::Account(..));
        if guarded && source.is_some_and(|s| scans.contains_key(&s)) {
            continue;
        }
        let mut health = ConnectionHealth {
            id: id.clone(),
            source,
            label,
            status: ConnectionStatus::Checking,
            message: t!("worker.verifying_access_in_the_background").into(),
            checked_at: time,
        };
        state.requested.remove(&id);
        if let Probe::Configuration(message) = probe {
            health.status = ConnectionStatus::Unchecked;
            health.message = message.into();
            state.record(&mut health);
            emit(events, ctx, Event::ConnectionHealth(health));
            continue;
        }
        emit(events, ctx, Event::ConnectionHealth(health.clone()));
        let generation = Uuid::new_v4().as_u128() as u64;
        let cancel = Arc::new(AtomicBool::new(false));
        state.pending.insert(
            id,
            Pending {
                generation,
                invalidated: false,
                cancel: cancel.clone(),
            },
        );
        if guarded && let Some(source) = source {
            scans.insert(source, cancel.clone());
            emit(events, ctx, Event::AccountActivity { source, busy: true });
        }
        let client = client.clone();
        tasks.spawn(async move {
            let result = match probe {
                Probe::Account(source, path, expected) => {
                    let token = cancel.clone();
                    let mut task = tokio::task::spawn_blocking(move || {
                        let identity = match source {
                            Source::Epic => bohca_connectors::epic::probe(path, token)?,
                            Source::Gog => bohca_connectors::accounts::probe_gog(path, token)?,
                            _ => bohca_connectors::native_accounts::connect(source, path, false, token)?,
                        };
                        ensure!(expected == identity.id || expected.ends_with(&format!(":{}", identity.id)), AccountFailure::Expired);
                        Ok(())
                    });
                    match tokio::time::timeout(Duration::from_secs(45), &mut task).await {
                        Ok(result) => result.context(t!("worker.connection_check_worker_stopped")).and_then(|r| r),
                        Err(_) => {
                            cancel.store(true, Ordering::Relaxed);
                            // Keep the provider guard until its cooperative worker has stopped.
                            let _ = task.await;
                            Err(AccountFailure::Unavailable.into())
                        }
                    }
                }
                other => {
                    let check = async {
                        match other {
                            Probe::Hltb => client.search_hltb("Portal 2").await.map(|_| ()),
                            Probe::Sgdb(key) => client.search_sgdb(&key, "Portal").await.map(|_| ()),
                            Probe::Igdb(id, token) => client.search_igdb(&id, &token, "Portal").await.map(|_| ()),
                            Probe::Steam(key, id) => client.check_steam_key(&key, &id).await,
                            Probe::Itch(key) => client.check_itch_key(&key).await,
                            Probe::Retro(key, name) => client.check_retro_key(&key, &name).await,
                            Probe::PastPrices(key) => match Shops::new("US", language()) {
                                Ok(shops) => shops.check_past_key(&key).await,
                                Err(error) => Err(error),
                            },
                            Probe::SecretUnavailable => Err(anyhow::anyhow!(t!("worker.saved_credential_is_unavailable"))),
                            Probe::Configuration(_) | Probe::Account(..) => {
                                Err(anyhow::anyhow!(t!("worker.connection_check_is_unavailable")))
                            }
                        }
                    };
                    tokio::select! {
                        result = tokio::time::timeout(Duration::from_secs(40),check) => result.unwrap_or_else(|_| Err(AccountFailure::Unavailable.into())),
                        _ = cancelled(&cancel) => Err(AccountFailure::Cancelled.into()),
                    }
                }
            };
            health.checked_at = now();
            match result {
                Ok(()) => {
                    health.status = ConnectionStatus::Active;
                    health.message = t!("worker.access_verified_online_background").into();
                }
                Err(error) => {
                    let rejected = error.downcast_ref::<bohca_metadata::AuthorizationError>().is_some()
                        || matches!(error.downcast_ref::<AccountFailure>(), Some(AccountFailure::Expired));
                    health.status = if rejected { ConnectionStatus::NeedsLogin } else { ConnectionStatus::Unavailable };
                    health.message = if rejected {
                        t!("worker.authorization_expired_or_was_rejected").into()
                    } else {
                        // Provider errors may contain request URLs: never echo them into UI/logs.
                        t!("worker.the_service_could_not_be_reached").into()
                    };
                }
            }
            Task::Connection { health, guarded, generation }
        });
    }
    Ok(())
}
async fn cancelled(cancel: &AtomicBool) {
    while !cancel.load(Ordering::Relaxed) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn health(status: ConnectionStatus, time: i64) -> ConnectionHealth {
        ConnectionHealth {
            id: "igdb".into(),
            source: None,
            label: "IGDB".into(),
            status,
            message: String::new(),
            checked_at: time,
        }
    }
    #[test]
    fn rejected_credentials_wait_for_change_but_service_failures_back_off() {
        let mut state = State::default();
        state.record(&mut health(ConnectionStatus::NeedsLogin, 100));
        assert!(!state.due("igdb", 1_000_000));
        state.invalidate("igdb");
        assert!(state.due("igdb", 100));
        state.requested.clear();
        state.record(&mut health(ConnectionStatus::Unavailable, 100));
        assert!(!state.due("igdb", 159));
        assert!(state.due("igdb", 160));
        state.record(&mut health(ConnectionStatus::Unavailable, 200));
        assert!(!state.due("igdb", 319));
        assert!(state.due("igdb", 320));
        state.record(&mut health(ConnectionStatus::Active, 400));
        assert_eq!(state.schedule["igdb"].failures, 0);
        assert!(!state.due("igdb", 1299));
        assert!(state.due("igdb", 1300));
    }
    #[test]
    fn changed_keys_never_overlap_or_publish_old_results() {
        let mut state = State::default();
        let cancel = Arc::new(AtomicBool::new(false));
        state.pending.insert(
            "igdb".into(),
            Pending {
                generation: 7,
                invalidated: false,
                cancel: cancel.clone(),
            },
        );
        state.invalidate("igdb");
        assert!(cancel.load(Ordering::Relaxed));
        assert!(!state.due("igdb", 100));
        assert!(!state.finish(&mut health(ConnectionStatus::Active, 100), 6));
        assert!(state.owns("igdb", 7));
        assert!(!state.finish(&mut health(ConnectionStatus::Active, 100), 7));
        assert!(state.results.is_empty());
        assert!(state.due("igdb", 100));
    }
    #[test]
    fn hltb_checks_are_reused_and_offline_invalidates_in_flight_work() {
        let mut state = State::default();
        let mut h = health(ConnectionStatus::Active, 100);
        h.id = "hltb".into();
        state.record(&mut h);
        assert!(!state.due("hltb", 100 + 900));
        assert!(state.due("hltb", 100 + 21600));
        state.pending.insert(
            "hltb".into(),
            Pending {
                generation: 8,
                invalidated: false,
                cancel: Arc::new(AtomicBool::new(false)),
            },
        );
        state.suspend();
        assert!(!state.finish(&mut h, 8));
        assert!(state.results.is_empty());
    }
}
