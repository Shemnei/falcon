use falcon_core::model::*;
use falcon_sources::{
    Connections, GitHubComponent, GitHubCursor, GitHubJob, GitHubProgress, Job, Scope,
    ScopeIdentity, ScopeResult,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Positions stay stable while a batch holds the writer. Settings changes
/// between batches may revoke identities, so always recheck the record.
pub struct JobIndex(HashMap<Scope, Vec<usize>>);
impl JobIndex {
    pub fn new(records: &[SyncJob]) -> Self {
        let mut entries = HashMap::<_, Vec<_>>::new();
        for (i, r) in records.iter().enumerate() {
            entries
                .entry(Scope {
                    source: r.source,
                    scope: r.scope.clone(),
                })
                .or_default()
                .push(i);
        }
        Self(entries)
    }
    fn positions(&self, scope: &Scope) -> &[usize] {
        self.0.get(scope).map_or(&[], Vec::as_slice)
    }
    fn find(&self, records: &[SyncJob], job: &Job) -> Option<usize> {
        self.positions(&job.scope)
            .iter()
            .copied()
            .find(|&n| records[n].matches(job))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SyncJob {
    #[serde(default)]
    pub github: Option<GitHubProgress>,
    #[serde(default)]
    pub item_id: Option<String>,
    pub identity: ScopeIdentity,
    /// Monotonic for this job: restoring a branch cannot restore revoked publication.
    pub delivery_revoked: bool,
    pub source: Source,
    pub scope: String,
    pub state: String,
    pub last_success: Option<String>,
    pub error: Option<String>,
}

impl SyncJob {
    pub fn matches(&self, job: &Job) -> bool {
        self.source == job.scope.source
            && self.scope == job.scope.scope
            && self.item_id.as_deref() == job.item.as_ref().map(|i| i.id.as_str())
            && self.identity == job.identity
            && self.github.as_ref().map(|g| g.component)
                == job.github.as_ref().map(|g| g.progress.component)
    }
}

mod planning;
pub use planning::*;
mod completion;
pub use completion::*;
mod catalog;
pub use catalog::Catalog;
mod feed;
pub use feed::{JobFeed, JobsQuery};
/// A read-only projection of progress; never send continuation data or seen IDs.
#[derive(Serialize, PartialEq)]
struct JobSummary {
    source: Source,
    scope: String,
    state: String,
    item_id: Option<String>,
    last_success: Option<String>,
    error: Option<String>,
    github: Option<ProgressSummary>,
}
#[derive(Serialize, PartialEq)]
struct ProgressSummary {
    component: GitHubComponent,
    next_due: i64,
    cursor: CursorSummary,
}
#[derive(Serialize, PartialEq)]
struct CursorSummary {
    page: usize,
    started: Option<String>,
    initialized: bool,
    target: Option<String>,
    fetched: usize,
}
impl SyncJob {
    fn summary(&self) -> JobSummary {
        JobSummary {
            source: self.source,
            scope: self.scope.clone(),
            state: self.state.clone(),
            item_id: self.item_id.clone(),
            last_success: self.last_success.clone(),
            error: self.error.clone(),
            github: self.github.as_ref().map(|g| ProgressSummary {
                component: g.component,
                next_due: g.next_due,
                cursor: CursorSummary {
                    page: g.cursor.page,
                    started: g.cursor.started.clone(),
                    initialized: g.cursor.initialized,
                    target: g.cursor.target.clone(),
                    fetched: g.cursor.fetched,
                },
            }),
        }
    }
}
