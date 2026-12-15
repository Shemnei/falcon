use super::*;

fn persist_for_restart(runtime: &mut crate::api::Runtime) {
    let draft = falcon_core::settings::SettingsDraft {
        config: runtime.config.clone(),
        preferences: runtime.preferences.clone(),
    };
    runtime
        .store
        .apply_settings(&draft, &runtime.snapshot, &runtime.jobs)
        .unwrap();
}

fn github_runtime() -> crate::api::Runtime {
    let mut runtime = crate::api::Runtime::new(
        falcon_storage::Store::open(std::path::Path::new(":memory:")).unwrap(),
    )
    .unwrap();
    runtime.config.repositories = vec!["org/repo".into()];
    runtime
}

fn planned(runtime: &crate::api::Runtime) -> Vec<Job> {
    let scope = Scope {
        source: Source::GitHub,
        scope: "org/repo".into(),
    };
    let connections = Connections::new(&runtime.config);
    Planner::new(runtime).github_jobs(&scope, connections.get(&scope).unwrap(), false, true)
}

fn queue(runtime: &mut crate::api::Runtime, job: &Job) {
    runtime.jobs.push(SyncJob {
        github: job.github.as_ref().map(|g| g.progress.clone()),
        item_id: None,
        identity: job.identity.clone(),
        delivery_revoked: false,
        source: Source::GitHub,
        scope: "org/repo".into(),
        state: "Running".into(),
        last_success: None,
        error: None,
    });
}

#[test]
fn interrupted_detail_without_cached_pr_restarts_only_pr_discovery() {
    let mut runtime = github_runtime();
    let mut discovery = planned(&runtime)
        .into_iter()
        .find(|job| {
            job.github.as_ref().unwrap().progress.component == GitHubComponent::PullRequests
        })
        .unwrap();
    let scope = discovery.scope.clone();
    let progress = &mut discovery.github.as_mut().unwrap().progress;
    progress.cursor.initialized = true;
    progress.cursor.since = Some("2026-12-12T10:00:00Z".into());
    queue(&mut runtime, &discovery);
    runtime.jobs[0].state = "Succeeded".into();
    let mut detail = runtime.jobs[0].clone();
    detail.state = "Failed".into();
    let progress = detail.github.as_mut().unwrap();
    progress.component = GitHubComponent::PullRequestDetails;
    progress.cursor.target = Some("github:org/repo#168".into());
    runtime.jobs.push(detail);
    let mut planner = Planner::new(&runtime);
    let jobs = planner.scope_jobs(scope, None, false, true, false);
    runtime.jobs = planner.queue(&jobs).unwrap();
    assert_eq!(jobs.len(), 1);
    let progress = &jobs[0].github.as_ref().unwrap().progress;
    assert_eq!(progress.component, GitHubComponent::PullRequests);
    assert!(!progress.cursor.initialized);
    assert!(progress.cursor.since.is_none());
    assert_eq!(runtime.jobs.len(), 1);
}

#[test]
fn failed_release_detail_defers_only_its_target_and_preserves_its_request() {
    let mut runtime = github_runtime();
    runtime.snapshot.repositories.push(Repository {
        name: "org/repo".into(),
        releases: Evidence {
            value: vec![
                Release {
                    tag: "v2".into(),
                    published_at: "2026-11-02T00:00:00Z".into(),
                    ..Default::default()
                },
                Release {
                    tag: "v1".into(),
                    published_at: "2026-11-01T00:00:00Z".into(),
                    ..Default::default()
                },
            ]
            .into(),
            ..Default::default()
        },
        ..Default::default()
    });
    let mut job = planned(&runtime)
        .into_iter()
        .find(|j| j.github.as_ref().unwrap().progress.component == GitHubComponent::ReleaseDetails)
        .unwrap();
    let cursor = &mut job.github.as_mut().unwrap().progress.cursor;
    cursor.phase = 3;
    cursor.started = Some("started".into());
    cursor.data = serde_json::json!({"comparison_page":4});
    let target = cursor.target.clone().unwrap();
    queue(&mut runtime, &job);
    Batch::new(&mut runtime).complete(&job, Err(anyhow::anyhow!("HTTP 502")), "start");
    let cursor = &runtime.jobs[0].github.as_ref().unwrap().cursor;
    assert_eq!(cursor.continuations[&target]["data"]["comparison_page"], 4);
    let next = planned(&runtime)
        .into_iter()
        .find(|j| j.github.as_ref().unwrap().progress.component == GitHubComponent::ReleaseDetails)
        .unwrap();
    assert_ne!(
        next.github.unwrap().progress.cursor.target.as_ref(),
        Some(&target)
    );
    runtime.jobs[0]
        .github
        .as_mut()
        .unwrap()
        .cursor
        .retry_after
        .clear();
    let resume = |r: &crate::api::Runtime| {
        planned(r)
            .into_iter()
            .filter_map(|j| j.github)
            .find(|j| j.progress.component == GitHubComponent::ReleaseDetails)
            .unwrap()
            .progress
            .cursor
    };
    assert_eq!(resume(&runtime).data["comparison_page"], 4);
    runtime.snapshot.repositories[0].releases.value[1].tag = "new-base".into();
    let reset = resume(&runtime);
    assert_eq!(reset.phase, 0);
    assert!(reset.data.is_null());
}

#[test]
fn upcoming_work_restarts_and_discards_late_results_when_the_baseline_changes() {
    for failed in [false, true] {
        let mut runtime = github_runtime();
        let mut repo = Repository {
            name: "org/repo".into(),
            ..Default::default()
        };
        let page = |name: &str| RepositoryObservation {
            releases: ComponentOutcome::Fresh(vec![ReleaseObservation {
                tag: name.into(),
                published_at: name.into(),
                ..Default::default()
            }]),
            merge_releases: true,
            ..Default::default()
        };
        repo.observe(page("v1"), "initial");
        runtime.snapshot.repositories.push(repo);
        let candidate = |runtime: &crate::api::Runtime| {
            planned(runtime)
                .into_iter()
                .find(|j| {
                    j.github.as_ref().unwrap().progress.component == GitHubComponent::Upcoming
                })
                .unwrap()
        };
        let mut job = candidate(&runtime);
        let cursor = &mut job.github.as_mut().unwrap().progress.cursor;
        cursor.phase = 3;
        cursor.started = Some("start".into());
        cursor.target = Some("main".into());
        cursor.data = serde_json::json!({"baseline":"v1","base":{"sha":"old"}});
        queue(&mut runtime, &job);
        assert_eq!(candidate(&runtime).github.unwrap().progress.cursor.phase, 3);
        runtime.snapshot.repositories[0].observe(page("v2"), "discovery");
        let reset = candidate(&runtime).github.unwrap().progress.cursor;
        assert_eq!(reset.phase, 0);
        assert!(reset.data.is_null() && reset.started.is_none());
        assert_ne!(
            reset.version,
            job.github.as_ref().unwrap().progress.cursor.version
        );
        let result = if failed {
            Err(anyhow::anyhow!("late failure"))
        } else {
            Ok(ScopeResult {
                items: vec![],
                incremental: true,
                github: Some(job.github.as_ref().unwrap().progress.clone()),
                repository: Some(RepositoryObservation {
                    upcoming: ComponentOutcome::Fresh(Some(ReleaseObservation {
                        tag: "main".into(),
                        pull_requests: ComponentOutcome::Fresh(vec!["obsolete".into()]),
                        ..Default::default()
                    })),
                    ..Default::default()
                }),
            })
        };
        assert_eq!(
            Batch::new(&mut runtime).complete(&job, result, "start"),
            "Superseded"
        );
        assert_eq!(
            runtime.snapshot.repositories[0].upcoming,
            Evidence::default()
        );
        assert_eq!(
            candidate(&runtime).github.unwrap().progress.cursor.version,
            reset.version
        );
    }
}

#[test]
fn first_launch_initializes_independent_components_and_pause_survives_restart() {
    let runtime = github_runtime();
    assert!(runtime.github_refresh);
    assert!(!runtime.background_refresh);
    let jobs = planned(&runtime);
    for component in [
        GitHubComponent::PullRequests,
        GitHubComponent::Releases,
        GitHubComponent::Upcoming,
        GitHubComponent::Deployments,
        GitHubComponent::Advisories,
    ] {
        assert!(
            jobs.iter()
                .any(|j| j.github.as_ref().unwrap().progress.component == component)
        );
    }
    runtime.store.set_github_refresh(false).unwrap();
    assert!(
        !crate::api::Runtime::new(runtime.store)
            .unwrap()
            .github_refresh
    );
}

#[test]
fn page_patch_and_cursor_survive_restart_and_only_finished_reconciliation_removes_missing_records()
{
    let mut runtime = github_runtime();
    let job = planned(&runtime)
        .into_iter()
        .find(|j| j.github.as_ref().unwrap().progress.component == GitHubComponent::Releases)
        .unwrap();
    queue(&mut runtime, &job);
    runtime.snapshot.repositories.push(Repository {
        name: "org/repo".into(),
        releases: Evidence {
            value: vec![Release {
                tag: "old".into(),
                ..Default::default()
            }]
            .into(),
            ..Default::default()
        },
        ..Default::default()
    });
    let result = |finished| {
        let mut progress = job.github.as_ref().unwrap().progress.clone();
        progress.cursor.full_scan = true;
        progress.cursor.seen = vec!["new".into()];
        progress.cursor.page = 2;
        progress.cursor.started = if finished {
            None
        } else {
            Some("2026-01-01T00:00:00Z".into())
        };
        ScopeResult {
            items: vec![],
            incremental: true,
            github: Some(progress),
            repository: Some(RepositoryObservation {
                releases: ComponentOutcome::Fresh(vec![ReleaseObservation {
                    tag: "new".into(),
                    ..Default::default()
                }]),
                merge_releases: true,
                ..Default::default()
            }),
        }
    };
    Batch::new(&mut runtime).complete(&job, Ok(result(false)), "start");
    assert_eq!(runtime.snapshot.repositories[0].releases.value.len(), 2);
    persist_for_restart(&mut runtime);
    let mut reopened = crate::api::Runtime::new(runtime.store).unwrap();
    assert_eq!(reopened.jobs[0].github.as_ref().unwrap().cursor.page, 2);
    assert_eq!(reopened.snapshot.repositories[0].releases.value.len(), 2);
    Batch::new(&mut reopened).complete(&job, Ok(result(true)), "end");
    assert_eq!(reopened.snapshot.repositories[0].releases.value.len(), 1);
    assert_eq!(
        reopened.snapshot.repositories[0].releases.value[0].tag,
        "new"
    );
}

#[test]
fn failed_pr_component_keeps_release_jobs_due_and_preserves_its_watermark() {
    let mut runtime = github_runtime();
    let job = planned(&runtime)
        .into_iter()
        .find(|j| j.github.as_ref().unwrap().progress.component == GitHubComponent::PullRequests)
        .unwrap();
    queue(&mut runtime, &job);
    Batch::new(&mut runtime).complete(&job, Err(anyhow::anyhow!("HTTP 502")), "start");
    let progress = runtime.jobs[0].github.as_ref().unwrap();
    assert!(progress.cursor.last_success.is_none());
    assert_eq!(progress.cursor.page_size, 5);
    let jobs = planned(&runtime);
    assert!(
        jobs.iter()
            .any(|j| j.github.as_ref().unwrap().progress.component == GitHubComponent::Releases)
    );
    assert!(!jobs.iter().any(
            |j| j.github.as_ref().unwrap().progress.component == GitHubComponent::PullRequests
        ));
}

#[test]
fn head_change_resets_details_and_failed_pages_resume_only_for_the_new_head() {
    use serde_json::json;
    for (status, outcome) in [("SUCCESS", Ci::Passed), ("FAILURE", Ci::Failed)] {
        let mut runtime = github_runtime();
        let a: Item = serde_json::from_value(json!({
            "id":"p","key":"org/repo#1","scope":"org/repo","source":"GitHub","kind":"PullRequest",
            "title":"PR","url":"","stage":"Review","source_status":"OPEN","people":[],"description":"","updated_at":"same",
            "checks":{"sha":"A","complete":true,"merge_status":"CLEAN","rows":[{"source":"CommitStatus","status":status,"name":"old"}]},
            "raw":{"number":1,"headRefOid":"A","githubDetailUpdatedAt":"same","githubDetailFetchedAt":1,"additions":42,"comments":[{}]}
        })).unwrap();
        runtime.snapshot.items.push(a.clone());
        let history = runtime.snapshot.clone();
        let detail = |r: &crate::api::Runtime| {
            planned(r).into_iter().find(|j| {
                j.github.as_ref().unwrap().progress.component == GitHubComponent::PullRequestDetails
            })
        };
        let old = detail(&runtime).unwrap();
        queue(&mut runtime, &old);
        let result = |item| ScopeResult {
            items: vec![item],
            incremental: true,
            repository: None,
            github: None,
        };
        let mut discovery = a.clone();
        discovery.checks = None;
        discovery.raw = json!({"number":1,"headRefOid":"B"});
        runtime
            .catalog
            .merge(&mut runtime.snapshot, &old.scope, result(discovery.clone()));
        let b = &runtime.snapshot.items[0];
        assert_eq!(b.ci(), Some(Ci::Incomplete));
        assert!(b.merge_status().is_none() && b.checks.is_none());
        assert!(b.raw["githubDetailUpdatedAt"].is_null() && b.raw["additions"].is_null());
        assert_eq!(b.raw["comments"], json!([{}]));
        assert_eq!(
            Batch::new(&mut runtime).complete(&old, Ok(result(a)), "late"),
            "Superseded"
        );
        let start = detail(&runtime).unwrap();
        let plan = start.github.as_ref().unwrap();
        assert_ne!(
            plan.progress.cursor.version,
            old.github.unwrap().progress.cursor.version
        );
        assert_eq!(plan.progress.cursor.phase, 0);
        runtime.jobs = Planner::new(&runtime)
            .queue(std::slice::from_ref(&start))
            .unwrap();
        let mut partial = plan.target.clone().unwrap();
        partial.checks=serde_json::from_value(json!({"sha":"B","merge_status":"CLEAN","complete":false,"rows":[{"source":"CheckRun","status":"SUCCESS","name":"new"}]})).unwrap();
        let mut page = result(partial);
        let mut progress = plan.progress.clone();
        progress.cursor.phase = 5;
        progress.cursor.page = 2;
        progress.cursor.started = Some("start".into());
        page.github = Some(progress);
        Batch::new(&mut runtime).complete(&start, Ok(page), "start");
        assert_eq!(runtime.snapshot.items[0].ci(), Some(Ci::Incomplete));
        assert!(runtime.snapshot.items[0].merge_status().is_none());
        let continuation = detail(&runtime).unwrap();
        Batch::new(&mut runtime).complete(&continuation, Err(anyhow::anyhow!("502")), "failed");
        persist_for_restart(&mut runtime);
        let mut runtime = crate::api::Runtime::new(runtime.store).unwrap();
        assert_eq!(runtime.snapshot.items[0].ci(), Some(Ci::Unavailable));
        assert!(detail(&runtime).is_none());
        let mut planner = Planner::new(&runtime);
        let retry = planner
            .scope_jobs(start.scope.clone(), None, false, true, false)
            .pop()
            .unwrap();
        runtime.jobs = planner.queue(std::slice::from_ref(&retry)).unwrap();
        let plan = retry.github.as_ref().unwrap();
        assert_eq!(
            (plan.progress.cursor.phase, plan.progress.cursor.page),
            (5, 2)
        );
        let mut completed = plan.target.clone().unwrap();
        completed.raw["githubDetailError"] = json!(null);
        completed.raw["githubDetailCursor"] = json!(null);
        completed.checks.as_mut().unwrap().complete = true;
        assert_eq!(
            Batch::new(&mut runtime).complete(&retry, Ok(result(completed)), "retry"),
            "Succeeded"
        );
        runtime
            .catalog
            .merge(&mut runtime.snapshot, &start.scope, result(discovery));
        let b = &runtime.snapshot.items[0];
        assert_eq!(b.ci(), Some(Ci::Passed));
        assert_eq!(b.merge_status(), Some("CLEAN"));
        assert_eq!(b.head_checks().unwrap().rows[0].name, "new");
        assert_eq!(history.items[0].ci(), Some(outcome));
    }
}

#[test]
fn discovery_patch_keeps_enrichment_and_branch_change_restarts_only_candidate() {
    let mut runtime = github_runtime();
    let item: Item = serde_json::from_value(serde_json::json!({
        "id":"github:org/repo#1","key":"org/repo#1","scope":"org/repo","source":"GitHub","kind":"PullRequest","title":"Old","url":"","stage":"Review","source_status":"OPEN",
        "people":["author","reviewer"],"description":"","updated_at":"old",
        "checks":{"sha":"abc","complete":true,"merge_status":"CLEAN","rows":[{"source":"CheckRun","status":"SUCCESS","name":"unit"}]},
        "raw":{"headRefOid":"abc","comments":[{"body":"keep"}],"reviews":[{"author":{"login":"reviewer"}}]}
    })).unwrap();
    runtime.snapshot.items.push(item.clone());
    let mut patch = item;
    patch.updated_at = "new".into();
    patch.checks = None;
    patch.raw = serde_json::json!({"number":1,"headRefOid":"abc"});
    Catalog::default().merge(
        &mut runtime.snapshot,
        &Scope {
            source: Source::GitHub,
            scope: "org/repo".into(),
        },
        ScopeResult {
            items: vec![patch],
            incremental: true,
            github: None,
            repository: None,
        },
    );
    assert_eq!(runtime.snapshot.items[0].raw["comments"][0]["body"], "keep");
    assert_eq!(runtime.snapshot.items[0].ci(), Some(Ci::Passed));
    assert_eq!(runtime.snapshot.items[0].merge_status(), Some("CLEAN"));
    let job = planned(&runtime)
        .into_iter()
        .find(|j| j.github.as_ref().unwrap().progress.component == GitHubComponent::Upcoming)
        .unwrap();
    queue(&mut runtime, &job);
    runtime.jobs[0].github.as_mut().unwrap().cursor.phase = 3;
    runtime.jobs[0].github.as_mut().unwrap().cursor.started = Some("started".into());
    runtime
        .config
        .release_branches
        .insert("org/repo".into(), "release".into());
    persist_for_restart(&mut runtime);
    let reopened = crate::api::Runtime::new(runtime.store).unwrap();
    assert_eq!(reopened.jobs[0].github.as_ref().unwrap().cursor.phase, 0);
    assert!(
        reopened.jobs[0]
            .github
            .as_ref()
            .unwrap()
            .cursor
            .started
            .is_none()
    );
}

#[test]
fn persisted_work_identity_reuses_cursor_across_branch_changes_and_restart() {
    let mut runtime = crate::api::Runtime::new(
        falcon_storage::Store::open(std::path::Path::new(":memory:")).unwrap(),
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
            "updated_at":"", "raw":{}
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
        github: None,
        last_success: Some("2026-11-01T12:00:00Z".into()),
        error: Some("delivery failed".into()),
    });
    runtime
        .config
        .release_branches
        .insert(scope.scope.clone(), "release".into());
    persist_for_restart(&mut runtime);
    let mut reopened = crate::api::Runtime::new(runtime.store).unwrap();
    assert_eq!(reopened.epoch, 2);
    assert_eq!(reopened.jobs[0].state, "Partial");
    assert_eq!(reopened.jobs[0].identity, identity);
    let current = Connections::new(&reopened.config)
        .get(&scope)
        .unwrap()
        .clone();
    assert_ne!(current.delivery, identity.delivery);
    let job = Planner::new(&reopened).plan_job(scope.clone(), current, None, false);
    assert_eq!(job.since.as_deref(), Some("2026-11-01T11:55:00+00:00"));
    assert!(job.github.is_none());

    // A cross-scope declaration watches its prerequisite repository, not its author.
    reopened.snapshot.edges.push(Edge {
        from: "jira:ENG-123".into(),
        to: "pr1".into(),
        relation: Relation::DependsOn,
        condition: Some("@deployed(stage)".into()),
        evidence: String::new(),
    });
    let watched =
        Planner::new(&reopened).plan_job(scope.clone(), job.identity.clone(), None, false);
    assert!(watched.github.is_none());
    assert_eq!(watched.since, job.since);
    let single = Planner::new(&reopened).plan_job(
        scope.clone(),
        job.identity.clone(),
        Some(reopened.snapshot.items[0].clone()),
        false,
    );
    assert!(single.github.is_none());

    // Membership removal invalidates the same persisted identity on restart.
    reopened.config.repositories.clear();
    reopened.config.release_branches.clear();
    persist_for_restart(&mut reopened);
    let reopened = crate::api::Runtime::new(reopened.store).unwrap();
    assert_eq!(reopened.jobs[0].state, "Superseded");
    assert!(reopened.jobs[0].last_success.is_none());
}

#[test]
fn restart_rejects_old_connection_cursors_using_the_captured_typed_identity() {
    for source in [Source::Jira, Source::Linear] {
        let mut runtime = crate::api::Runtime::new(
            falcon_storage::Store::open(std::path::Path::new(":memory:")).unwrap(),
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
            github: None,
            last_success: Some("2026-11-01T12:00:00Z".into()),
            error: None,
        });
        match source {
            Source::Jira => {
                runtime.config.jira.as_mut().unwrap().base_url = "https://other.example".into()
            }
            _ => runtime.config.linear.as_mut().unwrap().token_env = "OTHER_TOKEN".into(),
        }
        persist_for_restart(&mut runtime);
        let reopened = crate::api::Runtime::new(runtime.store).unwrap();
        assert_eq!(reopened.jobs[0].state, "Superseded");
        assert!(reopened.jobs[0].last_success.is_none());
        let current = Connections::new(&reopened.config)
            .get(&scope)
            .unwrap()
            .clone();
        assert!(
            Planner::new(&reopened)
                .plan_job(scope, current, None, false)
                .since
                .is_none()
        );
    }
}

#[test]
fn duplicate_cache_key_is_readable_from_logs_after_restart() {
    let dir = std::env::temp_dir().join(format!(
        "falcon-log-test-{}-{}",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap()
    ));
    let mut runtime = github_runtime();
    let repo = Repository {
        name: "org/repo".into(),
        ..Default::default()
    };
    runtime.snapshot.repositories = vec![repo.clone(), repo].into();
    let (events, _) = tokio::sync::broadcast::channel(8);
    let state = AppState {
        runtime: std::sync::Arc::new(falcon_application::runtime::Shared::new(runtime)),
        events,
        shutdown: Default::default(),
    };
    let (subscriber, guard) = crate::logs::subscriber(&dir).unwrap();
    tracing::subscriber::with_default(subscriber, || {
        let _span = tracing::info_span!("refresh", run_id = "test-run").entered();
        finish_refresh(&state, &[], true, false);
    });
    drop(guard);
    drop(state);
    let logs = crate::logs::recent(&dir).unwrap();
    let event = &logs["entries"][0];
    assert_eq!(event["fields"]["message"], "Could not persist refresh");
    assert_eq!(event["span"]["run_id"], "test-run");
    let error = event["fields"]["error"].as_str().unwrap();
    assert!(error.contains(r#"kind="repository" id="org/repo""#));
    assert!(error.contains("UNIQUE constraint failed"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn partial_delivery_is_persisted_without_invalidating_successful_work_observations() {
    let runtime = crate::api::Runtime::new(
        falcon_storage::Store::open(std::path::Path::new(":memory:")).unwrap(),
    )
    .unwrap();
    let (events, _) = tokio::sync::broadcast::channel(8);
    let state = AppState {
        runtime: std::sync::Arc::new(falcon_application::runtime::Shared::new(runtime)),
        events,
        shutdown: tokio_util::sync::CancellationToken::new(),
    };
    {
        let mut runtime = state.runtime.write();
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
            github: None,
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
    let runtime = state.runtime.write();
    assert_eq!(
        runtime.status,
        "Refresh complete · 0 jobs · 0 failed · 0 partial"
    );
    assert!(runtime.snapshot.errors.is_empty());
    let jobs: Vec<SyncJob> = runtime.store.load_jobs().unwrap();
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
            falcon_storage::Store::open(std::path::Path::new(":memory:")).unwrap(),
        )
        .unwrap();
        let (events, _) = tokio::sync::broadcast::channel(8);
        let state = AppState {
            runtime: std::sync::Arc::new(falcon_application::runtime::Shared::new(runtime)),
            events,
            shutdown: tokio_util::sync::CancellationToken::new(),
        };
        {
            let mut runtime = state.runtime.write();
            runtime.syncing = true;
            runtime.config.repositories = vec!["org/repo".into()];
            runtime.snapshot.items.push(
                serde_json::from_value(serde_json::json!({
                    "id":"partial", "key":"PR1", "title":"Completed scope cache",
                    "url":"https://example.com", "source":"GitHub", "kind":"PullRequest",
                    "scope":"org/repo", "stage":"Review", "source_status":"OPEN",
                    "people":[], "description":"Keep this even if another job panics",
                    "updated_at":"", "raw":{}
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
                github: None,
                last_success: None,
                error: None,
            });
        }
        if !panicked {
            state.shutdown.cancel();
        }
        finish_refresh(&state, &[], true, panicked);
        let runtime = state.runtime.write();
        assert!(!runtime.syncing);
        assert_eq!(runtime.status, "Refresh interrupted");
        let cached = runtime.store.load_snapshot().unwrap();
        assert_eq!(cached.synced_at, runtime.snapshot.synced_at);
        assert!(!cached.synced_at.is_empty());
        assert_eq!(cached.items[0].title, "Completed scope cache");
        assert!(cached.errors[0].message.contains("Refresh interrupted"));
        let jobs: Vec<SyncJob> = runtime.store.load_jobs().unwrap();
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
async fn empty_retry_publishes_status_without_advancing_cache_or_history() {
    let runtime = github_runtime();
    let state = AppState {
        runtime: std::sync::Arc::new(falcon_application::runtime::Shared::new(runtime)),
        events: tokio::sync::broadcast::channel(8).0,
        shutdown: Default::default(),
    };
    let mut notifications = state.events.subscribe();
    let response = launch(
        state.clone(),
        Request {
            retry_failed: true,
            ..Default::default()
        },
        true,
    )
    .await;
    assert!(matches!(response, Ok(StatusCode::NO_CONTENT)));
    assert!(matches!(notifications.try_recv(), Ok(Notification::Change)));
    let runtime = state.runtime.write();
    assert_eq!(runtime.status, "Nothing to retry in the selected scopes");
    assert!(!runtime.syncing);
    assert_eq!(runtime.data_revision, 0);
    assert!(runtime.store.load_snapshot().unwrap().synced_at.is_empty());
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

#[tokio::test]
async fn only_manual_scope_completion_commits_an_observation() {
    let runtime = crate::api::Runtime::new(
        falcon_storage::Store::open(std::path::Path::new(":memory:")).unwrap(),
    )
    .unwrap();
    let (events, _) = tokio::sync::broadcast::channel(8);
    let state = AppState {
        runtime: std::sync::Arc::new(falcon_application::runtime::Shared::new(runtime)),
        events,
        shutdown: tokio_util::sync::CancellationToken::new(),
    };
    // Empty automatic ticks are no-ops; manual runs can observe an empty workspace.
    for (record_history, expected_observations) in [(false, 0), (true, 1), (false, 1)] {
        assert_eq!(
            launch(state.clone(), Request::default(), record_history)
                .await
                .unwrap_or_else(|_| panic!("refresh should launch")),
            if record_history {
                StatusCode::ACCEPTED
            } else {
                StatusCode::NO_CONTENT
            }
        );
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            while state.runtime.write().syncing {
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        let runtime = state.runtime.write();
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
        let cached = runtime.store.load_snapshot().unwrap();
        assert_eq!(cached.synced_at.is_empty(), expected_observations == 0);
        assert_eq!(cached.synced_at, runtime.snapshot.synced_at);
        let jobs: Vec<SyncJob> = runtime.store.load_jobs().unwrap();
        assert!(jobs.is_empty());
    }
}

#[test]
fn rotation_skips_empty_detail_jobs_without_consuming_the_budget() {
    let mut runtime = github_runtime();
    runtime.config.repositories = (0..12).map(|i| format!("org/r{i}")).collect();
    let mut planner = Planner::new(&runtime);
    let jobs: Vec<_> = falcon_sources::scopes(&runtime.config)
        .into_iter()
        .take(10)
        .flat_map(|s| planner.scope_jobs(s, None, false, false, false))
        .collect();
    runtime.jobs = planner.queue(&jobs).unwrap();
    for j in &mut runtime.jobs {
        j.github.as_mut().unwrap().next_due = 200;
    }
    runtime.snapshot.repositories.push(Repository {
        name: "org/r4".into(),
        releases: Evidence {
            value: vec![Release {
                tag: "v1".into(),
                ..Default::default()
            }]
            .into(),
            ..Default::default()
        },
        ..Default::default()
    });
    let scopes = Planner::new(&runtime).automatic(&Rotation::default(), 100, 0);
    assert_eq!(
        scopes.iter().map(|s| s.scope.as_str()).collect::<Vec<_>>(),
        ["org/r4", "org/r10", "org/r11"]
    );
}

fn cached_pr() -> Item {
    serde_json::from_value(serde_json::json!({"id":"pr1","key":"org/repo#1","title":"Original","url":"https://github.com/org/repo/pull/1","source":"GitHub","kind":"PullRequest","scope":"org/repo","stage":"Review","source_status":"OPEN","people":[],"description":"","updated_at":"2026-11-01T00:00:00Z","raw":{"headRefOid":"old"}})).unwrap()
}

#[test]
fn superseded_details_never_restore_deleted_or_changed_evidence() {
    for failed in [false, true] {
        for case in [
            "changed head",
            "deleted PR",
            "deleted release",
            "republished release",
        ] {
            let mut runtime = github_runtime();
            runtime.snapshot.items.push(cached_pr());
            runtime.snapshot.repositories.push(Repository {
                name: "org/repo".into(),
                releases: Evidence {
                    value: vec![Release {
                        tag: "v1".into(),
                        published_at: "old".into(),
                        ..Default::default()
                    }]
                    .into(),
                    ..Default::default()
                },
                ..Default::default()
            });
            let component = if case.ends_with("release") {
                GitHubComponent::ReleaseDetails
            } else {
                GitHubComponent::PullRequestDetails
            };
            let job = planned(&runtime)
                .into_iter()
                .find(|j| j.github.as_ref().unwrap().progress.component == component)
                .unwrap();
            queue(&mut runtime, &job);
            match case {
                "changed head" => runtime.snapshot.items[0].raw["headRefOid"] = "new".into(),
                "deleted PR" => runtime.snapshot.items.truncate(0),
                "deleted release" => runtime.snapshot.repositories[0].releases.value.truncate(0),
                _ => runtime.snapshot.repositories[0].releases.value[0].published_at = "new".into(),
            }
            let before = serde_json::to_value(&runtime.snapshot).unwrap();
            let plan = job.github.as_ref().unwrap();
            let result = if failed {
                Err(anyhow::anyhow!("late failure"))
            } else {
                Ok(ScopeResult {
                    github: Some(plan.progress.clone()),
                    items: plan.target.clone().into_iter().collect(),
                    incremental: true,
                    repository: (component == GitHubComponent::ReleaseDetails).then(|| {
                        RepositoryObservation {
                            release_detail: Some(ReleaseObservation {
                                tag: "v1".into(),
                                ..Default::default()
                            }),
                            ..Default::default()
                        }
                    }),
                })
            };
            assert_eq!(
                Batch::new(&mut runtime).complete(&job, result, "late"),
                "Superseded",
                "{case}"
            );
            assert_eq!(serde_json::to_value(&runtime.snapshot).unwrap(), before);
            assert!(
                runtime.jobs[0]
                    .github
                    .as_ref()
                    .unwrap()
                    .cursor
                    .target
                    .is_none()
            );
            assert!(runtime.jobs[0].last_success.is_none());
        }
    }
}

#[test]
fn failed_checkpoint_restores_evidence_and_cursor_before_publication() {
    let mut runtime = github_runtime();
    runtime.snapshot.items.push(cached_pr());
    let job = planned(&runtime)
        .into_iter()
        .find(|j| j.github.as_ref().unwrap().progress.component == GitHubComponent::PullRequests)
        .unwrap();
    queue(&mut runtime, &job);
    runtime.persist(None).unwrap();
    let shared = falcon_application::runtime::Shared::new(runtime);
    let pinned = shared.read();
    {
        let mut writer = shared.write();
        let mut item = cached_pr();
        item.title = "Uncommitted".into();
        let mut progress = job.github.as_ref().unwrap().progress.clone();
        progress.cursor.page = 2;
        let result = ScopeResult {
            github: Some(progress),
            items: vec![item],
            incremental: true,
            repository: None,
        };
        let repo = Repository {
            name: "org/repo".into(),
            ..Default::default()
        };
        writer.snapshot.repositories = [repo.clone(), repo].into();
        assert_eq!(
            shared.read().workspace.work().item("pr1").unwrap().title,
            "Original"
        );
        let updates = vec![falcon_sources::Update::Finished(0, Box::new(Ok(result)))];
        assert!(
            Batch::new(&mut writer)
                .apply(std::slice::from_ref(&job), updates, &mut 0, "uncommitted")
                .is_err()
        );
        assert_eq!(writer.jobs[0].state, "Failed");
        assert_eq!(writer.jobs[0].github.as_ref().unwrap().cursor.page, 0);
        assert_eq!(
            writer.store.load_snapshot().unwrap().items[0].title,
            "Original"
        );
    }
    assert_eq!(shared.read().workspace.snapshot.items[0].title, "Original");
    {
        let mut writer = shared.write();
        let mut item = cached_pr();
        item.title = "Retried".into();
        let mut progress = job.github.as_ref().unwrap().progress.clone();
        progress.cursor.page = 2;
        let result = ScopeResult {
            github: Some(progress),
            items: vec![item],
            incremental: true,
            repository: None,
        };
        let updates = vec![
            falcon_sources::Update::Started(0),
            falcon_sources::Update::Finished(0, Box::new(Ok(result))),
        ];
        Batch::new(&mut writer)
            .apply(&[job], updates, &mut 0, "retried")
            .unwrap();
        let jobs = writer.store.load_jobs::<SyncJob>().unwrap();
        assert_eq!(jobs[0].github.as_ref().unwrap().cursor.page, 2);
        assert_eq!(
            writer.store.load_snapshot().unwrap().items[0].title,
            "Retried"
        );
        assert_eq!(writer.store.history_revision(), 0);
    }
    assert_eq!(
        shared.read().workspace.work().item("pr1").unwrap().title,
        "Retried"
    );
    assert_eq!(
        pinned.workspace.work().item("pr1").unwrap().title,
        "Original"
    );
}

#[test]
fn rotation_bounds_github_and_preserves_ticket_fairness_during_cooldown() {
    let mut runtime = github_runtime();
    runtime.config.repositories = (0..500).map(|i| format!("org/r{i}")).collect();
    runtime.config.linear = Some(LinearConfig {
        teams: vec!["A".into(), "B".into()],
        token_env: "TOKEN".into(),
    });
    runtime.background_refresh = true;
    let mut rotation = Rotation::default();
    let mut visited = std::collections::HashSet::new();
    for i in 0..63 {
        let scopes = Planner::new(&runtime).automatic(&rotation, 100, 0);
        assert_eq!(scopes.len(), 9);
        assert_eq!(scopes[0].scope, if i % 2 == 0 { "A" } else { "B" });
        visited.extend(scopes[1..].iter().cloned());
        rotation.advance(&scopes);
    }
    assert_eq!(visited.len(), 500);
    let tickets = Planner::new(&runtime).automatic(&rotation, 100, 101);
    assert_eq!(tickets.len(), 1);
    assert_eq!(tickets[0].scope, "B");
    runtime.config.repositories.remove(3);
    assert_eq!(
        Planner::new(&runtime).automatic(&rotation, 101, 101)[1].scope,
        "org/r0"
    );
}
