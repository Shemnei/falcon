//! Convert full v1 observations to intervals, then restore the independently
//! checkpointed cache. Only two historical snapshots are in memory at once.
use crate::{evidence, state, write_jobs};
use anyhow::{Context, Result, bail, ensure};
use chrono::DateTime;
use falcon_core::model::{Edge, Item, Records, Repository, ScopeFailure, Snapshot};
use rusqlite::Transaction;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
struct SnapshotV1 {
    synced_at: String,
    items: Records<Item>,
    edges: Records<Edge>,
    repositories: Records<Repository>,
    errors: Vec<String>,
}

impl SnapshotV1 {
    fn convert(self) -> Result<Snapshot> {
        let mut errors = Vec::new();
        for error in self.errors {
            let (source, rest) = error.split_once(' ').context("Missing v1 failure source")?;
            let (scope, message) = rest.split_once(": ").context("Missing v1 failure scope")?;
            errors.push(ScopeFailure {
                source: serde_json::from_value(source.into())?,
                scope: scope.into(),
                message: message
                    .strip_suffix(". Cached records retained; stale.")
                    .unwrap_or(message)
                    .into(),
            });
        }
        Ok(Snapshot {
            synced_at: self.synced_at,
            items: self.items,
            edges: self.edges,
            repositories: self.repositories,
            errors,
        })
    }
}

fn cache(tx: &Transaction<'_>) -> Result<Snapshot> {
    // The first v1 release kept a single snapshot. Later builds split it by
    // scope without changing user_version.
    if let Some(snapshot) = state::read::<SnapshotV1>(tx, "snapshot")? {
        return snapshot.convert();
    }
    let mut snapshot = state::read::<SnapshotV1>(tx, "snapshot_meta")?
        .map(SnapshotV1::convert)
        .transpose()?
        .unwrap_or_default();
    if !tx.table_exists(None, "cache_records")? {
        return Ok(snapshot);
    }
    let mut positions = HashMap::new();
    let mut stmt = tx.prepare(
        "SELECT kind, scope, value FROM cache_records
         ORDER BY kind <> 'repository', kind, position, scope",
    )?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let kind = row.get_ref(0)?.as_str()?;
        let scope = row.get_ref(1)?.as_str()?;
        let json = row.get_ref(2)?.as_str()?;
        match kind {
            "item" => snapshot.items.push(serde_json::from_str(json)?),
            "edge" => snapshot.edges.push(serde_json::from_str(json)?),
            "repository" => {
                let repo: Repository = serde_json::from_str(json)?;
                ensure!(repo.name == scope, "Mismatched v1 repository scope");
                positions.insert(repo.name.clone(), snapshot.repositories.len());
                snapshot.repositories.push(repo);
            }
            "release" | "deployment" | "advisory" => {
                let &pos = positions
                    .get(scope)
                    .context("Orphaned v1 repository evidence")?;
                let repo = &mut snapshot.repositories[pos];
                match kind {
                    "release" => repo.releases.value.push(serde_json::from_str(json)?),
                    "deployment" => repo.deployments.value.push(serde_json::from_str(json)?),
                    _ => repo.advisories.value.push(serde_json::from_str(json)?),
                }
            }
            _ => bail!("Unknown v1 record kind {kind}"),
        }
    }
    Ok(snapshot)
}

pub(super) fn migrate(tx: &Transaction<'_>) -> Result<()> {
    // Replaying history below also writes snapshot_meta and cache_records.
    let current = cache(tx).context("Reading v1 checkpoint")?;
    tx.execute_batch("DROP TABLE IF EXISTS cache_records")?;
    tx.execute_batch(include_str!("../../migrations/002_evidence.sql"))?;
    let mut previous = Snapshot::default();
    {
        let mut stmt = tx.prepare(
            "SELECT id, observed_at_seconds, observed_at_nanos, snapshot FROM old_observations ORDER BY id",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let id: i64 = row.get(0)?;
            let at = DateTime::from_timestamp(row.get(1)?, row.get(2)?)
                .with_context(|| format!("Invalid v1 observation {id} timestamp"))?;
            let next = serde_json::from_str::<SnapshotV1>(row.get_ref(3)?.as_str()?)
                .with_context(|| format!("Reading v1 observation {id}"))?
                .convert()?;
            evidence::write(tx, &previous, &next)?;
            evidence::observe(tx, at)?;
            previous = next;
        }
    }
    evidence::write(tx, &previous, &current)?;
    if let Some(jobs) = state::read::<Vec<serde_json::Value>>(tx, "sync_jobs")? {
        write_jobs(tx, &jobs, None)?;
    }
    tx.execute_batch(
        "DROP TABLE old_observations;
         DELETE FROM state WHERE key IN ('snapshot','sync_jobs');",
    )?;
    Ok(())
}
