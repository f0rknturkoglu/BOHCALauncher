# Windows library selection and artwork recovery — 2026-10-17

Directly launching the development EXE as a child of the Microsoft Store Codex
host inherited its package context. Windows redirected the logical library path
into `OpenAI.Codex_2p2nqsd0c76g0/LocalCache/Local/BOHCA/BOHCA/data`.
The redirected database and the normal desktop database both contained 779 games,
but their canonical game IDs differed. The redirected database had 2,098 artwork
records whose files were unavailable, so opening it displayed placeholders.

The normal desktop database contained 2,099 artwork records. Of these, 1,246
originals and 1,247 thumbnails existed before recovery. Opening the current EXE
through the normal desktop Explorer process selected this database correctly and
retained the Intel/DX12 presentation fix. Use `scripts/start-windows.ps1` for this
launch path; do not copy one database over the other.

The normal database was backed up through SQLite's online backup API before
recovery. Recovery preserves its artwork selections, source URLs and paths:

- 474 missing originals were available in isolated local artwork copies, matched
  by the exact selected CDN URL. Their thumbnails use the existing native cache
  repair function and the recorded artwork kind.
- Remaining missing pairs are fetched from their already selected URLs using the
  application's HTTPS-only, host-validated, size-bounded metadata client. This
  needs no API key and does not run new game searches or replace selections.
- Writes use temporary files and no-clobber commits; existing files are retained.
  The recovery helper writes cache files only, not library database rows.

The online backup, input manifest and progress log are retained outside the
repository under `C:/Dev/setup-logs/artwork-recovery-20261017`. The temporary
recovery executable is an administration tool, not an application dependency.
The older redirected library is retained untouched for independent recovery.

Recovery completed with 853/853 pairs repaired and no errors. Final verification
found all 2,099 originals and thumbnails present and no changes to any artwork
database row. The current EXE was restarted through `start-windows.ps1` to discard
its in-memory failed-image cache and reopen the normal desktop library.
