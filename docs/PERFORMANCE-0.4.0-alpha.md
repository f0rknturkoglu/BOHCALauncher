# 0.4.0-alpha measurements — 2026-10-16

Engineering alpha; individual observations, not completed v1 performance
acceptance. Previous reports remain unchanged. Windows 10 Pro 19045, i7-7700HQ,
31.9 GiB RAM, GTX 1050 Ti; Rust 1.99.0 MSVC, DX12/VSync, 120 cap, swapchain
latency 2. Measured display mode remains 60 Hz. No display settings were changed.
No screenshots/browser automation.

Final Windows executable: 0.4.0-alpha, unsigned, 23,142,912 bytes.
SHA-256: 30CD80C8BDC366CCCF7575288B454801BC3754EDFBC259CF067103C9457D6330.

## Account inventory work

Native Rust account_benchmark generates 10,000 synthetic GOG export rows, parses
the upstream shape, imports twice in isolated schema 4 SQLite, loads the library
and computes candidates. No credentials, HTTP or production data are used.
Generated fixtures remain under ignored target directories.

| Optimized operation | ms |
|---|---:|
| Parse 10,000-row selected JSON | 25.92 |
| First transactional import | 3,923.31 |
| Repeated import | 2,893.79 |
| Library load with provenance/identities | 160.14 |
| Identity generation | 80.54 |

No-op updates: 0. Catalog/canonical games: 10,000. Installed/launch profiles: 0.
Automatically queued metadata jobs: 0. Candidates: 0 (single-source fixture).
The existing paired-store 10k identity test remains; this single-store candidate
count is not comparable with historical paired-store timings. DB work runs off
egui rendering; the caller gets one library update, not per-record texture resets.

Debug observation: parse 102.38 ms/import 7,291.84 ms/no-op 4,157.30 ms/
load 317.83 ms/identity 191.71 ms. These are not release UI measurements.

## Real saved library, offline

A READ_ONLY SQLite online backup captured 1,232 canonical games, 217 Amazon
records/217 cached observations, 14 history rows, seven identity suggestions,
one job and six artwork references. Selected assets were separately copied and
remapped into the isolated cache. No production sync/migration/repair was replayed.
Debug migration/load/filter/search/identity/edit/restart scenario: 217 ms;
all profile IDs/preferences and canonical/catalog mappings survived restart.

Explicit --smoke-review renders grid, list, search, Sources, Health/identity and
details across eight seconds against the offline copy. Search found one result;
all phases retained 1,232 games and offline=true; exit 0. First recorded native
sample: first App::ui 640 ms, CPU UI p95 1.4493 ms, frame-start cadence about
58.53/s. Different surfaces are cycled; this is not a grid-only or presentation FPS
measurement. Final-binary repeat: first App::ui 576 ms, CPU UI p95 0.8795 ms,
frame-start cadence about 60.02/s; all review phases and exit succeeded.
Human visual review and arbitrary UI interaction remain separate.

## Native 10,000-game scrolling

Existing measure-windows.ps1 samples seconds 4–6 while the full 1288×847 outer
window is active, excluding teardown. Fixture is account-only, without artwork
or launch profiles, with per-copy provenance and product identities.

First sample: working set 185.0 MiB, private commit 254.2 MiB, peak working set
187.4 MiB, first App::ui 683 ms, CPU UI mean 1.025 ms/p95 1.791 ms,
frame-start cadence 60.02/s, exit 0. Historical 0.3 measured 175.4 MiB on a different
synthetic layout; this is not a controlled before/after trial. No texture-limit,
VSync or GPU-backend change was made.

Final-binary repeat (same 10k fixture): working set 185.0 MiB, private commit
255.2 MiB, peak working set 189.9 MiB, first App::ui 587 ms, CPU UI mean
0.771 ms/p95 1.178 ms, frame-start cadence 59.69/s, exit 0. Window handle appeared
at 170.8 ms; this is not a rendered/library-ready measurement. Repeats were
required after final eligibility/launch corrections, not controlled cache trials.

The 150 MB target is unmet in this fixture. Cache-uncontrolled sub-second UI
observations do not close the cold-start gate. Actual 120/144/240 Hz presentation,
clean-machine behavior, artwork-heavy cold/warm runs and peak memory with larger
real exports remain unverified. CPU UI times/frame starts exclude GPU presentation.
