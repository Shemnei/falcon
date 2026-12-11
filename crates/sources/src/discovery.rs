//! Explicit, read-only configuration discovery; never changes the included scope.
use crate::github::GitHubRead;
use crate::{github, text, tickets};
use anyhow::{Context, Result};
use falcon_core::model::Config;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Provider {
    GitHub,
    Jira,
    Linear,
}

impl Provider {
    pub const ALL: [Self; 3] = [Self::GitHub, Self::Jira, Self::Linear];
    pub fn label(self) -> &'static str {
        match self {
            Self::GitHub => "GitHub",
            Self::Jira => "Jira",
            Self::Linear => "Linear",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Operation {
    Check,
    Scopes,
    Identities(String),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Choice {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Discovery {
    pub message: String,
    pub choices: Vec<Choice>,
    pub next_cursor: Option<String>,
}

pub fn discover(
    provider: Provider,
    operation: &Operation,
    config: &Config,
    cursor: Option<&str>,
) -> Result<Discovery> {
    let isolated = Config {
        jira: if provider == Provider::Jira {
            config.jira.clone()
        } else {
            None
        },
        linear: if provider == Provider::Linear {
            config.linear.clone()
        } else {
            None
        },
        ..Default::default()
    };
    isolated.validate()?;
    match provider {
        Provider::GitHub => github_discovery(operation, cursor),
        Provider::Jira => jira_discovery(operation, &isolated, cursor),
        Provider::Linear => linear_discovery(operation, &isolated, cursor),
    }
}

fn github_discovery(operation: &Operation, cursor: Option<&str>) -> Result<Discovery> {
    match operation {
        Operation::Check => {
            let user = github::GitHubCli.get("user")?;
            Ok(Discovery {
                message: format!("Connected through gh as {}", text(&user, "login")),
                choices: vec![],
                next_cursor: None,
            })
        }
        Operation::Scopes => {
            let page: usize = cursor
                .unwrap_or("1")
                .parse()
                .context("Invalid discovery cursor")?;
            anyhow::ensure!(page > 0, "Invalid discovery page");
            let response = github::GitHubCli.get(&format!(
                "user/repos?per_page=100&page={page}&sort=full_name&affiliation=owner,collaborator,organization_member"
            ))?;
            let repositories = response.as_array().context("Missing GitHub repositories")?;
            Ok(Discovery {
                next_cursor: (repositories.len() == 100).then(|| (page + 1).to_string()),
                message: format!(
                    "{} repositories on this page. Load more to discover further scopes.",
                    repositories.len()
                ),
                choices: repositories
                    .iter()
                    .map(|repo| Choice {
                        id: text(repo, "full_name"),
                        label: text(repo, "full_name"),
                    })
                    .collect(),
            })
        }
        Operation::Identities(query) => {
            anyhow::ensure!(
                !query.trim().is_empty(),
                "Enter a GitHub login or name to search"
            );
            let result = github::GitHubCli.get(&format!(
                "search/users?q={}&per_page=50",
                urlencoding::encode(query.trim())
            ))?;
            let users = result["items"]
                .as_array()
                .context("GitHub returned no identity list")?;
            Ok(Discovery {
                message: "GitHub user search · up to 50 results".into(),
                next_cursor: None,
                choices: users
                    .iter()
                    .map(|user| Choice {
                        id: text(user, "login"),
                        label: text(user, "login"),
                    })
                    .collect(),
            })
        }
    }
}

fn jira_discovery(
    operation: &Operation,
    config: &Config,
    cursor: Option<&str>,
) -> Result<Discovery> {
    let jira = config
        .jira
        .as_ref()
        .context("Enable Jira and enter its instance URL first")?;
    let client = tickets::client()?;
    let email = tickets::secret(&jira.email_env)?;
    let token = tickets::secret(&jira.token_env)?;
    let base = jira.base_url.trim_end_matches('/');
    let get = |path: &str, query: &[(&str, String)]| -> Result<Value> {
        crate::check_running()?;
        Ok(crate::http::send(
            client
                .get(format!("{base}/rest/api/3/{path}"))
                .basic_auth(&email, Some(&token))
                .query(query),
        )?
        .json()?)
    };
    match operation {
        Operation::Check => {
            let user = get("myself", &[])?;
            Ok(Discovery {
                message: format!(
                    "Connected as {} ({})",
                    text(&user, "displayName"),
                    text(&user, "accountId")
                ),
                choices: vec![],
                next_cursor: None,
            })
        }
        Operation::Scopes => {
            let start: usize = cursor
                .unwrap_or("0")
                .parse()
                .context("Invalid Jira cursor")?;
            let mut choices = Vec::new();
            let next_cursor;
            {
                let response = get(
                    "project/search",
                    &[("startAt", start.to_string()), ("maxResults", "100".into())],
                )?;
                let values = response["values"]
                    .as_array()
                    .context("Jira returned no project list")?;
                choices.extend(values.iter().map(|project| Choice {
                    id: text(project, "key"),
                    label: format!("{} · {}", text(project, "key"), text(project, "name")),
                }));
                let next = start + values.len();
                next_cursor = if response["isLast"].as_bool() == Some(true)
                    || values.is_empty()
                    || response["total"]
                        .as_u64()
                        .is_some_and(|total| next as u64 >= total)
                {
                    None
                } else {
                    Some(next.to_string())
                };
            }
            Ok(Discovery {
                next_cursor,
                message: format!(
                    "{} projects available. Select explicitly to include.",
                    choices.len()
                ),
                choices,
            })
        }
        Operation::Identities(query) => {
            anyhow::ensure!(
                !query.trim().is_empty(),
                "Enter a Jira name or email to search"
            );
            let response = get(
                "user/search",
                &[("query", query.trim().into()), ("maxResults", "50".into())],
            )?;
            let users = response
                .as_array()
                .context("Jira returned no identity list")?;
            Ok(Discovery {
                message: "Jira user search · up to 50 results".into(),
                next_cursor: None,
                choices: users
                    .iter()
                    .map(|user| Choice {
                        id: text(user, "accountId"),
                        label: text(user, "displayName"),
                    })
                    .collect(),
            })
        }
    }
}

fn linear_discovery(
    operation: &Operation,
    config: &Config,
    cursor: Option<&str>,
) -> Result<Discovery> {
    let linear = config.linear.as_ref().context("Enable Linear first")?;
    let client = tickets::client()?;
    let token = tickets::secret(&linear.token_env)?;
    let request = |query: &str, variables: Value| -> Result<Value> {
        crate::check_running()?;
        let response: Value = crate::http::send(
            client
                .post("https://api.linear.app/graphql")
                .header("Authorization", &token)
                .json(&json!({"query": query, "variables": variables})),
        )?
        .json()?;
        anyhow::ensure!(
            response["errors"].is_null(),
            "Linear: {}",
            response["errors"]
        );
        Ok(response["data"].clone())
    };
    if *operation == Operation::Check {
        let data = request("query { viewer { id name } }", json!({}))?;
        return Ok(Discovery {
            message: format!(
                "Connected as {} ({})",
                text(&data["viewer"], "name"),
                text(&data["viewer"], "id")
            ),
            choices: vec![],
            next_cursor: None,
        });
    }
    let (field, query) = match operation {
        Operation::Scopes => (
            "teams",
            "query($after:String) { teams(first:100, after:$after) { nodes { key name } pageInfo { hasNextPage endCursor } } }",
        ),
        _ => (
            "users",
            "query($after:String) { users(first:100, after:$after) { nodes { id name displayName email } pageInfo { hasNextPage endCursor } } }",
        ),
    };
    let after = cursor;
    let mut choices = Vec::new();
    let next_cursor;
    {
        let data = request(query, json!({"after": after}))?;
        let connection = &data[field];
        for node in connection["nodes"]
            .as_array()
            .context("Linear returned no discovery list")?
        {
            if let Operation::Identities(search) = operation {
                let haystack = format!(
                    "{} {} {} {}",
                    text(node, "name"),
                    text(node, "displayName"),
                    text(node, "email"),
                    text(node, "id")
                )
                .to_lowercase();
                if !haystack.contains(&search.to_lowercase()) {
                    continue;
                }
            }
            choices.push(Choice {
                id: text(node, if field == "teams" { "key" } else { "id" }),
                label: text(node, "name"),
            });
        }
        next_cursor = if connection["pageInfo"]["hasNextPage"].as_bool() == Some(true) {
            let next = connection["pageInfo"]["endCursor"]
                .as_str()
                .context("Missing Linear discovery cursor")?
                .to_owned();
            anyhow::ensure!(
                after != Some(next.as_str()),
                "Repeated Linear discovery cursor"
            );
            Some(next)
        } else {
            None
        };
    }
    Ok(Discovery {
        next_cursor,
        message: format!(
            "{} matching {} on this page. Load more to search further results.",
            choices.len(),
            field
        ),
        choices,
    })
}
