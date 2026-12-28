# Sahne: the BOHCA interface

"Sahne" is Turkish for stage. The game's own artwork leads and the application
stays out of its way. This replaces the 0.6.2 layout; `DESIGN-0.6.2.md` is kept as
history.

## Layout

| Part | Where | Behaviour |
| --- | --- | --- |
| Rail | `ui/shell.rs` | 76 px, expands with labels. Navigation, then favourite and recent games when the window is tall enough |
| Command palette | `ui/palette.rs` | Ctrl+K. One field and one list over the dimmed page: games with their icon and store, then pages and actions |
| Title bar | `ui/shell.rs` | Transparent, floats over content. Search, offline or paused state, activity bell, window controls |
| Home | `ui/home.rs` | Full-width stage for one game, paged shelves, then the whole library as a grid |
| Library | `ui/library.rs`, `ui/collections.rs`, `ui/smart.rs` | Collections panel, smart collection dialog, store segments, filters, sorting, density, grid or list |
| Details | `ui/details/` | Full-bleed hero, facts, reading column and secondary column. List mode docks the game list beside it |
| Activity | `ui/shell.rs`, `ui/notifications.rs` | A dock appears only while work is running. There is no status bar |

## Rules

- Artwork is the only decoration. Covers and shelves have no frames.
- Home and Details take their canvas, surfaces and accent from the selected game
  (`ThemeTokens::with_game_ambience`). Other pages use the chosen palette.
  Settings → General turns this off.
- One filled button per view: the action that starts or opens the game.
- A game without artwork gets a typographic cover. Its colour is derived from the
  title, so it never changes between sessions.
- Every page starts with `page_header`, `TITLEBAR_HEIGHT + 12` below the top edge,
  inside `GUTTER` margins.
- Sizes, spacing, radii and colours come from `ui/theme.rs`. Shared controls come
  from `ui/components/mod.rs`.

## Checking a change

Run a debug build on a copied library and capture only the BOHCA window:

```powershell
target\debug\bohca.exe --data-dir C:\absolute\path\to\copy --smoke-seconds 60
```

`--smoke-seconds` closes the window by itself and does not take the single-instance
lock, so it can run beside an installed BOHCA. Keep captures outside the repository.
