# Architecture

## Boundaries

| Crate | Responsibility / direct dependencies |
|---|---|
| bohca-core | Serde domain DTOs, stable UUIDs, source/capability models, typed launch targets and input validation. No GUI/SQLite/HTTP. |
| bohca-database | rusqlite (bundled SQLite), schema v1, transactions, reconciliation, overrides, sessions, durable jobs, consistent backups/exports. |
| bohca-connectors | Bounded Valve KeyValues parser, Steam/Epic local discovery, GOG adapter. Depends on core/platform, not GUI. |
| bohca-platform-windows | Windows registry, WinRT package enumeration/activation, URI handoff, Windows Credential Manager, direct process launch, user data paths. |
| bohca-metadata | reqwest/rustls, SteamGridDB/IGDB/Steam Web API clients, throttling, URL/body/image limits, atomic artwork/thumbnail writes. |
| bohca-app | Thin entry point, native UI, bounded command/event channels and the database-owner worker. |

Discovery/assets/launcher responsibilities are folded into these six crates
until independent lifecycles justify further splits. There are no dependency
cycles or speculative plugin factories. Cargo.lock is authoritative.

## Thread model

egui receives immutable library snapshots and emits bounded commands. It never
opens SQLite, walks directories, decodes images, opens file dialogs or downloads
assets in the render path. Search strings are cached when snapshots arrive;
filtering is invalidated on query/preset/data changes. ScrollArea::show_rows
constructs visible grid/list rows only. Texture handles use a 48-item LRU;
at most 16 image requests are pending and four local decoders run concurrently.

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
are confined to the WinCred buffer ownership boundary. WinRT PasswordVault.Add
hung during live setup on this machine, so new writes no longer use it.
The WinCred buffers follow Microsoft's [CredWriteW](https://learn.microsoft.com/en-us/windows/win32/api/wincred/nf-wincred-credwritew)
and [CREDENTIALW](https://learn.microsoft.com/en-us/windows/win32/api/wincred/ns-wincred-credentialw) contracts.

The current view snapshot loads the whole indexed domain set, while drawing
is virtualized. Large-library measurements are in PERFORMANCE.md. The UI and
worker files should be split by surface/operation as the remaining v1 flows
grow; domain and persistence are already independent.
