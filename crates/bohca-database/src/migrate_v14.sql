-- Games the person would like to have. `data` holds everything as JSON, with the last prices.
CREATE TABLE IF NOT EXISTS wishes (
    id TEXT PRIMARY KEY,
    data TEXT NOT NULL
) WITHOUT ROWID;
PRAGMA user_version=14;
