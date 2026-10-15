# v1 roadmap

| Milestone | Status | Gate |
|---|---|---|
| M0 repository/native shell | Implemented | Native wgpu window, four destinations, settings, SQLite initialization, logging |
| M1 local library | Implemented | Persistent manual/Steam library, direct/Steam launch profiles, search/grid/list, details and installed status |
| M2 unified sources | Partial | Epic/GOG local and Store picker work; Amazon, richer mappings and field-level sync diffs remain |
| M3 metadata/repair | Partial | All four asset kinds, richer IGDB, scoped batches, pause/retry/cancel/resume, claim generations and safe cache cleanup implemented; full interactive/offline stress acceptance remains |
| M4 user workflow/accounts | Partial | Steam owned-library API live verified (1,014 games), separate imported playtime, favorites/tags/saved views, process sessions and portability; other accounts and Playnite import remain |
| M5 Windows release | Partial | Native release/portable/installer tooling, resources and dependency checks; complete measurements, signing and full v1 acceptance remain |

Next: complete real-library interactive/offline stress validation, then complete
field-level source diffs, Amazon discovery where feasible and supported identity mappings. Broaden
account access only after verifying sustainable authorization/protocol support.
Measure real cold/warm artwork and active queues before setting v1 performance gates.
60/120/144/240 FPS native caps are implemented. Current test-window display mode
is 60 Hz; higher-refresh presentation has not yet been validated on matching hardware.

The repository can track alpha development independently of a finished release.
A v1.0 release label and publication require the complete product acceptance
contract and explicit user authorization.
