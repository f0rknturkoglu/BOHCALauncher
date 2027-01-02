//! Small, persistent batches of missing metadata. No work is performed on the UI thread.
use super::*;

const MAX_BATCH: usize = 24;
const MAX_PENDING_PER_FIELD: usize = 12;
const REVISIT_AFTER: i64 = 7 * 24 * 60 * 60;
/// Since 2026-12-31, names are compared better and Steam's icons are known. What found nothing
/// before that, or was given up, is looked for once more.
pub(super) const RULES_SINCE: i64 = 1_798_729_700;

#[derive(Clone, Copy, Debug)]
pub(super) struct Options {
    /// Cover, information, icon and decorative artwork automation.
    pub enabled: bool,
    /// Completion estimates are independently configurable.
    pub hltb: bool,
    pub offline: bool,
    pub paused: bool,
    /// Explicit credential save only; periodic successful probes must not reset retries.
    pub retry_failed_before: Option<i64>,
    /// Nothing that ended without a result before this keeps a new search from starting.
    pub rules_since: i64,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Field {
    Cover,
    Information,
    Completion,
    Icon,
    Background,
    Logo,
}
impl Field {
    const ORDER: [Self; 6] = [
        Self::Cover,
        Self::Information,
        Self::Completion,
        Self::Icon,
        Self::Background,
        Self::Logo,
    ];
    fn task(self) -> (&'static str, ArtworkKind) {
        match self {
            Self::Cover => ("artwork", ArtworkKind::Grid),
            Self::Information => ("information", ArtworkKind::Grid),
            Self::Completion => ("hltb", ArtworkKind::Grid),
            Self::Icon => ("artwork", ArtworkKind::Icon),
            Self::Background => ("artwork", ArtworkKind::Hero),
            Self::Logo => ("artwork", ArtworkKind::Logo),
        }
    }
    fn job(job: &Job) -> Option<Self> {
        match job.provider.as_str() {
            "artwork" | "steamgriddb" => Some(match job.asset_kind {
                ArtworkKind::Grid => Self::Cover,
                ArtworkKind::Icon => Self::Icon,
                ArtworkKind::Hero => Self::Background,
                ArtworkKind::Logo => Self::Logo,
            }),
            "information" | "igdb" => Some(Self::Information),
            "hltb" => Some(Self::Completion),
            _ => None,
        }
    }
}

pub(super) fn queue(
    db: &mut Database,
    options: Options,
    health: &HashMap<String, ConnectionHealth>,
    timestamp: i64,
) -> Result<usize> {
    if options.offline || options.paused || (!options.enabled && !options.hltb) {
        return Ok(0);
    }
    // Read only this application's key. A broken optional credential must not
    // disable public Steam/GOG/HLTB fallbacks or pause the library actor.
    let sgdb = platform::read_secret("steamgriddb")
        .ok()
        .flatten()
        .is_some_and(|key| !key.trim().is_empty())
        && available(health.get("steamgriddb"));
    let library = db.library()?;
    let jobs = db.jobs()?;
    let placeholders = db.placeholder_metadata()?;
    let mut requests = plan(
        &library,
        &jobs,
        options,
        sgdb,
        available(health.get("hltb")),
        timestamp,
        &placeholders,
    );
    // The DB is authoritative even if a locked artwork path is absent.
    let mut checked = Vec::with_capacity(requests.len());
    for request in requests.drain(..) {
        if request.1 != "artwork" || !db.artwork_locked(&request.0, request.2)? {
            checked.push(request);
        }
    }
    db.enqueue_metadata_tasks(&checked)
}

fn available(health: Option<&ConnectionHealth>) -> bool {
    health.is_none_or(|status| status.status == ConnectionStatus::Active)
}

fn plan(
    library: &[Game],
    jobs: &[Job],
    options: Options,
    sgdb: bool,
    hltb_available: bool,
    timestamp: i64,
    placeholders: &HashMap<String, HashSet<String>>,
) -> Vec<(String, String, ArtworkKind)> {
    if options.offline || options.paused || (!options.enabled && !options.hltb) {
        return Vec::new();
    }
    let mut history: HashMap<(&str, Field), Vec<&Job>> = HashMap::new();
    let mut pending: HashMap<Field, usize> = HashMap::new();
    for job in jobs {
        if let Some(field) = Field::job(job) {
            history
                .entry((job.game_id.as_str(), field))
                .or_default()
                .push(job);
            if matches!(job.state.as_str(), "pending" | "running") {
                *pending.entry(field).or_default() += 1;
            }
        }
    }
    let mut games: Vec<_> = library.iter().collect();
    games.sort_by_key(|game| {
        (
            !game.installed(),
            !game.favorite,
            std::cmp::Reverse(game.last_played),
            game.sort_title.as_str(),
        )
    });
    let mut requests = Vec::with_capacity(MAX_BATCH);
    for game in games {
        let gog = game
            .records
            .iter()
            .any(|record| record.source == Source::Gog);
        let console = game.only_console().is_some();
        for field in Field::ORDER {
            if pending.get(&field).copied().unwrap_or_default() >= MAX_PENDING_PER_FIELD {
                continue;
            }
            if history
                .get(&(game.id.as_str(), field))
                .is_some_and(|history| {
                    history.iter().any(|job| {
                        let synthetic_completed = job.state == "completed"
                            && placeholders.get(&game.id).is_some_and(|fields| {
                                fields.contains(if field == Field::Information {
                                    "description"
                                } else {
                                    match field {
                                        Field::Cover => "artwork.grid",
                                        Field::Icon => "artwork.icon",
                                        Field::Background => "artwork.hero",
                                        Field::Logo => "artwork.logo",
                                        _ => "",
                                    }
                                })
                            });
                        let repaired_credentials = field != Field::Completion
                            && job.state == "failed"
                            && options
                                .retry_failed_before
                                .is_some_and(|changed| job.available_at < changed);
                        let old_rules = matches!(job.state.as_str(), "failed" | "cancelled")
                            && job.available_at < options.rules_since;
                        !synthetic_completed
                            && !repaired_credentials
                            && !old_rules
                            && suppress(job, timestamp)
                    })
                })
            {
                continue;
            }
            // Nobody plays a soundtrack, and it seldom has more than a cover.
            if game.is_extra() && !matches!(field, Field::Cover | Field::Information) {
                continue;
            }
            let (provider, kind) = field.task();
            let needed = if field == Field::Completion {
                options.hltb
                    && hltb_available
                    && game.completion_times.len() < CompletionStyle::ALL.len()
                    && !game.completion_times.iter().any(|time| {
                        time.source == "hltb"
                            && timestamp.saturating_sub(time.updated_at) < REVISIT_AFTER
                    })
            } else if !options.enabled {
                false
            } else if field == Field::Information {
                game.needs_information()
            } else {
                let provider_available = match kind {
                    // Steam's public search gives non-Steam titles a bounded fallback.
                    ArtworkKind::Grid => true,
                    // Steam also knows most games of the other stores by their name.
                    ArtworkKind::Icon | ArtworkKind::Hero => sgdb || gog || !console,
                    ArtworkKind::Logo => true,
                };
                provider_available
                    && !game.assets.iter().any(|asset| {
                        asset.kind == kind
                            && (asset.locked || (asset.path.is_file() && asset.thumbnail.is_file()))
                    })
            };
            if needed {
                requests.push((game.id.clone(), provider.into(), kind));
                *pending.entry(field).or_default() += 1;
                if requests.len() == MAX_BATCH {
                    return requests;
                }
            }
        }
    }
    requests
}

fn suppress(job: &Job, timestamp: i64) -> bool {
    // A failed direct-provider attempt does not suppress a new multi-provider
    // fallback. The smart task's own terminal history supplies its cooldown.
    if job.state == "failed" && matches!(job.provider.as_str(), "igdb" | "steamgriddb") {
        return false;
    }
    match job.state.as_str() {
        "pending" | "running" => true,
        "cancelled"
            if job
                .error
                .as_deref()
                .is_some_and(|error| error.starts_with("Resolved by ")) =>
        {
            timestamp.saturating_sub(job.available_at) < REVISIT_AFTER
        }
        "cancelled" => true,
        // available_at is persisted on enqueue and completion. Reuse it for
        // conservative cooldown across restarts; no schema or clock timer state needed.
        "completed" | "failed" => timestamp.saturating_sub(job.available_at) < REVISIT_AFTER,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(id: usize) -> Game {
        Game {
            id: id.to_string(),
            title: format!("Game {id}"),
            sort_title: format!("{id:04}"),
            favorite: false,
            tags: vec![],
            records: vec![],
            profiles: vec![],
            description: String::new(),
            artwork: None,
            thumbnail: None,
            observed_seconds: 0,
            idle_seconds: 0,
            last_played: None,
            title_locked: false,
            assets: vec![],
            metadata: Default::default(),
            metadata_locked: vec![],
            status: None,
            finished_on: None,
            notes: String::new(),
            completion_times: vec![],
            achievements: None,
        }
    }
    fn options() -> Options {
        Options {
            enabled: true,
            hltb: true,
            offline: false,
            paused: false,
            retry_failed_before: None,
            rules_since: 0,
        }
    }
    fn job(provider: &str, state: &str, timestamp: i64) -> Job {
        Job {
            id: 1,
            game_id: "0".into(),
            provider: provider.into(),
            state: state.into(),
            attempts: 0,
            error: None,
            available_at: timestamp,
            asset_kind: ArtworkKind::Grid,
            generation: 0,
            selected_url: None,
        }
    }
    #[test]
    fn what_is_counted_as_missing_is_what_is_looked_for() {
        use bohca_core::extras::GapCounts;
        let bare = game(0);
        let looked_for = plan(
            std::slice::from_ref(&bare),
            &[],
            options(),
            true,
            true,
            100,
            &HashMap::new(),
        );
        let gaps = bare.gaps();
        let counted = [
            gaps.cover,
            gaps.information,
            gaps.time,
            gaps.icon,
            gaps.background,
            gaps.logo,
        ];
        assert_eq!(
            counted.into_iter().filter(|gap| *gap).count(),
            looked_for.len()
        );

        let mut whole = game(1);
        whole.description = "A game about boxes".into();
        for field in ["genres", "developers", "publishers", "release_date"] {
            whole.metadata.insert(field.into(), "x".into());
        }
        whole.assets = ArtworkKind::ALL
            .into_iter()
            .map(|kind| ArtworkAsset {
                kind,
                path: "a".into(),
                thumbnail: "b".into(),
                locked: false,
            })
            .collect();
        whole.completion_times = vec![CompletionTime {
            style: CompletionStyle::MainStory,
            seconds: 3600,
            source: "manual".into(),
            source_url: None,
            confidence: "manual".into(),
            provided_by: "person".into(),
            updated_at: 1,
        }];
        assert!(!whole.gaps().any());
        let counts = GapCounts::of(&[bare, whole]);
        assert_eq!((counts.games, counts.covers, counts.times), (1, 1, 1));
    }
    #[test]
    fn bounded_batches_interleave_completion_and_never_duplicate_active_work() {
        let library = (0..100).map(game).collect::<Vec<_>>();
        let tasks = plan(&library, &[], options(), true, true, 100, &HashMap::new());
        assert_eq!(tasks.len(), MAX_BATCH);
        assert_eq!(tasks[0], ("0".into(), "artwork".into(), ArtworkKind::Grid));
        assert_eq!(tasks[1].1, "information");
        assert_eq!(tasks[2].1, "hltb");
        let active = vec![
            job("steamgriddb", "pending", 100),
            job("igdb", "running", 100),
        ];
        let tasks = plan(
            &library[..1],
            &active,
            options(),
            false,
            true,
            100,
            &HashMap::new(),
        );
        let wanted =
            |(_, provider, kind): &(String, String, ArtworkKind)| (provider.clone(), *kind);
        assert_eq!(
            tasks.iter().map(wanted).collect::<Vec<_>>(),
            [
                ("hltb".into(), ArtworkKind::Grid),
                ("artwork".into(), ArtworkKind::Icon),
                ("artwork".into(), ArtworkKind::Hero),
                ("artwork".into(), ArtworkKind::Logo),
            ]
        );
    }
    #[test]
    fn completed_partial_failed_and_cancelled_work_survive_restart_without_retry_storms() {
        for state in ["completed", "failed"] {
            let old = job("information", state, 100);
            assert!(suppress(&old, 100 + REVISIT_AFTER - 1));
            assert!(!suppress(&old, 100 + REVISIT_AFTER));
        }
        assert!(suppress(&job("hltb", "cancelled", 0), 10 * REVISIT_AFTER));
        let mut resolved = job("igdb", "cancelled", 100);
        resolved.error = Some("Resolved by Steam. Previous failure: expired key".into());
        assert!(!suppress(&resolved, 100 + REVISIT_AFTER));
    }
    #[test]
    fn pause_offline_and_independent_completion_preference_are_respected() {
        let library = vec![game(0)];
        for options in [
            Options {
                paused: true,
                ..options()
            },
            Options {
                offline: true,
                ..options()
            },
            Options {
                enabled: false,
                hltb: false,
                ..options()
            },
        ] {
            assert!(plan(&library, &[], options, true, true, 100, &HashMap::new()).is_empty());
        }
        let only_hltb = Options {
            enabled: false,
            ..options()
        };
        assert_eq!(
            plan(&library, &[], only_hltb, false, true, 100, &HashMap::new()),
            vec![("0".into(), "hltb".into(), ArtworkKind::Grid)]
        );
        assert!(plan(&library, &[], only_hltb, false, false, 100, &HashMap::new()).is_empty());
    }
    #[test]
    fn failed_direct_provider_and_synthetic_completion_allow_one_fallback_attempt() {
        let library = vec![game(0)];
        let old = job("igdb", "failed", 100);
        assert!(!suppress(&old, 100));
        let completed = vec![job("information", "completed", 100)];
        let placeholders = HashMap::from([("0".into(), HashSet::from(["description".into()]))]);
        let tasks = plan(
            &library,
            &completed,
            options(),
            false,
            true,
            101,
            &placeholders,
        );
        assert!(tasks.iter().any(|(_, purpose, _)| purpose == "information"));
        let failed = vec![job("information", "failed", 100)];
        let tasks = plan(
            &library,
            &failed,
            options(),
            false,
            true,
            101,
            &placeholders,
        );
        assert!(!tasks.iter().any(|(_, purpose, _)| purpose == "information"));
    }
    #[test]
    fn credential_repair_retries_older_metadata_failure_but_not_hltb_or_new_failures() {
        let library = vec![game(0)];
        let repaired = Options {
            retry_failed_before: Some(100),
            ..options()
        };
        let failures = [
            job("information", "failed", 99),
            job("hltb", "failed", 99),
            job("artwork", "failed", 101),
        ];
        let tasks = plan(
            &library,
            &failures,
            repaired,
            false,
            true,
            110,
            &HashMap::new(),
        );
        let grids: Vec<_> = (tasks.iter())
            .filter(|(_, _, kind)| *kind == ArtworkKind::Grid)
            .map(|(_, provider, _)| provider.as_str())
            .collect();
        assert_eq!(grids, ["information"]);
    }
    #[test]
    fn better_rules_look_once_more_for_what_was_not_found_or_given_up() {
        let library = vec![game(0)];
        let better = Options {
            rules_since: 100,
            ..options()
        };
        let asks = |jobs: &[Job]| {
            plan(&library, jobs, better, true, true, 110, &HashMap::new())
                .iter()
                .any(|(_, provider, _)| provider == "hltb")
        };
        assert!(asks(&[job("hltb", "failed", 99)]));
        assert!(asks(&[job("hltb", "cancelled", 99)]));
        assert!(!asks(&[job("hltb", "completed", 99)]));
        assert!(!asks(&[
            job("hltb", "cancelled", 99),
            job("hltb", "failed", 101)
        ]));
    }
}
