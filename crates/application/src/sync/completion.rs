use super::*;

// A release comparison is relative to the preceding published tag. Discovery
// can replace either side of that comparison while enrichment is in flight.
pub(super) fn release_version(repo: &Repository, tag: &str) -> Option<String> {
    let mut releases = repo.releases.value.iter();
    let target = releases.find(|r| r.tag == tag)?;
    Some(serde_json::json!([target.identity(), releases.next().map(Release::baseline)]).to_string())
}
pub(super) fn upcoming_version(repo: Option<&Repository>) -> Option<String> {
    repo?
        .releases
        .value
        .first()
        .map(|r| serde_json::json!(r.baseline()).to_string())
}
pub struct Batch<'a> {
    runtime: &'a mut crate::runtime::Runtime,
    connections: Connections,
    index: JobIndex,
}
impl<'a> Batch<'a> {
    pub fn new(runtime: &'a mut crate::runtime::Runtime) -> Self {
        Self {
            connections: Connections::new(&runtime.config),
            index: JobIndex::new(&runtime.jobs),
            runtime,
        }
    }
    pub fn apply(
        &mut self,
        jobs: &[Job],
        updates: Vec<falcon_sources::Update>,
        completed: &mut usize,
        started: &str,
    ) -> anyhow::Result<()> {
        use falcon_sources::Update;
        let mut changed = Vec::with_capacity(updates.len());
        for update in updates {
            let (index, status) = match update {
                Update::Started(i) => (i, self.start(&jobs[i])),
                Update::Finished(i, result) => {
                    *completed += 1;
                    if let Some(n) = self.index.find(&self.runtime.jobs, &jobs[i]) {
                        changed.push(n);
                    }
                    (i, self.complete(&jobs[i], *result, started))
                }
            };
            let job = &jobs[index];
            if matches!(status, "Partial" | "Failed") {
                tracing::warn!(source=?job.scope.source,scope=%job.scope.scope,component=?job.github.as_ref().map(|g|g.progress.component),status,"Source job did not complete successfully");
            }
            self.runtime.status = format!(
                "Sync {completed}/{} · {:?} {} · {status}",
                jobs.len(),
                job.scope.source,
                job.scope.scope
            );
        }
        self.runtime.refresh_revision += 1;
        // A start alone is transient: both Queued and Running restore as interrupted.
        if !changed.is_empty() {
            self.runtime.checkpoint_batch(&changed)?;
        }
        Ok(())
    }
    pub fn start(&mut self, job: &Job) -> &'static str {
        let Some(n) = self.index.find(&self.runtime.jobs, job) else {
            return "Superseded";
        };
        let record = &mut self.runtime.jobs[n];
        let status = if record.state != "Superseded"
            && self.connections.accepts_work(&job.scope, &job.identity)
        {
            "Running"
        } else {
            "Superseded"
        };
        record.state = status.into();
        status
    }
    /// Publish each component under its owning identity. A superseded candidate does
    /// not invalidate successful source work or branch-independent repository reads.
    pub fn complete(
        &mut self,
        job: &Job,
        result: anyhow::Result<ScopeResult>,
        started: &str,
    ) -> &'static str {
        let runtime = &mut *self.runtime;
        let connections = &self.connections;
        let Some(n) = self.index.find(&runtime.jobs, job) else {
            return "Superseded";
        };
        let delivery_valid = !runtime.jobs[n].delivery_revoked
            && connections.accepts_delivery(&job.scope, &job.identity);
        let mut error = None;
        let status = if runtime.jobs[n].state == "Superseded"
            || !connections.accepts_work(&job.scope, &job.identity)
        {
            error = Some("Scope removed or connection changed; result discarded".into());
            "Superseded"
        } else if job.scope.source == Source::GitHub
            && job.item.as_ref().is_some_and(|target| {
                runtime
                    .catalog
                    .detail_position(&runtime.snapshot.items, target)
                    .is_none()
            })
        {
            "Superseded"
        } else if let Some(plan) = &job.github
            && match plan.progress.component {
                GitHubComponent::PullRequestDetails => plan.target.as_ref().is_none_or(|target| {
                    runtime
                        .catalog
                        .detail_position(&runtime.snapshot.items, target)
                        .is_none()
                }),
                GitHubComponent::ReleaseDetails => {
                    plan.progress.cursor.target.as_ref().is_none_or(|tag| {
                        let current = runtime
                            .snapshot
                            .repositories
                            .iter()
                            .find(|r| r.name == job.scope.scope)
                            .and_then(|r| release_version(r, tag));
                        current.is_none() || current != plan.progress.cursor.version
                    })
                }
                GitHubComponent::Upcoming => {
                    let repo = runtime
                        .snapshot
                        .repositories
                        .iter()
                        .find(|r| r.name == job.scope.scope);
                    upcoming_version(repo) != plan.progress.cursor.version
                }
                _ => false,
            }
        {
            // Discovery may have removed or replaced the target while enrichment ran.
            // Discard both success and failure evidence and let planning retarget.
            if let Some(progress) = &mut runtime.jobs[n].github {
                progress.cursor = Default::default();
                progress.next_due = 0;
            }
            "Superseded"
        } else {
            match result {
                Err(e) => {
                    error = Some(format!("{e:#}"));
                    if let Some(plan) = &job.github {
                        fn failed<T>(error: &anyhow::Error) -> ComponentOutcome<T> {
                            ComponentOutcome::Failed(format!("{error:#}"))
                        }
                        let mut observation = RepositoryObservation::default();
                        if plan.progress.component == GitHubComponent::PullRequestDetails
                            && let Some(target) = &plan.target
                            && let Some(pos) = runtime
                                .catalog
                                .detail_position(&runtime.snapshot.items, target)
                        {
                            runtime
                                .catalog
                                .update_raw(&mut runtime.snapshot.items, pos, |raw| {
                                    raw["githubDetailError"] = serde_json::json!(format!("{e:#}"));
                                    raw["githubDetailCursor"] =
                                        serde_json::to_value(&plan.progress.cursor)
                                            .expect("GitHub cursor");
                                });
                        }
                        match plan.progress.component {
                            GitHubComponent::Releases => observation.releases = failed(&e),
                            GitHubComponent::Upcoming => observation.upcoming = failed(&e),
                            GitHubComponent::Deployments => observation.deployments = failed(&e),
                            GitHubComponent::Advisories => observation.advisories = failed(&e),
                            GitHubComponent::ReleaseDetails => {
                                if let Some(tag) = &plan.progress.cursor.target {
                                    let mut entry = ReleaseObservation {
                                        tag: tag.clone(),
                                        ..Default::default()
                                    };
                                    match plan.progress.cursor.phase {
                                        0 => entry.resolved_commit = failed(&e),
                                        1 | 2 => entry.inventory = failed(&e),
                                        _ => entry.pull_requests = failed(&e),
                                    }
                                    observation.release_detail = Some(entry);
                                }
                            }
                            _ => (),
                        }
                        let accepts_candidate =
                            plan.progress.component != GitHubComponent::Upcoming || delivery_valid;
                        if accepts_candidate
                            && !matches!(
                                plan.progress.component,
                                GitHubComponent::PullRequests | GitHubComponent::PullRequestDetails
                            )
                            && let Some(repo) = runtime
                                .snapshot
                                .repositories
                                .find_mut(|r| r.name == job.scope.scope)
                        {
                            repo.observe(observation, &chrono::Utc::now().to_rfc3339());
                            runtime.delivery_revision += 1;
                        }
                        runtime.data_revision += 1;
                    }
                    "Failed"
                }
                Ok(mut result) => {
                    let mut errors = Vec::new();
                    if job.scope.source == Source::GitHub && job.item.is_some() {
                        errors.extend(result.items.iter().filter_map(|item| {
                            item.raw["githubDetailError"].as_str().map(str::to_owned)
                        }));
                    }
                    // A detail response cannot roll a newer discovery observation back.
                    if job.github.as_ref().is_some_and(|g| {
                        g.progress.component == GitHubComponent::PullRequestDetails
                    }) {
                        let superseded = result.items.iter().any(|item| {
                            runtime
                                .catalog
                                .detail_position(&runtime.snapshot.items, item)
                                .is_none()
                        });
                        if superseded {
                            result.items.clear();
                            if let Some(progress) = &mut result.github {
                                progress.cursor = GitHubCursor::default();
                                progress.next_due = 0;
                            }
                        }
                    }
                    if let Some(repository) = &mut result.repository {
                        if !matches!(repository.upcoming, ComponentOutcome::NotRequested)
                            && !delivery_valid
                        {
                            repository.upcoming = ComponentOutcome::NotRequested;
                            errors.push("Upcoming configuration changed; candidate result discarded. Refresh delivery to fetch the current candidate".into());
                        }
                        runtime.delivery_revision += 1;
                        errors.extend(repository.errors());
                    }
                    let mut progress = result.github.take();
                    if progress
                        .as_ref()
                        .is_some_and(|p| p.component == GitHubComponent::Upcoming)
                        && !delivery_valid
                        && let Some(progress) = &mut progress
                    {
                        progress.cursor = GitHubCursor::default();
                        progress.next_due = 0;
                    }
                    let returned = result.items.len();
                    runtime
                        .catalog
                        .merge(&mut runtime.snapshot, &job.scope, result);
                    if let Some(mut progress) = progress {
                        if progress.cursor.full_scan && progress.cursor.started.is_none() {
                            let seen: std::collections::HashSet<_> =
                                progress.cursor.seen.iter().map(String::as_str).collect();
                            if progress.component == GitHubComponent::PullRequests {
                                runtime.catalog.reconcile(
                                    &mut runtime.snapshot.items,
                                    &job.scope,
                                    &seen,
                                );
                            } else if let Some(repo) = runtime
                                .snapshot
                                .repositories
                                .find_mut(|r| r.name == job.scope.scope)
                            {
                                match progress.component {
                                    GitHubComponent::Releases => repo.retain_releases(&seen),
                                    GitHubComponent::Deployments => {
                                        repo.deployments.value.retain(|d| {
                                            d.id.is_some_and(|id| {
                                                seen.contains(id.to_string().as_str())
                                            })
                                        })
                                    }
                                    GitHubComponent::Advisories => {
                                        repo.advisories.value.retain(|a| {
                                            seen.contains(
                                                format!("{}:{}:{}", a.id, a.ecosystem, a.package)
                                                    .as_str(),
                                            )
                                        })
                                    }
                                    _ => (),
                                }
                            }
                        }
                        if progress.component == GitHubComponent::PullRequests {
                            tracing::info!(scope = %job.scope.scope, returned, full_scan = progress.cursor.full_scan, "PR discovery batch applied");
                        }
                        // Seen IDs are only needed while a reconciliation is in flight.
                        if progress.cursor.started.is_none() {
                            progress.cursor.seen.clear();
                        }
                        runtime.jobs[n].github = Some(progress);
                    }
                    if job.github.is_none()
                        && job.item.is_none()
                        && job.scope.source == Source::GitHub
                    {
                        errors.extend(
                            runtime
                                .snapshot
                                .repositories
                                .iter()
                                .find(|r| r.name == job.scope.scope)
                                .map(Repository::errors)
                                .unwrap_or_default(),
                        );
                    }
                    runtime.data_revision += 1;
                    if errors.is_empty() {
                        "Succeeded"
                    } else {
                        error = Some(errors.join("; "));
                        "Partial"
                    }
                }
            }
        };
        {
            let record = &mut runtime.jobs[n];
            record.state = status.into();
            record.error = error;
            if matches!(status, "Succeeded" | "Partial") {
                record.last_success = Some(started.into());
            }
            if status == "Failed"
                && let Some(progress) = &mut record.github
            {
                let now = chrono::Utc::now().timestamp();
                progress.next_due = (now + 60).max(falcon_sources::github_cooldown_until());
                if progress.component == GitHubComponent::Advisories
                    && record
                        .error
                        .as_deref()
                        .is_some_and(|e| e.contains("HTTP 403") || e.contains("HTTP 404"))
                {
                    progress.next_due = progress.next_due.max(now + progress.component.interval());
                }
                let size = if progress.cursor.page_size == 0 {
                    25
                } else {
                    progress.cursor.page_size
                };
                if size > 5
                    && matches!(
                        progress.component,
                        GitHubComponent::PullRequests | GitHubComponent::Releases
                    )
                {
                    progress.cursor.page = (progress.cursor.page.max(1) - 1) * size / 5 + 1;
                    progress.cursor.page_size = 5;
                }
                if progress.component == GitHubComponent::PullRequestDetails {
                    if let Some(target) = progress.cursor.target.take() {
                        progress.cursor.retry_after.insert(target, now + 300);
                    }
                    progress.cursor.phase = 0;
                    progress.cursor.started = None;
                    progress.cursor.after = None;
                    progress.cursor.page = 1;
                    progress.next_due = falcon_sources::github_cooldown_until().max(now);
                }
                if progress.component == GitHubComponent::ReleaseDetails {
                    if let Some(target) = progress.cursor.target.take() {
                        progress.cursor.defer_release(&target);
                        progress.cursor.retry_after.insert(target, now + 300);
                    }
                    progress.cursor.phase = 0;
                    progress.cursor.data = serde_json::Value::Null;
                    progress.cursor.started = None;
                    progress.next_due = falcon_sources::github_cooldown_until().max(now);
                }
            }
        }
        status
    }
}

pub fn finish(
    runtime: &mut crate::runtime::Runtime,
    jobs: &[Job],
    record_history: bool,
    interrupted: bool,
) {
    runtime.syncing = false;
    runtime.interrupt_jobs();
    let connections = Connections::new(&runtime.config);
    let completed_at = chrono::Utc::now();
    runtime.snapshot.synced_at = completed_at.to_rfc3339();
    runtime.snapshot.errors = runtime
        .jobs
        .iter()
        .filter(|j| {
            j.state == "Failed"
                && j.item_id.is_none()
                && j.github
                    .as_ref()
                    .is_none_or(|g| g.component == GitHubComponent::PullRequests)
                && connections
                    .get(&Scope {
                        source: j.source,
                        scope: j.scope.clone(),
                    })
                    .is_some()
        })
        .map(|j| ScopeFailure {
            source: j.source,
            scope: j.scope.clone(),
            message: j.error.clone().unwrap_or_else(|| "Unknown error".into()),
        })
        .collect();
    let observe = record_history && !interrupted && !jobs.iter().any(|j| j.item.is_some());
    let saved = runtime.persist(observe.then_some(completed_at));
    runtime.data_revision += 1;
    runtime.status = match saved {
        Err(e) => {
            tracing::error!(error = %format_args!("{e:#}"), "Could not persist refresh");
            format!("Could not persist refresh: {e:#}")
        }
        Ok(()) if interrupted => {
            tracing::warn!("Refresh interrupted");
            "Refresh interrupted".into()
        }
        Ok(()) => {
            let index = JobIndex::new(&runtime.jobs);
            let count = |state: &str| {
                jobs.iter()
                    .filter_map(|j| index.find(&runtime.jobs, j))
                    .filter(|&n| runtime.jobs[n].state == state)
                    .count()
            };
            let (total, failed, partial) = (jobs.len(), count("Failed"), count("Partial"));
            tracing::info!(jobs = total, failed, partial, "Refresh complete");
            format!("Refresh complete · {total} jobs · {failed} failed · {partial} partial")
        }
    };
    runtime.refresh_revision += 1;
}
