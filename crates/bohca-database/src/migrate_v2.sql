ALTER TABLE jobs RENAME TO jobs_v1;
DROP INDEX jobs_due;
CREATE TABLE jobs (
    id INTEGER PRIMARY KEY, game_id TEXT NOT NULL REFERENCES games(id), provider TEXT NOT NULL,
    state TEXT NOT NULL CHECK(state IN('pending','running','completed','failed','cancelled')),
    attempts INTEGER NOT NULL DEFAULT 0, error TEXT, available_at INTEGER NOT NULL,
    asset_kind TEXT NOT NULL DEFAULT 'grid' CHECK(asset_kind IN('grid','hero','logo','icon')),
    generation INTEGER NOT NULL DEFAULT 0, selected_url TEXT,
    UNIQUE(game_id,provider,asset_kind)
);
INSERT INTO jobs(id,game_id,provider,state,attempts,error,available_at)
SELECT id,game_id,provider,state,attempts,error,available_at FROM jobs_v1;
DROP TABLE jobs_v1;
CREATE INDEX jobs_due ON jobs(state,available_at);
