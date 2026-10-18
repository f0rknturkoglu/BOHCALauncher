# Performance — 0.6.0 Real-Artwork Library Scrolling Report (2026-10-17)

## Workload & Methodology

Unlike earlier synthetic text-only benchmarks, 0.6.0 was profiled and verified against SQLite online backups of the user's real artwork-heavy library without modifying the production database:

1. **`real-perf-copy` (Real User Library Backup)**:
   - **779** canonical games, **2,098** real cached PNG thumbnails (`grid`, `hero`, `logo`, `icon` totaling ~432 MB on disk).
2. **`real-perf-2100` (2,100-Game Scaled Real-Artwork Library)**:
   - **2,100** canonical games, **7,280** artwork asset rows referencing real cached PNG thumbnails on disk.

Each `--smoke-scroll` run exercises a 7-second automated scroll trajectory across the native `eframe`/`wgpu` DX12 grid:
- `0.0s – 2.5s`: Normal mouse-wheel scrolling down (`600 px/s`).
- `2.5s – 4.5s`: Fast mouse-wheel scrolling down (`2,400 px/s`).
- `4.5s – 7.0s`: Direction reversal scrolling back up (`2,520 px/s`) across previously visited rows to measure GPU texture cache hit behavior.

---

## Root Causes Identified in 0.5.0

1. **Per-frame UI-thread filesystem checks (`GetFileAttributesW`)**: `App::metadata_action` executed `a.path.is_file() || a.thumbnail.is_file()` for every artwork asset of every game on every frame (~4,196 syscalls/frame on 779 games; ~14,560 syscalls/frame on 2,100 games).
2. **48-texture GPU LRU thrashing**: `const TEXTURES: usize = 48;` evicted visible/recent grid covers after scrolling just 2–3 rows, forcing repeated disk reads and PNG decodes when reversing scroll direction.
3. **FIFO 16-item pending queue & duplicate decode requests**: Off-screen rows from earlier scroll positions starved newly visible rows, and decoded thumbnails waiting for upload could be re-requested before upload completed.
4. **Per-card `Game` cloning & $O(N)$ texture size scan**: `App::card` cloned full `Game` records (including metadata maps, asset vectors, copies, and completion times) for every visible card, while `paint_texture` linearly scanned `self.textures`.
5. **Main-thread `ColorImage` RGBA copy & redundant thumbnail resampling**: `ColorImage::from_rgba_unmultiplied` ran on the UI thread, and `decode_thumbnail` resampled already-sized cached thumbnails (`<= 960x480`).
6. **Sub-2 ms `FramePacer` sleep overshooting**: `thread::sleep` on sub-2 ms intervals overslept by ~15.6 ms due to the default Windows timer quantum.

---

## Before vs. After Measurements

| Metric | `real-perf-copy` (779 Games, 2,098 PNGs) — BEFORE (0.5.0) | `real-perf-copy` (779 Games, 2,098 PNGs) — AFTER (0.6.0) | `real-perf-2100` (2,100 Games, 7,280 Assets) — BEFORE (0.5.0) | `real-perf-2100` (2,100 Games, 7,280 Assets) — AFTER (0.6.0) |
|---|---:|---:|---:|---:|
| **Mean UI CPU (`mean_ui_ms`)** | `31.07 ms` | **`9.86 ms`** (**3.15x faster**) | `76.84 ms` | **`9.39 ms`** (**8.18x faster**) |
| **Median UI CPU (`p50_ui_ms`)** | — | **`7.30 ms`** | — | **`7.12 ms`** |
| **p95 UI CPU (`p95_ui_ms`)** | `43.12 ms` | **`16.65 ms`** (**2.59x faster**) | `99.24 ms` | **`15.36 ms`** (**6.46x faster**) |
| **p99 UI CPU (`p99_ui_ms`)** | — | **`28.04 ms`** | — | **`30.18 ms`** |
| **Frames in 7s (`frames`)** | `205` | **`216`** | `91` (`12.22 FPS`) | **`217`** (`30.00 FPS`) |
| **Texture Cache Hits (`tex_hits`)** | — | **`2,784`** | — | **`3,580`** |
| **Texture Uploads / Cached** | — | **`90 / 90`** (`52.73 MiB`, `0` evictions) | — | **`108 / 108`** (`63.28 MiB`, `0` evictions) |
| **Mean Decode Time (`decode_mean_ms`)** | — | **`6.60 ms`** (max `11.40 ms`) | — | **`5.71 ms`** (max `14.28 ms`) |
| **Request → Decode Complete (`request_to_decode_mean_ms`)** | — | **`8.98 ms`** (max `31.49 ms`) | — | **`7.72 ms`** (max `27.61 ms`) |

> **Measurement Note (`0.6.1` clarification)**: `request_to_decode_mean_ms` (logged as `miss_to_cover_mean_ms` in initial `0.6.0` smoke output) measures the elapsed time from viewport thumbnail request enqueue to worker PNG decode completion (`requested_at.elapsed()`). Decoded `egui::ColorImage` buffers are uploaded on the next UI frame within the per-frame upload budget (`MAX_UPLOADS_PER_FRAME = 8`). In `0.6.1`, `App::events()` also removed unconditional `if !self.pending.is_empty() { ctx.request_repaint(); }` spinning so idle/settled viewports remain purely event-driven while background worker threads wake the UI via `repaint.request_repaint()` as each thumbnail decode finishes.
