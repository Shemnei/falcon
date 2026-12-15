-- The unversioned preview used incompatible timestamps and cursor payloads.
-- Keep local settings and the server epoch.
CREATE TABLE IF NOT EXISTS state (key TEXT PRIMARY KEY, value TEXT NOT NULL);
DELETE FROM state WHERE key IN ('snapshot', 'snapshot_meta', 'sync_jobs');
DROP TABLE IF EXISTS observations;
CREATE TABLE observations (
    id INTEGER PRIMARY KEY, observed_at_seconds INTEGER NOT NULL,
    observed_at_nanos INTEGER NOT NULL, snapshot TEXT NOT NULL
);
