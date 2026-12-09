//! Real RSA/JWKS wire fixtures for the published NyxID v0.79.0 signer contract.
//! JSON field names/values follow identity_service::IdentityAssertionClaims,
//! jwt::generate_delegated_access_token_inner and handlers::KeyResponse at
//! 976a8c137b713be16973e4b78268e1a634361b83. No Mathesis-only token type or key.
use super::*;
use axum::{extract::Path, http::HeaderMap};

const SERVICE: &str = "a418f605-2b0d-45e5-b474-051e6952fc4d";
const ORGANIZATION: &str = "58116a9d-3426-4b90-9e25-2154e34788e9";
pub(super) fn config() -> super::super::ProxyConfig {
    super::super::ProxyConfig {
        service_id: SERVICE.into(),
        service_slug: "mathesis".into(),
        organization_id: ORGANIZATION.into(),
    }
}

pub(super) struct ProviderState {
    connection: Value,
    profile: Value,
    status: StatusCode,
    reads: usize,
}

impl Default for ProviderState {
    fn default() -> Self {
        Self {
            connection: json!({
                "id":SERVICE, "slug":"mathesis", "endpoint_url":PUBLIC,
                "credential_source":{"type":"org","org_id":ORGANIZATION,
                    "org_name":"Fixture organization","role":"member","allowed":true,"avatar_url":null},
                "is_active":true,"source":"custom","service_type":"http",
                "has_node_binding":false,"auth_method":"none","credential_type":"none",
                "forward_access_token":false,"inject_delegation_token":true,
                "delegation_token_scope":"account:read","identity_propagation_mode":"jwt",
                "identity_jwt_audience":PUBLIC
            }),
            profile: json!({"id":"user-1","is_active":true,"user_type":"person"}),
            status: StatusCode::OK,
            reads: 0,
        }
    }
}

// The fake provider consumes an actual HTTP Bearer JWT, never a test caller extension.
fn read(p: &FakeNyxId, h: &HeaderMap, profile: bool) -> (StatusCode, Json<Value>) {
    use jsonwebtoken::{DecodingKey, Validation, decode, jwk::Jwk};
    let raw = h.get(header::AUTHORIZATION).unwrap().to_str().unwrap();
    let mut validation = Validation::new(jsonwebtoken::Algorithm::RS256);
    validation.set_audience(&[&p.issuer]);
    validation.set_issuer(&[&p.issuer]);
    let jwk: Jwk = serde_json::from_value(signing_key().1.clone()).unwrap();
    let signed = decode::<Value>(
        raw.strip_prefix("Bearer ").unwrap(),
        &DecodingKey::from_jwk(&jwk).unwrap(),
        &validation,
    )
    .unwrap()
    .claims;
    assert_eq!(signed["scope"], "account:read");
    assert_eq!(signed["act"]["sub"], "mathesis");
    let mut state = p.proxy.lock().unwrap();
    state.reads += 1;
    (
        state.status,
        Json(if profile {
            state.profile.clone()
        } else {
            state.connection.clone()
        }),
    )
}
pub(super) async fn connection(
    State(p): State<Arc<FakeNyxId>>,
    Path(id): Path<String>,
    h: HeaderMap,
) -> (StatusCode, Json<Value>) {
    assert_eq!(id, SERVICE);
    read(&p, &h, false)
}
pub(super) async fn profile(
    State(p): State<Arc<FakeNyxId>>,
    h: HeaderMap,
) -> (StatusCode, Json<Value>) {
    read(&p, &h, true)
}

fn claims(h: &Harness, subject: &str) -> (Value, Value) {
    let issued = now();
    (
        json!({"iss":h.provider.issuer,"aud":PUBLIC,"sub":subject,
        "iat":issued,"exp":issued+60,"jti":random_token(),"nyx_service_id":SERVICE,
        "roles":["admin"],"groups":[],"permissions":["*"]}),
        json!({"iss":h.provider.issuer,"aud":h.provider.issuer,"sub":subject,
        "iat":issued,"exp":issued+300,"jti":random_token(),"token_type":"access",
        "scope":"account:read","act":{"sub":"mathesis"},"delegated":true,
        "delegation_origin":"service"}),
    )
}
fn signed_request(
    method: &str,
    uri: &str,
    identity: Value,
    delegated: Value,
) -> axum::http::request::Builder {
    Request::builder()
        .method(method)
        .uri(uri)
        .header("x-nyxid-identity-token", sign(identity))
        .header("x-nyxid-delegation-token", sign(delegated))
        .header(header::CONTENT_TYPE, "application/json")
}
pub(super) fn request(
    h: &Harness,
    method: &str,
    uri: &str,
    subject: &str,
) -> axum::http::request::Builder {
    let (identity, delegated) = claims(h, subject);
    signed_request(method, uri, identity, delegated)
}
async fn json_request(h: &Harness, method: &str, uri: &str, subject: &str, body: Value) -> Reply {
    send(
        &h.router,
        request(h, method, uri, subject)
            .body(Body::from(body.to_string()))
            .unwrap(),
    )
    .await
}

#[tokio::test]
async fn proxy_original_caller_private_workspace_and_layer2_authority() {
    use mathesis_core::model::{AuthenticationMethod, NewPreprintRelease};
    let h = harness_options(false, true).await;
    let me = json_request(&h, "GET", "/api/v1/me", "user-1", Value::Null).await;
    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(me.json["id"], "user-1");
    assert_eq!(
        me.json["roles"],
        json!([]),
        "provider roles never grant Mathesis roles"
    );
    let direct = sign(
        json!({"sub":"user-1","iss":h.provider.issuer,"aud":h.provider.issuer,
        "exp":now()+600,"token_type":"access"}),
    );
    let old_me = send(
        &h.router,
        Request::get("/api/v1/me")
            .header(header::AUTHORIZATION, format!("Bearer {direct}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(old_me.json["id"], me.json["id"]);
    let create = json!({"request_key":"proxy-project-0001","seed":"Is compactness necessary?"});
    let project = json_request(&h, "POST", "/api/v1/projects", "user-1", create.clone()).await;
    assert_eq!(project.status, StatusCode::OK, "{:?}", project.json);
    assert_eq!(project.json["owner"], "user-1");
    let retry = json_request(&h, "POST", "/api/v1/projects", "user-1", create).await;
    assert_eq!(project.json["id"], retry.json["id"]);
    let id = project.json["id"].as_str().unwrap();
    assert_eq!(
        json_request(
            &h,
            "POST",
            "/api/v1/projects",
            "user-1",
            json!({"request_key":"proxy-project-0001","seed":"A changed question"})
        )
        .await
        .status,
        StatusCode::CONFLICT
    );
    let uri = format!("/api/v1/projects/{id}/workspace/artifacts");
    let input = json!({"request_key":"proxy-append-0001","text":"Check the finite case.","context":{"kind":"question","version":1}});
    let artifact = json_request(&h, "POST", &uri, "user-1", input.clone()).await;
    assert_eq!(artifact.status, StatusCode::OK, "{:?}", artifact.json);
    assert_eq!(artifact.json["actor"], "user-1");
    assert_eq!(artifact.json["agent_owner"], Value::Null);
    assert_eq!(
        json_request(&h, "POST", &uri, "user-1", input).await.json["id"],
        artifact.json["id"]
    );
    h.provider.proxy.lock().unwrap().profile["id"] = json!("outside-person");
    assert_eq!(
        json_request(&h, "GET", &uri, "outside-person", Value::Null)
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        send(&h.router, get_req(&uri, None)).await.status,
        StatusCode::UNAUTHORIZED
    );
    let public = send(&h.router, get_req("/api/v1/preprints", None)).await;
    assert_eq!(public.status, StatusCode::OK);
    assert!(!public.json.to_string().contains(id));
    assert!(h.stores.take_job().await.is_none());

    h.provider.proxy.lock().unwrap().profile["id"] = json!("user-1");
    let release_body = json!({"revision":0,"request_key":"proxy-release-0001","abstract_text":"A readable result.",
        "authors":["Original author"],"license":"CC-BY-4.0",
        "rights_confirmed":true,"resource_versions":[],"research_rounds":[]});
    let release_uri = format!("/api/v1/projects/{id}/releases");
    assert_eq!(
        json_request(&h, "POST", &release_uri, "user-1", release_body.clone())
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    let owner = h
        .app
        .caller(&mathesis_core::model::VerifiedIdentity {
            subject: "user-1".into(),
            name: None,
            email: None,
            picture: None,
        })
        .await
        .unwrap();
    let release = h
        .app
        .publish_preprint(
            &owner,
            AuthenticationMethod::CookieSession,
            id,
            serde_json::from_value::<NewPreprintRelease>(release_body).unwrap(),
        )
        .await
        .unwrap();
    let archive = json_request(&h,"POST",&format!("/api/v1/preprints/{}/archive",release.id),"user-1",
        json!({"request_key":"proxy-archive-0001","release_sha256":release.digest,"package_sha256":"d".repeat(64),
            "license":"CC-BY-4.0","rights_confirmed":true,"self_contained":true,"marker":"preprint-permanent-archive-2026-12-09",
            "selection":{"manuscript_resources":[]}})).await;
    // Verify the request body reaches the actual cookie-only domain boundary below.
    assert_eq!(archive.status, StatusCode::FORBIDDEN, "{:?}", archive.json);
}

#[tokio::test]
async fn proxy_signed_claim_rejection_matrix_precedes_provider_io() {
    let h = harness_options(false, true).await;
    for case in [
        "service",
        "audience",
        "issuer",
        "signature",
        "expired",
        "future",
        "ttl",
        "kind",
        "subject",
        "actor",
        "scope",
        "origin",
        "delegation_expired",
        "delegation_ttl",
        "sa",
        "cnf",
        "audience_array",
    ] {
        let (mut i, mut d) = claims(&h, "user-1");
        match case {
            "service" => i["nyx_service_id"] = json!("another-service"),
            "audience" => i["aud"] = json!("https://another.example"),
            "issuer" => i["iss"] = json!("https://another.example"),
            "expired" => {
                i["iat"] = json!(now() - 61);
                i["exp"] = json!(now() - 1);
            }
            "future" => {
                i["iat"] = json!(now() + 6);
                i["exp"] = json!(now() + 60);
            }
            "ttl" => i["exp"] = json!(now() + 61),
            "kind" => i["token_type"] = json!("access"),
            "subject" => d["sub"] = json!("owner-substitution"),
            "actor" => d["act"]["sub"] = json!("another-service"),
            "scope" => d["scope"] = json!("llm:proxy account:read"),
            "origin" => d["delegation_origin"] = json!("oauth"),
            "delegation_expired" => {
                d["iat"] = json!(now() - 301);
                d["exp"] = json!(now() - 1);
            }
            "delegation_ttl" => d["exp"] = json!(now() + 301),
            "sa" => d["sa"] = json!(true),
            "cnf" => d["cnf"] = json!({"jkt":"sender-bound"}),
            "audience_array" => i["aud"] = json!([PUBLIC]),
            "signature" => {}
            _ => unreachable!(),
        }
        let mut r = signed_request("GET", "/api/v1/me", i, d)
            .body(Body::empty())
            .unwrap();
        if case == "signature" {
            let raw = r.headers()["x-nyxid-identity-token"].to_str().unwrap();
            let (signed, signature) = raw.rsplit_once('.').unwrap();
            let first = if signature.starts_with('A') { 'B' } else { 'A' };
            let altered = format!("{signed}.{first}{}", &signature[1..]);
            r.headers_mut()
                .insert("x-nyxid-identity-token", altered.parse().unwrap());
        }
        assert_eq!(
            send(&h.router, r).await.status,
            StatusCode::UNAUTHORIZED,
            "{case}"
        );
    }
    assert_eq!(h.provider.proxy.lock().unwrap().reads, 0);
}

#[tokio::test]
async fn proxy_live_owner_connection_account_revocation_and_outage() {
    let h = harness_options(false, true).await;
    for case in [
        "owner",
        "inactive",
        "permission",
        "endpoint",
        "audience",
        "forward",
        "credential",
        "profile_subject",
        "profile_inactive",
        "profile_org",
    ] {
        *h.provider.proxy.lock().unwrap() = ProviderState::default();
        {
            let mut p = h.provider.proxy.lock().unwrap();
            match case {
                "owner" => p.connection["credential_source"]["org_id"] = json!("another-owner"),
                "inactive" => p.connection["is_active"] = json!(false),
                "permission" => p.connection["credential_source"]["allowed"] = json!(false),
                "endpoint" => p.connection["endpoint_url"] = json!("https://another.example"),
                "audience" => {
                    p.connection["identity_jwt_audience"] = json!("https://another.example")
                }
                "forward" => p.connection["forward_access_token"] = json!(true),
                "credential" => p.connection["credential_type"] = json!("api_key"),
                "profile_subject" => p.profile["id"] = json!("different-person"),
                "profile_inactive" => p.profile["is_active"] = json!(false),
                "profile_org" => p.profile["user_type"] = json!("org"),
                _ => unreachable!(),
            }
        }
        assert_eq!(
            json_request(&h, "GET", "/api/v1/me", "user-1", Value::Null)
                .await
                .status,
            StatusCode::UNAUTHORIZED,
            "{case}"
        );
    }
    for (provider, expected) in [
        (401, 401),
        (403, 401),
        (404, 401),
        (429, 503),
        (500, 503),
        (302, 503),
    ] {
        *h.provider.proxy.lock().unwrap() = ProviderState::default();
        h.provider.proxy.lock().unwrap().status = StatusCode::from_u16(provider).unwrap();
        assert_eq!(
            json_request(&h, "GET", "/api/v1/me", "user-1", Value::Null)
                .await
                .status
                .as_u16(),
            expected
        );
    }
}

#[tokio::test]
async fn proxy_never_falls_back_to_cookie_or_trusts_plain_identity() {
    let h = harness_options(false, true).await;
    for headers in [
        vec![
            ("x-nyxid-user-id", "user-1"),
            ("x-nyxid-user-permissions", "*"),
        ],
        vec![("x-nyxid-identity-token", "forged")],
        vec![("x-nyxid-delegation-token", "forged")],
    ] {
        let mut r = Request::get("/api/v1/me");
        for (name, value) in headers {
            r = r.header(name, value);
        }
        assert_eq!(
            send(&h.router, r.body(Body::empty()).unwrap()).await.status,
            StatusCode::UNAUTHORIZED
        );
    }
    let (state, nonce, challenge, binding) = begin(&h, "/").await;
    h.provider
        .codes
        .lock()
        .unwrap()
        .insert("proxy-cookie-code".into(), (challenge, nonce));
    let login = send(
        &h.router,
        get_req(
            &format!("/auth/callback?code=proxy-cookie-code&state={state}"),
            Some(&binding),
        ),
    )
    .await;
    let cookie = cookie_pair(&login.cookies, "wp_session");
    assert_eq!(
        send(&h.router, get_req("/api/v1/me", Some(&cookie)))
            .await
            .status,
        StatusCode::OK
    );
    assert_eq!(
        send(
            &h.router,
            Request::get("/api/v1/me")
                .header(header::COOKIE, &cookie)
                .header("x-nyxid-identity-token", "forged")
                .body(Body::empty())
                .unwrap()
        )
        .await
        .status,
        StatusCode::UNAUTHORIZED
    );
    let mixed = request(&h, "GET", "/api/v1/me", "user-1")
        .header(header::AUTHORIZATION, "Bearer invalid")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        send(&h.router, mixed).await.status,
        StatusCode::UNAUTHORIZED
    );
    let duplicate = request(&h, "GET", "/api/v1/me", "user-1")
        .header("x-nyxid-identity-token", "duplicate")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        send(&h.router, duplicate).await.status,
        StatusCode::UNAUTHORIZED
    );
    let disabled = harness().await;
    assert_eq!(
        json_request(&disabled, "GET", "/api/v1/me", "user-1", Value::Null)
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn proxy_keeps_signed_persona_and_never_infers_agent_owner() {
    let h = harness_options(false, true).await;
    // NyxID signs the proxy principal's sub. Plain names/identity headers cannot
    // turn another persona into that person, a connection owner, or a registered agent.
    let request = request(&h, "POST", "/api/v1/projects", "user-1")
        .header("x-nyxid-user-id", ORGANIZATION)
        .header("x-nyxid-user-name", "Agent belonging to another person")
        .body(Body::from(
            json!({"request_key":"persona-project-0001","seed":"A private question"}).to_string(),
        ))
        .unwrap();
    let project = send(&h.router, request).await;
    assert_eq!(project.status, StatusCode::OK);
    assert_eq!(project.json["owner"], "user-1");
    let id = project.json["id"].as_str().unwrap();
    let artifact = json_request(&h, "POST", &format!("/api/v1/projects/{id}/workspace/artifacts"), "user-1",
        json!({"request_key":"persona-artifact-0001","text":"A supplied observation","context":{"kind":"project"}})).await;
    assert_eq!(artifact.status, StatusCode::OK);
    assert_eq!(artifact.json["actor"], "user-1");
    assert_eq!(artifact.json["agent_owner"], Value::Null);
    let other = "22bb1cb4-67eb-4805-9ab9-ed5209bb210c";
    h.provider.proxy.lock().unwrap().profile["id"] = json!(other);
    let separate = json_request(
        &h,
        "POST",
        "/api/v1/projects",
        other,
        json!({"request_key":"persona-project-0001","seed":"A private question"}),
    )
    .await;
    assert_eq!(separate.status, StatusCode::OK);
    assert_eq!(separate.json["owner"], other);
    assert_ne!(separate.json["id"], project.json["id"]);
    assert_eq!(
        json_request(
            &h,
            "GET",
            &format!("/api/v1/projects/{id}"),
            other,
            Value::Null
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn proxy_uses_existing_discovery_with_published_issuer_aliases() {
    let h = harness().await;
    let mut client = NyxIdClient::discover(
        &Url::parse(&h.provider.issuer).unwrap(),
        CLIENT_ID.into(),
        "fixture-placeholder".into(),
        format!("{PUBLIC}/auth/callback"),
    )
    .await
    .unwrap();
    // Actual public discovery at api.nyxid.ai publishes the distinct issuer
    // nyx-api.chrono-ai.fun. Its original discovery, not an issuer-derived URL,
    // remains the authority for JWKS and the configured API destination.
    client.discovery.issuer = "https://nyx-api.chrono-ai.fun".into();
    client.with_proxy(config(), PUBLIC.into()).unwrap();
}
