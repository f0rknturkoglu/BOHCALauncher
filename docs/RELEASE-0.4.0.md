# 0.4.0-alpha engineering release — 2026-10-16

This alpha adds selected Epic/GOG inventory snapshots and account scope/provenance
to the native library. **Epic and GOG live login/owned-library APIs remain blocked.**
No real Epic/GOG account inventory was imported or live login claimed. This is a
useful offline fallback, not completion of the live-account product goal.

## Upgrade and recovery

Close older BOHCA windows and retain your old package and a library/artwork backup.
First open upgrades schemas 1/2/3 through additive schema 4, with a consistent
before-schema-4 recovery backup. Versions 1/2 retain their intermediate migration
backups. No tokens enter SQLite. Old backups restore through an upgraded temporary
copy; old JSON v1 imports remain accepted. An older binary cannot open schema 4;
to downgrade, restore an explicit old-schema backup with the older binary.

The development acceptance used READ_ONLY SQLite online backups into isolated
directories. Production migrations/scans were not replayed for testing.
The separate [0.3.1 milestone](RELEASE-0.3.1.md) records stability fixes.

## Supported account observations

In Sources, enter a self-declared label and select an existing JSON export:

- Epic: Legendary `list --json` array. AppName, metadata namespace/catalog ID and
  nested DLC records are validated and preserved. Local manifests now retain
  CatalogNamespace/CatalogItemId too. Conflicting identities reject the entire
  import, rather than associating different products by AppName alone.
- GOG: LGOGDownloader `--list=json` array. Numeric product IDs match registry
  IDs; nested DLCs remain separate. Product IDs normalize leading zeroes.

BOHCA neither installs nor invokes those programs. They are optional export
producers, not application/runtime dependencies. Select library exports only;
credentials files are not an accepted input format. Unused fields (serials,
download URLs, launcher paths) are ignored and never persisted. Import limits:
32 MiB, 100,000 records, four nested content levels, bounded IDs/titles.
The narrow parser is fixture verified; real upstream-user exports remain pending.
Community export formats can change and do not establish current licenses.

Snapshots are always non-authoritative/partial. Empty, malformed, duplicate,
conflicting, cancelled and failed inputs retain the old library. Missing records
never revoke ownership. Existing installations, launch profiles, canonical merges,
rejections, metadata/artwork locks, sessions and pending jobs remain independent.
No automatic enrichment/download is queued after an inventory import.

One account label is active per source. A different label requires explicit
disconnect first; scoped historical positives remain saved. Counts and owned
filters use the active scope; details retain all observed account keys. Reusing
a label for a different real account cannot be detected from an unauthenticated
export: the user must label it correctly. Disconnect leaves cached games visible.
Steam Web API requests now capture the requested SteamID64 and reject silent
scope replacement; forget its inventory scope before changing accounts. Existing
unscoped observations remain historical and are not assigned to a guessed user.

## Authentication limitations

Typed states include NotConnected, Connecting, Connected, Refreshing, Expired,
NeedsUserAction, TemporarilyUnavailable and Unsupported. This build has account
metadata/scope infrastructure, but no Epic/GOG OAuth transport, refresh, revoke,
callback listener or token acquisition. Their native Connect/Live sync/
Reauthenticate controls remain disabled with an actionable reason. Imported or
stored values cannot turn them into a verified Connected state.

Existing API credentials remain in Windows Credential Manager. No new Epic/GOG
credentials are requested in chat/settings, no copied OAuth client secrets are
embedded, and no launcher authentication databases/browser cookies are read.
To unblock live work, obtain provider authorization for a BOHCA-owned client
with full-library scope and supported redirect/refresh/revocation contracts.
Ordinary account sign-in or registering a game-scoped SDK client is insufficient
evidence of that grant. See [protocol findings](CONNECTORS.md).

## Library experience

Steam/Epic/GOG positive-ownership, Amazon-cache, owned-uninstalled, subscription
observation and indexed duplicate-candidate views coexist with existing saved
views/tags/favorites. Details show installed paths, provenance, observation age,
account scope and product/content IDs. DLC/demo/bundle evidence reduces identity
confidence; similarity never merges automatically. No valid profile means no
Launch button. Store URI profiles also require their source copy to be observed
installed; ownership alone cannot offer Play. Explicit Open Store opens an allowlisted provider home page; it
does not install or launch a game. No subscription inventory service is claimed.

## Validation and packages

See [current measurements](PERFORMANCE-0.4.0-alpha.md) and implementation status
for actual checks, counts and limitations. Portable EXE/ZIP and Inno Setup x64
installer are produced locally under dist; old artifacts are retained. Packages
are unsigned. No GitHub push, tag or release is authorized in this operation.
Clean-machine installation and high-refresh presentation remain unverified.
