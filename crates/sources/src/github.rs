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
    decode_output(args, status.success(), &stdout, &stderr)
}

fn decode_output(args: &[&str], success: bool, stdout: &[u8], stderr: &[u8]) -> Result<Value> {
    let response = if args.contains(&"--include") {
        match parse_response(stdout) {
            Ok(response) => Some(response),
            Err(_) if !success => {
                anyhow::bail!("{}", String::from_utf8_lossy(stderr).trim())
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
    if let Some((code, _, body)) = &response
        && *code >= 400
    {
        let body = serde_json::from_slice::<Value>(body).unwrap_or_default();
        let message = body["message"]
            .as_str()
            .map(str::to_owned)
            .or_else(|| body.get("errors").map(Value::to_string))
            .unwrap_or_else(|| "Request failed".into());
        anyhow::bail!("GitHub HTTP {code}: {message}");
    }
    anyhow::ensure!(
        success || response.as_ref().is_some_and(|(code, _, _)| *code == 304),
        "{}",
        String::from_utf8_lossy(stderr).trim()
    );
    let value = match response {
        Some((code, headers, body)) => {
            serde_json::json!({"status":code,"headers":headers,"body":if body.is_empty() { Value::Null } else { serde_json::from_slice::<Value>(body)? }})
        }
        None => serde_json::from_slice(stdout)?,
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
    fn cursor_page(&self, path: &str) -> Result<(Value, Option<String>)> {
        // The continuation lives in Link, not in the JSON array. Read both from
        // one response; a body-only cache cannot represent the next page.
        let response = gh(&["api", "--method", "GET", "--include", path])?;
        Ok((
            response["body"].clone(),
            next_after(response["headers"]["link"].as_str())?,
        ))
    }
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

fn next_after(link: Option<&str>) -> Result<Option<String>> {
    for part in link.unwrap_or_default().split(',') {
        let mut fields = part.trim().split(';');
        let target = fields.next().unwrap_or_default().trim();
        if fields.any(|f| f.trim() == "rel=\"next\"") {
            let url = reqwest::Url::parse(target.trim_start_matches('<').trim_end_matches('>'))?;
            let cursor = url
                .query_pairs()
                .find(|(k, _)| k == "after")
                .map(|(_, v)| v.into_owned())
                .filter(|v| !v.is_empty())
                .context("Missing GitHub after cursor in next page link")?;
            return Ok(Some(cursor));
        }
    }
    Ok(None)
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
            records.extend(batch.iter().cloned());
            // This helper serves the numbered deployment-status lists (and
            // release fixtures), all of which explicitly request 100 per page.
            if batch.len() < 100 {
                break;
            }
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

#[cfg(test)]
mod transport_tests {
    use super::*;

    #[test]
    fn cli_nonzero_304_is_not_a_transport_failure() {
        let args = ["api", "--include"];
        let value = decode_output(
            &args,
            false,
            b"HTTP/2.0 304 Not Modified\r\nEtag: x\r\n\r\n",
            b"gh: HTTP 304",
        )
        .unwrap();
        assert_eq!(value["status"], 304);
        assert!(decode_output(&args, false, b"", b"connection failed").is_err());
    }
    #[test]
    fn github_error_is_preferred_over_cli_scope_guess() {
        let err=decode_output(&["--include"],false,b"HTTP/2.0 403 Forbidden\n\n{\"message\":\"Dependabot alerts are disabled for this repository.\"}",b"gh: This API operation needs the admin:repo_hook scope").unwrap_err();
        assert_eq!(
            err.to_string(),
            "GitHub HTTP 403: Dependabot alerts are disabled for this repository."
        );
    }
    #[test]
    fn reads_opaque_cursor_only_from_next_link() {
        assert_eq!(next_after(Some("<https://api.github.com/x?before=a>; rel=\"prev\", <https://api.github.com/x?after=b%2Bc%3D>; rel=\"next\"" )).unwrap().as_deref(),Some("b+c="));
        assert!(
            next_after(Some("<https://api.github.com/x?before=a>; rel=\"prev\""))
                .unwrap()
                .is_none()
        );
        assert!(next_after(Some("<https://api.github.com/x?page=2>; rel=\"next\"")).is_err());
    }
}
