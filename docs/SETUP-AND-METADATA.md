# Setup and whole-library metadata

Settings opens on Setup. Eleven optional steps guide the user through appearance
and Store region, Steam/Epic/GOG/Xbox/Amazon connections, SteamGridDB artwork keys,
IGDB Client ID and access token, Steam Web API inventory, local discovery and finish.
Progress survives restart. Back, skip and a step picker let users return later.
Keys are entered into explicit per-integration fields and saved only in Windows
Credential Manager. Provider instruction links open in the user's browser.
Each key card includes a named provider button, a visible URL, Copy link and
short numbered instructions. The same help appears under Metadata & keys.
The native eframe `links` feature is enabled so both provider buttons and URL
labels launch the default browser; clipboard support handles Copy link.
The user confirmed browser opening after this feature was enabled on 2026-10-17.
SteamGridDB links directly to Profile / Preferences / API; Twitch application
registration and app-token instructions are separate, and Steam explains the
key page plus public Game details requirement. BOHCA does not accept a Twitch
Client Secret in place of an access token.

The home library has a Download missing metadata action for the complete library,
independent of the current search/filter. Existing provider IDs and Steam app IDs
are used directly. Other titles are searched in the configured providers and only
a unique full-title match (case/whitespace normalization) is accepted automatically.
Editions/remasters are not stripped from the title. Ambiguous results require review.
An automatic match never replaces an existing provider ID or marks itself as a
user-approved choice. A title edit while a search is pending invalidates that result.

Missing artwork is queued per kind; existing usable files, active jobs and locked
artwork are skipped. Existing structured metadata is retained. User overrides take
priority when metadata arrives. Network requests run off the UI thread under the
existing two-request limit and provider throttling/backoff. The queue supports pause,
retry and cancel; cancelling also discards pending automatic match work. Going offline
discards the match plan and pauses network jobs. Keys are required only for providers
the user enables. Authentication failures are visible and do not alter the library.

The native UI uses installed Segoe UI with bold headings/buttons, larger body text
and touch-friendly controls, a scrollable collection sidebar and grouped settings.
No Apple font files are bundled. Account logos and the application ICO remain local
assets. Whole-library progress now reports missing artwork/information counts
alongside job states, and the redesigned game page plus completion-time storage
and Playnite migration are delivered in 0.5.0 (see RELEASE-0.5.0.md).
