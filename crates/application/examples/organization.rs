//! Deterministic, offline fixture for the HTTP server and storage measurements.
use anyhow::{Result, ensure};
use chrono::{Duration, NaiveDate};
use falcon_application::sync::SyncJob;
use falcon_core::model::*;
use falcon_sources::{Connections, GitHubComponent, GitHubCursor, GitHubProgress, Scope};
use falcon_storage::Store;
use std::{path::PathBuf, time::Instant};

fn fresh<T>(value: T, at: &str) -> Evidence<T> {
    Evidence {
        value,
        status: EvidenceState::Fresh {
            observed_at: at.into(),
        },
    }
}

fn release(n: usize, version: usize, at: &str, rich: bool) -> Release {
    let sha = format!("{n:020x}{version:020x}");
    let mut inventory = Inventory {
        commit: sha.clone(),
        packages: vec![Package {
            ecosystem: "npm".into(),
            name: format!("@org/service-{n}"),
            version: Some(format!("1.0.{version}")),
            evidence: "package.json".into(),
        }],
        dependencies: vec![Dependency {
            ecosystem: "npm".into(),
            name: format!("@org/service-{}", n / 2),
            version: format!("1.0.{}", version - 1),
            resolved: true,
            evidence: "bun.lock".into(),
        }],
    };
    let mut included = vec![format!("github:org/repo-{n}#{}", version * 8)];
    if rich {
        for i in 0..if n == 0 { 256 } else { 8 } {
            inventory.dependencies.push(Dependency {
                ecosystem: "npm".into(),
                name: format!("library-{i}"),
                version: format!("1.0.{version}"),
                resolved: true,
                evidence: "package-lock.json".into(),
            });
        }
        let batch = if n == 0 { 100 } else { 1 };
        included = (1..=if version == 201 { 10 } else { batch })
            .map(|j| format!("github:org/repo-{n}#{}", (version - 1) * batch + j))
            .collect();
    }
    Release {
        tag: format!("v{version}"),
        published_at: at.into(),
        resolved_commit: fresh(
            ResolvedCommit {
                sha,
                tree_sha: None,
            },
            at,
        ),
        inventory: fresh(inventory, at),
        pull_requests: fresh(included, at),
        ..Default::default()
    }
}

fn main() -> Result<()> {
    let rich = std::env::args().nth(2).as_deref() == Some("--rich");
    let dir = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .expect("supply a fresh output directory"),
    );
    std::fs::create_dir(&dir)?;
    let mut store = Store::open(&dir.join("falcon.sqlite"))?;
    let config = Config {
        repositories: (0..500).map(|i| format!("org/repo-{i}")).collect(),
        users: (0..100)
            .map(|i| Developer {
                name: format!("Developer {i}"),
                github: vec![format!("user{i}")],
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    config.validate()?;
    store.initialize_demo(&config, &Preferences::default())?;
    let mut s = Snapshot::default();
    let end = NaiveDate::from_ymd_opt(2026, 11, 17)
        .unwrap()
        .and_hms_opt(12, 0, 0)
        .unwrap()
        .and_utc();
    let connections = Connections::new(&config);
    let mut jobs = vec![];
    let mut active = Vec::new();
    let initial = (end - Duration::days(730)).to_rfc3339();
    for (n, name) in config.repositories.iter().enumerate() {
        let scope = Scope {
            source: Source::GitHub,
            scope: name.clone(),
        };
        for component in GitHubComponent::ALL {
            jobs.push(SyncJob {
                github: Some(GitHubProgress {
                    component,
                    next_due: 0,
                    cursor: GitHubCursor {
                        initialized: true,
                        page: 1,
                        last_success: Some(initial.clone()),
                        ..Default::default()
                    },
                }),
                item_id: None,
                identity: connections.get(&scope).unwrap().clone(),
                delivery_revoked: false,
                source: scope.source,
                scope: name.clone(),
                state: "Succeeded".into(),
                last_success: Some(initial.clone()),
                error: None,
            });
        }
        let count = match (rich, n) {
            (true, 0) => 20_050,
            (true, 1..=50) => 109,
            _ => 500,
        };
        let versions = if rich && n == 0 { 200 } else { 50 };
        let mut repo = Repository {
            name: name.clone(),
            releases: fresh(Records::default(), &initial),
            upcoming: fresh(
                Some(Release {
                    tag: "main".into(),
                    published_at: String::new(),
                    ..release(n, versions + 1, &initial, rich)
                }),
                &initial,
            ),
            advisories: fresh(Records::default(), &initial),
            deployments: fresh(Records::default(), &initial),
            ..Default::default()
        };
        for i in 1..=count {
            let key = format!("{name}#{i}");
            let author = format!("user{}", (n + i) % 100);
            let open = i > count - 50;
            if open {
                active.push(s.items.len());
            }
            let updated_at = (end - Duration::days((count - i) as i64 + 730)).to_rfc3339();
            s.items.push(Item {
                id: format!("github:{key}"), key,
                title: format!("Update integration {i} for service {n}"),
                url: format!("https://github.com/{name}/pull/{i}"),
                source: Source::GitHub, kind: Kind::PullRequest, scope: name.clone(),
                stage: if open {Stage::Review} else {Stage::Done},
                source_status: if open {"OPEN"} else {"MERGED"}.into(),
                people: vec![author.clone()], description: "Synthetic change to the integration layer.".into(),
                checks: None,
                raw: serde_json::json!({"author":{"login":author},"createdAt":updated_at,"additions":i,"deletions":n}),
                updated_at,
            });
            if rich && (n == 0 || i % 5 == 0) {
                let last = s.items.len() - 1;
                let item = &mut s.items[last];
                item.description =
                    "Integration migration, compatibility checks and rollout instructions.\n"
                        .repeat(60);
                let peer = format!("user{}", (n + i + 1) % 100);
                item.raw["comments"] = serde_json::json!([{"body":"Please cover rollback. ".repeat(45), "author":{"login":peer}, "createdAt":initial}]);
                item.raw["reviews"] = serde_json::json!([{"body":"Reviewed the tests. ".repeat(30), "author":{"login":peer}, "state":"APPROVED", "submittedAt":initial}]);
            }
            if i % 10 == 0 {
                s.edges.push(Edge {
                    from: format!("github:{name}#{i}"),
                    to: format!("github:{name}#{}", i - 1),
                    relation: Relation::DependsOn,
                    condition: None,
                    evidence: "fixture".into(),
                });
            }
        }
        for i in 0..versions {
            let published = (end - Duration::days(730 + 14 * i as i64)).to_rfc3339();
            let r = release(n, versions - i, &published, rich);
            if rich {
                for j in 0..if n == 0 { 20 } else { 2 } {
                    let id = (i * 20 + j + 1) as u64;
                    repo.deployments.value.push(Deployment {
                        id: Some(id),
                        environment: ["staging", "production"][j % 2].into(),
                        reference: r.tag.clone(),
                        sha: r.resolved_commit.value.sha.clone(),
                        created_at: published.clone(),
                        url: format!("https://github.com/{name}/deployments/{id}"),
                        ancestors: vec![],
                        observed_success: true,
                        state: "success".into(),
                    });
                }
            }
            repo.releases.value.push(r);
        }
        if rich {
            for i in 0..if n == 0 { 32 } else { 2 } {
                repo.advisories.value.push(Advisory {
                    id: format!("ADV-{i}"),
                    ecosystem: "npm".into(),
                    package: format!("library-{i}"),
                    vulnerable_range: format!("< 1.0.{}", 10 + i),
                    patched_version: Some(format!("1.0.{}", 10 + i)),
                    state: "fixed".into(),
                    severity: "high".into(),
                    url: format!("https://github.com/{name}/security/{i}"),
                });
            }
        }
        s.repositories.push(repo);
    }
    let start = Instant::now();
    let mut times = vec![];
    let mut checkpoints = vec![];
    for day in 0..=730 {
        let at = end - Duration::days(730 - day);
        s.synced_at = at.to_rfc3339();
        let churn = rich && day > 670;
        for j in 0..if churn { 1000 } else { 50 } {
            let pos =
                active[((day as usize * 50 + j) % 500) * 50 + (day as usize / 10 + j / 500) % 50];
            s.items[pos].updated_at = s.synced_at.clone();
            if churn {
                let item = &mut s.items[pos];
                item.raw["additions"] = serde_json::json!(day + j as i64);
                item.raw["reviews"] = serde_json::json!([{"author":{"login":"user99"}, "state":"COMMENTED", "submittedAt":s.synced_at}]);
            }
        }
        if day > 0 {
            let changed: Vec<_> = (0..8)
                .map(|i| ((day as usize * 50 + i) % 500) * GitHubComponent::ALL.len())
                .collect();
            for &n in &changed {
                jobs[n].last_success = Some(s.synced_at.clone());
                jobs[n].github.as_mut().unwrap().cursor.last_success = Some(s.synced_at.clone());
            }
            let tick = Instant::now();
            store.checkpoint_batch(&s, &jobs, &changed)?;
            checkpoints.push(tick.elapsed());
        }
        let tick = Instant::now();
        store.commit_observation(
            &Observation {
                observed_at: at,
                snapshot: s.clone(),
            },
            &jobs,
        )?;
        if day > 0 {
            times.push(tick.elapsed());
        }
    }
    ensure!(s.items.len() == 250_000);
    times.sort();
    checkpoints.sort();
    println!(
        "rich={rich}, 500 repos, 250000 PRs, 3500 jobs, 731 daily observations: {:?}; checkpoint p50 {:?} p95 {:?}; observation commit p50 {:?} p95 {:?}",
        start.elapsed(),
        checkpoints[365],
        checkpoints[693],
        times[365],
        times[693]
    );
    Ok(())
}
