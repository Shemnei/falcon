ALTER TABLE observations RENAME TO old_observations;
DROP INDEX IF EXISTS observations_time;

CREATE TABLE IF NOT EXISTS github_responses (path TEXT PRIMARY KEY, etag TEXT, value TEXT NOT NULL);
CREATE TABLE sync_jobs (position INTEGER PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE cache_records (
    kind TEXT NOT NULL, position INTEGER NOT NULL, id TEXT NOT NULL, value TEXT NOT NULL,
    PRIMARY KEY(kind, position), UNIQUE(kind, id)
);
CREATE TABLE dirty (
    kind TEXT NOT NULL, position INTEGER NOT NULL, PRIMARY KEY(kind, position)
) WITHOUT ROWID;
CREATE TRIGGER dirty_insert AFTER INSERT ON cache_records BEGIN
    INSERT INTO dirty VALUES (NEW.kind, NEW.position) ON CONFLICT DO NOTHING;
END;
CREATE TRIGGER dirty_delete AFTER DELETE ON cache_records BEGIN
    INSERT INTO dirty VALUES (OLD.kind, OLD.position) ON CONFLICT DO NOTHING;
END;
CREATE TRIGGER dirty_update AFTER UPDATE ON cache_records BEGIN
    INSERT INTO dirty VALUES (NEW.kind, NEW.position) ON CONFLICT DO NOTHING;
END;
CREATE TABLE observations (
    id INTEGER PRIMARY KEY, observed_at_seconds INTEGER NOT NULL,
    observed_at_nanos INTEGER NOT NULL, metadata TEXT NOT NULL
);
CREATE INDEX observations_time ON observations(observed_at_seconds,observed_at_nanos,id);
-- Validity follows commit sequence, independently of wall-clock order or ties.
CREATE TABLE versions (
    kind TEXT NOT NULL, position INTEGER NOT NULL, since INTEGER NOT NULL,
    until INTEGER, value TEXT NOT NULL, PRIMARY KEY(kind, position, since)
);
CREATE UNIQUE INDEX live_version ON versions(kind,position) WHERE until IS NULL;
CREATE INDEX version_end ON versions(until,since);
