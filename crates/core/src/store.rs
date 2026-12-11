use crate::model::{Repository, Snapshot};
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Serialize, de::DeserializeOwned};
use std::path::Path;

pub struct Store(Connection);

const CACHE_SCHEMA: &str = "CREATE TABLE IF NOT EXISTS cache_records (
    kind TEXT NOT NULL, scope TEXT NOT NULL, id TEXT NOT NULL,
    position INTEGER NOT NULL, value TEXT NOT NULL, PRIMARY KEY(kind,scope,id)
);
CREATE INDEX IF NOT EXISTS cache_scope ON cache_records(scope,kind,position);
CREATE TABLE IF NOT EXISTS github_responses (path TEXT PRIMARY KEY, etag TEXT, value TEXT NOT NULL);";

const OBSERVATIONS_SCHEMA: &str = "CREATE TABLE IF NOT EXISTS observations (
    id INTEGER PRIMARY KEY,
    observed_at_seconds INTEGER NOT NULL,
    observed_at_nanos INTEGER NOT NULL,
    snapshot TEXT NOT NULL
);";

impl Store {
    /// Allocate a monotonic server generation atomically, even across concurrent starts.
    pub fn next_state_epoch(&mut self) -> Result<u64> {
        let transaction = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let previous: Option<String> = transaction
            .query_row(
                "SELECT value FROM state WHERE key='state_epoch'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        let previous: u64 = previous
            .map(|value| serde_json::from_str(&value))
            .transpose()?
            .unwrap_or(0);
        let epoch = previous
            .checked_add(1)
            .context("Server state epoch exhausted")?;
        transaction.execute("INSERT INTO state(key,value) VALUES ('state_epoch',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [serde_json::to_string(&epoch)?])?;
        transaction.commit()?;
        Ok(epoch)
    }

    pub fn path(&self) -> &str {
        self.0.path().unwrap_or("in-memory database")
    }

    pub fn apply_settings(
        &mut self,
        draft: &crate::settings::SettingsDraft,
        snapshot: &crate::model::Snapshot,
        jobs: &impl Serialize,
    ) -> Result<crate::model::Snapshot> {
        draft.validate()?;
        let snapshot = draft.scoped_snapshot(snapshot);
        let transaction = self.0.transaction()?;
        Self::write_snapshot(&transaction, &snapshot)?;
        for (key, value) in [
            ("config", serde_json::to_string(&draft.config)?),
            ("preferences", serde_json::to_string(&draft.preferences)?),
            ("sync_jobs", serde_json::to_string(jobs)?),
        ] {
            transaction.execute("INSERT INTO state(key,value) VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![key, value])?;
        }
        transaction.commit()?;
        Ok(snapshot)
    }

    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut connection = Connection::open(path)?;
        connection.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE IF NOT EXISTS state (key TEXT PRIMARY KEY, value TEXT NOT NULL);")?;
        let transaction =
            connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        match transaction.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))? {
            0 => transaction.execute_batch(
                "DROP TABLE IF EXISTS observations;
                DELETE FROM state WHERE key IN ('snapshot','sync_jobs');
                PRAGMA user_version=1;",
            )?,
            1 => (),
            version => anyhow::bail!("Unsupported cache version: {version}"),
        }
        transaction.execute_batch(OBSERVATIONS_SCHEMA)?;
        transaction.execute_batch(CACHE_SCHEMA)?;
        // One-way storage migration. Configuration and observation history remain intact.
        let legacy: Option<String> = transaction
            .query_row("SELECT value FROM state WHERE key='snapshot'", [], |r| {
                r.get(0)
            })
            .optional()?;
        if let Some(json) = legacy {
            let snapshot: Snapshot = serde_json::from_str(&json)?;
            Self::write_snapshot(&transaction, &snapshot)?;
            transaction.execute("DELETE FROM state WHERE key='snapshot'", [])?;
        }
        transaction.execute_batch("CREATE INDEX IF NOT EXISTS observations_time ON observations(observed_at_seconds,observed_at_nanos,id);")?;
        transaction.commit()?;
        Ok(Self(connection))
    }

    pub fn load<T: DeserializeOwned + Default>(&self, key: &str) -> Result<T> {
        let json: Option<String> = self
            .0
            .query_row("SELECT value FROM state WHERE key=?", [key], |r| r.get(0))
            .optional()?;
        Ok(match json {
            Some(json) => serde_json::from_str(&json)?,
            None => T::default(),
        })
    }

    pub fn save<T: Serialize>(&self, key: &str, value: &T) -> Result<()> {
        self.0.execute("INSERT INTO state(key,value) VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![key, serde_json::to_string(value)?])?;
        Ok(())
    }

    pub fn load_snapshot(&self) -> Result<Snapshot> {
        let mut snapshot: Snapshot = self.load("snapshot_meta")?;
        let mut statement = self
            .0
            .prepare("SELECT kind,scope,value FROM cache_records ORDER BY kind,position,scope")?;
        let rows = statement.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        // Repository metadata must precede its independently stored evidence.
        let records = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        for (_, _, json) in records.iter().filter(|(kind, _, _)| kind == "repository") {
            snapshot.repositories.push(serde_json::from_str(json)?);
        }
        for (kind, scope, json) in records {
            match kind.as_str() {
                "item" => snapshot.items.push(serde_json::from_str(&json)?),
                "edge" => snapshot.edges.push(serde_json::from_str(&json)?),
                "release" | "deployment" | "advisory" => {
                    let repo = snapshot
                        .repositories
                        .iter_mut()
                        .find(|r| r.name == scope)
                        .context("Orphaned cached repository evidence")?;
                    match kind.as_str() {
                        "release" => repo.releases.value.push(serde_json::from_str(&json)?),
                        "deployment" => repo.deployments.value.push(serde_json::from_str(&json)?),
                        _ => repo.advisories.value.push(serde_json::from_str(&json)?),
                    }
                }
                "repository" => (),
                _ => anyhow::bail!("Unknown cache record kind: {kind}"),
            }
        }
        Ok(snapshot)
    }

    fn write_snapshot(tx: &rusqlite::Transaction<'_>, snapshot: &Snapshot) -> Result<()> {
        tx.execute_batch("CREATE TEMP TABLE IF NOT EXISTS retained_cache_records (kind TEXT,scope TEXT,id TEXT,PRIMARY KEY(kind,scope,id)); DELETE FROM retained_cache_records;")?;
        let mut write = tx.prepare_cached("INSERT INTO cache_records(kind,scope,id,position,value) VALUES (?1,?2,?3,?4,?5) ON CONFLICT(kind,scope,id) DO UPDATE SET position=excluded.position,value=excluded.value WHERE position<>excluded.position OR value<>excluded.value")?;
        let mut retain =
            tx.prepare_cached("INSERT INTO retained_cache_records VALUES (?1,?2,?3)")?;
        let mut record =
            |kind: &str, scope: &str, id: &str, position: usize, json: String| -> Result<()> {
                write.execute(params![kind, scope, id, position as i64, json])?;
                retain.execute(params![kind, scope, id])?;
                Ok(())
            };
        for (position, item) in snapshot.items.iter().enumerate() {
            record(
                "item",
                &item.scope,
                &item.id,
                position,
                serde_json::to_string(item)?,
            )?;
        }
        for (position, edge) in snapshot.edges.iter().enumerate() {
            record(
                "edge",
                "",
                &position.to_string(),
                position,
                serde_json::to_string(edge)?,
            )?;
        }
        for (position, repo) in snapshot.repositories.iter().enumerate() {
            let mut metadata: Repository = repo.clone();
            metadata.releases.value.clear();
            metadata.deployments.value.clear();
            metadata.advisories.value.clear();
            record(
                "repository",
                &repo.name,
                &repo.name,
                position,
                serde_json::to_string(&metadata)?,
            )?;
            for (index, release) in repo.releases.value.iter().enumerate() {
                record(
                    "release",
                    &repo.name,
                    &release.tag,
                    index,
                    serde_json::to_string(release)?,
                )?;
            }
            for (index, deployment) in repo.deployments.value.iter().enumerate() {
                let id = deployment
                    .id
                    .map(|id| id.to_string())
                    .unwrap_or_else(|| format!("legacy:{index}"));
                record(
                    "deployment",
                    &repo.name,
                    &id,
                    index,
                    serde_json::to_string(deployment)?,
                )?;
            }
            for (index, advisory) in repo.advisories.value.iter().enumerate() {
                record(
                    "advisory",
                    &repo.name,
                    &format!(
                        "{}:{}:{}",
                        advisory.id, advisory.ecosystem, advisory.package
                    ),
                    index,
                    serde_json::to_string(advisory)?,
                )?;
            }
        }
        tx.execute("DELETE FROM cache_records WHERE NOT EXISTS (SELECT 1 FROM retained_cache_records r WHERE r.kind=cache_records.kind AND r.scope=cache_records.scope AND r.id=cache_records.id)", [])?;
        let metadata = Snapshot {
            synced_at: snapshot.synced_at.clone(),
            errors: snapshot.errors.clone(),
            ..Default::default()
        };
        tx.execute("INSERT INTO state(key,value) VALUES ('snapshot_meta',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [serde_json::to_string(&metadata)?])?;
        Ok(())
    }

    pub fn github_response(
        &self,
        path: &str,
    ) -> Result<Option<(Option<String>, serde_json::Value)>> {
        let row: Option<(Option<String>, String)> = self
            .0
            .query_row(
                "SELECT etag,value FROM github_responses WHERE path=?1",
                [path],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        row.map(|(etag, value)| Ok((etag, serde_json::from_str(&value)?)))
            .transpose()
    }

    pub fn save_github_response(
        &self,
        path: &str,
        etag: Option<&str>,
        value: &serde_json::Value,
    ) -> Result<()> {
        self.0.execute("INSERT INTO github_responses(path,etag,value) VALUES (?1,?2,?3) ON CONFLICT(path) DO UPDATE SET etag=excluded.etag,value=excluded.value", params![path,etag,serde_json::to_string(value)?])?;
        Ok(())
    }

    /// Atomically commit a completed manual run and its cache/job state.
    pub fn commit_observation(
        &mut self,
        observation: &crate::model::Observation,
        jobs: &impl Serialize,
    ) -> Result<()> {
        let transaction = self.0.transaction()?;
        let json = serde_json::to_string(&observation.snapshot)?;
        transaction.execute(
            "INSERT INTO observations(observed_at_seconds,observed_at_nanos,snapshot) VALUES (?1,?2,?3)",
            params![observation.observed_at.timestamp(), observation.observed_at.timestamp_subsec_nanos(), json],
        )?;
        Self::write_snapshot(&transaction, &observation.snapshot)?;
        transaction.execute("INSERT INTO state(key,value) VALUES ('sync_jobs',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [serde_json::to_string(jobs)?])?;
        transaction.commit()?;
        Ok(())
    }

    /// Persist completed jobs without creating an observation for an unfinished run.
    pub fn checkpoint(
        &mut self,
        snapshot: &crate::model::Snapshot,
        jobs: &impl Serialize,
    ) -> Result<()> {
        let transaction = self.0.transaction()?;
        Self::write_snapshot(&transaction, snapshot)?;
        transaction.execute("INSERT INTO state(key,value) VALUES ('sync_jobs',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [serde_json::to_string(jobs)?])?;
        transaction.commit()?;
        Ok(())
    }

    /// Committed observations in [start, end), plus the nearest observation on
    /// each side. The successor closes durations but is not an in-range sample.
    /// The timestamp belongs to the observation row, never to the mutable cache.
    pub fn observations(
        &self,
        range: &crate::metrics::DateRange,
    ) -> Result<Vec<crate::model::Observation>> {
        let mut statement = self.0.prepare(
            "SELECT observed_at_seconds,observed_at_nanos,snapshot FROM observations WHERE id IN (
                SELECT id FROM observations
                WHERE (observed_at_seconds,observed_at_nanos) >= (?1,?2)
                  AND (observed_at_seconds,observed_at_nanos) < (?3,?4)
                UNION ALL SELECT id FROM (
                    SELECT id FROM observations
                    WHERE (observed_at_seconds,observed_at_nanos) < (?1,?2)
                    ORDER BY observed_at_seconds DESC, observed_at_nanos DESC, id DESC LIMIT 1
                )
                UNION ALL SELECT id FROM (
                    SELECT id FROM observations
                    WHERE (observed_at_seconds,observed_at_nanos) >= (?3,?4)
                    ORDER BY observed_at_seconds, observed_at_nanos, id LIMIT 1
                )
            ) ORDER BY observed_at_seconds, observed_at_nanos, id",
        )?;
        let rows = statement.query_map(
            params![
                range.start.timestamp(),
                range.start.timestamp_subsec_nanos(),
                range.end.timestamp(),
                range.end.timestamp_subsec_nanos()
            ],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, u32>(1)?,
                    row.get::<_, String>(2)?,
                ))
            },
        )?;
        rows.map(|row| {
            let (seconds, nanos, snapshot) = row?;
            Ok(crate::model::Observation {
                observed_at: chrono::DateTime::from_timestamp(seconds, nanos)
                    .context("Invalid observation timestamp")?,
                snapshot: serde_json::from_str(&snapshot)?,
            })
        })
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{model::*, settings::SettingsDraft};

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
                    }],
                    ..Default::default()
                },
                ..Default::default()
            }],
            ..Default::default()
        };
        store.checkpoint(&snapshot, &vec!["page2"]).unwrap();
        store.0.execute_batch("CREATE TRIGGER no_release_rewrite BEFORE UPDATE ON cache_records WHEN NEW.kind='release' BEGIN SELECT RAISE(ABORT,'unchanged release rewritten'); END;").unwrap();
        store.checkpoint(&snapshot, &vec!["page3"]).unwrap();
        assert_eq!(
            store.load_snapshot().unwrap().repositories[0]
                .releases
                .value[0]
                .tag,
            "v1"
        );
        store.0.execute_batch("CREATE TRIGGER fail_cursor BEFORE INSERT ON state WHEN NEW.key='sync_jobs' BEGIN SELECT RAISE(ABORT,'cursor write failed'); END;").unwrap();
        let mut changed = snapshot;
        changed.repositories[0].releases.value.push(Release {
            tag: "v2".into(),
            ..Default::default()
        });
        assert!(store.checkpoint(&changed, &vec!["page4"]).is_err());
        assert_eq!(
            store.load_snapshot().unwrap().repositories[0]
                .releases
                .value
                .len(),
            1
        );
        assert_eq!(
            store.load::<Vec<String>>("sync_jobs").unwrap(),
            vec!["page3"]
        );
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
    fn state_epochs_advance_persistently_and_never_wrap() {
        let mut store = Store::open(Path::new(":memory:")).unwrap();
        assert_eq!(store.next_state_epoch().unwrap(), 1);
        assert_eq!(store.next_state_epoch().unwrap(), 2);
        assert_eq!(store.load::<u64>("state_epoch").unwrap(), 2);
        store.save("state_epoch", &u64::MAX).unwrap();
        assert!(store.next_state_epoch().is_err());
        assert_eq!(store.load::<u64>("state_epoch").unwrap(), u64::MAX);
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
        store
            .commit_observation(&original, &vec!["Succeeded"])
            .unwrap();
        store.0.execute_batch("CREATE TRIGGER fail_jobs BEFORE INSERT ON state WHEN NEW.key = 'sync_jobs' BEGIN SELECT RAISE(ABORT, 'simulated write failure'); END;").unwrap();
        let next = Observation {
            observed_at: "2026-11-04T10:00:00Z".parse().unwrap(),
            snapshot: Snapshot {
                synced_at: "2026-11-04T10:00:00Z".into(),
                ..Default::default()
            },
        };
        assert!(store.commit_observation(&next, &vec!["Failed"]).is_err());
        assert_eq!(
            store.load_snapshot().unwrap().synced_at,
            original.snapshot.synced_at
        );
        assert_eq!(
            store.load::<Vec<String>>("sync_jobs").unwrap(),
            vec!["Succeeded"]
        );
        let history = store
            .observations(&range("2026-11-04", "2026-11-04"))
            .unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].observed_at, original.observed_at);
    }

    #[test]
    fn incompatible_cache_is_discarded_once_without_resetting_settings() {
        let path = std::env::temp_dir().join(format!(
            "falcon-history-migration-{}-{}.sqlite",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap()
        ));
        // Seed the old on-disk shape before opening through the domain API.
        let connection = Connection::open(&path).unwrap();
        connection.execute_batch("CREATE TABLE observations (id INTEGER PRIMARY KEY, observed_at TEXT NOT NULL, snapshot TEXT NOT NULL);").unwrap();
        connection.execute_batch("CREATE TABLE state (key TEXT PRIMARY KEY, value TEXT NOT NULL);
            INSERT INTO state VALUES ('snapshot','obsolete'),('sync_jobs','obsolete'),('preferences','42'),('config','24');").unwrap();
        let snapshot = Snapshot {
            synced_at: "2026-11-04T08:00:00Z".into(),
            errors: vec!["retained original".into()],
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
        assert!(store.load::<Vec<String>>("sync_jobs").unwrap().is_empty());
        assert_eq!(store.load::<i64>("preferences").unwrap(), 42);
        assert_eq!(store.load::<i64>("config").unwrap(), 24);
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
        drop(reopened);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn newer_cache_version_is_left_untouched() {
        let path = std::env::temp_dir().join(format!(
            "falcon-history-rollback-{}-{}.sqlite",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap()
        ));
        let connection = Connection::open(&path).unwrap();
        connection.execute_batch("PRAGMA user_version=2;").unwrap();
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
        assert!(Store::open(&path).is_err());
        let connection = Connection::open(&path).unwrap();
        let timestamps: Vec<String> = connection
            .prepare("SELECT observed_at FROM observations ORDER BY id")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(timestamps, ["2026-11-01T00:00:00Z", "invalid"]);
        drop(connection);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn failed_preferences_write_rolls_back_configuration() {
        let mut store = Store::open(Path::new(":memory:")).unwrap();
        let original = Config::default();
        store.save("config", &original).unwrap();
        store.0.execute_batch("CREATE TRIGGER fail_preferences BEFORE INSERT ON state WHEN NEW.key = 'preferences' BEGIN SELECT RAISE(ABORT, 'simulated write failure'); END;").unwrap();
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
        assert_eq!(store.load::<Config>("config").unwrap(), original);
    }

    #[test]
    fn failed_job_reconciliation_rolls_back_settings_cache_and_cursors_together() {
        let mut store = Store::open(Path::new(":memory:")).unwrap();
        let initial = SettingsDraft {
            config: Config::default(),
            preferences: Preferences::default(),
        };
        let snapshot = Snapshot {
            errors: vec!["original cache".into()],
            ..Default::default()
        };
        store
            .apply_settings(&initial, &snapshot, &vec!["original cursor"])
            .unwrap();
        store.0.execute_batch("CREATE TRIGGER fail_jobs BEFORE INSERT ON state WHEN NEW.key = 'sync_jobs' BEGIN SELECT RAISE(ABORT, 'simulated reconciliation failure'); END;").unwrap();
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
                .apply_settings(&changed, &Snapshot::default(), &vec!["invalidated cursor"])
                .is_err()
        );
        assert_eq!(store.load::<Config>("config").unwrap(), initial.config);
        assert_eq!(
            store.load::<Preferences>("preferences").unwrap(),
            initial.preferences
        );
        assert_eq!(store.load_snapshot().unwrap().errors, snapshot.errors);
        assert_eq!(
            store.load::<Vec<String>>("sync_jobs").unwrap(),
            vec!["original cursor"]
        );
    }
}
