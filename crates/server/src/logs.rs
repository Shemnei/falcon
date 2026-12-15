use crate::api::{ApiResult, AppState};
use axum::{Json, extract::State};
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    path::Path,
};
use tracing_appender::{
    non_blocking::WorkerGuard,
    rolling::{RollingFileAppender, Rotation},
};
use tracing_subscriber::EnvFilter;

pub fn init(dir: &Path) -> anyhow::Result<WorkerGuard> {
    use tracing_subscriber::util::SubscriberInitExt;
    let (subscriber, guard) = subscriber(dir)?;
    subscriber.try_init()?;
    Ok(guard)
}

pub(crate) fn subscriber(
    dir: &Path,
) -> anyhow::Result<(impl tracing::Subscriber + Send + Sync, WorkerGuard)> {
    fs::create_dir_all(dir)?;
    let file = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("falcon")
        .filename_suffix("jsonl")
        .max_log_files(7)
        .build(dir)?;
    let (writer, guard) = tracing_appender::non_blocking(file);
    let subscriber = tracing_subscriber::fmt()
        .json()
        .with_span_list(false)
        .with_env_filter(
            EnvFilter::try_from_env("FALCON_LOG").unwrap_or_else(|_| EnvFilter::new("falcon=info")),
        )
        .with_writer(writer)
        .finish();
    Ok((subscriber, guard))
}

// Read a bounded tail, including yesterday's file just after rotation.
pub(crate) fn recent(dir: &Path) -> anyhow::Result<Value> {
    let mut files = Vec::new();
    for file in fs::read_dir(dir)? {
        let file = file?;
        let name = file.file_name();
        let name = name.to_string_lossy();
        if name.starts_with("falcon.") && name.ends_with(".jsonl") && file.file_type()?.is_file() {
            files.push(file.path());
        }
    }
    files.sort_unstable();
    let path = files.last().cloned();
    let mut entries = Vec::new();
    for file in files.iter().rev().take(7) {
        let mut file = fs::File::open(file)?;
        let size = file.metadata()?.len();
        let start = size.saturating_sub(256 * 1024);
        file.seek(SeekFrom::Start(start))?;
        let mut bytes = Vec::new();
        file.take(size - start).read_to_end(&mut bytes)?;
        entries.extend(
            bytes
                .split(|b| *b == b'\n')
                .rev()
                .filter_map(|line| serde_json::from_slice::<Value>(line).ok())
                .take(200 - entries.len()),
        );
        if entries.len() == 200 {
            break;
        }
    }
    Ok(json!({"path":path.as_deref().unwrap_or(dir),"entries":entries}))
}

pub async fn get(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    crate::api::blocking(move || {
        let dir = state.runtime.write().log_dir.clone();
        let Some(dir) = dir else {
            return Ok(Json(json!({"path":null,"entries":[]})));
        };
        Ok(Json(recent(&dir)?))
    })
    .await
}
