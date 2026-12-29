# BOHCA v1 product contract

Windows 10/11 x64, Rust 2024 stable, native eframe/egui/wgpu desktop executable
`bohca.exe`. SQLite is authoritative and offline startup never needs a provider.
Four surfaces: Library, Sources, Health, Settings. No browser frontend, embedded
server, telemetry or mandatory external store CLI.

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

Emulators (decided by the owner on 2026-12-29; earlier versions excluded them): BOHCA may
list the person's own game files and start them in an emulator.
- No ROMs, BIOS files, firmware or keys: BOHCA does not download, contain, link to or search
  the web for them, and it does not say where they are found.
- Only folders the person chose are scanned. Game files are read, never changed, moved or deleted.
- An emulator runs as its own program with its own settings. BOHCA bypasses no protection.
- Installing or updating an emulator comes only from its official source, checked before it runs,
  and only when the person chooses it. Each further emulator is a decision of its own.
- "Checked" means the checksum that its makers publish. Where they publish none (Dolphin and
  RetroArch), the page says so. BOHCA replaces and removes only emulators it installed itself.

Sync between PCs (decided by the owner on 2026-12-29): the person's PCs may share the library
through a folder that the person chose.
- BOHCA only reads and writes files there. No server, no account, no connection of its own.
- Everything in the folder is encrypted with a password that BOHCA never stores. Accounts,
  keys, tokens and folders of the PC are never part of it.
- Saves of another PC are offered, never put in place by themselves, and what they replace is
  backed up first.

Mods (decided by the owner on 2026-12-29): BOHCA may install mods for games in the library.
- They come only from Thunderstore's own servers and only when the person chooses them. What a
  mod needs besides is listed before anything is fetched. Each further source is a decision of
  its own.
- Mods are programs that nobody checked. BOHCA says so plainly before the first one.
- Mods live in a folder of BOHCA, in profiles. Beside the game go only the few files that load
  them, switched off, and one click takes them out again. BOHCA never replaces files of the game
  or of another tool.
- The game can always be started without mods. Protection against cheating is not touched.

Source catalog IDs, installations, launch profiles and canonical games are separate.
Local installation is not evidence of permanent ownership. Subscription access is
not ownership. Similar titles create candidates, never silent merges. User changes
and failed-source snapshots must survive refresh and restart.

Milestones: M0 native shell/storage; M1 manual/Steam persistent library; M2 unified
local sources; M3 metadata/repair; M4 accounts/workflow/portability; M5 releases and
measured performance. Actual completion is tracked in IMPLEMENTATION-STATUS.md.
v1 is not complete until the engineering prompt's full acceptance contract passes.
Never publish or push without the user's explicit authorization.
