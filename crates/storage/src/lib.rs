use anyhow::{Context, Result};
use falcon_core::{metrics, model, settings};
use model::Snapshot;
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    fs::{File, TryLockError},
    path::Path,
    sync::Arc,
};

mod evidence;
mod migrations;
mod state;

pub const SCHEMA_VERSION: i32 = migrations::VERSION;

/// Inspect the schema without creating a workspace or running migrations.
pub fn schema_version(path: &Path) -> Result<i32> {
    let mut db = connect(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let tx = db.transaction()?;
    migrations::version(&tx)
}

fn connect(path: &Path, flags: OpenFlags) -> Result<Connection> {
    let db = Connection::open_with_flags(path, flags)
        .with_context(|| format!("Opening {}", path.display()))?;
    db.busy_timeout(std::time::Duration::from_secs(5))?;
    db.pragma_update(None, "foreign_keys", true)?;
    Ok(db)
}

// SQLite serializes transactions, but the writer's baseline lives between them.
// Lock a separate, stable file so SQLite's own locks and readers are independent.
// Never unlink it: another opener could lock a different inode at the same path.
fn lock_workspace(path: &Path) -> Result<Arc<File>> {
    let database = match path.metadata() {
        Ok(_metadata) => {
            // Hard links give the same database different lock and WAL paths.
            #[cfg(unix)]
            anyhow::ensure!(
                std::os::unix::fs::MetadataExt::nlink(&_metadata) == 1,
                "Cannot write a hard-linked workspace"
            );
            path.canonicalize()?
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && !path.is_symlink() => path.to_owned(),
        Err(e) => return Err(e.into()),
    };
    let lock = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(database.with_added_extension("lock"))?;
    match lock.try_lock() {
        Ok(()) => Ok(Arc::new(lock)),
        Err(TryLockError::WouldBlock) => anyhow::bail!(
            "Workspace {} is already in use. Stop the other Falcon process or choose another FALCON_DATA_DIR.",
            database.display()
        ),
        Err(TryLockError::Error(e)) => Err(e.into()),
    }
}

// Positions are stable between queue/settings commits. A completion batch can
// update just its cursors, including large frozen comparisons and seen-ID lists.
fn write_jobs<T: Serialize>(
    tx: &rusqlite::Transaction<'_>,
    jobs: &[T],
    changed: Option<&[usize]>,
) -> Result<()> {
    let mut write = tx.prepare_cached(
        "INSERT INTO sync_jobs(position,value) VALUES (?,?)
        ON CONFLICT(position) DO UPDATE SET value=excluded.value WHERE value<>excluded.value",
    )?;
    let mut update = |n: usize| -> Result<()> {
        write.execute(params![n as i64, serde_json::to_string(&jobs[n])?])?;
        Ok(())
    };
    if let Some(positions) = changed {
        for &n in positions {
            update(n)?;
        }
    } else {
        tx.execute(
            "DELETE FROM sync_jobs WHERE position>=?",
            [jobs.len() as i64],
        )?;
        for n in 0..jobs.len() {
            update(n)?;
        }
    }
    Ok(())
}

pub struct Store {
    db: Connection,
    // Drop after the connection, including when a secondary writer outlives us.
    owner: Option<Arc<File>>,
    baseline: Option<Snapshot>,
    history_revision: u64,
}

impl Store {
    /// Process-local generation. Cache-only checkpoints never invalidate history.
    pub fn history_revision(&self) -> u64 {
        self.history_revision
    }

    pub fn path(&self) -> &str {
        self.db.path().unwrap_or("in-memory database")
    }

    pub fn apply_settings(
        &mut self,
        draft: &crate::settings::SettingsDraft,
        snapshot: &crate::model::Snapshot,
        jobs: &[impl Serialize],
    ) -> Result<crate::model::Snapshot> {
        draft.validate()?;
        let snapshot = draft.scoped_snapshot(snapshot);
        self.ensure_baseline()?;
        let transaction = self.db.transaction()?;
        evidence::write(&transaction, self.baseline.as_ref().unwrap(), &snapshot)?;
        write_jobs(&transaction, jobs, None)?;
        state::write(&transaction, "config", &draft.config)?;
        state::write(&transaction, "preferences", &draft.preferences)?;
        transaction.commit()?;
        self.baseline = Some(snapshot.clone());
        Ok(snapshot)
    }

    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let owner = if path == Path::new(":memory:") {
            None
        } else {
            Some(lock_workspace(path).with_context(|| format!("Locking {}", path.display()))?)
        };
        let mut connection = connect(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE,
        )?;
        migrations::migrate(&mut connection)
            .with_context(|| format!("Opening workspace {}", path.display()))?;
        // Journal mode persists in the file. Only change it after accepting the schema.
        let mode: String =
            connection.pragma_update_and_check(None, "journal_mode", "WAL", |r| r.get(0))?;
        anyhow::ensure!(
            mode == "wal" || mode == "memory",
            "Could not enable SQLite WAL: {mode}"
        );
        Ok(Self {
            db: connection,
            owner,
            baseline: None,
            history_revision: 0,
        })
    }

    pub fn check(&self) -> Result<()> {
        let result: String = self
            .db
            .pragma_query_value(None, "quick_check", |r| r.get(0))?;
        anyhow::ensure!(result == "ok", "SQLite quick_check: {result}");
        settings::SettingsDraft {
            config: self.config()?,
            preferences: self.preferences()?,
        }
        .validate()?;
        self.load_snapshot()?;
        Ok(())
    }

    pub fn load_jobs<T: DeserializeOwned>(&self) -> Result<Vec<T>> {
        let mut stmt = self
            .db
            .prepare("SELECT position,value FROM sync_jobs ORDER BY position")?;
        let mut rows = stmt.query([])?;
        let mut jobs = Vec::new();
        while let Some(row) = rows.next()? {
            anyhow::ensure!(
                row.get::<_, i64>(0)? == jobs.len() as i64,
                "Missing sync job"
            );
            jobs.push(
                serde_json::from_str(row.get_ref(1)?.as_str()?)
                    .with_context(|| format!("Reading sync job {}", jobs.len()))?,
            );
        }
        Ok(jobs)
    }

    pub fn save_jobs(&self, jobs: &[impl Serialize]) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        write_jobs(&tx, jobs, None)?;
        tx.commit()?;
        Ok(())
    }

    fn ensure_baseline(&mut self) -> Result<()> {
        if self.baseline.is_none() {
            self.baseline = Some(self.load_snapshot()?);
        }
        Ok(())
    }

    pub fn current(&mut self) -> Result<Snapshot> {
        self.ensure_baseline()?;
        Ok(self.baseline.as_ref().unwrap().clone())
    }

    pub fn load_snapshot(&self) -> Result<Snapshot> {
        let mut snapshot = Snapshot::default();
        if let Some(meta) = state::read::<evidence::Metadata>(&self.db, "snapshot_meta")? {
            snapshot.synced_at = meta.synced_at;
            snapshot.errors = meta.errors;
        }
        evidence::load(&self.db, &mut snapshot)?;
        Ok(snapshot)
    }

    pub fn github_cache(&self) -> Result<GitHubCache> {
        Ok(GitHubCache {
            db: self.secondary(OpenFlags::SQLITE_OPEN_READ_WRITE)?,
            _owner: self.owner.clone(),
        })
    }

    fn secondary(&self, flags: OpenFlags) -> Result<Connection> {
        let path = self
            .db
            .path()
            .filter(|p| !p.is_empty())
            .context("A file-backed workspace is required")?;
        let db = connect(Path::new(path), flags)?;
        migrations::require_current(&db)?;
        Ok(db)
    }

    pub fn commit_observation(
        &mut self,
        observation: &model::Observation,
        jobs: &[impl Serialize],
    ) -> Result<()> {
        self.commit(
            &observation.snapshot,
            jobs,
            None,
            Some(observation.observed_at),
        )
    }

    pub fn checkpoint(&mut self, snapshot: &Snapshot, jobs: &[impl Serialize]) -> Result<()> {
        self.commit(snapshot, jobs, None, None)
    }

    pub fn checkpoint_batch(
        &mut self,
        snapshot: &Snapshot,
        jobs: &[impl Serialize],
        changed: &[usize],
    ) -> Result<()> {
        self.commit(snapshot, jobs, Some(changed), None)
    }

    fn commit(
        &mut self,
        snapshot: &Snapshot,
        jobs: &[impl Serialize],
        changed: Option<&[usize]>,
        at: Option<chrono::DateTime<chrono::Utc>>,
    ) -> Result<()> {
        self.ensure_baseline()?;
        let tx = self.db.transaction()?;
        evidence::write(&tx, self.baseline.as_ref().unwrap(), snapshot)?;
        write_jobs(&tx, jobs, changed)?;
        if let Some(at) = at {
            evidence::observe(&tx, at)?;
        }
        tx.commit()?;
        self.baseline = Some(snapshot.clone());
        self.history_revision += u64::from(at.is_some());
        Ok(())
    }

    pub fn observations(&self, range: &metrics::DateRange) -> Result<Vec<model::Observation>> {
        evidence::history(&self.db, range)
    }

    /// Pin the WAL read snapshot while the writer still owns the matching baseline.
    pub fn history_reader(&mut self) -> Result<HistoryReader> {
        let db = self.secondary(OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        db.execute_batch("BEGIN; SELECT max(id) FROM observations;")?;
        Ok(HistoryReader(db, self.current()?))
    }
}

/// A separate writer for conditional responses, without workspace mutation APIs.
pub struct GitHubCache {
    db: Connection,
    _owner: Option<Arc<File>>,
}

impl GitHubCache {
    pub fn get(&self, path: &str) -> Result<Option<(Option<String>, serde_json::Value)>> {
        let row: Option<(Option<String>, String)> = self
            .db
            .query_row(
                "SELECT etag,value FROM github_responses WHERE path=?1",
                [path],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        row.map(|(etag, value)| Ok((etag, serde_json::from_str(&value)?)))
            .transpose()
    }

    pub fn put(&self, path: &str, etag: Option<&str>, value: &serde_json::Value) -> Result<()> {
        self.db.execute(
            "INSERT INTO github_responses(path,etag,value) VALUES (?1,?2,?3)
             ON CONFLICT(path) DO UPDATE SET etag=excluded.etag,value=excluded.value",
            params![path, etag, serde_json::to_string(value)?],
        )?;
        Ok(())
    }
}

pub struct HistoryReader(Connection, Snapshot);
impl HistoryReader {
    pub fn observations(self, range: &metrics::DateRange) -> Result<Vec<model::Observation>> {
        evidence::replay(&self.0, range, self.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{model::*, settings::SettingsDraft};

    #[test]
    fn ownership_follows_the_last_writer_but_not_pinned_history() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("falcon.sqlite");
        let mut store = Store::open(&path).unwrap();
        let reader = store.history_reader().unwrap();
        let cache = store.github_cache().unwrap();
        drop(store);
        assert!(Store::open(&path).is_err());
        cache.put("/api", None, &serde_json::json!(42)).unwrap();
        drop(cache);

        let store = Store::open(&path).unwrap();
        assert_eq!(
            store.github_cache().unwrap().get("/api").unwrap(),
            Some((None, serde_json::json!(42)))
        );
        drop(reader);
    }

    #[cfg(unix)]
    #[test]
    fn workspace_aliases_cannot_create_an_independent_writer() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("falcon.sqlite");
        let alias = dir.path().join("alias.sqlite");
        let store = Store::open(&path).unwrap();
        std::os::unix::fs::symlink(&path, &alias).unwrap();
        assert!(Store::open(&alias).is_err());
        drop(store);
        let _through_alias = Store::open(&alias).unwrap();
        assert!(Store::open(&path).is_err());
        let hard_link = dir.path().join("linked.sqlite");
        std::fs::hard_link(&path, &hard_link).unwrap();
        assert!(Store::open(&hard_link).is_err());
    }

    #[test]
    fn record_cache_and_continuation_roll_back_together_without_rewriting_unchanged_records() {
        let mut store = Store::open(Path::new(":memory:")).unwrap();
        let snapshot = Snapshot {
            repositories: vec![Repository {
                name: "org/repo".into(),
                releases: Evidence {
                    value: vec![Release {
                        tag: "v1".into(),
                        ..Default::default()
                    }]
                    .into(),
                    ..Default::default()
                },
                ..Default::default()
            }]
            .into(),
            ..Default::default()
        };
        store
            .checkpoint(&snapshot, &["page2", "untouched"])
            .unwrap();
        store.db.execute_batch("CREATE TRIGGER no_other_cursor BEFORE INSERT ON sync_jobs WHEN NEW.position=1 BEGIN SELECT RAISE(ABORT,'unrelated cursor rewritten'); END;").unwrap();
        store.db.execute_batch("CREATE TRIGGER no_release_rewrite BEFORE UPDATE ON cache_records WHEN NEW.kind='repository:release' BEGIN SELECT RAISE(ABORT,'unchanged release rewritten'); END;").unwrap();
        let mut snapshot = snapshot;
        snapshot.repositories[0].notes.push("new notes".into());
        store
            .checkpoint_batch(&snapshot, &["page3", "untouched"], &[0])
            .unwrap();
        assert_eq!(
            store.load_snapshot().unwrap().repositories[0]
                .releases
                .value[0]
                .tag,
            "v1"
        );
        store.db.execute_batch("DROP TRIGGER no_release_rewrite; DROP TRIGGER no_other_cursor; CREATE TRIGGER fail_cursor BEFORE INSERT ON sync_jobs BEGIN SELECT RAISE(ABORT,'cursor write failed'); END;").unwrap();
        let mut changed = snapshot;
        changed.repositories[0].releases.value.push(Release {
            tag: "v2".into(),
            ..Default::default()
        });
        assert!(
            store
                .checkpoint_batch(&changed, &["page4", "untouched"], &[0])
                .is_err()
        );
        assert_eq!(
            store.load_snapshot().unwrap().repositories[0]
                .releases
                .value
                .len(),
            1
        );
        assert_eq!(store.load_jobs::<String>().unwrap(), ["page3", "untouched"]);
        store.db.execute_batch("DROP TRIGGER fail_cursor").unwrap();
        store.save_jobs(&["moved"]).unwrap();
        assert_eq!(store.load_jobs::<String>().unwrap(), ["moved"]);
    }

    fn range(start: &str, end: &str) -> crate::metrics::DateRange {
        crate::metrics::Filters {
            start: start.into(),
            end: end.into(),
            ..Default::default()
        }
        .range()
        .unwrap()
    }

    #[test]
    fn replay_restores_component_slots_across_reorders_dirty_writes_and_clock_skew() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pinned.sqlite");
        let mut store = Store::open(&path).unwrap();
        let release = |tag: &str| Release {
            tag: tag.into(),
            ..Default::default()
        };
        let mut a = Repository {
            name: "org/a".into(),
            ..Default::default()
        };
        a.releases.apply(
            ComponentOutcome::Fresh([release("v2"), release("v1")].into()),
            "published",
        );
        a.upcoming
            .apply(ComponentOutcome::Fresh(Some(release("main"))), "candidate");
        a.deployments.value.push(Deployment {
            observed_success: true,
            ancestors: vec!["base".into()],
            id: Some(1),
            environment: "prod".into(),
            sha: "head".into(),
            reference: "main".into(),
            state: "success".into(),
            created_at: "then".into(),
            url: String::new(),
        });
        a.advisories.value.push(Advisory {
            id: "a".into(),
            package: "app".into(),
            ecosystem: "npm".into(),
            vulnerable_range: "<2".into(),
            patched_version: Some("2".into()),
            severity: "high".into(),
            state: "open".into(),
            url: String::new(),
        });
        let b = Repository {
            name: "org/b".into(),
            ..Default::default()
        };
        let mut s = Snapshot {
            repositories: [a.clone(), b.clone()].into(),
            ..Default::default()
        };
        let commit = |store: &mut Store, s: &Snapshot, at: &str| {
            store
                .commit_observation(
                    &Observation {
                        snapshot: s.clone(),
                        observed_at: at.parse().unwrap(),
                    },
                    &[] as &[u8],
                )
                .unwrap()
        };
        let encode = |s: &Snapshot| serde_json::to_value(s).unwrap();
        let first = encode(&s);
        let at = "2026-11-03T00:00:00.000000002Z";
        commit(&mut store, &s, at);
        s.repositories[0].releases.value[0].tag = "transient".into();
        store.checkpoint(&s, &[] as &[u8]).unwrap();
        s.repositories[0].releases.value[0].tag = "v2".into();
        s.repositories[0].upcoming.value = None;
        store.checkpoint(&s, &[] as &[u8]).unwrap();
        drop(store);
        let mut store = Store::open(&path).unwrap();
        let pinned = store.history_reader().unwrap();
        let second = encode(&s);
        commit(&mut store, &s, "2026-11-03T00:00:00.000000001Z");
        assert_eq!(
            store
                .db
                .query_row(
                    "SELECT count(*) FROM versions WHERE kind='repository:release'",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
            2
        );
        s.repositories = [b, a].into();
        s.repositories[1].releases.value.truncate(1);
        s.repositories[1].deployments.value.truncate(0);
        s.repositories[1].advisories.status = EvidenceState::Failed {
            error: "denied".into(),
            last_success: None,
        };
        let third = encode(&s);
        commit(&mut store, &s, at);
        s.repositories.truncate(1);
        let fourth = encode(&s);
        commit(&mut store, &s, "2026-11-05T00:00:00Z");
        s.repositories.truncate(0);
        store.checkpoint(&s, &[] as &[u8]).unwrap();
        let read = |reader: HistoryReader, start, end| {
            reader
                .observations(&range(start, end))
                .unwrap()
                .iter()
                .map(|o| encode(&o.snapshot))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            read(pinned, "2026-11-03", "2026-11-03"),
            std::slice::from_ref(&first)
        );
        assert_eq!(
            read(store.history_reader().unwrap(), "2026-11-04", "2026-11-04"),
            [third.clone(), fourth.clone()]
        );
        assert_eq!(
            read(store.history_reader().unwrap(), "2026-11-03", "2026-11-05"),
            [second, first, third, fourth]
        );
    }

    #[test]
    fn state_epochs_advance_persistently_and_never_wrap() {
        let mut store = Store::open(Path::new(":memory:")).unwrap();
        assert_eq!(store.next_state_epoch().unwrap(), 1);
        assert_eq!(store.next_state_epoch().unwrap(), 2);
        assert_eq!(
            state::read::<u64>(&store.db, "state_epoch").unwrap(),
            Some(2)
        );
        state::write(&store.db, "state_epoch", &u64::MAX).unwrap();
        assert!(store.next_state_epoch().is_err());
        assert_eq!(
            state::read::<u64>(&store.db, "state_epoch").unwrap(),
            Some(u64::MAX)
        );
    }

    #[test]
    fn observation_commit_rolls_back_history_cache_and_jobs_on_failure() {
        let mut store = Store::open(Path::new(":memory:")).unwrap();
        let original = Observation {
            observed_at: "2026-11-04T09:00:00Z".parse().unwrap(),
            snapshot: Snapshot {
                synced_at: "2026-11-04T09:00:00Z".into(),
                ..Default::default()
            },
        };
        store.commit_observation(&original, &["Succeeded"]).unwrap();
        store.db.execute_batch("CREATE TRIGGER fail_jobs BEFORE INSERT ON sync_jobs BEGIN SELECT RAISE(ABORT, 'simulated write failure'); END;").unwrap();
        let next = Observation {
            observed_at: "2026-11-04T10:00:00Z".parse().unwrap(),
            snapshot: Snapshot {
                synced_at: "2026-11-04T10:00:00Z".into(),
                ..Default::default()
            },
        };
        assert!(store.commit_observation(&next, &["Failed"]).is_err());
        assert_eq!(
            store.load_snapshot().unwrap().synced_at,
            original.snapshot.synced_at
        );
        assert_eq!(store.load_jobs::<String>().unwrap(), vec!["Succeeded"]);
        let history = store
            .observations(&range("2026-11-04", "2026-11-04"))
            .unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].observed_at, original.observed_at);
    }

    #[test]
    fn incompatible_cache_is_discarded_once_without_resetting_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("migration.sqlite");
        // Seed the old on-disk shape before opening through the domain API.
        let connection = Connection::open(&path).unwrap();
        connection.execute_batch("CREATE TABLE observations (id INTEGER PRIMARY KEY, observed_at TEXT NOT NULL, snapshot TEXT NOT NULL);").unwrap();
        connection.execute_batch("CREATE TABLE state (key TEXT PRIMARY KEY, value TEXT NOT NULL);
            INSERT INTO state VALUES ('snapshot','obsolete'),('sync_jobs','obsolete'),('preferences','{\"favorites\":[\"favorite\"]}'),('config','{\"repositories\":[\"org/repo\"]}');").unwrap();
        let snapshot = Snapshot {
            synced_at: "2026-11-04T08:00:00Z".into(),
            errors: vec![ScopeFailure {
                source: Source::GitHub,
                scope: "org/repo".into(),
                message: "retained original".into(),
            }],
            ..Default::default()
        };
        connection
            .execute(
                "INSERT INTO observations(observed_at,snapshot) VALUES (?1,?2)",
                params![
                    "2026-11-04T11:00:00.000000001+02:00",
                    serde_json::to_string(&snapshot).unwrap()
                ],
            )
            .unwrap();
        drop(connection);
        let mut store = Store::open(&path).unwrap();
        assert!(store.load_snapshot().unwrap().synced_at.is_empty());
        assert!(store.load_jobs::<String>().unwrap().is_empty());
        assert!(
            state::read::<String>(&store.db, "sync_jobs")
                .unwrap()
                .is_none()
        );
        assert!(store.preferences().unwrap().favorites.contains("favorite"));
        assert_eq!(store.config().unwrap().repositories, ["org/repo"]);
        let history = store
            .observations(&range("2026-11-04", "2026-11-04"))
            .unwrap();
        assert!(history.is_empty());
        let fresh = Observation {
            observed_at: "2026-11-04T10:00:00Z".parse().unwrap(),
            snapshot,
        };
        store
            .commit_observation(&fresh, &Vec::<String>::new())
            .unwrap();
        drop(store);
        let reopened = Store::open(&path).unwrap();
        assert_eq!(
            reopened
                .observations(&range("2026-11-04", "2026-11-04"))
                .unwrap()[0]
                .observed_at,
            fresh.observed_at
        );
    }

    #[test]
    fn newer_cache_version_is_left_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rollback.sqlite");
        let connection = Connection::open(&path).unwrap();
        connection
            .pragma_update(None, "user_version", SCHEMA_VERSION + 1)
            .unwrap();
        connection.execute_batch("CREATE TABLE observations (id INTEGER PRIMARY KEY, observed_at TEXT NOT NULL, snapshot TEXT NOT NULL);").unwrap();
        for at in ["2026-11-01T00:00:00Z", "invalid"] {
            connection
                .execute(
                    "INSERT INTO observations(observed_at,snapshot) VALUES (?1,'{}')",
                    [at],
                )
                .unwrap();
        }
        drop(connection);
        let before = std::fs::read(&path).unwrap();
        assert!(Store::open(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        let connection = Connection::open(&path).unwrap();
        let timestamps: Vec<String> = connection
            .prepare("SELECT observed_at FROM observations ORDER BY id")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(timestamps, ["2026-11-01T00:00:00Z", "invalid"]);
    }

    #[test]
    fn failed_preferences_write_rolls_back_configuration() {
        let mut store = Store::open(Path::new(":memory:")).unwrap();
        let original = Config::default();
        state::write(&store.db, "config", &original).unwrap();
        store.db.execute_batch("CREATE TRIGGER fail_preferences BEFORE INSERT ON state WHEN NEW.key = 'preferences' BEGIN SELECT RAISE(ABORT, 'simulated write failure'); END;").unwrap();
        let draft = SettingsDraft {
            config: Config {
                repositories: vec!["org/repo".into()],
                ..Default::default()
            },
            preferences: Preferences::default(),
        };
        assert!(
            store
                .apply_settings(&draft, &Snapshot::default(), &Vec::<String>::new())
                .is_err()
        );
        assert_eq!(store.config().unwrap(), original);
    }

    #[test]
    fn failed_job_reconciliation_rolls_back_settings_cache_and_cursors_together() {
        let mut store = Store::open(Path::new(":memory:")).unwrap();
        let initial = SettingsDraft {
            config: Config::default(),
            preferences: Preferences::default(),
        };
        let snapshot = Snapshot {
            errors: vec![ScopeFailure {
                source: Source::GitHub,
                scope: "org/repo".into(),
                message: "original cache".into(),
            }],
            ..Default::default()
        };
        store
            .apply_settings(&initial, &snapshot, &["original cursor"])
            .unwrap();
        store.db.execute_batch("CREATE TRIGGER fail_jobs BEFORE INSERT ON sync_jobs BEGIN SELECT RAISE(ABORT, 'simulated reconciliation failure'); END;").unwrap();
        let changed = SettingsDraft {
            config: Config {
                repositories: vec!["org/repo".into()],
                ..Default::default()
            },
            preferences: Preferences {
                favorites: std::collections::BTreeSet::from(["favorite".into()]),
                ..Default::default()
            },
        };
        assert!(
            store
                .apply_settings(&changed, &Snapshot::default(), &["invalidated cursor"])
                .is_err()
        );
        assert_eq!(store.config().unwrap(), initial.config);
        assert_eq!(store.preferences().unwrap(), initial.preferences);
        assert_eq!(store.load_snapshot().unwrap().errors, snapshot.errors);
        assert_eq!(
            store.load_jobs::<String>().unwrap(),
            vec!["original cursor"]
        );
    }
}
