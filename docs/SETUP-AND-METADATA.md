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

Automatic library care is enabled by default for missing metadata and HLTB.
General settings can disable either independently. Work runs in small background
batches and respects offline mode, paused downloads, user locks and cancellations.
New games enter the next planning pass. No-match outcomes wait seven days or an
explicit retry; replacing metadata credentials permits earlier failures to retry.

The notification bell opens a field-aware metadata manager for the current
filtered library view. Choose covers, descriptions/information and icons first;
backgrounds, logos and HowLongToBeat can also be requested explicitly. Missing items can be inspected
per game, with Retry / Fill missing and Edit match actions. The queue interleaves
cover/information/icon work rather than leaving every description behind all
artwork. Existing source IDs or the best suitable provider title match are used;
metadata matching never merges game ownership. The advanced exact-only matcher
remains available separately.

Usable assets, active work and user locks/overrides are preserved. Covers can
fall back from SteamGridDB to Steam and IGDB; descriptions use IGDB, Steam and
GOG; GOG also supplies verified product icons/backgrounds. Missing files and
missing text remain visible until resolved. Keys are stored securely, then
checked online: only successful verification displays green Active. Startup and
periodic checks refresh BOHCA sessions where supported and report failures in
the bell; no inventory is silently replaced by these probes. Offline mode pauses
provider work. See [metadata and connection health](METADATA-AND-CONNECTION-HEALTH.md)
for source order, HLTB caching, matching provenance and limits.

The native UI uses installed Segoe UI with bold headings/buttons, larger body text
and touch-friendly controls, a scrollable collection sidebar and grouped settings.
No Apple font files are bundled. Account logos and the application ICO remain local
assets. Whole-library progress now reports missing artwork/information counts
alongside job states, and the redesigned game page plus completion-time storage
and Playnite migration are delivered in 0.5.0 (see RELEASE-0.5.0.md).
