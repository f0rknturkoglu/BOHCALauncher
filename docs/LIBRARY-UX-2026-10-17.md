# Library usability follow-up — 2026-10-17

Development changes on the existing 0.6.1 tree; this is not a tagged release.
Existing connector, import and game-page work in the checkout is preserved.

- A persistent compact sidebar groups the main collection views. Additional
  collections remain under a collapsible section. BOHCA uses the installed bold
  system font; arrows are drawn chevrons rather than font glyphs or triangles.
- Larger responsive covers share the available width. List mode uses small
  covers, title, service/install status, observed playtime and personal score.
  Both modes render only visible rows and prefetch nearby artwork.
- Library filters combine service, installation, tag, favorites and minimum
  personal score with existing title search and collection presets. Tags can be
  applied to the current view, renamed/merged and removed across the library.
  Global removal requires an explicit checkbox. Batch writes are transactional.
- Personal scores are 1–10, stored separately as a locked `user_rating` field.
  Unlocking provider metadata preserves them; JSON export/import retains them.
  Personal scores do not suppress automatic matching/downloading of missing IGDB information.
- The game page emphasizes the hero, description, details, playtime, completion
  estimates and media. Personal score and metadata editing move to Edit game.
  IGDB video IDs are accepted only as bounded YouTube identifiers. Videos open in
  the browser; this does not add an embedded video player. Completion estimates
  keep their existing provenance; no automatic HLTB API/scraping is claimed.
- Home metadata controls collapse into an accordion. Failed, queued, active,
  completed and cancelled tasks are searchable in a virtualized log with no
  40-row truncation. Error details open separately and can be copied in full.
- Setup cards identify services with bundled marks and direct key/instruction
  URLs. SteamGridDB, Twitch Client ID/app token, Steam and optional itch.io keys
  are handled individually. Secrets remain in Windows Credential Manager.

## Scrolling work and verification

Texture uploads are limited to two per UI frame. Library refreshes preserve
in-flight thumbnail requests instead of repeatedly clearing the queue. A UI
frame processes at most one full library refresh. egui/emath and the app receive
development-profile optimization, retaining incremental Cargo builds.

Acceptance uses SQLite online-backup copies of the 779-game library, with artwork
paths and locked artwork remapped into the test workspace. No unrelated account
profiles or credentials are copied. Production is not an automated test fixture.
Copied artwork is capped at 350 MiB, so this is a partial-artwork workload.

Regression coverage includes bulk tag merge/deduplication, atomic rollback at the
32-tag limit, score bounds, score preservation on metadata unlock and JSON export
round-trip. Current build/test results and final scrolling measurements are
recorded after verification; older performance reports remain historical.

## Verified result and presentation diagnosis

- Workspace tests before the final media/UI pass: 96 passed. Final metadata and
  database suites: 35 passed; app tests: 9 passed, 1 opt-in live test skipped.
- Workspace/all-target Clippy with warnings denied passed. The development EXE
  built successfully. Native inspection confirmed the bold BOHCA title, drawn
  chevrons, responsive covers and accordion metadata controls.
- On the remapped copy, the optimized final NVIDIA/DX12 run reported about 3 ms
  mean CPU UI time (p95 about 6 ms), versus the earlier 8.8 ms / 14.8 ms baseline.
  Card sizes and visible counts changed too, so this is a final-UI comparison,
  not an isolated attribution of speedup to one code change.
- Stage instrumentation on isolated dependency copies identified the NVIDIA
  DX12 `IDXGISwapChain::Present` call as the wait: roughly 30 ms even with
  SyncInterval=0 and ALLOW_TEARING. Queue preparation, acquisition and submission
  were each below 1 ms on the empty-library workload. The empty library also ran
  at 30 FPS, ruling out covers/metadata as the source of this ceiling. Vulkan and
  a temporary probe-only driver profile did not remove it; the profile was removed.
- Repeating on Intel HD 630 removed the presentation stall. On the same remapped
  779-game copy, UI frame-start cadence was about 106 FPS without VSync and 100 FPS
  with VSync, versus 30 FPS on GTX 1050 Ti. The earlier slower Intel run did not
  reproduce in this controlled comparison. The evidence isolates the affected
  NVIDIA presentation path on this hybrid system; it does not establish the
  driver's internal cause or claim the NVIDIA driver itself was repaired.
- The launcher now prefers the low-power adapter, keeping DX12, VSync and explicit
  `WGPU_POWER_PREF` overrides. On a desktop with only a discrete GPU, it can still
  choose that GPU. This affects the launcher interface, not launched games.
  No driver/global graphics setting is changed by the app. Diagnostic dependency
  copies are outside the repository and are not part of the shipped build.
- These are UI-frame-start timings plus CPU wall time inside presentation, not
  optical/displayed-frame measurements. The CLI retains a temporary
  `--present-mode vsync|immediate` diagnostic, with VSync as the default.

Final verification used the ordinary registry dependencies, without diagnostic
patches or GPU environment overrides, on the same remapped library with VSync:

| Requested UI cap | Observed frame-start cadence | Mean UI CPU | UI CPU p95 |
| --- | --- | --- | --- |
| 120 FPS | 117.7 FPS | 1.74 ms | 2.57 ms |
| 60 FPS | 60.5 FPS | 2.02 ms | 3.30 ms |

The standard native build, `cargo fmt --all --check`, app/all-target Clippy with
warnings denied and `git diff --check` passed after the adapter change. Tests
listed above cover the broader UI work; the adapter fix was validated with the
actual native scrolling workload. No synthetic GPU-selection unit test was added.
