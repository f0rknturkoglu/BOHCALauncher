# Changed copies of GPUI crates

Two GPUI 0.3.0 crates from crates.io, by Zed Industries, Inc., under the Apache License 2.0
(`LICENSE-APACHE` in each folder). BOHCA uses them through `[patch.crates-io]` in the
workspace `Cargo.toml`. All other GPUI crates come from crates.io unchanged. Changed places
carry a comment that starts with `BOHCA:`.

## gpui_platform_windows

- **Frames on demand.** GPUI 0.3.0 redraws every window at the display's refresh rate on
  Windows, even when nothing changes. On the reference PC that cost 1.35 % of a core while
  idle. GPUI's core can already tell a platform when it wants a frame, which macOS and Wayland
  use. `FrameDemand` in `vsync.rs` does the same here: the vsync thread sleeps without demand
  and checks windows and the graphics device once a second.
- **Hidden windows let go of artwork.** GPUI frees images one frame after they were last
  drawn, but a hidden window gets no more frames. `start_hidden_frames` in `events.rs` draws
  three of them and then trims the renderer.
- **Interface size.** GPUI only knows the scaling of the monitor. `set_interface_scale` in
  `gpui_platform_windows.rs` multiplies it, and `apply_interface_scale` in `events.rs` lays
  the window out again. BOHCA's setting for larger text and controls uses it.

## gpui_renderer_d3d11

- **`D3D11Renderer::trim`** asks the graphics driver to release its cached memory.

## Updating GPUI

Check first whether the new version still needs these changes. If it does, copy the new
crates from the Cargo registry without `Cargo.lock`, `Cargo.toml.orig` and the `.cargo*`
files, and apply the changes marked `BOHCA:` again. If not, delete this folder, the
`[patch.crates-io]` section and `exclude`.
