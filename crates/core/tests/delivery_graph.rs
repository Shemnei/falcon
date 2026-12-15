use falcon_core::{
    dependencies::{GraphQuery, Index},
    model::*,
};

fn edge(from: &str, to: &str, relation: Relation) -> Edge {
    Edge {
        from: from.into(),
        to: to.into(),
        relation,
        evidence: "description".into(),
        condition: None,
    }
}

#[test]
fn cycles_are_constraint_only_and_paths_respect_scope_and_direction() {
    let graph = Index::build(&Snapshot {
        edges: vec![
            edge("pr", "a", Relation::Implements),
            edge("a", "b", Relation::DependsOn),
            edge("b", "a", Relation::DependsOn),
            edge("b", "c", Relation::DependsOn),
            edge("c", "pr", Relation::Related),
        ]
        .into(),
        ..Default::default()
    });
    let mut q = GraphQuery {
        perspective: "work".into(),
        relation: "Cycles".into(),
        ..Default::default()
    };
    let cycles = graph.explore(&q);
    assert_eq!(cycles.total, 2);
    assert!(cycles.edges.iter().all(|e| e.status == "Unresolved"));
    q.relation.clear();
    q.direction = "upstream".into();
    q.root = "pr".into();
    q.target = "c".into();
    assert_eq!(graph.explore(&q).total, 0);
    q.depth = Some(3);
    assert_eq!(
        graph
            .explore(&q)
            .edges
            .iter()
            .map(|e| e.to.as_str())
            .collect::<Vec<_>>(),
        ["a", "b", "c"]
    );
    q.direction = "downstream".into();
    assert_eq!(graph.explore(&q).total, 1);
    q.perspective = "blockers".into();
    assert_eq!(graph.explore(&q).total, 0);
}

#[test]
fn stale_candidate_inventory_does_not_invent_a_consumer_or_a_green_row() {
    use falcon_core::delivery::reports::Row;
    let mut owner = Repository {
        name: "lib".into(),
        ..Default::default()
    };
    let mut consumer = Repository {
        name: "app".into(),
        ..Default::default()
    };
    let mut r = Release::default();
    r.inventory.value.packages.push(Package {
        ecosystem: "pip".into(),
        name: "demo_core".into(),
        version: Some("1".into()),
        evidence: "pyproject.toml".into(),
    });
    r.inventory.status = EvidenceState::Fresh {
        observed_at: "now".into(),
    };
    owner
        .upcoming
        .apply(ComponentOutcome::Fresh(Some(r.clone())), "now");
    r.inventory.value.packages.clear();
    r.inventory.value.dependencies.push(Dependency {
        ecosystem: "pip".into(),
        name: "DEMO.Core".into(),
        version: "1".into(),
        resolved: true,
        evidence: "uv.lock".into(),
    });
    consumer
        .upcoming
        .apply(ComponentOutcome::Fresh(Some(r)), "now");
    let mut snapshot = Snapshot {
        repositories: vec![owner, consumer].into(),
        ..Default::default()
    };
    let graph = Index::build(&snapshot);
    assert!(graph.consumers("lib").contains("app"));
    snapshot.repositories[1]
        .upcoming
        .value
        .as_mut()
        .unwrap()
        .inventory
        .apply(ComponentOutcome::Failed("timeout".into()), "later");
    let graph = Index::build(&snapshot);
    assert!(graph.consumers("lib").is_empty());
    let row = Row::from_release(
        &snapshot.repositories[1],
        &graph,
        &falcon_core::query::WorkIndex::new(&snapshot),
        None,
    );
    assert_eq!(row.status, "Unknown");
    assert!(row.changes.is_none());
    assert!(row.gaps.iter().any(|g| g.contains("timeout")));
}
