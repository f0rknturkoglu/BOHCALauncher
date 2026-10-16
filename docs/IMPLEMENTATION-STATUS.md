# Implementation status — 2026-10-16

Current: **0.4.2-alpha**, schema 6. Native Windows Rust/egui/wgpu library.
The 0.4.1 release/artifacts remain historical and recoverable; v1.0 gates remain open.

| Area | Status | Evidence / limit |
|---|---|---|
| Native Epic | Implemented | In-process Rust OAuth + Library/Catalog services; automatic code capture, immutable ID before/after retrieval, four pages / 329 observations, fresh-process saved-token refresh |
| Legendary removal | Implemented | No helper process/module/discovery/UI/settings in current runtime; historical mode/origins/JSON remain readable |
| GOG visible + hidden | Implemented | 190 visible, zero hidden, three validated pages; optional hidden failure preserves primary and reports partial coverage |
| GOG federated login / extras | Partial | Exact Google transition/state protocol checks; live Google/MFA pending. Apple route unverified. Nested DLC/extra inventory not claimed |
| Account lifecycle | Implemented | Background work, cancellation, queued disconnect/session cleanup, offline rejection, restart/import/restore re-verification; no startup auth browser |
| Storage preservation | Implemented | Schema 1–6 recovery/restore, separate historical helper/native scopes, original canonical IDs/profiles/edits/metadata/jobs retained on the real 1,751-game backup copy |
| Native Sources | Implemented | Epic sign-in/verify/reconnect/disconnect; GOG automatic return verification with fallback; coverage/limitations and technical scope details separated |
| Validation | Implemented | 63 tests passed, one opt-in live metadata test skipped; Clippy, advisory and dependency-policy checks passed. Release validation is recorded separately |
| Local distribution | Implemented | Optimized native EXE and portable/Inno Setup pipeline; local artifacts use a SHA-256 sidecar. Clean-machine acceptance remains pending; source push authorized separately on 2026-10-16; no tagged release published |
| Performance / clean machine | Partial | See PERFORMANCE-0.4.2-alpha.md. Memory, cold startup, physical high-refresh presentation, clean-machine/runtime-absent checks and signing remain open |
| Other account services | Not Started | Amazon live, Xbox/Game Pass, subscriptions, remote account-wide revocation and Playnite migration |

Epic uses a published launcher-compatible OAuth client explicitly authorized by the
user for this implementation. It is not a BOHCA-issued provider client; compatibility
and future authorization are unofficial. No user credentials appear in code/config,
SQLite, exports, logs or packages. Account session data remains OS-protected.

Full details: [release](RELEASE-0.4.2.md), [connectors](CONNECTORS.md),
[database](DATABASE.md), [performance](PERFORMANCE-0.4.2-alpha.md).
