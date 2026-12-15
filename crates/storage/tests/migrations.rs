use falcon_core::{metrics::Filters, model::*};
use falcon_storage::{SCHEMA_VERSION, Store, schema_version};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::path::PathBuf;

fn workspace(sql: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("falcon.sqlite");
    Connection::open(&path).unwrap().execute_batch(sql).unwrap();
    (dir, path)
}

// Freeze the old DDL independently of the migration under test.
const V1: &str = r#"
    PRAGMA user_version=1;
    CREATE TABLE state (key TEXT PRIMARY KEY, value TEXT NOT NULL);
    CREATE TABLE observations (
        id INTEGER PRIMARY KEY, observed_at_seconds INTEGER NOT NULL,
        observed_at_nanos INTEGER NOT NULL, snapshot TEXT NOT NULL
    );
    CREATE INDEX observations_time ON observations(observed_at_seconds,observed_at_nanos,id);
    INSERT INTO state VALUES
        ('config','{"repositories":["org/api"]}'), ('state_epoch','18'), ('demo_mode','true'),
        ('preferences','{"views":{"Daily":{"text":"status:Review","view":"List"}},"default_view":"Daily"}'),
        ('sync_jobs','[{"scope":"org/api","github":{"cursor":{"page":2}}},{"scope":"OPS"}]');
"#;

#[test]
fn ownership_is_required_before_migration_but_not_for_schema_inspection() {
    let (_dir, path) = workspace(V1);
    let lock = std::fs::File::create(path.with_added_extension("lock")).unwrap();
    lock.try_lock().unwrap();
    let before = std::fs::read(&path).unwrap();
    let err = Store::open(&path).err().unwrap();
    assert!(format!("{err:#}").contains("already in use"));
    assert_eq!(schema_version(&path).unwrap(), 1);
    assert_eq!(std::fs::read(&path).unwrap(), before);
    drop(lock);
    let mut store = Store::open(&path).unwrap();
    assert_eq!(schema_version(&path).unwrap(), SCHEMA_VERSION);
    assert_eq!(store.next_state_epoch().unwrap(), 19);
}

#[test]
fn upgrades_v1_history_and_preserves_a_newer_split_checkpoint() {
    let (_dir, path) = workspace(V1);
    let db = Connection::open(&path).unwrap();
    db.execute_batch(r#"
        CREATE TABLE cache_records (
            kind TEXT NOT NULL, scope TEXT NOT NULL, id TEXT NOT NULL,
            position INTEGER NOT NULL, value TEXT NOT NULL, PRIMARY KEY(kind,scope,id)
        );
        CREATE INDEX cache_scope ON cache_records(scope,kind,position);
        CREATE TABLE github_responses (path TEXT PRIMARY KEY, etag TEXT, value TEXT NOT NULL);
        INSERT INTO github_responses VALUES ('/api','tag','{"cached":1}');
        INSERT INTO state VALUES ('snapshot_meta','{"synced_at":"latest","items":[],"edges":[],"repositories":[],"errors":[]}');
    "#).unwrap();
    let mut repo = Repository {
        name: "org/api".into(),
        ..Default::default()
    };
    db.execute(
        "INSERT INTO cache_records VALUES ('repository','org/api','org/api',0,?)",
        [serde_json::to_string(&repo).unwrap()],
    )
    .unwrap();
    let release = Release {
        tag: "latest".into(),
        ..Default::default()
    };
    db.execute(
        "INSERT INTO cache_records VALUES ('release','org/api','latest',0,?)",
        [serde_json::to_string(&release).unwrap()],
    )
    .unwrap();
    repo.releases.value.push(release);
    for (nanos, tag) in [(2, "first"), (1, "second")] {
        repo.releases.value[0].tag = tag.into();
        let snapshot = json!({
            "synced_at": tag, "items": [], "edges": [], "repositories": [&repo],
            "errors": ["GitHub org/api: failed: unavailable. Cached records retained; stale."]
        });
        db.execute(
            "INSERT INTO observations VALUES (NULL, 1704067200, ?, ?)",
            params![nanos, snapshot.to_string()],
        )
        .unwrap();
    }
    drop(db);

    let mut store = Store::open(&path).unwrap();
    store.check().unwrap();
    assert!(store.demo_mode().unwrap());
    assert_eq!(store.next_state_epoch().unwrap(), 19);
    let prefs = store.preferences().unwrap();
    let view = &prefs.views[prefs.default_view.as_ref().unwrap()];
    assert_eq!(view.path, "/work");
    assert_eq!(view.filter.as_ref().unwrap().text, "status:Review");
    let jobs = store.load_jobs::<Value>().unwrap();
    assert_eq!(jobs[0]["github"]["cursor"]["page"], 2);
    assert_eq!(jobs[1]["scope"], "OPS");
    let current = store.current().unwrap();
    assert_eq!(current.synced_at, "latest");
    assert_eq!(current.repositories[0].releases.value[0].tag, "latest");
    let reader = store.history_reader().unwrap();
    let cache = store.github_cache().unwrap();
    assert_eq!(
        cache.get("/api").unwrap(),
        Some((Some("tag".into()), json!({"cached":1})))
    );
    cache.put("/api", None, &json!(2)).unwrap();
    store
        .commit_observation(
            &Observation {
                observed_at: "2024-01-01T01:00:00Z".parse().unwrap(),
                snapshot: current,
            },
            &jobs,
        )
        .unwrap();
    let range = Filters {
        start: "2024-01-01".into(),
        end: "2024-01-01".into(),
        ..Default::default()
    }
    .range()
    .unwrap();
    let history = reader.observations(&range).unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].observed_at.timestamp_subsec_nanos(), 1);
    assert_eq!(
        history[0].snapshot.repositories[0].releases.value[0].tag,
        "second"
    );
    assert_eq!(
        history[1].snapshot.repositories[0].releases.value[0].tag,
        "first"
    );
    assert_eq!(
        history[1].snapshot.errors[0],
        ScopeFailure {
            source: Source::GitHub,
            scope: "org/api".into(),
            message: "failed: unavailable".into(),
        }
    );
    drop(cache);
    drop(store);
    let reopened = Store::open(&path).unwrap();
    assert_eq!(reopened.preferences().unwrap(), prefs);
    assert_eq!(
        reopened.github_cache().unwrap().get("/api").unwrap(),
        Some((None, json!(2)))
    );
    let history = reopened.observations(&range).unwrap();
    assert_eq!(history.len(), 3);
    assert_eq!(
        history[2].snapshot.repositories[0].releases.value[0].tag,
        "latest"
    );
}

#[test]
fn late_failure_rolls_back_schema_data_and_version_then_retries() {
    let (_dir, path) = workspace(V1);
    let db = Connection::open(&path).unwrap();
    db.execute_batch(r#"
        INSERT INTO state VALUES ('snapshot','{"synced_at":"whole","items":[],"edges":[],"repositories":[],"errors":[]}');
        CREATE TRIGGER reject_view BEFORE UPDATE ON state WHEN NEW.key='preferences'
        BEGIN SELECT RAISE(ABORT,'view conversion failed'); END;
    "#).unwrap();
    let before = std::fs::read(&path).unwrap();
    assert_eq!(schema_version(&path).unwrap(), 1);
    assert_eq!(std::fs::read(&path).unwrap(), before);
    let err = Store::open(&path).err().unwrap();
    assert!(format!("{err:#}").contains("view conversion failed"));
    assert_eq!(
        db.pragma_query_value(None, "user_version", |r| r.get::<_, i32>(0))
            .unwrap(),
        1
    );
    assert!(db.column_exists(None, "observations", "snapshot").unwrap());
    assert!(!db.table_exists(None, "versions").unwrap());
    db.execute_batch("DROP TRIGGER reject_view").unwrap();
    drop(db);
    let store = Store::open(&path).unwrap();
    assert_eq!(store.load_snapshot().unwrap().synced_at, "whole");
    assert_eq!(store.load_jobs::<Value>().unwrap().len(), 2);
}

#[test]
fn v2_keeps_existing_evidence_and_modern_views() {
    let (_dir, path) = workspace("");
    let mut store = Store::open(&path).unwrap();
    let prefs = serde_json::from_value(json!({"views":{
        "Review": {"path":"/metrics", "params":{"dimension":"Reviews"}, "filter":null}
    }}))
    .unwrap();
    store.save_preferences(&prefs).unwrap();
    store
        .checkpoint(
            &Snapshot {
                synced_at: "retained".into(),
                ..Default::default()
            },
            &[3, 5],
        )
        .unwrap();
    drop(store);
    let db = Connection::open(&path).unwrap();
    db.execute_batch("PRAGMA application_id=0; PRAGMA user_version=2;")
        .unwrap();
    let store = Store::open(&path).unwrap();
    assert_eq!(store.load_snapshot().unwrap().synced_at, "retained");
    assert_eq!(store.load_jobs::<usize>().unwrap(), [3, 5]);
    assert_eq!(store.preferences().unwrap(), prefs);
    assert_eq!(
        db.pragma_query_value(None, "user_version", |r| r.get::<_, i32>(0))
            .unwrap(),
        SCHEMA_VERSION
    );
    assert_eq!(
        db.pragma_query_value(None, "application_id", |r| r.get::<_, i32>(0))
            .unwrap(),
        i32::from_be_bytes(*b"FALC")
    );
}

#[test]
fn unrelated_sqlite_files_are_not_adopted() {
    for sql in [
        "CREATE TABLE observations (value TEXT)",
        "PRAGMA application_id=1234",
        "PRAGMA user_version=-1",
    ] {
        let (_dir, path) = workspace(sql);
        let before = std::fs::read(&path).unwrap();
        assert!(Store::open(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
}

#[test]
fn missing_tracking_trigger_prevents_writes_instead_of_silently_losing_history() {
    let (_dir, path) = workspace("");
    drop(Store::open(&path).unwrap());
    let db = Connection::open(&path).unwrap();
    db.execute_batch("DROP TRIGGER dirty_update").unwrap();
    let err = Store::open(&path).err().unwrap();
    assert!(format!("{err:#}").contains("Missing evidence tracking triggers"));
}
