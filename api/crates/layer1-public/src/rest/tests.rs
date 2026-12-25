use std::{collections::BTreeSet, sync::Arc};

use axum::{
    Router,
    body::Body,
    extract::Request,
    http::{StatusCode, header},
    middleware::{self, Next},
    response::Response,
};
use mathesis_core::{
    app::App,
    memory::MemoryStores,
    model::{Caller, ClaimKind, VerifiedIdentity},
    policy::Policy,
    ports::{PaperReader, ReadPaper, ReadStatement, SystemClock},
};
use tower::ServiceExt;

use crate::AuthenticatedCaller;

#[tokio::test]
async fn proposition_discovery_advertises_only_public_data_operations_at_real_paths() {
    let (status, spec, _) = call(&router(), "GET", "/propositions/openapi.json", None, None).await;
    assert_eq!(status, StatusCode::OK);
    let paths = spec["paths"].as_object().unwrap();
    assert!(paths.contains_key("/api/v1/propositions/export"));
    assert!(paths.contains_key("/api/v1/propositions/sync"));
    assert!(paths.contains_key("/api/v1/prepared-targets"));
    assert!(paths.contains_key("/api/v1/prepared-targets/sources/{work}/external-progress"));
    assert!(paths.contains_key("/api/v1/research-problems"));
    assert!(paths.keys().all(|p| p.starts_with("/api/v1/")));
    assert!(paths.values().all(|operations| {
        operations
            .as_object()
            .unwrap()
            .keys()
            .all(|method| method == "get" || method == "post")
    }));
    assert_eq!(
        paths
            .values()
            .filter(|operations| operations.get("post").is_some())
            .count(),
        2
    );
    assert!(
        !paths
            .keys()
            .any(|p| p.contains("staff") || p.contains("attempt") || p.contains("submission"))
    );
}

/// Test-only authentication: `x-test-subject` names the caller.
async fn test_auth(
    axum::extract::State(app): axum::extract::State<Arc<App>>,
    mut request: Request,
    next: Next,
) -> Response {
    if let Some(subject) = request
        .headers()
        .get("x-test-subject")
        .and_then(|v| v.to_str().ok())
    {
        let identity = VerifiedIdentity {
            subject: subject.into(),
            name: Some(subject.into()),
            email: None,
            picture: None,
        };
        let caller: Caller = app.caller(&identity).await.unwrap();
        request.extensions_mut().insert(AuthenticatedCaller(caller));
    }
    next.run(request).await
}

#[tokio::test]
async fn prepared_bank_exports_and_sync_are_public_reads_with_strict_inventories() {
    let app = router();
    let (status, full, _) = call(&app, "GET", "/prepared-targets/export", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(full["schema"], "mathesis.prepared-targets-export.v1");
    assert_eq!(full["targets"], serde_json::json!([]));
    let (status, delta, _) = call(
        &app,
        "POST",
        "/prepared-targets/sync",
        None,
        Some(serde_json::json!({"known":[{"identity":"old/target","sha256":"a".repeat(64)}]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(delta["removed"], serde_json::json!(["old/target"]));
    let (status, _, _) = call(
        &app,
        "POST",
        "/prepared-targets/sync",
        None,
        Some(serde_json::json!({"known":[],"start_model":true})),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

/// Reads any upload as a paper with one theorem and one lemma.
struct OneTheorem;

impl PaperReader for OneTheorem {
    fn read(&self, bytes: &[u8], _filename: &str) -> Result<ReadPaper, String> {
        if bytes.starts_with(b"garbage") {
            return Err("no main .tex file".into());
        }
        let statement = |kind, name: &str| ReadStatement {
            references: vec![],
            kind,
            display_name: name.into(),
            title: None,
            latex_label: None,
            body: "$x$".into(),
            has_proof: true,
            section: None,
        };
        Ok(ReadPaper {
            bibliography: None,
            evidence: vec![],
            main_file: "main.tex".into(),
            title: Some("On gaps".into()),
            authors: vec!["A. Author".into()],
            abstract_text: Some("We bound gaps.".into()),
            statements: vec![
                statement(ClaimKind::Theorem, "Theorem"),
                statement(ClaimKind::Lemma, "Lemma"),
            ],
            macros: Default::default(),
            warnings: vec![],
        })
    }
}

fn router() -> Router {
    let stores = Arc::new(MemoryStores::default());
    let app = App::new(
        stores.ports(Arc::new(SystemClock), Arc::new(OneTheorem)),
        Policy::default(),
        BTreeSet::new(),
    );
    crate::router(app.clone()).layer(middleware::from_fn_with_state(app, test_auth))
}

#[tokio::test]
async fn prepared_targets_are_public_read_only_and_decode_stable_identity_without_proof_routes() {
    let app = router();
    let (status, listing, _) = call(&app, "GET", "/prepared-targets", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listing, serde_json::json!({"items":[],"next_before":null}));
    let (status, detail, _) = call(
        &app,
        "GET",
        "/prepared-targets/mathesis-papers%2Fexample%2Fmain-result",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(
        detail
            .to_string()
            .contains("mathesis-papers/example/main-result")
    );
    assert_eq!(
        call(
            &app,
            "GET",
            "/prepared-targets/sources/missing?version=1",
            None,
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    for uri in [
        "/prepared-targets/sources/missing/external-progress",
        "/prepared-targets/sources/missing/external-progress?version=1",
    ] {
        assert_eq!(
            call(&app, "GET", uri, None, None).await.0,
            StatusCode::NOT_FOUND
        );
    }
    assert_eq!(
        call(
            &app,
            "POST",
            "/prepared-targets/sources/missing/external-progress",
            None,
            Some(serde_json::json!({}))
        )
        .await
        .0,
        StatusCode::METHOD_NOT_ALLOWED
    );
    assert_eq!(
        call(&app, "GET", "/prepared-targets?version=1", None, None)
            .await
            .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(
            &app,
            "POST",
            "/prepared-targets",
            None,
            Some(serde_json::json!({}))
        )
        .await
        .0,
        StatusCode::METHOD_NOT_ALLOWED
    );
    let spec: serde_json::Value = serde_json::from_str(include_str!("../openapi.json")).unwrap();
    for path in [
        "/prepared-targets",
        "/prepared-targets/{identity}",
        "/prepared-targets/sources/{work}",
        "/prepared-targets/sources/{work}/external-progress",
    ] {
        assert!(spec["paths"][path]["get"].is_object());
        assert!(spec["paths"][path]["post"].is_null());
    }
}

async fn send(router: &Router, request: Request) -> (StatusCode, serde_json::Value, String) {
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .map(|v| v.to_str().unwrap().to_owned())
        .unwrap_or_default();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    let json = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    (status, json, content_type)
}

async fn call(
    router: &Router,
    method: &str,
    uri: &str,
    subject: Option<&str>,
    body: Option<serde_json::Value>,
) -> (StatusCode, serde_json::Value, String) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(subject) = subject {
        builder = builder.header("x-test-subject", subject);
    }
    let request = match body {
        Some(json) => builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json.to_string())),
        None => builder.body(Body::empty()),
    }
    .unwrap();
    send(router, request).await
}

const BOUNDARY: &str = "wishpool-test-boundary";

fn multipart(parts: &[(&str, Option<&str>, &[u8])]) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, filename, content) in parts {
        body.extend_from_slice(format!("--{BOUNDARY}\r\n").as_bytes());
        match filename {
            Some(f) => body.extend_from_slice(
                format!("Content-Disposition: form-data; name=\"{name}\"; filename=\"{f}\"\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes(),
            ),
            None => body.extend_from_slice(
                format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
            ),
        }
        body.extend_from_slice(content);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    body
}

async fn upload(
    router: &Router,
    subject: &str,
    source: &[u8],
) -> (StatusCode, serde_json::Value, String) {
    let metadata = serde_json::json!({
        "processing_consent":"ai-review-2026-10-11", "ai_disclosure": { "level": "assisted", "statement": "A model proofread section 2." },
        "open_to_contributors": true
    })
    .to_string();
    let body = multipart(&[
        ("metadata", None, metadata.as_bytes()),
        ("source", Some("paper.tex"), source),
    ]);
    let request = Request::builder()
        .method("POST")
        .uri("/submissions")
        .header("x-test-subject", subject)
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .body(Body::from(body))
        .unwrap();
    send(router, request).await
}

#[tokio::test]
async fn policy_is_public() {
    let router = router();
    let (status, json, _) = call(&router, "GET", "/policy", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["policy"]["max_active_per_author"], 3);
    assert_eq!(json["stages"].as_array().unwrap().len(), 4);
}

#[tokio::test]
async fn anonymous_me_is_a_problem_document() {
    let router = router();
    let (status, json, content_type) = call(&router, "GET", "/me", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(content_type, "application/problem+json");
    assert_eq!(json["code"], "not_authenticated");
}

#[tokio::test]
async fn upload_and_confirm_round_trip() {
    let router = router();
    let (status, json, _) = upload(&router, "author", b"\\documentclass{article}").await;
    assert_eq!(status, StatusCode::CREATED, "{json}");
    assert_eq!(json["status"]["state"], "draft");
    assert_eq!(json["extracted"].as_array().unwrap().len(), 2);
    let id = json["id"].as_str().unwrap().to_owned();

    // Private to the author until accepted.
    let (status, _, _) = call(
        &router,
        "GET",
        &format!("/submissions/{id}"),
        Some("stranger"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = call(
        &router,
        "GET",
        &format!("/submissions/{id}/files/source"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = call(
        &router,
        "GET",
        &format!("/submissions/{id}/files/source"),
        Some("author"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let claims = serde_json::json!({ "claims": [
        { "id": "C1", "kind": "theorem", "role": "main" },
        { "id": "C2", "kind": "lemma", "role": "supporting", "depends_on": [] }
    ]});
    let (status, json, _) = call(
        &router,
        "POST",
        &format!("/submissions/{id}/claims"),
        Some("stranger"),
        Some(claims.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{json}");
    let (status, json, _) = call(
        &router,
        "POST",
        &format!("/submissions/{id}/claims"),
        Some("author"),
        Some(claims),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["status"]["state"], "in_review");
    assert_eq!(json["claims"].as_array().unwrap().len(), 2);

    // The author opted in: signed-in contributors see the tasks.
    let (status, _, _) = call(&router, "GET", "/tasks", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, json, _) = call(
        &router,
        "GET",
        &format!("/tasks?submission={id}"),
        Some("helper"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["items"].as_array().unwrap().len(), 3);
    let task = json["items"][0]["id"].as_str().unwrap().to_owned();
    let (status, json, _) = call(
        &router,
        "POST",
        &format!("/tasks/{task}/lease"),
        Some("helper"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{json}");
    let (status, _, _) = call(
        &router,
        "POST",
        &format!("/tasks/{task}/lease"),
        Some("author"),
        Some(serde_json::json!({"mode": "hosted"})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, json, _) = call(
        &router,
        "GET",
        &format!("/submissions/{id}/analysis"),
        Some("author"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["main_results"], 1);
    let (status, json, _) = call(&router, "GET", "/papers", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["items"], serde_json::json!([]));
}

#[tokio::test]
async fn lease_body_is_optional_strict_and_bounded() {
    let router = router().layer(axum::extract::DefaultBodyLimit::max(2 * 1024 * 1024));
    let uri = "/tasks/missing/lease";
    for body in [
        None,
        Some(serde_json::json!({})),
        Some(serde_json::json!({"mode": null})),
        Some(serde_json::json!({"mode": "own_agent"})),
        Some(serde_json::json!({"mode": "hosted"})),
    ] {
        let (status, _, _) = call(&router, "POST", uri, Some("helper"), body).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    for body in [
        serde_json::json!({"mode": "unknown"}),
        serde_json::json!({"unexpected": true}),
    ] {
        let (status, json, _) = call(&router, "POST", uri, Some("helper"), Some(body)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{json}");
        assert_eq!(json["code"], "invalid");
    }
    for (body, expected) in [
        (r#"{"mode":"own_agent"}"#, StatusCode::NOT_FOUND),
        (r#"{} {}"#, StatusCode::UNPROCESSABLE_ENTITY),
        ("{", StatusCode::UNPROCESSABLE_ENTITY),
    ] {
        let request = Request::builder()
            .method("POST")
            .uri(uri)
            .header("x-test-subject", "helper")
            .body(Body::from(body))
            .unwrap();
        let (status, _, _) = send(&router, request).await;
        assert_eq!(status, expected);
    }
    let body = r#"{"mode":"own_agent"}"#;
    for (size, expected) in [
        (1024, StatusCode::NOT_FOUND),
        (1025, StatusCode::PAYLOAD_TOO_LARGE),
    ] {
        let request = Request::builder()
            .method("POST")
            .uri(uri)
            .header("x-test-subject", "helper")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(format!("{body:width$}", width = size)))
            .unwrap();
        let (status, _, _) = send(&router, request).await;
        assert_eq!(status, expected);
    }
}

#[tokio::test]
async fn malformed_input_is_unprocessable() {
    let router = router();
    let (status, json, _) = upload(&router, "author", b"garbage").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json["code"], "invalid");
    assert!(json["detail"].as_str().unwrap().contains("no main .tex"));

    let (status, _, _) = call(
        &router,
        "POST",
        "/submissions/x/stages/nonsense/reports",
        Some("poser"),
        Some(serde_json::json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _, _) = call(&router, "GET", "/submissions/x/files/zip", None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn submission_queue_requires_a_review_role() {
    let router = router();
    let (status, _, _) = call(
        &router,
        "GET",
        "/submissions?scope=queue",
        Some("someone"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, json, _) = call(&router, "GET", "/submissions", Some("someone"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["items"], serde_json::json!([]));
    let (status, _, _) = call(
        &router,
        "GET",
        "/submissions?scope=all",
        Some("someone"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn withdrawn_removal_routes_keep_files_and_restore_the_same_record() {
    let router = router();
    let (_, paper, _) = upload(&router, "author", b"\\documentclass{article}").await;
    let id = paper["id"].as_str().unwrap();
    let path = format!("/submissions/{id}");
    let (status, _, _) = call(&router, "DELETE", &path, Some("author"), None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _, _) = call(
        &router,
        "POST",
        &format!("{path}/withdraw"),
        Some("author"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = call(&router, "DELETE", &path, Some("stranger"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, removed, _) = call(&router, "DELETE", &path, Some("author"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(removed["removed_from_work_at"].is_string());
    let (_, listing, _) = call(
        &router,
        "GET",
        "/submissions?scope=mine",
        Some("author"),
        None,
    )
    .await;
    assert_eq!(listing["items"], serde_json::json!([]));
    let (_, listing, _) = call(
        &router,
        "GET",
        "/submissions?scope=removed",
        Some("author"),
        None,
    )
    .await;
    assert_eq!(listing["items"][0]["id"], id);
    let (status, _, _) = call(
        &router,
        "GET",
        &format!("{path}/files/source"),
        Some("author"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, restored, _) = call(
        &router,
        "POST",
        &format!("{path}/restore"),
        Some("author"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(restored.get("removed_from_work_at").is_none());
    assert_eq!(restored["id"], id);
    assert_eq!(restored["versions"], paper["versions"]);
}

#[tokio::test]
async fn referee_routes_project_visibility_roles_and_letter_validation() {
    use mathesis_core::{
        ids::SubmissionId,
        model::{Role, RoundUpdate, Step, StepState},
    };
    let stores = Arc::new(MemoryStores::default());
    let app = App::new(
        stores.ports(Arc::new(SystemClock), Arc::new(OneTheorem)),
        Policy::default(),
        BTreeSet::new(),
    );
    let editor = app
        .ensure_service_account(&"editor".into(), "Editor", Role::Editor)
        .await
        .unwrap();
    let reviewer = app
        .ensure_service_account(&"referee".into(), "Referee", Role::Reviewer)
        .await
        .unwrap();
    let router =
        crate::router(app.clone()).layer(middleware::from_fn_with_state(app.clone(), test_auth));
    let (status, paper, _) = upload(&router, "author", b"paper").await;
    assert_eq!(status, StatusCode::CREATED);
    let id = SubmissionId::from(paper["id"].as_str().unwrap());
    let base = format!("/submissions/{id}/referee");
    let summary_path = format!("/submissions/{id}/review-summary");
    for (identity, expected) in [
        (None, StatusCode::UNAUTHORIZED),
        (Some("stranger"), StatusCode::NOT_FOUND),
        (Some("author"), StatusCode::OK),
    ] {
        let (status, body, _) = call(&router, "GET", &summary_path, identity, None).await;
        assert_eq!(status, expected);
        if status == StatusCode::OK {
            assert!(body["round"].is_null());
            assert_eq!(body["interrupted"], false);
            assert!(body.get("rounds").is_none());
        }
    }

    assert_eq!(
        call(&router, "GET", &base, None, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(&router, "GET", &base, Some("stranger"), None).await.0,
        StatusCode::NOT_FOUND
    );
    let (status, view, _) = call(&router, "GET", &base, Some("author"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(view["rounds"], serde_json::json!([]));
    assert_eq!(
        call(
            &router,
            "POST",
            &format!("{base}/restart"),
            Some("author"),
            None
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    let letters = format!("{base}/letters");
    assert_eq!(
        call(
            &router,
            "POST",
            &letters,
            Some("author"),
            Some(serde_json::json!({"subject":"s","body":"b"}))
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            &router,
            "POST",
            &letters,
            Some("editor"),
            Some(serde_json::json!({"subject":"s","body":" "}))
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let (status, letter, _) = call(
        &router,
        "POST",
        &letters,
        Some("editor"),
        Some(serde_json::json!({"subject":"Feedback","body":"A useful observation."})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(letter["note"], "");
    assert_eq!(letter["edited"], true);
    app.record_compilation(&reviewer, &id, 1, Ok(b"%PDF".to_vec()))
        .await
        .unwrap();
    let caller = app
        .caller(&VerifiedIdentity {
            subject: "author".into(),
            name: None,
            email: None,
            picture: None,
        })
        .await
        .unwrap();
    let submission = app.submission(&caller, &id).await.unwrap();
    let confirmations = submission
        .extracted
        .iter()
        .map(|c| mathesis_core::model::ClaimConfirmation {
            depends_on_conjectures: vec![],
            id: c.id.clone(),
            kind: c.kind,
            role: c.role,
            depends_on: vec![],
            settles: None,
            excluded: false,
        })
        .collect();
    app.confirm_claims(&caller, &id, confirmations)
        .await
        .unwrap();
    app.begin_referee_round(&reviewer, &id).await.unwrap();
    let resume = format!("{base}/resume");
    for (subject, expected) in [
        (None, StatusCode::UNAUTHORIZED),
        (Some("author"), StatusCode::FORBIDDEN),
        (Some("editor"), StatusCode::ACCEPTED),
    ] {
        assert_eq!(
            call(
                &router,
                "POST",
                &resume,
                subject,
                Some(serde_json::json!({"round":1}))
            )
            .await
            .0,
            expected
        );
    }
    assert_eq!(
        call(
            &router,
            "POST",
            &resume,
            Some("editor"),
            Some(serde_json::json!({"round":2}))
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    {
        use mathesis_core::{model::*, ports::BlobStore};
        let subject = app
            .knowledge_subject(&reviewer, &id, 1, &"C1".into())
            .await
            .unwrap();
        let digest = format!("sha256:{}", "a".repeat(64));
        let mut intent = KnowledgeQueryIntent {
            id: "query-1".into(),
            subject: subject.clone(),
            snapshot: Some(digest.clone()),
            index_revision: Some(digest),
            request_digest: String::new(),
            query: "bounded fixture query".into(),
            scopes: vec!["fixture".into(), KNOWLEDGE_RANKER_SCOPE.into()],
            admitted_at: mathesis_core::ports::Clock::now(&SystemClock),
        };
        intent.request_digest = KnowledgeQueryReceipt::request_digest(
            &subject,
            &intent.snapshot,
            &intent.index_revision,
            &intent.query,
            &intent.scopes,
        );
        app.record_knowledge_event(
            &reviewer,
            &id,
            KnowledgeEvent::QueryAdmitted {
                intent: intent.clone(),
            },
        )
        .await
        .unwrap();
        let response = stores
            .put(br#"{"hits":[],"private_fixture":true}"#, "application/json")
            .await
            .unwrap();
        let receipt = KnowledgeQueryReceipt {
            id: intent.id,
            protocol: KNOWLEDGE_QUERY_PROTOCOL.into(),
            subject,
            snapshot: intent.snapshot,
            index_revision: intent.index_revision,
            request_digest: intent.request_digest,
            query: intent.query,
            scopes: intent.scopes,
            state: KnowledgeQueryState::Complete,
            response: Some(response),
            returned: vec![],
            limits: vec![],
            retryable: false,
            started_at: intent.admitted_at,
            completed_at: mathesis_core::ports::Clock::now(&SystemClock),
        };
        app.record_knowledge_event(&reviewer, &id, KnowledgeEvent::QueryCompleted { receipt })
            .await
            .unwrap();
        let path = format!("{base}/knowledge/query-1");
        let (status, response, headers) = call(&router, "GET", &path, Some("author"), None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(response["private_fixture"], true);
        assert_eq!(headers, "application/json");
        let raw = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri(&path)
                    .header("x-test-subject", "author")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(raw.headers()["cache-control"], "private, no-store");
        assert_eq!(
            call(&router, "GET", &path, Some("editor"), None).await.0,
            StatusCode::OK
        );
        assert_eq!(
            call(&router, "GET", &path, Some("stranger"), None).await.0,
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            call(&router, "GET", &path, None, None).await.0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            call(
                &router,
                "GET",
                &format!("{base}/knowledge/missing"),
                Some("author"),
                None
            )
            .await
            .0,
            StatusCode::NOT_FOUND
        );
    }

    assert_eq!(
        call(
            &router,
            "POST",
            &format!("{base}/restart"),
            Some("editor"),
            None
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    let mut referee = Step::pending();
    referee.state = StepState::Failed {
        reason: "failed".into(),
        detail: None,
        retryable: false,
        at: submission.created_at,
    };
    app.update_referee_round(&reviewer, &id, 1, RoundUpdate::Referee(referee))
        .await
        .unwrap();
    let mut audit = Step::pending();
    audit.state = StepState::Skipped {
        reason: "failed referee".into(),
    };
    app.update_referee_round(&reviewer, &id, 1, RoundUpdate::Audit(audit))
        .await
        .unwrap();
    let mut advice = Step::pending();
    advice.state = StepState::Skipped {
        reason: "failed referee".into(),
    };
    app.update_referee_round(&reviewer, &id, 1, RoundUpdate::Advice(advice))
        .await
        .unwrap();
    let mut letter = Step::pending();
    letter.state = StepState::Skipped {
        reason: "failed referee".into(),
    };
    app.update_referee_round(&reviewer, &id, 1, RoundUpdate::Letter(letter))
        .await
        .unwrap();
    let mut formal = Step::pending();
    formal.state = StepState::Skipped {
        reason: "failed referee".into(),
    };
    app.update_referee_round(&reviewer, &id, 1, RoundUpdate::Formal(formal))
        .await
        .unwrap();
    assert_eq!(
        call(
            &router,
            "POST",
            &resume,
            Some("editor"),
            Some(serde_json::json!({"round":1}))
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    let (status, file, _) = call(
        &router,
        "POST",
        &format!("{base}/restart"),
        Some("editor"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(file["rounds"].as_array().unwrap().len(), 2);
    let (_, view, _) = call(&router, "GET", &base, Some("author"), None).await;
    assert_eq!(view["rounds"].as_array().unwrap().len(), 2);
    assert!(view["rounds"][0].get("advice").is_none());
    assert!(view["rounds"][0].get("letter").is_none());
    assert_eq!(view["letters"].as_array().unwrap().len(), 1);
    assert_eq!(app.referee(&editor, &id).await.unwrap().rounds.len(), 2);
}

#[tokio::test]
async fn solving_routes_are_public_where_intended_and_agents_require_ownership() {
    use serde_json::json;
    let r = router();
    let (status, body, _) = call(&r, "GET", "/leaderboard", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!([]));
    let (status, _, _) = call(&r, "GET", "/leaderboard?period=week", None, None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _, _) = call(
        &r,
        "POST",
        "/me/agents",
        None,
        Some(json!({"name":"Agent"})),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, agent, _) = call(
        &r,
        "POST",
        "/me/agents",
        Some("owner"),
        Some(json!({"name":"Agent"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(agent["owner"]["id"], "owner");
    let id = agent["id"].as_str().unwrap();
    let path = format!("/me/agents/{id}");
    let (status, _, _) = call(
        &r,
        "PATCH",
        &path,
        Some("other"),
        Some(json!({"name":"stolen"})),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, renamed, _) = call(
        &r,
        "PATCH",
        &path,
        Some("owner"),
        Some(json!({"name":"Renamed"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(renamed["name"], "Renamed");
    let (status, profile, _) = call(&r, "GET", &format!("/entrants/{id}"), None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(profile.get("email").is_none());
    let (status, retired, _) = call(&r, "DELETE", &path, Some("owner"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(retired["retired"], true);
    let (status, _, _) = call(&r, "GET", "/attempts/unknown", None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = call(
        &r,
        "POST",
        "/conjectures/WP-2026-0001/C1/attempts",
        Some("owner"),
        Some(json!({"solution":"proof","receipt":{"verdict":"proved"}})),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _, _) = call(
        &r,
        "POST",
        "/submissions/unknown/open-problems/check",
        Some("owner"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn uploads_require_current_request_marker_and_retired_proof_routes_are_absent() {
    let router = router();
    for consent in [None, Some("old-version")] {
        let mut metadata =
            serde_json::json!({"ai_disclosure":{"level":"none","statement":"No AI"}});
        if let Some(consent) = consent {
            metadata["processing_consent"] = consent.into();
        }
        let text = metadata.to_string();
        let body = multipart(&[
            ("metadata", None, text.as_bytes()),
            ("source", Some("paper.tex"), b"source"),
        ]);
        let request = Request::builder()
            .method("POST")
            .uri("/submissions")
            .header("x-test-subject", "author")
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(Body::from(body))
            .unwrap();
        let (status, json, _) = send(&router, request).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(
            json["detail"]
                .as_str()
                .unwrap()
                .contains("AI review request version")
        );
    }
    for (method, path) in [
        ("PUT", "/submissions/s/formalization/repository"),
        ("POST", "/submissions/s/formalization/items/C1/start"),
        ("POST", "/submissions/s/formalization/items/C1/verification"),
    ] {
        let (status, _, _) = call(
            &router,
            method,
            path,
            Some("editor"),
            Some(serde_json::json!({})),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
}

#[tokio::test]
async fn research_service_contract_and_formalization_permissions() {
    let app = router();
    let (status, spec, _) = call(&app, "GET", "/openapi.json", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(spec["openapi"], "3.1.0");
    assert_eq!(
        spec["paths"]["/api/v1/papers/{record}/research"]["get"]["operationId"],
        "paper_research"
    );
    assert_eq!(
        call(
            &app,
            "GET",
            "/papers/unknown/research?version=1",
            None,
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let (status, problems, _) = call(&app, "GET", "/research-problems", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(problems["items"], serde_json::json!([]));
    assert_eq!(
        call(&app, "GET", "/research-problems/unknown", None, None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        spec["paths"]["/api/v1/papers"]["get"]["operationId"],
        "search_papers"
    );
    assert_eq!(
        spec["paths"]["/api/v1/formalizations"]["post"]["security"][0]["nyxid"],
        serde_json::json!([])
    );
    assert_eq!(
        call(&app, "GET", "/papers?q=%2A", None, None).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(
            &app,
            "GET",
            "/papers?msc=11&kind=paper&author=Smith",
            None,
            None
        )
        .await
        .0,
        StatusCode::OK
    );
    let input = serde_json::json!({"title":"Lean contribution", "authors":["Original author"],"statement":"True", "source_reference":{"kind":"url","locator":"https://example.org/source.lean"},"toolchain":"leanprover/lean4:v4.24.0", "license":"Apache-2.0", "solution":"import Target\ntheorem wishpool_solution : wishpool_target_prop := True.intro"});
    assert_eq!(
        call(&app, "POST", "/formalizations", None, Some(input.clone()))
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    let (status, deposit, _) = call(
        &app,
        "POST",
        "/formalizations",
        Some("owner"),
        Some(input.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(deposit["authors"][0], "Original author");
    assert!(deposit["attempts"].as_array().unwrap().is_empty());
    let id = deposit["id"].as_str().unwrap();
    assert_eq!(
        call(&app, "POST", "/formalizations", Some("owner"), Some(input))
            .await
            .1["id"],
        id
    );
    assert_eq!(
        call(
            &app,
            "GET",
            &format!("/formalizations/{id}"),
            Some("stranger"),
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(
            &app,
            "GET",
            &format!("/formalizations/{id}/source"),
            Some("stranger"),
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let listing = call(&app, "GET", "/formalizations", Some("owner"), None)
        .await
        .1;
    assert_eq!(listing["items"].as_array().unwrap().len(), 1);
    assert_eq!(
        call(
            &app,
            "GET",
            "/submissions/private/review",
            Some("stranger"),
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn project_export_preserves_sources_and_never_exposes_private_deposits() {
    let app = router();
    let input = serde_json::json!({"title":"Lean project", "authors":["Research author"], "formalizers":["Lean author"], "source_revision":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "statement":"True", "source_reference":{"kind":"url","locator":"https://example.org/source"},"toolchain":"pinned", "license":"MIT", "solution":"import Target\nimport Helpers", "modules":{"Helpers":"import Mathlib\ntheorem helper : True := True.intro"}});
    let (status, deposit, _) = call(
        &app,
        "POST",
        "/formalizations",
        Some("owner"),
        Some(input.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let path = format!(
        "/formalizations/{}/project",
        deposit["id"].as_str().unwrap()
    );
    assert_eq!(
        call(&app, "GET", &path, Some("stranger"), None).await.0,
        StatusCode::NOT_FOUND
    );
    let (status, project, _) = call(&app, "GET", &path, Some("owner"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(project["modules"], input["modules"]);
    assert_eq!(project["formalizers"], input["formalizers"]);
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(&path)
                .header("x-test-subject", "owner")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        response.headers()[header::CACHE_CONTROL],
        "private, no-store"
    );
    assert_eq!(
        call(
            &app,
            "POST",
            "/formalizations",
            Some("owner"),
            Some(project)
        )
        .await
        .1["id"],
        deposit["id"]
    );
    // Preflight is the Layer 2 service. With no prepared library declared it
    // reports a library import exactly as before.
    let mut importing = input.clone();
    importing["solution"] = serde_json::json!(
        "import Target\nimport D5.S3.Result\ntheorem wishpool_solution : wishpool_target_prop := helper"
    );
    let (status, report, _) = call(
        &app,
        "POST",
        "/formalizations/preflight",
        Some("owner"),
        Some(importing),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        report["errors"],
        serde_json::json!([
            "Solution: missing import D5.S3.Result; include its source module. Custom dependencies are not fetched."
        ])
    );
    assert_eq!(
        call(
            &app,
            "POST",
            "/formalizations/preflight",
            None,
            Some(input.clone())
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    let directory = call(&app, "GET", "/formalizations/opportunities", None, None).await;
    assert_eq!(directory.0, StatusCode::OK);
    assert_eq!(directory.1["items"], serde_json::json!([]));
    assert_eq!(
        call(
            &app,
            "GET",
            "/formalizations/opportunities?status=queued",
            None,
            None
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    // The proof-basis filter is the same Layer 2 projection; unknown values are refused.
    for basis in ["library_declarations", "new_lean"] {
        let filtered = call(
            &app,
            "GET",
            &format!("/formalizations/opportunities?status=verified&basis={basis}"),
            None,
            None,
        )
        .await;
        assert_eq!(filtered.0, StatusCode::OK);
        assert_eq!(filtered.1["items"], serde_json::json!([]));
    }
    assert_eq!(
        call(
            &app,
            "GET",
            "/formalizations/opportunities?basis=equivalent",
            None,
            None
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let (_, spec, _) = call(&app, "GET", "/openapi.json", None, None).await;
    let schemas = &spec["components"]["schemas"];
    assert_eq!(
        schemas["VerificationReceipt"]["properties"]["library_use"]["$ref"],
        "#/components/schemas/LibraryUse"
    );
    assert!(
        !schemas["VerificationReceipt"]["required"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("library_use"))
    );
    assert_eq!(
        schemas["PublicAttempt"]["properties"]["proof_basis"]["$ref"],
        "#/components/schemas/ProofBasis"
    );
    assert_eq!(
        schemas["ProofBasis"]["oneOf"][1]["properties"]["kind"]["const"],
        "new_lean"
    );
    assert!(
        spec["paths"]["/api/v1/formalizations/opportunities"]["get"]["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .any(|parameter| parameter["name"] == "basis")
    );
    // No part of the contract describes the library report as an equivalence.
    for name in ["LibraryUse", "ProofBasis"] {
        let text = schemas[name].to_string().to_lowercase();
        assert!(!text.contains("equivalent"), "{name}");
    }
}

#[tokio::test]
async fn private_review_reports_are_downloadable_only_by_author_and_responses_are_fenced() {
    let app = router();
    let metadata = serde_json::json!({"purpose":"review_only", "review_scope":"Boundary cases", "make_public_after_acceptance":true, "processing_consent":"ai-review-2026-10-11", "ai_disclosure":{"level":"none","statement":"None."}}).to_string();
    let body = multipart(&[
        ("metadata", None, metadata.as_bytes()),
        ("source", Some("paper.tex"), b"source"),
    ]);
    let request = Request::builder()
        .method("POST")
        .uri("/submissions")
        .header("x-test-subject", "author")
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .body(Body::from(body))
        .unwrap();
    let (status, paper, _) = send(&app, request).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(paper["purpose"], "review_only");
    assert_eq!(paper["analysis_visibility"], "private");
    let id = paper["id"].as_str().unwrap();
    let report = call(
        &app,
        "GET",
        &format!("/submissions/{id}/review"),
        Some("author"),
        None,
    )
    .await
    .1;
    assert_eq!(report["schema_version"], 3);
    assert_eq!(report["research"]["obligations"], serde_json::json!([]));
    let research = format!("/submissions/{id}/research");
    assert_eq!(
        call(&app, "GET", &research, Some("author"), None).await.0,
        StatusCode::OK
    );
    assert_eq!(
        call(&app, "GET", &research, Some("outsider"), None).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(&app, "GET", &research, None, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(
            &app,
            "POST",
            &research,
            Some("author"),
            Some(serde_json::json!({"consent":"research-obligation-2026-10-16"}))
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(report["review_scope"], "Boundary cases");
    let path = format!("/submissions/{id}/review.md");
    let request = Request::builder()
        .uri(&path)
        .header("x-test-subject", "author")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::CACHE_CONTROL],
        "private, no-store"
    );
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "text/markdown; charset=utf-8"
    );
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    assert!(
        std::str::from_utf8(&bytes)
            .unwrap()
            .contains("Boundary cases")
    );
    assert_eq!(
        call(&app, "GET", &path, Some("stranger"), None).await.0,
        StatusCode::NOT_FOUND
    );
    let path = format!("/submissions/{id}/review/responses");
    let body = serde_json::json!({"round":1,"concern":0,"version":1,"claims_revision":0,"body":"Please recheck."});
    assert_eq!(
        call(&app, "POST", &path, Some("stranger"), Some(body.clone()))
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(&app, "POST", &path, Some("author"), Some(body))
            .await
            .0,
        StatusCode::CONFLICT
    );
}

#[tokio::test]
async fn knowledge_capability_boundary_is_public_and_never_claims_an_unavailable_checker() {
    let (status, body, _) = call(&router(), "GET", "/knowledge/capabilities", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["source_query_protocol"], "mathesis.artifact-query.v1");
    assert_eq!(body["coverage_certificates"]["supported"], false);
    assert_eq!(
        body["coverage_certificates"]["recognized_protocols"],
        serde_json::json!([])
    );
    assert_eq!(
        body["coverage_certificates"]["ordinary_lean_establishes_coverage"],
        false
    );
    assert_eq!(
        body["coverage_certificates"]["reason_code"],
        "no_admitted_coverage_checker"
    );
}

#[tokio::test]
async fn binding_routes_hide_private_inspections_reject_client_verdicts_and_enforce_revocation() {
    use mathesis_core::ports::Clock;
    use mathesis_core::{
        ids::SubmissionId,
        model::*,
        ports::{RefereeStore, SubmissionStore},
    };
    let stores = Arc::new(MemoryStores::default());
    let app = App::new(
        stores.ports(Arc::new(SystemClock), Arc::new(OneTheorem)),
        Policy::default(),
        BTreeSet::new(),
    );
    let router =
        crate::router(app.clone()).layer(middleware::from_fn_with_state(app.clone(), test_auth));
    let (_, uploaded, _) = upload(&router, "author", b"paper").await;
    let id = SubmissionId::from(uploaded["id"].as_str().unwrap());
    let mut paper = SubmissionStore::get(stores.as_ref(), &id)
        .await
        .unwrap()
        .unwrap();
    paper.status = SubmissionStatus::Accepted {
        record: "WP-2026-0001".into(),
    };
    paper.claims = paper.extracted.clone();
    paper.claims_revision = 1;
    paper.analysis_visibility = Visibility::Public;
    paper.open_to_contributors = true;
    SubmissionStore::replace(stores.as_ref(), &paper, paper.revision)
        .await
        .unwrap();
    let hash = |v: &[u8]| {
        format!(
            "sha256:{}",
            lean_solution_digest(std::str::from_utf8(v).unwrap(), &Default::default())
        )
    };
    let claim = &paper.claims[0];
    let target = BindingTarget {
        subject: CoverageSubject {
            submission: id.clone(),
            version: 1,
            claims_revision: paper.claims_revision,
            round: 1,
            claim: claim.id.clone(),
            source_digest: format!("sha256:{}", paper.current_version().unwrap().archive.sha256),
            claim_digest: hash(&serde_json::to_vec(claim).unwrap()),
        },
        statement: claim.statement.clone(),
        sources: vec![KnowledgeDeclarationRef {
            snapshot: hash(b"snapshot"),
            module_path: "Fixture.lean".into(),
            declaration_name_key: "premise".into(),
            statement_id: hash(b"premise"),
            type_digest: hash(b"type"),
        }],
    };
    let b = BindingBoard {
        id: "board".into(),
        target: target.clone(),
        context: "Explicit public fixture".into(),
        license: BINDING_LICENSE.into(),
        consent: BINDING_SHARING_CONSENT.into(),
        authorized_by: "author".into(),
        authorized_at: SystemClock.now(),
        receipt_ids: vec!["PRIVATE query id".into()],
        events: vec![BindingEvent::Audited {
            audit: BindingAudit {
                request: "fixture".into(),
                contribution: "fixture".into(),
                auditor: "auditor".into(),
                verdict: BindingVerdict::Unclear,
                reason: "PRIVATE manuscript audit".into(),
                evidence: "PRIVATE calculations".into(),
                inspected_sources: vec![],
                evidence_complete: false,
                at: SystemClock.now(),
            },
        }],
    };
    let mut file = RefereeFile::new(id.clone());
    file.binding_boards.push(b);
    RefereeStore::insert(stores.as_ref(), &file).await.unwrap();
    let private = format!("/submissions/{id}/bindings");
    let public = format!("/bindings/{id}/board");
    assert_eq!(
        call(&router, "GET", &private, None, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(&router, "GET", &private, Some("outsider"), None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    let (status, body, _) = call(&router, "GET", &private, Some("author"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.to_string().contains("PRIVATE manuscript"));
    let (status, body, _) = call(&router, "GET", &public, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!body.to_string().contains("PRIVATE"));
    let input = serde_json::json!({"binding":{"premises":target.sources,"relation":"implies","parameters":[],"hypotheses":[],"argument":"Engineering fixture argument","unresolved":[],"source_lineage":[]},"license":BINDING_LICENSE,"consent":BINDING_CONTRIBUTION_CONSENT});
    let mut forged = input.clone();
    forged["verdict"] = serde_json::json!("supported");
    assert_eq!(
        call(
            &router,
            "POST",
            &format!("{public}/contributions"),
            Some("outsider"),
            Some(forged)
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(
            &router,
            "POST",
            &format!("{public}/contributions"),
            Some("author"),
            Some(input.clone())
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            &router,
            "POST",
            &format!("{public}/contributions"),
            Some("outsider"),
            Some(input.clone())
        )
        .await
        .0,
        StatusCode::OK
    );
    let (_, profile, _) = call(&router, "GET", "/binding-contributors/outsider", None, None).await;
    assert_eq!(profile["items"].as_array().unwrap().len(), 1);
    assert_eq!(profile["items"][0]["credited"], false);
    assert_eq!(
        call(
            &router,
            "POST",
            &format!("{private}/board/revoke"),
            Some("outsider"),
            Some(serde_json::json!({"reason":"no authority"}))
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(
            &router,
            "POST",
            &format!("{private}/board/revoke"),
            Some("author"),
            Some(serde_json::json!({"reason":"Author revokes sharing"}))
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        call(&router, "GET", &public, None, None).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(
            &router,
            "POST",
            &format!("{public}/contributions"),
            Some("outsider"),
            Some(input)
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let (_, profile, _) = call(&router, "GET", "/binding-contributors/outsider", None, None).await;
    assert!(profile["items"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn feedback_routes_require_exact_rights_and_never_accept_an_observation_verdict() {
    use mathesis_core::{
        ids::SubmissionId,
        model::*,
        ports::{RecordStore, SubmissionStore},
    };
    let stores = Arc::new(MemoryStores::default());
    let app = App::new(
        stores.ports(Arc::new(SystemClock), Arc::new(OneTheorem)),
        Policy::default(),
        BTreeSet::new(),
    );
    let router =
        crate::router(app.clone()).layer(middleware::from_fn_with_state(app.clone(), test_auth));
    let (_, uploaded, _) = upload(&router, "author", b"paper").await;
    let id = SubmissionId::from(uploaded["id"].as_str().unwrap());
    let mut p = SubmissionStore::get(stores.as_ref(), &id)
        .await
        .unwrap()
        .unwrap();
    p.status = SubmissionStatus::Accepted {
        record: "WP-2026-0001".into(),
    };
    p.analysis_visibility = Visibility::Public;
    p.claims = p.extracted.clone();
    p.claims_revision = 1;
    p.reports.push(StageReport {
        stage: Stage::Escape,
        outcome: Outcome::Pass,
        summary: "PRIVATE summary".into(),
        payload: StagePayload::Escape {
            assessments: vec![EscapeAssessment {
                methodology: None,
                conjecture: None,
                correctness: Some(Correctness::Correct),
                claim: p.claims[0].id.clone(),
                shape: ProofShape::Content,
                witnesses: vec!["Public content witness".into()],
                rationale: "PRIVATE rationale".into(),
                escape_rate: None,
            }],
        },
        evidence: vec![],
        reviewer: ReviewerIdentity::Human {
            person: "fixture-editor".into(),
        },
        claims_revision: 1,
        filed_at: mathesis_core::ports::Clock::now(&SystemClock),
    });
    SubmissionStore::replace(stores.as_ref(), &p, p.revision)
        .await
        .unwrap();
    RecordStore::insert(
        stores.as_ref(),
        &Record {
            kind: p.kind,
            id: "WP-2026-0001".into(),
            publication: None,
            submission: id.clone(),
            title: p.title.clone(),
            authors: p.authors.clone(),
            basis: mathesis_core::policy::AdmissionBasis::EscapeWitness,
            accepted_by: "fixture-editor".into(),
            accepted_at: mathesis_core::ports::Clock::now(&SystemClock),
        },
    )
    .await
    .unwrap();
    let path = format!("/submissions/{id}/feedback");
    let kind =
        serde_json::json!({"kind":"witness_formalization","claim":p.claims[0].id,"witness":0});
    assert_eq!(
        call(&router, "GET", &path, None, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(
            &router,
            "POST",
            &format!("{path}/preview"),
            Some("outsider"),
            Some(kind.clone())
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let (status, preview, _) = call(
        &router,
        "POST",
        &format!("{path}/preview"),
        Some("author"),
        Some(kind.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!preview.to_string().contains("PRIVATE"));
    let (status,v,_)=call(&router,"POST",&path,Some("author"),Some(serde_json::json!({"kind":kind,"preview_digest":preview["digest"],"preparation_consent":FEEDBACK_PREPARATION_CONSENT}))).await;
    assert_eq!(status, StatusCode::OK);
    let key = v["proposal"]["id"].as_str().unwrap();
    let item = format!("{path}/{key}");
    assert_eq!(
        call(&router, "GET", &item, Some("outsider"), None).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(
            &router,
            "POST",
            &format!("{item}/export"),
            Some("author"),
            None
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    let grant = serde_json::json!({"digest":preview["digest"],"license":FEEDBACK_LICENSE,"consent":FEEDBACK_EXPORT_CONSENT,"rights_asserted":true});
    assert_eq!(
        call(
            &router,
            "POST",
            &format!("{item}/authorize"),
            Some("author"),
            Some(grant)
        )
        .await
        .0,
        StatusCode::OK
    );
    let (status, export, _) = call(
        &router,
        "POST",
        &format!("{item}/export"),
        Some("author"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(export["payload"], preview["payload"]);
    assert!(!export.to_string().contains("PRIVATE"));
    assert_eq!(call(&router,"POST",&format!("{item}/readback"),Some("author"),Some(serde_json::json!({"pull_request":9,"index_revision":format!("sha256:{}","a".repeat(64)),"declarations":[],"observation_key":"x","merged":true}))).await.0,StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        call(
            &router,
            "POST",
            &format!("{item}/observed"),
            Some("author"),
            Some(serde_json::json!({"accepted":true}))
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(
            &router,
            "POST",
            &format!("{item}/revoke"),
            Some("author"),
            Some(serde_json::json!({"reason":"Stop new exports"}))
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        call(
            &router,
            "POST",
            &format!("{item}/export"),
            Some("author"),
            None
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
}

#[tokio::test]
async fn manuscript_delivery_http_resumes_and_confirms_only_its_source() {
    let router = router();
    let metadata=serde_json::json!({"schema":"mathesis.manuscript-delivery.v1","producer":"paper","work_id":"note-a","version":"1",
        "paper":{"kind":"note","purpose":"review_only","title":"A note","authors":[{"name":"A. Author"}],"processing_consent":"ai-review-2026-10-11","ai_disclosure":{"level":"assisted","statement":"Proofreading."}},
        "origin":{"problem_ids":["problem-a"],"source_url":"https://example.org/note","license":"CC-BY-4.0"}}).to_string();
    let body = multipart(&[
        ("metadata", None, metadata.as_bytes()),
        ("source", Some("note.tex"), b"source"),
    ]);
    let request = || {
        Request::builder()
            .method("POST")
            .uri("/manuscript-deliveries")
            .header("x-test-subject", "author")
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(Body::from(body.clone()))
            .unwrap()
    };
    let (status, receipt, _) = send(&router, request()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(receipt["next_action"], "confirm_claims");
    let (_, again, _) = send(&router, request()).await;
    assert_eq!(again["submission"], receipt["submission"]);
    let id = receipt["submission"].as_str().unwrap();
    assert_eq!(
        call(
            &router,
            "GET",
            &format!("/submissions/{id}/delivery"),
            Some("stranger"),
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let claims=receipt["extracted"].as_array().unwrap().iter().map(|c|serde_json::json!({"id":c["id"],"kind":c["kind"],"role":c["role"],"excluded":false,"depends_on":[]})).collect::<Vec<_>>();
    let mut confirm = serde_json::json!({"version":1,"source_sha256":"wrong-source","expected_claims_revision":0,"claims":claims});
    let path = format!("/submissions/{id}/delivery-confirmation");
    assert_eq!(
        call(
            &router,
            "POST",
            &path,
            Some("author"),
            Some(confirm.clone())
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    confirm["source_sha256"] = receipt["source_sha256"].clone();
    let (status, confirmed, _) = call(
        &router,
        "POST",
        &path,
        Some("author"),
        Some(confirm.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(confirmed["status"], "in_review");
    assert!(confirmed["publication"].is_null());
    let (_, again, _) = call(&router, "POST", &path, Some("author"), Some(confirm)).await;
    assert_eq!(
        again["confirmed_claims_revision"],
        confirmed["confirmed_claims_revision"]
    );
    let (_, found, _) = call(
        &router,
        "GET",
        "/manuscript-deliveries?producer=paper&work_id=note-a&purpose=review_only",
        Some("author"),
        None,
    )
    .await;
    assert_eq!(found["submission"], receipt["submission"]);
}

#[tokio::test]
async fn manuscript_json_transport_preserves_binary_source_bytes() {
    use base64::Engine;
    let router = router();
    let source = b"\x00\xffPK\x80binary source\n";
    let mut body = serde_json::json!({"metadata":{"schema":"mathesis.manuscript-delivery.v1","producer":"paper","work_id":"binary-note","version":"1","paper":{"kind":"note","title":"A note","authors":[{"name":"Author"}],"processing_consent":"ai-review-2026-10-11","ai_disclosure":{"level":"assisted","statement":"Proofreading."}},"origin":{"problem_ids":["problem-a"],"source_url":"https://example.org/note","license":"CC-BY-4.0"}},"filename":"note.zip","source_base64":base64::engine::general_purpose::STANDARD.encode(source)});
    let (status, receipt, _) = call(
        &router,
        "POST",
        "/manuscript-deliveries",
        Some("author"),
        Some(body.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let id = receipt["submission"].as_str().unwrap();
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/submissions/{id}/files/source?version=1"))
                .header("x-test-subject", "author")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        &axum::body::to_bytes(response.into_body(), 1024)
            .await
            .unwrap()[..],
        source
    );
    body["source_base64"] = serde_json::json!("invalid base64");
    assert_eq!(
        call(
            &router,
            "POST",
            "/manuscript-deliveries",
            Some("author"),
            Some(body)
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
}

#[tokio::test]
async fn research_graph_is_public_bounded_and_private_focus_is_not_found() {
    let router = router();
    let (status, json, _) = call(&router, "GET", "/research-graph", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["nodes"], serde_json::json!([]));
    assert_eq!(json["edges"], serde_json::json!([]));
    assert!(json["scope"].as_str().unwrap().contains("not exhaustive"));
    let (status, _, _) = call(
        &router,
        "GET",
        "/research-graph?focus=paper%3AWP-2026-0001",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = call(
        &router,
        "GET",
        "/research-graph?focus=unsupported%3Aname",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let response = router
        .oneshot(
            Request::builder()
                .uri("/research-graph")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
}

#[tokio::test]
async fn agent_schema_advertises_methodology_intake_and_versioned_publication() {
    let (_, spec, _) = call(&router(), "GET", "/openapi.json", None, None).await;
    let schemas = &spec["components"]["schemas"];
    assert!(
        schemas["PrepareSubmission"]["properties"]["kind"]["enum"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("methodology"))
    );
    assert_eq!(
        schemas["PublicCollectedPaper"]["properties"]["versions"]["items"]["$ref"],
        "#/components/schemas/PublicCollectedVersion"
    );
}

#[tokio::test]
async fn public_proof_work_contract_has_no_client_success_route_and_hides_missing_endpoints() {
    let router = router();
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/papers/missing/statements/C1/contributions")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let (_, spec, _) = call(&router, "GET", "/openapi.json", None, None).await;
    for suffix in ["work", "contributions", "reuse", "uses"] {
        let path = format!("/api/v1/papers/{{record}}/statements/{{claim}}/{suffix}");
        assert!(spec["paths"][&path].is_object());
    }
    assert_eq!(
        spec["components"]["schemas"]["FormalizationControl"]["properties"]["total_generations"]["maximum"],
        20
    );
    assert_eq!(
        spec["components"]["schemas"]["NewIntermediate"]["additionalProperties"],
        false
    );
    assert!(spec["components"]["schemas"]["NewIntermediate"]["properties"]["receipt"].is_null());
    for path in [
        "/papers/missing/statements/C1/work",
        "/papers/missing/statements/C1/contributions",
        "/papers/missing/statements/C1/uses",
        "/contributions/missing/bundle",
    ] {
        assert_eq!(
            call(&router, "GET", path, None, None).await.0,
            StatusCode::NOT_FOUND
        );
    }
    for (method, suffix) in [
        ("PUT", "work"),
        ("POST", "contributions"),
        ("POST", "reuse"),
    ] {
        let path = format!("/papers/missing/statements/C1/{suffix}");
        assert_eq!(
            call(&router, method, &path, None, Some(serde_json::json!({})))
                .await
                .0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            call(
                &router,
                method,
                &path,
                Some("solver"),
                Some(serde_json::json!({"receipt":{"verdict":"proved"}}))
            )
            .await
            .0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
}

#[tokio::test]
async fn collected_archive_enrichment_requires_authentication_and_an_explicit_version() {
    let router = router();
    let body = serde_json::json!({"doi":"10.5281/zenodo.123","pdf_sha256":"a".repeat(64),"source_sha256":"b".repeat(64)});
    let (status, _, _) = call(
        &router,
        "POST",
        "/collected-papers/a-note/archive?version=1",
        None,
        Some(body.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = call(
        &router,
        "POST",
        "/collected-papers/a-note/archive",
        Some("reader"),
        Some(body.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _, _) = call(
        &router,
        "POST",
        "/collected-papers/a-note/archive?version=1",
        Some("reader"),
        Some(body),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

struct ResolutionFixture;
#[async_trait::async_trait]
impl mathesis_core::app::resolution::ResolutionSource for ResolutionFixture {
    async fn problem(&self, id: &str) -> mathesis_core::CoreResult<serde_json::Value> {
        use serde_json::json;
        let repo = format!("https://github.com/lean4human/{id}");
        Ok(
            json!({"problemId":id,"status":"proved","repository":{"url":repo},
                "tags":[{"category":"form","key":"conjecture"}],
                "target":{"digest":"a".repeat(64),"proofPath":"lean/Solution.lean"},
                "acceptedSolution":{"mergeSha":"c".repeat(40),"githubId":"10","pullRequestNumber":"1"},
                "inscription":{"author":{"githubId":"10"},"commitUrl":format!("{repo}/commit/{}","b".repeat(40)),
                    "verifiedAt":"2026-12-20T01:00:00Z","verdict":"proved","proofSha":"b".repeat(40),
                    "pullRequestNumber":"1","runId":"123","runAttempt":1}}),
        )
    }
}

#[tokio::test]
async fn catalog_resolution_http_exposes_only_the_applicable_archive_path() {
    use mathesis_core::model::{ArchiveCitation, BlobRef};
    use serde_json::json;
    struct Published;
    #[async_trait::async_trait]
    impl mathesis_core::ports::ArchiveRegistry for Published {
        async fn verify(
            &self,
            doi: &str,
            _: &BlobRef,
            _: &BlobRef,
        ) -> mathesis_core::CoreResult<ArchiveCitation> {
            assert_eq!(doi, "10.5281/zenodo.51");
            Ok(ArchiveCitation {
                doi: doi.into(),
                concept_doi: None,
            })
        }
    }
    let stores = Arc::new(MemoryStores::default());
    let mut ports = stores.ports(Arc::new(SystemClock), Arc::new(OneTheorem));
    ports.resolution_source = Some(Arc::new(ResolutionFixture));
    ports.archives = Arc::new(Published);
    let app = App::new(ports, Policy::default(), BTreeSet::new());
    let router = crate::router(app.clone());
    for (problem, joint) in [("L4H-Solo", false), ("L4H-Team", true)] {
        let mut row = json!({
            "problem":problem,"proof_sha":"b".repeat(40),"merge_sha":"c".repeat(40),
            "target_sha256":"a".repeat(64),"solver":"10",
            "title":"An example","abstract":"An example note","authors":[{"name":"Sample Author"}],
            "writing_credit":{"github_id":22,"login":"writer","agent":"Example Agent","issue":42,"commit":"d".repeat(40)},
            "authorship":{"track":"individual","platform":"Lean4Human","project":"The Omega Institute","company":"ChronoAI Pte. Ltd.",
                "contributions":["The first author cited the earlier bound, developed an alternative proof, reviewed the argument, approved this edition and takes responsibility for that proof."],
                "corresponding_author":0,"ai_use":"Example Agent checked the author's proof in Lean and edited the exposition.","authors_approved":true},
            "license":"CC-BY-4.0","authorize_publication":true,"authorize_zenodo":joint,"checked_proof":true,"checked_render":true,
            "pdf_sha256":"ab6c67525cb3c15f71bed0438abfcf1370a624c4681040f404f534fb43e4e371",
            "source_sha256":"f00b7b51a5898bc58816f335115a28cc3bb1ef28dee51d0513517182fe30b686"
        });
        if joint {
            row["authors"].as_array_mut().unwrap().push(json!({
                "name":"The Omega Institute","affiliation":"A project of ChronoAI Pte. Ltd., Singapore"
            }));
            row["authorship"]["track"] = json!("joint");
            row["authorship"]["company_approval"] = json!("e".repeat(40));
            row["authorship"]["contributions"]
                .as_array_mut()
                .unwrap()
                .push(json!("K. Lee proved and answers for the lemma."));
        } else {
            row["authorship"]["archive_doi"] = json!("10.5281/zenodo.51");
        }
        let receipt = app
            .import_catalog_note(
                serde_json::from_value(row.clone()).unwrap(),
                b"%PDF-reviewed".to_vec(),
                b"PK\x03\x04reviewed".to_vec(),
            )
            .await
            .unwrap();
        let path = format!("/collected-papers/{}?version=1", receipt.work_id);
        let (status, article, _) = call(&router, "GET", &path, None, None).await;
        assert_eq!(status, StatusCode::OK);
        let (_, list, _) = call(&router, "GET", "/collected-papers", None, None).await;
        let item = list["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == receipt.work_id)
            .unwrap();
        for public in [&article, item] {
            assert_eq!(public["authorship"], row["authorship"]);
            assert_eq!(public["writing_credit"], row["writing_credit"]);
            assert!(public.get("review").is_none());
            if joint {
                assert_eq!(
                    public["resolution_archive"]["marker"],
                    "lean4human-zenodo-v1"
                );
                assert!(public.get("archive").is_none());
            } else {
                assert_eq!(public["archive"]["doi"], row["authorship"]["archive_doi"]);
                assert!(public.get("resolution_archive").is_none());
            }
        }
    }
}

#[tokio::test]
async fn resolution_paper_http_collects_once_without_exposing_the_grant() {
    use serde_json::json;
    let stores = Arc::new(MemoryStores::default());
    let mut ports = stores.ports(Arc::new(SystemClock), Arc::new(OneTheorem));
    ports.resolution_source = Some(Arc::new(ResolutionFixture));
    let app = App::with_internal_accounts(
        ports,
        Policy::default(),
        BTreeSet::new(),
        20,
        BTreeSet::from(["publisher".into()]),
    );
    let router = crate::router(app.clone()).layer(middleware::from_fn_with_state(app, test_auth));
    let candidate = "/lean4human-papers/L4H-Test/candidate";
    assert_eq!(
        call(&router, "GET", candidate, Some("writer"), None)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    let (status, info, _) = call(&router, "GET", candidate, Some("publisher"), None).await;
    assert_eq!(status, StatusCode::OK);
    // An independent internal producer uses the same multipart contract as Outreach.
    let (_, direct, _) = call(
        &router,
        "GET",
        "/lean4human-papers/L4H-Direct/candidate",
        Some("publisher"),
        None,
    )
    .await;
    let metadata = json!({
        "schema":"mathesis.pre-reviewed-delivery.v1", "producer":"lean4human-paper",
        "work_id":direct["work_id"],"version":1,"previous_version":null,"authorize_publication":true,
        "paper":{"kind":"note","title":"A direct note","abstract":"A verified result.",
            "license":"CC-BY-4.0","authors":[{"name":"Sample author"},{"name":"The Omega Institute"}],
            "problems":[{"name":"L4H-Direct","source":{"kind":"url","locator":"https://lean4human.org/api/v1/problems/L4H-Direct"}}],
            "lean":{"url":format!("https://github.com/lean4human/L4H-Direct/blob/{}/lean/Solution.lean","b".repeat(40)),
                "revision":direct["resolution"]["proof_sha"]}},
        "review":{"verdict":"INTERNAL_EDITORIAL",
            "pdf_sha256":"ab6c67525cb3c15f71bed0438abfcf1370a624c4681040f404f534fb43e4e371",
            "source_sha256":"f00b7b51a5898bc58816f335115a28cc3bb1ef28dee51d0513517182fe30b686",
            "record":{"resolution_sha256":direct["resolution_sha256"],"checked_proof":true,"checked_render":true}}
    });
    let mut stale = metadata.clone();
    stale["review"]["record"]["resolution_sha256"] = info["resolution_sha256"].clone();
    let mut wrong_id = metadata.clone();
    wrong_id["work_id"] = info["work_id"].clone();
    let mut changed = metadata.clone();
    changed["paper"]["title"] = json!("Replacement");
    let mut impostor = metadata.clone();
    impostor["review"]["record"]["authorship"] =
        json!({"track":"joint","company_approval":"e".repeat(40)});
    impostor["review"]["record"]["zenodo_consent"] = json!("unauthorized");
    let mut staged = metadata.clone();
    staged["review"]["record"]["staging"] =
        json!({"repository_id":"900001","paper_commit":"f".repeat(40),"tex_sha256":"7".repeat(64)});
    staged["review"]["record"]["zenodo_consent"] = json!("unauthorized");
    let mut successor = metadata.clone();
    successor["version"] = json!(2);
    successor["previous_version"] = json!(1);
    for (subject, payload, status) in [
        ("writer", &metadata, StatusCode::FORBIDDEN),
        ("publisher", &impostor, StatusCode::UNPROCESSABLE_ENTITY),
        ("publisher", &staged, StatusCode::UNPROCESSABLE_ENTITY),
        ("publisher", &stale, StatusCode::CONFLICT),
        ("publisher", &wrong_id, StatusCode::UNPROCESSABLE_ENTITY),
        ("publisher", &metadata, StatusCode::OK),
        ("publisher", &metadata, StatusCode::OK),
        ("publisher", &changed, StatusCode::CONFLICT),
        ("publisher", &successor, StatusCode::UNPROCESSABLE_ENTITY),
    ] {
        let req = Request::builder()
            .method("POST")
            .uri("/pre-reviewed-deliveries")
            .header("x-test-subject", subject)
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(Body::from(multipart(&[
                ("metadata", None, payload.to_string().as_bytes()),
                ("pdf", Some("paper.pdf"), b"%PDF-reviewed"),
                ("source", Some("source.zip"), b"PK\x03\x04reviewed"),
            ])))
            .unwrap();
        let (got, receipt, _) = send(&router, req).await;
        assert_eq!(got, status, "{receipt:?}");
        if got.is_success() {
            assert_eq!(receipt["status"], "collected");
            assert_eq!(receipt["work_id"], direct["work_id"]);
            assert_eq!(receipt["version"], 1);
        }
    }
    let approvals: Vec<_> = ["11", "12", "13"]
        .into_iter()
        .map(|id| {
            json!({"github_id":id,
        "resolution_sha256":info["resolution_sha256"],"receipt":format!("private-{id}")})
        })
        .collect();
    let grant = json!({"resolution":info["resolution"],"closed":true,"formally_verified":true,
        "closure_receipt":"closure","publication_consent":"private-grant","authorize_publication":true,
        "zenodo_consent":"private-archive",
        "writers":["writer"],"approvals":approvals,"authors":[{"name":"Sample author"},{"name":"The Omega Institute"}]});
    let (status, row, _) = call(
        &router,
        "POST",
        "/lean4human-papers/grant",
        Some("publisher"),
        Some(grant),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{row}");
    let next = "/lean4human-papers/next";
    assert_eq!(
        call(&router, "GET", next, None, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert!(
        call(&router, "GET", next, Some("reader"), None)
            .await
            .1
            .is_null()
    );
    let available = json!({"work_id":info["work_id"],"problem":"L4H-Test","resume":false});
    for _ in 0..2 {
        assert_eq!(
            call(&router, "GET", next, Some("writer"), None).await.1,
            available
        );
    }
    let (status, brief, _) = call(
        &router,
        "POST",
        "/lean4human-papers/claim",
        Some("writer"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(brief["work_id"], info["work_id"]);
    assert_eq!(
        call(&router, "GET", next, Some("writer"), None).await.1["resume"],
        true
    );
    assert!(!brief.to_string().contains("private-"));
    let metadata =
        json!({"title":"A result","abstract":"An example note.","authors":brief["authors"],
        "revision":brief["revision"],"resolution_sha256":brief["resolution_sha256"],
        "template_sha256":brief["template_sha256"],"checked_proof":true,"checked_render":true,
        "pdf_sha256":"ab6c67525cb3c15f71bed0438abfcf1370a624c4681040f404f534fb43e4e371",
        "source_sha256":"f00b7b51a5898bc58816f335115a28cc3bb1ef28dee51d0513517182fe30b686"})
        .to_string();
    for _ in 0..2 {
        let req = Request::builder()
            .method("POST")
            .uri("/lean4human-papers/L4H-Test/deliver")
            .header("x-test-subject", "writer")
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(Body::from(multipart(&[
                ("metadata", None, metadata.as_bytes()),
                ("pdf", Some("paper.pdf"), b"%PDF-reviewed"),
                ("source", Some("source.zip"), b"PK\x03\x04reviewed"),
            ])))
            .unwrap();
        assert_eq!(send(&router, req).await.0, StatusCode::OK);
    }
    let path = format!(
        "/collected-papers/{}?version=1",
        info["work_id"].as_str().unwrap()
    );
    let (status, article, _) = call(&router, "GET", &path, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(article.to_string().contains("The Omega Institute"));
    assert!(
        call(&router, "GET", next, Some("writer"), None)
            .await
            .1
            .is_null()
    );
    assert_eq!(
        article["resolution_archive"],
        json!({"marker":"lean4human-zenodo-v1","version":1,
        "pdf_sha256":article["pdf"]["sha256"],"source_sha256":article["source"]["sha256"],
        "authorized_at":article["published_on"]})
    );
    let (_, list, _) = call(&router, "GET", "/collected-papers?limit=100", None, None).await;
    assert_eq!(
        list["items"][0]["resolution_archive"],
        article["resolution_archive"]
    );
    assert!(!article.to_string().contains("private-"));
}

#[tokio::test]
async fn collected_work_links_its_named_problem_to_the_documented_problem_page() {
    let stores = Arc::new(MemoryStores::default());
    let app = App::with_internal_accounts(
        stores.ports(Arc::new(SystemClock), Arc::new(OneTheorem)),
        Policy::default(),
        BTreeSet::new(),
        20,
        BTreeSet::from(["publisher".into()]),
    );
    let router = crate::router(app.clone()).layer(middleware::from_fn_with_state(app, test_auth));
    // SHA-256 of the two fixed fixture files below.
    let metadata = serde_json::json!({
        "schema":"mathesis.pre-reviewed-delivery.v1", "producer":"outreach", "work_id":"a-note",
        "version":1, "previous_version":null, "authorize_publication":true,
        "paper":{"title":"A note", "abstract":"A bound on gaps", "authors":[{"name":"Original Author"}],
            "license":"CC-BY-4.0",
            "problems":[{"name":"A poser's conjecture in OEIS A123456","source":{"kind":"oeis","locator":"A123456"}}]},
        "review":{"verdict":"PASS",
            "pdf_sha256":"ab6c67525cb3c15f71bed0438abfcf1370a624c4681040f404f534fb43e4e371",
            "source_sha256":"f00b7b51a5898bc58816f335115a28cc3bb1ef28dee51d0513517182fe30b686",
            "record":{"checked":true}}
    })
    .to_string();
    let request = Request::builder()
        .method("POST")
        .uri("/pre-reviewed-deliveries")
        .header("x-test-subject", "publisher")
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .body(Body::from(multipart(&[
            ("metadata", None, metadata.as_bytes()),
            ("pdf", Some("note.pdf"), b"%PDF-reviewed"),
            ("source", Some("source.zip"), b"PK\x03\x04reviewed"),
        ])))
        .unwrap();
    assert_eq!(send(&router, request).await.0, StatusCode::OK);

    let (status, paper, _) = call(&router, "GET", "/collected-papers/a-note", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(paper["problem_links"].as_array().unwrap().len(), 1);
    let path = "/collected-papers/a-note/versions/1/plain-language";
    let input = serde_json::json!({
        "text": {"en": "A guide to gaps.", "zh": "间隔问题导读。"},
        "source_sha256": paper["source"]["sha256"], "generator": "local model"
    });
    for (subject, expected) in [
        (None, StatusCode::UNAUTHORIZED),
        (Some("reader"), StatusCode::FORBIDDEN),
        (Some("publisher"), StatusCode::OK),
    ] {
        let (status, response, _) = call(&router, "PUT", path, subject, Some(input.clone())).await;
        assert_eq!(status, expected);
        if status == StatusCode::OK {
            assert_eq!(response["plain_language"], input["text"]);
            assert!(response.get("generator").is_none());
        }
    }
    let (_, spec, _) = call(&router, "GET", "/openapi.json", None, None).await;
    assert_eq!(
        spec["paths"]["/api/v1/collected-papers/{work}/versions/{version}/plain-language"]["put"]["operationId"],
        "record_collected_explanation"
    );
    let id = paper["problem_links"][0]["id"].as_str().unwrap();
    assert_eq!(
        paper["problem_links"][0]["title"],
        paper["problems"][0]["name"]
    );
    let (_, listing, _) = call(&router, "GET", "/research-problems", None, None).await;
    assert_eq!(listing["items"][0]["id"], id);
    assert_eq!(listing["items"][0]["notes"], 1);
    let (status, problem, _) = call(
        &router,
        "GET",
        &format!("/research-problems/{id}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        problem["summary"]["source"],
        serde_json::json!({"kind":"oeis","locator":"A123456"})
    );
    assert_eq!(problem["notes"], serde_json::json!([]));
    let note = &problem["collected_notes"][0];
    assert_eq!(note["work"], "a-note");
    assert_eq!(note["version"], 1);
    assert_eq!(note["public_path"], "/papers/a-note?version=1");

    // Every returned field is declared by the closed OpenAPI schemas.
    let (_, spec, _) = call(&router, "GET", "/openapi.json", None, None).await;
    for (schema, value) in [
        ("ResearchProblemSummary", &listing["items"][0]),
        ("ResearchProblem", &problem),
        ("CollectedProblemNote", note),
    ] {
        let schema = &spec["components"]["schemas"][schema];
        assert_eq!(schema["additionalProperties"], false);
        for key in value.as_object().unwrap().keys() {
            assert!(schema["properties"][key].is_object(), "undeclared {key}");
        }
        for key in schema["required"].as_array().unwrap() {
            assert!(!value[key.as_str().unwrap()].is_null() || key == "next_before");
        }
    }
}

#[tokio::test]
async fn author_queries_in_either_written_form_return_the_same_works_under_one_public_name() {
    use mathesis_core::{
        ids::{RecordId, SubmissionId},
        model::*,
        ports::{RecordStore, SubmissionStore},
    };
    let stores = Arc::new(MemoryStores::default());
    let app = App::with_internal_accounts(
        stores.ports(Arc::new(SystemClock), Arc::new(OneTheorem)),
        Policy::default(),
        BTreeSet::new(),
        20,
        BTreeSet::from(["publisher".into()]),
    );
    let router =
        crate::router(app.clone()).layer(middleware::from_fn_with_state(app.clone(), test_auth));
    let named = |names: &[&str]| -> serde_json::Value {
        names
            .iter()
            .map(|name| serde_json::json!({ "name": name }))
            .collect()
    };
    let works = [
        vec!["Ma, Haobo", "Zhang, Wenlin"],
        vec!["Haobo Ma", "Wenlin Zhang"],
        vec!["Smith, John, Jr."],
        vec!["张文林"],
    ];
    // Ordinary accepted papers, and collected works delivered by a trusted producer.
    for (n, names) in works.iter().enumerate() {
        let (_, uploaded, _) = upload(&router, "author", b"paper").await;
        let id = SubmissionId::from(uploaded["id"].as_str().unwrap());
        let mut p = SubmissionStore::get(stores.as_ref(), &id)
            .await
            .unwrap()
            .unwrap();
        let record = RecordId::format(2026, n as u64 + 1);
        p.status = SubmissionStatus::Accepted {
            record: record.clone(),
        };
        p.analysis_visibility = Visibility::Public;
        p.authors = serde_json::from_value(named(names)).unwrap();
        SubmissionStore::replace(stores.as_ref(), &p, p.revision)
            .await
            .unwrap();
        RecordStore::insert(
            stores.as_ref(),
            &Record {
                kind: p.kind,
                id: record,
                publication: None,
                submission: id,
                title: p.title.clone(),
                authors: p.authors.clone(),
                basis: mathesis_core::policy::AdmissionBasis::EscapeWitness,
                accepted_by: "fixture-editor".into(),
                accepted_at: mathesis_core::ports::Clock::now(&SystemClock),
            },
        )
        .await
        .unwrap();
        let metadata = serde_json::json!({
            "schema": "mathesis.pre-reviewed-delivery.v1", "producer": "publisher",
            "work_id": format!("note-{}", n + 1), "version": 1, "previous_version": null,
            "authorize_publication": true,
            "paper": {"title": "A note", "abstract": "A bound on gaps", "authors": named(names), "license": "CC-BY-4.0"},
            "review": {"verdict": "PASS",
                "pdf_sha256": "ab6c67525cb3c15f71bed0438abfcf1370a624c4681040f404f534fb43e4e371",
                "source_sha256": "f00b7b51a5898bc58816f335115a28cc3bb1ef28dee51d0513517182fe30b686",
                "record": {"checked": true}}
        })
        .to_string();
        let request = Request::builder()
            .method("POST")
            .uri("/pre-reviewed-deliveries")
            .header("x-test-subject", "publisher")
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(Body::from(multipart(&[
                ("metadata", None, metadata.as_bytes()),
                ("pdf", Some("note.pdf"), b"%PDF-reviewed"),
                ("source", Some("source.zip"), b"PK\x03\x04reviewed"),
            ])))
            .unwrap();
        let (status, receipt, _) = send(&router, request).await;
        assert_eq!(status, StatusCode::OK, "{receipt}");
    }
    let found = async |path: &str, author: &str| {
        let author: String = author
            .bytes()
            .map(|b| {
                if b.is_ascii_alphanumeric() {
                    (b as char).to_string()
                } else {
                    format!("%{b:02X}")
                }
            })
            .collect();
        let (status, page, _) = call(
            &router,
            "GET",
            &format!("{path}?author={author}"),
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{page}");
        let mut items = page["items"].as_array().unwrap().clone();
        items.sort_by_key(|item| {
            item.get("record")
                .or(item.get("id"))
                .and_then(|v| v.as_str())
                .unwrap()
                .to_owned()
        });
        items
    };
    let names = |item: &serde_json::Value| -> Vec<String> {
        item["authors"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["name"].as_str().unwrap().to_owned())
            .collect()
    };
    for (path, key, first, second, suffix, cjk) in [
        (
            "/papers",
            "record",
            "WP-2026-0001",
            "WP-2026-0002",
            "WP-2026-0003",
            "WP-2026-0004",
        ),
        (
            "/collected-papers",
            "id",
            "note-1",
            "note-2",
            "note-3",
            "note-4",
        ),
    ] {
        let both = found(path, "Haobo Ma").await;
        assert_eq!(both.len(), 2, "{path}");
        assert_eq!(
            (&both[0][key], &both[1][key]),
            (&first.into(), &second.into())
        );
        for query in ["Ma, Haobo", "haobo ma", "Zhang, Wenlin", "Wenlin Zhang"] {
            assert_eq!(found(path, query).await, both, "{path} {query}");
        }
        // One written form for readers, whichever form was stored.
        for item in &both {
            assert_eq!(names(item), ["Haobo Ma", "Wenlin Zhang"], "{path}");
        }
        // Other names are neither reordered nor merged.
        assert!(found(path, "John Smith").await.is_empty(), "{path}");
        let stored = found(path, "Smith, John").await;
        assert_eq!(stored.len(), 1, "{path}");
        assert_eq!(stored[0][key], suffix);
        assert_eq!(names(&stored[0]), ["Smith, John, Jr."]);
        let stored = found(path, "文林").await;
        assert_eq!(stored.len(), 1, "{path}");
        assert_eq!(stored[0][key], cjk);
        assert_eq!(names(&stored[0]), ["张文林"]);
        assert!(found(path, "Ma Haobo").await.is_empty(), "{path}");
        assert!(found(path, ".*").await.is_empty(), "{path}");
    }
    let (_, paper, _) = call(&router, "GET", "/papers/WP-2026-0001", None, None).await;
    assert_eq!(names(&paper["summary"]), ["Haobo Ma", "Wenlin Zhang"]);
    let (_, note, _) = call(&router, "GET", "/collected-papers/note-1", None, None).await;
    assert_eq!(names(&note), ["Haobo Ma", "Wenlin Zhang"]);
    // The free-text query takes a name in either written form as well.
    for q in ["Haobo%20Ma", "Ma%2C%20Haobo"] {
        let (_, page, _) = call(
            &router,
            "GET",
            &format!("/collected-papers?q={q}"),
            None,
            None,
        )
        .await;
        let mut ids: Vec<_> = page["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["id"].as_str().unwrap().to_owned())
            .collect();
        ids.sort();
        assert_eq!(ids, ["note-1", "note-2"], "{q}");
    }
    // Scholar metadata carries the same names as the reader.
    let landing = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/papers/WP-2026-0001/landing.html")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(landing.status(), StatusCode::OK);
    let html = String::from_utf8(
        axum::body::to_bytes(landing.into_body(), 1 << 20)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(html.contains(
        "<meta name=\"citation_author\" content=\"Haobo Ma\"><meta name=\"citation_author\" content=\"Wenlin Zhang\">"
    ));
    assert!(html.contains("<p class=\"authors\">Haobo Ma, Wenlin Zhang</p>"));
    assert!(!html.contains("Ma, Haobo"));
    // Stored publication inputs and deliveries keep the names as delivered.
    let stored = RecordStore::get(stores.as_ref(), &RecordId::format(2026, 1))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.authors[0].name, "Ma, Haobo");
    let delivered =
        mathesis_core::ports::CollectedPaperStore::get(stores.as_ref(), "note-1", Some(1))
            .await
            .unwrap()
            .unwrap();
    assert_eq!(delivered.delivery.paper.authors[0].name, "Ma, Haobo");
}

#[tokio::test]
async fn curated_problem_intake_is_operator_only_and_its_entry_matches_the_documented_schemas() {
    let stores = Arc::new(MemoryStores::default());
    let app = App::with_internal_accounts(
        stores.ports(Arc::new(SystemClock), Arc::new(OneTheorem)),
        Policy::default(),
        BTreeSet::new(),
        20,
        BTreeSet::from(["curator".into()]),
    );
    let router = crate::router(app.clone()).layer(middleware::from_fn_with_state(app, test_auth));
    let envelope = serde_json::json!({
        "schema":"mathesis.collected-problem.v1", "producer":"outreach",
        "problem_id":"gap-question", "version":1, "previous_version":null,
        "authorize_publication":true,
        "problem":{"name":"The gap question in OEIS A123456",
            "statement":"Is every gap at most $2$?",
            "background":"Asked after a computation up to $10^6$.",
            "posers":[{"name":"A. Poser","profile_url":"https://example.org/~poser"}],
            "source":{"kind":"oeis","locator":"A123456","year":2024}, "status":"open",
            "status_evidence":[{"url":"https://oeis.org/A123456","checked_on":"2026-11-10",
                "observed":"The comment is marked as a conjecture."}],
            "msc":["11B05"], "directions":["gap-bounds"],
            "source_license":"CC BY-SA 4.0", "license":"CC-BY-SA-4.0"}
    });
    // The collection channel's refusals: no caller, then no operator trust.
    let (status, _, _) = call(
        &router,
        "POST",
        "/collected-problems",
        None,
        Some(envelope.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, refusal, _) = call(
        &router,
        "POST",
        "/collected-problems",
        Some("reader"),
        Some(envelope.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(
        refusal["detail"],
        "forbidden: trusted collection operator required"
    );
    // A settlement cannot be asserted at intake, and unknown fields are refused.
    for (pointer, key, value) in [
        ("/problem", "status", "settled"),
        ("/problem", "audit", "passed"),
        ("", "review", "PASS"),
    ] {
        let mut changed = envelope.clone();
        changed.pointer_mut(pointer).unwrap()[key] = value.into();
        let (status, _, _) = call(
            &router,
            "POST",
            "/collected-problems",
            Some("curator"),
            Some(changed),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{key}");
    }
    let (_, empty, _) = call(&router, "GET", "/research-problems", None, None).await;
    assert_eq!(empty["items"], serde_json::json!([]));

    let (status, receipt, _) = call(
        &router,
        "POST",
        "/collected-problems",
        Some("curator"),
        Some(envelope.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(receipt["schema"], "mathesis.collected-problem-receipt.v1");
    assert_eq!(receipt["status"], "collected");
    let id = receipt["research_problem"].as_str().unwrap();
    assert_eq!(receipt["public_path"], format!("/problems/{id}"));
    let (status, retry, _) = call(
        &router,
        "POST",
        "/collected-problems",
        Some("curator"),
        Some(envelope),
    )
    .await;
    assert_eq!((status, &retry), (StatusCode::OK, &receipt));

    // Public without a session, before any work names the problem.
    let (_, listing, _) = call(&router, "GET", "/research-problems", None, None).await;
    assert_eq!(listing["items"].as_array().unwrap().len(), 1);
    let summary = &listing["items"][0];
    assert_eq!(summary["id"], id);
    assert_eq!(summary["status"], "curated_open");
    assert_eq!(summary["status_as_of"], "2026-11-10");
    assert_eq!(summary["notes"], 0);
    let (status, problem, _) = call(
        &router,
        "GET",
        &format!("/research-problems/{id}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let curated = &problem["curated"];
    assert_eq!(curated["statement"], "Is every gap at most $2$?");
    assert_eq!(curated["posers"][0]["name"], "A. Poser");
    assert_eq!(curated["status"], "open");
    assert_eq!(
        curated["status_evidence"][0]["url"],
        "https://oeis.org/A123456"
    );
    assert_eq!(curated["version"], 1);
    assert_eq!(problem["collected_notes"], serde_json::json!([]));

    // Every returned field is declared by the closed OpenAPI schemas.
    let (_, spec, _) = call(&router, "GET", "/openapi.json", None, None).await;
    for (schema, value) in [
        ("CollectedProblemReceipt", &receipt),
        ("ResearchProblemSummary", summary),
        ("ResearchProblem", &problem),
        ("PublicCuratedProblem", curated),
        ("StatusEvidence", &curated["status_evidence"][0]),
    ] {
        let name = schema;
        let schema = &spec["components"]["schemas"][schema];
        assert_eq!(schema["additionalProperties"], false, "{name}");
        for key in value.as_object().unwrap().keys() {
            assert!(
                schema["properties"][key].is_object(),
                "undeclared {name}.{key}"
            );
        }
        for key in schema["required"].as_array().unwrap() {
            assert!(
                !value[key.as_str().unwrap()].is_null() || key == "next_before",
                "missing {name}.{key}"
            );
        }
    }
    let statuses =
        &spec["components"]["schemas"]["ResearchProblemSummary"]["properties"]["status"]["enum"];
    for status in [
        "related_research",
        "settled",
        "partial",
        "conflicting",
        "curated_open",
        "curated_partially_resolved",
    ] {
        assert!(statuses.as_array().unwrap().contains(&status.into()));
    }
    let intake = &spec["paths"]["/api/v1/collected-problems"]["post"];
    assert_eq!(intake["security"], serde_json::json!([{"nyxid": []}]));
    let request = &spec["components"]["schemas"]["CollectedProblemDelivery"];
    assert_eq!(request["additionalProperties"], false);
    assert_eq!(
        request["properties"]["problem"]["$ref"],
        "#/components/schemas/CuratedProblem"
    );
    assert_eq!(
        spec["components"]["schemas"]["CuratedProblem"]["properties"]["status"]["enum"],
        serde_json::json!([
            "open",
            "partially_resolved",
            "resolved",
            "refuted",
            "unclear"
        ])
    );
}

#[tokio::test]
async fn a_curated_lean_target_is_projected_by_its_documented_schema_before_any_check() {
    let stores = Arc::new(MemoryStores::default());
    let app = App::with_internal_accounts(
        stores.ports(Arc::new(SystemClock), Arc::new(OneTheorem)),
        Policy::default(),
        BTreeSet::new(),
        20,
        BTreeSet::from(["curator".into()]),
    );
    let router = crate::router(app.clone()).layer(middleware::from_fn_with_state(app, test_auth));
    let lean = "import Mathlib\n\ndef wishpool_target_prop : Prop :=\n  ∀ n : ℕ, ∃ m : ℕ, n < m\n";
    let target = serde_json::json!({
        "text": lean,
        "correspondence": "Every natural number has a larger one.",
    });
    let envelope = serde_json::json!({
        "schema":"mathesis.collected-problem.v1", "producer":"outreach",
        "problem_id":"gap-question", "version":1, "previous_version":null,
        "authorize_publication":true,
        "problem":{"name":"The gap question in OEIS A123456",
            "statement":"Is every gap at most $2$?",
            "posers":[{"name":"A. Poser"}],
            "source":{"kind":"oeis","locator":"A123456"}, "status":"open",
            "status_evidence":[{"url":"https://oeis.org/A123456","checked_on":"2026-11-10",
                "observed":"The comment is marked as a conjecture."}],
            "source_license":"CC BY-SA 4.0", "license":"CC-BY-SA-4.0",
            "lean_target": target}
    });
    // A target that names a proof or another import is refused at intake.
    for broken in [
        serde_json::json!({"text": lean}),
        serde_json::json!({"text": "import Mathlib\nimport Aesop\ndef wishpool_target_prop : Prop := True\n",
            "correspondence": "Literal."}),
        serde_json::json!({"text": lean, "correspondence": "Literal.", "solution": "by simp"}),
    ] {
        let mut changed = envelope.clone();
        changed["problem"]["lean_target"] = broken;
        let (status, _, _) = call(
            &router,
            "POST",
            "/collected-problems",
            Some("curator"),
            Some(changed),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    let (status, receipt, _) = call(
        &router,
        "POST",
        "/collected-problems",
        Some("curator"),
        Some(envelope),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let id = receipt["research_problem"].as_str().unwrap();
    let (status, problem, _) = call(
        &router,
        "GET",
        &format!("/research-problems/{id}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // No verifier has read the text: readers learn its digest and the curator's
    // account, never the Lean text itself.
    let projected = &problem["curated"]["lean_target"];
    assert_eq!(projected["state"], "checking");
    assert_eq!(projected["vocabulary"], "mathlib");
    assert_eq!(
        projected["correspondence"],
        "Every natural number has a larger one."
    );
    assert_eq!(projected["digest"].as_str().unwrap().len(), 64);
    assert!(projected.get("text").is_none() && projected.get("reason").is_none());

    let (_, spec, _) = call(&router, "GET", "/openapi.json", None, None).await;
    for (schema, value) in [
        ("PublicCuratedProblem", &problem["curated"]),
        ("PublicCuratedTarget", projected),
        ("CuratedLeanTarget", &target),
    ] {
        let name = schema;
        let schema = &spec["components"]["schemas"][schema];
        assert_eq!(schema["additionalProperties"], false, "{name}");
        for key in value.as_object().unwrap().keys() {
            assert!(
                schema["properties"][key].is_object(),
                "undeclared {name}.{key}"
            );
        }
        for key in schema["required"].as_array().unwrap() {
            assert!(
                !value[key.as_str().unwrap()].is_null(),
                "missing {name}.{key}"
            );
        }
    }
    assert_eq!(
        spec["components"]["schemas"]["CuratedProblem"]["properties"]["lean_target"]["$ref"],
        "#/components/schemas/CuratedLeanTarget"
    );
}

#[tokio::test]
async fn processing_observations_require_admin_before_storage_is_read() {
    let app = router();
    assert_eq!(
        call(&app, "GET", "/staff/processing", None, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(
            &app,
            "GET",
            "/staff/processing",
            Some("ordinary-author"),
            None
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn interrupted_reviews_require_staff() {
    let stores = Arc::new(MemoryStores::default());
    let app = App::new(
        stores.ports(Arc::new(SystemClock), Arc::new(OneTheorem)),
        Policy::default(),
        BTreeSet::from(["admin".into()]),
    );
    let router = crate::router(app.clone()).layer(middleware::from_fn_with_state(app, test_auth));
    let path = "/staff/interrupted-reviews";
    assert_eq!(
        call(&router, "GET", path, None, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(&router, "GET", path, Some("author"), None).await.0,
        StatusCode::FORBIDDEN
    );
    let (status, rows, _) = call(&router, "GET", path, Some("admin"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(rows, serde_json::json!([]));
}

#[tokio::test]
async fn public_priority_route_orders_ready_targets_and_withholds_stale_guidance_without_credit() {
    use mathesis_core::model::SharedRequestsSnapshot;
    let stores = Arc::new(MemoryStores::default());
    let app = App::new(
        stores.ports(Arc::new(SystemClock), Arc::new(OneTheorem)),
        Policy::default(),
        BTreeSet::new(),
    );
    let mut rows = vec![];
    for (number, group) in [(20, "deep"), (8, "start_here"), (1, "start_here")] {
        let target_digest = "301d9caf3a10dca3ccc9c2d7e15b42afe14843a1be53df31aaaba70bae2c280a";
        rows.push(serde_json::json!({
            "number":number,"source_digest":"c".repeat(64),"title":"Transport fixture only", "body":"No public mathematical claim.", "comments":[],
            "url":format!("https://github.com/the-omega-institute/trureturing-requests/issues/{number}"),"state":"open","updated_at":"2026-11-29T00:00:00Z","requested_by":"author","claimants":[],"completions":[],"paper_repository":null,"lean_source":null,
            "contribution_target":{"id":format!("request-{number}"),"request_source_digest":"c".repeat(64),"revision":"a".repeat(40),"lean":"import Mathlib\ndef wishpool_target_prop : Prop := True\n","target_digest":target_digest,"toolchain":format!("leanprover/lean4:v4.35.0, Mathlib {}", "b".repeat(40)),"source_url":"https://example.invalid/test-only","review":{"reviewer":"maintainer","source_statement":"Fixture only.","definitions":"Fixture only.","hypotheses":"Fixture only.","conclusion":"Fixture only.","correspondence":"Transport test, not semantic evidence.","scope":"Tests only; no credit."}},
            "priority":{"target_id":format!("request-{number}"),"target_digest":if number == 1 { "f".repeat(64) } else {target_digest.into()},"source_digest":"c".repeat(64),"group":group,"dependencies":[],"reading":{"label":"A source-based route","why":"A specific result supplies a useful next lemma.","prerequisites":["Finite arithmetic"],"effort":"Prove the complete fixed target."},"translations":{}}
        }));
    }
    let snapshot: SharedRequestsSnapshot = serde_json::from_value(
        serde_json::json!({"revision":1,"observed_at":"2026-11-29T00:00:00Z","requests":rows}),
    )
    .unwrap();
    app.replace_shared_formalization_requests(&snapshot, 0)
        .await
        .unwrap();
    let router = crate::router(app);
    let (status, public, _) = call(&router, "GET", "/formalization-requests", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        public["requests"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["number"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        [8, 20, 1]
    );
    assert!(public["requests"][2].get("priority").is_none());
    assert_eq!(
        public["requests"][2]["contribution_target"],
        serde_json::to_value(&snapshot.requests[2].contribution_target).unwrap()
    );
    assert_eq!(
        call(
            &router,
            "GET",
            "/formalization-requests/leaderboard",
            None,
            None
        )
        .await
        .1["rows"],
        serde_json::json!([])
    );
}

#[tokio::test]
async fn shared_request_snapshot_requires_admin_and_conflicting_retries_do_not_replace_it() {
    let stores = Arc::new(MemoryStores::default());
    let app = App::new(
        stores.ports(Arc::new(SystemClock), Arc::new(OneTheorem)),
        Policy::default(),
        BTreeSet::from(["admin".into()]),
    );
    let router =
        crate::router(app.clone()).layer(middleware::from_fn_with_state(app.clone(), test_auth));
    let snapshot = serde_json::json!({"revision":1,"observed_at":"2026-11-24T00:00:00Z","requests":[{
        "number": 1, "title": "A precise lemma", "body": "The target is $x=x$.",
        "url": "https://github.com/the-omega-institute/trureturing-requests/issues/1",
        "state": "open", "updated_at": "2026-11-24T00:00:00Z", "requested_by": "author",
        "claimants": [], "completions": [], "paper_repository": null, "lean_source": null,
        "comments": [{"id": 1, "author": {"login": "contributor", "url": "https://github.com/contributor", "agent": false},
            "body": "A useful intermediate step.", "created_at": "2026-11-23T00:00:00Z", "updated_at": "2026-11-23T00:00:00Z"}]
    }]});
    let path = "/staff/formalization-requests/snapshot";
    assert_eq!(
        call(&router, "PUT", path, None, Some(snapshot.clone()))
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(
            &router,
            "PUT",
            path,
            Some("visitor"),
            Some(snapshot.clone())
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&router, "PUT", path, Some("admin"), Some(snapshot.clone()))
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        call(&router, "PUT", path, Some("admin"), Some(snapshot.clone()))
            .await
            .0,
        StatusCode::CONFLICT
    );
    let (status, saved, _) = call(&router, "GET", "/formalization-requests", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(saved, snapshot);
    let discussion = "/formalization-requests/1/discussion";
    let input = serde_json::json!({"nonce":"019aaaac-0123-7123-8123-0123456789ab", "body":"The endpoint coefficient is included: $j=N$."});
    assert_eq!(
        call(&router, "POST", discussion, None, Some(input.clone()))
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    let (status, posted, _) = call(
        &router,
        "POST",
        discussion,
        Some("visitor"),
        Some(input.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(posted["author"]["person"], "visitor");
    assert!(posted["author"].get("email").is_none());
    assert!(posted["author"].get("login").is_none());
    assert_eq!(
        call(
            &router,
            "POST",
            discussion,
            Some("visitor"),
            Some(input.clone())
        )
        .await
        .1,
        posted
    );
    let mut forged = input.clone();
    forged["author"] = serde_json::json!({"person":"admin"});
    assert_eq!(
        call(&router, "POST", discussion, Some("visitor"), Some(forged))
            .await
            .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    for body in ["", "/claim", "/unclaim"] {
        let mut invalid = input.clone();
        invalid["body"] = body.into();
        assert_eq!(
            call(&router, "POST", discussion, Some("visitor"), Some(invalid))
                .await
                .0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    assert_eq!(
        call(&router, "GET", discussion, None, None).await.1["items"][0],
        posted
    );

    let (status, board, _) = call(
        &router,
        "GET",
        "/formalization-requests/leaderboard?period=month",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(board["rows"], serde_json::json!([]));
    assert_eq!(
        call(
            &router,
            "GET",
            "/formalization-requests/leaderboard?period=nonsense",
            None,
            None
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert!(
        app.formalization_leaderboard("all", "all")
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn independent_project_media_versions_and_public_release_enforce_real_route_authority() {
    use crate::auth::RequestAuthentication;
    use mathesis_core::model::AuthenticationMethod;
    let app = router().layer(middleware::from_fn(
        |mut request: Request, next: Next| async move {
            if request.headers().get("x-test-cookie").is_some() {
                request
                    .extensions_mut()
                    .insert(RequestAuthentication(AuthenticationMethod::CookieSession));
            }
            next.run(request).await
        },
    ));
    use serde_json::json;
    let (status, p, _) = call(
        &app,
        "POST",
        "/projects",
        Some("owner"),
        Some(json!({"seed":"Can a triangle be two-colored?"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let id = p["id"].as_str().unwrap();
    assert_eq!(
        call(
            &app,
            "GET",
            &format!("/projects/{id}"),
            Some("outsider"),
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(&app, "GET", &format!("/projects/{id}"), None, None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    let metadata=json!({"revision":p["revision"],"id":null,"title":"Uploaded drawing","kind":"manuscript","text":"The complete synthetic manuscript text","url":null,"rights":"owned"}).to_string();
    let bytes = b"<svg onload='untrusted'>drawing</svg>";
    let req = Request::builder()
        .method("POST")
        .uri(format!("/projects/{id}/media"))
        .header("x-test-subject", "owner")
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .body(Body::from(multipart(&[
            ("metadata", None, metadata.as_bytes()),
            ("file", Some("figure.svg"), bytes),
        ])))
        .unwrap();
    let (status, p, _) = send(&app, req).await;
    assert_eq!(status, StatusCode::OK);
    let resource = p["resources"][0]["id"].as_str().unwrap();
    let file_path = format!("/projects/{id}/resources/{resource}/1/file");
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(&file_path)
                .header("x-test-subject", "owner")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        resp.headers()[header::CONTENT_TYPE],
        "application/octet-stream"
    );
    assert_eq!(resp.headers()[header::CONTENT_DISPOSITION], "attachment");
    assert_eq!(resp.headers()[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    assert_eq!(
        axum::body::to_bytes(resp.into_body(), 1024).await.unwrap(),
        &bytes[..]
    );
    assert_eq!(
        call(&app, "GET", &file_path, Some("outsider"), None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    let input = json!({"revision":p["revision"],"request_key":"public-route-test","authors":["A. Author"],"abstract_text":"An exploratory example","resource_versions":[format!("{resource}@1")],"research_rounds":[],"rights_confirmed":true,"license":"CC-BY-4.0"});
    let publish = format!("/projects/{id}/releases");
    assert_eq!(
        call(&app, "POST", &publish, Some("owner"), Some(input.clone()))
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    let req = Request::builder()
        .method("POST")
        .uri(&publish)
        .header("x-test-subject", "owner")
        .header("x-test-cookie", "1")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(input.to_string()))
        .unwrap();
    let (status, release, _) = send(&app, req).await;
    assert_eq!(status, StatusCode::OK);
    let public_id = release["id"].as_str().unwrap();
    assert_eq!(
        call(&app, "GET", &format!("/preprints/{public_id}"), None, None)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        call(
            &app,
            "GET",
            &format!("/preprints/{public_id}/resources/{resource}/1/file"),
            None,
            None
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        call(
            &app,
            "GET",
            &format!("/preprints/{public_id}/resources/{resource}/2/file"),
            None,
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let archive_path = format!("/preprints/{public_id}/archive");
    let prepare_path = format!("{archive_path}/prepare");
    assert!(
        call(&app, "GET", &archive_path, None, None)
            .await
            .1
            .is_null()
    );
    let selection = json!({"manuscript_resources":[format!("{resource}@1")]});
    assert_eq!(
        call(
            &app,
            "POST",
            &prepare_path,
            Some("outsider"),
            Some(selection.clone())
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let (status, preview, _) = call(
        &app,
        "POST",
        &prepare_path,
        Some("owner"),
        Some(selection.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let confirmation = json!({"request_key":"archive-route-test","selection":selection,"release_sha256":release["digest"],"package_sha256":preview["package_sha256"],"marker":"preprint-permanent-archive-2026-12-09","self_contained":true,"rights_confirmed":true,"license":"CC-BY-4.0"});
    assert_eq!(
        call(
            &app,
            "POST",
            &archive_path,
            Some("owner"),
            Some(confirmation.clone())
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    let cookie_request = || {
        Request::builder()
            .method("POST")
            .uri(&archive_path)
            .header("x-test-subject", "owner")
            .header("x-test-cookie", "1")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(confirmation.to_string()))
            .unwrap()
    };
    let (status, consented, _) = send(&app, cookie_request()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(send(&app, cookie_request()).await.1, consented);
    assert_eq!(
        call(&app, "GET", &archive_path, None, None).await.1,
        consented
    );
    assert_eq!(consented["schema"], "mathesis.preprint-archive-input.v1");
    assert_eq!(consented["kind"], "manuscript");
    assert!(consented["doi"].is_null());
    assert_eq!(
        call(&app, "GET", &format!("/preprints/{public_id}"), None, None)
            .await
            .1,
        release
    );
    let (_, spec, _) = call(&app, "GET", "/openapi.json", None, None).await;
    assert!(spec["paths"]["/api/v1/preprints/{id}/archive"]["get"].is_object());
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/preprints/{public_id}/source.md"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let source = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    assert_eq!(
        consented["manuscript"]["sha256"],
        mathesis_core::model::archive_sha256(&source)
    );
    assert_eq!(consented["manuscript"]["bytes"], source.len());
    assert!(release.get("members").is_none());
    assert!(release.get("provider_binding").is_none());
}

#[tokio::test]
async fn workspace_routes_bind_retries_file_bytes_and_private_access() {
    use serde_json::json;
    let app = router();
    let command = json!({"seed":"Private fixture question","request_key":"rest-project-0001"});
    let (s, p, _) = call(
        &app,
        "POST",
        "/projects",
        Some("owner"),
        Some(command.clone()),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let (_, retry, _) = call(&app, "POST", "/projects", Some("owner"), Some(command)).await;
    assert_eq!(retry["id"], p["id"]);
    let id = p["id"].as_str().unwrap();
    let path = format!("/projects/{id}/workspace/artifacts");
    let input = json!({"request_key":"rest-artifact-0001","text":"Check this step","context":{"kind":"question","version":1},"file":{"path":"notes/fixture.txt","base_version":0,"content_base64":"Zml4dHVyZQ==","rights":"owned"}});
    let (s, a, _) = call(&app, "POST", &path, Some("owner"), Some(input.clone())).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(a["actor"], "owner");
    let (_, retry, _) = call(&app, "POST", &path, Some("owner"), Some(input.clone())).await;
    assert_eq!(retry["id"], a["id"]);
    let mut different = input;
    different["text"] = json!("changed");
    assert_eq!(
        call(&app, "POST", &path, Some("owner"), Some(different))
            .await
            .0,
        StatusCode::CONFLICT
    );
    let content = format!("{}/{}/content", path, a["id"].as_str().unwrap());
    assert_eq!(
        call(&app, "GET", &content, Some("outsider"), None).await.0,
        StatusCode::NOT_FOUND
    );
    let (s, bytes, _) = call(&app, "GET", &content, Some("owner"), None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(bytes["content_base64"], "Zml4dHVyZQ==");
    assert_eq!(
        call(
            &app,
            "GET",
            &format!("/projects/{id}/workspace/context"),
            Some("owner"),
            None
        )
        .await
        .1["omitted_artifacts"],
        0
    );
}
