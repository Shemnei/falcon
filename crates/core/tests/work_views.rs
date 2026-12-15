use falcon_core::{model::*, query};

fn item(id: &str, kind: Kind, stage: Stage, person: &str) -> Item {
    Item {
        id: id.into(),
        key: id.into(),
        title: id.into(),
        url: String::new(),
        source: if kind == Kind::Ticket {
            Source::Linear
        } else {
            Source::GitHub
        },
        kind,
        scope: "included".into(),
        stage,
        source_status: if stage == Stage::Done {
            "CLOSED"
        } else {
            "OPEN"
        }
        .into(),
        people: vec![person.into()],
        description: String::new(),
        updated_at: "2026-11-04T10:00:00Z".into(),
        checks: None,
        raw: serde_json::Value::Null,
    }
}

#[test]
fn scoped_history_remaps_compacted_slots_and_rechecks_moved_identities() {
    let draft = falcon_core::settings::SettingsDraft {
        config: Config {
            repositories: vec!["included".into()],
            ..Default::default()
        },
        preferences: Preferences::default(),
    };
    let mut snapshot = Snapshot::default();
    for n in 0..520 {
        let mut pr = item(&n.to_string(), Kind::PullRequest, Stage::Review, "alex");
        if n % 2 == 0 {
            pr.scope = "removed".into();
        }
        snapshot.items.push(pr);
    }
    for name in ["removed", "included"] {
        snapshot.repositories.push(Repository {
            name: name.into(),
            ..Default::default()
        });
    }
    for from in ["0", "1"] {
        snapshot.edges.push(Edge {
            from: from.into(),
            to: "3".into(),
            relation: Relation::DependsOn,
            evidence: "description".into(),
            condition: None,
        });
    }
    let mut history = Vec::new();
    for n in 0..4 {
        match n {
            1 => {
                snapshot.items[518].title = "hidden".into();
                snapshot.items[519].title = "changed".into();
                snapshot.repositories[1].notes.push("new".into());
            }
            2 => {
                snapshot.items[0].scope = "included".into();
                snapshot.items[1].scope = "removed".into();
                snapshot.items[3].id = "new-id".into();
            }
            3 => {
                snapshot.items[3].stage = Stage::Done;
                snapshot.items[1].title = "still hidden".into();
            }
            _ => (),
        }
        history.push(Observation {
            observed_at: chrono::DateTime::from_timestamp(n, 0).unwrap(),
            snapshot: snapshot.clone(),
        });
    }
    let expected: Vec<_> = history
        .iter()
        .map(|o| serde_json::to_value(draft.scoped_snapshot(&o.snapshot)).unwrap())
        .collect();
    draft.scope_history(&mut history);
    for (sample, expected) in history.iter().zip(expected) {
        assert_eq!(serde_json::to_value(&sample.snapshot).unwrap(), expected);
    }
    assert_eq!(
        history[1]
            .snapshot
            .items
            .changes(&history[0].snapshot.items)
            .collect::<Vec<_>>(),
        [259]
    );
    assert_eq!(
        history[3]
            .snapshot
            .items
            .changes(&history[2].snapshot.items)
            .collect::<Vec<_>>(),
        [1]
    );
}

#[test]
fn rebased_work_keeps_pinned_results_and_rechecks_order_and_blockers() {
    let mut snapshot = Snapshot {
        items: [
            item("a", Kind::PullRequest, Stage::Review, "alice"),
            item("b", Kind::PullRequest, Stage::Review, "alice"),
        ]
        .into(),
        edges: [Edge {
            from: "a".into(),
            to: "b".into(),
            relation: Relation::DependsOn,
            evidence: "description".into(),
            condition: None,
        }]
        .into(),
        ..Default::default()
    };
    let config = Config::default();
    let mut prefs = Preferences::default();
    prefs.filter.include_done = true;
    let old = query::WorkIndex::new(&snapshot);
    assert_eq!(old.page(&config, &prefs, None, None, 0, 1).2[0].id, "a");
    assert_eq!(old.blockers("a").len(), 1);
    snapshot.items[1].updated_at = "2026-11-05T00:00:00Z".into();
    snapshot.items[1].stage = Stage::Done;
    let next = old.rebase(&snapshot).unwrap();
    assert_eq!(next.page(&config, &prefs, None, None, 0, 1).2[0].id, "b");
    assert!(next.blockers("a").is_empty());
    assert_eq!(old.blockers("a").len(), 1);
    snapshot.items[1].scope = "moved".into();
    assert!(next.rebase(&snapshot).is_none());
}

#[test]
fn legacy_checks_without_a_commit_binding_cannot_establish_readiness() {
    use serde_json::json;
    let mut record =
        serde_json::to_value(item("pr", Kind::PullRequest, Stage::Review, "alice")).unwrap();
    record.as_object_mut().unwrap().remove("checks");
    record["ci"] = json!("Passed");
    record["merge_status"] = json!("CLEAN");
    record["raw"] = json!({"headRefOid":"new", "statusCheckRollup":[{"conclusion":"SUCCESS"}], "statusContexts":[{"state":"FAILURE"}], "mergeStateStatus":"CLEAN", "comments":[{}]});
    let pr: Item = serde_json::from_value(record).unwrap();
    assert_eq!(pr.raw, json!({"headRefOid":"new","comments":[{}]}));
    assert_eq!(pr.ci(), Some(Ci::Incomplete));
    assert!(pr.merge_status().is_none());
    assert_eq!(query::pr_state(&pr), "In review");
}

#[test]
fn unmapped_login_does_not_inherit_a_same_named_profiles_activity() {
    let config = Config {
        users: vec![Developer {
            name: "guest".into(),
            github: vec!["OTHER".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let identities = falcon_core::identity::Identities::new(&config);
    assert_eq!(identities.contributors("other", "guest", ""), ["guest"]);
    assert!(identities.contributors("Guest", "guest", "").is_empty());
    assert_eq!(identities.contributors("Guest", "", ""), ["@guest"]);
    assert_eq!(identities.contributors("Guest", "", "@guest"), ["@guest"]);
}

#[test]
fn identity_filter_follows_linked_work_without_duplicate_cards() {
    let snapshot = Snapshot {
        items: vec![
            item("ticket", Kind::Ticket, Stage::InProgress, "linear-id"),
            item("pr", Kind::PullRequest, Stage::Review, "alice"),
        ]
        .into(),
        edges: vec![Edge {
            condition: None,
            from: "pr".into(),
            to: "ticket".into(),
            relation: Relation::Implements,
            evidence: "description".into(),
        }]
        .into(),
        ..Default::default()
    };
    let config = Config {
        users: vec![Developer {
            name: "Alice".into(),
            github: vec!["alice".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut preferences = Preferences::default();
    preferences.filter.tickets_first = true;
    preferences.filter.developer = Some("Alice".into());
    let index = query::WorkIndex::new(&snapshot);
    let items = query::visible(&index, &config, &preferences, None);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].id, "ticket");
    preferences.filter.tickets_first = false;
    assert_eq!(
        query::visible(&index, &config, &preferences, None)[0].id,
        "pr"
    );
}

#[test]
fn closed_unmerged_pr_does_not_satisfy_merge_order() {
    let mut snapshot = Snapshot {
        items: vec![
            item("first", Kind::PullRequest, Stage::Done, "alice"),
            item("second", Kind::PullRequest, Stage::Review, "alice"),
        ]
        .into(),
        edges: vec![Edge {
            condition: Some("@merged".into()),
            from: "second".into(),
            to: "first".into(),
            relation: Relation::DependsOn,
            evidence: "description".into(),
        }]
        .into(),
        ..Default::default()
    };
    assert_eq!(query::WorkIndex::new(&snapshot).blockers("second").len(), 1);
    snapshot.items[0].source_status = "MERGED".into();
    assert!(
        query::WorkIndex::new(&snapshot)
            .blockers("second")
            .is_empty()
    );
}

#[test]
fn merge_and_deployment_milestones_use_distinct_evidence() {
    let mut pr = item("first", Kind::PullRequest, Stage::Done, "alice");
    pr.raw = serde_json::json!({"baseRefName":"release", "defaultBranch":"main", "mergeCommit":{"oid":"merged"}});
    let mut snapshot = Snapshot {
        items: vec![pr].into(),
        edges: [
            "@merged",
            "@merged(default)",
            "@deployed(prod)",
            "@deployed(stage)",
            "@typo",
        ]
        .map(|s| Edge {
            condition: Some(s.into()),
            from: "next".into(),
            to: "first".into(),
            relation: Relation::DependsOn,
            evidence: String::new(),
        })
        .into(),
        ..Default::default()
    };
    let blocked = |snapshot: &Snapshot| {
        query::WorkIndex::new(snapshot)
            .blockers("next")
            .into_iter()
            .map(|e| e.condition.clone().unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(blocked(&snapshot).len(), 5);
    snapshot.items[0].source_status = "MERGED".into();
    assert_eq!(blocked(&snapshot).len(), 4);
    snapshot.items[0].raw["baseRefName"] = "main".into();
    let mut repo = Repository {
        name: "included".into(),
        ..Default::default()
    };
    repo.deployments.value.push(Deployment {
        environment: "Prod".into(),
        ancestors: vec!["merged".into()],
        observed_success: false,
        state: "failure".into(),
        sha: "later".into(),
        id: None,
        reference: String::new(),
        created_at: String::new(),
        url: String::new(),
    });
    snapshot.repositories.push(repo);
    assert_eq!(
        blocked(&snapshot),
        ["@deployed(prod)", "@deployed(stage)", "@typo"]
    );
    snapshot.repositories[0].deployments.value[0].observed_success = true;
    // A cached attempt alone does not establish a fresh environment condition.
    assert_eq!(blocked(&snapshot).len(), 3);
    snapshot.repositories[0].deployments.status = EvidenceState::Failed {
        error: "timeout".into(),
        last_success: Some("2026-12-09".into()),
    };
    assert_eq!(blocked(&snapshot).len(), 3);
    snapshot.repositories[0].deployments.status = EvidenceState::Fresh {
        observed_at: "2026-12-10".into(),
    };
    assert_eq!(blocked(&snapshot), ["@deployed(stage)", "@typo"]);
    let next = item("next", Kind::Ticket, Stage::Ready, "bob");
    let evidence = serde_json::json!(query::work_evidence(
        &query::WorkIndex::new(&snapshot),
        &next
    ));
    let results = &evidence["requirements"];
    assert_eq!(results[2]["condition"], "@deployed(prod)");
    assert_eq!(results[2]["status"], "Satisfied");
    assert_eq!(results[3]["condition"], "@deployed(stage)");
    assert_eq!(results[3]["status"], "Blocked");
    assert_eq!(results[4]["status"], "Unknown");
    let deployments = &mut snapshot.repositories[0].deployments.value;
    deployments[0].created_at = "2026-12-08T10:00:00Z".into();
    let mut rollback = deployments[0].clone();
    rollback.ancestors.clear();
    rollback.sha = "before-merge".into();
    rollback.created_at = "2026-12-09T10:00:00Z".into();
    let delivery = |s: &Snapshot| serde_json::json!(query::pr_delivery(s, &s.items[0]));
    assert_eq!(delivery(&snapshot)["environments"][0][2], true);
    snapshot.repositories[0].deployments.value.push(rollback);
    assert_eq!(
        delivery(&snapshot)["environments"][0],
        serde_json::json!(["Prod", "2026-12-08T10:00:00Z", false])
    );
    snapshot.repositories[0].name = "other".into();
    assert_eq!(blocked(&snapshot).len(), 3);
}

#[test]
fn ticket_and_pr_only_claim_fresh_release_membership() {
    let mut pr = item("pr", Kind::PullRequest, Stage::Done, "alice");
    pr.source_status = "MERGED".into();
    let mut repo = Repository {
        name: pr.scope.clone(),
        ..Default::default()
    };
    let mut release = Release {
        tag: "v1".into(),
        ..Default::default()
    };
    release
        .pull_requests
        .apply(ComponentOutcome::Fresh(vec![pr.id.clone()]), "now");
    repo.releases
        .apply(ComponentOutcome::Fresh([release.clone()].into()), "now");
    release.tag = "main".into();
    repo.upcoming
        .apply(ComponentOutcome::Fresh(Some(release)), "now");
    let mut snapshot = Snapshot {
        items: vec![pr, item("ticket", Kind::Ticket, Stage::Done, "bob")].into(),
        edges: vec![Edge {
            from: "pr".into(),
            to: "ticket".into(),
            relation: Relation::Implements,
            condition: None,
            evidence: "description".into(),
        }]
        .into(),
        repositories: vec![repo].into(),
        ..Default::default()
    };
    let delivery = |s: &Snapshot| {
        let ticket =
            serde_json::json!(query::work_evidence(&query::WorkIndex::new(s), &s.items[1]));
        let pr = serde_json::json!(query::pr_delivery(s, &s.items[0]));
        assert_eq!(ticket["implementations"]["pr"], pr);
        pr
    };
    let fresh = delivery(&snapshot);
    assert_eq!(fresh["releases"], serde_json::json!(["v1"]));
    assert_eq!(fresh["candidate"], "main");
    let candidate = |s: &Snapshot| {
        let graph = falcon_core::dependencies::Index::build(s);
        let row = falcon_core::delivery::reports::Row::from_release(
            &s.repositories[0],
            &graph,
            &query::WorkIndex::new(s),
            None,
        );
        let includes = graph
            .links(&row.id)
            .any(|e| e.relation == "Includes" && e.to == "pr");
        (row, includes)
    };
    let (row, includes) = candidate(&snapshot);
    assert!(includes && row.tickets.contains("ticket"));
    snapshot.repositories[0].observe(
        RepositoryObservation {
            releases: ComponentOutcome::Failed("list timeout".into()),
            ..Default::default()
        },
        "timeout",
    );
    let stale = delivery(&snapshot);
    assert!(stale["candidate"].is_null());
    assert_eq!(stale["candidate_status"]["error"], "list timeout");
    let (row, includes) = candidate(&snapshot);
    assert!(!includes && row.prs.is_none() && row.tickets.is_empty());
    snapshot.repositories[0].observe(
        RepositoryObservation {
            releases: ComponentOutcome::Fresh(vec![ReleaseObservation {
                tag: "v1".into(),
                ..Default::default()
            }]),
            merge_releases: true,
            ..Default::default()
        },
        "recovered",
    );
    assert_eq!(delivery(&snapshot)["candidate"], "main");
    assert!(candidate(&snapshot).1);
    let repo = &mut snapshot.repositories[0];
    repo.releases.value[0].pull_requests.apply(
        ComponentOutcome::Failed("comparison failed".into()),
        "later",
    );
    repo.upcoming
        .apply(ComponentOutcome::Failed("branch failed".into()), "later");
    let stale = delivery(&snapshot);
    assert_eq!(stale["releases"], serde_json::json!([]));
    assert_eq!(stale["incomplete_releases"], serde_json::json!(["v1"]));
    assert!(stale["candidate"].is_null());
    assert_eq!(stale["candidate_status"]["error"], "branch failed");
}

#[test]
fn active_pr_is_visible_when_parent_ticket_is_done() {
    let snapshot = Snapshot {
        items: vec![
            item("ticket", Kind::Ticket, Stage::Done, "person"),
            item("pr", Kind::PullRequest, Stage::Review, "alice"),
        ]
        .into(),
        edges: vec![Edge {
            condition: None,
            from: "pr".into(),
            to: "ticket".into(),
            relation: Relation::Implements,
            evidence: String::new(),
        }]
        .into(),
        ..Default::default()
    };
    let mut preferences = Preferences::default();
    preferences.filter.tickets_first = true;
    let config = Config::default();
    let index = query::WorkIndex::new(&snapshot);
    let items = query::visible(&index, &config, &preferences, None);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].id, "pr");
}

#[test]
fn hierarchy_membership_does_not_hide_work_behind_an_out_of_scope_parent() {
    let snapshot = Snapshot {
        items: vec![
            item("ticket", Kind::Ticket, Stage::InProgress, "person"),
            item("pr", Kind::PullRequest, Stage::Review, "alice"),
            item("done", Kind::PullRequest, Stage::Done, "alice"),
        ]
        .into(),
        edges: vec![
            Edge {
                condition: None,
                from: "pr".into(),
                to: "ticket".into(),
                relation: Relation::Implements,
                evidence: String::new(),
            },
            Edge {
                condition: None,
                from: "ticket".into(),
                to: "done".into(),
                relation: Relation::DependsOn,
                evidence: String::new(),
            },
        ]
        .into(),
        ..Default::default()
    };
    let config = Config::default();
    let mut preferences = Preferences::default();
    let only_ticket = std::collections::BTreeSet::from(["ticket".to_string()]);
    let index = query::WorkIndex::new(&snapshot);
    let visible = query::visible(
        &index,
        &config,
        &preferences,
        Some(query::Selection::Ids(&only_ticket)),
    );
    assert_eq!(
        visible
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        vec!["ticket"]
    );
    assert!(
        query::WorkIndex::new(&snapshot)
            .blockers("ticket")
            .is_empty()
    );
    preferences.filter.tickets_first = true;
    let only_pr = std::collections::BTreeSet::from(["pr".to_string()]);
    assert_eq!(
        query::visible(
            &index,
            &config,
            &preferences,
            Some(query::Selection::Ids(&only_pr))
        )[0]
        .id,
        "pr"
    );
    let no_items = std::collections::BTreeSet::new();
    assert!(
        query::visible(
            &index,
            &config,
            &preferences,
            Some(query::Selection::Ids(&no_items))
        )
        .is_empty()
    );
}
