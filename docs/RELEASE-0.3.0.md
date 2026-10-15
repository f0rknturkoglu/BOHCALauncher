# Upgrading to 0.3.0-alpha

Close older BOHCA windows before opening the same library with this build.
Keep the 0.2 package and export/backup your library first. The first 0.3 open
creates a consistent before-schema-3 recovery backup beside the database,
then migrates schema 2 to 3. Schema 1 upgrade/restore is still supported.
Credentials stay in the current user's Windows Credential Manager.

New history uses actual added/updated/unchanged/unavailable counts and paged
field changes. Older observed counters stay labeled legacy. Large local
removal proposals are held for explicit review of a fresh scan.

Amazon local discovery and its separate cached-account import do not launch,
download or install games. Cached account data may be stale; no Amazon login,
secure authentication data or live server API is involved. Add a manual EXE
profile when an Amazon game is installed and its executable is known.

Health adds evidence-based cross-store suggestions, explicit merge confirmation,
rejection, deferral and reconsideration. Canonical IDs/source profiles and user
data survive using the existing manual merge/split model. Nothing is auto-merged.

Schema 3 is intentionally rejected by 0.2. To return to 0.2, use a pre-upgrade
backup in a separate data directory; do not overwrite the current v3 library.
Portable ZIP/installer files have distinct versioned names. Old 0.1/0.2
artifacts are retained. This remains an unsigned alpha, not complete v1.0.
