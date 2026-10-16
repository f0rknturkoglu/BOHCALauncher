# Performance — 0.4.2-alpha, 2026-10-16

Optimized Windows x64 MSVC, native egui/wgpu DX12. Intel i7-7700HQ,
GTX 1050 Ti, 32 GiB RAM; Windows 10 Pro 19045. Display measured **120 Hz**,
UI limit 120, frame latency 2, outer window 1288×847. Graphics defaults unchanged.

| Scenario | Process → first UI frame | Internal first UI frame | Working set | Private commit | UI CPU p95 | Frame-start cadence |
|---|---:|---:|---:|---:|---:|---:|
| Real 1,751-game native-account copy, idle | 691.2 ms | 679 ms | 160.6 MiB | 226.9 MiB | 1.901 ms | Event-driven idle; not sampled |
| Real 1,751-game native-account copy, scrolling | 640.9 ms | 628 ms | 161.2 MiB | 229.0 MiB | 1.445 ms | 112.14/s |
| Synthetic 10,000-game fixture, scrolling | 704.6 ms | 688 ms | 182.9 MiB | 253.1 MiB | 1.435 ms | 111.91/s |

Memory is sampled at 4–6 seconds, before window teardown. MiB is 1,048,576 bytes;
private commit is not working set. UI CPU excludes GPU submission/presentation;
frame-start cadence does not prove GPU-presented FPS. HWND-ready times were
99.7/120.4/154.8 ms respectively and only show a native window handle, not usable
library/artwork readiness. Process-to-first-frame uses process start and the first
UI log timestamp; internal first-frame timing starts after process entry. Do not
add those elapsed values together. The measurement script now records both scopes.

These are individual, environment-specific samples with uncontrolled OS/driver/
filesystem caches. They do not establish controlled cold startup, full artwork
readiness, statistically unchanged performance or sustained 120/144/240 Hz delivery.
Samples ran separately with no concurrent BOHCA review window. Daily log parsing
excludes older processes, so an idle sample cannot inherit an earlier scroll cadence.

Compared with historical 0.4.1 scrolling samples (160.9 MiB real / 184.0 MiB
synthetic), memory remains in a similar range. The real copy now contains native
Epic observations alongside preserved helper history. No renderer rewrite or
artificial working-set trimming was used. **The 150 MiB target remains unmet**;
the provider replacement does not justify speculative graphics/cache changes.

The real source was opened READ_ONLY and online-backed up. Selected artwork was
copied/remapped so thumbnail repair stayed in the fixture. Current copy: 1,751
games, 217 Amazon records, 19 history entries, 82 identity suggestions, one existing
job and six artwork references. Backend validation took 319 ms, including edits,
preferred profiles and restart preservation. Synthetic fixture creation used a
debug-only storage harness; its backend timings are not release performance claims.

Native storage diagnose and eight-second offline review (grid/list/search/Sources/
identity/details) exited 0. No account browser started merely to open the library.
After real Epic/GOG account work and review, the profile-scoped process query found
zero BOHCA WebView2 processes. Active-sync GUI memory and transient sign-in/browser
peak memory were **not measured**; no combined-process memory claim is made.

Raw sanitized observations: [real idle](performance/v042-real-idle.json),
[real scroll](performance/v042-real-scroll.json), [10k scroll](performance/v042-10k-scroll.json).
The native EXE is 23,920,640 bytes. Versioned EXE/ZIP/installer and SHA-256 sidecar
are local outputs under dist/. Packages do not contain these fixture databases or
account sessions. Clean Windows 10/11 VM install/uninstall, missing-runtime cases,
signing, artwork-heavy stress and controlled cold-start/presentation gates remain
unverified. No clean VM was supplied/used; installer compilation is a separate check.
