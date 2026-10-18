# Roadmap — 0.6.2 development scope

| Area | Status | Decision / remaining acceptance |
| --- | --- | --- |
| 0.6.1 stabilization | Implemented | Connector validation, library controls, cache recovery and hybrid-GPU fix completed; historical evidence in RELEASE-0.6.1.md |
| 0.6.2 visual maturity | Implemented; user acceptance pending | Cinematic full-page details, larger cover, shared Lucide/provider icons, compact animated sidebar, readable editing and provenance |
| Metadata and connection health | Implemented; user acceptance pending | Field-aware fallback queue, per-game retry, live key status, startup/session checks, notifications and repair shortcuts; see METADATA-AND-CONNECTION-HEALTH.md |
| Launch and import correctness | Implemented | Cached worker validation plus click-time checks, Battle.net product matching, persistent conflict-checked Playnite identity, source-scoped installation filters |
| Storage context | Implemented | Final Windows database path and package-virtualization warning; desktop-shell launcher retained; no automatic data movement |
| Responsiveness | Preserved architecture; new acceptance pending | User-confirmed 120 FPS-class baseline; unchanged low-power selection, frame pacing, bounded texture queue and visible-row rendering |
| Memory budget | Revised | Old 150 MiB requirement retired. Around 250 MiB normal RAM is acceptable, with bounded temporary artwork overhead; not a newly measured guarantee |
| Ubisoft / Battle.net / itch.io acceptance | Deferred to user | Real installations/accounts will be tested by the user; no live acceptance is required for this build |
| Installer, signing, public binaries | Deferred | Existing packaging remains available; no installer/signing/public release is part of 0.6.2 |
| Native HowLongToBeat | Implemented; user acceptance pending | Anonymous site search, suggested/selected match provenance, cached completion times, manual/import preservation; protocol changes may require maintenance |
| Embedded video | Deferred | Validated trailer links open in the browser |
| EA / Rockstar / further connectors | Deferred | No new connector or backend proxy in this milestone |

## Eight ecosystems and capability limits

| Ecosystem | Current capability | Limit |
| --- | --- | --- |
| Steam | Local discovery, native identity, owned-library API sync and launch | User key/profile visibility and client required |
| Epic | Native account library and local discovery/launch | Provider permissions, MFA and region coverage still apply |
| GOG | Native library and local discovery/EXE launch | Broader federated/MFA and extras acceptance remains open |
| Amazon | Native live inventory and separate cache/local observations | No fabricated install/launch protocol; cached observations remain labelled |
| Xbox / Microsoft Store | Direct perpetual licenses and bounded PC Game Pass/Ultimate observations | Partial catalog coverage disclosed; subscription is not permanent ownership |
| Ubisoft Connect | Verified local installations and native launch | No uninstalled online account inventory |
| Battle.net | Verified local product database/uninstall discovery and product-specific launch | No online account inventory; generic WoW URIs cannot safely select classic/beta branches and remain repairable |
| itch.io | Local butler/manifests plus API-key or configured PKCE account sync | User acceptance pending; no unrelated client secrets copied |

Future release gates include clean-machine installation, wider DPI/accessibility
and provider/region acceptance. Earlier account observations and source formats
remain documented in CONNECTORS.md; no broad completeness claim is inferred from
a successful partial sync. Development delivery is separate from a tagged release.
