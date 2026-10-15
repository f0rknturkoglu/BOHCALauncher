# Database contract (schema v3)

SQLite uses application_id 0x424F4843, user_version 3, foreign keys,
trusted_schema=OFF, WAL and synchronous=NORMAL. One background owner holds an
exclusive OS lock on <database>.lock before opening/recovering SQLite. The
five-second busy timeout and ownership rules from 0.2 are preserved.

## Migration and recovery

Fresh databases create schema 3 transactionally. Schema 2 upgrades first create
a consistent before-schema-3-<uuid>.sqlite3 recovery backup, then atomically add
the v3 columns/tables/indexes. Schema 1 still upgrades its jobs table through v2
(with its before-schema-2 backup), then upgrades through v3. Each step updates
user_version in its own transaction; restarting a completed migration does not
reapply it. Future/unrelated schemas are rejected.

Schema 1/2/3 backups are validated before restore. Restore first backs up the
current library, copies the selected backup to a private temporary database,
upgrades the copy, and restores it. The source backup is never modified. The
older 0.2 binary rejects a v3 library; return to an explicit pre-upgrade backup
if you need to use that binary. Credentials remain outside SQLite in WinCred.

## Existing data

games and catalog_entries retain their canonical/source IDs. Installations,
owned/subscription observations, metadata_values, user_overrides, external_ids,
all four artwork kinds, tags, favorites, sessions, launch profiles and asset jobs
retain their relationships. Schema 2 job kinds, selected URLs, retry state and
claim generations remain unchanged. Running work recovers as before.

launch_profiles gains source_available (default 1). A complete local observation
without the previously supplied source target disables that source profile,
preserving its ID/target/session references for history. A later positive target
reactivates the same profile. Partial observations do not disable it. User
profiles and preferred choices remain independent.

## Accurate synchronization

sync_runs gains unchanged and count_version. New runs use count_version=2;
legacy runs retain count_version=1 and changed continues to mean observed for
those rows. The old sync_changes rows remain intact. New summary rows distinguish
added, updated, unchanged and unavailable. No timestamps/last-seen refreshes are
counted as meaningful updates.

sync_fields contains an indexed, append-only field history: run/catalog ID,
change kind, field name and previous/current representations. It records title,
source playtime, installation path/presence, executable, source launch target,
and new positive owned/subscription observations. Launch arguments are compared
for correctness but their values are omitted from history. Source IDs remain
authoritative. A no-op rescan has zero updated records and no field entries.

Changes and reconciliation share one transaction. A run must match the source,
scope and running state before it accepts a snapshot. Local observations never
grant ownership. Account/CachedAccount observations never infer installation,
revoke ownership on omission, or clear installation records. Empty account
responses are rejected. Subscription observations remain separate from owned.

Only complete local scans can reconcile absent installations, excluding the
incremental manual/Windows-app picker workflows. Unavailable counts distinct
catalog records losing their last observed installation; a moved installation
remains installed and is an update. A record can have both changed fields and
become unavailable. Partial/failed scans never reconcile absence.

At least 10 proposed missing copies comprising at least half of current source
installations triggers a partial result with no removals. Sources allows an
explicitly confirmed fresh scan; its complete result may reconcile these copies.
This is separate from scan status and never removes catalog/entitlement data.

History loads the newest 100 runs. Field detail uses keyset pagination, 100 rows
per request. source/scope/run and field/run indexes bound those reads. Local,
Account and CachedAccount timestamps are derived separately from completed runs.

## Identity suggestions

identity_decisions stores an ordered pair of stable catalog IDs, rejected/later,
and decision time. Suggestions themselves are derived off the UI thread from
source titles and approved external IDs. Same-source/same-canonical pairs are
excluded. Rejecting a candidate persists across scans/restarts; clearing a
decision allows reconsideration. Indexed decision reads only fetch current
candidates. Limits are 100,000 inputs, 128 rows per bucket, 50,000 comparisons
and 5,000 reported candidates; truncation is explicit.

Confirmation reuses the existing merge transaction and identity_overrides.
Profiles, source mappings, sessions, favorite/tags and nonconflicting locked
metadata/artwork survive. Conflicting values remain in the old historical
canonical container. Split preserves catalog IDs and reassociates source profiles;
observed historical sessions remain on the original canonical record.

## Portability

JSON format remains bohca-library/version 1. identity_decisions is additive;
old exports without that table remain supported. Old launch-profile rows without
source_available default to available. Other existing row/column validation,
64 MiB / 500,000-row limits, no-clobber outputs and additive conflict handling
remain unchanged. Jobs, sync history, secrets and log contents are not exported.
Artwork files still need a separate copy. SQLite backups include all tables.
