# BOHCA 0.4.1-alpha

Working Epic and GOG connections extend 0.4.0's manual inventory infrastructure.
The main application remains native Rust/egui/wgpu. This is an unsigned engineering
alpha, not v1.0 acceptance or a published GitHub binary release.

## Epic

Sources selects and checks the official Legendary 0.21.1 Windows x64 executable,
opens its user-controlled auth, verifies online status, retrieves its owned/DLC
listing and rechecks the account before reconciliation. No JSON export step is
required. Credentials stay with the helper. Its verified display name is the
available account scope; an immutable Epic ID is not exposed by this CLI. Provider
pagination/completeness stays helper-reported. Disconnect affects BOHCA only.

Real account login succeeded. The initial real list exposed tab characters in
two titles; display whitespace normalization now handles them while still rejecting
other control characters. A forced full metadata refresh was unnecessarily slow;
ordinary list already refreshes account assets and now reuses catalog metadata.
The final saved-session run reconciled **329 observations: 303 top-level + 26 DLC**.
A repeated delivery retained the same 1,751-game collection without duplicates.

The user explicitly approved downloading/running the optional upstream binary.
It is not bundled with BOHCA. On this machine it was preserved at
<BOHCA data directory>/tools/legendary-0.21.1.exe before build cleanup, and the
selected helper setting points there. GOG/other library features need no Legendary.

## GOG

A temporary BOHCA-owned WebView2 login window navigates the official GOG account
page. Complete login there, then click Signed in — verify & sync in Sources.
Closing the window cancels. The same session verifies the numeric user ID, fetches
all account-products pages, validates counts/unique IDs, and rechecks identity.
Only a safe browser-side projection enters Rust; account accessToken and cookies
never enter SQLite, exports or logs. Disconnect clears this app's browser data.

The real login reconciled **190 products over two pages**. A fresh process used
the saved session without another login. The BOHCA-owned acceptance profile was
moved intact into the app's persistent auth/gog directory, then reverified during
delivery to the user's library; no foreign browser/Galaxy profile was imported.
Completeness applies to the requested visible account-products query. Wider
hidden-content/DLC scope and remote account-wide revocation are not claimed.
Evergreen Runtime is required only for GOG account operations. The static loader
does not impose a startup DLL dependency on the native library.

## Data, UI and recovery

Connect → verify → fetch → validate → reconcile → report runs off the render thread.
Sources exposes configuration, progress, sync/reconnect/cancel/disconnect, modes,
identity kind and timestamps; manual JSON stays an advanced fallback. Offline mode
blocks new account work and cancels active Epic/GOG tasks. No automatic artwork jobs.
Failed/partial/empty/duplicate/conflicting responses never revoke historical games.
Scope changes require explicit disconnect. Existing installations and launch
profiles are preserved; owned uninstalled games receive no fake Play action.

Schema 5 adds native/helper provenance and non-secret connection metadata. Each
older upgrade step has an online recovery backup. v1–v4 restore upgrades a private
copy and keeps its source intact. Legacy JSON supplies safe defaults. Persisted
Connected requires fresh verification after restart/import/restore. To downgrade,
use an older executable with its explicit pre-upgrade backup.

The original 1,232 records, 217 Amazon cached records, edits, IDs, favorites,
metadata, review decisions and profiles remain. Validated delivery now totals
**1,751 games**. Separate online-backup acceptance copies test preservation;
production is only changed by explicit verified delivery, not by smoke fixtures.

## Verification and delivery

- 54 tests passed; one existing opt-in live metadata test skipped. Includes page
  boundaries, duplicates, malformed/expired data, scopes/rollback/restart/export,
  v1–v5 migrations/restore, missing/untrusted helper, real OS-child nonzero/timeout/
  cancellation, Steam/Amazon stability and offline worker behavior.
- Formatting, locked all-target Clippy with warnings denied, cargo audit and
  cargo deny advisories/bans/licenses/sources pass. New dependencies are WebView2
  bindings/static loader, small native window wrappers and SHA-256. Their notices
  include the upstream MIT and Microsoft SDK license/notice text under third-party/.
- Native release build, offline scrolling/review smoke and versioned portable ZIP/
  Inno Setup installer prepared locally. Older packages remain. Checksums are in
  dist/SHA256SUMS.json. Helper executable and credentials are excluded from packages.
- [Performance report](PERFORMANCE-0.4.1-alpha.md): 160.9 MiB real library and
  184.0 MiB synthetic 10k working set. The 150 MB and full v1 gates remain open.

Private provider protocols can change. Broader MFA/CAPTCHA/region coverage,
runtime-absent/clean-machine installation, signing, subscriptions and Playnite
migration remain. No remote GOG-wide logout or immutable Epic account ID is claimed.
