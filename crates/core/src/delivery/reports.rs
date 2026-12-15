use super::dependency_changes;
use crate::{
    dependencies::{Index, Link, deployment_id, release_id, service_id},
    model::*,
    security::{Exposure, assess, exposure},
};
use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    collections::{BTreeSet, HashMap},
    sync::OnceLock,
};

#[derive(Serialize)]
pub struct Components<'a> {
    releases: &'a EvidenceState,
    upcoming: &'a EvidenceState,
    deployments: &'a EvidenceState,
    advisories: &'a EvidenceState,
}
#[derive(Serialize)]
pub struct Internal<'a> {
    dependency: &'a Dependency,
    repositories: Vec<&'a String>,
}
#[derive(Serialize)]
pub struct ReleaseReport<'a> {
    release: &'a Release,
    investigation: Investigation<'a>,
    exposure: Vec<Exposure>,
    matches: Vec<&'a [Dependency]>,
    internal: Vec<Internal<'a>>,
}
#[derive(Serialize)]
struct Investigation<'a> {
    previous: Option<&'a str>,
    sha: Option<&'a str>,
    #[serde(flatten)]
    work: Membership<'a>,
    coverage: &'a Coverage,
    membership_status: &'a EvidenceState,
    status: &'static str,
    requirements: &'a [Link],
    checks: &'a [String],
    changes: Option<&'a [String]>,
    gaps: &'a [String],
    attempts: Option<Vec<String>>,
}
#[derive(Serialize)]
struct DeploymentReport<'a> {
    #[serde(flatten)]
    attempt: &'a Deployment,
    release_tag: Option<&'a str>,
    outcome: &'a str,
}
fn deployment_outcome<'a>(repo: &Repository, d: &'a Deployment) -> &'a str {
    if !repo.deployments.status.is_fresh() {
        "Stale"
    } else if d.state.is_empty() {
        "Unknown"
    } else {
        &d.state
    }
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct RepositoryQuery {
    pub repo: String,
    pub developer: String,
    pub kind: String,
    pub tag: Option<String>,
    pub environment: Option<String>,
    pub deployment: Option<String>,
    pub page: usize,
    pub q: String,
}

/// Positions refer to one immutable, newest-first repository. A SHA shared
/// by multiple tags resolves to the newest verified release.
#[derive(Default)]
pub struct History {
    tags: HashMap<String, usize>,
    commits: HashMap<String, usize>,
    attempts: HashMap<String, Vec<usize>>,
    deployment_ids: OnceLock<HashMap<String, usize>>,
    environments: HashMap<String, Vec<usize>>,
    latest: Vec<usize>,
    rows: Vec<OnceLock<Box<Row>>>,
    fixes: OnceLock<Vec<Option<usize>>>,
}
impl History {
    pub fn new(repo: &Repository) -> Self {
        let mut h = Self::default();
        for (i, r) in repo.releases.value.iter().enumerate() {
            h.tags.entry(r.tag.clone()).or_insert(i);
            h.rows.push(OnceLock::new());
            let sha = &r.resolved_commit.value.sha;
            if repo.releases.status.is_fresh()
                && r.resolved_commit.status.is_fresh()
                && !sha.is_empty()
            {
                h.commits.entry(sha.clone()).or_insert(i);
            }
        }
        let mut seen = BTreeSet::new();
        for (i, d) in repo.deployments.value.iter().enumerate() {
            if seen.insert(d.environment.to_lowercase()) {
                h.latest.push(i);
            }
            h.attempts.entry(d.sha.clone()).or_default().push(i);
            h.environments
                .entry(d.environment.clone())
                .or_default()
                .push(i);
        }
        h
    }
    fn for_commit(&self, sha: &str) -> &[usize] {
        self.attempts.get(sha).map_or(&[], Vec::as_slice)
    }
    fn matched<'a>(&self, repo: &'a Repository, d: &Deployment) -> Option<&'a str> {
        self.commits
            .get(&d.sha)
            .map(|&i| repo.releases.value[i].tag.as_str())
    }
    pub fn row(
        &self,
        repo: &Repository,
        index: &Index,
        items: &crate::query::WorkIndex,
        i: usize,
    ) -> &Row {
        self.rows[i].get_or_init(|| Box::new(Row::indexed(repo, index, items, Some(i), self)))
    }
}

#[derive(Serialize)]
struct PublishedRelease<'a> {
    tag: &'a str,
    published_at: &'a str,
    inventory: &'a EvidenceState,
    status: &'static str,
    prs: Option<usize>,
    exposure: Vec<Exposure>,
}
#[derive(Serialize)]
pub struct RepositoryReport<'a> {
    name: &'a str,
    notes: &'a [String],
    components: Components<'a>,
    advisories: &'a Records<Advisory>,
    deployments: Vec<DeploymentReport<'a>>,
    releases: Vec<ReleaseReport<'a>>,
    release_count: usize,
    deployment_count: usize,
    environment_counts: HashMap<&'a str, usize>,
    published: Vec<PublishedRelease<'a>>,
    page: usize,
    pages: usize,
    page_size: usize,
    upcoming: Option<ReleaseReport<'a>>,
    latest_attempts: Vec<&'a str>,
    fixes: Vec<Option<&'a str>>,
    consumers: &'a BTreeSet<String>,
}
pub fn repository<'a>(
    repo: &'a Repository,
    index: &'a Index,
    candidate: &'a Row,
    history: &'a History,
    items: &'a crate::query::WorkIndex,
    filter: Option<WorkFilter<'_>>,
    q: &RepositoryQuery,
) -> RepositoryReport<'a> {
    const SIZE: usize = 10;
    let row = |i| history.row(repo, index, items, i);
    let published = &repo.releases.value;
    let deployments = &repo.deployments.value;
    let selected = q.deployment.as_ref().and_then(|id| {
        history
            .deployment_ids
            .get_or_init(|| {
                deployments
                    .iter()
                    .enumerate()
                    .map(|(i, d)| (deployment_id(&repo.name, d), i))
                    .collect()
            })
            .get(id)
            .copied()
    });
    let tag = q
        .tag
        .as_ref()
        .and_then(|tag| history.tags.get(tag))
        .copied();
    let selected_release = selected
        .and_then(|i| history.commits.get(&deployments[i].sha).copied())
        .or(tag);
    let release_sha = if q.tag.is_some() {
        tag.and_then(|i| row(i).sha.as_deref())
    } else {
        candidate.sha.as_deref()
    };
    let attempts = match q.kind.as_str() {
        "deployments" => q
            .environment
            .as_ref()
            .and_then(|e| history.environments.get(e))
            .map_or(&[][..], Vec::as_slice),
        "release" => release_sha.map_or(&[][..], |sha| history.for_commit(sha)),
        _ => &history.latest,
    };
    let paging_attempts = matches!(q.kind.as_str(), "deployments" | "release");
    let count = if paging_attempts {
        attempts.len()
    } else {
        published.len()
    };
    let pages = count.div_ceil(SIZE).max(1);
    let page = q.page.min(pages - 1);
    let range = page * SIZE..((page + 1) * SIZE).min(count);
    let mut positions = if paging_attempts {
        attempts[range.clone()].to_vec()
    } else {
        attempts.to_vec()
    };
    if let Some(i) = selected
        && !positions.contains(&i)
    {
        positions.push(i);
    }
    let inspect = |r: &'a Release, fresh: bool, row: &'a Row, positions: &[usize]| {
        let internal = if fresh && r.inventory.status.is_fresh() {
            r.inventory
                .value
                .dependencies
                .iter()
                .filter_map(|dependency| {
                    let repositories: Vec<_> = index.ownership.owners(dependency).collect();
                    (!repositories.is_empty()).then_some(Internal {
                        dependency,
                        repositories,
                    })
                })
                .collect()
        } else {
            vec![]
        };
        ReleaseReport {
            release: r,
            investigation: Investigation {
                previous: row.previous.as_deref(),
                sha: row.sha.as_deref(),
                work: row.membership(filter),
                coverage: &row.coverage,
                membership_status: repo.membership_status(r, row.candidate),
                status: row.status,
                requirements: &row.requirements,
                checks: &row.checks,
                changes: row.changes.as_deref(),
                gaps: &row.gaps,
                attempts: row.sha.as_ref().map(|sha| {
                    positions
                        .iter()
                        .map(|&i| &deployments[i])
                        .filter(|d| &d.sha == sha)
                        .map(|d| deployment_id(&repo.name, d))
                        .collect()
                }),
            },
            exposure: row.alerts.iter().map(|a| a.exposure).collect(),
            matches: row.alerts.iter().map(|a| a.matches.as_slice()).collect(),
            internal,
        }
    };
    let mut releases = BTreeSet::new();
    match q.kind.as_str() {
        "browse" => releases.extend(range.clone()),
        "release" | "deployments" => (),
        "environments" => releases.extend(
            positions
                .iter()
                .filter_map(|&i| history.commits.get(&deployments[i].sha)),
        ),
        "palette" => {
            let terms: Vec<_> = q.q.split_whitespace().collect();
            let matches =
                |s: &str| terms.is_empty() || terms.iter().any(|t| s.to_lowercase().contains(t));
            releases.extend(
                published
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| {
                        matches(&r.tag)
                            || matches(&r.url)
                            || r.inventory
                                .value
                                .dependencies
                                .iter()
                                .any(|d| matches(&d.name) || matches(&d.version))
                    })
                    .take(SIZE)
                    .map(|(i, _)| i),
            );
            positions = deployments
                .iter()
                .enumerate()
                .filter(|(_, d)| {
                    matches(&d.environment)
                        || matches(&d.reference)
                        || matches(&d.sha)
                        || matches(&d.url)
                })
                .take(SIZE)
                .map(|(i, _)| i)
                .collect();
        }
        _ if !published.is_empty() => {
            releases.insert(0);
        }
        _ => (),
    }
    releases.extend(selected_release);
    let releases = releases
        .into_iter()
        .map(|i| {
            inspect(
                &published[i],
                repo.releases.status.is_fresh(),
                row(i),
                &positions,
            )
        })
        .collect();
    let fixes = if q.kind == "security" {
        history
            .fixes
            .get_or_init(|| {
                repo.advisories
                    .value
                    .iter()
                    .map(|a| {
                        if !repo.advisories.status.is_fresh() || !repo.releases.status.is_fresh() {
                            return None;
                        }
                        let mut affected = false;
                        (0..published.len()).rev().find(|&i| {
                            let result = exposure(&published[i], a);
                            affected |= result == Exposure::Affected;
                            affected && result == Exposure::Unaffected
                        })
                    })
                    .collect()
            })
            .iter()
            .map(|fix| fix.map(|i| published[i].tag.as_str()))
            .collect()
    } else {
        vec![]
    };
    RepositoryReport {
        name: &repo.name,
        notes: &repo.notes,
        components: Components {
            releases: &repo.releases.status,
            upcoming: &repo.upcoming.status,
            deployments: &repo.deployments.status,
            advisories: &repo.advisories.status,
        },
        advisories: &repo.advisories.value,
        release_count: published.len(),
        environment_counts: history
            .environments
            .iter()
            .map(|(e, ids)| (e.as_str(), ids.len()))
            .collect(),
        deployment_count: if paging_attempts {
            attempts.len()
        } else {
            deployments.len()
        },
        page,
        pages,
        page_size: SIZE,
        published: if matches!(q.kind.as_str(), "releases" | "security") {
            range
                .map(|i| {
                    let r = &published[i];
                    let row = row(i);
                    PublishedRelease {
                        tag: &r.tag,
                        published_at: &r.published_at,
                        inventory: &r.inventory.status,
                        status: row.status,
                        prs: row.membership(filter).prs.map(|p| p.len()),
                        exposure: row.alerts.iter().map(|a| a.exposure).collect(),
                    }
                })
                .collect()
        } else {
            vec![]
        },
        deployments: positions
            .iter()
            .map(|&i| &deployments[i])
            .map(|attempt| DeploymentReport {
                attempt,
                release_tag: history.matched(repo, attempt),
                outcome: deployment_outcome(repo, attempt),
            })
            .collect(),
        releases,
        latest_attempts: candidate.attempts.iter().map(|d| d.id.as_str()).collect(),
        upcoming: repo
            .upcoming
            .value
            .as_ref()
            .filter(|_| q.kind != "deployments" && !(q.kind == "release" && q.tag.is_some()))
            .map(|r| inspect(r, repo.upcoming.status.is_fresh(), candidate, &positions)),
        fixes,
        consumers: &candidate.consumers,
    }
}

fn compare(
    repo: &Repository,
    current: Option<&Release>,
    base: Option<&Release>,
    candidate: bool,
) -> Option<Vec<String>> {
    if !repo.releases.status.is_fresh() || candidate && !repo.upcoming.status.is_fresh() {
        return None;
    }
    dependency_changes(base?, current?)
}

#[derive(Serialize)]
pub struct Attempt {
    pub id: String,
    pub environment: String,
    pub state: String,
    pub tag: Option<String>,
    pub sha: String,
    pub at: String,
    pub url: String,
}
#[derive(Serialize)]
pub struct Alert {
    pub advisory: Advisory,
    pub exposure: Exposure,
    pub matches: Vec<Dependency>,
}
#[derive(Serialize)]
pub struct Coverage {
    pub advisories: EvidenceState,
    pub deployments: EvidenceState,
    pub release: EvidenceState,
    pub inventory: Option<EvidenceState>,
    pub inventory_commit: Option<String>,
    pub work: Option<EvidenceState>,
    pub affected: usize,
    pub unknown: usize,
}

#[derive(Clone, Copy)]
pub struct WorkFilter<'a> {
    pub developer: Option<&'a Developer>,
    pub items: &'a crate::query::WorkIndex,
    pub index: &'a Index,
}

#[derive(Serialize)]
pub struct Membership<'a> {
    pub prs: Option<Cow<'a, [String]>>,
    tickets: Cow<'a, BTreeSet<String>>,
    cached_prs: Cow<'a, [String]>,
    filtered_out: bool,
}

#[derive(Serialize)]
pub struct Row {
    pub id: String,
    pub repo: String,
    pub candidate: bool,
    pub tag: Option<String>,
    pub previous: Option<String>,
    pub published: String,
    pub sha: Option<String>,
    pub url: String,
    #[serde(skip)]
    pub prs: Option<Vec<String>>,
    #[serde(skip)]
    pub tickets: BTreeSet<String>,
    #[serde(skip)]
    cached_prs: Vec<String>,
    pub coverage: Coverage,
    pub checks: Vec<String>,
    pub requirements: Vec<Link>,
    pub changes: Option<Vec<String>>,
    pub consumers: BTreeSet<String>,
    #[serde(skip)]
    pub packages: BTreeSet<String>,
    pub attempts: Vec<Attempt>,
    pub alerts: Vec<Alert>,
    pub gaps: Vec<String>,
    pub status: &'static str,
}
impl Row {
    // Filtering narrows drilldowns, never the release-wide risks or coverage.
    // Match either endpoint of each implementation, not a transitive closure.
    pub fn membership(&self, filter: Option<WorkFilter<'_>>) -> Membership<'_> {
        let Some(filter) = filter else {
            return Membership {
                prs: self.prs.as_deref().map(Cow::Borrowed),
                tickets: Cow::Borrowed(&self.tickets),
                cached_prs: Cow::Borrowed(&self.cached_prs),
                filtered_out: false,
            };
        };
        let matches = |id: &str| {
            filter
                .items
                .item(id)
                .is_some_and(|item| filter.developer.is_some_and(|d| d.participates(item)))
        };
        let mut tickets = BTreeSet::new();
        let mut selected = vec![];
        let source = self.prs.as_ref().unwrap_or(&self.cached_prs);
        for id in source {
            let direct = matches(id);
            let mut include = direct;
            for link in filter
                .index
                .links(id)
                .filter(|l| l.relation == "Implements")
            {
                if direct || matches(&link.to) {
                    include = true;
                    if self.prs.is_some() {
                        tickets.insert(link.to.clone());
                    }
                }
            }
            if include {
                selected.push(id.clone());
            }
        }
        let filtered_out = !source.is_empty() && selected.is_empty();
        let (prs, cached_prs) = if self.prs.is_some() {
            (Some(Cow::Owned(selected)), Vec::new())
        } else {
            (None, selected)
        };
        Membership {
            prs,
            tickets: Cow::Owned(tickets),
            cached_prs: Cow::Owned(cached_prs),
            filtered_out,
        }
    }

    pub fn from_release(
        repo: &Repository,
        index: &Index,
        items: &crate::query::WorkIndex,
        position: Option<usize>,
    ) -> Self {
        Self::indexed(repo, index, items, position, &History::new(repo))
    }
    pub fn indexed(
        repo: &Repository,
        index: &Index,
        items: &crate::query::WorkIndex,
        position: Option<usize>,
        history: &History,
    ) -> Self {
        let candidate = position.is_none();
        let collection = if candidate {
            &repo.upcoming.status
        } else {
            &repo.releases.status
        };
        let current = match position {
            Some(i) => repo.releases.value.get(i),
            None => repo.upcoming.value.as_ref(),
        };
        let base = repo.releases.value.get(position.map_or(0, |i| i + 1));
        let mut gaps = Vec::new();
        for (name, state) in [
            ("Releases", &repo.releases.status),
            ("Deployments", &repo.deployments.status),
            ("Advisories", &repo.advisories.status),
        ] {
            coverage(&mut gaps, name, state);
        }
        if candidate {
            coverage(&mut gaps, "Candidate", collection);
        }
        if let Some(r) = current {
            coverage(&mut gaps, "Inventory", &r.inventory.status);
            coverage(&mut gaps, "Included work", &r.pull_requests.status);
            coverage(&mut gaps, "Commit", &r.resolved_commit.status);
            if let Some(base) = base {
                coverage(&mut gaps, "Baseline inventory", &base.inventory.status);
            } else if candidate && repo.releases.status.is_fresh() {
                gaps.push("No published release baseline".into());
            }
        } else if collection.is_fresh() {
            gaps.push("Candidate unavailable".into())
        }
        let fresh = current.filter(|_| collection.is_fresh());
        let prs = current
            .filter(|r| repo.membership_status(r, candidate).is_fresh())
            .map(|r| r.pull_requests.value.clone());
        let cached_prs = current
            .filter(|_| prs.is_none())
            .map(|r| r.pull_requests.value.clone())
            .unwrap_or_default();
        let mut tickets = BTreeSet::new();
        let mut checks = vec![];
        for id in prs.iter().flatten() {
            tickets.extend(
                index
                    .links(id)
                    .filter(|e| e.relation == "Implements")
                    .map(|e| e.to.clone()),
            );
            if let Some(item) = items.item(id) {
                let ci = item.ci();
                if ci == Some(Ci::Failed) || item.merge_status() == Some("DIRTY") {
                    checks.push(id.clone())
                }
                if let Some(outcome) = ci
                    && !matches!(outcome, Ci::Passed | Ci::Failed)
                {
                    gaps.push(format!("CI for {id}: {}", outcome.dimension()));
                }
            } else {
                gaps.push(format!("Missing PR: {id}"));
            }
        }
        for id in &tickets {
            if items.item(id).is_none() {
                gaps.push(format!("Missing ticket: {id}"));
            }
        }
        let requirements: Vec<_> = prs
            .iter()
            .flatten()
            .chain(&tickets)
            .flat_map(|id| index.links(id))
            .filter(|e| e.relation == "Requires" && e.status != "Satisfied")
            .cloned()
            .collect();
        let packages = fresh
            .filter(|r| r.inventory.status.is_fresh())
            .into_iter()
            .flat_map(|r| &r.inventory.value.dependencies)
            .map(|d| d.name.clone())
            .collect();
        let sha = fresh
            .filter(|r| {
                r.resolved_commit.status.is_fresh() && !r.resolved_commit.value.sha.is_empty()
            })
            .map(|r| r.resolved_commit.value.sha.clone());
        let mut seen = BTreeSet::new();
        let positions = if candidate {
            history.latest.as_slice()
        } else {
            sha.as_deref().map_or(&[][..], |s| history.for_commit(s))
        };
        let attempts: Vec<_> = positions
            .iter()
            .map(|&i| &repo.deployments.value[i])
            .filter(|d| seen.insert(d.environment.to_lowercase()))
            .map(|d| {
                let tag = history.matched(repo, d).map(str::to_owned);
                Attempt {
                    id: deployment_id(&repo.name, d),
                    environment: d.environment.clone(),
                    state: deployment_outcome(repo, d).to_owned(),
                    tag,
                    sha: d.sha.clone(),
                    at: d.created_at.clone(),
                    url: d.url.clone(),
                }
            })
            .collect();
        let alerts: Vec<_> = repo
            .advisories
            .value
            .iter()
            .map(|a| {
                let (exposure, matches) = match fresh {
                    Some(r) if repo.advisories.status.is_fresh() => assess(r, a),
                    _ => (Exposure::Unknown, vec![]),
                };
                Alert {
                    advisory: a.clone(),
                    exposure,
                    matches: matches.into_iter().cloned().collect(),
                }
            })
            .collect();
        let coverage = Coverage {
            advisories: repo.advisories.status.clone(),
            deployments: repo.deployments.status.clone(),
            release: collection.clone(),
            inventory: current.map(|r| r.inventory.status.clone()),
            inventory_commit: fresh
                .filter(|r| r.inventory.status.is_fresh() && !r.inventory.value.commit.is_empty())
                .map(|r| r.inventory.value.commit.clone()),
            work: current.map(|r| repo.membership_status(r, candidate).clone()),
            affected: alerts
                .iter()
                .filter(|a| a.exposure == Exposure::Affected)
                .count(),
            unknown: alerts
                .iter()
                .filter(|a| a.exposure == Exposure::Unknown)
                .count(),
        };
        let status = if requirements.iter().any(|e| e.status == "Blocked") {
            "Blocked"
        } else if !checks.is_empty() {
            "Checks failed"
        } else if attempts.iter().any(|d| {
            matches!(
                d.state.to_lowercase().as_str(),
                "failure" | "failed" | "error"
            )
        }) {
            "Deploy failed"
        } else if coverage.affected > 0 {
            "Affected"
        } else if !gaps.is_empty()
            || !requirements.is_empty()
            || coverage.unknown > 0
            || sha.is_none()
        {
            "Unknown"
        } else {
            "Clear"
        };
        Self {
            id: current.map_or_else(
                || service_id(&repo.name),
                |r| release_id(&repo.name, r, candidate),
            ),
            repo: repo.name.clone(),
            candidate,
            tag: current.map(|r| r.tag.clone()),
            previous: base.map(|r| r.tag.clone()),
            published: current.map(|r| r.published_at.clone()).unwrap_or_default(),
            sha,
            url: current.map(|r| r.url.clone()).unwrap_or_default(),
            prs,
            cached_prs,
            coverage,
            tickets,
            checks,
            requirements,
            changes: compare(repo, current, base, candidate),
            consumers: index.consumers(&repo.name),
            packages,
            attempts,
            alerts,
            gaps,
            status,
        }
    }
}
fn coverage(gaps: &mut Vec<String>, name: &str, state: &EvidenceState) {
    match state {
        EvidenceState::Fresh { .. } => (),
        EvidenceState::NotFetched => gaps.push(format!("{name} · not fetched")),
        EvidenceState::Failed {
            error,
            last_success,
        } => gaps.push(format!(
            "{name} · {}: {error}",
            if last_success.is_some() {
                "stale"
            } else {
                "unavailable"
            }
        )),
    }
}
