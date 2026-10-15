# 0.3.0-alpha measurements — 2026-10-16

Engineering alpha. This report records observations, not completed v1 performance
acceptance. Historical 0.2 results remain in PERFORMANCE-0.2.0.md.

Release SHA-256: F61701252414AA75343F0FEC5F3358A57E776191A99D06804AB73C9243841D26.
Windows 10 Pro 19045, i7-7700HQ, 31.9 GiB RAM, GTX 1050 Ti, default DX12/VSync,
120 FPS cap and frame latency 2. No graphics/display settings were changed.

## Source reconciliation and indexed identity

Release m2_benchmark uses isolated temporary databases, two stores with matching
title pairs and synthetic source IDs. No production library or credentials are
used. Each row is one observation after compilation finished. Import covers both
source snapshots. No-op rescans reobserve both; update rescans one source after
changing 1% of all titles. Candidate time includes approved-ID/decision lookup
and generation from an already loaded library; library-load time is separate.

| Catalog records / canonical games | Initial import ms | No-op rescans ms | No-op updates | Library load ms | Candidate scan ms | Comparisons / candidates | Changed records | Update rescan ms |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 2,000 | 360.05 | 275.67 | 0 | 21.40 | 16.12 | 1,000 / 1,000 | 20 | 101.31 |
| 10,000 | 2,900.26 | 1,339.17 | 0 | 80.38 | 81.69 | 5,000 / 5,000 | 100 | 738.76 |

No candidate report was truncated in these paired fixtures. Pathological repeated
title buckets are separately tested against hard limits. The field-history
(run_id,catalog_id) index avoids rescanning a whole run for every added record.
This benchmark checks scaling/functional counts, not a universal latency bound.

## Native window observations

The exported M2 fixtures contain two stores, no artwork and thousands of identity
suggestions; 1% of one source's titles have changed. They differ from the 0.2
single-store fixture. Two eight-second scrolling runs opened real HWNDs and
exited successfully without screenshots or browser automation. No compilation
or other BOHCA instance ran during these measurements. Ordinary desktop/client
background processes were not disabled.

| Games | Current display Hz | Observed UI frames/s | p95 frame-start interval ms | First UI observation ms | Working set MiB | Private MiB | p95 UI CPU ms |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 2,000 | 60 | 60.30 | 18.113 | 1,891 | 159.1 | 226.4 | 1.873 |
| 10,000 | 60 | 60.02 | 18.151 | 1,333 | 175.4 | 248.5 | 2.083 |

Outer window: 1288 x 847 px. Working/private memory is sampled during seconds
4–6; MiB is 1,048,576 bytes. UI CPU excludes pacing sleep and GPU presentation.
Frame-start cadence excludes duplicate layout passes and the first two seconds.
It is not a measured presentation rate or a strict sustained-FPS guarantee.
First UI observation is not a cold-start guarantee or full-library-ready metric.

The current display mode was 60 Hz. 120/144/240 Hz presentation remains unverified
on matching hardware/modes. 150 MB memory and sub-second startup targets remain
open. Compared with the historical 0.2 10k observation (179.5 MiB / 1.074 ms p95
UI CPU), this observation has higher CPU time; fixture/background differences and
single samples prevent attributing either CPU or memory differences to a change.
Broader repeated artwork/offline/active-job measurements remain M3/M5 work.

## Functional and real-source verification

- 36 default offline tests passed across 13 binaries; one opt-in live metadata
  test was skipped. Clippy all-targets -D warnings and rustfmt passed.
- Schema 1/2 upgrade, legacy count semantics, old JSON profiles, backup/restore,
  metadata/artwork locks, queue recovery and manual merge/split are covered.
- Amazon fixture tests cover absent/invalid schemas, cancellation, partial rows,
  duplicates, uninstalled entries, missing directories and unchanged external
  main/WAL/SHM bytes. Native DPAPI tests use synthetic data.
- Actual installed Amazon DB: supported schema, zero installed records.
  Actual cached account DB: 217 validated game entitlements. The isolated Rust
  probe repeated their import with zero updates and inferred zero installations.
- At the user's request, these Amazon observations were then imported with
  recovery/extra backups: 1,015 prior canonical games retained, 1,232 total,
  seven reviewable cross-store suggestions. No automatic merge or Steam resync.
- No populated real Amazon installed library was available. Live SGDB/IGDB
  requests and clean-machine installer lifecycle were not rerun for this milestone.

## Reproduction

```powershell
cargo run --release --locked -p bohca-database --example m2_benchmark
# Fresh export destination; backup refuses to overwrite an existing fixture:
cargo run --release --locked -p bohca-database --example m2_benchmark -- --export-dir target\m2-fixtures-fresh
cargo build --release --locked -p bohca-app
.\scripts\measure-windows.ps1 -FixtureRoot (Join-Path $PWD 'target\m2-fixtures-fresh') -Counts 2000,10000 -Scroll -Fps 120 -ReportName benchmark-0.3.0-alpha-m2-repeat
cargo run --locked -p bohca-connectors --example amazon_probe
```

Raw local observations: target/m2-benchmark-0.3.0-alpha.jsonl and
target/benchmark-0.3.0-alpha-m2-scroll-120.json. They remain ignored build output.
