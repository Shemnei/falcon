pub use crate::checks::{Check, CheckSource, Checks, Ci, CiSummary};
pub use crate::records::Records;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub repositories: Vec<String>,
    pub release_branches: BTreeMap<String, String>,
    pub jira: Option<JiraConfig>,
    pub linear: Option<LinearConfig>,
    pub users: Vec<Developer>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JiraConfig {
    pub base_url: String,
    pub projects: Vec<String>,
    pub email_env: String,
    pub token_env: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinearConfig {
    pub teams: Vec<String>,
    pub token_env: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Developer {
    pub name: String,
    pub github: Vec<String>,
    pub jira: Vec<String>,
    pub linear: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Ticket,
    PullRequest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Source {
    GitHub,
    Jira,
    Linear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stage {
    Backlog,
    Ready,
    InProgress,
    Review,
    Done,
}

impl Stage {
    pub const ALL: [Self; 5] = [
        Self::Backlog,
        Self::Ready,
        Self::InProgress,
        Self::Review,
        Self::Done,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Backlog => "Backlog",
            Self::Ready => "Ready",
            Self::InProgress => "In progress",
            Self::Review => "Review",
            Self::Done => "Done",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub key: String,
    pub title: String,
    pub url: String,
    pub source: Source,
    pub kind: Kind,
    pub scope: String,
    pub stage: Stage,
    pub source_status: String,
    pub people: Vec<String>,
    pub description: String,
    pub updated_at: String,
    pub checks: Option<Checks>,
    #[serde(deserialize_with = "read_item_raw")]
    pub raw: serde_json::Value,
}

// Old observations had no reliable binding between provider arrays and head.
// Never expose them as evidence, including via the detail API's raw fields.
fn read_item_raw<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<serde_json::Value, D::Error> {
    let mut raw = serde_json::Value::deserialize(deserializer)?;
    if let Some(fields) = raw.as_object_mut() {
        for key in [
            "statusCheckRollup",
            "statusContexts",
            "mergeStateStatus",
            "githubPendingstatusCheckRollup",
            "githubPendingstatusContexts",
        ] {
            fields.remove(key);
        }
    }
    Ok(raw)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Relation {
    Related,
    Implements,
    DependsOn,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Edge {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
    pub from: String,
    pub to: String,
    pub relation: Relation,
    pub evidence: String,
}

pub enum DependencyCondition<'a> {
    Merged,
    MergedDefault,
    Deployed(&'a str),
}

impl<'a> DependencyCondition<'a> {
    pub fn parse(token: &'a str) -> Option<Self> {
        match token {
            "@merged" => Some(Self::Merged),
            "@merged(default)" => Some(Self::MergedDefault),
            _ => token
                .strip_prefix("@deployed(")?
                .strip_suffix(')')
                .filter(|env| !env.trim().is_empty() && !env.contains(['(', ')']))
                .map(Self::Deployed),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Dependency {
    pub ecosystem: String,
    pub name: String,
    pub version: String,
    pub resolved: bool,
    pub evidence: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Release {
    pub tag: String,
    pub url: String,
    pub published_at: String,
    pub resolved_commit: Evidence<ResolvedCommit>,
    pub inventory: Evidence<Inventory>,
    pub pull_requests: Evidence<Vec<String>>,
    pub notes: Vec<String>,
}

/// A ref resolved for one delivery run, independently of inventory coverage.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ResolvedCommit {
    pub sha: String,
    /// Missing tree metadata prevents inventory reads, not commit comparisons.
    pub tree_sha: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Inventory {
    pub commit: String,
    pub dependencies: Vec<Dependency>,
    pub packages: Vec<Package>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Package {
    pub ecosystem: String,
    pub name: String,
    pub version: Option<String>,
    pub evidence: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Advisory {
    pub id: String,
    pub package: String,
    pub ecosystem: String,
    pub vulnerable_range: String,
    pub patched_version: Option<String>,
    pub severity: String,
    pub state: String,
    pub url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Deployment {
    #[serde(default)]
    pub observed_success: bool,
    /// Commits observed in the deployed revision's bounded history.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ancestors: Vec<String>,
    /// Older cached observations predate source IDs; retained until refreshed.
    #[serde(default)]
    pub id: Option<u64>,
    pub environment: String,
    pub sha: String,
    pub reference: String,
    pub state: String,
    pub created_at: String,
    pub url: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Repository {
    pub name: String,
    pub releases: Evidence<Records<Release>>,
    pub upcoming: Evidence<Option<Release>>,
    pub advisories: Evidence<Records<Advisory>>,
    pub deployments: Evidence<Records<Deployment>>,
    pub notes: Vec<String>,
}

/// Source reads are patches, never replacement persisted repositories.
#[derive(Clone, Debug, Default)]
pub enum ComponentOutcome<T> {
    #[default]
    NotRequested,
    Fresh(T),
    Failed(String),
}

impl<T> ComponentOutcome<T> {
    fn error(&self) -> Option<&str> {
        match self {
            Self::Failed(message) => Some(message),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "state")]
pub enum EvidenceState {
    #[default]
    NotFetched,
    Fresh {
        observed_at: String,
    },
    Failed {
        error: String,
        last_success: Option<String>,
    },
}

impl EvidenceState {
    pub fn error(&self) -> Option<&str> {
        match self {
            Self::Failed { error, .. } => Some(error),
            _ => None,
        }
    }
    pub fn is_fresh(&self) -> bool {
        matches!(self, Self::Fresh { .. })
    }

    pub fn last_success(&self) -> Option<&str> {
        match self {
            Self::Fresh { observed_at } => Some(observed_at),
            Self::Failed { last_success, .. } => last_success.as_deref(),
            Self::NotFetched => None,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Evidence<T> {
    pub value: T,
    pub status: EvidenceState,
}

impl<T> Evidence<T> {
    pub fn apply(&mut self, outcome: ComponentOutcome<T>, observed_at: &str) {
        match outcome {
            ComponentOutcome::NotRequested => {}
            ComponentOutcome::Fresh(value) => {
                self.value = value;
                self.status = EvidenceState::Fresh {
                    observed_at: observed_at.into(),
                };
            }
            ComponentOutcome::Failed(error) => {
                self.status = EvidenceState::Failed {
                    error,
                    last_success: self.status.last_success().map(str::to_owned),
                };
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ReleaseObservation {
    pub tag: String,
    pub url: String,
    pub published_at: String,
    pub resolved_commit: ComponentOutcome<ResolvedCommit>,
    pub inventory: ComponentOutcome<Inventory>,
    pub pull_requests: ComponentOutcome<Vec<String>>,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct RepositoryObservation {
    /// Paginated source patches are upserts, not authoritative complete lists.
    pub merge_releases: bool,
    pub merge_deployments: bool,
    pub merge_advisories: bool,
    pub releases: ComponentOutcome<Vec<ReleaseObservation>>,
    /// Enrich one discovered tag without observing the release list.
    pub release_detail: Option<ReleaseObservation>,
    pub upcoming: ComponentOutcome<Option<ReleaseObservation>>,
    pub advisories: ComponentOutcome<Vec<Advisory>>,
    pub deployments: ComponentOutcome<Vec<Deployment>>,
    pub notes: Vec<String>,
}

fn delivery_errors<'a>(
    components: [(&str, Option<&str>); 4],
    releases: impl Iterator<Item = (&'a str, [Option<&'a str>; 3])>,
) -> Vec<String> {
    let mut errors = Vec::new();
    for (name, error) in components {
        if let Some(error) = error {
            errors.push(format!("{name}: {error}"));
        }
    }
    for (tag, outcomes) in releases {
        for (name, error) in ["commit resolution", "inventory", "included work"]
            .into_iter()
            .zip(outcomes)
        {
            if let Some(error) = error {
                errors.push(format!("{tag} {name}: {error}"));
            }
        }
    }
    errors
}

impl RepositoryObservation {
    /// Only errors from this read affect its job, independently of cached failures.
    pub fn errors(&self) -> Vec<String> {
        let releases = match &self.releases {
            ComponentOutcome::Fresh(rows) => rows.as_slice(),
            _ => &[],
        };
        let upcoming = match &self.upcoming {
            ComponentOutcome::Fresh(row) => row.as_ref(),
            _ => None,
        };
        delivery_errors(
            [
                ("releases", self.releases.error()),
                ("upcoming", self.upcoming.error()),
                ("advisories", self.advisories.error()),
                ("deployments", self.deployments.error()),
            ],
            releases
                .iter()
                .chain(&self.release_detail)
                .chain(upcoming)
                .map(|r| {
                    (
                        r.tag.as_str(),
                        [
                            r.resolved_commit.error(),
                            r.inventory.error(),
                            r.pull_requests.error(),
                        ],
                    )
                }),
        )
    }
}

impl Repository {
    pub fn errors(&self) -> Vec<String> {
        delivery_errors(
            [
                ("releases", self.releases.status.error()),
                ("upcoming", self.upcoming.status.error()),
                ("advisories", self.advisories.status.error()),
                ("deployments", self.deployments.status.error()),
            ],
            self.releases
                .value
                .iter()
                .chain(&self.upcoming.value)
                .map(|r| {
                    (
                        r.tag.as_str(),
                        [
                            r.resolved_commit.status.error(),
                            r.inventory.status.error(),
                            r.pull_requests.status.error(),
                        ],
                    )
                }),
        )
    }
}

/// A failed work-list read affects coverage for this source and scope only.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopeFailure {
    pub source: Source,
    pub scope: String,
    pub message: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Snapshot {
    /// Last cache refresh completion, not the timestamp of a historical observation.
    pub synced_at: String,
    pub items: Records<Item>,
    pub edges: Records<Edge>,
    pub repositories: Records<Repository>,
    pub errors: Vec<ScopeFailure>,
}

impl Snapshot {
    pub fn failed_scopes(&self) -> std::collections::HashSet<(Source, &str)> {
        self.errors
            .iter()
            .map(|e| (e.source, e.scope.as_str()))
            .collect()
    }
}

/// A committed manual scope-run observation, separate from the mutable cache.
#[derive(Clone, Debug)]
pub struct Observation {
    pub observed_at: chrono::DateTime<chrono::Utc>,
    pub snapshot: Snapshot,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum View {
    #[default]
    Kanban,
    List,
    Graph,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Filter {
    pub text: String,
    pub developer: Option<String>,
    pub tickets_first: bool,
    pub favorites_only: bool,
    pub include_done: bool,
    pub scope: String,
    pub view: View,
    pub group: Group,
    pub sort: Sort,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Group {
    #[default]
    Stage,
    Developer,
    Scope,
    Readiness,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sort {
    #[default]
    Updated,
    Title,
    TitleDescending,
    OldestUpdate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedView {
    pub path: String,
    pub params: BTreeMap<String, String>,
    pub filter: Option<Filter>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnLayout {
    pub order: Vec<String>,
    pub hidden: BTreeSet<String>,
    pub widths: BTreeMap<String, u16>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub favorites: BTreeSet<String>,
    pub filter: Filter,
    pub views: BTreeMap<String, SavedView>,
    pub columns: BTreeMap<String, ColumnLayout>,
    pub default_view: Option<String>,
}

impl Config {
    pub fn validate(&self) -> anyhow::Result<()> {
        let mut names = BTreeSet::new();
        let mut repositories = BTreeSet::new();
        for repo in &self.repositories {
            let parts: Vec<_> = repo.split('/').collect();
            anyhow::ensure!(
                parts.len() == 2
                    && parts.iter().all(|p| !p.is_empty()
                        && p.chars()
                            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))),
                "Invalid repository: {repo}"
            );
            anyhow::ensure!(
                repositories.insert(repo.to_lowercase()),
                "Duplicate repository: {repo}"
            );
        }
        for (repo, branch) in &self.release_branches {
            anyhow::ensure!(
                self.repositories.contains(repo),
                "Release branch configured for an excluded repository: {repo}"
            );
            anyhow::ensure!(
                !branch.trim().is_empty() && !branch.chars().any(char::is_whitespace),
                "Release branch for {repo} must be nonempty and contain no whitespace"
            );
        }
        for user in &self.users {
            anyhow::ensure!(
                user.name != crate::identity::UNMAPPED,
                "Developer name '{}' is reserved for unmapped work",
                user.name
            );
            anyhow::ensure!(
                !user.name.trim().is_empty() && names.insert(&user.name),
                "Developer names must be nonempty and unique"
            );
        }
        if let Some(jira) = &self.jira {
            let url = url::Url::parse(&jira.base_url)
                .map_err(|_| anyhow::anyhow!("Jira instance URL is invalid"))?;
            anyhow::ensure!(
                url.scheme() == "https"
                    && url.host_str().is_some()
                    && url.username().is_empty()
                    && url.password().is_none()
                    && url.query().is_none()
                    && url.fragment().is_none(),
                "Jira instance URL must use HTTPS, with no credentials, query or fragment"
            );
            validate_env(&jira.email_env)?;
            validate_env(&jira.token_env)?;
            for project in &jira.projects {
                anyhow::ensure!(
                    !project.is_empty()
                        && project
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_'),
                    "Invalid Jira project key"
                );
            }
        }
        if let Some(linear) = &self.linear {
            validate_env(&linear.token_env)?;
            anyhow::ensure!(
                linear.teams.iter().all(|t| !t.trim().is_empty()),
                "Linear team keys cannot be empty"
            );
        }
        Ok(())
    }
}

fn validate_env(name: &str) -> anyhow::Result<()> {
    anyhow::ensure!(
        !name.is_empty()
            && name
                .chars()
                .enumerate()
                .all(|(i, c)| c == '_' || c.is_ascii_alphabetic() || (i > 0 && c.is_ascii_digit())),
        "Invalid credential environment-variable name: {name}"
    );
    Ok(())
}
