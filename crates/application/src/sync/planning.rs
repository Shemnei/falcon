use super::*;
use crate::runtime::Runtime;
use std::collections::HashSet;

#[derive(Clone, Default)]
pub struct Rotation {
    github: Option<Scope>,
    ticket: Option<Scope>,
}
impl Rotation {
    pub fn advance(&mut self, scopes: &[Scope]) {
        for scope in scopes {
            let last = if scope.source == Source::GitHub {
                &mut self.github
            } else {
                &mut self.ticket
            };
            *last = Some(scope.clone());
        }
    }
}

pub struct Planner<'a> {
    runtime: &'a Runtime,
    index: JobIndex,
    connections: Connections,
    obsolete: HashSet<usize>,
}
impl<'a> Planner<'a> {
    pub fn new(runtime: &'a Runtime) -> Self {
        Self {
            runtime,
            index: JobIndex::new(&runtime.jobs),
            connections: Connections::new(&runtime.config),
            obsolete: HashSet::new(),
        }
    }
    fn records(&self, scope: &Scope) -> impl Iterator<Item = &SyncJob> {
        self.index
            .positions(scope)
            .iter()
            .map(|&n| &self.runtime.jobs[n])
    }
    pub fn plan_job(
        &self,
        scope: Scope,
        identity: ScopeIdentity,
        item: Option<Item>,
        full: bool,
    ) -> Job {
        let runtime = self.runtime;
        let previous = self.records(&scope).find(|j| {
            j.source == scope.source
                && j.item_id.is_none()
                && j.scope == scope.scope
                && j.identity.work == identity.work
        });
        let has_cache = !runtime
            .catalog
            .positions(&runtime.snapshot.items, &scope)
            .is_empty();
        let since = if full || !has_cache || item.is_some() {
            None
        } else {
            previous
                .and_then(|j| j.last_success.as_deref())
                .and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
                .map(|at| (at - chrono::Duration::minutes(5)).to_rfc3339())
        };
        Job {
            github: None,
            identity,
            item,
            scope,
            since,
            repository: None,
        }
    }

    pub fn github_jobs(
        &self,
        scope: &Scope,
        identity: &ScopeIdentity,
        full: bool,
        background: bool,
    ) -> Vec<Job> {
        self.github_jobs_at(
            scope,
            identity,
            full,
            background,
            chrono::Utc::now().timestamp(),
        )
    }
    fn github_jobs_at(
        &self,
        scope: &Scope,
        identity: &ScopeIdentity,
        full: bool,
        background: bool,
        now: i64,
    ) -> Vec<Job> {
        let runtime = self.runtime;
        let repository = runtime
            .snapshot
            .repositories
            .handles()
            .find(|r| r.name == scope.scope);
        GitHubComponent::ALL
            .into_iter()
            .filter_map(|component| {
                let previous = self.records(scope).find(|j| {
                    j.source == scope.source
                        && j.scope == scope.scope
                        && j.identity.work == identity.work
                        && j.state != "Superseded"
                        && j.github.as_ref().is_some_and(|g| g.component == component)
                });
                let mut progress =
                    previous
                        .and_then(|j| j.github.clone())
                        .unwrap_or(GitHubProgress {
                            component,
                            cursor: GitHubCursor::default(),
                            next_due: 0,
                        });
                if full {
                    progress.cursor = GitHubCursor::default();
                    progress.next_due = 0;
                }
                if !background {
                    progress.cursor.retry_after.clear();
                    progress.next_due = 0;
                }
                if background && progress.next_due > now {
                    return None;
                }
                let target = if component == GitHubComponent::PullRequestDetails {
                    let positions = runtime.catalog.positions(&runtime.snapshot.items, scope);
                    let eligible = || positions.iter().map(|&i| &runtime.snapshot.items[i]);
                    let current = progress
                        .cursor
                        .target
                        .as_ref()
                        .and_then(|id| eligible().find(|i| &i.id == id));
                    let target = current.or_else(|| {
                        eligible()
                            .filter(|i| {
                                if !full
                                    && i.raw["githubDetailError"].is_string()
                                    && progress
                                        .cursor
                                        .retry_after
                                        .get(&i.id)
                                        .is_some_and(|at| *at > now)
                                {
                                    return false;
                                }
                                full || i.head_checks().is_none_or(|checks| !checks.complete)
                                    || i.raw["githubDetailError"].is_string()
                                    || i.raw["githubDetailUpdatedAt"].as_str()
                                        != Some(i.updated_at.as_str())
                                    || (i.source_status == "OPEN"
                                        && i.raw["githubDetailFetchedAt"].as_i64().unwrap_or(0)
                                            + 120
                                            <= now)
                            })
                            .min_by_key(|i| {
                                (
                                    i.raw["githubDetailUpdatedAt"].is_string(),
                                    i.source_status != "OPEN",
                                    i.raw["githubDetailFetchedAt"].as_i64().unwrap_or(0),
                                )
                            })
                    });
                    target?;
                    if current.is_none()
                        && !full
                        && let Some(saved) = target.and_then(|i| {
                            serde_json::from_value::<GitHubCursor>(
                                i.raw["githubDetailCursor"].clone(),
                            )
                            .ok()
                        })
                    {
                        progress.cursor.page = saved.page;
                        progress.cursor.phase = saved.phase;
                        progress.cursor.after = saved.after;
                        progress.cursor.started = saved.started;
                        progress.cursor.version = saved.version;
                        progress.cursor.page_size = saved.page_size;
                    }
                    let version =
                        target.map(|i| format!("checks:{}:{}", i.updated_at, i.raw["headRefOid"]));
                    if progress.cursor.version != version
                        || (progress.cursor.phase > 0
                            && target.is_none_or(|i| i.head_checks().is_none_or(|c| c.complete)))
                    {
                        progress.cursor.phase = 0;
                        progress.cursor.page = 1;
                        progress.cursor.started = None;
                        progress.cursor.after = None;
                        progress.cursor.version = version;
                    }
                    progress.cursor.target = target.map(|i| i.id.clone());
                    target.cloned()
                } else {
                    None
                };
                if component == GitHubComponent::Upcoming {
                    let version =
                        super::completion::upcoming_version(repository.map(AsRef::as_ref));
                    if progress.cursor.version != version {
                        progress.cursor = GitHubCursor {
                            version,
                            ..Default::default()
                        };
                    }
                }
                if component == GitHubComponent::ReleaseDetails {
                    let active = progress
                        .cursor
                        .target
                        .as_ref()
                        .filter(|_| progress.cursor.started.is_some())
                        .and_then(|tag| {
                            repository
                                .as_ref()?
                                .releases
                                .value
                                .iter()
                                .find(|r| &r.tag == tag)
                        });
                    let release = active.or_else(|| {
                        repository.as_ref().and_then(|r| {
                            r.releases
                                .value
                                .iter()
                                .filter(|r| {
                                    if progress
                                        .cursor
                                        .retry_after
                                        .get(&r.tag)
                                        .is_some_and(|at| *at > now)
                                    {
                                        return false;
                                    }
                                    full || r
                                        .resolved_commit
                                        .status
                                        .last_success()
                                        .and_then(|at| {
                                            at.parse::<chrono::DateTime<chrono::Utc>>().ok()
                                        })
                                        .is_none_or(|at| at.timestamp() + 3600 <= now)
                                        || !r.inventory.status.is_fresh()
                                        || (repository.as_ref().is_some_and(|repo| {
                                            repo.releases
                                                .value
                                                .last()
                                                .is_some_and(|last| last.tag != r.tag)
                                        }) && !r.pull_requests.status.is_fresh())
                                })
                                .min_by_key(|r| {
                                    r.resolved_commit.status.last_success().unwrap_or("")
                                })
                        })
                    });
                    let tag = release?.tag.clone();
                    let version = super::completion::release_version(repository?, &tag)?;
                    if active.is_none() || progress.cursor.version.as_ref() != Some(&version) {
                        // A deleted target must not lend its frozen SHAs to another release.
                        let saved = progress
                            .cursor
                            .continuations
                            .remove(&tag)
                            .filter(|saved| saved["version"] == version)
                            .unwrap_or_default();
                        progress.cursor.phase =
                            saved["phase"].as_u64().unwrap_or_default() as usize;
                        progress.cursor.data = saved["data"].clone();
                        progress.cursor.started = None;
                    }
                    progress.cursor.version = Some(version);
                    progress.cursor.target = Some(tag);
                }
                Some(Job {
                    github: Some(GitHubJob { progress, target }),
                    identity: identity.clone(),
                    item: None,
                    scope: scope.clone(),
                    since: None,
                    repository: repository.cloned(),
                })
            })
            .collect()
    }

    pub fn scope_jobs(
        &mut self,
        scope: Scope,
        item: Option<Item>,
        full: bool,
        retry: bool,
        background: bool,
    ) -> Vec<Job> {
        let identity = self
            .connections
            .get(&scope)
            .expect("configured scope")
            .clone();
        let incomplete = |j: &SyncJob| {
            j.scope == scope.scope
                && j.source == scope.source
                && j.item_id.is_none()
                && j.identity.work == identity.work
                && matches!(j.state.as_str(), "Failed" | "Partial")
        };
        if scope.source != Source::GitHub || item.is_some() {
            return if !retry || self.records(&scope).any(incomplete) {
                vec![self.plan_job(scope, identity, item, full)]
            } else {
                vec![]
            };
        }
        let mut planned = self.github_jobs(&scope, &identity, full, background);
        let mut rediscover = Vec::new();
        if retry {
            planned.retain(|job| {
                self.records(&scope).filter(|j| incomplete(j)).any(|j| {
                    j.github.as_ref().map(|g| g.component)
                        == job.github.as_ref().map(|g| g.progress.component)
                })
            });
            for &n in self.index.positions(&scope) {
                let j = &self.runtime.jobs[n];
                if !incomplete(j) {
                    continue;
                }
                let Some(component) = j.github.as_ref().map(|g| g.component) else {
                    continue;
                };
                let parent = match component {
                    GitHubComponent::PullRequestDetails => GitHubComponent::PullRequests,
                    GitHubComponent::ReleaseDetails => GitHubComponent::Releases,
                    _ => continue,
                };
                if planned
                    .iter()
                    .any(|job| job.github.as_ref().unwrap().progress.component == component)
                {
                    continue;
                }
                rediscover.push(parent);
                self.obsolete.insert(n);
            }
            if !rediscover.is_empty() {
                // Restart only the missing target's list, bypassing its incremental watermark.
                planned.retain(|job| {
                    !rediscover.contains(&job.github.as_ref().unwrap().progress.component)
                });
                planned.extend(
                    self.github_jobs(&scope, &identity, true, false)
                        .into_iter()
                        .filter(|job| {
                            rediscover.contains(&job.github.as_ref().unwrap().progress.component)
                        }),
                );
                tracing::info!(scope = %scope.scope, components = ?rediscover, "Retrying discovery because detail work has no eligible cached target");
            }
        }
        planned
    }

    /// Stage cursor changes independently so a failed queue write cannot publish
    /// phantom jobs or discard the previous retry state.
    pub fn queue(self, jobs: &[Job]) -> anyhow::Result<Vec<SyncJob>> {
        let mut records = self.runtime.jobs.clone();
        for job in jobs {
            let item_id = job.item.as_ref().map(|i| i.id.clone());
            let github = job.github.as_ref().map(|g| g.progress.clone());
            let existing = self.index.positions(&job.scope).iter().copied().find(|&n| {
                let r = &records[n];
                r.item_id == item_id
                    && r.github.as_ref().map(|g| g.component)
                        == github.as_ref().map(|g| g.component)
            });
            let last_success = existing
                .map(|n| &records[n])
                .filter(|r| r.identity.work == job.identity.work)
                .and_then(|r| r.last_success.clone());
            let record = SyncJob {
                github,
                item_id,
                identity: job.identity.clone(),
                delivery_revoked: false,
                source: job.scope.source,
                scope: job.scope.scope.clone(),
                state: "Queued".into(),
                last_success,
                error: None,
            };
            if let Some(n) = existing {
                records[n] = record;
            } else {
                records.push(record);
            }
        }
        if !self.obsolete.is_empty() {
            records = records
                .into_iter()
                .enumerate()
                .filter_map(|(n, r)| (!self.obsolete.contains(&n)).then_some(r))
                .collect();
        }
        self.runtime.store.save_jobs(&records)?;
        Ok(records)
    }

    /// Rotate against the entire configured list, including scopes that have
    /// stopped being due since the last tick. A due list is sufficient; when only
    /// detail jobs remain, require a real target before consuming a rotation slot.
    pub fn automatic(&self, rotation: &Rotation, now: i64, cooldown: i64) -> Vec<Scope> {
        fn rotate(scopes: &mut [Scope], previous: &Option<Scope>) {
            if let Some(n) = previous
                .as_ref()
                .and_then(|p| scopes.iter().position(|s| s == p))
            {
                scopes.rotate_left(n + 1);
            }
        }
        let (mut github, mut tickets): (Vec<_>, Vec<_>) =
            falcon_sources::scopes(&self.runtime.config)
                .into_iter()
                .partition(|s| s.source == Source::GitHub);
        rotate(&mut github, &rotation.github);
        rotate(&mut tickets, &rotation.ticket);
        tickets.truncate(usize::from(self.runtime.background_refresh));
        if !self.runtime.github_refresh || cooldown > now {
            return tickets;
        }
        tickets.extend(
            github
                .into_iter()
                .filter(|scope| {
                    let identity = self.connections.get(scope).expect("configured scope");
                    let mut detail_due = false;
                    for component in GitHubComponent::ALL {
                        let previous = self
                            .records(scope)
                            .filter(|r| r.state != "Superseded" && r.identity.work == identity.work)
                            .filter_map(|r| r.github.as_ref())
                            .find(|g| g.component == component);
                        if previous.is_some_and(|g| g.next_due > now) {
                            continue;
                        }
                        if !matches!(
                            component,
                            GitHubComponent::PullRequestDetails | GitHubComponent::ReleaseDetails
                        ) {
                            return true;
                        }
                        detail_due = true;
                    }
                    detail_due
                        && !self
                            .github_jobs_at(scope, identity, false, true, now)
                            .is_empty()
                })
                .take(8),
        );
        tickets
    }
}
