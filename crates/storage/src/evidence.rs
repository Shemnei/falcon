use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Utc};
use falcon_core::{metrics::DateRange, model::*};
use rusqlite::{Connection, Transaction, params};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub(super) struct Metadata {
    pub synced_at: String,
    pub errors: Vec<ScopeFailure>,
    lengths: [usize; 3],
}

// Repository headers sort before their child slots. Lengths also encode
// deletions when replay skips one or more intervening observations.
#[derive(Serialize, Deserialize)]
struct Header {
    name: String,
    notes: Vec<String>,
    statuses: [EvidenceState; 4],
    lengths: [usize; 3],
}
const STRIDE: usize = 1 << 32;

fn repositories(
    tx: &Transaction<'_>,
    old: &Records<Repository>,
    new: &Records<Repository>,
) -> Result<()> {
    let mut header=tx.prepare_cached("INSERT INTO cache_records(kind,position,id,value) VALUES ('repository',?,?,?) ON CONFLICT(kind,position) DO UPDATE SET value=excluded.value WHERE value<>excluded.value")?;
    for pos in new.changes(old).take_while(|&n| n < old.len()) {
        if pos >= new.len() || new[pos].name != old[pos].name {
            tx.execute(
                "DELETE FROM cache_records WHERE kind='repository' AND position=?",
                [pos as i64],
            )?;
        }
    }
    let mut upsert=tx.prepare_cached("INSERT INTO cache_records(kind,position,id,value) VALUES (?1,?2,?2,?3) ON CONFLICT(kind,position) DO UPDATE SET value=excluded.value WHERE value<>excluded.value")?;
    let mut delete =
        tx.prepare_cached("DELETE FROM cache_records WHERE kind=? AND position>=? AND position<?")?;
    let empty = Repository::default();
    for pos in new.changes(old) {
        let a = if pos < old.len() { &old[pos] } else { &empty };
        let b = if pos < new.len() { &new[pos] } else { &empty };
        if pos < new.len() {
            let metadata = Header {
                name: b.name.clone(),
                notes: b.notes.clone(),
                statuses: [
                    b.releases.status.clone(),
                    b.deployments.status.clone(),
                    b.advisories.status.clone(),
                    b.upcoming.status.clone(),
                ],
                lengths: [
                    b.releases.value.len(),
                    b.deployments.value.len(),
                    b.advisories.value.len(),
                ],
            };
            header
                .execute(params![
                    pos as i64,
                    b.name,
                    serde_json::to_string(&metadata)?
                ])
                .with_context(|| {
                    format!("Saving cache record kind=\"repository\" id={:?}", b.name)
                })?;
        }
        fn children<T: Serialize + PartialEq>(
            kind: &str,
            pos: usize,
            a: &Records<T>,
            b: &Records<T>,
            upsert: &mut rusqlite::Statement,
            delete: &mut rusqlite::Statement,
        ) -> Result<()> {
            ensure!(
                b.len() <= STRIDE && pos < i32::MAX as usize,
                "Repository cache slot overflow"
            );
            let base = pos * STRIDE;
            if b.len() < a.len() {
                delete.execute(params![
                    kind,
                    (base + b.len()) as i64,
                    (base + a.len()) as i64
                ])?;
            }
            for i in b.changes(a).take_while(|&i| i < b.len()) {
                let v = &b[i];
                if a.get(i) != Some(v) {
                    upsert.execute(params![kind, (base + i) as i64, serde_json::to_string(v)?])?;
                }
            }
            Ok(())
        }
        children(
            "repository:release",
            pos,
            &a.releases.value,
            &b.releases.value,
            &mut upsert,
            &mut delete,
        )?;
        children(
            "repository:deployment",
            pos,
            &a.deployments.value,
            &b.deployments.value,
            &mut upsert,
            &mut delete,
        )?;
        children(
            "repository:advisory",
            pos,
            &a.advisories.value,
            &b.advisories.value,
            &mut upsert,
            &mut delete,
        )?;
        // A nullable slot distinguishes a missing candidate from an unchanged one.
        if pos >= new.len() {
            delete.execute(params!["repository:upcoming", pos as i64, (pos + 1) as i64])?;
        } else if pos >= old.len() || a.upcoming.value != b.upcoming.value {
            upsert.execute(params![
                "repository:upcoming",
                pos as i64,
                serde_json::to_string(&b.upcoming.value)?
            ])?;
        }
    }
    Ok(())
}

pub(super) fn load(db: &Connection, s: &mut Snapshot) -> Result<()> {
    let mut stmt =
        db.prepare("SELECT kind,position,value FROM cache_records ORDER BY kind,position")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        apply(
            s,
            row.get_ref(0)?.as_str()?,
            row.get::<_, i64>(1)?.try_into()?,
            row.get_ref(2)?.as_str()?,
        )?;
    }
    Ok(())
}

fn apply(s: &mut Snapshot, kind: &str, pos: usize, json: &str) -> Result<()> {
    fn put<T: serde::de::DeserializeOwned>(
        rows: &mut Records<T>,
        pos: usize,
        json: &str,
    ) -> Result<()> {
        ensure!(
            pos <= rows.len(),
            "Non-contiguous evidence at position {pos}"
        );
        let value = serde_json::from_str(json)?;
        if pos == rows.len() {
            rows.push(value);
        } else {
            rows.replace_shared(pos, value.into());
        }
        Ok(())
    }
    match kind {
        "item" => put(&mut s.items, pos, json),
        "edge" => put(&mut s.edges, pos, json),
        "repository" => {
            ensure!(pos <= s.repositories.len(), "Missing repository header");
            if pos == s.repositories.len() {
                s.repositories.push(Repository::default());
            }
            let r = &mut s.repositories[pos];
            let h: Header = serde_json::from_str(json)?;
            r.name = h.name;
            r.notes = h.notes;
            [
                r.releases.status,
                r.deployments.status,
                r.advisories.status,
                r.upcoming.status,
            ] = h.statuses;
            r.releases.value.truncate(h.lengths[0]);
            r.deployments.value.truncate(h.lengths[1]);
            r.advisories.value.truncate(h.lengths[2]);
            Ok(())
        }
        "repository:upcoming" => {
            ensure!(pos < s.repositories.len(), "Missing repository header");
            s.repositories[pos].upcoming.value = serde_json::from_str(json)?;
            Ok(())
        }
        "repository:release" | "repository:deployment" | "repository:advisory" => {
            ensure!(
                pos / STRIDE < s.repositories.len(),
                "Missing repository header"
            );
            let r = &mut s.repositories[pos / STRIDE];
            let slot = pos % STRIDE;
            match kind {
                "repository:release" => put(&mut r.releases.value, slot, json),
                "repository:deployment" => put(&mut r.deployments.value, slot, json),
                _ => put(&mut r.advisories.value, slot, json),
            }
        }
        _ => anyhow::bail!("Unknown record kind {kind}"),
    }
}

pub(super) fn write(tx: &Transaction<'_>, old: &Snapshot, new: &Snapshot) -> Result<()> {
    fn patch<T: Serialize>(
        tx: &Transaction<'_>,
        kind: &str,
        old: &Records<T>,
        new: &Records<T>,
        key: impl Fn(usize, &T) -> String,
    ) -> Result<()> {
        if new.shared_with(old) {
            return Ok(());
        }
        // Free moved identities first so that reorders never collide with their old slots.
        let mut delete =
            tx.prepare_cached("DELETE FROM cache_records WHERE kind=? AND position=?")?;
        for i in new.changes(old) {
            if i < old.len() && (i >= new.len() || key(i, &old[i]) != key(i, &new[i])) {
                delete.execute(params![kind, i as i64])?;
            }
        }
        let mut upsert=tx.prepare_cached("INSERT INTO cache_records(kind,position,id,value) VALUES (?,?,?,?) ON CONFLICT(kind,position) DO UPDATE SET value=excluded.value WHERE value<>excluded.value")?;
        for i in new.changes(old).take_while(|&i| i < new.len()) {
            let id = key(i, &new[i]);
            upsert
                .execute(params![kind, i as i64, id, serde_json::to_string(&new[i])?])
                .with_context(|| format!("Saving cache record kind={kind:?} id={id:?}"))?;
        }
        Ok(())
    }
    patch(tx, "item", &old.items, &new.items, |_, i| i.id.clone())?;
    patch(tx, "edge", &old.edges, &new.edges, |n, _| n.to_string())?;
    repositories(tx, &old.repositories, &new.repositories)?;
    let meta = Metadata {
        synced_at: new.synced_at.clone(),
        errors: new.errors.clone(),
        lengths: [new.items.len(), new.edges.len(), new.repositories.len()],
    };
    crate::state::write(tx, "snapshot_meta", &meta)
}

pub(super) fn observe(tx: &Transaction<'_>, at: DateTime<Utc>) -> Result<()> {
    tx.execute("INSERT INTO observations(observed_at_seconds,observed_at_nanos,metadata) SELECT ?,?,value FROM state WHERE key='snapshot_meta'",params![at.timestamp(),at.timestamp_subsec_nanos()])?;
    let id = tx.last_insert_rowid();
    // Dirty slots accumulate across background jobs, settings changes and restarts.
    // A changed-then-restored record still has the same observed version.
    // CROSS JOIN pins dirty as the outer loop even before SQLite has statistics.
    tx.execute("UPDATE versions SET until=? WHERE rowid IN (
        SELECT v.rowid FROM dirty d CROSS JOIN versions v INDEXED BY live_version ON v.kind=d.kind AND v.position=d.position AND v.until IS NULL
        LEFT JOIN cache_records c ON c.kind=d.kind AND c.position=d.position
        WHERE c.value IS NOT v.value)",[id])?;
    tx.execute("INSERT INTO versions(kind,position,since,value)
        SELECT d.kind,d.position,?,c.value FROM dirty d CROSS JOIN cache_records c USING(kind,position)
        WHERE NOT EXISTS (SELECT 1 FROM versions v WHERE v.kind=d.kind AND v.position=d.position AND v.until IS NULL)",[id])?;
    tx.execute("DELETE FROM dirty", [])?;
    Ok(())
}

pub(super) fn history(db: &Connection, range: &DateRange) -> Result<Vec<Observation>> {
    let tx = db.unchecked_transaction()?;
    let mut current = Snapshot::default();
    load(&tx, &mut current)?;
    replay(&tx, range, current)
}

/// Walk backwards from the pinned cache. Undo unobserved (dirty) slots first,
/// then only versions whose validity ended between the two requested commits.
pub(super) fn replay(
    tx: &Connection,
    range: &DateRange,
    mut snapshot: Snapshot,
) -> Result<Vec<Observation>> {
    let mut select=tx.prepare("SELECT id,observed_at_seconds,observed_at_nanos,metadata FROM observations WHERE id IN (
        SELECT id FROM observations WHERE (observed_at_seconds,observed_at_nanos)>=(?1,?2) AND (observed_at_seconds,observed_at_nanos)<(?3,?4)
        UNION ALL SELECT id FROM (SELECT id FROM observations WHERE (observed_at_seconds,observed_at_nanos)<(?1,?2) ORDER BY observed_at_seconds DESC,observed_at_nanos DESC,id DESC LIMIT 1)
        UNION ALL SELECT id FROM (SELECT id FROM observations WHERE (observed_at_seconds,observed_at_nanos)>=(?3,?4) ORDER BY observed_at_seconds,observed_at_nanos,id LIMIT 1)
    ) ORDER BY id DESC")?;
    let times = select
        .query_map(
            params![
                range.start.timestamp(),
                range.start.timestamp_subsec_nanos(),
                range.end.timestamp(),
                range.end.timestamp_subsec_nanos()
            ],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, u32>(2)?,
                    r.get::<_, String>(3)?,
                ))
            },
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if times.is_empty() {
        return Ok(Vec::new());
    }
    let mut previous: i64 = tx.query_row("SELECT max(id) FROM observations", [], |r| r.get(0))?;
    let mut dirty=tx.prepare("SELECT v.kind,v.position,v.value FROM dirty d CROSS JOIN versions v INDEXED BY live_version ON v.kind=d.kind AND v.position=d.position WHERE v.until IS NULL ORDER BY d.kind,d.position")?;
    let mut rows = dirty.query([])?;
    while let Some(row) = rows.next()? {
        apply(
            &mut snapshot,
            row.get_ref(0)?.as_str()?,
            row.get::<_, i64>(1)?.try_into()?,
            row.get_ref(2)?.as_str()?,
        )?;
    }
    let mut delta=tx.prepare("WITH slots AS MATERIALIZED (
        SELECT rowid AS slot,kind,position FROM versions INDEXED BY version_end WHERE until>?2 AND until<=?1 AND since<=?2 ORDER BY kind,position
    ) SELECT v.kind,v.position,v.value FROM slots s CROSS JOIN versions v ON v.rowid=s.slot")?;
    let mut history = Vec::with_capacity(times.len());
    for (id, seconds, nanos, json) in times {
        let meta: Metadata = serde_json::from_str(&json)?;
        let [items, edges, repos] = meta.lengths;
        snapshot.items.truncate(items);
        snapshot.edges.truncate(edges);
        snapshot.repositories.truncate(repos);
        let mut rows = delta.query(params![previous, id])?;
        while let Some(row) = rows.next()? {
            apply(
                &mut snapshot,
                row.get_ref(0)?.as_str()?,
                row.get::<_, i64>(1)?.try_into()?,
                row.get_ref(2)?.as_str()?,
            )?;
        }
        previous = id;
        ensure!(
            [
                snapshot.items.len(),
                snapshot.edges.len(),
                snapshot.repositories.len()
            ] == meta.lengths,
            "Incomplete observation {id}"
        );
        snapshot.synced_at = meta.synced_at;
        snapshot.errors = meta.errors;
        history.push(Observation {
            observed_at: DateTime::from_timestamp(seconds, nanos)
                .context("Invalid observation timestamp")?,
            snapshot: snapshot.clone(),
        });
    }
    history.reverse();
    history.sort_by_key(|s| s.observed_at);
    Ok(history)
}
