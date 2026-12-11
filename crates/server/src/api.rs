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
use falcon_core::{model::*, query, settings::SettingsDraft, store::Store};
use falcon_sources::discovery::{self, Operation, Provider};
use falcon_sources::{Connections, Scope};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    convert::Infallible,
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tokio::sync::broadcast;
use tokio_stream::{StreamExt, wrappers::BroadcastStream};
use tower_http::services::{ServeDir, ServeFile};

pub struct Runtime {
    pub demo_mode: bool,
    /// Persisted process generation: reconnects cannot mistake reset revisions for stale data.
    pub epoch: u64,
    pub background_refresh: bool,
    pub github_refresh: bool,
    pub store: Store,
    pub config: Config,
    pub preferences: Preferences,
    pub snapshot: Snapshot,
    /// Config and preferences form the atomic settings draft/CAS domain.
    pub settings_revision: u64,
    /// Invalidates derived queries only when source data or configuration changes.
    pub data_revision: u64,
    pub delivery_revision: u64,
    pub refresh_revision: u64,
    pub syncing: bool,
    pub status: String,
    pub jobs: Vec<crate::sync::SyncJob>,
}

impl Runtime {
    pub fn new(mut store: Store) -> anyhow::Result<Self> {
        let epoch = store.next_state_epoch()?;
        let demo_mode: bool = store.load("demo_mode")?;
        let mut preferences: Preferences = store.load("preferences")?;
        if let Some(filter) = preferences
            .default_view
            .as_ref()
            .and_then(|name| preferences.views.get(name))
        {
            preferences.filter = filter.clone();
        }
        let config = store.load::<Config>("config")?;
        let connections = Connections::new(&config);
        let mut jobs: Vec<crate::sync::SyncJob> = store.load("sync_jobs")?;
        for job in &mut jobs {
            let scope = Scope {
                source: job.source,
                scope: job.scope.clone(),
            };
            job.delivery_revoked |= !connections.accepts_delivery(&scope, &job.identity);
            if job.delivery_revoked
                && let Some(progress) = &mut job.github
                && progress.component == falcon_sources::GitHubComponent::Upcoming
            {
                progress.cursor = Default::default();
                progress.next_due = 0;
            }
            if !connections.accepts_work(&scope, &job.identity) {
                job.last_success = None;
                job.state = "Superseded".into();
                job.error = None;
            } else if matches!(job.state.as_str(), "Queued" | "Running") {
                job.state = "Failed".into();
                job.error = Some("Previous refresh interrupted".into());
            }
        }
        Ok(Self {
            demo_mode,
            epoch,
            background_refresh: !demo_mode && store.load("background_refresh")?,
            github_refresh: !demo_mode
                && store
                    .load::<Option<bool>>("github_refresh")?
                    .unwrap_or(true),
            jobs,
            config,
            preferences,
            snapshot: store.load_snapshot()?,
            store,
            settings_revision: 0,
            data_revision: 0,
            delivery_revision: 0,
            refresh_revision: 0,
            syncing: false,
            status: if demo_mode {
                "Demo · synthetic data · live providers disabled"
            } else {
                "Ready"
            }
            .into(),
        })
    }

    pub fn require_live_sources(&self) -> ApiResult<()> {
        if self.demo_mode {
            return Err(ApiError(StatusCode::FORBIDDEN, "Live provider access is disabled for this synthetic workspace. Start a new demo run to regenerate data.".into()));
        }
        Ok(())
    }

    pub fn refresh_state(&self) -> RefreshState<'_> {
        RefreshState {
            epoch: self.epoch,
            revision: self.refresh_revision,
            syncing: self.syncing,
            status: &self.status,
            jobs: &self.jobs,
            background_refresh: self.background_refresh,
            github_refresh: self.github_refresh,
        }
    }

    fn settings_state(&self) -> SettingsState<'_> {
        let mut environment = std::collections::BTreeMap::new();
        for name in self
            .config
            .jira
            .iter()
            .flat_map(|c| [&c.email_env, &c.token_env])
            .chain(self.config.linear.iter().map(|c| &c.token_env))
        {
            environment.insert(
                name.clone(),
                std::env::var(name).is_ok_and(|v| !v.is_empty()),
            );
        }
        SettingsState {
            demo_mode: self.demo_mode,
            epoch: self.epoch,
            revision: self.settings_revision,
            config: &self.config,
            preferences: &self.preferences,
            database: self.store.path(),
            environment,
        }
    }
}

#[derive(Serialize)]
pub struct RefreshState<'a> {
    epoch: u64,
    revision: u64,
    syncing: bool,
    status: &'a str,
    jobs: &'a [crate::sync::SyncJob],
    background_refresh: bool,
    github_refresh: bool,
}

#[derive(Serialize)]
struct SettingsState<'a> {
    demo_mode: bool,
    epoch: u64,
    revision: u64,
    config: &'a Config,
    preferences: &'a Preferences,
    database: &'a str,
    environment: std::collections::BTreeMap<String, bool>,
}

#[derive(Clone)]
pub enum Notification {
    Change,
    Progress(String),
}

#[derive(Clone)]
pub struct AppState {
    pub runtime: Arc<Mutex<Runtime>>,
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
        .route("/api/query", post(work_query))
        .route("/api/inbox", get(crate::inbox::get))
        .route("/api/item", get(item_get))
        .route("/api/dependency-graph", get(dependency_graph))
        .route("/api/settings", put(settings_put))
        .route("/api/settings/validate", post(settings_validate))
        .route(
            "/api/settings/credential",
            post(credential_status).put(credential_change),
        )
        .route("/api/preferences", put(preferences_put))
        .route("/api/discover", post(discover))
        .route("/api/sync", post(crate::sync::start))
        .route("/api/sync/background", put(crate::sync::background_put))
        .route("/api/sync/github", put(crate::sync::github_put))
        .route("/api/events", get(events))
        .route("/api/delivery", get(crate::delivery::get))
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

pub async fn state_get(State(state): State<AppState>) -> Json<Value> {
    tokio::task::spawn_blocking(move || {
    let runtime = state.runtime.lock().expect("runtime lock");
    Json(json!({
        "settings": runtime.settings_state(),
        "data": {"epoch":runtime.epoch,"revision":runtime.data_revision,"snapshot":{"synced_at":runtime.snapshot.synced_at,"items":runtime.snapshot.items.iter().map(summary).collect::<Vec<_>>(),"edges":runtime.snapshot.edges,"repositories":runtime.snapshot.repositories,"errors":runtime.snapshot.errors}},
        "delivery": {"epoch":runtime.epoch,"revision":runtime.delivery_revision},
        "refresh": runtime.refresh_state(),
    }))
    }).await.expect("state serialization worker")
}

fn summary(item: &Item) -> Value {
    json!({"id":item.id,"key":item.key,"title":item.title,"url":item.url,"source":item.source,"kind":item.kind,"scope":item.scope,"stage":item.stage,"source_status":item.source_status,"people":item.people,"updated_at":item.updated_at,"ci":item.ci,"merge_status":item.merge_status})
}

#[derive(Deserialize)]
struct ItemRequest {
    id: String,
}
async fn item_get(
    State(state): State<AppState>,
    Query(request): Query<ItemRequest>,
) -> ApiResult<Json<Value>> {
    let runtime = state.runtime.lock().expect("runtime lock");
    runtime
        .snapshot
        .items
        .iter()
        .find(|i| i.id == request.id)
        .map(|item| {
            let mut value = json!(item);
            value["pr_delivery"] = json!(query::pr_delivery(&runtime.snapshot, item));
            Json(value)
        })
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "Item outside current scopes".into()))
}

async fn dependency_graph(State(state): State<AppState>) -> Json<Value> {
    let runtime = state.runtime.lock().expect("runtime lock");
    let snapshot = &runtime.snapshot;
    let items: std::collections::HashMap<_, _> =
        snapshot.items.iter().map(|i| (i.id.as_str(), i)).collect();
    Json(Value::Array(snapshot.edges.iter().filter(|e| e.relation == Relation::DependsOn).map(|e| {
        let (met, deployment) = query::dependency_result(snapshot, items.get(e.to.as_str()).copied(),e.condition.as_deref());
        json!({"from":e.from,"to":e.to,"condition":e.condition,"met":met,"deployment":deployment.map(|d|json!({"id":d.id,"environment":d.environment,"sha":d.sha,"reference":d.reference,"created_at":d.created_at}))})
    }).collect()))
}

async fn metrics_get(
    State(state): State<AppState>,
    Query(filters): Query<falcon_core::metrics::Filters>,
) -> ApiResult<Json<Value>> {
    tokio::task::spawn_blocking(move || {
        let (config, history, range) = {
            let runtime = state.runtime.lock().expect("runtime lock");
            let range = filters.range()?;
            (
                runtime.config.clone(),
                runtime
                    .store
                    .observations(&falcon_core::metrics::DateRange {
                        start: range.previous().start,
                        end: range.end,
                    })?,
                range,
            )
        };
        Ok(Json(json!(falcon_core::metrics::timeline(
            &config, history, &filters, &range
        ))))
    })
    .await
    .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
}

#[derive(Serialize)]
struct WorkRow<'a> {
    item: Value,
    children: Vec<Value>,
    blockers: Vec<&'a Edge>,
    groups: Vec<String>,
    age: Option<i64>,
    roles: Vec<String>,
}

#[derive(Deserialize)]
struct WorkQuery {
    #[serde(flatten)]
    filter: Filter,
    /// Limits the current hierarchy level without changing persisted work filters.
    item_ids: Option<std::collections::BTreeSet<String>>,
    #[serde(default)]
    offset: usize,
    limit: Option<usize>,
}

async fn work_query(
    State(state): State<AppState>,
    Json(request): Json<WorkQuery>,
) -> ApiResult<Json<Value>> {
    tokio::task::spawn_blocking(move || {
        let (snapshot, config, stored_preferences) = {
            let runtime = state.runtime.lock().expect("runtime lock");
            (
                runtime.snapshot.clone(),
                runtime.config.clone(),
                runtime.preferences.clone(),
            )
        };
        let preferences = Preferences {
            filter: request.filter,
            ..stored_preferences
        };
        let index = query::WorkIndex::new(&snapshot);
        let visible = query::visible(&snapshot, &config, &preferences, request.item_ids.as_ref());
        let total = visible.len();
        let counts = json!({"active":visible.iter().filter(|i| i.stage != Stage::Done).count(),"progress":visible.iter().filter(|i| i.stage == Stage::InProgress).count(),"review":visible.iter().filter(|i| i.stage == Stage::Review).count(),"blocked":visible.iter().filter(|i| !index.blockers(&i.id).is_empty()).count()});
        let limit = request.limit.unwrap_or(100).clamp(1, 200);
        let rows: Vec<_> = visible.into_iter().skip(request.offset).take(limit)
                .map(|item| WorkRow {
                    item: summary(item),
                    children: index
                        .linked(&item.id)
                        .into_iter()
                        .filter(|i| {
                            request
                                .item_ids
                                .as_ref()
                                .is_none_or(|ids| ids.contains(&i.id))
                        })
                        .map(summary).collect(),
                    blockers: index.blockers(&item.id),
                    groups: query::groups(&index, &config, item, preferences.filter.group),
                    age: query::days_since_update(item),
                    roles: query::roles(item, &config, preferences.filter.developer.as_deref()),
                })
                .collect();
        Json(json!({"rows":rows,"total":total,"counts":counts,"offset":request.offset,"limit":limit}))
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

async fn settings_validate(Json(draft): Json<SettingsDraft>) -> ApiResult<Json<Value>> {
    draft.validate()?;
    Ok(Json(json!({"valid":true, "draft":draft})))
}

async fn settings_put(
    State(state): State<AppState>,
    Json(request): Json<SettingsRequest>,
) -> ApiResult<Json<Value>> {
    {
        let mut runtime = state.runtime.lock().expect("runtime lock");
        if request.epoch != runtime.epoch || request.revision != runtime.settings_revision {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "Settings changed since this draft opened. Close and reopen settings to reload."
                    .into(),
            ));
        }
        let mut current = runtime.snapshot.clone();
        let original = Connections::new(&runtime.config);
        let connections = Connections::new(&request.draft.config);
        current.items.retain(|item| {
            let scope = Scope {
                source: item.source,
                scope: item.scope.clone(),
            };
            original
                .get(&scope)
                .is_some_and(|identity| connections.accepts_work(&scope, identity))
        });
        current.repositories.retain(|repo| {
            let scope = Scope {
                source: Source::GitHub,
                scope: repo.name.clone(),
            };
            original
                .get(&scope)
                .is_some_and(|identity| connections.accepts_work(&scope, identity))
        });
        for repo in &mut current.repositories {
            let scope = Scope {
                source: Source::GitHub,
                scope: repo.name.clone(),
            };
            if original
                .get(&scope)
                .is_some_and(|identity| !connections.accepts_delivery(&scope, identity))
            {
                repo.upcoming = Evidence::default();
            }
        }
        let mut jobs = runtime.jobs.clone();
        for job in &mut jobs {
            let scope = Scope {
                source: job.source,
                scope: job.scope.clone(),
            };
            job.delivery_revoked |= !connections.accepts_delivery(&scope, &job.identity);
            if job.delivery_revoked
                && let Some(progress) = &mut job.github
                && progress.component == falcon_sources::GitHubComponent::Upcoming
            {
                progress.cursor = Default::default();
                progress.next_due = 0;
            }
            if !connections.accepts_work(&scope, &job.identity) {
                job.last_success = None;
                job.state = "Superseded".into();
                job.error = None;
            }
        }
        let snapshot = runtime
            .store
            .apply_settings(&request.draft, &current, &jobs)?;
        runtime.jobs = jobs;
        runtime.config = request.draft.config;
        runtime.preferences = request.draft.preferences;
        runtime.snapshot = snapshot;
        runtime.settings_revision += 1;
        runtime.data_revision += 1;
        runtime.status = "Settings saved".into();
        runtime.refresh_revision += 1;
        runtime.delivery_revision += 1;
    }
    let _ = state.events.send(Notification::Change);
    Ok(state_get(State(state)).await)
}

#[derive(Deserialize, Default)]
struct PreferencePatch {
    filter: Option<Filter>,
    favorite: Option<String>,
    save_view: Option<String>,
}

async fn preferences_put(
    State(state): State<AppState>,
    Json(patch): Json<PreferencePatch>,
) -> ApiResult<Json<Value>> {
    let response = {
        let mut runtime = state.runtime.lock().expect("runtime lock");
        let mut preferences = runtime.preferences.clone();
        if let Some(filter) = patch.filter {
            preferences.filter = filter;
        }
        if let Some(id) = patch.favorite
            && !preferences.favorites.remove(&id)
        {
            preferences.favorites.insert(id);
        }
        if let Some(name) = patch.save_view {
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
            preferences
                .views
                .insert(name.into(), preferences.filter.clone());
        }
        runtime.store.save("preferences", &preferences)?;
        runtime.preferences = preferences;
        runtime.settings_revision += 1;
        Json(json!({"settings":runtime.settings_state()}))
    };
    let _ = state
        .events
        .send(Notification::Progress(response.0.to_string()));
    Ok(response)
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
    state
        .runtime
        .lock()
        .expect("runtime lock")
        .require_live_sources()?;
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
    state
        .runtime
        .lock()
        .expect("runtime lock")
        .require_live_sources()?;
    Ok(Json(falcon_sources::credentials::saved(
        key.provider,
        &key.site,
    )?))
}
async fn credential_change(
    State(state): State<AppState>,
    Json(req): Json<CredentialRequest>,
) -> ApiResult<Json<bool>> {
    state
        .runtime
        .lock()
        .expect("runtime lock")
        .require_live_sources()?;
    let (email, token) = match &req.edit {
        CredentialEdit::Save { email, token } => (email.as_str(), Some(token.as_str())),
        CredentialEdit::Forget => ("", None),
    };
    falcon_sources::credentials::change(req.key.provider, &req.key.site, email, token)?;
    Ok(Json(token.is_some()))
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
