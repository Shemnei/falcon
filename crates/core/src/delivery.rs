use crate::model::*;
use crate::package::PackageKey;

impl Release {
    fn observe(&mut self, observation: ReleaseObservation, observed_at: &str) {
        self.tag = observation.tag;
        self.url = observation.url;
        self.published_at = observation.published_at;
        self.resolved_commit
            .apply(observation.resolved_commit, observed_at);
        self.inventory.apply(observation.inventory, observed_at);
        self.pull_requests
            .apply(observation.pull_requests, observed_at);
        self.notes = observation.notes;
    }
}

impl Repository {
    pub fn observe(&mut self, observation: RepositoryObservation, observed_at: &str) {
        let releases = match observation.releases {
            ComponentOutcome::Fresh(observations) => ComponentOutcome::Fresh(
                observations
                    .into_iter()
                    .map(|observation| {
                        let mut release = self
                            .releases
                            .value
                            .iter()
                            .find(|r| r.tag == observation.tag)
                            .cloned()
                            .unwrap_or_default();
                        release.observe(observation, observed_at);
                        release
                    })
                    .collect(),
            ),
            ComponentOutcome::Failed(error) => ComponentOutcome::Failed(error),
            ComponentOutcome::NotRequested => ComponentOutcome::NotRequested,
        };
        self.releases.apply(releases, observed_at);
        let upcoming = match observation.upcoming {
            ComponentOutcome::Fresh(value) => ComponentOutcome::Fresh(value.map(|observation| {
                let mut release = self
                    .upcoming
                    .value
                    .as_ref()
                    .filter(|r| r.tag == observation.tag)
                    .cloned()
                    .unwrap_or_default();
                release.observe(observation, observed_at);
                release
            })),
            ComponentOutcome::Failed(error) => ComponentOutcome::Failed(error),
            ComponentOutcome::NotRequested => ComponentOutcome::NotRequested,
        };
        self.upcoming.apply(upcoming, observed_at);
        self.advisories.apply(observation.advisories, observed_at);
        self.deployments.apply(observation.deployments, observed_at);
        self.notes = observation.notes;
    }
}

pub struct InternalDependency<'a> {
    pub dependency: &'a Dependency,
    pub repositories: Vec<&'a str>,
}

pub fn internal_dependencies<'a>(
    release: &'a Release,
    repositories: &'a [Repository],
) -> Vec<InternalDependency<'a>> {
    if !release.inventory.status.is_fresh() {
        return Vec::new();
    }
    release
        .inventory
        .value
        .dependencies
        .iter()
        .filter_map(|dependency| {
            let key = PackageKey::new(&dependency.ecosystem, &dependency.name);
            let matching: Vec<_> = repositories
                .iter()
                .filter(|repo| {
                    repo.upcoming
                        .value
                        .iter()
                        .filter(|_| repo.upcoming.status.is_fresh())
                        .chain(
                            repo.releases
                                .value
                                .iter()
                                .filter(|_| repo.releases.status.is_fresh()),
                        )
                        .filter(|r| r.inventory.status.is_fresh())
                        .flat_map(|r| &r.inventory.value.packages)
                        .any(|package| PackageKey::new(&package.ecosystem, &package.name) == key)
                })
                .map(|r| r.name.as_str())
                .collect();
            if matching.is_empty() {
                None
            } else {
                Some(InternalDependency {
                    dependency,
                    repositories: matching,
                })
            }
        })
        .collect()
}

pub fn dependency_changes(before: &Release, after: &Release) -> Option<Vec<String>> {
    if !before.inventory.status.is_fresh() || !after.inventory.status.is_fresh() {
        return None;
    }
    use std::collections::{BTreeMap, BTreeSet};
    let inventory = |release: &Release| {
        let mut map: BTreeMap<PackageKey, BTreeSet<String>> = BTreeMap::new();
        for d in release
            .inventory
            .value
            .dependencies
            .iter()
            .filter(|d| d.resolved)
        {
            map.entry(PackageKey::new(&d.ecosystem, &d.name))
                .or_default()
                .insert(d.version.clone());
        }
        map
    };
    let before = inventory(before);
    let after = inventory(after);
    let keys: BTreeSet<_> = before.keys().chain(after.keys()).collect();
    Some(
        keys.into_iter()
            .filter_map(|key| {
                let old = before.get(key);
                let new = after.get(key);
                if old == new {
                    None
                } else {
                    Some(format!(
                        "{} · {}: {} → {}",
                        key.ecosystem(),
                        key.name(),
                        old.map(|v| v.iter().cloned().collect::<Vec<_>>().join(", "))
                            .unwrap_or_else(|| "not observed".into()),
                        new.map(|v| v.iter().cloned().collect::<Vec<_>>().join(", "))
                            .unwrap_or_else(|| "not observed".into())
                    ))
                }
            })
            .collect(),
    )
}
