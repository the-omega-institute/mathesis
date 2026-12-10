use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::collections::BTreeMap;
fn native() -> Value {
    serde_json::from_slice(include_bytes!(
        "../../../../../fixtures/preprint-preparation-input.json"
    ))
    .unwrap()
}
fn prepared(release: &PreprintRelease, state: &PreprintPreparationState) -> PreparedPaperTarget {
    let f: Value = serde_json::from_slice(include_bytes!(
        "../../../../../fixtures/prepared-paper-targets-index.json"
    ))
    .unwrap();
    let mut row = f["targets"][0].clone();
    let repo = format!("mathesis-papers/paper-{}", release.paper);
    row["identity"] = json!(format!("{repo}/main-result"));
    row["package"]["path"] = json!(format!(
        "prepared-paper-targets/{}.json",
        archive_sha256(row["identity"].as_str().unwrap().as_bytes())
    ));
    row["work"] = json!(release.id);
    row["version"] = json!(release.version);
    row["archive_sha256"] = json!(state.input.source.sha256);
    row["repository"]["origin"] = json!(repo);
    row["repository"]["current"] = row["repository"]["origin"].clone();
    row["source"]["kind"] = json!("preprint");
    row["source"]["path"] = json!(format!(
        "preprints/v{}/manuscript/source.md",
        release.version
    ));
    row["source"]["url"] = json!(format!(
        "https://github.com/{repo}/blob/{}/{}",
        row["source"]["revision"].as_str().unwrap(),
        row["source"]["path"].as_str().unwrap()
    ));
    row["source"]["sha256"] = json!(state.input.manuscript.sha256);
    row["source"]["bytes"] = json!(state.input.manuscript.bytes);
    row["source"]["authors"] = json!(release.authors);
    row["source"]["preprint"] =
        json!({"release":preprint_public_release(release),"preparation":state.input});
    let t: PreparedPaperTarget = serde_json::from_value(row).unwrap();
    t.validate().unwrap();
    t
}
fn evidence(url: &str, value: Vec<u8>) -> Value {
    json!({"url":url,"sha256":archive_sha256(&value),"bytes":value.len(),"base64":STANDARD.encode(value)})
}
fn encoded(v: &Value) -> Vec<u8> {
    serde_json::to_vec(v).unwrap()
}
fn result_feed(target: &PreparedPaperTarget, proved: bool, author: bool) -> Value {
    let mut f: Value = serde_json::from_slice(
        &STANDARD
            .decode(
                include_str!("../../../../../fixtures/lean4human-results-index.json.base64").trim(),
            )
            .unwrap(),
    )
    .unwrap();
    let o = &mut f["entries"][0]["observation"];
    let row = serde_json::to_value(target).unwrap();
    for field in [
        "identity",
        "work",
        "version",
        "archive_sha256",
        "source",
        "repository",
        "target",
    ] {
        o["origin"][field] = row[field].clone();
    }
    o["origin"]["package_sha256"] = row["package"]["sha256"].clone();
    o["origin"]["entry_fingerprint"] = json!(canonical_research_digest(&row));
    let h = archive_sha256(target.identity.as_bytes());
    let mut key = h.as_bytes()[..32].to_vec();
    key[12] = b'8';
    key[16] = b'8';
    let h = String::from_utf8(key).unwrap();
    o["origin"]["idempotency_key"] = json!(format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    ));
    let request = json!({"leanStatement":target.target.lean,"targetRegistration":{"authors":target.source.authors},"source":"Exact public source"});
    let bytes = encoded(&request);
    o["origin"]["request_sha256"] = json!(archive_sha256(&bytes));
    o["origin"]["request_base64"] = json!(STANDARD.encode(bytes));
    let receipt = json!({"id":o["origin"]["publication_id"],"problemId":o["receiver"]["problem_id"],"publishedBy":o["origin"]["subject"],"content":request,"stage":"ready","repository":{"id":o["receiver"]["repository_id"]}});
    let bytes = encoded(&receipt);
    o["origin"]["publication_receipt"] =
        json!({"sha256":archive_sha256(&bytes),"base64":STANDARD.encode(bytes)});
    o["receiver"]["target_sha256"] = json!(target.target.sha256);
    o["receiver"]["environment"] = json!(target.target.environment);
    let problem = o["receiver"]["problem_id"].as_str().unwrap();
    let repo = o["receiver"]["repository_url"].as_str().unwrap();
    let baseline = o["receiver"]["baseline_sha"].as_str().unwrap();
    let api = format!("https://lean4human.org/api/v1/problems/{problem}");
    let raw = format!("https://raw.githubusercontent.com/lean4human/{problem}/{baseline}");
    let status = if proved { "proved" } else { "unproved" };
    let proofs = if proved {
        json!([{"verdict":"proved","proofSha":"9".repeat(40),"proofUrl":format!("{repo}/commit/{}","9".repeat(40)),"runId":"42","runAttempt":1,"runUrl":format!("{repo}/actions/runs/42/attempts/1"),"pullRequestNumber":"7","pullRequestUrl":format!("{repo}/pull/7"),"author":if author{json!({"githubId":"1234","login":"OriginalSolver"})}else{Value::Null}}])
    } else {
        json!([])
    };
    let p = json!({"problemId":problem,"status":status,"leanStatement":target.target.lean,"repository":{"id":o["receiver"]["repository_id"],"url":repo},"target":{"id":"proposition","digest":target.target.sha256,"baselineSha":baseline,"sourcePath":"lean/targets/proposition/Target.lean","proofPath":"lean/proofs/proposition/Solution.lean"}});
    let registry = json!({"environment":target.target.environment,"targets":{"proposition":{"target_digest":target.target.sha256,"state":"ready"}}});
    o["evidence"] = json!([
        evidence(&api, encoded(&p)),
        evidence(&format!("{raw}/lean/targets.json"), encoded(&registry)),
        evidence(
            &format!("{raw}/lean/targets/proposition/Target.lean"),
            target.target.lean.as_bytes().to_vec()
        ),
        evidence(
            &format!("{api}/proofs"),
            encoded(&json!({"status":status,"proofs":proofs,"nextCursor":null}))
        ),
        evidence(&api, encoded(&p))
    ]);
    o["proofs"] = proofs;
    o["reported_status"] = json!(status);
    f["entries"][0]["observation_sha256"] =
        json!(canonical_research_digest(&f["entries"][0]["observation"]));
    f["entries"][0]["last_checked_at"] = json!(1000 + i64::from(proved) + i64::from(author));
    parse_lean4human_results_index(&encoded(&f)).unwrap();
    f
}
#[tokio::test]
async fn mongo_gridfs_workspace_release_preparation_withdrawal_and_native_results() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let stores = Arc::new(mathesis_core::memory::MemoryStores::default());
    let mut ports = stores.ports(Arc::new(SystemClock), Arc::new(LatexReader));
    ports.exploration = Arc::new(db.store.clone());
    ports.blobs = Arc::new(db.store.clone());
    ports.materials = Arc::new(db.store.clone());
    let app = App::new(ports, Policy::default(), BTreeSet::new());
    let owner = app
        .ensure_service_account(&"source-owner".into(), "Owner", Role::Admin)
        .await
        .unwrap();
    let contributor = app
        .ensure_service_account(&"source-contributor".into(), "Contributor", Role::Reviewer)
        .await
        .unwrap();
    let viewer = app
        .ensure_service_account(&"source-viewer".into(), "Viewer", Role::Reviewer)
        .await
        .unwrap();
    let mut p = app
        .new_research_project(
            &owner,
            NewResearchProject {
                request_key: Some("source-project-0001".into()),
                seed: "What is the exact finite sum?".into(),
                title: "An exact original manuscript".into(),
            },
        )
        .await
        .unwrap();
    p = app
        .set_project_member(
            &owner,
            &p.id,
            p.revision,
            contributor.person.clone(),
            Some(ProjectRole::Editor),
        )
        .await
        .unwrap();
    p = app
        .set_project_member(
            &owner,
            &p.id,
            p.revision,
            viewer.person.clone(),
            Some(ProjectRole::Viewer),
        )
        .await
        .unwrap();
    let agent = app
        .create_agent(&owner, "Teacher assistant".into())
        .await
        .unwrap();
    let agent_person = app
        .sign_in(&VerifiedIdentity {
            subject: agent.id.clone().into(),
            name: Some(agent.name.clone()),
            email: None,
            picture: None,
        })
        .await
        .unwrap();
    let agent_caller = Caller::from_person(&agent_person);
    p = app
        .set_project_member(
            &owner,
            &p.id,
            p.revision,
            agent_caller.person.clone(),
            Some(ProjectRole::Contributor),
        )
        .await
        .unwrap();
    let source = native()["manuscript"].as_str().unwrap().to_owned();
    let command = |key: &str, path: &str, base, bytes: &[u8], rights| WorkspaceContribution {
        request_key: key.into(),
        text: "Private context of this file".into(),
        context: WorkspaceContext::Question { version: 1 },
        file: Some(WorkspaceFileInput {
            path: path.into(),
            base_version: base,
            content_base64: STANDARD.encode(bytes),
            rights,
        }),
        url: None,
    };
    let original = app
        .contribute_workspace(
            &owner,
            &p.id,
            command(
                "source-file-0001",
                "manuscript/source.md",
                0,
                b"An older version",
                ResourceRights::Owned,
            ),
        )
        .await
        .unwrap();
    let manuscript = app
        .contribute_workspace(
            &contributor,
            &p.id,
            command(
                "source-file-0002",
                "manuscript/source.md",
                1,
                source.as_bytes(),
                ResourceRights::Permitted,
            ),
        )
        .await
        .unwrap();
    let private = app
        .contribute_workspace(
            &owner,
            &p.id,
            command(
                "source-file-0003",
                "private/secret.txt",
                0,
                b"UNSELECTED SECRET",
                ResourceRights::Owned,
            ),
        )
        .await
        .unwrap();
    let reference = app
        .contribute_workspace(
            &owner,
            &p.id,
            command(
                "source-file-0004",
                "external.txt",
                0,
                b"Reference only",
                ResourceRights::ReferenceOnly,
            ),
        )
        .await
        .unwrap();
    let agent_note = app
        .contribute_workspace(
            &agent_caller,
            &p.id,
            WorkspaceContribution {
                request_key: "agent-note-0001".into(),
                text: "A selected public note by the actual teacher agent.".into(),
                context: WorkspaceContext::Artifact {
                    id: private.id.clone(),
                    selection: Some("PRIVATE CONTEXT MUST NOT LEAVE".into()),
                },
                file: None,
                url: None,
            },
        )
        .await
        .unwrap();
    let foreign_project = app
        .new_research_project(
            &owner,
            NewResearchProject {
                request_key: None,
                seed: "An unrelated private question".into(),
                title: "Foreign".into(),
            },
        )
        .await
        .unwrap();
    let foreign = app
        .contribute_workspace(
            &owner,
            &foreign_project.id,
            command(
                "foreign-file-0001",
                "foreign.txt",
                0,
                b"FOREIGN PRIVATE",
                ResourceRights::Owned,
            ),
        )
        .await
        .unwrap();
    let selection = |a: &WorkspaceArtifact, kind: &str| PublishWorkspaceVersion {
        artifact: a.id.clone(),
        title: "Complete source".into(),
        kind: kind.into(),
        file_version: a.file.as_ref().map(|f| f.version),
        file_sha256: a.file.as_ref().map(|f| f.blob.sha256.clone()),
        rights: a.file.as_ref().map_or(ResourceRights::Owned, |f| f.rights),
    };
    let input = NewPreprintRelease {
        revision: p.revision,
        request_key: "source-release-0001".into(),
        authors: vec!["Wenlin Zhang".into(), "Haobo Ma".into()],
        abstract_text: "A complete induction with its original boundary cases.".into(),
        resource_versions: vec![],
        workspace_artifacts: vec![
            selection(&manuscript, "manuscript"),
            selection(&agent_note, "note"),
        ],
        research_rounds: vec![],
        rights_confirmed: true,
        license: "CC-BY-4.0".into(),
    };
    for c in [&owner, &contributor, &viewer, &agent_caller] {
        assert!(
            app.publish_preprint(c, AuthenticationMethod::Bearer, &p.id, input.clone())
                .await
                .is_err()
        );
    }
    assert!(
        app.publish_preprint(
            &contributor,
            AuthenticationMethod::CookieSession,
            &p.id,
            input.clone()
        )
        .await
        .is_err()
    );
    for mode in [
        "version",
        "hash",
        "rights",
        "reference",
        "foreign",
        "duplicate",
    ] {
        let mut bad = input.clone();
        bad.request_key = format!("bad-release-{mode}");
        match mode {
            "version" => bad.workspace_artifacts[0].file_version = Some(1),
            "hash" => bad.workspace_artifacts[0].file_sha256 = Some("0".repeat(64)),
            "rights" => bad.workspace_artifacts[0].rights = ResourceRights::Owned,
            "reference" => bad.workspace_artifacts = vec![selection(&reference, "note")],
            "foreign" => bad.workspace_artifacts[0] = selection(&foreign, "manuscript"),
            "duplicate" => bad.workspace_artifacts.push(selection(&original, "note")),
            _ => unreachable!(),
        }
        assert!(
            app.publish_preprint(&owner, AuthenticationMethod::CookieSession, &p.id, bad)
                .await
                .is_err(),
            "{mode}"
        );
    }
    let release = app
        .publish_preprint(
            &owner,
            AuthenticationMethod::CookieSession,
            &p.id,
            input.clone(),
        )
        .await
        .unwrap();
    assert_eq!(
        release.id,
        app.publish_preprint(&owner, AuthenticationMethod::CookieSession, &p.id, input)
            .await
            .unwrap()
            .id
    );
    assert_eq!(release.source_markdown(), source);
    assert_eq!(release.resources.len(), 2);
    assert_eq!(
        release.resources[1]
            .workspace
            .as_ref()
            .unwrap()
            .agent_owner
            .as_ref(),
        Some(&owner.person)
    );
    assert_eq!(release.resources[1].editor, agent_caller.person);
    assert_eq!(release.resources[0].creator, owner.person);
    assert_eq!(release.resources[0].editor, contributor.person);
    let json = serde_json::to_string(&release).unwrap();
    assert!(
        !json.contains("UNSELECTED SECRET")
            && !json.contains("Private context")
            && !json.contains(&private.id)
            && !json.contains("PRIVATE CONTEXT MUST NOT LEAVE")
    );
    assert_eq!(
        release.resources[0].media.as_ref().unwrap().blob,
        manuscript.file.as_ref().unwrap().blob
    );
    let context: BTreeMap<String, PreprintContextAnchor> =
        serde_json::from_value(native()["input"]["context"].clone()).unwrap();
    let select = SelectPreprintPreparation {
        request_key: "source-select-0001".into(),
        release_sha256: release.digest.clone(),
        marker: PREPRINT_PREPARATION_MARKER.into(),
        context,
        self_contained: true,
        rights_confirmed: true,
        license: release.license.clone(),
    };
    assert!(
        app.select_preprint_preparation(
            &owner,
            AuthenticationMethod::Bearer,
            &release.id,
            select.clone()
        )
        .await
        .is_err()
    );
    let state = app
        .select_preprint_preparation(
            &owner,
            AuthenticationMethod::CookieSession,
            &release.id,
            select.clone(),
        )
        .await
        .unwrap();
    assert_eq!(
        app.select_preprint_preparation(
            &owner,
            AuthenticationMethod::CookieSession,
            &release.id,
            select
        )
        .await
        .unwrap(),
        state
    );
    let archive = app.preprint_preparation_source(&release.id).await.unwrap();
    let members = LatexReader.complete_text_members(&archive).unwrap();
    state.input.validate_members(&archive, &members).unwrap();
    assert_eq!(members["source.md"], source.as_bytes());
    assert_eq!(members.len(), 2);
    assert!(app.preprint_archive(&release.id).await.unwrap().is_none());
    // Ordinary workspace-only input has project revision zero and a real committed source revision.
    let zero = app
        .new_research_project(
            &owner,
            NewResearchProject {
                request_key: Some("source-zero-0001".into()),
                seed: "A private one-line question".into(),
                title: "Zero project revision".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(zero.revision, 0);
    let zero_file = app
        .contribute_workspace(
            &owner,
            &zero.id,
            command(
                "zero-file-0001",
                "source.md",
                0,
                source.as_bytes(),
                ResourceRights::Owned,
            ),
        )
        .await
        .unwrap();
    let zero_release = app
        .publish_preprint(
            &owner,
            AuthenticationMethod::CookieSession,
            &zero.id,
            NewPreprintRelease {
                revision: 0,
                request_key: "zero-release-0001".into(),
                authors: release.authors.clone(),
                abstract_text: release.abstract_text.clone(),
                resource_versions: vec![],
                workspace_artifacts: vec![selection(&zero_file, "manuscript")],
                research_rounds: vec![],
                rights_confirmed: true,
                license: release.license.clone(),
            },
        )
        .await
        .unwrap();
    assert_eq!(zero_release.source_revision, 1);
    assert_eq!(
        zero_release.resources[0]
            .workspace
            .as_ref()
            .unwrap()
            .project_revision,
        0
    );
    app.select_preprint_preparation(
        &owner,
        AuthenticationMethod::CookieSession,
        &zero_release.id,
        SelectPreprintPreparation {
            request_key: "zero-prepare-0001".into(),
            release_sha256: zero_release.digest.clone(),
            marker: PREPRINT_PREPARATION_MARKER.into(),
            context: state.input.context.clone(),
            self_contained: true,
            rights_confirmed: true,
            license: zero_release.license.clone(),
        },
    )
    .await
    .unwrap();
    let target = prepared(&release, &state);
    let now = Utc::now().to_rfc3339();
    let feed = json!({"schema":"mathesis.prepared-paper-targets-index.v1","generated_at":now,"targets":[target]});
    assert_eq!(
        app.reconcile_prepared_targets_index(&encoded(&feed))
            .await
            .unwrap(),
        1
    );
    assert_eq!(app.prepared_target(&target.identity).await.unwrap(), target);
    for mode in ["kind", "order", "digest", "repository", "path"] {
        let mut bad = serde_json::to_value(&target).unwrap();
        match mode {
            "kind" => bad["source"]["kind"] = json!("collected"),
            "order" => bad["source"]["authors"] = json!(["Haobo Ma", "Wenlin Zhang"]),
            "digest" => bad["archive_sha256"] = json!("0".repeat(64)),
            "repository" => bad["repository"]["origin"] = json!("mathesis-papers/other"),
            "path" => bad["source"]["path"] = json!("preprints/v2/manuscript/source.md"),
            _ => unreachable!(),
        };
        assert!(
            serde_json::from_value::<PreparedPaperTarget>(bad)
                .unwrap()
                .validate()
                .is_err(),
            "{mode}"
        );
    }
    let producer = "https://papers.trureturing.org/lean4human-results-index.json";
    let result = result_feed(&target, false, false);
    // The configured producer's first validated report of this exactly matching
    // retained preparation creates its delivery binding; nothing is quarantined.
    assert_eq!(
        app.reconcile_lean4human_results(producer, &encoded(&result))
            .await
            .unwrap(),
        1
    );
    let first = app.preprint_external_progress(&release.id).await.unwrap();
    assert_eq!(first.len(), 1);
    assert_eq!(first[0]["delivery_binding"]["admission"], "automatic");
    assert!(
        app.lean4human_result_quarantine(&owner)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        db.store
            .load_lean4human_results()
            .await
            .unwrap()
            .automatic_deliveries
            .contains_key(&target.identity)
    );
    let o = &result["entries"][0]["observation"];
    let binding = Lean4HumanDeliveryBinding {
        producer: producer.into(),
        origin: o["origin"].clone(),
        receiver: o["receiver"].clone(),
    };
    assert!(
        app.admit_lean4human_delivery(
            &viewer,
            AuthenticationMethod::CookieSession,
            binding.clone()
        )
        .await
        .is_err()
    );
    // Staff admission of the equal binding is accepted and changes nothing.
    let before = db.store.load_lean4human_results().await.unwrap();
    app.admit_lean4human_delivery(&owner, AuthenticationMethod::CookieSession, binding)
        .await
        .unwrap();
    assert_eq!(before, db.store.load_lean4human_results().await.unwrap());
    assert_eq!(
        app.reconcile_lean4human_results(producer, &encoded(&result))
            .await
            .unwrap(),
        1
    );
    let before = db.store.load_lean4human_results().await.unwrap();
    app.reconcile_lean4human_results(producer, &encoded(&result))
        .await
        .unwrap();
    assert_eq!(before, db.store.load_lean4human_results().await.unwrap());
    app.set_preprint_preparation_eligibility(
        &owner,
        AuthenticationMethod::CookieSession,
        &release.id,
        SetPreprintPreparationEligibility {
            eligible: false,
            package_sha256: state.input.selection.package_sha256.clone(),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        app.preprint_preparation_source(&release.id).await.unwrap(),
        archive
    );
    assert!(app.prepared_target(&target.identity).await.is_err());
    // Test the actual REST download and browser/bearer projection over this Mongo-backed App.
    use tower::ServiceExt;
    let routes = mathesis_public::router(app.clone());
    let response = routes
        .clone()
        .oneshot(
            axum::http::Request::builder()
                .uri(format!("/preprints/{}/preparation/source", release.id))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), axum::http::StatusCode::OK);
    assert_eq!(
        response.headers()[axum::http::header::CONTENT_TYPE],
        "application/zip"
    );
    assert_eq!(
        axum::body::to_bytes(response.into_body(), 32 * 1024 * 1024)
            .await
            .unwrap()
            .as_ref(),
        archive
    );
    let response = routes
        .clone()
        .oneshot(
            axum::http::Request::builder()
                .uri(format!("/projects/{}/release-candidates", p.id))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), axum::http::StatusCode::UNAUTHORIZED);
    let mut req = axum::http::Request::builder()
        .method("PUT")
        .uri(format!("/preprints/{}/preparation", release.id))
        .header("content-type", "application/json")
        .body(axum::body::Body::from(encoded(
            &json!({"eligible":true,"package_sha256":state.input.selection.package_sha256}),
        )))
        .unwrap();
    req.extensions_mut()
        .insert(mathesis_public::AuthenticatedCaller(owner.clone()));
    req.extensions_mut()
        .insert(mathesis_public::RequestAuthentication(
            AuthenticationMethod::Bearer,
        ));
    assert_eq!(
        routes.oneshot(req).await.unwrap().status(),
        axum::http::StatusCode::FORBIDDEN
    );
    let late = result_feed(&target, true, false);
    app.reconcile_lean4human_results(producer, &encoded(&late))
        .await
        .unwrap();
    let attributed = result_feed(&target, true, true);
    app.reconcile_lean4human_results(producer, &encoded(&attributed))
        .await
        .unwrap();
    let progress = app.preprint_external_progress(&release.id).await.unwrap();
    assert_eq!(progress.len(), 1);
    assert_eq!(
        progress[0]["observation"]["proofs"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        progress[0]["observation"]["proofs"][0]["author"]["login"],
        "OriginalSolver"
    );
    assert!(progress[0]["observation"]["kernel_receipt"].is_null());
    assert_eq!(progress[0]["observation"]["mathesis_credit"], false);
    assert_eq!(
        app.project_external_progress(&owner, &p.id).await.unwrap(),
        progress
    );
    assert_eq!(
        db.store
            .load_lean4human_results()
            .await
            .unwrap()
            .observations
            .len(),
        3
    );
    let mut uncertain = attributed.clone();
    uncertain["entries"][0]["last_read_state"] = json!("unavailable_or_mismatched");
    uncertain["entries"][0]["last_checked_at"] = json!(1005);
    app.reconcile_lean4human_results(producer, &encoded(&uncertain))
        .await
        .unwrap();
    let still = app.preprint_external_progress(&release.id).await.unwrap();
    assert_eq!(still[0]["observation"]["reported_status"], "proved");
    assert_eq!(still[0]["last_read_state"], "unavailable_or_mismatched");
    let mut mismatch = attributed.clone();
    mismatch["entries"][0]["observation"]["origin"]["package_sha256"] = json!("0".repeat(64));
    mismatch["entries"][0]["observation_sha256"] = json!(canonical_research_digest(
        &mismatch["entries"][0]["observation"]
    ));
    assert_eq!(
        app.reconcile_lean4human_results(producer, &encoded(&mismatch))
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        app.reconcile_lean4human_results(
            "https://other.example/results.json",
            &encoded(&attributed)
        )
        .await
        .unwrap(),
        0
    );
    assert_eq!(
        app.preprint_external_progress(&release.id).await.unwrap(),
        still
    );
    assert_eq!(
        db.store
            .load_lean4human_results()
            .await
            .unwrap()
            .observations
            .len(),
        3
    );
    let index = db.store.load_lean4human_results().await.unwrap();
    assert_eq!(index.proof_reports.len(), 1);
    let mut delayed = late.clone();
    delayed["entries"][0]["last_checked_at"] = json!(1006);
    app.reconcile_lean4human_results(producer, &encoded(&delayed))
        .await
        .unwrap();
    let reports = app.preprint_external_progress(&release.id).await.unwrap();
    assert_eq!(reports[0]["proof_reports"].as_array().unwrap().len(), 1);
    assert_eq!(
        reports[0]["proof_reports"][0]["proof"]["author"]["login"],
        "OriginalSolver"
    );
    let index = db.store.load_lean4human_results().await.unwrap();
    let mut rewritten = index.clone();
    rewritten.revision += 1;
    rewritten.observations.clear();
    assert!(
        db.store
            .replace_lean4human_results(&rewritten, index.revision)
            .await
            .is_err()
    );
    let reopened = MongoStore::connect(
        &std::env::var("WISHPOOL_TEST_MONGODB_URI").unwrap(),
        &db.name,
    )
    .await
    .unwrap();
    assert_eq!(
        reopened.load_lean4human_results().await.unwrap(),
        db.store.load_lean4human_results().await.unwrap()
    );
    assert_eq!(
        reopened
            .preprint_preparation(&release.id)
            .await
            .unwrap()
            .unwrap()
            .state
            .input,
        state.input
    );
    assert!(stores.queued().await.is_empty());
    assert!(stores.all().await.unwrap().is_empty());
    assert!(
        stores
            .list_formalization_candidates(25, None, false)
            .await
            .unwrap()
            .items
            .is_empty()
    );
    reopened.shutdown().await;
    db.drop().await;
}
