ALTER TABLE entitlement_observations RENAME TO old_entitlement_observations;
CREATE TABLE entitlement_observations (
 catalog_id TEXT NOT NULL REFERENCES catalog_entries(id),
 kind TEXT NOT NULL CHECK(kind IN('owned','subscription')),
 account_key TEXT NOT NULL,
 origin TEXT NOT NULL CHECK(origin IN('provider','cached','manual','legacy','helper','native')),
 first_observed INTEGER NOT NULL, last_observed INTEGER NOT NULL,
 PRIMARY KEY(catalog_id,kind,account_key,origin)
);
INSERT INTO entitlement_observations SELECT * FROM old_entitlement_observations;
DROP TABLE old_entitlement_observations;
ALTER TABLE store_accounts ADD COLUMN connection_mode TEXT NOT NULL DEFAULT 'manual';
ALTER TABLE store_accounts ADD COLUMN identity_kind TEXT NOT NULL DEFAULT 'self_declared';
ALTER TABLE store_accounts ADD COLUMN verified_at INTEGER;
ALTER TABLE store_accounts ADD COLUMN complete INTEGER NOT NULL DEFAULT 0 CHECK(complete IN(0,1));
UPDATE store_accounts SET connection_mode='steam_api',identity_kind='provider_id' WHERE source='steam';
PRAGMA user_version=5;
