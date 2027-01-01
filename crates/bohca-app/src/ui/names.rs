//! The words people read for the short codes kept in the library.

use bohca_core::{Job, Source, i18n, t};

/// Where a task or a store stands. An unknown code is shown as it is.
pub(crate) fn state_name(state: &str) -> &str {
    match state {
        "failed" => t!("names.failed"),
        "pending" => t!("names.pending"),
        "running" => t!("names.running"),
        "completed" => t!("names.completed"),
        "cancelled" => t!("names.cancelled"),
        "partial" => t!("names.partial"),
        "stale" => t!("names.stale"),
        "complete" => t!("names.complete"),
        "interrupted" => t!("names.interrupted"),
        "untracked" => t!("names.untracked"),
        other => other,
    }
}

/// Which part of a store a synchronization covered.
pub(super) fn scope_name(scope: &str) -> &str {
    match scope {
        "Local" => t!("names.local"),
        "Account" => t!("names.account"),
        "CachedAccount" => t!("names.cached_account"),
        "ImportedAccount" => t!("names.imported_account"),
        other => other,
    }
}

/// What was decided about two games that may be one.
pub(super) fn decision_name(decision: Option<&str>) -> &str {
    match decision {
        None => t!("names.unreviewed"),
        Some("rejected") => t!("names.rejected"),
        Some("later") => t!("names.later"),
        Some(other) => other,
    }
}

pub(super) fn provider_name(provider: &str) -> &str {
    match provider {
        "steamgriddb" => "SteamGridDB",
        "igdb" => "IGDB",
        "libretro" => "libretro",
        "hltb" => "HowLongToBeat",
        "playnite" => "Playnite",
        "information" => t!("names.information"),
        "artwork" => t!("names.artwork"),
        other => match Source::parse(other) {
            Ok(source) => source.name(),
            Err(_) => other,
        },
    }
}

/// A detail of a game that people edit or a synchronization changed.
pub(super) fn field_name(field: &str) -> &str {
    match field {
        "genres" => t!("names.genres"),
        "platforms" => t!("names.platforms"),
        "developers" => t!("names.developers"),
        "publishers" => t!("names.publishers"),
        "release_date" => t!("names.release_date"),
        "rating" => t!("names.rating"),
        "trailer_url" => t!("names.trailer_url"),
        "catalog_title" => t!("names.catalog_title"),
        "installation_path" => t!("names.installation_path"),
        "source_executable" => t!("names.source_executable"),
        "source_launch_target" => t!("names.source_launch_target"),
        "source_playtime_seconds" => t!("names.source_playtime_seconds"),
        "owned" => t!("names.owned"),
        "subscription" => t!("names.subscription"),
        other => other,
    }
}

/// What a task last reported.
pub(super) fn job_message(job: &Job) -> Option<String> {
    let message = job.error.as_deref()?;
    // The database notes a later success in front of the earlier failure.
    let resolved = message
        .strip_prefix("Resolved by ")
        .and_then(|rest| rest.split_once(". Previous failure: "));
    Some(match resolved {
        Some((provider, error)) => t!(
            "settings.resolved_by",
            provider = provider_name(provider),
            error = i18n::retell(error)
        ),
        None => message.to_owned(),
    })
}

/// What a task is about and where it stands.
pub(super) fn job_line(job: &Job) -> String {
    // Only artwork comes in kinds; the others look for texts or times.
    let kind = (!matches!(job.provider.as_str(), "information" | "igdb" | "hltb"))
        .then(|| job.asset_kind.label());
    [
        Some(provider_name(&job.provider)),
        kind,
        Some(state_name(&job.state)),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ")
}
