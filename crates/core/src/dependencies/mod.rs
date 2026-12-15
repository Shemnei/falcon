//! Evidence graph. Edges point from a consumer to its prerequisite. Only explicit
//! work constraints can block delivery; package ownership is an identity hint.
mod inventory;
mod traversal;
use crate::{model::*, query::dependency_result};
pub use inventory::{Ownership, deployment_id, release_id, service_id};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
pub use traversal::{GraphQuery, GraphReport};

#[derive(Clone, Serialize)]
pub struct Node {
    pub id: String,
    pub kind: &'static str,
    pub label: String,
    pub detail: String,
    pub repo: Option<String>,
}

#[derive(Clone, Serialize)]
pub struct Manifest {
    repo: String,
    commit: String,
    path: String,
    observed_at: String,
}

#[derive(Clone, Serialize)]
pub struct Link {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manifest: Option<Box<Manifest>>,
    pub from: String,
    pub to: String,
    pub relation: &'static str,
    pub evidence: String,
    pub status: &'static str,
    pub cycle: bool,
}

#[derive(Default)]
pub struct Index {
    nodes: BTreeMap<String, Node>,
    edges: Vec<Link>,
    outgoing: BTreeMap<String, Vec<usize>>,
    incoming: BTreeMap<String, Vec<usize>>,
    pub ownership: Ownership,
}

impl Index {
    fn node(
        &mut self,
        id: &str,
        kind: &'static str,
        label: &str,
        detail: &str,
        repo: Option<&str>,
    ) {
        self.nodes.entry(id.into()).or_insert_with(|| Node {
            id: id.into(),
            kind,
            label: label.into(),
            detail: detail.into(),
            repo: repo.map(String::from),
        });
    }
    fn link(
        &mut self,
        from: &str,
        to: &str,
        relation: &'static str,
        evidence: &str,
        status: &'static str,
    ) -> &mut Link {
        let i = self.edges.len();
        self.outgoing.entry(from.into()).or_default().push(i);
        self.incoming.entry(to.into()).or_default().push(i);
        self.edges.push(Link {
            manifest: None,
            from: from.into(),
            to: to.into(),
            relation,
            evidence: evidence.into(),
            status,
            cycle: false,
        });
        &mut self.edges[i]
    }
    pub fn build(snapshot: &Snapshot) -> Self {
        Self::construct(snapshot, &crate::query::WorkIndex::new(snapshot), true)
    }
    pub fn construct(snapshot: &Snapshot, items: &crate::query::WorkIndex, explore: bool) -> Self {
        let mut graph = Self::default();
        // Matrix rows only consume work relationships for included PRs. Keep
        // the package, deployment and release graph out of this projection.
        let work_needed = explore
            || snapshot.repositories.iter().any(|repo| {
                repo.upcoming
                    .value
                    .iter()
                    .chain(&repo.releases.value)
                    .any(|r| r.pull_requests.status.is_fresh() && !r.pull_requests.value.is_empty())
            });
        for item in snapshot.items.iter().filter(|_| explore) {
            let pr = item.kind == Kind::PullRequest;
            graph.node(
                &item.id,
                if pr { "PR" } else { "Issue" },
                &item.key,
                &item.title,
                pr.then_some(item.scope.as_str()),
            );
        }
        for edge in snapshot.edges.iter().filter(|_| work_needed) {
            if !explore && edge.relation == Relation::Related {
                continue;
            }
            if explore {
                for id in [&edge.from, &edge.to] {
                    graph.node(id, "Reference", id, "Unresolved reference", None);
                }
            }
            let (relation, status) = match edge.relation {
                Relation::Related => ("Related", "Observed"),
                Relation::Implements => ("Implements", "Observed"),
                Relation::DependsOn => (
                    "Requires",
                    requirement(snapshot, items.item(&edge.to), edge.condition.as_deref()),
                ),
            };
            let evidence = edge.condition.as_ref().map_or_else(
                || edge.evidence.clone(),
                |c| format!("{c} · {}", edge.evidence),
            );
            graph.link(&edge.from, &edge.to, relation, &evidence, status);
        }
        graph.inventory(&snapshot.repositories, explore);
        graph.mark_cycles();
        graph
    }
    pub fn consumers(&self, repo: &str) -> BTreeSet<String> {
        self.incoming
            .get(&service_id(repo))
            .into_iter()
            .flatten()
            .map(|i| &self.edges[*i])
            .filter(|e| e.relation == "Consumes")
            .filter_map(|e| self.nodes[&e.from].repo.clone())
            .collect()
    }
    pub fn links(&self, id: &str) -> impl Iterator<Item = &Link> {
        self.outgoing
            .get(id)
            .into_iter()
            .flatten()
            .map(|i| &self.edges[*i])
    }
}

pub(crate) fn requirement(
    snapshot: &Snapshot,
    item: Option<&Item>,
    condition: Option<&str>,
) -> &'static str {
    let Some(item) = item else {
        return "Unresolved";
    };
    if let Some(token) = condition {
        if item.kind != Kind::PullRequest {
            return "Unknown";
        }
        match DependencyCondition::parse(token) {
            None => return "Unknown",
            Some(DependencyCondition::MergedDefault)
                if item.source_status == "MERGED"
                    && ["baseRefName", "defaultBranch"]
                        .iter()
                        .any(|k| item.raw[k].as_str().is_none_or(str::is_empty)) =>
            {
                return "Unknown";
            }
            Some(DependencyCondition::Deployed(_)) => {
                match snapshot
                    .repositories
                    .iter()
                    .find(|r| r.name == item.scope)
                    .map(|r| &r.deployments.status)
                {
                    Some(EvidenceState::Failed {
                        last_success: Some(_),
                        ..
                    }) => return "Stale",
                    Some(EvidenceState::Fresh { .. }) => (),
                    _ => return "Unknown",
                }
                if item.raw["headRefOid"].as_str().is_none_or(str::is_empty)
                    && item.raw["mergeCommit"]["oid"]
                        .as_str()
                        .is_none_or(str::is_empty)
                {
                    return "Unknown";
                }
            }
            _ => (),
        }
    }
    if dependency_result(snapshot, Some(item), condition).0 {
        "Satisfied"
    } else {
        "Blocked"
    }
}
