-- Historical helper observations keep their scope, provenance and timestamps.
-- A display name is never silently mapped to a native provider account ID.
UPDATE store_accounts SET state='NotConnected',error='Historical helper connection; connect Epic natively to verify the current account.'
 WHERE source='epic' AND connection_mode='legendary';
UPDATE settings SET value=json_remove(value,'$.legendary_path')
 WHERE key='application' AND json_valid(value);
PRAGMA user_version=6;
