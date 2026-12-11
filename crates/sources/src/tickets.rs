use crate::text;
use anyhow::{Context, Result};
use falcon_core::model::*;
use reqwest::blocking::Client;
use serde_json::{Value, json};
use std::time::Duration;

pub(crate) fn client() -> Result<Client> {
    Ok(Client::builder()
        .timeout(Duration::from_secs(45))
        .redirect(reqwest::redirect::Policy::none())
        .build()?)
}
pub(crate) fn secret(name: &str) -> Result<String> {
    std::env::var(name).with_context(|| format!("Environment variable {name} is not set"))
}

pub fn jira(config: &JiraConfig, since: Option<&str>, item: Option<&str>) -> Result<Vec<Item>> {
    if config.projects.is_empty() {
        return Ok(Vec::new());
    }
    let client = client()?;
    let email = secret(&config.email_env)?;
    let token = secret(&config.token_env)?;
    let mut items = Vec::new();
    let mut next: Option<String> = None;
    let base = config.base_url.trim_end_matches('/');
    loop {
        crate::check_running()?;
        let updated = since
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|s| {
                format!(
                    " AND updated >= \"{}\"",
                    (s - chrono::Duration::days(1)).format("%Y-%m-%d")
                )
            })
            .unwrap_or_default();
        let mut jql = format!(
            "project in ({}){updated} ORDER BY updated DESC",
            config
                .projects
                .iter()
                .map(|p| format!("\"{p}\""))
                .collect::<Vec<_>>()
                .join(",")
        );
        if let Some(key) = item {
            anyhow::ensure!(
                key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'),
                "Invalid Jira key"
            );
            jql = format!("key = \"{key}\"");
        }
        let mut query = vec![
            ("jql", jql),
            ("maxResults", "100".into()),
            (
                "fields",
                "summary,status,project,assignee,description,updated,comment,issuelinks".into(),
            ),
        ];
        if let Some(next) = &next {
            query.push(("nextPageToken", next.clone()));
        }
        let response: Value = crate::http::send(
            client
                .get(format!("{base}/rest/api/3/search/jql"))
                .basic_auth(&email, Some(&token))
                .query(&query),
        )?
        .json()?;
        let issues = response["issues"]
            .as_array()
            .context("Missing Jira issues")?;
        for issue in issues {
            let fields = &issue["fields"];
            let key = text(issue, "key");
            let status = text(&fields["status"], "name");
            let category = text(&fields["status"]["statusCategory"], "key");
            let stage = match category.as_str() {
                "done" => Stage::Done,
                "indeterminate" => Stage::InProgress,
                _ => Stage::Backlog,
            };
            let mut raw = issue.clone();
            raw["comments"] = Value::Array(
                fields["comment"]["comments"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|comment| json!({"body": adf_text(&comment["body"]), "author": comment["author"], "created": comment["created"]}))
                    .collect(),
            );
            items.push(Item {
                id: format!("jira:{base}:{key}"),
                key,
                title: text(fields, "summary"),
                url: format!("{base}/browse/{}", text(issue, "key")),
                source: Source::Jira,
                kind: Kind::Ticket,
                scope: text(&fields["project"], "key"),
                stage,
                source_status: status,
                people: fields["assignee"]["accountId"]
                    .as_str()
                    .map(|s| vec![s.into()])
                    .unwrap_or_default(),
                description: adf_text(&fields["description"]),
                updated_at: text(fields, "updated"),
                ci: None,
                merge_status: None,
                raw,
            });
        }
        let token = response["nextPageToken"].as_str().map(str::to_owned);
        if response["isLast"].as_bool() == Some(true) || token.is_none() {
            break;
        }
        anyhow::ensure!(token != next, "Jira returned a repeated pagination cursor");
        next = token;
    }
    Ok(items)
}

fn adf_text(value: &Value) -> String {
    if let Some(text) = value.as_str() {
        return text.into();
    }
    let mut output = value["text"].as_str().unwrap_or_default().to_owned();
    for mark in value["marks"].as_array().into_iter().flatten() {
        output = match mark["type"].as_str() {
            Some("strong") => format!("**{output}**"),
            Some("em") => format!("*{output}*"),
            Some("strike") => format!("~~{output}~~"),
            Some("code") => format!("`{output}`"),
            Some("link") => format!("[{output}]({})", text(&mark["attrs"], "href")),
            _ => output,
        };
    }
    for child in value["content"].as_array().into_iter().flatten() {
        output.push_str(&adf_text(child));
    }
    match value["type"].as_str() {
        Some("heading") => format!(
            "{} {}\n\n",
            "#".repeat(value["attrs"]["level"].as_u64().unwrap_or(2).clamp(1, 6) as usize),
            output.trim()
        ),
        Some("paragraph") => format!("{output}\n\n"),
        Some("listItem") => format!("- {}\n", output.trim().replace('\n', "\n  ")),
        Some("hardBreak") => "  \n".into(),
        Some("rule") => "\n---\n".into(),
        Some("blockquote") => format!("> {}\n\n", output.trim().replace('\n', "\n> ")),
        Some("codeBlock") => format!(
            "\n```{}\n{output}\n```\n",
            text(&value["attrs"], "language")
        ),
        Some("mention") => text(&value["attrs"], "text"),
        Some("inlineCard") => text(&value["attrs"], "url"),
        _ => output,
    }
}

pub fn linear(config: &LinearConfig, since: Option<&str>, item: Option<&str>) -> Result<Vec<Item>> {
    if config.teams.is_empty() {
        return Ok(Vec::new());
    }
    let client = client()?;
    let token = secret(&config.token_env)?;
    let mut items = Vec::new();
    let mut after: Option<String> = None;
    loop {
        crate::check_running()?;
        let mut filter = json!({"team":{"key":{"in":config.teams}}});
        if let Some(id) = item {
            filter["id"] = json!({"eq":id});
        }
        if let Some(since) = since {
            filter["updatedAt"] = json!({"gte":since});
        }
        let body = json!({"query": "query($filter:IssueFilter!, $after:String) { issues(first:100, after:$after, filter:$filter) { nodes { id identifier title url description updatedAt assignee { id } team { key } state { name type } comments(first:100) { nodes { body createdAt user { name } } } } pageInfo { hasNextPage endCursor } } }", "variables": {"filter": filter, "after": after}});
        let response: Value = crate::http::send(
            client
                .post("https://api.linear.app/graphql")
                .header("Authorization", &token)
                .json(&body),
        )?
        .json()?;
        anyhow::ensure!(
            response["errors"].is_null(),
            "Linear GraphQL: {}",
            response["errors"]
        );
        let issues = &response["data"]["issues"];
        for issue in issues["nodes"]
            .as_array()
            .context("Missing Linear issues")?
        {
            let stage = match text(&issue["state"], "type").as_str() {
                "completed" | "canceled" => Stage::Done,
                "started" => Stage::InProgress,
                "unstarted" => Stage::Ready,
                _ => Stage::Backlog,
            };
            let mut raw = issue.clone();
            raw["comments"] = issue["comments"]["nodes"].clone();
            items.push(Item {
                id: format!("linear:{}", text(issue, "id")),
                key: text(issue, "identifier"),
                title: text(issue, "title"),
                url: text(issue, "url"),
                source: Source::Linear,
                kind: Kind::Ticket,
                scope: text(&issue["team"], "key"),
                stage,
                source_status: text(&issue["state"], "name"),
                people: issue["assignee"]["id"]
                    .as_str()
                    .map(|s| vec![s.into()])
                    .unwrap_or_default(),
                description: text(issue, "description"),
                updated_at: text(issue, "updatedAt"),
                ci: None,
                merge_status: None,
                raw,
            });
        }
        if issues["pageInfo"]["hasNextPage"].as_bool() != Some(true) {
            break;
        }
        let next = issues["pageInfo"]["endCursor"]
            .as_str()
            .context("Missing Linear cursor")?
            .to_owned();
        anyhow::ensure!(
            after.as_ref() != Some(&next),
            "Linear repeated pagination cursor"
        );
        after = Some(next);
    }
    Ok(items)
}
