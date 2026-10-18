# Metadata and connection health — 0.6.2 follow-up

The bell opens the field-aware metadata manager and connection alerts. Choose
covers, icons, descriptions/information, optional backgrounds/logos and HLTB.
The main action targets the current filtered library view; the missing-items
browser and Library Health also offer a per-game **Retry / Fill missing**.
Work is persisted in the existing queue and interleaved by game: cover,
information, icon, completion estimates, then optional decorative artwork.
Pause/cancel/offline mode and generation checks remain in effect.

| Missing field | Available-source order |
| --- | --- |
| Portrait cover | SteamGridDB → Steam library portrait → IGDB |
| Description / game information | IGDB → Steam Store → GOG product metadata |
| Icon | SteamGridDB → GOG product icon |
| Background | SteamGridDB → Steam → GOG |
| Transparent logo | SteamGridDB → Steam |

Steam/GOG requests use existing source product IDs. Other provider matching uses
the best sufficiently similar title, as requested on 2026-10-18; unrelated names
are rejected. This association is metadata only, never ownership or a canonical
game merge. Existing approved provider IDs, usable artwork, artwork locks, manual
descriptions and field overrides are preserved. Edit game can correct a match.
Failed earlier provider tasks resolved by a fallback remain in cancelled/resolved
history with their original error, instead of remaining unresolved alerts.

## HowLongToBeat

The native Rust adapter follows the anonymous website search protocol studied in
[Lacro59's Playnite adapter](https://github.com/Lacro59/playnite-howlongtobeat-plugin/blob/809c1890b0ce27942fd92c9b50ae7e38a8c89e30/source/Services/HowLongToBeatApi.cs).
Its actual MIT license (copyright 2020 Lacro59) was inspected. This is an
independent protocol implementation; no plugin runtime or source tree is bundled.
It is website compatibility, not a claim of an official supported developer API.

Search initialization obtains an anonymous token kept only in memory for 80
seconds, followed by a bounded search request. No HLTB account, login cookies or
playtime/status upload is used. Positive Main Story / Extras / Completionist /
All Styles seconds are stored in the existing completion model; zero/missing
metrics stay absent. Suggested automatic matches are labelled separately from
user-selected matches. Search / change match lets the user pick another result.
Manual/imported times are preserved transactionally. Recent downloaded estimates
are reused for seven days; explicit search permits a fresh selection sooner.
HTTP/schema failures retain existing estimates and leave the website link usable.

Public protocol verification on 2026-10-18 returned HTTP 200 for initialization
and Portal 2 search (six results, including real completion seconds). GOG's public
product metadata also returned a matching product ID, description and image keys.
These checks did not read accounts or mutate the production library.

## Connection status

Startup checks are enabled by default and repeat every 15 minutes; General
settings can disable them. Checks run in the background, respect offline mode and
use only BOHCA's saved sessions/keys. They validate identity or a small API request,
not the full game inventory. Epic/Xbox/Amazon refresh valid saved tokens; GOG
checks its isolated hidden session. Account probes time out after 45 seconds.
Interactive login is only opened after the user chooses Reconnect.

Only a successful online response produces green **Active**. Saved keys alone
remain **Not verified**; explicit authorization rejection produces **Reconnect
required**, while transport/service failures produce **Could not verify**.
Active status expires after 15 minutes. Replacing/removing a key invalidates
in-flight old-key results. Notifications and Sources provide retry/repair actions;
IGDB/Twitch token replacement still needs the user's own credentials.

Sources use equal 244px cards, concise capability/count information and common
Refresh / Sign in / Reconnect / Sync library / Details actions. Advanced snapshot
imports and synchronization history remain in Details/history. Per-source widget
scopes remove repeated collapsing-header ID collisions.

## Library presentation

List mode places a virtualized title/icon list in the 280px sidebar and opens
details in the main area. Search, filters, saved views and explicit tag selection
remain available. The grid button returns to covers. Card cover/footer slots are
fixed; provider logos have equal 8px left/bottom padding. The redundant Overview
heading and independent column separators are gone. Playtime sits at the upper
right of the hero; manually positioned content does not advance the parent cursor.

Within the current filter/view, exact-title duplicate entries are hidden by default
in this order: Steam, Xbox,
Epic, GOG, then other sources. Different editions, conflicting Steam IDs/release
years and rejected identity suggestions are kept separate. General settings can
show every entry again. No record, credential, metadata or launch profile is deleted.

Native visual/DPI and individual live-account acceptance remain user acceptance;
successful public metadata probes do not establish account-library completeness.


## Verification

Workspace tests passed: 118 passed, one optional live metadata test ignored.
After the filter-scoped duplicate preference change, the 15 application tests
also passed (one optional live test ignored). Workspace/all-target Clippy with
warnings denied, formatting, dependency license/source checks and diff whitespace
checks passed. Unit worker tests do not run startup probes against real accounts.

An idle native smoke run exited successfully on the isolated 779-game backup
with offline mode and paused jobs. The rebuilt normal application then opened
the existing 780-game library through the desktop-shell launcher; its startup
log reported 30 duplicate entries hidden and completed the connection checks.
These startup checks do not establish visual/DPI acceptance, account inventory
completeness or a new scrolling/presentation FPS measurement.
