# BOHCA 0.6.0 — Real-Library Artwork Performance, Full-Screen Game Page & Ubisoft / Battle.net / itch.io Integrations

Feature milestone advancing the workspace to **0.6.0** and SQLite schema to **9**.

---

## 1. Real-Library Artwork Scrolling Performance

Resolved laggy mouse-wheel scrolling and delayed cover appearance on real artwork-heavy libraries (2,000+ artwork assets):

- **Eliminated per-frame UI-thread filesystem syscalls**: Removed per-frame `Path::is_file()` checks over all games and artwork assets inside `metadata_action()`, replacing them with snapshot-time precomputed counters (`missing_artwork_count`, `need_information_count`).
- **Pre-indexed card metadata (`CardMeta`)**: Precomputes card title, initials, ownership/source badges, install state, favorite state, and thumbnail path when a library snapshot arrives, eliminating per-card `Game` struct cloning during rendering.
- **$O(1)$ texture dimension lookup**: Added `texture_sizes: HashMap<egui::TextureId, egui::Vec2>` to eliminate linear scans over `self.textures` inside `paint_texture()`.
- **Viewport-aware priority scheduling (`ThumbnailQueue`)**:
  - Replaced FIFO 16-request gating with a generation-tagged priority queue and 4 dedicated background decoder threads (`bohca-thumb-0..3`).
  - Visible viewport cards are scheduled at `priority = 0`; directional row prefetching (2 rows in the active scroll direction, 1 row opposite) is scheduled at `priority = 1`.
  - Requests older than 2 frames behind the current viewport generation are automatically pruned before decode starts (`begin_frame`).
  - In-flight and pending requests are deduplicated (`refresh` / `finish`) so visible cards are never decoded or uploaded twice.
- **Bounded memory-aware GPU texture cache**:
  - Replaced the 48-texture cap with a bounded cache supporting up to **512 textures** (`MAX_GRID_TEXTURES = 512`) or **160 MiB RGBA** (`MAX_TEXTURE_BYTES = 160 MiB`).
  - Currently visible viewport textures (`last_used_frame + 1 >= clock`) are protected from eviction.
  - GPU uploads are budgeted to at most **8 ready textures per frame** (`MAX_UPLOADS_PER_FRAME = 8`), and `egui::ColorImage` construction happens on the background decode thread to avoid main-thread RGBA copies.
- **Fast thumbnail decode & frame pacing**:
  - `bohca_metadata::decode_thumbnail` skips redundant resampling when cached thumbnails are already within thumbnail bounds (`<= 960x480`), and `repair_thumbnail` preserves per-kind dimensions (`grid`, `hero`, `logo`, `icon`).
  - `FramePacer::begin` avoids calling `thread::sleep` when remaining frame budget is under 2 ms to prevent Windows 15.6 ms timer-quantum oversleeping.

See [0.6.0 performance report](PERFORMANCE-0.6.0.md).

---

## 2. Full-Width Immersive Game Page (`Surface::GameDetails`)

Replaced the 440 px right-hand detail side panel (`egui::Panel::right("detail")`) with a full-width `Surface::GameDetails` screen:

- **Navigation & state preservation**:
  - Clicking a game in Grid or List view transitions to `Surface::GameDetails`; double-clicking still launches the game directly.
  - Top navigation bar includes `← Back to library`, `← Previous`, and `Next →` buttons alongside `Escape` and `MouseBack` (`PointerButton::Extra1`) shortcuts.
  - Returning to the library restores the exact search query, active preset/filter, sort order, grid/list mode, vertical scroll offset (`library_scroll_offset`), and selected game.
- **Cinematic layout**:
  - **Hero banner**: Full-width hero artwork (with grid/gradient fallback), dark readability overlay, logo artwork or large typography, developer/publisher/release year/rating/genre chips, and store provenance badges.
  - **Primary action bar**: Prominent **Play** or **Install / Open in Store** button, preferred launch profile selector, **Favorite** toggle, **Find missing metadata**, **Refresh information**, **Inspect / correct match**, and **Hide from library**.
  - **Stats strip**: 4-card strip displaying **BOHCA Playtime**, **Store / Imported Playtime** (kept strictly separate from BOHCA session time), **Last Played & Sessions**, and **Completion Estimates** (`Main Story`, `Main + Extra`, `Completionist`, `All Styles`).
  - **Two-column body**:
    - Left column: **About / Overview**, **Completion Time / HowLongToBeat** editor, **Store Copies & Provenance** (with `Split into separate game` and `Merge another game into this`), and **Launch Profiles & Direct Executable**.
    - Right column: **Artwork & Locks** (`Grid`, `Hero`, `Logo`, `Icon` previews, lock state, `Choose artwork`, `Restore provider artwork`), **Structured Metadata & Locks**, and **Edit Title, Description & Tags**.

---

## 3. Three New First-Class Library Integrations

| Source | Ownership Sync | Installed Discovery | Launch | Authentication | Known Limitations |
|---|---|---|---|---|---|
| **Ubisoft Connect** (`Source::Ubisoft`) | Local install + configuration cache & Playnite import linking (`owned=false, installed=true`) | Registry `HKLM/HKCU\...\Ubisoft\Launcher\Installs\<id>` + `Uplay Install <id>` with verified `.exe` + read-only `%LOCALAPPDATA%\Ubisoft Game Launcher\cache\configuration\configurations` parser | `uplay://launch/<id>/0` (`LaunchTarget::Ubisoft`) + verified `.exe` (`LaunchTarget::Executable`) | No private Ubisoft OAuth secret copied; local scan requires no auth | Uninstalled remote Ubisoft account inventory is not fetched without a public OAuth contract |
| **Battle.net** (`Source::BattleNet`) | Local `product.db` / registry discovery & Playnite import linking (`owned=false, installed=true`) | Native Rust **Protobuf** parser for `%ProgramData%\Battle.net\Agent\product.db` + Windows Uninstall registry fallback with verified `.exe` | `battlenet://<code>` (`LaunchTarget::BattleNet`, e.g. `Fen`, `OSI`, `Pro`, `WoW`, `WTCG`, `S2`, `W3`) + verified `.exe` | Local discovery requires no auth; no developer client secret embedded | Uninstalled remote Battle.net account ownership requires Blizzard developer credentials |
| **itch.io** (`Source::Itch`) | Official API (`ConnectionMode::ItchApi`): `GET /profile` + empty-page-terminated `GET /profile/owned-keys`, deduplicated per `game.id` with `itch_claim_type` (`purchase` / `claimed_or_bundle`) | Read-only SQLite `%APPDATA%\itch\db\butler.db` (`caves`) + validated `.itch.toml` (`[[actions]]`) `.exe` manifest parser (no `butlerd` daemon) | `.itch.toml` `play` `.exe` action (`path`, `args`, `working_dir`) or verified `.exe` (`LaunchTarget::Executable`) | Official OAuth 2.0 Authorization Code + PKCE S256 (`itch_client_id`) or personal API key in Windows Credential Manager (`itch_key`) | Raw download key secrets are never persisted in SQLite or logs |

See [connectors documentation](CONNECTORS.md) and [sources roadmap](SOURCES-ROADMAP.md).

---

## 4. Database Schema 9

- **Automatic recovery backup**: Opening a Schema 1–8 database creates a `before-schema-9-<uuid>.sqlite3` online backup before advancing the schema version to **9** in a single transaction.
- **Provenance & identity validation**: Adds `ubisoft`, `battlenet`, and `itch` sources, `itch_api` connection mode, and `itch_claim_type`, `battlenet_region`, and `battlenet_branch` catalog identity keys.
- **Generalized Playnite cross-source linking**: Playnite JSON imports now link to existing canonical BOHCA games across all supported first-class sources (`Steam`, `Epic`, `GOG`, `Amazon`, `Xbox`, `Ubisoft`, `BattleNet`, `Itch`) when `(source, source_id)` match.

See [database contract](DATABASE.md).

---

## 5. v0.6.1 Stabilization & Correctness Patch

- **itch.io OAuth 2.0 Authorization Code + PKCE S256**: Replaced the optional implicit loopback flow (`response_type=token`) with official OAuth 2.0 Authorization Code + PKCE S256 (`response_type=code`, per-attempt cryptographic `code_verifier`, `code_challenge = BASE64URL(SHA256(code_verifier))`, per-attempt `state`, `/callback` validation, and `POST https://api.itch.io/oauth/token`), persisting the resulting token to Windows Credential Manager only after both `GET /profile` and `GET /profile/owned-keys` verification succeed.
- **itch.io owned-library pagination & strict schema validation**: Continues requesting `GET /profile/owned-keys?page=N&per_page=50` until a structurally valid empty `"owned_keys": []` array is returned (including across short nonempty pages or duplicate-only pages), fails closed on missing/`null`/non-array `owned_keys` or `MAX_API_PAGES` overflow, and re-verifies `/profile` at completion.
- **itch.io ownership display & local install hardening**: Aligned `record_status()` with `itch_claim_type` (`"Purchased on itch.io"`, `"Claimed / bundle / gift access"`, `"Owned, acquisition type unknown"`, `"Historical observation"`), required verified `.exe` play targets for `butler.db` caves and `apps/` fallback directories, avoided fabricating numeric `product_id` values for local-only folders, and marked `snapshot.complete = false` when `butler.db` is absent.
- **Battle.net & Ubisoft installation correctness**: Defaulted `ProductInstallRecord::installed` to `false` when `CachedProductState` is absent in `product.db`, and required an existing directory plus a verified executable (or matching valid Battle.net uninstall entry) before emitting Battle.net or Ubisoft local installations.
- **Event-driven thumbnail repaint & accurate game state lines**: Removed unconditional `if !self.pending.is_empty() { ctx.request_repaint(); }` spinning in `App::events()`, relying on background decode completion notifications and only requesting continuation frames when `MAX_UPLOADS_PER_FRAME` is saturated. Updated `game_state_line()` to distinguish `"Installed and launchable"` from `"Installed, launch target needs repair"`.
