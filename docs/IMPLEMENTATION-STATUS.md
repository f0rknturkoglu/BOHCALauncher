# Implementation status — 2026-10-17

Current development build: **0.4.2-alpha**, **schema 7**. Native Windows
Rust/egui/wgpu library. The 0.4.2 release notes and prior binaries remain
historical; these source changes do not publish a new tagged/binary release.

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
| Whole-library metadata | Implemented | Existing IDs or unique exact title matches, no fuzzy merge/edition stripping, locks/usable assets/active jobs preserved, cancellation/pause/offline abort matching |
| Database preservation | Implemented | Schema 1–7 backup/restore, scope validation, partial result transaction, expiry, edits and export/import tests. No credentials stored in SQLite |
| Distribution | Source only for this update | Build and tests recorded in UPDATE-2026-10-17.md. Existing release artifacts were not replaced; signing/clean-machine acceptance remain open |
| Next work | Not implemented | HowLongToBeat integration and redesigned game page; broader Playnite features/import, additional subscription tiers, remote revocation and release performance gates |

Published upstream-compatible public-client Microsoft/Amazon flows were explicitly
authorized by the user. They are unofficial compatibility, not provider endorsement.
No launcher secrets, unrelated browser profiles or account passwords are copied.
Refresh/session data is BOHCA-scoped and OS-protected; temporary Store tickets stay
in memory. Live account acceptance is distinguished from fixture/protocol tests.

See [current update](UPDATE-2026-10-17.md), [setup guide](SETUP-AND-METADATA.md),
[connectors](CONNECTORS.md), [database](DATABASE.md), and
[historical release performance](PERFORMANCE-0.4.2-alpha.md).
