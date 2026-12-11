use crate::model::*;
use std::collections::{BTreeMap, BTreeSet};

pub struct WorkIndex<'a> {
    items: BTreeMap<&'a str, &'a Item>,
    links: BTreeMap<&'a str, Vec<&'a str>>,
    constraints: BTreeMap<&'a str, Vec<&'a Edge>>,
}

#[derive(serde::Serialize)]
pub struct PrDelivery<'a> {
    releases: Vec<&'a str>,
    environments: Vec<(&'a str, &'a str, bool)>,
}

/// Report only observed membership. A previous successful deployment does not
/// establish current presence after a later rollout or rollback.
pub fn pr_delivery<'a>(snapshot: &'a Snapshot, item: &Item) -> Option<PrDelivery<'a>> {
    if item.kind != Kind::PullRequest || item.source_status != "MERGED" {
        return None;
    }
    let repo = snapshot
        .repositories
        .iter()
        .find(|r| r.name == item.scope)?;
    let releases: Vec<_> = repo
        .releases
        .value
        .iter()
        .filter(|r| r.pull_requests.value.contains(&item.id))
        .collect();
    let commits: BTreeSet<_> = [
        item.raw["mergeCommit"]["oid"].as_str(),
        item.raw["headRefOid"].as_str(),
    ]
    .into_iter()
    .flatten()
    .chain(
        releases
            .iter()
            .map(|r| r.resolved_commit.value.sha.as_str()),
    )
    .filter(|s| !s.is_empty())
    .collect();
    let mut latest = BTreeMap::new();
    let mut confirmed = BTreeMap::new();
    for d in &repo.deployments.value {
        if !(d.observed_success || d.state.eq_ignore_ascii_case("success")) {
            continue;
        }
        let order = (d.created_at.as_str(), d.id);
        latest
            .entry(d.environment.as_str())
            .and_modify(|v: &mut _| *v = order.max(*v))
            .or_insert(order);
        if commits.contains(d.sha.as_str())
            || d.ancestors.iter().any(|a| commits.contains(a.as_str()))
        {
            confirmed
                .entry(d.environment.as_str())
                .and_modify(|v: &mut _| *v = order.max(*v))
                .or_insert(order);
        }
    }
    Some(PrDelivery {
        releases: releases.iter().map(|r| r.tag.as_str()).collect(),
        environments: confirmed
            .into_iter()
            .map(|(env, at)| {
                (
                    env,
                    at.0,
                    repo.deployments.status.is_fresh() && latest[env] == at,
                )
            })
            .collect(),
    })
}

impl<'a> WorkIndex<'a> {
    pub fn new(snapshot: &'a Snapshot) -> Self {
        let mut index = Self {
            items: snapshot.items.iter().map(|i| (i.id.as_str(), i)).collect(),
            links: BTreeMap::new(),
            constraints: BTreeMap::new(),
        };
        for edge in &snapshot.edges {
            if edge.relation == Relation::Implements {
                index.links.entry(&edge.from).or_default().push(&edge.to);
                index.links.entry(&edge.to).or_default().push(&edge.from);
            }
            if edge.relation == Relation::DependsOn
                && !dependency_result(
                    snapshot,
                    index.items.get(edge.to.as_str()).copied(),
                    edge.condition.as_deref(),
                )
                .0
            {
                index.constraints.entry(&edge.from).or_default().push(edge);
            }
        }
        index
    }
    pub fn linked(&self, id: &str) -> Vec<&'a Item> {
        self.links
            .get(id)
            .into_iter()
            .flatten()
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter_map(|id| self.items.get(id).copied())
            .collect()
    }
    pub fn blockers(&self, id: &str) -> Vec<&'a Edge> {
        self.constraints.get(id).cloned().unwrap_or_default()
    }
}

/// Shared by the blocker index and the graph inspector. Evidence is cached only.
pub fn dependency_result<'a>(
    snapshot: &'a Snapshot,
    item: Option<&Item>,
    condition: Option<&str>,
) -> (bool, Option<&'a Deployment>) {
    let Some(item) = item else {
        return (false, None);
    };
    let Some(condition) = condition else {
        return (item.stage == Stage::Done, None);
    };
    if item.source != Source::GitHub || item.kind != Kind::PullRequest {
        return (false, None);
    }
    let merged = item.source_status == "MERGED";
    let met = match DependencyCondition::parse(condition) {
        None => false,
        Some(DependencyCondition::Merged) => merged,
        Some(DependencyCondition::MergedDefault) => {
            merged
                && item.raw["baseRefName"].as_str().is_some_and(|base| {
                    !base.is_empty() && Some(base) == item.raw["defaultBranch"].as_str()
                })
        }
        Some(DependencyCondition::Deployed(env)) => {
            let commits = [
                item.raw["headRefOid"].as_str(),
                merged
                    .then(|| item.raw["mergeCommit"]["oid"].as_str())
                    .flatten(),
            ];
            let deployment = snapshot
                .repositories
                .iter()
                .filter(|r| r.name == item.scope)
                .flat_map(|r| &r.deployments.value)
                .find(|d| {
                    (d.observed_success || d.state == "success")
                        && d.environment.eq_ignore_ascii_case(env)
                        && commits.iter().flatten().any(|sha| {
                            !sha.is_empty()
                                && (d.sha == **sha || d.ancestors.iter().any(|a| a == *sha))
                        })
                });
            return (deployment.is_some(), deployment);
        }
    };
    (met, None)
}

pub fn visible<'a>(
    snapshot: &'a Snapshot,
    config: &Config,
    preferences: &Preferences,
    item_ids: Option<&BTreeSet<String>>,
) -> Vec<&'a Item> {
    let f = &preferences.filter;
    let index = WorkIndex::new(snapshot);
    let user = f
        .developer
        .as_ref()
        .and_then(|name| config.users.iter().find(|u| &u.name == name));
    let search = crate::search::Search::parse(&f.text);
    let matches = |item: &Item| {
        let identities = user.map(|u| match item.source {
            Source::GitHub => &u.github,
            Source::Jira => &u.jira,
            Source::Linear => &u.linear,
        });
        (f.developer.is_none()
            || identities.is_some_and(|ids| item.people.iter().any(|p| ids.contains(p))))
            && search.matches(item, config, &preferences.favorites)
            && (f.scope.is_empty() || item.scope == f.scope)
            && (!f.favorites_only || preferences.favorites.contains(&item.id))
    };
    let primary = if f.tickets_first {
        Kind::Ticket
    } else {
        Kind::PullRequest
    };
    let mut items: Vec<_> = snapshot
        .items
        .iter()
        .filter(|item| {
            let linked = index.linked(&item.id);
            let is_child = item.kind != primary
                && linked.iter().any(|i| {
                    item_ids.is_none_or(|ids| ids.contains(&i.id))
                        && i.kind == primary
                        && (f.include_done || i.stage != Stage::Done)
                });
            item_ids.is_none_or(|ids| ids.contains(&item.id))
                && !is_child
                && (f.include_done || item.stage != Stage::Done)
                && (matches(item) || linked.iter().any(|child| matches(child)))
        })
        .collect();
    items.sort_by(|a, b| match f.sort {
        Sort::Updated => b.updated_at.cmp(&a.updated_at).then(a.id.cmp(&b.id)),
        Sort::OldestUpdate => a.updated_at.cmp(&b.updated_at).then(a.id.cmp(&b.id)),
        Sort::Title => a
            .title
            .to_lowercase()
            .cmp(&b.title.to_lowercase())
            .then(a.id.cmp(&b.id)),
    });
    items
}

pub fn groups(index: &WorkIndex<'_>, config: &Config, item: &Item, grouping: Group) -> Vec<String> {
    match grouping {
        Group::Stage => vec![item.stage.label().into()],
        Group::Scope => vec![item.scope.clone()],
        Group::Readiness => vec![
            if !index.blockers(&item.id).is_empty() {
                "Dependency constrained"
            } else if item.ci.as_ref().is_some_and(|s| s.starts_with("Failed")) {
                "CI failing"
            } else if item.merge_status.as_deref() == Some("DIRTY") {
                "Merge conflicts"
            } else if item.stage == Stage::Done {
                "Completed"
            } else {
                "No known constraint"
            }
            .into(),
        ],
        Group::Developer => {
            let mut names: Vec<_> = config
                .users
                .iter()
                .filter(|user| {
                    let identities = match item.source {
                        Source::GitHub => &user.github,
                        Source::Jira => &user.jira,
                        Source::Linear => &user.linear,
                    };
                    item.people.iter().any(|p| identities.contains(p))
                })
                .map(|u| u.name.clone())
                .collect();
            if names.is_empty() {
                names.push("Unmapped / unassigned".into());
            }
            names
        }
    }
}

pub fn days_since_update(item: &Item) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(&item.updated_at)
        .ok()
        .map(|updated| {
            (chrono::Utc::now() - updated.with_timezone(&chrono::Utc))
                .num_days()
                .max(0)
        })
}

pub fn pr_state(item: &Item) -> &'static str {
    if item.stage == Stage::Done {
        "Closed"
    } else if item.raw["isDraft"].as_bool() == Some(true) {
        "Draft"
    } else if item.merge_status.as_deref() == Some("CLEAN") {
        "Ready to merge"
    } else {
        "In review"
    }
}

pub fn roles(item: &Item, config: &Config, developer: Option<&str>) -> Vec<String> {
    let Some(user) = config
        .users
        .iter()
        .find(|u| Some(u.name.as_str()) == developer)
    else {
        return Vec::new();
    };
    if item.source != Source::GitHub {
        return Vec::new();
    }
    let known = |v: &serde_json::Value| {
        v.as_str()
            .is_some_and(|s| user.github.iter().any(|id| id == s))
    };
    let mut roles = Vec::new();
    if known(&item.raw["author"]["login"]) {
        roles.push("Author".into());
    }
    if item.raw["reviewRequests"]
        .as_array()
        .is_some_and(|p| p.iter().any(|p| known(&p["login"])))
    {
        roles.push("Review requested".into());
    }
    if item.raw["reviews"]
        .as_array()
        .is_some_and(|p| p.iter().any(|p| known(&p["author"]["login"])))
    {
        roles.push("Reviewer".into());
    }
    roles
}
