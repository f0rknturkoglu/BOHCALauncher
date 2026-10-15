# 0.3.1 stability milestone — 2026-10-16

Local milestone, followed immediately by 0.4 account work. No publication.

- Complete-source installation disappearance requires explicit review, including
  one-game libraries. The existing 10-copy/half-source guard remains. Partial
  snapshots preserve prior installations; routine individual uninstalls work.
- Additive schema 4 stores entitlement origin, account scope and first/last
  observation. Existing Amazon positives become cached/unverified at their old
  observation time; other old positives remain legacy/unverified. No license is
  inferred from cached LIVE. Canonical/catalog IDs and the old entitlement
  projection are retained. Recovery backup precedes migration; restore upgrades
  a copy. Older JSON imports derive conservative provenance.
- Offline preference suppresses new provider work and pauses active asset jobs.
  API and CDN 429/503 responses share bounded Retry-After backoff. Missing managed
  thumbnails regenerate from completed originals without downloading. Decode and
  atomic-file limits remain; failed-thumbnail bookkeeping is bounded to 1,024.
- Details show provenance/time and installation paths, and hide Launch when no
  launch profile exists. Completed automatic artwork jobs reuse selected assets.

Focused database/metadata tests pass: 1/3/8/20/100-source disappearance, reviewed
removal, individual uninstalls, synthetic 217-record v3 migration/JSON roundtrip,
v1/v2 upgrades/restores, locks, queue restart and 2,000-game/8,000-job batch,
HTTP 401/403/429/503, truncated responses and local thumbnail regeneration.
Clippy with warnings denied passes across workspace/all targets.

Real library acceptance used a READ_ONLY SQLite online backup into an ignored
isolated directory. Actual counts: 1,232 canonical games, 217 Amazon records,
217 cached observations, 14 history rows, seven identity suggestions, one job,
six artwork references. Backend migration/load/filter/search/identity/restart
scenario took 201 ms in this debug observation. User edit/favorite and existing
preferred-profile IDs survived restart. This is backend timing, not GUI startup
or display FPS. Production sync was not replayed; private data was not committed.
Native grid/list and final packaging validation continue with 0.4.

HTTP range resume is deliberately not added: interrupted bodies restart safely.
No fresh live-provider authorization was exercised in this stability milestone.
