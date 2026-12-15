use crate::{Options, Scenario};
use chrono::{DateTime, Duration, Utc};
use falcon_core::model::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RepositorySpec {
    pub name: String,
    pub packages: Vec<Package>,
    pub baseline_dependencies: Vec<Dependency>,
    pub dependencies: Vec<Dependency>,
    #[serde(default)]
    pub advisories: Vec<Advisory>,
    #[serde(default)]
    pub candidate_inventory_error: Option<String>,
    #[serde(default)]
    pub advisories_error: Option<String>,
}

fn fresh<T>(value: T, at: DateTime<Utc>) -> Evidence<T> {
    Evidence {
        value,
        status: EvidenceState::Fresh {
            observed_at: at.to_rfc3339(),
        },
    }
}

pub fn build(
    scenario: &Scenario,
    items: &[Item],
    options: &Options,
    at: DateTime<Utc>,
) -> Vec<Repository> {
    scenario.repositories.iter().map(|spec| {
        let releases = [("v1.1.0", 2, false), ("v1.0.0", 10, true)]
            .into_iter()
            .filter_map(|(tag, days, baseline)| {
                let published = options.at - Duration::days(days);
                (published <= at).then(|| release(spec, items, tag, baseline, Some(published), at))
            }).collect::<Records<_>>();
        let branch = scenario.config.release_branches.get(&spec.name).map(String::as_str).unwrap_or("main");
        let mut candidate = release(spec, items, branch, false, None, at);
        if let Some(error) = &spec.candidate_inventory_error {
            candidate.inventory.status = EvidenceState::Failed { error: error.clone(), last_success: Some((at - Duration::hours(12)).to_rfc3339()) };
            candidate.notes.push("Synthetic failed read retaining an earlier successful inventory.".into());
        }
        let mut advisories = fresh(Records::from(spec.advisories.clone()), at);
        if let Some(error) = &spec.advisories_error {
            advisories.status = EvidenceState::Failed { error: error.clone(), last_success: Some((at - Duration::hours(12)).to_rfc3339()) };
        }
        let deployments = releases.iter().enumerate().flat_map(|(i, release)| {
            let sha = release.inventory.value.commit.clone();
            let ancestors: Vec<_> = items.iter().filter(|item| item.scope == spec.name && item.source_status == "MERGED" && item.raw["mergedAt"].as_str().is_some_and(|at| at <= release.published_at.as_str())).filter_map(|item|item.raw["headRefOid"].as_str().map(str::to_owned)).collect();
            ["staging", "production"].into_iter().enumerate().map(move |(j, environment)| Deployment {
                ancestors: ancestors.clone(),
                observed_success: !(i == 0 && j == 1 && spec.name.ends_with("/web")),
                id: Some((i * 10 + j + 1) as u64),
                environment: environment.into(), sha: sha.clone(), reference: release.tag.clone(),
                state: if i == 0 && j == 1 && spec.name.ends_with("/web") { "failure" } else { "success" }.into(),
                created_at: release.published_at.clone(),
                url: format!("https://github.com/{}/deployments/{}", spec.name, i * 10 + j + 1),
            })
        }).collect();
        Repository {
            name: spec.name.clone(), releases: fresh(releases, at), upcoming: fresh(Some(candidate), at),
            advisories, deployments: fresh(deployments, at),
            notes: vec!["Synthetic release inventories and deployment evidence; no repository was fetched.".into()],
        }
    }).collect()
}

fn release(
    spec: &RepositorySpec,
    items: &[Item],
    tag: &str,
    baseline: bool,
    published: Option<DateTime<Utc>>,
    at: DateTime<Utc>,
) -> Release {
    let hash = crate::items::variation(0, &format!("{}:{tag}", spec.name));
    let sha = format!("{hash:016x}{hash:024x}");
    let included = items
        .iter()
        .filter(|item| item.source == Source::GitHub && item.scope == spec.name)
        .filter(|item| match published {
            Some(published) => item.raw["mergedAt"]
                .as_str()
                .and_then(|s| s.parse::<DateTime<Utc>>().ok())
                .is_some_and(|merged| {
                    merged <= published && merged > published - Duration::days(10)
                }),
            None => item.stage != Stage::Done,
        })
        .map(|item| item.id.clone())
        .collect();
    Release {
        tag: tag.into(),
        url: match published {
            Some(_) => format!("https://github.com/{}/releases/tag/{tag}", spec.name),
            None => format!("https://github.com/{}/tree/{tag}", spec.name),
        },
        published_at: published.map(|at| at.to_rfc3339()).unwrap_or_default(),
        resolved_commit: fresh(
            ResolvedCommit {
                sha: sha.clone(),
                tree_sha: Some(format!("{:040x}", hash.wrapping_add(1))),
            },
            at,
        ),
        inventory: fresh(
            Inventory {
                commit: sha,
                dependencies: if baseline {
                    spec.baseline_dependencies.clone()
                } else {
                    spec.dependencies.clone()
                },
                packages: spec.packages.clone(),
            },
            at,
        ),
        pull_requests: fresh(included, at),
        notes: vec!["Synthetic source evidence".into()],
    }
}
