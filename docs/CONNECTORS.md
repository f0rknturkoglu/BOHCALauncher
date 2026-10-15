# Source capabilities — 0.4.0-alpha

| Source | Local discovery | Account library | Launch |
|---|---|---|---|
| Manual | User-selected native EXE | Not applicable | EXE, argv, working directory |
| Steam | Registry, VDF, multiple libraries, appmanifest files | User-key Web API; existing 1,014-game validation path retained | Steam protocol |
| Epic | Installed-game manifests including namespace/catalog IDs | Selected Legendary JSON snapshot; live login blocked | Existing Epic protocol |
| GOG | HKLM/HKCU registry, 32/64-bit views | Selected LGOGDownloader JSON snapshot; live login blocked | Registered EXE |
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
private catalog scraping is included. Broader edition evidence, GOG launch-argument parsing and shortcut import remain future work.

## Account feasibility reviewed 2026-10-16

Epic's official [Ecom documentation](https://dev.epicgames.com/docs/epic-games-store/services/ecom/ecom-overview?lang=en-US)
describes ownership for a developer's product/content and sandbox, not a grant
to enumerate every third-party purchase. [Legendary's API adapter](https://github.com/legendary-gl/legendary/blob/master/legendary/api/egs.py)
uses launcher-specific authentication, code/refresh grants and private library
cursor endpoints. Those client credentials are not authorization for BOHCA.
[Legendary core](https://github.com/legendary-gl/legendary/blob/master/legendary/core.py)
also separates asset/non-asset content. No BOHCA-owned full-library client/grant,
provider-supported scopes, redirect/PKCE, revocation or rate-limit contract was
verified. Consequently Epic live authentication/inventory/pagination is **Blocked**,
not fixture-verified live support. MFA/CAPTCHA remain with the provider.

GOG's official [SDK credentials](https://docs.gog.com/bc-sdk-credentials/)
are for game/base-product integrations. The [Galaxy integrations API](https://github.com/gogcom/galaxy-integrations-python-api)
is a Galaxy-client plugin API, not standalone unrestricted GOG account OAuth.
[GOGDL](https://github.com/Heroic-Games-Launcher/heroic-gogdl) manages authentication
for its launcher; [gog-cli](https://github.com/aleksandarristic/gog-cli) and
[LGOGDownloader](https://github.com/Sude-/lgogdownloader) are community protocol
implementations, not proof that BOHCA may reuse their client identity/secrets.
No authorized BOHCA full-library registration/refresh/revocation contract was
verified. GOG live access is **Blocked**. No private account endpoint was exercised.
These are BOHCA feasibility findings, not a claim that the providers can never
authorize third-party access. Revocable private APIs carry maintenance risk.

Independently useful imports are implemented using the actual JSON shapes from
[Legendary list output](https://github.com/legendary-gl/legendary/blob/master/legendary/cli.py)
and [game metadata model](https://github.com/legendary-gl/legendary/blob/master/legendary/models/game.py),
plus [LGOGDownloader's documented JSON listing](https://github.com/Sude-/lgogdownloader/blob/master/man/lgogdownloader.1)
and [serialized game details](https://github.com/Sude-/lgogdownloader/blob/master/src/gamedetails.cpp).
Only product IDs/titles/content identifiers are retained. These Rust importers
are **implemented, fixture verified only**; no real Epic/GOG user export or live
login is claimed. Completeness, purchase/subscription status and account identity
cannot be verified from these exports. The result is a scoped historical positive
snapshot, never an authoritative current account response. See release notes for
native actions, limits, conflicts and account-switch handling.

Steam inventory remains user-key API access (historically live verified; no fresh
call in this milestone). It does not authenticate the user as that Steam account.
Amazon is **Partial: local/cached only**, with 217 historical cached records
preserved/observed in the isolated current-library backup; current license and
account identity are unknown. Xbox account/Game Pass services are **Not Started**.
