# BOHCA 0.6.3 — automatic library care

Missing covers, information, icons and HowLongToBeat completion estimates now
download automatically. General settings independently control ordinary metadata
and completion estimates; both default to enabled. Offline mode and the user's
download pause still stop this work. The bell remains the place to pause, review
failures, choose fields or manually retry a game.

## Automatic metadata

The worker plans small batches, at most 24 new tasks per pass and 12 active tasks
per field. Installed, favourite and recently played games are considered first.
Queue claiming rotates through completion estimates, information, covers, icons,
backgrounds and logos, so an existing artwork backlog cannot starve HLTB.
Tasks already pending or running are reused across direct and fallback providers.
Explicitly cancelled jobs are not silently resumed.
Cancel all also persists the global download pause so automatic planning cannot
start new tasks immediately after cancellation.

Existing real artwork, user locks, descriptions and manual/imported completion
times are preserved. Completed or unavailable fields are revisited after seven
days rather than repeatedly searching on each startup. Saving a replacement
IGDB/SteamGridDB credential permits older failed metadata tasks to be retried.
Rejected credentials affect that provider; they no longer pause every download.

Metadata fallback collects missing fields from multiple real sources and preserves
their provider attribution. Steam/GOG facts are now exposed in the library model.
Legacy generated marketing descriptions and unlocked procedural covers are
recognized by stored provenance and treated as missing; their database rows remain
available until a real replacement is stored. User overrides remain authoritative.
No generic description or generated image is counted as a successful download.

HLTB matches retain their suggested/selected provenance and link to the original
community result. No-match outcomes wait for a later retry or manual correction.
The anonymous website compatibility protocol remains subject to service changes.

## Connection health

At most three health checks run together. Healthy saved connections are checked
every 15 minutes; HLTB's public service check is reused for six hours, and successful
metadata requests refresh relevant verification evidence. Temporary failures use
1, 2, 5, 15 and 30 minute retry intervals. Rejected or incomplete credentials wait
for repair or an explicit retry. Only a successful online response is green Active.

Replacing credentials invalidates in-flight checks and metadata-job verification
results from the old credentials. Offline mode cancels checks. Native account
checks request cancellation after 45 seconds and retain their provider guard until
the worker exits. Interactive login opens only from an explicit reconnect action.
Health cards expose the latest check time and appropriate retry/key repair actions;
temporary network errors do not tell users to sign in again.

## Visual changes

The existing theme palettes are retained, with corrected translucent accent colors,
Segoe UI Semibold headings, consistent page padding, surfaces and control spacing.
Sidebar rows, source cards and completion-estimate cards use fixed alignment.
Game details have clearer section hierarchy and readable panels. A notification
bell is available across all screens, with quieter status-bar copy.

The native renderer, low-power GPU preference, cover virtualization and bounded
image workers remain in place. This update makes no new scrolling FPS claim.

## Verification — 2026-10-20

- `cargo test --workspace`: 131 passed, one existing ignored test.
- After final cancellation and stale-credential fixes,
  `cargo test -p bohca-app -p bohca-database`: 65 passed, one existing ignored test.
  The added regressions cover persistent cancellation and rejection of an old
  credential response after its job has been requeued.
- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`
  and `cargo build -p bohca-app` pass.
- The native offline review exited successfully using a 779-game SQLite backup
  with selected artwork copied/remapped. It loaded on Intel HD Graphics 630/DX12
  and exercised the saved-library views. This is an opening/render-path check,
  not screenshot-based visual acceptance or a displayed-frame benchmark.
- An anonymous live HLTB protocol probe returned six results for Portal 2,
  including its completion estimate. Website compatibility is verified for this
  request, not guaranteed for every title or future protocol change.

The normal library was backed up before enabling automatic metadata/HLTB and
resuming its paused downloads. Existing credentials, artwork selections and
other settings were preserved. Final visual acceptance remains with the user.
