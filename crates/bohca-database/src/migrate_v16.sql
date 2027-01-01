-- How smoothly a session ran. Not part of exports: it belongs to this PC.
CREATE TABLE IF NOT EXISTS frame_rates (
    session_id TEXT PRIMARY KEY REFERENCES play_sessions(id) ON DELETE CASCADE,
    average REAL NOT NULL,
    low REAL NOT NULL,
    seconds INTEGER NOT NULL
);
PRAGMA user_version=16;
