//! Private workspace projections. Core owns all access and retry decisions.
use super::{ApiResult, AppState, Body, Path, Query};
use crate::auth::AuthenticatedCaller;
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    http::header,
    response::IntoResponse,
    routing::{get, post},
};
use mathesis_core::{app::App, model::*};
use serde::Deserialize;
use std::sync::Arc;
pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route(
            "/projects/{id}/workspace/artifacts",
            get(history)
                .post(contribute)
                .layer(DefaultBodyLimit::max(43 * 1024 * 1024)),
        )
        .route(
            "/projects/{id}/workspace/artifacts/{artifact}",
            get(artifact),
        )
        .route(
            "/projects/{id}/workspace/artifacts/{artifact}/file",
            get(file),
        )
        .route(
            "/projects/{id}/workspace/artifacts/{artifact}/content",
            get(content),
        )
        .route(
            "/projects/{id}/workspace/snapshots",
            get(snapshots).post(commit),
        )
        .route("/projects/{id}/workspace/context", get(context))
        .route("/projects/{id}/workspace/runs", post(execute))
}
#[derive(Deserialize)]
struct Page {
    limit: Option<u32>,
    before: Option<String>,
}
async fn history(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    Path(id): Path<String>,
    Query(q): Query<Page>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(
        app.workspace_history(&c, &id, q.limit, q.before).await?,
    ))
}
async fn contribute(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    Path(id): Path<String>,
    Body(input): Body<WorkspaceContribution>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(app.contribute_workspace(&c, &id, input).await?))
}
async fn artifact(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    Path((id, a)): Path<(String, String)>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(app.workspace_artifact(&c, &id, &a).await?))
}
async fn file(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    Path((id, a)): Path<(String, String)>,
) -> ApiResult<impl IntoResponse> {
    let (_, bytes) = app.workspace_file(&c, &id, &a).await?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/octet-stream"),
            (header::CONTENT_DISPOSITION, "attachment"),
            (header::CACHE_CONTROL, "private, no-store"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        bytes,
    ))
}
async fn snapshots(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    Path(id): Path<String>,
    Query(q): Query<Page>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(
        app.workspace_snapshots(&c, &id, q.limit, q.before).await?,
    ))
}
async fn commit(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    Path(id): Path<String>,
    Body(input): Body<NewWorkspaceSnapshot>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(app.commit_workspace_snapshot(&c, &id, input).await?))
}
async fn context(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    Path(id): Path<String>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(app.workspace_context(&c, &id).await?))
}
async fn execute(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    Path(id): Path<String>,
    Body(input): Body<NewWorkspaceExecution>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(app.request_workspace_execution(&c, &id, input).await?))
}

async fn content(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    Path((id, a)): Path<(String, String)>,
) -> ApiResult<impl IntoResponse> {
    use base64::Engine;
    let (file, bytes) = app.workspace_file(&c, &id, &a).await?;
    Ok((
        [(header::CACHE_CONTROL, "private, no-store")],
        Json(
            serde_json::json!({"file":file,"content_base64":base64::engine::general_purpose::STANDARD.encode(bytes)}),
        ),
    ))
}
