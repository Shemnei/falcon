use super::api::{self, AppState, Runtime};
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use falcon_core::{model::*, settings::SettingsDraft};
use falcon_storage::Store;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use tower::ServiceExt;

fn state() -> AppState {
    let store = Store::open(Path::new(":memory:")).unwrap();
    let runtime = Runtime::new(store).unwrap();
    let (events, _) = tokio::sync::broadcast::channel(8);
    AppState {
        runtime: Arc::new(falcon_application::runtime::Shared::new(runtime)),
        events,
        shutdown: tokio_util::sync::CancellationToken::new(),
    }
}

#[tokio::test]
async fn job_pages_reconcile_skipped_progress_retries_and_epoch_changes() {
    let state = state();
    let epoch = state.runtime.read().version.0;
    let read = async |query: &str| {
        let (status, result) = call(
            &state,
            "GET",
            &format!("/api/sync/jobs?{query}"),
            Value::Null,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        result
    };
    {
        let mut r = state.runtime.write();
        r.config.repositories = vec!["org/app".into(), "org/other".into()];
        let connections = falcon_sources::Connections::new(&r.config);
        for scope in ["org/app", "org/other"] {
            let identity = connections
                .get(&falcon_sources::Scope {
                    source: Source::GitHub,
                    scope: scope.into(),
                })
                .unwrap()
                .clone();
            for component in falcon_sources::GitHubComponent::ALL {
                r.jobs.push(crate::sync::SyncJob {
                    source: Source::GitHub,
                    scope: scope.into(),
                    item_id: None,
                    identity: identity.clone(),
                    delivery_revoked: false,
                    state: "Succeeded".into(),
                    last_success: None,
                    error: None,
                    github: Some(falcon_sources::GitHubProgress {
                        component,
                        next_due: 0,
                        cursor: falcon_sources::GitHubCursor {
                            initialized: true,
                            seen: vec!["private".into()],
                            ..Default::default()
                        },
                    }),
                });
            }
        }
        r.refresh_revision = 1;
    }
    let first = read("source=GitHub").await;
    assert_eq!(first["total"], 2);
    assert_eq!(first["jobs"], json!([]));
    let second = read("scope=org/app&page=1").await;
    assert_eq!(second["total"], 7);
    assert_eq!(second["jobs"].as_array().unwrap().len(), 2);
    assert!(!second.to_string().contains("private"));
    for (revision, phase) in [
        (2, "Running"),
        (3, "Failed"),
        (4, "Running"),
        (5, "Succeeded"),
    ] {
        {
            let mut r = state.runtime.write();
            r.jobs[6].state = phase.into();
            r.jobs[6].error = (phase == "Failed").then(|| "timeout".into());
            r.refresh_revision = revision;
        }
        let delta = read(&format!("epoch={epoch}&since=1")).await;
        assert_eq!(delta["reset"], false);
        assert_eq!(delta["scopes"].as_array().unwrap().len(), 1);
        assert_eq!(delta["scopes"][0]["failed"], phase == "Failed");
        let details = read(&format!("epoch={epoch}&since=1&scope=org/app&page=1")).await;
        assert_eq!(details["jobs"].as_array().unwrap().len(), 1);
        assert_eq!(details["jobs"][0]["slot"], 6);
        assert_eq!(details["jobs"][0]["state"], phase);
    }
    assert_eq!(
        read(&format!("epoch={epoch}&since=5")).await["scopes"],
        json!([])
    );
    assert_eq!(read("epoch=999&since=5").await["reset"], true);
    {
        let mut r = state.runtime.write();
        r.jobs[6].state = "Superseded".into();
        r.refresh_revision += 1;
    }
    let reset = read(&format!("epoch={epoch}&since=5&scope=org/app&page=1")).await;
    assert_eq!(reset["reset"], true);
    assert_eq!(reset["total"], 6);
}

#[tokio::test]
async fn repository_pages_keep_totals_and_exact_off_page_detail() {
    let state = state();
    {
        let mut r = state.runtime.write();
        r.config.repositories = vec!["org/app".into()];
        let mut repo = Repository {
            name: "org/app".into(),
            ..Default::default()
        };
        repo.observe(
            RepositoryObservation {
                releases: ComponentOutcome::Fresh(
                    (1..=200)
                        .map(|i| ReleaseObservation {
                            tag: format!("v{i}"),
                            published_at: format!("{i:03}"),
                            resolved_commit: ComponentOutcome::Fresh(ResolvedCommit {
                                sha: format!("sha{i}"),
                                tree_sha: None,
                            }),
                            pull_requests: ComponentOutcome::Fresh(
                                (0..100).map(|j| format!("pr-{i}-{j}")).collect(),
                            ),
                            ..Default::default()
                        })
                        .collect(),
                ),
                deployments: ComponentOutcome::Fresh(
                    (1..=200)
                        .map(|i| Deployment {
                            id: Some(i),
                            sha: format!("sha{i}"),
                            created_at: format!("{i:03}"),
                            environment: "prod".into(),
                            reference: String::new(),
                            state: "success".into(),
                            ancestors: vec![],
                            observed_success: true,
                            url: String::new(),
                        })
                        .collect(),
                ),
                ..Default::default()
            },
            "now",
        );
        r.snapshot.repositories.push(repo);
    }
    let read = async |query: &str| {
        let (_, mut result) = call(
            &state,
            "GET",
            &format!("/api/delivery/repositories?repo=org/app&{query}"),
            Value::Null,
        )
        .await;
        result["repositories"][0].take()
    };
    let overview = read("").await;
    assert_eq!(overview["release_count"], 200);
    assert_eq!(overview["deployment_count"], 200);
    assert_eq!(overview["releases"].as_array().unwrap().len(), 1);
    assert_eq!(overview["deployments"].as_array().unwrap().len(), 1);
    let page = read("kind=releases&page=19").await;
    assert_eq!(page["pages"], 20);
    assert_eq!(page["published"][9]["tag"], "v1");
    assert_eq!(page["published"][9]["prs"], 100);
    let selected = read("kind=release&tag=v2").await;
    assert_eq!(selected["releases"][0]["investigation"]["previous"], "v1");
    assert_eq!(selected["deployments"][0]["id"], 2);
    let history = read("kind=deployments&environment=prod&page=1").await;
    assert_eq!(history["deployments"].as_array().unwrap().len(), 10);
    assert_eq!(history["deployments"][0]["release_tag"], "v190");
    let old = read(
        "kind=deployments&environment=prod&deployment=%5B%22deployment%22,%22org/app%22,%221%22%5D",
    )
    .await;
    assert_eq!(old["releases"][0]["release"]["tag"], "v1");
}

#[tokio::test]
async fn delivery_merge_checkpoint_and_api_preserve_failed_evidence_and_expose_status() {
    let state = state();
    let scope = falcon_sources::Scope {
        source: Source::GitHub,
        scope: "org/repo".into(),
    };
    let release = || ReleaseObservation {
        tag: "v1".into(),
        resolved_commit: ComponentOutcome::Fresh(ResolvedCommit {
            sha: "sha1".into(),
            tree_sha: Some("tree1".into()),
        }),
        inventory: ComponentOutcome::Fresh(Inventory {
            commit: "sha1".into(),
            dependencies: vec![Dependency {
                ecosystem: "npm".into(),
                name: "pkg".into(),
                version: "2.0.0".into(),
                resolved: true,
                evidence: "bun.lock".into(),
            }],
            packages: vec![],
        }),
        ..Default::default()
    };
    {
        let mut runtime = state.runtime.write();
        runtime
            .apply_settings(SettingsDraft {
                config: Config {
                    repositories: vec![scope.scope.clone()],
                    ..Default::default()
                },
                preferences: Default::default(),
            })
            .unwrap();
        falcon_application::sync::Catalog::default().merge(
            &mut runtime.snapshot,
            &scope,
            falcon_sources::ScopeResult {
                github: None,
                items: vec![],
                incremental: false,
                repository: Some(RepositoryObservation {
                    releases: ComponentOutcome::Fresh(vec![release()]),
                    upcoming: ComponentOutcome::Fresh(Some(ReleaseObservation {
                        tag: "main".into(),
                        ..release()
                    })),
                    advisories: ComponentOutcome::Fresh(vec![Advisory {
                        id: "GHSA-test".into(),
                        package: "pkg".into(),
                        ecosystem: "npm".into(),
                        vulnerable_range: "<2.0.0".into(),
                        patched_version: None,
                        severity: "high".into(),
                        state: "open".into(),
                        url: "".into(),
                    }]),
                    deployments: ComponentOutcome::Fresh(vec![Deployment {
                        ancestors: vec![],
                        observed_success: true,
                        id: Some(1),
                        environment: "prod".into(),
                        sha: "sha1".into(),
                        reference: "v1".into(),
                        state: "success".into(),
                        created_at: "first".into(),
                        url: "".into(),
                    }]),
                    ..Default::default()
                }),
            },
        );
    }
    let (_, initial) = call(
        &state,
        "GET",
        "/api/delivery/repositories?repo=org/repo",
        Value::Null,
    )
    .await;
    assert_eq!(
        initial["repositories"][0]["releases"][0]["exposure"],
        json!(["Unaffected"])
    );
    {
        let mut runtime = state.runtime.write();
        falcon_application::sync::Catalog::default().merge(
            &mut runtime.snapshot,
            &scope,
            falcon_sources::ScopeResult {
                github: None,
                items: vec![],
                incremental: false,
                repository: Some(RepositoryObservation {
                    releases: ComponentOutcome::Failed("release timeout".into()),
                    advisories: ComponentOutcome::Failed("alerts forbidden".into()),
                    deployments: ComponentOutcome::Failed("deployment timeout".into()),
                    upcoming: ComponentOutcome::Fresh(Some(ReleaseObservation {
                        tag: "main".into(),
                        resolved_commit: ComponentOutcome::Fresh(ResolvedCommit {
                            sha: "sha2".into(),
                            tree_sha: Some("tree2".into()),
                        }),
                        inventory: ComponentOutcome::Failed("blob timeout".into()),
                        pull_requests: ComponentOutcome::Fresh(vec!["github:org/repo#2".into()]),
                        ..Default::default()
                    })),
                    ..Default::default()
                }),
            },
        );
        let snapshot = runtime.snapshot.clone();
        runtime
            .store
            .checkpoint(&snapshot, &Vec::<crate::sync::SyncJob>::new())
            .unwrap();
        runtime.snapshot = runtime.store.load_snapshot().unwrap();
        runtime.delivery_revision += 1;
    }
    let (_, persisted) = call(&state, "GET", "/api/state", Value::Null).await;
    assert_eq!(persisted["data"]["snapshot"]["repository_count"], 1);
    assert!(persisted["data"]["snapshot"].get("repositories").is_none());
    let repo = serde_json::to_value(&state.runtime.write().snapshot.repositories[0]).unwrap();
    assert_eq!(repo["advisories"]["value"][0]["id"], "GHSA-test");
    assert_eq!(repo["releases"]["status"]["state"], "Failed");
    assert!(repo["releases"]["status"]["last_success"].is_string());
    assert_eq!(
        repo["upcoming"]["value"]["resolved_commit"]["value"]["sha"],
        "sha2"
    );
    let (_, delivery) = call(
        &state,
        "GET",
        "/api/delivery/repositories?repo=org/repo",
        Value::Null,
    )
    .await;
    let report = &delivery["repositories"][0];
    assert_eq!(report["releases"][0]["release"]["tag"], "v1");
    assert_eq!(report["deployments"][0]["state"], "success");
    assert_eq!(
        report["components"]["advisories"]["error"],
        "alerts forbidden"
    );
    assert_eq!(report["releases"][0]["exposure"], json!(["Unknown"]));
    assert_eq!(
        report["upcoming"]["release"]["inventory"]["value"]["commit"],
        "sha1"
    );
    assert_eq!(
        report["upcoming"]["release"]["inventory"]["status"]["state"],
        "Failed"
    );
    assert_eq!(report["upcoming"]["investigation"]["changes"], Value::Null);
    let (_, security) = call(
        &state,
        "GET",
        "/api/delivery/repositories?repo=org/repo&kind=security",
        Value::Null,
    )
    .await;
    assert_eq!(security["repositories"][0]["fixes"], json!([null]));
    assert_eq!(
        report["upcoming"]["release"]["resolved_commit"]["value"]["sha"],
        "sha2"
    );
    assert_eq!(
        report["upcoming"]["release"]["resolved_commit"]["status"]["state"],
        "Fresh"
    );
    assert_eq!(
        report["upcoming"]["release"]["pull_requests"]["value"],
        json!(["github:org/repo#2"])
    );
    assert_eq!(
        report["upcoming"]["release"]["pull_requests"]["status"]["state"],
        "Fresh"
    );
    assert_eq!(
        report["upcoming"]["investigation"]["membership_status"],
        report["components"]["releases"]
    );
    let (_, matrix) = call(&state, "GET", "/api/delivery/matrix", Value::Null).await;
    assert_eq!(matrix["rows"][0]["sha"], "sha2");
    for view in [&matrix["rows"][0], &report["upcoming"]["investigation"]] {
        assert_eq!(view.get("prs"), Some(&Value::Null));
        assert_eq!(view["tickets"], json!([]));
        assert_eq!(view["cached_prs"], json!(["github:org/repo#2"]));
        assert_eq!(
            view["coverage"]["advisories"],
            report["components"]["advisories"]
        );
        assert_eq!(view["coverage"]["work"], report["components"]["releases"]);
        assert_eq!(view["coverage"]["unknown"], 1);
    }
    // An ordinary work-only result never fabricates delivery success or clears failures.
    {
        let mut runtime = state.runtime.write();
        falcon_application::sync::Catalog::default().merge(
            &mut runtime.snapshot,
            &scope,
            falcon_sources::ScopeResult {
                github: None,
                items: vec![],
                incremental: true,
                repository: None,
            },
        );
    }
    let (_, unchanged) = call(
        &state,
        "GET",
        "/api/delivery/repositories?repo=org/repo",
        Value::Null,
    )
    .await;
    assert_eq!(unchanged, delivery);
    {
        let mut runtime = state.runtime.write();
        runtime.snapshot.repositories[0].observe(
            RepositoryObservation {
                upcoming: ComponentOutcome::Fresh(Some(ReleaseObservation {
                    tag: "main".into(),
                    resolved_commit: ComponentOutcome::Failed("ref unavailable".into()),
                    inventory: ComponentOutcome::Failed("resolution unavailable".into()),
                    pull_requests: ComponentOutcome::Failed("comparison head unavailable".into()),
                    ..Default::default()
                })),
                ..Default::default()
            },
            "third",
        );
        runtime.delivery_revision += 1;
    }
    let (_, unavailable) = call(
        &state,
        "GET",
        "/api/delivery/repositories?repo=org/repo",
        Value::Null,
    )
    .await;
    let candidate = &unavailable["repositories"][0]["upcoming"]["release"];
    assert_eq!(candidate["resolved_commit"]["status"]["state"], "Failed");
    assert_eq!(candidate["resolved_commit"]["value"]["sha"], "sha2");
    assert!(candidate["resolved_commit"]["status"]["last_success"].is_string());
    assert_eq!(candidate["inventory"]["value"]["commit"], "sha1");
    assert_eq!(
        candidate["pull_requests"]["value"],
        json!(["github:org/repo#2"])
    );
    assert_eq!(candidate["pull_requests"]["status"]["state"], "Failed");
    {
        let mut runtime = state.runtime.write();
        falcon_application::sync::Catalog::default().merge(
            &mut runtime.snapshot,
            &scope,
            falcon_sources::ScopeResult {
                github: None,
                items: vec![],
                incremental: false,
                repository: Some(RepositoryObservation {
                    releases: ComponentOutcome::Fresh(vec![]),
                    advisories: ComponentOutcome::Fresh(vec![]),
                    deployments: ComponentOutcome::Fresh(vec![]),
                    upcoming: ComponentOutcome::Fresh(None),
                    ..Default::default()
                }),
            },
        );
    }
    state.runtime.write().delivery_revision += 1;
    let (_, cleared) = call(
        &state,
        "GET",
        "/api/delivery/repositories?repo=org/repo",
        Value::Null,
    )
    .await;
    for component in ["releases", "advisories", "deployments"] {
        assert_eq!(cleared["repositories"][0][component], json!([]));
        assert_eq!(
            cleared["repositories"][0]["components"][component]["state"],
            "Fresh"
        );
    }
    assert_eq!(cleared["repositories"][0]["upcoming"], Value::Null);
}

#[tokio::test]
async fn delivery_api_uses_one_package_identity_from_persisted_inventory_evidence() {
    let state = state();
    let dependency = |name: &str, version: &str| Dependency {
        ecosystem: "pip".into(),
        name: name.into(),
        version: version.into(),
        resolved: true,
        evidence: "uv.lock".into(),
    };
    let release = |tag: &str, dependencies| ReleaseObservation {
        tag: tag.into(),
        inventory: ComponentOutcome::Fresh(Inventory {
            commit: "sha1".into(),
            dependencies,
            packages: vec![],
        }),
        ..Default::default()
    };
    {
        let mut runtime = state.runtime.write();
        runtime.config.repositories = vec!["org/consumer".into(), "org/owner".into()];
        let mut consumer = Repository {
            name: "org/consumer".into(),
            ..Default::default()
        };
        consumer.observe(
            RepositoryObservation {
                releases: ComponentOutcome::Fresh(vec![release(
                    "v1",
                    vec![dependency("foo-bar", "2.0"), dependency("foo__bar", "1.0")],
                )]),
                upcoming: ComponentOutcome::Fresh(Some(release(
                    "main",
                    vec![
                        dependency("FOO..BAR", "2.0"),
                        dependency("Foo-_.Bar", "1.0"),
                    ],
                ))),
                advisories: ComponentOutcome::Fresh(vec![Advisory {
                    id: "GHSA-test".into(),
                    package: "foo-bar".into(),
                    ecosystem: "pip".into(),
                    vulnerable_range: "<2.0".into(),
                    patched_version: None,
                    severity: "high".into(),
                    state: "open".into(),
                    url: String::new(),
                }]),
                ..Default::default()
            },
            "observed",
        );
        let mut owner = Repository {
            name: "org/owner".into(),
            ..Default::default()
        };
        let mut owned_release = release("v1", vec![]);
        if let ComponentOutcome::Fresh(inventory) = &mut owned_release.inventory {
            inventory.packages.push(Package {
                ecosystem: "pip".into(),
                name: "Foo__..-Bar".into(),
                version: None,
                evidence: "pyproject.toml".into(),
            });
        }
        owner.observe(
            RepositoryObservation {
                releases: ComponentOutcome::Fresh(vec![owned_release]),
                ..Default::default()
            },
            "observed",
        );
        runtime.snapshot.repositories = vec![consumer, owner].into();
        let snapshot = runtime.snapshot.clone();
        runtime
            .store
            .checkpoint(&snapshot, &Vec::<crate::sync::SyncJob>::new())
            .unwrap();
        runtime.snapshot = runtime.store.load_snapshot().unwrap();
    }
    let (status, result) = call(
        &state,
        "GET",
        "/api/delivery/repositories?repo=org/consumer",
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let report = &result["repositories"][0];
    for release in [&report["releases"][0], &report["upcoming"]] {
        assert_eq!(release["exposure"], json!(["Affected"]));
        assert_eq!(release["internal"].as_array().unwrap().len(), 2);
        for link in release["internal"].as_array().unwrap() {
            assert_eq!(link["repositories"], json!(["org/owner"]));
        }
    }
    assert_eq!(report["upcoming"]["investigation"]["changes"], json!([]));
    assert_eq!(
        report["releases"][0]["release"]["inventory"]["value"]["dependencies"][1]["name"],
        "foo__bar"
    );
}

#[tokio::test]
async fn scoped_investigation_uses_matrix_history_and_only_matches_resolved_commits() {
    let state = state();
    let release = |tag: &str, sha: &str| ReleaseObservation {
        tag: tag.into(),
        published_at: tag.into(),
        resolved_commit: ComponentOutcome::Fresh(ResolvedCommit {
            sha: sha.into(),
            tree_sha: None,
        }),
        inventory: ComponentOutcome::Fresh(Inventory {
            commit: "inventory".into(),
            ..Default::default()
        }),
        ..Default::default()
    };
    let attempt = |id, sha: &str| Deployment {
        id: Some(id),
        sha: sha.into(),
        reference: "v2".into(),
        environment: "prod".into(),
        created_at: format!("2026-11-0{id}"),
        state: "success".into(),
        observed_success: true,
        ancestors: vec![],
        url: String::new(),
    };
    {
        let mut runtime = state.runtime.write();
        runtime.config.repositories = vec!["org/first".into(), "org/app".into()];
        let mut first = Repository {
            name: "org/first".into(),
            ..Default::default()
        };
        first.observe(
            RepositoryObservation {
                releases: ComponentOutcome::Fresh(vec![release("other", "other")]),
                ..Default::default()
            },
            "now",
        );
        let mut app = Repository {
            name: "org/app".into(),
            ..Default::default()
        };
        app.observe(
            RepositoryObservation {
                releases: ComponentOutcome::Fresh(vec![
                    release("v1", "old"),
                    release("v2", "resolved"),
                ]),
                deployments: ComponentOutcome::Fresh(vec![
                    attempt(1, "resolved"),
                    attempt(3, "inventory"),
                    attempt(2, "resolved"),
                ]),
                ..Default::default()
            },
            "now",
        );
        runtime.snapshot.repositories = vec![first, app].into();
    }
    let (_, matrix) = call(
        &state,
        "GET",
        "/api/delivery/matrix?kind=published&repo=org%2Fapp",
        Value::Null,
    )
    .await;
    let path = "/api/delivery/repositories?repo=org%2Fapp&kind=release&tag=v2";
    let (_, details) = call(&state, "GET", path, Value::Null).await;
    let repo = &details["repositories"][0];
    let investigation = &repo["releases"][0]["investigation"];
    assert_eq!(investigation["previous"], "v1");
    let row = &matrix["rows"][0];
    assert_eq!(row["tag"], "v2");
    for field in ["previous", "changes", "gaps", "status"] {
        assert_eq!(investigation[field], row[field]);
    }
    let (_, overview) = call(
        &state,
        "GET",
        "/api/delivery/repositories?repo=org%2Fapp",
        Value::Null,
    )
    .await;
    assert_eq!(
        overview["repositories"][0]["deployments"][0]["release_tag"],
        Value::Null
    );
    assert_eq!(repo["deployments"][1]["release_tag"], "v2");
    assert_eq!(investigation["attempts"].as_array().unwrap().len(), 2);
    assert_eq!(investigation["attempts"][0], row["attempts"][0]["id"]);
    assert_ne!(investigation["attempts"][0], repo["latest_attempts"][0]);
    {
        let mut runtime = state.runtime.write();
        runtime.snapshot.repositories[1]
            .releases
            .value
            .find_mut(|r| r.tag == "v2")
            .unwrap()
            .resolved_commit
            .apply(ComponentOutcome::Failed("timeout".into()), "later");
        runtime.delivery_revision += 1;
    }
    let (_, details) = call(&state, "GET", path, Value::Null).await;
    let repo = &details["repositories"][0];
    assert_eq!(repo["deployments"], json!([]));
    assert!(repo["releases"][0]["investigation"]["attempts"].is_null());
}

#[tokio::test]
async fn delivery_before_first_fetch_reports_not_fetched_instead_of_fresh_empty() {
    let state = state();
    state.runtime.write().config.repositories = vec!["org/repo".into()];
    let (_, response) = call(
        &state,
        "GET",
        "/api/delivery/repositories?repo=org/repo",
        Value::Null,
    )
    .await;
    for component in ["releases", "upcoming", "advisories", "deployments"] {
        assert_eq!(
            response["repositories"][0]["components"][component]["state"],
            "NotFetched"
        );
    }
    assert_eq!(response["repositories"][0]["upcoming"], Value::Null);
}

#[tokio::test]
async fn restart_advances_domain_epoch_and_rejects_pre_restart_settings_draft() {
    let state = state();
    {
        let mut runtime = state.runtime.write();
        runtime.settings_revision = 40;
        let replacement = Runtime::new(Store::open(Path::new(":memory:")).unwrap()).unwrap();
        let old = std::mem::replace(&mut *runtime, replacement);
        *runtime = Runtime::new(old.store).unwrap();
    }
    let (_, current) = call(&state, "GET", "/api/state", Value::Null).await;
    for domain in ["settings", "data", "delivery", "refresh"] {
        assert_eq!(current[domain]["epoch"], 2);
        assert_eq!(current[domain]["revision"], 0);
    }
    let (status, _) = call(
        &state,
        "PUT",
        "/api/settings",
        json!({
            "epoch":1,"revision":0,"draft":{"config":{},"preferences":{}}
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn waiting_preference_write_does_not_block_published_reads_or_sse() {
    use std::time::Duration;
    let state = state();
    let response = api::router(state.clone(), PathBuf::new())
        .oneshot(
            Request::builder()
                .uri("/api/events")
                .header("host", "localhost")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let mut stream = response.into_body();
    let shared = state.runtime.clone();
    let (ready, held) = tokio::sync::oneshot::channel();
    let (release, wait) = std::sync::mpsc::channel();
    let writer = tokio::task::spawn_blocking(move || {
        let mut runtime = shared.write();
        runtime.status = "not yet published".into();
        ready.send(()).unwrap();
        wait.recv_timeout(Duration::from_secs(5))
    });
    held.await.unwrap();
    // Poll the PUT on the only async worker while a slow transaction holds the writer.
    let put = call(
        &state,
        "PUT",
        "/api/preferences",
        json!({"favorite":"keep"}),
    );
    tokio::pin!(put);
    tokio::select! {
        biased;
        _ = &mut put => panic!("write completed before release"),
        _ = std::future::ready(()) => {}
    }
    tokio::time::timeout(Duration::from_secs(2), async {
        let (_, initial) = call(&state, "GET", "/api/state", Value::Null).await;
        assert_eq!(initial["settings"]["revision"], 0);
        assert_eq!(initial["refresh"]["status"], "Ready");
        assert_eq!(
            call(&state, "GET", "/api/scopes", Value::Null).await.0,
            StatusCode::OK
        );
        assert_eq!(
            call(
                &state,
                "POST",
                "/api/settings/credential",
                json!({"provider":"Linear"})
            )
            .await
            .0,
            StatusCode::OK
        );
        assert!(state.events.send(api::Notification::Change).is_ok());
        let frame = stream.frame().await.unwrap().unwrap().into_data().unwrap();
        assert!(std::str::from_utf8(&frame).unwrap().contains("refresh"));
    })
    .await
    .expect("reads and SSE must progress before release");
    release.send(()).unwrap();
    writer.await.unwrap().unwrap();
    let (status, result) = put.await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(result["settings"]["revision"], 1);
}

#[tokio::test]
async fn shutdown_closes_live_event_streams() {
    let state = state();
    let response = api::router(state.clone(), PathBuf::from("/nonexistent"))
        .oneshot(
            Request::builder()
                .uri("/api/events")
                .header("host", "127.0.0.1:4317")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    state.shutdown.cancel();
    tokio::time::timeout(
        std::time::Duration::from_secs(1),
        response.into_body().collect(),
    )
    .await
    .expect("SSE must terminate on shutdown")
    .unwrap();
    let (status, _) = call(&state, "POST", "/api/sync", json!({})).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn metrics_pages_sort_all_matching_rows_with_stable_ties_and_missing_values_last() {
    let state = state();
    let at = "2026-11-01T04:00:00Z";
    {
        let mut runtime = state.runtime.write();
        runtime.config.repositories = vec!["org/repo".into()];
        for n in (0..121).rev() {
            let id = format!("p{n:03}");
            let added = (n % 7 != 0).then_some(n % 2);
            runtime.snapshot.items.push(serde_json::from_value(json!({
                "id":id,"key":id,"title":id,"url":"https://example.com","source":"GitHub",
                "kind":"PullRequest","scope":"org/repo","stage":"Review","source_status":"OPEN",
                "people":[],"description":"","updated_at":at,"raw":{"createdAt":at,"additions":added,"deletions":1}
            })).unwrap());
        }
        runtime.persist(Some(at.parse().unwrap())).unwrap();
    }
    let mut totals = None;
    for (options, desc, filtered) in [
        ("", false, false),
        ("&pulls.desc=1", true, false),
        ("&prMeasure=Lines+added", false, true),
    ] {
        let mut expected: Vec<_> = (0..121).filter(|n| !filtered || n % 7 != 0).collect();
        expected.sort_by_key(|n| {
            if n % 7 == 0 {
                2
            } else if desc {
                1 - n % 2
            } else {
                n % 2
            }
        });
        for page in [0, 1, 2, 999] {
            let path = format!(
                "/api/metrics?start=2026-11-01&end=2026-11-01&dimension=Pull+requests&pulls.sort=added&pulls.page={page}{options}"
            );
            let (status, result) = call(&state, "GET", &path, Value::Null).await;
            assert_eq!(status, StatusCode::OK);
            let pr = &result["pull_requests"];
            assert_eq!(pr["total"]["prs"], 121);
            assert_eq!(pr["total"]["lines_coverage"], 103);
            assert_eq!(
                &pr["total"],
                totals.get_or_insert_with(|| pr["total"].clone())
            );
            assert_eq!(pr["matching"], expected.len());
            let ids: Vec<_> = pr["rows"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r["item"]["id"].as_str().unwrap())
                .collect();
            assert_eq!(
                ids,
                expected
                    .iter()
                    .skip(page.min(2) * 50)
                    .take(50)
                    .map(|n| format!("p{n:03}"))
                    .collect::<Vec<_>>()
            );
        }
    }
}

#[tokio::test]
async fn shared_identities_agree_across_views_without_multiplying_work_or_review_rounds() {
    for reversed in [false, true] {
        let state = state();
        let mut users: Vec<Developer> = serde_json::from_value(json!([
            {"name":"Alex","github":["Alice","ALICE","other","reviewer"],"jira":["Exact"],"linear":["UUID"]},
            {"name":"Team","github":["ALICE","Reviewer"],"jira":["exact"],"linear":["uuid"]},
            {"name":"Ticket","github":[],"jira":[],"linear":["J-1"]}
        ])).unwrap();
        if reversed {
            users.reverse();
        }
        let config = Config {
            repositories: vec!["org/repo".into()],
            linear: Some(LinearConfig {
                teams: vec!["ENG".into()],
                token_env: "LINEAR_TOKEN".into(),
            }),
            users,
            ..Default::default()
        };
        let (_, validation) = call(
            &state,
            "POST",
            "/api/settings/validate",
            json!({"config":config,"preferences":Preferences::default()}),
        )
        .await;
        let alex = if reversed { 2 } else { 0 };
        assert_eq!(
            validation["overlaps"][alex],
            json!({"GitHub":["Team"],"Linear":[],"Jira":[]})
        );
        {
            let mut r = state.runtime.write();
            r.config = config;
            let pr:Item=serde_json::from_value(json!({
                "id":"p","key":"PR1","title":"Change","url":"","source":"GitHub","kind":"PullRequest","scope":"org/repo","stage":"Review","source_status":"OPEN",
                "people":["aLiCe","OTHER","ReViewer"],"description":"","updated_at":"2026-11-04T10:00:00Z",
                "raw":{"author":{"login":"aLiCe"},"reviewRequests":[{"login":"ReViewer"}],"reviews":[{"author":{"login":"REVIEWER"},"submittedAt":"2026-11-04T09:00:00Z","state":"APPROVED"}]}
            })).unwrap();
            let mut ticket = pr.clone();
            ticket.id = "t".into();
            ticket.kind = Kind::Ticket;
            ticket.source = Source::Linear;
            ticket.scope = "ENG".into();
            ticket.people = vec!["J-1".into()];
            ticket.raw = json!({});
            let mut other = pr.clone();
            other.id = "unmapped".into();
            other.people = vec!["Guest".into()];
            other.raw = json!({"author":{"login":"Guest"}});
            r.snapshot.items = vec![pr, ticket, other].into();
            let mut repo = Repository {
                name: "org/repo".into(),
                ..Default::default()
            };
            let mut release = Release {
                tag: "v1".into(),
                ..Default::default()
            };
            release.pull_requests.apply(
                ComponentOutcome::Fresh(vec!["p".into(), "unmapped".into()]),
                "then",
            );
            repo.releases
                .apply(ComponentOutcome::Fresh([release.clone()].into()), "then");
            release.tag = "main".into();
            repo.upcoming
                .apply(ComponentOutcome::Fresh(Some(release)), "then");
            r.snapshot.repositories = [repo].into();
            r.snapshot.edges = serde_json::from_value(
                json!([{"from":"p","to":"t","relation":"Implements","evidence":"J-1"}]),
            )
            .unwrap();
            let obs = Observation {
                observed_at: "2026-11-04T12:00:00Z".parse().unwrap(),
                snapshot: r.snapshot.clone(),
            };
            r.store
                .commit_observation(&obs, &Vec::<crate::sync::SyncJob>::new())
                .unwrap();
        }
        for name in ["Team", "Alex"] {
            let (_, work) = call(
                &state,
                "POST",
                "/api/query",
                json!({"developer":name,"text":format!("dev:{name}"),"group":"Developer"}),
            )
            .await;
            assert_eq!(work["total"], 1);
            let row = &work["rows"][0];
            assert_eq!(row["groups"].as_array().unwrap().len(), 3);
            assert_eq!(
                row["roles"],
                json!(["Author", "Review requested", "Reviewer"])
            );
            assert_eq!(row["children"][0]["id"], "t");
            let (_, inbox) = call(
                &state,
                "GET",
                &format!("/api/inbox?developer={name}"),
                Value::Null,
            )
            .await;
            assert_eq!(inbox["total"], 1);
            assert_eq!(inbox["rows"][0]["requested"], true);
            let (_, palette) = call(&state, "POST", "/api/palette", json!({"text":name})).await;
            let (_, detail) = call(&state, "GET", "/api/item?id=p", Value::Null).await;
            assert_eq!(palette[0]["profiles"], detail["author_profiles"]);
            assert_eq!(detail["author_profiles"].as_array().unwrap().len(), 2);
            let (_,filtered)=call(&state,"GET",&format!("/api/metrics?start=2026-11-04&end=2026-11-04&dimension=Reviews&developer={name}&item=p"),Value::Null).await;
            assert_eq!(filtered["pull_requests"]["reviews"]["rounds"], 1);
            assert_eq!(filtered["pull_requests"]["total"]["prs"], 1);
            assert_eq!(filtered["detail"]["items"][0]["id"], "p");
            let evidence = &filtered["detail"]["items"][0]["work_evidence"];
            assert_eq!(evidence["show_delivery"], false);
            assert_eq!(
                filtered["detail"]["items"][0]["author_profiles"],
                detail["author_profiles"]
            );
        }
        let (_, ticket) = call(&state, "GET", "/api/item?id=t", Value::Null).await;
        assert_eq!(ticket["account_profiles"]["J-1"], json!(["Ticket"]));
        let (_,guest)=call(&state,"GET","/api/metrics?start=2026-11-04&end=2026-11-04&dimension=Pull+requests&contributor=guest&item=unmapped",Value::Null).await;
        assert_eq!(guest["pull_requests"]["matching"], 1);
        assert_eq!(
            guest["pull_requests"]["activity"]["guest"]["unmapped"],
            true
        );
        assert_eq!(guest["detail"]["items"][0]["id"], "unmapped");
        for name in ["Alex", "Team", "Ticket"] {
            let (_,work)=call(&state,"POST","/api/query",json!({"developer":name,"collection":{"source":"GitHub","scope":"org/repo"},"group":"Developer"})).await;
            assert_eq!(work["total"], 1);
            assert_eq!(work["rows"][0]["children"][0]["id"], "t");
            assert!(
                work["rows"][0]["groups"]
                    .as_array()
                    .unwrap()
                    .contains(&json!(name))
            );
            let (_, repo) = call(
                &state,
                "GET",
                &format!("/api/delivery/repositories?repo=org/repo&developer={name}"),
                Value::Null,
            )
            .await;
            let (_, matrix) = call(
                &state,
                "GET",
                &format!("/api/delivery/matrix?kind=all&developer={name}"),
                Value::Null,
            )
            .await;
            let repo = &repo["repositories"][0];
            for (i, entry) in [&repo["upcoming"], &repo["releases"][0]].iter().enumerate() {
                let detail = &entry["investigation"];
                assert_eq!(detail["prs"], json!(["p"]));
                assert_eq!(detail["tickets"], json!(["t"]));
                for key in [
                    "prs",
                    "tickets",
                    "status",
                    "checks",
                    "requirements",
                    "gaps",
                    "coverage",
                    "sha",
                ] {
                    assert_eq!(detail[key], matrix["rows"][i][key], "{name}: {key}");
                }
            }
        }
        let (_, all) = call(
            &state,
            "GET",
            "/api/metrics?start=2026-11-04&end=2026-11-04&dimension=Reviews",
            Value::Null,
        )
        .await;
        let pr = &all["pull_requests"];
        assert_eq!(pr["total"]["prs"], 2);
        assert_eq!(pr["developers"]["guest"]["prs"], 1);
        assert_eq!(pr["reviews"]["rounds"], 1);
        for name in ["Alex", "Team"] {
            assert_eq!(pr["developers"][name]["prs"], 1);
            assert_eq!(pr["activity"][name]["reviewed"], 1);
            assert_eq!(pr["activity"][name]["rounds"], 1);
        }
        assert_eq!(all["dimensions"]["Developer"]["total"], 3);
        let groups = all["dimensions"]["Developer"]["groups"].as_array().unwrap();
        assert_eq!(groups.len(), 4);
        assert!(groups.iter().all(|g| g["current"] == 1));
    }
}

#[tokio::test]
async fn pr_metrics_preserve_intraday_states_source_events_and_missing_data() {
    let state = state();
    {
        let mut runtime = state.runtime.write();
        runtime.config.repositories = vec!["org/repo".into()];
        runtime.config.users = serde_json::from_value(
            json!([{"name":"Alex","github":["alex"],"jira":[],"linear":[]}]),
        )
        .unwrap();
        for (at, draft, merge, stage) in [
            ("2026-10-31T22:00:00Z", true, "UNKNOWN", "InProgress"),
            ("2026-11-01T02:00:00Z", false, "BLOCKED", "Review"),
            ("2026-11-01T05:00:00Z", false, "CLEAN", "Review"),
            ("2026-11-01T06:00:00Z", false, "CLEAN", "Done"),
        ] {
            let mut item: Item = serde_json::from_value(json!({
                "id":"pr1","key":"PR1","title":"Fix login failure","url":"https://example.com","source":"GitHub","kind":"PullRequest","scope":"org/repo","stage":stage,
                "source_status":if stage == "Done" { "MERGED" } else { "OPEN" },"people":["alex"],"description":"","updated_at":at,
                "checks":{"sha":"head","merge_status":merge,"complete":true,"rows":[{"source":"CheckRun","status":"SUCCESS","name":"unit"}]},
                "raw":{"headRefOid":"head","author":{"login":"alex"},"createdAt":"2026-10-31T21:00:00Z","closedAt":null,"mergedAt":null,"additions":25,"deletions":7,"isDraft":draft,"reviewRequests":[{"login":"alex"}]}
            })).unwrap();
            if stage == "Done" {
                item.raw["closedAt"] = json!(at);
                item.raw["mergedAt"] = json!(at);
            }
            let mut unknown = item.clone();
            unknown.id = "unknown".into();
            unknown.raw = json!({});
            unknown.people = vec![];
            let snapshot = Snapshot {
                synced_at: at.into(),
                items: vec![item, unknown].into(),
                ..Default::default()
            };
            runtime
                .store
                .commit_observation(
                    &Observation {
                        observed_at: at.parse().unwrap(),
                        snapshot: snapshot.clone(),
                    },
                    &Vec::<crate::sync::SyncJob>::new(),
                )
                .unwrap();
            runtime.snapshot = snapshot;
        }
    }
    let (status, result) = call(
        &state,
        "GET",
        "/api/metrics?start=2026-11-01&end=2026-11-01&dimension=Pull+requests",
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let report = &result["pull_requests"];
    assert_eq!(report["total"]["opened"], 0);
    assert_eq!(report["total"]["closed"], 1);
    assert_eq!(report["total"]["merged"], 1);
    assert_eq!(report["total"]["lines_coverage"], 1);
    assert_eq!(report["developers"]["Alex"]["additions"], 25);
    let row = report["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["item"]["id"] == "pr1")
        .unwrap();
    assert_eq!(
        row["observed_hours"],
        json!({"Draft":2.0,"In review":3.0,"Ready to merge":1.0})
    );
    assert_eq!(result["points"].as_array().unwrap().len(), 1);
    let filter = Filter {
        text: "source:github \"login failure\" -author:sam".into(),
        developer: Some("Alex".into()),
        include_done: true,
        ..Default::default()
    };
    let (status, result) = call(
        &state,
        "POST",
        "/api/query",
        serde_json::to_value(filter).unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(result["rows"].as_array().unwrap().len(), 1);
    assert_eq!(
        result["rows"][0]["roles"],
        json!(["Author", "Review requested"])
    );
}

#[tokio::test]
async fn metrics_range_uses_both_committed_brackets_only_for_durations() {
    for (first_at, successor_at, failed, expected_hours) in [
        (
            "2026-11-01T00:00:00Z",
            Some("2026-11-02T00:00:00Z"),
            false,
            Some(24.0),
        ),
        (
            "2026-11-01T00:00:00Z",
            Some("2026-11-04T12:00:00Z"),
            false,
            Some(24.0),
        ),
        (
            "2026-10-31T12:00:00Z",
            Some("2026-11-03T12:00:00Z"),
            false,
            Some(24.0),
        ),
        (
            "2026-11-01T12:00:00Z",
            Some("2026-11-02T00:00:00Z"),
            false,
            Some(12.0),
        ),
        ("2026-11-01T00:00:00Z", None, false, None),
        (
            "2026-11-01T00:00:00Z",
            Some("2026-11-02T00:00:00Z"),
            true,
            None,
        ),
    ] {
        let state = state();
        {
            let mut runtime = state.runtime.write();
            runtime.config.repositories = vec!["org/repo".into()];
            let original: Item = serde_json::from_value(json!({
                "id":"pr", "key":"PR1", "title":"Historical draft", "url":"https://example.com",
                "source":"GitHub", "kind":"PullRequest", "scope":"org/repo", "stage":"InProgress",
                "source_status":"OPEN", "people":["alex"], "description":"Historical description", "updated_at":first_at,
                "raw":{"isDraft":true, "author":{"login":"alex"},
                    "createdAt":"2026-10-30T00:00:00Z", "closedAt":null, "mergedAt":null, "additions":2,"deletions":1}
            })).unwrap();
            let snapshot = Snapshot {
                items: vec![original.clone()].into(),
                errors: if failed {
                    vec![ScopeFailure {
                        source: Source::GitHub,
                        scope: "org/repo".into(),
                        message: "unavailable".into(),
                    }]
                } else {
                    vec![]
                },
                ..Default::default()
            };
            runtime
                .store
                .commit_observation(
                    &Observation {
                        observed_at: first_at.parse().unwrap(),
                        snapshot,
                    },
                    &Vec::<String>::new(),
                )
                .unwrap();
            let mut future = original;
            future.title = "Future merged PR".into();
            future.stage = Stage::Done;
            future.source_status = "MERGED".into();
            future.raw = json!({"isDraft":false,"author":{"login":"future"},"createdAt":"2026-11-01T10:00:00Z",
                "closedAt":"2026-11-01T18:00:00Z", "mergedAt":"2026-11-01T18:00:00Z","additions":999,"deletions":999});
            let mut future_only = future.clone();
            future_only.id = "future-only".into();
            let snapshot = Snapshot {
                items: vec![future, future_only].into(),
                edges: vec![Edge {
                    condition: Some("@merged".into()),
                    from: "pr".into(),
                    to: "future-only".into(),
                    relation: Relation::DependsOn,
                    evidence: "post-range".into(),
                }]
                .into(),
                ..Default::default()
            };
            if let Some(at) = successor_at {
                runtime
                    .store
                    .commit_observation(
                        &Observation {
                            observed_at: at.parse().unwrap(),
                            snapshot: snapshot.clone(),
                        },
                        &Vec::<String>::new(),
                    )
                    .unwrap();
            }
            // A newer cache is never substituted for committed history, even
            // when the range has no committed successor.
            runtime.snapshot = snapshot;
        }
        let (status, result) = call(
            &state,
            "GET",
            "/api/metrics?start=2026-11-01&end=2026-11-01&dimension=Pull%20requests&item=pr",
            Value::Null,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let report = &result["pull_requests"];
        assert_eq!(report["total"]["prs"], 1);
        assert_eq!(report["total"]["opened"], 0);
        assert_eq!(report["total"]["closed"], 0);
        assert_eq!(report["total"]["merged"], 0);
        assert_eq!(report["total"]["additions"], 2);
        assert_eq!(report["rows"][0]["item"]["title"], "Historical draft");
        assert_eq!(report["rows"][0]["author"], "alex");
        assert_eq!(
            report["rows"][0]["observed_hours"],
            expected_hours.map_or_else(|| json!({}), |hours| json!({"Draft":hours}))
        );
        assert_eq!(result["detail"]["edges"], json!([]));
        assert_eq!(
            result["detail"]["items"][0]["description"],
            "Historical description"
        );
        assert!(report["rows"][0]["item"].get("raw").is_none());
        if first_at.starts_with("2026-10-31") {
            assert_eq!(result["baseline"]["at"], first_at);
            assert_eq!(result["points"], json!([]));
            assert_eq!(result["items"], json!([]));
            assert_eq!(result["matching"], 0);
            assert_eq!(result["observed_at"], Value::Null);
        } else {
            assert_eq!(result["points"].as_array().unwrap().len(), 1);
            assert_eq!(result["observed_at"], first_at);
            assert_eq!(result["items"].as_array().unwrap().len(), 1);
            assert_eq!(result["items"][0]["title"], "Historical draft");
            assert!(!result.to_string().contains("future-only"));
        }
        let (_, filtered) = call(
            &state,
            "GET",
            "/api/metrics?start=2026-11-01&end=2026-11-01&status=Done&dimension=Pull+requests",
            Value::Null,
        )
        .await;
        assert_eq!(filtered["pull_requests"]["rows"], json!([]));
        assert_eq!(filtered["items"], json!([]));
    }
}

#[tokio::test]
async fn metrics_drilldowns_count_each_item_and_resolve_constraints() {
    let state = state();
    {
        let mut runtime = state.runtime.write();
        runtime.config.repositories = vec!["org/repo".into()];
        runtime.snapshot.synced_at = "2026-11-04T12:00:00Z".into();
        runtime.config.users = serde_json::from_value(
            json!([{"name":"Alex", "github":["alex", "alias"], "jira":[], "linear":[]}]),
        )
        .unwrap();
        for (id, stage, ci) in [
            ("a", "Review", "FAILURE"),
            ("b", "Done", "SUCCESS"),
            ("c", "InProgress", "PENDING"),
        ] {
            runtime.snapshot.items.push(serde_json::from_value(json!({"id":id,"key":id,"title":id,"url":"https://example.com","source":"GitHub","kind":"PullRequest","scope":"org/repo","stage":stage,"source_status":if stage == "Done" { "MERGED" } else { "OPEN" },"people":["alex","alias"],"description":"","updated_at":"2026-11-04T00:00:00Z","checks":{"sha":id,"complete":true,"rows":[{"source":"CommitStatus","name":"tests","status":ci}]},"raw":{"headRefOid":id}})).unwrap());
        }
        runtime.snapshot.edges = serde_json::from_value(json!([
            {"from":"a","to":"b","relation":"DependsOn","condition":"@merged","evidence":""},
            {"from":"c","to":"external","relation":"DependsOn","evidence":""}
        ]))
        .unwrap();
        let observation = Observation {
            observed_at: "2026-11-04T12:00:00Z".parse().unwrap(),
            snapshot: runtime.snapshot.clone(),
        };
        runtime
            .store
            .commit_observation(&observation, &Vec::<crate::sync::SyncJob>::new())
            .unwrap();
    }
    let (status, result) = call(
        &state,
        "GET",
        "/api/metrics?start=2026-11-01&end=2026-11-06",
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(result["matching"], 3);
    for (dimension, label, expected) in [
        ("Summary", "All+work", vec!["a", "b", "c"]),
        ("Developer", "Alex", vec!["a", "b", "c"]),
        ("Summary", "Blocked+work", vec!["c"]),
        ("Summary", "Review+backlog", vec!["a"]),
        ("CI", "Passing", vec!["b"]),
    ] {
        let (_, page) = call(
            &state,
            "GET",
            &format!(
                "/api/metrics?start=2026-11-01&end=2026-11-06&dimension={dimension}&label={label}"
            ),
            Value::Null,
        )
        .await;
        assert_eq!(page["matching"], expected.len());
        assert_eq!(
            page["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| i["id"].as_str().unwrap())
                .collect::<Vec<_>>(),
            expected
        );
    }
}

#[tokio::test]
async fn metric_history_uses_daily_observations_and_applies_filters_to_every_point() {
    let state = state();
    let item = |id: &str, stage: &str, scope: &str| -> Item {
        serde_json::from_value(json!({"id":id,"key":id,"title":id,"url":"https://example.com","source":"GitHub","kind":"PullRequest","scope":scope,"stage":stage,"source_status":stage,"people":["alex"],"description":"","updated_at":"2026-11-04T00:00:00Z","raw":{}})).unwrap()
    };
    {
        let mut runtime = state.runtime.write();
        runtime.config.repositories = vec!["org/repo".into()];
        runtime.config.users = serde_json::from_value(
            json!([{"name":"Alex","github":["alex"],"jira":[],"linear":[]}]),
        )
        .unwrap();
        for (at, items) in [
            (
                "2026-10-31T10:00:00Z",
                vec![
                    item("a", "Review", "org/repo"),
                    item("excluded", "Review", "org/removed"),
                ],
            ),
            (
                "2026-11-02T08:00:00Z",
                vec![item("a", "Review", "org/repo")],
            ),
            (
                "2026-11-02T12:00:00Z",
                vec![
                    item("a", "Done", "org/repo"),
                    item("c", "Review", "org/repo"),
                ],
            ),
            ("2026-11-04T12:00:00Z", vec![item("c", "Done", "org/repo")]),
        ] {
            runtime
                .store
                .commit_observation(
                    &Observation {
                        observed_at: at.parse().unwrap(),
                        snapshot: Snapshot {
                            synced_at: at.into(),
                            items: items.into(),
                            ..Default::default()
                        },
                    },
                    &Vec::<crate::sync::SyncJob>::new(),
                )
                .unwrap();
        }
        runtime.snapshot = Snapshot {
            synced_at: "2026-11-06T12:00:00Z".into(),
            items: vec![item("c", "Review", "org/repo")].into(),
            ..Default::default()
        };
    }
    let (status,result) = call(&state,"GET","/api/metrics?start=2026-11-01&end=2026-11-04&developer=Alex&status=Review&source=GitHub&scope=org%2Frepo",Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(result["points"].as_array().unwrap().len(), 2);
    assert_eq!(result["points"][0]["at"], "2026-11-02T12:00:00Z");
    assert_eq!(result["observed_at"], "2026-11-04T12:00:00Z");
    assert_eq!(result["items"], json!([]));
    let count = |point: &Value| {
        point["counts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["dimension"] == "Summary" && m["label"] == "All work")
            .unwrap()["count"]
            .as_u64()
            .unwrap()
    };
    assert_eq!(count(&result["baseline"]), 1);
    assert_eq!(count(&result["points"][0]), 1);
    assert_eq!(count(&result["points"][1]), 0);
    let (_, result) = call(
        &state,
        "GET",
        "/api/metrics?start=2026-11-01&end=2026-11-02",
        Value::Null,
    )
    .await;
    assert_eq!(result["items"].as_array().unwrap().len(), 2);
    assert!(
        result["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["scope"] == "org/repo")
    );
    let (_, result) = call(
        &state,
        "GET",
        "/api/metrics?start=2025-11-01&end=2025-11-02",
        Value::Null,
    )
    .await;
    assert_eq!(result["points"], json!([]));
    assert_eq!(result["baseline"], Value::Null);
    assert_eq!(result["observed_at"], Value::Null);
    let (status, _) = call(
        &state,
        "GET",
        "/api/metrics?start=2026-11-05&end=2026-11-01",
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn metrics_ignore_partial_checkpoints_after_reopen_and_cache_only_refreshes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("observations.sqlite");
    let state = state();
    let uri = "/api/metrics?start=2026-11-04&end=2026-11-04&dimension=Pull+requests&item=pr1";
    {
        let mut runtime = state.runtime.write();
        *runtime = Runtime::new(Store::open(&path).unwrap()).unwrap();
        runtime
            .apply_settings(SettingsDraft {
                config: Config {
                    repositories: vec!["org/repo".into()],
                    ..Default::default()
                },
                preferences: Default::default(),
            })
            .unwrap();
        for at in ["2026-11-04T08:00:00Z", "2026-11-04T09:00:00Z"] {
            let item = serde_json::from_value(json!({"id":"pr1","key":"PR1","title":"Original draft","url":"https://example.com","source":"GitHub","kind":"PullRequest","scope":"org/repo","stage":"InProgress","source_status":"OPEN","people":[],"description":"Original description","updated_at":at,"checks":{"sha":"A","complete":true,"rows":[{"source":"CommitStatus","name":"external","status":"ERROR","url":"https://ci/A"}]},"raw":{"isDraft":true,"headRefOid":"A"}})).unwrap();
            let snapshot = Snapshot {
                synced_at: at.into(),
                items: vec![item].into(),
                ..Default::default()
            };
            runtime
                .store
                .commit_observation(
                    &Observation {
                        observed_at: at.parse().unwrap(),
                        snapshot: snapshot.clone(),
                    },
                    &Vec::<crate::sync::SyncJob>::new(),
                )
                .unwrap();
            runtime.snapshot = snapshot;
        }
    }
    let (status, committed) = call(&state, "GET", uri, Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(committed["observed_at"], "2026-11-04T09:00:00Z");
    assert_eq!(committed["items"][0]["stage"], "InProgress");
    assert_eq!(
        committed["pull_requests"]["rows"][0]["observed_hours"],
        json!({"Draft":1.0})
    );
    {
        let mut runtime = state.runtime.write();
        // A scope job publishes new work before the run updates synced_at.
        let item = &mut runtime.snapshot.items[0];
        item.stage = Stage::Review;
        item.title = "Now in review".into();
        item.description = "New cache-only description".into();
        item.raw["isDraft"] = json!(false);
        item.raw["headRefOid"] = json!("B");
        item.checks = None;
        let snapshot = runtime.snapshot.clone();
        runtime.jobs = vec![crate::sync::SyncJob {
            github: None,
            item_id: None,
            delivery_revoked: false,
            identity: falcon_sources::Connections::new(&runtime.config)
                .get(&falcon_sources::Scope {
                    source: Source::GitHub,
                    scope: "org/repo".into(),
                })
                .unwrap()
                .clone(),
            source: Source::GitHub,
            scope: "org/repo".into(),
            state: "Running".into(),
            last_success: None,
            error: None,
        }];
        let jobs = runtime.jobs.clone();
        runtime.store.checkpoint(&snapshot, &jobs).unwrap();
    }
    let (_, during_run) = call(&state, "GET", uri, Value::Null).await;
    assert_eq!(during_run, committed);
    {
        let mut runtime = state.runtime.write();
        // Close the SQLite connection, then reopen exactly the checkpointed state.
        *runtime = Runtime::new(Store::open(Path::new(":memory:")).unwrap()).unwrap();
        *runtime = Runtime::new(Store::open(&path).unwrap()).unwrap();
        assert_eq!(runtime.snapshot.synced_at, "2026-11-04T09:00:00Z");
        assert_eq!(runtime.snapshot.items[0].stage, Stage::Review);
        assert_eq!(runtime.jobs[0].state, "Failed");
    }
    let (_, after_restart) = call(&state, "GET", uri, Value::Null).await;
    assert_eq!(after_restart, committed);
    let historical = &after_restart["detail"]["items"][0];
    assert_eq!(historical["head"], "A");
    assert_eq!(historical["ci"]["failures"], json!(["external"]));
    assert_eq!(historical["checks"][0]["outcome"], "Failed");
    assert_eq!(historical["checks"][0]["url"], "https://ci/A");
    let (_, current) = call(&state, "GET", "/api/item?id=pr1", Value::Null).await;
    assert_eq!(current["head"], "B");
    assert_eq!(current["checks"], json!([]));
    assert_eq!(current["ci"]["outcome"], "Incomplete");
    assert_eq!(current["stage"], "Review");
    assert_eq!(current["description"], "New cache-only description");
    {
        let mut runtime = state.runtime.write();
        // Item/background completion advances the cache clock, not history.
        runtime.snapshot.synced_at = "2026-11-04T10:00:00Z".into();
        runtime.snapshot.items[0].raw["headRefOid"] = json!("new-head");
        let snapshot = runtime.snapshot.clone();
        let jobs = runtime.jobs.clone();
        runtime.store.checkpoint(&snapshot, &jobs).unwrap();
    }
    let (_, cache_only) = call(&state, "GET", uri, Value::Null).await;
    assert_eq!(cache_only, committed);
    {
        let mut runtime = state.runtime.write();
        runtime.snapshot.synced_at = "2026-11-04T11:00:00Z".into();
        let observation = Observation {
            observed_at: "2026-11-04T11:00:00Z".parse().unwrap(),
            snapshot: runtime.snapshot.clone(),
        };
        let jobs = runtime.jobs.clone();
        runtime
            .store
            .commit_observation(&observation, &jobs)
            .unwrap();
        assert_eq!(
            runtime
                .store
                .observations(
                    &falcon_core::metrics::Filters {
                        start: "2026-11-04".into(),
                        end: "2026-11-04".into(),
                        ..Default::default()
                    }
                    .range()
                    .unwrap()
                )
                .unwrap()
                .len(),
            3
        );
    }
    let (_, completed) = call(&state, "GET", uri, Value::Null).await;
    assert_eq!(completed["observed_at"], "2026-11-04T11:00:00Z");
    assert_eq!(completed["items"][0]["stage"], "Review");
    assert_eq!(
        completed["pull_requests"]["rows"][0]["observed_hours"],
        json!({"Draft":3.0})
    );
}

#[tokio::test]
async fn metrics_without_committed_observations_do_not_use_the_cache() {
    let state = state();
    {
        let mut runtime = state.runtime.write();
        runtime.config.repositories = vec!["org/repo".into()];
        runtime.snapshot.synced_at = "2026-11-04T12:00:00Z".into();
        runtime.snapshot.items.push(serde_json::from_value(json!({"id":"pr1","key":"PR1","title":"Cached only","url":"https://example.com","source":"GitHub","kind":"PullRequest","scope":"org/repo","stage":"Review","source_status":"OPEN","people":[],"description":"","updated_at":"","raw":{}})).unwrap());
        let snapshot = runtime.snapshot.clone();
        let jobs = runtime.jobs.clone();
        runtime.store.checkpoint(&snapshot, &jobs).unwrap();
    }
    let (status, report) = call(
        &state,
        "GET",
        "/api/metrics?start=2026-11-04&end=2026-11-04",
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(report["observed_at"], Value::Null);
    assert_eq!(report["baseline"], Value::Null);
    assert_eq!(report["points"], json!([]));
    assert_eq!(report["matching"], 0);
    assert_eq!(report["items"], json!([]));
    assert!(report.get("pull_requests").is_none());
}

async fn call(state: &AppState, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
    let response = api::router(state.clone(), PathBuf::from("/nonexistent-web-root"))
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header("host", "127.0.0.1:4317")
                .header("content-type", "application/json")
                .header("x-falcon-request", "1")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn seeded_workspace_uses_real_apis_and_remains_offline_after_restart() {
    let scenario = falcon_demo::Scenario::load(None).unwrap();
    let options = falcon_demo::Options {
        at: "2026-11-17T12:00:00Z".parse().unwrap(),
        ..Default::default()
    };
    let expected_items = scenario.items.len() + scenario.generated_per_source * 3;
    let mut store = Store::open(Path::new(":memory:")).unwrap();
    store
        .initialize_demo(&scenario.config, &Preferences::default())
        .unwrap();
    // Even a persisted background setting cannot enable network activity.
    store.set_background_refresh(true).unwrap();
    for days in [20, 10, 1, 0] {
        let observed_at = options.at - chrono::Duration::days(days);
        let snapshot = scenario.snapshot(&options, observed_at).unwrap();
        store
            .commit_observation(
                &Observation {
                    observed_at,
                    snapshot,
                },
                &Vec::<crate::sync::SyncJob>::new(),
            )
            .unwrap();
    }
    let runtime = Runtime::new(store).unwrap();
    assert!(runtime.demo_mode);
    assert!(!runtime.background_refresh);
    let (events, _) = tokio::sync::broadcast::channel(8);
    let state = AppState {
        runtime: Arc::new(falcon_application::runtime::Shared::new(runtime)),
        events,
        shutdown: tokio_util::sync::CancellationToken::new(),
    };

    let (status, response) = call(&state, "GET", "/api/state", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(response["settings"]["demo_mode"], true);
    assert_eq!(response["data"]["snapshot"]["item_count"], expected_items);
    assert!(response["data"]["snapshot"].get("items").is_none());

    let (status, query) = call(
        &state,
        "POST",
        "/api/query",
        json!({"include_done":true,"tickets_first":false,"limit":200}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let visible_ids: std::collections::BTreeSet<_> = query["rows"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|row| {
            std::iter::once(row["item"]["id"].as_str().unwrap()).chain(
                row["children"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|child| child["id"].as_str().unwrap()),
            )
        })
        .collect();
    assert_eq!(visible_ids.len(), expected_items);
    assert!(
        query["total"].as_u64().unwrap() < expected_items as u64,
        "Implementation-linked tickets should nest under PRs"
    );
    let pr = query["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["item"]["key"] == "falcon-demo/web#52")
        .unwrap();
    assert!(pr["blockers"].as_array().unwrap().len() >= 2);
    let (status, detail) = call(
        &state,
        "GET",
        "/api/item?id=github%3Afalcon-demo%2Fweb%2352",
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        detail["raw"]["comments"][0]["body"]
            .as_str()
            .unwrap()
            .contains("depends-on:")
    );
    let (status, metrics) = call(
        &state,
        "GET",
        "/api/metrics?start=2026-10-18&end=2026-11-17&dimension=Pull+requests",
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(metrics["points"].as_array().unwrap().len(), 4);
    assert!(
        metrics["pull_requests"]["total"]["merged"]
            .as_u64()
            .unwrap()
            > 0
    );
    let (status, _) = call(&state, "GET", "/api/delivery/repositories", Value::Null).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, delivery) = call(
        &state,
        "GET",
        "/api/delivery/repositories?repo=falcon-demo/web&kind=security",
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(delivery["repositories"].as_array().unwrap().len(), 1);
    assert_eq!(
        delivery["repositories"][0]["published"][1]["exposure"],
        json!(["Affected"])
    );

    for request in [
        json!({}),
        json!({"full":true}),
        json!({"item_id":"github:falcon-demo/web#52"}),
    ] {
        let (status, error) = call(&state, "POST", "/api/sync", request).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert!(
            error["error"]
                .as_str()
                .unwrap()
                .contains("synthetic workspace")
        );
    }
    for provider in ["GitHub", "Jira", "Linear"] {
        for operation in [
            json!("Check"),
            json!("Scopes"),
            json!({"Identities":"alex"}),
        ] {
            let (status, _) = call(
                &state,
                "POST",
                "/api/discover",
                json!({"provider":provider,"operation":operation,"config":scenario.config}),
            )
            .await;
            assert_eq!(status, StatusCode::FORBIDDEN);
        }
    }
    assert_eq!(
        call(&state, "PUT", "/api/sync/background", json!(true))
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&state, "PUT", "/api/sync/background", json!(false))
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    // Local preferences remain writable in an offline workspace.
    let (status, settings) = call(
        &state,
        "PUT",
        "/api/preferences",
        json!({"favorite":"github:falcon-demo/web#52"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(settings["settings"]["demo_mode"], true);
    assert!(state.runtime.write().jobs.is_empty());
}

#[test]
fn settings_response_is_pinned_before_an_interleaved_preference_write() {
    // One blocking worker gives us a FIFO fence after the settings transaction.
    // Suspend its HTTP future until the second PUT has already responded.
    tokio::runtime::Builder::new_current_thread().max_blocking_threads(1).enable_all().build().unwrap().block_on(async {
        let state=state();
        let draft=SettingsDraft{config:Config{repositories:vec!["org/repo".into()],..Default::default()},preferences:Default::default()};
        let first=call(&state,"PUT","/api/settings",json!({"epoch":1,"revision":0,"draft":draft}));
        tokio::pin!(first);
        tokio::select! { biased; _ = &mut first => panic!("settings completed synchronously"), _ = std::future::ready(()) => {} }
        tokio::task::spawn_blocking(|| ()).await.unwrap();
        assert_eq!(state.runtime.write().settings_revision,1);
        let (status,second)=call(&state,"PUT","/api/preferences",json!({"favorite":"keep"})).await;
        assert_eq!(status,StatusCode::OK);
        assert_eq!(second["settings"]["revision"],2);
        let (status,first)=first.await;
        assert_eq!(status,StatusCode::OK);
        assert_eq!(first["settings"]["revision"],1);
        assert_eq!(first["settings"]["config"],json!(draft.config));
        assert_eq!(first["settings"]["preferences"],json!(draft.preferences));
        let (status,_)=call(&state,"PUT","/api/settings",json!({"epoch":1,"revision":first["settings"]["revision"],"draft":draft})).await;
        assert_eq!(status,StatusCode::CONFLICT);
        assert!(state.runtime.write().store.preferences().unwrap().favorites.contains("keep"));
    });
}

#[tokio::test]
async fn settings_roundtrip_rejects_stale_drafts_and_preserves_store() {
    let state = state();
    let draft = SettingsDraft {
        config: Config {
            repositories: vec!["org/repo".into()],
            ..Default::default()
        },
        preferences: Preferences::default(),
    };
    let (status, saved) = call(
        &state,
        "PUT",
        "/api/settings",
        json!({"epoch":1,"revision":0,"draft":draft}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(saved["settings"]["epoch"], 1);
    assert_eq!(saved["settings"]["revision"], 1);
    assert_eq!(saved["data"]["revision"], 1);
    assert_eq!(
        saved["settings"]["config"]["repositories"],
        json!(["org/repo"])
    );
    let (status, _) = call(
        &state,
        "PUT",
        "/api/settings",
        json!({"epoch":1,"revision":0,"draft":{"config":{},"preferences":{}}}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(state.runtime.write().store.config().unwrap(), draft.config);
}

#[tokio::test]
async fn state_domains_have_independent_server_owned_revisions() {
    let state = state();
    let mut notifications = state.events.subscribe();
    let (_, initial) = call(&state, "GET", "/api/state", Value::Null).await;
    let (_, preferences) = call(&state, "PUT", "/api/preferences", json!({"favorite":"one"})).await;
    assert_eq!(preferences["settings"]["revision"], 1);
    match notifications.recv().await.unwrap() {
        api::Notification::Progress(message) => assert_eq!(
            serde_json::from_str::<Value>(&message).unwrap(),
            preferences
        ),
        _ => panic!("preference save must publish the same typed domain update"),
    }
    let (status, _) = call(&state, "PUT", "/api/sync/background", json!(true)).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, background) = call(&state, "GET", "/api/state", Value::Null).await;
    assert_eq!(background["settings"], preferences["settings"]);
    assert_eq!(background["data"], initial["data"]);
    assert_eq!(background["delivery"], initial["delivery"]);
    assert_eq!(background["refresh"]["revision"], 1);
    assert_eq!(background["refresh"]["background_refresh"], true);
    let (status, _) = call(&state, "POST", "/api/sync", json!({})).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while state.runtime.write().syncing {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let (_, refreshed) = call(&state, "GET", "/api/state", Value::Null).await;
    assert_eq!(refreshed["settings"], preferences["settings"]);
    assert_eq!(refreshed["delivery"], initial["delivery"]);
    assert!(
        refreshed["data"]["revision"].as_u64().unwrap()
            > initial["data"]["revision"].as_u64().unwrap()
    );
    assert!(
        refreshed["refresh"]["revision"].as_u64().unwrap()
            > background["refresh"]["revision"].as_u64().unwrap()
    );
    assert_eq!(refreshed["refresh"]["syncing"], false);
    // A completed refresh must not make an otherwise current settings draft stale.
    let (status, saved) = call(
        &state,
        "PUT",
        "/api/settings",
        json!({
            "epoch":1,"revision":1, "draft":{"config":{}, "preferences":{}}
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(saved["settings"]["revision"], 2);
}

#[tokio::test]
async fn api_query_and_preferences_share_core_state() {
    let state = state();
    let (_, initial) = call(&state, "GET", "/api/state", Value::Null).await;
    assert_eq!(initial["settings"]["config"]["repositories"], json!([]));
    let (_, result) = call(&state, "POST", "/api/query", json!({})).await;
    assert_eq!(result["rows"], json!([]));
    let (_, updated) = call(
        &state,
        "PUT",
        "/api/preferences",
        json!({"filter":{"view":"Graph"},"save_view":{"name":"Daily","view":{"path":"/work","params":{},"filter":{"view":"Graph"}}}}),
    )
    .await;
    assert_eq!(
        updated["settings"]["preferences"]["views"]["Daily"]["filter"]["view"],
        "Graph"
    );
    assert_eq!(
        updated.as_object().unwrap().keys().collect::<Vec<_>>(),
        vec!["settings"]
    );
    assert_eq!(updated["settings"]["revision"], 1);
    let (status, _) = call(
        &state,
        "PUT",
        "/api/preferences",
        json!({"filter":{"view":"List"},"save_view":{"name":"Daily","view":{"path":"/delivery","params":{}}}}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (_, unchanged) = call(&state, "GET", "/api/state", Value::Null).await;
    assert_eq!(unchanged["data"], initial["data"]);
    assert_eq!(unchanged["delivery"], initial["delivery"]);
    assert_eq!(unchanged["refresh"], initial["refresh"]);
    assert_eq!(unchanged["settings"], updated["settings"]);
    let (status, _) = call(
        &state,
        "PUT",
        "/api/preferences",
        json!({"default_view":"Missing"}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (_, startup) = call(
        &state,
        "PUT",
        "/api/preferences",
        json!({"default_view":"Daily"}),
    )
    .await;
    assert_eq!(startup["settings"]["preferences"]["default_view"], "Daily");
    assert_eq!(startup["settings"]["revision"], 2);
    let (_, validated) = call(
        &state,
        "POST",
        "/api/settings/validate",
        json!({"config":{},"preferences":{}}),
    )
    .await;
    assert_eq!(validated["draft"]["config"]["users"], json!([]));
}

#[tokio::test]
async fn hierarchy_query_restricts_rows_without_losing_external_blocker_state() {
    let state = state();
    {
        let mut runtime = state.runtime.write();
        for (id, stage) in [("selected", "Review"), ("outside", "Done")] {
            runtime.snapshot.items.push(serde_json::from_value(json!({"id":id,"key":id,"title":id,"url":"https://example.com","source":"GitHub","kind":"PullRequest","scope":"org/repo","stage":stage,"source_status":stage,"people":[],"description":"","updated_at":"2026-11-04T00:00:00Z","raw":{}})).unwrap());
        }
        runtime.snapshot.edges.push(Edge {
            condition: None,
            from: "selected".into(),
            to: "outside".into(),
            relation: Relation::DependsOn,
            evidence: String::new(),
        });
    }
    let (status, result) = call(
        &state,
        "POST",
        "/api/query",
        json!({"item_ids":["selected"],"include_done":true}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(result["rows"].as_array().unwrap().len(), 1);
    assert_eq!(result["rows"][0]["item"]["id"], "selected");
    assert_eq!(result["rows"][0]["blockers"], json!([]));
    let (_, result) = call(
        &state,
        "POST",
        "/api/query",
        json!({"item_ids":[],"include_done":true}),
    )
    .await;
    assert_eq!(result["rows"], json!([]));
}

#[tokio::test]
async fn cross_origin_writes_and_nonlocal_hosts_are_rejected() {
    for (host, origin, marker) in [
        ("evil.example", "http://evil.example", true),
        ("127.0.0.1:4317", "http://evil.example", true),
        ("127.0.0.1:4317", "http://127.0.0.1:4317", false),
    ] {
        let app = api::router(state(), PathBuf::from("/nonexistent"));
        let mut builder = Request::builder()
            .method("POST")
            .uri("/api/sync")
            .header("host", host)
            .header("origin", origin)
            .header("content-type", "application/json");
        if marker {
            builder = builder.header("x-falcon-request", "1");
        }
        let response = app
            .oneshot(builder.body(Body::from("{}")).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }
}

#[tokio::test]
async fn settings_can_change_during_sync_without_reviving_removed_scopes() {
    let state = state();
    let original = Config {
        repositories: vec!["org/old".into()],
        ..Default::default()
    };
    {
        let mut runtime = state.runtime.write();
        runtime.syncing = true;
        runtime.config = original.clone();
        runtime.snapshot.errors.push(ScopeFailure {
            source: Source::GitHub,
            scope: "org/old".into(),
            message: "unavailable".into(),
        });
    }
    let (_, before) = call(&state, "GET", "/api/state", Value::Null).await;
    assert_eq!(
        before["data"]["snapshot"]["errors"],
        json!([{"source":"GitHub","scope":"org/old","message":"unavailable"}])
    );
    let (status, _) = call(
        &state,
        "PUT",
        "/api/settings",
        json!({"epoch":1,"revision":0,"draft":{"config":{},"preferences":{}}}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(state.runtime.read().workspace.snapshot.errors.is_empty());
    assert!(
        state
            .runtime
            .write()
            .store
            .load_snapshot()
            .unwrap()
            .errors
            .is_empty()
    );
    let scope = falcon_sources::Scope {
        source: Source::GitHub,
        scope: "org/old".into(),
    };
    assert!(
        !falcon_sources::Connections::new(&state.runtime.write().config).accepts_work(
            &scope,
            falcon_sources::Connections::new(&original)
                .get(&scope)
                .unwrap()
        )
    );
    let (status, _) = call(
        &state,
        "POST",
        "/api/sync",
        json!({"scopes":[{"source":"GitHub","scope":"org/old"}]}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    state.runtime.write().syncing = false;
    let (status, _) = call(
        &state,
        "POST",
        "/api/sync",
        json!({"scopes":[{"source":"GitHub","scope":"org/old"}]}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn branch_settings_preserve_work_and_independent_delivery_and_fence_late_candidates() {
    for job_state in ["Queued", "Running"] {
        for restore_branch in [false, true] {
            assert_branch_settings_fence_late_candidates(job_state, restore_branch).await;
        }
    }
}

async fn assert_branch_settings_fence_late_candidates(job_state: &str, restore_branch: bool) {
    use falcon_sources::{Connections, Job, Scope, ScopeResult};
    let state = state();
    let scope = Scope {
        source: Source::GitHub,
        scope: "org/repo".into(),
    };
    let release = |tag: &str| ReleaseObservation {
        tag: tag.into(),
        inventory: ComponentOutcome::Fresh(Inventory {
            commit: format!("sha-{tag}"),
            dependencies: vec![Dependency {
                ecosystem: "pip".into(),
                name: "retained-package".into(),
                version: "1.0".into(),
                resolved: true,
                evidence: "uv.lock".into(),
            }],
            packages: vec![Package {
                ecosystem: "pip".into(),
                name: "owned-package".into(),
                version: Some("1.0".into()),
                evidence: "pyproject.toml".into(),
            }],
        }),
        pull_requests: ComponentOutcome::Fresh(vec!["pr1".into()]),
        ..Default::default()
    };
    let (job, before) = {
        let mut runtime = state.runtime.write();
        runtime.config.repositories = vec![scope.scope.clone(), "org/unchanged".into()];
        runtime
            .config
            .release_branches
            .insert(scope.scope.clone(), "old".into());
        runtime.snapshot.items.push(serde_json::from_value(json!({"id":"pr1","key":"org/repo#1","title":"Cached PR","url":"","source":"GitHub","kind":"PullRequest","scope":"org/repo","stage":"Review","source_status":"OPEN","people":[],"description":"","updated_at":"","raw":{}})).unwrap());
        let mut repository = Repository {
            name: scope.scope.clone(),
            ..Default::default()
        };
        repository.observe(
            RepositoryObservation {
                releases: ComponentOutcome::Fresh(vec![release("v1")]),
                upcoming: ComponentOutcome::Fresh(Some(release("old"))),
                advisories: ComponentOutcome::Fresh(vec![Advisory {
                    id: "GHSA-retained".into(),
                    package: "retained-package".into(),
                    ecosystem: "pip".into(),
                    vulnerable_range: "<2.0".into(),
                    patched_version: None,
                    severity: "high".into(),
                    state: "open".into(),
                    url: String::new(),
                }]),
                deployments: ComponentOutcome::Fresh(vec![Deployment {
                    ancestors: vec![],
                    observed_success: true,
                    id: Some(1),
                    environment: "production".into(),
                    sha: "sha-v1".into(),
                    reference: "v1".into(),
                    state: "success".into(),
                    created_at: "original".into(),
                    url: String::new(),
                }]),
                ..Default::default()
            },
            "original",
        );
        let mut sibling = repository.clone();
        sibling.name = "org/unchanged".into();
        runtime.snapshot.repositories = vec![repository, sibling].into();
        let identity = Connections::new(&runtime.config)
            .get(&scope)
            .unwrap()
            .clone();
        runtime.jobs.push(crate::sync::SyncJob {
            github: None,
            item_id: None,
            identity: identity.clone(),
            delivery_revoked: false,
            source: scope.source,
            scope: scope.scope.clone(),
            state: job_state.into(),
            last_success: Some("2026-11-01T12:00:00Z".into()),
            error: None,
        });
        runtime.syncing = true;
        let job = Job {
            github: None,
            identity,
            scope: scope.clone(),
            item: None,
            since: None,
            repository: Some(runtime.snapshot.repositories[0].clone().into()),
        };
        (job, serde_json::to_value(&runtime.snapshot).unwrap())
    };
    let mut config = state.runtime.write().config.clone();
    config
        .release_branches
        .insert(scope.scope.clone(), "new".into());
    let (status, saved) = call(
        &state,
        "PUT",
        "/api/settings",
        json!({"epoch":1,"revision":0,"draft":{"config":config,"preferences":{}}}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        state.runtime.read().workspace.snapshot.items[0].title,
        "Cached PR"
    );
    assert!(saved["refresh"].get("jobs").is_none());
    assert_eq!(saved["refresh"]["job_count"], 1);
    let (_, page) = call(
        &state,
        "GET",
        "/api/sync/jobs?source=GitHub&details=true",
        Value::Null,
    )
    .await;
    let jobs = &page["jobs"];
    assert_eq!(jobs[0]["last_success"], "2026-11-01T12:00:00Z");
    assert_eq!(jobs[0]["state"], job_state);
    assert!(jobs[0].get("identity").is_none());
    let (_, other) = call(&state, "GET", "/api/sync/jobs?item_id=pr1", Value::Null).await;
    assert_eq!(other["jobs"], json!([]));
    assert_eq!(saved["delivery"]["revision"], 1);
    {
        let runtime = state.runtime.write();
        let persisted = runtime.store.load_snapshot().unwrap();
        let repo = serde_json::to_value(&persisted.repositories[0]).unwrap();
        for component in ["releases", "advisories", "deployments", "notes"] {
            assert_eq!(repo[component], before["repositories"][0][component]);
        }
        assert_eq!(repo["upcoming"]["value"], Value::Null);
        assert_eq!(repo["upcoming"]["status"]["state"], "NotFetched");
        assert_eq!(
            serde_json::to_value(&persisted.repositories[1]).unwrap(),
            before["repositories"][1]
        );
        let persisted_jobs: Vec<crate::sync::SyncJob> = runtime.store.load_jobs().unwrap();
        assert_eq!(persisted_jobs[0].identity, job.identity);
        assert!(persisted_jobs[0].delivery_revoked);
        assert_eq!(persisted_jobs[0].last_success, runtime.jobs[0].last_success);
    }
    let (_, report) = call(
        &state,
        "GET",
        "/api/delivery/repositories?repo=org/repo",
        Value::Null,
    )
    .await;
    assert_eq!(report["repositories"][0]["upcoming"], Value::Null);
    if restore_branch {
        let mut config = state.runtime.write().config.clone();
        config
            .release_branches
            .insert(scope.scope.clone(), "old".into());
        let (status, _) = call(
            &state,
            "PUT",
            "/api/settings",
            json!({"epoch":1,"revision":1,"draft":{"config":config,"preferences":{}}}),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let (_, report) = call(
            &state,
            "GET",
            "/api/delivery/repositories?repo=org/repo",
            Value::Null,
        )
        .await;
        assert_eq!(report["repositories"][0]["upcoming"], Value::Null);
        assert!(state.runtime.write().jobs[0].delivery_revoked);
    }
    {
        let mut runtime = state.runtime.write();
        let mut item = runtime.snapshot.items[0].clone();
        item.title = "Valid late PR".into();
        let result = ScopeResult {
            github: None,
            items: vec![item],
            incremental: false,
            repository: Some(RepositoryObservation {
                upcoming: ComponentOutcome::Fresh(Some(release("old"))),
                releases: ComponentOutcome::Fresh(vec![ReleaseObservation {
                    tag: "v1".into(),
                    inventory: ComponentOutcome::Failed("temporary blob failure".into()),
                    ..Default::default()
                }]),
                advisories: ComponentOutcome::Fresh(vec![]),
                deployments: ComponentOutcome::Fresh(vec![]),
                ..Default::default()
            }),
        };
        assert_eq!(
            falcon_application::sync::Batch::new(&mut runtime).complete(
                &job,
                Ok(result),
                "2026-11-02T12:00:00Z"
            ),
            "Partial"
        );
        assert_eq!(runtime.snapshot.items[0].title, "Valid late PR");
        let repo = &runtime.snapshot.repositories[0];
        assert!(repo.upcoming.value.is_none());
        assert_eq!(repo.upcoming.status, EvidenceState::NotFetched);
        assert_eq!(repo.releases.value[0].inventory.value.commit, "sha-v1");
        assert_eq!(
            repo.releases.value[0].inventory.value.dependencies[0].name,
            "retained-package"
        );
        assert_eq!(
            repo.releases.value[0].inventory.value.packages[0].name,
            "owned-package"
        );
        // Valid independent successful-empty reads still reconcile their values.
        assert!(repo.advisories.value.is_empty());
        assert!(repo.deployments.value.is_empty());
        assert_eq!(
            repo.releases.value[0].inventory.status.last_success(),
            Some("original")
        );
        assert_eq!(
            repo.advisories.status.last_success(),
            repo.deployments.status.last_success()
        );
        assert_ne!(repo.advisories.status.last_success(), Some("original"));
        assert_eq!(
            runtime.jobs[0].last_success.as_deref(),
            Some("2026-11-02T12:00:00Z")
        );
        assert!(
            runtime.jobs[0]
                .error
                .as_ref()
                .unwrap()
                .contains("candidate result discarded")
        );
        // Even an old failed candidate patch cannot poison newer-branch evidence.
        runtime.snapshot.repositories[0].observe(
            RepositoryObservation {
                upcoming: ComponentOutcome::Fresh(Some(release("new"))),
                ..Default::default()
            },
            "new-branch",
        );
        assert_eq!(
            falcon_application::sync::Batch::new(&mut runtime).complete(
                &job,
                Ok(ScopeResult {
                    github: None,
                    items: vec![],
                    incremental: true,
                    repository: Some(RepositoryObservation {
                        upcoming: ComponentOutcome::Failed("old branch failed".into()),
                        ..Default::default()
                    })
                }),
                "2026-11-03T12:00:00Z"
            ),
            "Partial"
        );
        let candidate = &runtime.snapshot.repositories[0].upcoming;
        assert_eq!(candidate.value.as_ref().unwrap().tag, "new");
        assert_eq!(candidate.status.last_success(), Some("new-branch"));
    }
}

#[tokio::test]
async fn settings_removal_and_actual_ticket_connection_changes_discard_late_work() {
    for job_state in ["Queued", "Running"] {
        assert_settings_discard_late_work(job_state).await;
    }
}

async fn assert_settings_discard_late_work(job_state: &str) {
    use falcon_sources::{Connections, Job, Scope, ScopeResult};
    for change in [
        "repository",
        "jira_url",
        "jira_email",
        "jira_token",
        "jira_remove",
        "linear_token",
    ] {
        let state = state();
        let mut original = Config {
            repositories: vec!["org/repo".into()],
            jira: Some(JiraConfig {
                base_url: "https://jira.example".into(),
                email_env: "EMAIL".into(),
                token_env: "TOKEN".into(),
                projects: vec!["ENG".into()],
            }),
            linear: Some(LinearConfig {
                token_env: "LINEAR".into(),
                teams: vec!["TEAM".into()],
            }),
            ..Default::default()
        };
        let (source, scope_name, id) = match change {
            "repository" => (Source::GitHub, "org/repo", "github:org/repo#1"),
            "linear_token" => (Source::Linear, "TEAM", "linear:1"),
            _ => (Source::Jira, "ENG", "jira:https://jira.example:ENG-1"),
        };
        let scope = Scope {
            source,
            scope: scope_name.into(),
        };
        let item: Item = serde_json::from_value(json!({"id":id,"key":"key","title":"Cached","url":"","source":source,"kind":"Ticket","scope":scope_name,"stage":"Review","source_status":"OPEN","people":[],"description":"","updated_at":"","raw":{}})).unwrap();
        let identity = Connections::new(&original).get(&scope).unwrap().clone();
        let restore = original.clone();
        {
            let mut runtime = state.runtime.write();
            runtime.config = original.clone();
            runtime.snapshot.items.push(item.clone());
            runtime.snapshot.repositories.push(Repository {
                name: "org/repo".into(),
                ..Default::default()
            });
            runtime.jobs.push(crate::sync::SyncJob {
                github: None,
                identity: identity.clone(),
                delivery_revoked: false,
                item_id: None,
                source,
                scope: scope_name.into(),
                state: job_state.into(),
                last_success: Some("old-cursor".into()),
                error: None,
            });
        }
        match change {
            "repository" => original.repositories.clear(),
            "jira_url" => original.jira.as_mut().unwrap().base_url = "https://other.example".into(),
            "jira_email" => original.jira.as_mut().unwrap().email_env = "OTHER_EMAIL".into(),
            "jira_token" => original.jira.as_mut().unwrap().token_env = "OTHER_TOKEN".into(),
            "jira_remove" => original.jira = None,
            _ => original.linear.as_mut().unwrap().token_env = "OTHER_LINEAR".into(),
        }
        let (status, _) = call(
            &state,
            "PUT",
            "/api/settings",
            json!({"epoch":1,"revision":0,"draft":{"config":original,"preferences":{}}}),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{change}");
        let job = {
            let mut runtime = state.runtime.write();
            assert!(runtime.snapshot.items.is_empty(), "{change}");
            assert_eq!(runtime.jobs[0].state, "Superseded");
            assert!(runtime.jobs[0].last_success.is_none());
            let job = Job {
                github: None,
                identity,
                scope,
                item: None,
                since: None,
                repository: None,
            };
            let result = ScopeResult {
                github: None,
                items: vec![item.clone()],
                incremental: false,
                repository: (source == Source::GitHub).then(RepositoryObservation::default),
            };
            assert_eq!(
                falcon_application::sync::Batch::new(&mut runtime).complete(
                    &job,
                    Ok(result),
                    "late"
                ),
                "Superseded"
            );
            assert!(runtime.snapshot.items.is_empty());
            assert!(runtime.jobs[0].last_success.is_none());
            assert_eq!(
                runtime.snapshot.repositories.len(),
                usize::from(change != "repository")
            );
            job
        };
        // Removing/replacing then restoring settings must not resurrect the
        // revoked job merely because the connection fields match again.
        let (status, _) = call(
            &state,
            "PUT",
            "/api/settings",
            json!({"epoch":1,"revision":1,"draft":{"config":restore,"preferences":{}}}),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let mut runtime = state.runtime.write();
        assert_eq!(
            falcon_application::sync::Batch::new(&mut runtime).complete(
                &job,
                Ok(ScopeResult {
                    github: None,
                    items: vec![item],
                    incremental: false,
                    repository: (source == Source::GitHub).then(RepositoryObservation::default),
                }),
                "late-after-restore"
            ),
            "Superseded"
        );
        assert!(runtime.snapshot.items.is_empty());
        assert!(runtime.jobs[0].last_success.is_none());
    }
}

#[tokio::test]
async fn large_workspace_uses_paged_summaries_and_lazy_details() {
    let state = state();
    {
        let mut runtime = state.runtime.write();
        runtime.config.repositories = (0..200).map(|i| format!("org/repo-{i}")).collect();
        for i in 0..600 {
            runtime.snapshot.items.push(serde_json::from_value(json!({"id":format!("pr-{i}"),"key":format!("PR{i}"),"title":"Work","url":"https://example.com","source":"GitHub","kind":"PullRequest","scope":format!("org/repo-{}", i % 200),"stage":"Review","source_status":"OPEN","people":[],"description":"large source body".repeat(500),"updated_at":"2026-11-01T00:00:00Z","raw":{"comments":[{"body":"large comment".repeat(500)}]}})).unwrap());
        }
    }
    let (_, result) = call(
        &state,
        "POST",
        "/api/query",
        json!({"include_done":true,"limit":25,"offset":25}),
    )
    .await;
    assert_eq!(result["total"], 600);
    assert_eq!(result["counts"]["active"], 600);
    state.runtime.write().snapshot.items[599].stage = Stage::InProgress;
    let (_, focused) = call(
        &state,
        "POST",
        "/api/query",
        json!({"focus":"progress", "limit":1}),
    )
    .await;
    assert_eq!(focused["total"], 1);
    assert_eq!(focused["counts"]["review"], 599);
    assert_eq!(focused["rows"][0]["item"]["id"], "pr-599");
    assert_eq!(result["rows"].as_array().unwrap().len(), 25);
    assert!(result["rows"][0]["item"].get("raw").is_none());
    assert!(result.to_string().len() < 30_000);
    let id = result["rows"][0]["item"]["id"].as_str().unwrap();
    let (status, detail) = call(&state, "GET", &format!("/api/item?id={id}"), Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert!(detail["description"].as_str().unwrap().len() > 5_000);
    let (_, state_response) = call(&state, "GET", "/api/state", Value::Null).await;
    assert_eq!(state_response["data"]["snapshot"]["item_count"], 600);
    assert!(state_response["data"]["snapshot"].get("items").is_none());
    assert!(state_response["data"]["snapshot"].get("edges").is_none());
    let (_, patch) = call(&state, "PUT", "/api/preferences", json!({"favorite":id})).await;
    assert!(patch.get("data").is_none());
}

#[test]
fn incremental_scope_merge_preserves_other_scopes_and_unchanged_records() {
    let item = |id: &str, scope: &str| -> Item {
        serde_json::from_value(json!({"id":id,"key":id,"title":"Original","url":"https://example.com","source":"Jira","kind":"Ticket","scope":scope,"stage":"Review","source_status":"OPEN","people":[],"description":"","updated_at":"","raw":{}})).unwrap()
    };
    let mut snapshot = Snapshot {
        items: vec![item("one", "A"), item("two", "A"), item("other", "B")].into(),
        ..Default::default()
    };
    let scope = falcon_sources::Scope {
        source: Source::Jira,
        scope: "A".into(),
    };
    let mut changed = item("one", "A");
    changed.title = "Updated".into();
    let mut catalog = falcon_application::sync::Catalog::default();
    catalog.merge(
        &mut snapshot,
        &scope,
        falcon_sources::ScopeResult {
            github: None,
            items: vec![changed],
            repository: None,
            incremental: true,
        },
    );
    assert_eq!(snapshot.items.len(), 3);
    assert_eq!(
        snapshot.items.iter().find(|i| i.id == "one").unwrap().title,
        "Updated"
    );
    let other = falcon_sources::Scope {
        scope: "B".into(),
        ..scope.clone()
    };
    catalog.merge(
        &mut snapshot,
        &other,
        falcon_sources::ScopeResult {
            github: None,
            items: vec![item("two", "B")],
            repository: None,
            incremental: true,
        },
    );
    assert_eq!(catalog.positions(&snapshot.items, &scope), [0]);
    catalog.merge(
        &mut snapshot,
        &scope,
        falcon_sources::ScopeResult {
            github: None,
            items: vec![],
            repository: None,
            incremental: false,
        },
    );
    assert_eq!(snapshot.items.len(), 2);
    assert_eq!(catalog.position(&snapshot.items, "other"), Some(1));
    assert_eq!(catalog.positions(&snapshot.items, &other), [0, 1]);
}

#[tokio::test]
async fn item_refresh_failure_retains_cache_and_scope_cursor() {
    let state = state();
    let id = "jira:https://example.com:ENG-1";
    {
        let mut runtime = state.runtime.write();
        runtime.config.jira = Some(JiraConfig {
            base_url: "https://example.com".into(),
            projects: vec!["ENG".into()],
            email_env: "FALCON_TEST_MISSING_ITEM_EMAIL".into(),
            token_env: "FALCON_TEST_MISSING_ITEM_TOKEN".into(),
        });
        runtime.snapshot.items.push(serde_json::from_value(json!({"id":id,"key":"ENG-1","title":"Cached","url":"https://example.com","source":"Jira","kind":"Ticket","scope":"ENG","stage":"Review","source_status":"OPEN","people":[],"description":"Retained","updated_at":"","raw":{}})).unwrap());
        let identity = falcon_sources::Connections::new(&runtime.config)
            .get(&falcon_sources::Scope {
                source: Source::Jira,
                scope: "ENG".into(),
            })
            .unwrap()
            .clone();
        runtime.jobs.push(crate::sync::SyncJob {
            github: None,
            item_id: None,
            identity,
            delivery_revoked: false,
            source: Source::Jira,
            scope: "ENG".into(),
            state: "Succeeded".into(),
            last_success: Some("2026-01-01T00:00:00Z".into()),
            error: None,
        });
    }
    let (status, _) = call(&state, "POST", "/api/sync", json!({"item_id":"absent"})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(
        &state,
        "POST",
        "/api/sync",
        json!({"item_id":id,"full":true}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = call(&state, "POST", "/api/sync", json!({"item_id":id})).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while state.runtime.write().syncing {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let runtime = state.runtime.write();
    assert_eq!(runtime.snapshot.items[0].description, "Retained");
    assert!(
        runtime.snapshot.errors.is_empty(),
        "the scope is still fresh"
    );
    assert_eq!(
        runtime.jobs[0].last_success.as_deref(),
        Some("2026-01-01T00:00:00Z")
    );
    let job = runtime
        .jobs
        .iter()
        .find(|j| j.item_id.as_deref() == Some(id))
        .unwrap();
    assert_eq!(job.state, "Failed");
    assert!(
        job.error
            .as_ref()
            .unwrap()
            .contains("FALCON_TEST_MISSING_ITEM_EMAIL")
    );
    let saved: Vec<crate::sync::SyncJob> = runtime.store.load_jobs().unwrap();
    assert_eq!(saved.len(), 2);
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
async fn background_refresh_setting_is_persisted_without_changing_drafts() {
    let state = state();
    for enabled in [true, false] {
        let (status, _) = call(&state, "PUT", "/api/sync/background", json!(enabled)).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (_, response) = call(&state, "GET", "/api/state", Value::Null).await;
        assert_eq!(response["refresh"]["background_refresh"], enabled);
        let runtime = state.runtime.write();
        assert_eq!(runtime.store.background_refresh().unwrap(), enabled);
        assert_eq!(runtime.settings_revision, 0);
    }
}
