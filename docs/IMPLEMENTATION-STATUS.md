# Implementation status — 2026-10-16

Current local milestone: **0.3.1. Full v1.0 acceptance is incomplete.**

Stability closure and measured isolated-library results: [0.3.1 notes](RELEASE-0.3.1.md). The consecutive 0.4 account milestone follows locally; no push/publication is authorized for this operation. The sections below retain the 0.3 baseline.
Work continues from GitHub main 84b907c with the existing native six-crate
workspace. Source publication was explicitly authorized after milestone delivery.
No GitHub release is part of this update. Existing 0.1/0.2 packages and user data
are retained.

## Implemented

- **M0/M1:** native egui/eframe/wgpu shell, persistent manual/Steam library,
  virtualized grid/list/search, favorites/tags/views, launch profiles, Windows
  activation and directly tracked process sessions. Store-URI duration remains
  unknown. Existing Epic/GOG/Windows-app discovery and metadata workflows remain.
- **M2 synchronization:** transactional added/updated/unchanged/unavailable
  counters; actual title/playtime/installation/executable/launch/positive
  entitlement diffs; field history with bounded pages; distinct operation status.
  Legacy v0.2 observed counters retain their original count_version=1 meaning.
  No-op reimports produce zero updates. Failed/partial/empty account responses
  cannot remove installations or revoke observed ownership.
- **M2 recovery:** schema 3 migration from 1/2 takes recovery backups; existing
  metadata, jobs, catalog/identity IDs and profiles survive. Old-schema backup
  restore upgrades a copy, preserving the original backup. Old JSON exports stay
  supported; rejection decisions are additive to export/import.
- **M2 Amazon local:** bounded read-only source observation, stable main/WAL
  replicas, table/column validation, Installed/path checks, cancellation and
  partial failures. No guessed EXE/protocol, game execution, updater or installer.
- **Amazon real-data extension requested during this milestone:** separate
  CachedAccount import from Entitlements.sqlite. Current-user DPAPI metadata
  decoding accepts only validated LIVE/Sonic:Game product IDs/titles; no auth
  store, login, token acquisition, network API or subscription inference.
  Cached ownership is explicitly labeled potentially stale.
- **M2 identity:** deterministic external-ID/title/token buckets; confidence,
  evidence and conflict details; explicit merge via existing transaction;
  persistent rejection/deferral and reconsideration. No automatic fuzzy merge.
  Limits/disclosed truncation prevent quadratic all-library comparison.
- **Sources/Health:** separate source capabilities and local/account/cache
  timestamps, record/count/status details, paged history, candidate review,
  source-error retry and change inspection. Missing paths group by source;
  an outage suppresses repetitive per-profile warnings. Large-removal proposals
  (at least 10 copies and half a source) remain partial until an explicitly
  confirmed fresh complete scan.
- **Existing 0.2:** four artwork kinds, SGDB/IGDB, six structured field locks,
  persistent pause/cancel/retry/resume queues, claim generations, cache cleanup,
  backups/JSON, native clipboard and 60/120/144/240 frame caps remain implemented.

## Actual new code

- core/src/identity.rs: indexed candidate generation and confidence evidence.
- database/src/sync.rs and identity.rs: reconciliation/history/decisions;
  migrate_v3.sql and schema.sql: additive schema/index changes.
- connectors/src/amazon.rs and amazon/account.rs: installed/cache readers;
  platform-windows/src/entitlement_data.rs: documented current-user DPAPI boundary.
- app/src/ui/sources.rs and identity.rs: focused native surfaces, reusing App;
  worker commands/events reuse the existing DB owner and background task model.
- database/tests/sync_identity.rs, core/tests/identity.rs, connectors/tests/amazon.rs,
  schema_v2 fixture and worker/DPAPI tests cover the new behavior.
- connectors/examples/amazon_probe.rs validates actual data in isolation by
  default; --apply explicitly backs up and imports Amazon observations only.
- database/examples/m2_benchmark.rs measures 2k/10k records. Windows measurement
  and packaging scripts accept distinct fixture/report names and alpha versions.

## Verification

**36 offline tests passed; one live provider test remains ignored by default.**
Tests cover unchanged imports, per-field changes, user/source profile preservation,
complete/partial disappearance, large-removal confirmation, API failure/empty
response safety, v1/v2 migration and restore, legacy history semantics, locks,
four artwork kinds, queue restart, JSON, rejected identities and manual merge/split.
The native worker command test exercises field-history delivery, rejection,
reconsideration, merge and split. Native DPAPI roundtrip uses synthetic metadata.
10,000 candidate inputs produce 5,000 indexed cross-store comparisons; huge
ambiguous buckets stay bounded. No browser/screenshot/E2E framework was added.

Format, all-target Clippy (-D warnings), cargo-deny licenses/sources, cargo-audit
(501 locked dependencies) and cargo-machete checks passed during the milestone.
The opt-in SGDB/IGDB live test was not rerun; 0.2's successful live verification
is historical. Existing provider code paths and their regression tests remain.

Amazon's actual installed-game database was found after the user installed the
client: supported schema, **0 installed rows**. Its separate cache contained
**217 validated positive game entitlements**. The Rust probe imported these into
an isolated SQLite database, repeated with zero updates and inferred zero
installations. Nonempty installed libraries and malformed/busy/WAL cases are
fixture-verified. No real entitlement/credential fixtures are committed.

At the user's request, the real Amazon observations were applied after isolated
validation and recovery/extra backups: **1,015 existing canonical games retained,
1,232 total, 217 cached Amazon records and seven cross-store review suggestions**.
No automatic merges or production Steam resync were performed. The existing
1,014-account-game validation path is retained.

Release 0.3.0-alpha was compiled and its native 2k/10k scrolling windows exited
successfully. At 10k: 5k indexed candidates in 81.69 ms, initial source import
2.90 s, no-op rescans zero updates; native working set 175.4 MiB, p95 UI CPU
2.083 ms, 60.02 observed UI frames/s on a 60 Hz current mode. These are single
observations, not guaranteed improvements. PERFORMANCE-0.3.0-alpha.md records
the full method, changed fixture, prior baseline and remaining gates.

Versioned 0.3.0-alpha portable EXE/ZIP and Inno Setup installer are prepared.
PE version, ZIP executable/report payload and SHA-256 manifest were verified;
0.2 ZIP/installer hashes remain unchanged. These are unsigned local artifacts;
clean-machine install/upgrade/uninstall was not performed. Migration guidance is
included in RELEASE-0.3.0.md. Binary release publication remains a separate action.

## Partial / Blocked / Not Started

- **M2 Implemented for supported formats:** source diffs, native Amazon local,
  conservative reconciliation and reviewed identity suggestions. Broader client
  versions, regional/edition vocabularies and richer mappings remain extensible.
- **M3 Partial:** full real-library interactive/offline stress, HTTP byte-range
  continuation and editable provider priority remain. Completed assets survive
  restart; interrupted downloads retry atomically.
- **M4 Partial:** Steam API and Amazon cached observations work. Live Epic/GOG/
  Amazon account login, subscription sync and Playnite/shortcut import are
  **Not Started** and were explicit non-goals.
- **M5 Partial:** packaging tooling exists; clean-machine install/upgrade/uninstall,
  final security review, signing and publishing remain. 150 MB/sub-second startup
  and higher-refresh presentation gates remain open.
- **Blocked:** no implementation blocker. A populated real Amazon installed
  library is unavailable on this machine; its nonempty cases use fixtures.

## Next milestone and reproducible commands

Next: M3 real-library interactive/offline and artwork/active-queue stress, then
performance profiling and sustained presentation checks on matching hardware.
Do not infer live account connectivity from configured keys or cached entries.

~~~powershell
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo nextest run --locked --workspace
cargo run --locked -p bohca-connectors --example amazon_probe
cargo run --release --locked -p bohca-database --example m2_benchmark
cargo run --locked -p bohca-app -- --data-dir C:\absolute\isolated-library
.\scripts\package-windows.ps1
~~~

See RELEASE-0.3.0.md, DATABASE.md and CONNECTORS.md for migration/source limits;
PERFORMANCE-0.3.0-alpha.md records this milestone; PERFORMANCE-0.2.0.md remains
the previous historical baseline.

