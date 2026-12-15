use crate::api::{ApiResult, AppState, project};
use axum::{
    Json,
    extract::{Query, State},
    response::{IntoResponse, Response},
};
use falcon_core::delivery::matrix::Query as MatrixQuery;
use falcon_core::dependencies::GraphQuery;
pub async fn matrix(
    State(state): State<AppState>,
    Query(q): Query<MatrixQuery>,
) -> ApiResult<Response> {
    project(state, move |w| Json(w.matrix(&q)).into_response()).await
}
pub async fn details(
    State(state): State<AppState>,
    Query(q): Query<falcon_core::delivery::reports::RepositoryQuery>,
) -> ApiResult<Response> {
    if q.kind != "palette" && q.repo.is_empty() {
        return Err(crate::api::ApiError(
            axum::http::StatusCode::BAD_REQUEST,
            "Select a repository".into(),
        ));
    }
    project(state, move |w| {
        Json(if q.kind == "palette" {
            w.delivery_matches(&q.q)
        } else {
            w.details(&q)
        })
        .into_response()
    })
    .await
}
pub async fn graph(
    State(state): State<AppState>,
    Query(q): Query<GraphQuery>,
) -> ApiResult<Response> {
    project(state, move |w| Json(w.graph().explore(&q)).into_response()).await
}
