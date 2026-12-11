use crate::api::{ApiError, ApiResult, AppState};
use axum::{
    Json,
    extract::{Query, State},
    http::StatusCode,
};
use chrono::{DateTime, Duration, Utc};
use falcon_core::{metrics::DateRange, model::*, query::WorkIndex};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Deserialize)]
pub(crate) struct Params {
    developer: Option<String>,
}
#[derive(Serialize)]
pub(crate) struct Entry {
    id: String,
    review: Option<&'static str>,
    attention: Vec<String>,
    blockers: Vec<Edge>,
    blocked_days: Option<i64>,
    requested: bool,
    wait_since: Option<DateTime<Utc>>,
}

pub(crate) async fn get(
    State(state): State<AppState>,
    Query(params): Query<Params>,
) -> ApiResult<Json<Vec<Entry>>> {
    tokio::task::spawn_blocking(move || {
        let now = Utc::now();
        let (snapshot, config, history) = {
            let runtime = state.runtime.lock().expect("runtime lock");
            let history = if runtime
                .snapshot
                .edges
                .iter()
                .any(|e| e.relation == Relation::DependsOn)
            {
                runtime.store.observations(&DateRange {
                    start: now - Duration::days(30),
                    end: now,
                })?
            } else {
                vec![]
            };
            (runtime.snapshot.clone(), runtime.config.clone(), history)
        };
        Ok(Json(entries(
            &snapshot,
            &config,
            params.developer.as_deref(),
            &history,
            now,
        )))
    })
    .await
    .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
}

fn stale(s: &Snapshot, i: &Item) -> bool {
    let prefix = format!("{:?} {}:", i.source, i.scope);
    s.errors.iter().any(|e| e.starts_with(&prefix))
}
fn entries(
    snapshot: &Snapshot,
    config: &Config,
    developer: Option<&str>,
    history: &[Observation],
    now: DateTime<Utc>,
) -> Vec<Entry> {
    // Track the same prerequisite and condition across consecutive observations. A
    // missing edge, missing target, or failed source breaks the observed interval.
    let mut runs = HashMap::new();
    for obs in history.iter().filter(|o| o.observed_at <= now) {
        let s = &obs.snapshot;
        let idx = WorkIndex::new(s);
        let targets: HashMap<_, _> = s.items.iter().map(|i| (&i.id, i)).collect();
        let mut next = HashMap::new();
        for i in s
            .items
            .iter()
            .filter(|i| i.stage != Stage::Done && !stale(s, i))
        {
            for e in idx.blockers(&i.id) {
                if !targets.get(&e.to).is_some_and(|t| !stale(s, t)) {
                    continue;
                }
                let key = (&e.from, &e.to, &e.condition);
                let (start, _) = runs
                    .get(&key)
                    .copied()
                    .unwrap_or((obs.observed_at, obs.observed_at));
                next.insert(key, (start, obs.observed_at));
            }
        }
        runs = next;
    }
    let idx = WorkIndex::new(snapshot);
    let targets: HashMap<_, _> = snapshot.items.iter().map(|i| (&i.id, i)).collect();
    let user = config
        .users
        .iter()
        .find(|u| Some(u.name.as_str()) == developer);
    let mut rows = vec![];
    for item in snapshot.items.iter().filter(|i| i.stage != Stage::Done) {
        let requests = item.raw["reviewRequests"].as_array();
        let requested = user.is_some_and(|u| {
            item.source == Source::GitHub
                && requests.is_some_and(|rs| {
                    rs.iter().any(|r| {
                        u.github
                            .iter()
                            .any(|g| Some(g.as_str()) == r["login"].as_str())
                    })
                })
        });
        if developer.is_some()
            && !requested
            && !user.is_some_and(|u| {
                let ids = match item.source {
                    Source::GitHub => &u.github,
                    Source::Jira => &u.jira,
                    Source::Linear => &u.linear,
                };
                item.people.iter().any(|p| ids.contains(p))
            })
        {
            continue;
        }
        let review = if item.stage == Stage::Review
            && (item.kind == Kind::Ticket
                || (item.raw["isDraft"].as_bool() != Some(true)
                    && (requests.is_some_and(|r| !r.is_empty())
                        || !matches!(
                            item.raw["reviewDecision"].as_str(),
                            Some("APPROVED" | "CHANGES_REQUESTED")
                        ))))
        {
            Some(if requested {
                "Review requested from you"
            } else if requests.is_some_and(|r| !r.is_empty()) {
                "Review requested"
            } else {
                "Available for review"
            })
        } else {
            None
        };
        let age = DateTime::parse_from_rfc3339(&item.updated_at)
            .ok()
            .map(|d| (now - d.to_utc()).num_days().max(0));
        let mut attention = vec![];
        let blockers = idx.blockers(&item.id);
        let blocked_days = blockers
            .iter()
            .filter(|e| {
                !stale(snapshot, item) && targets.get(&e.to).is_some_and(|t| !stale(snapshot, t))
            })
            .filter_map(|e| runs.get(&(&e.from, &e.to, &e.condition)))
            .map(|(start, end)| (*end - *start).num_days())
            .max();
        if let Some(days) = blocked_days.filter(|d| *d >= 3) {
            attention.push(format!("Blocker observed across {days} days"));
        } else if !blockers.is_empty() && age.is_some_and(|d| d >= 3) {
            attention.push(format!("Blocked · no update for {} days", age.unwrap()));
        }
        if item
            .ci
            .as_deref()
            .is_some_and(|ci| ci.starts_with("Failed"))
        {
            attention.push("Failed CI".into());
        }
        if item.merge_status.as_deref() == Some("DIRTY") {
            attention.push("Merge conflicts".into());
        }
        if item.stage == Stage::InProgress && age.is_some_and(|d| d >= 7) {
            attention.push(format!("In progress · no update for {} days", age.unwrap()));
        }
        if review.is_some() || !attention.is_empty() || !blockers.is_empty() {
            rows.push(Entry {
                id: item.id.clone(),
                review,
                attention,
                blockers: blockers.into_iter().cloned().collect(),
                blocked_days,
                requested,
                wait_since: review.and_then(|_| {
                    falcon_core::review_metrics::waiting_since(
                        item,
                        user.filter(|_| requested).map(|u| u.github.as_slice()),
                        now,
                    )
                }),
            });
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blocker_age_requires_repeat_observations_and_resets_after_source_failure() {
        let now = Utc::now();
        let pr:Item=serde_json::from_value(serde_json::json!({"id":"pr","key":"PR","title":"Review me","source":"GitHub","scope":"org/api","url":"","kind":"PullRequest","stage":"Review","source_status":"OPEN","people":[],"description":"","updated_at":(now-Duration::days(8)).to_rfc3339(),"raw":{"reviewRequests":[{"login":"alex"}]}})).unwrap();
        let target = Item {
            id: "target".into(),
            stage: Stage::Backlog,
            ..pr.clone()
        };
        let snap = Snapshot {
            items: vec![pr, target],
            edges: vec![Edge {
                from: "pr".into(),
                to: "target".into(),
                relation: Relation::DependsOn,
                condition: None,
                evidence: String::new(),
            }],
            ..Default::default()
        };
        let mut history = vec![
            Observation {
                observed_at: now - Duration::days(5),
                snapshot: snap.clone(),
            },
            Observation {
                observed_at: now,
                snapshot: snap.clone(),
            },
        ];
        let cfg = Config {
            users: vec![Developer {
                name: "Alex".into(),
                github: vec!["alex".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        let queue = entries(&snap, &cfg, Some("Alex"), &history, now);
        assert_eq!(queue.len(), 1);
        assert_eq!(queue[0].review, Some("Review requested from you"));
        assert_eq!(queue[0].blocked_days, Some(5));
        history[0]
            .snapshot
            .errors
            .push("GitHub org/api: failed".into());
        let queue = entries(&snap, &cfg, None, &history, now);
        assert_eq!(queue.len(), 1);
        assert_eq!(queue[0].attention, ["Blocked · no update for 8 days"]);
    }
}
