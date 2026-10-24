# Implementation status — 2026-10-20

Current development build: **0.6.3**, **schema 9**. Native Windows
Rust/egui/wgpu library. Prior release notes and binaries remain historical;
these source changes do not publish a new tagged/binary release.

The 0.6.3 update adds automatic missing metadata/HLTB batches, fair field scheduling,
provider-specific health retries and consistent native styling. Legacy generated
fillers are repairable without overriding user edits. See
[0.6.3 release notes](RELEASE-0.6.3.md) for behavior and verification.

| Area | Status | Evidence / limit |
|---|---|---|
| Native accounts | Implemented | Steam OpenID identity; Epic OAuth and GOG/Amazon libraries; Microsoft Store license collection. BOHCA-owned sign-in windows share the application icon |
| Xbox acceptance | Live, partial | User reported 43 positive observations over 2 pages, with 1 unresolved catalog product after individual retry. This is successful partial coverage, not proof of complete account/Game Pass coverage |
| Xbox/Game Pass semantics | Implemented | Perpetual direct Full licenses separate from PC Game Pass / Ultimate access; access tied to account and capped at 24 hours. Omitted/unlocalized catalog entries preserve prior observations |
| Amazon live library | Implemented; live acceptance pending | Paginated full entitlement query, BOHCA device serial and final identity check; earlier cached 217-game acceptance remains historical/cache evidence |
| GOG inline login | Fixed; live acceptance pending | Separate invisible session probe every 5 seconds leaves login/MFA intact; visible window hides after account validation, inventory continues in background |
| Existing Epic/GOG acceptance | Retained | Earlier 329 Epic/four-page and 190 visible GOG/three-page results are recorded in RELEASE-0.4.2.md; broader MFA/federated/region checks remain open |
| Guided setup | Implemented | Eleven optional persisted steps, separate account/key inputs, Store region, local discovery and metadata action; Back/Continue remain accessible |
| UI and branding | Implemented | Larger Segoe UI, bold headings/buttons, contrast/spacing changes, scrollable sidebar, local provider logos and shared ICO; 519-game offline backup-copy visual check |
| Automatic metadata | Implemented | Bounded missing-field batches, existing IDs or sufficiently similar title matches, multi-provider fallbacks, and separate HLTB control. Locks, usable assets and active jobs are preserved; pause/cancel/offline controls remain effective. Metadata matches never merge ownership |
| Amazon entitlement state | Fixed (0.4.3) | Explicit `LIVE` only; missing/null/non-string state rejected; known tombstones skipped; malformed results preserve history |
| Game page & completion times | Implemented | Redesigned native page; per-copy ownership provenance; automatic anonymous HLTB lookup, cached community estimates and suggested/selected matches. Manual/imported completion times remain authoritative |
| Playnite import | Implemented | Read-only JSON file/folder import, lookup-table name resolution, preview, recovery backup, single-transaction apply, idempotent re-import |
| 0.6.2 visual and correctness work | Implemented; user acceptance pending | Cinematic full-page detail composition, shared Lucide/brand registry, animated sidebar, cached launch status, Playnite link identity and source-scoped filters; see DESIGN-0.6.2.md |
| Metadata / connection health | Implemented; user acceptance pending | Field-aware provider fallbacks, per-game retry, suggested/selected HLTB matches, live Active status, quiet startup/periodic checks and repair notifications; see METADATA-AND-CONNECTION-HEALTH.md |
| Library controls | Implemented | Collapsible sidebar, service/install/tag/score filters, transactional tag management, personal ratings and full searchable metadata job log |
| Additional sources | Implemented with limits | Ubisoft/Battle.net local discovery; itch.io API-key or configured PKCE account flow. Protocol/fixture tests do not establish live account acceptance |
| Hybrid-GPU scrolling | Fixed on measured system | Launcher prefers low-power GPU; remapped 779-game workload improved from 30 to about 118 UI frames/s with VSync. Not a displayed-frame or universal hardware guarantee |
| Desktop library selection | Fixed launch workflow | start-windows.ps1 opens through Explorer to avoid inheriting Codex Store package virtualization; actual library artwork cache recovered without changing selections |
| Database preservation | Implemented | Schema 1–9 backup/restore, scope validation, partial result transaction, expiry, edits and export/import tests, completion_times round-trip. No credentials stored in SQLite |
| Distribution | Source only for this update | Build and checks recorded in RELEASE-0.6.3.md. Existing release artifacts were not replaced; signing/clean-machine acceptance remain open |
| Next work | Not implemented | Ubisoft/Battle.net/EA/Rockstar authenticated account inventories, additional subscription tiers, remote revocation and broader release performance gates. See SOURCES-ROADMAP.md |

Published upstream-compatible public-client Microsoft/Amazon flows were explicitly
authorized by the user. They are unofficial compatibility, not provider endorsement.
No launcher secrets, unrelated browser profiles or account passwords are copied.
Refresh/session data is BOHCA-scoped and OS-protected; temporary Store tickets stay
in memory. Live account acceptance is distinguished from fixture/protocol tests.

See [current release notes](RELEASE-0.6.3.md), [preceding update](UPDATE-2026-10-17.md), [setup guide](SETUP-AND-METADATA.md),
[connectors](CONNECTORS.md), [database](DATABASE.md), and
[historical release performance](PERFORMANCE-0.4.2-alpha.md).
