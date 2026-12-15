//! Only storage and its migrations know the workspace's on-disk keys.
use crate::Store;
use anyhow::{Context, Result};
use falcon_core::model::{Config, Preferences};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Serialize, de::DeserializeOwned};

pub(super) fn read<T: DeserializeOwned>(db: &Connection, key: &str) -> Result<Option<T>> {
    let json: Option<String> = db
        .query_row("SELECT value FROM state WHERE key=?", [key], |r| r.get(0))
        .optional()?;
    json.map(|s| serde_json::from_str(&s))
        .transpose()
        .with_context(|| format!("Reading workspace state {key}"))
}

pub(super) fn write(db: &Connection, key: &str, value: &impl Serialize) -> Result<()> {
    db.execute(
        "INSERT INTO state(key,value) VALUES (?1,?2)
         ON CONFLICT(key) DO UPDATE SET value=excluded.value WHERE value<>excluded.value",
        params![key, serde_json::to_string(value)?],
    )
    .with_context(|| format!("Writing workspace state {key}"))?;
    Ok(())
}

impl Store {
    pub fn config(&self) -> Result<Config> {
        Ok(read(&self.db, "config")?.unwrap_or_default())
    }

    pub fn preferences(&self) -> Result<Preferences> {
        Ok(read(&self.db, "preferences")?.unwrap_or_default())
    }

    pub fn save_preferences(&self, preferences: &Preferences) -> Result<()> {
        write(&self.db, "preferences", preferences)
    }

    pub fn demo_mode(&self) -> Result<bool> {
        Ok(read(&self.db, "demo_mode")?.unwrap_or(false))
    }

    /// Mark a newly seeded workspace offline in the same commit as its configuration.
    pub fn initialize_demo(&mut self, config: &Config, preferences: &Preferences) -> Result<()> {
        let tx = self.db.transaction()?;
        write(&tx, "demo_mode", &true)?;
        write(&tx, "background_refresh", &false)?;
        write(&tx, "config", config)?;
        write(&tx, "preferences", preferences)?;
        tx.commit()?;
        Ok(())
    }

    pub fn background_refresh(&self) -> Result<bool> {
        Ok(read(&self.db, "background_refresh")?.unwrap_or(false))
    }

    pub fn set_background_refresh(&self, enabled: bool) -> Result<()> {
        write(&self.db, "background_refresh", &enabled)
    }

    pub fn github_refresh(&self) -> Result<bool> {
        Ok(read(&self.db, "github_refresh")?.unwrap_or(true))
    }

    pub fn set_github_refresh(&self, enabled: bool) -> Result<()> {
        write(&self.db, "github_refresh", &enabled)
    }

    /// Persist the next server generation before publishing any revisions.
    pub fn next_state_epoch(&mut self) -> Result<u64> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let previous: u64 = read(&tx, "state_epoch")?.unwrap_or_default();
        let epoch = previous
            .checked_add(1)
            .context("Server state epoch exhausted")?;
        write(&tx, "state_epoch", &epoch)?;
        tx.commit()?;
        Ok(epoch)
    }
}
