# BOHCA Launcher

**All your games. One bundle.**

A native Windows game library for installed games and connected Steam, Epic,
GOG, Amazon and Microsoft Store accounts. Xbox permanent licenses and supported
PC Game Pass / Ultimate access remain separate. Built with **Rust 2024,
GPUI and SQLite**, with an offline-first library and optional metadata.

The 0.6.3 development build adds automatic metadata and HowLongToBeat downloads,
adaptive connection health checks and a more consistent native interface.
Missing fields are filled in small batches while user edits and real artwork
are preserved. See the [0.6.3 release notes](docs/RELEASE-0.6.3.md) for details;
no binary release or version tag is implied. See the
[2026-10-17 development update](docs/UPDATE-2026-10-17.md) for the preceding account baseline.

> **0.6.3 · Engineering alpha**
> The launcher runs and the workflows below are implemented. This is an early,
> unsigned build; v1.0 acceptance is still in progress. See the
> [implementation status](docs/IMPLEMENTATION-STATUS.md) for delivery details.

[Getting started](#getting-started) · [Store support](#store-support) ·
[Development](#development) · [Roadmap](#roadmap) · [Documentation](#documentation)

## What you can do

- **Build one collection:** add EXEs, discover Steam/Epic/GOG installations,
  select installed Windows applications, and sync Steam-owned games.
- **Connect your accounts:** use **Settings → Setup** for native Steam identity,
  Epic/GOG/Amazon libraries and Microsoft Store licenses. PC Game Pass / Ultimate
  access is time-bounded and never counted as permanent ownership. Existing
  Epic/GOG JSON exports remain an advanced fallback.
- **Set up step by step:** configure only the accounts and API keys you use;
  setup progress survives restart, with Back, Skip and a step picker.
- **Find and launch games:** press Ctrl+K and type to start any game or reach any
  page or action, search titles and tags, switch between virtualized
  grid/list views, filter by service/install state/tag/personal score, manage tags,
  use favorites and saved views, and choose a launch profile.
- **Decide what to play next:** mark games as Playing, Backlog, Completed or Dropped, add
  notes, change many games at once with undo, or let BOHCA suggest one that fits your time.
- **See what you achieved:** achievements from Steam, GOG, Epic Games, Xbox, EA, Ubisoft
  Connect and, for console games, RetroAchievements in one place, with the rarest and the nearly complete games. A calendar
  shows every day you played, and your year becomes a picture you can share.
- **Stay up to date:** news and patch notes of the games you play, to be read in BOHCA.
- **Keep your PCs the same:** library, playtime and saves go through a folder you choose, such as
  one in your cloud drive, encrypted with your password. No account, no server.
- **Look back:** screenshots and clips from Steam and the Game Bar, sorted by game and month.
- **Install from GOG and itch.io without their apps:** pick the version and folder, and BOHCA
  downloads, checks and installs your game. Downloads can be paused and survive a restart.
  Later you can update, repair, move and uninstall those games, and your saves stay.
- **Your own console games:** add your folders and play them in RetroArch, Dolphin, PCSX2,
  DuckStation or PPSSPP. BOHCA can install these from their makers, update them and go back to
  the version before. Covers fit the console and need no key. BOHCA brings no games, BIOS files
  or keys.
- **Storage map:** see which games fill your drives, and which of them you have not played for long.
- **Play from the couch:** F11 or a controller opens a fullscreen view with big covers, an
  on-screen keyboard and a menu for volume, sleep and shutdown. Xbox, PlayStation and
  other controllers work, each with its own button icons.
- **Use it your way:** everything works from the keyboard, with a larger interface, high
  contrast, less motion and names for screen readers.
- **Use it in English or Turkish:** BOHCA follows the language of Windows, or the one you
  choose in **Settings → General**, and changes at once.
- **Keep control of identity:** review source copies, explicitly merge or split
  records, repair launch targets, and hide games without deleting their files.
  Review indexed cross-store suggestions with evidence, conflicts and persistent rejections.
- **Complete missing artwork:** automatically fill covers, icons, backgrounds
  and logos from available providers. The notification bell shows progress and
  offers manual requests for the current filtered view. Automatic matching uses
  a sufficiently similar title; Edit game can correct a match or lock a chosen image.
- **Enrich the details:** missing descriptions and facts are filled from
  IGDB, Steam and GOG where available. Confirm an IGDB match or edit individual
  fields when needed; locked values survive later refreshes.
- **Explore a rich native game page:** hero/cover artwork, an overview, accurate
  per-copy ownership and installation status, launch profiles, tabs/tags and a
  favourite control — no web page or browser process.
- **Track completion times:** automatically download HowLongToBeat community
  estimates separately from tracked playtime. Review Main Story / Main + Extras /
  Completionist / All Styles, change a suggested match or enter a manual estimate.
- **Migrate from Playnite:** preview a Playnite JSON export or library folder,
  create a recovery backup and apply records transactionally. User edits and
  locks are preserved and re-imports are idempotent.
- **Inspect actual synchronization changes:** separate added, updated, unchanged
  and unavailable records, inspect paged field changes, and review large-removal proposals.
- **Use offline mode:** pause provider requests while browsing saved games; missing
  managed thumbnails can regenerate from completed local artwork.
- **Manage background work:** pause, resume, cancel and retry persistent metadata
  jobs. Completed artwork survives an application restart.
- **Wish list and sales:** Steam, GOG and Epic prices side by side, a word when a game gets
  cheaper, what each shop sells for less now, and what Epic gives away.
- **See your friends:** who of your Steam friends is online and what they play, with your own
  Steam key.
- **Play with mods:** search Thunderstore on the page of a game, keep mods in profiles apart
  from the game, and share a profile with a code.
- **Take your library with you:** export/import JSON or create and restore
  consistent SQLite backups. Artwork files need a separate copy when moving PCs.
- **Set the UI frame limit:** choose **60, 120, 144 or 240 FPS**. VSync remains
  enabled and idle windows remain event-driven.

BOHCA has no telemetry, embedded web server, browser frontend or always-running
daemon. Opening an existing library does not require an account or a connection.
When online, automatic library care fills missing metadata and checks saved
connections in the background. General settings control this behavior; offline
mode prevents provider requests, and artwork and information can be paused separately.

## Store support

Local discovery and account access are separate capabilities. Finding a game on
disk does not establish account ownership.

| Source | Local discovery | Account library | Launching |
| --- | --- | --- | --- |
| Manual | User-selected EXE | Not applicable | EXE, arguments and working directory |
| Steam | Registry, manifests and multiple library folders | Owned games via your Web API key and SteamID64 | Steam protocol |
| Epic Games | Both Epic launchers, the new one of October 2026 too, with catalog/namespace IDs | Native Rust OAuth, immutable account ID and paginated library; JSON fallback | Epic launcher protocol |
| GOG | Windows registry, including 32/64-bit views | BOHCA-owned web session, verified user ID, paginated products; JSON fallback | Registered EXE |
| Xbox / Microsoft Store | Installed applications selected by the user | Native Store license collection; separate PC Game Pass / Ultimate access, partial catalog coverage disclosed | Windows application activation |
| Amazon Games | Read-only installed-game database | Native sign-in and paginated live library; legacy cache import remains separate | Amazon Games launcher link |
| Ubisoft Connect | Registry/configuration with verified local executable | Uninstalled account inventory not implemented | Ubisoft protocol or EXE |
| Battle.net | Local product database/uninstall records with installation evidence | Uninstalled account inventory not implemented | Battle.net protocol or EXE |
| itch.io | Read-only butler database and validated Windows EXE manifests | Personal API key or configured OAuth Client ID with PKCE | Verified EXE |

Store clients, DRM and license checks still apply. BOHCA counts playtime
while a program from the game's folder runs, wherever the game was started, as long as
BOHCA is open or in the tray and knows that folder. Imported Steam playtime is shown separately from BOHCA-tracked time.

## Epic and GOG connections

In **Connections → Epic → Connect Epic Account**, sign in on Epic's official page in
BOHCA's own window. The authorization response is received automatically: no
console, copied code, helper executable, Python or second launcher is needed for
account sync. **Verify & sync saved session** refreshes through Windows Credential
Manager without opening a browser while authorization remains valid.

In **Connections → GOG → Connect GOG Account**, sign in on the official GOG page.
A hidden BOHCA view checks the session every five seconds without interrupting login/MFA;
**Signed in — verify & sync** remains a fallback. BOHCA checks every visible page,
then the separate hidden-products query, and verifies the account ID again.
Disconnect cancels active account work and clears only BOHCA's own session.

Native sign-in windows need Microsoft Edge **WebView2 Evergreen Runtime**. The
native offline library opens without it. BOHCA never imports other browsers' or
launchers' credentials. Epic refresh tokens stay in Windows Credential Manager;
access tokens stay in memory. Neither enters SQLite, exports or logs.

Real acceptance on 2026-10-16: **329 Epic observations over four directly validated
pages** (301 game-classified, 26 DLC, two unclassified), including saved-session
refresh and before/after immutable ID verification. An online-backup copy retained
all **1,751 games**, canonical IDs, profiles, edits, metadata, jobs and historical
helper evidence. GOG returned **190 visible products and zero hidden products over
three pages**. This scope does not establish every possible DLC/extra entitlement.
Google redirects have protocol tests; live Google/MFA acceptance remains pending,
and Apple has no verified route. Epic uses an unofficial shared launcher-compatible
OAuth client, explicitly authorized for this implementation; provider changes can
break it. See [connector details](docs/CONNECTORS.md) and [0.4.2 notes](docs/RELEASE-0.4.2.md).

## Getting started

### Build and run on Windows

Use Windows x64, Git, the pinned **Rust 1.99.0 MSVC** toolchain, and Visual Studio
Build Tools with the C++ build tools and Windows SDK. Windows 10 x64 build 19045
is the current validation environment.

```powershell
git clone https://github.com/f0rknturkoglu/BOHCALauncher.git
Set-Location BOHCALauncher
cargo run --locked -p bohca-app
```

For guided environment setup, inspect the bootstrap script first. Check-only
mode reports missing tools without installing them:

```powershell
.\scripts\bootstrap-windows.ps1 -CheckOnly
```

Follow [development setup](docs/DEVELOPMENT.md) for installation instructions.
For reinstalling Windows, use the Turkish [backup and full environment / agent
recovery guide](FORMAT-SONRASI-KURULUM.md) in the repository root.
Node and Bun are optional agent-harness tools; they are not application or build
dependencies.

### Build your library

1. Open **Settings → Setup** and choose your Microsoft Store region.
2. Connect the services you use, then add optional artwork/information API keys.
3. Scan local installations or use **Add game** for an EXE. Connections also offers
   advanced local scans, account sync and historical cache imports.
4. Missing metadata and completion estimates download automatically. Open the
   notification bell to review progress, pause downloads or retry missing fields.
5. Select a game to review ambiguous matches, lock edits or repair launch profiles.

Importing a game never executes it. Failed or partial scans preserve the
previous collection. See the [user guide](docs/USER-GUIDE.md) for the full flow.

### Optional provider credentials

| Provider | Required credentials | Enables |
| --- | --- | --- |
| Steam Web API | Your API key and 17-digit SteamID64 | Owned-library sync and source-reported playtime |
| SteamGridDB | Your API key | Artwork search, previews and downloads |
| IGDB | Twitch Client ID and a valid app access token | Game matching and structured metadata |

Amazon cached-library import reads only game entitlements already stored by the
installed client. It requires the same Windows user, may be stale or contain prior
account observations, and does not establish current server access. No Amazon
authentication database or login credentials are imported.

Secrets are stored in the current user's **Windows Credential Manager**. Supply
your own credentials through Settings; personal API keys and account tokens do not ship with BOHCA. IGDB
tokens currently require manual replacement when they expire. Steam privacy
settings can limit account-library access.

The database, artwork cache and logs live under the current user's Windows local
app-data directory. Settings shows their exact locations. Back up your library
before experimenting with an alpha build.

## Development

The workspace separates domain rules, persistence, Windows integration, discovery,
metadata and UI work:

| Crate | Responsibility |
| --- | --- |
| `bohca-core` | Domain models, IDs, settings and job contracts |
| `bohca-database` | SQLite storage, migrations, backups and persistent queues |
| `bohca-platform-windows` | Registry, credentials, native launch and Windows APIs |
| `bohca-connectors` | Local store discovery and source snapshots |
| `bohca-metadata` | Provider clients, artwork validation and cache maintenance |
| `bohca-app` | Native UI, frame pacing and background workers |

Filesystem, database and network work run outside the UI thread. See
[architecture](docs/ARCHITECTURE.md) and [AGENTS.md](AGENTS.md) before contributing.

The notification bell now manages missing-field provider fallbacks, native HLTB
lookup and live connection/key status. Sources offer uniform cards and repair
shortcuts; list view docks the games beside the open one. The interface is described
in [Sahne](docs/DESIGN-SAHNE.md). See
[metadata and connection health](docs/METADATA-AND-CONNECTION-HEALTH.md).

### Checks

```powershell
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo nextest run --locked --workspace
cargo deny check licenses sources
cargo audit
```

GitHub runs the format, clippy and test checks on every push
([workflow](.github/workflows/checks.yml)).

The optional live metadata-worker test is ignored by default and requires your
own provider credentials. See the [0.6.3 release notes](docs/RELEASE-0.6.3.md)
for validation and acceptance limits. If nextest is unavailable, use
`cargo test --locked --workspace`.

### Windows packaging

```powershell
# PowerShell 7 and Inno Setup 6 are required. -PortableOnly makes just the ZIP.
.\scripts\package-windows.ps1
.\scripts\test-installer.ps1
```

`dist/` then holds a per-user installer, a portable ZIP and `SHA256SUMS.txt`. The second script
installs, updates and removes BOHCA under a test name in a temporary folder and tries the
ZIP. The C++ runtime is part of `bohca.exe`. GitHub does the same in the
[Package](.github/workflows/package.yml) workflow and keeps the files with the run. Neither
publishes a release.

## Roadmap

| Area | Current state | Remaining work |
| --- | --- | --- |
| Native shell and local library | Implemented | Continued usability and regression testing |
| Unified sources | Implemented for supported formats | Broader client-format coverage and contextual matching evidence |
| Metadata and artwork | Partial | Broader artwork-heavy measurements and provider priorities |
| Game page and completion times | Implemented | Redesigned native page; native HowLongToBeat lookup, cached community estimates and manual entry |
| Playnite migration | Implemented | JSON file/folder import with preview, backup and idempotent apply |
| Accounts and migration | Partial | Broader live acceptance, additional subscription tiers |
| Windows release | Partial | Performance gates, clean-machine installation checks, final security review and signing |

The frame-limit settings are implemented; actual 120/144/240 FPS presentation
has not been validated as sustained presentation. The historical 0.4.2 test-window display
mode was 120 Hz; measured UI frame-start cadence was about 112/s.
The old strict 150 MB working-set target is no longer a product requirement; a
working set of roughly 250 MiB is acceptable for ordinary browsing, and the
priority is responsiveness, smooth scrolling and no unbounded growth. The
sub-second startup target remains open. Current measurements and their limits are
recorded in the [0.4.2-alpha performance report](docs/PERFORMANCE-0.4.2-alpha.md).

See the [full roadmap](docs/ROADMAP.md) and
[product contract](docs/PRODUCT-CONTRACT.md) for the v1.0 acceptance criteria.

## Documentation

| Guide | Contents |
| --- | --- |
| [0.5.0 release notes](docs/RELEASE-0.5.0.md) | Game page, completion times, metadata UX and Playnite migration |
| [0.4.3 patch notes](docs/RELEASE-0.4.3.md) | Amazon entitlement-state correctness closure |
| [Completion times](docs/COMPLETION-TIMES.md) | Native HowLongToBeat lookup, manual entry and matching rules |
| [Source roadmap](docs/SOURCES-ROADMAP.md) | Ubisoft/EA/Battle.net/itch.io/Rockstar comparison and ranking |
| [Development update](docs/UPDATE-2026-10-17.md) | Native accounts, schema 7, UI/setup and verified limits |
| [Setup & metadata](docs/SETUP-AND-METADATA.md) | Guided integration setup and whole-library downloads |
| [User guide](docs/USER-GUIDE.md) | Library, launch profiles, metadata, backups and diagnostics |
| [Implementation status](docs/IMPLEMENTATION-STATUS.md) | Implemented, partial and outstanding work |
| [Source capabilities](docs/CONNECTORS.md) | Discovery rules and account limitations |
| [Metadata](docs/METADATA.md) | Providers, field locks, artwork and job recovery |
| [0.3.1 stability](docs/RELEASE-0.3.1.md) | Separate stability fixes and real-library preservation |
| [0.4.2 release notes](docs/RELEASE-0.4.2.md) | Native Epic, GOG coverage, real acceptance and schema 6 |
| [0.4.1 release notes](docs/RELEASE-0.4.1.md) | Historical helper baseline and schema 5 |
| [0.4 migration notes](docs/RELEASE-0.4.0.md) | Account snapshots, blockers and schema 4 upgrade |
| [Database](docs/DATABASE.md) | Schema, migrations and recovery |
| [Development setup](docs/DEVELOPMENT.md) | Windows tools, bootstrap and build workflow |
| [Agent harness](docs/AGENT-HARNESS.md) | Optional coding-agent setup |
| [Performance](docs/PERFORMANCE-0.4.2-alpha.md) | Current measurements and unverified targets |

## License

BOHCA source is dual-licensed under [MIT](LICENSE-MIT) or
[Apache-2.0](LICENSE-APACHE), at your option. Dependencies and fonts retain their
own terms; see [license and distribution notes](docs/LICENSES.md).
