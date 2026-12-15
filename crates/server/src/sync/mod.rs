use crate::api::{ApiError, ApiResult, AppState, Notification};
use crate::api::{blocking, require_live_sources};
use axum::{Json, extract::State, http::StatusCode};
#[cfg(test)]
pub use falcon_application::sync::SyncJob;
use falcon_application::sync::*;
#[cfg(test)]
use falcon_core::model::*;
use falcon_sources::Scope;
#[cfg(test)]
use falcon_sources::{Connections, GitHubComponent, Job, ScopeResult};
use serde::Deserialize;
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Request {
    pub item_id: Option<String>,
    pub scopes: Option<Vec<Scope>>,
    pub full: bool,
    pub retry_failed: bool,
}

pub async fn start(
    State(state): State<AppState>,
    Json(request): Json<Request>,
) -> ApiResult<StatusCode> {
    launch(state, request, true).await
}

async fn launch(state: AppState, request: Request, record_history: bool) -> ApiResult<StatusCode> {
    tokio::task::spawn_blocking(move || queue_refresh(state, request, record_history))
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
}

fn queue_refresh(state: AppState, request: Request, record_history: bool) -> ApiResult<StatusCode> {
    if state.shutdown.is_cancelled() {
        return Err(ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "Shutting down".into(),
        ));
    }
    let (config, jobs, span) = {
        let mut runtime = state.runtime.write();
        require_live_sources(runtime.demo_mode)?;
        if runtime.syncing {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "A refresh is already running".into(),
            ));
        }
        runtime.config.validate()?;
        if request.full && request.retry_failed {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "Choose reconciliation or retry, not both".into(),
            ));
        }
        if request.item_id.is_some()
            && (request.scopes.is_some() || request.full || request.retry_failed)
        {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "Choose an item or scopes, not both".into(),
            ));
        }
        let snapshot = runtime.snapshot.clone();
        runtime.catalog.index(&snapshot.items);
        let item = request
            .item_id
            .as_ref()
            .map(|id| {
                runtime
                    .catalog
                    .position(&snapshot.items, id)
                    .map(|pos| snapshot.items[pos].clone())
                    .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "Item not cached".into()))
            })
            .transpose()?;
        let configured = falcon_sources::scopes(&runtime.config);
        let selected = item
            .as_ref()
            .map(|i| {
                vec![Scope {
                    source: i.source,
                    scope: i.scope.clone(),
                }]
            })
            .unwrap_or_else(|| request.scopes.unwrap_or_else(|| configured.clone()));
        let selected: std::collections::HashSet<_> = selected.into_iter().collect();
        let mut scopes: Vec<_> = configured
            .into_iter()
            .filter(|s| selected.contains(s))
            .collect();
        if scopes.len() != selected.len() {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "Apply scopes before refreshing them".into(),
            ));
        }
        if !record_history {
            let github = runtime.github_refresh
                && falcon_sources::github_cooldown_until() <= chrono::Utc::now().timestamp();
            scopes.retain(|s| {
                if s.source == falcon_core::model::Source::GitHub {
                    github
                } else {
                    runtime.background_refresh
                }
            });
        }
        let mut planner = Planner::new(&runtime);
        let jobs: Vec<_> = scopes
            .into_iter()
            .flat_map(|scope| {
                planner.scope_jobs(
                    scope,
                    item.clone(),
                    request.full,
                    request.retry_failed,
                    !record_history,
                )
            })
            .collect();
        if request.retry_failed && jobs.is_empty() {
            runtime.status = "Nothing to retry in the selected scopes".into();
            runtime.refresh_revision += 1;
            tracing::info!("Nothing to retry in the selected scopes");
            drop(runtime);
            let _ = state.events.send(Notification::Change);
            return Ok(StatusCode::NO_CONTENT);
        }
        if !record_history && jobs.is_empty() {
            return Ok(StatusCode::NO_CONTENT);
        }
        runtime.jobs = planner.queue(&jobs)?;
        runtime.syncing = true;
        runtime.status = format!("Queued {} jobs", jobs.len());
        runtime.refresh_revision += 1;
        let run_id = format!("{}-{}", runtime.epoch, runtime.refresh_revision);
        let trigger = if record_history {
            "manual"
        } else {
            "automatic"
        };
        let span = tracing::info_span!("refresh", %run_id, trigger);
        (runtime.config.clone(), jobs, span)
    };
    let _ = state.events.send(Notification::Change);
    let worker = state.clone();
    tokio::task::spawn_blocking(move || {
        let _entered = span.enter();
        tracing::info!(jobs = jobs.len(), "Refresh started");
        let mut completed = 0;
        let started = chrono::Utc::now().to_rfc3339();
        let mut failure = None;
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            falcon_sources::sync(&config, &jobs, |updates| {
                if worker.shutdown.is_cancelled() {
                    return false;
                }
                let mut runtime = worker.runtime.write();
                if let Err(e) =
                    Batch::new(&mut runtime).apply(&jobs, updates, &mut completed, &started)
                {
                    failure = Some(format!("Could not persist refresh: {e:#}"));
                    tracing::error!(error=%format_args!("{e:#}"),"Checkpoint failed");
                    return false;
                }
                drop(runtime);
                let _ = worker.events.send(Notification::Change);
                true
            });
        }));
        let mut runtime = worker.runtime.write();
        if let Some(message) = failure {
            runtime.syncing = false;
            runtime.status = message;
            runtime.refresh_revision += 1;
        } else {
            finish(
                &mut runtime,
                &jobs,
                record_history,
                result.is_err() || worker.shutdown.is_cancelled() || completed != jobs.len(),
            );
        }
        drop(runtime);
        let _ = worker.events.send(Notification::Change);
    });
    Ok(StatusCode::ACCEPTED)
}

#[cfg(test)]
mod completion;
#[cfg(test)]
use completion::*;
pub async fn background_put(
    State(state): State<AppState>,
    Json(enabled): Json<bool>,
) -> ApiResult<StatusCode> {
    blocking(move || {
        let mut runtime = state.runtime.write();
        if enabled {
            require_live_sources(runtime.demo_mode)?;
        }
        runtime.store.set_background_refresh(enabled)?;
        runtime.background_refresh = enabled;
        runtime.refresh_revision += 1;
        drop(runtime);
        let _ = state.events.send(Notification::Change);
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

pub async fn github_put(
    State(state): State<AppState>,
    Json(enabled): Json<bool>,
) -> ApiResult<StatusCode> {
    blocking(move || {
        let mut runtime = state.runtime.write();
        if enabled {
            require_live_sources(runtime.demo_mode)?;
        }
        runtime.store.set_github_refresh(enabled)?;
        runtime.github_refresh = enabled;
        runtime.refresh_revision += 1;
        drop(runtime);
        let _ = state.events.send(Notification::Change);
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

pub fn spawn_background(state: AppState) {
    if state.runtime.read().settings.demo_mode {
        return;
    }
    tokio::spawn(async move {
        let mut rotation = Rotation::default();
        loop {
            tokio::select! {
                _ = state.shutdown.cancelled() => break,
                _ = tokio::time::sleep(std::time::Duration::from_secs(5 * 60)) => {}
            }
            let shared = state.runtime.clone();
            let cursor = rotation.clone();
            let Ok(scopes) = tokio::task::spawn_blocking(move || {
                let mut runtime = shared.write();
                if runtime.syncing {
                    return Vec::new();
                }
                let items = runtime.snapshot.items.clone();
                runtime.catalog.index(&items);
                Planner::new(&runtime).automatic(
                    &cursor,
                    chrono::Utc::now().timestamp(),
                    falcon_sources::github_cooldown_until(),
                )
            })
            .await
            else {
                break;
            };
            if !scopes.is_empty()
                && launch(
                    state.clone(),
                    Request {
                        scopes: Some(scopes.clone()),
                        ..Default::default()
                    },
                    false,
                )
                .await
                .is_ok()
            {
                rotation.advance(&scopes);
            }
        }
    });
}

#[cfg(test)]
mod tests;
