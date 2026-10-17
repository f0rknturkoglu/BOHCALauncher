# Architecture

## Boundaries

| Crate | Responsibility / direct dependencies |
|---|---|
| bohca-core | Serde domain DTOs, stable UUIDs, source/capability models, typed launch targets and input validation. No GUI/SQLite/HTTP. |
| bohca-database | rusqlite (bundled SQLite), schema v9, transactions, reconciliation, overrides, sessions, durable jobs, consistent backups/exports. |
| bohca-connectors | Bounded Valve KeyValues parser, Steam/Epic/Ubisoft/Battle.net/itch.io local discovery, GOG/Amazon/Store/itch.io native account inventories; bounded indexed identity candidate generation lives in core. Depends on core/platform, not GUI. |
| bohca-platform-windows | Windows registry, WinRT package enumeration/activation, URI handoff, Windows Credential Manager, direct process launch, user data paths. |
| bohca-metadata | reqwest/rustls, SteamGridDB/IGDB/Steam Web API clients, throttling, URL/body/image limits, atomic artwork/thumbnail writes. |
| bohca-app | Thin entry point, native UI, bounded command/event channels and the database-owner worker. |

Discovery/assets/launcher responsibilities are folded into these six crates
until independent lifecycles justify further splits. There are no dependency
cycles or speculative plugin factories. Cargo.lock is authoritative.

## Thread model

egui receives immutable library snapshots and emits bounded commands. It never
opens SQLite, walks directories, decodes images, opens file dialogs or downloads
assets in the render path. Search strings and card metadata are pre-indexed when
snapshots arrive; filtering is invalidated on query/preset/data changes.
ScrollArea::show_rows constructs visible grid/list rows only. GPU texture handles
use a bounded memory-aware cache (up to 512 grid/detail textures or 160 MiB RGBA,
preserving visible viewport textures and uploading at most 8 ready textures per
frame) backed by a viewport-generation `ThumbnailQueue` and four dedicated decode
threads with directional row prefetch.

A named worker owns SQLite. Its Tokio runtime executes HTTP orchestration;
blocking scans/dialogs/image work uses the blocking pool. A global semaphore
bounds HTTP work to two requests and the provider gate spaces requests by 500 ms.
At most two durable jobs are claimed. Direct process sessions use nonblocking
try_wait polling; URI/package launches have unknown duration. Closing BOHCA
does not kill games. Interrupted sessions never count application downtime.

Native frame-start pacing caps active redraws at 60/120/144/240 FPS (120 default).
A bounded sleep fills only the remaining frame budget; no busy loop or permanent
idle repaint is added. Multiple egui layout passes in one frame are not paced twice.
VSync stays enabled, so physical presentation remains constrained by the active
display. Smoke logs distinguish UI CPU time, frame-start cadence and monitor Hz;
none of these is reported as a measured presentation rate.

Startup opens local state without network. Metadata work is opt-in; persisted
pending jobs resume after restart. Running jobs revert to pending, interrupted
sync runs become failed/stale. Cancelled/failed scans never reconcile removals.
An OS file lock grants one process ownership of each library before SQLite or
restart recovery opens it. Closing/crashing releases ownership; the harmless
sidecar remains. A second process receives an actionable error.

## Decisions and limits

Current eframe 0.37 implements App::ui and uses wgpu 30. Windows defaults to
DX12, measured on the development machine; WGPU_BACKEND still allows
an explicit backend override. Device allocation hints favor memory usage.
SQLite C is bundled
to avoid a user-installed database runtime. Native rfd dialogs are background
operations. No Electron/Tauri/Node/Python runtime enters the app.
eframe's explicit `clipboard` feature enables native Ctrl+C/Ctrl+V in text fields.
Credentials use current-user WinCred generic records; the first alpha's
PasswordVault remains a legacy read fallback. Small documented unsafe blocks
are confined to WinCred and DPAPI allocation/ownership boundaries.
Amazon cached entitlement data uses CryptUnprotectData with UI forbidden; native
buffers are cleared and freed. Only game entitlement metadata is decoded; the
Amazon secure/authentication database is never opened. WinRT PasswordVault.Add
hung during live setup on this machine, so new writes no longer use it.
The WinCred buffers follow Microsoft's [CredWriteW](https://learn.microsoft.com/en-us/windows/win32/api/wincred/nf-wincred-credwritew)
and [CREDENTIALW](https://learn.microsoft.com/en-us/windows/win32/api/wincred/ns-wincred-credentialw) contracts.

Synchronization and identity persistence are extracted into database/sync.rs
and database/identity.rs. Sources and identity review UI use focused child
modules under app/src/ui/. Local, live-account and cached-account operations
remain distinct. Field changes and reconciliation commit in one transaction;
large removals require explicit confirmation of a fresh complete local scan.
Identity suggestions use title/token/external-ID buckets, bounded comparisons
and stable catalog-pair rejections. Their generation runs on the owner worker,
never the egui thread; no fuzzy match changes canonical identity.

Amazon database observation opens source files read-only, double-reads bounded
main/WAL bytes for stability, then recovers/queries a private temporary replica.
Only the replica may create/checkpoint sidecars. An active rollback journal,
unstable copy or unsupported schema fails safely. Unknown/malformed rows make
the installed scan partial. No whole-disk or recursive executable discovery occurs.

The current view snapshot loads the whole indexed domain set, while drawing
is virtualized. Large-library measurements are in PERFORMANCE.md. The UI and
worker files should be split by surface/operation as the remaining v1 flows
grow; domain and persistence are already independent.

## Account observations in 0.4

Sources emits a bounded native file-picker command. A blocking worker reads only
the selected export into narrow ID/title/content DTOs (32 MiB/100,000 records).
The sole DB owner validates account scope and immutable product identities, then
commits observations, sync diffs and account metadata in one transaction. Local
installations and launch targets are untouched. No import automatically enqueues
metadata. Store counters and indexed candidate membership are computed outside
rendering; texture handles retain the existing 48-entry LRU and 16 pending decodes.

Authentication state, request progress, inventory timestamps and cached records
are distinct. Epic uses native Rust OAuth/HTTPS and an isolated STA sign-in window;
GOG uses a temporary app-owned STA WebView2 session. Neither renders the library.
Epic refresh tokens remain in Windows Credential Manager; access tokens stay in
memory. GOG retains its Windows-protected BOHCA browser profile. Narrow projections
exclude GOG tokens and capture only the expected Epic authorization response.
Each source permits one active operation. Disconnect cancels it before clearing
BOHCA-owned session state. Offline mode cancels account work and blocks new requests.

Verified inventories stage off-thread, check identities before/after retrieval and
page/count contracts, then use the existing reconciliation transaction. Schema 6
retires helper associations without aliasing display names to native provider IDs
or relabeling helper observations. Namespace/catalog IDs remain immutable; native
classification corrections produce metadata diffs. Canonical IDs, edits, review
decisions and profiles are retained. No title match auto-merges or absence revokes.
Persisted Connected becomes NeedsUserAction after restart/import/restore until an
explicit online sync. The COM boundary owns callback registrations, windows and
controllers; the static loader needs Evergreen Runtime only for account browser work.
No startup authentication browser, helper process or background account refresh is added.

Settings.offline suppresses new provider work and pauses active asset jobs.
API/CDN responses share bounded backoff, and the image worker repairs a missing
managed thumbnail from its original without HTTP. Native review smoke mode
cycles grid/list/search/Sources/identity/details without actions or screenshots;
it is only invoked explicitly against isolated offline acceptance copies.

## Current native accounts, setup and automatic metadata

Steam OpenID, Xbox/Microsoft and Amazon use isolated BOHCA WebView2 authentication
surfaces. The main app remains egui/wgpu. Refresh credentials are scoped to the
provider/profile in Windows Credential Manager; temporary Store tickets stay in
memory. GOG uses a second invisible controller in the same BOHCA environment to
probe identity without disturbing an inline login page. Controller/event lifetimes
remain on the owning STA; native auth windows and the main viewport share the ICO.

Amazon stages full paginated inventory before a final identity check and commit.
Microsoft Store collects licenses, resolves public catalog metadata in bounded
batches and retries omitted IDs once. Unresolved metadata produces partial coverage
rather than discarding valid games. Only complete queries expire previous Game Pass
access; local validity is bounded to 24 hours and never becomes permanent ownership.

Settings is split into Setup, Accounts, General, Metadata & keys, Library & storage
and Background jobs. Segoe UI is loaded from the installed OS on a background thread,
with bundled font fallbacks; no Apple or Windows font files are redistributed.
Provider marks are bundled assets with their upstream license notice.

The whole-library metadata planner runs under the existing provider request gate
and semaphore. It uses exact IDs or unique full-title matches, never fuzzy merges.
Match results return to the single database owner and are discarded after a title
edit, cancellation, pause, offline transition or library replacement. Pending match
requests are abortable; existing provider IDs, user locks and usable assets win.
