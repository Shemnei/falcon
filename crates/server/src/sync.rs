use crate::api::{ApiError, ApiResult, AppState, Notification};
use axum::{Json, extract::State, http::StatusCode};
use falcon_core::{model::*, settings::SettingsDraft};
use falcon_sources::{Connections, DeliveryRead, Job, Scope, ScopeIdentity, ScopeResult, Update};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SyncJob {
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
    fn matches(&self, job: &Job) -> bool {
        self.source == job.scope.source
            && self.scope == job.scope.scope
            && self.item_id.as_deref() == job.item.as_ref().map(|i| i.id.as_str())
            && self.identity == job.identity
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Request {
    pub item_id: Option<String>,
    pub scopes: Option<Vec<Scope>>,
    pub full: bool,
}

fn plan_job(
    runtime: &crate::api::Runtime,
    scope: Scope,
    identity: ScopeIdentity,
    item: Option<Item>,
    full: bool,
) -> Job {
    let previous = runtime.jobs.iter().find(|j| {
        j.source == scope.source
            && j.item_id.is_none()
            && j.scope == scope.scope
            && j.identity.work == identity.work
    });
    let has_cache = runtime
        .snapshot
        .items
        .iter()
        .any(|item| item.source == scope.source && item.scope == scope.scope);
    let since = if full || !has_cache || item.is_some() {
        None
    } else {
        previous
            .and_then(|j| j.last_success.as_deref())
            .and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
            .map(|at| (at - chrono::Duration::minutes(5)).to_rfc3339())
    };
    let delivery = if scope.source != Source::GitHub || item.is_some() {
        DeliveryRead::None
    } else if full {
        DeliveryRead::Full
    } else if watches_deployments(&runtime.snapshot, &scope.scope) {
        DeliveryRead::Deployments
    } else {
        DeliveryRead::None
    };
    let repository = (delivery != DeliveryRead::None)
        .then(|| {
            runtime
                .snapshot
                .repositories
                .iter()
                .find(|r| r.name == scope.scope)
                .cloned()
        })
        .flatten();
    Job {
        identity,
        item,
        scope,
        since,
        delivery,
        repository,
    }
}

fn watches_deployments(snapshot: &Snapshot, repo: &str) -> bool {
    let targets: std::collections::BTreeSet<_> = snapshot
        .edges
        .iter()
        .filter(|e| {
            e.relation == Relation::DependsOn
                && matches!(
                    e.condition.as_deref().and_then(DependencyCondition::parse),
                    Some(DependencyCondition::Deployed(_))
                )
        })
        .map(|e| e.to.as_str())
        .collect();
    !targets.is_empty()
        && snapshot.items.iter().any(|i| {
            i.source == Source::GitHub
                && i.kind == Kind::PullRequest
                && i.scope == repo
                && targets.contains(i.id.as_str())
        })
}

pub async fn start(
    State(state): State<AppState>,
    Json(request): Json<Request>,
) -> ApiResult<StatusCode> {
    launch(state, request, true).await
}

async fn launch(state: AppState, request: Request, record_history: bool) -> ApiResult<StatusCode> {
    if state.shutdown.is_cancelled() {
        return Err(ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "Shutting down".into(),
        ));
    }
    let (config, jobs) = {
        let mut runtime = state.runtime.lock().expect("runtime lock");
        runtime.require_live_sources()?;
        if runtime.syncing {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "A refresh is already running".into(),
            ));
        }
        runtime.config.validate()?;
        if request.item_id.is_some() && (request.scopes.is_some() || request.full) {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "Choose an item or scopes, not both".into(),
            ));
        }
        let item = request
            .item_id
            .as_ref()
            .map(|id| {
                runtime
                    .snapshot
                    .items
                    .iter()
                    .find(|i| &i.id == id)
                    .cloned()
                    .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "Item not cached".into()))
            })
            .transpose()?;
        let configured = falcon_sources::scopes(&runtime.config);
        let selected = item
            .as_ref()
            .map(|i| {
                vec![Scope {
                    source: i.source,
                    scope: i.scope.clone(),
                }]
            })
            .unwrap_or_else(|| request.scopes.unwrap_or_else(|| configured.clone()));
        if selected.iter().any(|s| !configured.contains(s)) {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "Apply scopes before refreshing them".into(),
            ));
        }
        let selected: Vec<_> = configured
            .into_iter()
            .filter(|s| selected.contains(s))
            .collect();
        let connections = Connections::new(&runtime.config);
        let jobs: Vec<_> = selected
            .into_iter()
            .map(|scope| {
                let identity = connections.get(&scope).expect("selected scope").clone();
                let mut job = plan_job(&runtime, scope, identity, item.clone(), request.full);
                // A one-repository background rotation can run every 30 seconds.
                // Pace deployment fan-out separately from incremental work reads.
                if !record_history
                    && job.delivery == DeliveryRead::Deployments
                    && job
                        .repository
                        .as_ref()
                        .and_then(|r| r.deployments.status.last_success())
                        .and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
                        .is_some_and(|at| {
                            chrono::Utc::now().signed_duration_since(at)
                                < chrono::Duration::minutes(5)
                        })
                {
                    job.delivery = DeliveryRead::None;
                    job.repository = None;
                }
                job
            })
            .collect();
        for job in &jobs {
            if let Some(status) = runtime.jobs.iter_mut().find(|j| {
                j.source == job.scope.source
                    && j.scope == job.scope.scope
                    && j.item_id == request.item_id
            }) {
                status.state = "Queued".into();
                status.error = None;
                if status.identity.work != job.identity.work {
                    status.last_success = None;
                }
                status.identity = job.identity.clone();
                status.delivery_revoked = false;
            } else {
                runtime.jobs.push(SyncJob {
                    item_id: request.item_id.clone(),
                    identity: job.identity.clone(),
                    delivery_revoked: false,
                    source: job.scope.source,
                    scope: job.scope.scope.clone(),
                    state: "Queued".into(),
                    last_success: None,
                    error: None,
                });
            }
        }
        runtime.store.save("sync_jobs", &runtime.jobs)?;
        runtime.syncing = true;
        runtime.status = format!("Queued {} scopes", jobs.len());
        runtime.refresh_revision += 1;
        (runtime.config.clone(), jobs)
    };
    let _ = state.events.send(Notification::Change);
    let worker = state.clone();
    tokio::task::spawn_blocking(move || {
        let mut completed = 0;
        let started = chrono::Utc::now().to_rfc3339();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            falcon_sources::sync(&config, &jobs, |update| {
                if worker.shutdown.is_cancelled() {
                    return;
                }
                let (index, result) = match update {
                    Update::Started(i) => (i, None),
                    Update::Finished(i, result) => (i, Some(*result)),
                };
                let job = &jobs[index];
                let finished = result.is_some();
                let mut runtime = worker.runtime.lock().expect("runtime lock");
                let status = match result {
                    None => {
                        let valid = accepts_work(&runtime, job, &Connections::new(&runtime.config));
                        let status = if valid { "Running" } else { "Superseded" };
                        if let Some(record) = job_record(&mut runtime, job) {
                            record.state = status.into();
                        }
                        status
                    }
                    Some(result) => {
                        completed += 1;
                        complete_job(&mut runtime, job, result, &started)
                    }
                };
                runtime.status = format!(
                    "Sync {completed}/{} · {:?} {} · {status}",
                    jobs.len(),
                    job.scope.source,
                    job.scope.scope
                );
                runtime.refresh_revision += 1;
                let progress = serde_json::json!({"refresh":runtime.refresh_state()});
                drop(runtime);
                let _ = worker
                    .events
                    .send(Notification::Progress(progress.to_string()));
                // Publish completed scopes immediately; source requests remain bounded.
                if finished && completed > 0 {
                    checkpoint(&worker);
                    let _ = worker.events.send(Notification::Change);
                }
            });
        }));
        finish_refresh(&worker, &jobs, record_history, result.is_err());
    });
    Ok(StatusCode::ACCEPTED)
}

fn job_record<'a>(runtime: &'a mut crate::api::Runtime, job: &Job) -> Option<&'a mut SyncJob> {
    runtime.jobs.iter_mut().find(|record| record.matches(job))
}

fn accepts_work(runtime: &crate::api::Runtime, job: &Job, connections: &Connections) -> bool {
    connections.accepts_work(&job.scope, &job.identity)
        && runtime.jobs.iter().any(|record| {
            // Removal/connection replacement revokes an in-flight job permanently,
            // even if settings switch back before its source request completes.
            record.matches(job) && record.state != "Superseded"
        })
}

/// Publish each component under its owning identity. A superseded candidate does
/// not invalidate successful source work or branch-independent repository reads.
pub(crate) fn complete_job(
    runtime: &mut crate::api::Runtime,
    job: &Job,
    result: anyhow::Result<ScopeResult>,
    started: &str,
) -> &'static str {
    let connections = Connections::new(&runtime.config);
    let mut error = None;
    let status = if !accepts_work(runtime, job, &connections) {
        error = Some("Scope removed or connection changed; result discarded".into());
        "Superseded"
    } else {
        match result {
            Err(e) => {
                error = Some(format!("{e:#}"));
                "Failed"
            }
            Ok(mut result) => {
                let mut errors = Vec::new();
                if let Some(repository) = &mut result.repository {
                    if job.delivery == DeliveryRead::Full
                        && (!connections.accepts_delivery(&job.scope, &job.identity)
                            || runtime
                                .jobs
                                .iter()
                                .find(|record| record.matches(job))
                                .is_none_or(|record| record.delivery_revoked))
                    {
                        repository.upcoming = ComponentOutcome::NotRequested;
                        errors.push("Upcoming configuration changed; candidate result discarded. Refresh delivery to fetch the current candidate".into());
                    }
                    runtime.delivery_revision += 1;
                }
                merge(&mut runtime.snapshot, &job.scope, result);
                if job.item.is_none() && job.scope.source == Source::GitHub {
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
    if let Some(record) = job_record(runtime, job) {
        record.state = status.into();
        record.error = error;
        if matches!(status, "Succeeded" | "Partial") {
            record.last_success = Some(started.into());
        }
    }
    status
}

fn finish_refresh(worker: &AppState, jobs: &[Job], record_history: bool, panicked: bool) {
    checkpoint(worker);
    let interrupted = panicked || worker.shutdown.is_cancelled();
    let mut runtime = worker.runtime.lock().expect("runtime lock");
    runtime.syncing = false;
    for job in &mut runtime.jobs {
        if matches!(job.state.as_str(), "Queued" | "Running") {
            job.state = "Failed".into();
            job.error = Some("Refresh interrupted; retry this scope".into());
        }
    }
    // Reconcile with current settings, never the configuration captured at launch.
    let draft = SettingsDraft {
        config: runtime.config.clone(),
        preferences: runtime.preferences.clone(),
    };
    runtime.snapshot = draft.scoped_snapshot(&runtime.snapshot);
    let completed_at = chrono::Utc::now();
    runtime.snapshot.synced_at = completed_at.to_rfc3339();
    runtime.snapshot.errors = runtime
        .jobs
        .iter()
        .filter(|j| {
            j.state == "Failed"
                && falcon_sources::scopes(&runtime.config).contains(&Scope {
                    source: j.source,
                    scope: j.scope.clone(),
                })
        })
        .map(|j| {
            format!(
                "{:?} {}: {}. Cached records retained; stale.",
                j.source,
                j.scope,
                j.error.as_deref().unwrap_or("Unknown error")
            )
        })
        .collect();
    let snapshot = runtime.snapshot.clone();
    let statuses = runtime.jobs.clone();
    let saved = if !record_history || jobs.iter().any(|j| j.item.is_some()) || interrupted {
        runtime.store.checkpoint(&snapshot, &statuses)
    } else {
        runtime.store.commit_observation(
            &Observation {
                observed_at: completed_at,
                snapshot,
            },
            &statuses,
        )
    };
    runtime.data_revision += 1;
    runtime.status = match saved {
        Err(e) => format!("Could not persist refresh: {e}"),
        Ok(()) if interrupted => "Refresh interrupted".into(),
        Ok(()) => format!(
            "Refresh complete · {} failed · {} partial",
            runtime.jobs.iter().filter(|j| j.state == "Failed").count(),
            runtime.jobs.iter().filter(|j| j.state == "Partial").count()
        ),
    };
    runtime.refresh_revision += 1;
    drop(runtime);
    let _ = worker.events.send(Notification::Change);
}

fn checkpoint(state: &AppState) {
    let (items, version) = {
        let runtime = state.runtime.lock().expect("runtime lock");
        (runtime.snapshot.items.clone(), runtime.data_revision)
    };
    let edges = falcon_sources::relationships::derive(&items);
    let mut runtime = state.runtime.lock().expect("runtime lock");
    if runtime.data_revision != version {
        return;
    }
    runtime.snapshot.edges = edges;
    runtime.data_revision += 1;
    let snapshot = runtime.snapshot.clone();
    let jobs = runtime.jobs.clone();
    if let Err(error) = runtime.store.checkpoint(&snapshot, &jobs) {
        runtime.status = format!("Checkpoint failed: {error}");
        runtime.refresh_revision += 1;
    }
}

pub fn merge(snapshot: &mut Snapshot, scope: &Scope, result: ScopeResult) {
    let ids: std::collections::BTreeSet<_> = result.items.iter().map(|i| i.id.as_str()).collect();
    snapshot.items.retain(|item| {
        !(item.source == scope.source
            && item.scope == scope.scope
            && (!result.incremental || ids.contains(item.id.as_str())))
    });
    snapshot.items.extend(result.items);
    if let Some(repository) = result.repository {
        if !snapshot.repositories.iter().any(|r| r.name == scope.scope) {
            snapshot.repositories.push(Repository {
                name: scope.scope.clone(),
                ..Default::default()
            });
        }
        snapshot
            .repositories
            .iter_mut()
            .find(|r| r.name == scope.scope)
            .expect("repository inserted")
            .observe(repository, &chrono::Utc::now().to_rfc3339());
    }
}

pub async fn background_put(
    State(state): State<AppState>,
    Json(enabled): Json<bool>,
) -> ApiResult<StatusCode> {
    let mut runtime = state.runtime.lock().expect("runtime lock");
    if enabled {
        runtime.require_live_sources()?;
    }
    runtime.store.save("background_refresh", &enabled)?;
    runtime.background_refresh = enabled;
    runtime.refresh_revision += 1;
    drop(runtime);
    let _ = state.events.send(Notification::Change);
    Ok(StatusCode::NO_CONTENT)
}

pub fn spawn_background(state: AppState) {
    if state.runtime.lock().expect("runtime lock").demo_mode {
        return;
    }
    tokio::spawn(async move {
        let mut previous = None;
        loop {
            tokio::select! {
                _ = state.shutdown.cancelled() => break,
                _ = tokio::time::sleep(std::time::Duration::from_secs(30)) => {}
            }
            let scope = {
                let runtime = state.runtime.lock().expect("runtime lock");
                if !runtime.background_refresh || runtime.syncing {
                    continue;
                }
                let scopes = falcon_sources::scopes(&runtime.config);
                next_scope(&scopes, previous.as_ref())
            };
            if let Some(scope) = scope
                && launch(
                    state.clone(),
                    Request {
                        scopes: Some(vec![scope.clone()]),
                        ..Default::default()
                    },
                    false,
                )
                .await
                .is_ok()
            {
                previous = Some(scope);
            }
        }
    });
}

fn next_scope(scopes: &[Scope], previous: Option<&Scope>) -> Option<Scope> {
    if scopes.is_empty() {
        return None;
    }
    let index = previous
        .and_then(|p| scopes.iter().position(|s| s == p))
        .map_or(0, |i| (i + 1) % scopes.len());
    scopes.get(index).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persisted_work_identity_reuses_cursor_across_branch_changes_and_restart() {
        let mut runtime = crate::api::Runtime::new(
            falcon_core::store::Store::open(std::path::Path::new(":memory:")).unwrap(),
        )
        .unwrap();
        let scope = Scope {
            source: Source::GitHub,
            scope: "org/repo".into(),
        };
        runtime.config.repositories = vec![scope.scope.clone()];
        runtime.snapshot.items.push(
            serde_json::from_value(serde_json::json!({
                "id":"pr1", "key":"org/repo#1", "title":"Cached", "url":"",
                "source":"GitHub", "kind":"PullRequest", "scope":"org/repo",
                "stage":"Review", "source_status":"OPEN", "people":[], "description":"",
                "updated_at":"", "ci":null, "merge_status":null, "raw":{}
            }))
            .unwrap(),
        );
        let identity = Connections::new(&runtime.config)
            .get(&scope)
            .unwrap()
            .clone();
        runtime.jobs.push(SyncJob {
            item_id: None,
            identity: identity.clone(),
            delivery_revoked: false,
            source: scope.source,
            scope: scope.scope.clone(),
            state: "Partial".into(),
            last_success: Some("2026-11-01T12:00:00Z".into()),
            error: Some("delivery failed".into()),
        });
        runtime
            .config
            .release_branches
            .insert(scope.scope.clone(), "release".into());
        runtime.store.save("config", &runtime.config).unwrap();
        runtime
            .store
            .checkpoint(&runtime.snapshot, &runtime.jobs)
            .unwrap();
        let mut reopened = crate::api::Runtime::new(runtime.store).unwrap();
        assert_eq!(reopened.epoch, 2);
        assert_eq!(reopened.jobs[0].state, "Partial");
        assert_eq!(reopened.jobs[0].identity, identity);
        let current = Connections::new(&reopened.config)
            .get(&scope)
            .unwrap()
            .clone();
        assert_ne!(current.delivery, identity.delivery);
        let job = plan_job(&reopened, scope.clone(), current, None, false);
        assert_eq!(job.since.as_deref(), Some("2026-11-01T11:55:00+00:00"));
        assert_eq!(job.delivery, DeliveryRead::None);

        // A cross-scope declaration watches its prerequisite repository, not its author.
        reopened.snapshot.edges.push(Edge {
            from: "jira:ENG-123".into(),
            to: "pr1".into(),
            relation: Relation::DependsOn,
            condition: Some("@deployed(stage)".into()),
            evidence: String::new(),
        });
        let watched = plan_job(&reopened, scope.clone(), job.identity.clone(), None, false);
        assert_eq!(watched.delivery, DeliveryRead::Deployments);
        assert_eq!(watched.since, job.since);
        assert!(!watches_deployments(&reopened.snapshot, "other/repo"));
        let single = plan_job(
            &reopened,
            scope.clone(),
            job.identity.clone(),
            Some(reopened.snapshot.items[0].clone()),
            false,
        );
        assert_eq!(single.delivery, DeliveryRead::None);

        // Membership removal invalidates the same persisted identity on restart.
        reopened.config.repositories.clear();
        reopened.config.release_branches.clear();
        reopened.store.save("config", &reopened.config).unwrap();
        let reopened = crate::api::Runtime::new(reopened.store).unwrap();
        assert_eq!(reopened.jobs[0].state, "Superseded");
        assert!(reopened.jobs[0].last_success.is_none());
    }

    #[test]
    fn restart_rejects_old_connection_cursors_using_the_captured_typed_identity() {
        for source in [Source::Jira, Source::Linear] {
            let mut runtime = crate::api::Runtime::new(
                falcon_core::store::Store::open(std::path::Path::new(":memory:")).unwrap(),
            )
            .unwrap();
            runtime.config.jira = Some(JiraConfig {
                base_url: "https://jira.example".into(),
                projects: vec!["ENG".into()],
                email_env: "EMAIL".into(),
                token_env: "TOKEN".into(),
            });
            runtime.config.linear = Some(LinearConfig {
                teams: vec!["ENG".into()],
                token_env: "TOKEN".into(),
            });
            let scope = Scope {
                source,
                scope: "ENG".into(),
            };
            let identity = Connections::new(&runtime.config)
                .get(&scope)
                .unwrap()
                .clone();
            runtime.jobs.push(SyncJob {
                item_id: None,
                identity,
                delivery_revoked: false,
                source,
                scope: scope.scope.clone(),
                state: "Running".into(),
                last_success: Some("2026-11-01T12:00:00Z".into()),
                error: None,
            });
            match source {
                Source::Jira => {
                    runtime.config.jira.as_mut().unwrap().base_url = "https://other.example".into()
                }
                _ => runtime.config.linear.as_mut().unwrap().token_env = "OTHER_TOKEN".into(),
            }
            runtime.store.save("config", &runtime.config).unwrap();
            runtime
                .store
                .checkpoint(&runtime.snapshot, &runtime.jobs)
                .unwrap();
            let reopened = crate::api::Runtime::new(runtime.store).unwrap();
            assert_eq!(reopened.jobs[0].state, "Superseded");
            assert!(reopened.jobs[0].last_success.is_none());
            let current = Connections::new(&reopened.config)
                .get(&scope)
                .unwrap()
                .clone();
            assert!(
                plan_job(&reopened, scope, current, None, false)
                    .since
                    .is_none()
            );
        }
    }

    #[test]
    fn partial_delivery_is_persisted_without_invalidating_successful_work_observations() {
        let runtime = crate::api::Runtime::new(
            falcon_core::store::Store::open(std::path::Path::new(":memory:")).unwrap(),
        )
        .unwrap();
        let (events, _) = tokio::sync::broadcast::channel(8);
        let state = AppState {
            runtime: std::sync::Arc::new(std::sync::Mutex::new(runtime)),
            events,
            shutdown: tokio_util::sync::CancellationToken::new(),
        };
        {
            let mut runtime = state.runtime.lock().unwrap();
            runtime.config.repositories = vec!["org/repo".into()];
            runtime.syncing = true;
            let identity = Connections::new(&runtime.config)
                .get(&Scope {
                    source: Source::GitHub,
                    scope: "org/repo".into(),
                })
                .unwrap()
                .clone();
            runtime.jobs.push(SyncJob {
                item_id: None,
                delivery_revoked: false,
                source: Source::GitHub,
                scope: "org/repo".into(),
                state: "Partial".into(),
                last_success: Some("work-read-completed".into()),
                error: Some("advisories: forbidden".into()),
                identity,
            });
            let mut repository = Repository {
                name: "org/repo".into(),
                ..Default::default()
            };
            repository.observe(
                RepositoryObservation {
                    advisories: ComponentOutcome::Failed("forbidden".into()),
                    ..Default::default()
                },
                "now",
            );
            runtime.snapshot.repositories.push(repository);
        }
        finish_refresh(&state, &[], true, false);
        let runtime = state.runtime.lock().unwrap();
        assert_eq!(runtime.status, "Refresh complete · 0 failed · 1 partial");
        assert!(runtime.snapshot.errors.is_empty());
        let jobs: Vec<SyncJob> = runtime.store.load("sync_jobs").unwrap();
        assert_eq!(jobs[0].state, "Partial");
        assert_eq!(jobs[0].last_success.as_deref(), Some("work-read-completed"));
        let today = chrono::Utc::now().date_naive().to_string();
        let range = falcon_core::metrics::Filters {
            start: today.clone(),
            end: today,
            ..Default::default()
        }
        .range()
        .unwrap();
        let history = runtime.store.observations(&range).unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(
            history[0].snapshot.repositories[0].errors(),
            vec!["advisories: forbidden"]
        );
    }

    #[test]
    fn interrupted_completion_publishes_cache_and_jobs_without_history() {
        for panicked in [true, false] {
            let runtime = crate::api::Runtime::new(
                falcon_core::store::Store::open(std::path::Path::new(":memory:")).unwrap(),
            )
            .unwrap();
            let (events, _) = tokio::sync::broadcast::channel(8);
            let state = AppState {
                runtime: std::sync::Arc::new(std::sync::Mutex::new(runtime)),
                events,
                shutdown: tokio_util::sync::CancellationToken::new(),
            };
            {
                let mut runtime = state.runtime.lock().unwrap();
                runtime.syncing = true;
                runtime.config.repositories = vec!["org/repo".into()];
                runtime.snapshot.items.push(
                    serde_json::from_value(serde_json::json!({
                        "id":"partial", "key":"PR1", "title":"Completed scope cache",
                        "url":"https://example.com", "source":"GitHub", "kind":"PullRequest",
                        "scope":"org/repo", "stage":"Review", "source_status":"OPEN",
                        "people":[], "description":"Keep this even if another job panics",
                        "updated_at":"", "ci":null, "merge_status":null, "raw":{}
                    }))
                    .unwrap(),
                );
                let identity = Connections::new(&runtime.config)
                    .get(&Scope {
                        source: Source::GitHub,
                        scope: "org/repo".into(),
                    })
                    .unwrap()
                    .clone();
                runtime.jobs.push(SyncJob {
                    item_id: None,
                    identity,
                    delivery_revoked: false,
                    source: Source::GitHub,
                    scope: "org/repo".into(),
                    state: "Running".into(),
                    last_success: None,
                    error: None,
                });
            }
            if !panicked {
                state.shutdown.cancel();
            }
            finish_refresh(&state, &[], true, panicked);
            let runtime = state.runtime.lock().unwrap();
            assert!(!runtime.syncing);
            assert_eq!(runtime.status, "Refresh interrupted");
            let cached: Snapshot = runtime.store.load("snapshot").unwrap();
            assert_eq!(cached.synced_at, runtime.snapshot.synced_at);
            assert!(!cached.synced_at.is_empty());
            assert_eq!(cached.items[0].title, "Completed scope cache");
            assert!(cached.errors[0].contains("Refresh interrupted"));
            let jobs: Vec<SyncJob> = runtime.store.load("sync_jobs").unwrap();
            assert_eq!(jobs[0].state, "Failed");
            let today = chrono::Utc::now().date_naive().to_string();
            let range = falcon_core::metrics::Filters {
                start: today.clone(),
                end: today,
                ..Default::default()
            }
            .range()
            .unwrap();
            assert!(runtime.store.observations(&range).unwrap().is_empty());
        }
    }

    #[tokio::test]
    async fn only_manual_scope_completion_commits_an_observation() {
        let runtime = crate::api::Runtime::new(
            falcon_core::store::Store::open(std::path::Path::new(":memory:")).unwrap(),
        )
        .unwrap();
        let (events, _) = tokio::sync::broadcast::channel(8);
        let state = AppState {
            runtime: std::sync::Arc::new(std::sync::Mutex::new(runtime)),
            events,
            shutdown: tokio_util::sync::CancellationToken::new(),
        };
        // Empty scope lists exercise final persistence without external requests.
        for (record_history, expected_observations) in [(false, 0), (true, 1), (false, 1)] {
            assert_eq!(
                launch(state.clone(), Request::default(), record_history)
                    .await
                    .unwrap_or_else(|_| panic!("refresh should launch")),
                StatusCode::ACCEPTED
            );
            tokio::time::timeout(std::time::Duration::from_secs(5), async {
                while state.runtime.lock().unwrap().syncing {
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap();
            let runtime = state.runtime.lock().unwrap();
            let today = chrono::Utc::now().date_naive().to_string();
            let range = falcon_core::metrics::Filters {
                start: today.clone(),
                end: today,
                ..Default::default()
            }
            .range()
            .unwrap();
            let history = runtime.store.observations(&range).unwrap();
            assert_eq!(history.len(), expected_observations);
            let cached: Snapshot = runtime.store.load("snapshot").unwrap();
            assert!(!cached.synced_at.is_empty());
            assert_eq!(cached.synced_at, runtime.snapshot.synced_at);
            let jobs: Vec<SyncJob> = runtime.store.load("sync_jobs").unwrap();
            assert!(jobs.is_empty());
        }
    }

    #[test]
    fn rotation_wraps_and_recovers_after_scope_removal() {
        let scopes = vec![
            Scope {
                source: Source::GitHub,
                scope: "org/repo".into(),
            },
            Scope {
                source: Source::Jira,
                scope: "ENG".into(),
            },
            Scope {
                source: Source::Linear,
                scope: "TEAM".into(),
            },
        ];
        assert_eq!(next_scope(&scopes, None), Some(scopes[0].clone()));
        assert_eq!(
            next_scope(&scopes, Some(&scopes[0])),
            Some(scopes[1].clone())
        );
        assert_eq!(
            next_scope(&scopes, Some(&scopes[2])),
            Some(scopes[0].clone())
        );
        assert_eq!(
            next_scope(&scopes[1..], Some(&scopes[0])),
            Some(scopes[1].clone())
        );
        assert_eq!(next_scope(&[], Some(&scopes[0])), None);
    }
}
