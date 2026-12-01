use super::*;
use crate::ports::CollectedPaperStore;
use serde_json::json;
use sha2::Digest;

#[tokio::test]
async fn public_reading_keeps_source_questions_and_version_bound_requests_without_guessing_proofs()
{
    let mut w = World::new().await;
    w.app = App::with_internal_accounts(
        w.stores.ports(Arc::new(SystemClock), Arc::new(FakeReader)),
        Policy::default(),
        BTreeSet::new(),
        1,
        BTreeSet::from(["publisher".into()]),
    );
    let owner = w.person("publisher", &[]).await;
    let (mut delivery, pdf, source) = super::collected::package(1);
    delivery.paper.lean = Some(CollectedLean {
        url: format!(
            "https://github.com/the-omega-institute/trureturing/blob/{}/Proof.lean",
            "a".repeat(40)
        ),
        revision: "a".repeat(40),
    });
    w.app
        .collect_pre_reviewed(&owner, delivery, pdf, source)
        .await
        .unwrap();
    let source = w.stores.get("a-note", Some(1)).await.unwrap().unwrap();
    let revision = source.source_index.as_ref().unwrap().revision;
    w.stores
        .save_source_index(
            "a-note",
            1,
            &CollectedSourceIndex {
                revision: revision + 1,
                source_sha256: source.source.sha256,
                bibliography: None,
                limitations: vec![],
                results: Some(CollectedResults {
                    statements: vec![
                        CollectedStatement {
                            id: "result".into(),
                            kind: ClaimKind::Theorem,
                            name: "Theorem 1".into(),
                            title: Some("A precise bound".into()),
                            statement: "The finite bound holds.".into(),
                            section: None,
                        },
                        CollectedStatement {
                            id: "question".into(),
                            kind: ClaimKind::Conjecture,
                            name: "Question 2".into(),
                            title: None,
                            statement: "Does the bound extend?".into(),
                            section: None,
                        },
                    ],
                    ..Default::default()
                }),
            },
            revision,
        )
        .await
        .unwrap();
    let mut requests = vec![];
    for number in 1..=3 {
        requests.push(SharedFormalizationRequest {
            priority: None,
            source_digest: String::new(),
            curated_target: None,
            number,
            title: "A precise bound".into(),
            body: "A formalization target.".into(),
            comments: vec![],
            url: format!("https://github.com/{REQUEST_REPOSITORY}/issues/{number}"),
            state: if number == 1 { "merged" } else { "open" }.into(),
            updated_at: chrono::Utc::now(),
            requested_by: "publisher".into(),
            claimants: vec![],
            completions: if number == 1 {
                vec![RequestCompletion {
                    url: "https://github.com/the-omega-institute/trureturing/pull/1".into(),
                    revision: "a".repeat(40),
                    merged_at: chrono::Utc::now(),
                    contributor: RequestContributor {
                        id: None,
                        login: "contributor".into(),
                        url: "https://github.com/contributor".into(),
                        agent: false,
                    },
                    ranked: false,
                    proof_origin: None,
                    paper_export: None,
                }]
            } else {
                vec![]
            },
            paper_repository: (number == 2)
                .then(|| "https://github.com/mathesis-papers/paper".into()),
            lean_source: None,
            contribution_target: None,
            admitted_target: None,
        });
    }
    w.app
        .replace_shared_formalization_requests(
            &SharedRequestsSnapshot {
                revision: 1,
                observed_at: Some(chrono::Utc::now()),
                requests,
            },
            0,
        )
        .await
        .unwrap();
    let materials = json!({"schema":"mathesis.materials-index.v1","generated_at":"2026-11-24T00:00:00Z","entries":[{
        "kind":"collected","id":"a-note","version":1,
        "repository_url":"https://github.com/mathesis-papers/paper", "site_url":"https://papers.trureturing.org/paper/", "reading":{}, "slides":[], "visualizations":[],
        "formalization_requests":[{"label":"A precise bound","url":format!("https://github.com/{REQUEST_REPOSITORY}/issues/1")}]
    }]});
    w.app
        .reconcile_materials_index(&serde_json::to_vec(&materials).unwrap())
        .await
        .unwrap();
    let reading = w.app.paper_research("a-note", Some(1)).await.unwrap();
    assert_eq!(reading.results.len(), 1);
    assert_eq!(reading.results[0].name, "A precise bound");
    assert_eq!(
        reading.results[0].state, "published",
        "a source link or merged PR is not a proof receipt"
    );
    assert_eq!(reading.questions.len(), 1);
    assert!(reading.lean_source.is_some());
    assert_eq!(
        reading.requests.len(),
        2,
        "same title on another issue must not join"
    );
    assert_eq!(reading.requests[0].association, "paper_link");
    assert_eq!(reading.requests[1].association, "repository");
    assert!(w.app.paper_research("a-note", Some(2)).await.is_err());
    assert!(w.app.paper_research("missing", None).await.is_err());
    let (delivery, pdf, source) = super::collected::package(2);
    w.app
        .collect_pre_reviewed(&owner, delivery, pdf, source)
        .await
        .unwrap();
    let historical = w.app.paper_research("a-note", Some(1)).await.unwrap();
    assert_eq!(historical.results.len(), 1);
    assert!(
        historical.requests.is_empty(),
        "historical source must not inherit current request associations"
    );
    let latest = w.app.paper_research("a-note", None).await.unwrap();
    assert_eq!(latest.version, 2);
    assert!(latest.requests.is_empty());
}

#[tokio::test]
async fn paper_targets_join_only_their_public_edition() {
    struct MemberReader;
    impl PaperReader for MemberReader {
        fn read(&self, bytes: &[u8], filename: &str) -> Result<ReadPaper, String> {
            FakeReader.read(bytes, filename)
        }
        fn files(
            &self,
            _bytes: &[u8],
            _filename: &str,
        ) -> Result<std::collections::BTreeMap<String, Vec<u8>>, String> {
            Ok(std::collections::BTreeMap::from([
                ("note.tex".into(), b"member bytes".to_vec()),
                ("source.tex".into(), b"member bytes".to_vec()),
            ]))
        }
    }
    let mut w = World::new().await;
    w.app = App::with_internal_accounts(
        w.stores
            .ports(Arc::new(SystemClock), Arc::new(MemberReader)),
        Policy::default(),
        BTreeSet::new(),
        1,
        BTreeSet::from(["publisher".into()]),
    );
    let owner = w.person("publisher", &[]).await;
    let (delivery, pdf, source) = super::collected::package(1);
    let archive = delivery.review.source_sha256.clone();
    w.app
        .collect_pre_reviewed(&owner, delivery, pdf, source)
        .await
        .unwrap();
    let fixture: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/paper-targets-catalog-feed.json"
    )))
    .unwrap();
    let mut target: PaperProofTarget =
        serde_json::from_value(fixture["targets"][0].clone()).unwrap();
    target.work = "a-note".into();
    target.source_sha256 = archive.clone();
    target.source_blob_sha256 = archive;
    let mut other = target.clone();
    other.identity = "fixture-owner/example/other".into();
    other.version = 2;
    let mut unbound = target.clone();
    unbound.identity = "fixture-owner/example/unbound".into();
    unbound.source_blob_sha256 = "f".repeat(64);
    let mut member = target.clone();
    member.identity = "fixture-owner/example/member".into();
    member.source_url = format!(
        "{}/blob/{}/versions/v1/manuscript/note.tex",
        member.repository_url,
        "b".repeat(40)
    );
    member.source_blob_sha256 = format!("{:x}", sha2::Sha256::digest(b"member bytes"));
    let mut wrong_version = member.clone();
    wrong_version.identity = "fixture-owner/example/wrong-version".into();
    wrong_version.source_url = wrong_version
        .source_url
        .replace("versions/v1/", "versions/v2/");
    let mut wrong_archive_version = wrong_version.clone();
    wrong_archive_version.identity = "fixture-owner/example/wrong-archive-version".into();
    wrong_archive_version.source_blob_sha256 = target.source_sha256.clone();
    let mut aliased = member.clone();
    aliased.identity = "fixture-owner/example/aliased".into();
    // Actual canonical 737 identities with a separate synthetic archive reader:
    // this checks projection/publication fencing, not mathematical admission.
    let actual: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/request-737-alias.json"
    )))
    .unwrap();
    let canonical: SharedFormalizationRequest =
        serde_json::from_value(actual["canonical"].clone()).unwrap();
    aliased.environment = actual["paper_source"]["environment"].clone();
    aliased.target_sha256 = Some(
        actual["prepared_target"]["target_digest"]
            .as_str()
            .unwrap()
            .into(),
    );
    aliased.request_alias = Some(PaperRequestAlias {
        request: 737,
        request_source_digest: canonical.source_digest.clone(),
        target_digest: aliased.target_sha256.clone().unwrap(),
    });
    let observed_at = chrono::Utc::now();
    w.app
        .replace_paper_target_projection(
            observed_at,
            vec![
                target.clone(),
                other,
                unbound,
                member.clone(),
                wrong_version,
                wrong_archive_version,
                aliased.clone(),
            ],
        )
        .await
        .unwrap();
    let listed = w.app.public_paper_targets(None).await.unwrap().targets;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].identity, member.identity);
    assert_eq!(listed[0].authors, ["Original Author"]);
    let reading = w.app.paper_research("a-note", Some(1)).await.unwrap();
    assert_eq!(reading.paper_targets, listed);
    assert_ne!(
        canonical.admitted_target.as_ref().unwrap().source_url,
        aliased.source_url
    );
    let mut requests = SharedRequestsSnapshot {
        revision: 1,
        observed_at: Some(observed_at),
        requests: vec![canonical.clone()],
    };
    w.app
        .replace_shared_formalization_requests(&requests, 0)
        .await
        .unwrap();
    assert_eq!(
        w.app.public_paper_targets(None).await.unwrap().targets[1].request_alias,
        aliased.request_alias
    );
    let reading = w.app.paper_research("a-note", Some(1)).await.unwrap();
    let alias_rows: Vec<_> = reading
        .requests
        .iter()
        .filter(|row| row.request.number == 737)
        .collect();
    assert_eq!(alias_rows.len(), 1);
    assert_eq!(alias_rows[0].association, "paper_alias");
    assert_eq!(alias_rows[0].request, canonical);
    let canonical_read = requests.clone();
    requests.revision += 1;
    requests.requests[0].source_digest = "d".repeat(64);
    requests.requests[0].admitted_target = None;
    w.app
        .replace_shared_formalization_requests(&requests, 1)
        .await
        .unwrap();
    assert_eq!(
        w.app.public_paper_targets(None).await.unwrap().targets,
        listed
    );
    // A normal refresh between the canonical read and the paper read cannot
    // change the alias decision within that already-started API projection.
    assert_eq!(
        w.app
            .public_paper_targets_with_requests(None, &canonical_read)
            .await
            .unwrap()
            .targets[1]
            .request_alias,
        aliased.request_alias
    );
    assert!(
        w.app
            .paper_research("a-note", Some(1))
            .await
            .unwrap()
            .requests
            .iter()
            .all(|row| row.request.number != 737)
    );
    // B1 reaches the real archive-member consumer with an ordinary supported
    // unmigrated repository named `blob`, retaining the exact source revision.
    let mut route_word = member.clone();
    route_word.repository_url = "https://github.com/fixture-owner/blob".into();
    route_word.identity = "fixture-owner/blob/member".into();
    route_word.source_url = format!(
        "{}/blob/{}/manuscript/source.tex",
        route_word.repository_url,
        "b".repeat(40)
    );
    let mut foreign_prefix = route_word.clone();
    foreign_prefix.source_url = route_word
        .source_url
        .replace("fixture-owner/blob/", "fixture-owner/blob-copy/");
    w.app
        .replace_paper_target_projection(observed_at, vec![route_word.clone(), foreign_prefix])
        .await
        .unwrap();
    let after = w.app.public_paper_targets(None).await.unwrap().targets;
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].source_url, route_word.source_url);
    assert_eq!(after[0].source_blob_sha256, member.source_blob_sha256);
    assert_eq!(after[0].source_sha256, member.source_sha256);
    assert!(
        w.app
            .replace_paper_target_projection(observed_at - chrono::Duration::seconds(1), vec![])
            .await
            .is_err()
    );
}

#[tokio::test]
async fn paper_credit_resolves_actual_people_agents_and_edition_bound_author_scope() {
    use crate::ports::{RecordStore, SubmissionStore};

    struct MemberReader;
    impl PaperReader for MemberReader {
        fn read(&self, bytes: &[u8], filename: &str) -> Result<ReadPaper, String> {
            FakeReader.read(bytes, filename)
        }
        fn files(
            &self,
            _bytes: &[u8],
            _filename: &str,
        ) -> Result<std::collections::BTreeMap<String, Vec<u8>>, String> {
            Ok(std::collections::BTreeMap::from([(
                "note.tex".into(),
                b"member bytes".to_vec(),
            )]))
        }
    }

    let mut w = World::new().await;
    let author = w.person("author-subject", &[]).await;
    let coauthor = w.person("coauthor-subject", &[]).await;
    let outsider = w.person("outside-subject", &[]).await;
    let internal = w.person("internal-subject", &[]).await;
    let publisher = w.person("publisher", &[]).await;
    let helper = w
        .app
        .create_agent(&coauthor, "Owned helper".into())
        .await
        .unwrap();
    let submitted = w.submit(&author, "t", false).await;
    let record_id = RecordId("WP-2026-0001".into());
    let mut accepted = submitted.clone();
    accepted.status = SubmissionStatus::Accepted {
        record: record_id.clone(),
    };
    accepted.analysis_visibility = Visibility::Public;
    accepted.authors = [&author, &coauthor]
        .into_iter()
        .map(|caller| Author {
            name: "Real bibliographic name".into(),
            person: Some(caller.person.clone()),
            orcid: None,
            affiliation: None,
            google_scholar: None,
            website: None,
        })
        .collect();
    accepted.revision += 1;
    SubmissionStore::replace(w.stores.as_ref(), &accepted, submitted.revision)
        .await
        .unwrap();
    RecordStore::insert(
        w.stores.as_ref(),
        &Record {
            kind: accepted.kind,
            id: record_id.clone(),
            publication: Some(Box::new(accepted.clone())),
            submission: accepted.id.clone(),
            title: accepted.title.clone(),
            authors: accepted.authors.clone(),
            basis: AdmissionBasis::EscapeWitness,
            accepted_by: author.person.clone(),
            accepted_at: chrono::Utc::now(),
        },
    )
    .await
    .unwrap();

    let (delivery, pdf, source) = super::collected::package(1);
    let archive = delivery.review.source_sha256.clone();
    let bindings = PaperCreditIdentities {
        contributors: [
            (1, author.person.to_string()),
            (2, coauthor.person.to_string()),
            (3, helper.id),
            (4, outsider.person.to_string()),
            (5, internal.person.to_string()),
            (6, publisher.person.to_string()),
        ]
        .into_iter()
        .collect(),
        collected_authors: vec![CollectedPaperCreditAuthors {
            work: "a-note".into(),
            version: 1,
            source_sha256: archive.clone(),
            people: BTreeSet::from([coauthor.person.clone()]),
        }],
    };
    assert!(bindings.valid());
    w.app = App::with_paper_credit_identities(
        w.stores
            .ports(Arc::new(SystemClock), Arc::new(MemberReader)),
        Policy::default(),
        BTreeSet::new(),
        1,
        BTreeSet::from([internal.person.clone(), publisher.person.clone()]),
        bindings,
        BTreeSet::new(),
    );
    w.app
        .collect_pre_reviewed(&publisher, delivery, pdf, source)
        .await
        .unwrap();

    let fixture: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/paper-targets-catalog-feed.json"
    )))
    .unwrap();
    let mut target: PaperProofTarget =
        serde_json::from_value(fixture["targets"][0].clone()).unwrap();
    target.work = record_id.to_string();
    target.source_sha256 = accepted.current_version().unwrap().archive.sha256.clone();
    target.source_blob_sha256 = format!("{:x}", sha2::Sha256::digest(b"member bytes"));
    target.state = PaperTargetState::Verified;
    let at = chrono::Utc::now();
    let head = "d".repeat(40);
    // Catalog's historical ranking hint is deliberately false for every proof.
    // A verified external account must still qualify through Layer 2.
    for (id, login) in [
        (4, "unrelated-member"),
        (1, "submitter-gh"),
        (2, "coauthor-gh"),
        (3, "helper-gh"),
        (5, "internal-gh"),
        (99, "unresolved-gh"),
        (6, "publisher-gh"),
    ] {
        let repo = &target.repository_url;
        target.proofs.push(PaperTargetProof {
            contributor: RequestContributor { id: Some(id), login: login.into(), url: format!("https://github.com/{login}"), agent: false },
            pull_url: format!("{repo}/pull/{id}"),
            proof_url: format!("{repo}/blob/{head}/lean/proofs/example/Solution.lean"),
            receipt_url: format!("{repo}/releases/tag/paper-proof-pr-{id}-{head}"),
            receipt_sha256: "e".repeat(64),
            run_url: format!("{repo}/actions/runs/{id}"),
            checked_at: at,
            outcome: PaperProofOutcome::Proved,
            ranked: false,
            ranking_eligibility: PaperProofEligibility::Unknown,
            original_receipt: json!({"identity":{"repository":"fixture-owner/example","pull_request":id,"head":head}}),
            github_user: None,
            original_registry_revision: None,
            original_harness_revision: None,
            original_environment: None,
            original_plan_sha256: "1".repeat(64),
            original_record_sha256: "2".repeat(64),
            original_kernel_sha256: "3".repeat(64),
            execution: json!({}),
            library_url: Some("https://github.com/the-omega-institute/trureturing/pull/77".into()),
        });
    }
    let mut collected = target.clone();
    collected.identity = "fixture-owner/example/collected".into();
    collected.work = "a-note".into();
    collected.source_sha256 = archive;
    w.app
        .replace_paper_target_projection(at, vec![target.clone(), collected.clone()])
        .await
        .unwrap();
    let listed = w.app.public_paper_targets(None).await.unwrap().targets;
    use PaperProofEligibility::*;
    let eligibility = |target: &PaperProofTarget| {
        target
            .proofs
            .iter()
            .map(|proof| proof.ranking_eligibility)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        eligibility(&listed[0]),
        [
            Eligible, Excluded, Excluded, Excluded, Excluded, Unknown, Excluded
        ]
    );
    assert_eq!(
        eligibility(&listed[1]),
        [
            Eligible, Eligible, Excluded, Excluded, Excluded, Unknown, Excluded
        ]
    );
    assert_eq!(listed[0].proofs[0].contributor.login, "unrelated-member");
    assert!(
        listed[0]
            .proofs
            .iter()
            .all(|proof| proof.library_url.is_none())
    );
    assert_eq!(
        listed[0].proofs[1].receipt_url,
        target.proofs[1].receipt_url
    );

    let original = &target.proofs[0];
    let completion = RequestCompletion {
        url: "https://github.com/the-omega-institute/trureturing/pull/77".into(),
        revision: "f".repeat(40),
        merged_at: at,
        contributor: RequestContributor {
            id: Some(80),
            login: "integrator".into(),
            url: "https://github.com/integrator".into(),
            agent: false,
        },
        ranked: false,
        proof_origin: None,
        paper_export: Some(PaperExportReference {
            repository: "fixture-owner/example".into(),
            pull_request: 4,
            revision: head.clone(),
            receipt_sha256: original.receipt_sha256.clone(),
        }),
    };
    let mut requests = SharedRequestsSnapshot {
        revision: 1,
        observed_at: Some(at),
        requests: vec![SharedFormalizationRequest {
            source_digest: "a".repeat(64),
            number: 1,
            title: "Paper proof export".into(),
            body: String::new(),
            comments: vec![],
            url: format!("https://github.com/{REQUEST_REPOSITORY}/issues/1"),
            state: "merged".into(),
            updated_at: at,
            requested_by: "different-requester".into(),
            claimants: vec![],
            completions: vec![completion.clone()],
            paper_repository: None,
            lean_source: None,
            curated_target: None,
            contribution_target: None,
            admitted_target: None,
            priority: None,
        }],
    };
    w.app
        .replace_shared_formalization_requests(&requests, 0)
        .await
        .unwrap();
    let projected = w
        .app
        .public_paper_targets(Some((record_id.as_str(), 1)))
        .await
        .unwrap();
    assert_eq!(
        projected.targets[0].proofs[0].library_url.as_deref(),
        Some(completion.url.as_str())
    );
    let board = requests.contribution_leaderboard(&projected.targets, false, Some(at));
    assert_eq!(board.len(), 1);
    assert_eq!(board[0].contributor.login, "unrelated-member");
    assert_eq!(board[0].completed, 1);
    assert_eq!(requests.requests[0].completions[0], completion);
    // A navigation change keeps original proof/export identities and the same
    // eligible global contribution, including author/internal exclusions.
    let location: PaperRepositoryLocation = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/paper-repository-continuity.json"
    )))
    .unwrap();
    let mut migrated = target.clone();
    migrated.repository_url = format!(
        "https://github.com/{}",
        location.continuity.current_repository
    );
    migrated.repository_location = Some(location.clone());
    let mut migrated_collected = collected.clone();
    migrated_collected
        .repository_url
        .clone_from(&migrated.repository_url);
    migrated_collected.repository_location = Some(location);
    for _ in 0..2 {
        w.app
            .replace_paper_target_projection(at, vec![migrated.clone(), migrated_collected.clone()])
            .await
            .unwrap();
        let after = w
            .app
            .public_paper_targets(Some((record_id.as_str(), 1)))
            .await
            .unwrap();
        assert_eq!(after.targets[0].identity, projected.targets[0].identity);
        assert_eq!(after.targets[0].proofs, projected.targets[0].proofs);
        assert_eq!(after.targets[0].source_url, projected.targets[0].source_url);
        let after_board = requests.contribution_leaderboard(&after.targets, false, Some(at));
        assert_eq!(
            serde_json::to_value(&after_board).unwrap(),
            serde_json::to_value(&board).unwrap()
        );
    }
    requests.revision += 1;
    requests.requests[0].completions[0]
        .paper_export
        .as_mut()
        .unwrap()
        .receipt_sha256 = "0".repeat(64);
    w.app
        .replace_shared_formalization_requests(&requests, 1)
        .await
        .unwrap();
    let projected = w
        .app
        .public_paper_targets(Some((record_id.as_str(), 1)))
        .await
        .unwrap();
    assert!(projected.targets[0].proofs[0].library_url.is_none());
    let board = requests.contribution_leaderboard(&projected.targets, false, Some(at));
    assert_eq!(board[0].completed, 1);
    assert!(board[0].requests.is_empty());
    assert_eq!(board[0].paper_targets[0].identity, target.identity);

    // A published archive's exact version controls the identity scope.
    let (delivery, pdf, source) = super::collected::package(2);
    let archive = delivery.review.source_sha256.clone();
    w.app
        .collect_pre_reviewed(&publisher, delivery, pdf, source)
        .await
        .unwrap();
    collected.version = 2;
    collected.source_sha256 = archive;
    w.app
        .replace_paper_target_projection(at, vec![collected])
        .await
        .unwrap();
    let listed = w.app.public_paper_targets(None).await.unwrap().targets;
    assert_eq!(listed[0].proofs[0].ranking_eligibility, Unknown);
    assert!(!listed[0].proofs[0].ranked);
    assert_eq!(listed[0].proofs[0].contributor.login, "unrelated-member");
}
