use super::*;
use crate::{
    app::exploration_authorized,
    ports::{ExplorationStore, SubmissionFilter, SubmissionStore},
};
use serde_json::json;

fn question() -> NewResearchProject {
    NewResearchProject {
        request_key: None,
        seed: "Can every finite connected simple graph be colored with two colors?".into(),
        title: String::new(),
    }
}
fn request(p: &ResearchProject, key: &str) -> NewExplorationRun {
    NewExplorationRun {
        revision: p.revision,
        request_key: key.into(),
        rounds: 2,
        minutes: 15,
        processing_request: AI_PROCESSING_REQUEST_VERSION.into(),
    }
}
fn resource(p: &ResearchProject) -> NewProjectResource {
    NewProjectResource {
        revision: p.revision,
        id: None,
        title: "Graph notes".into(),
        kind: "note".into(),
        text: "Consider a triangle.".into(),
        url: None,
        rights: ResourceRights::Owned,
    }
}
fn result() -> ExplorationRound {
    ExplorationRound {
        completed_at: None,
        summary: "The triangle is a counterexample candidate.".into(),
        assumptions: vec!["Simple graph".into()],
        findings: vec!["Reasoning only; no independent computation or verifier receipt.".into()],
        next_steps: vec!["Explore trees.".into()],
        limits: vec!["Engineering fixture, not mathematical validation".into()],
    }
}
fn publication(p: &ResearchProject) -> NewPreprintRelease {
    NewPreprintRelease {
        workspace_artifacts: vec![],
        revision: p.revision,
        request_key: "release-request-1".into(),
        authors: vec!["A. Author".into()],
        abstract_text: "An exploratory question about graph coloring.".into(),
        resource_versions: vec![],
        research_rounds: vec![],
        rights_confirmed: true,
        license: "CC-BY-4.0".into(),
    }
}

#[tokio::test]
async fn one_sentence_is_durable_without_a_manuscript_and_execution_is_explicit_and_idempotent() {
    let w = World::new().await;
    let owner = w.person("author", &[]).await;
    let p = w
        .app
        .new_research_project(&owner, question())
        .await
        .unwrap();
    assert!(!p.processing_allowed);
    assert!(w.stores.take_job().await.is_none());
    assert!(
        SubmissionStore::list(w.stores.as_ref(), &SubmissionFilter::default(), 10, None)
            .await
            .unwrap()
            .items
            .is_empty()
    );
    let input = request(&p, "research-request-1");
    let run = w
        .app
        .start_exploration(&owner, &p.id, input.clone())
        .await
        .unwrap();
    let retry = w
        .app
        .start_exploration(&owner, &p.id, input.clone())
        .await
        .unwrap();
    assert_eq!(run.id, retry.id);
    assert_eq!(
        w.app
            .exploration_runs(&owner, &p.id, None, None)
            .await
            .unwrap()
            .items
            .len(),
        1
    );
    assert_eq!(
        w.stores.take_job().await.unwrap().kind,
        JobKind::Exploration
    );
    let mut changed = input;
    changed.rounds = 3;
    assert!(matches!(
        w.app.start_exploration(&owner, &p.id, changed).await,
        Err(CoreError::Conflict(_))
    ));
}

#[tokio::test]
async fn an_inserted_but_not_bound_run_is_recovered_by_exact_author_retry() {
    let w = World::new().await;
    let owner = w.person("author", &[]).await;
    let p = w
        .app
        .new_research_project(&owner, question())
        .await
        .unwrap();
    let input = request(&p, "research-request-1");
    let r = w
        .app
        .start_exploration(&owner, &p.id, input.clone())
        .await
        .unwrap();
    let mut restored = p.clone();
    restored.revision += 1;
    ExplorationStore::replace_project(w.stores.as_ref(), &restored, 1)
        .await
        .unwrap();
    // Restore the exact pre-binding revision to model the insert-before-CAS crash.
    w.stores
        .projects
        .lock()
        .await
        .insert(p.id.clone(), p.clone());
    let retry = w.app.start_exploration(&owner, &p.id, input).await.unwrap();
    assert_eq!(r.id, retry.id);
    assert_eq!(
        w.app
            .research_project(&owner, &p.id)
            .await
            .unwrap()
            .active_run
            .as_deref(),
        Some(r.id.as_str())
    );
}

#[tokio::test]
async fn collaborators_cannot_spend_publish_read_private_reviews_or_edit_anothers_resources() {
    let w = World::new().await;
    let owner = w.person("owner", &[]).await;
    let contributor = w.person("contributor", &[]).await;
    let outsider = w.person("outsider", &[]).await;
    let p = w
        .app
        .new_research_project(&owner, question())
        .await
        .unwrap();
    assert!(matches!(
        w.app.research_project(&outsider, &p.id).await,
        Err(CoreError::NotFound { .. })
    ));
    let p = w
        .app
        .add_project_resource(&owner, &p.id, resource(&p))
        .await
        .unwrap();
    let p = w
        .app
        .set_project_member(
            &owner,
            &p.id,
            p.revision,
            contributor.person.clone(),
            Some(ProjectRole::Contributor),
        )
        .await
        .unwrap();
    assert!(
        w.app
            .start_exploration(&contributor, &p.id, request(&p, "research-request-1"))
            .await
            .is_err()
    );
    assert!(
        w.app
            .publish_preprint(
                &contributor,
                AuthenticationMethod::CookieSession,
                &p.id,
                publication(&p)
            )
            .await
            .is_err()
    );
    let mut input = resource(&p);
    input.id = Some(p.resources[0].id.clone());
    assert!(
        w.app
            .add_project_resource(&contributor, &p.id, input)
            .await
            .is_err()
    );
    let p = w
        .app
        .add_project_resource(&contributor, &p.id, resource(&p))
        .await
        .unwrap();
    let own = p.resources.last().unwrap();
    let mut input = resource(&p);
    input.id = Some(own.id.clone());
    input.text = "Revised contribution".into();
    let p = w
        .app
        .add_project_resource(&contributor, &p.id, input)
        .await
        .unwrap();
    assert_eq!(p.resources.last().unwrap().creator, contributor.person);
    let p = w
        .app
        .set_project_member(&owner, &p.id, p.revision, contributor.person.clone(), None)
        .await
        .unwrap();
    assert!(matches!(
        w.app
            .exploration_runs(&contributor, &p.id, None, None)
            .await,
        Err(CoreError::NotFound { .. })
    ));
    assert!(
        w.app
            .submission(&contributor, &SubmissionId::from(p.id.clone()))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn stopping_revokes_new_work_preserves_receipts_and_never_relabels_an_old_goal() {
    let w = World::new().await;
    let owner = w.person("owner", &[]).await;
    let reviewer = w.person("worker", &[Role::Reviewer]).await;
    let p = w
        .app
        .new_research_project(&owner, question())
        .await
        .unwrap();
    let r = w
        .app
        .start_exploration(&owner, &p.id, request(&p, "research-request-1"))
        .await
        .unwrap();
    w.app
        .save_exploration_progress(
            &reviewer,
            &r.id,
            0,
            &json!(null),
            json!({"agent_id":"saved-agent","response_id":"saved-response"}),
        )
        .await
        .unwrap();
    let p = w.app.research_project(&owner, &p.id).await.unwrap();
    let p = w
        .app
        .edit_research_project(
            &owner,
            &p.id,
            EditResearchProject {
                revision: p.revision,
                title: p.title,
                seed: "What about finite trees?".into(),
            },
        )
        .await
        .unwrap();
    let (_, stored) = w.app.exploration_execution(&reviewer, &r.id).await.unwrap();
    assert_eq!(stored.input.seed_revision, 1);
    assert_eq!(p.seed_revision, 2);
    w.app
        .control_exploration(&owner, &p.id, &r.id, false)
        .await
        .unwrap();
    let (p, stored) = w.app.exploration_execution(&reviewer, &r.id).await.unwrap();
    assert!(!exploration_authorized(&p, &stored, chrono::Utc::now()));
    assert!(
        w.app
            .finish_exploration_round(&reviewer, &r.id, 0, result())
            .await
            .is_err()
    );
    assert!(
        w.app
            .control_exploration(&owner, &p.id, &r.id, true)
            .await
            .is_err()
    );
    w.app
        .save_exploration_progress(
            &reviewer,
            &r.id,
            0,
            &stored.progress,
            json!({"deleted":true,"agent_id":"saved-agent"}),
        )
        .await
        .unwrap();
    let view = serde_json::to_value(
        w.app
            .exploration_runs(&owner, &p.id, None, None)
            .await
            .unwrap(),
    )
    .unwrap();
    assert!(!view.to_string().contains("saved-agent"));
}

#[tokio::test]
async fn bounded_rounds_keep_evidence_and_provider_history_and_feed_the_next_run() {
    let w = World::new().await;
    let owner = w.person("owner", &[]).await;
    let reviewer = w.person("worker", &[Role::Reviewer]).await;
    let p = w
        .app
        .new_research_project(&owner, question())
        .await
        .unwrap();
    let r = w
        .app
        .start_exploration(&owner, &p.id, request(&p, "research-request-1"))
        .await
        .unwrap();
    assert!(
        w.app
            .finish_exploration_round(&reviewer, &r.id, 0, result())
            .await
            .unwrap()
    );
    assert!(
        w.app
            .finish_exploration_round(&reviewer, &r.id, 0, result())
            .await
            .is_err()
    );
    assert!(
        !w.app
            .finish_exploration_round(&reviewer, &r.id, 1, result())
            .await
            .unwrap()
    );
    let (_, stored) = w.app.exploration_execution(&reviewer, &r.id).await.unwrap();
    assert_eq!(stored.state, ExplorationState::Completed);
    assert_eq!(stored.rounds.len(), 2);
    assert_eq!(stored.provider_history.len(), 2);
    let p = w.app.research_project(&owner, &p.id).await.unwrap();
    let next = w
        .app
        .start_exploration(&owner, &p.id, request(&p, "research-request-2"))
        .await
        .unwrap();
    let (_, stored) = w
        .app
        .exploration_execution(&reviewer, &next.id)
        .await
        .unwrap();
    assert_eq!(stored.input.prior_findings.len(), 1);
    assert_eq!(stored.input.prior_findings[0].rounds.len(), 2);
}

#[tokio::test]
async fn public_preprint_freezes_selected_versions_without_review_acceptance_or_private_inputs() {
    let w = World::new().await;
    let owner = w.person("owner", &[]).await;
    let p = w
        .app
        .new_research_project(&owner, question())
        .await
        .unwrap();
    let p = w
        .app
        .add_project_resource(&owner, &p.id, resource(&p))
        .await
        .unwrap();
    let mut private = resource(&p);
    private.title = "Private draft".into();
    private.text = "PRIVATE-RESEARCH-NOTE".into();
    let p = w
        .app
        .add_project_resource(&owner, &p.id, private)
        .await
        .unwrap();
    let mut input = publication(&p);
    input.resource_versions = vec![format!("{}@1", p.resources[0].id)];
    assert!(
        w.app
            .publish_preprint(&owner, AuthenticationMethod::Bearer, &p.id, input.clone())
            .await
            .is_err()
    );
    let release = w
        .app
        .publish_preprint(
            &owner,
            AuthenticationMethod::CookieSession,
            &p.id,
            input.clone(),
        )
        .await
        .unwrap();
    let retry = w
        .app
        .publish_preprint(&owner, AuthenticationMethod::CookieSession, &p.id, input)
        .await
        .unwrap();
    assert_eq!(release.id, retry.id);
    assert!(
        !serde_json::to_string(&release)
            .unwrap()
            .contains("PRIVATE-RESEARCH-NOTE")
    );
    assert_eq!(release.resources.len(), 1);
    assert!(!release.digest.is_empty());
    let mut edit = resource(&p);
    edit.id = Some(p.resources[0].id.clone());
    edit.text = "New content".into();
    w.app
        .add_project_resource(&owner, &p.id, edit)
        .await
        .unwrap();
    let public = w.app.preprint_release(&release.id).await.unwrap();
    assert_eq!(public.resources[0].text, "Consider a triangle.");
    assert_eq!(public.digest, release.digest);
}

#[tokio::test]
async fn reference_only_copyrighted_contents_cannot_be_republished_and_text_edits_retain_media() {
    let w = World::new().await;
    let owner = w.person("owner", &[]).await;
    let p = w
        .app
        .new_research_project(&owner, question())
        .await
        .unwrap();
    let p = w
        .app
        .add_project_media(
            &owner,
            &p.id,
            resource(&p),
            "figure.png".into(),
            b"\x89PNG\r\n\x1a\nexample".to_vec(),
        )
        .await
        .unwrap();
    let mut edit = resource(&p);
    edit.id = Some(p.resources[0].id.clone());
    edit.rights = ResourceRights::ReferenceOnly;
    let p = w
        .app
        .add_project_resource(&owner, &p.id, edit)
        .await
        .unwrap();
    assert_eq!(
        p.resources[0].media.as_ref().unwrap().blob.id,
        p.resources[1].media.as_ref().unwrap().blob.id
    );
    let mut input = publication(&p);
    input.resource_versions = vec![format!("{}@2", p.resources[1].id)];
    assert!(
        w.app
            .publish_preprint(&owner, AuthenticationMethod::CookieSession, &p.id, input)
            .await
            .is_err()
    );
    assert_eq!(
        crate::app::passive_media_type(b"<svg onload='alert(1)'>"),
        "application/octet-stream"
    );
}

#[tokio::test]
async fn stopped_requests_do_not_reset_the_rolling_execution_limit_or_grant_new_budget() {
    let stores = Arc::new(MemoryStores::default());
    let w = World {
        app: App::with_attempt_limit(
            stores.ports(Arc::new(SystemClock), Arc::new(FakeReader)),
            Policy::default(),
            BTreeSet::new(),
            1,
        ),
        stores,
    };
    let owner = w.person("owner", &[]).await;
    let p = w
        .app
        .new_research_project(&owner, question())
        .await
        .unwrap();
    let input = request(&p, "research-request-1");
    let run = w
        .app
        .start_exploration(&owner, &p.id, input.clone())
        .await
        .unwrap();
    w.app
        .control_exploration(&owner, &p.id, &run.id, false)
        .await
        .unwrap();
    assert_eq!(
        w.app
            .start_exploration(&owner, &p.id, input)
            .await
            .unwrap()
            .id,
        run.id
    );
    let p = w.app.research_project(&owner, &p.id).await.unwrap();
    assert!(matches!(
        w.app
            .start_exploration(&owner, &p.id, request(&p, "research-request-2"))
            .await,
        Err(CoreError::Conflict(_))
    ));
}
#[tokio::test]
async fn github_access_requires_a_verified_numeric_account_and_live_editor_membership() {
    let w = World::new().await;
    let owner = w.person("owner", &[]).await;
    let editor = w.person("editor", &[]).await;
    let p = w
        .app
        .new_research_project(&owner, question())
        .await
        .unwrap();
    assert!(
        w.app
            .set_project_repository_access(&owner, &p.id, p.revision, vec![owner.person.clone()])
            .await
            .is_err()
    );
    let verified = VerifiedIdentity {
        subject: owner.person.clone(),
        name: None,
        email: None,
        picture: None,
    };
    w.app
        .bind_verified_github(
            &verified,
            GithubIdentity {
                id: 123,
                login: "author".into(),
                verified_at: chrono::Utc::now(),
            },
        )
        .await
        .unwrap();
    let other = VerifiedIdentity {
        subject: editor.person.clone(),
        ..verified.clone()
    };
    assert!(
        w.app
            .bind_verified_github(
                &other,
                GithubIdentity {
                    id: 123,
                    login: "renamed-author".into(),
                    verified_at: chrono::Utc::now()
                }
            )
            .await
            .is_err()
    );
    w.app
        .bind_verified_github(
            &other,
            GithubIdentity {
                id: 456,
                login: "editor".into(),
                verified_at: chrono::Utc::now(),
            },
        )
        .await
        .unwrap();
    let p = w
        .app
        .set_project_member(
            &owner,
            &p.id,
            p.revision,
            editor.person.clone(),
            Some(ProjectRole::Editor),
        )
        .await
        .unwrap();
    let p = w
        .app
        .set_project_repository_access(
            &owner,
            &p.id,
            p.revision,
            vec![owner.person.clone(), editor.person.clone()],
        )
        .await
        .unwrap();
    let release = w
        .app
        .publish_preprint(
            &owner,
            AuthenticationMethod::CookieSession,
            &p.id,
            publication(&p),
        )
        .await
        .unwrap();
    assert_eq!(
        w.app
            .preprint_repository_access(&release.id)
            .await
            .unwrap()
            .maintainers
            .len(),
        2
    );
    w.app
        .set_project_member(&owner, &p.id, p.revision, editor.person.clone(), None)
        .await
        .unwrap();
    let plan = w.app.preprint_repository_access(&release.id).await.unwrap();
    assert_eq!(plan.maintainers.len(), 1);
    assert_eq!(plan.maintainers[0].id, 123);
}
#[test]
fn canonical_preprint_fingerprints_ignore_object_insertion_order_and_bind_array_order() {
    let a: serde_json::Value = serde_json::from_str(r#"{"z":{"b":2,"a":1},"a":[2,1]}"#).unwrap();
    let b: serde_json::Value = serde_json::from_str(r#"{"a":[2,1],"z":{"a":1,"b":2}}"#).unwrap();
    assert_eq!(canonical_research_digest(&a), canonical_research_digest(&b));
    assert_ne!(
        canonical_research_digest(&a),
        canonical_research_digest(&json!({"a":[1,2],"z":{"a":1,"b":2}}))
    );
}

#[tokio::test]
async fn selected_rounds_publish_citations_and_pins_without_external_excerpts() {
    let w = World::new().await;
    let owner = w.person("owner", &[]).await;
    let reviewer = w.person("worker", &[Role::Reviewer]).await;
    let p = w
        .app
        .new_research_project(&owner, question())
        .await
        .unwrap();
    let run = w
        .app
        .start_exploration(&owner, &p.id, request(&p, "citation-test"))
        .await
        .unwrap();
    w.app.save_exploration_evidence(&reviewer, &run.id, ExplorationEvidence {
        query: "graph coloring".into(), observed_at: chrono::Utc::now(),
        literature: json!({"status":"retrieved","response_sha256":"literature-pin","sources":[{"id":"crossref:1","title":"Graph result","doi":"10.1234/graph","url":"https://doi.org/10.1234/graph","abstract":"EXTERNAL-ABSTRACT","full_text_opened":false}]}),
        formalization: json!({"status":"retrieved","publication":{"source_commit":"source-pin"},"index_revision":"index-pin","result":{"hits":[{"module_path":"Graph/Coloring.lean","source_sha256":"module-pin","source_excerpt":"EXTERNAL-SOURCE-EXCERPT","declarations":[{"identity":{"name_key":"Graph.color"},"name":"Graph.color","kind":"theorem","extra":"EXTERNAL-DECLARATION"}]}]}}),
    }).await.unwrap();
    w.app
        .finish_exploration_round(&reviewer, &run.id, 0, result())
        .await
        .unwrap();
    let p = w.app.research_project(&owner, &p.id).await.unwrap();
    let mut input = publication(&p);
    input.research_rounds = vec![format!("{}@1", run.id)];
    let release = w
        .app
        .publish_preprint(&owner, AuthenticationMethod::CookieSession, &p.id, input)
        .await
        .unwrap();
    let note = &release.resources[0].text;
    for expected in [
        "10.1234/graph",
        "https://doi.org/10.1234/graph",
        "source-pin",
        "index-pin",
        "Graph/Coloring.lean",
        "Graph.color",
        "literature-pin",
    ] {
        assert!(note.contains(expected), "{expected}");
    }
    for excluded in [
        "EXTERNAL-ABSTRACT",
        "EXTERNAL-SOURCE-EXCERPT",
        "EXTERNAL-DECLARATION",
    ] {
        assert!(!note.contains(excluded), "{excluded}");
    }
    assert_eq!(release.digest, release.content_digest());
}

#[tokio::test]
async fn publication_enforces_total_selection_and_media_limits_before_storage() {
    let w = World::new().await;
    let owner = w.person("owner", &[]).await;
    let mut p = w
        .app
        .new_research_project(&owner, question())
        .await
        .unwrap();
    let mut input = publication(&p);
    input.research_rounds = vec!["missing@1".into(); 101];
    assert!(
        w.app
            .publish_preprint(&owner, AuthenticationMethod::CookieSession, &p.id, input)
            .await
            .unwrap_err()
            .to_string()
            .contains("100")
    );
    // Stored metadata models three individually valid files without allocating
    // their bytes: the aggregate public package must still reject 90 MiB.
    for n in 0..3 {
        p.resources.push(ProjectResource {
            workspace: None,
            id: format!("media-{n}"),
            version: 1,
            title: "Media".into(),
            kind: "media".into(),
            text: String::new(),
            url: None,
            rights: ResourceRights::Owned,
            media: Some(ProjectMedia {
                filename: "file.bin".into(),
                content_type: "application/octet-stream".into(),
                blob: BlobRef {
                    id: format!("blob-{n}"),
                    bytes: 30 * 1024 * 1024,
                    sha256: "a".repeat(64),
                },
            }),
            creator: owner.person.clone(),
            editor: owner.person.clone(),
            created_at: chrono::Utc::now(),
        });
    }
    p.revision += 1;
    ExplorationStore::replace_project(w.stores.as_ref(), &p, 0)
        .await
        .unwrap();
    let mut input = publication(&p);
    input.resource_versions = p.resources.iter().map(|r| format!("{}@1", r.id)).collect();
    assert!(
        w.app
            .publish_preprint(&owner, AuthenticationMethod::CookieSession, &p.id, input)
            .await
            .unwrap_err()
            .to_string()
            .contains("64 MiB")
    );
    assert!(
        w.app
            .preprint_releases(None, None, None)
            .await
            .unwrap()
            .items
            .is_empty()
    );
}

#[tokio::test]
async fn existing_paper_permissions_require_linked_authors_and_pin_numeric_accounts() {
    use crate::ports::RecordStore;
    let w = World::new().await;
    let owner = w.person("owner", &[]).await;
    let other = w.person("other", &[]).await;
    let mut s = w.submit(&owner, "t", false).await;
    let update = |revision, maintainers| RepositoryAccessUpdate {
        revision,
        maintainers,
    };
    assert!(
        w.app
            .set_paper_repository_access(&other, &s.id, update(s.revision, vec![]))
            .await
            .is_err()
    );
    assert!(
        w.app
            .set_paper_repository_access(
                &owner,
                &s.id,
                update(s.revision, vec![owner.person.clone()])
            )
            .await
            .is_err()
    );
    let identity = VerifiedIdentity {
        subject: owner.person.clone(),
        name: None,
        email: None,
        picture: None,
    };
    w.app
        .bind_verified_github(
            &identity,
            GithubIdentity {
                id: 123,
                login: "author".into(),
                verified_at: chrono::Utc::now(),
            },
        )
        .await
        .unwrap();
    assert!(
        w.app
            .set_paper_repository_access(
                &owner,
                &s.id,
                update(s.revision, vec![other.person.clone()])
            )
            .await
            .is_err()
    );
    s = w
        .app
        .set_paper_repository_access(
            &owner,
            &s.id,
            update(s.revision, vec![owner.person.clone()]),
        )
        .await
        .unwrap();
    let record = Record {
        kind: SubmissionKind::Paper,
        id: "WP-2026-0099".into(),
        publication: None,
        submission: s.id.clone(),
        title: s.title.clone(),
        authors: s.authors.clone(),
        basis: AdmissionBasis::EscapeWitness,
        accepted_by: owner.person.clone(),
        accepted_at: chrono::Utc::now(),
    };
    RecordStore::insert(w.stores.as_ref(), &record)
        .await
        .unwrap();
    let plan = w.app.paper_repository_access(&record.id).await.unwrap();
    assert_eq!(plan.maintainers[0].id, 123);
    w.app
        .bind_verified_github(
            &identity,
            GithubIdentity {
                id: 456,
                login: "new-account".into(),
                verified_at: chrono::Utc::now(),
            },
        )
        .await
        .unwrap();
    let plan = w.app.paper_repository_access(&record.id).await.unwrap();
    assert!(plan.maintainers.is_empty());
    assert_eq!(plan.managed_identities[0].id, 123);
    assert!(
        !serde_json::to_string(&plan)
            .unwrap()
            .contains("A Theorem body")
    );
    s = w
        .app
        .set_paper_repository_access(
            &owner,
            &s.id,
            update(s.revision, vec![owner.person.clone()]),
        )
        .await
        .unwrap();
    let plan = w.app.paper_repository_access(&record.id).await.unwrap();
    assert_eq!(plan.maintainers[0].id, 456);
    assert_eq!(plan.managed_identities.len(), 2);
    assert!(
        w.app
            .set_paper_repository_access(&owner, &s.id, update(s.revision - 1, vec![]))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn empty_retries_do_not_hide_useful_findings_and_context_omissions_are_explicit() {
    let w = World::new().await;
    let owner = w.person("owner", &[]).await;
    let reviewer = w.person("worker", &[Role::Reviewer]).await;
    let mut p = w
        .app
        .new_research_project(&owner, question())
        .await
        .unwrap();
    let first = w
        .app
        .start_exploration(&owner, &p.id, request(&p, "first-findings"))
        .await
        .unwrap();
    w.app
        .finish_exploration_round(&reviewer, &first.id, 0, result())
        .await
        .unwrap();
    w.app
        .control_exploration(&owner, &p.id, &first.id, false)
        .await
        .unwrap();
    for n in 0..2 {
        p = w.app.research_project(&owner, &p.id).await.unwrap();
        let empty = w
            .app
            .start_exploration(&owner, &p.id, request(&p, &format!("empty-retry-{n}")))
            .await
            .unwrap();
        w.app
            .control_exploration(&owner, &p.id, &empty.id, false)
            .await
            .unwrap();
    }
    p = w.app.research_project(&owner, &p.id).await.unwrap();
    let next = w
        .app
        .start_exploration(&owner, &p.id, request(&p, "continue-after-failures"))
        .await
        .unwrap();
    let (_, stored) = w
        .app
        .exploration_execution(&reviewer, &next.id)
        .await
        .unwrap();
    assert_eq!(stored.input.prior_findings[0].run, first.id);
    w.app
        .control_exploration(&owner, &p.id, &next.id, false)
        .await
        .unwrap();
    // Two large saved histories can exceed the model input bound even when
    // the current question is short. Keep newest complete rounds, without
    // truncating or relabelling any saved historical result.
    let mut saved = ExplorationStore::run(w.stores.as_ref(), &first.id)
        .await
        .unwrap()
        .unwrap();
    let mut large = result();
    large.summary = "x".repeat(29_000);
    large.findings = vec!["y".repeat(29_000)];
    saved.rounds = vec![large; 5];
    let expected = saved.revision;
    saved.revision += 1;
    ExplorationStore::replace_run(w.stores.as_ref(), &saved, expected)
        .await
        .unwrap();
    let mut another = saved.clone();
    another.id = crate::ids::new_uuid();
    another.request_key = "large-history".into();
    ExplorationStore::insert_run(w.stores.as_ref(), &another)
        .await
        .unwrap();
    p = w.app.research_project(&owner, &p.id).await.unwrap();
    let next = w
        .app
        .start_exploration(&owner, &p.id, request(&p, "bounded-context"))
        .await
        .unwrap();
    let (_, stored) = w
        .app
        .exploration_execution(&reviewer, &next.id)
        .await
        .unwrap();
    assert!(serde_json::to_vec(&stored.input).unwrap().len() <= 512 * 1024);
    assert!(
        stored
            .input
            .history_limits
            .iter()
            .any(|s| s.contains("omitted"))
    );
    assert_eq!(
        ExplorationStore::run(w.stores.as_ref(), &first.id)
            .await
            .unwrap()
            .unwrap()
            .rounds
            .len(),
        5
    );
}
