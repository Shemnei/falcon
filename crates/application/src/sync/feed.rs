use super::{JobSummary, SyncJob};
use falcon_core::model::Source;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct JobsQuery {
    source: Option<Source>,
    scope: Option<String>,
    item_id: Option<String>,
    details: bool,
    page: usize,
    epoch: Option<u64>,
    since: Option<u64>,
}

/// Each published row remembers its last change, so a client can skip any
/// number of revisions. A removal/reorder invalidates positional page keys.
pub struct JobFeed {
    epoch: u64,
    revision: u64,
    reset_at: u64,
    rows: Vec<(u64, JobSummary)>,
}

#[derive(Serialize)]
pub struct JobsPage<'a> {
    epoch: u64,
    revision: u64,
    reset: bool,
    total: usize,
    pages: usize,
    scopes: Vec<ScopeStatus<'a>>,
    jobs: Vec<Detail<'a>>,
}
#[derive(Serialize)]
struct Detail<'a> {
    slot: usize,
    #[serde(flatten)]
    job: &'a JobSummary,
}
#[derive(Serialize)]
struct ScopeStatus<'a> {
    source: Source,
    scope: &'a str,
    failed: bool,
    description: String,
}

impl JobFeed {
    pub fn publish(epoch: u64, revision: u64, jobs: &[SyncJob], old: Option<&Self>) -> Self {
        let mut reset_at = old.map_or(revision, |o| o.reset_at);
        let rows: Vec<_> = jobs
            .iter()
            .filter(|j| j.state != "Superseded")
            .enumerate()
            .map(|(i, j)| {
                let job = j.summary();
                if let Some((changed, prev)) = old.and_then(|o| o.rows.get(i)) {
                    if prev == &job {
                        return (*changed, job);
                    }
                    if prev.scope != job.scope
                        || prev.source != job.source
                        || prev.item_id != job.item_id
                    {
                        reset_at = revision;
                    }
                }
                (revision, job)
            })
            .collect();
        if old.is_some_and(|o| o.rows.len() > rows.len()) {
            reset_at = revision;
        }
        Self {
            epoch,
            revision,
            reset_at,
            rows,
        }
    }
    pub fn page(&self, q: &JobsQuery) -> JobsPage<'_> {
        const SIZE: usize = 5;
        let since = q
            .since
            .filter(|s| q.epoch == Some(self.epoch) && (self.reset_at..=self.revision).contains(s));
        let mut result = JobsPage {
            epoch: self.epoch,
            revision: self.revision,
            reset: since.is_none(),
            total: 0,
            pages: 1,
            scopes: vec![],
            jobs: vec![],
        };
        let matching = self.rows.iter().enumerate().filter(|(_, (_, j))| {
            j.item_id == q.item_id
                && q.source.is_none_or(|s| s == j.source)
                && q.scope.as_ref().is_none_or(|s| s == &j.scope)
        });
        if q.details || q.scope.is_some() || q.item_id.is_some() {
            for (slot, (changed, job)) in matching {
                if result.total / SIZE == q.page && since.is_none_or(|s| *changed > s) {
                    result.jobs.push(Detail { slot, job });
                }
                result.total += 1;
            }
            result.pages = result.total.div_ceil(SIZE).max(1);
        } else {
            let mut groups = HashMap::<_, Vec<_>>::new();
            for (_, row) in matching {
                groups
                    .entry((row.1.source, row.1.scope.as_str()))
                    .or_default()
                    .push(row);
            }
            result.total = groups.len();
            for ((source, scope), rows) in groups {
                if since.is_some_and(|s| rows.iter().all(|(changed, _)| *changed <= s)) {
                    continue;
                }
                let jobs = rows.iter().map(|(_, j)| j);
                let has = |state: &str| jobs.clone().any(|j| j.state == state);
                let failed = has("Failed") || has("Partial");
                let state = if has("Running") {
                    "Running"
                } else if has("Queued") {
                    "Queued"
                } else if failed {
                    "Incomplete"
                } else if jobs.clone().any(|j| {
                    j.github
                        .as_ref()
                        .is_some_and(|g| !g.cursor.initialized || g.cursor.started.is_some())
                }) {
                    "Backfilling"
                } else {
                    "Up to date"
                };
                let error = jobs.clone().find_map(|j| {
                    j.error.as_ref().map(|e| {
                        let name = j.github.as_ref().map_or_else(
                            || format!("{source:?}"),
                            |g| format!("{:?}", g.component),
                        );
                        format!("{name}: {e}")
                    })
                });
                let note = error.or_else(|| {
                    jobs.filter_map(|j| j.github.as_ref())
                        .find(|g| g.cursor.started.is_some())
                        .map(|g| {
                            let target = g.cursor.target.clone().unwrap_or_else(|| {
                                format!("{} fetched · page {}", g.cursor.fetched, g.cursor.page)
                            });
                            format!("{:?}: {target}", g.component)
                        })
                });
                let description = note.map_or_else(
                    || state.into(),
                    |s| format!("{state} · {}", s.chars().take(180).collect::<String>()),
                );
                result.scopes.push(ScopeStatus {
                    source,
                    scope,
                    failed,
                    description,
                });
            }
        }
        result
    }
}
