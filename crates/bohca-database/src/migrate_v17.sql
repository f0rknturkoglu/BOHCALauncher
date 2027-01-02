-- What the person noted about single achievements: the ones they are after, and those a store
-- does not tell about although they are unlocked. Kept apart from the lists, which are read anew.
CREATE TABLE IF NOT EXISTS achievement_marks (
    catalog_id TEXT NOT NULL REFERENCES catalog_entries(id),
    key TEXT NOT NULL,
    mark TEXT NOT NULL,
    PRIMARY KEY(catalog_id,key)
) WITHOUT ROWID;
PRAGMA user_version=17;
