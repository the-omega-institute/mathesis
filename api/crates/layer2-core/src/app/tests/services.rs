use super::*;
use crate::ports::BlobStore;

fn skipped<T>() -> Step<T> {
    Step {
        state: StepState::Skipped {
            reason: "No further step in this test round".into(),
        },
        ..Step::pending()
    }
}

fn interrupted_step<T>(at: chrono::DateTime<chrono::Utc>, retryable: bool) -> Step<T> {
    Step {
        engine: Some("private engine".into()),
        state: StepState::Failed {
            reason: if retryable {
                "CMA step deadline exceeded"
            } else {
                "provider returned 404: not_found"
            }
            .into(),
            detail: Some("private diagnostic".into()),
            retryable,
            at,
        },
        ..Step::pending()
    }
}

async fn finish_interrupted_round(
    w: &World,
    reviewer: &Caller,
    paper: &Submission,
    number: u32,
    audit: Step<RefereeAudit>,
) -> RefereeFile {
    for update in [
        RoundUpdate::Audit(audit),
        RoundUpdate::Advice(skipped()),
        RoundUpdate::Letter(skipped()),
        RoundUpdate::Formal(skipped()),
    ] {
        w.app
            .update_referee_round(reviewer, &paper.id, number, update)
            .await
            .unwrap();
    }
    w.app.referee_file(&paper.id).await.unwrap().0
}

async fn legacy_precheck_failure(
    w: &World,
    author: &Caller,
    reviewer: &Caller,
) -> (Submission, RefereeFile) {
    let draft = w.submit(author, "t", false).await;
    let paper = w.review_paper(author, &draft).await;
    while w.stores.take_job().await.is_some() {}
    let file = w
        .app
        .begin_referee_round(reviewer, &paper.id)
        .await
        .unwrap();
    let mut saved = serde_json::to_value(&file).unwrap();
    let round = &mut saved["rounds"][0];
    assert_eq!(
        round.as_object_mut().unwrap().remove("retry_policy"),
        Some(serde_json::json!(1))
    );
    assert!(round.get("automatic_retry_of").is_none());
    let failed_at = chrono::Utc::now() - chrono::Duration::days(30);
    round["started_at"] = serde_json::json!(failed_at - chrono::Duration::seconds(5));
    round["referee"]["state"] = serde_json::json!({
        "state": "failed",
        "reason": "Review execution is unavailable. Check CMA login, workspace, sandbox and pinned profile before restarting this review.",
        "detail": "provider returned 404: workspace not found",
        "retryable": true,
        "at": failed_at,
    });
    for stage in ["audit", "advice", "letter", "formal"] {
        round[stage]["state"] =
            serde_json::json!({"state":"skipped","reason":"no completed referee report"});
    }
    let mut legacy: RefereeFile = serde_json::from_value(saved).unwrap();
    assert_eq!(legacy.rounds[0].retry_policy, None);
    w.app.store_referee_file(&mut legacy, true).await.unwrap();
    (paper, legacy)
}

#[tokio::test]
async fn legacy_retryable_404_precheck_never_starts_an_automatic_round() {
    let w = World::new().await;
    let author = w.person("author", &[]).await;
    let reviewer = w.person("reviewer", &[Role::Reviewer]).await;
    let (paper, legacy) = legacy_precheck_failure(&w, &author, &reviewer).await;
    // The old preflight often omitted the HTTP diagnostic entirely. It is
    // the missing policy marker, not a match on "404", that rules out retry.
    let mut no_detail = legacy.clone();
    let StepState::Failed {
        detail,
        retryable: true,
        ..
    } = &mut no_detail.rounds[0].referee.state
    else {
        panic!("expected a legacy retryable failure");
    };
    *detail = None;
    assert_eq!(w.app.referee_retry_due(&paper, &no_detail), None);
    for _ in 0..2 {
        w.app.reconcile().await.unwrap();
        assert!(w.stores.queued().await.is_empty());
        // Even a duplicate job already in the queue cannot spend a slot.
        assert_eq!(
            w.app
                .begin_referee_round(&reviewer, &paper.id)
                .await
                .unwrap(),
            legacy
        );
    }
    let view = w.app.referee(&author, &paper.id).await.unwrap();
    assert!(
        !serde_json::to_string(&view)
            .unwrap()
            .contains("workspace not found")
    );
    let recovery = view.rounds[0].interruption.as_ref().unwrap();
    assert!(!recovery.automatic);
    assert_eq!(
        recovery.detail,
        "Review interrupted during the referee report. An editor needs to restart the review."
    );
    assert_eq!(
        w.app.preview_decision(&author, &paper.id).await.unwrap(),
        Decision::Pending {
            awaiting: Stage::Literature,
            detail: recovery.detail.clone(),
        }
    );
    assert_eq!(w.app.referee_file(&paper.id).await.unwrap().0, legacy);
}

#[tokio::test]
async fn editor_can_restart_a_legacy_retryable_404_precheck() {
    let w = World::new().await;
    let author = w.person("author", &[]).await;
    let reviewer = w.person("reviewer", &[Role::Reviewer]).await;
    let editor = w.person("editor", &[Role::Editor]).await;
    let (paper, legacy) = legacy_precheck_failure(&w, &author, &reviewer).await;
    let restarted = w.app.restart_referee(&editor, &paper.id).await.unwrap();
    assert_eq!(restarted.rounds.len(), 2);
    assert_eq!(restarted.rounds[0], legacy.rounds[0]);
    assert_eq!(restarted.rounds[1].retry_policy, Some(1));
    assert_eq!(restarted.rounds[1].automatic_retry_of, None);
    assert_eq!(
        w.stores.queued().await,
        [(paper.id.clone(), JobKind::Referee)]
    );
    assert_eq!(
        w.app.submission_view(&author, &paper.id).await.unwrap(),
        paper
    );
}

#[tokio::test]
async fn interrupted_review_decision_is_private_and_clears_on_editor_restart() {
    let w = World::new().await;
    let author = w.person("author", &[]).await;
    let coauthor = w.person("coauthor", &[]).await;
    let reviewer = w.person("reviewer", &[Role::Reviewer]).await;
    let editor = w.person("editor", &[Role::Editor]).await;
    let outsider = w.person("outsider", &[]).await;
    let draft = w.submit(&author, "t", false).await;
    let mut paper = w.review_paper(&author, &draft).await;
    paper.authors[0].person = Some(coauthor.person.clone());
    w.app.save(&mut paper).await.unwrap();
    let id = &paper.id;
    while w.stores.take_job().await.is_some() {}
    w.app.begin_referee_round(&reviewer, id).await.unwrap();
    let at = chrono::Utc::now() - chrono::Duration::hours(1);
    w.app
        .update_referee_round(
            &reviewer,
            id,
            1,
            RoundUpdate::Referee(interrupted_step(at, false)),
        )
        .await
        .unwrap();
    assert_eq!(w.app.submission_view(&author, id).await.unwrap(), paper);
    let failed = finish_interrupted_round(&w, &reviewer, &paper, 1, skipped()).await;
    let expected = Decision::Pending {
        awaiting: Stage::Literature,
        detail:
            "Review interrupted during the referee report. An editor needs to restart the review."
                .into(),
    };
    for caller in [&author, &coauthor, &reviewer, &editor] {
        let view = w.app.submission_view(caller, id).await.unwrap();
        assert_eq!(view.status, SubmissionStatus::InReview);
        assert_eq!(view.decision.as_ref(), Some(&expected));
        assert_eq!(w.app.preview_decision(caller, id).await.unwrap(), expected);
    }
    for (caller, scope) in [
        (&author, SubmissionScope::Mine),
        (&editor, SubmissionScope::Queue),
    ] {
        let list = w
            .app
            .list_submissions(caller, scope, None, None)
            .await
            .unwrap();
        assert_eq!(list.items[0].decision.as_ref(), Some(&expected));
    }
    assert_eq!(
        w.app
            .review_report(&author, id)
            .await
            .unwrap()
            .decision
            .as_ref(),
        Some(&expected)
    );
    assert!(matches!(
        w.app.submission_view(&outsider, id).await,
        Err(CoreError::NotFound { .. })
    ));
    assert!(matches!(
        w.app.preview_decision(&outsider, id).await,
        Err(CoreError::NotFound { .. })
    ));
    assert!(
        matches!(w.app.decide(&editor, id).await, Err(CoreError::Conflict(message)) if message.contains("Review interrupted"))
    );
    w.app.reconcile().await.unwrap();
    assert!(w.stores.queued().await.is_empty());
    assert_eq!(w.app.referee_file(id).await.unwrap().0, failed);
    assert_eq!(w.app.load(id).await.unwrap(), paper);
    let restarted = w.app.restart_referee(&editor, id).await.unwrap();
    assert_eq!(restarted.current().unwrap().automatic_retry_of, None);
    assert_eq!(w.app.submission_view(&author, id).await.unwrap(), paper);
    assert_eq!(
        w.app.preview_decision(&editor, id).await.unwrap(),
        paper.decision.unwrap()
    );
}

#[tokio::test]
async fn interrupted_review_retries_private_work_without_a_publication_decision() {
    let w = World::new().await;
    let author = w.person("author", &[]).await;
    let reviewer = w.person("reviewer", &[Role::Reviewer]).await;
    let mut draft = w.submit(&author, "t", false).await;
    draft.purpose = SubmissionPurpose::ReviewOnly;
    draft.analysis_visibility = Visibility::Private;
    w.app.save(&mut draft).await.unwrap();
    let paper = w.review_paper(&author, &draft).await;
    let id = &paper.id;
    w.app.begin_referee_round(&reviewer, id).await.unwrap();
    let at = chrono::Utc::now() - chrono::Duration::minutes(11);
    w.app
        .update_referee_round(
            &reviewer,
            id,
            1,
            RoundUpdate::Referee(interrupted_step(at, true)),
        )
        .await
        .unwrap();
    finish_interrupted_round(&w, &reviewer, &paper, 1, skipped()).await;
    assert!(
        w.app
            .submission_view(&author, id)
            .await
            .unwrap()
            .decision
            .is_none()
    );
    let report = w.app.review_report(&author, id).await.unwrap();
    assert!(report.decision.is_none());
    let view = w.app.referee(&author, id).await.unwrap();
    let recovery = view.rounds[0].interruption.as_ref().unwrap();
    assert!(recovery.automatic);
    assert_eq!(
        recovery.detail,
        "Review interrupted during the referee report. The review will be retried automatically."
    );
    assert_eq!(
        report.review.rounds[0].interruption.as_ref(),
        Some(recovery)
    );
    let markdown = report.markdown();
    assert!(markdown.contains(&recovery.detail));
    assert!(!markdown.contains("Publication decision pending"));
    assert!(matches!(
        w.app.preview_decision(&author, id).await,
        Err(CoreError::Conflict(_))
    ));
    let retry = w.app.begin_referee_round(&reviewer, id).await.unwrap();
    assert_eq!(retry.current().unwrap().automatic_retry_of, Some(1));
    let view = w.app.referee(&author, id).await.unwrap();
    assert!(view.rounds.iter().all(|r| r.interruption.is_none()));
    assert_eq!(w.app.load(id).await.unwrap(), paper);
}

#[tokio::test]
async fn interrupted_review_retries_twice_with_backoff_across_restarts() {
    use chrono::{DateTime, Duration, Utc};
    struct FixedClock(DateTime<Utc>);
    impl crate::ports::Clock for FixedClock {
        fn now(&self) -> DateTime<Utc> {
            self.0
        }
    }
    // Recreate the application over the same stores at each clock boundary.
    fn restart(w: &mut World, now: DateTime<Utc>) {
        w.app = App::new(
            w.stores
                .ports(Arc::new(FixedClock(now)), Arc::new(FakeReader)),
            Policy::default(),
            BTreeSet::new(),
        );
    }

    let mut w = World::new().await;
    let author = w.person("author", &[]).await;
    let reviewer = w.person("reviewer", &[Role::Reviewer]).await;
    let editor = w.person("editor", &[Role::Editor]).await;
    let draft = w.submit(&author, "t", false).await;
    let paper = w.review_paper(&author, &draft).await;
    while w.stores.take_job().await.is_some() {}
    let mut at = Utc::now();
    w.app
        .begin_referee_round(&reviewer, &paper.id)
        .await
        .unwrap();
    for number in 1..=3 {
        let id = &paper.id;
        w.app
            .update_referee_round(
                &reviewer,
                id,
                number,
                RoundUpdate::Referee(interrupted_step(at, true)),
            )
            .await
            .unwrap();
        let failed = finish_interrupted_round(&w, &reviewer, &paper, number, skipped()).await;
        let Decision::Pending { detail, .. } = w.app.preview_decision(&author, id).await.unwrap()
        else {
            panic!("a failed review cannot decide publication");
        };
        assert!(detail.contains("Review interrupted"));
        assert_eq!(detail.contains("retried automatically"), number < 3);
        assert_eq!(detail.contains("editor"), number == 3);
        let rows = w.app.interrupted_reviews(&editor).await.unwrap();
        assert!(rows[0].retryable);
        assert_eq!(rows[0].automatic, number < 3);
        restart(&mut w, at + Duration::seconds(599));
        w.app.reconcile().await.unwrap();
        assert!(w.stores.queued().await.is_empty());
        assert_eq!(
            w.app.begin_referee_round(&reviewer, id).await.unwrap(),
            failed
        );
        at += Duration::minutes(10);
        restart(&mut w, at);
        w.app.reconcile().await.unwrap();
        if number == 3 {
            assert!(w.stores.queued().await.is_empty());
            assert_eq!(
                w.app.begin_referee_round(&reviewer, id).await.unwrap(),
                failed
            );
            break;
        }
        assert_eq!(w.stores.take_job().await.unwrap().kind, JobKind::Referee);
        // Losing a queue write costs no retry. Repeated scans admit one job.
        w.app.reconcile().await.unwrap();
        w.app.reconcile().await.unwrap();
        assert_eq!(w.stores.queued().await, [(id.clone(), JobKind::Referee)]);
        w.stores.take_job().await.unwrap();
        let next = w.app.begin_referee_round(&reviewer, id).await.unwrap();
        assert_eq!(next.rounds[..failed.rounds.len()], failed.rounds);
        assert_eq!(next.current().unwrap().automatic_retry_of, Some(number));
        assert_eq!(next.current().unwrap().number, number + 1);
        assert!(next.recheck_requests.is_empty());
        assert_eq!(w.app.submission_view(&author, id).await.unwrap(), paper);
        restart(&mut w, at);
        w.app.reconcile().await.unwrap();
        assert!(w.stores.queued().await.is_empty());
        assert_eq!(
            w.app.begin_referee_round(&reviewer, id).await.unwrap(),
            next
        );
    }
    // Manual intervention neither spends nor replenishes the automatic budget.
    let manual = w.app.restart_referee(&editor, &paper.id).await.unwrap();
    assert_eq!(manual.current().unwrap().automatic_retry_of, None);
    w.stores.take_job().await.unwrap();
    w.app
        .update_referee_round(
            &reviewer,
            &paper.id,
            4,
            RoundUpdate::Referee(interrupted_step(at, true)),
        )
        .await
        .unwrap();
    let spent = finish_interrupted_round(&w, &reviewer, &paper, 4, skipped()).await;
    restart(&mut w, at + Duration::minutes(10));
    assert_eq!(w.app.referee_retry_due(&paper, &spent), None);
    // The same two receipts for a different version or statement set cannot
    // exhaust this one's budget. Only automated rounds have a retry parent.
    let saved = serde_json::to_value(&spent).unwrap();
    assert!(saved["rounds"][0].get("automatic_retry_of").is_none());
    let mut other_version: RefereeFile = serde_json::from_value(saved).unwrap();
    assert_eq!(other_version, spent);
    let mut other_claims = spent;
    for index in 1..=2 {
        other_version.rounds[index].version += 1;
        other_claims.rounds[index].claims_revision += 1;
    }
    for history in [&other_version, &other_claims] {
        assert_eq!(w.app.referee_retry_due(&paper, history), Some(4));
    }
}

#[tokio::test]
async fn interrupted_review_rechecks_the_audit_inputs_and_current_s2_before_retry() {
    let w = World::new().await;
    let author = w.person("author", &[]).await;
    let reviewer = w.person("reviewer", &[Role::Reviewer]).await;
    let editor = w.person("editor", &[Role::Editor]).await;
    let draft = w.submit(&author, "t", false).await;
    let paper = w.review_paper(&author, &draft).await;
    let id = &paper.id;
    while w.stores.take_job().await.is_some() {}
    w.app.begin_referee_round(&reviewer, id).await.unwrap();
    w.app
        .update_referee_round(
            &reviewer,
            id,
            1,
            RoundUpdate::Referee(done_step(referee_report(None))),
        )
        .await
        .unwrap();
    let at = chrono::Utc::now() - chrono::Duration::minutes(11);
    let failed =
        finish_interrupted_round(&w, &reviewer, &paper, 1, interrupted_step(at, true)).await;
    assert_eq!(
        w.app.preview_decision(&author, id).await.unwrap(),
        Decision::Pending {
            awaiting: Stage::Literature,
            detail: "Review interrupted during the source audit. The review will be retried automatically.".into(),
        }
    );
    let mut pending_recheck = failed.clone();
    pending_recheck
        .recheck_requests
        .push("research:goal:attempt".into());
    assert_eq!(w.app.referee_retry_due(&paper, &pending_recheck), None);
    let mut changed = paper.clone();
    changed
        .versions
        .last_mut()
        .unwrap()
        .archive
        .sha256
        .push('0');
    assert_eq!(w.app.referee_retry_due(&changed, &failed), None);
    changed = paper.clone();
    changed.claims_revision += 1;
    assert_eq!(w.app.referee_retry_due(&changed, &failed), None);
    changed = paper.clone();
    changed.versions.last_mut().unwrap().number += 1;
    assert_eq!(w.app.referee_retry_due(&changed, &failed), None);
    changed = paper.clone();
    changed.status = SubmissionStatus::Withdrawn;
    assert_eq!(w.app.referee_retry_due(&changed, &failed), None);
    w.app.reconcile().await.unwrap();
    assert_eq!(w.stores.take_job().await.unwrap().kind, JobKind::Referee);
    // An editor files S2 after enqueue, before the worker takes up the job.
    let reported = w.literature(&editor, &paper, vec![]).await;
    assert_eq!(
        w.app.begin_referee_round(&reviewer, id).await.unwrap(),
        failed
    );
    assert_eq!(w.app.submission_view(&author, id).await.unwrap(), reported);
    assert!(matches!(
        w.app.preview_decision(&author, id).await.unwrap(),
        Decision::Pending {
            awaiting: Stage::Escape,
            ..
        }
    ));
}

#[tokio::test]
async fn interrupted_queue_marks_automatic_and_oracle_blocked_retries_by_round() {
    let w = World::new().await;
    let author = w.person("author", &[]).await;
    let reviewer = w.person("reviewer", &[Role::Reviewer]).await;
    let editor = w.person("editor", &[Role::Editor]).await;
    let (paper, _) = legacy_precheck_failure(&w, &author, &reviewer).await;
    let rows = w.app.interrupted_reviews(&editor).await.unwrap();
    assert!(rows[0].retryable && rows[0].restartable);
    let legacy = serde_json::to_value(&rows[0]).unwrap();
    assert!(legacy.get("automatic").is_none() && legacy.get("oracle_blocked").is_none());

    for number in [2, 3] {
        w.app.restart_referee(&editor, &paper.id).await.unwrap();
        w.app
            .update_referee_round(
                &reviewer,
                &paper.id,
                number,
                RoundUpdate::Referee(interrupted_step(chrono::Utc::now(), true)),
            )
            .await
            .unwrap();
        finish_interrupted_round(&w, &reviewer, &paper, number, skipped()).await;
        // The previous round's block must not follow an editor restart.
        let rows = w.app.interrupted_reviews(&reviewer).await.unwrap();
        assert_eq!(rows[0].round, number);
        assert!(!rows[0].restartable);
        let automatic = serde_json::to_value(&rows[0]).unwrap();
        assert_eq!(automatic["automatic"], true);
        assert!(automatic.get("oracle_blocked").is_none());
        w.app
            .block_unconfigured_oracle_retry(
                &reviewer,
                &cma_test_job(&paper),
                &TestAgentLease(true),
            )
            .await
            .unwrap();
        let rows = w.app.interrupted_reviews(&editor).await.unwrap();
        assert!(rows[0].retryable && rows[0].restartable);
        let blocked = serde_json::to_value(&rows[0]).unwrap();
        assert_eq!(blocked["oracle_blocked"], true);
        assert!(blocked.get("automatic").is_none());
    }
}

#[tokio::test]
async fn staff_list_only_current_interruptions_until_restart_or_delivery() {
    let w = World::new().await;
    let author = w.person("author", &[]).await;
    let reviewer = w.person("reviewer", &[Role::Reviewer]).await;
    let editor = w.person("editor", &[Role::Editor]).await;
    let mut papers = Vec::new();
    let now = chrono::Utc::now();
    for days in [0, 10] {
        let draft = w.submit(&author, "t", false).await;
        let paper = w.review_paper(&author, &draft).await;
        w.app
            .begin_referee_round(&reviewer, &paper.id)
            .await
            .unwrap();
        for update in [
            RoundUpdate::Referee(Step {
                engine: Some("private engine".into()),
                state: StepState::Failed {
                    reason: "CMA step deadline exceeded".into(),
                    detail: Some("private detail".into()),
                    retryable: days == 0,
                    at: now - chrono::Duration::days(days),
                },
                ..Step::pending()
            }),
            RoundUpdate::Audit(skipped()),
            RoundUpdate::Advice(skipped()),
            RoundUpdate::Letter(skipped()),
            RoundUpdate::Formal(skipped()),
        ] {
            w.app
                .update_referee_round(&reviewer, &paper.id, 1, update)
                .await
                .unwrap();
        }
        papers.push(paper);
    }
    assert!(matches!(
        w.app.interrupted_reviews(&author).await,
        Err(CoreError::Forbidden(_))
    ));
    let rows = w.app.interrupted_reviews(&editor).await.unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        serde_json::to_value(&rows[0]).unwrap(),
        serde_json::json!({
            "submission": papers[1].id, "kind": "paper", "purpose": "publication",
            "status": "in_review", "round": 1, "stage": "referee",
            "failed_at": now - chrono::Duration::days(10), "retryable": false, "restartable": true,
        })
    );
    assert!(rows[1].retryable);
    let visible = w.app.interrupted_reviews(&reviewer).await.unwrap();
    assert_eq!(visible.len(), 2);
    assert!(visible.iter().all(|row| !row.restartable));
    w.app.restart_referee(&editor, &papers[1].id).await.unwrap();
    assert_eq!(w.app.interrupted_reviews(&editor).await.unwrap(), rows[1..]);
    w.app
        .send_feedback(
            &editor,
            &papers[0].id,
            NewLetter {
                assessment: None,
                subject: "Review update".into(),
                body: "Feedback from the editor.".into(),
                note: String::new(),
            },
        )
        .await
        .unwrap();
    assert!(w.app.interrupted_reviews(&editor).await.unwrap().is_empty());
}

#[tokio::test]
async fn staff_can_retry_only_a_settled_failed_recheck_of_a_rejected_submission() {
    let w = World::new().await;
    let author = w.person("author", &[]).await;
    let reviewer = w.person("reviewer", &[Role::Reviewer]).await;
    let editor = w.person("editor", &[Role::Editor]).await;
    let draft = w.submit(&author, "t", false).await;
    let paper = w.review_paper(&author, &draft).await;
    w.app
        .begin_referee_round(&reviewer, &paper.id)
        .await
        .unwrap();
    w.app
        .update_referee_round(
            &reviewer,
            &paper.id,
            1,
            RoundUpdate::Referee(done_step(referee_report(Some(Recommendation::Reject)))),
        )
        .await
        .unwrap();
    let mut audit = audit_for(
        &paper,
        Recommendation::Reject,
        Correctness::Correct,
        ProofShape::BindOnly,
        Some("Known theorem".into()),
    );
    audit.concerns.push(AuditedConcern {
        evidence: String::new(),
        basis: "offline".into(),
        location: "Theorem 1".into(),
        concern: "Is the cited proof a companion to this contribution?".into(),
        status: ConcernStatus::NotCheckable,
        note: "Check the source identity.".into(),
    });
    let reviewed = audited(&w, &reviewer, &paper, audit).await;
    assert_eq!(reviewed.status, SubmissionStatus::NotAccepted);
    for update in [
        RoundUpdate::Advice(skipped()),
        RoundUpdate::Letter(skipped()),
        RoundUpdate::Formal(skipped()),
    ] {
        w.app
            .update_referee_round(&reviewer, &paper.id, 1, update)
            .await
            .unwrap();
    }
    assert!(w.app.restart_referee(&editor, &paper.id).await.is_err());
    w.app
        .respond_to_finding(
            &author,
            &paper.id,
            NewFindingResponse {
                round: 1,
                concern: 0,
                version: 1,
                claims_revision: paper.claims_revision,
                body: "Please compare the version-bound formal companion and its authorship."
                    .into(),
            },
        )
        .await
        .unwrap();
    let recheck = w
        .app
        .begin_referee_round(&reviewer, &paper.id)
        .await
        .unwrap();
    assert_eq!(recheck.current().unwrap().number, 2);
    w.app
        .update_referee_round(
            &reviewer,
            &paper.id,
            2,
            RoundUpdate::Referee(Step {
                state: StepState::Failed {
                    reason: "CMA refusal: Billing".into(),
                    detail: None,
                    retryable: false,
                    at: chrono::Utc::now(),
                },
                ..Step::pending()
            }),
        )
        .await
        .unwrap();
    assert!(w.app.restart_referee(&editor, &paper.id).await.is_err());
    assert!(!w.app.interrupted_reviews(&editor).await.unwrap()[0].restartable);
    for update in [
        RoundUpdate::Audit(skipped()),
        RoundUpdate::Advice(skipped()),
        RoundUpdate::Letter(skipped()),
        RoundUpdate::Formal(skipped()),
    ] {
        w.app
            .update_referee_round(&reviewer, &paper.id, 2, update)
            .await
            .unwrap();
    }
    let before = w.app.referee_file(&paper.id).await.unwrap().0;
    assert!(w.app.interrupted_reviews(&editor).await.unwrap()[0].restartable);
    let before_paper = w.app.submission(&author, &paper.id).await.unwrap();
    for caller in [&author, &reviewer] {
        assert!(matches!(
            w.app.restart_referee(caller, &paper.id).await,
            Err(CoreError::Forbidden(_))
        ));
    }
    let retried = w.app.restart_referee(&editor, &paper.id).await.unwrap();
    assert_eq!(retried.rounds.len(), 3);
    assert_eq!(retried.rounds[..2], before.rounds);
    assert_eq!(retried.finding_responses, before.finding_responses);
    assert_eq!(retried.letters, before.letters);
    let latest = retried.current().unwrap();
    assert_eq!(latest.version, 1);
    assert_eq!(latest.claims_revision, paper.claims_revision);
    assert_eq!(
        latest.source_sha256,
        before.current().unwrap().source_sha256
    );
    assert!(
        before
            .recheck_requests
            .iter()
            .all(|trigger| latest.recheck_requests.contains(trigger))
    );
    assert!(
        latest
            .recheck_requests
            .contains(&"operational-retry:r2".into())
    );
    assert_eq!(
        w.app.submission(&author, &paper.id).await.unwrap(),
        before_paper
    );
    assert_eq!(
        w.app
            .begin_referee_round(&reviewer, &paper.id)
            .await
            .unwrap(),
        retried
    );
    assert!(
        w.app
            .ports
            .records
            .for_submission(&paper.id)
            .await
            .unwrap()
            .is_none()
    );
    assert!(w.app.restart_referee(&editor, &paper.id).await.is_err());
    for update in [
        RoundUpdate::Referee(skipped()),
        RoundUpdate::Audit(skipped()),
        RoundUpdate::Advice(skipped()),
        RoundUpdate::Letter(skipped()),
        RoundUpdate::Formal(skipped()),
    ] {
        w.app
            .update_referee_round(&reviewer, &paper.id, 3, update)
            .await
            .unwrap();
    }
    assert!(w.app.restart_referee(&editor, &paper.id).await.is_err());
}

#[tokio::test]
async fn staff_can_retry_a_settled_failed_private_review_without_rewriting_history() {
    fn failed<T>() -> Step<T> {
        Step {
            state: StepState::Failed {
                reason: "Terminal provider queue expiry".into(),
                detail: None,
                retryable: false,
                at: chrono::Utc::now(),
            },
            ..Step::pending()
        }
    }
    let w = World::new().await;
    let author = w.person("author", &[]).await;
    let reviewer = w.person("reviewer", &[Role::Reviewer]).await;
    let editor = w.person("editor", &[Role::Editor]).await;
    let mut draft = w.submit(&author, "t", false).await;
    draft.purpose = SubmissionPurpose::ReviewOnly;
    draft.analysis_visibility = Visibility::Private;
    w.app.save(&mut draft).await.unwrap();
    let paper = w.review_paper(&author, &draft).await;
    w.app
        .begin_referee_round(&reviewer, &paper.id)
        .await
        .unwrap();
    w.app
        .update_referee_round(
            &reviewer,
            &paper.id,
            1,
            RoundUpdate::Referee(done_step(referee_report(Some(
                Recommendation::MinorRevision,
            )))),
        )
        .await
        .unwrap();
    let audit = audit_for(
        &paper,
        Recommendation::MinorRevision,
        Correctness::Correct,
        ProofShape::BindOnly,
        None,
    );
    let reviewed = audited(&w, &reviewer, &paper, audit.clone()).await;
    assert_eq!(reviewed.status, SubmissionStatus::ReviewComplete);
    assert!(w.app.restart_referee(&editor, &paper.id).await.is_err());
    for update in [
        RoundUpdate::Advice(failed()),
        RoundUpdate::Letter(failed()),
        RoundUpdate::Formal(Step {
            state: StepState::Skipped {
                reason: "Private review".into(),
            },
            ..Step::pending()
        }),
    ] {
        w.app
            .update_referee_round(&reviewer, &paper.id, 1, update)
            .await
            .unwrap();
    }
    let before = w.app.referee_file(&paper.id).await.unwrap().0;
    assert!(before.current().unwrap().is_settled());
    let rows = w.app.interrupted_reviews(&editor).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].submission, paper.id);
    assert_eq!(rows[0].purpose, SubmissionPurpose::ReviewOnly);
    assert_eq!(rows[0].status, "review_complete");
    assert_eq!(rows[0].stage, "advice");
    assert!(rows[0].restartable);
    for caller in [&author, &reviewer] {
        assert!(matches!(
            w.app.restart_referee(caller, &paper.id).await,
            Err(CoreError::Forbidden(_))
        ));
    }
    let retried = w.app.restart_referee(&editor, &paper.id).await.unwrap();
    assert_eq!(retried.rounds.len(), 2);
    assert!(w.app.interrupted_reviews(&editor).await.unwrap().is_empty());
    assert_eq!(retried.rounds[0], before.rounds[0]);
    assert_eq!(retried.letters, before.letters);
    assert_eq!(
        retried.current().unwrap().recheck_requests,
        ["operational-retry:r1"]
    );
    assert_eq!(
        w.app.submission(&author, &paper.id).await.unwrap(),
        reviewed
    );
    assert!(w.app.restart_referee(&editor, &paper.id).await.is_err());
    assert_eq!(
        w.app
            .begin_referee_round(&reviewer, &paper.id)
            .await
            .unwrap(),
        retried
    );

    w.app
        .update_referee_round(
            &reviewer,
            &paper.id,
            2,
            RoundUpdate::Referee(done_step(referee_report(Some(
                Recommendation::MinorRevision,
            )))),
        )
        .await
        .unwrap();
    w.app
        .update_referee_round(
            &reviewer,
            &paper.id,
            2,
            RoundUpdate::Audit(done_step(audit)),
        )
        .await
        .unwrap();
    let reapplied = w
        .app
        .apply_referee_audit(&reviewer, &paper.id, 2)
        .await
        .unwrap();
    assert_eq!(reapplied.status, SubmissionStatus::ReviewComplete);
    assert!(reapplied.decision.is_none());
    assert_eq!(reapplied.versions, reviewed.versions);
    assert_eq!(reapplied.analysis_visibility, Visibility::Private);
    assert!(!reapplied.open_to_contributors);
    assert_eq!(
        &reapplied.reports[..reviewed.reports.len()],
        &reviewed.reports
    );
    assert!(
        w.app
            .ports
            .records
            .for_submission(&paper.id)
            .await
            .unwrap()
            .is_none()
    );
    for update in [
        RoundUpdate::Advice(done_step(Advice {
            value: None,
            summary: "Clarify the hypotheses.".into(),
            improvements: vec![],
            formalization: vec![],
        })),
        RoundUpdate::Letter(done_step(LetterDraft {
            subject: "Private review".into(),
            body: "Please clarify the hypotheses.".into(),
            note: String::new(),
        })),
        RoundUpdate::Formal(Step {
            state: StepState::Skipped {
                reason: "Private review".into(),
            },
            ..Step::pending()
        }),
    ] {
        w.app
            .update_referee_round(&reviewer, &paper.id, 2, update)
            .await
            .unwrap();
    }
    let finished = w.app.referee_file(&paper.id).await.unwrap().0;
    assert_eq!(finished.rounds[0], before.rounds[0]);
    assert_eq!(finished.letters.len(), 1);
    assert_eq!(finished.letters[0].round, Some(2));
    assert_eq!(finished.letters[0].assessment, None);
    let summary = w.app.review_summary(&author, &paper.id).await.unwrap();
    assert_eq!(summary.round, Some(2));
    assert!(summary.delivered_at.is_some());
    assert!(!summary.interrupted && !summary.in_progress);
    assert!(w.app.restart_referee(&editor, &paper.id).await.is_err());
}

#[tokio::test]
async fn archive_search_filters_before_pagination_and_never_reads_private_revisions() {
    let w = World::new().await;
    let author = w.person("author", &[]).await;
    let mut ids = vec![];
    for n in 1..=5 {
        let mut s = w.submit(&author, "t", false).await;
        s.title = format!("Prime gaps {n}");
        s.abstract_text = "UniquePublicationWord".into();
        s.analysis_visibility = if n % 2 == 0 {
            Visibility::Private
        } else {
            Visibility::Public
        };
        let id = RecordId::format(2026, n);
        s.status = SubmissionStatus::Accepted { record: id.clone() };
        w.app.save(&mut s).await.unwrap();
        w.app
            .ports
            .records
            .insert(&Record {
                kind: s.kind,
                id: id.clone(),
                submission: s.id.clone(),
                title: s.title.clone(),
                authors: s.authors.clone(),
                publication: Some(Box::new(s.clone())),
                basis: AdmissionBasis::EscapeWitness,
                accepted_by: author.person.clone(),
                accepted_at: w.app.ports.clock.now(),
            })
            .await
            .unwrap();
        ids.push((id, s.id));
    }
    let query = PaperSearch {
        exclude_kind: None,
        q: Some("UniquePublicationWord".into()),
        author: Some("Author".into()),
        msc: Some("11".into()),
        kind: Some(SubmissionKind::Paper),
    };
    let first = w
        .app
        .search_papers(query.clone(), Some(2), None)
        .await
        .unwrap();
    assert_eq!(
        first
            .items
            .iter()
            .map(|s| s.record.as_str())
            .collect::<Vec<_>>(),
        vec!["WP-2026-0005", "WP-2026-0003"]
    );
    let second = w
        .app
        .search_papers(query, Some(2), first.next_before)
        .await
        .unwrap();
    assert_eq!(second.items.len(), 1);
    assert_eq!(second.items[0].record.as_str(), "WP-2026-0001");
    assert!(second.next_before.is_none());
    let mut revised = w.app.load(&ids[4].1).await.unwrap();
    revised.title = "PrivateRevisionWord".into();
    revised.abstract_text = "PrivateRevisionWord".into();
    w.app.save(&mut revised).await.unwrap();
    assert!(
        w.app
            .search_papers(
                PaperSearch {
                    q: Some("PrivateRevisionWord".into()),
                    ..Default::default()
                },
                None,
                None
            )
            .await
            .unwrap()
            .items
            .is_empty()
    );
    w.app
        .set_analysis_visibility(&author, &ids[4].1, Visibility::Private)
        .await
        .unwrap();
    assert!(
        w.app
            .search_papers(
                PaperSearch {
                    q: Some(ids[4].0.to_string()),
                    ..Default::default()
                },
                None,
                None
            )
            .await
            .unwrap()
            .items
            .is_empty()
    );
    assert!(
        w.app
            .search_papers(
                PaperSearch {
                    q: Some("*".into()),
                    ..Default::default()
                },
                None,
                None
            )
            .await
            .is_err()
    );
}

#[tokio::test]
async fn portable_review_preserves_provenance_and_author_only_access() {
    let w = World::new().await;
    let author = w.person("author", &[]).await;
    let stranger = w.person("stranger", &[]).await;
    let staff = w.person("reviewer", &[Role::Reviewer]).await;
    let s = w.submit(&author, "t", false).await;
    assert!(matches!(
        w.app.review_report(&stranger, &s.id).await,
        Err(CoreError::NotFound { .. })
    ));
    let report = w.app.review_report(&author, &s.id).await.unwrap();
    assert_eq!(report.version, 1);
    assert_eq!(report.source_sha256, s.versions[0].archive.sha256);
    assert_eq!(report.claims_revision, 0);
    assert_eq!(report.service, "Orchestra");
    let staff_report = w.app.review_report(&staff, &s.id).await.unwrap();
    assert_eq!(
        serde_json::to_value(report).unwrap(),
        serde_json::to_value(staff_report).unwrap()
    );
}

#[tokio::test]
async fn private_review_has_no_publication_and_retains_evidence_through_revisions() {
    let w = World::new().await;
    let author = w.person("review-author", &[]).await;
    let stranger = w.person("stranger", &[]).await;
    let reviewer = w.person("reviewer", &[Role::Reviewer, Role::Editor]).await;
    let new: NewPaper = serde_json::from_value(serde_json::json!({
        "purpose":"review_only", "review_scope":"Check the boundary case and the main argument.",
        "processing_consent":AI_PROCESSING_CONSENT_VERSION,
        "ai_disclosure":{"level":"none","statement":"No AI."},
        "make_public_after_acceptance":true
    }))
    .unwrap();
    let draft = w
        .app
        .submit_paper(
            &author,
            new,
            Upload {
                filename: "t.tex".into(),
                bytes: b"source v1".to_vec(),
            },
        )
        .await
        .unwrap();
    assert_eq!(draft.analysis_visibility, Visibility::Private);
    assert!(
        w.app
            .set_open_to_contributors(&author, &draft.id, true)
            .await
            .is_err()
    );
    let paper = w.review_paper(&author, &draft).await;
    assert!(paper.decision.is_none());
    w.app
        .begin_referee_round(&reviewer, &paper.id)
        .await
        .unwrap();
    w.app
        .update_referee_round(
            &reviewer,
            &paper.id,
            1,
            RoundUpdate::Referee(done_step(referee_report(Some(Recommendation::Reject)))),
        )
        .await
        .unwrap();
    // A known/bind-only result is still a successful review service.
    let mut audit = audit_for(
        &paper,
        Recommendation::MajorRevision,
        Correctness::Gap,
        ProofShape::BindOnly,
        Some("Known theorem".into()),
    );
    audit.concerns.push(AuditedConcern {
        concern: "Boundary hypothesis is missing".into(),
        status: ConcernStatus::Confirmed,
        note: "Include the zero case.".into(),
        evidence: "At n = 0 the left side is 0 and the claimed lower bound is 1.".into(),
        basis: "offline".into(),
        location: "Theorem 1, final inequality".into(),
    });
    let reviewed = audited(&w, &reviewer, &paper, audit).await;
    assert_eq!(reviewed.status, SubmissionStatus::ReviewComplete);
    assert!(reviewed.decision.is_none());
    assert!(
        w.app
            .ports
            .records
            .for_submission(&paper.id)
            .await
            .unwrap()
            .is_none()
    );
    assert!(w.app.decide(&reviewer, &paper.id).await.is_err());
    assert!(
        w.app
            .set_analysis_visibility(&author, &paper.id, Visibility::Public)
            .await
            .is_err()
    );
    assert!(matches!(
        w.app.review_report(&stranger, &paper.id).await,
        Err(CoreError::NotFound { .. })
    ));
    for update in [
        RoundUpdate::Advice(done_step(Advice {
            value: None,
            summary: "Fix the zero case.".into(),
            improvements: vec![],
            formalization: vec![],
        })),
        RoundUpdate::Letter(done_step(LetterDraft {
            subject: "Private review".into(),
            body: "Dear Author,\n\nPlease include the boundary case.".into(),
            note: String::new(),
        })),
        RoundUpdate::Formal(Step {
            state: StepState::Skipped {
                reason: "Review-only service".into(),
            },
            ..Step::pending()
        }),
    ] {
        w.app
            .update_referee_round(&reviewer, &paper.id, 1, update)
            .await
            .unwrap();
    }
    let report = w.app.review_report(&author, &paper.id).await.unwrap();
    assert!(report.markdown().contains("left side is 0"));
    assert!(report.markdown().contains(REVIEW_METHOD));
    assert!(report.decision.is_none());
    assert!(report.markdown().contains("Required knowledge queries"));
    assert!(report.markdown().contains("Knowledge relation: Unknown"));
    assert!(report.markdown().contains("Saved response SHA-256"));
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["review"]["rounds"][0]["knowledge_contract"], 4);
    assert!(
        json["review"]["rounds"][0]["knowledge_events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["event"] == "coverage_assessed")
    );
    assert_eq!(
        report.review.rounds[0].review_contract,
        MANUSCRIPT_PROVENANCE_CONTRACT
    );
    assert_eq!(
        report.review.rounds[0].review_method.as_deref(),
        Some(REVIEW_METHOD)
    );
    assert!(
        report.review.rounds[0]
            .audit
            .done()
            .unwrap()
            .claims
            .iter()
            .all(|claim| claim.methodology.is_some())
    );
    assert_eq!(
        report.review.rounds[0].source_sha256,
        paper.current_version().unwrap().archive.sha256
    );
    assert!(
        report.review.letters[0]
            .body
            .contains("private Mathesis review is complete")
    );
    assert!(!report.review.letters[0].body.contains("not accepted"));
    assert!(report.review.rounds[0].advice.is_none());
    let new = NewFindingResponse {
        round: 1,
        concern: 0,
        version: 1,
        claims_revision: paper.claims_revision,
        body: "The zero case is covered by the displayed convention; please check it.".into(),
    };
    assert!(
        w.app
            .respond_to_finding(&stranger, &paper.id, new.clone())
            .await
            .is_err()
    );
    let responded = w
        .app
        .respond_to_finding(&author, &paper.id, new.clone())
        .await
        .unwrap();
    let replay = w
        .app
        .respond_to_finding(&author, &paper.id, new)
        .await
        .unwrap();
    assert_eq!(responded.finding_responses, replay.finding_responses);
    assert_eq!(replay.finding_responses.len(), 1);
    let round2 = w
        .app
        .begin_referee_round(&reviewer, &paper.id)
        .await
        .unwrap();
    assert_eq!(round2.current().unwrap().number, 2);
    assert!(
        w.app
            .recheck_evidence(&reviewer, &paper.id)
            .await
            .unwrap()
            .contains("displayed convention")
    );
    assert!(round2.current().unwrap().audit.done().is_none());
    assert_eq!(
        round2.current().unwrap().review_contract,
        MANUSCRIPT_PROVENANCE_CONTRACT
    );
    w.app
        .update_referee_round(
            &reviewer,
            &paper.id,
            2,
            RoundUpdate::Referee(round2.rounds[0].referee.clone()),
        )
        .await
        .unwrap();
    let mut recheck = audit_for(
        &paper,
        Recommendation::MinorRevision,
        Correctness::Correct,
        ProofShape::Content,
        None,
    );
    assert!(
        w.app
            .update_referee_round(
                &reviewer,
                &paper.id,
                2,
                RoundUpdate::Audit(done_step(recheck.clone()))
            )
            .await
            .is_err()
    );
    recheck.response_assessments.push(ResponseAssessment {
        response_id: replay.finding_responses[0].id.clone(),
        status: ResponseDisposition::Addressed,
        explanation: "The explicit convention establishes the zero case.".into(),
        evidence: vec![],
    });
    for bad in [
        ResponseAssessment {
            response_id: "invented".into(),
            ..recheck.response_assessments[0].clone()
        },
        ResponseAssessment {
            evidence: vec![ReviewEvidenceReference {
                path: "missing.json".into(),
                sha256: "invented".into(),
            }],
            ..recheck.response_assessments[0].clone()
        },
    ] {
        let mut invalid = recheck.clone();
        invalid.response_assessments = vec![bad];
        assert!(
            w.app
                .update_referee_round(
                    &reviewer,
                    &paper.id,
                    2,
                    RoundUpdate::Audit(done_step(invalid))
                )
                .await
                .is_err()
        );
    }
    w.app
        .update_referee_round(
            &reviewer,
            &paper.id,
            2,
            RoundUpdate::Audit(done_step(recheck)),
        )
        .await
        .unwrap();
    let export = w.app.review_report(&author, &paper.id).await.unwrap();
    assert!(
        export
            .markdown()
            .contains("explicit convention establishes")
    );
    assert!(
        export
            .markdown()
            .contains("Reviewer conclusion on version 1: Addressed")
    );
    assert_eq!(
        export.review.rounds[0].audit.done().unwrap().concerns[0].status,
        ConcernStatus::Confirmed
    );
    w.app.reconcile_private_rechecks().await.unwrap();
    let revised = w
        .app
        .upload_version(
            &author,
            &paper.id,
            Upload {
                filename: "t.tex".into(),
                bytes: b"source v2".to_vec(),
            },
            "Explain zero case".into(),
            Some(AI_PROCESSING_CONSENT_VERSION.into()),
        )
        .await
        .unwrap();
    assert_eq!(revised.status, SubmissionStatus::Draft);
    assert!(
        w.app
            .respond_to_finding(
                &author,
                &paper.id,
                NewFindingResponse {
                    round: 1,
                    concern: 0,
                    version: 1,
                    claims_revision: paper.claims_revision,
                    body: "stale".into()
                }
            )
            .await
            .is_err()
    );
    let report = w.app.review_report(&author, &paper.id).await.unwrap();
    assert_ne!(report.source_sha256, report.review.rounds[0].source_sha256);
    assert!(report.markdown().contains("Author response on version 1"));
}

#[tokio::test]
async fn concurrent_deposit_retries_discard_only_losing_source_writes() {
    struct RacingBlobs {
        store: Arc<MemoryStores>,
        barrier: tokio::sync::Barrier,
        written: std::sync::Mutex<Vec<String>>,
    }
    #[async_trait::async_trait]
    impl BlobStore for RacingBlobs {
        async fn put(&self, bytes: &[u8], content_type: &str) -> CoreResult<BlobRef> {
            let blob = BlobStore::put(self.store.as_ref(), bytes, content_type).await?;
            self.written.lock().unwrap().push(blob.id.clone());
            // All requests allocate both sources before any can win admission.
            self.barrier.wait().await;
            Ok(blob)
        }
        async fn get(&self, id: &str) -> CoreResult<Option<Vec<u8>>> {
            BlobStore::get(self.store.as_ref(), id).await
        }
        async fn discard(&self, id: &str) -> CoreResult<()> {
            BlobStore::discard(self.store.as_ref(), id).await
        }
    }
    let w = World::new().await;
    let caller = w.person("depositor", &[]).await;
    let blobs = Arc::new(RacingBlobs {
        store: w.stores.clone(),
        barrier: tokio::sync::Barrier::new(8),
        written: Default::default(),
    });
    let mut ports = w.stores.ports(Arc::new(SystemClock), Arc::new(FakeReader));
    ports.blobs = blobs.clone();
    let app = App::new(ports, Policy::default(), BTreeSet::new());
    let body: NewLeanDeposit = serde_json::from_value(serde_json::json!({
        "title":"Concurrent source", "authors":["Original author"],
        "statement":"True", "source_reference":{"kind":"url","locator":"https://example.org/proof"},
        "toolchain":"test", "license":"MIT", "solution":"import Helpers\n",
        "modules":{"Helpers":"theorem helper : True := by trivial\n"}
    }))
    .unwrap();
    let mut tasks = tokio::task::JoinSet::new();
    for _ in 0..8 {
        let (app, caller, body) = (app.clone(), caller.clone(), body.clone());
        tasks.spawn(async move { app.submit_lean_deposit(&caller, body).await.unwrap() });
    }
    let mut deposits = vec![];
    while let Some(result) = tasks.join_next().await {
        deposits.push(result.unwrap());
    }
    assert!(deposits.iter().all(|d| d.id == deposits[0].id));
    let written = blobs.written.lock().unwrap().clone();
    assert_eq!(written.len(), 16);
    let kept = [&deposits[0].source.id, &deposits[0].modules["Helpers"].id];
    for id in written {
        assert_eq!(
            BlobStore::get(w.stores.as_ref(), &id)
                .await
                .unwrap()
                .is_some(),
            kept.contains(&&id),
            "only the winner's main source and supporting module must remain"
        );
    }
    assert_eq!(
        app.lean_deposit_source(&caller, &deposits[0].id)
            .await
            .unwrap(),
        body.solution
    );
    assert_eq!(
        app.lean_deposit_modules(&caller, &deposits[0].id)
            .await
            .unwrap(),
        body.modules
    );
}

#[tokio::test]
async fn deposit_cleanup_preserves_sources_after_an_uncertain_committed_insert() {
    use crate::ports::{LeanDepositStore, Listing};
    struct CommittedError {
        store: Arc<MemoryStores>,
        conflict: bool,
    }
    #[async_trait::async_trait]
    impl LeanDepositStore for CommittedError {
        async fn get(&self, id: &str) -> CoreResult<Option<LeanDeposit>> {
            LeanDepositStore::get(self.store.as_ref(), id).await
        }
        async fn insert(&self, value: &LeanDeposit) -> CoreResult<()> {
            LeanDepositStore::insert(self.store.as_ref(), value).await?;
            if self.conflict {
                Err(CoreError::conflict("insert replay after commit"))
            } else {
                Err(CoreError::Unavailable("response lost after commit".into()))
            }
        }
        async fn replace(&self, value: &LeanDeposit, expected: u64) -> CoreResult<()> {
            LeanDepositStore::replace(self.store.as_ref(), value, expected).await
        }
        async fn list(
            &self,
            owner: &PersonId,
            limit: u32,
            before: Option<String>,
        ) -> CoreResult<Listing<LeanDeposit>> {
            LeanDepositStore::list(self.store.as_ref(), owner, limit, before).await
        }
    }
    for conflict in [false, true] {
        let w = World::new().await;
        let caller = w.person("depositor", &[]).await;
        let mut ports = w.stores.ports(Arc::new(SystemClock), Arc::new(FakeReader));
        ports.deposits = Arc::new(CommittedError {
            store: w.stores.clone(),
            conflict,
        });
        let app = App::new(ports, Policy::default(), BTreeSet::new());
        let body: NewLeanDeposit = serde_json::from_value(serde_json::json!({
            "title":"Committed source", "authors":["Original author"], "statement":"True",
            "source_reference":{"kind":"url","locator":"https://example.org/proof"},
            "toolchain":"test", "license":"MIT", "solution":"import Helpers\n",
            "modules":{"Helpers":"theorem helper : True := by trivial\n"}
        }))
        .unwrap();
        let first = app.submit_lean_deposit(&caller, body.clone()).await;
        assert_eq!(first.is_ok(), conflict);
        let saved = app
            .submit_lean_deposit(&caller, body.clone())
            .await
            .unwrap();
        assert_eq!(
            app.lean_deposit_source(&caller, &saved.id).await.unwrap(),
            body.solution
        );
        assert_eq!(
            app.lean_deposit_modules(&caller, &saved.id).await.unwrap(),
            body.modules
        );
    }
}

#[tokio::test]
async fn author_search_and_public_names_treat_both_written_forms_alike() {
    let w = World::new().await;
    let author = w.person("author", &[]).await;
    let named = |names: &[&str]| -> Vec<Author> {
        names
            .iter()
            .map(|name| Author {
                name: (*name).into(),
                person: None,
                orcid: None,
                affiliation: None,
                google_scholar: None,
                website: None,
            })
            .collect()
    };
    for (n, names) in [
        vec!["Ma, Haobo", "Zhang, Wenlin"],
        vec!["Haobo Ma"],
        vec!["Smith, John, Jr."],
        vec!["张文林"],
    ]
    .iter()
    .enumerate()
    {
        let mut s = w.submit(&author, "t", false).await;
        s.authors = named(names);
        s.analysis_visibility = Visibility::Public;
        let id = RecordId::format(2026, n as u64 + 1);
        s.status = SubmissionStatus::Accepted { record: id.clone() };
        w.app.save(&mut s).await.unwrap();
        w.app
            .ports
            .records
            .insert(&Record {
                kind: s.kind,
                id,
                submission: s.id.clone(),
                title: s.title.clone(),
                authors: s.authors.clone(),
                publication: Some(Box::new(s.clone())),
                basis: AdmissionBasis::EscapeWitness,
                accepted_by: author.person.clone(),
                accepted_at: w.app.ports.clock.now(),
            })
            .await
            .unwrap();
    }
    let found = async |name: &str| {
        w.app
            .search_papers(
                PaperSearch {
                    author: Some(name.into()),
                    ..Default::default()
                },
                None,
                None,
            )
            .await
            .unwrap()
            .items
    };
    let records = |items: &[PaperSummary]| -> Vec<String> {
        items.iter().map(|p| p.record.to_string()).collect()
    };
    let both = found("Haobo Ma").await;
    assert_eq!(records(&both), ["WP-2026-0002", "WP-2026-0001"]);
    for query in ["Ma, Haobo", "haobo ma", "MA,HAOBO"] {
        assert_eq!(found(query).await, both, "{query}");
    }
    assert_eq!(records(&found("Wenlin Zhang").await), ["WP-2026-0001"]);
    assert_eq!(records(&found("Zhang, Wenlin").await), ["WP-2026-0001"]);
    // Names outside the single-comma form are neither reordered nor merged.
    assert!(found("John Smith").await.is_empty());
    assert_eq!(records(&found("Smith, John").await), ["WP-2026-0003"]);
    assert_eq!(records(&found("文林").await), ["WP-2026-0004"]);
    assert!(found("Ma Haobo").await.is_empty());

    // One written form in reader projections; the accepted inputs stay as stored.
    let names =
        |authors: &[Author]| -> Vec<String> { authors.iter().map(|a| a.name.clone()).collect() };
    assert_eq!(names(&both[1].authors), ["Haobo Ma", "Wenlin Zhang"]);
    assert_eq!(names(&both[0].authors), ["Haobo Ma"]);
    let listed = w.app.list_papers(None, None).await.unwrap().items;
    assert_eq!(names(&listed[3].authors), ["Haobo Ma", "Wenlin Zhang"]);
    assert_eq!(names(&listed[1].authors), ["Smith, John, Jr."]);
    assert_eq!(names(&listed[0].authors), ["张文林"]);
    let first = RecordId::format(2026, 1);
    assert_eq!(
        names(&w.app.paper(&first).await.unwrap().summary.authors),
        ["Haobo Ma", "Wenlin Zhang"]
    );
    let stored = w.app.ports.records.get(&first).await.unwrap().unwrap();
    assert_eq!(names(&stored.authors), ["Ma, Haobo", "Zhang, Wenlin"]);
    assert_eq!(
        names(&stored.publication.unwrap().authors),
        ["Ma, Haobo", "Zhang, Wenlin"]
    );
    for q in ["Haobo Ma", "Ma, Haobo"] {
        let graph = w
            .app
            .research_graph(ResearchGraphQuery {
                q: Some(q.into()),
                ..Default::default()
            })
            .await
            .unwrap();
        let mut papers: Vec<_> = graph
            .nodes
            .iter()
            .map(|n| (n.id.as_str(), n.authors.join("; ")))
            .collect();
        papers.sort();
        assert_eq!(
            papers,
            [
                ("paper:WP-2026-0001", "Haobo Ma; Wenlin Zhang".to_owned()),
                ("paper:WP-2026-0002", "Haobo Ma".to_owned())
            ],
            "{q}"
        );
    }
}
