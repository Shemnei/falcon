//! Small, restartable GitHub jobs. Lists discover records; enrichment is separate.
use super::{GitHubCli, GitHubRead, delivery, text};
use anyhow::{Context, Result};
use falcon_core::model::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const PAGE_SIZE: usize = 25;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GitHubComponent {
    PullRequests,
    PullRequestDetails,
    Releases,
    ReleaseDetails,
    Upcoming,
    Deployments,
    Advisories,
}

impl GitHubComponent {
    pub const ALL: [Self; 7] = [
        Self::PullRequests,
        Self::Releases,
        Self::Upcoming,
        Self::Deployments,
        Self::Advisories,
        Self::PullRequestDetails,
        Self::ReleaseDetails,
    ];

    pub fn interval(self) -> i64 {
        match self {
            Self::PullRequests | Self::PullRequestDetails => 120,
            Self::Releases | Self::Upcoming | Self::Deployments => 300,
            Self::Advisories => 900,
            Self::ReleaseDetails => 3600,
        }
    }
}

/// A completed page and its continuation are committed in the same transaction.
/// `since` is frozen for the entire sweep; it is never advanced after a partial read.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GitHubCursor {
    pub page: usize,
    pub since: Option<String>,
    pub started: Option<String>,
    pub last_success: Option<String>,
    pub initialized: bool,
    pub fetched: usize,
    pub target: Option<String>,
    pub phase: usize,
    pub after: Option<String>,
    pub data: Value,
    pub page_size: usize,
    pub seen: Vec<String>,
    pub retry_after: std::collections::BTreeMap<String, i64>,
    pub continuations: std::collections::BTreeMap<String, Value>,
    pub full_scan: bool,
    pub reconciled_at: Option<String>,
    pub version: Option<String>,
}
impl GitHubCursor {
    pub fn defer_release(&mut self, tag: &str) {
        self.continuations.insert(
            tag.into(),
            json!({"phase":self.phase,"data":self.data.take(),"version":self.version.take()}),
        );
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GitHubProgress {
    pub component: GitHubComponent,
    pub cursor: GitHubCursor,
    pub next_due: i64,
}

pub struct GitHubJob {
    pub progress: GitHubProgress,
    pub target: Option<Item>,
}

pub fn run(job: &crate::Job) -> Result<crate::ScopeResult> {
    run_with(&GitHubCli, job)
}

fn run_with(client: &impl GitHubRead, job: &crate::Job) -> Result<crate::ScopeResult> {
    let plan = job.github.as_ref().context("Missing GitHub job")?;
    let mut progress = plan.progress.clone();
    let now = chrono::Utc::now();
    if progress.cursor.started.is_none() {
        progress.cursor.started = Some(now.to_rfc3339());
        progress.cursor.page = 1;
        progress.cursor.fetched = 0;
        progress.cursor.seen.clear();
        progress.cursor.full_scan = !progress.cursor.initialized
            || progress.cursor.since.is_none()
            || progress
                .cursor
                .reconciled_at
                .as_ref()
                .and_then(|at| at.parse::<chrono::DateTime<chrono::Utc>>().ok())
                .is_none_or(|at| now.signed_duration_since(at).num_hours() >= 24);
        if progress.cursor.full_scan {
            progress.cursor.since = None;
        }
    }
    let repo = &job.scope.scope;
    let size = if progress.cursor.page_size == 0 {
        PAGE_SIZE
    } else {
        progress.cursor.page_size
    };
    let mut result = crate::ScopeResult {
        items: vec![],
        repository: None,
        incremental: true,
        github: None,
    };
    let complete = match progress.component {
        GitHubComponent::PullRequests => {
            let records = client.get(&format!(
                "repos/{repo}/pulls?state=all&sort=updated&direction=desc&per_page={size}&page={}",
                progress.cursor.page
            ))?;
            let records = records.as_array().context("Expected pull request list")?;
            let mut boundary = false;
            for record in records {
                if before(record, progress.cursor.since.as_deref()) {
                    boundary = true;
                    break;
                }
                result.items.push(pull_request(repo, record));
            }
            progress.cursor.fetched += result.items.len();
            progress
                .cursor
                .seen
                .extend(result.items.iter().map(|i| i.id.clone()));
            records.len() < size || boundary
        }
        GitHubComponent::PullRequestDetails => {
            if let Some(item) = &plan.target {
                let (item, done) = enrich(client, item, &mut progress.cursor)?;
                result.items.push(item);
                done
            } else {
                true
            }
        }
        GitHubComponent::Releases => {
            let records = client.get(&format!(
                "repos/{repo}/releases?per_page={size}&page={}",
                progress.cursor.page
            ))?;
            let records = records.as_array().context("Expected release list")?;
            let known = !progress.cursor.full_scan
                && records.iter().any(|r| {
                    job.repository.as_ref().is_some_and(|repo| {
                        repo.releases
                            .value
                            .iter()
                            .any(|old| old.tag == text(r, "tag_name"))
                    })
                });
            let releases = records
                .iter()
                .filter(|r| r["draft"] != true && r["prerelease"] != true)
                .map(|r| ReleaseObservation {
                    tag: text(r, "tag_name"),
                    url: text(r, "html_url"),
                    published_at: text(r, "published_at"),
                    ..Default::default()
                })
                .collect::<Vec<_>>();
            progress.cursor.fetched += releases.len();
            progress
                .cursor
                .seen
                .extend(releases.iter().map(|r| r.tag.clone()));
            result.repository = Some(RepositoryObservation {
                releases: ComponentOutcome::Fresh(releases),
                merge_releases: true,
                ..Default::default()
            });
            records.len() < size || known
        }
        GitHubComponent::ReleaseDetails => {
            if let Some(repository) = &job.repository
                && let Some(tag) = progress.cursor.target.clone()
            {
                let baseline = repository
                    .releases
                    .value
                    .iter()
                    .position(|r| r.tag == tag)
                    .and_then(|i| repository.releases.value.get(i + 1))
                    .map(|r| r.tag.as_str());
                let (observation, done) = delivery::step_release(
                    client,
                    repo,
                    &tag,
                    baseline,
                    Some(repository),
                    &mut progress.cursor,
                )?;
                result.repository = Some(RepositoryObservation {
                    release_detail: Some(observation),
                    ..Default::default()
                });
                if let Some(at) = progress.cursor.retry_after.get(&tag)
                    && progress.cursor.phase < 3
                {
                    progress.next_due = *at;
                }
                if done {
                    progress.cursor.fetched += 1;
                }
                if !done {
                    if progress.next_due > now.timestamp() {
                        progress.cursor.defer_release(&tag);
                        progress.cursor.target = None;
                        progress.cursor.started = None;
                        progress.cursor.phase = 0;
                        progress.cursor.data = Value::Null;
                        progress.next_due = now.timestamp();
                    }
                    result.github = Some(progress);
                    return Ok(result);
                }
            }
            true
        }
        GitHubComponent::Upcoming => {
            let branch = if let Some(branch) = progress.cursor.target.clone() {
                branch
            } else {
                match job
                    .identity
                    .delivery
                    .as_ref()
                    .and_then(|d| d.release_branch.clone())
                {
                    Some(branch) => branch,
                    None => text(&client.get(&format!("repos/{repo}"))?, "default_branch"),
                }
            };
            progress.cursor.target = Some(branch.clone());
            let baseline = job
                .repository
                .as_ref()
                .and_then(|r| r.releases.value.first())
                .map(|r| r.tag.as_str());
            let (observation, done) = delivery::step_release(
                client,
                repo,
                &branch,
                baseline,
                job.repository.as_deref(),
                &mut progress.cursor,
            )?;
            result.repository = Some(RepositoryObservation {
                upcoming: ComponentOutcome::Fresh(Some(observation)),
                ..Default::default()
            });
            if !done {
                if let Some(at) = progress.cursor.retry_after.get(&branch)
                    && progress.cursor.phase < 3
                {
                    progress.next_due = *at;
                }
                result.github = Some(progress);
                return Ok(result);
            }
            done
        }
        GitHubComponent::Deployments => {
            if progress.cursor.data.is_null() {
                let records = client.get(&format!(
                    "repos/{repo}/deployments?per_page={size}&page={}",
                    progress.cursor.page
                ))?;
                let records = records.as_array().context("Expected deployment list")?;
                let known = !progress.cursor.full_scan
                    && records.iter().any(|r| {
                        job.repository.as_ref().is_some_and(|repo| {
                            repo.deployments
                                .value
                                .iter()
                                .any(|old| old.id == r["id"].as_u64())
                        })
                    });
                progress.cursor.data =
                    json!({"records":records,"index":0,"done":records.len() < size || known});
                result.github = Some(progress);
                return Ok(result);
            }
            let index = progress.cursor.data["index"].as_u64().unwrap_or_default() as usize;
            let records = progress.cursor.data["records"]
                .as_array()
                .context("Missing deployment page")?;
            let deployments = if let Some(record) = records.get(index) {
                delivery::deployment_records(
                    client,
                    repo,
                    std::slice::from_ref(record),
                    job.repository.as_deref(),
                )?
            } else {
                vec![]
            };
            progress.cursor.fetched += deployments.len();
            progress.cursor.seen.extend(
                deployments
                    .iter()
                    .filter_map(|d| d.id.map(|id| id.to_string())),
            );
            result.repository = Some(RepositoryObservation {
                deployments: ComponentOutcome::Fresh(deployments),
                merge_deployments: true,
                ..Default::default()
            });
            if index + 1 < records.len() {
                progress.cursor.data["index"] = json!(index + 1);
                result.github = Some(progress);
                return Ok(result);
            }
            let done = progress.cursor.data["done"] == true;
            progress.cursor.data = Value::Null;
            done
        }
        GitHubComponent::Advisories => {
            // This endpoint orders by update time, allowing an overlap-based delta.
            let mut path = format!(
                "repos/{repo}/dependabot/alerts?sort=updated&direction=desc&per_page={size}"
            );
            if let Some(after) = &progress.cursor.after {
                path.push_str("&after=");
                path.push_str(&urlencoding::encode(after));
            }
            let (records, next) = client.cursor_page(&path)?;
            anyhow::ensure!(
                next.is_none() || next != progress.cursor.after,
                "GitHub repeated the advisory cursor"
            );
            let last = next.is_none();
            progress.cursor.after = next;
            let records = records.as_array().context("Expected advisory list")?;
            let mut boundary = false;
            let records = records
                .iter()
                .take_while(|record| {
                    if before(record, progress.cursor.since.as_deref()) {
                        boundary = true;
                        false
                    } else {
                        true
                    }
                })
                .cloned()
                .collect::<Vec<_>>();
            progress.cursor.fetched += records.len();
            let advisories = delivery::advisory_records(&records);
            progress.cursor.seen.extend(
                advisories
                    .iter()
                    .map(|a| format!("{}:{}:{}", a.id, a.ecosystem, a.package)),
            );
            result.repository = Some(RepositoryObservation {
                advisories: ComponentOutcome::Fresh(advisories),
                merge_advisories: true,
                ..Default::default()
            });
            last || boundary
        }
    };
    if complete {
        progress.cursor.initialized = true;
        if progress.cursor.full_scan {
            progress.cursor.reconciled_at = progress.cursor.started.clone();
        }
        progress.cursor.last_success = progress.cursor.started.take();
        progress.cursor.since = progress
            .cursor
            .last_success
            .as_ref()
            .and_then(|at| at.parse::<chrono::DateTime<chrono::Utc>>().ok())
            .map(|at| (at - chrono::Duration::minutes(5)).to_rfc3339());
        progress.cursor.page = 1;
        progress.cursor.target = None;
        progress.cursor.phase = 0;
        progress.cursor.after = None;
        progress.cursor.data = Value::Null;
        progress.next_due = now.timestamp()
            + match progress.component {
                GitHubComponent::PullRequestDetails | GitHubComponent::ReleaseDetails => 0,
                component => component.interval(),
            };
    } else {
        progress.cursor.page += 1;
        progress.next_due = now.timestamp();
    }
    result.github = Some(progress);
    Ok(result)
}

fn before(record: &Value, since: Option<&str>) -> bool {
    let updated = record["updated_at"]
        .as_str()
        .and_then(|at| at.parse::<chrono::DateTime<chrono::Utc>>().ok());
    let since = since.and_then(|at| at.parse::<chrono::DateTime<chrono::Utc>>().ok());
    matches!((updated, since), (Some(updated), Some(since)) if updated < since)
}

pub(super) fn pull_request(repo: &str, pr: &Value) -> Item {
    let number = pr["number"].as_u64().unwrap_or_default();
    let state = if !pr["merged_at"].is_null() {
        "MERGED"
    } else if pr["state"] == "closed" {
        "CLOSED"
    } else {
        "OPEN"
    };
    // Keep the source-backed contract consumed by core; transport shapes stay here.
    let raw = json!({
        "id":pr["node_id"], "number":number, "title":pr["title"], "url":pr["html_url"],
        "body":pr["body"], "state":state, "isDraft":pr["draft"],
        "author":{"login":pr["user"]["login"]}, "assignees":pr["assignees"],
        "reviewRequests":pr["requested_reviewers"], "labels":pr["labels"],
        "createdAt":pr["created_at"], "closedAt":pr["closed_at"], "mergedAt":pr["merged_at"],
        "updatedAt":pr["updated_at"], "headRefOid":pr["head"]["sha"],
        "baseRefName":pr["base"]["ref"], "mergeCommit":{"oid":pr["merge_commit_sha"]},
        "defaultBranch":pr["base"]["repo"]["default_branch"]
    });
    let mut people = vec![text(&pr["user"], "login")];
    for key in ["assignees", "requested_reviewers"] {
        people.extend(
            pr[key]
                .as_array()
                .into_iter()
                .flatten()
                .map(|p| text(p, "login")),
        );
    }
    people.retain(|p| !p.is_empty());
    people.sort();
    people.dedup();
    Item {
        id: format!("github:{repo}#{number}"),
        key: format!("{repo}#{number}"),
        title: text(pr, "title"),
        url: text(pr, "html_url"),
        source: Source::GitHub,
        kind: Kind::PullRequest,
        scope: repo.into(),
        stage: if state != "OPEN" {
            Stage::Done
        } else if pr["draft"] == true {
            Stage::InProgress
        } else {
            Stage::Review
        },
        source_status: state.into(),
        people,
        description: text(pr, "body"),
        updated_at: text(pr, "updated_at"),
        checks: None,
        raw,
    }
}

/// Each invocation fetches at most one connection page. A huge PR cannot create
/// a huge GraphQL query or hold the entire organization hostage.
pub(super) fn enrich(
    client: &impl GitHubRead,
    item: &Item,
    cursor: &mut GitHubCursor,
) -> Result<(Item, bool)> {
    let mut item = item.clone();
    let repo = &item.scope;
    let number = item.raw["number"].as_u64().context("Missing PR number")?;
    let page = cursor.page.max(1);
    let size = if cursor.page_size == 0 {
        PAGE_SIZE
    } else {
        cursor.page_size
    };
    let phase = cursor.phase;
    let done = match phase {
        0 => {
            let (owner, name) = repo.split_once('/').context("Invalid repository")?;
            let query = format!(
                "query {{ repository(owner:{},name:{}) {{ pullRequest(number:{number}) {{ headRefOid additions deletions changedFiles mergeStateStatus reviewDecision }} }} }}",
                json!(owner),
                json!(name)
            );
            let response = client.graphql(&query)?;
            let value = &response["data"]["repository"]["pullRequest"];
            anyhow::ensure!(value.is_object(), "Pull request details unavailable");
            let sha = value["headRefOid"]
                .as_str()
                .filter(|s| !s.is_empty())
                .context("Missing PR head")?;
            anyhow::ensure!(
                item.raw["headRefOid"] == sha,
                "PR head changed; refresh discovery"
            );
            item.checks = Some(Checks {
                sha: sha.into(),
                merge_status: value["mergeStateStatus"].as_str().map(str::to_owned),
                rows: Vec::new(),
                complete: false,
            });
            for key in ["additions", "deletions", "changedFiles", "reviewDecision"] {
                item.raw[key] = value[key].clone();
            }
            true
        }
        1 => {
            let records = client.get(&format!(
                "repos/{repo}/issues/{number}/comments?per_page={size}&page={page}"
            ))?;
            let records = records.as_array().context("Expected comments")?;
            let values = records.iter().map(|r| json!({"id":r["id"],"body":r["body"],"author":{"login":r["user"]["login"]},"createdAt":r["created_at"],"updatedAt":r["updated_at"],"url":r["html_url"]})).collect();
            let done = records.len() < size;
            append(&mut item.raw, "comments", values, page == 1, done);
            done
        }
        2 | 3 => {
            let field = if phase == 2 {
                "reviews"
            } else {
                "timelineItems"
            };
            let selection = if phase == 2 {
                "author { login } state createdAt submittedAt"
            } else {
                "__typename ... on ReadyForReviewEvent { createdAt } ... on ConvertToDraftEvent { createdAt } ... on ReviewRequestedEvent { createdAt requestedReviewer { ... on User { login } } } ... on ReviewRequestRemovedEvent { createdAt requestedReviewer { ... on User { login } } }"
            };
            let types = if phase == 3 {
                ",itemTypes:[READY_FOR_REVIEW_EVENT,CONVERT_TO_DRAFT_EVENT,REVIEW_REQUESTED_EVENT,REVIEW_REQUEST_REMOVED_EVENT]"
            } else {
                ""
            };
            let after = cursor
                .after
                .as_ref()
                .map(|s| format!(",after:{}", json!(s)))
                .unwrap_or_default();
            let owner_repo = repo.split_once('/').context("Invalid repository")?;
            let query = format!(
                "query {{ repository(owner:{},name:{}) {{ pullRequest(number:{number}) {{ {field}(first:{size}{after}{types}) {{ pageInfo {{ hasNextPage endCursor }} nodes {{ {selection} }} }} }} }} }}",
                json!(owner_repo.0),
                json!(owner_repo.1)
            );
            let value = client.graphql(&query)?;
            let connection = &value["data"]["repository"]["pullRequest"][field];
            let records = connection["nodes"]
                .as_array()
                .context("Missing PR connection")?;
            let key = if phase == 2 {
                "reviews"
            } else {
                "reviewTimeline"
            };
            let done = connection["pageInfo"]["hasNextPage"] == false;
            append(
                &mut item.raw,
                key,
                records.clone(),
                cursor.after.is_none(),
                done,
            );
            cursor.after = if done {
                None
            } else {
                Some(
                    connection["pageInfo"]["endCursor"]
                        .as_str()
                        .context("Missing connection cursor")?
                        .to_owned(),
                )
            };
            if phase == 2 {
                if done {
                    item.raw["reviewEvents"] = item.raw["reviews"].clone();
                    // Publish reviewer membership with the reviews, even if a
                    // later timeline or CI page fails.
                    item.people = std::iter::once(&item.raw["author"]["login"])
                        .chain(["assignees", "reviewRequests"].into_iter().flat_map(|key| {
                            item.raw[key]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .map(|p| &p["login"])
                        }))
                        .chain(
                            item.raw["reviews"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .map(|r| &r["author"]["login"]),
                        )
                        .filter_map(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .collect();
                    item.people.sort();
                    item.people.dedup();
                }
                item.raw["completeReviews"] = done.into();
            }
            if phase == 3 {
                item.raw["completeTimeline"] = done.into();
            }
            done
        }
        4 | 5 => {
            let checks = item.checks.as_mut().context("Missing PR detail session")?;
            let sha = &checks.sha;
            anyhow::ensure!(
                item.raw["headRefOid"] == *sha && !checks.complete,
                "Invalid PR detail session"
            );
            let (endpoint, key, source) = if phase == 4 {
                ("check-runs", "check_runs", CheckSource::CheckRun)
            } else {
                ("status", "statuses", CheckSource::CommitStatus)
            };
            let value = client.get(&format!(
                "repos/{repo}/commits/{sha}/{endpoint}?per_page={size}&page={page}"
            ))?;
            let records = value[key].as_array().context("Missing PR checks")?;
            checks.rows.extend(records.iter().map(|r| {
                let (name, status, url) = match source {
                    CheckSource::CheckRun => (
                        "name",
                        r["conclusion"].as_str().or_else(|| r["status"].as_str()),
                        r["html_url"].as_str().or_else(|| r["details_url"].as_str()),
                    ),
                    CheckSource::CommitStatus => {
                        ("context", r["state"].as_str(), r["target_url"].as_str())
                    }
                };
                Check {
                    source,
                    name: text(r, name),
                    status: status.unwrap_or("UNKNOWN").to_ascii_uppercase(),
                    url: url.map(str::to_owned),
                }
            }));
            records.len() < size
        }
        _ => anyhow::bail!("Unknown PR enrichment phase"),
    };
    item.raw["githubDetailError"] = Value::Null;
    item.raw["githubDetailCursor"] = Value::Null;
    if done {
        cursor.phase += 1;
        // run() advances the page after an unfinished step.
        cursor.page = 0;
        cursor.after = None;
    }
    let finished = cursor.phase > 5;
    if finished {
        item.checks.as_mut().context("Missing PR checks")?.complete = true;
        item.raw["githubDetailUpdatedAt"] = json!(item.updated_at);
        item.raw["githubDetailFetchedAt"] = json!(chrono::Utc::now().timestamp());
    }
    Ok((item, finished))
}

fn append(raw: &mut Value, key: &str, values: Vec<Value>, reset: bool, complete: bool) {
    let pending = format!("githubPending{key}");
    if reset {
        raw[&pending] = json!([]);
    }
    if let Some(records) = raw[&pending].as_array_mut() {
        records.extend(values);
    }
    if complete {
        raw[key] = raw[&pending].clone();
        raw.as_object_mut().expect("PR record").remove(&pending);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::BTreeMap};

    #[derive(Default)]
    struct Fake {
        values: BTreeMap<String, Value>,
        reads: RefCell<Vec<String>>,
        graphql: RefCell<Vec<Value>>,
    }
    impl GitHubRead for Fake {
        fn get(&self, path: &str) -> Result<Value> {
            self.reads.borrow_mut().push(path.into());
            self.values
                .get(path)
                .cloned()
                .with_context(|| format!("HTTP 502: {path}"))
        }
        fn pages(&self, path: &str) -> Result<Vec<Value>> {
            self.get(path)?
                .as_array()
                .cloned()
                .context("Expected array")
        }
        fn cursor_page(&self, path: &str) -> Result<(Value, Option<String>)> {
            let page = self.get(path)?;
            Ok((
                page["rows"].clone(),
                page["next"].as_str().map(str::to_owned),
            ))
        }
        fn graphql(&self, query: &str) -> Result<Value> {
            self.reads.borrow_mut().push(query.into());
            let mut responses = self.graphql.borrow_mut();
            anyhow::ensure!(!responses.is_empty(), "HTTP 502");
            Ok(responses.remove(0))
        }
    }

    fn job(component: GitHubComponent) -> crate::Job {
        crate::Job {
            github: Some(GitHubJob {
                progress: GitHubProgress {
                    component,
                    cursor: GitHubCursor::default(),
                    next_due: 0,
                },
                target: None,
            }),
            item: None,
            scope: crate::Scope {
                source: Source::GitHub,
                scope: "org/repo".into(),
            },
            identity: crate::ScopeIdentity {
                work: crate::WorkConnection::GitHub,
                delivery: Some(crate::DeliveryConfiguration {
                    release_branch: None,
                }),
            },
            since: None,
            repository: None,
        }
    }

    fn record(number: u64) -> Value {
        json!({"number":number,"node_id":format!("PR{number}"),"state":"open","updated_at":"2026-01-01T10:00:00Z","merged_at":null,"user":{"login":"author"},"head":{"sha":"head"},"base":{"ref":"main","repo":{"default_branch":"main"}}})
    }

    #[test]
    fn advisories_resume_with_server_cursor_even_for_a_short_page() {
        let mut fake = Fake::default();
        let mut job = job(GitHubComponent::Advisories);
        let path = "repos/org/repo/dependabot/alerts?sort=updated&direction=desc&per_page=25";
        fake.values
            .insert(path.into(), json!({"next":"b+c=","rows":[{}]}));
        fake.values
            .insert(format!("{path}&after=b%2Bc%3D"), json!({"rows":[]}));
        let first = run_with(&fake, &job).unwrap().github.unwrap();
        assert_eq!(first.cursor.after.as_deref(), Some("b+c="));
        assert!(!first.cursor.initialized);
        job.github.as_mut().unwrap().progress = first;
        let last = run_with(&fake, &job).unwrap().github.unwrap();
        assert!(last.cursor.initialized);
        assert!(last.cursor.after.is_none());
    }

    #[test]
    fn failed_inventory_yields_to_other_releases_with_a_resumable_continuation() {
        let mut fake = Fake::default();
        fake.values.insert(
            "repos/org/repo/commits/v1".into(),
            json!({"sha":"head","commit":{"tree":{"sha":"tree"}}}),
        );
        let mut job = job(GitHubComponent::ReleaseDetails);
        job.repository = Some(
            Repository {
                releases: Evidence {
                    value: vec![Release {
                        tag: "v1".into(),
                        ..Default::default()
                    }]
                    .into(),
                    ..Default::default()
                },
                ..Default::default()
            }
            .into(),
        );
        job.github.as_mut().unwrap().progress.cursor.target = Some("v1".into());
        for _ in 0..3 {
            let result = run_with(&fake, &job).unwrap();
            job.github.as_mut().unwrap().progress = result.github.unwrap();
        }
        let progress = &job.github.as_ref().unwrap().progress;
        assert!(progress.cursor.target.is_none());
        assert!(progress.cursor.started.is_none());
        assert_eq!(progress.cursor.continuations["v1"]["phase"], 1);
        assert_eq!(
            progress.cursor.continuations["v1"]["data"]["head"]["sha"],
            "head"
        );
        assert!(progress.cursor.retry_after["v1"] > chrono::Utc::now().timestamp());
    }

    #[test]
    fn backfill_has_no_200_limit_and_resumes_after_failed_page_without_advancing_watermark() {
        let mut fake = Fake::default();
        for page in 1..=10 {
            fake.values.insert(format!("repos/org/repo/pulls?state=all&sort=updated&direction=desc&per_page=25&page={page}"), json!((0..25).map(|i| record((page-1)*25+i+1)).collect::<Vec<_>>()));
        }
        let mut job = job(GitHubComponent::PullRequests);
        let mut count = 0;
        for _ in 0..10 {
            let result = run_with(&fake, &job).unwrap();
            count += result.items.len();
            let progress = result.github.unwrap();
            assert!(!progress.cursor.initialized);
            assert!(progress.cursor.last_success.is_none());
            // Simulate process restart after each persisted page.
            job.github.as_mut().unwrap().progress =
                serde_json::from_value(serde_json::to_value(progress).unwrap()).unwrap();
        }
        assert_eq!(count, 250);
        assert!(run_with(&fake, &job).is_err());
        assert_eq!(job.github.as_ref().unwrap().progress.cursor.page, 11);
        fake.values.insert(
            "repos/org/repo/pulls?state=all&sort=updated&direction=desc&per_page=25&page=11".into(),
            json!([]),
        );
        let progress = run_with(&fake, &job).unwrap().github.unwrap();
        assert!(progress.cursor.initialized);
        assert!(progress.cursor.last_success.is_some());
        assert_eq!(progress.cursor.seen.len(), 250);
    }

    #[test]
    fn empty_repo_initializes_and_delta_uses_real_timestamps_not_lexical_offsets() {
        let mut fake = Fake::default();
        let path = "repos/org/repo/pulls?state=all&sort=updated&direction=desc&per_page=25&page=1";
        fake.values.insert(path.into(), json!([]));
        let mut job = job(GitHubComponent::PullRequests);
        let progress = run_with(&fake, &job).unwrap().github.unwrap();
        assert!(progress.cursor.initialized);
        job.github.as_mut().unwrap().progress = progress;
        job.github.as_mut().unwrap().progress.cursor.since =
            Some("2026-01-01T10:00:00+00:00".into());
        let mut equal = record(1);
        equal["updated_at"] = json!("2026-01-01T12:00:00+02:00");
        let mut old = record(2);
        old["updated_at"] = json!("2026-01-01T09:59:59Z");
        fake.values.insert(path.into(), json!([equal, old]));
        let result = run_with(&fake, &job).unwrap();
        assert_eq!(result.items.len(), 1);
        assert!(!result.github.unwrap().cursor.full_scan);
    }

    #[test]
    fn releases_are_independent_of_pr_failures_and_not_truncated_at_twenty() {
        let mut fake = Fake::default();
        fake.values.insert("repos/org/repo/releases?per_page=25&page=1".into(), json!((0..25).map(|n| json!({"tag_name":format!("v{n}"),"published_at":"2026-01-01T00:00:00Z","draft":false,"prerelease":false})).collect::<Vec<_>>()));
        assert!(run_with(&fake, &job(GitHubComponent::PullRequests)).is_err());
        let result = run_with(&fake, &job(GitHubComponent::Releases)).unwrap();
        let observation = result.repository.unwrap();
        assert!(observation.merge_releases);
        assert!(
            matches!(observation.releases, ComponentOutcome::Fresh(ref releases) if releases.len() == 25)
        );
        assert_eq!(result.github.unwrap().cursor.page, 2);
    }

    #[test]
    fn single_pr_keeps_discovered_head_after_detail_failure_and_rejects_mismatched_metadata() {
        let mut fake = Fake::default();
        fake.values
            .insert("repos/org/repo/pulls/1".into(), record(1));
        fake.graphql.borrow_mut().push(json!({"data":{"repository":{"pullRequest":{"headRefOid":"other","mergeStateStatus":"CLEAN"}}}}));
        let item = super::super::sync_item_with(&fake, "org/repo", "org/repo#1").unwrap();
        assert_eq!(item.raw["headRefOid"], "head");
        assert!(
            item.raw["githubDetailError"]
                .as_str()
                .unwrap()
                .contains("head changed")
        );
        assert_eq!(item.ci(), Some(Ci::Unavailable));
        assert!(item.merge_status().is_none());
    }

    #[test]
    fn external_failure_is_exposed_after_both_paginated_connections_finish() {
        for mixed in [false, true] {
            let mut fake = Fake::default();
            fake.graphql.borrow_mut().extend([
                json!({"data":{"repository":{"pullRequest":{"headRefOid":"head","mergeStateStatus":"CLEAN"}}}}),
                json!({"data":{"repository":{"pullRequest":{"reviews":{"nodes":[],"pageInfo":{"hasNextPage":false}}}}}}),
                json!({"data":{"repository":{"pullRequest":{"timelineItems":{"nodes":[],"pageInfo":{"hasNextPage":false}}}}}}),
            ]);
            fake.values.insert(
                "repos/org/repo/issues/1/comments?per_page=1&page=1".into(),
                json!([]),
            );
            let mut page = |path: &str, value| {
                fake.values
                    .insert(format!("repos/org/repo/commits/head/{path}"), value);
            };
            if mixed {
                page(
                    "check-runs?per_page=1&page=1",
                    json!({"check_runs":[{"name":"unit","conclusion":"success","html_url":"https://ci/unit"}]}),
                );
                page("check-runs?per_page=1&page=2", json!({"check_runs":[]}));
            } else {
                page("check-runs?per_page=1&page=1", json!({"check_runs":[]}));
            }
            page(
                "status?per_page=1&page=1",
                json!({"statuses":[{"context":"integration","state":"failure","target_url":"https://ci/error"}]}),
            );
            page(
                "status?per_page=1&page=2",
                json!({"statuses":[{"context":"lint","state":"pending"}]}),
            );
            page("status?per_page=1&page=3", json!({"statuses":[]}));
            let mut job = job(GitHubComponent::PullRequestDetails);
            let plan = job.github.as_mut().unwrap();
            plan.progress.cursor.page_size = 1;
            plan.target = Some(pull_request("org/repo", &record(1)));
            let item = loop {
                let result = run_with(&fake, &job).unwrap();
                let item = result.items.into_iter().next().unwrap();
                let plan = job.github.as_mut().unwrap();
                plan.progress = result.github.unwrap();
                if plan.progress.cursor.started.is_none() {
                    break item;
                }
                assert_eq!(item.ci(), Some(Ci::Incomplete));
                assert!(item.merge_status().is_none());
                plan.target = Some(item);
            };
            let summary = item.ci_summary().unwrap();
            assert_eq!(summary.outcome, Ci::Failed);
            assert_eq!(summary.failures, ["integration"]);
            assert_eq!(summary.total, 2 + usize::from(mixed));
            let rows = &item.head_checks().unwrap().rows;
            let failed = &rows[usize::from(mixed)];
            assert_eq!(failed.source, CheckSource::CommitStatus);
            assert_eq!(failed.url.as_deref(), Some("https://ci/error"));
            assert_eq!(rows.last().unwrap().outcome(), Ci::Pending);
            assert_eq!(falcon_core::query::pr_state(&item), "In review");
        }
    }

    #[test]
    fn paginated_enrichment_retains_old_comments_until_complete_and_retries_only_missing_page() {
        let mut fake = Fake::default();
        fake.values.insert(
            "repos/org/repo/issues/1/comments?per_page=25&page=1".into(),
            json!(
                (0..25)
                    .map(|n| json!({"id":n,"body":format!("comment {n}")}))
                    .collect::<Vec<_>>()
            ),
        );
        let mut item = pull_request("org/repo", &record(1));
        item.raw["comments"] = json!([{"body":"old complete evidence"}]);
        let mut cursor = GitHubCursor {
            phase: 1,
            page: 1,
            ..Default::default()
        };
        let (updated, done) = enrich(&fake, &item, &mut cursor).unwrap();
        assert!(!done);
        assert_eq!(updated.raw["comments"], item.raw["comments"]);
        cursor.page = 2;
        assert!(enrich(&fake, &updated, &mut cursor).is_err());
        fake.values.insert(
            "repos/org/repo/issues/1/comments?per_page=25&page=2".into(),
            json!([{"id":25,"body":"last"}]),
        );
        let (updated, _) = enrich(&fake, &updated, &mut cursor).unwrap();
        assert_eq!(updated.raw["comments"].as_array().unwrap().len(), 26);
        assert_eq!(cursor.phase, 2);
        assert_eq!(
            fake.reads
                .borrow()
                .iter()
                .filter(|p| p.ends_with("page=1"))
                .count(),
            1
        );
    }

    #[test]
    fn review_and_timeline_connections_page_independently_and_never_claim_partial_coverage() {
        let fake = Fake::default();
        fake.graphql.borrow_mut().extend([
            json!({"data":{"repository":{"pullRequest":{"reviews":{"nodes":[{"author":{"login":"reviewer"},"submittedAt":"2026-01-01T10:00:00Z"}],"pageInfo":{"hasNextPage":true,"endCursor":"next"}}}}}}),
            json!({"data":{"repository":{"pullRequest":{"reviews":{"nodes":[],"pageInfo":{"hasNextPage":false}}}}}}),
            json!({"data":{"repository":{"pullRequest":{"timelineItems":{"nodes":[],"pageInfo":{"hasNextPage":false}}}}}}),
        ]);
        let item = pull_request("org/repo", &record(1));
        let mut cursor = GitHubCursor {
            phase: 2,
            page: 1,
            ..Default::default()
        };
        let (item, _) = enrich(&fake, &item, &mut cursor).unwrap();
        assert_eq!(item.raw["completeReviews"], false);
        assert_eq!(cursor.after.as_deref(), Some("next"));
        let (item, _) = enrich(&fake, &item, &mut cursor).unwrap();
        assert_eq!(item.raw["completeReviews"], true);
        assert_eq!(cursor.phase, 3);
        let (item, _) = enrich(&fake, &item, &mut cursor).unwrap();
        assert_eq!(item.raw["completeTimeline"], true);
        assert!(fake.reads.borrow()[1].contains("after:\"next\""));
    }
}
