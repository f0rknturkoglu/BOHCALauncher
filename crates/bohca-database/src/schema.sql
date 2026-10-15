CREATE TABLE games (
    id TEXT PRIMARY KEY, title TEXT NOT NULL, normalized_title TEXT NOT NULL,
    favorite INTEGER NOT NULL DEFAULT 0 CHECK(favorite IN(0,1)), created_at INTEGER NOT NULL
);
CREATE INDEX games_title ON games(normalized_title);
CREATE TABLE catalog_entries (
    id TEXT PRIMARY KEY, game_id TEXT NOT NULL REFERENCES games(id),
    source TEXT NOT NULL, source_id TEXT NOT NULL, title TEXT NOT NULL,
    imported_playtime_seconds INTEGER, UNIQUE(source,source_id)
);
CREATE INDEX catalog_game ON catalog_entries(game_id);
CREATE TABLE entitlements (
    catalog_id TEXT NOT NULL REFERENCES catalog_entries(id),
    kind TEXT NOT NULL CHECK(kind IN('owned','subscription')), active INTEGER NOT NULL,
    observed_at INTEGER NOT NULL, PRIMARY KEY(catalog_id,kind)
);
CREATE TABLE installations (
    id TEXT PRIMARY KEY, catalog_id TEXT NOT NULL REFERENCES catalog_entries(id),
    path TEXT NOT NULL, executable TEXT, present INTEGER NOT NULL DEFAULT 1,
    last_seen INTEGER NOT NULL, UNIQUE(catalog_id,path)
);
CREATE INDEX installations_catalog ON installations(catalog_id,present);
CREATE TABLE launch_profiles (
    id TEXT PRIMARY KEY, game_id TEXT NOT NULL REFERENCES games(id),
    catalog_id TEXT REFERENCES catalog_entries(id), label TEXT NOT NULL,
    target_json TEXT NOT NULL, preferred INTEGER NOT NULL DEFAULT 0,
    origin TEXT NOT NULL CHECK(origin IN('source','user')),
    source_available INTEGER NOT NULL DEFAULT 1 CHECK(source_available IN(0,1)),
    UNIQUE(catalog_id,origin)
);
CREATE INDEX profiles_game ON launch_profiles(game_id);
CREATE TABLE external_ids (
    game_id TEXT NOT NULL REFERENCES games(id), provider TEXT NOT NULL, external_id TEXT NOT NULL,
    user_approved INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(game_id,provider)
);
CREATE TABLE metadata_values (
    game_id TEXT NOT NULL REFERENCES games(id), field TEXT NOT NULL, provider TEXT NOT NULL,
    value TEXT NOT NULL, fetched_at INTEGER NOT NULL, PRIMARY KEY(game_id,field,provider)
);
CREATE TABLE user_overrides (
    game_id TEXT NOT NULL REFERENCES games(id), field TEXT NOT NULL, value TEXT NOT NULL,
    locked INTEGER NOT NULL DEFAULT 1, PRIMARY KEY(game_id,field)
);
CREATE TABLE artwork_assets (
    game_id TEXT NOT NULL REFERENCES games(id), kind TEXT NOT NULL,
    provider TEXT NOT NULL, path TEXT NOT NULL, thumbnail TEXT NOT NULL,
    source_url TEXT NOT NULL, selected_at INTEGER NOT NULL, PRIMARY KEY(game_id,kind)
);
CREATE TABLE tags (id TEXT PRIMARY KEY, name TEXT NOT NULL UNIQUE);
CREATE TABLE game_tags (
    game_id TEXT NOT NULL REFERENCES games(id), tag_id TEXT NOT NULL REFERENCES tags(id),
    PRIMARY KEY(game_id,tag_id)
);
CREATE TABLE play_sessions (
    id TEXT PRIMARY KEY, game_id TEXT NOT NULL REFERENCES games(id),
    profile_id TEXT REFERENCES launch_profiles(id), started_at INTEGER NOT NULL,
    ended_at INTEGER, duration_seconds INTEGER,
    state TEXT NOT NULL CHECK(state IN('running','complete','interrupted','untracked'))
);
CREATE UNIQUE INDEX one_running_session ON play_sessions(game_id) WHERE state='running';
CREATE INDEX sessions_game ON play_sessions(game_id,started_at);
CREATE TABLE sync_runs (
    id INTEGER PRIMARY KEY, source TEXT NOT NULL, scope TEXT NOT NULL,
    started_at INTEGER NOT NULL, finished_at INTEGER, state TEXT NOT NULL,
    added INTEGER NOT NULL DEFAULT 0, changed INTEGER NOT NULL DEFAULT 0,
    unavailable INTEGER NOT NULL DEFAULT 0, error TEXT,
    unchanged INTEGER NOT NULL DEFAULT 0, count_version INTEGER NOT NULL DEFAULT 1
);
CREATE TABLE sync_changes (
    run_id INTEGER NOT NULL REFERENCES sync_runs(id), catalog_id TEXT NOT NULL REFERENCES catalog_entries(id),
    change_kind TEXT NOT NULL, UNIQUE(run_id,catalog_id)
);
CREATE TABLE connector_state (
    source TEXT PRIMARY KEY, last_success INTEGER, state TEXT NOT NULL, error TEXT
);
CREATE TABLE jobs (
    id INTEGER PRIMARY KEY, game_id TEXT NOT NULL REFERENCES games(id), provider TEXT NOT NULL,
    state TEXT NOT NULL CHECK(state IN('pending','running','completed','failed','cancelled')),
    attempts INTEGER NOT NULL DEFAULT 0, error TEXT, available_at INTEGER NOT NULL,
    asset_kind TEXT NOT NULL DEFAULT 'grid' CHECK(asset_kind IN('grid','hero','logo','icon')),
    generation INTEGER NOT NULL DEFAULT 0, selected_url TEXT,
    UNIQUE(game_id,provider,asset_kind)
);
CREATE INDEX jobs_due ON jobs(state,available_at);
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE identity_overrides (
    catalog_id TEXT PRIMARY KEY REFERENCES catalog_entries(id), game_id TEXT NOT NULL REFERENCES games(id),
    decided_at INTEGER NOT NULL
);
CREATE TABLE sync_fields (
    id INTEGER PRIMARY KEY, run_id INTEGER NOT NULL REFERENCES sync_runs(id),
    catalog_id TEXT NOT NULL REFERENCES catalog_entries(id), change_kind TEXT NOT NULL,
    field TEXT NOT NULL, previous_value TEXT, current_value TEXT
);
CREATE INDEX sync_fields_run ON sync_fields(run_id,id);
CREATE INDEX sync_fields_catalog_run ON sync_fields(run_id,catalog_id);
CREATE INDEX sync_runs_source_scope ON sync_runs(source,scope,id DESC);
CREATE TABLE identity_decisions (
    left_catalog TEXT NOT NULL REFERENCES catalog_entries(id),
    right_catalog TEXT NOT NULL REFERENCES catalog_entries(id),
    decision TEXT NOT NULL CHECK(decision IN('rejected','later')), decided_at INTEGER NOT NULL,
    CHECK(left_catalog < right_catalog), PRIMARY KEY(left_catalog,right_catalog)
);
