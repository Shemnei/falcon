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
        ci: None,
        merge_status: None,
        raw: serde_json::Value::Null,
    }
}

#[test]
fn identity_filter_follows_linked_work_without_duplicate_cards() {
    let snapshot = Snapshot {
        items: vec![
            item("ticket", Kind::Ticket, Stage::InProgress, "linear-id"),
            item("pr", Kind::PullRequest, Stage::Review, "alice"),
        ],
        edges: vec![Edge {
            condition: None,
            from: "pr".into(),
            to: "ticket".into(),
            relation: Relation::Implements,
            evidence: "description".into(),
        }],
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
    let items = query::visible(&snapshot, &config, &preferences, None);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].id, "ticket");
    preferences.filter.tickets_first = false;
    assert_eq!(
        query::visible(&snapshot, &config, &preferences, None)[0].id,
        "pr"
    );
}

#[test]
fn closed_unmerged_pr_does_not_satisfy_merge_order() {
    let mut snapshot = Snapshot {
        items: vec![
            item("first", Kind::PullRequest, Stage::Done, "alice"),
            item("second", Kind::PullRequest, Stage::Review, "alice"),
        ],
        edges: vec![Edge {
            condition: Some("@merged".into()),
            from: "second".into(),
            to: "first".into(),
            relation: Relation::DependsOn,
            evidence: "description".into(),
        }],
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
        items: vec![pr],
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
    assert_eq!(blocked(&snapshot), ["@deployed(stage)", "@typo"]);
    snapshot.repositories[0].deployments.status = EvidenceState::Fresh {
        observed_at: "2026-12-10".into(),
    };
    let deployments = &mut snapshot.repositories[0].deployments.value;
    deployments[0].created_at = "2026-12-08T10:00:00Z".into();
    let mut rollback = deployments[0].clone();
    rollback.ancestors.clear();
    rollback.sha = "before-merge".into();
    rollback.created_at = "2026-12-09T10:00:00Z".into();
    let delivery = |s: &Snapshot| serde_json::json!(query::pr_delivery(s, &s.items[0]));
    assert_eq!(delivery(&snapshot)["environments"][0][2], true);
    snapshot.repositories[0]
        .deployments
        .value
        .insert(0, rollback);
    assert_eq!(
        delivery(&snapshot)["environments"][0],
        serde_json::json!(["Prod", "2026-12-08T10:00:00Z", false])
    );
    snapshot.repositories[0].name = "other".into();
    assert_eq!(blocked(&snapshot).len(), 3);
}

#[test]
fn active_pr_is_visible_when_parent_ticket_is_done() {
    let snapshot = Snapshot {
        items: vec![
            item("ticket", Kind::Ticket, Stage::Done, "person"),
            item("pr", Kind::PullRequest, Stage::Review, "alice"),
        ],
        edges: vec![Edge {
            condition: None,
            from: "pr".into(),
            to: "ticket".into(),
            relation: Relation::Implements,
            evidence: String::new(),
        }],
        ..Default::default()
    };
    let mut preferences = Preferences::default();
    preferences.filter.tickets_first = true;
    let config = Config::default();
    let items = query::visible(&snapshot, &config, &preferences, None);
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
        ],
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
        ],
        ..Default::default()
    };
    let config = Config::default();
    let mut preferences = Preferences::default();
    let only_ticket = std::collections::BTreeSet::from(["ticket".to_string()]);
    let visible = query::visible(&snapshot, &config, &preferences, Some(&only_ticket));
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
        query::visible(&snapshot, &config, &preferences, Some(&only_pr))[0].id,
        "pr"
    );
    let no_items = std::collections::BTreeSet::new();
    assert!(query::visible(&snapshot, &config, &preferences, Some(&no_items)).is_empty());
}
