# Completion times (HowLongToBeat)

BOHCA stores community/personal completion estimates separately from its own
tracked play time. They are informational and never presented as play data.

## Data model

`completion_times` (schema 8) keys on `(game_id, style)`:

| Style | Meaning |
|---|---|
| `main_story` | Main Story estimate |
| `main_extra` | Main + Extras estimate |
| `completionist` | Completionist estimate |
| `all_styles` | Optional combined/All Styles estimate |

Each row also stores `seconds`, `source` (`hltb` / `manual` / `import`),
`source_url`, `confidence` (`confirmed` / `manual` / `unverified`), `provided_by`
and `updated_at`. The game page shows only the styles that are actually present.

## How values are created

1. **Manual entry** — the user types hours for a style on the game page. Stored
   as `source = manual`, `confidence = manual`.
2. **User-confirmed provider match** — when a confirmed match exists, a value can
   be recorded as `source = hltb`, `confidence = confirmed` with a source URL.
3. **Imported estimate** — a value carried from another library export as
   `source = import`.

BOHCA never fabricates a value and never guesses a match.

## Why there is no automated lookup

HowLongToBeat has no supported, stable public API. Community scrapers depend on
an internal endpoint, a computed request token and undocumented headers, and they
break whenever the site changes. Automating that would be brittle and would not
respect the site's usage expectations, so BOHCA does not ship a scraper.

Instead:

- **Open HowLongToBeat** opens a normal title search in the user's browser.
- The user can paste a source link and enter the hours directly.
- The complete local model means estimates are useful and durable without any
  network dependency, keeping the library fully usable offline.

If a compliant, maintained retrieval method becomes available, it can be added
as an isolated provider behind the existing bounded-request, caching and
rate-limit infrastructure without changing the data model.

## Matching rules

Because estimates are entered or explicitly confirmed by the user, there is no
automatic title matching. This avoids the common failure where a remaster,
definitive edition, regional release, DLC or same-name game receives the wrong
estimate. Confirmed matches are persisted and shown with their source.
