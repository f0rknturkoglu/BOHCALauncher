-- Playtime that survives a restart. While a game runs, its session keeps the time so far,
-- when it was last seen (Unix seconds) and how long the PC had been awake by then
-- (milliseconds). idle_seconds is the part of duration_seconds without any input.
ALTER TABLE play_sessions ADD COLUMN idle_seconds INTEGER NOT NULL DEFAULT 0;
ALTER TABLE play_sessions ADD COLUMN seen_at INTEGER;
ALTER TABLE play_sessions ADD COLUMN awake_ms INTEGER;
PRAGMA user_version=10;
