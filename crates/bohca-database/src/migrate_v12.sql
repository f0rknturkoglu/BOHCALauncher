-- What BOHCA downloads, kept so that it goes on after a restart. One row for each store copy.
-- `data` holds the rest as JSON; it never contains the store's temporary addresses. Additive only.
CREATE TABLE downloads (
    id TEXT PRIMARY KEY,
    source TEXT NOT NULL,
    source_id TEXT NOT NULL,
    position INTEGER NOT NULL,
    data TEXT NOT NULL,
    UNIQUE(source,source_id)
);
PRAGMA user_version=12;
