use crate::model::*;
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::{Arc, OnceLock},
};

pub struct WorkIndex {
    snapshot: Snapshot,
    topology: Arc<Topology>,
    constraints: OnceLock<HashMap<String, Vec<usize>>>,
    orders: [Arc<OnceLock<Order>>; 4],
    last_query: std::sync::Mutex<Option<WorkSelection>>,
}
struct Topology {
    items: HashMap<String, usize>,
    links: HashMap<String, Vec<usize>>,
    adjacent: HashMap<String, Vec<usize>>,
    scopes: HashMap<Source, HashMap<String, Vec<usize>>>,
}
struct Order {
    positions: Vec<usize>,
    ranks: Vec<usize>,
}
struct WorkSelection {
    filter: Filter,
    focus: Option<WorkFocus>,
    favorites: BTreeSet<String>,
    positions: std::sync::Arc<Vec<usize>>,
    counts: WorkCounts,
}

/// A borrowed ID index for sequential samples. Remove displaced IDs before
/// inserting replacements so reordering or compacting a page is safe.
#[derive(Default)]
pub struct HistoryIndex<'a> {
    previous: Option<&'a Records<Item>>,
    items: HashMap<&'a str, &'a Item>,
}
impl<'a> HistoryIndex<'a> {
    pub fn update(&mut self, items: &'a Records<Item>) -> &HashMap<&'a str, &'a Item> {
        if let Some(old) = self.previous {
            for i in items.changes(old).take_while(|&n| n < old.len()) {
                self.items.remove(old[i].id.as_str());
            }
            for i in items.changes(old).take_while(|&n| n < items.len()) {
                self.items.insert(&items[i].id, &items[i]);
            }
        } else {
            self.items = items.iter().map(|i| (i.id.as_str(), i)).collect();
        }
        self.previous = Some(items);
        &self.items
    }
}

#[derive(Clone, Copy)]
pub enum Selection<'a> {
    Ids(&'a BTreeSet<String>),
    Scope(Source, &'a str),
}
impl Selection<'_> {
    pub fn contains(self, item: &Item) -> bool {
        match self {
            Self::Ids(ids) => ids.contains(&item.id),
            Self::Scope(source, scope) => item.source == source && item.scope == scope,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WorkFocus {
    Active,
    Progress,
    Review,
    Blocked,
}

#[derive(Clone, Copy, Default, serde::Serialize)]
pub struct WorkCounts {
    active: usize,
    progress: usize,
    review: usize,
    blocked: usize,
}

#[derive(serde::Serialize)]
pub struct PrDelivery<'a> {
    candidate: Option<&'a str>,
    candidate_status: &'a EvidenceState,
    incomplete_releases: Vec<&'a str>,
    release_status: &'a EvidenceState,
    deployment_status: &'a EvidenceState,
    releases: Vec<&'a str>,
    environments: Vec<(&'a str, &'a str, bool)>,
}

#[derive(serde::Serialize)]
pub struct WorkEvidence<'a> {
    show_delivery: bool,
    requirements: Vec<Requirement<'a>>,
    implementations: BTreeMap<&'a str, Option<PrDelivery<'a>>>,
}
#[derive(serde::Serialize)]
struct Requirement<'a> {
    target: &'a str,
    condition: Option<&'a str>,
    status: &'static str,
    evidence: &'a str,
}
pub fn work_evidence<'a>(index: &'a WorkIndex, item: &Item) -> WorkEvidence<'a> {
    summarize_links(item, index.edges(&item.id), Some(index))
}

/// A historical edge documents a relationship, not its present-day resolution.
pub fn historical_evidence<'a>(item: &Item, edges: &[&'a Edge]) -> WorkEvidence<'a> {
    summarize_links(item, edges.iter().copied(), None)
}

fn summarize_links<'a>(
    item: &Item,
    edges: impl Iterator<Item = &'a Edge>,
    current: Option<&'a WorkIndex>,
) -> WorkEvidence<'a> {
    let mut requirements = Vec::new();
    let mut implementations = BTreeMap::new();
    for edge in edges {
        if edge.from == item.id && edge.relation == Relation::DependsOn {
            requirements.push(Requirement {
                target: &edge.to,
                condition: edge.condition.as_deref(),
                status: current.map_or("Historical", |index| {
                    crate::dependencies::requirement(
                        &index.snapshot,
                        index.item(&edge.to),
                        edge.condition.as_deref(),
                    )
                }),
                evidence: &edge.evidence,
            });
        }
        if edge.relation == Relation::Implements {
            let other = if edge.from == item.id {
                &edge.to
            } else {
                &edge.from
            };
            let delivery =
                current.and_then(|index| pr_delivery(&index.snapshot, index.item(other)?));
            implementations.insert(other.as_str(), delivery);
        }
    }
    WorkEvidence {
        show_delivery: current.is_some()
            && item.kind == Kind::PullRequest
            && item.source_status == "MERGED",
        requirements,
        implementations,
    }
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
        .filter(|r| {
            repo.membership_status(r, false).is_fresh() && r.pull_requests.value.contains(&item.id)
        })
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
            .filter(|r| r.resolved_commit.status.is_fresh())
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
    let candidate_status = repo
        .upcoming
        .value
        .as_ref()
        .map_or(&repo.upcoming.status, |r| repo.membership_status(r, true));
    Some(PrDelivery {
        candidate_status,
        incomplete_releases: repo
            .releases
            .value
            .iter()
            .filter(|r| repo.releases.status.is_fresh() && !r.pull_requests.status.is_fresh())
            .map(|r| r.tag.as_str())
            .collect(),
        candidate: repo
            .upcoming
            .value
            .as_ref()
            .filter(|r| candidate_status.is_fresh() && r.pull_requests.value.contains(&item.id))
            .map(|r| r.tag.as_str()),
        release_status: &repo.releases.status,
        deployment_status: &repo.deployments.status,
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

impl Topology {
    fn new(snapshot: &Snapshot) -> Self {
        let mut index = Self {
            items: snapshot
                .items
                .iter()
                .enumerate()
                .map(|(i, item)| (item.id.clone(), i))
                .collect(),
            links: HashMap::new(),
            adjacent: HashMap::new(),
            scopes: HashMap::new(),
        };
        for (n, item) in snapshot.items.iter().enumerate() {
            index
                .scopes
                .entry(item.source)
                .or_default()
                .entry(item.scope.clone())
                .or_default()
                .push(n);
        }
        for (n, edge) in snapshot.edges.iter().enumerate() {
            index.adjacent.entry(edge.from.clone()).or_default().push(n);
            if edge.from != edge.to {
                index.adjacent.entry(edge.to.clone()).or_default().push(n);
            }
            if edge.relation == Relation::Implements {
                for (id, other) in [(&edge.from, &edge.to), (&edge.to, &edge.from)] {
                    if let Some(&pos) = index.items.get(other) {
                        index.links.entry(id.clone()).or_default().push(pos);
                    }
                }
            }
        }
        for linked in index.links.values_mut() {
            linked.sort_unstable_by_key(|&i| &snapshot.items[i].id);
            linked.dedup();
        }
        index
    }
}
impl WorkIndex {
    pub fn new(snapshot: &Snapshot) -> Self {
        Self {
            snapshot: snapshot.clone(),
            topology: Arc::new(Topology::new(snapshot)),
            constraints: Default::default(),
            orders: Default::default(),
            last_query: Default::default(),
        }
    }
    /// Keep position maps across enrichment and delivery writes. Never share
    /// blocker results: a deployment alone can satisfy a condition.
    pub fn rebase(&self, snapshot: &Snapshot) -> Option<Self> {
        let old = &self.snapshot;
        if !old.edges.shared_with(&snapshot.edges) || old.items.len() != snapshot.items.len() {
            return None;
        }
        let mut orders = self.orders.clone();
        for n in snapshot.items.changes(&old.items) {
            let (a, b) = (&old.items[n], &snapshot.items[n]);
            if a.id != b.id || a.source != b.source || a.scope != b.scope {
                return None;
            }
            if a.title != b.title {
                orders[Sort::Title as usize] = Default::default();
                orders[Sort::TitleDescending as usize] = Default::default();
            }
            if a.updated_at != b.updated_at {
                orders[Sort::Updated as usize] = Default::default();
                orders[Sort::OldestUpdate as usize] = Default::default();
            }
        }
        Some(Self {
            snapshot: snapshot.clone(),
            topology: self.topology.clone(),
            orders,
            constraints: Default::default(),
            last_query: Default::default(),
        })
    }
    fn constraints(&self) -> &HashMap<String, Vec<usize>> {
        self.constraints.get_or_init(|| {
            let mut blocked = HashMap::<_, Vec<_>>::new();
            for (n, edge) in self.snapshot.edges.iter().enumerate() {
                if edge.relation == Relation::DependsOn
                    && !dependency_result(
                        &self.snapshot,
                        self.item(&edge.to),
                        edge.condition.as_deref(),
                    )
                    .0
                {
                    blocked.entry(edge.from.clone()).or_default().push(n);
                }
            }
            blocked
        })
    }
    pub fn item(&self, id: &str) -> Option<&Item> {
        self.topology
            .items
            .get(id)
            .map(|&i| &self.snapshot.items[i])
    }
    pub fn scoped(&self, source: Source, scope: &str) -> impl Iterator<Item = &Item> {
        self.topology
            .scopes
            .get(&source)
            .and_then(|s| s.get(scope))
            .into_iter()
            .flatten()
            .map(|&i| &self.snapshot.items[i])
    }
    pub fn edges(&self, id: &str) -> impl Iterator<Item = &Edge> {
        self.topology
            .adjacent
            .get(id)
            .into_iter()
            .flatten()
            .map(|&i| &self.snapshot.edges[i])
    }
    pub fn linked(&self, id: &str) -> impl Iterator<Item = &Item> + Clone {
        self.topology
            .links
            .get(id)
            .into_iter()
            .flatten()
            .map(|&i| &self.snapshot.items[i])
    }
    pub fn blockers(&self, id: &str) -> Vec<&Edge> {
        self.constraints()
            .get(id)
            .into_iter()
            .flatten()
            .map(|&i| &self.snapshot.edges[i])
            .collect()
    }
    fn sort_positions(&self, ids: &mut [usize], sort: Sort) {
        // Keep sort keys contiguous rather than following three pointers per comparison.
        let mut keys: Vec<_> = ids
            .iter()
            .map(|&n| {
                let item = &self.snapshot.items[n];
                let key = match sort {
                    Sort::Title | Sort::TitleDescending => Cow::Owned(item.title.to_lowercase()),
                    _ => Cow::Borrowed(item.updated_at.as_str()),
                };
                (key, item.id.as_str(), n)
            })
            .collect();
        let descending = matches!(sort, Sort::Updated | Sort::TitleDescending);
        keys.sort_unstable_by(|(a, id, _), (b, other, _)| {
            let cmp = a.cmp(b);
            (if descending { cmp.reverse() } else { cmp }).then_with(|| id.cmp(other))
        });
        for (pos, (_, _, n)) in ids.iter_mut().zip(keys) {
            *pos = n;
        }
    }
    fn ordered(&self, sort: Sort, selection: Option<Selection<'_>>) -> Cow<'_, [usize]> {
        let cached = &self.orders[sort as usize];
        if let Some(selection) = selection {
            let mut positions = match selection {
                Selection::Scope(source, scope) => self
                    .topology
                    .scopes
                    .get(&source)
                    .and_then(|s| s.get(scope))
                    .cloned()
                    .unwrap_or_default(),
                Selection::Ids(ids) => ids
                    .iter()
                    .filter_map(|id| self.topology.items.get(id).copied())
                    .collect(),
            };
            if let Some(order) = cached.get() {
                positions.sort_unstable_by_key(|&i| order.ranks[i]);
            } else {
                self.sort_positions(&mut positions, sort);
            }
            return Cow::Owned(positions);
        }
        let order = cached.get_or_init(|| {
            let mut ids: Vec<_> = (0..self.snapshot.items.len()).collect();
            self.sort_positions(&mut ids, sort);
            let mut ranks = vec![0; ids.len()];
            for (rank, &pos) in ids.iter().enumerate() {
                ranks[pos] = rank;
            }
            Order {
                positions: ids,
                ranks,
            }
        });
        Cow::Borrowed(&order.positions)
    }

    /// Cache the last workspace-wide result as positions, independent of page.
    /// Narrow collections use their own indexed candidates and never evict it.
    pub fn page(
        &self,
        config: &Config,
        preferences: &Preferences,
        selection: Option<Selection<'_>>,
        focus: Option<WorkFocus>,
        offset: usize,
        limit: usize,
    ) -> (WorkCounts, usize, Vec<&Item>) {
        let project = |counts, positions: &[usize]| {
            (
                counts,
                positions.len(),
                positions
                    .iter()
                    .skip(offset)
                    .take(limit)
                    .map(|&n| &self.snapshot.items[n])
                    .collect(),
            )
        };
        if selection.is_none()
            && let Some(cached) = self.last_query.lock().unwrap().as_ref()
            && cached.filter == preferences.filter
            && cached.focus == focus
            && cached.favorites == preferences.favorites
        {
            return project(cached.counts, &cached.positions);
        }
        let mut rows = visible_positions(self, config, preferences, selection);
        let mut counts = WorkCounts::default();
        let constraints = self.constraints();
        rows.retain(|&n| {
            let item = &self.snapshot.items[n];
            let active = item.stage != Stage::Done;
            let progress = item.stage == Stage::InProgress;
            let review = item.stage == Stage::Review;
            let blocked = constraints.contains_key(item.id.as_str());
            counts.active += usize::from(active);
            counts.progress += usize::from(progress);
            counts.review += usize::from(review);
            counts.blocked += usize::from(blocked);
            match focus {
                Some(WorkFocus::Active) => active,
                Some(WorkFocus::Progress) => progress,
                Some(WorkFocus::Review) => review,
                Some(WorkFocus::Blocked) => blocked,
                None => true,
            }
        });
        let page = project(counts, &rows);
        if selection.is_none() {
            *self.last_query.lock().unwrap() = Some(WorkSelection {
                filter: preferences.filter.clone(),
                focus,
                favorites: preferences.favorites.clone(),
                positions: rows.into(),
                counts,
            });
        }
        page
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
                .filter(|r| r.name == item.scope && r.deployments.status.is_fresh())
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
    index: &'a WorkIndex,
    config: &Config,
    preferences: &Preferences,
    selection: Option<Selection<'_>>,
) -> Vec<&'a Item> {
    visible_positions(index, config, preferences, selection)
        .into_iter()
        .map(|n| &index.snapshot.items[n])
        .collect()
}
fn visible_positions(
    index: &WorkIndex,
    config: &Config,
    preferences: &Preferences,
    selection: Option<Selection<'_>>,
) -> Vec<usize> {
    let f = &preferences.filter;
    let user = f
        .developer
        .as_ref()
        .and_then(|name| config.users.iter().find(|u| &u.name == name));
    let search = crate::search::Search::parse(&f.text);
    let matches = |item: &Item| {
        (f.developer.is_none() || user.is_some_and(|u| u.participates(item)))
            && search.matches(item, config, &preferences.favorites)
            && (f.scope.is_empty() || item.scope == f.scope)
            && (!f.favorites_only || preferences.favorites.contains(&item.id))
    };
    let primary = if f.tickets_first {
        Kind::Ticket
    } else {
        Kind::PullRequest
    };
    index
        .ordered(f.sort, selection)
        .iter()
        .copied()
        .filter(|&n| {
            let item = &index.snapshot.items[n];
            if !f.include_done && item.stage == Stage::Done {
                return false;
            }
            if !index.topology.links.contains_key(&item.id) {
                return matches(item);
            }
            let mut linked = index.linked(&item.id);
            let is_child = item.kind != primary
                && linked.clone().any(|i| {
                    selection.is_none_or(|s| s.contains(i))
                        && i.kind == primary
                        && (f.include_done || i.stage != Stage::Done)
                });
            !is_child && (matches(item) || linked.any(matches))
        })
        .collect()
}

pub fn groups(index: &WorkIndex, config: &Config, item: &Item, grouping: Group) -> Vec<String> {
    match grouping {
        Group::Stage => vec![item.stage.label().into()],
        Group::Scope => vec![item.scope.clone()],
        Group::Readiness => vec![
            if !index.blockers(&item.id).is_empty() {
                "Dependency constrained"
            } else if item.ci() == Some(Ci::Failed) {
                "CI failing"
            } else if item.merge_status() == Some("DIRTY") {
                "Merge conflicts"
            } else if item.stage == Stage::Done {
                "Completed"
            } else if item.ci().is_some_and(|ci| ci != Ci::Passed) {
                "CI not verified"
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
                    user.participates(item)
                        || index.linked(&item.id).any(|child| user.participates(child))
                })
                .map(|u| u.name.clone())
                .collect();
            if names.is_empty() {
                names.push(crate::identity::UNMAPPED.into());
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
    } else if item.merge_status() == Some("CLEAN") && item.ci() == Some(Ci::Passed) {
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
            .is_some_and(|s| user.has_identity(Source::GitHub, s))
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
