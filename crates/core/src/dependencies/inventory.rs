use super::*;
use crate::package::PackageKey;

impl Link {
    fn manifest(&mut self, repo: &str, inventory: &Evidence<Inventory>, path: &str) {
        if let EvidenceState::Fresh { observed_at } = &inventory.status {
            self.manifest = Some(Box::new(Manifest {
                repo: repo.into(),
                commit: inventory.value.commit.clone(),
                path: path.into(),
                observed_at: observed_at.clone(),
            }));
        }
    }
}

pub fn service_id(repo: &str) -> String {
    format!("service:{repo}")
}
pub fn deployment_id(repo: &str, d: &Deployment) -> String {
    let key = d.id.map_or_else(
        || serde_json::json!([d.environment, d.sha, d.reference, d.created_at]).to_string(),
        |id| id.to_string(),
    );
    serde_json::json!(["deployment", repo, key]).to_string()
}
pub fn release_id(repo: &str, release: &Release, candidate: bool) -> String {
    let kind = if candidate { "candidate" } else { "published" };
    serde_json::json!(["release", repo, kind, release.tag]).to_string()
}
fn package_id(key: &PackageKey, version: &str, resolved: bool) -> String {
    serde_json::json!(["package", key.ecosystem(), key.name(), version, resolved]).to_string()
}

#[derive(Default)]
pub struct Ownership(BTreeMap<PackageKey, BTreeSet<String>>);
impl Ownership {
    pub fn new<'a>(repos: impl IntoIterator<Item = &'a Repository>) -> Self {
        let mut index = Self::default();
        for repo in repos {
            for (r, _) in inspected(repo).filter(|(r, _)| r.inventory.status.is_fresh()) {
                for p in &r.inventory.value.packages {
                    index
                        .0
                        .entry(PackageKey::new(&p.ecosystem, &p.name))
                        .or_default()
                        .insert(repo.name.clone());
                }
            }
        }
        index
    }
    pub fn owners(&self, d: &Dependency) -> impl Iterator<Item = &String> {
        self.0
            .get(&PackageKey::new(&d.ecosystem, &d.name))
            .into_iter()
            .flatten()
    }
}

fn inspected(repo: &Repository) -> impl Iterator<Item = (&Release, bool)> {
    repo.upcoming
        .value
        .iter()
        .filter(|_| repo.upcoming.status.is_fresh())
        .map(|r| (r, true))
        .chain(
            repo.releases
                .value
                .iter()
                .filter(|_| repo.releases.status.is_fresh())
                .map(|r| (r, false)),
        )
}

impl Index {
    pub(super) fn inventory(&mut self, repos: &Records<Repository>, explore: bool) {
        self.ownership = Ownership::new(repos);
        let mut manifests: BTreeMap<String, BTreeMap<_, _>> = BTreeMap::new();
        for repo in repos {
            let service = service_id(&repo.name);
            self.node(
                &service,
                "Service",
                &repo.name,
                "Tracked repository",
                Some(&repo.name),
            );
            let mut attempts = BTreeMap::<&str, Vec<&Deployment>>::new();
            if explore && repo.deployments.status.is_fresh() {
                for d in &repo.deployments.value {
                    if !d.sha.is_empty() {
                        attempts.entry(&d.sha).or_default().push(d);
                    }
                }
            }
            for (release, candidate) in inspected(repo) {
                if candidate && release.inventory.status.is_fresh() {
                    for d in &release.inventory.value.dependencies {
                        let owners: Vec<_> = self.ownership.owners(d).cloned().collect();
                        let status = if owners.len() > 1 {
                            "Ambiguous"
                        } else {
                            "Identity match"
                        };
                        for owner in owners.iter().filter(|s| **s != repo.name) {
                            self.link(
                                &service,
                                &service_id(owner),
                                "Consumes",
                                &format!(
                                    "{} · {} {} · {} · {}",
                                    release.tag, d.name, d.version, d.ecosystem, d.evidence
                                ),
                                status,
                            )
                            .manifest(
                                &repo.name,
                                &release.inventory,
                                &d.evidence,
                            );
                        }
                    }
                }
                if !explore {
                    continue;
                }
                let id = release_id(&repo.name, release, candidate);
                self.node(
                    &id,
                    if candidate { "Candidate" } else { "Release" },
                    &format!("{} · {}", repo.name, release.tag),
                    &release.published_at,
                    Some(&repo.name),
                );
                if candidate
                    || repo
                        .releases
                        .value
                        .first()
                        .is_some_and(|r| r.tag == release.tag)
                {
                    self.link(
                        &service,
                        &id,
                        if candidate { "Candidate" } else { "Latest" },
                        &release.tag,
                        "Observed",
                    );
                }
                if release.resolved_commit.status.is_fresh() {
                    for d in attempts
                        .get(release.resolved_commit.value.sha.as_str())
                        .into_iter()
                        .flatten()
                    {
                        let key = deployment_id(&repo.name, d);
                        self.node(
                            &key,
                            "Deployment",
                            &format!("{} · {}", d.environment, d.state),
                            &d.created_at,
                            Some(&repo.name),
                        );
                        self.link(
                            &id,
                            &key,
                            "Attempt",
                            &format!("{} · {}", d.sha, d.created_at),
                            "Observed",
                        );
                    }
                }
                if repo.membership_status(release, candidate).is_fresh() {
                    for pr in &release.pull_requests.value {
                        self.node(pr, "Reference", pr, "Missing work detail", None);
                        self.link(&id, pr, "Includes", &release.tag, "Observed");
                    }
                }
                if !release.inventory.status.is_fresh() {
                    continue;
                }
                let inv = &release.inventory.value;
                for p in &inv.packages {
                    if let Some(version) = p
                        .version
                        .as_deref()
                        .filter(|v| !v.is_empty() && !inv.commit.is_empty())
                    {
                        let pkg =
                            package_id(&PackageKey::new(&p.ecosystem, &p.name), version, true);
                        self.node(
                            &pkg,
                            "Package",
                            &format!("{} {version}", p.name),
                            &p.ecosystem,
                            None,
                        );
                        self.link(&id, &pkg, "Produces", &p.evidence, "Observed")
                            .manifest(&repo.name, &release.inventory, &p.evidence);
                        manifests
                            .entry(pkg)
                            .or_default()
                            .insert((&repo.name, &inv.commit, &p.evidence), &release.inventory);
                    }
                }
                for d in &inv.dependencies {
                    let pkg = package_id(
                        &PackageKey::new(&d.ecosystem, &d.name),
                        &d.version,
                        d.resolved,
                    );
                    self.node(
                        &pkg,
                        "Package",
                        &format!("{} {}", d.name, d.version),
                        &d.ecosystem,
                        None,
                    );
                    self.link(
                        &id,
                        &pkg,
                        if d.resolved { "Inventory" } else { "Declares" },
                        &d.evidence,
                        "Observed",
                    )
                    .manifest(&repo.name, &release.inventory, &d.evidence);
                }
            }
        }
        // Only the unique exact version's own manifest establishes transitive edges.
        for (pkg, versions) in manifests {
            if versions.len() != 1 {
                continue;
            }
            for ((repo, _, path), inv) in versions {
                for d in inv
                    .value
                    .dependencies
                    .iter()
                    .filter(|d| d.evidence == *path)
                {
                    self.link(
                        &pkg,
                        &package_id(
                            &PackageKey::new(&d.ecosystem, &d.name),
                            &d.version,
                            d.resolved,
                        ),
                        "Declares",
                        &format!("{repo} · {path}"),
                        "Observed",
                    )
                    .manifest(repo, inv, path);
                }
            }
        }
    }
}
