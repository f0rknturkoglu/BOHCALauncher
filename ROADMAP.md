# Roadmap and handover

Brought up to date on 2027-01-02. This file and the [README](README.md) are the documents:
the README is for people who use BOHCA, this one is for whoever works on it next, person or
agent. Beside them stands only the owner's list of ideas, [alınabilecekler.md](al%C4%B1nabilecekler.md).
[AGENTS.md](AGENTS.md) holds the standing orders and comes first.

**Goal:** be the best game library on Windows, then widen. Eleven projects chosen by the owner are
the measure.

[Where we are](#where-we-are) · [What comes next](#what-comes-next) · [Not proven yet](#not-proven-yet) ·
[Rules](#rules) · [How to work here](#how-to-work-here) · [How the code is built](#how-the-code-is-built) ·
[How each source works](#how-each-source-works) · [Design](#design) · [Performance](#performance) ·
[Rivals](#rivals) · [Finished steps](#finished-steps) · [Not planned](#not-planned)

## Where we are

- **Version 0.6.3**, library schema 17, about 149,000 lines of Rust. Everything up to Phase 14 is built
  except Phase 8 (letting people have it), which the owner postponed. What each step brought is under
  [Finished steps](#finished-steps). The interface speaks 20 languages.
- **Nobody can download it yet.** There is no release and no version tag; the version number has not
  been raised since 0.6.3, although much has been added.
- Work happens on the branch `feat/gpui-sahne`. `main` follows it once GitHub's checks pass.
- The last full run on 2027-01-02: 717 tests passed, 27 left out because they ask real services,
  clippy without a warning.
- **The owner uses it for real since 2026-12-31:** 1,819 store copies from Steam, Epic, GOG, Amazon and
  Xbox. Since 2027-01-02 the copy in use is `%LOCALAPPDATA%\Programs\BOHCA\bohca.exe`, where the
  shortcuts point; `target\` only holds what is being built. A new version is put there by hand
  while BOHCA is closed. A crash leaves its reason in `logs\crash.log`.
- **The marked ideas are done.** The owner's list, [alınabilecekler.md](alınabilecekler.md), was worked
  through twice: Phase 13 (13.1 to 13.8) and Phase 14 (14.1 to 14.6). Two of them wait: clips on PCs with
  one graphics card, and being the home app of Windows' Xbox mode; why is under
  [What comes next](#what-comes-next). Nothing is marked now; the owner chooses what comes next.
- **Most of Phases 12 to 14 has only met stand-ins** and made-up games; see
  [Not proven yet](#not-proven-yet). That list is the best place to go on with the owner.
- **Two partial marks are left outside of Phase 8** in the [comparison](#rivals): friends (no chat,
  and none proven with a real account yet) and mods (no Nexus Mods).

What looking at it on screen taught, so that it does not come back:

- Covers that arrive in numbers must not ask for the next frame outside of drawing; GPUI answers with
  a panic.
- An action started by Enter in a text field waits until the field is free; touching the busy field
  ended BOHCA.
- A game matched only by its name never takes the details of one at Steam that is not out yet.

## What comes next

In this order. Sizes are relative: S, M, L. Each step ends with tests, the documents and a look at
the screen.

### Phase 8: Let people have it (postponed)

The owner postponed this phase on 2026-12-29 to close the gaps in the comparison first, and again on
2026-12-31. It waits only for the owner's word to go on. Do not propose it as the next step.

The largest gap. All nine launchers in the comparison can be downloaded.

| # | Step | Size | Done when |
| --- | --- | :-: | --- |
| 8.1 | Try the real thing with the owner | M | The list under [Not proven yet](#not-proven-yet) is gone through at the owner's PC, at least one game each from Steam, Epic, GOG and Xbox. The owner clicks and signs in; an agent prepares, watches the log and repairs |
| 8.2 | Clean Windows 10 and Windows 11 | S | Install, first start, update and uninstall work on a PC or virtual machine that never had developer tools |
| 8.3 | Version and first release | S | Version raised, pictures of the interface in the README, a short list of what is new, the five files of `dist/` at a GitHub release with the tag `v<version>`, not marked as pre-release. Then an installed older copy finds the update by itself |
| 8.4 | Signature | M | Decided and, if wanted, built into the release. See below |
| 8.5 | winget | S | `winget install` finds BOHCA. The installer is made with Inno Setup, which winget knows how to run silently |

**Signature, looked at on 2026-12-29:**

- Heronite and Hex are not signed either and explain the SmartScreen warning in their READMEs. A
  first release does not have to wait for it.
- [SignPath Foundation](https://signpath.org/terms) signs open source projects for free. It is then
  named as the publisher, wants two-factor sign-in, an automated build from the repository and its
  name in the release notes, and allows no proprietary parts. Ask first whether Microsoft's
  statically linked WebView2 loader is one.
- [Azure Artifact Signing](https://azure.microsoft.com/en-us/products/artifact-signing) costs about
  10 dollars a month. New single developers seem to be shut out at present, and it is doubtful that
  Türkiye is among the countries. Not confirmed on an official page.
- A signature does not remove the warning at once. Reputation grows with downloads under
  the same certificate.

### Phase 10: Wider

Independent items; order by what users ask for.

| Step | Size | Notes |
| --- | :-: | --- |
| Wording of the 18 new languages | S | Looked through once (12.9), but not by native speakers. Error messages and the rarer pages were only checked by rules, not read |
| More mods | L | Thunderstore covers 6 loaders, and local `.zip` files work too (10.1). Nexus Mods waits for the owner, see below |
| Epic, look again | S | When the preview of Epic's new launcher ends. Looked at on 2027-01-01: it still runs (since 2026-10-14, versions 0.125 to 0.129 in December, no date for the end), and Epic still sends players of Fortnite and Rocket League to the old launcher. Nothing to change yet |
| Clips, go on | M | The first version is built (12.7). Left: PCs with one graphics card, which has to be measured on one; switching it per game. To measure it there, start BOHCA with the environment variable `BOHCA_TRY_CLIPS_ON_ONE_CARD` set. See [Recording a game](#recording-a-game) |
| Home app of Windows' Xbox mode | M | Looked at on 2027-01-01. Windows shows a list of home apps under Settings → Gaming → Full screen experience. Microsoft's page for makers of launchers has moved and could not be read, so what an app must have to be in that list is not confirmed; other projects get there with a packaged app. BOHCA has no package and no signature, which is Phase 8. The first step costs nothing: let the owner choose [AnyFSE](https://codeberg.org/ashpynov/AnyFSE) there and have it start `bohca.exe --couch` |
| Community themes and metadata sources | L | After the first release; needs a stable format |

### Waiting for the owner

- **Discord:** the status is built but hidden. Discord wants an application made by the owner at
  <https://discord.com/developers/applications>. Its public number goes into `APPLICATION` in
  `crates/bohca-app/src/worker/discord.rs`.
- **Nexus Mods:** personal API keys are only for tests and for oneself. A program for everybody has to
  be registered with Nexus first ([their policy](https://help.nexusmods.com/article/114-api-acceptable-use-policy)).
  Not confirmed: whether people without Premium may download from inside another program.
- **The signing key** for updates needs a copy that is not on this PC. See [Releases](#releases).
- **Friends at Xbox, Epic and GOG:** switch them on in Settings → General and see whether the right
  people appear.
- **Frame rates:** switch them on in Settings → General, press **Ask Windows**, allow it, and sign out of
  Windows and in again. It adds the account to the group *Performance Log Users*.
- **A free key from IsThereAnyDeal** (<https://isthereanydeal.com/apps/my/>), if past prices are wanted.
- **Yes or no** to a public release, and to signing.

## Not proven yet

Built and tested with stand-ins, made-up games or made-up answers, but not with the real thing:

| What | Missing |
| --- | --- |
| Playtime | Within a minute of real time, for real games of each store, started in and outside BOHCA |
| GOG and itch.io downloads | A real account: install, update, repair, move, uninstall |
| Moving and uninstalling several games at once | Real games. Tried with four made-up ones, where a failure of one did not stop the rest |
| Epic's new launcher, Amazon | Install and Play with a real game |
| Achievements | One that is really unlocked at Epic, GOG, Xbox, EA, Ubisoft and RetroAchievements. The owner knows of none at Epic (319 games read) and GOG (95, where Galaxy and the profile agree). Steam was compared for one game |
| Library sync | A library at itch.io. Epic and GOG through Google: both now reach Google's own page, but nobody has signed in there yet. Confirmed with the owner's accounts on 2026-12-31: Steam (1,017), Epic (345), GOG (190), Amazon (220), Xbox (47, one product without a name) |
| Couch mode | Any real controller, Xbox and PlayStation |
| Programs beside a game | Real ones: OBS, Discord through its `Update.exe`, one that asks for administrator rights. Tried with a made-up one without a window |
| Coming to the front after a game | A real game in full screen. The card with the summary was seen after a made-up one |
| A drive that is not connected | A real one that is pulled out and put back. Tried with a letter that has no drive |
| Steam Family | A real family: the sign-in, the two answers of `IFamilyGroupsService`, and how long Steam remembers the sign-in. Built from notes of others and made-up answers; the owner's PC has no shared game installed |
| The screen of a game | A screen that really changes and goes back, HDR, and BOHCA killed meanwhile. Reading the modes and refusing impossible ones was tried; the owner's screen was never changed |
| Missing packages | A game that really lacks .NET. Tried with made-up notes and with programs of Windows |
| Free games at GOG and Prime | A giveaway at GOG while it runs |
| Moving to a new PC | Two real PCs and the whole library with its pictures |
| Clips | A real game, with its real sound; an AMD card; a screen of 1440p or 4K; Windows 10. Tried with a made-up game on the owner's laptop |
| Playnite | A library that Playnite itself has written. Tried with one of 271 games written by the same version of LiteDB (4.1.4) with Playnite's settings and field names, not with Playnite |
| Controller while a game runs, in the panel | A real controller: two buttons at once in front of a game, moving in the panel, and whether the game keeps listening meanwhile |
| The song in the panel | A real music program. Tried with a made-up song of Windows' own player |
| Batteries in couch mode | One that is not full or being charged, and that of a controller |
| In-game panel | Real borderless and exclusive full-screen games, and beside anti-cheat software |
| Starting EA, Rockstar and Battle.net games | One real game each. The ways to start them were rewritten on 2026-12-31 from what other programs do; none of the three is on this PC |
| Couch trailers and music | Looping local audio files in couch mode. Trailers of today were seen on the game page only |
| Emulators | A played game in any of the five |
| Mods | A real game, for each of the six loaders |
| Save backups by themselves | A real game, one with files and one with saves in the registry |
| Sync between PCs | Two PCs and a real cloud drive |
| Friends at the four stores, wish list at Steam | A real account. Xbox and Epic were built from notes of others and answers made up after them. At GOG the page and the status service were looked at without a sign-in; whether a status names the game is not confirmed |
| Frame rates | Windows' events were never read, because no account here may. The numbers of the events were compared with this Windows' own list; counting and storing are tested with made-up times |
| The moment of an achievement | One that is really unlocked at Steam. Whether Steam writes its file at once or only after the game is not known; if late, nothing is kept |
| Saves of emulators | Real saves and memory cards; tried with made-up folders |
| Newer saves before the start | Two real PCs |
| Past prices | A real key at IsThereAnyDeal |
| Download limits, hours, sleep and shutdown | A real download; the PC was never put to sleep or shut down |
| Why a game did not open | A game that really fails; a runtime installer that is really run |
| Volume of each program, closing a game, menus of the icons, shortcuts | Tried by hand with a real game |
| Games both have, missing BIOS files, weak controllers | A real friends list, real files, a real controller |
| Resting behind a game | That it frees memory of the graphics card. Windows counted the same 46 MB with and without it, in a window that lay behind others; nothing was drawn and no processor time was used. To be measured with a real game in front |
| New parts that were not looked at on the screen | The tiles for frame rate and heat in the panel, the sentence on the requirements, the add-ons to leave out, the check before the start, the button in the panel that pauses the count |
| Uninstalling through Steam or Windows | The buttons were never pressed |
| Installer | A clean Windows 10 and 11, and an update from a real release |
| Accessibility | A whole session with Narrator or NVDA |

## Rules

Decided by the owner. They hold until the owner changes them. Never publish, push or release
without the owner's explicit yes.

**The library**

- Windows 10 and 11, 64-bit, native. The library is a SQLite file that opens without a connection.
- An installed game is not proof of owning it, and a subscription is not owning either.
- Similar titles are suggested, never merged silently.
- What the person changed, and what was known before a failed sync, survives.
- No server, telemetry or ads. No browser in the main window; WebView2 only for sign-in and the
  stores' own pages.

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
  them, switched off, and one click takes them out again. Loaders that cannot be switched off lie
  there only while the game runs with mods. BOHCA never replaces files of the game or of another
  tool.
- The game can always be started without mods. Protection against cheating is not touched.

**Sign-ins**

- Never copy client secrets of launchers, or credentials and browser profiles of other programs.
- Allowed: Epic's published launcher-compatible client (2026-10-16), and the published public clients
  for Microsoft Store/Xbox and Amazon (2026-10-17). That is no permission for others.
- Every sign-in is on the provider's page in a WebView2 profile below `auth/<store>`. Keys and refresh
  tokens lie in the Windows Credential Manager, access tokens only in memory. Nothing of it goes into
  the library, exports, logs or commits.
- No way around challenges or protection against bots.

**Rivals' code**

- Most are GPL-3.0, Gameyfin is AGPL-3.0, Kuro is not open source. Compare behaviour, never copy code.

## How to work here

### Build and check

Windows, Git, rustup and the Visual Studio Build Tools with C++. `rust-toolchain.toml` pins Rust
1.100.1 for `x86_64-pc-windows-msvc`; `scripts/bootstrap-windows.ps1` sets up a new PC and
`scripts/doctor.ps1` checks it. Before every commit:

```powershell
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
git diff --check
```

GitHub runs the same on every push (`checks.yml`), and builds and tries the installer when packaging
changes (`package.yml`). If another toolchain is the default on the PC, choose the right one per
command with `RUSTUP_TOOLCHAIN`; do not change rustup's settings. When dependencies change, also
`cargo deny check licenses sources` and `cargo audit`.

`target` grows without limit: it had reached 114 GB on 2026-12-29 and filled the drive. Look at its
size now and then, and run `cargo clean` when it is above some 30 GB.

### Try it on screen

Always on a copy of a library, never on the real one. Copy it with SQLite's backup, not as a file.

```powershell
target\debug\bohca.exe --data-dir C:\absolute\path\to\copy --smoke-seconds 60
```

- `--smoke-seconds` closes the window by itself, runs beside an installed BOHCA, and refuses to start,
  install or uninstall games. Keep it that way: copies list real games.
- An empty folder as `--data-dir` shows the welcome like for a new person.
- Capture only BOHCA's window and keep pictures outside the repository.
- API keys are shared by all copies through the Windows Credential Manager. Do not save or delete one
  in a test, and do not switch on "Start with Windows".
- Never sign in, buy, or act in an account for the owner, and never sleep or shut down the PC.
- If the PC runs the terminal inside a Store app such as Codex, start BOHCA with
  `scripts/start-windows.ps1`. Otherwise Windows quietly gives it another library.

A development build can be pointed at stand-ins. A release build does not know these variables:

| Variable | Stands in for |
| --- | --- |
| `BOHCA_TEST_GOG`, `BOHCA_TEST_ITCH` | The stores' downloads, `http://127.0.0.1:<port>`; files from another port |
| `BOHCA_TEST_SHOPS` | Prices, wish list, sales and friends |
| `BOHCA_TEST_MODS` | Thunderstore |
| `BOHCA_TEST_EMULATORS` | The makers of the emulators |
| `BOHCA_TEST_UPDATE_SERVER`, `BOHCA_TEST_UPDATE_KEY` | The update check |
| `BOHCA_TEST_DISCORD` | The name of the Discord pipe |
| `BOHCA_TEST_SYNC_FOLDER` | The choice of a sync folder |
| `BOHCA_SAMPLE_CAPTURES` | The folders of the gallery, with `steam` and `game-bar` inside |

Tests with `#[ignore]` ask real services or need files; run them by name when that part changes.

### Texts and languages

Every visible text is in `crates/bohca-core/locales`, one file for each of the 20 languages, and the
code has the key: `t!("common.play")`, `t!("hero.rate_score_10", score = 7)`. Add a key to all files,
with the same values in it; `key#one` is the singular and may be left out where a language has none. Lists keep keys and call `text(key)`. Logs and the console
stay English. Never decide something by comparing a text, and never translate a name from a database or
protocol: that broke the Amazon scan once. Tests find what is missing, unused or does not match:
`cargo test --locked -p bohca-core i18n`. A new language is a file there and a line each in `Language`
and `LanguageChoice` in `i18n.rs`. Turkish addresses the person with "sen".

### Changed GPUI

`vendor/` holds two GPUI 0.3.0 crates with small changes for idle CPU, memory and interface size.
[vendor/README.md](vendor/README.md) says which, and what to do when GPUI is updated; 0.3.0 was still
the newest on 2026-12-29. They are not in the workspace, so their test runs on its own:
`cargo test --locked -p gpui_platform_windows --lib -- frames_stop`.

### Releases

`scripts/package-windows.ps1` writes the installer, the ZIP, `SHA256SUMS.txt`, `update.json` and
`update.json.sig` to `dist/`; `scripts/test-installer.ps1` tries them under a test name. BOHCA looks at
the release that GitHub calls "latest", and believes it only with a signature that fits
`crates/bohca-metadata/src/update-key.pub`.

- The secret key is outside the repository in `%USERPROFILE%\.bohca-signing\update.key`. Never print,
  copy or commit it, and sign nothing but a real release with it. **If it is lost, no installed BOHCA
  will ever update itself again**, so it needs a copy offline.
- GitHub has no key. What its workflow builds announces no update.

### Set the PC up again

Not in Git and to be saved by hand before Windows is reinstalled: the library
(`%LOCALAPPDATA%\BOHCA\BOHCA\data`, best with BOHCA's own backup, and the folder `artwork` with it),
the signing key and `dist/`. Sign-ins and API keys cannot be moved; they have to be entered again.

## How the code is built

| Crate | What it does |
| --- | --- |
| `bohca-core` | Types and rules without screen, network or database: search, collections, suggestions, sync, mods, texts |
| `bohca-database` | SQLite: schema, migrations, syncing with sources, backups, exports |
| `bohca-connectors` | Reading stores, launchers, emulators and folders on this PC; account libraries; archives |
| `bohca-metadata` | Everything asked from the internet: pictures, texts, achievements, prices, news, mods, updates |
| `bohca-clips` | Keeps the last half minute of a running game and writes it as a clip |
| `bohca-platform-windows` | Registry, credentials, sign-in windows, processes, saves, controllers, tray |
| `bohca-app` | The interface (`src/ui`) and the background work (`src/worker.rs`, `src/worker/`) |

**Threads.** The interface gets finished snapshots and sends commands. It never opens the database, a
folder or a connection. One worker owns the database; its Tokio runtime does the network, and slow
work goes to the blocking pool. At most two requests at a time, 500 ms apart, and two jobs. Four
threads decode small pictures for what is on screen. A lock on the library keeps a second BOHCA out.

**Windows that stand still draw nothing.** Everything that moves must stop by itself, also with "Less
motion", and be gone in the tray.

**Unsafe code** is only for Windows interfaces, with a `SAFETY` comment. `unwrap` and `expect` are
refused by clippy, in tests too.

### Database

Schema 16. Every change of the schema is a new `migrate_v<n>.sql` that only adds, and before it runs
BOHCA writes a backup `before-schema-<n>-…`. An older BOHCA refuses a newer library. Restoring works
on a copy that is upgraded first.

| Table | Note |
| --- | --- |
| `games`, `catalog_entries` | A game, and the copies of it at the stores. IDs of both never change; merging moves copies |
| `metadata_values`, `user_overrides` | Every value with its source; what the person wrote wins |
| `external_ids`, `catalog_identity` | Numbers at other services; a conflict undoes the whole sync |
| `entitlement_observations` | When a store said that a game is owned. A missing game takes nothing away |
| `sync_runs`, `sync_changes`, `sync_fields` | What each scan changed. Only a complete local scan may mark a game as gone, and large losses wait for a yes |
| `play_sessions` | Counted time with idle time; open ones go on after a restart |
| `launch_profiles` | How a game is started; typed targets, no command shell |
| `completion_times`, `achievements`, `achievement_sets` | Schema 8 and 11 |
| `downloads` | Schema 12. Never holds temporary addresses |
| `pc_values`, `pc_sessions` | Schema 13, the sync between PCs |
| `wishes` | Schema 14 |
| `notices` | Schema 15. The newest 100 notifications, on this PC only and not part of the export |
| `frame_rates` | Schema 16. How a session ran, on this PC only and not part of the export |
| `settings` | Settings as JSON; `placed` lists itch.io games that BOHCA unpacked |

The JSON export (`bohca-library`, version 1) leaves out jobs, sync history, downloads and secrets.

### Pictures and texts

Missing fields are planned in small batches, at most 24 tasks per pass; games that are installed,
favorite or played lately come first. Finished or fruitless fields are looked at again after a week.

| Field | Asked in this order |
| --- | --- |
| Cover | SteamGridDB, Steam's portrait, IGDB, Steam found by title |
| Description and facts | IGDB, Steam, GOG, Steam found by title |
| Icon | SteamGridDB, Steam, GOG, the installed program, Steam found by title; else the cover stands in |
| Background | SteamGridDB, Steam, GOG, Steam found by title |
| Logo | SteamGridDB, Steam, Steam found by title |
| Console games | libretro's collection, then IGDB and SteamGridDB for that console only |
| Completion times | HowLongToBeat's website search, without an account, kept for a week |

- `worker/matching.rs` decides which game a provider means. Years in brackets, editions, "- CE" and
  marks are set aside, numbers and words such as "Remake" are not. Two of the same name are told apart
  by their year, or not at all. A match brings metadata only, never ownership and never a merge.
- When these rules get better, raise `RULES_SINCE` in `worker/automatic_metadata.rs` to the present
  time: what found nothing or was given up before that is looked for once more.
- HowLongToBeat wants every word of a search in its name, so a lone dash or "®" finds nothing.
- An answer 404 is final for a week. Other failures are repeated up to five times.
- Soundtracks, art books, add-ons and tools (`bohca-core/src/extras.rs`) stand under "Not games" and
  get a cover and facts at most. Installed, played, favorite or with a status, they count as games.
- Pictures come only from known servers over HTTPS, at most 20 MB and 8,192 pixels. The cache limit
  is 1 GB; chosen pictures are never cleaned away.
- 429 and 503 slow everything down. 401 and 403 stop that provider until there is a new key.
- Connections are checked at the start and every 15 minutes, HowLongToBeat every six hours; after
  trouble 1, 2, 5, 15 and 30 minutes later. Green means a real answer, not a saved key.

## How each source works

Learned from the stores' files and pages, mostly undocumented, and therefore the first thing to break.

### Which games are here, and which are owned

| Source | Installed games from | Owned games from | Started with |
| --- | --- | --- | --- |
| Steam | Registry, `libraryfolders.vdf`, app manifests; not the redistributables and dedicated servers | Web API with the person's key and SteamID | `steam://` link |
| Epic | `%LOCALAPPDATA%\com.epicgames.eglv2\installations.jsonl` (new launcher) and `%PROGRAMDATA%\Epic\EpicGamesLauncher\Data\Manifests` (old) | OAuth and Epic's library service, all pages, account checked before and after | `com.epicgames.launcher://apps/…` |
| GOG | Registry, 32 and 64 bit; entries with `dependsOn` are add-ons | The website's product list in BOHCA's own session, visible and hidden apart | The game's program with `launchParam` in `workingDir` |
| Xbox | Windows packages that the person picks | Microsoft Store collections; PC Game Pass and Ultimate apart, good for 24 hours | Windows app activation |
| Amazon | `GameInstallInfo.sqlite` of the launcher | Entitlements, all pages; only `state = "LIVE"` counts | `amazon-games://play/<id>` |
| Ubisoft | Registry `Ubisoft\Launcher\Installs\<id>`, names from the launcher's `configurations` file | GOG Galaxy's database on this PC | `uplay://launch/<id>/0` |
| Battle.net | `product.db`, which is Protobuf and not SQLite, and the uninstall list | GOG Galaxy's database on this PC | `battlenet://<code>` for the page, then `Battle.net.exe --exec="launch <code>"` |
| EA | Registry `EA Games`, then the uninstall list with EA as publisher | GOG Galaxy's database on this PC | `origin2://` link with the content id from `__Installer\installerdata.xml` |
| Rockstar | Registry `Rockstar Games\<title>` | — | `Launcher.exe -launchTitleInFolder <folder>`; there are no links |
| itch.io | `butler.db` of the itch app, `.itch.toml` | Official API with a key or PKCE, until an empty page | The game's program |
| Playnite | Its library folder (`games.db` and the files beside it), or JSON exports, one file or a folder of them | — | The imported program |

- Databases of launchers are copied and read as a copy. Nothing is ever written there, and their files
  with sign-ins (`auth\`, `device.json`, `secure.sqlite`, GOG Galaxy's registry key) are not opened.
- A scan that could not read something is partial and removes nothing.
- A launcher that is not there is no error, unless games of it are known as installed (`StoreAbsent`).
- An answer that is empty, cut off, contradictory or from another account is refused as a whole.
- Epic's own notes: the new list has no names, so they come from its `catalog-cache.json`. The new
  launcher's record wins over the old one.
- Microsoft leaves out products that are gone or not sold in the region. They are asked for once more
  one by one; if some stay unknown, the rest is imported and old knowledge stays.
- **EA and Ubisoft are not asked what somebody owns** (terms read on 2027-01-01). [Ubisoft's
  terms](https://www.ubisoft.com/legal/documents/termsofuse/en-US) name launchers of others and access
  to services that are not public among what is forbidden; [EA's
  agreement](https://tos.ea.com/legalapp/WEBTERMS/US/en/PC/) forbids access and taking data without
  its permission. Accounts are at stake. Ubisoft Connect's own files about it are encrypted and stay
  untouched. The owner chose GOG Galaxy's database instead: `LibraryReleases` with
  `LicensedReleases.isOwned`, keys `origin_…` and `uplay_…`; a key with `@steam` was bought there and
  is left out. Galaxy uses other numbers than the launchers, so a copy is recognised by its name
  and takes the launcher's number once it is installed.
- **Battle.net** has no list of owned games for other programs either, so it is read the same way.
  Galaxy's names (`battlenet_prometheus`) are turned into Battle.net's codes (`Pro`) with the table in
  `battlenet.rs`; the code is also what recognises a copy. Classic and test versions share the code
  of their game and stay copies of their own.
- **The achievements of EA and Ubisoft (3.2) ask the same services**, so the same terms speak against
  them. Nothing is asked before the person signs in for it. To be decided by the owner before a
  release.
- Newer versions of Ubisoft Connect write `configurations.vdat`, which is encrypted. Names of
  installed games then come from the registry or the folder.
- Amazon's cached list on this PC is protected with DPAPI and marked as possibly out of date.

**No own downloads from Epic and Amazon** (looked at on 2026-12-29). Epic's terms allow no other
programs and the account with all games is at stake; its launcher is changing. Amazon's service is
undocumented, breaks often for others and has few games. Install and Play are handed to their
launchers; Amazon's drops the link while starting, so BOHCA sends it again.

### Downloads from GOG and itch.io

- **GOG:** `www.gog.com/account/gameDetails/<id>.json` in the invisible session page lists the offline
  installers. BOHCA stops the page at the file server's address and fetches that without cookies. GOG's
  MD5 list checks every 10 MB, also after an interruption. Installers are Inno Setup.
- **itch.io:** `api.itch.io/games/<id>/uploads`, then a temporary address. The key goes to
  `api.itch.io` only. **butler 15.32.0** from `broth.itch.zone` unpacks and checks; its SHA-256 is known
  and compared before each use. Its background service is not used, because it writes the key in plain
  text. butler does not check `.zip` contents, so BOHCA does.
- What was installed is noted in `installed` of the data folder with sizes and checksums. That makes
  update, repair, move and uninstall possible. Before folders are moved, BOHCA writes down what it is
  about to do, and the next start finishes it or takes it back.
- A moved GOG game leaves a junction in the old place for its uninstaller. New Inno Setup versions do not
  write through one, so updates go to the real folder.

### Achievements

| From | Read in |
| --- | --- |
| Steam | The client's `appcache/stats` files without a key, only games started on this PC; the Web API for the rest |
| GOG Galaxy | `galaxy-2.0.db`, if installed, for the accounts connected in it |
| Epic | `store.epicgames.com/graphql` with the public account number; the profile must not be private |
| GOG | The public profile page `www.gog.com/u/<name>/game/<id>` |
| Xbox | `titlehub` and `achievements.xboxlive.com`, with a Microsoft sign-in |
| EA | `service-aggregation-layer.juno.ea.com`, sign-in on EA's page, token only in memory |
| Ubisoft | `public-ubiservices.ubi.com`, sign-in on Ubisoft's page |
| RetroAchievements | The official web API with the person's key |

Files are looked at on start, every five minutes and after a game; signed-in stores every twelve hours;
other lists after a game of theirs and after a week. If two sources know the same copy, the one with
more unlocked stays. Battle.net and Riot have no common list, for Rockstar no way was found, Amazon and
itch.io have none.

For RetroAchievements the game is recognised on this PC by the published checksum rules of `rcheevos`
(read, not copied): cartridges, arcade names, and `iso`, `bin`, `img`, `mdf` and `gcm` discs. Packed
discs, Dreamcast, Wii and PC Engine CD are found by name.

### Emulators

| Emulator | Started with | Downloaded from | Checked with |
| --- | --- | --- | --- |
| RetroArch | `-L <core> <file>` | `buildbot.libretro.com` | Checksums inside the archive |
| Dolphin | `-b -e <file>` | `dl.dolphin-emu.org` | Checksums inside the archive |
| PCSX2 | `-batch -- <file>` | GitHub | SHA-256 from GitHub |
| DuckStation | `-batch -- <file>` | GitHub | SHA-256 from GitHub |
| PPSSPP | `<file>` | GitHub | SHA-256 from GitHub |

- The console comes from the person's choice for the folder, then the ending, then the head of the disc,
  then the folder's name. A game is known by console and file name.
- Everything lies in `emulators/<name>`: `app`, `before` with the files of the last version that differ,
  and `installed.json`. `change.json` makes an interrupted update whole again.
- Arcade names come from RetroArch's `database/rdb`, its times from `.lrtl` files, covers from
  `thumbnails.libretro.com` only if the name or title is the same.

### Mods

Only `thunderstore.io` and `.zip` files that the person picks. Lists come in parts named after their
SHA-256. Mods lie in `mods/<game>/<profile>/`; beside the game go only the `*.dll` files of the loader,
and the command that BOHCA starts the game with leads them to the profile:

| Loader | Command | Without the command |
| --- | --- | --- |
| BepInEx | `--doorstop-enabled true --doorstop-target-assembly <path>`, before loader version 4 `--doorstop-enable true --doorstop-target <path>` | Off, by `doorstop_config.ini` with `enabled=false` |
| MelonLoader | `--melonloader.basedir <profile>` | Loads |
| Shimloader | `--mod-dir`, `--pak-dir` and `--cfg-dir` with folders in `shimloader` | Loads |
| ReturnOfModding | `--rom_modding_root_folder <path>` | Loads |
| GDWeave | `--gdweave-folder-override=<path>` | Loads |
| Lovely | `--mod-dir <path>` | Loads |

What would load without the command is put there at the start with mods and taken out when the game has
closed, when mods are switched off, before a start without mods, and when BOHCA starts, in case it was
closed before the game. If BOHCA never saw the game run, it stays until the next of these.

Steam games start with `steam.exe -applaunch`. Files that BOHCA did not put are never replaced. Profile
codes are the same as those of r2modman. Not covered: Epic and Xbox copies, Nexus Mods.

### Sync between PCs

`BOHCA Sync/` holds `folder.json`, `pcs/<id>.bohca` and `saves/<id>.bohca`. Every PC writes only its own
file with all it knows, so nothing is overwritten and conflict copies do no harm. Argon2id makes a key
from the password, which unlocks a random key; each file is AES-256-GCM in parts of 1 MiB. Each field has
a time that is always later than that of the value it replaces, so a wrong clock loses nothing. Code:
`bohca-core/src/pc_sync.rs`, `bohca-database/src/pc_sync.rs`, `bohca-connectors/src/pc_folder.rs`.

### Prices, wish list, friends, news

| What | Where | When |
| --- | --- | --- |
| Steam | `IStoreBrowseService/GetItems`, `storesearch`, `appdetails`, `IStoreQueryService/Query` | Twice a day if something is on the list |
| Steam's wish list | `IWishlistService/GetWishlist`; an empty answer removes nothing | If switched on |
| GOG | `api.gog.com/products/prices`, `catalog.gog.com/v1/catalog` | As above |
| Epic | `store.epicgames.com/graphql`, `freeGamesPromotions`; if it refuses, its prices are left out | As above |
| Free games | Epic: `freeGamesPromotions`. GOG: the giveaway part of its home page at `sections.gog.com`. Amazon Prime: LootScraper's feed `feed.eikowagenknecht.com/lootscraper_amazon_game.xml`. If one does not answer, what it said last stays | As above; Prime only if switched on |
| Steam Family | A page sign-in of its own (`auth/steam-family`). `pointssummary/ajaxgetasyncconfig` gives a pass for a day, which stays in memory; then `IFamilyGroupsService/GetFamilyGroupForUser` and `GetSharedLibraryApps`. Undocumented | Once a day after the sign-in |
| Friends at Steam | `GetFriendList` hourly, `GetPlayerSummaries` every two minutes; nothing is saved | If switched on |
| Friends at Xbox | `peoplehub.xboxlive.com/users/me/people/friends/decoration/presenceDetail`, contract 7, every two minutes with the sign-in of the library; the pass stays in memory for four hours. Undocumented. The game is found by its name, as Xbox tells no number the library knows | If switched on |
| Friends at Epic | `friends-public-service-prod…/friends/api/v1/<id>/summary` and names from `account/api/public/account` hourly; `presence-public-service-prod…/presence/api/v1/_/<id>/presence?circle=friends` every two minutes. The launcher's `runningApp` names the game, otherwise `EOS_ProductName`. The pass stays in memory for up to four hours. Undocumented | If switched on |
| Friends at GOG | The person's own profile page in an invisible browser with the sign-in of the library, every six hours: `profilesData.currentUserFriends`. The sign-in does not leave that browser. Then `presence.gog.com/statuses?user_id=…` every two minutes, which needs no sign-in, and the title of a `game_id` from `api.gog.com`. Undocumented | If switched on |
| News | `store.steampowered.com/feeds/news/app/<id>`, kept in `news.json` | Every six hours |

Two shops have the same game only if title and one maker agree. Prices in different money are never
compared. Past prices come from `api.isthereanydeal.com` with the person's own key in the header
`ITAD-API-Key`: `lookup/id/shop/61/v1`, `games/historylow/v1` and `games/history/v2` over two years,
again after three days. Without a key it is never asked.

### The rest

- **Shared, not owned:** the identity field `family_shared` is `yes`, `no` or `over`. A manifest whose
  `LastOwner` is no account of this PC says `yes` without any sign-in. With `over` a game that is neither
  owned nor installed is not listed, but keeps its status and notes.
- **The screen of a game:** `screen-before.json` in the data folder says what the screen was like. It is written
  before anything changes and removed when everything is back. A second BOHCA (`--mind-screen`) waits
  beside the first and puts the screen back if that one is gone; a note that is left is used at the next start.
- **Restoring:** `OldCopy` opens a copy of the chosen file through `Database::open`, so its migrations run
  there, and a new migration needs nothing in `restore`. The comparison reads the same copy.
- **Discord:** the local pipe `\\.\pipe\discord-ipc-0` to `-9`. Told are the title and the start. It is
  cleared about 20 seconds after the game, when it is certain that no launcher handed over to another.
- **Playtime:** a session follows every process from the game's folders and ends 20 seconds after the
  last one. Games started elsewhere are looked for every five seconds.
- **Frame rate:** a trace session of Windows with three events that say "a picture was shown": 42 and 55 of
  DXGI, 1 of Direct3D 9, and 184 of the graphics kernel for Vulkan and OpenGL. Only the program in front
  is counted, in places of a tenth of a millisecond, so memory does not grow. Gaps of a second and
  more are loading. Needs the group *Performance Log Users*. The heat of the card comes from
  `D3DKMTQueryAdapterInfo` without any right.
- **Resting:** after five seconds behind the window of a game or minimized, BOHCA draws nothing and drops
  its pictures from the graphics card (`ui/resting.rs`). `BOHCA_TEST_REST` does so without a game.
- **Cutting a clip:** it can only begin at a whole picture. BOHCA asks the encoder for one every second,
  which an ignored test checks on the real encoder without a window. Clips of other programs may have
  them more rarely; then the cut says how much earlier it begins, or refuses if nothing would be cut.
- **The moment of an achievement:** every three seconds the date of Steam's file of the running game; new
  entries count only if they are at most 15 seconds old, or as old as a clip is long.
- **What BOHCA asked for:** every request passes one list in memory, shown in Settings by address.
- **Save places:** the Ludusavi Manifest, by Steam or GOG number, then by title. It must never be put into
  the repository or a package, because PCGamingWiki allows no commercial use.
- **Screenshots:** Steam's `userdata/<account>/760/remote` and the Game Bar's folder, read only.

## Design

"Sahne" is Turkish for stage: the game's artwork leads and BOHCA stays out of its way.

| Part | Where | Behaviour |
| --- | --- | --- |
| Welcome | `ui/welcome.rs` | Seven steps over the whole window at the first start; also opened by Settings → Setup |
| Rail | `ui/shell.rs` | 76 px, expands with labels. Navigation, then favourite and recent games when the window is tall enough |
| Command palette | `ui/palette.rs` | Ctrl+K. One field and one list over the dimmed page: games with their icon and store, then pages and actions |
| Title bar | `ui/shell.rs` | Transparent, floats over content. Search, offline or paused state, activity bell, window controls |
| Home | `ui/home.rs` | Full-width stage for one game, paged shelves, then the whole library as a grid |
| Library | `ui/library.rs`, `ui/list.rs`, `ui/collections.rs`, `ui/smart.rs` | Collections panel, smart collection dialog, store segments, filters, sorting, density, grid or list |
| Status, notes, bulk edit | `ui/edits.rs` | Four statuses, a bar while several games are chosen, and a toast with Undo after every change |
| Suggestions | `ui/suggest.rs` | One large suggestion with its reasons, smaller alternatives below |
| Details | `ui/details/` | Full-bleed hero, facts, reading column and secondary column. List mode docks the game list beside it |
| Bell | `ui/notices.rs`, `ui/notifications.rs` | Notifications on one side, running work and gaps on the other. The badge counts what is unread; red only if the person has to do something. A dock appears only while work is running. There is no status bar |

- Artwork is the only decoration. Covers and shelves have no frames.
- Home and Details take their canvas, surfaces and accent from the selected game
  (`ThemeTokens::with_game_ambience`). Other pages use the chosen palette.
  Settings → General turns this off.
- One filled button per view: the action that starts or opens the game.
- A game without artwork gets a typographic cover. Its colour is derived from the
  title, so it never changes between sessions.
- Whatever can be clicked calls `reach` or is made by a shared control, so that Tab stops at
  it and screen readers know it. Icon buttons get a name with `named`. See `ui/reach.rs`.
- With `theme.contrast`, no tint, no artwork behind text, and outlines on controls.
- Motion goes through GPUI animations, which stop with "Less motion".
- Every page starts with `page_header`, `TITLEBAR_HEIGHT + 12` below the top edge,
  inside `GUTTER` margins.
- Sizes, spacing, radii and colours come from `ui/theme.rs`. Shared controls come
  from `ui/components/mod.rs`.

## Performance

Measured on the owner's laptop: Windows 11, i7-7700HQ, 32 GB, GTX 1050 Ti and HD 630.

**Budget:** idle CPU at most 0.1 % of a core, a window within 500 ms, at most 200 MiB while browsing
1,000 games, pictures released in the tray. Measured again on 2026-12-31, and kept:

| Games | Idle CPU of one core | Window | Library on screen | Memory, idle / peak |
| ---: | ---: | ---: | ---: | ---: |
| 0 | 0.05 % | 0.2–0.3 s | 1.0 s | 69 / 71 MiB |
| 2,000 | 0.06 % | 0.2–0.3 s | 1.0 s | 96 / 107 MiB |
| 10,000 | 0.07 % | 0.2–0.3 s | 1.0 s | 138 / 153 MiB |

One run each. Scrolling 1,000 covers took 163 MiB at most, at 68 frames per second. In the database,
reading 10,000 games takes 116 ms, a search 2.7 ms and one with a typing error 30 ms.

While covers and texts are being downloaded, BOHCA takes about 5 % of one core with 2,000 games and
15 % with 10,000. It was 14 % and 31 %: after every single download it read the whole library again,
and asked the drives again whether each game is still there. Now one download reads one game
(`Database::game`), the window is told about several downloads at once, more rarely the longer that
takes (`TOGETHER` and `REST` in `worker.rs`), and what the drives said counts for ten minutes there
(`KNOWN`). Everything the person does, and every scan, still asks the drives. The peak is 138 MiB
with 2,000 games and 219 MiB with 10,000.

How to measure, with nothing compiling. The made-up libraries are offline, otherwise BOHCA looks for
their covers and is not idle:

```powershell
cargo run --release --locked -p bohca-database --example benchmark -- --export-dir target\bench-fixtures
.\scripts\measure-windows.ps1 -Counts 2000 -MaxIdleCpuPercent 0.1
.\scripts\measure-windows.ps1 -Counts 1000 -FixtureRoot <folder with a library that has covers> -Scroll -MaxWorkingSetMiB 200
```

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
  other programs used the graphics card. With the PC to itself, before step 1.9, 1,000 covers
  scrolled at 120 frames per second on a 120 Hz display.

Their own figures, not comparable with these: Irori 131 MiB idle and 0.07 % CPU (Linux), Heronite about
150 MB, 0.1 % and 215 ms to start, OpenPlay 180 to 240 MB.

### Recording a game

Measured on 2027-01-01, before anything was built. A made-up game at 1920x1080 on the owner's laptop
(Intel HD 630 drives the screen, games run on the GTX 1050 Ti), recorded at 60 pictures a second and
20 Mbit/s with the last seconds kept in memory. Each run was compared with the game alone just
before and after it. Not measured: a real game, sound, AMD, a PC with one graphics card, 1440p, 4K.

| Recorded on | Game at full load | Fast game | Clip |
| --- | --- | --- | --- |
| No recording | 72 fps, slowest 1% 65 | 280 fps, slowest 1% 220 | |
| Intel, the card of the screen | 72 fps, slowest 1% 58 | 280 fps, slowest 1% 140 | 56 to 59 pictures a second |
| NVIDIA, the card of the game | 67 fps, slowest 1% 55 | 259 fps, slowest 1% 120 | 21 to 23 pictures a second |

- The way: `Windows.Graphics.Capture`, the card's video processor to NV12, and its H.264 encoder from
  Media Foundation. Nothing has to be shipped with BOHCA, and nothing enters the game.
- **The card that drives the screen has to record.** It costs about a tenth of one processor core and
  was as good with all processor threads busy. Thirty seconds need about 75 MB of memory.
- The card of a game at full load has no time left for it. A higher graphics priority changed
  nothing. Part of this may be the way of the pictures from Intel to NVIDIA, which a PC with one
  card does not have; that has to be measured there before the function is offered on one.
- The yellow frame around a recorded window can be switched off. Asking for at most 60 pictures
  works.
- NVIDIA's encoder does not start on such a laptop unless the program exports `NvOptimusEnablement`.
  BOHCA must not do that, as it would then draw with the gaming card itself. A helper process could.

**What is built** (`bohca-clips`, off by default). One thread looks once a second which window is in
front. If it belongs to a running game, is large enough, not in exclusive full screen and not beside
anti-cheat software, its pictures and its sound are kept for 30 seconds:

- It records only where the screen hangs on another card than the one Windows calls the fastest.
  Everywhere else it refuses and says why.
- The sound comes from Windows' process loopback, so it is that of the game and its child processes
  alone. Pictures and sound carry the same clock. In the clip, a tone that the made-up game played
  together with a flash came 63 to 87 ms after it. That includes what Windows needs before it
  plays a sound, so the true gap is smaller; how much was not measured.
- Encoded pictures are dropped only up to a whole one, so a clip has 30 to 32 seconds. Intel's encoder
  makes a whole one every 2.1 seconds, although it is asked for one each second.
- A screen on which nothing moves gives no pictures. Without care a clip after a pause would be
  minutes long; `ring::times` puts old pictures at the beginning.
- The file is written beside its final name by a thread of its own while the recording goes on. It took
  half a second for 55 MB.
- When the size of the window changes, the recording begins anew.

## Rivals

Stars, releases, notes and READMEs were read on 2027-01-01, together with about 300 further projects
that GitHub's search gave. The marks of the older rivals come from 2026-12-27. **No rival was installed or run**, so nothing here says how well
something works.

| Project | Built with | Runs on | Stars | What it is best at |
| --- | --- | --- | ---: | --- |
| [Heronite](https://github.com/RafaelGoulartB/Heronite) | Rust, GPUI | Windows, Linux | 910 | The closest rival: same toolkit, broad library, achievements, console mode, sync, add-ons |
| [Irori](https://github.com/irori-app/irori) | Rust, GPUI | Windows, Linux, macOS | 586 | Widest scope: store installs, emulators, mods, deals, tuning; published benchmarks |
| [Kuro](https://github.com/kurolauncher/kuro-launcher) | Rust, Tauri | Windows, Linux, macOS | 31 | Instant replay, automatic clips, per-game performance boost |
| [efxlve Launcher](https://github.com/efxlve/efxlve_launcher) | Rust, Tauri | Windows, Linux, macOS | 20 | **New here.** Installs from seven stores, overlay with frame times and volume per program, clips, release calendar, 16 languages with Turkish |
| [PS5 Game Launcher](https://github.com/arisqz/PS5-GameLauncher) | Rust, Tauri | Windows | 171 | **New here.** The look of a PlayStation 5 on the PC, Discord calls, YouTube and Spotify. About 33,000 downloads since October |
| [Cove](https://github.com/bjoernhar10/Cove-Launcher) | Rust, Tauri | Windows, Linux, macOS | 5 | **New here.** Calm, MIT, sync through one's own cloud, price alerts |
| [Kanso](https://github.com/SpheralComa441/Kanso) | Rust, Tauri | Windows, macOS | 3 | **New here.** Deals, renews the DLSS of a game, plugins in a sandbox |
| [Hoard](https://github.com/rleeon/hoard) | Rust | Windows, Linux, macOS | 276 | **New here.** Every version of every save, synced; a launcher since 2.0 |
| [OpenPlay](https://github.com/Screamycat/OpenPlay) | Electron, Rust core | Windows, Linux, Android | 3 | Animated covers, achievement hub, device sync, themes |
| [Hearth](https://github.com/koubayashi/Hearth) | Rust, Tauri | Windows | 2 | Accurate playtime, with idle time separated |
| [Hex Launcher](https://github.com/HexArchy/hex-launcher) | Rust, web UI | Windows, macOS, Linux | 1 | "What to play", "will it run", family profiles, phone remote |
| [Arnav Games](https://github.com/Arnav-Dugad/arnav-games) | C#, WebView2 | Windows | 1 | Library health, launch pre-flight, performance journal |
| [CouchDesk](https://github.com/pablonolascoo/couchdesk) | Rust, Tauri | Windows | 1 | Replaces the desktop with a console screen |
| [Vitra](https://github.com/MindlZ/Vitra) | Electron | Windows | 0 | Simple library with friends and captures |
| [Gameyfin](https://github.com/gameyfin/gameyfin) | Kotlin server | Browser | 1186 | Self-hosted library sharing |
| [Retrom](https://github.com/retrom-project/retrom) | Go, Next.js server | Browser | 3 | Self-hosted emulation in the browser |

Gameyfin and Retrom are servers and only listed for completeness. Further ones that were looked at:
LiftOff and Mantel (Windows handhelds), Boxshelf and Kame (game cases in 3D), Hurbex and Chez Haruo
(installed games, small and quick), Playnite Fullscreen GPUI (GPUI over a Playnite library), Omakade
(Linux), Heroic (13,057 stars, 3.0 in beta). Hydra, VEXA and Arachnel also lead to games from
elsewhere than the stores and are no example. Some projects of December 2026 with names of well-known
programs and over 200 stars within weeks look like bait; they were left out.

**The large ones**

- **Playnite** 10.68 (2026-12-24) had 73,660 downloads in a week. Version 11 is written in private and
  has no date; its full-screen mode is planned for the second beta.
- **GOG Galaxy** gets a new client in 2027 ([TechPowerUp](https://www.techpowerup.com/354548/gog-announces-new-galaxy-launcher-for-linux-in-2027-with-faster-launching-for-macos-and-windows-also-coming)).
  BOHCA reads the database of today's (12.5), so this has to be looked at when the beta comes.
- **Xbox mode** of Windows 11 starts a full-screen "home app" since April 2026
  ([Microsoft](https://support.microsoft.com/help/5070297)). No official way for other launchers to
  become one was found. [AnyFSE](https://github.com/ashpynov/AnyFSE) makes it possible for any program.

**New since the last look (2026-12-29)**

- **Heronite 2.6.0** (2026-12-30): a picture at the moment of an achievement, volume per program in
  its panel, six themes that change the layout, a table with columns of one's choice, Playnite and GOG
  Galaxy imports, a build for ARM. Ukrainian is being added. About 71,000 downloads in all.
- **Irori 1.7.1** (2026-12-29) only repairs 1.7.0, which brought its panel, Google Drive, Battle.net
  without its launcher, Nexus collections, and cheats and texture packs for emulators.
- **Hex** works on its Discord connection since 0.6.0. **Kuro** 2.0.1 (2026-12-20), no news since.
- Quiet: OpenPlay and Hearth since December, CouchDesk since November, Vitra and Arnav Games since October.

✅ present · ◐ partial · — not present (BOHCA), or not found (rivals)

| | BOHCA | Irori | Heronite | Hex | OpenPlay | Kuro | Hearth | Arnav | efxlve | Cove |
| --- | :-: | :-: | :-: | :-: | :-: | :-: | :-: | :-: | :-: | :-: |
| **Library** | | | | | | | | | | |
| Many PC stores in one library | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ◐ | ✅ | ✅ | ✅ |
| Owned but not installed games | ✅ | ✅ | ✅ | ✅ | ✅ | — | ✅ | ◐ | ✅ | ✅ |
| One entry for duplicate copies | ✅ | ✅ | ◐ | ✅ | ✅ | — | ✅ | ✅ | — | — |
| Shows where each metadata value came from | ✅ | — | — | — | — | — | — | — | — | — |
| Library health and repair page | ✅ | ◐ | — | — | — | — | — | ✅ | — | — |
| Command palette | ✅ | ✅ | ✅ | — | — | — | — | ✅ | ✅ | ✅ |
| Playnite import | ✅ | ✅ | ✅ | ✅ | ✅ | — | — | — | — | ✅ |
| **Playing** | | | | | | | | | | |
| Playtime for games started in the app | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Playtime for games started anywhere | ✅ | — | ✅ | — | — | ◐ | ✅ | ✅ | — | — |
| Achievements | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | — | ✅ | ✅ | ✅ |
| Local save backups | ✅ | ✅ | ✅ | ✅ | ✅ | — | ◐ | — | ✅ | ✅ |
| Sync between PCs | ✅ | ✅ | ✅ | ✅ | ✅ | — | — | — | ✅ | ✅ |
| **Couch** | | | | | | | | | | |
| Controller navigation | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Fullscreen console mode | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Panel over the running game | ✅ | ✅ | ✅ | ✅ | — | — | — | — | ✅ | — |
| **Beyond the library** | | | | | | | | | | |
| Installs or updates some store games itself | ✅ | ✅ | ✅ | ✅ | — | — | — | — | ✅ | ✅ |
| Emulators and ROMs | ✅ | ✅ | ✅ | ✅ | ✅ | ◐ | — | — | — | ✅ |
| Mods | ◐ | ✅ | ◐ | ✅ | — | ◐ | — | — | — | ◐ |
| Deals or prices | ✅ | ✅ | — | ✅ | — | — | — | ✅ | — | ✅ |
| Friends | ◐ | ◐ | — | ✅ | — | ✅ | — | ✅ | — | — |
| **Product** | | | | | | | | | | |
| Public download | — | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Updates itself | ◐ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | — |
| Interface languages | 20 | 19 | 10 | 12 | — | 5 | — | — | 16 | — |
| Turkish interface | ✅ | ✅ | ✅ | ✅ | — | — | — | — | ✅ | — |
| Permissive licence | ✅ | — | — | — | — | — | — | ✅ | — | ✅ |

BOHCA's partial ones: mods cover Thunderstore (BepInEx, MelonLoader, Shimloader, ReturnOfModding,
GDWeave, Lovely) plus local `.zip` archives, without Nexus Mods. Friends are those at Steam,
Xbox, Epic and GOG, without chat. The update check works, but there is no release for it to find.

**Ahead:** every value shows its source, nothing is merged or lost silently, custom fields, 20
interface languages (ahead of Irori's 19), prices and achievements from many stores, a permissive
licence unlike Irori and Heronite. **Behind:** no download, little tried with the real thing, fewer
mod sources, no themes that change the layout.

**What the rivals have and BOHCA has not** is in [alınabilecekler.md](al%C4%B1nabilecekler.md), in Turkish:
182 ideas from 73 projects by area, with who has them, size and risk. None is decided. An
idea the owner chooses becomes a step in this file and leaves that one.

| Rival | What BOHCA can honestly aim at |
| --- | --- |
| Vitra, Hearth, Arnav Games, CouchDesk | The more complete library: reached on paper |
| efxlve | The nearest new one: as broad and with a download. BOHCA leads with emulators, mods, duplicates and sources of values, and without a web interface |
| OpenPlay, Hex | The same essentials without a web interface; Hex now leads with its panel |
| Kuro | The better library. Saving the last moments is now in both; clips that it makes on its own remain its advantage |
| Heronite | Better on Windows: data quality, design, no lost playtime |
| Irori | The better focused Windows library. Matching all it does is not a goal |

## Finished steps

| Step | What | Notes |
| --- | --- | --- |
| 1.1 | Follow the whole game, not the first process | A session follows every process from the game's folders and ends 20 seconds after the last one exits. Time asleep is not counted, and a second launch joins the open session. Still to be confirmed with real games from each store |
| 1.2 | Stop recording failed detection as play | A game that does not appear within three minutes is stored as not observed, and BOHCA says so |
| 1.3 | Track games started anywhere | While BOHCA is open or in the tray, it looks every five seconds for new programs in the folders of known games. Under 30 seconds is not play, and games sharing a folder are left out. A switch in Settings turns it off. Still to be confirmed with real games from each store |
| 1.4 | Separate idle time; survive a restart | A session is saved every ten seconds and continues after a restart if the same game still runs. Ten minutes without input are noted as idle and stay part of the playtime. Schema 10 |
| 1.5 | Start with Windows, to the tray | Off by default. The tray icon never appeared before; it now opens BOHCA and offers to quit |
| 1.6 | Find saves reliably | Uses the Ludusavi Manifest (about 13,000 games with saves on Windows), matched by Steam or GOG id, then by title. The list is downloaded, never bundled, because PCGamingWiki content is licensed for non-commercial use. Restoring first keeps a copy of the current saves. Saves in the Windows registry are reported but not backed up |
| 1.7 | Continuous checks on GitHub | Format, clippy and tests on every push, in `.github/workflows/checks.yml`. The first run passed |
| 1.8 | Repair performance measurement | `--smoke-scroll` opens the cover grid and logs frame times; `measure-windows.ps1` refuses a run that showed no covers and fails when a given budget is exceeded |
| 1.9 | Meet the performance budget | On the PC above: idle CPU at most 0.1 % of a core, window within 500 ms, at most 200 MiB while browsing 1,000 games, artwork memory released in the tray. What appears within 500 ms is a small launch screen; the library itself takes 1.0 to 1.1 s there, see "Performance". Needs two changed GPUI crates in `vendor/` |
| 1.10 | Per-user installer, portable ZIP, checksums | No administrator rights, and no Visual C++ package needed first. The portable copy keeps its library in its own folder. `test-installer.ps1` installs, updates and removes BOHCA under a test name; it passed on the PC above. Still to be confirmed on a clean Windows 10 and 11. The files are not signed, and no release is published |
| 1.11 | Signed update check | Asks GitHub once a day, with nothing about the user in the request; can be turned off. The version, size and checksum must be signed with the key built into BOHCA. On request it downloads the installer and updates an installed copy; a portable copy gets a link. Tried with a test server and key: a damaged installer was refused, a good one updated BOHCA and opened it with the same library. Still to be confirmed with the first real release |
| 2.1 | Ctrl+K command palette | Games, pages, settings and actions in one list. Enter plays an installed game or opens the page of any other; Shift+Enter always opens the page. Accents, punctuation and Turkish letters do not matter, and first letters work ("gta"). Also fixed: Space could not be typed in any text field, and no shortcut worked until the first click |
| 2.2 | Typo-tolerant search | The palette and the library use the same search in `bohca-core`. When nothing fits, names with the fewest typing mistakes are shown and marked as similar: one mistake in words of four to seven letters, two in longer ones. Shorter words and numbers have to be right. On the PC above, the slowest case (every name resembles the typed text) takes 31 ms with 10,000 games; a search that fits takes 3 ms |
| 2.3 | Turkish and English interface | About 1,600 texts moved to one file per language. BOHCA follows Windows, or the choice in Settings → General and the palette, and changes at once. Messages kept from earlier are shown in the chosen language too. Tests fail when a text is missing in a language, unused, or fills in other values. Names, descriptions and genres stay as the stores supply them; the console options and log files stay English. More languages later |
| 2.4 | Smart collections | Saved rules that fill themselves: store, tag, genre, installed, favorite, played or never played, playtime, last played, time to beat and own rating, joined by "all" or "any". The editor shows the fitting games while the rules change, and the current filters can be kept as a collection. Rules follow a renamed tag. |
| 2.5 | Status, notes and bulk edit with undo | Playing, Backlog, Completed and Dropped, shown on covers, in the list, as tabs, as a shelf on Home and as a rule for smart collections. A note per game. Several games can be chosen with Ctrl, Shift or Ctrl+A to change status, tags, favorites or hide them together. Ctrl+Z takes back the last 100 changes of this kind until BOHCA closes. Playnite import brings statuses and notes along. Everything in the Edit game dialog is covered too: name, description, tags, pictures, time to beat, launch options, merging and splitting |
| 2.6 | "What should I play?" | Suggests games from the own library for an evening, a weekend or a few weeks, and says why: status, own and critics' rating, favorite genres, time left. Works offline and without any account |
| 2.7 | Sortable columns in the list view | Status, playtime, last played, time to beat, rating, release, store and genres; a click on a heading sorts. The order is remembered and also applies to covers. Games without a value always come last. Columns that do not fit are left out. Also fixed: "Shortest first" sorted the longest first. Headings can be dragged to another place, or moved with the arrows in the columns menu |
| 2.8 | Accessibility pass | Tab, Enter, Space, the arrow keys and the menu key reach everything, with a visible ring; dialogs keep the keyboard to themselves. Interface size up to 150 %, high contrast and less motion follow Windows or an own choice. Controls have names and roles for screen readers, checked through Windows UI Automation; a full session with Narrator or NVDA is still to be done |
| 3.1 | Achievement model with sources and rarity | A list belongs to one store copy and says where and when it was read; the copy that is furthest stands for the game. Kept through merging, splitting, backups and exports |
| 3.2 | Steam, GOG, Epic, Xbox, EA and Ubisoft Connect | Steam is read from the files of the Steam client, without a key, in the language of BOHCA; with the Web API key also games never started on this PC. How many players have each one is asked from Steam. GOG and Epic come from GOG Galaxy when it is installed, otherwise online with the accounts connected for the library. Xbox, EA and Ubisoft Connect have a sign-in of their own under Connections. **Not yet tried with real accounts** of Epic, GOG, Xbox, EA or Ubisoft; see [How each source works](#how-each-source-works) |
| 3.3 | Achievements on the game page and a hub | A tab with all, unlocked and locked ones, and a page with recently unlocked, rarest, nearly complete and complete games. Hidden ones stay hidden until clicked |
| 3.4 | 365-day activity calendar and sessions | On the statistics page: every day of the past year, longest streak and day, and the sessions of a chosen day. Playtime imported from stores has no days and is not in it |
| 3.5 | Year in review with a share image | A 1080 × 1350 PNG to save or copy, drawn on this PC and never uploaded. Years before BOHCA counted playtime show the achievements of then |
| 3.6 | Screenshots and clips gallery | Reads the folders of Steam and the Game Bar, by month and by game, also on the page of each game. Nothing is moved or deleted. Recordings made by Steam itself are stored in pieces that no other player opens, and are left out |
| 4.1 | Fullscreen console layout | Opens with F11, the View, Share or minus button, `--couch` or at every start. Sections for recent, installed, favorite and all games, a page for each game, and the search for installed games on first run |
| 4.2 | All controllers | All four XInput places, and everything else through Windows.Gaming.Input. Connected and removed at any time; the icons follow the controller used last. **Not yet tried with a real controller** |
| 4.3 | On-screen keyboard | In the search of couch mode, with Turkish letters in Turkish. Other text fields still need a real keyboard |
| 4.4 | System menu | Volume, sleep, restart, shut down; the last two need holding for 1.3 s |
| 4.5 | Animated covers and sound cues | Only the chosen cover moves, at most 24 MB of pictures; never on battery, with less motion or while the window is not in front |
| 5.1 | One download queue | Pause, resume, order, disk-space check. After a restart, what is on the disk is checked piece by piece and only the rest is fetched. A lost connection is waited for |
| 5.2 | GOG | The official offline installers with owned add-ons, in the chosen language, through the GOG sign-in BOHCA already has. GOG Galaxy is not needed. **Not yet tried with a real GOG account**, only with a stand-in server |
| 5.3 | itch.io | BOHCA downloads; butler, itch.io's own tool, unpacks and checks. butler is fetched from itch.io once, in one known version, and never gets the account's key. **Not yet tried with a real itch.io account**, only with a stand-in server and the real butler |
| 5.4 | Epic, then Amazon | Account risk and provider terms reviewed before each. **Epic, reviewed on 2026-12-29:** an own download is put off until the preview of Epic's new launcher ends; its terms do not allow it and the account is at stake. Instead BOHCA now finds the games of the new launcher and hands Install and Play over to it. **Not yet tried with a real game installed by it.** **Amazon, reviewed on 2026-12-29:** no own download either; undocumented service, unclear terms, often broken for others, few games. Play and Install are handed over to Amazon's launcher instead. **Not yet tried with a real Amazon game** |
| 5.5 | Update, repair, move, uninstall | For games that BOHCA installed from GOG and itch.io. An update of an itch.io game keeps saves and changed settings; a move is checked file by file and survives an interruption at any step; uninstalling leaves saves unless told otherwise. **Not yet tried with a real GOG or itch.io game**, only with made-up ones, real Inno Setup installers and the real butler |
| 5.6 | Storage map | Every drive with its free space, a map of the installed games by size, and a list by size or by how long a game was not played. BOHCA uninstalls its own games; for others it opens Steam's question or Windows' list of apps. **The buttons for Steam and Windows were not pressed in tests**, so that no real game was at risk |
| 6.1 | Detect installed emulators, scan ROM folders | RetroArch, Dolphin, PCSX2, DuckStation and PPSSPP; 24 consoles, told by the ending, the disc itself or the folder. Games of several discs are one entry. **Tested with stand-in programs only**, because no emulator was installed |
| 6.2 | Platforms, artwork and playtime | Filter by console and smart collection rule; covers and logos of the right console without a key; details from IGDB for that console only; room on the drives; times that RetroArch has counted. Arcade games with their real names from RetroArch's own lists |
| 6.3 | RetroAchievements | With the person's own key and name. Games are known by their contents like in the emulators, packed discs by their name; checked against the values in RetroAchievements' own tests. **Not tried with a real account** |
| 6.4 | Install and update emulators, with rollback | All five, from their makers' own servers and only when asked; RetroArch with the cores that the library needs. Saves and settings stay, a power cut leaves one whole version. No ROMs, BIOS files or keys. **Tried with the real archives, but no game was played** |
| 7.1 | News of owned games | A shelf on the home page and a tab of each game, to be read inside BOHCA in its language; from Steam's public feeds, no account or key. Also for copies from other stores when the game is in Steam's shop |
| 7.2 | Sync between PCs | Through a folder the person chooses, encrypted with a password; no account or server. What the person entered, collections and counted playtime come together field by field, whatever order the files arrive in. Saves go along if wanted, are offered on the game page and never replace something by themselves. **Tried with two libraries on one PC, not yet with two PCs and a real cloud drive** |
| 7.3 | Mods from Thunderstore | For the games there that use BepInEx, which is most of them, from Steam, GOG, itch.io or added by hand. Search, install with all that is needed, update, switch off, remove, profiles, and profile codes that other mod managers understand. Mods stay out of the game's folder, and the game can always start without them. **Tried with a made-up game and server, not yet with a real modded game** |
| 7.4 | Deals and wish list | Look for games at Steam, GOG and Epic, see the prices side by side with the discount, its end and the lowest price BOHCA saw, and be told when a game gets cheaper or reaches a price of one's own. The wish list at Steam comes in if wanted. Also what each shop sells for less now, and what Epic gives away. The list goes along in the sync between PCs. No account, no ads, no partner links; buying is done in the shop. **The list at Steam was tried with a stand-in, not with a real account** |
| 7.5 | Friends at Steam | Who is online and what they play, on the home page, and who plays a game now on its page. Off at first; with the person's own Steam key, and nothing of it is saved. **Tried with a stand-in, not with a real account** |
| 7.6 | Welcome at the first start | Seven steps over the whole window: language, look, games on this PC, accounts, API keys and preferences. Replaces the eleven steps inside Settings. Any step may be left out, and Settings opens it again |
| 9.1 | Panel over the running game | A native GPUI window of BOHCA's own above windowed and borderless games (`Shift+F9` by default, configurable in Settings → General): live session and total playtime, achievements with hidden reveal, notes saved straight to the game, system volume, non-injecting desktop screenshot saved to the gallery, and Back to BOHCA. Nothing is put into the game process; refuses to open in exclusive full screen (`SHQueryUserNotificationState`) or beside known anti-cheat software; hotkey thread only exists while a game runs. **Not yet tried with real borderless, exclusive full-screen or anti-cheat games** |
| 9.2 | Save backups by themselves and registry saves | Saves are backed up automatically after a play session ends (configurable in Settings → General, with a per-game retention limit of 3, 5, 10 or 20 automatic copies; skips identical snapshots and never prunes manual, pre-restore or cross-PC copies). Windows registry saves under validated `HKEY_CURRENT_USER\Software\<Vendor>...` paths outside sensitive Windows subtrees are exported, backed up and restored alongside files, including pre-restore safety copies. Ludusavi index format bumped to 2 |
| 9.3 | Trailers and music in couch mode | Muted storefront trailers play behind the chosen game after a short settle (never on battery, with less motion, offline, while unfocused or while a game runs). Custom per-game local audio files (`mp3`, `wav`, `flac`, `m4a`, `aac`, `wma`, `ogg`) loop via Windows Media Foundation and `waveOut` with zero new dependencies; toggled in Settings → General and couch system menu, chosen in Edit game → Artwork & meta. **Not yet tried with real audio and video playback** |
| 10.1 | More mod loaders and local `.zip` installs | Thunderstore support now covers all 6 loaders: BepInEx, MelonLoader, Shimloader, ReturnOfModding, GDWeave and Lovely (per-ecosystem loader filtering, non-Unity executable discovery, profile-scoped launch flags, foreign file protection). Added **Install from file…** to install local `.zip` mod archives (reads optional `manifest.json`, stores as `Local-<name>`, falls back to `1.0.0`). Tested with stand-in games and archives; **not yet tried with real modded games** |
| 10.2 | Custom fields | User-defined game fields (e.g., Engine, Price paid, Edition) configured under Settings → General, stored in existing `user_overrides` (`custom.<slug>`, no schema migration) with full undo/redo. Editable in Edit game → metadata overrides, shown on the game sidebar, filterable in Library, and usable as `Rule::CustomField` in smart collections |
| 10.3 | 20 interface languages | Expanded from 2 to 20 LTR languages (`en`, `tr`, `de`, `fr`, `es`, `pt-BR`, `it`, `ru`, `pl`, `ja`, `ko`, `zh-CN`, `zh-TW`, `nl`, `uk`, `cs`, `sv`, `hu`, `ro`, `vi`) — surpassing Irori's 19. Centralized locale metadata (`decimal_sign`, `steam_name`, `epic_locale`, `galaxy_code`, `gog_names`), parameterized `palette.show_bohca_in`, tightened language grids in Settings and Welcome, and automated key/placeholder/translation-coverage tests across all 20 locales |
| 11 | What the owner's own library showed | False alarms about accounts are gone: Xbox saves nothing that could be checked, and the others count as fine until a check says otherwise. One failing Steam game waits an hour alone; all of Steam only after four in a row. Epic and GOG open Google's sign-in in a real second window, and a refusal names the site. Things that are not games have a view of their own. Names are matched by year, edition and other names; Steam's own icons fill what was missing. The reading of Epic's and GOG's achievements was checked and no mistake found. **Google was reached without signing in; the owner has to try it** |
| 12.1 | What is missing, counted honestly | "Fill missing" counted every game in the view instead of those with a gap: 1,760 instead of about 300. One place (`Game::gaps`) now decides both what is counted and what is asked for |
| 12.2 | Notifications that stay | The bell keeps the newest 100 with read and unread, and opens what they are about: achievements, deals, new games, installs, sign-ins, problems. What BOHCA is doing is the other side of the same window |
| 12.3 | Friends at Xbox | Through the sign-in of the library, with a switch of its own, beside those of Steam. **Not yet tried with a real account** |
| 12.4 | Friends at Epic and GOG | Both do tell who is online, without a connection that stays open; how is under [Prices, wish list, friends, news](#prices-wish-list-friends-news). One store that fails leaves the others alone. **Not yet tried with a real account** |
| 12.5 | Owned games of EA, Ubisoft and Battle.net | From GOG Galaxy's database on this PC, because the first two forbid asking them and the third offers no list; why is under [Which games are here](#which-games-are-here-and-which-are-owned). Seen on a copy of the owner's library: 5 games of EA, 11 of Ubisoft, 8 of Battle.net. Galaxy had only one of Ubisoft's until the connection was refreshed there; the other ten then came by themselves |
| 12.6 | Texts that left their cards | System requirements now wrap inside their column. On the Connections page a long state goes below the store's name, and the buttons wrap. Looked at in German with made-up errors |
| 12.7 | Clips of the last half minute | Off until switched on; a shortcut writes the last 30 seconds with the sound of the game to the Gallery. How, and what it costs, is under [Recording a game](#recording-a-game). **Not yet tried with a real game** |
| 12.8 | Playnite's own library | A small reader for LiteDB 4 (`bohca-connectors/src/litedb.rs`), so nobody needs an export. It reads the pages of data and the chains of long entries, never an index, and never writes. A file in use, one whose last change was not finished, and entries that cannot be read are each said in words. **Not yet tried with a library of Playnite itself** |
| 12.9 | Looking through 18 languages | The 430 texts seen most were read in each language, all 2,580 checked by rules: names and numbers that got lost, one word for one thing, formal or informal address. About 180 texts changed, mostly friends, clips, and the heading "Right now", which many languages had as "just now" |
| 13.1 | Small things for every day | Close a running game from BOHCA and the panel, asking first; the last games in the menus of the taskbar and the tray; shortcuts through `bohca.exe --play <id>`; the volume of each program; the library itself backed up daily, seven kept |
| 13.2 | Backups and downloads that obey | Backups while playing, names and pins; speed limit, hours and "slow for an hour"; sleep or shutdown after the queue with a countdown; clips from 15 seconds to 5 minutes, long ones on the drive |
| 13.3 | Couch and recap | A controller that is switched on offers or opens couch mode, its big button too from beside the clock; "Where you were"; what was unlocked in the session; weeks and months |
| 13.4 | More to filter by | Languages of interface, subtitles and audio, ways of playing, games you both have; Riot, HoYoPlay and Minecraft; the list of everything BOHCA asked the internet for |
| 13.5 | Ask in words, look ahead | Sentences in the search by fixed rules; series; a missing BIOS named with its folder; a check before the start; a calendar of games to come |
| 13.6 | Does it run, and why not | One sentence on the requirements, from rough values for processors and cards; reasons out of Windows' event log and the game's files; leaving out add-ons at GOG; cutting clips without encoding; the year as a story |
| 13.7 | Saves and prices, further | Saves and memory cards of five emulators; newer saves of another PC offered before the start; past prices from IsThereAnyDeal; BOHCA rests while a game covers it |
| 13.8 | While the game runs | Frame rate, slowest hundredth and heat of the card in the panel, twelve sessions on the page of the game; a picture or a clip when an achievement is unlocked at Steam |
| 14.1 | Finding one's way in the library | Each tab and collection keeps its order; letters beside a long library; games of the own library that resemble the one that is open; a search for single settings, also in Ctrl+K; several games moved or uninstalled one after the other |
| 14.2 | Starting and ending a game | Programs that open with a game and are asked to close after it; environment variables in launch profiles, which can now be changed and removed; a summary when a game is over, and BOHCA in front again if wanted; pausing the count; a drive that is not connected is named and its games stay |
| 14.3 | The panel and the controller | The song that plays in any program, with pause, next and previous; what the panel shows is chosen; View and a chosen button open the panel, save a clip or take a screenshot; the panel can be used with the keyboard and a controller; battery, Wi-Fi and the controllers' batteries in couch mode |
| 14.4 | Achievements and time | Three pinned achievements a game, also in the panel; marking by hand what a store does not tell; a golden frame around rare ones; days of the week and hours of play; a goal of games to finish in a year, with the day each was finished |
| 14.5 | News and trust | A word before a discount ends; free games of GOG and Amazon Prime beside Epic's; notifications chosen by kind and held back while a game runs; what a backup would change before it is restored; a report without names and keys, to read before it is sent |
| 14.6 | The larger pieces | The library in groups by status, store, genre or year; missing Visual C++, DirectX and .NET over all installed games; resolution, refresh rate and HDR for one game, put back in every case; one file for a new PC; games that a Steam Family shares |

## Not planned

- **Linux and macOS.** Irori and Heronite serve Linux well. Look again after 1.0.
- **Torrent and debrid downloads.** Too close to piracy.
- **System "boost" tweaks and patching of programs.** Small, hard-to-prove gains with real risk.
- **Own server, cloud account, telemetry, ads.**

## The look through the old code

On 2026-12-31 everything from before GPUI was read again: connectors, metadata, health, keys, welcome.
Repaired, each with a test unless it says otherwise:

| Part | What was wrong |
| --- | --- |
| Languages | Polish, Czech, Ukrainian and Romanian had one plural too few: "2 gier" |
| All stores | One field that the library did not know, or a product that its store sorted anew, made a whole scan or restore fail |
| Steam | Games moved between libraries came twice; redistributables and dedicated servers were listed |
| Epic | Unreal Engine and its parts came as games |
| GOG | Add-ons came as games; games in DOSBox started without their settings |
| EA, Rockstar, Battle.net | The links did not start a game. Not tried with real games |
| Amazon, Steam, Epic | A launcher that is not installed was shown as an error for ever |
| Playnite | "Twitch" and "Switch" became itch.io, "Dreamcast" became EA; `{InstallDir}` and quotation marks in arguments were not understood; exports above 8 MiB were refused |
| IGDB | Wanted a token that Twitch only gives to programs. Now the client secret |
| Steam trailers | Steam stopped giving files and only streams. None played. `trailer.rs` puts the pieces together |
| Steam covers | Games of 2026 have them only at addresses that Steam has to be asked for |
| Matching names | "GOTY Deluxe" found nothing; the game and its other edition cancelled each other out |
| Downloads | Every finished picture read the whole library again |

Read without a finding: storage page, connection health, credentials, HowLongToBeat, RetroAchievements,
downloads of GOG and itch.io. Not read again: achievements of Epic, GOG, EA, Ubisoft, Xbox and Steam,
the lists for consoles, `fetch.rs`.

## Older documents

Release notes, measurements, protocol notes and earlier designs up to 0.6.3 were taken out on
2026-12-29. Git still has them, for example the long version of the store notes:
`git show 1015953:docs/CONNECTORS.md`. `git ls-tree --name-only 1015953 docs/` lists all. They describe
their own time; parts speak of an interface that no longer exists.
