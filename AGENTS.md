# BOHCA Launcher

- Use Rust 2024 and the pinned stable Rust release on `x86_64-pc-windows-msvc`.
- Build a native desktop application with GPUI 0.3.0 (native GPU rendering). No Electron,
  Tauri, React, browser frontend, or JavaScript application runtime. Node and
  Bun are agent-harness tools only, never application/build dependencies.
- Prefer safe Rust and well-maintained dependencies. Do not add unnecessary
  crates or large frameworks. Do not scaffold application architecture during
  environment setup.
- No `unwrap` / `expect` in recoverable runtime paths; propagate contextual
  errors. Never block the UI thread with filesystem, database, or network work.
- Use rust-analyzer for definitions, references, types, implementations, and
  rename. Text matches are not semantic references.
- Use ast-grep (`ast-grep.exe` on Windows) for structural searches and reviewed
  transformations. Use ripgrep for narrow textual searches and fd for discovery.
- Inspect relevant files before editing. Limit searches and output; do not dump
  huge files or all repository matches into context.
- Inspect Git status and preserve existing work. Keep secrets out of logs,
  commits, and configuration. Never replace user authentication or settings.
- Prefer targeted `cargo check`, `cargo fmt --check`, and `cargo clippy`.
  Run appropriate tests; avoid repeated full release builds.
- Default to ordinary Cargo incremental development builds. Use sccache only
  as an explicit experiment with `CARGO_INCREMENTAL=0`; do not combine the two
  and claim a cache benefit.
- UI work may be checked visually: capture only the BOHCA window, running on an
  isolated `--data-dir` copy, and keep captures outside the repository. Do not add
  browser automation or unrelated end-to-end test scaffolding.
- Start with `ROADMAP.md`: where the project stands, what comes next, the owner's rules,
  how to build and test, and how each store works. `README.md` is the guide for users.
  These two are the only documents. Keep them current with every step instead of adding
  new ones.
- Account interoperability may use an explicitly configured, verified upstream
  helper or an isolated BOHCA-owned WebView2 authentication surface. The main
  library/UI stays native GPUI. Never copy launcher client secrets or unrelated
  credential/browser profiles. Read "How each source works" in `ROADMAP.md`.
- Exception explicitly authorized by the user on 2026-10-16: the published Epic
  launcher-compatible OAuth client used by the native 0.4.2 connector. This does
  not authorize copying other client secrets or unrelated user credential profiles.
- Additional authorization on 2026-10-17: use published upstream-compatible
  Microsoft Store/Xbox and Amazon public-client sign-in/inventory flows. The
  same prohibition on copying client secrets or unrelated credential/browser
  profiles applies. `ROADMAP.md` has the implemented scope and limits.
- Exercise real-library acceptance on SQLite online-backup copies with selected
  artwork copied/remapped too; thumbnail repair must not write into production.
