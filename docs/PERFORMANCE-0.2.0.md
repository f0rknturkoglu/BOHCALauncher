# 0.2.0 measurements — 2026-10-16

Engineering alpha; v1 performance acceptance remains open. This is a new baseline,
not a claim that the memory/high-refresh targets have been achieved.

Windows 10 Pro 19045, i7-7700HQ, 31.9 GiB RAM, GTX 1050 Ti DX12, same drivers as
PERFORMANCE.md. Requested viewport 1280×820 points; outer HWND 1288×847 px.
Release SHA-256: `049B88CB7F9B90DB486CF1D98F1CA3431D5F335391F78495C22D1D43F723B7E7`.
The previous BOHCA instance was closed and no compilation was running during
this matrix. Each case is one eight-second observation, not a statistical bound.

The monitor containing the measured HWND reports **60 Hz** via MonitorFromWindow,
GetMonitorInfoW and [EnumDisplaySettingsW](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-enumdisplaysettingsw).
This is the current mode, not a statement about the monitor's maximum capability.
No Windows display setting was changed. VSync remained enabled in every run.

## Frame caps and observed UI cadence

Frame-start intervals use one sample per native egui frame, excluding duplicate
layout passes and the first two seconds. CPU UI time excludes pacing sleep and
GPU presentation. Frame-start cadence is **not an ETW/PresentMon presentation
measurement** and does not establish every frame's visible delivery.

| Games | Selected cap | Display Hz | Observed UI frames/s | p95 start interval ms | p95 UI CPU ms |
|---:|---:|---:|---:|---:|---:|
| 100 | 60 | 60 | 58.60 | 17.513 | 1.166 |
| 100 | 120 | 60 | 60.02 | 17.290 | 1.054 |
| 100 | 144 | 60 | 60.02 | 17.182 | 1.112 |
| 100 | 240 | 60 | 60.02 | 17.304 | 1.065 |

The 60/120/144/240 controls apply real maximum frame-start pacing, retain VSync
and do not create an idle repaint loop. Higher targets require matching current
display modes and suitable hardware. 120/144/240 Hz presentation is **unverified**
under this machine's current measured mode. The 60 cap observation is also below
a strict sustained-60 threshold; no exact-rate guarantee is made.

## Library scaling at the 120 FPS cap, 60 Hz display

Synthetic fixtures contain no artwork and never seed production data. Memory
samples are taken during seconds 4–6 while the full window is open. MiB is
1,048,576 bytes; private commitment is distinct from working set.

| Games | First UI ms | Working set MiB | Private MiB | UI frames/s | p95 UI CPU ms |
|---:|---:|---:|---:|---:|---:|
| 0 | 1,153 | 152.9 | 219.8 | 60.02 | 0.277 |
| 100 | 1,173 | 154.5 | 223.1 | 60.02 | 1.054 |
| 2,000 | 1,198 | 162.8 | 229.0 | 60.02 | 1.036 |
| 10,000 | 1,202 | 179.5 | 250.1 | 60.02 | 1.074 |

The **150 MB memory target is not met**. First-UI observations are above one
second and do not imply artwork/library readiness. Filesystem/driver caches were
not forcibly cleared; a complete cold/warm benchmark remains necessary.

One exploratory 100-game run with swapchain frame latency 1, otherwise the same
120 cap/60 Hz mode, observed 150.4 MiB working set, 215.4 MiB private, 60.01 UI
frames/s and 1.309 ms p95 UI CPU. It is not enough evidence to change the default
latency of 2 or claim the memory target. The override is developer-only.

## Persistence and live provider verification

- 22 default offline tests passed, including a 2,000-game/8,000-asset queue,
  restart checkpoints, stale claims, per-kind locks, schema 1 upgrade/restore,
  reference-preserving cache cleanup and the real worker's scoped batch controls.
- An explicitly selected ignored live worker test passed in 13.092 seconds:
  Portal 2's grid/hero/logo/icon plus IGDB were queued, paused after an asset
  completed, restarted and resumed. All five tasks completed; existing completed
  asset paths and user title/genre overrides were preserved.
- Direct live SGDB/IGDB probe passed all four kinds, including ICO decode, and
  six structured metadata fields. The Steam account API returned 1,014 owned
  games; import preserved local records/corrections and produced 1,015 canonical
  library records. No user game was launched by these checks.

## Reproduction and open gates

```powershell
cargo build --release --locked -p bohca-app --bin bohca
.\scripts\measure-windows.ps1 -Counts 100 -Scroll -Fps 60
.\scripts\measure-windows.ps1 -Scroll -Fps 120
.\scripts\measure-windows.ps1 -Counts 100 -Scroll -Fps 144
.\scripts\measure-windows.ps1 -Counts 100 -Scroll -Fps 240
.\scripts\measure-windows.ps1 -Counts 100 -Scroll -Fps 120 -FrameLatency 1
cargo nextest run --workspace --locked
# Explicit opt-in: requires the user's SGDB/IGDB credentials and network
cargo nextest run -p bohca-app --run-ignored only -E 'test(live_metadata_worker_preserves_completed_assets_across_pause_and_restart)'
```

Raw matrix data is `target/benchmark-default-default-scroll-*-latency*.json`.
Remaining gates: realistic artwork cache miss/hit/eviction and active-job matrices;
cold/warm launches; heap/GPU baseline profiling; native presentation/frame pacing
traces; matching 120/144/240 Hz modes; multi-machine drivers and clean Windows
installation/upgrade/uninstallation. No screenshot/browser automation was used.
