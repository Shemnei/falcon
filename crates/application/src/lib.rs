//! One immutable read model per published revision. Lazy indexes belong to the
//! evidence they describe and are dropped when the last reader releases it.
pub mod inbox;
pub mod metrics;
mod palette;
pub mod work;
pub use palette::PaletteQuery;
pub mod runtime;
pub mod sync;
use falcon_core::{
    delivery::{
        matrix::{Matrix, Query},
        reports::{self, RepositoryReport, Row},
    },
    dependencies::Index,
    model::*,
    query::WorkIndex,
};
use serde::Serialize;
use std::{
    collections::HashMap,
    sync::{Arc, OnceLock},
};

pub struct Workspace {
    pub snapshot: Snapshot,
    pub config: Config,
    work: Arc<OnceLock<WorkIndex>>,
    delivery: Arc<OnceLock<Delivery>>,
    palette: Arc<OnceLock<palette::Index>>,
    metrics: Arc<metrics::Cache>,
    inbox: inbox::Cache,
    graph: Arc<OnceLock<Index>>,
}
impl Workspace {
    pub fn new(snapshot: Snapshot, config: Config) -> Self {
        Self {
            snapshot,
            config,
            work: Default::default(),
            delivery: Default::default(),
            palette: Default::default(),
            metrics: Default::default(),
            graph: Default::default(),
            inbox: Default::default(),
        }
    }
    pub fn work(&self) -> &WorkIndex {
        self.work.get_or_init(|| WorkIndex::new(&self.snapshot))
    }
    fn reuse(&mut self, old: &Self, same_history: bool) {
        if self.config != old.config {
            return;
        }
        if same_history {
            self.metrics = old.metrics.clone();
        }
        let same_items = self.snapshot.items.shared_with(&old.snapshot.items);
        if same_items {
            self.palette = old.palette.clone();
        }
        if same_items
            && self.snapshot.edges.shared_with(&old.snapshot.edges)
            && self
                .snapshot
                .repositories
                .shared_with(&old.snapshot.repositories)
        {
            self.work = old.work.clone();
            self.delivery = old.delivery.clone();
            self.graph = old.graph.clone();
        } else if let Some(index) = old.work.get().and_then(|i| i.rebase(&self.snapshot)) {
            self.work = Arc::new(OnceLock::from(index));
        }
    }
    pub fn delivery(&self) -> &Delivery {
        self.delivery.get_or_init(|| Delivery::new(self))
    }
    pub fn graph(&self) -> &Index {
        self.graph.get_or_init(|| {
            let mut snapshot = self.snapshot.clone();
            snapshot.repositories = self.delivery().repos.clone();
            Index::construct(&snapshot, self.work(), true)
        })
    }
}

pub struct Delivery {
    repos: Records<Repository>,
    graph: Index,
    candidates: Vec<Row>,
    history: Vec<reports::History>,
}
#[derive(Serialize)]
pub struct Details<'a> {
    repositories: Vec<RepositoryReport<'a>>,
}

impl Delivery {
    fn new(workspace: &Workspace) -> Self {
        let mut snapshot = workspace.snapshot.clone();
        let by_name: HashMap<_, _> = snapshot
            .repositories
            .handles()
            .map(|r| (r.name.as_str(), r))
            .collect();
        let mut repos = Records::default();
        for name in &workspace.config.repositories {
            let mut repo = by_name
                .get(name.as_str())
                .map(|r| Arc::clone(r))
                .unwrap_or_else(|| {
                    Arc::new(Repository {
                        name: name.clone(),
                        ..Default::default()
                    })
                });
            let release_order = |a: &Release, b: &Release| b.published_at.cmp(&a.published_at);
            let deployment_order =
                |a: &Deployment, b: &Deployment| (&b.created_at, b.id).cmp(&(&a.created_at, a.id));
            if !repo
                .releases
                .value
                .iter()
                .is_sorted_by(|a, b| release_order(a, b).is_le())
            {
                Arc::make_mut(&mut repo)
                    .releases
                    .value
                    .sort_by(release_order);
            }
            if !repo
                .deployments
                .value
                .iter()
                .is_sorted_by(|a, b| deployment_order(a, b).is_le())
            {
                Arc::make_mut(&mut repo)
                    .deployments
                    .value
                    .sort_by(deployment_order);
            }
            repos.push_shared(repo);
        }
        snapshot.repositories = repos.clone();
        let graph = Index::construct(&snapshot, workspace.work(), false);
        let history: Vec<_> = repos.iter().map(reports::History::new).collect();
        let candidates = repos
            .iter()
            .zip(&history)
            .map(|(r, h)| Row::indexed(r, &graph, workspace.work(), None, h))
            .collect();
        Self {
            repos,
            graph,
            candidates,
            history,
        }
    }
}
impl Workspace {
    fn work_filter(&self, developer: &str) -> Option<reports::WorkFilter<'_>> {
        (!developer.is_empty()).then(|| reports::WorkFilter {
            developer: self.config.users.iter().find(|u| u.name == developer),
            items: self.work(),
            index: &self.delivery().graph,
        })
    }
    pub fn details(&self, q: &reports::RepositoryQuery) -> Details<'_> {
        let d = self.delivery();
        let repositories = d
            .repos
            .iter()
            .enumerate()
            .filter(|(_, r)| r.name == q.repo)
            .map(|(i, r)| {
                reports::repository(
                    r,
                    &d.graph,
                    &d.candidates[i],
                    &d.history[i],
                    self.work(),
                    self.work_filter(&q.developer),
                    q,
                )
            })
            .collect();
        Details { repositories }
    }
    pub fn matrix(&self, q: &Query) -> Matrix<'_> {
        let d = self.delivery();
        let history = d
            .repos
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                matches!(q.kind.as_str(), "published" | "all")
                    && (q.repo.is_empty() || r.name == q.repo)
            })
            .flat_map(|(i, repo)| {
                (0..repo.releases.value.len())
                    .map(move |n| d.history[i].row(repo, &d.graph, self.work(), n))
            });
        q.apply(&d.candidates, history, self.work_filter(&q.developer))
    }
}
