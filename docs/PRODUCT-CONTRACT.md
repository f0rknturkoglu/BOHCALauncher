# BOHCA v1 product contract

Windows 10/11 x64, Rust 2024 stable, native eframe/egui/wgpu desktop executable
`bohca.exe`. SQLite is authoritative and offline startup never needs a provider.
Four surfaces: Library, Sources, Health, Settings. No browser frontend, embedded
server, telemetry, mandatory external store CLI or emulator frontend.

Downloads (decided by the owner on 2026-12-28; earlier versions excluded them): BOHCA may
download and install games the connected account owns, from the store's own servers only.
- Nothing starts without the person choosing it, and it can be paused or removed any time.
- Every file is checked against what the store says about it before it is run.
- The store's own installer or tool does the installing. DRM and access checks are never bypassed.
- Session cookies and tokens stay in the store's isolated browser profile, keys in the Windows
  Credential Manager; a store's tool never gets them. No client secrets
  of store launchers. Temporary download addresses are neither stored nor logged.
- BOHCA updates, repairs, moves and uninstalls only games it installed itself. It asks before
  uninstalling, and files that did not come with a game stay unless the person chooses otherwise.
  Games of others are only measured; uninstalling them is handed over to Steam or Windows.
- No torrents, no files from anywhere but the store. Each further store is a decision of its own.

Source catalog IDs, installations, launch profiles and canonical games are separate.
Local installation is not evidence of permanent ownership. Subscription access is
not ownership. Similar titles create candidates, never silent merges. User changes
and failed-source snapshots must survive refresh and restart.

Milestones: M0 native shell/storage; M1 manual/Steam persistent library; M2 unified
local sources; M3 metadata/repair; M4 accounts/workflow/portability; M5 releases and
measured performance. Actual completion is tracked in IMPLEMENTATION-STATUS.md.
v1 is not complete until the engineering prompt's full acceptance contract passes.
Never publish or push without the user's explicit authorization.
