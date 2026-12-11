use anyhow::Result;
use reqwest::blocking::{RequestBuilder, Response};
use std::{
    collections::BTreeMap,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

static COOLDOWNS: LazyLock<Mutex<BTreeMap<String, Instant>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));

pub(crate) fn wait(seconds: u64) -> Result<()> {
    for _ in 0..seconds * 10 {
        crate::check_running()?;
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

pub(crate) fn send(request: RequestBuilder) -> Result<Response> {
    let host = request
        .try_clone()
        .ok_or_else(|| anyhow::anyhow!("Cannot retry request body"))?
        .build()?
        .url()
        .host_str()
        .unwrap_or_default()
        .to_owned();
    for attempt in 0..3 {
        crate::check_running()?;
        let remaining = COOLDOWNS
            .lock()
            .expect("cooldown lock")
            .get(&host)
            .map(|until| until.saturating_duration_since(Instant::now()).as_secs())
            .unwrap_or(0);
        anyhow::ensure!(
            remaining <= 30,
            "{host} rate limited; retry failed scopes after {remaining}s"
        );
        if remaining > 0 {
            wait(remaining + 1)?;
        }
        let response = request
            .try_clone()
            .ok_or_else(|| anyhow::anyhow!("Cannot retry request body"))?
            .send()?;
        let retry = response.status().as_u16() == 429 || response.status().is_server_error();
        if !retry {
            return Ok(response.error_for_status()?);
        }
        let wait_for = response
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| {
                v.parse::<u64>().ok().or_else(|| {
                    chrono::DateTime::parse_from_rfc2822(v).ok().map(|at| {
                        (at.with_timezone(&chrono::Utc) - chrono::Utc::now())
                            .num_seconds()
                            .max(1) as u64
                    })
                })
            })
            .unwrap_or(2_u64.pow(attempt + 1))
            .max(1);
        if response.status().as_u16() == 429 {
            COOLDOWNS.lock().expect("cooldown lock").insert(
                host.clone(),
                Instant::now() + Duration::from_secs(wait_for.min(86400)),
            );
        }
        // Long quotas are surfaced as failures rather than tying up every worker.
        if wait_for > 30 || attempt == 2 {
            return Ok(response.error_for_status()?);
        }
        wait(wait_for)?;
    }
    unreachable!()
}
