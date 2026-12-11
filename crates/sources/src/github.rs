mod delivery;

use crate::text;
use anyhow::{Context, Result};
use falcon_core::model::*;
use serde_json::Value;
use std::{
    io::Read,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
static RATE_LIMIT_UNTIL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn gh(args: &[&str]) -> Result<Value> {
    let now = chrono::Utc::now().timestamp().max(0) as u64;
    anyhow::ensure!(
        now >= RATE_LIMIT_UNTIL.load(std::sync::atomic::Ordering::Acquire),
        "GitHub rate limited; retry failed scopes after the cooldown"
    );
    for attempt in 0..3 {
        match gh_once(args) {
            Ok(value) => return Ok(value),
            Err(error) => {
                let message = error.to_string().to_lowercase();
                if message.contains("rate limit") || message.contains("http 429") {
                    RATE_LIMIT_UNTIL.store(now + 60, std::sync::atomic::Ordering::Release);
                    return Err(error);
                }
                if attempt == 2
                    || !["rate limit", "http 429", "http 502", "http 503"]
                        .iter()
                        .any(|part| message.contains(part))
                {
                    return Err(error);
                }
                crate::http::wait(2_u64.pow(attempt + 1))?;
            }
        }
    }
    unreachable!()
}

fn gh_once(args: &[&str]) -> Result<Value> {
    crate::check_running()?;
    let mut child = Command::new("gh")
        .args(args)
        .env("GH_PROMPT_DISABLED", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("Run `gh auth login` and ensure gh is on PATH")?;
    let mut stdout = child.stdout.take().expect("piped stdout");
    let mut stderr = child.stderr.take().expect("piped stderr");
    // Drain both pipes while polling: large paginated responses must not block the child.
    let out = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout.read_to_end(&mut bytes).map(|_| bytes)
    });
    let err = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        stderr.read_to_end(&mut bytes).map(|_| bytes)
    });
    let started = Instant::now();
    let status = loop {
        if crate::check_running().is_err() || started.elapsed() > Duration::from_secs(120) {
            let _ = child.kill();
            let _ = child.wait();
            anyhow::bail!("GitHub request cancelled or timed out");
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error.into());
            }
        }
    };
    let stdout = out
        .join()
        .map_err(|_| anyhow::anyhow!("GitHub stdout reader failed"))??;
    let stderr = err
        .join()
        .map_err(|_| anyhow::anyhow!("GitHub stderr reader failed"))??;
    anyhow::ensure!(
        status.success(),
        "{}",
        String::from_utf8_lossy(&stderr).trim()
    );
    Ok(serde_json::from_slice(&stdout)?)
}

pub(crate) trait GitHubRead {
    fn get(&self, path: &str) -> Result<Value>;
    fn pages(&self, path: &str) -> Result<Vec<Value>>;
}

pub(crate) struct GitHubCli;

impl GitHubRead for GitHubCli {
    fn get(&self, path: &str) -> Result<Value> {
        gh(&["api", "--method", "GET", path])
    }

    fn pages(&self, path: &str) -> Result<Vec<Value>> {
        let result = gh(&["api", "--method", "GET", "--paginate", "--slurp", path])?;
        let mut records = Vec::new();
        for page in result.as_array().context("Expected paginated response")? {
            records.extend(
                page.as_array()
                    .context("Expected array page")?
                    .iter()
                    .cloned(),
            );
        }
        Ok(records)
    }
}

// Fetch bounded batches; incomplete connections must not establish a first event.
fn enrich_reviews(prs: &mut Value) {
    let Some(records) = prs.as_array_mut() else {
        return;
    };
    for batch in records.chunks_mut(20) {
        let ids = Value::Array(batch.iter().map(|pr| pr["id"].clone()).collect());
        let query = format!(
            r#"query {{ nodes(ids:{ids}) {{ ... on PullRequest {{ id reviews(first:100) {{ pageInfo {{ hasNextPage }} nodes {{ author {{ login }} state createdAt submittedAt }} }} timelineItems(first:100,itemTypes:[READY_FOR_REVIEW_EVENT,CONVERT_TO_DRAFT_EVENT,REVIEW_REQUESTED_EVENT,REVIEW_REQUEST_REMOVED_EVENT]) {{ pageInfo {{ hasNextPage }} nodes {{ __typename ... on ReadyForReviewEvent {{ createdAt }} ... on ConvertToDraftEvent {{ createdAt }} ... on ReviewRequestedEvent {{ createdAt requestedReviewer {{ ... on User {{ login }} }} }} ... on ReviewRequestRemovedEvent {{ createdAt requestedReviewer {{ ... on User {{ login }} }} }} }} }} }} }} }}"#
        );
        let Ok(response) = gh(&["api", "graphql", "-f", &format!("query={query}")]) else {
            break;
        };
        if let Some(nodes) = response["data"]["nodes"].as_array() {
            for (pr, node) in batch.iter_mut().zip(nodes) {
                if node["id"] != pr["id"] || node.is_null() {
                    continue;
                }
                if node["reviews"]["pageInfo"]["hasNextPage"] == false
                    && node["reviews"]["nodes"].is_array()
                {
                    pr["reviewEvents"] = node["reviews"]["nodes"].clone();
                    pr["completeReviews"] = true.into();
                }
                if node["timelineItems"]["pageInfo"]["hasNextPage"] == false {
                    pr["reviewTimeline"] = node["timelineItems"]["nodes"].clone();
                }
            }
        }
    }
}

pub fn sync(
    repo: &str,
    release_branch: Option<&str>,
    since: Option<&str>,
    delivery: crate::DeliveryRead,
    previous: Option<&Repository>,
    item: Option<&str>,
) -> Result<(Vec<Item>, Option<RepositoryObservation>)> {
    const PR_FIELDS: &str = "id,number,title,url,body,state,isDraft,author,assignees,reviewRequests,reviewDecision,reviews,labels,createdAt,closedAt,mergedAt,additions,deletions,changedFiles,updatedAt,statusCheckRollup,mergeStateStatus,headRefOid,baseRefName,mergeCommit,comments";
    let mut args = vec![
        "pr", "list", "--repo", repo, "--state", "all", "--limit", "200", "--json", PR_FIELDS,
    ];
    let mut open_args = args.clone();
    open_args[5] = "open";
    let search = since.map(|at| format!("updated:>={at} sort:updated-desc"));
    if let Some(search) = &search {
        args.extend(["--search", search]);
    }
    let mut prs = if let Some(key) = item {
        let number = key.rsplit('#').next().context("Missing PR number")?;
        anyhow::ensure!(number.parse::<u64>().is_ok(), "Invalid PR number");
        Value::Array(vec![gh(&[
            "pr", "view", number, "--repo", repo, "--json", PR_FIELDS,
        ])?])
    } else {
        gh(&args)?
    };
    anyhow::ensure!(
        since.is_none() || prs.as_array().is_none_or(|prs| prs.len() < 200),
        "Incremental PR window reached 200 results; run a full refresh for this scope"
    );
    // CI/review changes need not advance updatedAt. Re-read the open window too.
    if since.is_some() {
        let open = gh(&open_args)?;
        let records = prs
            .as_array()
            .context("Expected updated PR list")?
            .iter()
            .chain(open.as_array().context("Expected open PR list")?)
            .map(|pr| (pr["number"].as_u64().unwrap_or_default(), pr.clone()))
            .collect::<std::collections::BTreeMap<_, _>>();
        prs = Value::Array(records.into_values().collect());
    }
    enrich_reviews(&mut prs);
    let default_branch = gh(&["repo", "view", repo, "--json", "defaultBranchRef"])
        .ok()
        .and_then(|r| r["defaultBranchRef"]["name"].as_str().map(str::to_owned));
    let items = prs
        .as_array()
        .context("Expected PR list")?
        .iter()
        .map(|pr| {
            let number = pr["number"].as_u64().unwrap_or_default();
            let status = text(pr, "state");
            let stage = match status.as_str() {
                "MERGED" | "CLOSED" => Stage::Done,
                _ if pr["isDraft"].as_bool() == Some(true) => Stage::InProgress,
                _ => Stage::Review,
            };
            let mut people = vec![text(&pr["author"], "login")];
            for key in ["assignees", "reviewRequests"] {
                if let Some(users) = pr[key].as_array() {
                    people.extend(
                        users
                            .iter()
                            .map(|u| text(u, "login"))
                            .filter(|s| !s.is_empty()),
                    );
                }
            }
            people.sort();
            if let Some(reviews) = pr["reviews"].as_array() {
                people.extend(
                    reviews
                        .iter()
                        .filter_map(|r| r["author"]["login"].as_str())
                        .map(str::to_owned),
                );
                people.sort();
            }
            people.dedup();
            Item {
                id: format!("github:{repo}#{number}"),
                key: format!("{repo}#{number}"),
                title: text(pr, "title"),
                url: text(pr, "url"),
                source: Source::GitHub,
                kind: Kind::PullRequest,
                scope: repo.into(),
                stage,
                source_status: status,
                people,
                description: text(pr, "body"),
                updated_at: text(pr, "updatedAt"),
                ci: Some(ci_summary(&pr["statusCheckRollup"])),
                merge_status: Some(text(pr, "mergeStateStatus")),
                raw: {
                    let mut raw = pr.clone();
                    raw["defaultBranch"] = serde_json::json!(default_branch);
                    raw
                },
            }
        })
        .collect();

    let observation = match delivery {
        crate::DeliveryRead::None => None,
        crate::DeliveryRead::Deployments => Some(RepositoryObservation {
            deployments: delivery::observe_deployments(&GitHubCli, repo, previous),
            notes: previous.map(|r| r.notes.clone()).unwrap_or_default(),
            ..Default::default()
        }),
        crate::DeliveryRead::Full => Some(delivery::observe_delivery(
            &GitHubCli,
            repo,
            release_branch,
            previous,
        )),
    };
    Ok((items, observation))
}

fn ci_summary(checks: &Value) -> String {
    let Some(checks) = checks.as_array().filter(|v| !v.is_empty()) else {
        return "Unknown / no checks".into();
    };
    let mut failures = Vec::new();
    let mut pending = 0;
    let mut cancelled = 0;
    for check in checks {
        let state = text(check, "state");
        let conclusion = text(check, "conclusion");
        let status = text(check, "status");
        if [
            "FAILURE",
            "ERROR",
            "TIMED_OUT",
            "ACTION_REQUIRED",
            "STARTUP_FAILURE",
            "STALE",
        ]
        .contains(&conclusion.as_str())
            || ["FAILURE", "ERROR"].contains(&state.as_str())
        {
            failures.push(
                check["name"]
                    .as_str()
                    .or(check["context"].as_str())
                    .unwrap_or("check"),
            );
        } else if conclusion == "CANCELLED" {
            cancelled += 1;
        } else if (!status.is_empty() && status != "COMPLETED")
            || state == "PENDING"
            || (!["SUCCESS", "NEUTRAL", "SKIPPED"].contains(&conclusion.as_str())
                && state != "SUCCESS")
        {
            pending += 1;
        }
    }
    if !failures.is_empty() {
        format!("Failed: {}", failures.join(", "))
    } else if pending > 0 {
        format!("{pending} pending / {} checks", checks.len())
    } else if cancelled > 0 {
        format!("{cancelled} cancelled")
    } else {
        format!("{} checks passed", checks.len())
    }
}
