# Source capabilities

| Source | Local discovery | Account library | Launch |
|---|---|---|---|
| Manual | User-selected native EXE | Not applicable | EXE, argv entries and working directory |
| Steam | Registry roots, old/new libraryfolders.vdf, multiple libraries, appmanifest_*.acf | User-key GetOwnedGames live validation passed (1,014 account games); source playtime retained separately | steam://rungameid/AppID |
| Epic | ProgramData/Epic/EpicGamesLauncher/Data/Manifests/*.item | Not supported | Epic launcher protocol, preserving application ID |
| GOG | HKLM/HKCU GOG.com/Games, 32/64-bit views | Not supported | Registered EXE; custom arguments can be added in a user profile |
| Xbox / Store | WinRT current-user packages; user explicitly picks which entries are games | Ownership/Game Pass not supported | AppListEntry.LaunchAsync activation |
| Amazon | Not implemented | Not supported | Manual EXE fallback |

Capabilities are individually declared; no "connected" indicator is fabricated.
Key configuration is not proof of successful account authentication. Source
errors and last successful operations are persisted and shown verbatim without
credentials. A missing/unreadable Steam drive or malformed manifest makes a
scan partial, preventing uninstall reconciliation. No filesystem traversal or
automatic launching occurs during import. Epic DLC records with a different
MainGameAppName are not silently treated as standalone canonical games.

Steam's full-installed StateFlags bit and an existing install directory determine
local installed status. Discoverable App IDs remain launchable via Steam even
when not installed. Local discovery does not establish permanent ownership.

## External protocol research and limitations

[Steam GetOwnedGames](https://partner.steamgames.com/doc/webapi/IPlayerService#GetOwnedGames)
requires an API key and visible game details. BOHCA accepts the user's own key
and SteamID64; it does not change privacy or ask for a password. A missing
game_count/incomplete response is an error, never an empty authoritative library.
The public api.steampowered.com endpoint is used; no publisher secret is embedded.

[Legendary's manifest model](https://github.com/legendary-gl/legendary/blob/master/legendary/models/egl.py)
was consulted for Epic fields. No Legendary/Python binary is bundled. Epic's
private authenticated catalog is not claimed as supported. GOG's Galaxy SDK
is not treated as an unrestricted user-library API. Nile is a research reference
for future Amazon work; its current Library/session/config code was inspected.
It uses its own authenticated distribution/sync protocols and configuration;
no verified Windows installed-game reader was adopted. No Amazon protocol or
authentication is implemented. [Nile library reference](https://github.com/imLinguin/nile/blob/main/nile/api/library.py).

WinRT package enumeration includes ordinary applications; BOHCA does not infer
games, purchased licenses or subscription accessibility from package presence.
Application selection is explicit. DRM/license checks remain with the store/OS.

Known gaps: additional local Amazon adapter, shortcut (.lnk) import, GOG launch
parameter parsing, richer Epic catalog/namespace identity, source-specific field
diffs and reviewed cross-provider mapping candidates. Canonical merge/split is
functional, but automatic title guesses never merge games.
