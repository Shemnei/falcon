use crate::model::*;
use crate::package::PackageKey;
use std::collections::{HashMap, HashSet};
pub mod matrix;
pub mod reports;

impl Release {
    pub fn identity(&self) -> (&str, &str, &str) {
        (&self.tag, &self.published_at, &self.url)
    }

    pub fn baseline(&self) -> (&str, &str, &str, &str) {
        (
            &self.tag,
            &self.published_at,
            &self.url,
            &self.resolved_commit.value.sha,
        )
    }

    fn observe(&mut self, observation: ReleaseObservation, observed_at: &str) {
        self.tag = observation.tag;
        self.url = observation.url;
        self.published_at = observation.published_at;
        self.enrich(
            observation.resolved_commit,
            observation.inventory,
            observation.pull_requests,
            observation.notes,
            observed_at,
        );
    }

    fn enrich(
        &mut self,
        commit: ComponentOutcome<ResolvedCommit>,
        inventory: ComponentOutcome<Inventory>,
        prs: ComponentOutcome<Vec<String>>,
        notes: Vec<String>,
        observed_at: &str,
    ) {
        if let ComponentOutcome::Fresh(head) = &commit {
            if self.inventory.status.is_fresh()
                && self.inventory.value.commit != head.sha
                && matches!(inventory, ComponentOutcome::NotRequested)
            {
                self.inventory.apply(
                    ComponentOutcome::Failed("Commit changed; inventory pending".into()),
                    observed_at,
                );
            }
            if self.resolved_commit.value.sha != head.sha
                && matches!(prs, ComponentOutcome::NotRequested)
            {
                self.pull_requests = Evidence::default();
            }
        }
        self.resolved_commit.apply(commit, observed_at);
        self.inventory.apply(inventory, observed_at);
        self.pull_requests.apply(prs, observed_at);
        self.notes = notes;
    }
}

// Merge a page ahead of the retained list, preserving handles for untouched records.
fn merge_page<T>(
    mut page: Records<T>,
    previous: &Records<T>,
    same: impl Fn(&T, &T) -> bool,
) -> Records<T> {
    let count = page.len();
    for old in previous.handles() {
        if !page.iter().take(count).any(|new| same(new, old)) {
            page.push_shared(old.clone());
        }
    }
    page
}

impl Repository {
    /// A comparison can succeed against a cached tag even when discovery failed.
    /// Keep that evidence, but do not claim membership until the list is verified.
    pub(crate) fn membership_status<'a>(
        &'a self,
        release: &'a Release,
        candidate: bool,
    ) -> &'a EvidenceState {
        if candidate && !self.upcoming.status.is_fresh() {
            return &self.upcoming.status;
        }
        if !self.releases.status.is_fresh() {
            return &self.releases.status;
        }
        if candidate && self.releases.value.is_empty() {
            return &EvidenceState::NotFetched;
        }
        &release.pull_requests.status
    }

    fn clear_comparison_above(&mut self, position: usize) {
        if position == 0 {
            if let Some(candidate) = self.upcoming.value.as_mut() {
                candidate.pull_requests = Evidence::default();
            }
        } else if self.releases.value[position - 1].pull_requests.status
            != EvidenceState::NotFetched
        {
            self.releases.value[position - 1].pull_requests = Evidence::default();
        }
    }

    /// Only comparisons whose preceding release changed need to be refetched.
    fn replace_releases(&mut self, values: Records<Release>, compared: &HashSet<String>) {
        let previous = std::mem::replace(&mut self.releases.value, values);
        if previous.first().map(Release::baseline)
            != self.releases.value.first().map(Release::baseline)
        {
            self.clear_comparison_above(0);
        }
        let old: HashMap<_, _> = previous
            .iter()
            .enumerate()
            .map(|(i, r)| (r.tag.as_str(), i))
            .collect();
        for i in 0..self.releases.value.len() {
            let r = &self.releases.value[i];
            if r.pull_requests.status == EvidenceState::NotFetched || compared.contains(&r.tag) {
                continue;
            }
            let prior = old.get(r.tag.as_str()).and_then(|n| previous.get(n + 1));
            if prior.map(Release::baseline) != self.releases.value.get(i + 1).map(Release::baseline)
            {
                self.clear_comparison_above(i + 1);
            }
        }
    }

    pub fn retain_releases(&mut self, seen: &HashSet<&str>) {
        let mut values = self.releases.value.clone();
        values.retain(|r| seen.contains(r.tag.as_str()));
        if !values.shared_with(&self.releases.value) {
            self.replace_releases(values, &HashSet::new());
        }
    }

    pub fn observe(&mut self, observation: RepositoryObservation, observed_at: &str) {
        match observation.releases {
            ComponentOutcome::Fresh(observations) => {
                let mut values = Records::default();
                let mut compared = HashSet::new();
                for patch in observations {
                    let old =
                        self.releases.value.handles().find(|r| {
                            r.identity() == (&patch.tag, &patch.published_at, &patch.url)
                        });
                    if let Some(old) = old
                        && observation.merge_releases
                        && matches!(patch.resolved_commit, ComponentOutcome::NotRequested)
                        && matches!(patch.inventory, ComponentOutcome::NotRequested)
                        && matches!(patch.pull_requests, ComponentOutcome::NotRequested)
                        && patch.notes.is_empty()
                    {
                        values.push_shared(old.clone());
                        continue;
                    }
                    if !matches!(patch.pull_requests, ComponentOutcome::NotRequested) {
                        compared.insert(patch.tag.clone());
                    }
                    let mut release = old.map(|r| r.as_ref().clone()).unwrap_or_default();
                    release.observe(patch, observed_at);
                    values.push(release);
                }
                if observation.merge_releases {
                    values = merge_page(values, &self.releases.value, |a, b| a.tag == b.tag);
                    values.sort_by(|a, b| {
                        b.published_at
                            .cmp(&a.published_at)
                            .then_with(|| a.tag.cmp(&b.tag))
                    });
                }
                self.replace_releases(values, &compared);
                self.releases.status = EvidenceState::Fresh {
                    observed_at: observed_at.into(),
                };
            }
            ComponentOutcome::Failed(error) => self
                .releases
                .apply(ComponentOutcome::Failed(error), observed_at),
            ComponentOutcome::NotRequested => (),
        }
        if let Some(patch) = observation.release_detail
            && let Some(i) = self.releases.value.iter().position(|r| r.tag == patch.tag)
        {
            if matches!(&patch.resolved_commit, ComponentOutcome::Fresh(head) if head.sha != self.releases.value[i].resolved_commit.value.sha)
            {
                self.clear_comparison_above(i);
            }
            self.releases.value[i].enrich(
                patch.resolved_commit,
                patch.inventory,
                patch.pull_requests,
                patch.notes,
                observed_at,
            );
        }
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
        let advisories = match observation.advisories {
            ComponentOutcome::Fresh(page) => {
                let mut values = Records::from(page);
                if observation.merge_advisories {
                    values = merge_page(values, &self.advisories.value, |a, b| {
                        a.id == b.id && a.package == b.package && a.ecosystem == b.ecosystem
                    });
                }
                ComponentOutcome::Fresh(values)
            }
            ComponentOutcome::Failed(error) => ComponentOutcome::Failed(error),
            ComponentOutcome::NotRequested => ComponentOutcome::NotRequested,
        };
        self.advisories.apply(advisories, observed_at);
        let deployments = match observation.deployments {
            ComponentOutcome::Fresh(page) => {
                let mut values = Records::from(page);
                if observation.merge_deployments {
                    values = merge_page(values, &self.deployments.value, |a, b| a.id == b.id);
                    values.sort_by(|a, b| b.created_at.cmp(&a.created_at));
                }
                ComponentOutcome::Fresh(values)
            }
            ComponentOutcome::Failed(error) => ComponentOutcome::Failed(error),
            ComponentOutcome::NotRequested => ComponentOutcome::NotRequested,
        };
        self.deployments.apply(deployments, observed_at);
        if !observation.notes.is_empty() {
            self.notes = observation.notes;
        }
    }
}

pub struct InternalDependency<'a> {
    pub dependency: &'a Dependency,
    pub repositories: Vec<&'a str>,
}

pub fn internal_dependencies<'a>(
    release: &'a Release,
    repositories: impl IntoIterator<Item = &'a Repository> + Copy,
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
                .into_iter()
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
