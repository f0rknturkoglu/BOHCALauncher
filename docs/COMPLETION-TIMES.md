# Completion times (HowLongToBeat)

Completion estimates remain separate from BOHCA-tracked playtime. The existing
schema-8 model, retained in schema 9, stores Main Story, Main + Extras,
Completionist and All Styles by `(game_id, style)`, with seconds, source URL,
source, confidence, author and update time.

## Native lookup

Missing estimates are downloaded automatically when **Automatically download
HowLongToBeat estimates** is enabled under **Settings → General → Automatic library
care**; it is enabled by default. The bell shows progress and pause/retry controls. **Download estimates**
also queues a lookup manually, while **Search / change match** selects a result.
Offline mode and paused downloads stop automatic planning and requests.

The bounded native lookup follows the anonymous website search protocol,
including a short-lived in-memory search token. This is website compatibility
rather than a supported official developer
API guarantee. No account login, user cookies or playtime/status uploads are used.
The request implementation was informed by the MIT-licensed Playnite plugin at
`809c1890b0ce27942fd92c9b50ae7e38a8c89e30`.

The best suitable title match supplies only positive returned metrics. Missing
or zero values are not turned into zero-hour estimates. Downloaded associations
are labelled **suggested match** (`unverified`); **Search / change match** lets
the user select a result, marking it **selected match** (`confirmed`). Source
links remain visible. A recent download is reused for seven days; explicit search
can select fresher data sooner. The website link and manual editor remain usable
when the remote endpoint changes or is unavailable.

## Preservation

Manual (`manual`) and imported (`import`) estimates are never overwritten by a
provider download. HLTB entries can be refreshed explicitly; a multi-style apply
is transactional and rolls back on invalid values. Queued requests obey existing
pause/cancel/offline handling and job generation checks. No metadata association
merges ownership or changes source product IDs.

See [metadata and connection health](METADATA-AND-CONNECTION-HEALTH.md) for source
references, public protocol verification and acceptance limits.
