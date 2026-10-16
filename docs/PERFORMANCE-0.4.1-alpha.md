# Performance — 0.4.1-alpha, 2026-10-16

Optimized Windows x64 MSVC binary, native egui/wgpu DX12. Same i7-7700HQ,
GTX 1050 Ti and 32 GiB system as the previous reports. This run's window was
on a **120 Hz** display, versus 60 Hz in the recorded 0.4.0 run. Requested UI
cap 120, swapchain latency 2, 1288×847 px outer window. No graphics defaults changed.

| Dataset, 8-second scrolling run | First UI frame | Working set | Private commit | UI CPU p95 | Frame-start cadence |
|---|---:|---:|---:|---:|---:|
| Real 1,751-game online-backup copy | 645 ms | 160.9 MiB | 227.3 MiB | 1.352 ms | 112.23/s |
| Synthetic 10,000-game fixture | 720 ms | 184.0 MiB | 254.7 MiB | 1.191 ms | 111.85/s |

The 0.4.0 10k run reported about 185 MiB and 1.178 ms p95 UI CPU. The new run
is comparable in scale, not a controlled statistical regression study: display
mode, active rendering cadence, caches and individual samples differ. Memory
is sampled at 4–6 seconds; private commit is not working set. CPU timings exclude
GPU submission/presentation; frame-start cadence is not proven presentation FPS.
First UI frame excludes process creation and does not prove all artwork is ready.
There was one sample per scenario; controlled cold startup remains unverified.

The real source was opened READ_ONLY and online-backed up before any acceptance
changes. Selected artwork was copied/remapped to keep thumbnail repair local.
Post-import copy: 1,751 games, 217 Amazon cached observations, 16 history records,
82 identity suggestions, one pre-existing job and six artwork references. Backend
acceptance was 278 ms; edits, favorites, IDs and preferred profiles survived restart.
Before delivery, the 1,232-game copy passed the same scenario in 274 ms.

Native offline review also visited grid/list/search/Sources/identity/details and
exited 0. No screenshots/browser automation or production test mutations were used.
Validated account delivery is separate: Epic 329, GOG 190 across two pages.
No metadata flood was queued. GOG saved-session verification ran in a new process
without another login. After completion, zero WebView2 processes referenced BOHCA's
GOG profile. No browser is started merely to show the library or during these
offline runs. On-demand authentication/browser peak memory was not measured.

Raw sanitized measurements: [real](performance/v041-real-scroll.json),
[10k](performance/v041-10k-scroll.json). The benchmark fixtures and build outputs
were cleaned after packaging; the versioned deliverables are under dist/ locally.
The 150 MB target, controlled cold startup, stable 120/144/240 Hz presentation,
artwork-heavy stress and clean-machine/runtime-absent acceptance remain open.
