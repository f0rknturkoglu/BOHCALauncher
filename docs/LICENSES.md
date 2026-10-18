# Dependency and distribution licenses

BOHCA code is MIT OR Apache-2.0. Direct crates were checked against crates.io
metadata on 2026-10-15: eframe/egui 0.37, rusqlite 0.40, Tokio 1.53,
reqwest 0.13, windows 0.62, rfd 0.17, image 0.25. They support the pinned
stable compiler and Windows; their purpose is recorded in ARCHITECTURE.md.

`cargo deny check licenses sources` applies an explicit SPDX allowlist.
Default egui fonts additionally require OFL-1.1 and Ubuntu-font-1.0; they
remain unmodified, and the packaging script includes their license notices.
The directories → dirs-sys → option-ext 0.2 dependency is MPL-2.0. Its
unmodified source `.crate` archive is included in `third-party-sources/` in
the portable/installer payload. These dependency terms remain independent
of BOHCA's dual license.

`scripts/third-party-notices.ps1` gathers license/notice files from locked
crate archives, including font licenses. It conservatively lists build,
development and other platform dependencies as well. Run the checks again
when changing Cargo.lock. The unsigned alpha artifacts are local outputs;
publishing, signing and a final release review remain separate actions.

The store-provider PNG marks come from the MIT-licensed
JosefNemec/PlayniteExtensions source at the commit recorded in
`crates/bohca-app/assets/providers/README.md`. Its full license is retained beside
the assets. `third-party-notices.ps1` includes both provenance and license in
portable/installer notices. Marks identify their respective service owners;
they do not imply provider endorsement. Segoe UI is loaded from the user's
Windows installation, never bundled; no Apple font files are distributed.

The SteamGridDB and Twitch identification icons are unchanged files from their
official sites. Their source URLs are listed in the provider asset README; they
are not relicensed under the PlayniteExtensions MIT notice. Packaging includes
this separate provenance in its bundled asset notices.
