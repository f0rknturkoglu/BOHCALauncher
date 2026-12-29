# Roadmap

Written 2026-12-27 against BOHCA 0.6.3 (GPUI "Sahne" interface) and eleven
projects chosen by the owner. It replaces the 0.6.2 scope table; what that table
still had open is carried into the phases below.

**Goal:** be the best game library on Windows, then widen. The two strongest
rivals are far larger than BOHCA today, so the plan is to win one area at a time,
in an order where every phase is useful on its own.

## How this comparison was made

- Rival features come from each project's README on 2026-12-27. For the notable
  claims, the matching modules were located in the source tree. **No rival was
  installed or run**, so nothing here says how well a feature works.
- BOHCA's column was checked in this repository's code, not in its older docs. It was brought
  up to date on 2026-12-29, after step 7.5. The rivals' columns are still those of 2026-12-27.
- Rival performance figures are the projects' own. Only BOHCA's were measured here.
- Most rivals are GPL-3.0, Gameyfin is AGPL-3.0 and Kuro is source-available,
  noncommercial. BOHCA is MIT OR Apache-2.0: **compare behaviour, never copy their
  code**. CouchDesk and Arnav Games are MIT.

## The field

| Project | Built with | Runs on | Stars | What it is best at |
| --- | --- | --- | ---: | --- |
| [Heronite](https://github.com/RafaelGoulartB/Heronite) | Rust, GPUI | Windows, Linux | 803 | The closest rival: same toolkit, broad library, achievements, console mode, sync, add-ons |
| [Irori](https://github.com/irori-app/irori) | Rust, GPUI | Windows, Linux, macOS | 510 | Widest scope: store installs, emulators, mods, deals, tuning; published benchmarks |
| [Kuro](https://github.com/kurolauncher/kuro-launcher) | Rust, Tauri | Windows, Linux, macOS | 29 | Instant replay, automatic clips, per-game performance boost |
| [OpenPlay](https://github.com/Screamycat/OpenPlay) | Electron, Rust core | Windows, Linux, Android | 3 | Animated covers, achievement hub, device sync, themes |
| [Hearth](https://github.com/koubayashi/Hearth) | Rust, Tauri | Windows | 2 | Accurate playtime, with idle time separated |
| [Hex Launcher](https://github.com/HexArchy/hex-launcher) | Rust, web UI | Windows, macOS, Linux | 1 | "What to play", "will it run", family profiles, phone remote |
| [Arnav Games](https://github.com/Arnav-Dugad/arnav-games) | C#, WebView2 | Windows | 1 | Library health, launch pre-flight, performance journal |
| [CouchDesk](https://github.com/pablonolascoo/couchdesk) | Rust, Tauri | Windows | 1 | Replaces the desktop with a console screen |
| [Vitra](https://github.com/MindlZ/Vitra) | Electron | Windows | 0 | Simple library with friends and captures |
| [Gameyfin](https://github.com/gameyfin/gameyfin) | Kotlin server | Browser | 1186 | Self-hosted library sharing |
| [Retrom](https://github.com/retrom-project/retrom) | Go, Next.js server | Browser | 3 | Self-hosted emulation in the browser |

Gameyfin and Retrom are servers for sharing game files, not PC launchers. They are
listed for completeness and are not targets.

## Features side by side

✅ present · ◐ partial · — not present (BOHCA), or not found in the README and file tree (rivals)

| | BOHCA | Irori | Heronite | Hex | OpenPlay | Kuro | Hearth | Arnav | Vitra | CouchDesk |
| --- | :-: | :-: | :-: | :-: | :-: | :-: | :-: | :-: | :-: | :-: |
| **Library** | | | | | | | | | | |
| Many PC stores in one library | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ◐ | ✅ | ✅ | ◐ |
| Owned but not installed games | ✅ | ✅ | ✅ | ✅ | ✅ | — | ✅ | ◐ | ✅ | — |
| One entry for duplicate copies | ✅ | ✅ | ◐ | ✅ | ✅ | — | ✅ | ✅ | ✅ | — |
| Shows where each metadata value came from | ✅ | — | — | — | — | — | — | — | — | — |
| Library health and repair page | ✅ | ◐ | — | — | — | — | — | ✅ | — | — |
| Command palette | ✅ | ✅ | ✅ | — | — | — | — | ✅ | — | — |
| Playnite import | ✅ | ✅ | ✅ | ✅ | ✅ | — | — | — | — | — |
| **Playing** | | | | | | | | | | |
| Playtime for games started in the app | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | — |
| Playtime for games started anywhere | ✅ | — | — | — | — | ◐ | ✅ | ✅ | ✅ | — |
| Achievements | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | — | ✅ | ✅ | — |
| Local save backups | ◐ | ✅ | ✅ | ✅ | ✅ | — | ◐ | — | — | — |
| Sync between PCs | ✅ | ◐ | ✅ | ✅ | ✅ | — | — | — | — | — |
| **Couch** | | | | | | | | | | |
| Controller navigation | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Fullscreen console mode | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| **Beyond the library** | | | | | | | | | | |
| Installs or updates some store games itself | ✅ | ✅ | ✅ | ✅ | — | — | — | — | — | — |
| Emulators and ROMs | ✅ | ✅ | ✅ | ✅ | ✅ | ◐ | — | — | — | ✅ |
| Mods | ◐ | ✅ | ◐ | ✅ | — | ◐ | — | — | — | — |
| Deals or prices | ✅ | ✅ | — | ✅ | — | — | — | ✅ | — | — |
| Friends | ◐ | ◐ | — | ✅ | — | ✅ | — | ✅ | ✅ | — |
| **Product** | | | | | | | | | | |
| Public download | — | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Updates itself | ◐ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | — |
| Interface languages | 2 | 19 | 9 | 12 | — | 5 | — | — | — | 6 |
| Turkish interface | ✅ | ✅ | ✅ | ✅ | — | — | — | — | — | — |
| Permissive licence | ✅ | — | — | — | — | — | — | ✅ | — | ✅ |

BOHCA's partial ones: save backups are made by hand, except those for the sync folder, and
leave out saves in the Windows registry. Mods come from Thunderstore only, for games with
BepInEx. Friends are those at Steam: who is online and what they play, without chat or invitations.
The signed update check works, but there is no public release for it to find yet.

### Where BOHCA is ahead

- **Trustworthy data.** Similar titles are proposed, never silently merged; every
  metadata value has a visible source; failed syncs do not erase good data.
- **No browser runtime in the main window**, a trait shared only with Irori and
  Heronite. WebView2 is used just for isolated sign-in.
- **Permissive licence**, unlike both of them.
- **Artwork-first interface.** This is a design goal that users have not judged yet.

### Where BOHCA is behind

1. **Nobody can download it.** There is an installer and an update check, but no public
   release. All nine launchers above have a download.
2. **Much is not proven with the real thing.** Not tried yet: GOG and itch.io downloads with a
   real account, a real controller, a played console game, sync between two PCs, and a real
   game with mods. Counting playtime is not confirmed with real store games either.
3. **Friends only from Steam**, and without chat or invitations. The status in Discord waits for
   the number that Discord gives out for BOHCA.
4. **Narrower than Irori and Heronite** in stores to install from, places for mods and
   interface languages.

## Performance

BOHCA was measured on 2026-12-27 with a release build on Windows 11, an Intel
i7-7700HQ, 32 GB RAM and a 2017 laptop GPU (GTX 1050 Ti / HD 630), on isolated library
copies in offline mode. Memory is the Windows working set.

Before step 1.9:

| BOHCA 0.6.3 | Result | Runs |
| --- | ---: | ---: |
| Executable | 27.8 MiB | — |
| Process start to window, 0 / 246 / 1,000 games | 1.18–1.26 s / 1.07 s / 1.08 s | 2 each |
| Memory idle on Home, 0 / 246 / 1,000 games | 70 / 94 / 86 MiB | 2 each |
| Memory after scrolling about 150 of 1,000 covers in the grid | 239 MiB peak, 231 MiB after 12 s | 1 |
| Memory after scrolling about 80 of 1,000 games in the list | 163 MiB, not released after 12 s | 1 |
| Idle CPU, share of one core | about 1–3 % | 8 s samples |

After step 1.9, same PC, 1,000 games, on 2026-12-28:

| | Before | After | Runs after |
| --- | ---: | ---: | ---: |
| Idle CPU, share of one core, from processor cycles | 1.35 % | 0.05–0.07 % | 7 of 8 |
| First BOHCA window on screen | 1.1–1.4 s | about 0.3 s | 5 |
| Library on screen | 1.1–1.4 s | 1.0–1.1 s | 5 |
| Memory peak while scrolling the cover grid | 242–253 MiB | 178–196 MiB | 5 |
| Memory in the tray after browsing | not measured | 91–93 MiB | 2 |

- One idle run of eight showed 0.37 %. It did not come back in ten more runs, and its
  cause is not known.
- **Why the library still takes a second:** this laptop has two graphics cards, and Windows
  wakes the sleeping one before any program can draw, even with the other card or in
  software. That alone took about 0.9 s of the 1.0 s. With the card already partly awake the
  library was there after 0.56 s (1 run). BOHCA now starts the wake-up first thing, and shows
  a launch screen if the start takes longer than 120 ms.
- Scrolling was not slowed down: old and new builds alternated at 68 frames per second while
  other programs used the graphics card. The 120 frames per second below were measured with
  the PC to itself and have not been repeated.

What rivals publish about themselves:

| Rival's own figure | Memory idle | Idle CPU | Start | App size |
| --- | ---: | ---: | ---: | ---: |
| Irori 1.6.5, Linux, 1,000 games | 131 MiB (199 MiB while browsing 1.6.0) | 0.07 % | — | 86.7 MiB |
| Heronite, 200 games | about 150 MB, 80 MB in tray | about 0.1 % | about 215 ms | 64 MB |
| OpenPlay | about 180–240 MB | — | — | 308 MB installer |

These are **not** a ranking: hardware, operating system, memory metric and library
differ. Reading them carefully:

- BOHCA is small on disk and light before browsing.
- Idle CPU is now level with the two GPUI rivals, which report 0.1 % or less.
- **Opening is probably slower** than Heronite's, though its hardware is not stated.
- Memory grows while browsing, within a fixed limit, and is given back in the tray.
- Scrolling is smooth. With the measurement repaired (step 1.8), 1,000 covers scrolled
  at 120 frames per second on a 120 Hz display: 95 % of frames came within 9.3 ms and
  the slowest took 11 ms (2 runs, offline copy). Memory peaked at 248 MiB
  before step 1.9.

## Phases

Sizes are relative: S, M, L. Each phase ends in a release, and the next one does not
start until the exit check passes.

### Phase 1 — Correct and installable (0.7)

Fix what would lose a new user's trust on day one, then let them have the app.

| # | Step | Size | Notes |
| --- | --- | :-: | --- |
| 1.1 | ✅ Follow the whole game, not the first process | M | A session follows every process from the game's folders and ends 20 seconds after the last one exits. Time asleep is not counted, and a second launch joins the open session. Still to be confirmed with real games from each store |
| 1.2 | ✅ Stop recording failed detection as play | S | A game that does not appear within three minutes is stored as not observed, and BOHCA says so |
| 1.3 | ✅ Track games started anywhere | M | While BOHCA is open or in the tray, it looks every five seconds for new programs in the folders of known games. Under 30 seconds is not play, and games sharing a folder are left out. A switch in Settings turns it off. Still to be confirmed with real games from each store |
| 1.4 | ✅ Separate idle time; survive a restart | M | A session is saved every ten seconds and continues after a restart if the same game still runs. Ten minutes without input are noted as idle and stay part of the playtime. Schema 10 |
| 1.5 | ✅ Start with Windows, to the tray | S | Off by default. The tray icon never appeared before; it now opens BOHCA and offers to quit |
| 1.6 | ✅ Find saves reliably | M | Uses the Ludusavi Manifest (about 13,000 games with saves on Windows), matched by Steam or GOG id, then by title. The list is downloaded, never bundled, because PCGamingWiki content is licensed for non-commercial use. Restoring first keeps a copy of the current saves. Saves in the Windows registry are reported but not backed up |
| 1.7 | ✅ Continuous checks on GitHub | S | Format, clippy and tests on every push, in `.github/workflows/checks.yml`. The first run passed |
| 1.8 | ✅ Repair performance measurement | S | `--smoke-scroll` opens the cover grid and logs frame times; `measure-windows.ps1` refuses a run that showed no covers and fails when a given budget is exceeded |
| 1.9 | ✅ Meet the performance budget | M | On the PC above: idle CPU at most 0.1 % of a core, window within 500 ms, at most 200 MiB while browsing 1,000 games, artwork memory released in the tray. What appears within 500 ms is a small launch screen; the library itself takes 1.0 to 1.1 s there, see "Performance". Needs two changed GPUI crates in `vendor/` |
| 1.10 | ✅ Per-user installer, portable ZIP, checksums | M | No administrator rights, and no Visual C++ package needed first. The portable copy keeps its library in its own folder. `test-installer.ps1` installs, updates and removes BOHCA under a test name; it passed on the PC above. Still to be confirmed on a clean Windows 10 and 11. The files are not signed, and no release is published |
| 1.11 | ✅ Signed update check | M | Asks GitHub once a day, with nothing about the user in the request; can be turned off. The version, size and checksum must be signed with the key built into BOHCA. On request it downloads the installer and updates an installed copy; a portable copy gets a link. Tried with a test server and key: a damaged installer was refused, a good one updated BOHCA and opened it with the same library. Still to be confirmed with the first real release |

**Exit check:** a clean Windows 10 and a clean Windows 11 PC can install, update and
uninstall. The 1.9 budget is met. Recorded playtime is within one minute of real time
for one game each from Steam, Epic, GOG and Xbox, started inside and outside BOHCA.

### Phase 2 — Daily use (0.8)

| # | Step | Size | Notes |
| --- | --- | :-: | --- |
| 2.1 | ✅ Ctrl+K command palette | M | Games, pages, settings and actions in one list. Enter plays an installed game or opens the page of any other; Shift+Enter always opens the page. Accents, punctuation and Turkish letters do not matter, and first letters work ("gta"). Also fixed: Space could not be typed in any text field, and no shortcut worked until the first click |
| 2.2 | ✅ Typo-tolerant search | S | The palette and the library use the same search in `bohca-core`. When nothing fits, names with the fewest typing mistakes are shown and marked as similar: one mistake in words of four to seven letters, two in longer ones. Shorter words and numbers have to be right. On the PC above, the slowest case (every name resembles the typed text) takes 31 ms with 10,000 games; a search that fits takes 3 ms |
| 2.3 | ✅ Turkish and English interface | L | About 1,600 texts moved to one file per language. BOHCA follows Windows, or the choice in Settings → General and the palette, and changes at once. Messages kept from earlier are shown in the chosen language too. Tests fail when a text is missing in a language, unused, or fills in other values. Names, descriptions and genres stay as the stores supply them; the console options and log files stay English. More languages later |
| 2.4 | ✅ Smart collections | M | Saved rules that fill themselves: store, tag, genre, installed, favorite, played or never played, playtime, last played, time to beat and own rating, joined by "all" or "any". The editor shows the fitting games while the rules change, and the current filters can be kept as a collection. Rules follow a renamed tag. |
| 2.5 | ✅ Status, notes and bulk edit with undo | M | Playing, Backlog, Completed and Dropped, shown on covers, in the list, as tabs, as a shelf on Home and as a rule for smart collections. A note per game. Several games can be chosen with Ctrl, Shift or Ctrl+A to change status, tags, favorites or hide them together. Ctrl+Z takes back the last 100 changes of this kind until BOHCA closes. Playnite import brings statuses and notes along. Everything in the Edit game dialog is covered too: name, description, tags, pictures, time to beat, launch options, merging and splitting |
| 2.6 | ✅ "What should I play?" | S | Suggests games from the own library for an evening, a weekend or a few weeks, and says why: status, own and critics' rating, favorite genres, time left. Works offline and without any account |
| 2.7 | ✅ Sortable columns in the list view | M | Status, playtime, last played, time to beat, rating, release, store and genres; a click on a heading sorts. The order is remembered and also applies to covers. Games without a value always come last. Columns that do not fit are left out. Also fixed: "Shortest first" sorted the longest first. Headings can be dragged to another place, or moved with the arrows in the columns menu |
| 2.8 | ✅ Accessibility pass | M | Tab, Enter, Space, the arrow keys and the menu key reach everything, with a visible ring; dialogs keep the keyboard to themselves. Interface size up to 150 %, high contrast and less motion follow Windows or an own choice. Controls have names and roles for screen readers, checked through Windows UI Automation; a full session with Narrator or NVDA is still to be done |

**Exit check:** any game launches within three key presses after typing its name, and
no untranslated text remains in either language.

### Phase 3 — Achievements and your year (0.9)

| # | Step | Size | Notes |
| --- | --- | :-: | --- |
| 3.1 | ✅ Achievement model with sources and rarity | M | A list belongs to one store copy and says where and when it was read; the copy that is furthest stands for the game. Kept through merging, splitting, backups and exports |
| 3.2 | ✅ Steam, GOG, Epic, Xbox, EA and Ubisoft Connect | L | Steam is read from the files of the Steam client, without a key, in the language of BOHCA; with the Web API key also games never started on this PC. How many players have each one is asked from Steam. GOG and Epic come from GOG Galaxy when it is installed, otherwise online with the accounts connected for the library. Xbox, EA and Ubisoft Connect have a sign-in of their own under Connections. **Not yet tried with real accounts** of Epic, GOG, Xbox, EA or Ubisoft; see `CONNECTORS.md` for this and for the stores left out |
| 3.3 | ✅ Achievements on the game page and a hub | M | A tab with all, unlocked and locked ones, and a page with recently unlocked, rarest, nearly complete and complete games. Hidden ones stay hidden until clicked |
| 3.4 | ✅ 365-day activity calendar and sessions | M | On the statistics page: every day of the past year, longest streak and day, and the sessions of a chosen day. Playtime imported from stores has no days and is not in it |
| 3.5 | ✅ Year in review with a share image | M | A 1080 × 1350 PNG to save or copy, drawn on this PC and never uploaded. Years before BOHCA counted playtime show the achievements of then |
| 3.6 | ✅ Screenshots and clips gallery | M | Reads the folders of Steam and the Game Bar, by month and by game, also on the page of each game. Nothing is moved or deleted. Recordings made by Steam itself are stored in pieces that no other player opens, and are left out |

**Exit check:** Steam achievements match the Steam client for ten games, including
games with none. *So far compared for one game (10 of 80, the same as in Steam): the PC
above has Steam files with achievements for only one game.*

### Phase 4 — Couch mode (1.0)

| # | Step | Size | Notes |
| --- | --- | :-: | --- |
| 4.1 | ✅ Fullscreen console layout | L | Opens with F11, the View, Share or minus button, `--couch` or at every start. Sections for recent, installed, favorite and all games, a page for each game, and the search for installed games on first run |
| 4.2 | ✅ All controllers | M | All four XInput places, and everything else through Windows.Gaming.Input. Connected and removed at any time; the icons follow the controller used last. **Not yet tried with a real controller** |
| 4.3 | ✅ On-screen keyboard | M | In the search of couch mode, with Turkish letters in Turkish. Other text fields still need a real keyboard |
| 4.4 | ✅ System menu | S | Volume, sleep, restart, shut down; the last two need holding for 1.3 s |
| 4.5 | ✅ Animated covers and sound cues | M | Only the chosen cover moves, at most 24 MB of pictures; never on battery, with less motion or while the window is not in front |

**Exit check:** first run, finding, launching and leaving a game all work without
touching a keyboard, with an Xbox and a PlayStation controller. *Still open: it needs
someone with both controllers. The same steps were tried with the keyboard, which takes the
same path in the program.*

### Phase 5 — Install without the store client (1.x)

**Decided on 2026-12-28:** `PRODUCT-CONTRACT.md` now allows downloads of owned games from
the store itself, and says under which rules. Each further store is a decision of its own.

| # | Step | Size | Notes |
| --- | --- | :-: | --- |
| 5.1 | ✅ One download queue | L | Pause, resume, order, disk-space check. After a restart, what is on the disk is checked piece by piece and only the rest is fetched. A lost connection is waited for |
| 5.2 | ✅ GOG | L | The official offline installers with owned add-ons, in the chosen language, through the GOG sign-in BOHCA already has. GOG Galaxy is not needed. **Not yet tried with a real GOG account**, only with a stand-in server |
| 5.3 | ✅ itch.io | M | BOHCA downloads; butler, itch.io's own tool, unpacks and checks. butler is fetched from itch.io once, in one known version, and never gets the account's key. **Not yet tried with a real itch.io account**, only with a stand-in server and the real butler |
| 5.4 | ✅ Epic, then Amazon | L | Account risk and provider terms reviewed before each. **Epic, reviewed on 2026-12-29:** an own download is put off until the preview of Epic's new launcher ends; its terms do not allow it and the account is at stake. Instead BOHCA now finds the games of the new launcher and hands Install and Play over to it (`docs/CONNECTORS.md`). **Not yet tried with a real game installed by it.** **Amazon, reviewed on 2026-12-29:** no own download either; undocumented service, unclear terms, often broken for others, few games. Play and Install are handed over to Amazon's launcher instead. **Not yet tried with a real Amazon game** |
| 5.5 | ✅ Update, repair, move, uninstall | L | For games that BOHCA installed from GOG and itch.io. An update of an itch.io game keeps saves and changed settings; a move is checked file by file and survives an interruption at any step; uninstalling leaves saves unless told otherwise. **Not yet tried with a real GOG or itch.io game**, only with made-up ones, real Inno Setup installers and the real butler |
| 5.6 | ✅ Storage map | M | Every drive with its free space, a map of the installed games by size, and a list by size or by how long a game was not played. BOHCA uninstalls its own games; for others it opens Steam's question or Windows' list of apps. **The buttons for Steam and Windows were not pressed in tests**, so that no real game was at risk |

**Exit check:** an install interrupted by a power cut resumes and verifies correctly. *Done
with the stand-in server: BOHCA was killed while downloading and the end of the file was
overwritten; it went on at the last good piece, and the installed file was identical.*

### Phase 6 — Emulators (1.x)

Decided on 2026-12-29: `PRODUCT-CONTRACT.md` now allows it, with its limits.

| # | Step | Size | Notes |
| --- | --- | :-: | --- |
| 6.1 | ✅ Detect installed emulators, scan ROM folders | L | RetroArch, Dolphin, PCSX2, DuckStation and PPSSPP; 24 consoles, told by the ending, the disc itself or the folder. Games of several discs are one entry. **Tested with stand-in programs only**, because no emulator was installed |
| 6.2 | ✅ Platforms, artwork and playtime | M | Filter by console and smart collection rule; covers and logos of the right console without a key; details from IGDB for that console only; room on the drives; times that RetroArch has counted. Arcade games with their real names from RetroArch's own lists |
| 6.3 | ✅ RetroAchievements | M | With the person's own key and name. Games are known by their contents like in the emulators, packed discs by their name; checked against the values in RetroAchievements' own tests. **Not tried with a real account** |
| 6.4 | ✅ Install and update emulators, with rollback | M | All five, from their makers' own servers and only when asked; RetroArch with the cores that the library needs. Saves and settings stay, a power cut leaves one whole version. No ROMs, BIOS files or keys. **Tried with the real archives, but no game was played** |

### Phase 7 — Reach (2.0)

Independent items; order by demand once there are users.

| # | Step | Size | Notes |
| --- | --- | :-: | --- |
| 7.1 | ✅ News of owned games | M | A shelf on the home page and a tab of each game, to be read inside BOHCA in its language; from Steam's public feeds, no account or key. Also for copies from other stores when the game is in Steam's shop |
| 7.2 | ✅ Sync between PCs | L | Through a folder the person chooses, encrypted with a password; no account or server. What the person entered, collections and counted playtime come together field by field, whatever order the files arrive in. Saves go along if wanted, are offered on the game page and never replace something by themselves. **Tried with two libraries on one PC, not yet with two PCs and a real cloud drive** |
| 7.3 | ✅ Mods from Thunderstore | L | For the games there that use BepInEx, which is most of them, from Steam, GOG, itch.io or added by hand. Search, install with all that is needed, update, switch off, remove, profiles, and profile codes that other mod managers understand. Mods stay out of the game's folder, and the game can always start without them. **Tried with a made-up game and server, not yet with a real modded game** |
| 7.4 | ✅ Deals and wish list | M | Look for games at Steam, GOG and Epic, see the prices side by side with the discount, its end and the lowest price BOHCA saw, and be told when a game gets cheaper or reaches a price of one's own. The wish list at Steam comes in if wanted. Also what each shop sells for less now, and what Epic gives away. The list goes along in the sync between PCs. No account, no ads, no partner links; buying is done in the shop. **The list at Steam was tried with a stand-in, not with a real account** |
| 7.5 | ✅ Friends at Steam | S | Who is online and what they play, on the home page, and who plays a game now on its page. Off at first; with the person's own Steam key, and nothing of it is saved. **Tried with a stand-in, not with a real account** |

Still open:

- Mods: Thunderstore's games with other loaders, then other places with an official API.
- Discord status: built, but not visible until BOHCA has an application number from Discord.
- Friends at other stores, if one of them opens an interface for it.
- Replay and clips. Kuro shows the demand, but this is a large project of its own.
- Community themes and metadata sources.

## Not planned

- **Linux and macOS.** Irori and Heronite already serve Linux well, and doing it
  properly means Wine and Proton support. Revisit after 1.0.
- **Torrent and debrid downloads.** Too close to piracy for this project.
- **System "boost" tweaks and binary patching.** Small, hard-to-prove gains with
  real risk.
- **Self-hosted server, cloud account, telemetry, ads.**

## Beating them: honest targets

| Rival | Realistic claim | After |
| --- | --- | --- |
| Vitra, Hearth, Arnav Games, CouchDesk | More complete library | Phases 1–2; CouchDesk's own area needs Phase 4 |
| OpenPlay, Hex | Same essentials without a web interface | Phases 3–4 |
| Kuro | Better library; clips remain its advantage | Phases 2–3 |
| Heronite | Better on Windows: tracking, data quality, design | Phase 4, then 5–6 for coverage |
| Irori | Better focused Windows library. Matching its full scope is not a goal | Phases 5–7 |

## Store coverage and limits

BOHCA reads ten stores plus manual games.

| Store | Current capability | Limit |
| --- | --- | --- |
| Steam | Local discovery, owned-library sync, launch | Needs the user's key, profile visibility and the client |
| Epic | Account library, local discovery, launch | Provider permissions, MFA and region coverage still apply |
| GOG | Account library, local discovery, direct launch | Wider MFA and extras acceptance remains open |
| Amazon | Live inventory and separate local observations | Play and Install go through Amazon's launcher; cached data stays labelled |
| Xbox / Microsoft Store | Perpetual licences and bounded PC Game Pass observations | Partial catalog coverage is disclosed; a subscription is not ownership |
| Ubisoft Connect | Installed games and launch | No account inventory |
| Battle.net | Installed games and per-product launch | No account inventory; ambiguous WoW branches stay repairable |
| itch.io | Local data plus API-key or configured PKCE sync | User acceptance pending |
| EA app | Installed games and launch | No account inventory; user acceptance pending |
| Rockstar | Installed games and launch | No account inventory; user acceptance pending |

Not covered and worth adding by demand: Riot, Humble, Game Jolt, HoYoPlay and
Minecraft launchers. A partial sync is never presented as a complete library.

## Carried over from 0.6.2

Still waiting for the user's acceptance: Ubisoft, Battle.net and itch.io with real
accounts; metadata fallback and connection health; HowLongToBeat matching. Wider DPI
testing moves to Phase 2.8 and clean-machine installation to Phase 1.
