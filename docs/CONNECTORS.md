# Source capabilities — 0.4.1-alpha

| Source | Local discovery | Account library | Launch |
|---|---|---|---|
| Manual | User-selected native EXE | Not applicable | EXE, argv, working directory |
| Steam | Registry, VDF, multiple libraries, appmanifest files | User-key Web API; existing 1,014-game validation path retained | Steam protocol |
| Epic | Installed-game manifests including namespace/catalog IDs | Verified optional Legendary 0.21.1 bridge; JSON fallback | Existing Epic protocol |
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
is not treated as an unrestricted account-library API. No speculative OAuth or
private catalog scraping is included. Broader edition evidence, GOG launch-argument parsing and shortcut import remain future work.

## Account connections — reviewed and live verified 2026-10-16

Epic uses strategy C: an explicitly selected optional upstream executable, not
BOHCA OAuth. The official [Legendary 0.21.1 release](https://github.com/legendary-gl/legendary/releases/tag/0.21.1)
Windows x64 binary is 17,654,404 bytes, SHA-256

    6BE77857DC0A6DD33EA7442CE8B5291944EC6DA53757F81CA95B57CE794BAF5B

A read handle denies replacement while the verified executable runs. Structured
arguments invoke --version, user-controlled auth, online status --json, list
--json --include-non-installable, then online status again. BOHCA never invokes
get-token, auth --import or auth --delete and never reads Legendary credential
files. Disconnect only removes BOHCA's association; upstream sessions remain intact.
For an intentional account switch, manage sign-out in Legendary itself first.
The [pinned CLI](https://github.com/legendary-gl/legendary/blob/0.21.1/legendary/cli.py)
and [core](https://github.com/legendary-gl/legendary/blob/0.21.1/legendary/core.py)
show that ordinary list refreshes owned assets while reusing catalog metadata;
forcing a complete metadata refresh is unnecessary and substantially slower.

All subprocess work runs off the render thread, with a 32 MiB stdout bound,
15/120/300/600-second operation limits, cancellation and a Windows job containing
helper descendants. Stderr is suppressed for noninteractive operations. Error
codes are reported without upstream token-bearing URLs. Passwords/codes stay in
the upstream interactive flow. Helper-managed private-protocol pagination is
not direct BOHCA page validation. The CLI reports display name rather than an
immutable Epic ID; both pre/post identities must match and record counts cannot
fall below its reported available-game count. Scope is epic-helper:<displayName>;
identity_kind=helper_display_name. Results remain positive, limited-completeness
helper observations; Unreal Marketplace content is excluded. No revocations.

GOG uses strategy B, based on the actual [Playnite GOG account client](https://github.com/JosefNemec/PlayniteExtensions/blob/master/source/Libraries/GogLibrary/Services/GogAccountClient.cs).
The official GOG account page runs only in a temporary dedicated STA WebView2
window. Its user-data directory belongs to BOHCA (<data-dir>/auth/gog).
The statically linked WebView2 loader avoids a mandatory loader DLL at application
startup. No global browser profile, launcher auth database or OAuth client secret
is copied. General autofill/password saving, host objects, web messages, devtools,
external drops, popups, downloads and permission grants are disabled.

Only HTTPS GOG/auth/login/menu domains may navigate the top-level surface.
menu.gog.com/v1/account/basic verifies isLoggedIn, userId and username. A constant
browser-side projection excludes the endpoint's accessToken before returning
anything to Rust. Account products are read through
www.gog.com/account/getFilteredProducts?hiddenFlag=0&mediaType=1&page=N&sortBy=title
in the same session. Required page/total counters, unique product IDs, title and
game/movie flags are validated; all pages stage in memory before one transaction.
The account ID is rechecked after the final page. Limits: 500 pages, 100,000
products, 1,000 products/page, 8 MiB projected response, 30-second startup,
45-second page and 5/10-minute refresh/interactive deadlines. HTTP 429/503 permits
two cancellable 60-second delayed retries; 401/403 requests reconnection.
Required ownership does not depend on optional stats. Product category is retained
where supplied; this query is not a promise to enumerate every hidden item or
standalone DLC. These web endpoints are unofficial and can change.

Connected means a fresh verified inventory was reconciled during this process.
On restart/import/restore, persisted native/helper Connected is downgraded to
NeedsUserAction pending explicit verification. Cached records remain browsable.
GOG disconnect clears only BOHCA's browser data; remote account-wide token
revocation is not claimed. A different account scope requires explicit disconnect.

Real acceptance: Epic sign-in succeeded, 303 top-level plus 26 DLC records were
loaded, and a saved-session repeat added no duplicates. GOG user-controlled login
loaded 190 products over two pages; a fresh saved-session process verified the
same ID and repeated without another login. These exercised the connector and
transaction paths also used by native Sources; fixture tests are separate.
The existing 1,232-game collection now has 1,751 canonical games. All 217 Amazon
cached records remain. No artwork jobs were automatically queued.

GOGDL's current [CLI](https://github.com/Heroic-Games-Launcher/heroic-gogdl) was
reviewed for authentication/download capabilities, but is not presented as a
verified Windows owned-inventory JSON command. LGOGDownloader's main supported
environment likewise was not adopted as a Windows dependency. Its JSON format
remains an advanced file-import fallback. File imports are self-declared manual
snapshots with no authenticated connection or completeness claim.

Steam remains user-key API access, not OAuth login. Amazon remains cached/local
only; Xbox account/Game Pass services are not implemented. No third-party service
integration grants subscription status merely because a game is owned.
