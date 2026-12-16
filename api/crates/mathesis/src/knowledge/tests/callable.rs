use super::*;
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use knowledge::{DeclarationIdentity, PublishedDeclaration, sha256};
use mathesis_core::{
    app::{App, KnowledgeMatches},
    memory::MemoryStores,
    model::Caller,
    policy::Policy,
    ports::{KnowledgeSearch, SystemClock},
};
use serde_json::{Value, json};
use tower::ServiceExt;

struct Fixture(SearchIndex);

#[async_trait::async_trait]
impl KnowledgeSearch for Fixture {
    async fn search(&self, query: &str, limit: usize) -> CoreResult<KnowledgeMatches> {
        public_matches(&self.0, query, limit)
    }
}

fn fixture() -> (axum::Router, String) {
    let publication = PublicationIdentity {
        bundle_digest: sha256(b"publication"),
        source_commit: "a".repeat(40),
        source_tree: "b".repeat(40),
    };
    let text = "theorem sample : True := trivial";
    let declaration = PublishedDeclaration {
        identity: DeclarationIdentity {
            snapshot: publication.bundle_digest.clone(),
            module_path: "Example/BoxPrinciple.lean".into(),
            name_key: "sample".into(),
            statement_id: sha256(b"sample"),
            type_sha256: sha256(b"True"),
        },
        name: "sample".into(),
        kind: "theorem".into(),
        frozen_node_id: sha256(b"module"),
        freeze_status: "frozen".into(),
        source_sha256: sha256(text.as_bytes()),
        axioms: vec![],
        module_imports: vec![],
        prerequisite_frozen_node_ids: vec![],
    };
    let source = SourceIndex::build(publication, vec![declaration], |_| {
        Ok(text.as_bytes().to_vec())
    })
    .unwrap();
    let revision = source.revision.clone();
    let mut ports = Arc::new(MemoryStores::default())
        .ports(Arc::new(SystemClock), Arc::new(crate::latex::LatexReader));
    ports.lean_text = Some(Arc::new(crate::verifier::TextRules));
    ports.knowledge_search = Some(Arc::new(Fixture(
        SearchIndex::with_identifier_fields(source).unwrap(),
    )));
    (
        mathesis_public::router(App::new(ports, Policy::default(), BTreeSet::new())),
        revision,
    )
}

async fn post(router: &axum::Router, path: &str, body: Value, status: StatusCode) -> Value {
    let mut request = Request::post(path).header("content-type", "application/json");
    if status != StatusCode::UNAUTHORIZED {
        request = request.extension(mathesis_public::AuthenticatedCaller(Caller {
            person: "reader".into(),
            roles: BTreeSet::new(),
        }));
    }
    let response = router
        .clone()
        .oneshot(request.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), status);
    serde_json::from_slice(&to_bytes(response.into_body(), 1_000_000).await.unwrap()).unwrap()
}

#[tokio::test]
async fn callable_routes_use_real_text_checks_and_ranked_public_sources() {
    let (router, revision) = fixture();
    let target = "import Mathlib\ndef wishpool_target_prop : Prop := True\n";
    let solution = "import Target\nimport Local\ntheorem wishpool_disproof : ¬ wishpool_target_prop := by trivial";
    for (path, body) in [
        ("/lean/target-check", json!({"target":target})),
        ("/lean/solution-check", json!({"solution":solution})),
        ("/knowledge/search", json!({"query":"box"})),
    ] {
        post(&router, path, body, StatusCode::UNAUTHORIZED).await;
    }
    let pass = post(
        &router,
        "/lean/target-check",
        json!({"target":target}),
        StatusCode::OK,
    )
    .await;
    assert_eq!(pass["ok"], true);
    assert_eq!(pass["digest"], mathesis_verifier::digest(target));
    assert_eq!(pass["bytes"], target.len());
    let refusal = post(
        &router,
        "/lean/target-check",
        json!({"target":"sorry"}),
        StatusCode::OK,
    )
    .await;
    assert_eq!(refusal["ok"], false);
    assert_eq!(refusal["reason"], "forbidden construct: sorry");
    post(
        &router,
        "/lean/target-check",
        json!({"target":"x".repeat(800_001)}),
        StatusCode::UNPROCESSABLE_ENTITY,
    )
    .await;
    let missing = post(
        &router,
        "/lean/solution-check",
        json!({"solution":solution}),
        StatusCode::OK,
    )
    .await;
    assert_eq!(missing["ok"], false);
    assert!(missing.get("verdict").is_none());
    let pass = post(
        &router,
        "/lean/solution-check",
        json!({"solution":solution,"modules":{"Local":"import Mathlib"}}),
        StatusCode::OK,
    )
    .await;
    assert_eq!(pass["verdict"], "disproved");
    assert_eq!(
        pass["not_checked"],
        json!(["elaboration", "kernel", "axioms"])
    );
    let found = post(
        &router,
        "/knowledge/search",
        json!({"query":"box","limit":1}),
        StatusCode::OK,
    )
    .await;
    assert_eq!(found["ranker"], knowledge::index::IDENTIFIER_PATH_RANKER);
    assert_eq!(found["index_revision"], revision);
    let hit = &found["hits"][0];
    assert_eq!(hit["module_path"], "Example/BoxPrinciple.lean");
    assert_eq!(hit["declarations"][0]["name"], "sample");
    assert_eq!(hit["declarations"][0]["kind"], "theorem");
    assert!(
        hit["source_excerpt"]
            .as_str()
            .unwrap()
            .starts_with("theorem sample")
    );
}
