# BOHCA 0.5.0 — Game detail experience, completion times and Playnite migration

Feature milestone on the 0.4 line. This is a development build, not a tagged or
public binary release. Schema advances from 7 to **8** with one additive table.

## Redesigned game page

The right-hand game page is now the centrepiece of the library:

- **Hero section** — a hero banner (falling back to grid artwork, then to a
  typographic placeholder), the cover, title, source badges, accurate state line
  (`Installed and launchable` / `Owned but not installed` / `Available through
  subscription` / `Not installed`), a favourite control and a real Play button.
  Uninstalled games never show a fake Play button; instead each store copy offers
  an honest **Open store** action.
- **Overview** — release date, genres, developer, publisher, platforms, rating,
  BOHCA-tracked playtime, store-reported playtime and last played.
- **Completion estimates** — HowLongToBeat-style estimates, clearly separated
  from BOHCA playtime (see below).
- **Description, title and tag overrides** — retained and still lockable.
- **Store copies & installations** — one entry per source copy with accurate
  provenance: installed, verified ownership, historical ownership, cached
  Amazon observation, and Game Pass subscription access (never ownership).
  Multiple store copies are never merged automatically here.
- **Launch** — preferred profile radio, per-profile launch, add/repair an
  executable profile, and Open store where supported.
- **Metadata & artwork** — per-kind selection, lock state, **Restore provider
  artwork** (unlock + re-download), match repair and structured metadata editing.
- **Personal library** — favourite, tags, title/description overrides, hide, and
  merge/split controls.

The page stays fully native egui, performs no blocking file/network work on the
render thread, and preserves the library search context and scroll position
because it remains a side panel.

## Completion times (HowLongToBeat)

- New model `CompletionTime` with styles **Main Story**, **Main + Extras**,
  **Completionist** and **All Styles**, plus source, source URL, confidence,
  author and timestamp. Stored in the new `completion_times` table.
- Estimates are **only** written from an explicit user entry, a user-confirmed
  provider match or an imported export. BOHCA never fabricates a value.
- The game page shows only the styles actually supplied and keeps them visually
  separate from BOHCA-tracked playtime.
- **Open HowLongToBeat** performs a normal browser title search. BOHCA does not
  ship an automated HowLongToBeat lookup: the site exposes no supported stable
  public API, and a brittle scraper would violate both the product contract and
  the site's usage expectations. The local model is complete, so a user can enter
  estimates and paste a source link today.
- Ambiguity is handled by construction: nothing is matched automatically, so an
  estimate can never silently attach to a different edition.

See [completion times](COMPLETION-TIMES.md).

## Playnite migration

- A read-only importer reads Playnite's per-game JSON documents — a single game
  file, an array, a `{ "Games": [...] }` wrapper, or a whole library folder.
  Lookup tables (`genres.json`, `companies.json`, `tags.json`, `sources.json`, …)
  resolve GUID references to names when present. Playnite files are never
  modified and credentials/cookies are never imported.
- Imported fields: titles, source identity, descriptions, release dates,
  developer/publisher, genres, tags/categories, favourites, playtime, last
  played, custom executables, and cover/background/icon artwork.
- Identity rules: exact source IDs win. A Playnite Steam record links to the
  existing BOHCA Steam copy instead of creating a duplicate; other records
  become a BOHCA-owned `manual` copy carrying a stable `playnite_id` identity.
  Re-importing the same export is idempotent.
- Preservation: never overwrites user titles/descriptions/locks/artwork, never
  merges by title similarity, never deletes existing games, never overwrites
  imported playtime that is already present, and stores last played as an
  explicitly **untracked** session so it is not counted as BOHCA playtime.
- The workflow is: choose input → preview (new / linked / already imported, with
  playtime/artwork counts) → choose options → automatic recovery backup →
  single-transaction apply → summary.

Known limit: some very new Playnite builds store the library in an internal
database. In that case, export the library to JSON and select that folder; BOHCA
reports this clearly instead of importing placeholder data.

## Metadata and whole-library progress

- Game page offers **Find missing metadata**, **Refresh information**, per-kind
  artwork selection and **Restore provider artwork** (respecting locks).
- The whole-library action now reports how many games miss at least one artwork
  kind, how many lack structured information, and the queued/running/completed/
  failed/cancelled job counts. Existing IDs, unique exact-title matches, locks,
  usable artwork and active jobs still win, and restart never re-enqueues
  thousands of duplicate jobs.

## Database

- Schema **8** adds the additive `completion_times` table only. No existing table
  is altered and no user data is migrated or rewritten. Schema 1–8 upgrade
  through their existing transactions with a `before-schema-8` recovery backup.
- `completion_times` joins the portable JSON export/import table set. Old exports
  without the table remain valid.
- Import/restore validate `completion_times` domain rows.

See [database contract](DATABASE.md).

## Integrity guarantees

- The 0.4.3 Amazon entitlement fix is preserved (explicit `LIVE` only).
- No provider failure deletes saved games; no absence-based revocation is added.
- No Playnite import silently replaces current user data; a recovery backup is
  created first and the record apply is transactional.
- No completion estimate overwrites a different edition; matches are manual.
- No metadata refresh overwrites manual locks.

## Verification

- `cargo fmt --all -- --check`, workspace `cargo clippy --all-targets -D warnings`.
- Database tests include completion-time independence and Playnite-import
  idempotence; connector tests include Playnite file/folder parsing; the whole
  workspace suite passes (the opt-in live metadata test stays ignored).

## Explicitly postponed

- IGDB automatic token infrastructure (user-supplied ID/token flow retained).
- The old strict 150 MiB RAM target (a ~250 MiB working set is acceptable).
- Installer, code signing, publication and clean-machine work.
- New authenticated account connectors (plan only; see
  [source roadmap](SOURCES-ROADMAP.md)).
