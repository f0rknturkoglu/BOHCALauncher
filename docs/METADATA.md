# Metadata pipeline

Metadata and installed-game discovery are independent. BOHCA starts with no keys
and no network. Configure optional credentials in Settings; secrets go to Windows
Credential Manager, current-user generic targets `BOHCA Launcher/<slot>`, never
SQLite, exports or logs. The first alpha's PasswordVault is a legacy read fallback.
New writes use WinCred because PasswordVault.Add hung on the development machine.

- SteamGridDB: user API key; the manual picker requires game/edition confirmation.
  Steam App IDs can use exact-ID artwork lookup. Grid/hero/logo/icon selectors
  load bounded CDN previews and save selected originals plus kind-sized thumbnails
  atomically. PNG/JPEG/WebP/ICO decoding is explicitly allowed and bounded.
- IGDB: user Twitch Client ID + user-obtained app access token. There is no
  bundled confidential client secret and no desktop token-minting shortcut.
  Manual search results require confirmation. The whole-library action can also
  accept a unique exact full-title match without replacing an existing identity.
  Structured fields include title/description, genres, platforms, developers,
  publishers, release date and aggregate rating. User overrides retain precedence;
  structured-field and artwork locks can be cleared independently in details.

[IGDB authentication/rate limits](https://api-docs.igdb.com/#authentication),
[SteamGridDB API](https://www.steamgriddb.com/api/v2).

## Durable queue

Each game/provider/artwork-kind has one job. Pending → running → completed, pending retry,
failed or cancelled; attempts, error and next due time persist. Restart recovers
running jobs to pending. Two job tasks run concurrently. HTTP requests share a
two-permit semaphore and a 500 ms request-start gate (below IGDB's 4 req/s limit).
Failures back off exponentially with jitter and become failed after five tries.
Numeric Retry-After on API 429/503 delays the shared request-start gate (1–3600 s;
60 s fallback). Rejected 401/403 authorization pauses the queue until credentials
are updated and the user resumes it. Missing credentials also pause scheduled work.
Health can retry failed jobs. Global cancellation stops queued/running metadata
jobs and marks source scans cancelled; applying a cancelled snapshot is refused.
Library Metadata batches target the current filtered view, skip protected/current
assets and require confirmed mappings except for exact Steam-ID artwork lookup.
Per-game cancellation, global pause/resume, failed retries and cancelled-task
resume are available. Batch inserts commit together; stale claim generations
cannot finish or replace a newly claimed operation.

Jobs resume per asset/game, not per HTTP byte range. A partially transferred file
is retried rather than exposed as a finished asset. Manual artwork picker requests
become durable once the user selects a candidate URL. HTTP has connection/total timeouts;
unauthorized/rate-limit responses become actionable errors. Keys in Steam query
URLs are removed from transport errors before logging.

## Identity, overrides and caches

No ambiguous name match is accepted automatically. Explicit provider IDs are
persisted with user_approved precedence. User-locked title/description wins over
provider fields; manual artwork selection locks the grid against automatic refresh.
The grid picker can replace a previous manual choice. Original provider field
values remain in metadata_values for provenance.

Artwork accepts HTTPS only, no credentials/custom ports/redirects and only the
approved CDN hosts of the providers. API bodies are limited to 8 MiB, originals 20 MiB,
previews 4 MiB. Image decoding is format-sniffed, bounded to 8192 pixels per
dimension and 64 MiB allocation. Disk writes use temporary files and no-clobber
commit. Rendering loads thumbnails lazily into a bounded memory-aware GPU cache
(up to 512 textures or 160 MiB RGBA, never evicting visible cards, max 8 uploads
per frame) via a viewport-aware priority queue and four dedicated local decoder
threads. Pre-sized thumbnails skip redundant resampling during decode. Decode and
network work stay strictly off the UI thread.

Disk cache cleanup is a soft quota, default 1024 MiB (configurable 64–16384).
Automatic maintenance runs at most once per minute; the manual cleanup action
also removes eligible unused files below quota. Only recognized BOHCA UUID
filenames directly inside the cache are touched. Current DB references,
unmanaged files, directories/symlinks and files younger than five minutes are
preserved. Selected assets may exceed quota; they are never silently evicted.
Import/restore waits for maintenance, avoiding races with newly restored paths.

## Partial v1 scope

Live SteamGridDB and IGDB authorization was verified on 2026-10-15 using the
user's credentials. The opt-in `bohca-app/examples/provider_probe.rs` exercised
real search, exact Steam-ID grid lookup, CDN preview/original/thumbnail, job
restart and persistence; IGDB search and title/summary retrieval also passed.
The user's Client Secret was used once outside the application to obtain the
app token, then discarded. Only Client ID/access token are stored; expired
tokens still need replacement. The application has no embedded Client Secret.
Offline tests cover asset validation, decode/write limits and durable jobs.
The expanded live probe passed hero/logo/icon lookup/download/persistence, plus
six structured IGDB fields. Tests cover 2,000 games/8,000 asset jobs across restart,
stale completion rejection, locked fields/assets, safe cleanup and the real worker's
paused batch/deduplication/per-game cancel/resume flow without network requests.
Full interactive large-library/offline acceptance still remains. HTTP byte-range
continuation and richer cross-provider mapping candidate review remain unimplemented.
Fixed provider priorities are shown in Settings;
editable priority ordering is not implemented. Cache misses show honest placeholders.

## 0.3.1/0.4 closure

Both API and CDN 429/503 responses share the bounded Retry-After gate (1–3,600
seconds, default 60). Fixture HTTP tests exercise 401/403, 429/503 and truncated
bodies without real keys; errors omit URLs and response bodies. Atomic completed
originals are retained. Missing managed thumbnails regenerate locally. Automatic
recovery jobs can reuse a completed selected asset instead of downloading it
again; explicit new selections remain separate. Failed-image bookkeeping is
bounded and the existing texture/pending/decode limits remain. Offline preference
prevents dispatch and pauses jobs; restart preserves queued/completed work and
user locks. Account snapshot imports queue no enrichment automatically.

## 0.5.0 game page, completion times and artwork

The game page surfaces provider fields, per-kind artwork with lock state, and a
**Restore provider artwork** action that clears that kind's lock and re-queues the
download. **Find missing metadata**, **Refresh information** and **Inspect /
correct match** reuse the existing provider clients and queue; no provider engine
was rewritten. A failed match never overwrites the existing game.

Whole-library progress now reports how many games miss at least one artwork kind
and how many lack structured information, alongside queued/running/completed/
failed/cancelled job counts. Existing IDs, unique exact-title matches, locks,
usable assets and active jobs still win, and restart does not re-enqueue
duplicate jobs.

Completion estimates are stored in `completion_times` and shown separately from
BOHCA playtime; see [completion times](COMPLETION-TIMES.md). Playnite artwork is
imported through the same bounded decode and atomic-write path as provider
downloads (`store_local_asset`), with `provider='playnite'` and the original file
path as provenance; locked artwork is never replaced. IGDB access tokens remain
user-supplied and manually replaced when they expire; no automatic token backend
is added.

## Home-page whole-library action

Download missing metadata scans all games independently of the current view.
Existing provider IDs and Steam app IDs are used directly; otherwise matching is
case/whitespace-normalized full-title equality with exactly one provider ID.
Edition/remaster words are retained. Automatic IDs are not marked user-approved
and cannot replace existing mappings. Ambiguous titles remain for manual review.
Usable artwork, artwork locks, structured metadata and active jobs are skipped.
A title edit while a search is in flight invalidates that match result. Cancel,
pause and offline transitions abort pending automatic requests. Setup explains
each optional key separately; Background jobs shows download progress and controls.
