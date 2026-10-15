CREATE TABLE entitlement_observations (
    catalog_id TEXT NOT NULL REFERENCES catalog_entries(id),
    kind TEXT NOT NULL CHECK(kind IN('owned','subscription')),
    account_key TEXT NOT NULL,
    origin TEXT NOT NULL CHECK(origin IN('provider','cached','manual','legacy')),
    first_observed INTEGER NOT NULL, last_observed INTEGER NOT NULL,
    PRIMARY KEY(catalog_id,kind,account_key,origin)
);
INSERT INTO entitlement_observations
SELECT e.catalog_id,e.kind,'unknown',CASE WHEN c.source='amazon' THEN 'cached' ELSE 'legacy' END,
       e.observed_at,e.observed_at
FROM entitlements e JOIN catalog_entries c ON c.id=e.catalog_id WHERE e.active=1;
CREATE TABLE store_accounts (
    source TEXT PRIMARY KEY, account_key TEXT NOT NULL, label TEXT NOT NULL,
    state TEXT NOT NULL, last_sync INTEGER, error TEXT
);
CREATE TABLE catalog_identity (
    catalog_id TEXT NOT NULL REFERENCES catalog_entries(id),
    field TEXT NOT NULL, value TEXT NOT NULL, PRIMARY KEY(catalog_id,field)
);
PRAGMA user_version=4;
