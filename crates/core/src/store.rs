use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Serialize, de::DeserializeOwned};
use std::path::Path;

pub struct Store(Connection);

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
        for (key, value) in [
            ("config", serde_json::to_string(&draft.config)?),
            ("preferences", serde_json::to_string(&draft.preferences)?),
            ("snapshot", serde_json::to_string(&snapshot)?),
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
        transaction.execute("INSERT INTO state(key,value) VALUES ('snapshot',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [&json])?;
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
        for (key, value) in [
            ("snapshot", serde_json::to_string(snapshot)?),
            ("sync_jobs", serde_json::to_string(jobs)?),
        ] {
            transaction.execute("INSERT INTO state(key,value) VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![key, value])?;
        }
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
            store.load::<Snapshot>("snapshot").unwrap().synced_at,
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
        assert!(
            store
                .load::<Snapshot>("snapshot")
                .unwrap()
                .synced_at
                .is_empty()
        );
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
        assert_eq!(
            store.load::<Snapshot>("snapshot").unwrap().errors,
            snapshot.errors
        );
        assert_eq!(
            store.load::<Vec<String>>("sync_jobs").unwrap(),
            vec!["original cursor"]
        );
    }
}
