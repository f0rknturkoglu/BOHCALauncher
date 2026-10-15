# Implementation status — 2026-10-16

Current product version: **0.2.0 engineering alpha. v1.0 acceptance is incomplete.**
Source and documentation are versioned together. Release artifacts are built
locally; no signed public v1.0 release is available. Original bootstrap
configuration and user files are preserved.

## Implemented

- **M0:** six-crate Rust 2024 workspace; native eframe/egui 0.37/wgpu window
  genuinely launched on Windows, four surfaces, visual system, schema migration,
  background DB owner, rolling local logs, settings and native file dialogs.
- **M1:** persistent manual EXEs/argv/working directory, direct process launch,
  Steam multi-library VDF/appmanifest scanner, Steam URI profiles, installed
  status, virtualized grid/list, cached search, presets, details and profile repair.
- **Beyond M1:** Epic manifests, GOG registry, WinRT application picker/activation;
  separate canonical/catalog/entitlement/install models; manual merge/split;
  conservative partial/failed snapshot behavior; sync history and real findings.
- SGDB/IGDB/Steam Web API clients; user-controlled protected credentials,
  persistent retry queue, artwork originals/thumbnails/preview picker,
  field/provenance/identity/artwork locking. SteamGridDB and IGDB live calls verified.
- Fixed native Ctrl+V by enabling eframe's clipboard feature. Credential writes
  now use current-user Windows Credential Manager; legacy PasswordVault reads remain.
- 0.1.1 fixes missing favorite/launch glyphs: the favorite star is painted as
  vector lines, and Launch uses text. Cards explicitly use top-down content
  layout inside horizontal grid rows, preventing artwork/title/badges from
  widening each card. Versioned output folders preserve a running older build.
- Favorites/tags/saved queries, reversible hide/restore, direct-PID sessions,
  additive JSON import/export, validated SQLite backup/restore with recovery.
- **0.2.0:** native 60/120/144/240 FPS caps, scoped metadata batches, per-game
  cancellation, persistent pause/resume/retry and stale-claim rejection. Grid,
  hero, logo and icon workflows include ICO decoding and aspect-preserving previews.
- Six structured IGDB fields, editable locks and provider-field restore; separate
  source-reported playtime and correct Unplayed filtering. Current-user Steam
  Web API key and SteamID64 configured; live response returned 1,014 owned games.
  The actual library now has 1,015 canonical records including existing local data.
- Soft cache quota and safe cleanup preserve current, recent and unmanaged files.
  Schema 2 migration takes a recovery backup; restoring schema 1 upgrades a copy.

## Modules/files

`crates/bohca-{core,database,connectors,platform-windows,metadata,app}`;
workspace Cargo.toml/Cargo.lock; database schema.sql and persistence tests;
native workflow test; isolated database benchmark example. Windows resources
in build.rs, Inno Setup source and package/notices scripts. Product, architecture,
source, storage, metadata, user and performance documents accompany the code.

## Validation

The default nextest run passed **22 offline tests across 10 binaries**, covering malformed VDF,
multi-library discovery, failed/partial sync preservation, identity decisions,
queue restart/deduplication, backup/restore/JSON roundtrip, untrusted URLs/images
and a persisted manual game launching an explicit Windows system test process.
Exclusive library ownership prevents a second process from performing recovery
over a live owner's sessions, jobs or sync runs; lock release/reopen is tested.
`cargo clippy --workspace --all-targets -- -D warnings`, license/source checks
and cargo-audit were run; final build/measurement details are in PERFORMANCE.md.
Native release UI smoke opened a real HWND and exited successfully without screenshots
or browser/E2E scaffolding. Offline tests require no provider credentials.
The separate opt-in provider_probe used user-supplied credentials: SteamGridDB
returned 10 Portal 2 search candidates and 40 grids, decoded a 320×479 preview,
downloaded original/thumbnail, recovered an interrupted SQLite job and persisted
selection/completion. IGDB authenticated search plus title/summary retrieval passed.
The user-provided Twitch Client Secret was exchanged once for an app token;
only the Client ID and access token are stored, never the Client Secret.
The expanded probe passed all four asset kinds, including ICO, and six IGDB fields.
Additional checks cover a 2,000-game/8,000-asset queue, schema 1 upgrade/restore,
claim generation, safe cache eviction and real paused-worker batch/cancel/resume.
An explicitly run opt-in live worker test also passed: a five-job SGDB/IGDB batch
was paused after the first asset, the worker was restarted, remaining work finished,
completed asset paths and user title/genre locks were preserved. This live test is
ignored by default; CI does not require user credentials or network access.

Release outputs were compiled locally: `bohca.exe` (~21 MiB), a portable ZIP
and Inno Setup installer. Executable/version resources and package hashes were
checked; installation/uninstallation on a clean Windows machine was not tested.
The Microsoft Visual C++ x64 runtime is required and checked by the installer.

## Partial / blocked / not started

- **M2 Partial:** Amazon local adapter and field-level sync diffs absent.
  Source "changed" counts are explicitly labeled observed. Cross-store merging
  is manual, not automatic fuzzy identity resolution. Store apps need user classification.
- **M3 Partial:** implemented/live-verified core pipeline; full interactive/offline
  stress acceptance remains. HTTP byte-range continuation is absent; interrupted
  assets retry atomically, while completed assets are retained. Provider priority
  ordering is fixed and richer cross-provider match review remains.
- **M4 Partial:** Steam owned-library sync is live verified and applied;
  other account protocols, subscription sync and Playnite migration **Not Started**.
  Exact per-process duration is supported; URI/process-tree duration is unknown.
- **M5 Partial:** local release packaging is provided; no signing/publishing.
  Full offline/artwork cold/warm/active-job performance matrix, final release
  security review and every acceptance gate are not complete.

Initial measurements are in PERFORMANCE.md; current FPS/monitor measurements are
in PERFORMANCE-0.2.0.md. The test-window display currently reports 60 Hz, so
120/144/240 Hz presentation is not validated by this machine's current test mode.
Machine-specific warm startup/idle figures do not establish a complete cold/warm
artwork benchmark or sustained 60 FPS. The full v1 performance gate remains open.

## Next-agent commands and next implementation step

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo nextest run --workspace
cargo run -p bohca-app
cargo run --release -p bohca-database --example benchmark
cargo run -p bohca-app --example provider_probe
.\scripts\package-windows.ps1
```

Next concrete step: complete real-library interactive/offline stress validation,
then implement field-level source diffs and investigate a verified local Amazon
reader. Broaden supported account integrations and Playnite import only against
stable, verified formats/protocols. Profile memory and validate high-refresh
presentation on matching display modes before claiming the v1 performance gate.
