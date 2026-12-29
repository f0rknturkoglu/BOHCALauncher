# Source capabilities — 0.6.1

| Source | Local discovery | Account library | Launch |
|---|---|---|---|
| Manual | User-selected native EXE | Not applicable | EXE, argv, working directory |
| Steam | Registry, VDF, multiple libraries, appmanifest files | User-key Web API; existing 1,014-game validation path retained | Steam protocol |
| Epic | The new launcher's `installations.jsonl` and the older launcher's manifests, including namespace/catalog IDs | Native Rust OAuth, immutable account ID and paginated library; JSON fallback | Existing Epic protocol |
| GOG | HKLM/HKCU registry, 32/64-bit views | Isolated BOHCA web session; verified ID and paginated products | Registered EXE |
| Xbox / Store | Explicit user selection of current-user packages | Native Store license collection; separate PC Game Pass / Ultimate access; partial coverage disclosed | AppListEntry activation |
| Amazon | Read-only GameInstallInfo.sqlite | Native Amazon sign-in and paginated live library; historical cache import remains separate | `amazon-games` links |
| Ubisoft Connect | HKLM/HKCU `Ubisoft\Launcher\Installs\<id>` + `Uplay Install <id>` with verified `.exe` + read-only `configurations` enrichment | Unsupported (no public third-party API without private secrets) | `uplay://launch/<id>/0` or verified EXE |
| Battle.net | Native Protobuf `product.db` / `.product.db` parser + Windows Uninstall registry with verified `.exe` | Unsupported (no public account inventory endpoint) | `battlenet://<code>` or verified EXE |
| itch.io | Read-only `butler.db` (`caves`) + validated `.itch.toml` `.exe` actions | Official itch.io API (`/profile` + empty-page-terminated `/profile/owned-keys`) via OAuth 2.0 PKCE S256 or personal API key | Verified `.exe` action or itch.io store page |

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
BOHCA does not guess executables or parse arbitrary launch scripts. Installed games are
started through Amazon's launcher (see below); a manual EXE profile stays possible.

Source files are opened only through read-only file handles. Bounded main/WAL
bytes are read twice for stability (up to 3 attempts, 64 MiB per file); any active
rollback journal or unstable copy fails safely. SQLite works on a private
temporary replica so it cannot create/change Amazon WAL/SHM files. The replica
is integrity/schema checked and queried read-only with a 250 ms busy timeout,
10,000-row limit and cancellation checks. No disk-wide or recursive scan occurs.

Real verification on 2026-10-16 found a valid installed database with zero rows.
Multiple installed/uninstalled/duplicate/missing-path cases are fixture-tested;
the reader also passes a live-WAL fixture byte-preservation check.

In the Turkish interface this reader failed for a while with "unsupported schema": the
name of the column `Installed` had been translated along with the texts. Fixed on 2026-12-29.

## No Amazon downloader — looked at on 2026-12-29

BOHCA does not download Amazon games itself, for now:

- Amazon's terms for its games give a limited, revocable licence for personal use and
  forbid reverse engineering. The download service is not documented; what is known about it
  comes from watching the launcher. **The pages could not be opened during the review, only
  summaries by a search engine.** Whether they say more on other programs or on closing
  accounts is not settled. It would be an Amazon account, which is used for more than games.
- No case of an account closed for using nile or Heroic was found. One person reported a
  temporary lock after signing in with them. The search was short.
- Their users report again and again that signing in, the library or downloads stopped
  working after changes at Amazon.
- Most of Amazon's monthly games are codes for other stores.

Instead BOHCA hands over to Amazon's own launcher, as with Epic:

- **Play** opens `amazon-games://play/<product id>`. Playnite, BoilR and Steam ROM Manager
  use the same link.
- **Install** opens `amazon-games://install/<product id>`, known from Playnite. The launcher
  drops that link while it is starting. If it was not running, BOHCA waits up to 90 seconds
  until all of its processes are there and sends the link once more.
- Without the launcher, Install opens Amazon's website and Play says that the client is missing.

Amazon does not document these links. **Not yet tried with a real Amazon game**, only the
buttons with made-up ones.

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
stale or include previous Amazon-account observations. This cached import does
not perform login, token acquisition, secure.sqlite access or subscription
inference. Native live synchronization is a separate explicit operation below.
The same Windows user must be able to decode the cache.

## Other source boundaries

[Steam GetOwnedGames](https://partner.steamgames.com/doc/webapi/IPlayerService#GetOwnedGames)
needs the user's key, SteamID64 and visible game details. Request errors are
sanitized without key-bearing URLs. An incomplete/empty response is an error.
[Legendary's manifest model](https://github.com/legendary-gl/legendary/blob/master/legendary/models/egl.py)
informs Epic local fields; no external CLI/runtime is bundled. GOG Galaxy SDK
is not treated as an unrestricted account-library API. Inventory synchronization below runs on explicit user requests. Quiet identity/key checks are enabled at startup and every 15 minutes by the user-authorized connection-health feature; see METADATA-AND-CONNECTION-HEALTH.md. Broader edition evidence, GOG launch-argument parsing and shortcut import remain future work.

## Epic's two launchers — looked at on 2026-12-29

In October 2026 Epic published a new launcher as a preview. It keeps what is installed in
`%LOCALAPPDATA%\com.epicgames.eglv2\installations.jsonl` and no longer writes the files in
`%PROGRAMDATA%\Epic\EpicGamesLauncher\Data\Manifests`. BOHCA reads both places:

- In the list, the newest line of each installation counts. Removed games, add-ons, Fab
  content, engines and first downloads that are not finished are left out. A game that is
  being updated stays.
- The list has no names. They come from the launcher's `cache\<environment>\catalog-cache.json`,
  then from the older files that it keeps in `import-scan\v1-items`. Without either, a new
  game is called like its folder; a title that is in the library already stays.
- If a game is in both places, the new launcher's record counts. What it took over and
  removed since does not come back from an older file.
- A line that cannot be read, or a newer version of the list, is reported and makes the scan
  partial, so that no game is taken for removed.
- Nothing is written there, and the launcher's sign-in files are not opened.

**Play** and **Install** use the `com.epicgames.launcher://apps/…` links, which both launchers
register. BOHCA sends the full name (`namespace:catalog item:app`) when it knows it, as Epic's
own shortcuts do, and otherwise the short one.

The format was learned from [a report to Playnite](https://github.com/JosefNemec/Playnite/issues/4448)
and [an unofficial description](https://github.com/Zyhloh/Unofficial-EGL-Documentation); Epic
documents neither. It was tried with a made-up list and with launcher 0.139.0 without any
installed game. **Not yet tried with a real game that the new launcher installed.**

**BOHCA does not download Epic games itself.** Epic's terms allow only the uses they name,
forbid reverse engineering and automated access, and let Epic end an account together with its
games. No case of that for a third-party launcher was found, but the loss would be the user's.
The new launcher is also still changing. To be looked at again when its preview ends.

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
surface only after policy checks. BOHCA checks the isolated GOG session every
five seconds in an invisible view without interrupting inline login/MFA.
Connections keeps an explicit verification fallback.
No redirect/window closure alone is accepted as successful authentication.

The official GOG login page/Google init redirect and policy tests were verified.
**Live Google/MFA acceptance remains pending. Apple has no verified official route**
and is not enabled. These protocol checks do not claim successful federated login.
Regular GOG sign-in and saved-session identity were previously live verified.
Current acceptance returned **190 visible products over two pages plus zero hidden
products in one page**, retained all 1,751 games and did not add jobs. Optional stats
and broader extras do not gate primary ownership. Web endpoints remain unofficial.

### GOG downloads

Installing uses the same isolated session, in an invisible page of `auth/gog`:

- `www.gog.com/account/gameDetails/<id>.json` lists the installers. Only titles, languages,
  pages, names, versions and sizes for Windows leave the page; serial numbers do not.
- The page of a file (`/downlink/…` or `/downloads/…`, nothing else) sends the browser on to
  GOG's file servers. BOHCA stops it there and takes only that address. It is good for some
  hours, is asked for again when it has expired, and is neither stored nor logged.
- The files are fetched with plain HTTPS requests without cookies. GOG puts a list of MD5
  checksums beside most files, one for about every 10 MB. Each piece is checked while it
  arrives and again after an interruption. Without that list only the size can be checked.
- Only `.exe` and `.bin` files with plain names are accepted. The `.exe` files are started
  with the options of Inno Setup, which GOG uses; add-ons after the game.

These pages are not documented by GOG and may change. **Not tried with a real account so
far**, only with a stand-in server that answers in the same way.

### itch.io downloads

- The files of a game come from `api.itch.io/games/<id>/uploads`, asked with the saved key and,
  for paid games, the number of the purchase from `/profile/owned-keys`. Only games for Windows
  that itch.io stores itself are offered: archives and programs, no soundtracks, no links to
  other sites. The browser sign-in asks for the list of games only, so an API key may be needed.
- `/uploads/<id>/download` and `/builds/<id>/download/archive/default` answer with a temporary
  address. The key goes to `api.itch.io` only, never on to the file server. The address is asked
  for again when it has expired, and is neither stored nor logged.
- [butler](https://github.com/itchio/butler) (MIT licence) unpacks. BOHCA fetches version
  15.32.0 from `broth.itch.zone` when the first itch.io game is installed, into `tools` in its
  data folder, and compares the SHA-256 of the archive and of all three files with known ones,
  again before each use. It is not part of BOHCA's installer. A newer butler comes with a newer
  BOHCA.
- butler's background service is not used: it writes the account's key to its database and into
  the download folder in plain text. BOHCA only calls `extract`, `verify` and `configure`, on
  files that are here already, without the key.
- Builds pushed with butler come with a signature. Every file of the game is compared with it
  and repaired from the archive if it differs. Other uploads are compared with their MD5
  checksum if itch.io names one, and with the checksums in the archive. butler does not look at
  those of `.zip` files, so BOHCA compares them itself. A damaged game is deleted and fetched
  again on the next try.
- A game is unpacked beside the download and moved to its place when it is whole. An existing
  folder with something else in it is never touched. Installers made with Inno Setup or NSIS are
  recognised and run; other single programs are copied. MSI packages are not offered.
- itch.io has no list of installed games in Windows, so BOHCA remembers them itself (key
  `placed` in the table `settings`). The itch app does not know about them.

**Not tried with a real account so far**, nor with a real NSIS installer.

### Games that BOHCA installed

BOHCA remembers which version of a game it installed and which files came with it (`installed` in
its data folder: names, sizes, times and CRC-32 checksums). With that it can:

- **Look for a newer version** once a day per game, with the same requests as before an
  installation. At itch.io the number of the build or the checksum of the upload tells versions
  apart, at GOG the version it names, the pages and the sizes.
- **Update and repair.** itch.io: the new version is unpacked and checked beside the old one,
  then saves and changed settings are copied over, and the two folders are exchanged. GOG: its
  newest installer runs over the game. Patches of GOG are not used.
- **Move.** An unpacked game simply lies elsewhere afterwards. Installers and their uninstallers
  know a fixed place, so for those BOHCA leaves a directory junction there. No permission of an
  administrator is needed for it. New versions of Inno Setup refuse to write or delete through
  such a junction, so updates go to the real folder.
- **Uninstall.** The uninstaller of Inno Setup or NSIS runs without windows. For a moved game it
  finds a folder with empty files of the same names in the old place; what it deletes there,
  BOHCA then deletes from the game. For an unpacked game, BOHCA deletes what came with it and
  nothing else.

Before folders are exchanged or moved, BOHCA writes down what it is about to do. After a crash
the next start finishes it or takes it back. **Not tried with a real GOG or itch.io game so
far**, nor with a real NSIS uninstaller; GOG's installers may do more than the made-up ones.

All account sign-in windows need Microsoft WebView2 Evergreen Runtime; the loader
is statically linked so ordinary offline use does not require it. It is not silently
installed. Reopen/import/restore cannot manufacture Connected; explicit verification
is required. Steam inventory uses a user-key API. Amazon live inventory and
Microsoft Store/Game Pass scope are described below; cached Amazon observations
remain a separate historical source.

## Identity utilities — Steam and original Xbox/Amazon flows (2026-10-17)

This section describes identity-only utility functions. Current Xbox/Amazon
account cards use the live inventory workflow in the following section.

Settings > Accounts and Sources provide explicit sign-in, verify saved session,
cancel and disconnect controls for all five currently modeled online providers:
Steam, Epic, GOG, Xbox and Amazon. Manual EXE entries have no provider account.
Each WebView2 session uses its own BOHCA data-root/auth/provider profile and the
same embedded BOHCA ICO (both title-bar and taskbar icon slots). Provider PNG
marks are bundled locally with upstream attribution; no logo HTTP requests occur.

On 2026-10-17 the user explicitly authorized upstream compatibility flows for
Xbox and Amazon. The implementation references PlayniteExtensions' public
Microsoft client ID and Amazon launcher-compatible device registration flow.
This is unofficial interoperability, not a claim of BOHCA provider approval.
No installed launcher's credentials, browser profiles, machine GUID, client
secrets or private credential databases are copied. Only the requested official
provider pages receive passwords/MFA/challenges directly from the user.

- Steam uses OpenID 2.0. An exact loopback return is intercepted before navigation;
  no listener is opened. Per-operation random state, exact return URI, endpoint,
  claimed/identity equality and signed-field coverage are checked. Steam's
  check_authentication endpoint verifies the assertion before accepting SteamID64.
  OpenID establishes identity only; it does not supply an inventory API key.
- Xbox uses Microsoft authorization code + S256 PKCE + state, then Xbox user-token
  and XSTS authorization. The Xbox profile endpoint must return the matching XUID
  and a display name. Played titles are never imported as ownership. Game Pass,
  subscriptions and Microsoft Store ownership are not implemented by this flow.
- Amazon uses a per-operation cryptographic PKCE verifier and state-bound return
  URI, then the official device registration/token and user/profile endpoints.
  A random BOHCA registration serial is generated; no machine identifier is read.
  User/profile must verify a stable account ID. Native login does not relabel
  stale cached entitlements or implement live Amazon owned-library sync.

Xbox/Amazon refresh credentials and the verified stable identity are retained
only in Windows Credential Manager under a hash of provider and BOHCA profile
path. Access tokens stay in memory. Saved verification checks the same identity;
identity changes require explicit reconnect. Steam uses its isolated browser
session and rechecks OpenID when asked to verify. Account identity progress is
process-local: every application session requires online verification; quiet connection checks now perform that verification where supported.
No ownership snapshot, sync run, account inventory scope or database schema is
changed by these identity-only flows. Existing Epic/GOG inventory behavior stays
separate. Disconnect clears only the requested BOHCA secret/profile session;
remote revocation and signing out other apps are not claimed.

Navigation requires exact provider HTTPS hosts (no userinfo/non-default ports).
Callbacks are separately checked; duplicated query fields are rejected. Unverified
federated providers/popups fail explicitly. Downloads, host objects, web messages,
permissions, password autosave and general autofill are disabled as in GOG/Epic.
Cancellation is checked while awaiting bounded HTTP operations; provider JSON and
error bodies/credential-bearing URLs are never dumped into diagnostics.

Validation: compilation, focused callback/PKCE/Steam assertion/cancellation tests,
and bundled-image decode tests pass. Live Xbox/Amazon/Steam login, consent,
MFA/region-specific redirects and saved refresh require user acceptance; no
successful account login or library synchronization is claimed from unit tests.

Protocol references:
- https://steamcommunity.com/dev (OpenID provider)
- https://github.com/JosefNemec/PlayniteExtensions/blob/master/source/Libraries/XboxLibrary/Services/XboxAccountClient.cs
- https://github.com/JosefNemec/PlayniteExtensions/blob/master/source/Libraries/AmazonGamesLibrary/Services/AmazonAccountClient.cs

## Live Amazon and Microsoft Store inventories (2026-10-17)

GOG sign-in now checks its BOHCA-owned session every five seconds in a separate
invisible WebView sharing the same isolated environment. This also detects inline
sign-in without a top-level navigation return. Logged-out/unauthorized initial
probes leave the visible login and MFA page intact. The visible window is hidden
only after the inventory collector validates the account ID and username; product
pagination and the final account check continue in the background, after which
both controllers and the window are released. Saved-session verification retains
its existing noninteractive failure behavior. No cookies or tokens are extracted.

This extends the identity-only flows described above. The account cards now route
Amazon and Xbox to native inventory synchronization. Steam still uses OpenID for
identity and the user's Web API key for owned-library requests.

Amazon refreshes BOHCA's registered bearer session, preserves its random device
serial in Credential Manager, requests the full paginated GetEntitlements query,
then rechecks the stable account ID. A session created by the earlier identity-only
build needs one explicit reconnect to register and save its serial. Conflicting,
malformed, cancelled or incomplete pagination does not commit inventory changes.
This does not run Nile or read its credentials.

Xbox uses the consumer Microsoft Store collections v7 compatibility flow, with
the public Store client, random state and an exact intercepted HTTPS fragment
callback. Its temporary MSA ticket stays in memory and is sent only in the official
collections request body. The callback must identify the stable Microsoft account;
no account identity is guessed from play history or a previously signed-in profile.
Synchronizing can reopen Microsoft's official login page in BOHCA's isolated window.
The earlier Xbox PKCE/XSTS profile-verification utility remains separate.

Store collection parsing accepts the explicit camelCase and PascalCase field
variants used by the Store service, including productType/productKind. Optional
SKU/acquisition/grant fields can be omitted or null; an absent Full SKU never
establishes permanent ownership. Required identity/status/date fields, duplicate
field variants, invalid types and malformed/partial page envelopes still fail
closed. Diagnostics identify callback, collection page/row or catalog stage and
report only fixed schema field names and JSON types, never raw response values,
account identifiers, callback URLs, tickets or tokens.

Display-catalog batches may omit delisted or region-unavailable products. Missing
IDs and products without localized titles are retried individually once in the
same market. If some remain unresolved, verified/resolved games are imported with
partial coverage and AuthenticatedLimited status. This never fabricates titles,
switches market silently, deletes historical ownership or invalidates previous
subscription observations. A subsequent fully resolved query can refresh/expire
subscription access normally. A query resolving no games while products remain
unresolved is rejected, as are malformed envelopes, unexpected IDs and duplicates.

The Microsoft desktop implicit callback can include numeric `lc` (locale) and
`vv` (version) query metadata before the OAuth fragment. Those two bounded,
non-duplicated fields are accepted; other query parameters still fail closed.
The exact HTTPS callback host/path, fragment state and duplicate OAuth-field
checks remain required. Reference example:
https://learn.microsoft.com/en-us/archive/msdn-magazine/2016/january/windows-10-using-the-onedrive-rest-api-in-a-windows-10-app

Only active, direct Full licenses with perpetual end dates are classified as owned.
Trials, recurring licenses, expired/revoked licenses, shared grants and purchasability
are not ownership evidence. An active PC Game Pass or Ultimate license enables a
separate observation of the public PC Game Pass catalog in the selected Store market.
This is subscription access, never permanent ownership, and ages out locally at the
earlier of the pass expiry and 24 hours. A complete successful sync invalidates old
access before applying new access atomically; failed syncs preserve previous data.
Other subscription tiers, family sharing, console-only catalogs and separate EA or
Ubisoft licenses are outside this query's verified coverage. The catalog can contain
games requiring another launcher; availability is not an installation/launch claim.

Schema 7 stores the new account modes and bounded subscription observations. A
schema upgrade creates a SQLite online backup. Export/import and backup/restore
retain records and user edits; restored sessions require verification. No ownership
observations are deleted merely because a title is absent from a later response.

Protocol sources inspected:
- https://github.com/imLinguin/nile/blob/main/nile/api/library.py
- https://github.com/ToMuchNeverEnuf/XboxOwnershipFilter
- https://learn.microsoft.com/en-us/gaming/gdk/docs/store/commerce/service-to-service/xstore-detecting-game-pass

Automated tests cover pagination conflicts, repeated cursors, callback state,
license classification, scoped transactional storage, failed-sync preservation,
subscription expiry and successful empty collections, identity conflicts, edits,
export/import and restore. Authenticated Amazon/Store responses and regional/MFA
behavior still require the user's live account acceptance.

## Amazon entitlement-state correctness (0.4.3)

Amazon entitlement rows are only treated as positive ownership when the provider
explicitly reports `state = "LIVE"`. Missing, `null` or non-string state is
rejected as invalid provider data, and any unknown string state fails
conservatively. Known non-live tombstones (`CANCELLED`, `EXPIRED`, `PENDING`, …)
are skipped and never become ownership. Because validation aborts the whole
staged snapshot, a malformed response never commits and never revokes historical
ownership; the cached Amazon observation path stays separate.

## Playnite library import (0.5.0)

Playnite stores each game as a plain JSON document (one object, an array, or a
`{ "Games": [...] }` wrapper) alongside lookup tables (`genres.json`,
`companies.json`, `tags.json`, `sources.json`, …). BOHCA reads a single export
file or a library folder **read-only**, resolving lookup-table GUIDs to names
when present. Playnite's own files are never modified, and credentials, cookies
and authentication state are never imported.

Mapping rules: a Playnite Steam record whose `GameId` matches an existing BOHCA
Steam source copy links to that canonical game; otherwise a BOHCA-owned copy is
created with `source='manual'`, `source_id='playnite:<id>'` and the stable
`playnite_id` catalog identity. This makes re-import idempotent. Title similarity
never triggers a merge. Imported playtime is stored as store-reported playtime
and imported last-played dates as `untracked` sessions, so neither is counted as
BOHCA-tracked play. Favourites, tags, descriptions, release dates,
developer/publisher, custom executables and cover/background/icon artwork can be
imported; existing user edits, locks and artwork are never overwritten. A
recovery backup precedes the single-transaction apply.

Known limit: some very new Playnite builds keep the library in an internal
database instead of JSON. In that case, export to JSON and select the folder;
BOHCA reports the limitation instead of importing placeholder data.

Reference: https://github.com/JosefNemec/Playnite (game model and library layout).

## Ubisoft Connect, Battle.net and itch.io integrations (0.6.0 / 0.6.1)

### Ubisoft Connect (`Source::Ubisoft`)

- **Local install discovery**: Scans Windows Registry keys under `HKLM` and `HKCU` (`SOFTWARE\Ubisoft\Launcher\Installs\<id>` and `Uninstall\Uplay Install <id>` across 32-bit and 64-bit views), reading `InstallDir` and requiring both an existing directory on disk and a verified game `.exe` inside that installation directory. Stale registry keys pointing to removed or empty directories are never emitted as installed or launchable games and mark the scan partial (`snapshot.complete = false`).
- **Read-only configuration cache enrichment**: Parses `%LOCALAPPDATA%\Ubisoft Game Launcher\cache\configuration\configurations` in bounded read-only mode to enrich already-installed game IDs with human-readable titles and relative executable paths. Global configuration cache entries are never treated as proof of account ownership or installation.
- **Launch modes**:
  - Primary launcher protocol: `uplay://launch/<id>/0` (`LaunchTarget::Ubisoft { game_id }`).
  - Direct executable fallback: Verified installed `.exe` (`LaunchTarget::Executable`).
- **Diagnostics & limitations**: Full remote uninstalled Ubisoft account ownership is not claimed without an official public third-party API.

### Battle.net (`Source::BattleNet`)

- **Local `product.db` Protobuf parser**: Parses `%ProgramData%\Battle.net\Agent\product.db` in read-only mode using a bounds-checked native Rust Protobuf wire-format parser (`crates/bohca-connectors/src/battlenet.rs`). Note: `product.db` is a binary Protobuf message stream (`ProductInstall` records containing `uid`, `product_code`, `CachedProductState.BaseProductState` with explicit `installed`/`playable` flags, `install_path`, `version_branch`, and `play_region`), **not** a SQLite database. `ProductInstallRecord::installed` defaults to `false` when `CachedProductState` is absent, and discovery requires explicit `installed || playable` state, an existing installation directory, and a verified `.exe` (or matching valid uninstall entry). Missing or unverified directories are never emitted as installed or launchable games and mark `snapshot.complete = false`.
- **Registry fallback**: Scans 32-bit and 64-bit Windows Uninstall registry trees for Battle.net/Blizzard entries (`InstallLocation`, `DisplayName`, `DisplayIcon`, `UninstallString`), requiring both an existing directory and a verified executable on disk.
- **Product family mapping**: Maps internal UIDs and product codes (`fenris` -> `Fen` Diablo IV, `osi` -> `OSI` Diablo II: Resurrected, `d3` -> `D3` Diablo III, `pro` -> `Pro` Overwatch 2, `wow`/`wow_classic` -> `WoW`, `wtcg` -> `WTCG` Hearthstone, `s2` -> `S2` StarCraft II, `s1` -> `S1` StarCraft: Remastered, `w3` -> `W3` Warcraft III: Reforged, `hero` -> `Hero` Heroes of the Storm, `viper`/`odin`/`zeus`/`lazr`/`fore`/`auks` -> Call of Duty titles, `rtro` -> Blizzard Arcade Collection, `wlby` -> Crash Bandicoot 4, `garfield` -> Sea of Thieves).
- **Launch modes**:
  - Primary launcher protocol: `battlenet://<product_code>` (`LaunchTarget::BattleNet { product }`).
  - Direct executable fallback: Verified installed `.exe` (`LaunchTarget::Executable`).

### itch.io (`Source::Itch`)

- **Official owned-library sync (`ConnectionMode::ItchApi`)**:
  - Supports official **OAuth 2.0 Authorization Code + PKCE S256** (`response_type=code`, per-attempt random `code_verifier`, `code_challenge = BASE64URL(SHA256(code_verifier))`, `code_challenge_method=S256`, per-attempt `state`, loopback `http://127.0.0.1:<port>/callback`, and `POST https://api.itch.io/oauth/token`) when a user-registered `itch_client_id` is configured, as well as personal API keys generated at `https://itch.io/user/settings/api-keys`.
  - Never uses `response_type=token` and never places or accepts access tokens in browser URLs, query parameters, fragments, logs, SQLite, or error messages.
  - Verifies `GET /profile` before and after library collection, and only saves an OAuth-issued token to Windows Credential Manager (`itch_key` slot) after both profile verification and owned-library collection succeed. Disconnecting clears BOHCA's local `itch_key` credential without revoking personal API keys remotely.
  - Paginates `GET /profile/owned-keys?page=N&per_page=50` until a structurally valid empty `"owned_keys": []` array is returned, continuing across short nonempty pages (`0 < count < per_page`) and duplicate-only pages as required by the official itch.io API specification. Reaching `MAX_API_PAGES` (200) without a terminal empty page aborts the sync as incomplete so partial data never overwrites previous observations.
  - Strictly validates response structure (`owned_keys` must be a JSON array; missing, `null`, or non-array values fail closed) and item fields (`id > 0`, `game.id > 0`, non-empty `game.title`, non-contradictory title/classification across duplicate keys).
  - Deduplicates multiple download keys for the same `game.id` into a single canonical game ownership record while recording `itch_claim_type` (`purchase` when `purchase_id > 0`, `claimed_or_bundle` otherwise) and never persisting raw download key secrets.
- **Local install discovery (`butler.db` + `.itch.toml`)**:
  - Copies `%APPDATA%\itch\db\butler.db` (plus `-wal`/`-shm` when present) to a private temporary replica and queries `caves` in read-only mode without requiring or spawning a `butlerd` daemon. If `butler.db` is missing or unreadable, `snapshot.complete` is set to `false` so historical local observations are preserved.
  - Evaluates `.itch.toml` manifests (`[[actions]]` entries with `name = "play"`), requiring an existing `.exe` inside the installation root and rejecting `flavor = "script"` or non-executable targets.
  - Only imports fallback directories under `%APPDATA%\itch\apps\<folder>` when they contain a valid `.itch.toml` manifest with a verified `.exe` play action, using `local:<folder>` with `install_folder` identity rather than fabricating a numeric `product_id`.



## Quiet connection checks — 2026-10-18 follow-up

The user authorized startup/periodic validation and saved-session refresh using
only BOHCA-owned profiles. No inventory is reconciled by these probes. Successful
HTTP identity/API checks produce a session-local Active status; saved credentials
alone do not. Failed checks retain library observations and distinguish rejected
authorization from transient availability. Sources, Notifications and Settings
share retry/reconnect/key-replacement actions. General settings can disable
startup/15-minute checks; offline mode performs no probes. See
[metadata and connection health](METADATA-AND-CONNECTION-HEALTH.md).

## Achievements — 2026-12-28

| Source | Read from | Notes |
| --- | --- | --- |
| Steam | `appcache/stats/UserGameStatsSchema_<app>.bin` and `UserGameStats_<account>_<app>.bin` | Read-only, no key. Only games that were started on this PC. The account is the SteamID set in BOHCA, otherwise the one that signed in last |
| Steam, online | `ISteamUserStats` on `api.steampowered.com` | Shares of players without a key, with only the number of the game. The person's own list for other games needs the Web API key and the SteamID, which are sent to Steam alone |
| GOG, Epic, EA | `galaxy-2.0.db` of GOG Galaxy | Opened read-only. Only for accounts the person connected in Galaxy |
| Epic, online | `store.epicgames.com/graphql` | The question behind the achievements on Epic's store page, without a sign-in. Gets the number of the game and the public account number of the connected Epic account. The profile must not be private |
| GOG, online | `www.gog.com/u/<name>/game/<id>` | The person's public profile page, without a sign-in. Needs the connected GOG account for the name. Texts are in English only |
| Xbox | `titlehub.xboxlive.com`, `achievements.xboxlive.com` | A Microsoft sign-in of its own that is used only for this, with the same public client and the same steps as the library's. Only titles that changed are read. Games are matched through Microsoft's public catalog, which gets their numbers and no sign-in |
| EA | `accounts.ea.com`, `service-aggregation-layer.juno.ea.com` | Sign-in on EA's own page. The token comes from EA's page for its own website |
| RetroAchievements | `retroachievements.org/API` | Console games. The official web API with the person's own key and name; see below. Texts are in English only |
| Ubisoft Connect | `connect.ubisoft.com`, `public-ubiservices.ubi.com`, `api-ubiservices.ubi.com` | Sign-in on Ubisoft's own page, with the public application number of Ubisoft Connect |

Files are looked at on start, every five minutes, and after a game closes, and are only read
when they changed. Online questions go out one at a time, and not while offline, paused or
with automatic metadata turned off.

Lists from online sources are read again after a game of that store closes, after seven days
(thirty when a game has none), and in another language. The signed-in stores are visited after
start, after a game of theirs closes, and every twelve hours, only when the library has games
of theirs. When two sources know the same copy, the one with more unlocked stays.

The three sign-ins are separate from the library's and are in **Connections → Achievements**.
The person signs in on the store's page in a WebView2 window of BOHCA with a profile below
`auth/<store>`; Xbox shares that profile with the library's Microsoft sign-in. Only the store
and the usual identity providers may open there. For EA and Ubisoft a second page in a window
that is never shown tells when the sign-in worked. Windows Credential Manager keeps the name
and number of the account, and for Xbox the refresh token. EA's token and Ubisoft's ticket
stay in memory and are never written or logged; their own session cookies are in the browser
profile. Signing out removes the credential and, for EA and Ubisoft, the browser profile's
data. No client secret is used.

All of these except Steam's Web API and RetroAchievements are unofficial and may change without notice. The user
asked on 2026-12-28 for achievements from every store that has them. The parts without a
sign-in were tried against the real services, and the three sign-in pages open. **Reading the
achievements of a real Epic, GOG, Xbox, EA or Ubisoft account was not tried**, because the
accounts belong to the user; only the answer formats are covered by tests.

Not covered: Battle.net and Riot (no common list, only profiles of single games), Rockstar
(no usable way was found), Amazon Games and itch.io (they have no achievements).

Pictures of achievements are only loaded from known servers. Until 2026-12-29 those of Epic,
Xbox and Ubisoft were missing in that list, so a trophy was shown instead. Epic's and
RetroAchievements' were checked; Ubisoft's (`ubiservices.cdn.ubi.com`) is an assumption.

### RetroAchievements — 2026-12-29

BOHCA only reads what was unlocked; unlocking is done by the emulator. The person enters their
name and web API key in **Settings → Metadata & keys**. The key is kept in Windows Credential
Manager and is only sent to `retroachievements.org`, with the name, the number of the console
and the number of the game. No file name and no checksum is sent.

Which game a file is gets decided on this PC. `API_GetGameList` gives all games of a console
with the checksums of their files; the lists are kept below `retro-achievements` in the data
folder for thirty days, as RetroAchievements asks. The checksum follows the published rules of
the library that emulators use (`rcheevos`, whose code was read but not copied):

- **Cartridges**, also in `.zip` files: the contents without the head that copiers add; for the
  DS the head, the code and the title.
- **Arcade:** the name of the file.
- **PlayStation, PlayStation 2, PSP, GameCube, Saturn, Sega CD** as `iso`, `bin`, `img`, `mdf`
  or `gcm`: the program that the disc starts, or the head of the disc.
- **Everything else** (`chd`, `rvz`, `cso`, `7z`, Dreamcast, Wii, PC Engine CD) is not read.
  There the game is the one with the same name in the list, whole words only.

A file that was read but is not in the list gets no achievements, because the emulator would
not give any for it either. A file is only read again when its size or date changed. The
result was compared with 17 expected values from the tests of `rcheevos`, for cartridges and
for all disc kinds above except Sega CD, and was equal. **No real account and no real game were
used:** the answers of the service are covered by tests with made-up answers only.

## Emulators and console games — 2026-12-29

The games and emulators are read from this PC. Only pictures and details are asked from the
internet, as described below.

| Emulator | Recognised by | Started with |
| --- | --- | --- |
| RetroArch | `retroarch.exe`, with cores in `cores` or in the `libretro_directory` of its `retroarch.cfg` | `-L <core> <file>` |
| Dolphin | `Dolphin.exe` with a `Sys` folder beside it | `-b -e <file>` |
| PCSX2 | `pcsx2-qt*.exe` | `-batch -- <file>` |
| DuckStation | `duckstation-qt*.exe` | `-batch -- <file>` |
| PPSSPP | `PPSSPPWindows*.exe` | `<file>` |

The options come from the emulators' own documentation and source code. Programs are looked for
in Windows' list of apps, the usual program folders, Steam, Scoop, WinGet, EmuDeck and folders
like `D:\Emulators`, but only in folders named after an emulator. They are never run to find out
more about them.

The console of a file is decided in this order: the console chosen for the folder, an ending
that only one console has, the marks at the beginning of the disc (GameCube and Wii, also in
`.rvz`, `.wia`, `.gcz`, `.wbfs` and `.ciso`; PlayStation, PlayStation 2 and PSP by the file
system; Saturn, Dreamcast, Mega-CD and Mega Drive), then the name of the folder.

A game is known by its console and the name of its file, so it stays the same when its folder
moves. **No emulator was installed on the PC used for development:** recognising, the command
lines and counting time were tested with stand-in programs, not with a running game.

### Installing emulators — 2026-12-29

Only after the person selects it. No account, no cookie and nothing about the person or the PC
is sent; the name of the program in the request is `BOHCA`.

| Emulator | Newest version from | File from | Checked with |
| --- | --- | --- | --- |
| PCSX2, PPSSPP, DuckStation | `api.github.com`, the newest release that is no preview | `github.com`, the release of that project | Size and SHA-256 that GitHub tells for the file |
| Dolphin | `dolphin-emu.org/update/latest/beta/`, which holds its numbered releases | `dl.dolphin-emu.org` | Checksums inside the archive; its makers publish none for the archive |
| RetroArch | `api.github.com` | `buildbot.libretro.com/stable/<version>` | Checksums inside the archive; its makers publish none for the archive |
| Cores of RetroArch | `buildbot.libretro.com/nightly/windows/x86_64/latest/.index-extended` | the same folder | CRC-32 in that list, which finds damage but is no protection against a changed server |

None of the five programs was signed on 2026-12-29, so there is no signature to check. For
Dolphin, RetroArch and the cores the trust rests on the encrypted connection to their servers.

Archives are read by BOHCA itself (`sevenz-rust2` for 7z), not by another program. A name in an
archive that leads out of its folder makes BOHCA refuse the whole archive. Everything lies in
`emulators/<name>` in BOHCA's data folder: `app` is the emulator, `before` holds the files of the
version before that differ, `installed.json` tells which files came with it. An update first
writes down what it will do (`change.json`) and then moves file by file; after a power cut the
next start finishes it or takes it back. A test stops after every single step.

Tried on 2026-12-29 with the real archives of PPSSPP 2.0.2, DuckStation of 2026-12-26, PCSX2
2.8.2, Dolphin 2612 and RetroArch 1.22.2: unpacking, updating, going back and removing. The cores
were tested with made-up files and the real list.

From RetroArch's own files, read only:

- **Times:** `.lrtl` files in `playlists/logs/<core>`, or in the folders that `retroarch.cfg`
  names. They are used like the times that a store reports.
- **Names of arcade games:** `database/rdb/FBNeo - Arcade Games.rdb`, `MAME 2003-Plus.rdb` and
  `MAME.rdb`. BIOS sets in the arcade folder are left out.

**Pictures** come from `thumbnails.libretro.com`. BOHCA asks for the list of names of a console
and then for one picture; the names of your files are compared on this PC and only the address of
the picture that fits is asked for. A picture must have the same name as the file or the same
title; a similar one is not taken. The servers in between can report a listed picture as missing
for weeks after it was added; it is then asked for once more as `?listed`. If there is none,
IGDB is asked for games of that console and SteamGridDB for games that are not newer than the
console, each only with your own key. Steam is never searched for console games, since it only
has the version for the computer.

## News — 2026-12-29

`store.steampowered.com/feeds/news/app/<number>/?l=<language>`, the public feed of a game, which
holds its last ten stories. Pictures come from `clan.*.steamstatic.com`. No account, key or cookie
is sent; Steam's servers see the number of the game, as they do for its trailers and screenshots.

- For the home page BOHCA asks for up to twelve Steam games, one after the other and at most every
  six hours, while the setting is on. For the page of a game it asks when the tab is opened, at
  most once an hour. Nothing is asked in offline mode.
- The page of a story is broken into headings, text, points and pictures. Scripts, frames and
  videos are left out, and pictures from other servers are not loaded.
- A link is only kept when it leads to `store.steampowered.com`. It opens in the browser.
- The news of the last 80 games are kept in `news.json` in BOHCA's data folder.

## Sync folder — 2026-12-29

`bohca-connectors/src/pc_folder.rs`; what is shared and which value counts is in
`bohca-core/src/pc_sync.rs`, bringing it together in `bohca-database/src/pc_sync.rs`.

```
BOHCA Sync/
  folder.json         format, id, Argon2id settings and salt, the locked key of the folder
  pcs/<id>.bohca      all that one PC knows; only that PC writes it
  saves/<id>.bohca    saves of one game
```

- **Keys:** the password becomes a key with Argon2id (64 MiB, 3 passes) that only unlocks the
  random key of the folder. Each file has its own key from that one, a random salt and what the
  file is for (HKDF-SHA-256). Contents go in parts of 1 MiB with AES-256-GCM; the number of a
  part and whether it is the last are in its nonce, so changed, missing or swapped parts are
  noticed. The key of the folder is kept in the Windows Credential Manager, the password nowhere.
- **What others can see without the password:** how many PCs there are, how many saves, how
  large the files are and when they were written. Not names, games or the PCs' names.
- **No overwriting:** every PC writes all it knows into its own file, beside the old one and
  then in its place. Copies that a cloud drive makes of a file in conflict only repeat things.
  A file that is not whole yet is skipped and read again later.
- **Which value counts:** each field has a time, always later than that of the value it
  replaces, so a wrong clock does not lose a change. Values from before a PC took part have
  the lowest. Playtime is a list of sessions with ids, so nothing is counted twice.
- **Files with a higher format number** are left alone, and the page asks for an update.
- **Saves:** the place is written as "Documents", "AppData", "the game's folder" and so on, and
  looked up on the other PC. Paths that lead out of it are refused.

## Mods from Thunderstore — 2026-12-29

Rule: `PRODUCT-CONTRACT.md`. Only `thunderstore.io` and hosts below it are asked, over HTTPS,
also after redirects. No account, no key; the user agent is `BOHCA`.

| What | Where | When |
| --- | --- | --- |
| Games, their folders and loaders | `/api/experimental/schema/dev/latest/` | A game page is opened, once a week |
| All mods of a game | `/c/<game>/api/v1/package-listing-index/` and the parts it names | The Mods tab is opened, every six hours |
| A mod | `/package/download/<maker>/<name>/<version>/` | The person agreed |
| Profile codes | `/api/experimental/legacyprofile/create/` and `…/get/<code>/` | The person asked |

- The parts of a list are named after their SHA-256, which is checked. Only parts that are new
  are fetched. For mods Thunderstore publishes no checksum, only a size: that and the checksum
  of each file inside the archive are checked.
- Kept are games whose loader is BepInEx: 293 on Steam when this was written. A Steam game is
  found by its number, others by their title. Dedicated servers are left out.
- Mods live in `mods/<game>/<profile>/` of the data folder. Where a file goes follows the rules
  in Thunderstore's own list: a folder with a known name decides, then the ending; anything else
  goes to `BepInEx/plugins/<mod>/`. Paths that lead out of the profile are refused. Settings in
  `BepInEx/config` are never overwritten and never deleted.
- Mods that are switched off wait in `off/` of the profile. The state is written before files
  move, so an interruption is finished or offered for repair.
- Beside the game's program go the loader's own `*.dll` (usually `winhttp.dll`) and
  `doorstop_config.ini` with `enabled=false`. Only the command that BOHCA starts the game with
  turns it on: `--doorstop-enabled true --doorstop-target-assembly <path>`, for loaders before
  version 4 `--doorstop-enable true --doorstop-target <path>`. Steam games start with
  `steam.exe -applaunch <id>` then. A file there that BOHCA did not put is never replaced, and
  only files that are still as BOHCA put them are deleted.
- BOHCA takes these files out before it updates, repairs, moves or uninstalls a game.
- A profile code leads to the text `#r2modman` and a packed `export.r2x` (YAML: name, mods,
  versions, on or off) with the files of `config/`. From others, only files that are read as
  settings are taken; every program comes from Thunderstore itself.

Not covered: games with other loaders (MelonLoader, Lovely, …), Epic and Xbox copies, and
installing from a file.

## Prices and wish list — 2026-12-29

Public pages of the shops, over HTTPS, without an account or a key. The user agent is `BOHCA`.
Sent are the numbers or names of the games, the country and the language, and for the wish list at
Steam the person's Steam number, only if they switched that on.

| What | Where |
| --- | --- |
| Prices, names and pictures at Steam | `api.steampowered.com/IStoreBrowseService/GetItems/v1/` |
| The money of the country | `store.steampowered.com/api/appdetails?filters=price_overview` |
| Search at Steam | `store.steampowered.com/api/storesearch/` |
| Wish list at Steam | `api.steampowered.com/IWishlistService/GetWishlist/v1/` |
| Prices at GOG | `api.gog.com/products/prices` |
| Search and sales at GOG | `catalog.gog.com/v1/catalog` |
| Sales at Steam | `api.steampowered.com/IStoreQueryService/Query/v1/` |
| Search, prices and sales at Epic | `store.epicgames.com/graphql` |
| What Epic gives away | `store-site-backend-static.ak.epicgames.com/freeGamesPromotions` |

- Read by itself every twelve hours, but only if something is on the list. The free games are only
  read when the page is opened. Offline mode asks nothing. After trouble BOHCA waits an hour.
- Amounts are whole hundredths, also for money without them, such as yen. GOG's price is taken in
  the same money as Steam's where GOG has it; prices in different money are never compared.
- Epic's address is that of its own shop page and answers plain questions. If it refuses, BOHCA
  leaves Epic's prices out; it does not pretend to be a browser and solves no puzzles. Epic uses
  the money of the country more often, so its prices stand apart.
- Sales are only read when the person opens them, 24 games at a time, in the order of Steam's most
  bought and GOG's trending games. Epic tells no such order; there the more expensive come first.
  Steam's games with sexual content only for adults are left out.
- A game is the same in two shops only if the title, without signs and spaces, and one of the
  makers agree. Ten games at a time are looked for, and again after two weeks.
- A private wish list looks like an empty one. An empty answer therefore removes nothing.
- The list is kept in the table `wishes` and goes along in backups and exports. The sync between PCs
  shares the games, limits and what was taken off, never prices, and not what is only there
  because of the list at Steam.

Not covered: services that collect prices, which need a key. These addresses are public but mostly not documented, so they may change.

## Friends at Steam — 2026-12-29

Only if the person switches it on, and only with their own Steam Web API key from the Windows
Credential Manager. The key goes to `api.steampowered.com` over HTTPS and never into logs.

| What | Where |
| --- | --- |
| The friends of the account, once an hour | `ISteamUser/GetFriendList/v1/` |
| Their names, pictures and games, every two minutes | `ISteamUser/GetPlayerSummaries/v2/` |

- Nothing is saved: names and what someone plays are gone when BOHCA closes. The small pictures
  stay in the picture cache like all others.
- Steam answers 401 if the friends list is not public, and 403 to a wrong key. BOHCA tells which
  and waits ten minutes. What was known before is taken away, since it may be wrong by then.
- A friend's game is matched with the library by its number at Steam only, never by its name.
- Steam tells nothing about friends with a private profile; they look offline.

Not covered: chatting, inviting, and friends at other stores. Epic, GOG and Xbox have no open
interface for them.

## Discord status — 2026-12-29

Discord's documented local interface: the pipe `\\.\pipe\discord-ipc-0` to `-9` of the Discord
program on this PC. BOHCA opens no connection of its own and signs in nowhere.

- Off unless the person switches it on. Told are the title of the game and when it started,
  nothing else. Hidden games are left out. With several games the last one started counts.
- The status goes away about 20 seconds after the game ends, which is when BOHCA knows that no
  launcher handed over to another, and at once when BOHCA closes.
- A thread of its own does the talking, and only while a game runs. Discord may be closed or
  restarted; BOHCA looks again every 30 seconds.
- Discord wants a public application number for BOHCA (`APPLICATION` in `worker/discord.rs`).
  Without one the switch is not shown. It has to be made by the owner of BOHCA at
  <https://discord.com/developers/applications>; the number of another program is never used.

## Screenshots and clips — 2026-12-28

Read from `userdata/<account>/760/remote/<app>/screenshots` in the Steam folder and from the
captures folder that Windows has set for the Game Bar. Files are listed and drawn, never
changed. Small pictures come from Windows' own thumbnails.
