# 0.4.2-alpha — native Epic and account reliability

Engineering acceptance: 2026-10-16. This is an unsigned alpha, not v1.0.
The 0.4.1 binaries and historical release notes remain preserved.

| Work | Status | Verified outcome |
|---|---|---|
| Native Epic authentication | Implemented | Official sign-in in an isolated BOHCA WebView2 window, automatic authorization response, in-process Rust token exchange |
| Stable Epic identity/library | Implemented | Verified provider ID before/after retrieval, 329 unique observations over four pages; fresh-process saved-token refresh |
| Native reconciliation | Implemented | 1,751-game online-backup copy; canonical IDs, profiles, edits, metadata, jobs and helper evidence retained |
| Legendary runtime removal | Implemented | Process/module/discovery/hash checks/configuration/settings removed; historical mode/origin and JSON compatibility preserved |
| GOG visible/hidden | Implemented | 190 visible, zero hidden, three pages; all required pages/final identity verified; optional failure retains primary and reports partial coverage |
| Federated GOG login/extras | Partial | Official Google init/return/state protocol checks; live Google/MFA pending; Apple route and comprehensive nested DLC/extra ownership unverified |
| Storage/lifecycle | Implemented | Schema 1–6 recovery/restore, cancellation before disconnect, OS-protected sessions, offline and restart re-verification |
| Release performance | Partial | Actual measurements and remaining targets in PERFORMANCE-0.4.2-alpha.md |
| GitHub publication | Source push authorized | User authorized pushing all source/documentation changes on 2026-10-16; local EXE/ZIP/setup remain separate from a tagged GitHub release |

## Native Epic acceptance

The native connector replaces the helper with Rust reqwest/rustls calls to Account,
Library and Catalog services. The actual account returned 329 observations:
301 game-classified, 26 DLC and two unclassified. Four library pages completed;
identical overlaps were deduplicated and immutable namespace/catalog IDs matched.
Public catalog DLC trees were not treated as proof of ownership. The provider ID
was checked again after retrieval. Multiple saved-token processes refreshed without
a sign-in window. The Sources worker uses the same connector and reconciliation path.

The first replacement experiment used the web store session and did not obtain
library access. It was not shipped as Connected. After explicit user authorization,
the implementation adopted the published launcher-compatible OAuth client described
by [egs-api-rs](https://github.com/AchetaGames/egs-api-rs). No helper executable is
launched. This is unofficial compatibility, not a BOHCA-issued/approved provider
client; provider policy/client changes can break access. Broader live MFA, regional,
challenge and external sign-in coverage remain pending. No challenge bypass exists.

Refresh tokens stay in Windows Credential Manager, scoped to the BOHCA profile.
Access tokens remain in memory. Codes/tokens are absent from process arguments,
SQLite, exports, observed game records and logs. Only the actual expected provider
authorization response is consumed. The verified BOHCA-owned test sign-in was moved
to the normal BOHCA profile without replacing existing authentication; the production
game database was not opened for that operation. Offline browsing starts no auth
browser or account network work. Disconnect clears only BOHCA-owned session data;
remote account-wide revocation is not claimed.

## GOG scope and login

The saved BOHCA session returned 190 visible products across two pages and zero
hidden products on a separate third page. All 190 were game-related according to
the returned flags; their base-game/DLC class was not supplied in the recognized
category form and is honestly reported as unclassified. Zero declared DLC is not
a statement that the account owns no DLC. Nested download/extra groups are not
imported as independent owned products without verified stable product identity.

Visible/hidden scope follows the actual upstream parameter semantics, not a guessed
counter. Optional hidden pages stage separately, deduplicate stable product IDs,
and are discarded on failure while the primary result remains usable. Partial
coverage is never labeled a complete provider account. Final identity verification
is still required before committing. Coverage persists in synchronization history.

Top-level navigation only permits trusted GOG origins and the verified GOG → Google
→ GOG sequence, with exact return URI and matching state. Unsupported redirects
produce an actionable error. Popups are policy-checked before same-window routing.
Recognized login return starts verification; the Sources verify button remains a
fallback. Protocol checks are not live Google/Apple/MFA acceptance claims.

## Storage and upgrade

Schema 6 first saves a consistent recovery backup. Historical helper associations
become NotConnected; display names are not mapped to provider IDs and original
helper observations/timestamps remain intact. Obsolete helper configuration is
removed while other settings remain. New native observations use a separate verified
scope. Namespace/catalog conflicts still roll back the complete transaction.
Two prior fallback content classifications were corrected as metadata with history.

Real acceptance used SQLite online-backup copies with selected artwork remapped.
All 1,751 canonical IDs remained; 217 Amazon cached records, 190 GOG records,
launch profiles, overrides, identity decisions, artwork, metadata, play sessions,
existing queued work and original helper evidence were retained. No automatic
artwork jobs were added. Original production data was opened READ_ONLY for backup,
never used as a disposable fixture. Older schema backups restore through an upgraded
copy; JSON/restart/restore never manufactures a live Connected state.

Older binaries cannot open schema 6. To return to 0.4.1, restore an explicit
pre-schema-6 backup with that older version. Do not overwrite a newer library with
an older executable. Application credentials are not in portable library exports.

## Validation and delivery

63 tests passed; one opt-in live metadata test was skipped. Formatting, all-target
Clippy with warnings denied, cargo audit and cargo deny passed; dependency duplicate
warnings remain non-fatal under the existing policy. No full repository security
audit is claimed. Fixtures cover repeated cursors, conflicting/overlapping apps,
post-inventory identity, empty/partial/failed hidden pages, metadata ownership limits,
scope changes, schema migration/restore, exports, offline operation and preservation.

New modules: connectors/epic/mod.rs (models/collector), connectors/epic/oauth.rs
(native HTTPS), platform-windows/epic_auth.rs (owned sign-in/session) and
platform-windows/gog_navigation.rs (redirect policy). Worker/Sources/core/storage
integrate these paths; platform-windows/legendary.rs was removed. reqwest with form
support and Tokio are direct connector dependencies already present in the
workspace graph; Windows navigation retains its existing url dependency. No helper
runtime or new application framework is added.

Native EXE/ZIP/installer and sidecar SHA-256 manifest are prepared locally after
the release build and smoke checks. See dist/ and the performance report for actual
results. Packages exclude user databases, browser profiles, credentials and tools.
VC++ v14 x64 runtime remains a Windows prerequisite; WebView2 Evergreen is required
only for the account sign-in/GOG surface and is not silently installed. Installer
compilation is distinct from clean-machine installation, which remains pending.
Full v1 memory/cold-start/presentation/signing gates remain open.

After isolated acceptance, a separate validated delivery saved online recovery
backups and updated the real BOHCA library: EpicNative 329 observations/four pages,
GogWeb 190 observations/three pages, total 1,751 games. The subsequent READ_ONLY
backup copy retained all 217 Amazon records, one existing job and six artwork
references. This delivery was an intentional account sync, not a production test
fixture. Native diagnose/review and separate real/10k smoke measurements exited 0.
Measured scrolling working set: 161.2 MiB real, 182.9 MiB synthetic; 150 MiB remains
unmet. Controlled cold startup and physical high-refresh presentation remain open.
