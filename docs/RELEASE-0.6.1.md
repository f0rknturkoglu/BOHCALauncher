# BOHCA 0.6.1 development update — 2026-10-18

Source update on the existing engineering alpha. This does not publish a binary
release or version tag. Schema remains 9; normal accounts and credentials remain
in their existing storage.

## Changes

- itch.io uses authorization code + PKCE with state/callback checks, verifies
  profile and owned inventory before saving a new token, and requires a valid
  empty terminal page. Ubisoft/Battle.net/itch.io local discovery rejects missing
  installations and unverified executable targets. Ownership labels distinguish
  purchases, claims and historical observations.
- Collapsible sidebar, bold BOHCA branding and drawn chevrons; larger responsive
  covers and compact list rows; service/install/tag/favorite/score filters;
  transactional tag merge/removal and personal scores preserved on metadata unlock.
- Collapsible metadata controls and a full searchable job log with complete error
  details. Setup includes provider marks, direct key URLs and short instructions.
- Game pages prioritize description, artwork, activity and completion estimates;
  editing is separate. Validated IGDB video IDs produce browser trailer links.
- Launcher rendering prefers the low-power adapter, retaining VSync and explicit
  wgpu overrides. On the measured HD 630 / GTX 1050 Ti system, this avoids a roughly
  30 ms NVIDIA Present stall. The remapped 779-game workload measured 117.7 UI
  frames/s at a requested 120 FPS, versus 30 before; these are frame-start timings,
  not optical/displayed-frame measurements. Launched games' GPU choices are unchanged.
- `scripts/start-windows.ps1` launches through the normal desktop shell, preventing
  a Store Codex child from silently selecting its virtualized AppData library.

## Verification

On 2026-10-18, `cargo test --workspace` passed **106 tests**, with the optional live
metadata test ignored. Formatting and workspace/all-target Clippy with warnings
denied passed. Cargo license/source checks passed and bundled third-party notices
were regenerated successfully outside the repository. Native build, remapped-library scrolling, and cache recovery were
verified during the preceding work; see the linked reports for workload limits.
No new live itch.io account acceptance or clean-machine installer acceptance is claimed.

See [library UX and FPS measurements](LIBRARY-UX-2026-10-17.md),
[desktop library/cache recovery](DATA-RECOVERY-2026-10-17.md),
[user guide](USER-GUIDE.md), [connectors](CONNECTORS.md), and
[asset license provenance](LICENSES.md).

## Limits

HowLongToBeat retrieval and embedded video playback remain unimplemented; stored
completion estimates retain their existing provenance. Ubisoft/Battle.net online
account inventories are not implemented. Xbox catalog coverage can remain partial.
The GPU result applies to the measured hybrid laptop and is not a general driver
repair. Database backups and cache files remain local and are not committed.
