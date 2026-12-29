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
they do not imply provider endorsement. Segoe UI, the fallback font, is loaded from the user's
Windows installation, never bundled; no Apple font files are distributed.

The SteamGridDB and Twitch identification icons are unchanged files from their
official sites. Their source URLs are listed in the provider asset README; they
are not relicensed under the PlayniteExtensions MIT notice. Packaging includes
this separate provenance in its bundled asset notices.

`argon2` 0.6 and `blake2` 0.11 (both MIT or Apache-2.0) make a key from the password of the sync
folder. The encryption itself is by `aws-lc-rs`, which BOHCA already used for connections.

`sevenz-rust2` 0.30 and `lzma-rust2` 0.27 (both Apache-2.0) read the 7z archives in which
emulators are handed out. BOHCA contains no emulator: each is downloaded from its makers when the
person asks for it and stays under its own licence.

`roxmltree` 0.21 (MIT or Apache-2.0) reads the feeds of news. GPUI already uses it.

## Changed GPUI crates

`vendor/` holds two GPUI 0.3.0 crates by Zed Industries, Inc. with small changes, under
their Apache-2.0 licence, whose text is kept in each folder. `vendor/README.md` names the
changes, and changed places carry a `BOHCA:` comment. `third-party-notices.ps1` includes both.

## 0.6.2 interface icons and design references

Interface icons are unchanged Phosphor Icons SVGs (MIT), and the interface font is
Geist (SIL Open Font License 1.1). Licenses, versions and sources are recorded in
`crates/bohca-app/assets/icons` and `crates/bohca-app/assets/fonts`, and packaging
includes these notices. They replaced the Lucide icons and Segoe UI of 0.6.2.
Helium, Stardust and Harmony's actual MIT licenses were reviewed;
only design principles were translated. No theme code, screenshots, Playnite marks
or reference-game artwork is redistributed. See DESIGN-0.6.2.md.


The native HLTB website protocol adapter was independently implemented after
studying [Lacro59/playnite-howlongtobeat-plugin](https://github.com/Lacro59/playnite-howlongtobeat-plugin/tree/809c1890b0ce27942fd92c9b50ae7e38a8c89e30).
Its actual LICENSE is MIT, copyright 2020 Lacro59. No plugin runtime or source
files are bundled. Provider game artwork/description data is fetched on demand
and remains provider/rights-holder content; the plugin's MIT license is not a
license for that data.

## Save locations

Known save locations come from the
[Ludusavi Manifest](https://github.com/mtkennerly/ludusavi-manifest) (MIT), which is
compiled from [PCGamingWiki](https://www.pcgamingwiki.com). PCGamingWiki content is
licensed for non-commercial use with attribution, so this data must never be added to the
repository, the installer or the portable package. BOHCA downloads it to the user's PC at
run time and names both sources next to the results. Test data in
`crates/bohca-metadata/src/save_locations.rs` is made up.
