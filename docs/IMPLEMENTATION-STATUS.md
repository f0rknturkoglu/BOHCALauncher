# Implementation status — 2026-10-16

Current: **0.4.1-alpha**, schema 5. Native Windows Rust/egui/wgpu library.
This extends de26c17 (0.4.0); v1.0 acceptance remains open.

- [x] Epic: optional verified Legendary 0.21.1 executable, user-controlled auth,
  online account checks before/after listing, bounded/cancellable job-owned child
  processes, reconciliation and persistent helper provenance. Real login verified:
  329 observations (303 top-level + 26 DLC). Display-name identity and completeness
  limits are explicit. No copied OAuth client secrets or helper credential reads.
- [x] GOG: separate app-owned WebView2 session, official login, verified numeric
  user ID, page/total/duplicate validation, final account recheck, atomic import,
  saved-session refresh and local disconnect. Real login: 190 products, two pages.
- [x] Native Sources buttons/configuration/progress/cancel/reconnect/disconnect;
  JSON remains advanced manual fallback. Offline mode suppresses account work.
- [x] Schema 1–5 upgrade/restore, recovery backups, legacy JSON defaults, distinct
  manual/cache/native/helper origins. No absence revocation, automatic merging or
  metadata flood. Reopen/import/restore cannot manufacture a live Connected state.
- [x] Existing Steam/Amazon/installations/profiles/edits/metadata/review/history
  regression coverage. Real library is 1,751 games; all 217 Amazon records remain.
  Online-backup copies verify edits/profiles/restart; source is opened read-only
  for acceptance and only validated delivery imports change the selected library.
- [x] 54 tests passed, one opt-in live metadata test skipped; fixtures are separate
  from the real Epic/GOG acceptance above. Formatting, all-target Clippy, audit,
  licenses/sources and dependency policy checks pass.
- [x] Local native EXE, portable ZIP and Inno Setup package retain older artifacts.
  Real native rendering/performance acceptance is documented separately.
- [ ] Broad MFA/CAPTCHA/region/provider-change acceptance and clean-machine install.
- [ ] Remote GOG-wide revocation; immutable Epic ID via helper; all hidden/DLC scopes.
- [ ] Amazon live, Xbox/Game Pass accounts, subscriptions and Playnite migration.
- [ ] 150 MB memory, controlled cold startup, 120/144/240 Hz presentation, signing
  and full v1.0 release gates. No claim that UI CPU timing establishes display FPS.

Details: [0.4.1 release](RELEASE-0.4.1.md), [connectors](CONNECTORS.md),
[performance](PERFORMANCE-0.4.1-alpha.md). Earlier releases remain historical.
