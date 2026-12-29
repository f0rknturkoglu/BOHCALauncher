-- What this PC and the person's other PCs know about the library, for sharing it through a
-- folder. `applied` tells whether the library shows the value; only then is a difference
-- something the person changed. A row with an empty field says that the copy was looked at.
CREATE TABLE pc_values (
    copy TEXT NOT NULL,
    field TEXT NOT NULL,
    value TEXT,
    stamp INTEGER NOT NULL,
    pc TEXT NOT NULL,
    applied INTEGER NOT NULL CHECK(applied IN(0,1)),
    PRIMARY KEY(copy,field)
) WITHOUT ROWID;
-- Playtime from other PCs of games that are not in this library yet.
CREATE TABLE pc_sessions (id TEXT PRIMARY KEY, data TEXT NOT NULL) WITHOUT ROWID;
PRAGMA user_version=13;
