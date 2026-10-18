# Source expansion roadmap (updated in 0.6.0)

Engineering comparison of game ecosystems for BOHCA. In **v0.6.0**, **Ubisoft Connect**,
**Battle.net**, and **itch.io** were promoted from roadmap candidates to first-class
implemented sources.

## Capability legend

| Class | Meaning |
|---|---|
| Proven native integration | BOHCA already reads/authenticates this without a helper and validates the result transactionally. |
| Validated local-client cache | BOHCA can read files the official client already wrote on this machine, read-only. |
| User-authenticated online library | Requires an explicit sign-in or user API key; optional, never required for offline browsing. |
| Manual user-selected import | The user points BOHCA at an export/file; no provider automation. |
| Installed-only support | Local discovery/launch only; account ownership is not established. |
| Unimplemented / blocked | No safe route today. |

Installed-only discovery is never reported as owned-library support. An empty
trait or a settings label does not count as a source.

## Comparison

| Source | Installed discovery | Owned account library | Account method | Launch | Status in 0.6.0 | Maintenance risk |
|---|---|---|---|---|---|---|
| **Ubisoft Connect** | Registry `SOFTWARE\Ubisoft\Launcher\Installs\<id>\InstallDir` (32/64 views) with verified `.exe` + read-only `configurations` cache enrichment | Deferred; no verified credential-free source | None (honestly labeled installed-only) | `uplay://launch/<id>/0` or verified EXE | **Implemented (local discovery + launch)** | Low–Medium |
| **Battle.net** | Agent `product.db` (**Protobuf** binary, not SQLite) + `.product.db` + Windows Uninstall registry fallback with verified `.exe` | Deferred; multi-region/account complications | None (honestly labeled installed-only) | `battlenet://<product>` or verified EXE | **Implemented (local discovery + launch)** | Low–Medium |
| **itch.io** | Read-only `%APPDATA%\itch\db\butler.db` (`caves`) + `.itch.toml` manifest parsing with verified `.exe` (no `butlerd` dependency) | Official itch.io API (`/profile` + empty-page-terminated `/profile/owned-keys`) | OAuth 2.0 Authorization Code + PKCE S256 (`itch_client_id`) or personal API key in WinCred (`itch_key`) | Verified EXE or `https://itch.io` store page | **Implemented (owned account sync + local discovery + launch)** | Low |
| **EA App** | Registry `SOFTWARE\Electronic Arts\EA Games` / legacy Origin keys | Blocked: older Origin endpoints are obsolete and unverified | None safe today | Registered EXE / `origin2://` | Planned (installed-only) | High (legacy) / Low (installs) |
| **Rockstar Games Launcher** | Registry `SOFTWARE\Rockstar Games\<title>\InstallFolder` | Blocked: no public account API | None safe today | Registered EXE / `rockstar://` | Planned (installed-only) | Low |
| **Humble Bundle** | Installed apps are DRM-free (file scan, not a launcher) | Possible via user API key | User API key | Registered EXE | Planned | Low |
| **Riot Client** | Registry / installed client files | Blocked: no public owned-games API | None safe today | Registered EXE | Planned | Medium |
| **Standalone DRM-free** | User-selected EXE/folders | Not applicable | Manual | Manual profile | Implemented (`Source::Manual`) | None |
| **IndieGala / others** | Key-based downloads | Not a launcher library | Manual/keys | Manual profile | Manual | Low |

## 0.6.0 / 0.6.1 implementation notes & technical corrections

1. **Ubisoft Connect — validated local-client discovery & launch (`Source::Ubisoft`).**
   Reads `HKLM` and `HKCU` (`KEY_WOW64_32KEY` and `KEY_WOW64_64KEY`) under
   `SOFTWARE\Ubisoft\Launcher\Installs\<id>` and `Uninstall\Uplay Install <id>`,
   requires both an existing directory and a verified `.exe` on disk, enriches
   titles and relative executables from `%LocalAppData%\Ubisoft Game Launcher\cache\configuration\configurations`
   (read-only, bounded), and creates `uplay://launch/<id>/0` launch targets.
   Never claims account ownership.
2. **Battle.net — Protobuf `product.db` correction (`Source::BattleNet`).**
   Earlier roadmap notes mistakenly described `%ProgramData%\Battle.net\Agent\product.db`
   as SQLite. Inspection confirmed `product.db` (and per-install `.product.db`) is
   a **Protocol Buffers** binary file containing `ProductInstall` records (`uid`,
   `product_code`, `CachedProductState.BaseProductState.installed`, `install_path`,
   `playable`, `region`, `branch`). BOHCA includes a dedicated, bounds-checked
   wire-format Protobuf parser that requires explicit `installed || playable` state,
   an existing installation directory, and a verified `.exe` (or matching valid
   uninstall entry), excludes `agent` and `bna` bootstrap entries, and launches via
   `battlenet://<code_or_uid>` or verified executables.
3. **itch.io — owned API library + read-only `butler.db` (`Source::Itch`).**
   Supports full owned-library synchronization via official **OAuth 2.0 Authorization
   Code + PKCE S256** (`itch_client_id`, `response_type=code`, `S256` challenge,
   per-attempt `state`, `POST https://api.itch.io/oauth/token`) or a personal API key
   stored in Windows Credential Manager (`itch_key`), querying `GET /profile` and
   paginated `GET /profile/owned-keys?page=N&per_page=50` until an empty
   `"owned_keys": []` array is returned, deduplicating multiple download keys per
   game ID without storing raw key secrets, and recording `itch_claim_type`
   (`purchase` vs `claimed_or_bundle`). Local installations are discovered read-only
   from `%APPDATA%\itch\db\butler.db` (`caves` table via a private temporary replica)
   and validated `.itch.toml` `.exe` actions without requiring a running `butlerd` daemon.

### Why not "just add five providers"

The metric that matters is user-visible correctness, not the number of store
logos. Each account-authenticated connector adds credential handling, session
maintenance and provider-churn risk. This roadmap deliberately sequences
validated local discovery (low risk, offline-friendly) before any new
authenticated surface, and keeps every online library optional and isolated.

## Constraints carried into the next milestone

- The main UI stays egui/wgpu; any sign-in surface remains an isolated BOHCA
  WebView2 session or a user API key. No Electron/Tauri/Node/Python runtime.
- No launcher client secrets, cookies or unrelated browser profiles are copied.
- Local discovery never implies ownership, and subscription access is never
  conflated with ownership.
- Every new connector must stage its result and reconcile transactionally,
  preserving historical observations on failure and never revoking on absence.
- A source is only described as supported when it exposes at least one of local
  discovery or owned-library access with a validated code path — not an empty
  trait or a label.
