# Implementation status — 2026-10-16

Current version: **0.4.0-alpha engineering alpha. Full v1.0 acceptance remains open.**
Started at main 120453f. Stability is local commit b558166; account work follows
in a separate local commit. No push, tag or GitHub release is authorized here.

## 0.3.1 stability closure

- [x] Complete-source disappearance guard for any nonzero size; partial scans
  preserve installations, routine individual uninstalls work, mass proposals
  require explicit review of a fresh scan.
- [x] Additive schema 4 records origin/scope/time. Old Amazon positives remain
  cached/unverified at their original timestamps; canonical/catalog IDs and
  positive entitlement projection are preserved. Recovery backup before migration.
- [x] API/CDN bounded Retry-After gate, authorization/truncated-body fixtures,
  offline dispatch preference, local missing-thumbnail repair, completed-asset
  reuse, bounded failed-image bookkeeping and existing texture/decode limits.
- [x] Queue restart/pause/cancel/locks and old schema/JSON compatibility retained.
- [x] 1/3/8/20/100 regressions and synthetic 217-record Amazon v3 migration.
- [x] Real READ_ONLY online-backup acceptance: 1,232 games, 217 Amazon records,
  seven identity suggestions; edits and preferred profiles survive restart.
- [x] Separate local milestone; 39 tests passed at that boundary.

Details and the original 201 ms backend observation: [0.3.1](RELEASE-0.3.1.md).

## 0.4 account libraries

- [x] Official/upstream feasibility findings, with source links and client/scope
  eligibility limits in CONNECTORS.md. No copied OAuth client secrets.
- [x] Typed account states and distinct inventory/auth/request metadata. This is
  account infrastructure, not a functioning Epic/GOG OAuth implementation.
- [x] Native selected Legendary Epic JSON and LGOGDownloader GOG JSON import:
  bounded parsing, stable IDs, namespace/catalog/product identity, nested DLC,
  transactional duplicate/conflict/empty/cancellation handling. Fixture verified.
- [x] Local Epic manifests retain namespace/catalog IDs. Legacy AppName-only
  copies require a local rescan before association; identity conflicts roll back.
- [x] Imports are non-authoritative positive snapshots. No installation/launch
  inference, absence-based revocation, automatic merge or metadata flood.
- [x] One selected scope per source; changing labels requires disconnect. Historical
  scoped positives survive. Steam requests capture their requested SteamID64;
  filters/counts follow selected scope. User export labels are not verified IDs.
- [x] Sources capabilities/counts/status, timestamps and import/retry/cancel/
  disconnect; unsupported live-auth controls disabled with reasons.
- [x] Steam/Epic/GOG owned, Amazon cached, owned-uninstalled, subscription-observation
  and indexed duplicate-candidate views, preserving tags/favorites/saved filters.
- [x] Details show paths, provenance/scope/time and source identities. No Launch
  without profile. Allowlisted Open Store is a browser handoff, not installation.
- [x] Existing source profiles, user locks/merges/rejections/jobs/playtime survive.
- [x] Schema 1/2/3/4 backups/restores and old JSON supported; no credentials exported.
- [ ] **Blocked:** Epic live login/account verification/full owned pagination,
  refresh and revoke. No verified BOHCA-owned authorized full-library client.
- [ ] **Blocked:** GOG equivalent. No real Epic/GOG account inventory was imported;
  no mock success is represented as live verification.
- [ ] Amazon live and Xbox/Game Pass account services are not implemented.

## Validation and limitations

44 offline tests pass; one existing opt-in live metadata test stays skipped.
Coverage: source outages/uninstalls, provenance, v1/v2/v3 migration/history/
identity decisions, locks, queue pause/cancel/restart, HTTP 401/403/429/503 and
truncation, repeated/partial/failed/empty imports, scope changes/disconnect,
product conflicts, old JSON and offline worker dispatch. Mocks are not login proof.
Formatting and workspace/all-target Clippy with warnings denied pass.
Cargo deny licenses/sources and cargo audit also pass. No new third-party dependencies were added.

Final real-data acceptance used a fresh online-backup copy and separately copied/
remapped selected artwork: thumbnail repair cannot write into production.
Actual counts: 1,232 games, 217 Amazon cached observations, 14 history rows,
seven suggestions, one job, six artwork references. Debug backend scenario:
217 ms, edits/favorites/all preferred profiles and IDs preserved across restart.
Native offline review cycles grid/list/search/Sources/identity/details and exits
successfully; search narrowed to one result. This is not human visual UX review.

Optimized 10k synthetic import: parser 25.92 ms, import 3,923.31 ms, no-op 2,893.79 ms
with zero updates, library load 160.14 ms, identity 80.54 ms; zero metadata jobs.
DB work runs off the UI thread. See PERFORMANCE-0.4.0-alpha.md for native memory/
startup/CPU measurements and method limits. The 150 MB/cold-start/high-refresh
presentation gates remain open. No screenshots/browser automation were used.

Local versioned EXE/ZIP and Inno Setup installer retain version resources and
SHA-256 manifests. Unsigned engineering alpha; old packages are preserved.
No fresh live-provider validation or clean-machine installer acceptance is claimed.
Private payloads, credentials, generated fixtures and binaries remain outside Git.

Migration and remaining blockers: RELEASE-0.4.0.md. Historical reports remain in
PERFORMANCE-0.3.0-alpha.md and PERFORMANCE-0.2.0.md.
