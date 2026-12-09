//! Every interface uses the same independent research commands and permissions.
use super::{ApiResult, AppState, Body, Path, Query};
use crate::{
    auth::{AuthenticatedCaller, RequestAuthentication},
    problems::Problem,
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Multipart, State},
    http::{HeaderMap, HeaderValue, header},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use mathesis_core::{CoreError, app::App, ids::PersonId, model::*};
use serde::Deserialize;
use std::sync::Arc;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/submissions/{id}/repository-access", put(paper_access))
        .route(
            "/papers/{record}/repository-access",
            get(public_paper_access),
        )
        .route("/projects", get(list).post(create))
        .route("/projects/{id}", get(read).put(edit))
        .route("/projects/{id}/members/{person}", put(member))
        .route("/projects/{id}/repository", put(repository_access))
        .route("/projects/{id}/resources", post(resource))
        .route(
            "/projects/{id}/media",
            post(upload).layer(DefaultBodyLimit::max(31 * 1024 * 1024)),
        )
        .route(
            "/projects/{id}/resources/{resource}/{version}/file",
            get(media),
        )
        .route("/projects/{id}/runs", get(runs).post(start))
        .route("/projects/{id}/runs/{run}/control", post(control))
        .route("/projects/{id}/releases", post(publish))
        .route("/projects/{id}/release-candidates", get(release_candidates))
        .route("/projects/{id}/external-progress", get(project_progress))
        .route("/preprints/{id}/external-progress", get(preprint_progress))
        .route(
            "/staff/lean4human-results/quarantine",
            get(result_quarantine),
        )
        .route("/staff/lean4human-deliveries", post(admit_delivery))
        .route("/preprints", get(releases))
        .route("/preprints/{id}", get(release))
        .route("/preprints/{id}/materials", get(release_materials))
        .route("/preprints/{id}/repository", get(repository_plan))
        .route(
            "/preprints/{id}/resources/{resource}/{version}/file",
            get(public_media),
        )
        .route("/preprints/{id}/source.md", get(source))
        .route(
            "/preprints/{id}/archive",
            get(archive).post(confirm_archive),
        )
        .route("/preprints/{id}/archive/prepare", post(prepare_archive))
        .route(
            "/preprints/{id}/preparation",
            get(preparation)
                .post(select_preparation)
                .put(set_preparation),
        )
        .route(
            "/preprints/{id}/preparation/source",
            get(preparation_source),
        )
}
#[derive(Default, Deserialize)]
struct Page {
    limit: Option<u32>,
    before: Option<String>,
    paper: Option<String>,
}
async fn create(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    Body(input): Body<NewResearchProject>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(app.new_research_project(&c, input).await?))
}
async fn list(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    Query(q): Query<Page>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(app.research_projects(&c, q.limit, q.before).await?))
}
async fn read(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    Path(id): Path<String>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(app.research_project(&c, &id).await?))
}
async fn edit(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    Path(id): Path<String>,
    Body(input): Body<EditResearchProject>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(app.edit_research_project(&c, &id, input).await?))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Member {
    revision: u64,
    role: Option<ProjectRole>,
}
async fn member(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    Path((id, person)): Path<(String, String)>,
    Body(input): Body<Member>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(
        app.set_project_member(&c, &id, input.revision, PersonId(person), input.role)
            .await?,
    ))
}
async fn resource(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    Path(id): Path<String>,
    Body(input): Body<NewProjectResource>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(app.add_project_resource(&c, &id, input).await?))
}
async fn upload(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    Path(id): Path<String>,
    mut multipart: Multipart,
) -> ApiResult<impl IntoResponse> {
    let mut metadata = None;
    let mut file = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| Problem(CoreError::invalid("invalid media upload")))?
    {
        match field.name() {
            Some("metadata") if metadata.is_none() => {
                let value = field
                    .bytes()
                    .await
                    .map_err(|_| Problem(CoreError::invalid("invalid media metadata")))?;
                if value.len() > 150_000 {
                    return Err(Problem(CoreError::invalid("media metadata too large")));
                }
                metadata = Some(
                    serde_json::from_slice::<NewProjectResource>(&value)
                        .map_err(|_| Problem(CoreError::invalid("invalid media metadata")))?,
                );
            }
            Some("file") if file.is_none() => {
                let filename = field.file_name().unwrap_or("attachment").to_owned();
                let bytes = field
                    .bytes()
                    .await
                    .map_err(|_| Problem(CoreError::invalid("media file exceeds upload limit")))?;
                file = Some((filename, bytes.to_vec()));
            }
            _ => {
                return Err(Problem(CoreError::invalid(
                    "supply one metadata field and one file",
                )));
            }
        }
    }
    let input = metadata.ok_or_else(|| Problem(CoreError::invalid("missing media metadata")))?;
    let (filename, bytes) =
        file.ok_or_else(|| Problem(CoreError::invalid("missing media file")))?;
    Ok(Json(
        app.add_project_media(&c, &id, input, filename, bytes)
            .await?,
    ))
}
fn media_response(media: ProjectMedia, bytes: Vec<u8>) -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&media.content_type)
            .unwrap_or(HeaderValue::from_static("application/octet-stream")),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        "content-security-policy",
        HeaderValue::from_static("default-src 'none'; sandbox"),
    );
    if media.content_type == "application/octet-stream" {
        headers.insert(
            header::CONTENT_DISPOSITION,
            HeaderValue::from_static("attachment"),
        );
    }
    (headers, bytes).into_response()
}
async fn media(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    Path((id, r, v)): Path<(String, String, u32)>,
) -> ApiResult<impl IntoResponse> {
    let (m, b) = app.project_media(&c, &id, &r, v).await?;
    Ok(media_response(m, b))
}
async fn public_media(
    State(app): AppState,
    Path((id, r, v)): Path<(String, String, u32)>,
) -> ApiResult<impl IntoResponse> {
    let (m, b) = app.preprint_media(&id, &r, v).await?;
    Ok(media_response(m, b))
}
async fn start(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    Path(id): Path<String>,
    Body(input): Body<NewExplorationRun>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(app.start_exploration(&c, &id, input).await?))
}
async fn runs(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    Path(id): Path<String>,
    Query(q): Query<Page>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(
        app.exploration_runs(&c, &id, q.limit, q.before).await?,
    ))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Control {
    resume: bool,
}
async fn control(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    Path((id, run)): Path<(String, String)>,
    Body(input): Body<Control>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(
        app.control_exploration(&c, &id, &run, input.resume).await?,
    ))
}
async fn publish(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    RequestAuthentication(auth): RequestAuthentication,
    Path(id): Path<String>,
    Body(input): Body<NewPreprintRelease>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(app.publish_preprint(&c, auth, &id, input).await?))
}
async fn releases(State(app): AppState, Query(q): Query<Page>) -> ApiResult<impl IntoResponse> {
    Ok(Json(
        app.preprint_releases(q.paper.as_deref(), q.limit, q.before)
            .await?,
    ))
}
async fn release(State(app): AppState, Path(id): Path<String>) -> ApiResult<impl IntoResponse> {
    Ok(Json(app.preprint_release(&id).await?))
}
async fn source(State(app): AppState, Path(id): Path<String>) -> ApiResult<impl IntoResponse> {
    let r = app.preprint_release(&id).await?;
    let text = r.source_markdown();
    Ok((
        [
            (header::CONTENT_TYPE, "text/markdown; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=preprint.md",
            ),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        text,
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RepositoryAccess {
    revision: u64,
    maintainers: Vec<PersonId>,
}
async fn repository_access(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    Path(id): Path<String>,
    Body(input): Body<RepositoryAccess>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(
        app.set_project_repository_access(&c, &id, input.revision, input.maintainers)
            .await?,
    ))
}
async fn repository_plan(
    State(app): AppState,
    Path(id): Path<String>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(app.preprint_repository_access(&id).await?))
}

async fn release_materials(
    State(app): AppState,
    Path(id): Path<String>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(app.preprint_materials(&id).await?))
}

async fn paper_access(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    Path(id): Path<String>,
    Body(input): Body<RepositoryAccessUpdate>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(
        app.set_paper_repository_access(&c, &mathesis_core::ids::SubmissionId(id), input)
            .await?,
    ))
}
async fn public_paper_access(
    State(app): AppState,
    Path(record): Path<String>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(
        app.paper_repository_access(&mathesis_core::ids::RecordId(record))
            .await?,
    ))
}

async fn archive(State(app): AppState, Path(id): Path<String>) -> ApiResult<impl IntoResponse> {
    Ok(Json(app.preprint_archive(&id).await?))
}
async fn prepare_archive(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    Path(id): Path<String>,
    Body(input): Body<PreprintArchiveSelection>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(app.prepare_preprint_archive(&c, &id, input).await?))
}
async fn confirm_archive(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    RequestAuthentication(auth): RequestAuthentication,
    Path(id): Path<String>,
    Body(input): Body<ConfirmPreprintArchive>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(
        app.confirm_preprint_archive(&c, auth, &id, input).await?,
    ))
}

async fn preparation(State(app): AppState, Path(id): Path<String>) -> ApiResult<impl IntoResponse> {
    Ok(Json(app.preprint_preparation(&id).await?))
}
async fn select_preparation(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    RequestAuthentication(auth): RequestAuthentication,
    Path(id): Path<String>,
    Body(input): Body<SelectPreprintPreparation>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(
        app.select_preprint_preparation(&c, auth, &id, input)
            .await?,
    ))
}
async fn set_preparation(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    RequestAuthentication(auth): RequestAuthentication,
    Path(id): Path<String>,
    Body(input): Body<SetPreprintPreparationEligibility>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(
        app.set_preprint_preparation_eligibility(&c, auth, &id, input)
            .await?,
    ))
}
async fn preparation_source(
    State(app): AppState,
    Path(id): Path<String>,
) -> ApiResult<impl IntoResponse> {
    Ok((
        [
            (header::CONTENT_TYPE, "application/zip"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=source.archive",
            ),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        app.preprint_preparation_source(&id).await?,
    ))
}

async fn project_progress(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    Path(id): Path<String>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(app.project_external_progress(&c, &id).await?))
}
async fn preprint_progress(
    State(app): AppState,
    Path(id): Path<String>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(app.preprint_external_progress(&id).await?))
}
async fn result_quarantine(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(app.lean4human_result_quarantine(&c).await?))
}
async fn admit_delivery(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    RequestAuthentication(auth): RequestAuthentication,
    Body(input): Body<Lean4HumanDeliveryBinding>,
) -> ApiResult<impl IntoResponse> {
    app.admit_lean4human_delivery(&c, auth, input).await?;
    Ok(Json(
        serde_json::json!({"admitted":true,"proof_admission":false,"credit":false}),
    ))
}

async fn release_candidates(
    State(app): AppState,
    AuthenticatedCaller(c): AuthenticatedCaller,
    Path(id): Path<String>,
    Query(q): Query<Page>,
) -> ApiResult<impl IntoResponse> {
    Ok(Json(
        app.preprint_release_candidates(&c, &id, q.limit, q.before)
            .await?,
    ))
}
