use super::*;
use std::collections::VecDeque;

pub(super) struct MatchRequest {
    pub game: String,
    pub title: String,
    pub provider: String,
    pub console: Option<bohca_core::emulation::Platform>,
}
pub(super) struct Plan {
    pub generation: String,
    pub pending: VecDeque<MatchRequest>,
    pub active: bool,
    pub handle: Option<AbortHandle>,
}
impl Drop for Plan {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            handle.abort();
        }
    }
}

pub(super) fn prepare(
    db: &mut Database,
    artwork: bool,
    information: bool,
) -> Result<(Plan, usize)> {
    let mut pending = VecDeque::new();
    let mut artwork_requests = Vec::new();
    let mut info_requests = Vec::new();
    let jobs = active_jobs(db)?;
    for game in db.library()? {
        for (provider, enabled) in [("steamgriddb", artwork), ("igdb", information)] {
            if !enabled {
                continue;
            }
            let known = db.external_id(&game.id, provider)?.is_some()
                || (provider == "steamgriddb"
                    && game.records.iter().any(|r| r.source == Source::Steam));
            if known {
                let requests = missing_requests(db, &game, provider, &jobs)?;
                if provider == "steamgriddb" {
                    artwork_requests.extend(requests);
                } else {
                    info_requests.extend(requests);
                }
            } else if game.title.len() <= 512 {
                pending.push_back(MatchRequest {
                    game: game.id.clone(),
                    title: game.title.clone(),
                    provider: provider.into(),
                    console: game.only_console(),
                });
            }
        }
    }
    let queued = db.enqueue_assets("steamgriddb", &artwork_requests)?
        + db.enqueue_assets("igdb", &info_requests)?;
    Ok((
        Plan {
            generation: Uuid::new_v4().to_string(),
            pending,
            active: false,
            handle: None,
        },
        queued,
    ))
}

pub(super) fn enqueue_missing(db: &mut Database, game: &Game, provider: &str) -> Result<usize> {
    let requests = missing_requests(db, game, provider, &active_jobs(db)?)?;
    db.enqueue_assets(provider, &requests)
}
fn active_jobs(db: &Database) -> Result<HashSet<(String, String, ArtworkKind)>> {
    Ok(db
        .jobs()?
        .into_iter()
        .filter(|j| matches!(j.state.as_str(), "pending" | "running"))
        .map(|j| (j.game_id, j.provider, j.asset_kind))
        .collect())
}
fn missing_requests(
    db: &Database,
    game: &Game,
    provider: &str,
    jobs: &HashSet<(String, String, ArtworkKind)>,
) -> Result<Vec<(String, ArtworkKind)>> {
    let kinds = if provider == "steamgriddb" {
        ArtworkKind::ALL.to_vec()
    } else {
        vec![ArtworkKind::Grid]
    };
    let mut requests = Vec::new();
    for kind in kinds {
        if jobs.contains(&(game.id.clone(), provider.into(), kind)) {
            continue;
        }
        if provider == "steamgriddb" {
            if db.artwork_locked(&game.id, kind)?
                || game
                    .assets
                    .iter()
                    .any(|a| a.kind == kind && a.path.is_file() && a.thumbnail.is_file())
            {
                continue;
            }
        } else if !game.needs_information() {
            continue;
        }
        requests.push((game.id.clone(), kind));
    }
    Ok(requests)
}

pub(super) fn unique_exact(title: &str, matches: &[ProviderMatch]) -> Option<u64> {
    fn normalized(s: &str) -> String {
        s.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    }
    let title = normalized(title);
    let exact: HashSet<_> = matches
        .iter()
        .filter(|m| normalized(&m.title) == title)
        .map(|m| m.id)
        .collect();
    if exact.len() == 1 {
        exact.into_iter().next()
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn whole_library_plan_uses_steam_ids_and_does_not_duplicate_pending_downloads() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut db = Database::open(&dir.path().join("library.db"))?;
        let run = db.begin_sync(Source::Steam, SnapshotScope::Local)?;
        db.apply_snapshot(
            run,
            &Snapshot {
                source: Source::Steam,
                scope: SnapshotScope::Local,
                complete: true,
                warnings: vec![],
                games: vec![DiscoveredGame {
                    source_id: "42".into(),
                    title: "Fixture".into(),
                    owned: false,
                    subscription: false,
                    identities: Default::default(),
                    install_path: Some(dir.path().into()),
                    executable: None,
                    launch: None,
                    imported_playtime_seconds: None,
                }],
            },
        )?;
        let (plan, queued) = prepare(&mut db, true, false)?;
        assert!(plan.pending.is_empty());
        assert_eq!(queued, 4);
        let (_, again) = prepare(&mut db, true, false)?;
        assert_eq!(again, 0);
        assert_eq!(db.jobs()?.len(), 4);
        let game = db.library()?.remove(0);
        db.set_user_rating(&game.id, Some(8))?;
        db.approve_identity(&game.id, "igdb", "123")?;
        let (_, info_queued) = prepare(&mut db, false, true)?;
        assert_eq!(
            info_queued, 1,
            "A personal score must not suppress missing IGDB information"
        );
        Ok(())
    }
    #[tokio::test]
    async fn cancelling_a_plan_aborts_its_waiting_request() {
        let task = tokio::spawn(std::future::pending::<()>());
        let plan = Plan {
            generation: "fixture".into(),
            pending: Default::default(),
            active: true,
            handle: Some(task.abort_handle()),
        };
        drop(plan);
        assert!(task.await.is_err_and(|error| error.is_cancelled()));
    }
    #[test]
    fn ambiguous_and_different_editions_are_never_picked() {
        let rows = vec![
            ProviderMatch {
                id: 1,
                title: "Example".into(),
                ..Default::default()
            },
            ProviderMatch {
                id: 2,
                title: "Example Deluxe".into(),
                ..Default::default()
            },
        ];
        assert_eq!(unique_exact("EXAMPLE", &rows), Some(1));
        assert_eq!(unique_exact("Example Remastered", &rows), None);
        let mut ambiguous = rows;
        ambiguous.push(ProviderMatch {
            id: 3,
            title: "Example".into(),
            ..Default::default()
        });
        assert_eq!(unique_exact("Example", &ambiguous), None);
    }
}
