# Database contract (schema v11)

SQLite uses application_id 0x424F4843, user_version 11, foreign keys,
trusted_schema=OFF, WAL and synchronous=NORMAL. One background owner holds an
exclusive OS lock on <database>.lock before opening/recovering SQLite. The
five-second busy timeout and ownership rules from 0.2 are preserved.

## Migration and recovery

Fresh databases create the current schema transactionally. Schema 2 upgrades first create
a consistent before-schema-3-<uuid>.sqlite3 recovery backup, then atomically add
the v3 columns/tables/indexes. Schema 1 still upgrades its jobs table through v2
(with its before-schema-2 backup), then upgrades through v3. Each step updates
user_version in its own transaction; restarting a completed migration does not
reapply it. Versions 1/2/3 then create a consistent before-schema-4 recovery
backup and atomically add provenance/account/catalog-identity tables.
Future/unrelated schemas are rejected.

Backups of every earlier schema are validated before restore. Restore first backs up the
current library, copies the selected backup to a private temporary database,
upgrades the copy, and restores it. The source backup is never modified. The
older binaries reject a library with a newer schema; return to an explicit pre-upgrade backup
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
responses are rejected except for a complete, verified empty Xbox collection.
That result can expire earlier Game Pass access without deleting historical games
or ownership. Subscription observations remain separate from owned.

Only complete local scans can reconcile absent installations, excluding the
incremental manual/Windows-app picker workflows. Unavailable counts distinct
catalog records losing their last observed installation; a moved installation
remains installed and is an update. A record can have both changed fields and
become unavailable. Partial/failed scans never reconcile absence.

Complete-source disappearance at any nonzero size, or at least 10 missing
copies comprising half of source installations, triggers a partial result with
no removals. Sources allows an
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

## Schema 4 provenance and account scope

entitlement_observations has (catalog_id,kind,account_key,origin) as its key,
with first_observed/last_observed timestamps. Origins are provider, cached, manual
and legacy. These are positive historical observations, not current license or
authentication assertions. The old entitlements table remains an additive
compatibility projection. Migration backfills Amazon positives as cached and
other old positives as legacy, retaining observed_at exactly. No account identity
is guessed for old/DPAPI-cache rows (key unknown). No positive is revoked on absence.

store_accounts stores one selected scope per source: source, account_key, label,
state, last_sync and error. No credential columns exist. Snapshot labels are
self-declared; state Unsupported is separate from the import timestamp. Even a
JSON value Connected cannot activate a nonexistent Epic/GOG session. A different
scope requires disconnect, retaining old observation rows. Owned filters/counts
use the active scope; all historical copies remain visible. Steam Web API scopes
use the requested SteamID64 and are not authenticated login assertions.

catalog_identity retains per-copy namespace/catalog ID (Epic), numeric product
ID (GOG) and content type. Conflicting identities roll back the whole transaction.
These unverified import identities do not become approved cross-store external
IDs. Source manifests also retain Epic namespace/catalog data when present.

The three new tables are additive to JSON v1; missing old tables are accepted.
Old entitlement-only exports derive cached/legacy observations conservatively.
Unknown columns/invalid states, keys and references are rejected transactionally.
Jobs/history remain in SQLite backups, not portable JSON; private account labels
are data in JSON, credentials never are. Copy artwork separately when moving PCs.

Complete-source disappearance now requires review at any nonzero size. The
10-copy/half-source rule also remains; incomplete snapshots never reconcile
absence. Explicit confirmation affects only installations, never ownership.

## Schema 5 authenticated account observations

Schema 4 upgrades with a before-schema-5 recovery backup and an atomic table
copy that expands entitlement_observations.origin to include helper and native.
All existing catalog IDs, scopes, timestamps and observations are retained.
store_accounts adds connection_mode, identity_kind, verified_at and complete.
Old manual and Steam records receive compatible defaults. Origins distinguish
provider/legacy/cache/manual from fresh helper-managed and BOHCA-native evidence.
No credential or browser cookie table is added.

Authenticated inventory commits account metadata, positive observations and sync
diffs together. Failed validation or a different active scope rolls back everything.
No absence-based ownership revocation is implemented. Connection state after reopen,
JSON import or restore requires fresh verification; timestamps remain historical
evidence. Old JSON lacks new columns and receives non-authenticated defaults.
Old v1/v2/v3/v4 backups restore through a separately upgraded copy, never in place.
Use a pre-upgrade backup with an older executable to downgrade.

## Schema 6 native Epic cutover

Each older schema upgrades through its existing transactions, then creates a
before-schema-6 recovery backup. Schema 6 retires active Legendary associations as
NotConnected; their scopes, helper origins, observation timestamps and histories
remain unchanged. Obsolete legendary_path is removed from application settings;
all other preferences are preserved. No display-name-to-account-ID alias is made.
Native Epic uses epic_native and epic:<verified provider ID>. New native observations
coexist with historical helper positives. Namespace/catalog IDs remain immutable;
native content_type corrections are metadata changes, logged in sync diffs and
committed only after all immutable identities pass within the same transaction.

Native sessions reopen as NeedsUserAction, requiring explicit online verification.
Credentials never enter SQLite or JSON. Old JSON receives the existing compatible
defaults. Restoring schema 1–5 upgrades an isolated copy before replacement; source
backups remain unchanged. Tests and real online-backup acceptance preserve IDs,
profiles, locks, metadata, queued jobs and original helper evidence.
## Schema 7 native Amazon and Store scopes

Schema 1–6 upgrades create a before-schema-7 SQLite online backup, then advance
the version transactionally. This version marks the new amazon_native/xbox_store
mode contract; it does not add secret or cookie columns. Account scopes are
amazon:<verified ID> and xbox:<verified Microsoft account ID>. Restore upgrades
a private copy, and old binaries refuse schema 7. Import/restore/reopen requires
fresh authentication verification while preserving historical evidence.

Xbox subscription observations use catalog identity fields subscription_account
and subscription_valid_until. They must match the selected verified account and
have a positive validity window of at most 24 hours. Library reads recompute
current access from account scope, native provenance and expiry; the app rechecks
expiry locally each minute. Ownership remains separate. A complete Xbox sync
invalidates old access and applies new access in one transaction. Partial catalog
coverage commits resolved positives with AuthenticatedLimited and complete=false;
it cannot expire previous access. Failed validation commits no inventory changes.

Settings additionally store setup step/completion and the two-letter Store market.
Automatic metadata matches enter external_ids with user_approved=0 and cannot
replace an existing provider ID. User-confirmed choices retain precedence.

## Schema 8 completion times and Playnite provenance

Schema 1–7 upgrades create a before-schema-8 SQLite online backup, then advance
the version in one transaction. The only new object is the additive
`completion_times(game_id, style, seconds, source, source_url, confidence,
provided_by, updated_at)` table. Styles are `main_story`, `main_extra`,
`completionist`, `all_styles`; sources are `hltb`, `manual`, `import`;
confidence is `confirmed`, `manual` or `unverified`. No existing table or row is
altered. Estimates are never BOHCA-tracked playtime and are always separate from
`play_sessions`.

`completion_times` is additive to portable JSON v1; old exports without the table
remain valid, and new exports include it. Row/column validation on import/restore
requires non-negative seconds, known style/source/confidence values, a bounded
author and a bounded optional source URL.

Playnite imports reuse `catalog_entries` with `source='manual'` and the stable
`catalog_identity` field `playnite_id`. A Playnite Steam record with a matching
BOHCA Steam source copy links to that existing canonical game instead of
creating a duplicate. Imported playtime is stored in the existing
`imported_playtime_seconds` column (displayed as store-reported playtime) and
never as BOHCA-tracked sessions; imported last-played dates are stored as
`state='untracked'` sessions so they affect only the "last played" display.
`playnite_id` is added to the accepted `catalog_identity` field set. A recovery
backup is created before the single-transaction apply, and re-import is
idempotent.

## Schema 9 Ubisoft, Battle.net and itch.io provenance (0.6.0)

Schema 1–8 upgrades create a `before-schema-9-<timestamp>.sqlite3` SQLite online
backup before advancing the schema version to `9` in a single transaction.

- **New sources**: `ubisoft`, `battlenet`, and `itch` are accepted in
  `source_accounts`, `catalog_entries`, `catalog_identities`, `sync_runs`, and
  portable JSON v1 exports/imports.
- **Connection modes**: `itch_api` is accepted as an authenticated account
  connection mode for itch.io owned-library synchronization alongside `local_scan`
  and `manual`.
- **Catalog identity fields**:
  - `itch_claim_type`: Records whether an itch.io owned key came from a
    `purchase` or a `claimed` key without storing raw download key secrets.
  - `battlenet_region` and `battlenet_branch`: Record the installed Battle.net
    region and active tag parsed from `product.db`.
- **Cross-source Playnite linking**: Playnite JSON imports now match existing
  canonical BOHCA copies across Steam, Epic, GOG, Amazon, Xbox, Ubisoft Connect,
  Battle.net, and itch.io when both `(source, source_id)` match exactly.

## Schema 10 playtime across restarts

Schema 1–9 upgrades create a `before-schema-10-<id>.sqlite3` backup first. Older BOHCA
versions refuse a schema 10 library. `play_sessions` gains three columns:

- `idle_seconds`: the part of `duration_seconds` without any input.
- `seen_at`: Unix time of the last save while the session was running.
- `awake_ms`: how long the PC had been awake by then, without sleep. It measures the gap
  after a restart, and only when the same game process is still running.

A `running` session with `seen_at` is left open when the library is opened; the worker
continues or closes it. One without it becomes `interrupted`, as before. JSON exports made
before schema 10 can still be imported.

## Schema 11 achievements

Schema 1–10 upgrades create a `before-schema-11-<id>.sqlite3` backup first. Older BOHCA
versions refuse a schema 11 library. Two tables are added:

- `achievement_sets`: one row per store copy (`catalog_id`), with where the list came from,
  when it was read, and how many are unlocked. Reading a list again replaces it as a whole.
- `achievements`: the achievements of a copy: key, name, description, hidden or not, icons,
  unlocked and when, and the share of players in percent when it is known.

They follow their copy when games are merged or split, and are part of JSON exports.
Exports made before schema 11 can still be imported.

## Schema 12 downloads

Schema 1–11 upgrades create a `before-schema-12-<id>.sqlite3` backup first. Older BOHCA
versions refuse a schema 12 library. The table `downloads` holds the download queue in its
order: which copy of which game, the pages of the store that hand out its files, the folder,
and how far it is. Temporary download addresses are never stored. How much of a file is good
is not stored either; it is read from the file itself. The queue belongs to this PC and is
not part of JSON exports.

Games from itch.io that BOHCA unpacked by itself are listed as JSON in the table `settings`
under the key `placed`, with their folder and program. One whose folder was deleted is
forgotten at the next start or scan and can be installed again; a drive that is not connected does not
count as deleted.
