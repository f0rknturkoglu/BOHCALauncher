# Database contract (schema v2)

SQLite uses application_id `0x424F4843`, user_version 2, foreign_keys=ON,
trusted_schema=OFF, WAL and synchronous=NORMAL. It has one background owner,
a five-second busy timeout, explicit transactions and indexed foreign-key paths.
An exclusive OS lock on `<database path>.lock` is held for the connection's
lifetime, before schema access and restart recovery. A second BOHCA process
cannot reset another process's active sessions/jobs/sync operations. The empty
sidecar is retained; OS handle release, including crashes, releases the lock.
Unknown/future/unrelated databases are rejected. Fresh databases use schema v2.
Version 1 upgrades first take a consistent `before-schema-2-<uuid>.sqlite3`
recovery backup beside the database, then transactionally rebuild the jobs table.
IDs/state/errors/attempts survive; legacy jobs default to grid. Version 1 backups
are validated, copied to a temporary database and upgraded before restore; the
source backup remains unchanged. Restore also saves the current library first.

## Tables

- `games`: canonical UUID and fallback title/favorite.
- `catalog_entries`: unique (source, source_id), canonical FK, original title,
  imported playtime. Title similarity never changes this mapping.
- `entitlements`: independently observed owned/subscription access. Absence of
  an entitlement is unknown, not proof of lack of ownership.
- `installations`: source catalog + path, executable, present flag, last seen.
- `launch_profiles`: typed JSON target, source/user origin and preferred copy.
- `external_ids`: provider identity and user-approved flag.
- `metadata_values`: provider, field, value and timestamp; provider provenance is retained.
- `user_overrides`: locked title/description/artwork and reversible hidden-library state.
- `artwork_assets`: selected original/thumbnail paths and origin URL.
- `tags` / `game_tags`: normalized associations independent from source refresh.
- `play_sessions`: observed process duration or untracked/interrupted state.
- `sync_runs` / `sync_changes` / `connector_state`: durable operation history and last successful state.
- `jobs`: unique (game, provider, asset_kind), retry/due/error/state, claim generation
  and optional selected artwork URL. Generation guards reject stale completions.
- `settings`: JSON preferences and saved smart filters; no credentials.
- `identity_overrides`: explicit manual catalog → canonical decisions.

Only complete local snapshots can mark missing installations absent. Partial
or failed scans preserve previous installations, entitlements and metadata.
Account refresh currently adds/updates positive entitlements conservatively;
it does not revoke ownership on omission/empty responses. Existing artwork
and user overrides are independent of discovery. Local scans never create an
owned entitlement. All incoming snapshot records validate before transaction.

Manual merges require a user-confirmed game/edition match. They move catalog,
profile and session relationships, preserve tags and non-conflicting overrides,
and keep old conflicting metadata as hidden historical containers. Pending work
for the old canonical record is cancelled. Split reassigns one catalog record
to a fresh UUID; imported playtime remains source-specific. Historical observed
sessions stay on the original canonical record when splitting.

Sync `changed` currently counts existing records observed, not a field-level
diff; the UI labels it "observed". Explicit per-field sync changes remain M2 work.

Bulk queue creation is transactional and deduplicated. Pause converts running
jobs to pending without charging a retry; restart resumes only unfinished work.
Cancellation invalidates the claim generation. Selected URLs are durable;
manual selection locks only that artwork kind. Active-session time and source
reported playtime stay separate. Imported positive playtime excludes a game
from Unplayed without creating BOHCA-observed session time.

## Portability

Backup uses SQLite's online backup API, a temporary destination and no-clobber
commit. Restore validates application/schema/integrity/foreign keys and first
creates a separate recovery backup. Active source/metadata jobs must be cancelled
before restore. Recoveries are stored in the data directory's `backups/` folder.

JSON export format `bohca-library`, version 1, contains `exported_at` and a `tables`
object. Each table contains column-name → scalar-value rows. Included tables
cover games, source mappings, entitlements, installations, profiles, metadata,
overrides, artwork references, tags, sessions, identity overrides and settings.
Jobs, sync history, credentials and log contents are not exported. Artwork bytes
are on disk and must be copied separately; paths alone are not portable assets.

Import is transactional/additive (`INSERT OR IGNORE`), validates known tables,
columns, UUIDs and typed launch targets, limits input to 64 MiB / 500,000 rows,
and never executes imported paths. Existing IDs/settings/overrides win conflicts.
Export/backup refuse to overwrite an existing destination. Hide/restore is a
reversible library deletion that never removes installation files.
