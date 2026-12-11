use super::GitHubRead;
use crate::{dependencies, text};
use anyhow::{Context, Result};
use base64::Engine;
use falcon_core::model::*;
use std::collections::BTreeMap;
#[cfg(test)]
use std::collections::BTreeSet;

#[cfg(test)]
fn outcome<T>(result: Result<T>) -> ComponentOutcome<T> {
    match result {
        Ok(value) => ComponentOutcome::Fresh(value),
        Err(error) => ComponentOutcome::Failed(format!("{error:#}")),
    }
}

#[cfg(test)]
fn observe_advisories(client: &impl GitHubRead, repo: &str) -> ComponentOutcome<Vec<Advisory>> {
    outcome(
        client
            .pages(&format!("repos/{repo}/dependabot/alerts?per_page=100"))
            .map(|alerts| advisory_records(&alerts)),
    )
}

pub(super) fn advisory_records(alerts: &[serde_json::Value]) -> Vec<Advisory> {
    alerts
        .iter()
        .map(|alert| {
            let vulnerability = &alert["security_vulnerability"];
            Advisory {
                id: text(&alert["security_advisory"], "ghsa_id"),
                package: text(&vulnerability["package"], "name"),
                ecosystem: text(&vulnerability["package"], "ecosystem"),
                vulnerable_range: text(vulnerability, "vulnerable_version_range"),
                patched_version: vulnerability["first_patched_version"]["identifier"]
                    .as_str()
                    .map(str::to_owned),
                severity: text(vulnerability, "severity"),
                state: text(alert, "state"),
                url: text(alert, "html_url"),
            }
        })
        .collect()
}

#[cfg(test)]
pub(super) fn observe_deployments(
    client: &impl GitHubRead,
    repo: &str,
    previous: Option<&Repository>,
) -> ComponentOutcome<Vec<Deployment>> {
    outcome((|| -> Result<Vec<Deployment>> {
        let deployments = client.get(&format!("repos/{repo}/deployments?per_page=50"))?;
        let deployments = deployments.as_array().context("Expected deployment list")?;
        deployment_records(client, repo, deployments, previous)
    })())
}

pub(super) fn deployment_records(
    client: &impl GitHubRead,
    repo: &str,
    deployments: &[serde_json::Value],
    previous: Option<&Repository>,
) -> Result<Vec<Deployment>> {
    let mut entries = Vec::new();
    let mut histories: BTreeMap<String, Vec<String>> = previous
        .into_iter()
        .flat_map(|r| &r.deployments.value)
        .filter(|d| !d.ancestors.is_empty())
        .map(|d| (d.sha.clone(), d.ancestors.clone()))
        .collect();
    for deployment in deployments {
        let id = deployment["id"].as_u64().unwrap_or_default();
        let statuses = client
            .pages(&format!(
                "repos/{repo}/deployments/{id}/statuses?per_page=100"
            ))
            .with_context(|| format!("Deployment {id} status unavailable"))?;
        let latest = statuses.first();
        let sha = text(deployment, "sha");
        let observed_success = statuses.iter().any(|s| s["state"] == "success");
        let ancestors = if !sha.is_empty() && observed_success {
            histories
                .entry(sha.clone())
                .or_insert_with(|| {
                    client
                        .get(&format!(
                            "repos/{repo}/commits?sha={}&per_page=100",
                            urlencoding::encode(&sha)
                        ))
                        .ok()
                        .and_then(|v| v.as_array().cloned())
                        .unwrap_or_default()
                        .iter()
                        .filter_map(|c| c["sha"].as_str().map(str::to_owned))
                        .collect()
                })
                .clone()
        } else {
            vec![]
        };
        entries.push(Deployment {
            observed_success,
            ancestors,
            id: deployment["id"].as_u64(),
            environment: text(deployment, "environment"),
            sha,
            reference: text(deployment, "ref"),
            state: latest
                .map(|s| text(s, "state"))
                .unwrap_or_else(|| "unknown".into()),
            created_at: text(deployment, "created_at"),
            url: latest
                .map(|s| text(s, "environment_url"))
                .unwrap_or_default(),
        });
    }
    Ok(entries)
}

#[cfg(test)]
pub(super) fn observe_delivery(
    client: &impl GitHubRead,
    repo: &str,
    release_branch: Option<&str>,
    previous: Option<&Repository>,
) -> RepositoryObservation {
    let advisories = observe_advisories(client, repo);
    let deployments = observe_deployments(client, repo, previous);
    let published = outcome(
        client
            .pages(&format!("repos/{repo}/releases?per_page=100"))
            .map(|mut releases| {
                releases.retain(|r| {
                    r["draft"].as_bool() != Some(true) && r["prerelease"].as_bool() != Some(true)
                });
                releases.sort_by_key(|r| std::cmp::Reverse(text(r, "published_at")));
                releases.truncate(20);
                releases
            }),
    );
    // The branch is independently observable even when release-list access fails.
    let branch = outcome((|| -> Result<String> {
        let branch = match release_branch {
            Some(branch) => branch.to_owned(),
            None => text(&client.get(&format!("repos/{repo}"))?, "default_branch"),
        };
        anyhow::ensure!(!branch.is_empty(), "Default branch unavailable");
        Ok(branch)
    })());
    // Freeze every mutable name before tree/blob reads or comparisons. Both
    // successful and failed resolutions are shared; no downstream retry by name.
    let mut references = BTreeSet::new();
    if let ComponentOutcome::Fresh(releases) = &published {
        for release in releases {
            references.insert(text(release, "tag_name"));
        }
    }
    if let ComponentOutcome::Fresh(branch) = &branch {
        references.insert(branch.clone());
    }
    let refs: BTreeMap<_, _> = references
        .into_iter()
        .map(|reference| {
            let resolution = outcome(resolve_commit(client, repo, &reference));
            (reference, resolution)
        })
        .collect();
    let releases = match published {
        ComponentOutcome::Fresh(releases) => ComponentOutcome::Fresh(
            releases
                .iter()
                .enumerate()
                .map(|(index, release)| {
                    let tag = text(release, "tag_name");
                    let mut entry = observe_release(client, repo, &tag, &refs[&tag], previous);
                    entry.url = text(release, "html_url");
                    entry.published_at = text(release, "published_at");
                    if let Some(base) = releases.get(index + 1) {
                        entry.pull_requests = outcome(compare(
                            client,
                            repo,
                            &refs[&text(base, "tag_name")],
                            &refs[&tag],
                        ));
                    } else {
                        entry.notes.push(
                            "No previous release in the fetched window; included PRs unknown."
                                .into(),
                        );
                    }
                    entry
                })
                .collect::<Vec<_>>(),
        ),
        ComponentOutcome::Failed(error) => ComponentOutcome::Failed(error),
        ComponentOutcome::NotRequested => ComponentOutcome::NotRequested,
    };
    let upcoming = match branch {
        ComponentOutcome::Fresh(branch) => {
            let mut entry = observe_release(client, repo, &branch, &refs[&branch], previous);
            entry.pull_requests = match &releases {
                ComponentOutcome::Fresh(releases) => match releases.first() {
                    Some(latest) => outcome(compare(
                        client,
                        repo,
                        &latest.resolved_commit,
                        &refs[&branch],
                    )),
                    None => ComponentOutcome::NotRequested,
                },
                _ => ComponentOutcome::Failed(
                    "Release baseline unavailable; included work unknown".into(),
                ),
            };
            entry.notes.push(format!(
                "Upcoming candidate uses branch {branch}; open PRs are not included. Included-work comparison requires a published release baseline."
            ));
            ComponentOutcome::Fresh(Some(entry))
        }
        ComponentOutcome::Failed(error) => ComponentOutcome::Failed(error),
        ComponentOutcome::NotRequested => ComponentOutcome::NotRequested,
    };
    RepositoryObservation { advisories, deployments, releases, upcoming,
        notes: vec!["Release comparison uses adjacent published releases; configure linear release history accordingly.".into()], ..Default::default() }
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct ReleaseWork {
    #[serde(default)]
    inventory_retry_phase: Option<usize>,
    #[serde(default)]
    comparison_done: bool,
    head: ResolvedCommit,
    base: Option<ResolvedCommit>,
    baseline: Option<String>,
    inventory: Inventory,
    trees: Vec<(String, String)>,
    blobs: Vec<(String, String, u64)>,
    commits: Vec<String>,
    comparison_page: usize,
    compared: usize,
    total: usize,
    pull_page: usize,
    pull_requests: Vec<String>,
}

/// A release job yields after a tree, blob, comparison page, or commit/PR page.
/// Mutable refs are frozen once and survive restart with the continuation.
pub(super) fn step_release(
    client: &impl GitHubRead,
    repo: &str,
    label: &str,
    baseline: Option<&str>,
    previous: Option<&Repository>,
    cursor: &mut super::GitHubCursor,
) -> Result<(RepositoryObservation, bool)> {
    let mut work: ReleaseWork = if cursor.data.is_null() {
        ReleaseWork::default()
    } else {
        serde_json::from_value(cursor.data.clone())?
    };
    let mut entry = ReleaseObservation {
        tag: label.into(),
        ..Default::default()
    };
    if let Some(old) = previous.and_then(|r| {
        r.releases.value.iter().find(|r| r.tag == label).or(r
            .upcoming
            .value
            .as_ref()
            .filter(|r| r.tag == label))
    }) {
        entry.url = old.url.clone();
        entry.published_at = old.published_at.clone();
    }
    let mut done = false;
    let phase = cursor.phase;
    let step = (|| -> Result<()> {
        match phase {
            0 => {
                work.head = resolve_commit(client, repo, label)?;
                work.baseline = baseline.map(str::to_owned);
                // A missing baseline must not prevent independent inventory loading.
                work.base = baseline
                    .map(|tag| resolve_commit(client, repo, tag))
                    .transpose()
                    .ok()
                    .flatten();
                entry.resolved_commit = ComponentOutcome::Fresh(work.head.clone());
                let cached = previous
                    .into_iter()
                    .flat_map(|r| r.releases.value.iter().chain(r.upcoming.value.as_ref()))
                    .map(|r| &r.inventory)
                    .find(|i| i.status.is_fresh() && i.value.commit == work.head.sha);
                if let Some(cached) = cached {
                    entry.inventory = ComponentOutcome::Fresh(cached.value.clone());
                    cursor.phase = 3;
                } else {
                    work.inventory.commit = work.head.sha.clone();
                    cursor.phase = 1;
                }
            }
            1 => {
                if work.trees.is_empty() {
                    let tree = work
                        .head
                        .tree_sha
                        .as_deref()
                        .context("Commit tree SHA unavailable")?;
                    let value =
                        client.get(&format!("repos/{repo}/git/trees/{tree}?recursive=1"))?;
                    if value["truncated"] == true {
                        work.trees.push((String::new(), tree.to_owned()));
                    } else {
                        collect_tree(&value, "", true, &mut work)?;
                    }
                } else {
                    let (prefix, tree) = work.trees.last().cloned().expect("pending tree");
                    let value = client.get(&format!("repos/{repo}/git/trees/{tree}"))?;
                    anyhow::ensure!(
                        value["truncated"] != true,
                        "Directory tree truncated; inventory incomplete"
                    );
                    work.trees.pop();
                    collect_tree(&value, &prefix, false, &mut work)?;
                }
                if work.trees.is_empty() {
                    cursor.phase = 2;
                }
            }
            2 => {
                if let Some((path, sha, size)) = work.blobs.last().cloned() {
                    anyhow::ensure!(
                        !path.ends_with("bun.lockb"),
                        "{path}: binary Bun lockfile not decoded; exact versions unavailable"
                    );
                    anyhow::ensure!(
                        size <= 2_000_000,
                        "{path}: file exceeds 2 MB inspection limit"
                    );
                    let blob = client.get(&format!("repos/{repo}/git/blobs/{sha}"))?;
                    anyhow::ensure!(
                        blob["encoding"] == "base64",
                        "Expected base64 blob encoding"
                    );
                    let content = blob["content"]
                        .as_str()
                        .context("Blob content unavailable")?;
                    let bytes = base64::engine::general_purpose::STANDARD
                        .decode(content.replace('\n', ""))?;
                    let source = String::from_utf8(bytes)?;
                    let deps = dependencies::parse(&path, &source).with_context(|| path.clone())?;
                    let packages =
                        dependencies::packages(&path, &source).with_context(|| path.clone())?;
                    work.inventory.dependencies.extend(deps);
                    work.inventory.packages.extend(packages);
                    work.blobs.pop();
                }
                if work.blobs.is_empty() {
                    entry.inventory = ComponentOutcome::Fresh(work.inventory.clone());
                    cursor.phase = 3;
                    done = work.comparison_done;
                }
            }
            _ => match &work.base {
                Some(base) => {
                    if let Some(sha) = work.commits.last() {
                        let page = work.pull_page.max(1);
                        let value = client.get(&format!(
                            "repos/{repo}/commits/{sha}/pulls?per_page=25&page={page}"
                        ))?;
                        let records = value.as_array().context("Expected commit PRs")?;
                        for pr in records {
                            if !pr["merged_at"].is_null()
                                && text(&pr["base"]["repo"], "full_name") == repo
                            {
                                work.pull_requests
                                    .push(format!("github:{repo}#{}", pr["number"]));
                            }
                        }
                        if records.len() < 25 {
                            work.commits.pop();
                            work.pull_page = 1;
                        } else {
                            work.pull_page = page + 1;
                        }
                    } else if work.comparison_page == 0 || work.compared < work.total {
                        let page = work.comparison_page + 1;
                        let value = client.get(&format!(
                            "repos/{repo}/compare/{}...{}?per_page=25&page={page}",
                            base.sha, work.head.sha
                        ))?;
                        anyhow::ensure!(
                            ["ahead", "identical"].contains(&text(&value, "status").as_str()),
                            "Release histories diverge; included PRs not inferred"
                        );
                        let commits = value["commits"]
                            .as_array()
                            .context("Expected comparison commits")?;
                        work.total = value["total_commits"]
                            .as_u64()
                            .context("Missing comparison count")?
                            as usize;
                        anyhow::ensure!(
                            !commits.is_empty() || work.compared >= work.total,
                            "Commit comparison incomplete"
                        );
                        work.commits = commits.iter().map(|c| text(c, "sha")).collect();
                        work.compared += commits.len();
                        work.comparison_page = page;
                    } else {
                        work.pull_requests.sort();
                        work.pull_requests.dedup();
                        entry.pull_requests = ComponentOutcome::Fresh(work.pull_requests.clone());
                        work.comparison_done = true;
                        done = true;
                    }
                }
                None if work.baseline.is_some() => {
                    work.base = Some(resolve_commit(
                        client,
                        repo,
                        work.baseline.as_deref().expect("baseline"),
                    )?);
                }
                None => {
                    entry
                        .notes
                        .push("No preceding published release; included work unavailable.".into());
                    work.comparison_done = true;
                    done = true;
                }
            },
        }
        Ok(())
    })();
    if let Err(error) = step {
        // Request failures outside inventory retain the exact persisted request.
        // Inventory has an independent comparison path to finish before retrying.
        if phase == 0 || phase >= 3 {
            return Err(error);
        }
        let error = format!("{error:#}");
        match phase {
            0 => {
                entry.resolved_commit = ComponentOutcome::Failed(error.clone());
                entry.inventory =
                    ComponentOutcome::Failed(format!("Commit resolution unavailable: {error}"));
                entry.pull_requests =
                    ComponentOutcome::Failed(format!("Commit resolution unavailable: {error}"));
                done = true;
            }
            1 | 2 => {
                entry.inventory = ComponentOutcome::Failed(error);
                work.inventory_retry_phase = Some(phase);
                cursor.phase = 3;
            }
            _ => {
                entry.pull_requests = ComponentOutcome::Failed(error);
                done = true;
            }
        }
        cursor
            .retry_after
            .insert(label.into(), chrono::Utc::now().timestamp() + 300);
    }
    if done
        && work.comparison_done
        && let Some(phase) = work.inventory_retry_phase.take()
    {
        cursor.phase = phase;
        done = false;
    }
    cursor.data = serde_json::to_value(work)?;
    Ok((
        RepositoryObservation {
            releases: ComponentOutcome::Fresh(vec![entry]),
            merge_releases: true,
            ..Default::default()
        },
        done,
    ))
}

fn collect_tree(
    value: &serde_json::Value,
    prefix: &str,
    recursive: bool,
    work: &mut ReleaseWork,
) -> Result<()> {
    for node in value["tree"]
        .as_array()
        .context("Expected repository tree")?
    {
        let path = format!("{prefix}{}", text(node, "path"));
        let sha = text(node, "sha");
        if node["mode"] == "160000" {
            work.inventory.dependencies.push(Dependency {
                ecosystem: "git".into(),
                name: path,
                version: sha,
                resolved: true,
                evidence: "git tree gitlink".into(),
            });
        } else if node["type"] == "tree" && !recursive {
            work.trees.push((format!("{path}/"), sha));
        } else if dependencies::supported(&path) {
            work.blobs
                .push((path, sha, node["size"].as_u64().unwrap_or_default()));
        }
    }
    Ok(())
}

fn resolve_commit(client: &impl GitHubRead, repo: &str, reference: &str) -> Result<ResolvedCommit> {
    anyhow::ensure!(!reference.is_empty(), "Release ref unavailable");
    let encoded = urlencoding::encode(reference);
    let commit = client.get(&format!("repos/{repo}/commits/{encoded}"))?;
    let sha = text(&commit, "sha");
    anyhow::ensure!(!sha.is_empty(), "Commit SHA unavailable");
    Ok(ResolvedCommit {
        sha,
        tree_sha: commit["commit"]["tree"]["sha"]
            .as_str()
            .filter(|sha| !sha.is_empty())
            .map(str::to_owned),
    })
}

#[cfg(test)]
fn observe_release(
    client: &impl GitHubRead,
    repo: &str,
    label: &str,
    resolution: &ComponentOutcome<ResolvedCommit>,
    previous: Option<&Repository>,
) -> ReleaseObservation {
    let inventory = match resolution {
        ComponentOutcome::Fresh(commit) => outcome(inspect_commit(client, repo, commit, previous)),
        ComponentOutcome::Failed(error) => {
            ComponentOutcome::Failed(format!("Commit resolution unavailable: {error}"))
        }
        ComponentOutcome::NotRequested => ComponentOutcome::NotRequested,
    };
    ReleaseObservation {
        tag: label.into(),
        resolved_commit: resolution.clone(),
        inventory,
        ..Default::default()
    }
}

#[cfg(test)]
fn inspect_commit(
    client: &impl GitHubRead,
    repo: &str,
    commit: &ResolvedCommit,
    previous: Option<&Repository>,
) -> Result<Inventory> {
    let mut inventory = Inventory {
        commit: commit.sha.clone(),
        ..Default::default()
    };
    if let Some(cached) = previous
        .into_iter()
        .flat_map(|repo| {
            repo.releases
                .value
                .iter()
                .chain(repo.upcoming.value.as_ref())
        })
        .map(|release| &release.inventory)
        .find(|inventory| inventory.status.is_fresh() && inventory.value.commit == commit.sha)
    {
        return Ok(cached.value.clone());
    }
    let tree_sha = commit
        .tree_sha
        .as_deref()
        .context("Commit tree SHA unavailable")?;
    let tree = client.get(&format!("repos/{repo}/git/trees/{tree_sha}?recursive=1"))?;
    anyhow::ensure!(
        tree["truncated"].as_bool() != Some(true),
        "Repository tree truncated; dependency inventory incomplete"
    );
    for node in tree["tree"]
        .as_array()
        .context("Expected repository tree")?
    {
        let path = text(node, "path");
        if text(node, "mode") == "160000" {
            inventory.dependencies.push(Dependency {
                ecosystem: "git".into(),
                name: path,
                version: text(node, "sha"),
                resolved: true,
                evidence: "git tree gitlink".into(),
            });
            continue;
        }
        if !dependencies::supported(&path) {
            continue;
        }
        if path.ends_with("bun.lockb") {
            anyhow::bail!("{path}: binary Bun lockfile not decoded; exact versions unavailable");
        }
        if node["size"].as_u64().unwrap_or_default() > 2_000_000 {
            anyhow::bail!("{path}: file exceeds 2 MB inspection limit");
        }
        let blob_sha = text(node, "sha");
        let result = (|| -> Result<(Vec<Dependency>, Vec<Package>)> {
            let blob = client.get(&format!("repos/{repo}/git/blobs/{blob_sha}"))?;
            anyhow::ensure!(
                blob["encoding"].as_str() == Some("base64"),
                "Expected base64 blob encoding"
            );
            let content = blob["content"]
                .as_str()
                .context("Blob content unavailable")?;
            let bytes =
                base64::engine::general_purpose::STANDARD.decode(content.replace('\n', ""))?;
            let source = String::from_utf8(bytes)?;
            Ok((
                dependencies::parse(&path, &source)?,
                dependencies::packages(&path, &source)?,
            ))
        })();
        let (deps, packages) = result.with_context(|| path)?;
        inventory.dependencies.extend(deps);
        inventory.packages.extend(packages);
    }
    Ok(inventory)
}

#[cfg(test)]
fn compare(
    client: &impl GitHubRead,
    repo: &str,
    base: &ComponentOutcome<ResolvedCommit>,
    head: &ComponentOutcome<ResolvedCommit>,
) -> Result<Vec<String>> {
    let resolved = |resolution: &ComponentOutcome<ResolvedCommit>| match resolution {
        ComponentOutcome::Fresh(commit) => Ok(commit.sha.clone()),
        ComponentOutcome::Failed(error) => anyhow::bail!("Commit resolution unavailable: {error}"),
        ComponentOutcome::NotRequested => anyhow::bail!("Commit resolution not requested"),
    };
    let base = resolved(base).context("Comparison baseline unavailable")?;
    let head = resolved(head).context("Comparison head unavailable")?;
    let path = format!(
        "repos/{repo}/compare/{}...{}",
        urlencoding::encode(&base),
        urlencoding::encode(&head)
    );
    let comparison = client.get(&path)?;
    anyhow::ensure!(
        ["ahead", "identical"].contains(&text(&comparison, "status").as_str()),
        "Release histories diverge; included PRs not inferred"
    );
    let commits = comparison["commits"]
        .as_array()
        .context("Expected comparison commits")?;
    anyhow::ensure!(
        comparison["total_commits"].as_u64().unwrap_or_default() <= commits.len() as u64,
        "Commit comparison incomplete"
    );
    let mut pull_requests = Vec::new();
    for commit in commits {
        let sha = text(commit, "sha");
        let prs = client.get(&format!("repos/{repo}/commits/{sha}/pulls"))?;
        for pr in prs.as_array().context("Expected commit PRs")? {
            if !pr["merged_at"].is_null() && text(&pr["base"]["repo"], "full_name") == repo {
                pull_requests.push(format!("github:{repo}#{}", pr["number"]));
            }
        }
    }
    pull_requests.sort();
    pull_requests.dedup();
    Ok(pull_requests)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use serde_json::json;
    use std::{cell::RefCell, collections::BTreeMap};

    #[test]
    fn resumable_release_freezes_refs_reuses_inventory_and_pages_comparisons() {
        let mut client = provider();
        client.responses.insert(
            "repos/org/repo/commits/v0".into(),
            json!({"sha":"base","commit":{"tree":{"sha":"tree0"}}}),
        );
        client.responses.insert(
            "repos/org/repo/compare/base...sha1?per_page=25&page=1".into(),
            json!({"status":"ahead","total_commits":2,"commits":[{"sha":"c1"}]}),
        );
        client.responses.insert(
            "repos/org/repo/compare/base...sha1?per_page=25&page=2".into(),
            json!({"status":"ahead","total_commits":2,"commits":[{"sha":"c2"}]}),
        );
        for (sha, number) in [("c1", 1), ("c2", 2)] {
            client.responses.insert(format!("repos/org/repo/commits/{sha}/pulls?per_page=25&page=1"), json!([{"number":number,"merged_at":"at","base":{"repo":{"full_name":"org/repo"}}}]));
        }
        let mut repo = Repository {
            name: "org/repo".into(),
            ..Default::default()
        };
        let mut cursor = super::super::GitHubCursor::default();
        let (observation, done) = step_release(
            &client,
            "org/repo",
            "v1",
            Some("v0"),
            Some(&repo),
            &mut cursor,
        )
        .unwrap();
        assert!(!done);
        repo.observe(observation, "resolve");
        assert_eq!(repo.releases.value[0].resolved_commit.value.sha, "sha1");
        // Simulate names moving and process restarts between each small request.
        client
            .responses
            .insert("repos/org/repo/commits/v1".into(), json!({"sha":"moved"}));
        for _ in 0..20 {
            cursor = serde_json::from_value(serde_json::to_value(cursor).unwrap()).unwrap();
            let (observation, done) = step_release(
                &client,
                "org/repo",
                "v1",
                Some("v0"),
                Some(&repo),
                &mut cursor,
            )
            .unwrap();
            repo.observe(observation, "step");
            if done {
                break;
            }
        }
        let release = &repo.releases.value[0];
        assert_eq!(release.inventory.value.commit, "sha1");
        assert!(release.inventory.status.is_fresh());
        assert_eq!(
            release.pull_requests.value,
            vec!["github:org/repo#1", "github:org/repo#2"]
        );
        assert!(release.pull_requests.status.is_fresh());
        assert_eq!(
            client
                .reads
                .borrow()
                .iter()
                .filter(|p| *p == "repos/org/repo/commits/v1")
                .count(),
            1
        );
    }

    #[test]
    fn resumable_inventory_failure_does_not_block_independent_comparison() {
        let mut client = provider();
        client.responses.remove("repos/org/repo/git/blobs/blob1");
        client
            .responses
            .insert("repos/org/repo/commits/v0".into(), json!({"sha":"base"}));
        client.responses.insert(
            "repos/org/repo/compare/base...sha1?per_page=25&page=1".into(),
            json!({"status":"identical","total_commits":0,"commits":[]}),
        );
        let mut repo = Repository::default();
        let mut cursor = super::super::GitHubCursor::default();
        for _ in 0..12 {
            let (observation, done) = step_release(
                &client,
                "org/repo",
                "v1",
                Some("v0"),
                Some(&repo),
                &mut cursor,
            )
            .unwrap();
            repo.observe(observation, "step");
            if done {
                break;
            }
        }
        assert!(matches!(
            repo.releases.value[0].inventory.status,
            EvidenceState::Failed { .. }
        ));
        assert!(repo.releases.value[0].pull_requests.status.is_fresh());
        assert_eq!(repo.releases.value[0].resolved_commit.value.sha, "sha1");
        client.responses.insert(
            "repos/org/repo/git/blobs/blob1".into(),
            provider().responses["repos/org/repo/git/blobs/blob1"].clone(),
        );
        let comparisons = client
            .reads
            .borrow()
            .iter()
            .filter(|p| p.contains("/compare/"))
            .count();
        for _ in 0..4 {
            let (observation, done) = step_release(
                &client,
                "org/repo",
                "v1",
                Some("v0"),
                Some(&repo),
                &mut cursor,
            )
            .unwrap();
            repo.observe(observation, "retry");
            if done {
                break;
            }
        }
        assert!(repo.releases.value[0].inventory.status.is_fresh());
        assert_eq!(
            client
                .reads
                .borrow()
                .iter()
                .filter(|p| p.contains("/compare/"))
                .count(),
            comparisons
        );
    }

    #[derive(Default)]
    struct FakeGitHub {
        responses: BTreeMap<String, Value>,
        lists: BTreeMap<String, Vec<Value>>,
        reads: RefCell<Vec<String>>,
        moves_on_read: BTreeMap<String, Vec<(String, Value)>>,
        moved: RefCell<BTreeMap<String, Value>>,
    }

    impl GitHubRead for FakeGitHub {
        fn get(&self, path: &str) -> Result<Value> {
            self.reads.borrow_mut().push(path.into());
            if let Some(changes) = self.moves_on_read.get(path) {
                self.moved.borrow_mut().extend(changes.iter().cloned());
            }
            self.moved
                .borrow()
                .get(path)
                .or_else(|| self.responses.get(path))
                .cloned()
                .with_context(|| format!("Read failed: {path}"))
        }
        fn pages(&self, path: &str) -> Result<Vec<Value>> {
            self.reads.borrow_mut().push(path.into());
            self.lists
                .get(path)
                .cloned()
                .or_else(|| self.responses.get(path).and_then(|v| v.as_array().cloned()))
                .with_context(|| format!("Read failed: {path}"))
        }
    }

    fn provider() -> FakeGitHub {
        let mut client = FakeGitHub::default();
        client.lists.insert("repos/org/repo/dependabot/alerts?per_page=100".into(), vec![json!({"security_advisory":{"ghsa_id":"GHSA-test"},"security_vulnerability":{"package":{"name":"pkg","ecosystem":"npm"},"vulnerable_version_range":"<2.0.0"}})]);
        client.responses.insert(
            "repos/org/repo/deployments?per_page=50".into(),
            json!([{"id":1,"environment":"prod","sha":"sha1","ref":"v1"}]),
        );
        client.responses.insert(
            "repos/org/repo/deployments/1/statuses?per_page=100".into(),
            json!([{"state":"success","environment_url":"https://example.com"}]),
        );
        client.lists.insert(
            "repos/org/repo/releases?per_page=100".into(),
            vec![json!({"tag_name":"v1","published_at":"2026-11-01T00:00:00Z"})],
        );
        client
            .responses
            .insert("repos/org/repo".into(), json!({"default_branch":"main"}));
        for reference in ["v1", "main"] {
            client.responses.insert(
                format!("repos/org/repo/commits/{reference}"),
                json!({"sha":"sha1","commit":{"tree":{"sha":"tree1"}}}),
            );
        }
        client.responses.insert(
            "repos/org/repo/git/trees/tree1?recursive=1".into(),
            json!({"tree":[{"path":"package.json","sha":"blob1","size":100}],"truncated":false}),
        );
        client.responses.insert("repos/org/repo/git/blobs/blob1".into(), json!({"encoding":"base64","content":base64::engine::general_purpose::STANDARD.encode(r#"{"dependencies":{"pkg":"1.0.0"}}"#)}));
        client.responses.insert(
            "repos/org/repo/compare/sha1...sha1".into(),
            json!({"status":"identical","commits":[],"total_commits":0}),
        );
        client
    }

    #[test]
    fn deployment_poll_rechecks_pending_and_reuses_history_by_sha() {
        let mut client = provider();
        let statuses = "repos/org/repo/deployments/1/statuses?per_page=100";
        let commits = "repos/org/repo/commits?sha=sha1&per_page=100";
        client
            .responses
            .insert(statuses.into(), json!([{"state":"pending"}]));
        client
            .responses
            .insert(commits.into(), json!([{"sha":"sha1"},{"sha":"pr-head"}]));
        let mut repo = Repository::default();
        for state in ["pending", "success", "inactive"] {
            if state != "pending" {
                client.responses.insert(
                    statuses.into(),
                    json!([{"state":state},{"state":"success"}]),
                );
            }
            let observation = observe_deployments(&client, "org/repo", Some(&repo));
            repo.deployments.apply(observation, "poll");
            let d = &repo.deployments.value[0];
            assert_eq!(d.state, state);
            assert_eq!(
                d.ancestors.iter().any(|sha| sha == "pr-head"),
                state != "pending"
            );
        }
        let reads = client.reads.borrow();
        assert_eq!(reads.iter().filter(|path| *path == commits).count(), 1);
        assert_eq!(reads.iter().filter(|path| *path == statuses).count(), 3);
        assert_eq!(reads.len(), 7); // Three single-page lists, three statuses, one history.
    }

    #[test]
    fn provider_failures_are_independent_patches_not_empty_repositories() {
        let first = provider();
        let mut repo = Repository {
            name: "org/repo".into(),
            ..Default::default()
        };
        repo.observe(observe_delivery(&first, "org/repo", None, None), "first");
        assert_eq!(repo.advisories.value[0].id, "GHSA-test");
        assert_eq!(repo.deployments.value[0].state, "success");
        assert_eq!(repo.releases.value[0].inventory.value.dependencies.len(), 1);
        let mut failed = provider();
        failed
            .lists
            .remove("repos/org/repo/dependabot/alerts?per_page=100");
        failed.lists.remove("repos/org/repo/releases?per_page=100");
        // A status subrequest failure must not replace a known deployment with 'unknown'.
        failed
            .responses
            .remove("repos/org/repo/deployments/1/statuses?per_page=100");
        let observation = observe_delivery(&failed, "org/repo", None, Some(&repo));
        assert!(matches!(
            observation.advisories,
            ComponentOutcome::Failed(_)
        ));
        assert!(matches!(observation.releases, ComponentOutcome::Failed(_)));
        assert!(matches!(
            observation.deployments,
            ComponentOutcome::Failed(_)
        ));
        assert!(matches!(
            observation.upcoming,
            ComponentOutcome::Fresh(Some(_))
        ));
        repo.observe(observation, "second");
        assert_eq!(repo.advisories.value[0].id, "GHSA-test");
        assert_eq!(repo.deployments.value[0].state, "success");
        assert_eq!(repo.releases.value[0].tag, "v1");
        assert!(
            !repo.advisories.status.is_fresh()
                && !repo.deployments.status.is_fresh()
                && !repo.releases.status.is_fresh()
        );
        assert!(repo.upcoming.status.is_fresh());
        assert!(
            !repo
                .upcoming
                .value
                .as_ref()
                .unwrap()
                .pull_requests
                .status
                .is_fresh()
        );
        let mut empty = provider();
        for values in empty.lists.values_mut() {
            values.clear();
        }
        empty.responses.remove("repos/org/repo");
        empty
            .responses
            .insert("repos/org/repo/deployments?per_page=50".into(), json!([]));
        let observation = observe_delivery(&empty, "org/repo", None, Some(&repo));
        assert!(matches!(observation.upcoming, ComponentOutcome::Failed(_)));
        repo.observe(observation, "third");
        assert!(
            repo.advisories.value.is_empty()
                && repo.deployments.value.is_empty()
                && repo.releases.value.is_empty()
        );
        assert!(
            repo.advisories.status.is_fresh()
                && repo.deployments.status.is_fresh()
                && repo.releases.status.is_fresh()
        );
        assert!(repo.upcoming.value.is_some() && !repo.upcoming.status.is_fresh());
    }

    #[test]
    fn only_fresh_successful_inventory_is_reused_and_only_for_the_resolved_commit() {
        let client = provider();
        let mut cached = Repository::default();
        cached.observe(observe_delivery(&client, "org/repo", None, None), "first");
        let mut reuse = provider();
        reuse
            .responses
            .remove("repos/org/repo/git/trees/tree1?recursive=1");
        let mut observed = Repository::default();
        observed.observe(
            observe_delivery(&reuse, "org/repo", None, Some(&cached)),
            "second",
        );
        assert!(observed.releases.value[0].inventory.status.is_fresh());
        assert!(
            !reuse
                .reads
                .borrow()
                .iter()
                .any(|path| path.contains("/git/"))
        );
        reuse.responses.insert(
            "repos/org/repo/commits/v1".into(),
            json!({"sha":"sha2","commit":{"tree":{"sha":"tree1"}}}),
        );
        observed.observe(
            observe_delivery(&reuse, "org/repo", None, Some(&cached)),
            "third",
        );
        assert!(!observed.releases.value[0].inventory.status.is_fresh());
        for inventory in cached
            .releases
            .value
            .iter_mut()
            .chain(cached.upcoming.value.iter_mut())
        {
            inventory
                .inventory
                .apply(ComponentOutcome::Failed("blob timeout".into()), "second");
        }
        reuse.responses.insert(
            "repos/org/repo/commits/v1".into(),
            json!({"sha":"sha1","commit":{"tree":{"sha":"tree1"}}}),
        );
        observed.observe(
            observe_delivery(&reuse, "org/repo", None, Some(&cached)),
            "fourth",
        );
        assert!(!observed.releases.value[0].inventory.status.is_fresh());
        assert_eq!(
            cached.releases.value[0].inventory.value.dependencies.len(),
            1
        );
        // A genuinely successful empty tree is fresh evidence, not an error.
        reuse.responses.insert(
            "repos/org/repo/git/trees/tree1?recursive=1".into(),
            json!({"tree":[],"truncated":false}),
        );
        observed.observe(
            observe_delivery(&reuse, "org/repo", None, Some(&cached)),
            "fifth",
        );
        assert!(
            observed.releases.value[0]
                .inventory
                .value
                .dependencies
                .is_empty()
        );
        assert!(observed.releases.value[0].inventory.status.is_fresh());
    }

    #[test]
    fn failed_inventory_refresh_retains_the_entire_prior_inventory_after_partial_reads() {
        let mut first = provider();
        first
            .responses
            .get_mut("repos/org/repo/git/blobs/blob1")
            .unwrap()["content"] = json!(
            base64::engine::general_purpose::STANDARD
                .encode(r#"{"name":"owned-package","dependencies":{"pkg":"1.0.0"}}"#)
        );
        let mut repo = Repository::default();
        repo.observe(observe_delivery(&first, "org/repo", None, None), "first");
        let original = serde_json::to_value(&repo.releases.value[0].inventory.value).unwrap();

        let mut next = provider();
        next.responses.insert(
            "repos/org/repo/commits/v1".into(),
            json!({"sha":"sha2","commit":{"tree":{"sha":"tree2"}}}),
        );
        next.responses.insert(
            "repos/org/repo/git/trees/tree2?recursive=1".into(),
            json!({"tree":[
                {"path":"package.json","sha":"blob1"},
                {"path":"nested/Cargo.lock","sha":"missing"}
            ]}),
        );
        next.responses.insert(
            "repos/org/repo/compare/sha2...sha1".into(),
            json!({"status":"identical","commits":[],"total_commits":0}),
        );
        repo.observe(
            observe_delivery(&next, "org/repo", None, Some(&repo)),
            "second",
        );
        let restored: Repository =
            serde_json::from_value(serde_json::to_value(&repo).unwrap()).unwrap();
        let inventory = &restored.releases.value[0].inventory;
        assert_eq!(serde_json::to_value(&inventory.value).unwrap(), original);
        assert_eq!(inventory.value.packages[0].name, "owned-package");
        assert_eq!(restored.releases.value[0].resolved_commit.value.sha, "sha2");
        assert!(restored.releases.value[0].resolved_commit.status.is_fresh());
        assert!(
            restored
                .upcoming
                .value
                .as_ref()
                .unwrap()
                .pull_requests
                .status
                .is_fresh()
        );
        assert_eq!(inventory.status.last_success(), Some("first"));
        assert!(
            inventory
                .status
                .error()
                .unwrap()
                .contains("nested/Cargo.lock")
        );
        assert!(
            next.reads
                .borrow()
                .iter()
                .any(|p| p.ends_with("/blobs/blob1"))
        );
        // The independently observed candidate at the old commit remains reusable.
        assert!(restored.upcoming.value.unwrap().inventory.status.is_fresh());
    }

    #[test]
    fn inventory_tree_blob_parse_and_coverage_failures_are_never_empty_successes() {
        for case in [
            "commit",
            "tree",
            "blob",
            "parse",
            "truncated",
            "encoding",
            "content",
            "binary",
            "oversized",
        ] {
            let mut client = provider();
            match case {
                "commit" => {
                    client.responses.remove("repos/org/repo/commits/v1");
                }
                "tree" => {
                    client
                        .responses
                        .remove("repos/org/repo/git/trees/tree1?recursive=1");
                }
                "blob" => {
                    client.responses.remove("repos/org/repo/git/blobs/blob1");
                }
                "parse" => {
                    client
                        .responses
                        .get_mut("repos/org/repo/git/blobs/blob1")
                        .unwrap()["content"] = json!("bm90IGpzb24=");
                }
                "truncated" => {
                    client
                        .responses
                        .get_mut("repos/org/repo/git/trees/tree1?recursive=1")
                        .unwrap()["truncated"] = json!(true);
                }
                "encoding" => {
                    client
                        .responses
                        .get_mut("repos/org/repo/git/blobs/blob1")
                        .unwrap()["encoding"] = json!("utf8");
                }
                "content" => {
                    client
                        .responses
                        .get_mut("repos/org/repo/git/blobs/blob1")
                        .unwrap()
                        .as_object_mut()
                        .unwrap()
                        .remove("content");
                }
                "binary" => {
                    client
                        .responses
                        .get_mut("repos/org/repo/git/trees/tree1?recursive=1")
                        .unwrap()["tree"][0]["path"] = json!("bun.lockb");
                }
                "oversized" => {
                    client
                        .responses
                        .get_mut("repos/org/repo/git/trees/tree1?recursive=1")
                        .unwrap()["tree"][0]["size"] = json!(2_000_001);
                }
                _ => unreachable!(),
            }
            let mut repo = Repository::default();
            repo.observe(observe_delivery(&client, "org/repo", None, None), "first");
            let inventory = &repo.releases.value[0].inventory;
            assert!(
                matches!(
                    inventory.status,
                    EvidenceState::Failed {
                        last_success: None,
                        ..
                    }
                ),
                "{case}"
            );
            assert!(inventory.value.dependencies.is_empty());
        }
    }

    fn release_history() -> FakeGitHub {
        let mut client = provider();
        client
            .lists
            .get_mut("repos/org/repo/releases?per_page=100")
            .unwrap()
            .push(json!({"tag_name":"v0","published_at":"2026-10-01T00:00:00Z"}));
        for (reference, sha, tree) in [("v0", "sha0", "tree0"), ("main", "sha2", "tree2")] {
            client.responses.insert(
                format!("repos/org/repo/commits/{reference}"),
                json!({"sha":sha,"commit":{"tree":{"sha":tree}}}),
            );
            client.responses.insert(
                format!("repos/org/repo/git/trees/{tree}?recursive=1"),
                json!({"tree":[{"path":"package.json","sha":"blob1"}],"truncated":false}),
            );
        }
        client
            .responses
            .remove("repos/org/repo/compare/sha1...sha1");
        for (base, head, number) in [("sha0", "sha1", 1), ("sha1", "sha2", 2)] {
            client.responses.insert(
                format!("repos/org/repo/compare/{base}...{head}"),
                json!({"status":"ahead","commits":[{"sha":head}],"total_commits":1}),
            );
            client.responses.insert(format!("repos/org/repo/commits/{head}/pulls"), json!([{"number":number,"merged_at":"2026-11-01T00:00:00Z","base":{"repo":{"full_name":"org/repo"}}}]));
        }
        client
    }

    fn assert_resolved_once(client: &FakeGitHub) {
        let reads = client.reads.borrow();
        for reference in ["main", "v0", "v1"] {
            assert_eq!(
                reads
                    .iter()
                    .filter(|path| **path == format!("repos/org/repo/commits/{reference}"))
                    .count(),
                1
            );
        }
        assert!(
            reads
                .iter()
                .filter(|path| path.contains("/compare/"))
                .all(|path| !path.contains("v0") && !path.contains("v1") && !path.contains("main"))
        );
    }

    #[test]
    fn all_refs_are_frozen_before_inventory_and_comparisons_even_when_names_move() {
        for phase in [
            "git/trees/tree1?recursive=1",
            "git/blobs/blob1",
            "compare/sha0...sha1",
        ] {
            let mut client = release_history();
            client.moves_on_read.insert(format!("repos/org/repo/{phase}"), ["main", "v0", "v1"].into_iter().map(|reference| (format!("repos/org/repo/commits/{reference}"), json!({"sha":format!("moved-{reference}"),"commit":{"tree":{"sha":"moved-tree"}}}))).collect());
            let mut repo = Repository::default();
            repo.observe(
                observe_delivery(&client, "org/repo", Some("main"), None),
                "first",
            );
            assert_resolved_once(&client);
            let reads = client.reads.borrow();
            let first_downstream = reads
                .iter()
                .position(|path| path.contains("/git/") || path.contains("/compare/"))
                .unwrap();
            for reference in ["main", "v0", "v1"] {
                assert!(
                    reads
                        .iter()
                        .position(|path| *path == format!("repos/org/repo/commits/{reference}"))
                        .unwrap()
                        < first_downstream
                );
            }
            assert_eq!(client.moved.borrow().len(), 3, "{phase}");
            let latest = &repo.releases.value[0];
            let upcoming = repo.upcoming.value.as_ref().unwrap();
            assert_eq!(latest.tag, "v1");
            assert_eq!(upcoming.tag, "main");
            for (release, sha, prs) in [
                (latest, "sha1", vec!["github:org/repo#1"]),
                (upcoming, "sha2", vec!["github:org/repo#2"]),
            ] {
                assert!(release.resolved_commit.status.is_fresh());
                assert!(release.inventory.status.is_fresh());
                assert!(release.pull_requests.status.is_fresh());
                assert_eq!(release.resolved_commit.value.sha, sha);
                assert_eq!(release.inventory.value.commit, sha);
                assert_eq!(release.pull_requests.value, prs);
            }
        }
    }

    #[test]
    fn moved_baseline_and_head_use_current_resolution_despite_failed_inventory_and_stale_cache() {
        let mut repo = Repository::default();
        repo.observe(
            observe_delivery(&release_history(), "org/repo", None, None),
            "first",
        );
        let mut next = release_history();
        for (reference, sha) in [("v0", "new0"), ("v1", "new1"), ("main", "new2")] {
            // Missing tree metadata is an inventory failure, not a resolution failure.
            next.responses.insert(
                format!("repos/org/repo/commits/{reference}"),
                json!({"sha":sha}),
            );
        }
        for (base, head) in [("new0", "new1"), ("new1", "new2")] {
            next.responses.insert(
                format!("repos/org/repo/compare/{base}...{head}"),
                json!({"status":"identical","commits":[],"total_commits":0}),
            );
        }
        repo.observe(
            observe_delivery(&next, "org/repo", None, Some(&repo)),
            "second",
        );
        assert_resolved_once(&next);
        let restored: Repository =
            serde_json::from_value(serde_json::to_value(&repo).unwrap()).unwrap();
        for (release, resolved, old) in [
            (&restored.releases.value[0], "new1", "sha1"),
            (&restored.releases.value[1], "new0", "sha0"),
            (restored.upcoming.value.as_ref().unwrap(), "new2", "sha2"),
        ] {
            assert_eq!(release.resolved_commit.value.sha, resolved);
            assert!(release.resolved_commit.status.is_fresh());
            assert_eq!(release.inventory.value.commit, old);
            assert!(!release.inventory.status.is_fresh());
            assert_eq!(release.inventory.status.last_success(), Some("first"));
        }
        for release in [
            &restored.releases.value[0],
            restored.upcoming.value.as_ref().unwrap(),
        ] {
            assert!(release.pull_requests.status.is_fresh());
            assert!(release.pull_requests.value.is_empty());
        }
        let comparisons: Vec<_> = next
            .reads
            .borrow()
            .iter()
            .filter(|path| path.contains("/compare/"))
            .cloned()
            .collect();
        assert_eq!(
            comparisons,
            [
                "repos/org/repo/compare/new0...new1",
                "repos/org/repo/compare/new1...new2"
            ]
        );
    }

    #[test]
    fn unavailable_resolution_never_compares_using_retained_commit_or_inventory() {
        for missing in ["v0", "v1", "main"] {
            for invalid_sha in [false, true] {
                let mut repo = Repository::default();
                repo.observe(
                    observe_delivery(&release_history(), "org/repo", None, None),
                    "first",
                );
                let mut next = release_history();
                let endpoint = format!("repos/org/repo/commits/{missing}");
                if invalid_sha {
                    next.responses.insert(endpoint, json!({"sha":""}));
                } else {
                    next.responses.remove(&endpoint);
                }
                repo.observe(
                    observe_delivery(&next, "org/repo", None, Some(&repo)),
                    "second",
                );
                assert_resolved_once(&next);
                let release = if missing == "main" {
                    repo.upcoming.value.as_ref().unwrap()
                } else {
                    repo.releases
                        .value
                        .iter()
                        .find(|r| r.tag == missing)
                        .unwrap()
                };
                assert!(!release.resolved_commit.status.is_fresh());
                assert_eq!(release.resolved_commit.status.last_success(), Some("first"));
                assert!(!release.resolved_commit.value.sha.is_empty());
                assert!(!release.inventory.status.is_fresh());
                assert!(!release.inventory.value.commit.is_empty());
                let blocked = if missing == "main" {
                    "sha1...sha2"
                } else {
                    "sha0...sha1"
                };
                assert!(
                    !next
                        .reads
                        .borrow()
                        .iter()
                        .any(|path| path.ends_with(blocked))
                );
                if missing != "main" {
                    assert!(!repo.releases.value[0].pull_requests.status.is_fresh());
                    assert_eq!(
                        repo.releases.value[0].pull_requests.value,
                        ["github:org/repo#1"]
                    );
                }
                if missing != "v0" {
                    let upcoming = repo.upcoming.value.as_ref().unwrap();
                    assert!(!upcoming.pull_requests.status.is_fresh());
                    assert_eq!(upcoming.pull_requests.value, ["github:org/repo#2"]);
                    assert!(
                        !next
                            .reads
                            .borrow()
                            .iter()
                            .any(|path| path.ends_with("compare/sha1...sha2"))
                    );
                }
            }
        }
    }

    #[test]
    fn cache_reuse_is_sha_keyed_across_labels_but_never_assumes_a_label_is_unchanged() {
        let mut repo = Repository::default();
        repo.observe(
            observe_delivery(&provider(), "org/repo", None, None),
            "first",
        );
        let mut next = provider();
        next.lists
            .get_mut("repos/org/repo/releases?per_page=100")
            .unwrap()[0]["tag_name"] = json!("renamed-tag");
        next.responses.insert(
            "repos/org/repo/commits/renamed-tag".into(),
            json!({"sha":"sha1"}),
        );
        next.responses.insert(
            "repos/org/repo/commits/main".into(),
            json!({"sha":"new-main","commit":{"tree":{"sha":"missing"}}}),
        );
        next.responses.insert(
            "repos/org/repo/compare/sha1...new-main".into(),
            json!({"status":"identical","commits":[],"total_commits":0}),
        );
        next.responses
            .remove("repos/org/repo/git/trees/tree1?recursive=1");
        repo.observe(
            observe_delivery(&next, "org/repo", Some("main"), Some(&repo)),
            "second",
        );
        assert_eq!(repo.releases.value[0].tag, "renamed-tag");
        assert!(repo.releases.value[0].inventory.status.is_fresh());
        assert_eq!(repo.releases.value[0].inventory.value.commit, "sha1");
        let upcoming = repo.upcoming.value.as_ref().unwrap();
        assert_eq!(upcoming.resolved_commit.value.sha, "new-main");
        assert_eq!(upcoming.inventory.value.commit, "sha1");
        assert!(!upcoming.inventory.status.is_fresh());
        assert!(upcoming.pull_requests.status.is_fresh());
        assert!(
            !next
                .reads
                .borrow()
                .iter()
                .any(|path| path.contains("tree1"))
        );
    }

    #[test]
    fn a_ref_shared_by_release_and_candidate_is_resolved_only_once() {
        let client = provider();
        let mut repo = Repository::default();
        repo.observe(
            observe_delivery(&client, "org/repo", Some("v1"), None),
            "first",
        );
        assert_eq!(
            client
                .reads
                .borrow()
                .iter()
                .filter(|path| path.as_str() == "repos/org/repo/commits/v1")
                .count(),
            1
        );
        assert!(
            repo.upcoming
                .value
                .as_ref()
                .unwrap()
                .pull_requests
                .status
                .is_fresh()
        );
    }
}
