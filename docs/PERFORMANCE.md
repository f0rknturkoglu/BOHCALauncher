# Performance reports

Current measurements: [0.6.0](PERFORMANCE-0.6.0.md).
Previous: [0.4.2-alpha](PERFORMANCE-0.4.2-alpha.md), [0.4.1-alpha](PERFORMANCE-0.4.1-alpha.md), [0.4.0-alpha](PERFORMANCE-0.4.0-alpha.md).
Historical reports: [0.3.0-alpha](PERFORMANCE-0.3.0-alpha.md), [0.2](PERFORMANCE-0.2.0.md).

The 150 MB/sub-second and high-refresh presentation gates remain open.

## Original 0.1 report (historical)

# Performance — measured 2026-10-15

Version 0.1.0 is an engineering alpha. **The v1 performance gate is open.**
The 150 MB memory target has not been met. No sustained 60 FPS claim is made.

## Environment and method

Windows 10 Pro 19045; Intel Core i7-7700HQ (8 logical CPUs); 31.9 GiB RAM;
NVIDIA GTX 1050 Ti, driver 32.0.15.8266; Intel HD 630, driver 31.0.101.2141.
Rust 1.99.0 MSVC, optimized release, native egui/eframe 0.37 and wgpu 30.
DX12 with the default high-performance NVIDIA adapter was confirmed in logs.
The requested viewport is 1280×820 points; measured outer window 1288×847 px.

Fixtures are isolated synthetic libraries in `target/bench-fixtures`, containing
no artwork, provider credentials or user games. They never seed production data.
Native smoke mode runs for eight seconds, optionally scrolling the real grid.
Memory is sampled during seconds 4–6 while the full window is visible, excluding
window teardown. Working set and private committed bytes are distinct measures;
MiB means 1,048,576 bytes. No screenshots or browser automation were used.

First UI frame measures process-main entry to App::ui, excluding process creation
and without asserting library/artwork readiness. OS/filesystem caches were not
cleared or controlled; these are individual observations, not statistically
established startup bounds.
UI CPU timings cover App::ui only, excluding GPU submission/presentation and
frame pacing. They do not establish FPS or end-to-end input latency.

## Native release observations

| Synthetic games | Mode | First UI ms | Working set MiB | Private MiB | Mean CPU UI ms | p95 CPU UI ms |
|---:|---|---:|---:|---:|---:|---:|
| 0 | idle | 1,554 | 148.5 | 212.7 | 1.262 | 7.836 |
| 0 | scroll | 1,630 | 148.5 | 212.8 | 0.184 | 0.285 |
| 100 | scroll | 1,121 | 150.1 | 216.8 | 0.574 | 0.968 |
| 2,000 | scroll | 1,163 | 155.0 | 220.5 | 0.760 | 1.353 |
| 10,000 | scroll | 1,161 | 171.6 | 238.9 | 0.651 | 1.177 |

All listed runs opened a native HWND and exited with code 0. The empty-library
148 MiB working set already exceeds 150 decimal MB; private commitment is also
above target. Drawing is virtualized, while whole-library DTOs/search indexes
remain resident. GPU/driver baseline and snapshot allocation need profiling.
Earlier runs of the same UI before the final database ownership fix observed
601–658 ms first frames and 148.3–172.0 MiB working sets. The final table above
shows startup variability: a sub-second warm-launch guarantee is not established.
The final scrolling matrix ran without another BOHCA instance or active build.
Release executable SHA-256:
`32D89A61448CB2165C885BE2B2EA669C76B28ED13360D6B7A8BD5A40627DDCBC`.
This is the initial engineering baseline before the clipboard/WinCred follow-up.
The full performance matrix has not been repeated for that follow-up binary;
its current artifact hashes are in dist/SHA256SUMS.json.

An exploratory Intel low-power run used 192.5 MiB working set at idle and
206 MiB with 10,000 scrolling records. Low-power is therefore not the default.
Conditions were not a controlled hardware comparison. Earlier Vulkan/DX12
figures sampled a closing 6×6 window and are discarded; they cannot establish
a causal backend memory improvement. DX12 is the measured current baseline.

## Database operations

One release invocation, fresh isolated SQLite databases; no network or images.
Cached search averages 100 queries with black_box barriers to prevent hoisting.
These are operation timings, not UI-frame work; SQLite runs on the worker.

| Games | Initialize ms | Snapshot import ms | Library load ms | Cached search ms | Health ms | Backup ms |
|---:|---:|---:|---:|---:|---:|---:|
| 0 | 36.025 | 7.262 | 0.526 | 0.000072 | 0.119 | 21.733 |
| 100 | 33.322 | 17.608 | 1.243 | 0.006256 | 0.467 | 22.875 |
| 2,000 | 32.057 | 189.855 | 15.735 | 0.219278 | 2.791 | 47.541 |
| 10,000 | 31.501 | 1,806.408 | 111.235 | 1.024667 | 13.711 | 99.822 |

## Reproduction and remaining gates

```powershell
cargo build --release --locked -p bohca-app
cargo run --release --locked -p bohca-database --example benchmark -- --export-dir target\bench-fixtures
.\scripts\measure-windows.ps1 -Counts 0
.\scripts\measure-windows.ps1 -Scroll -MaxP95FrameMs 25
```

Raw native samples/logs remain under `target/benchmark-*.json` and fixture log
directories. Database observations can be captured from the example's JSONL
stdout. The script restores RUST_LOG afterward. `-MaxFirstFrameMs`,
`-MaxWorkingSetMiB` and `-MaxP95FrameMs` make a run fail when it exceeds them.

Required before v1: cold/warm artwork libraries at every size; thumbnail cache
miss/hit and eviction; active/restarted/cancelled provider jobs; actual frame
presentation/scroll latency; memory profiling and reduction; multi-machine
driver testing. User-authorized live SGDB/IGDB checks subsequently passed via
provider_probe; this does not establish provider-load performance bounds. Steam
account API validation still requires the user's Steam Web API key/privacy setup.
Grid-only artwork and missing cache quota/cleanup remain functional limitations.

## Build and verification

`cargo fmt --all -- --check`, workspace/all-target Clippy with `-D warnings`,
16 focused nextest tests, cargo-deny license/source checks, cargo-audit and
cargo-machete passed. The native manual-launch test uses a known Windows system
utility, never a user game. Local Steam scanning imported three installed games
into a separate test library; no account entitlement was inferred.

Portable ZIP and Inno Setup installer were compiled locally. The release PE
has native icon/version resources and requires the Microsoft Visual C++ x64
runtime. Packages are unsigned. Clean-machine install/uninstall and final
release security review have not been completed. No remote publication occurred.
