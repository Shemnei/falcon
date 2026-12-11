use super::api::{self, AppState, Runtime};
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use falcon_core::{model::*, settings::SettingsDraft, store::Store};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tower::ServiceExt;

fn state() -> AppState {
    let store = Store::open(Path::new(":memory:")).unwrap();
    let runtime = Runtime::new(store).unwrap();
    let (events, _) = tokio::sync::broadcast::channel(8);
    AppState {
        runtime: Arc::new(Mutex::new(runtime)),
        events,
        shutdown: tokio_util::sync::CancellationToken::new(),
    }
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
        let mut runtime = state.runtime.lock().unwrap();
        runtime.config.repositories = vec![scope.scope.clone()];
        let config = runtime.config.clone();
        runtime.store.save("config", &config).unwrap();
        crate::sync::merge(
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
    let (_, initial) = call(&state, "GET", "/api/delivery", Value::Null).await;
    assert_eq!(
        initial["repositories"][0]["releases"][0]["exposure"],
        json!(["Unaffected"])
    );
    {
        let mut runtime = state.runtime.lock().unwrap();
        crate::sync::merge(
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
    }
    let (_, persisted) = call(&state, "GET", "/api/state", Value::Null).await;
    let repo = &persisted["data"]["snapshot"]["repositories"][0];
    assert_eq!(repo["advisories"]["value"][0]["id"], "GHSA-test");
    assert_eq!(repo["releases"]["status"]["state"], "Failed");
    assert!(repo["releases"]["status"]["last_success"].is_string());
    assert_eq!(
        repo["upcoming"]["value"]["resolved_commit"]["value"]["sha"],
        "sha2"
    );
    let (_, delivery) = call(&state, "GET", "/api/delivery", Value::Null).await;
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
    assert_eq!(report["changes"], Value::Null);
    assert_eq!(report["fixes"], json!([null]));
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
    // An ordinary work-only result never fabricates delivery success or clears failures.
    {
        let mut runtime = state.runtime.lock().unwrap();
        crate::sync::merge(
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
    let (_, unchanged) = call(&state, "GET", "/api/delivery", Value::Null).await;
    assert_eq!(unchanged, delivery);
    {
        let mut runtime = state.runtime.lock().unwrap();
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
    }
    let (_, unavailable) = call(&state, "GET", "/api/delivery", Value::Null).await;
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
        let mut runtime = state.runtime.lock().unwrap();
        crate::sync::merge(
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
    let (_, cleared) = call(&state, "GET", "/api/delivery", Value::Null).await;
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
        let mut runtime = state.runtime.lock().unwrap();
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
        runtime.snapshot.repositories = vec![consumer, owner];
        let snapshot = runtime.snapshot.clone();
        runtime
            .store
            .checkpoint(&snapshot, &Vec::<crate::sync::SyncJob>::new())
            .unwrap();
        runtime.snapshot = runtime.store.load_snapshot().unwrap();
    }
    let (status, result) = call(&state, "GET", "/api/delivery", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    let report = &result["repositories"][0];
    for release in [&report["releases"][0], &report["upcoming"]] {
        assert_eq!(release["exposure"], json!(["Affected"]));
        assert_eq!(release["internal"].as_array().unwrap().len(), 2);
        for link in release["internal"].as_array().unwrap() {
            assert_eq!(link["repositories"], json!(["org/owner"]));
        }
    }
    assert_eq!(report["changes"], json!([]));
    assert_eq!(
        report["releases"][0]["release"]["inventory"]["value"]["dependencies"][1]["name"],
        "foo__bar"
    );
}

#[tokio::test]
async fn delivery_before_first_fetch_reports_not_fetched_instead_of_fresh_empty() {
    let state = state();
    state.runtime.lock().unwrap().config.repositories = vec!["org/repo".into()];
    let (_, response) = call(&state, "GET", "/api/delivery", Value::Null).await;
    for component in ["releases", "upcoming", "advisories", "deployments"] {
        assert_eq!(
            response["repositories"][0]["components"][component]["state"],
            "NotFetched"
        );
    }
    assert_eq!(response["repositories"][0]["changes"], Value::Null);
}

#[tokio::test]
async fn restart_advances_domain_epoch_and_rejects_pre_restart_settings_draft() {
    let state = state();
    {
        let mut runtime = state.runtime.lock().unwrap();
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
async fn pr_metrics_preserve_intraday_states_source_events_and_missing_data() {
    let state = state();
    {
        let mut runtime = state.runtime.lock().unwrap();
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
            let mut item: Item = serde_json::from_value(json!({"id":"pr1","key":"PR1","title":"Fix login failure","url":"https://example.com","source":"GitHub","kind":"PullRequest","scope":"org/repo","stage":stage,"source_status":if stage == "Done" { "MERGED" } else { "OPEN" },"people":["alex"],"description":"","updated_at":at,"ci":null,"merge_status":merge,"raw":{"author":{"login":"alex"},"createdAt":"2026-10-31T21:00:00Z","closedAt":null,"mergedAt":null,"additions":25,"deletions":7,"isDraft":draft,"reviewRequests":[{"login":"alex"}]}})).unwrap();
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
                items: vec![item, unknown],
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
        "/api/metrics?start=2026-11-01&end=2026-11-01",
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
            let mut runtime = state.runtime.lock().unwrap();
            runtime.config.repositories = vec!["org/repo".into()];
            let original: Item = serde_json::from_value(json!({
                "id":"pr", "key":"PR1", "title":"Historical draft", "url":"https://example.com",
                "source":"GitHub", "kind":"PullRequest", "scope":"org/repo", "stage":"InProgress",
                "source_status":"OPEN", "people":["alex"], "description":"Historical description", "updated_at":first_at,
                "ci":null, "merge_status":"UNKNOWN", "raw":{"isDraft":true, "author":{"login":"alex"},
                    "createdAt":"2026-10-30T00:00:00Z", "closedAt":null, "mergedAt":null, "additions":2,"deletions":1}
            })).unwrap();
            let snapshot = Snapshot {
                items: vec![original.clone()],
                errors: if failed {
                    vec!["GitHub org/repo: unavailable".into()]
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
                items: vec![future, future_only],
                edges: vec![Edge {
                    condition: Some("@merged".into()),
                    from: "pr".into(),
                    to: "future-only".into(),
                    relation: Relation::DependsOn,
                    evidence: "post-range".into(),
                }],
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
            "/api/metrics?start=2026-11-01&end=2026-11-01",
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
        assert_eq!(result["edges"], json!([]));
        if first_at.starts_with("2026-10-31") {
            assert_eq!(result["baseline"]["at"], first_at);
            assert_eq!(result["points"], json!([]));
            assert_eq!(result["items"], json!([]));
            assert_eq!(result["metrics"], json!([]));
            assert_eq!(result["observed_at"], Value::Null);
        } else {
            assert_eq!(result["points"].as_array().unwrap().len(), 1);
            assert_eq!(result["observed_at"], first_at);
            assert_eq!(result["items"].as_array().unwrap().len(), 1);
            assert_eq!(result["items"][0]["title"], "Historical draft");
            assert!(result["metrics"].as_array().unwrap().iter().all(|metric| {
                !metric["items"]
                    .as_array()
                    .unwrap()
                    .contains(&json!("future-only"))
            }));
        }
        let (_, filtered) = call(
            &state,
            "GET",
            "/api/metrics?start=2026-11-01&end=2026-11-01&status=Done",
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
        let mut runtime = state.runtime.lock().unwrap();
        runtime.config.repositories = vec!["org/repo".into()];
        runtime.snapshot.synced_at = "2026-11-04T12:00:00Z".into();
        runtime.config.users = serde_json::from_value(
            json!([{"name":"Alex", "github":["alex", "alias"], "jira":[], "linear":[]}]),
        )
        .unwrap();
        for (id, stage, ci) in [
            ("a", "Review", "Failed: tests"),
            ("b", "Done", "4 checks passed"),
            ("c", "InProgress", "Pending"),
        ] {
            runtime.snapshot.items.push(serde_json::from_value(json!({"id":id,"key":id,"title":id,"url":"https://example.com","source":"GitHub","kind":"PullRequest","scope":"org/repo","stage":stage,"source_status":if stage == "Done" { "MERGED" } else { "OPEN" },"people":["alex","alias"],"description":"","updated_at":"2026-11-04T00:00:00Z","ci":ci,"merge_status":null,"raw":{}})).unwrap());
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
    let metrics = result["metrics"].as_array().unwrap();
    let ids = |dimension: &str, label: &str| {
        metrics
            .iter()
            .find(|m| m["dimension"] == dimension && m["label"] == label)
            .unwrap()["items"]
            .clone()
    };
    assert_eq!(ids("Summary", "All work"), json!(["a", "b", "c"]));
    assert_eq!(ids("Developer", "Alex"), json!(["a", "b", "c"]));
    assert_eq!(ids("Summary", "Blocked work"), json!(["c"]));
    assert_eq!(ids("Summary", "Review backlog"), json!(["a"]));
    assert_eq!(ids("CI", "Passing"), json!(["b"]));
}

#[tokio::test]
async fn metric_history_uses_daily_observations_and_applies_filters_to_every_point() {
    let state = state();
    let item = |id: &str, stage: &str, scope: &str| -> Item {
        serde_json::from_value(json!({"id":id,"key":id,"title":id,"url":"https://example.com","source":"GitHub","kind":"PullRequest","scope":scope,"stage":stage,"source_status":stage,"people":["alex"],"description":"","updated_at":"2026-11-04T00:00:00Z","ci":null,"merge_status":null,"raw":{}})).unwrap()
    };
    {
        let mut runtime = state.runtime.lock().unwrap();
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
                            items,
                            ..Default::default()
                        },
                    },
                    &Vec::<crate::sync::SyncJob>::new(),
                )
                .unwrap();
        }
        runtime.snapshot = Snapshot {
            synced_at: "2026-11-06T12:00:00Z".into(),
            items: vec![item("c", "Review", "org/repo")],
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
    let path = std::env::temp_dir().join(format!(
        "falcon-observations-{}-{}.sqlite",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap()
    ));
    let state = state();
    let uri = "/api/metrics?start=2026-11-04&end=2026-11-04";
    {
        let mut runtime = state.runtime.lock().unwrap();
        *runtime = Runtime::new(Store::open(&path).unwrap()).unwrap();
        runtime.config.repositories = vec!["org/repo".into()];
        runtime.store.save("config", &runtime.config).unwrap();
        for at in ["2026-11-04T08:00:00Z", "2026-11-04T09:00:00Z"] {
            let item = serde_json::from_value(json!({"id":"pr1","key":"PR1","title":"Original draft","url":"https://example.com","source":"GitHub","kind":"PullRequest","scope":"org/repo","stage":"InProgress","source_status":"OPEN","people":[],"description":"Original description","updated_at":at,"ci":null,"merge_status":"UNKNOWN","raw":{"isDraft":true}})).unwrap();
            let snapshot = Snapshot {
                synced_at: at.into(),
                items: vec![item],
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
        let mut runtime = state.runtime.lock().unwrap();
        // A scope job publishes new work before the run updates synced_at.
        let item = &mut runtime.snapshot.items[0];
        item.stage = Stage::Review;
        item.title = "Now in review".into();
        item.description = "New cache-only description".into();
        item.raw["isDraft"] = json!(false);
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
        let mut runtime = state.runtime.lock().unwrap();
        // Close the SQLite connection, then reopen exactly the checkpointed state.
        *runtime = Runtime::new(Store::open(Path::new(":memory:")).unwrap()).unwrap();
        *runtime = Runtime::new(Store::open(&path).unwrap()).unwrap();
        assert_eq!(runtime.snapshot.synced_at, "2026-11-04T09:00:00Z");
        assert_eq!(runtime.snapshot.items[0].stage, Stage::Review);
        assert_eq!(runtime.jobs[0].state, "Failed");
    }
    let (_, after_restart) = call(&state, "GET", uri, Value::Null).await;
    assert_eq!(after_restart, committed);
    let (_, current) = call(&state, "GET", "/api/item?id=pr1", Value::Null).await;
    assert_eq!(current["stage"], "Review");
    assert_eq!(current["description"], "New cache-only description");
    {
        let mut runtime = state.runtime.lock().unwrap();
        // Item/background completion advances the cache clock, not history.
        runtime.snapshot.synced_at = "2026-11-04T10:00:00Z".into();
        runtime.snapshot.items[0].merge_status = Some("CLEAN".into());
        let snapshot = runtime.snapshot.clone();
        let jobs = runtime.jobs.clone();
        runtime.store.checkpoint(&snapshot, &jobs).unwrap();
    }
    let (_, cache_only) = call(&state, "GET", uri, Value::Null).await;
    assert_eq!(cache_only, committed);
    {
        let mut runtime = state.runtime.lock().unwrap();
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
    drop(state);
    std::fs::remove_file(path).unwrap();
}

#[tokio::test]
async fn metrics_without_committed_observations_do_not_use_the_cache() {
    let state = state();
    {
        let mut runtime = state.runtime.lock().unwrap();
        runtime.config.repositories = vec!["org/repo".into()];
        runtime.snapshot.synced_at = "2026-11-04T12:00:00Z".into();
        runtime.snapshot.items.push(serde_json::from_value(json!({"id":"pr1","key":"PR1","title":"Cached only","url":"https://example.com","source":"GitHub","kind":"PullRequest","scope":"org/repo","stage":"Review","source_status":"OPEN","people":[],"description":"","updated_at":"","ci":null,"merge_status":null,"raw":{}})).unwrap());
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
    assert_eq!(report["metrics"], json!([]));
    assert_eq!(report["items"], json!([]));
    assert_eq!(report["pull_requests"]["rows"], json!([]));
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
    store.save("demo_mode", &true).unwrap();
    // Even a persisted background setting cannot enable network activity.
    store.save("background_refresh", &true).unwrap();
    store.save("config", &scenario.config).unwrap();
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
        runtime: Arc::new(Mutex::new(runtime)),
        events,
        shutdown: tokio_util::sync::CancellationToken::new(),
    };

    let (status, response) = call(&state, "GET", "/api/state", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(response["settings"]["demo_mode"], true);
    assert_eq!(
        response["data"]["snapshot"]["items"]
            .as_array()
            .unwrap()
            .len(),
        expected_items
    );
    assert!(
        response["data"]["snapshot"]["items"][0]
            .get("description")
            .is_none()
    );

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
        "/api/metrics?start=2026-10-18&end=2026-11-17",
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
    let (status, delivery) = call(&state, "GET", "/api/delivery", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(delivery["repositories"].as_array().unwrap().len(), 3);
    assert_eq!(
        delivery["repositories"][0]["releases"][0]["exposure"],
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
    assert!(state.runtime.lock().unwrap().jobs.is_empty());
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
    assert_eq!(
        state
            .runtime
            .lock()
            .unwrap()
            .store
            .load::<Config>("config")
            .unwrap(),
        draft.config
    );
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
        while state.runtime.lock().unwrap().syncing {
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
        json!({"filter":{"view":"Graph"},"save_view":"Daily"}),
    )
    .await;
    assert_eq!(
        updated["settings"]["preferences"]["views"]["Daily"]["view"],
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
        json!({"filter":{"view":"List"},"save_view":"Daily"}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (_, unchanged) = call(&state, "GET", "/api/state", Value::Null).await;
    assert_eq!(unchanged["data"], initial["data"]);
    assert_eq!(unchanged["delivery"], initial["delivery"]);
    assert_eq!(unchanged["refresh"], initial["refresh"]);
    assert_eq!(unchanged["settings"], updated["settings"]);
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
        let mut runtime = state.runtime.lock().unwrap();
        for (id, stage) in [("selected", "Review"), ("outside", "Done")] {
            runtime.snapshot.items.push(serde_json::from_value(json!({"id":id,"key":id,"title":id,"url":"https://example.com","source":"GitHub","kind":"PullRequest","scope":"org/repo","stage":stage,"source_status":stage,"people":[],"description":"","updated_at":"2026-11-04T00:00:00Z","ci":null,"merge_status":null,"raw":{}})).unwrap());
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
        let mut runtime = state.runtime.lock().unwrap();
        runtime.syncing = true;
        runtime.config = original.clone();
    }
    let (status, _) = call(
        &state,
        "PUT",
        "/api/settings",
        json!({"epoch":1,"revision":0,"draft":{"config":{},"preferences":{}}}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let scope = falcon_sources::Scope {
        source: Source::GitHub,
        scope: "org/old".into(),
    };
    assert!(
        !falcon_sources::Connections::new(&state.runtime.lock().unwrap().config).accepts_work(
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
    state.runtime.lock().unwrap().syncing = false;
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
        let mut runtime = state.runtime.lock().unwrap();
        runtime.config.repositories = vec![scope.scope.clone(), "org/unchanged".into()];
        runtime
            .config
            .release_branches
            .insert(scope.scope.clone(), "old".into());
        runtime.snapshot.items.push(serde_json::from_value(json!({"id":"pr1","key":"org/repo#1","title":"Cached PR","url":"","source":"GitHub","kind":"PullRequest","scope":"org/repo","stage":"Review","source_status":"OPEN","people":[],"description":"","updated_at":"","ci":null,"merge_status":null,"raw":{}})).unwrap());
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
        runtime.snapshot.repositories = vec![repository, sibling];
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
            repository: Some(runtime.snapshot.repositories[0].clone()),
        };
        (job, serde_json::to_value(&runtime.snapshot).unwrap())
    };
    let mut config = state.runtime.lock().unwrap().config.clone();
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
    assert_eq!(saved["data"]["snapshot"]["items"][0]["title"], "Cached PR");
    assert_eq!(
        saved["refresh"]["jobs"][0]["last_success"],
        "2026-11-01T12:00:00Z"
    );
    assert_eq!(saved["refresh"]["jobs"][0]["state"], job_state);
    assert_eq!(saved["delivery"]["revision"], 1);
    {
        let runtime = state.runtime.lock().unwrap();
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
        let persisted_jobs: Vec<crate::sync::SyncJob> = runtime.store.load("sync_jobs").unwrap();
        assert_eq!(persisted_jobs[0].identity, job.identity);
        assert!(persisted_jobs[0].delivery_revoked);
        assert_eq!(persisted_jobs[0].last_success, runtime.jobs[0].last_success);
    }
    let (_, report) = call(&state, "GET", "/api/delivery", Value::Null).await;
    assert_eq!(report["repositories"][0]["upcoming"], Value::Null);
    assert_eq!(report["repositories"][0]["changes"], Value::Null);
    if restore_branch {
        let mut config = state.runtime.lock().unwrap().config.clone();
        config
            .release_branches
            .insert(scope.scope.clone(), "old".into());
        let (status, restored) = call(
            &state,
            "PUT",
            "/api/settings",
            json!({"epoch":1,"revision":1,"draft":{"config":config,"preferences":{}}}),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            restored["data"]["snapshot"]["repositories"][0]["upcoming"]["value"],
            Value::Null
        );
        assert_eq!(restored["refresh"]["jobs"][0]["delivery_revoked"], true);
    }
    {
        let mut runtime = state.runtime.lock().unwrap();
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
            crate::sync::complete_job(&mut runtime, &job, Ok(result), "2026-11-02T12:00:00Z"),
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
            crate::sync::complete_job(
                &mut runtime,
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
        let item: Item = serde_json::from_value(json!({"id":id,"key":"key","title":"Cached","url":"","source":source,"kind":"Ticket","scope":scope_name,"stage":"Review","source_status":"OPEN","people":[],"description":"","updated_at":"","ci":null,"merge_status":null,"raw":{}})).unwrap();
        let identity = Connections::new(&original).get(&scope).unwrap().clone();
        let restore = original.clone();
        {
            let mut runtime = state.runtime.lock().unwrap();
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
            let mut runtime = state.runtime.lock().unwrap();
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
                crate::sync::complete_job(&mut runtime, &job, Ok(result), "late"),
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
        let mut runtime = state.runtime.lock().unwrap();
        assert_eq!(
            crate::sync::complete_job(
                &mut runtime,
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
        let mut runtime = state.runtime.lock().unwrap();
        runtime.config.repositories = (0..200).map(|i| format!("org/repo-{i}")).collect();
        for i in 0..600 {
            runtime.snapshot.items.push(serde_json::from_value(json!({"id":format!("pr-{i}"),"key":format!("PR{i}"),"title":"Work","url":"https://example.com","source":"GitHub","kind":"PullRequest","scope":format!("org/repo-{}", i % 200),"stage":"Review","source_status":"OPEN","people":[],"description":"large source body".repeat(500),"updated_at":"2026-11-01T00:00:00Z","ci":null,"merge_status":null,"raw":{"comments":[{"body":"large comment".repeat(500)}]}})).unwrap());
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
    assert_eq!(result["rows"].as_array().unwrap().len(), 25);
    assert!(result["rows"][0]["item"].get("raw").is_none());
    assert!(result.to_string().len() < 30_000);
    let id = result["rows"][0]["item"]["id"].as_str().unwrap();
    let (status, detail) = call(&state, "GET", &format!("/api/item?id={id}"), Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert!(detail["description"].as_str().unwrap().len() > 5_000);
    let (_, state_response) = call(&state, "GET", "/api/state", Value::Null).await;
    assert!(
        state_response["data"]["snapshot"]["items"][0]
            .get("description")
            .is_none()
    );
    let (_, patch) = call(&state, "PUT", "/api/preferences", json!({"favorite":id})).await;
    assert!(patch.get("data").is_none());
}

#[test]
fn incremental_scope_merge_preserves_other_scopes_and_unchanged_records() {
    let item = |id: &str, scope: &str| -> Item {
        serde_json::from_value(json!({"id":id,"key":id,"title":"Original","url":"https://example.com","source":"Jira","kind":"Ticket","scope":scope,"stage":"Review","source_status":"OPEN","people":[],"description":"","updated_at":"","ci":null,"merge_status":null,"raw":{}})).unwrap()
    };
    let mut snapshot = Snapshot {
        items: vec![item("one", "A"), item("two", "A"), item("other", "B")],
        ..Default::default()
    };
    let scope = falcon_sources::Scope {
        source: Source::Jira,
        scope: "A".into(),
    };
    let mut changed = item("one", "A");
    changed.title = "Updated".into();
    crate::sync::merge(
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
    crate::sync::merge(
        &mut snapshot,
        &scope,
        falcon_sources::ScopeResult {
            github: None,
            items: vec![],
            repository: None,
            incremental: false,
        },
    );
    assert_eq!(snapshot.items.len(), 1);
    assert_eq!(snapshot.items[0].id, "other");
}

#[tokio::test]
async fn item_refresh_failure_retains_cache_and_scope_cursor() {
    let state = state();
    let id = "jira:https://example.com:ENG-1";
    {
        let mut runtime = state.runtime.lock().unwrap();
        runtime.config.jira = Some(JiraConfig {
            base_url: "https://example.com".into(),
            projects: vec!["ENG".into()],
            email_env: "FALCON_TEST_MISSING_ITEM_EMAIL".into(),
            token_env: "FALCON_TEST_MISSING_ITEM_TOKEN".into(),
        });
        runtime.snapshot.items.push(serde_json::from_value(json!({"id":id,"key":"ENG-1","title":"Cached","url":"https://example.com","source":"Jira","kind":"Ticket","scope":"ENG","stage":"Review","source_status":"OPEN","people":[],"description":"Retained","updated_at":"","ci":null,"merge_status":null,"raw":{}})).unwrap());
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
        while state.runtime.lock().unwrap().syncing {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let runtime = state.runtime.lock().unwrap();
    assert_eq!(runtime.snapshot.items[0].description, "Retained");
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
    let saved: Vec<crate::sync::SyncJob> = runtime.store.load("sync_jobs").unwrap();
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
        let runtime = state.runtime.lock().unwrap();
        assert_eq!(
            runtime.store.load::<bool>("background_refresh").unwrap(),
            enabled
        );
        assert_eq!(runtime.settings_revision, 0);
    }
}
