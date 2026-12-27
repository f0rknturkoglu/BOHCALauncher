# BOHCA 0.6.2 design translation

> Superseded by [DESIGN-SAHNE.md](DESIGN-SAHNE.md). Kept as history.

| Reference | Principle studied | Native component | Implemented behavior |
| --- | --- | --- | --- |
| [Helium](https://github.com/darklinkpower/Helium/tree/b7cf6928183b699e9f1bc9b55a4011bc877e0170) DetailsViewGameOverview / GridViewGameOverview / DetailsViewItemTemplate | Separate identity, primary launch action and readable details | ui/details.rs | One full page, preferred-profile action, ownership context, reading and secondary columns |
| [Stardust](https://github.com/darklinkpower/Stardust/tree/60cbb85e172574cddb7ce6932a852677085fcf3d) DetailsViewGameOverview / GridViewGameOverview / MainWindow | Background crop, readability masks, prominent portrait and restrained surfaces | ui/details.rs | 270–340px image area, directional dark gradients, 210–240px desktop portrait, aspect-preserving fit |
| [Harmony](https://github.com/darklinkpower/Harmony/tree/23532a50d99a049149636bb9ef32db7ff010b089) Sidebar / SidebarItem / DetailsViewGameOverview / MainWindowStyle | Quiet hover, 36px icon targets, grouping and corner rhythm | ui/icons.rs, ui.rs navigation | BOHCA/toggle header, icon navigation, active rail, keyboard focus, 160ms width transition |

Both supplied screenshots from each reference and the listed XAML were inspected.
All three actual LICENSE files are MIT, copyright 2020 Brandon Balderas. Only
layout/interaction principles were translated; no theme XAML, screenshots,
Playnite branding or third-party game artwork is bundled from these repositories.
BOHCA retains its gold accent, Segoe UI, source provenance and native full-page
architecture; it does not recreate a theme wholesale.

Lucide icons use actual upstream SVG paths, pre-rasterized to 96px transparent
PNGs and tinted at runtime. The filled heart uses the same path with fill enabled.
The original SVGs, pinned revision and full ISC/Feather MIT notices live under
`crates/bohca-app/assets/icons`. Asset generation is a one-off developer operation,
not an application/build dependency.

Inspection of egui 0.37 confirms `Id::unique` hashes its input deterministically;
it was not a random-ID bug. A shared context-owned registry now loads icons and
provider marks on one background thread. Provider assets are Lanczos-filtered
once into 24–128px physical-size variants and keyed by source and pixel size;
rendering picks the appropriate DPI variant. Grid/list marks use 24 logical px,
avoiding direct 512px-to-16px minification. Fixed 96px Lucide derivatives support
the 16–32px controls without per-widget decoding.

Library cards have an exact height and fixed 2:3 cover slot, with center cropping
instead of variable letterboxing. Titles, status, heart and provider marks have
fixed footer positions. Download controls live behind the notification bell.
Tagging requires explicit game selection; source provenance opens from an (i)
beside the source name instead of expanding technical details in the overview.

Only selected-game original artwork enters the existing four-thread bounded
queue. Detail derivatives are bounded to 720×1080 (cover), 1920×1080 (hero), and
960×360 (logo); original aspect is preserved. Grid thumbnails, two-upload frame
budget, texture eviction, frame pacing and low-power adapter preference are
unchanged. Narrow content reduces the cover to 140–195px and stacks columns below
820px; cinema stays dark inside either application appearance.

Visual user acceptance, including the requested viewport/DPI matrix, remains
pending. No screenshot suite, embedded player or new account connector is introduced.
The later user-authorized native HLTB website adapter, metadata fallbacks and
connection checks are documented in METADATA-AND-CONNECTION-HEALTH.md.

> **Update (GPUI 0.3.0 migration):** The UI layer has migrated from `egui 0.37`
> to `gpui 0.3.0`. Per-game page ambience extraction (`ui/ambience.rs` +
> `ThemeTokens::with_game_ambience`), `ObjectFit::Contain` uncropped media
> gallery with dynamic 16:9 stage and horizontal filmstrip, responsive 1080p
> lightbox with arrow-key navigation, sticky mini action bar, HLTB progress
> indicators, collapsible long descriptions, separated detail-media cache
> budget, and inline native Media Foundation trailer playback (`inline_video.rs`)
> have been added on top of the modularized `ui/details/` directory.
