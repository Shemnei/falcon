use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Query, Request, State},
    http::{Method, StatusCode},
    middleware::{self, Next},
    response::{
        IntoResponse, Response, Sse,
        sse::{Event, KeepAlive},
    },
    routing::{get, post, put},
};
pub use falcon_application::runtime::Runtime;
use falcon_application::{
    runtime::{Published, Shared},
    work::WorkQuery,
};
use falcon_core::{model::*, settings::SettingsDraft};
use falcon_sources::discovery::{self, Operation, Provider};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{convert::Infallible, path::PathBuf, sync::Arc};
use tokio::sync::broadcast;
use tokio_stream::{StreamExt, wrappers::BroadcastStream};
use tower_http::services::{ServeDir, ServeFile};

pub fn require_live_sources(demo_mode: bool) -> ApiResult<()> {
    if demo_mode {
        return Err(ApiError(StatusCode::FORBIDDEN, "Live provider access is disabled for this synthetic workspace. Start a new demo run to regenerate data.".into()));
    }
    Ok(())
}
#[derive(Clone)]
pub enum Notification {
    Change,
    Progress(String),
}

#[derive(Clone)]
pub struct AppState {
    pub runtime: Arc<Shared>,
    pub events: broadcast::Sender<Notification>,
    pub shutdown: tokio_util::sync::CancellationToken,
}

pub struct ApiError(pub(crate) StatusCode, pub(crate) String);
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"error":self.1}))).into_response()
    }
}
impl From<anyhow::Error> for ApiError {
    fn from(error: anyhow::Error) -> Self {
        Self(StatusCode::BAD_REQUEST, error.to_string())
    }
}
pub(crate) type ApiResult<T> = Result<T, ApiError>;

pub fn router(state: AppState, web: PathBuf) -> Router {
    Router::new()
        .route("/api/state", get(state_get))
        .route("/api/logs", get(crate::logs::get))
        .route("/api/query", post(work_query))
        .route("/api/inbox", get(inbox))
        .route("/api/item", get(item_get))
        .route("/api/evidence", post(evidence))
        .route("/api/palette", post(palette))
        .route("/api/scopes", get(scopes))
        .route("/api/settings", put(settings_put))
        .route("/api/settings/validate", post(settings_validate))
        .route(
            "/api/settings/credential",
            post(credential_status).put(credential_change),
        )
        .route("/api/preferences", put(preferences_put))
        .route("/api/discover", post(discover))
        .route("/api/sync", post(crate::sync::start))
        .route("/api/sync/jobs", get(sync_jobs))
        .route("/api/sync/background", put(crate::sync::background_put))
        .route("/api/sync/github", put(crate::sync::github_put))
        .route("/api/events", get(events))
        .route("/api/delivery/repositories", get(crate::delivery::details))
        .route("/api/delivery/matrix", get(crate::delivery::matrix))
        .route("/api/dependencies", get(crate::delivery::graph))
        .route("/api/metrics", get(metrics_get))
        .route(
            "/api/{*path}",
            get(|| async {
                (
                    StatusCode::NOT_FOUND,
                    Json(json!({"error":"Unknown API endpoint"})),
                )
            }),
        )
        .fallback_service(
            ServeDir::new(&web).not_found_service(ServeFile::new(web.join("index.html"))),
        )
        .layer(DefaultBodyLimit::max(4 * 1024 * 1024))
        .layer(middleware::from_fn(local_requests))
        .with_state(state)
}

async fn local_requests(request: Request, next: Next) -> Response {
    let host = request
        .headers()
        .get("host")
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default();
    let local = host
        .split(':')
        .next()
        .is_some_and(|host| matches!(host, "localhost" | "127.0.0.1"));
    if !local {
        return (StatusCode::FORBIDDEN, "Local requests only").into_response();
    }
    if request.uri().path().starts_with("/api/")
        && !matches!(*request.method(), Method::GET | Method::HEAD)
    {
        if request
            .headers()
            .get("x-falcon-request")
            .and_then(|h| h.to_str().ok())
            != Some("1")
        {
            return (StatusCode::FORBIDDEN, "Missing Falcon request header").into_response();
        }
        if let Some(origin) = request
            .headers()
            .get("origin")
            .and_then(|h| h.to_str().ok())
            && origin != format!("http://{host}")
            && !["http://localhost:5173", "http://127.0.0.1:5173"].contains(&origin)
        {
            return (StatusCode::FORBIDDEN, "Origin not allowed").into_response();
        }
    }
    next.run(request).await
}

pub async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> ApiResult<T> + Send + 'static,
) -> ApiResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
}

async fn state_get(State(state): State<AppState>) -> ApiResult<Response> {
    blocking(move || Ok(state_response(&state.runtime.read()).into_response())).await
}

fn state_response(view: &Published) -> Json<Value> {
    let snapshot = &view.workspace.snapshot;
    let (epoch, data_revision, delivery_revision) = view.version;
    Json(json!({
        "settings": view.settings,
        "data": {
            "epoch":epoch,"revision":data_revision,
            "snapshot": {
                "synced_at":snapshot.synced_at, "item_count":snapshot.items.len(),
                "edge_count":snapshot.edges.len(), "repository_count":snapshot.repositories.len(),
                "errors":snapshot.errors,
            }
        },
        "delivery": {"epoch":epoch,"revision":delivery_revision},
        "refresh": view.refresh,
    }))
}

async fn sync_jobs(
    State(state): State<AppState>,
    Query(q): Query<falcon_application::sync::JobsQuery>,
) -> ApiResult<Response> {
    let view = state.runtime.read();
    blocking(move || Ok(Json(view.jobs.page(&q)).into_response())).await
}

#[derive(Deserialize)]
struct ItemRequest {
    id: String,
}
async fn item_get(
    State(state): State<AppState>,
    Query(request): Query<ItemRequest>,
) -> ApiResult<Response> {
    project(state, move |w| {
        w.detail(&request.id)
            .map(|d| Json(d).into_response())
            .unwrap_or_else(|| {
                ApiError(StatusCode::NOT_FOUND, "Item outside current scopes".into())
                    .into_response()
            })
    })
    .await
}
pub async fn project(
    state: AppState,
    render: impl FnOnce(&falcon_application::Workspace) -> Response + Send + 'static,
) -> ApiResult<Response> {
    let view = state.runtime.read();
    tokio::task::spawn_blocking(move || render(&view.workspace))
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}
async fn evidence(
    State(state): State<AppState>,
    Json(q): Json<falcon_application::work::EvidenceQuery>,
) -> ApiResult<Response> {
    if q.ids.len() > 200 {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Select at most 200 items".into(),
        ));
    }
    project(state, move |w| {
        Json(w.evidence(&q.ids, q.implementations_only)).into_response()
    })
    .await
}
async fn scopes(State(state): State<AppState>) -> ApiResult<Response> {
    project(state, |w| Json(w.scope_counts()).into_response()).await
}
async fn palette(
    State(state): State<AppState>,
    Json(q): Json<falcon_application::PaletteQuery>,
) -> ApiResult<Response> {
    project(state, move |w| Json(w.palette(q)).into_response()).await
}
async fn inbox(
    State(state): State<AppState>,
    Query(params): Query<falcon_application::inbox::Params>,
) -> ApiResult<Response> {
    tokio::task::spawn_blocking(move || Ok(Json(state.runtime.inbox(params)?).into_response()))
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
}
async fn metrics_get(
    State(state): State<AppState>,
    Query(filters): Query<falcon_core::metrics::Filters>,
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> ApiResult<Response> {
    tokio::task::spawn_blocking(move || {
        let report = state.runtime.report(filters)?;
        Ok(Json(falcon_application::metrics::project(&report, &params)).into_response())
    })
    .await
    .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
}
async fn work_query(
    State(state): State<AppState>,
    Json(request): Json<WorkQuery>,
) -> ApiResult<Response> {
    let view = state.runtime.read();
    tokio::task::spawn_blocking(move || {
        Json(
            view.workspace
                .page(request, view.settings.preferences.favorites.clone()),
        )
        .into_response()
    })
    .await
    .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}
#[derive(Deserialize)]
struct SettingsRequest {
    epoch: u64,
    revision: u64,
    draft: SettingsDraft,
}

async fn settings_validate(Json(draft): Json<SettingsDraft>) -> ApiResult<Response> {
    blocking(move || {
        draft.validate()?;
        let identities = falcon_core::identity::Identities::new(&draft.config);
        let overlaps: Vec<_> = draft
            .config
            .users
            .iter()
            .map(|user| {
                json!({
                    "GitHub": identities.overlaps(user, Source::GitHub),
                    "Jira": identities.overlaps(user, Source::Jira),
                    "Linear": identities.overlaps(user, Source::Linear),
                })
            })
            .collect();
        Ok(Json(json!({"valid":true, "draft":draft, "overlaps":overlaps})).into_response())
    })
    .await
}

async fn settings_put(
    State(state): State<AppState>,
    Json(request): Json<SettingsRequest>,
) -> ApiResult<Response> {
    blocking(move || {
        let mut runtime = state.runtime.write();
        if request.epoch != runtime.epoch || request.revision != runtime.settings_revision {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "Settings changed since this draft opened. Close and reopen settings to reload."
                    .into(),
            ));
        }
        runtime.apply_settings(request.draft)?;
        let committed = runtime.publish();
        let _ = state.events.send(Notification::Change);
        Ok(state_response(&committed).into_response())
    })
    .await
}

#[derive(Deserialize, Default)]
struct PreferencePatch {
    filter: Option<Filter>,
    favorite: Option<String>,
    save_view: Option<SaveView>,
    default_view: Option<String>,
    columns: Option<ColumnUpdate>,
}

#[derive(Deserialize)]
struct SaveView {
    name: String,
    view: SavedView,
}

#[derive(Deserialize)]
struct ColumnUpdate {
    table: String,
    layout: ColumnLayout,
}

async fn preferences_put(
    State(state): State<AppState>,
    Json(patch): Json<PreferencePatch>,
) -> ApiResult<Response> {
    blocking(move || {
        if let Some(save) = &patch.save_view {
            save.view.validate()?;
        }
        let mut runtime = state.runtime.write();
        let mut preferences = runtime.preferences.clone();
        if let Some(filter) = patch.filter {
            preferences.filter = filter;
        }
        if let Some(id) = patch.favorite
            && !preferences.favorites.remove(&id)
        {
            preferences.favorites.insert(id);
        }
        if let Some(ColumnUpdate { table, layout }) = patch.columns {
            preferences.columns.insert(table, layout);
        }
        if let Some(SaveView { name, view }) = patch.save_view {
            let name = name.trim();
            if name.is_empty() {
                return Err(ApiError(
                    StatusCode::BAD_REQUEST,
                    "Enter a view name".into(),
                ));
            }
            if preferences.views.contains_key(name) {
                return Err(ApiError(
                    StatusCode::CONFLICT,
                    "A view with this name already exists".into(),
                ));
            }
            preferences.views.insert(name.into(), view);
        }
        if let Some(name) = patch.default_view {
            if !preferences.views.contains_key(&name) {
                return Err(ApiError(
                    StatusCode::CONFLICT,
                    "Saved view no longer exists".into(),
                ));
            }
            preferences.default_view = Some(name);
        }
        runtime.store.save_preferences(&preferences)?;
        runtime.preferences = preferences;
        runtime.settings_revision += 1;
        let committed = runtime.publish();
        let response = json!({"settings":committed.settings}).to_string();
        let _ = state.events.send(Notification::Progress(response.clone()));
        Ok((
            [(axum::http::header::CONTENT_TYPE, "application/json")],
            response,
        )
            .into_response())
    })
    .await
}

#[derive(Deserialize)]
struct DiscoverRequest {
    config: Config,
    provider: Provider,
    operation: Operation,
    cursor: Option<String>,
}

async fn discover(
    State(state): State<AppState>,
    Json(request): Json<DiscoverRequest>,
) -> ApiResult<Json<discovery::Discovery>> {
    require_live_sources(state.runtime.read().settings.demo_mode)?;
    let result = tokio::task::spawn_blocking(move || {
        discovery::discover(
            request.provider,
            &request.operation,
            &request.config,
            request.cursor.as_deref(),
        )
    })
    .await
    .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    Ok(Json(result))
}

#[derive(Deserialize)]
struct CredentialKey {
    provider: falcon_sources::credentials::Service,
    #[serde(default)]
    site: String,
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
enum CredentialEdit {
    Save {
        token: String,
        #[serde(default)]
        email: String,
    },
    Forget,
}
#[derive(Deserialize)]
struct CredentialRequest {
    #[serde(flatten)]
    key: CredentialKey,
    #[serde(flatten)]
    edit: CredentialEdit,
}
async fn credential_status(
    State(state): State<AppState>,
    Json(key): Json<CredentialKey>,
) -> ApiResult<Json<bool>> {
    require_live_sources(state.runtime.read().settings.demo_mode)?;
    blocking(move || {
        Ok(Json(falcon_sources::credentials::saved(
            key.provider,
            &key.site,
        )?))
    })
    .await
}
async fn credential_change(
    State(state): State<AppState>,
    Json(req): Json<CredentialRequest>,
) -> ApiResult<Json<bool>> {
    require_live_sources(state.runtime.read().settings.demo_mode)?;
    blocking(move || {
        let (email, token) = match &req.edit {
            CredentialEdit::Save { email, token } => (email.as_str(), Some(token.as_str())),
            CredentialEdit::Forget => ("", None),
        };
        falcon_sources::credentials::change(req.key.provider, &req.key.site, email, token)?;
        Ok(Json(token.is_some()))
    })
    .await
}

async fn events(
    State(state): State<AppState>,
) -> Sse<impl tokio_stream::Stream<Item = Result<Event, Infallible>>> {
    let stream = BroadcastStream::new(state.events.subscribe()).map(|notification| {
        Ok(match notification {
            Ok(Notification::Progress(message)) => Event::default().event("progress").data(message),
            _ => Event::default().event("change").data("refresh"),
        })
    });
    let stream = futures_util::StreamExt::take_until(stream, state.shutdown.cancelled_owned());
    Sse::new(stream).keep_alive(KeepAlive::default())
}
