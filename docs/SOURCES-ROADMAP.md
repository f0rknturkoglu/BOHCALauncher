# Source expansion roadmap (post-0.5.0)

Engineering comparison of candidate game ecosystems for BOHCA. This document is
a grounded plan, not a claim that any connector below is implemented. No new
account login flow was built in 0.5.0. The goal is to rank the next sources by
value, risk and end-user friction, and to state honestly which form of support
is realistically achievable.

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

| Source | Installed discovery | Owned account library | Account method | Launch | Confidence | Maintenance risk |
|---|---|---|---|---|---|---|
| **Ubisoft Connect** | Registry `SOFTWARE\Ubisoft\Launcher\Installs\<id>\InstallDir` (32/64 views); optional client configuration cache | Deferred; no verified credential-free source | Isolated BOHCA sign-in (deferred) | `uplay://launch/<id>/0` or registered EXE | Installed: High. Owned: Low until validated | Medium — launcher/API churn |
| **Battle.net** | Agent `product.db` (SQLite) plus registry fallback | Deferred; multi-region/account complications | Isolated BOHCA sign-in (deferred) | `battlenet://` / registered EXE | Installed: High. Owned: Low | Medium |
| **EA App** | Registry `SOFTWARE\Electronic Arts\EA Games` / legacy Origin keys | Blocked: older Origin endpoints are obsolete and unverified | None safe today | Registered EXE / `origin2://` | Installed: High. Owned: Blocked | High (legacy) / Low (installs) |
| **itch.io** | `%APPDATA%\itch\apps` manifests, or `butler`/`butlerd` if present | Possible via user API key | User API key (public API) | Registered EXE / `itch://` | Installed: Medium. Owned: Medium | Low–Medium |
| **Rockstar Games Launcher** | Registry `SOFTWARE\Rockstar Games\<title>\InstallFolder` | Blocked: no public account API | None safe today | Registered EXE / `rockstar://` | Installed: High. Owned: Blocked | Low |
| **Humble Bundle** | Installed apps are DRM-free (file scan, not a launcher) | Possible via user API key | User API key | Registered EXE | Owned: Medium | Low |
| **Riot Client** | Registry / installed client files | Blocked: no public owned-games API | None safe today | Registered EXE | Installed: Medium. Owned: Blocked | Medium |
| **Standalone DRM-free** | User-selected EXE/folders | Not applicable | Manual | Manual profile | High | None |
| **IndieGala / others** | Key-based downloads | Not a launcher library | Manual/keys | Manual profile | Low | Low |

## Ranked recommendation

1. **Ubisoft Connect — validated local-client discovery first.** Highest value:
   many installed titles expose a stable registry install path and product id.
   Add a local discovery connector that records installations only, plus an
   optional `uplay://` launch target. Do **not** claim owned-library support
   until a user-authenticated flow is verified live. Low implementation risk,
   immediate usefulness.
2. **Battle.net — validated local-client cache.** `product.db` is a small SQLite
   database BOHCA can read read-only using the same online-backup safety pattern
   already used for Amazon. Multi-account and game-region entries must be
   handled conservatively; subscription/game-account rows are never ownership.
3. **EA App — installed-only discovery.** Modern EA App installs are in the
   registry. Reusing obsolete Origin authentication endpoints is explicitly out
   of scope; ship installed-only support and a clear "account library not
   available" label rather than a broken login.
4. **itch.io — local installs plus optional user API key.** The public API key
   gives an honest owned-library list; local installs can be discovered from the
   itch app. Avoid requiring `butlerd`; treat a running daemon as an optional
   accelerator, never a dependency.
5. **Rockstar — installed-only discovery.** Registry records and registered EXE
   launch are straightforward; the account library has no public API, so it
   stays installed-only.
6. **Humble Bundle / Riot / IndieGala — later, lower priority.** Humble can grow
   via a user API key; Riot and most key stores remain installed-only or manual.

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
