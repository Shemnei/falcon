use falcon_core::{delivery, model::*, security};

fn fresh<T: Default>(value: T) -> Evidence<T> {
    let mut evidence = Evidence::default();
    evidence.apply(ComponentOutcome::Fresh(value), "first");
    evidence
}

fn repository() -> Repository {
    Repository {
        name: "org/repo".into(),
        releases: fresh(
            vec![Release {
                tag: "v1".into(),
                inventory: fresh(Inventory {
                    commit: "old-sha".into(),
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
            }]
            .into(),
        ),
        advisories: fresh(
            vec![Advisory {
                id: "GHSA-test".into(),
                package: "pkg".into(),
                ecosystem: "npm".into(),
                vulnerable_range: "<2.0.0".into(),
                patched_version: None,
                severity: "high".into(),
                state: "open".into(),
                url: "".into(),
            }]
            .into(),
        ),
        deployments: fresh(
            vec![Deployment {
                ancestors: vec![],
                observed_success: true,
                id: Some(1),
                environment: "prod".into(),
                sha: "old-sha".into(),
                reference: "v1".into(),
                state: "success".into(),
                created_at: "first".into(),
                url: "".into(),
            }]
            .into(),
        ),
        ..Default::default()
    }
}

#[test]
fn release_needs_positive_current_head_coverage_to_clear() {
    use falcon_core::{
        dependencies::Index,
        query::{WorkIndex, pr_state},
    };
    use serde_json::json;
    let mut repo = repository();
    repo.advisories = fresh(Default::default());
    repo.upcoming = fresh(Some(Release {
        tag: "main".into(),
        resolved_commit: fresh(ResolvedCommit {
            sha: "candidate".into(),
            ..Default::default()
        }),
        inventory: fresh(Default::default()),
        pull_requests: fresh(vec!["p".into()]),
        ..Default::default()
    }));
    for (status, expected) in [
        ("SUCCESS", Ci::Passed),
        ("FAILURE", Ci::Failed),
        ("IN_PROGRESS", Ci::Pending),
        ("CANCELLED", Ci::Cancelled),
        ("SKIPPED", Ci::Skipped),
        ("NEUTRAL", Ci::Skipped),
        ("", Ci::Empty),
        ("partial", Ci::Incomplete),
        ("wrong-head", Ci::Incomplete),
        ("error", Ci::Unavailable),
    ] {
        let mut item:Item=serde_json::from_value(json!({
            "id":"p","key":"p","title":"PR","url":"","source":"GitHub","kind":"PullRequest","scope":"org/repo","stage":"Review","source_status":"OPEN","people":[],"description":"","updated_at":"",
            "raw":{"headRefOid":"B"},"checks":{"sha":if status=="wrong-head" {"A"} else {"B"},"complete":status!="partial","merge_status":"CLEAN","rows":[]}
        })).unwrap();
        if status == "error" {
            item.raw["githubDetailError"] = json!("failed");
        }
        if !status.is_empty() {
            item.checks.as_mut().unwrap().rows.push(Check {
                source: CheckSource::CheckRun,
                name: "unit".into(),
                status: status.into(),
                url: None,
            });
        }
        assert_eq!(item.ci(), Some(expected));
        assert_eq!(pr_state(&item) == "Ready to merge", expected == Ci::Passed);
        let snapshot = Snapshot {
            items: vec![item].into(),
            repositories: vec![repo.clone()].into(),
            ..Default::default()
        };
        let work = WorkIndex::new(&snapshot);
        let row = delivery::reports::Row::from_release(
            &repo,
            &Index::construct(&snapshot, &work, false),
            &work,
            None,
        );
        match expected {
            Ci::Passed => assert_eq!(row.status, "Clear", "{:?}", row.gaps),
            Ci::Failed => {
                assert_eq!(row.status, "Checks failed");
                assert_eq!(row.checks, ["p"]);
            }
            _ => {
                assert_eq!(row.status, "Unknown");
                assert_eq!(row.gaps, [format!("CI for p: {}", expected.dimension())]);
            }
        }
    }
}

#[test]
fn release_pages_share_retained_inventory_even_when_a_new_tag_changes_order() {
    let mut repo = repository();
    let before = repo.clone();
    let page = |tag: &str| RepositoryObservation {
        releases: ComponentOutcome::Fresh(vec![ReleaseObservation {
            tag: tag.into(),
            published_at: "2026-11-17".into(),
            ..Default::default()
        }]),
        merge_releases: true,
        ..Default::default()
    };
    repo.observe(page("v3"), "second");
    repo.observe(page("v2"), "third");
    assert_eq!(
        repo.releases
            .value
            .iter()
            .map(|r| r.tag.as_str())
            .collect::<Vec<_>>(),
        ["v2", "v3", "v1"]
    );
    assert!(std::sync::Arc::ptr_eq(
        before.releases.value.handle(0),
        repo.releases.value.handle(2)
    ));
    repo.releases.value[2].inventory.value.dependencies.clear();
    assert_eq!(
        before.releases.value[0].inventory.value.dependencies.len(),
        1
    );
    assert!(
        repo.deployments
            .value
            .shared_with(&before.deployments.value)
    );
}

#[test]
fn release_details_do_not_refresh_discovery_or_restore_a_deleted_tag() {
    let mut repo = repository();
    repo.observe(
        RepositoryObservation {
            releases: ComponentOutcome::Failed("list timeout".into()),
            ..Default::default()
        },
        "second",
    );
    let status = repo.releases.status.clone();
    let detail = |inventory| RepositoryObservation {
        release_detail: Some(ReleaseObservation {
            tag: "v1".into(),
            inventory,
            ..Default::default()
        }),
        ..Default::default()
    };
    let failed = detail(ComponentOutcome::Failed("tree timeout".into()));
    assert_eq!(failed.errors(), ["v1 inventory: tree timeout"]);
    repo.observe(failed, "third");
    assert_eq!(repo.releases.status, status);
    assert_eq!(repo.releases.value[0].inventory.value.commit, "old-sha");
    let success = detail(ComponentOutcome::Fresh(Inventory::default()));
    assert!(success.errors().is_empty());
    repo.observe(success.clone(), "fourth");
    assert_eq!(repo.releases.status, status);
    assert_eq!(
        repo.releases.value[0].inventory.status.last_success(),
        Some("fourth")
    );
    repo.retain_releases(&Default::default());
    repo.observe(success, "late");
    assert!(repo.releases.value.is_empty());
}

#[test]
fn release_discovery_and_reconciliation_invalidate_only_affected_comparisons() {
    let mut repo = repository();
    let tag = |name: &str| ReleaseObservation {
        tag: name.into(),
        published_at: name.into(),
        ..Default::default()
    };
    let page = |name: &str| RepositoryObservation {
        releases: ComponentOutcome::Fresh(vec![tag(name)]),
        merge_releases: true,
        ..Default::default()
    };
    repo.observe(page("v3"), "first");
    repo.releases.value[0].pull_requests = fresh(vec!["between-v1-v3".into()]);
    repo.upcoming = fresh(Some(Release {
        tag: "main".into(),
        inventory: fresh(Inventory::default()),
        pull_requests: fresh(vec!["after-v3".into()]),
        ..Default::default()
    }));
    let previous = repo.clone();
    repo.observe(page("v3"), "unchanged");
    assert!(std::sync::Arc::ptr_eq(
        previous.releases.value.handle(0),
        repo.releases.value.handle(0)
    ));
    repo.observe(page("v2"), "insert");
    assert_eq!(repo.releases.value[0].pull_requests, Evidence::default());
    assert_eq!(repo.upcoming, previous.upcoming);
    repo.releases.value[0].pull_requests = fresh(vec!["between-v2-v3".into()]);
    repo.retain_releases(&["v3", "v1"].into());
    assert_eq!(repo.releases.value[0].pull_requests, Evidence::default());
    assert_eq!(repo.upcoming, previous.upcoming);
    repo.retain_releases(&["v1"].into());
    let candidate = repo.upcoming.value.as_ref().unwrap();
    assert_eq!(candidate.pull_requests, Evidence::default());
    assert!(candidate.inventory.status.is_fresh());
    assert_eq!(
        previous.upcoming.value.unwrap().pull_requests.value,
        ["after-v3"]
    );
}

#[test]
fn failed_components_preserve_values_and_last_success_but_successful_empty_clears() {
    let mut repo = repository();
    for time in ["second", "third"] {
        repo.observe(
            RepositoryObservation {
                releases: ComponentOutcome::Failed("release timeout".into()),
                advisories: ComponentOutcome::Failed("forbidden".into()),
                deployments: ComponentOutcome::Failed("deployment timeout".into()),
                ..Default::default()
            },
            time,
        );
        assert_eq!(repo.releases.value[0].tag, "v1");
        assert_eq!(repo.advisories.value[0].id, "GHSA-test");
        assert_eq!(repo.deployments.value[0].state, "success");
        for status in [
            &repo.releases.status,
            &repo.advisories.status,
            &repo.deployments.status,
        ] {
            assert!(!status.is_fresh());
            assert_eq!(status.last_success(), Some("first"));
        }
    }
    repo.observe(
        RepositoryObservation {
            releases: ComponentOutcome::Fresh(vec![]),
            advisories: ComponentOutcome::Fresh(vec![]),
            deployments: ComponentOutcome::Fresh(vec![]),
            ..Default::default()
        },
        "fourth",
    );
    assert!(
        repo.releases.value.is_empty()
            && repo.advisories.value.is_empty()
            && repo.deployments.value.is_empty()
    );
    assert!(
        repo.releases.status.is_fresh()
            && repo.advisories.status.is_fresh()
            && repo.deployments.status.is_fresh()
    );
}

#[test]
fn independent_outcomes_and_not_requested_preserve_component_lifecycle() {
    let mut repo = repository();
    repo.upcoming = fresh(Some(repo.releases.value[0].clone()));
    repo.observe(
        RepositoryObservation {
            advisories: ComponentOutcome::Failed("forbidden".into()),
            deployments: ComponentOutcome::Fresh(vec![]),
            ..Default::default()
        },
        "second",
    );
    assert_eq!(repo.advisories.value.len(), 1);
    assert!(!repo.advisories.status.is_fresh());
    assert!(repo.deployments.value.is_empty() && repo.deployments.status.is_fresh());
    assert_eq!(repo.releases.status.last_success(), Some("first"));
    assert_eq!(repo.errors(), vec!["advisories: forbidden"]);
    assert_eq!(repo.upcoming.status.last_success(), Some("first"));
    repo.observe(
        RepositoryObservation {
            upcoming: ComponentOutcome::Failed("branch unavailable".into()),
            ..Default::default()
        },
        "third",
    );
    assert!(repo.upcoming.value.is_some());
    repo.observe(
        RepositoryObservation {
            upcoming: ComponentOutcome::Fresh(None),
            ..Default::default()
        },
        "fourth",
    );
    assert!(repo.upcoming.value.is_none() && repo.upcoming.status.is_fresh());
}

#[test]
fn internal_ownership_requires_fresh_consumer_owner_collection_and_owner_inventory() {
    let mut owner = repository();
    owner.releases.value[0].inventory.value.packages = vec![Package {
        ecosystem: "npm".into(),
        name: "pkg".into(),
        version: None,
        evidence: "package.json".into(),
    }];
    let consumer = repository().releases.value[0].clone();
    assert_eq!(
        delivery::internal_dependencies(&consumer, &[owner.clone()]).len(),
        1
    );
    let mut stale_consumer = consumer.clone();
    stale_consumer
        .inventory
        .apply(ComponentOutcome::Failed("timeout".into()), "second");
    assert!(delivery::internal_dependencies(&stale_consumer, &[owner.clone()]).is_empty());
    let mut stale_collection = owner.clone();
    stale_collection
        .releases
        .apply(ComponentOutcome::Failed("timeout".into()), "second");
    assert!(delivery::internal_dependencies(&consumer, &[stale_collection]).is_empty());
    owner.releases.value[0]
        .inventory
        .apply(ComponentOutcome::Failed("timeout".into()), "second");
    assert!(delivery::internal_dependencies(&consumer, &[owner]).is_empty());
}

#[test]
fn inventory_failure_retains_commit_provenance_and_never_claims_unaffected_or_no_changes() {
    let mut repo = repository();
    let advisory = repo.advisories.value[0].clone();
    let before = repo.releases.value[0].clone();
    assert_eq!(
        security::exposure(&before, &advisory),
        security::Exposure::Unaffected
    );
    repo.observe(
        RepositoryObservation {
            releases: ComponentOutcome::Fresh(vec![ReleaseObservation {
                tag: "v1".into(),
                inventory: ComponentOutcome::Failed("new commit blob unavailable".into()),
                ..Default::default()
            }]),
            ..Default::default()
        },
        "second",
    );
    let after = &repo.releases.value[0];
    assert_eq!(after.inventory.value.commit, "old-sha");
    assert_eq!(after.inventory.value.dependencies.len(), 1);
    assert!(!after.inventory.status.is_fresh());
    assert_eq!(
        security::exposure(after, &advisory),
        security::Exposure::Unknown
    );
    assert!(delivery::dependency_changes(&before, after).is_none());
    repo.observe(
        RepositoryObservation {
            releases: ComponentOutcome::Fresh(vec![ReleaseObservation {
                tag: "v1".into(),
                inventory: ComponentOutcome::Fresh(Inventory {
                    commit: "new-sha".into(),
                    ..Default::default()
                }),
                ..Default::default()
            }]),
            ..Default::default()
        },
        "third",
    );
    let after = &repo.releases.value[0];
    assert!(after.inventory.value.dependencies.is_empty());
    assert_eq!(after.inventory.value.commit, "new-sha");
    assert!(after.inventory.status.is_fresh());
}

#[test]
fn first_failure_is_explicit_without_fabricated_success_and_survives_serialization() {
    let mut repo = Repository::default();
    repo.observe(
        RepositoryObservation {
            advisories: ComponentOutcome::Failed("forbidden".into()),
            releases: ComponentOutcome::Fresh(vec![ReleaseObservation {
                tag: "v1".into(),
                inventory: ComponentOutcome::Failed("tree timeout".into()),
                ..Default::default()
            }]),
            ..Default::default()
        },
        "first",
    );
    let restored: Repository =
        serde_json::from_value(serde_json::to_value(&repo).unwrap()).unwrap();
    assert!(matches!(
        restored.advisories.status,
        EvidenceState::Failed {
            last_success: None,
            ..
        }
    ));
    assert!(matches!(
        restored.deployments.status,
        EvidenceState::NotFetched
    ));
    assert!(matches!(
        restored.releases.value[0].inventory.status,
        EvidenceState::Failed {
            last_success: None,
            ..
        }
    ));
    assert_eq!(
        restored.errors(),
        vec!["advisories: forbidden", "v1 inventory: tree timeout"]
    );
}

#[test]
fn included_work_failure_is_retained_and_successful_empty_comparison_clears_it() {
    let mut repo = repository();
    repo.releases.value[0].pull_requests = fresh(vec!["github:org/repo#1".into()]);
    repo.observe(
        RepositoryObservation {
            releases: ComponentOutcome::Fresh(vec![ReleaseObservation {
                tag: "v1".into(),
                pull_requests: ComponentOutcome::Failed("comparison timeout".into()),
                ..Default::default()
            }]),
            ..Default::default()
        },
        "second",
    );
    assert_eq!(
        repo.releases.value[0].pull_requests.value,
        vec!["github:org/repo#1"]
    );
    assert!(!repo.releases.value[0].pull_requests.status.is_fresh());
    repo.observe(
        RepositoryObservation {
            releases: ComponentOutcome::Fresh(vec![ReleaseObservation {
                tag: "v1".into(),
                pull_requests: ComponentOutcome::Fresh(vec![]),
                ..Default::default()
            }]),
            ..Default::default()
        },
        "third",
    );
    assert!(repo.releases.value[0].pull_requests.value.is_empty());
    assert!(repo.releases.value[0].pull_requests.status.is_fresh());
}
