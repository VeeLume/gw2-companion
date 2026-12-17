-- Migration 002: saved crafting plans.
-- A saved plan is planned again each time; what it must remember between plans (pins, the
-- ways it takes, baselines, ticks) is its state, JSON written by gw2-core. It may later
-- belong to a goal, which hands it its demands.

CREATE TABLE IF NOT EXISTS saved_plans (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    demands     TEXT NOT NULL,                -- JSON: [[item id, count], ...]
    position    INTEGER NOT NULL,             -- the player's order: plans share stock in it
    state       TEXT NOT NULL DEFAULT '{}',
    created_at  INTEGER NOT NULL              -- unix seconds
);

-- Each time a saved plan switched ways: what changed, what it saves, what it sells.
CREATE TABLE IF NOT EXISTS saved_plan_changes (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    plan_id     INTEGER NOT NULL REFERENCES saved_plans(id) ON DELETE CASCADE,
    at          INTEGER NOT NULL,             -- unix seconds
    change      TEXT NOT NULL                 -- JSON written by gw2-core
);

CREATE INDEX IF NOT EXISTS idx_saved_plan_changes_plan ON saved_plan_changes(plan_id, at);
