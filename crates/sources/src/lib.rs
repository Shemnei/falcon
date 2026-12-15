mod connections;
pub mod dependencies;
pub mod discovery;
mod github;
mod http;
pub mod relationships;
mod tickets;

pub use connections::{Connections, DeliveryConfiguration, ScopeIdentity, WorkConnection};
pub use github::{GitHubComponent, GitHubCursor, GitHubJob, GitHubProgress};
pub use github::{
    configure_cache as configure_github_cache, cooldown_until as github_cooldown_until,
};

use falcon_core::model::*;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);
pub fn shutdown() {
    SHUTTING_DOWN.store(true, Ordering::Release);
}
pub(crate) fn check_running() -> anyhow::Result<()> {
    anyhow::ensure!(!SHUTTING_DOWN.load(Ordering::Acquire), "Shutting down");
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Scope {
    pub source: Source,
    pub scope: String,
}

pub fn scopes(config: &Config) -> Vec<Scope> {
    let groups: [Vec<Scope>; 3] = [
        config
            .repositories
            .iter()
            .map(|scope| Scope {
                source: Source::GitHub,
                scope: scope.clone(),
            })
            .collect(),
        config
            .jira
            .iter()
            .flat_map(|c| &c.projects)
            .map(|scope| Scope {
                source: Source::Jira,
                scope: scope.clone(),
            })
            .collect(),
        config
            .linear
            .iter()
            .flat_map(|c| &c.teams)
            .map(|scope| Scope {
                source: Source::Linear,
                scope: scope.clone(),
            })
            .collect(),
    ];
    (0..groups.iter().map(Vec::len).max().unwrap_or(0))
        .flat_map(|index| groups.iter().filter_map(move |g| g.get(index).cloned()))
        .collect()
}

pub struct Job {
    pub github: Option<GitHubJob>,
    pub identity: ScopeIdentity,
    pub item: Option<Item>,
    pub scope: Scope,
    pub since: Option<String>,
    pub repository: Option<std::sync::Arc<Repository>>,
}
pub struct ScopeResult {
    pub github: Option<GitHubProgress>,
    pub items: Vec<Item>,
    pub repository: Option<RepositoryObservation>,
    pub incremental: bool,
}
pub enum Update {
    Started(usize),
    Finished(usize, Box<anyhow::Result<ScopeResult>>),
}

/// One bounded queue shared by all providers; results are consumed as jobs finish.
pub fn sync(config: &Config, jobs: &[Job], progress: impl FnMut(Vec<Update>) -> bool) {
    run_jobs(jobs, |job| sync_scope(config, job), progress);
}

fn run_jobs(
    jobs: &[Job],
    run: impl Fn(&Job) -> anyhow::Result<ScopeResult> + Sync,
    mut progress: impl FnMut(Vec<Update>) -> bool,
) {
    let next = AtomicUsize::new(0);
    std::thread::scope(|threads| {
        let (tx, rx) = std::sync::mpsc::sync_channel(4);
        for _ in 0..jobs.len().min(4) {
            let tx = tx.clone();
            let next = &next;
            let run = &run;
            threads.spawn(move || {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(job) = jobs.get(index) else {
                        break;
                    };
                    if check_running().is_err() || tx.send(Update::Started(index)).is_err() {
                        break;
                    }
                    let result = run(job);
                    if tx.send(Update::Finished(index, Box::new(result))).is_err() {
                        break;
                    }
                }
            });
        }
        drop(tx);
        while let Ok(first) = rx.recv() {
            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(500);
            let mut batch = vec![first];
            while batch.len() < 32 {
                let Some(wait) = deadline.checked_duration_since(std::time::Instant::now()) else {
                    break;
                };
                let Ok(update) = rx.recv_timeout(wait) else {
                    break;
                };
                batch.push(update);
            }
            if !progress(batch) {
                break;
            }
        }
    });
}

fn sync_scope(config: &Config, job: &Job) -> anyhow::Result<ScopeResult> {
    check_running()?;
    if job.scope.source == Source::GitHub && job.item.is_none() {
        return github::run(job);
    }
    let since = job.since.as_deref();
    let (items, repository) = match job.scope.source {
        Source::GitHub => {
            github::sync_item(&job.scope.scope, &job.item.as_ref().expect("item job").key)?
        }
        Source::Jira => {
            let mut source = config
                .jira
                .clone()
                .ok_or_else(|| anyhow::anyhow!("Jira disabled"))?;
            source.projects = vec![job.scope.scope.clone()];
            (
                tickets::jira(&source, since, job.item.as_ref().map(|i| i.key.as_str()))?,
                None,
            )
        }
        Source::Linear => {
            let mut source = config
                .linear
                .clone()
                .ok_or_else(|| anyhow::anyhow!("Linear disabled"))?;
            source.teams = vec![job.scope.scope.clone()];
            (
                tickets::linear(
                    &source,
                    since,
                    job.item
                        .as_ref()
                        .map(|i| i.id.trim_start_matches("linear:")),
                )?,
                None,
            )
        }
    };
    if let Some(item) = &job.item {
        anyhow::ensure!(
            items.len() == 1 && items[0].id == item.id && items[0].scope == job.scope.scope,
            "Item unavailable or moved; cached record retained. Refresh its scope to reconcile."
        );
    }
    Ok(ScopeResult {
        github: None,
        items,
        repository,
        incremental: since.is_some() || job.item.is_some(),
    })
}

fn text(value: &serde_json::Value, key: &str) -> String {
    value[key].as_str().unwrap_or_default().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn item_job_fetches_only_requested_jira_issue_and_rejects_moves() {
        use std::io::{Read, Write};
        for project in ["ENG", "OTHER"] {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            let server = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                    .unwrap();
                let mut request = Vec::new();
                while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                    let mut buffer = [0; 1024];
                    let n = stream.read(&mut buffer).unwrap();
                    assert!(n > 0);
                    request.extend_from_slice(&buffer[..n]);
                }
                let first = std::str::from_utf8(&request)
                    .unwrap()
                    .lines()
                    .next()
                    .unwrap();
                assert!(first.contains("jql=key+%3D+%22ENG-1%22"));
                let body = serde_json::json!({"issues":[{"key":"ENG-1","fields":{"summary":"Fresh title","project":{"key":project},"status":{"name":"In progress","statusCategory":{"key":"indeterminate"}},"description":"Fresh body"}}],"isLast":true}).to_string();
                write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body).unwrap();
            });
            // Existing environment variable names supply dummy credentials to the local fixture.
            let config = Config {
                jira: Some(JiraConfig {
                    base_url: base.clone(),
                    projects: vec!["ENG".into()],
                    email_env: "PATH".into(),
                    token_env: "PATH".into(),
                }),
                ..Default::default()
            };
            let item: Item = serde_json::from_value(serde_json::json!({"id":format!("jira:{base}:ENG-1"),"key":"ENG-1","title":"Old title","url":"","source":"Jira","kind":"Ticket","scope":"ENG","stage":"Backlog","source_status":"Open","people":[],"description":"","updated_at":"","raw":null})).unwrap();
            let result = sync_scope(
                &config,
                &Job {
                    github: None,
                    identity: Connections::new(&config)
                        .get(&Scope {
                            source: Source::Jira,
                            scope: "ENG".into(),
                        })
                        .unwrap()
                        .clone(),
                    scope: Scope {
                        source: Source::Jira,
                        scope: "ENG".into(),
                    },
                    item: Some(item),
                    since: None,
                    repository: None,
                },
            );
            server.join().unwrap();
            if project == "ENG" {
                let result = result.unwrap();
                assert!(result.incremental);
                assert_eq!(result.items.len(), 1);
                assert_eq!(result.items[0].title, "Fresh title");
            } else {
                assert!(result.is_err());
            }
        }
    }
    #[test]
    fn bounded_jobs_keep_processing_after_individual_failures() {
        let jobs: Vec<_> = (0..200)
            .map(|i| Job {
                github: None,
                identity: ScopeIdentity {
                    work: WorkConnection::GitHub,
                    delivery: Some(DeliveryConfiguration {
                        release_branch: None,
                    }),
                },
                item: None,
                scope: Scope {
                    source: Source::GitHub,
                    scope: i.to_string(),
                },
                since: None,
                repository: None,
            })
            .collect();
        let active = AtomicUsize::new(0);
        let maximum = AtomicUsize::new(0);
        let barrier = std::sync::Barrier::new(4);
        let mut started = 0;
        let mut completed = 0;
        let mut failed = 0;
        run_jobs(
            &jobs,
            |job| {
                let i: usize = job.scope.scope.parse().unwrap();
                maximum.fetch_max(active.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                if i < 4 {
                    barrier.wait();
                }
                active.fetch_sub(1, Ordering::SeqCst);
                if i % 7 == 0 {
                    anyhow::bail!("Synthetic source failure");
                }
                Ok(ScopeResult {
                    github: None,
                    items: vec![],
                    repository: None,
                    incremental: false,
                })
            },
            |batch| {
                for update in batch {
                    match update {
                        Update::Started(_) => started += 1,
                        Update::Finished(_, result) => {
                            completed += 1;
                            failed += usize::from(result.is_err());
                        }
                    }
                }
                true
            },
        );
        assert_eq!(maximum.load(Ordering::SeqCst), 4);
        assert_eq!((started, completed, failed), (200, 200, 29));
    }
}
pub mod credentials;
