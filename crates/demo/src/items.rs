use crate::{ItemSpec, Options, Scenario};
use chrono::{DateTime, Duration, Utc};
use falcon_core::model::*;
use serde_json::json;

pub fn key(spec: &ItemSpec) -> String {
    match spec.source {
        Source::GitHub => format!("{}#{}", spec.scope, spec.number),
        _ => format!("{}-{}", spec.scope, spec.number),
    }
}

// Explicit stable hashing keeps fixed seeds reproducible across Rust versions.
pub fn variation(seed: u64, key: &str) -> u64 {
    key.bytes().fold(seed ^ 0xcbf29ce484222325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
    })
}

pub fn build(
    scenario: &Scenario,
    spec: &ItemSpec,
    options: &Options,
    at: DateTime<Utc>,
) -> Option<Item> {
    let key = key(spec);
    let hash = variation(options.seed, &key);
    let days = spec.created_days_ago.unwrap_or(3 + (hash % 26) as u32);
    let created = options.at - Duration::days(i64::from(days));
    if at < created {
        return None;
    }
    // Each item's timeline approaches its authored final state at a stable point
    // before the reference instant. Snapshots never expose future close events.
    let cycle_hours = if spec.number >= 10000 {
        24 + (hash % 48) as i64
    } else {
        i64::from(days) * 18
    };
    let finish = created + Duration::hours(cycle_hours);
    let phase = if at >= finish {
        4
    } else {
        ((at - created).num_seconds() * 4 / (finish - created).num_seconds()) as usize
    };
    let final_index = Stage::ALL
        .iter()
        .position(|stage| *stage == spec.stage)
        .expect("known stage");
    let stage = if spec.source == Source::GitHub {
        if phase == 4 {
            spec.stage
        } else if phase < 2 {
            Stage::InProgress
        } else {
            Stage::Review
        }
    } else {
        Stage::ALL[phase.min(final_index)]
    };
    let updated = if phase == 4 {
        finish
    } else {
        created + (finish - created) * phase as i32 / 4
    };
    let user = &scenario.config.users[spec.person];
    let peer = &scenario.config.users[(spec.person + 1) % scenario.config.users.len()];
    let identity = |user: &Developer| {
        match spec.source {
            Source::GitHub => user.github.first(),
            Source::Jira => user.jira.first(),
            Source::Linear => user.linear.first(),
        }
        .cloned()
        .unwrap_or_else(|| "unmapped-demo-user".into())
    };
    let person = identity(user);
    let comments = spec.comments.iter().map(|body| json!({
        "body": body, "author": {"login": identity(peer), "displayName": peer.name},
        "user": {"name": peer.name}, "createdAt": created.to_rfc3339(), "created": created.to_rfc3339()
    })).collect::<Vec<_>>();
    let group = if spec.number < 10000 {
        "Dependency lab"
    } else {
        "Generated sample"
    };
    let description = format!(
        "{}\n\n---\nSynthetic offline test data · {} · {group}",
        spec.description, scenario.name
    );
    let (id, url, status, raw, checks, people) = match spec.source {
        Source::GitHub => {
            let status = if stage == Stage::Done {
                if spec.closed_unmerged {
                    "CLOSED"
                } else {
                    "MERGED"
                }
            } else {
                "OPEN"
            };
            let draft = stage == Stage::InProgress;
            let failed = spec.ci_failed && stage != Stage::Done;
            let merge = if spec.merge_ready && !failed && !draft {
                "CLEAN"
            } else if failed {
                "BLOCKED"
            } else {
                "UNSTABLE"
            };
            let url = format!("https://github.com/{}/pull/{}", spec.scope, spec.number);
            let raw = json!({
                "number": spec.number, "title": spec.title, "url": url, "body": description,
                "state": status, "isDraft": draft, "author": {"login": person},
                "assignees": [{"login": person}], "reviewRequests": [{"login": identity(peer)}],
                "labels": [{"name": if hash % 2 == 0 { "enhancement" } else { "maintenance" }}],
                "mergeCommit": if status == "MERGED" { Some(json!({"oid": format!("{:040x}", hash ^ 0xabcdef)})) } else { None },
                "completeReviews":true,
                "reviewTimeline":if phase>=2 {json!([{ "__typename":"ReadyForReviewEvent","createdAt":(created+(finish-created)/2).to_rfc3339()},{"__typename":"ReviewRequestedEvent","createdAt":(created+(finish-created)/2).to_rfc3339(),"requestedReviewer":{"login":identity(peer)}}])}else{json!([])},
                "reviews": if phase >= 3 { json!([{"author":{"login":identity(peer)},"state":"APPROVED","createdAt":(created+(finish-created)*2/3).to_rfc3339(),"submittedAt":(created+(finish-created)*3/4).to_rfc3339()}]) } else { json!([]) },
                "createdAt": created.to_rfc3339(), "updatedAt": updated.to_rfc3339(),
                "closedAt": if stage == Stage::Done { Some(finish.to_rfc3339()) } else { None },
                "mergedAt": if status == "MERGED" { Some(finish.to_rfc3339()) } else { None },
                "additions": 20 + hash % 800, "deletions": 3 + hash % 120, "changedFiles": 1 + hash % 15,
                "headRefOid": format!("{hash:040x}"), "comments": comments
            });
            let checks = Checks {
                sha: format!("{hash:040x}"),
                merge_status: Some(merge.into()),
                complete: true,
                rows: vec![
                    Check {
                        source: CheckSource::CheckRun,
                        name: "unit tests".into(),
                        status: "SUCCESS".into(),
                        url: Some(format!("{url}/checks")),
                    },
                    Check {
                        source: CheckSource::CommitStatus,
                        name: "integration tests".into(),
                        status: if failed { "FAILURE" } else { "SUCCESS" }.into(),
                        url: Some(format!("{url}/checks")),
                    },
                ],
            };
            (
                format!("github:{key}"),
                url,
                status.to_owned(),
                raw,
                Some(checks),
                vec![person, identity(peer)],
            )
        }
        Source::Jira => {
            let base = scenario
                .config
                .jira
                .as_ref()
                .expect("validated Jira scope")
                .base_url
                .trim_end_matches('/');
            let status = stage.label().to_owned();
            let links = spec.native_blocked_by.iter().map(|target| json!({
                "type": {"name":"Blocks", "inward":"is blocked by", "outward":"blocks"}, "inwardIssue":{"key":target}
            })).collect::<Vec<_>>();
            let raw = json!({"key":key,"fields":{
                "summary":spec.title,"description":description,"updated":updated.to_rfc3339(),
                "project":{"key":spec.scope},"assignee":{"accountId":person,"displayName":user.name},
                "status":{"name":status,"statusCategory":{"key": if stage == Stage::Done {"done"} else if matches!(stage, Stage::InProgress | Stage::Review) {"indeterminate"} else {"new"}}},
                "issuelinks":links,"comment":{"comments":comments}
            },"comments":comments});
            (
                format!("jira:{base}:{key}"),
                format!("{base}/browse/{key}"),
                status,
                raw,
                None,
                vec![person],
            )
        }
        Source::Linear => {
            let uuid = format!(
                "{:08x}-0000-4000-8000-{:012x}",
                (hash >> 32) as u32,
                hash & 0xffffffffffff
            );
            let url = format!("https://linear.app/falcon-demo/issue/{key}/synthetic-work");
            let status = stage.label().to_owned();
            let raw = json!({"id":uuid,"identifier":key,"title":spec.title,"url":url,"description":description,
                "updatedAt":updated.to_rfc3339(),"assignee":{"id":person},"team":{"key":spec.scope},
                "state":{"name":status,"type":match stage {Stage::Done=>"completed", Stage::InProgress|Stage::Review=>"started", Stage::Ready=>"unstarted", Stage::Backlog=>"backlog"}},"comments":comments});
            (
                format!("linear:{uuid}"),
                url,
                status,
                raw,
                None,
                vec![person],
            )
        }
    };
    Some(Item {
        id,
        key,
        title: spec.title.clone(),
        url,
        source: spec.source,
        kind: if spec.source == Source::GitHub {
            Kind::PullRequest
        } else {
            Kind::Ticket
        },
        scope: spec.scope.clone(),
        stage,
        source_status: status,
        people,
        description,
        updated_at: updated.to_rfc3339(),
        checks,
        raw,
    })
}
