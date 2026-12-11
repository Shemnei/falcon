mod delivery;
mod sync;
pub(crate) use sync::run;
pub use sync::{GitHubComponent, GitHubCursor, GitHubJob, GitHubProgress};

use crate::text;
use anyhow::{Context, Result};
use falcon_core::model::*;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    io::Read,
    path::Path,
    process::{Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant},
};
static RATE_LIMIT_UNTIL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static CACHE: Mutex<Option<falcon_core::store::Store>> = Mutex::new(None);

pub fn configure_cache(path: &Path) -> Result<()> {
    *CACHE.lock().expect("GitHub cache lock") = Some(falcon_core::store::Store::open(path)?);
    Ok(())
}

pub fn cooldown_until() -> i64 {
    RATE_LIMIT_UNTIL.load(std::sync::atomic::Ordering::Acquire) as i64
}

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
                    RATE_LIMIT_UNTIL.fetch_max(now + 60, std::sync::atomic::Ordering::AcqRel);
                    return Err(error);
                }
                if attempt == 2
                    || !(500..600).any(|status| message.contains(&format!("http {status}")))
                        && !message.contains("timed out")
                {
                    return Err(error);
                }
                // Small jitter prevents parallel workers from retrying in lockstep.
                let jitter = chrono::Utc::now().timestamp_subsec_millis() as u64 % 3;
                crate::http::wait(2_u64.pow(attempt + 1) + jitter)?;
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
    let response = if args.contains(&"--include") {
        match parse_response(&stdout) {
            Ok(response) => Some(response),
            Err(_) if !status.success() => {
                anyhow::bail!("{}", String::from_utf8_lossy(&stderr).trim())
            }
            Err(error) => return Err(error),
        }
    } else {
        None
    };
    if let Some((code, headers, _)) = &response
        && (*code == 429
            || (*code == 403
                && (headers
                    .get("x-ratelimit-remaining")
                    .is_some_and(|s| s == "0")
                    || headers.contains_key("retry-after"))))
    {
        let now = chrono::Utc::now().timestamp().max(0) as u64;
        let until = headers
            .get("retry-after")
            .and_then(|s| s.parse::<u64>().ok())
            .map(|seconds| now + seconds)
            .or_else(|| {
                headers
                    .get("x-ratelimit-reset")
                    .and_then(|s| s.parse::<u64>().ok())
            })
            .unwrap_or(now + 60);
        RATE_LIMIT_UNTIL.fetch_max(until.max(now + 1), std::sync::atomic::Ordering::AcqRel);
        anyhow::bail!(
            "GitHub rate limit (HTTP {code}); retry after {}",
            cooldown_until()
        );
    }
    anyhow::ensure!(
        status.success(),
        "{}",
        String::from_utf8_lossy(&stderr).trim()
    );
    let value = match response {
        Some((code, headers, body)) => {
            serde_json::json!({"status":code,"headers":headers,"body":if body.is_empty() { Value::Null } else { serde_json::from_slice::<Value>(body)? }})
        }
        None => serde_json::from_slice(&stdout)?,
    };
    anyhow::ensure!(
        value.get("errors").is_none(),
        "GitHub GraphQL errors: {}",
        value["errors"]
    );
    Ok(value)
}

fn parse_response(bytes: &[u8]) -> Result<(u16, BTreeMap<String, String>, &[u8])> {
    let (end, width) = bytes
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|i| (i, 4))
        .or_else(|| bytes.windows(2).position(|w| w == b"\n\n").map(|i| (i, 2)))
        .context("Missing GitHub response headers")?;
    let header = std::str::from_utf8(&bytes[..end])?;
    let mut lines = header.lines();
    let code = lines
        .next()
        .and_then(|s| s.split_whitespace().nth(1))
        .context("Missing GitHub status")?
        .parse()?;
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(key, value)| (key.to_ascii_lowercase(), value.trim().to_owned()))
        .collect();
    Ok((code, headers, &bytes[end + width..]))
}

pub(crate) trait GitHubRead {
    fn get(&self, path: &str) -> Result<Value>;
    fn pages(&self, path: &str) -> Result<Vec<Value>>;
    fn graphql(&self, query: &str) -> Result<Value> {
        let response = gh(&[
            "api",
            "graphql",
            "--include",
            "-f",
            &format!("query={query}"),
        ])?;
        let value = response["body"].clone();
        anyhow::ensure!(
            value.get("errors").is_none(),
            "GitHub GraphQL errors: {}",
            value["errors"]
        );
        Ok(value)
    }
}

pub(crate) struct GitHubCli;

impl GitHubRead for GitHubCli {
    fn get(&self, path: &str) -> Result<Value> {
        let cached = CACHE
            .lock()
            .expect("GitHub cache lock")
            .as_ref()
            .map(|store| store.github_response(path))
            .transpose()?
            .flatten();
        // Git objects are immutable. Revalidating mutable endpoints is essential:
        // tags, deployment statuses and release edits can change without PR updates.
        let immutable = path.contains("/git/blobs/") || path.contains("/git/trees/");
        if immutable && let Some((_, value)) = &cached {
            return Ok(value.clone());
        }
        let conditional = cached
            .as_ref()
            .and_then(|(etag, _)| etag.as_ref())
            .map(|etag| format!("If-None-Match: {etag}"));
        let mut args = vec!["api", "--method", "GET", "--include", path];
        if let Some(header) = &conditional {
            args.extend(["-H", header]);
        }
        let response = gh(&args)?;
        if response["status"] == 304 {
            return cached
                .map(|(_, v)| v)
                .context("GitHub returned 304 without cached evidence");
        }
        let value = response["body"].clone();
        if let Some(store) = CACHE.lock().expect("GitHub cache lock").as_ref() {
            store.save_github_response(path, response["headers"]["etag"].as_str(), &value)?;
        }
        Ok(value)
    }

    fn pages(&self, path: &str) -> Result<Vec<Value>> {
        let mut records = Vec::new();
        // Bound each subprocess/request, not the combined pagination runtime.
        for page in 1.. {
            let separator = if path.contains('?') { '&' } else { '?' };
            let value = self.get(&format!("{path}{separator}page={page}"))?;
            let batch = value.as_array().context("Expected array page")?;
            if batch.is_empty() {
                break;
            }
            records.extend(batch.iter().cloned());
        }
        Ok(records)
    }
}

pub fn sync_item(repo: &str, item: &str) -> Result<(Vec<Item>, Option<RepositoryObservation>)> {
    let number = item.rsplit('#').next().context("Missing PR number")?;
    anyhow::ensure!(number.parse::<u64>().is_ok(), "Invalid PR number");
    let value = GitHubCli.get(&format!("repos/{repo}/pulls/{number}"))?;
    let mut item = sync::pull_request(repo, &value);
    let mut cursor = GitHubCursor {
        page: 1,
        ..Default::default()
    };
    loop {
        let (updated, done) = sync::enrich(&GitHubCli, &item, &mut cursor)?;
        item = updated;
        if done {
            break;
        }
        cursor.page += 1;
    }
    Ok((vec![item], None))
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
