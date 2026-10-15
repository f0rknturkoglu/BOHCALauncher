# Source capabilities — 0.3.0-alpha

| Source | Local discovery | Account library | Launch |
|---|---|---|---|
| Manual | User-selected native EXE | Not applicable | EXE, argv, working directory |
| Steam | Registry, VDF, multiple libraries, appmanifest files | User-key Web API; existing 1,014-game validation path retained | Steam protocol |
| Epic | Installed-game manifests | No login/account API | Epic protocol |
| GOG | HKLM/HKCU registry, 32/64-bit views | No login/account API | Registered EXE |
| Xbox / Store | Explicit user selection of current-user packages | Ownership/Game Pass unknown | AppListEntry activation |
| Amazon | Read-only GameInstallInfo.sqlite | Separate local cached observations; no login/live sync | Manual EXE profile required |

Discovery never executes games and never establishes ownership. Missing Steam
drives, unreadable manifests and partial results do not authorize uninstall
reconciliation. Store clients/DRM remain responsible for licenses. Failed or
empty account responses never clear previous ownership observations.

## Amazon installed-game reader

The current-user LocalAppData candidate is Amazon Games/Data/Games/Sql/
GameInstallInfo.sqlite. DbSet is validated as an ordinary table with Id,
ProductTitle, InstallDirectory and Installed columns before reading. Extra
columns are tolerated; missing required columns fail safely. Only Installed=1
with valid stable ID/title and an observed absolute installation directory is
imported. Missing directories or invalid/duplicate rows make the scan partial;
duplicate IDs are excluded rather than selecting an arbitrary winner.

The layout was cross-checked against the [Playnite installed-game reader](https://github.com/JosefNemec/PlayniteExtensions/blob/886468f65724e6fd104f3a09847a17ba57cfb430/source/Libraries/AmazonGamesLibrary/AmazonGamesLibrary.cs)
and the user's actual client database. That reference repository is archived;
its protocol implementation is not treated as proof of maintained launch support.
BOHCA does not guess executables, parse arbitrary launch scripts, or invoke an
unverified Amazon URI. A discovered installed game can get a manual EXE profile.

Source files are opened only through read-only file handles. Bounded main/WAL
bytes are read twice for stability (up to 3 attempts, 64 MiB per file); any active
rollback journal or unstable copy fails safely. SQLite works on a private
temporary replica so it cannot create/change Amazon WAL/SHM files. The replica
is integrity/schema checked and queried read-only with a 250 ms busy timeout,
10,000-row limit and cancellation checks. No disk-wide or recursive scan occurs.

Real verification on 2026-10-16 found a valid installed database with zero rows.
Multiple installed/uninstalled/duplicate/missing-path cases are fixture-tested;
the reader also passes a live-WAL fixture byte-preservation check.

## Amazon cached account observations

After the user installed/signed into the Amazon client and requested real data,
Entitlements.sqlite/game_entitlements was inspected independently of installed
discovery. Its observed columns are context/key/value; value is a current-user
Windows DPAPI-protected game entitlement. The native decoder uses
[CryptUnprotectData](https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptunprotectdata)
with UI forbidden, clears/frees native buffers and decodes a narrow metadata DTO.
Only matching ProductId.Id/ProductIdStr, ProductTitle, State=LIVE and
ProductLine=Sonic:Game are accepted as positive cached observations. Signatures,
account context, authentication tokens and other opaque fields are not imported.
Unknown/inactive/duplicate/unreadable entries cannot revoke prior observations.

The real cache contained **217 validated game entitlements**, all positive with
matching product IDs/titles. An isolated real-data import repeated with zero
updates and inferred zero installations. Synthetic DPAPI roundtrip and cache
schema/filtering tests use no user credentials or real entitlement fixtures.

This explicit import is labeled CachedAccount, not a server refresh. It may be
stale or include previous Amazon-account observations. No account login, token
acquisition, secure.sqlite access, subscription inference or network API is
implemented. The same Windows user must be able to decode the cache.

## Other source boundaries

[Steam GetOwnedGames](https://partner.steamgames.com/doc/webapi/IPlayerService#GetOwnedGames)
needs the user's key, SteamID64 and visible game details. Request errors are
sanitized without key-bearing URLs. An incomplete/empty response is an error.
[Legendary's manifest model](https://github.com/legendary-gl/legendary/blob/master/legendary/models/egl.py)
informs Epic local fields; no external CLI/runtime is bundled. GOG Galaxy SDK
is not treated as an unrestricted account-library API. No speculative OAuth or
private catalog scraping is included. Richer Epic namespace/edition evidence,
GOG launch-argument parsing and shortcut import remain future work.
