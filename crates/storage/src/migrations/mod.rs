//! Each entry upgrades one `user_version`. Only the workspace writer migrates.
mod v2;

use anyhow::{Context, Result, ensure};
use falcon_core::model::Preferences;
use rusqlite::{Connection, Transaction, TransactionBehavior};
use serde::Deserialize;

const APPLICATION_ID: i32 = i32::from_be_bytes(*b"FALC");
const FIRST_IDENTIFIED_VERSION: i32 = 3;
type Migration = fn(&Transaction<'_>) -> Result<()>;
const MIGRATIONS: &[(&str, Migration)] = &[
    ("workspace", |tx| {
        tx.execute_batch(include_str!("../../migrations/001_workspace.sql"))?;
        Ok(())
    }),
    ("versioned evidence", v2::migrate),
    ("workspace identity and saved views", v3),
];
pub(crate) const VERSION: i32 = MIGRATIONS.len() as i32;

pub(super) fn version(db: &Connection) -> Result<i32> {
    let version = db.pragma_query_value(None, "user_version", |r| r.get::<_, i32>(0))?;
    ensure!(
        (0..=VERSION).contains(&version),
        "Unsupported Falcon schema version {version} (this build supports through {VERSION})"
    );
    let id = db.pragma_query_value(None, "application_id", |r| r.get::<_, i32>(0))?;
    if version < FIRST_IDENTIFIED_VERSION {
        ensure!(id == 0, "Not a legacy Falcon database");
        check_legacy_schema(db, version)?;
    } else {
        ensure!(id == APPLICATION_ID, "Not a Falcon database");
    }
    Ok(version)
}

pub(super) fn require_current(db: &Connection) -> Result<()> {
    ensure!(version(db)? == VERSION, "Workspace requires migration");
    Ok(())
}

pub(super) fn migrate(db: &mut Connection) -> Result<()> {
    // The store already owns the workspace. Keep schema checks and all pending
    // steps in one SQLite write transaction so a failed upgrade rolls back.
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = version(&tx)?;
    for (index, (name, apply)) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let target = index as i32 + 1;
        apply(&tx).with_context(|| format!("Falcon migration {target}: {name}"))?;
        tx.pragma_update(None, "user_version", target)?;
    }
    check_schema(&tx).context("Incomplete Falcon workspace schema")?;
    tx.commit()?;
    Ok(())
}

// Missing dirty triggers silently corrupt history. Fail before publishing a
// writer rather than re-creating those triggers over an inconsistent cache.
fn check_schema(db: &Connection) -> Result<()> {
    db.prepare("SELECT key, value FROM state")?;
    db.prepare("SELECT path, etag, value FROM github_responses")?;
    db.prepare("SELECT position, value FROM sync_jobs")?;
    db.prepare("SELECT kind, position, id, value FROM cache_records")?;
    db.prepare("SELECT kind, position FROM dirty")?;
    db.prepare("SELECT id, observed_at_seconds, observed_at_nanos, metadata FROM observations INDEXED BY observations_time")?;
    db.prepare("SELECT kind, position, since, until, value FROM versions INDEXED BY version_end")?;
    db.prepare("SELECT kind, position FROM versions INDEXED BY live_version WHERE until IS NULL")?;
    let triggers: u32 = db.query_row(
        "SELECT count(*) FROM sqlite_schema WHERE type='trigger' AND tbl_name='cache_records'
         AND name IN ('dirty_insert','dirty_delete','dirty_update')",
        [],
        |r| r.get(0),
    )?;
    ensure!(triggers == 3, "Missing evidence tracking triggers");
    Ok(())
}

// Old releases didn't set application_id. Don't adopt an unrelated SQLite file
// (especially one with a table called observations) based on user_version alone.
fn check_legacy_schema(db: &Connection, version: i32) -> Result<()> {
    if version == 0
        && !db
            .prepare("SELECT 1 FROM sqlite_schema WHERE name NOT LIKE 'sqlite_%'")?
            .exists([])?
    {
        return Ok(());
    }
    db.prepare("SELECT key, value FROM state")
        .context("Not a Falcon workspace")?;
    match version {
        0 => {
            ensure!(
                !db.table_exists(None, "cache_records")?,
                "Unexpected cache in unversioned database"
            );
            ensure!(
                db.prepare("SELECT 1 FROM state WHERE key IN ('config','preferences','snapshot','state_epoch')")?.exists([])?
                    || db.column_exists(None, "observations", "observed_at")?,
                "Unrecognized unversioned SQLite database"
            );
            if db.table_exists(None, "observations")? {
                db.prepare("SELECT id, observed_at, snapshot FROM observations")?;
            }
        }
        1 => {
            db.prepare(
                "SELECT id, observed_at_seconds, observed_at_nanos, snapshot FROM observations",
            )?;
            if db.table_exists(None, "cache_records")? {
                db.prepare("SELECT kind, scope, id, position, value FROM cache_records")?;
            }
        }
        2 => {
            db.prepare(
                "SELECT id, observed_at_seconds, observed_at_nanos, metadata FROM observations",
            )?;
            db.prepare("SELECT kind, position, since, until, value FROM versions")?;
        }
        _ => unreachable!(),
    }
    Ok(())
}

fn v3(tx: &Transaction<'_>) -> Result<()> {
    // Early v2 builds could have either view format. Only filter-only views
    // need a destination; preserve newer paths, query parameters and layouts.
    if let Some(mut prefs) = crate::state::read::<serde_json::Value>(tx, "preferences")? {
        let mut changed = false;
        if let Some(views) = prefs.get_mut("views") {
            for view in views
                .as_object_mut()
                .context("Invalid saved views")?
                .values_mut()
            {
                if view.get("path").is_none() {
                    ensure!(view.is_object(), "Invalid saved view filter");
                    *view = serde_json::json!({"path":"/work", "params":{}, "filter":view.take()});
                    changed = true;
                }
            }
        }
        Preferences::deserialize(&prefs).context("Invalid workspace preferences")?;
        if changed {
            crate::state::write(tx, "preferences", &prefs)?;
        }
    }
    tx.pragma_update(None, "application_id", APPLICATION_ID)?;
    Ok(())
}
