# Source capabilities — 0.4.2-alpha

| Source | Local discovery | Account library | Launch |
|---|---|---|---|
| Manual | User-selected native EXE | Not applicable | EXE, argv, working directory |
| Steam | Registry, VDF, multiple libraries, appmanifest files | User-key Web API; existing 1,014-game validation path retained | Steam protocol |
| Epic | Installed-game manifests including namespace/catalog IDs | Native Rust OAuth, immutable account ID and paginated library; JSON fallback | Existing Epic protocol |
| GOG | HKLM/HKCU registry, 32/64-bit views | Isolated BOHCA web session; verified ID and paginated products | Registered EXE |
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
is not treated as an unrestricted account-library API. Account services below run only on explicit user requests. Broader edition evidence, GOG launch-argument parsing and shortcut import remain future work.

## Native Epic account connection — 0.4.2, live verified 2026-10-16

Sources calls the in-process Rust connector. No Legendary process, executable
selection/discovery/hash check, helper setting, Python or Node runtime remains.
The independent implementation references the MIT [egs-api-rs OAuth adapter](https://github.com/AchetaGames/egs-api-rs/blob/master/src/api/login.rs),
its [library pagination](https://github.com/AchetaGames/egs-api-rs/blob/master/src/api/egs.rs),
and [Playnite's Epic account client](https://github.com/JosefNemec/PlayniteExtensions/blob/master/source/Libraries/EpicLibrary/Services/EpicAccountClient.cs).
It does not adopt their error-swallowing/partial-result behavior or credential files.

The user explicitly authorized the published shared launcher-compatible OAuth
client, overriding the original no-borrowed-client constraint for this client only.
This is unofficial interoperability, not a BOHCA-issued/approved OAuth client.
Provider permission or client changes can break it. No private credentials are
extracted from installed applications; user passwords, MFA and challenges remain
on the actual provider page. No access-control/challenge bypass is implemented.

A dedicated BOHCA-owned STA WebView2 profile opens Epic's official login with the
expected authorization-return endpoint/client ID. Only that response projects an
authorization code into memory. A matching localhost launcher callback is cancelled
and consumed before navigation, with no local listener. No pasted code or terminal
input is needed. Host objects, web messages, password autosave, general autofill,
extensions, devtools, external drops, downloads and permission grants are disabled.
External unverified sign-in providers are rejected with an actionable message.

Rust reqwest/rustls exchanges the code at Account Service. Token verification checks
the expected client and immutable account ID. A rotated refresh token is saved in
Windows Credential Manager under a BOHCA-owned profile-path hash; access tokens
remain in memory. Neither is serialized to SQLite, exports, observations or logs.
Saved-session sync uses the refresh grant and does not open a browser. Expired
credentials require reconnect. No account/browser work runs merely to open a library.

Library Service `/library/api/public/items?includeMetadata=true` is read until its
continuation ends. Repeated cursors, conflicting AppNames, malformed pages, limits
and incomplete data abort. Identical AppName/namespace/catalog overlaps deduplicate.
Catalog Service enriches only authenticated owned records with titles/categories;
public catalog DLC trees cannot create ownership. Namespace/catalog IDs must match.
The immutable account ID is checked again before returning a staged inventory.
Limits: 500 pages, 2,000 rows/page, 100,000 raw rows, 32 MiB HTTP bodies, two catalog
requests at a time, 10-second connect/30-second request/300-second sync bounds and
a 10-minute user sign-in deadline. Cancellation aborts requests before reconciliation;
429/503 fails safely without switching identities or bypassing provider limits.

Real native acceptance: **329 unique owned observations over four pages**,
**301 game-classified + 26 DLC + two unclassified**. Multiple fresh-process saved
refreshes used the same authorized identity without login. A SQLite online-backup
copy retained **1,751 games**, canonical IDs, profiles, user edits, metadata, jobs
and the original helper observations. No artwork jobs were queued. Two legacy
fallback classifications were corrected as metadata; immutable IDs were preserved.
Completeness covers this library query, not every possible provider entitlement.
The Sources card uses the same connector and database transaction as this acceptance
harness; broad interactive MFA/region/challenge coverage remains pending.

Disconnect cancels the active task before clearing only BOHCA's refresh token and
browser data. Other launcher/browser sessions remain untouched. Account-wide remote
revocation is not claimed. Schema 6 retires the previous helper association without
mapping its changeable display name to a native ID or relabeling historical evidence.
Historical/manual observations remain readable, including existing Legendary JSON.

## GOG account connection and coverage

GOG retains a separate `<data-dir>/auth/gog` WebView2 session. The account endpoint
`menu.gog.com/v1/account/basic` projects only isLoggedIn/userId/username; its token
never enters Rust. Visible products use `getFilteredProducts?hiddenFlag=0&mediaType=1`;
a separate `hiddenFlag=1` pass is staged independently. These parameters are grounded
in [LGOGDownloader's actual visible/hidden loop](https://github.com/Sude-/lgogdownloader/blob/master/src/website.cpp).
Every stated page, total, product ID and game/movie flag is checked. Hidden/visible
products deduplicate by stable ID. If optional hidden retrieval fails, no partial
hidden records commit: verified visible records remain, coverage is marked partial,
and the final account identity check is still mandatory. Zero hidden products is a
valid empty optional result, not evidence that primary ownership is empty.

Sources persists/displays query coverage through synchronization history: visible,
hidden, added hidden IDs, declared DLC, unclassified and excluded products. A missing
category retains the schema-5 compatibility value but is counted as unclassified,
not asserted as a proven base game. Nested DLC, soundtracks, bundles and deluxe
entitlements are not comprehensively verified; a zero declared-DLC count is not a
claim that the user owns no DLC. `gameDetails/*.json` download groups were investigated
but are not imported as standalone entitlements without verified stable product IDs.

The top-level navigation policy permits exact trusted HTTPS GOG origins. Google is
only allowed after the official `external-accounts.gog.com/login/providers/google/init`
transition, with an expected Google OAuth endpoint, exact GOG return URI and matching
state. Uninitialized providers, duplicate/mismatched state, spoofed domains, userinfo,
non-443 ports and arbitrary HTTPS are blocked. Popups reroute into the same isolated
surface only after policy checks. A recognized return starts account verification;
Sources keeps an explicit verify fallback for unrecognized inline login completion.
No redirect/window closure alone is accepted as successful authentication.

The official GOG login page/Google init redirect and policy tests were verified.
**Live Google/MFA acceptance remains pending. Apple has no verified official route**
and is not enabled. These protocol checks do not claim successful federated login.
Regular GOG sign-in and saved-session identity were previously live verified.
Current acceptance returned **190 visible products over two pages plus zero hidden
products in one page**, retained all 1,751 games and did not add jobs. Optional stats
and broader extras do not gate primary ownership. Web endpoints remain unofficial.

Both account sign-in windows need Microsoft WebView2 Evergreen Runtime; the loader
is statically linked so ordinary offline use does not require it. It is not silently
installed. Reopen/import/restore cannot manufacture Connected; explicit verification
is required. Steam remains a user-key API, Amazon cached/local only, and Xbox/Game
Pass/subscription account services remain unimplemented.