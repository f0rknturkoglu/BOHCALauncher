# v1 roadmap — 0.4.1-alpha

| Milestone | Status | Delivery / remaining gate |
|---|---|---|
| M0 native shell | Implemented | Native wgpu window, four destinations, SQLite, settings, logging |
| M1 local library | Implemented | Manual/Steam library, launch profiles, virtualized search/grid/list |
| M2 unified sources | Implemented for supported formats | Accurate transactional diffs, safe Amazon discovery, reviewed cross-store identity, Sources/Health integration |
| M3 metadata/repair | Partial | Four artwork kinds, IGDB locks, persistent queues/cache implemented; failure/offline closure implemented; broader artwork-heavy stress remains |
| M4 accounts/workflow | Partial | Steam API and Amazon cached observations, favorites/tags/views/sessions/backups; Epic Legendary and GOG web-session connections live verified; subscriptions and Playnite import remain |
| M5 Windows release | Partial | Versioned alpha packaging; performance gates, clean-machine checks, final review/signing remain |

M2 scope is bounded and explicit: no automatic fuzzy merges, Amazon login/live
API or guessed launch protocol. Unsupported source formats fail safely and
candidate reports disclose limits. Broader regional/edition mappings can add
evidence later without changing human confirmation requirements.

Next: M3 interactive/offline stress using the expanded real library, followed
by measured artwork-heavy/cold/warm/active-queue performance. Keep 60/120/144/240
controls and graphics defaults stable; higher-refresh presentation and the
150 MB/sub-second startup targets remain unverified/unmet.

Source development and local alpha packages are separate from v1 publication.
Source publication was authorized separately; no GitHub binary release is part
of this milestone. A finished v1.0 label needs
the complete acceptance contract and explicit publication authorization.

0.4.1 implements working optional Legendary and BOHCA-owned GOG web-session
connections. Real user-controlled logins imported 329 Epic and 190 GOG observations;
saved-session sync, safe transaction failure, scopes and migrations are verified.
Remaining account work includes broader challenge/region/provider-change coverage,
immutable Epic identity where upstream exposes it, hidden/DLC inventory scope,
remote revocation contracts, subscriptions and explicit scheduling preferences.
Private-protocol maintenance remains ongoing. Publication needs user authorization.
