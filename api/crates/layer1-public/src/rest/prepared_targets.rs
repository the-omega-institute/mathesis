//! Read-only projection of source-bound Mathesis preparations.
use super::{ApiResult, AppState, Path, Query};
use axum::{
    Json, Router,
    extract::State,
    response::IntoResponse,
    routing::{get, post},
};
use mathesis_core::app::{App, PreparedTargetsQuery, PreparedTargetsSync};
use serde::Deserialize;
use std::sync::Arc;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/prepared-targets", get(list))
        .route("/propositions/export", get(catalog))
        .route("/propositions/sync", post(catalog_sync))
        .route("/prepared-targets/export", get(export))
        .route("/prepared-targets/sync", post(sync))
        .route("/prepared-targets/sources/{work}", get(source))
        .route("/prepared-targets/sources/{work}/reading", get(reading))
        .route("/prepared-targets/sources/{work}/pdf", get(pdf))
        .route("/prepared-targets/{identity}", get(target))
}
async fn catalog(State(app): AppState) -> ApiResult<impl IntoResponse> {
    Ok(Json(
        app.proposition_catalog(PreparedTargetsSync::default())
            .await?,
    ))
}
async fn catalog_sync(
    State(app): AppState,
    Json(known): Json<PreparedTargetsSync>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(app.proposition_catalog(known).await?))
}
async fn export(State(app): AppState) -> ApiResult<impl IntoResponse> {
    Ok(Json(
        app.prepared_targets_export(PreparedTargetsSync::default())
            .await?,
    ))
}
async fn sync(
    State(app): AppState,
    Json(known): Json<PreparedTargetsSync>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(app.prepared_targets_export(known).await?))
}
async fn list(
    State(app): AppState,
    Query(query): Query<PreparedTargetsQuery>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(app.prepared_targets(query).await?))
}
async fn target(
    State(app): AppState,
    Path(identity): Path<String>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(app.prepared_target(&identity).await?))
}
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceQuery {
    version: Option<u32>,
}
async fn source(
    State(app): AppState,
    Path(work): Path<String>,
    Query(query): Query<SourceQuery>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(app.prepared_paper_source(&work, query.version).await?))
}
async fn reading(
    State(app): AppState,
    Path(work): Path<String>,
    Query(query): Query<SourceQuery>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(app.public_source_reading(&work, query.version).await?))
}
async fn pdf(
    State(app): AppState,
    Path(work): Path<String>,
    Query(query): Query<SourceQuery>,
) -> ApiResult<impl IntoResponse> {
    Ok(super::papers::file_response(
        app.public_source_pdf(&work, query.version).await?,
        true,
    ))
}
