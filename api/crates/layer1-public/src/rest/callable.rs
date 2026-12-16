use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    routing::post,
};
use mathesis_core::app::{App, KnowledgeResults, SolutionCheck, TargetCheck};
use serde::Deserialize;
use std::{collections::BTreeMap, sync::Arc};

use super::{ApiResult, AppState, AuthenticatedCaller, Body};

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        // Allow for JSON escapes. Layer 2 bounds decoded UTF-8 source bytes.
        .route(
            "/lean/target-check",
            post(target).layer(DefaultBodyLimit::max(5 * 1024 * 1024)),
        )
        .route(
            "/lean/solution-check",
            post(solution).layer(DefaultBodyLimit::max(64 * 1024 * 1024)),
        )
        .route("/knowledge/search", post(search))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Target {
    target: String,
}

async fn target(
    State(app): AppState,
    caller: Option<AuthenticatedCaller>,
    Body(body): Body<Target>,
) -> ApiResult<Json<TargetCheck>> {
    Ok(Json(app.check_lean_target(
        caller.as_ref().map(|c| &c.0),
        &body.target,
    )?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Solution {
    solution: String,
    #[serde(default)]
    modules: BTreeMap<String, String>,
}

async fn solution(
    State(app): AppState,
    caller: Option<AuthenticatedCaller>,
    Body(body): Body<Solution>,
) -> ApiResult<Json<SolutionCheck>> {
    Ok(Json(app.check_lean_solution(
        caller.as_ref().map(|c| &c.0),
        &body.solution,
        &body.modules,
    )?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Search {
    query: String,
    limit: Option<usize>,
}

async fn search(
    State(app): AppState,
    caller: Option<AuthenticatedCaller>,
    Body(body): Body<Search>,
) -> ApiResult<Json<KnowledgeResults>> {
    Ok(Json(
        app.search_knowledge(caller.as_ref().map(|c| &c.0), &body.query, body.limit)
            .await?,
    ))
}
