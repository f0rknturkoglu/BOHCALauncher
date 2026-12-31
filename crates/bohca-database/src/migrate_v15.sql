-- What the bell keeps. Not part of exports: it belongs to this PC.
CREATE TABLE IF NOT EXISTS notices (
    id INTEGER PRIMARY KEY,
    kind TEXT NOT NULL,
    text TEXT NOT NULL,
    game_id TEXT REFERENCES games(id) ON DELETE SET NULL,
    key TEXT UNIQUE,
    at INTEGER NOT NULL,
    read INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS notices_game ON notices(game_id);
PRAGMA user_version=15;
