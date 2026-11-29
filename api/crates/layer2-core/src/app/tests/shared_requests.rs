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
    assert!(restored.priority.is_none());
    assert!(restored.completions[0].proof_origin.is_none());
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
