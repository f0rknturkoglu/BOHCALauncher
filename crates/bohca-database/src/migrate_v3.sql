-- Preserve the v0.2 summary rows and their original observed-count meaning.
ALTER TABLE sync_runs ADD COLUMN unchanged INTEGER NOT NULL DEFAULT 0;
ALTER TABLE sync_runs ADD COLUMN count_version INTEGER NOT NULL DEFAULT 1;
ALTER TABLE launch_profiles ADD COLUMN source_available INTEGER NOT NULL DEFAULT 1 CHECK(source_available IN(0,1));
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
