# v1 roadmap — 0.4.2-alpha

| Milestone | Status | Delivery / remaining gate |
|---|---|---|
| M0 native shell | Implemented | Native wgpu window, four destinations, SQLite, settings, logging |
| M1 local library | Implemented | Manual/Steam library, launch profiles, virtualized search/grid/list |
| M2 unified sources | Implemented for supported formats | Accurate transactional diffs, safe Amazon discovery, reviewed cross-store identity, Sources/Health integration |
| M3 metadata/repair | Partial | Four artwork kinds, IGDB locks, persistent queues/cache implemented; failure/offline closure implemented; broader artwork-heavy stress remains |
| M4 accounts/workflow | Partial | Steam API and Amazon cached observations, favorites/tags/views/sessions/backups; native Epic and GOG web-session connections live verified; subscriptions and Playnite import remain |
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

0.4.2 replaces the helper runtime with native Rust Epic OAuth/Library/Catalog access,
verified on 329 observations over four pages with immutable account identity and
saved refresh. GOG adds separately validated hidden products (190 visible / zero
hidden in real acceptance) and a narrow Google redirect policy. Schema 6 preserves
historical helper evidence without aliasing display-name identities. Remaining
account work: live federated/MFA/region acceptance, unverified Apple integration,
nested GOG DLC/extras, provider permission maintenance, remote revocation contracts,
subscriptions and scheduling preferences. Publication needs fresh user authorization.