# BOHCA 0.6.2 development build — 2026-10-18

Implemented: a cinematic game page with a 210–240px desktop cover, bounded sharp
selected-game derivatives, a 270–340px hero, directly accessible Play/heart/Edit,
source provenance, reading-first sections and responsive secondary content.
The same Lucide heart is used in grid/list/details. Sidebar navigation uses shared
icons, an inline wordmark/toggle and a 160ms transition. Provider assets are loaded
once in a shared registry. See DESIGN-0.6.2.md for the inspected references.

User-review follow-up: fixed grid card/portrait geometry, DPI-sized provider
textures, a single aligned playtime row, source (i) information modals without
permanent ownership labels, a notification bell for metadata work, and explicit
checkbox selection for multi-game tagging. Global rename/removal remains separate.
The follow-up passed the 12 application unit tests (one optional live test ignored),
formatting and application/all-target Clippy. The user's supplied screenshots
motivated these corrections; the revised UI still needs their visual acceptance.

Implemented correctness: worker-cached launch usability and fresh checks on Play;
exact Battle.net product/branch matching (legacy D4/D2R aliases retained); Playnite
LinkExisting identity persistence with conflict rejection; selected-source install
filters; Windows final database-path diagnostics and a non-destructive warning
with a normal-desktop launch action. Failed profiles are retained for repair.

Preserved: schema 9, library records, metadata selections/locks, four artwork kinds,
credentials/logins, Playnite data, launch profiles and sessions. No migration or
production-library test mutation is introduced. The low-power GPU preference,
frame pacing and thumbnail queue architecture remain intact.

Deferred: Ubisoft/Battle.net/itch.io live acceptance, EA/Rockstar connectors,
embedded video, installer/signing/public binary release.
The retired 150 MiB target is not reinstated; ROADMAP.md records the 250 MiB-class
budget and bounded artwork overhead. Visual user acceptance remains pending.

Validation on 2026-10-18: formatting, workspace/all-target Clippy with warnings
denied, locked development build, dependency license/source checks and bundled
third-party notices generation passed. The workspace suite passed 111 tests;
one optional live metadata-provider test remained ignored. Focused coverage
includes Playnite link/reimport/conflicts, selected-source installation filters,
Battle.net product/branch identity, deleted launch targets and bounded artwork.

One existing native smoke-review run exited successfully on an isolated SQLite
backup with remapped artwork, offline mode and paused jobs. Library, grid, list,
connections, health and detail phases completed. It was a startup/navigation
check, not visual acceptance or a comparable steady-state FPS benchmark. Native
visual and viewport/DPI acceptance remains for the user. Earlier 0.6.1 measurements
are historical, not a new 0.6.2 FPS claim; no new live account acceptance was run.


## Metadata / connection follow-up

Implemented: field-aware metadata manager in the bell, per-game retry and grouped
Library Health findings; SteamGridDB/Steam/IGDB covers, IGDB/Steam/GOG descriptions,
GOG icon/background fallbacks, interleaved persistent jobs and resolved failure
history. Native HLTB site lookup stores suggested versus user-selected estimates
and preserves manual/imported values. Startup/15-minute connection checks refresh
BOHCA sessions where supported, display Active only after live verification, and
provide notification/source/key repair actions. Sources use equal-size cards and
unique widget scopes. Sidebar list mode opens details in the main area; reversible
source-priority duplicate hiding retains every record.

The redundant Overview heading and independent section rules are removed;
playtime sits at the hero's upper right. Card logos have equal left/bottom padding
and manually positioned detail content no longer advances the parent's cursor.
See METADATA-AND-CONNECTION-HEALTH.md for behavior, protocol references and limits.


Follow-up validation: 118 workspace tests passed, one optional live test ignored;
15 application tests passed again after scoped duplicate filtering. Formatting,
workspace/all-target Clippy and dependency license/source checks passed. Native
visual and live-provider acceptance remain distinct from these checks.

The rebuilt application also passed an idle native smoke on the isolated offline
backup, then opened the normal 780-game library through the desktop-shell
launcher. Startup reported 30 hidden duplicate entries and completed live
connection checks. This does not establish inventory completeness or a new FPS
benchmark.
