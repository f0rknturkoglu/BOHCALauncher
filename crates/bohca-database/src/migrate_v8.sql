-- Community completion-time estimates, kept separate from BOHCA-tracked
-- play_sessions. Values are only ever stored from an explicit user entry, a
-- user-confirmed provider match or an imported library export. Additive only.
CREATE TABLE completion_times (
    game_id TEXT NOT NULL REFERENCES games(id),
    style TEXT NOT NULL CHECK(style IN('main_story','main_extra','completionist','all_styles')),
    seconds INTEGER NOT NULL CHECK(seconds>=0),
    source TEXT NOT NULL CHECK(source IN('hltb','manual','import')),
    source_url TEXT,
    confidence TEXT NOT NULL CHECK(confidence IN('confirmed','manual','unverified')),
    provided_by TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY(game_id,style)
);
PRAGMA user_version=8;
