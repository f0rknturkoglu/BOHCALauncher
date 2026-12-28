-- Achievements belong to a store copy, so they follow it when games are merged or split.
-- `origin` tells where they were read, `stamp` what the source looked like at that time.
-- `language` is the interface language the texts were read for. Additive only.
CREATE TABLE achievement_sets (
    catalog_id TEXT PRIMARY KEY REFERENCES catalog_entries(id),
    origin TEXT NOT NULL,
    language TEXT NOT NULL,
    stamp TEXT NOT NULL,
    read_at INTEGER NOT NULL,
    rarity_at INTEGER,
    unlocked INTEGER NOT NULL,
    total INTEGER NOT NULL
);
CREATE TABLE achievements (
    catalog_id TEXT NOT NULL REFERENCES achievement_sets(catalog_id),
    key TEXT NOT NULL,
    position INTEGER NOT NULL,
    name TEXT NOT NULL,
    description TEXT NOT NULL,
    hidden INTEGER NOT NULL,
    icon TEXT NOT NULL,
    icon_locked TEXT NOT NULL,
    unlocked INTEGER NOT NULL,
    unlocked_at INTEGER,
    rarity REAL,
    PRIMARY KEY(catalog_id,key)
) WITHOUT ROWID;
CREATE INDEX achievements_unlocked ON achievements(unlocked_at DESC) WHERE unlocked=1;
PRAGMA user_version=11;
