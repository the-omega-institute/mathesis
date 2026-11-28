use super::*;

fn request(number: u64, ranked: bool) -> SharedFormalizationRequest {
    SharedFormalizationRequest {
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
        }],
        paper_repository: None,
        lean_source: None,
        contribution_target: None,
    }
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
    assert!(restored.completions[0].proof_origin.is_none());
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
