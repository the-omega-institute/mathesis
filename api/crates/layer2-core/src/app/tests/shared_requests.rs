use super::*;
use crate::ports::MaterialsStore;

fn request(number: u64, ranked: bool) -> SharedFormalizationRequest {
    SharedFormalizationRequest {
        source_digest: String::new(),
        curated_target: None,
        priority: None,
        number,
        title: "A precise lemma".into(),
        body: "A formalization target.".into(),
        comments: vec![],
        url: format!("https://github.com/{REQUEST_REPOSITORY}/issues/{number}"),
        state: "merged".into(),
        updated_at: "2026-11-24T00:00:00Z".parse().unwrap(),
        requested_by: "paper-author".into(),
        claimants: vec![],
        completions: vec![RequestCompletion {
            url: "https://github.com/the-omega-institute/trureturing/pull/1".into(),
            revision: "a".repeat(40),
            merged_at: "2026-11-23T00:00:00Z".parse().unwrap(),
            contributor: RequestContributor {
                id: None,
                login: "external".into(),
                url: "https://github.com/external".into(),
                agent: false,
            },
            ranked,
            proof_origin: None,
            paper_export: None,
        }],
        paper_repository: None,
        lean_source: None,
        contribution_target: None,
        admitted_target: None,
    }
}

fn export_reference(proof: &mut PaperTargetProof) -> PaperExportReference {
    let (repository, pull) = proof
        .pull_url
        .strip_prefix("https://github.com/")
        .unwrap()
        .split_once("/pull/")
        .unwrap();
    let reference = PaperExportReference {
        repository: repository.into(),
        pull_request: pull.parse().unwrap(),
        revision: "d".repeat(40),
        receipt_sha256: "e".repeat(64),
    };
    proof.original_receipt = serde_json::json!({
        "identity": {"repository": reference.repository, "pull_request": reference.pull_request, "head": reference.revision}
    });
    proof.receipt_url = format!(
        "https://github.com/{}/releases/tag/paper-proof-pr-{}-{}",
        reference.repository, reference.pull_request, reference.revision
    );
    proof.receipt_sha256.clone_from(&reference.receipt_sha256);
    reference
}

#[test]
fn old_request_snapshots_load_without_body_or_discussion() {
    let mut old = serde_json::to_value(request(1, false)).unwrap();
    old.as_object_mut().unwrap().remove("body");
    old.as_object_mut().unwrap().remove("comments");
    let restored: SharedFormalizationRequest = serde_json::from_value(old).unwrap();
    assert!(restored.body.is_empty());
    assert!(restored.comments.is_empty());
    assert!(restored.contribution_target.is_none());
    assert!(restored.priority.is_none());
    assert!(restored.completions[0].proof_origin.is_none());
}

#[test]
fn actual_737_alias_joins_separate_reviewed_sources_only_at_the_current_pinned_target() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/request-737-alias.json"
    )))
    .unwrap();
    let request: SharedFormalizationRequest =
        serde_json::from_value(fixture["canonical"].clone()).unwrap();
    let prepared: PreparedRequestTarget =
        serde_json::from_value(fixture["prepared_target"].clone()).unwrap();
    use sha2::Digest;
    assert_eq!(
        request.source_digest,
        format!(
            "{:x}",
            sha2::Sha256::digest(format!("{}\n{}", request.title, request.body))
        )
    );
    assert_eq!(
        prepared.target_digest,
        format!("{:x}", sha2::Sha256::digest(&prepared.lean))
    );
    assert_eq!(
        prepared.current_binding(&request.source_digest).as_ref(),
        request.admitted_target.as_ref()
    );
    let mut target: serde_json::Value =
        serde_json::from_str::<serde_json::Value>(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/paper-targets-catalog-feed.json"
        )))
        .unwrap()["targets"][0]
            .clone();
    target
        .as_object_mut()
        .unwrap()
        .extend(fixture["paper_source"].as_object().unwrap().clone());
    target["request_alias"] = serde_json::json!({"request":737,"request_source_digest":request.source_digest,"target_digest":prepared.target_digest});
    let paper: PaperProofTarget = serde_json::from_value(target.clone()).unwrap();
    assert_ne!(
        request.admitted_target.as_ref().unwrap().source_url,
        paper.source_url
    );
    assert!(request.matches_paper_alias(&paper));
    // The actual owner input is still preparing; joining an identity cannot
    // create owner admission, elaboration or a new proof intake opportunity.
    assert_eq!(paper.state, PaperTargetState::Preparing);
    assert!(paper.admission.is_none() && paper.elaboration.is_none());
    for (pointer, value) in [
        (
            "/environment/lean_toolchain",
            serde_json::json!("leanprover/lean4:v4.34.0"),
        ),
        (
            "/environment/mathlib_revision",
            serde_json::json!("a".repeat(40)),
        ),
        (
            "/environment/libraries",
            serde_json::json!([{"name":"Trureturing"}]),
        ),
        ("/environment/libraries", serde_json::Value::Null),
        ("/target_sha256", serde_json::json!("f".repeat(64))),
        (
            "/request_alias/target_digest",
            serde_json::json!("f".repeat(64)),
        ),
        (
            "/request_alias/request_source_digest",
            serde_json::json!("f".repeat(64)),
        ),
        ("/request_alias/request", serde_json::json!(735)),
    ] {
        let mut changed = target.clone();
        // libraries is optional in the actual default Mathlib Environment.
        if pointer == "/environment/libraries" {
            changed["environment"]["libraries"] = value;
        } else {
            *changed.pointer_mut(pointer).unwrap() = value;
        }
        let changed: PaperProofTarget = serde_json::from_value(changed).unwrap();
        assert!(!request.matches_paper_alias(&changed), "{pointer}");
    }
    let mut changed = request.clone();
    changed.source_digest = "e".repeat(64);
    assert!(!changed.matches_paper_alias(&paper));
    changed = request.clone();
    changed.admitted_target.as_mut().unwrap().target_digest = "e".repeat(64);
    assert!(!changed.matches_paper_alias(&paper));
    let mut old = serde_json::to_value(&request).unwrap();
    old["admitted_target"]
        .as_object_mut()
        .unwrap()
        .remove("toolchain");
    let old: SharedFormalizationRequest = serde_json::from_value(old).unwrap();
    assert!(!old.matches_paper_alias(&paper));
    let mut independent = paper.clone();
    independent.request_alias = None;
    assert!(!request.matches_paper_export(&independent));
    independent.source_url = request.admitted_target.as_ref().unwrap().source_url.clone();
    assert!(request.matches_paper_export(&independent));

    // Model a later checked paper replay using the known original proof identity.
    // This projection test performs no verification and earns no research credit.
    let original = &fixture["original_proof"];
    let mut replay = paper.clone();
    replay.state = PaperTargetState::Verified;
    replay.proofs = vec![PaperTargetProof {
        contributor: RequestContributor {
            id: Some(50111876),
            login: "AlyciaBHZ".into(),
            url: "https://github.com/AlyciaBHZ".into(),
            agent: false,
        },
        pull_url: original["pull_url"].as_str().unwrap().into(),
        proof_url: original["proof_url"].as_str().unwrap().into(),
        receipt_url: original["receipt_url"].as_str().unwrap().into(),
        receipt_sha256: original["receipt_sha256"].as_str().unwrap().into(),
        run_url: original["run_url"].as_str().unwrap().into(),
        checked_at: original["receipt"]["checked_at"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap(),
        outcome: PaperProofOutcome::Proved,
        ranked: true,
        ranking_eligibility: PaperProofEligibility::Eligible,
        original_receipt: original.clone(),
        github_user: None,
        original_registry_revision: None,
        original_harness_revision: None,
        original_environment: None,
        original_plan_sha256: String::new(),
        original_record_sha256: String::new(),
        original_kernel_sha256: String::new(),
        execution: serde_json::Value::Null,
        library_url: None,
    }];
    let before = request.clone();
    let snapshot = SharedRequestsSnapshot {
        requests: vec![request],
        observed_at: Some("2026-12-01T00:00:00Z".parse().unwrap()),
        ..Default::default()
    };
    for ranked in [true, false] {
        replay.proofs[0].ranked = ranked;
        for month in [true, false] {
            assert!(
                snapshot
                    .contribution_leaderboard(&[replay.clone()], month, snapshot.observed_at)
                    .is_empty()
            );
        }
    }
    assert_eq!(snapshot.requests, [before]);
    assert_eq!(snapshot.requests[0].state, "open");
    assert!(snapshot.requests[0].completions.is_empty());
    assert!(snapshot.requests[0].contribution_target.is_none());
}

#[test]
fn contribution_board_joins_known_contributors_and_counts_a_linked_export_once() {
    let mut legacy = request(735, true);
    let person = &mut legacy.completions[0].contributor;
    person.id = Some(7);
    let contributor = person.clone();
    let mut board = SharedRequestsSnapshot {
        observed_at: Some("2026-11-24T00:00:00Z".parse().unwrap()),
        requests: vec![legacy],
        ..Default::default()
    };
    let feed: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/paper-targets-catalog-feed.json"
    )))
    .unwrap();
    let mut target: PaperProofTarget = serde_json::from_value(feed["targets"][0].clone()).unwrap();
    target.state = PaperTargetState::Verified;
    target.proofs.push(PaperTargetProof {
        contributor,
        pull_url: "https://github.com/fixture-owner/example/pull/55".into(),
        proof_url: String::new(),
        receipt_url: String::new(),
        receipt_sha256: String::new(),
        run_url: String::new(),
        checked_at: "2026-11-22T00:00:00Z".parse().unwrap(),
        outcome: PaperProofOutcome::Proved,
        ranked: true,
        ranking_eligibility: PaperProofEligibility::Eligible,
        original_receipt: serde_json::Value::Null,
        github_user: None,
        original_registry_revision: None,
        original_harness_revision: None,
        original_environment: None,
        original_plan_sha256: String::new(),
        original_record_sha256: String::new(),
        original_kernel_sha256: String::new(),
        execution: serde_json::Value::Null,
        library_url: None,
    });
    target.proofs.push(target.proofs[0].clone());
    let combined = board.contribution_leaderboard(&[target.clone()], false, board.observed_at);
    assert_eq!(combined.len(), 1);
    assert_eq!(combined[0].completed, 2);
    assert_eq!(combined[0].requests, [735]);
    assert_eq!(combined[0].paper_targets[0].identity, target.identity);
    let reference = export_reference(&mut target.proofs[0]);
    let completed = &mut board.requests[0].completions[0];
    completed.contributor = RequestContributor {
        id: Some(222),
        login: "library-integrator".into(),
        url: "https://github.com/library-integrator".into(),
        agent: false,
    };
    completed.paper_export = Some(reference.clone());
    completed.ranked = false;
    let mut invalid = target.clone();
    invalid.proofs[0].receipt_sha256 = "f".repeat(64);
    let unresolved = board.contribution_leaderboard(&[invalid], false, board.observed_at);
    assert_eq!(unresolved[0].paper_targets.len(), 1);
    assert!(unresolved[0].requests.is_empty());
    let exported = board.contribution_leaderboard(&[target], false, board.observed_at);
    assert_eq!(exported[0].completed, 1);
    assert_eq!(exported[0].requests, [735]);
    assert_eq!(exported[0].contributor.login, "external");
    assert_eq!(
        board.requests[0].completions[0].contributor.login,
        "library-integrator"
    );
}

#[test]
fn aliased_paper_routes_preserve_one_global_request_credit() {
    let feed: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/paper-targets-catalog-feed.json"
    )))
    .unwrap();
    let mut target: PaperProofTarget = serde_json::from_value(feed["targets"][0].clone()).unwrap();
    let mut shared = request(563, true);
    target.environment = serde_json::json!({
        "lean_toolchain":"leanprover/lean4:v4.35.0", "mathlib_revision":"b".repeat(40)
    });
    let completion = shared.completions.pop().unwrap();
    shared.state = "open".into();
    shared.source_digest = "a".repeat(64);
    let binding = RequestTargetBinding {
        request_source_digest: shared.source_digest.clone(),
        target_digest: target.target_sha256.clone().unwrap(),
        source_url: format!("{}#L67", target.source_url),
        toolchain: Some(format!(
            "leanprover/lean4:v4.35.0, Mathlib {}",
            "b".repeat(40)
        )),
    };
    shared.admitted_target = Some(binding.clone());
    target.request_alias = Some(PaperRequestAlias {
        request: shared.number,
        request_source_digest: binding.request_source_digest,
        target_digest: binding.target_digest,
    });
    target.state = PaperTargetState::Verified;
    target.proofs.push(PaperTargetProof {
        contributor: completion.contributor.clone(),
        pull_url: "https://github.com/fixture-owner/example/pull/11".into(),
        proof_url: String::new(),
        receipt_url: String::new(),
        receipt_sha256: String::new(),
        run_url: String::new(),
        checked_at: completion.merged_at - chrono::Duration::days(1),
        outcome: PaperProofOutcome::Proved,
        ranked: true,
        ranking_eligibility: PaperProofEligibility::Eligible,
        original_receipt: serde_json::Value::Null,
        github_user: None,
        original_registry_revision: None,
        original_harness_revision: None,
        original_environment: None,
        original_plan_sha256: String::new(),
        original_record_sha256: String::new(),
        original_kernel_sha256: String::new(),
        execution: serde_json::Value::Null,
        library_url: None,
    });
    let mut duplicate = target.clone();
    duplicate.identity = "fixture-owner/another/example".into();
    duplicate.proofs[0].pull_url = "https://github.com/fixture-owner/another/pull/19".into();
    let mut board = SharedRequestsSnapshot {
        observed_at: Some(completion.merged_at),
        requests: vec![shared],
        ..Default::default()
    };
    let mut aliases = [target.clone(), duplicate];
    let rows = board.contribution_leaderboard(&aliases, false, board.observed_at);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].completed, 1);
    assert_eq!(rows[0].requests, [563]);
    assert!(rows[0].paper_targets.is_empty());
    let mut stale = target.clone();
    stale.request_alias.as_mut().unwrap().request_source_digest = "b".repeat(64);
    assert!(
        board
            .contribution_leaderboard(&[stale], false, board.observed_at)
            .is_empty()
    );
    board.requests[0].completions.push(completion);
    board.requests[0].state = "merged".into();
    let rows = board.contribution_leaderboard(&aliases, false, board.observed_at);
    assert_eq!(rows[0].completed, 1);
    assert_eq!(rows[0].requests, [563]);
    let historical = board.requests[0].completions[0].clone();
    board.requests[0].completions[0].ranked = false;
    assert!(
        board
            .contribution_leaderboard(&aliases, false, board.observed_at)
            .is_empty()
    );
    assert!(
        board
            .contribution_leaderboard(&aliases, true, board.observed_at)
            .is_empty()
    );
    board.requests[0].completions[0].ranked = true;
    assert_eq!(board.requests[0].completions, [historical]);
    aliases[0].proofs[0].contributor = RequestContributor {
        id: Some(12),
        login: "paper-proof-author".into(),
        url: "https://github.com/paper-proof-author".into(),
        agent: false,
    };
    let export = export_reference(&mut aliases[0].proofs[0]);
    board.requests[0].completions[0].paper_export = Some(export);
    board.requests[0].completions[0].ranked = false;
    let historical_export = board.requests[0].completions[0].clone();
    let rows = board.contribution_leaderboard(&aliases, false, board.observed_at);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].contributor.login, "paper-proof-author");
    assert_eq!(rows[0].requests, [563]);
    assert_eq!(board.requests[0].completions, [historical_export]);

    // A later ordinary export must not replace an excluded or out-of-month
    // canonical original, including one attributed through proof_origin.
    let export = board.requests[0].completions[0].clone();
    let mut original = request(563, false).completions.remove(0);
    original.merged_at = "2026-10-01T00:00:00Z".parse().unwrap();
    original.contributor.login = "canonical-original".into();
    original.proof_origin = Some(RequestProofOrigin {
        url: "https://github.com/mathesis-papers/contribute/pull/1".into(),
        revision: "f".repeat(40),
        receipt_url: "https://github.com/mathesis-papers/contribute/releases/tag/original".into(),
        integrator: original.contributor.clone(),
    });
    for ranked in [false, true] {
        original.ranked = ranked;
        // Reverse input order to exercise chronological winner selection.
        board.requests[0].completions = vec![export.clone(), original.clone()];
        assert!(
            board
                .contribution_leaderboard(&aliases, true, board.observed_at)
                .is_empty()
        );
        let all = board.contribution_leaderboard(&aliases, false, board.observed_at);
        if ranked {
            assert_eq!(all.len(), 1);
            assert_eq!(all[0].contributor.login, "canonical-original");
        } else {
            assert!(all.is_empty());
        }
    }
    // A submitted canonical proof reserves the same family before export.
    board.requests[0].completions = vec![export];
    board.requests[0].lean_source =
        Some("https://github.com/mathesis-papers/contribute/blob/original/Solution.lean".into());
    assert!(
        board
            .contribution_leaderboard(&aliases, false, board.observed_at)
            .is_empty()
    );

    // Legitimate historical per-contributor/request completion credit stays.
    board.requests[0].lean_source = None;
    let mut second = original.clone();
    second.contributor.login = "second-legacy-prover".into();
    second.url.push_str("-second");
    board.requests[0].completions = vec![original, second];
    let legacy = board.contribution_leaderboard(&[], false, board.observed_at);
    assert_eq!(legacy.len(), 2);
    assert!(legacy.iter().all(|row| row.requests == [563]));
}

#[tokio::test]
async fn optional_priority_order_is_bound_and_never_changes_target_or_credit() {
    let w = World::new().await;
    let make_ready = |number: u64, group: &str| {
        let mut row = request(number, false);
        row.state = "open".into();
        row.completions.clear();
        row.source_digest = "c".repeat(64);
        let lean = "import Mathlib\ndef wishpool_target_prop : Prop := True\n";
        row.contribution_target = Some(PreparedRequestTarget {
            request_source_digest: Some(row.source_digest.clone()),
            id: format!("request-{number}"),
            revision: "a".repeat(40),
            lean: lean.into(),
            target_digest: format!("{:x}", sha2::Sha256::digest(lean.as_bytes())),
            toolchain: format!("leanprover/lean4:v4.35.0, Mathlib {}", "b".repeat(40)),
            source_url: "https://example.invalid/test-only-source".into(),
            review: RequestTargetReview {
                reviewer: "maintainer".into(),
                source_statement: "Fixture only.".into(),
                definitions: "None for this fixture.".into(),
                hypotheses: "None for this fixture.".into(),
                conclusion: "True in a test fixture.".into(),
                correspondence: "No real mathematical claim.".into(),
                scope: "Test fixture; no credit.".into(),
            },
        });
        row.priority = Some(RequestPriority {
            target_id: format!("request-{number}"),
            target_digest: row
                .contribution_target
                .as_ref()
                .unwrap()
                .target_digest
                .clone(),
            source_digest: row.source_digest.clone(),
            group: group.into(),
            dependencies: vec![],
            reading: RequestPriorityReading {
                label: "A focused entry".into(),
                why: "A source-specific result supplies the next construction.".into(),
                prerequisites: vec!["Finite arithmetic".into()],
                effort: "Complete the fixed statement and all its boundaries.".into(),
            },
            translations: Default::default(),
        });
        row
    };
    use sha2::Digest;
    let mut stale = make_ready(1, "start_here");
    stale.priority.as_mut().unwrap().source_digest = "d".repeat(64);
    let snapshot = SharedRequestsSnapshot {
        revision: 1,
        observed_at: Some(chrono::Utc::now()),
        requests: vec![
            make_ready(20, "deep"),
            make_ready(8, "start_here"),
            make_ready(5, "start_here"),
            stale,
            request(2, false),
        ],
    };
    w.app
        .replace_shared_formalization_requests(&snapshot, 0)
        .await
        .unwrap();
    let public = w.app.shared_formalization_requests().await.unwrap();
    assert_eq!(
        public.requests.iter().map(|r| r.number).collect::<Vec<_>>(),
        [5, 8, 20, 1, 2]
    );
    assert!(
        public
            .requests
            .iter()
            .find(|r| r.number == 1)
            .unwrap()
            .priority
            .is_none()
    );
    for row in &public.requests {
        let original = snapshot
            .requests
            .iter()
            .find(|r| r.number == row.number)
            .unwrap();
        assert_eq!(row.contribution_target, original.contribution_target);
        assert_eq!(row.completions, original.completions);
    }
    assert!(public.leaderboard(false).is_empty());
    assert_eq!(
        w.stores.load_shared_requests().await.unwrap(),
        snapshot,
        "read projection preserves stored historical records"
    );
}

#[tokio::test]
async fn ready_request_targets_require_complete_review_exact_source_and_open_state() {
    use sha2::{Digest, Sha256};
    let w = World::new().await;
    let lean = "import Mathlib\ndef wishpool_target_prop : Prop := True\n";
    let mut row = request(1, false);
    row.state = "open".into();
    row.completions.clear();
    row.contribution_target = Some(PreparedRequestTarget {
        request_source_digest: None,
        id: "request-1".into(),
        revision: "a".repeat(40),
        lean: lean.into(),
        target_digest: format!("{:x}", Sha256::digest(lean.as_bytes())),
        toolchain: format!("leanprover/lean4:v4.35.0, Mathlib {}", "b".repeat(40)),
        source_url: "https://example.invalid/source".into(),
        review: RequestTargetReview {
            reviewer: "maintainer".into(),
            source_statement: "Fixture only.".into(),
            definitions: "No new definitions.".into(),
            hypotheses: "No hypotheses.".into(),
            conclusion: "True.".into(),
            correspondence: "Exact fixture statement.".into(),
            scope: "Tests only, no public credit.".into(),
        },
    });
    let snapshot = SharedRequestsSnapshot {
        revision: 1,
        observed_at: Some(chrono::Utc::now()),
        requests: vec![row],
    };
    w.app
        .replace_shared_formalization_requests(&snapshot, 0)
        .await
        .unwrap();
    for variant in ["source", "review", "closed", "revision"] {
        let mut invalid = snapshot.clone();
        invalid.revision = 2;
        match variant {
            "source" => invalid.requests[0]
                .contribution_target
                .as_mut()
                .unwrap()
                .lean
                .push(' '),
            "review" => invalid.requests[0]
                .contribution_target
                .as_mut()
                .unwrap()
                .review
                .hypotheses
                .clear(),
            "closed" => invalid.requests[0].state = "closed".into(),
            "revision" => {
                invalid.requests[0]
                    .contribution_target
                    .as_mut()
                    .unwrap()
                    .revision = "main".into()
            }
            _ => unreachable!(),
        }
        assert!(
            w.app
                .replace_shared_formalization_requests(&invalid, 1)
                .await
                .is_err(),
            "{variant}"
        );
    }
    assert_eq!(
        w.app.shared_formalization_requests().await.unwrap(),
        snapshot
    );
}

#[tokio::test]
async fn submitted_proofs_keep_their_source_without_awarding_completion_or_points() {
    let w = World::new().await;
    let mut row = request(1, false);
    row.state = "open".into();
    row.completions.clear();
    row.lean_source = Some(format!(
        "https://github.com/{PROOF_REPOSITORY}/blob/{}/proofs/request-1/Solution.lean",
        "a".repeat(40)
    ));
    let snapshot = SharedRequestsSnapshot {
        revision: 1,
        observed_at: Some(chrono::Utc::now()),
        requests: vec![row],
    };
    w.app
        .replace_shared_formalization_requests(&snapshot, 0)
        .await
        .unwrap();
    assert!(
        w.app
            .shared_formalization_requests()
            .await
            .unwrap()
            .leaderboard(false)
            .is_empty()
    );
    for path in [
        "main/proofs/request-1/Solution.lean",
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/proofs/request-1/workflow.yml",
    ] {
        let mut invalid = snapshot.clone();
        invalid.revision = 2;
        invalid.requests[0].lean_source =
            Some(format!("https://github.com/{PROOF_REPOSITORY}/blob/{path}"));
        assert!(
            w.app
                .replace_shared_formalization_requests(&invalid, 1)
                .await
                .is_err()
        );
    }
}

#[tokio::test]
async fn shared_request_snapshot_is_atomic_and_closure_or_claiming_does_not_award_credit() {
    let w = World::new().await;
    let mut claimed = request(2, false);
    claimed.state = "claimed".into();
    claimed.completions.clear();
    claimed.claimants = vec![RequestContributor {
        id: None,
        login: "claimant".into(),
        url: "https://github.com/claimant".into(),
        agent: false,
    }];
    let mut closed = request(3, false);
    closed.state = "closed".into();
    closed.completions.clear();
    let snapshot = SharedRequestsSnapshot {
        revision: 1,
        observed_at: Some("2026-11-24T00:00:00Z".parse().unwrap()),
        requests: vec![request(1, true), claimed, closed, request(4, false)],
    };
    w.app
        .replace_shared_formalization_requests(&snapshot, 0)
        .await
        .unwrap();
    let rows = w
        .app
        .shared_formalization_requests()
        .await
        .unwrap()
        .leaderboard(false);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].completed, 1);
    assert_eq!(rows[0].requests, [1]);
    let mut invalid = snapshot.clone();
    invalid.revision = 2;
    invalid.requests[0].url = "https://example.test/fake".into();
    assert!(
        w.app
            .replace_shared_formalization_requests(&invalid, 1)
            .await
            .is_err()
    );
    assert_eq!(
        w.app.shared_formalization_requests().await.unwrap(),
        snapshot
    );
    assert!(
        w.app
            .replace_shared_formalization_requests(&snapshot, 0)
            .await
            .is_err()
    );
    assert!(
        w.app
            .formalization_leaderboard("all", "all")
            .await
            .unwrap()
            .is_empty(),
        "shared work never fabricates a local verifier credit"
    );
}

#[test]
fn board_deduplicates_multiple_prs_for_a_request_and_filters_by_completion_month() {
    let mut first = request(1, true);
    first.completions.push(first.completions[0].clone());
    let mut earlier = request(2, true);
    earlier.completions[0].merged_at = "2026-10-31T23:00:00Z".parse().unwrap();
    let snapshot = SharedRequestsSnapshot {
        revision: 1,
        observed_at: Some("2026-11-24T00:00:00Z".parse().unwrap()),
        requests: vec![first, earlier],
    };
    assert_eq!(snapshot.leaderboard(false)[0].completed, 2);
    assert_eq!(snapshot.leaderboard(true)[0].completed, 1);
}

#[test]
fn github_rename_does_not_split_one_contributors_rank() {
    let mut first = request(1, true);
    first.completions[0].contributor.id = Some(42);
    let mut second = request(2, true);
    second.completions[0].contributor.id = Some(42);
    second.completions[0].contributor.login = "renamed-researcher".into();
    second.completions[0].contributor.url = "https://github.com/renamed-researcher".into();
    let snapshot = SharedRequestsSnapshot {
        revision: 1,
        observed_at: Some(chrono::Utc::now()),
        requests: vec![first, second],
    };
    let rows = snapshot.leaderboard(false);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].completed, 2);
}

#[tokio::test]
async fn collected_intake_and_reconciliation_never_admit_independent_proof_work() {
    let mut w = World::new().await;
    w.app = App::with_internal_accounts(
        w.stores.ports(Arc::new(SystemClock), Arc::new(FakeReader)),
        Policy::default(),
        BTreeSet::new(),
        1,
        BTreeSet::from(["publisher".into()]),
    );
    let owner = w.person("publisher", &[]).await;
    let (d, p, s) = super::collected::package(1);
    w.app.collect_pre_reviewed(&owner, d, p, s).await.unwrap();
    w.app.reconcile_collected_proofs().await.unwrap();
    assert!(
        w.stores
            .queued()
            .await
            .iter()
            .all(|(_, kind)| *kind != JobKind::CollectedFormalization)
    );
}

#[tokio::test]
async fn shared_request_import_refuses_forged_contributor_links_and_false_completion_states() {
    let w = World::new().await;
    let base = SharedRequestsSnapshot {
        revision: 1,
        observed_at: Some(chrono::Utc::now()),
        requests: vec![request(1, true)],
    };
    let mut anchored = base.clone();
    anchored.requests[0].lean_source = Some(format!(
        "https://github.com/the-omega-institute/trureturing/blob/{}/A.lean#L25",
        "b".repeat(40)
    ));
    w.app
        .replace_shared_formalization_requests(&anchored, 0)
        .await
        .unwrap();
    let mut malicious = base.clone();
    malicious.revision = 2;
    malicious.requests[0].completions[0].contributor.url = "javascript:alert(1)".into();
    assert!(
        w.app
            .replace_shared_formalization_requests(&malicious, 1)
            .await
            .is_err()
    );
    malicious = base.clone();
    malicious.requests[0].completions[0].contributor.login = "paper-author".into();
    malicious.requests[0].completions[0].contributor.url = "https://github.com/paper-author".into();
    assert!(
        w.app
            .replace_shared_formalization_requests(&malicious, 1)
            .await
            .is_err()
    );
    malicious = base.clone();
    malicious.requests[0].state = "closed".into();
    assert!(
        w.app
            .replace_shared_formalization_requests(&malicious, 1)
            .await
            .is_err()
    );
    assert_eq!(
        w.app.shared_formalization_requests().await.unwrap(),
        anchored
    );
}

#[test]
fn operational_lines_are_hidden_but_mixed_mathematics_is_preserved() {
    for body in ["/claim", " \n/unclaim\r\n ", "/release\n/claim"] {
        assert!(request_command_only(body));
    }
    for body in [
        "/claim\nThe endpoint j=N also works.",
        "```\n/claim\n```",
        "/claim lemma",
        "",
    ] {
        assert!(!request_command_only(body));
    }
}

#[tokio::test]
async fn discussion_is_attributed_idempotent_bounded_and_independent_of_snapshot_and_credit() {
    let w = World::new().await;
    let alice = w.person("alice", &[]).await;
    let bob = w.person("bob", &[]).await;
    let mut row = request(1, false);
    row.state = "claimed".into();
    row.completions.clear();
    row.claimants = vec![RequestContributor {
        id: None,
        login: "github-person".into(),
        url: "https://github.com/github-person".into(),
        agent: false,
    }];
    for (i, body) in [
        "/claim",
        "/unclaim",
        "/claim\nThe coefficient at j=N is included.",
    ]
    .iter()
    .enumerate()
    {
        row.comments.push(RequestComment {
            id: i as u64 + 1,
            author: row.claimants[0].clone(),
            body: (*body).into(),
            created_at: row.updated_at,
            updated_at: row.updated_at,
        });
    }
    let mut snapshot = SharedRequestsSnapshot {
        revision: 1,
        observed_at: Some(chrono::Utc::now()),
        requests: vec![row],
    };
    w.app
        .replace_shared_formalization_requests(&snapshot, 0)
        .await
        .unwrap();
    let body = NewRequestDiscussionComment {
        nonce: crate::ids::new_uuid(),
        body: "For m=25, N=4 the hypotheses are consistent.".into(),
    };
    let first = w
        .app
        .post_request_discussion(&alice, 1, body.clone())
        .await
        .unwrap();
    assert_eq!(first.author.person, alice.person);
    assert_eq!(first.author.display_name, "alice");
    assert_eq!(
        w.app
            .post_request_discussion(&alice, 1, body.clone())
            .await
            .unwrap(),
        first
    );
    let mut changed = body.clone();
    changed.body.push('!');
    assert!(matches!(
        w.app.post_request_discussion(&alice, 1, changed).await,
        Err(CoreError::Conflict(_))
    ));
    let other = w.app.post_request_discussion(&bob, 1, body).await.unwrap();
    assert_ne!(first.id, other.id);
    let projection = w.app.shared_formalization_requests().await.unwrap();
    assert_eq!(projection.requests[0].comments.len(), 1);
    assert!(projection.requests[0].comments[0].body.contains("j=N"));
    assert_eq!(
        projection.requests[0].claimants,
        snapshot.requests[0].claimants
    );
    assert_eq!(
        w.stores.load_shared_requests().await.unwrap().requests[0]
            .comments
            .len(),
        3
    );
    snapshot.revision = 2;
    snapshot.requests[0].comments.clear();
    w.app
        .replace_shared_formalization_requests(&snapshot, 1)
        .await
        .unwrap();
    let saved = w.app.request_discussion(1, None).await.unwrap();
    assert_eq!(saved.items.len(), 2);
    assert!(saved.items.contains(&first));
    for bad in [
        "",
        " \n",
        "/claim",
        "/unclaim",
        "bad\0text",
        &"x".repeat(20_001),
    ] {
        assert!(
            w.app
                .post_request_discussion(
                    &alice,
                    1,
                    NewRequestDiscussionComment {
                        nonce: crate::ids::new_uuid(),
                        body: bad.into()
                    }
                )
                .await
                .is_err()
        );
    }
    assert!(
        w.app
            .post_request_discussion(
                &alice,
                999,
                NewRequestDiscussionComment {
                    nonce: crate::ids::new_uuid(),
                    body: "A source question".into()
                }
            )
            .await
            .is_err()
    );
    assert!(
        w.app
            .request_discussion(1, Some("bad".into()))
            .await
            .is_err()
    );
    assert!(
        w.app
            .shared_formalization_requests()
            .await
            .unwrap()
            .leaderboard(false)
            .is_empty()
    );
    assert!(
        w.app
            .formalization_leaderboard("all", "all")
            .await
            .unwrap()
            .is_empty()
    );
    assert!(w.stores.queued().await.is_empty());
}
