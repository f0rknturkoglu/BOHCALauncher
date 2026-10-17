# v1 roadmap — 0.4.2-alpha development update

| Milestone | Status | Delivery / remaining gate |
|---|---|---|
| M0 native shell | Implemented | Native wgpu window, four destinations, SQLite, settings, logging |
| M1 local library | Implemented | Manual/Steam library, launch profiles, virtualized search/grid/list |
| M2 unified sources | Implemented for supported formats | Accurate transactional diffs, safe Amazon discovery, reviewed cross-store identity, Sources/Health integration |
| M3 metadata/repair | Partial | Four artwork kinds, IGDB locks, persistent queues/cache implemented; failure/offline closure implemented; broader artwork-heavy stress remains |
| M4 accounts/workflow | Partial | Native Steam identity, Epic/GOG/Amazon libraries, Store licenses and bounded PC Game Pass/Ultimate access; guided Setup. Xbox live partial acceptance; Amazon/federated coverage and Playnite import remain |
| M5 Windows release | Partial | Versioned alpha packaging; performance gates, clean-machine checks, final review/signing remain |

M2 scope is bounded and explicit: no automatic fuzzy merges or guessed Amazon
launch protocol. Native Amazon login/live inventory is implemented; broader live
acceptance remains pending. Unsupported source formats fail safely and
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
additional subscription tiers and scheduling preferences. See the current
UPDATE-2026-10-17.md for Store/Game Pass scope and user-reported acceptance.
Source commit/push for this update was authorized on 2026-10-17; a new binary
release/tag still requires a separate publication request.
Next product work after account/setup/metadata acceptance: native HowLongToBeat
information and a richer game page, followed by prioritized Playnite workflows.
Those features are not included in this update. Performance/signing/clean-machine
v1 gates remain open and are not implied by functional source acceptance.
