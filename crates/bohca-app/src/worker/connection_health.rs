use super::*;
enum Probe {
    Hltb,
    Sgdb(String),
    Igdb(Option<String>, Option<String>),
    Steam(String, String),
    Itch(String),
    Account(Source, PathBuf, String),
}
pub(super) fn start(
    config: (&DataPaths, &Settings),
    db: &Database,
    tasks: &mut JoinSet<Task>,
    scans: &mut HashMap<Source, Arc<AtomicBool>>,
    resources: (&Providers, &SyncSender<Event>, &egui::Context),
    pending: &mut HashMap<String, u64>,
    only: Option<&str>,
) -> Result<()> {
    let (paths, settings) = config;
    let (client, events, ctx) = resources;
    let mut probes = Vec::new();
    probes.push(("hltb".into(), "HowLongToBeat".into(), None, Probe::Hltb));
    if let Some(key) = platform::read_secret("steamgriddb")? {
        probes.push((
            "steamgriddb".to_owned(),
            "SteamGridDB".to_owned(),
            None,
            Probe::Sgdb(key),
        ));
    }
    let id = platform::read_secret("igdb_client_id")?;
    let token = platform::read_secret("igdb_token")?;
    if id.is_some() || token.is_some() {
        probes.push(("igdb".into(), "IGDB".into(), None, Probe::Igdb(id, token)));
    }
    if let Some(key) = platform::read_secret("steam_key")? {
        probes.push((
            "steam_key".into(),
            "Steam API".into(),
            Some(Source::Steam),
            Probe::Steam(key, settings.steam_id.clone()),
        ));
    }
    if let Some(key) = platform::read_secret("itch_key")? {
        probes.push((
            "itch_key".into(),
            "itch.io".into(),
            Some(Source::Itch),
            Probe::Itch(key),
        ));
    }
    for account in db.store_accounts()? {
        if matches!(
            account.source,
            Source::Epic | Source::Gog | Source::Xbox | Source::Amazon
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
    for (id, label, source, probe) in probes {
        if only.is_some_and(|key| key != id) || pending.contains_key(&id) {
            continue;
        }
        let guarded = matches!(probe, Probe::Account(..));
        if guarded && source.is_some_and(|s| scans.contains_key(&s)) {
            continue;
        }
        let health = ConnectionHealth {
            id: id.clone(),
            source,
            label,
            status: if settings.offline {
                ConnectionStatus::Offline
            } else {
                ConnectionStatus::Checking
            },
            message: if settings.offline {
                "Offline mode; no online check performed".into()
            } else {
                "Checking saved connection; no sign-in window will open".into()
            },
            checked_at: now(),
        };
        emit(events, ctx, Event::ConnectionHealth(health.clone()));
        if settings.offline {
            continue;
        }
        let generation = Uuid::new_v4().as_u128() as u64;
        pending.insert(id, generation);
        let cancel = Arc::new(AtomicBool::new(false));
        if guarded && let Some(source) = source {
            scans.insert(source, cancel.clone());
            emit(events, ctx, Event::AccountActivity { source, busy: true });
        }
        let client = client.clone();
        tasks.spawn(async move {
            let mut health=health;
            let result=match probe {
                Probe::Hltb=>client.search_hltb("Portal 2").await.map(|_|()),
                Probe::Sgdb(key)=>client.search_sgdb(&key,"Portal").await.map(|_|()),
                Probe::Igdb(Some(id),Some(token))=>client.search_igdb(&id,&token,"Portal").await.map(|_|()),
                Probe::Igdb(..)=>Err(anyhow::anyhow!("Save both IGDB Client ID and access token before checking access")),
                Probe::Steam(key,id)=>client.check_steam_key(&key,&id).await,
                Probe::Itch(key)=>client.check_itch_key(&key).await,
                Probe::Account(source,path,expected)=>{
                    let token=cancel.clone();
                    let task=tokio::task::spawn_blocking(move || {
                        let identity=match source {
                            Source::Epic=>bohca_connectors::epic::probe(path,token)?,
                            Source::Gog=>bohca_connectors::accounts::probe_gog(path,token)?,
                            _=>bohca_connectors::native_accounts::connect(source,path,false,token)?,
                        };
                        ensure!(expected==identity.id || expected.ends_with(&format!(":{}",identity.id)),"Saved identity changed; reconnect explicitly");
                        Ok(())
                    });
                    match tokio::time::timeout(Duration::from_secs(45),task).await {
                        Ok(result)=>result.context("Connection check worker stopped").and_then(|r|r),
                        Err(_)=>{cancel.store(true,Ordering::Relaxed);Err(AccountFailure::Unavailable.into())},
                    }
                }
            };
            health.checked_at=now();
            match result {
                Ok(())=>{health.status=ConnectionStatus::Active;health.message="Active · verified online in this session".into();},
                Err(e)=>{
                    let rejected=e.downcast_ref::<bohca_metadata::AuthorizationError>().is_some() || matches!(e.downcast_ref::<AccountFailure>(),Some(AccountFailure::Expired));
                    health.status=if rejected {ConnectionStatus::NeedsLogin} else {ConnectionStatus::Unavailable};
                    health.message=if rejected {"Saved authorization was rejected or has expired. Reconnect or update the key; your library is retained.".into()} else {format!("Check could not complete: {e:#}. Retry; this does not prove the connection was lost.")};
                }
            }
            Task::Connection{health,guarded,generation}
        });
    }
    Ok(())
}
