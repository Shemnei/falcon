use falcon_core::{delivery, model::*, security};

fn fresh<T: Default>(value: T) -> Evidence<T> {
    let mut evidence = Evidence::default();
    evidence.apply(ComponentOutcome::Fresh(value), "first");
    evidence
}

fn repository() -> Repository {
    Repository {
        name: "org/repo".into(),
        releases: fresh(vec![Release {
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
        }]),
        advisories: fresh(vec![Advisory {
            id: "GHSA-test".into(),
            package: "pkg".into(),
            ecosystem: "npm".into(),
            vulnerable_range: "<2.0.0".into(),
            patched_version: None,
            severity: "high".into(),
            state: "open".into(),
            url: "".into(),
        }]),
        deployments: fresh(vec![Deployment {
            ancestors: vec![],
            observed_success: true,
            id: Some(1),
            environment: "prod".into(),
            sha: "old-sha".into(),
            reference: "v1".into(),
            state: "success".into(),
            created_at: "first".into(),
            url: "".into(),
        }]),
        ..Default::default()
    }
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
    let consumer = repository().releases.value.remove(0);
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
