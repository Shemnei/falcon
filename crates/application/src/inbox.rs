use super::{runtime::Shared, work::Summary};
use chrono::{DateTime, Duration, Utc};
use falcon_core::{metrics::DateRange, model::*, query::WorkIndex};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::{Arc, Mutex},
};

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Params {
    developer: Option<String>,
    q: String,
    queue: String,
    sort: String,
    desc: u8,
    page: usize,
}
#[derive(Serialize)]
pub(crate) struct Entry {
    id: String,
    review: Option<&'static str>,
    attention: Vec<String>,
    blocked_days: Option<i64>,
    requested: bool,
    wait_since: Option<DateTime<Utc>>,
}

pub(super) struct Queue {
    at: DateTime<Utc>,
    developer: Option<String>,
    entries: Arc<Vec<Entry>>,
}
pub(super) type Cache = Mutex<Option<Queue>>;
impl Shared {
    pub fn inbox(&self, params: Params) -> anyhow::Result<serde_json::Value> {
        loop {
            let view = self.read();
            let workspace = &view.workspace;
            let now = Utc::now();
            let mut cache = workspace.inbox.lock().unwrap();
            if cache.as_ref().is_none_or(|q| {
                q.developer != params.developer || now - q.at >= Duration::minutes(1)
            }) {
                let history = if workspace
                    .snapshot
                    .edges
                    .iter()
                    .any(|e| e.relation == Relation::DependsOn)
                {
                    let Some(history) = self.history(
                        workspace,
                        &DateRange {
                            start: now - Duration::days(30),
                            end: now,
                        },
                    )?
                    else {
                        continue;
                    };
                    history
                } else {
                    Vec::new()
                };
                let entries = entries(
                    &workspace.snapshot,
                    workspace.work(),
                    &workspace.config,
                    params.developer.as_deref(),
                    &history,
                    now,
                );
                *cache = Some(Queue {
                    at: now,
                    developer: params.developer.clone(),
                    entries: Arc::new(entries),
                });
            }
            let entries = cache.as_ref().unwrap().entries.clone();
            drop(cache);
            return Ok(page(workspace.work(), &entries, &params));
        }
    }
}
fn reason(s: &str) -> &str {
    if s.starts_with("Block") {
        "Blocked"
    } else if s.starts_with("In progress") {
        "No recent update"
    } else {
        s
    }
}
fn page(index: &WorkIndex, entries: &[Entry], params: &Params) -> serde_json::Value {
    use serde_json::json;
    let attention = params.queue == "attention";
    let mut counts = [0usize; 2];
    let mut facets: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut filters: HashMap<_, Vec<_>> = HashMap::new();
    let mut terms = Vec::new();
    let tokens = falcon_core::search::tokens(&params.q.to_lowercase());
    for token in &tokens {
        match token.split_once(':') {
            Some((key @ ("source" | "scope" | "stage" | "kind" | "reason"), value)) => {
                filters.entry(key).or_default().push(value)
            }
            _ => terms.push(token),
        }
    }
    let mut rows = Vec::new();
    for e in entries {
        counts[0] += usize::from(e.review.is_some());
        counts[1] += usize::from(!e.attention.is_empty());
        if (attention && e.attention.is_empty()) || (!attention && e.review.is_none()) {
            continue;
        }
        let Some(i) = index.item(&e.id) else { continue };
        let reasons = || {
            e.review
                .into_iter()
                .filter(|_| !attention)
                .chain(e.attention.iter().filter(|_| attention).map(String::as_str))
        };
        let fields = [
            (
                "source",
                match i.source {
                    Source::GitHub => "GitHub",
                    Source::Jira => "Jira",
                    Source::Linear => "Linear",
                },
            ),
            ("scope", i.scope.as_str()),
            (
                "kind",
                if i.kind == Kind::Ticket {
                    "Ticket"
                } else {
                    "PR"
                },
            ),
            ("stage", i.stage.label()),
        ];
        for (k, v) in fields {
            facets.entry(k).or_default().insert(v);
        }
        facets
            .entry("reason")
            .or_default()
            .extend(reasons().map(reason));
        let matches = |k: &str, v: &str| {
            filters
                .get(k)
                .is_none_or(|values| values.contains(&v.to_lowercase().as_str()))
        };
        if !fields.iter().all(|(k, v)| matches(k, v))
            || !reasons().any(|r| matches("reason", reason(r)))
        {
            continue;
        }
        if !terms.is_empty() {
            let text = format!(
                "{} {} {}",
                i.title,
                i.key,
                reasons().collect::<Vec<_>>().join(" ")
            )
            .to_lowercase();
            if !terms.iter().all(|t| text.contains(t.as_str())) {
                continue;
            }
        }
        rows.push((i, e));
    }
    rows.sort_by(|(a, x), (b, y)| {
        let primary = match params.sort.as_str() {
            "Title" => a.title.cmp(&b.title),
            "Oldest update" => std::cmp::Ordering::Equal,
            _ if attention => y.blocked_days.cmp(&x.blocked_days),
            _ => y.requested.cmp(&x.requested).then_with(|| {
                (x.wait_since.is_none(), x.wait_since).cmp(&(y.wait_since.is_none(), y.wait_since))
            }),
        };
        let order = primary.then_with(|| (&a.updated_at, &a.key).cmp(&(&b.updated_at, &b.key)));
        if params.desc == 1 {
            order.reverse()
        } else {
            order
        }
    });
    let total = rows.len();
    let page = params.page.min(total.saturating_sub(1) / 50);
    #[derive(Serialize)]
    struct Row<'a> {
        #[serde(flatten)]
        entry: &'a Entry,
        item: Summary<'a>,
    }
    let rows: Vec<_> = rows
        .into_iter()
        .skip(page * 50)
        .take(50)
        .map(|(item, entry)| Row {
            entry,
            item: item.into(),
        })
        .collect();
    json!({"counts":counts,"facets":facets,"total":total,"rows":rows})
}

fn stale(s: &Snapshot) -> impl Fn(&Item) -> bool + '_ {
    let failed = s.failed_scopes();
    move |i| failed.contains(&(i.source, i.scope.as_str()))
}
fn entries(
    snapshot: &Snapshot,
    idx: &WorkIndex,
    config: &Config,
    developer: Option<&str>,
    history: &[Observation],
    now: DateTime<Utc>,
) -> Vec<Entry> {
    // Track the same prerequisite and condition across consecutive observations. A
    // missing edge, missing target, or failed source breaks the observed interval.
    let mut runs = HashMap::new();
    let mut index = falcon_core::query::HistoryIndex::default();
    for obs in history.iter().filter(|o| o.observed_at <= now) {
        let s = &obs.snapshot;
        let stale = stale(s);
        let targets = index.update(&s.items);
        let mut next = HashMap::new();
        for e in s.edges.iter().filter(|e| e.relation == Relation::DependsOn) {
            let (Some(i), Some(t)) = (targets.get(e.from.as_str()), targets.get(e.to.as_str()))
            else {
                continue;
            };
            if i.stage == Stage::Done
                || stale(i)
                || stale(t)
                || falcon_core::query::dependency_result(s, Some(t), e.condition.as_deref()).0
            {
                continue;
            }
            let key = (&e.from, &e.to, &e.condition);
            let (start, _) = runs
                .get(&key)
                .copied()
                .unwrap_or((obs.observed_at, obs.observed_at));
            next.insert(key, (start, obs.observed_at));
        }
        runs = next;
    }
    let user = config
        .users
        .iter()
        .find(|u| Some(u.name.as_str()) == developer);
    let mut rows = vec![];
    let stale = stale(snapshot);
    for item in snapshot.items.iter().filter(|i| i.stage != Stage::Done) {
        let requests = item.raw["reviewRequests"].as_array();
        let requested = user.is_some_and(|u| {
            item.source == Source::GitHub
                && requests.is_some_and(|rs| {
                    rs.iter().any(|r| {
                        r["login"]
                            .as_str()
                            .is_some_and(|g| u.has_identity(Source::GitHub, g))
                    })
                })
        });
        if developer.is_some() && !requested && !user.is_some_and(|u| u.participates(item)) {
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
            .filter(|e| !stale(item) && idx.item(&e.to).is_some_and(|t| !stale(t)))
            .filter_map(|e| runs.get(&(&e.from, &e.to, &e.condition)))
            .map(|(start, end)| (*end - *start).num_days())
            .max();
        if let Some(days) = blocked_days.filter(|d| *d >= 3) {
            attention.push(format!("Blocker observed across {days} days"));
        } else if !blockers.is_empty() && age.is_some_and(|d| d >= 3) {
            attention.push(format!("Blocked · no update for {} days", age.unwrap()));
        }
        if item.ci() == Some(Ci::Failed) {
            attention.push("Failed CI".into());
        }
        if item.merge_status() == Some("DIRTY") {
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
            items: vec![pr, target].into(),
            edges: vec![Edge {
                from: "pr".into(),
                to: "target".into(),
                relation: Relation::DependsOn,
                condition: None,
                evidence: String::new(),
            }]
            .into(),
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
        let queue = entries(
            &snap,
            &WorkIndex::new(&snap),
            &cfg,
            Some("Alex"),
            &history,
            now,
        );
        assert_eq!(queue.len(), 1);
        assert_eq!(queue[0].review, Some("Review requested from you"));
        assert_eq!(queue[0].blocked_days, Some(5));
        history[0].snapshot.errors.push(ScopeFailure {
            source: Source::GitHub,
            scope: "org/api".into(),
            message: "failed".into(),
        });
        let queue = entries(&snap, &WorkIndex::new(&snap), &cfg, None, &history, now);
        assert_eq!(queue.len(), 1);
        assert_eq!(queue[0].attention, ["Blocked · no update for 8 days"]);
    }
}
