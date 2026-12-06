use super::*;
use serde_json::json;

const HEAD: &str = "1111111111111111111111111111111111111111";
const BASE: &str = "2222222222222222222222222222222222222222";
const UPSTREAM: &str = "c2c2c2c2c2c2c2c2c2c2c2c2c2c2c2c2c2c2c2c2";
const SOURCE: &[u8] = b"trusted workflow bytes\n";

fn event() -> Value {
    json!({"repository": {"id": 5, "full_name":"topic/paper"}, "pull_request": {"number":7, "state": "open",
        "head":{"repo":{"id":8,"full_name":"contributor/paper"}, "sha":HEAD, "ref":"feat/proof"},
        "base":{"repo":{"id":5}, "sha":BASE}}})
}

fn run() -> Value {
    json!({"id":23,"run_attempt":3,"head_sha":HEAD,"head_branch":"feat/proof",
        "repository":{"id":8},"head_repository":{"id":8},"path":WORKFLOW,"event":"push",
        "status":"completed","conclusion":"success"})
}

fn job() -> Value {
    json!({"run_id":23,"run_attempt":3,"head_sha":HEAD,"name":JOB,"status":"completed",
        "conclusion":"success","steps":[{"name":format!("Verified against {BASE} with trureturing {UPSTREAM}"),
        "status":"completed","conclusion":"success"}]})
}

fn lookup(runs: Vec<Value>, workflow: &[u8], jobs: Vec<Value>) -> (Decision, usize) {
    lookup_event(&event(), runs, workflow, jobs)
}

fn lookup_event(
    event: &Value,
    runs: Vec<Value>,
    workflow: &[u8],
    jobs: Vec<Value>,
) -> (Decision, usize) {
    let mut requests = 0;
    let decision = decide(event, SOURCE, |args| {
        requests += 1;
        match requests {
            1 => {
                assert_eq!(
                    args,
                    [
                        "repos/contributor/paper/actions/workflows/paper-proof.yml/runs",
                        "-f",
                        &format!("head_sha={HEAD}"),
                        "-f",
                        "branch=feat/proof",
                        "-f",
                        "per_page=100",
                        "--paginate",
                        "--slurp"
                    ]
                );
                Ok(serde_json::to_vec(&json!([{"workflow_runs": runs}]))?)
            }
            2 => {
                assert_eq!(
                    args,
                    [
                        &format!("repos/contributor/paper/contents/{WORKFLOW}"),
                        "-f",
                        &format!("ref={HEAD}"),
                        "-H",
                        "Accept: application/vnd.github.raw+json"
                    ]
                );
                Ok(workflow.to_vec())
            }
            3 => {
                assert_eq!(
                    args,
                    ["repos/contributor/paper/actions/runs/23/attempts/3/jobs?per_page=100"]
                );
                Ok(serde_json::to_vec(&json!({"jobs":jobs}))?)
            }
            4 => {
                assert_eq!(
                    args,
                    [
                        &format!("repos/topic/paper/commits/{HEAD}/check-runs"),
                        "-f",
                        "check_name=Fork proof precheck",
                        "-f",
                        "app_id=15368",
                        "-f",
                        "filter=all",
                        "-f",
                        "per_page=100",
                        "--paginate",
                        "--slurp"
                    ]
                );
                Ok(br#"[{"total_count":0,"check_runs":[]}]"#.to_vec())
            }
            _ => panic!("unexpected extra request"),
        }
    })
    .unwrap();
    (decision, requests)
}

#[test]
fn opened_and_reopened_read_the_current_push_even_without_a_body_link() {
    for action in ["opened", "reopened"] {
        let mut pr = event();
        pr["action"] = json!(action);
        pr["pull_request"]["body"] = json!("No run link");
        let (result, _) = lookup_event(&pr, vec![run()], SOURCE, vec![job()]);
        assert!(result.admitted && !result.existing && !result.noop);
        let (missing, _) = lookup_event(&pr, vec![], SOURCE, vec![]);
        assert!(!missing.admitted && !missing.existing && !missing.noop);
    }
}

#[test]
fn green_push_and_manual_rerun_bind_to_fork_workflow_attempt_and_base() {
    for trigger in ["push", "workflow_dispatch"] {
        let mut r = run();
        r["event"] = json!(trigger);
        let (decision, reads) = lookup(vec![r], SOURCE, vec![job()]);
        assert_eq!(reads, 4);
        assert!(decision.admitted);
        assert_eq!(decision.upstream_binding.as_deref(), Some(UPSTREAM));
        assert!(decision.detail.contains("/actions/runs/23/attempts/3"));
    }
}

#[test]
fn reads_the_resolved_library_revision_from_one_verified_step() {
    let upstream = "c2c2c2c2c2c2c2c2c2c2c2c2c2c2c2c2c2c2c2c2";
    let mut verified = job();
    verified["steps"][0]["name"] = json!(format!(
        "Verified against {BASE} with trureturing {upstream}"
    ));
    let (result, _) = lookup(vec![run()], SOURCE, vec![verified.clone()]);
    assert!(result.admitted);
    assert_eq!(result.upstream_binding.as_deref(), Some(upstream));

    let mut disabled = job();
    disabled["steps"][0]["name"] = json!(format!("Verified against {BASE} without trureturing"));
    let (result, _) = lookup(vec![run()], SOURCE, vec![disabled]);
    assert!(result.admitted);
    assert_eq!(result.upstream_binding.as_deref(), Some("disabled"));
    let mut duplicate = verified.clone();
    duplicate["steps"]
        .as_array_mut()
        .unwrap()
        .push(job()["steps"][0].clone());
    assert!(!lookup(vec![run()], SOURCE, vec![duplicate]).0.admitted);
    assert!(
        !lookup(vec![run()], SOURCE, vec![verified.clone(), job()])
            .0
            .admitted
    );
    for bad in [
        "dev",
        "a1b2c3",
        &upstream.to_uppercase(),
        &format!("{upstream}\nfoo=bar"),
    ] {
        verified["steps"][0]["name"] =
            json!(format!("Verified against {BASE} with trureturing {bad}"));
        assert!(
            !lookup(vec![run()], SOURCE, vec![verified.clone()])
                .0
                .admitted
        );
    }
}

#[test]
fn a_newer_pr_event_in_the_fork_does_not_hide_the_latest_push_precheck() {
    let mut pr = run();
    pr["id"] = json!(24);
    pr["event"] = json!("pull_request_target");
    assert!(
        lookup(vec![pr.clone(), run()], SOURCE, vec![job()])
            .0
            .admitted
    );
    let mut failed = run();
    failed["conclusion"] = json!("failure");
    assert!(
        !lookup(vec![pr, failed, run()], SOURCE, vec![job()])
            .0
            .admitted
    );
}

#[test]
fn successful_and_active_formal_runs_are_reused_only_for_this_pr_and_attempt() {
    let check = json!({"app":{"id":15368,"slug":"github-actions"}, "name":"Fork proof precheck",
        "head_sha":HEAD,"status":"completed","conclusion":"success",
        "external_id":format!("paper-proof:7:{BASE}:{HEAD}:31:2:{UPSTREAM}")});
    let formal = json!({"id":31,"run_attempt":2,"event":"pull_request_target","path":".github/workflows/paper-proof.yml",
        "head_sha":HEAD,"repository":{"id":5},"head_repository":{"id":8},"status":"completed","conclusion":"success"});
    let bound_evidence = |check: Value, run: Value, revision: &str| -> Option<String> {
        existing_formal(&event(), HEAD, BASE, revision, &mut |args| {
            if args[0].ends_with("/check-runs") {
                Ok(serde_json::to_vec(
                    &json!([{"check_runs":[]},{"check_runs":[check]}]),
                )?)
            } else {
                assert_eq!(args, ["repos/topic/paper/actions/runs/31/attempts/2"]);
                Ok(serde_json::to_vec(&run)?)
            }
        })
        .unwrap()
    };
    let evidence = |check, run| bound_evidence(check, run, UPSTREAM);
    let mut library_check = check.clone();
    library_check["external_id"] = json!(format!("paper-proof:7:{BASE}:{HEAD}:31:2:{HEAD}"));
    assert!(bound_evidence(library_check.clone(), formal.clone(), HEAD).is_some());
    assert!(bound_evidence(library_check.clone(), formal.clone(), BASE).is_none());
    assert!(bound_evidence(check.clone(), formal.clone(), HEAD).is_none());
    assert!(evidence(library_check, formal.clone()).is_none());
    let mut unbound = check.clone();
    unbound["external_id"] = json!(format!("paper-proof:7:{BASE}:{HEAD}:31:2"));
    assert!(evidence(unbound, formal.clone()).is_none());
    let original = evidence(check.clone(), formal.clone()).unwrap();
    assert!(original.contains("already passed"));
    let mut active = formal.clone();
    active["status"] = json!("in_progress");
    active["conclusion"] = Value::Null;
    let mut started = check.clone();
    started["status"] = json!("in_progress");
    started["conclusion"] = Value::Null;
    assert!(
        evidence(started, active)
            .unwrap()
            .contains("already running")
    );
    for (pointer, value) in [
        ("/head_repository/id", json!(70)),
        ("/conclusion", json!("failure")),
        ("/run_attempt", json!(3)),
        ("/event", json!("push")),
        ("/path", json!("other.yml")),
    ] {
        let mut other = formal.clone();
        *other.pointer_mut(pointer).unwrap() = value;
        assert!(evidence(check.clone(), other).is_none());
    }
    for (pointer, value) in [
        (
            "/external_id",
            json!(format!("paper-proof:1:{BASE}:{HEAD}:31:2")),
        ),
        ("/app/id", json!(42)),
        (
            "/external_id",
            json!(format!("paper-proof:7:{HEAD}:{HEAD}:31:2")),
        ),
    ] {
        let mut other = check.clone();
        *other.pointer_mut(pointer).unwrap() = value;
        assert!(evidence(other, formal.clone()).is_none());
    }
}

#[test]
fn missing_pending_failed_cancelled_and_skipped_stop_before_job_lookup() {
    let (missing, reads) = lookup(vec![], SOURCE, vec![]);
    assert_eq!(reads, 1);
    assert!(!missing.admitted && missing.detail.contains("Enable Actions"));
    for (status, conclusion, message) in [
        ("in_progress", Value::Null, "pending"),
        ("completed", json!("cancelled"), "did not pass"),
        ("completed", json!("failure"), "did not pass"),
        ("completed", json!("skipped"), "did not pass"),
    ] {
        let mut r = run();
        r["status"] = json!(status);
        r["conclusion"] = conclusion;
        let (decision, reads) = lookup(vec![r], SOURCE, vec![]);
        assert!(!decision.admitted && decision.detail.contains(message));
        assert_eq!(reads, 1);
    }
}

#[test]
fn wrong_repository_revision_branch_trigger_or_workflow_is_rejected() {
    for (pointer, value) in [
        ("/head_sha", json!(BASE)),
        ("/repository/id", json!(7)),
        ("/head_repository/id", json!(7)),
        ("/head_branch", json!("other")),
        ("/event", json!("pull_request_target")),
        ("/path", json!("other.yml")),
    ] {
        let mut r = run();
        *r.pointer_mut(pointer).unwrap() = value;
        let (decision, reads) = lookup(vec![r], SOURCE, vec![]);
        assert!(!decision.admitted);
        assert_eq!(reads, 1);
    }
    let (decision, reads) = lookup(vec![run()], b"changed", vec![job()]);
    assert!(!decision.admitted && decision.detail.contains("Sync"));
    assert_eq!(reads, 2);
}

#[test]
fn green_workflow_requires_a_successful_proof_step_for_this_base_and_attempt() {
    assert!(!lookup(vec![run()], SOURCE, vec![]).0.admitted);
    for (pointer, value) in [
        ("/name", json!("Other job")),
        ("/conclusion", json!("skipped")),
        ("/head_sha", json!(BASE)),
        ("/run_id", json!(26)),
        ("/run_attempt", json!(2)),
        (
            "/steps/0/name",
            json!(format!(
                "Verified against {HEAD} with trureturing {UPSTREAM}"
            )),
        ),
        ("/steps/0/name", json!(format!("Verified against {BASE}"))),
        ("/steps/0/conclusion", json!("skipped")),
        ("/steps", json!([])),
    ] {
        let mut j = job();
        *j.pointer_mut(pointer).unwrap() = value;
        assert!(
            !lookup(vec![run()], SOURCE, vec![j]).0.admitted,
            "{pointer}"
        );
    }
}

#[test]
fn inaccessible_fork_and_invalid_pr_do_not_start_formal_verification() {
    let inaccessible = decide(&event(), SOURCE, |_| Err("permission denied".into())).unwrap();
    assert!(!inaccessible.admitted && inaccessible.detail.contains("Actions access"));
    for (pointer, value) in [
        ("/pull_request/head/repo/full_name", json!("../../test")),
        ("/pull_request/head/repo/id", json!(5)),
        ("/pull_request/head/sha", Value::Null),
        ("/repository/id", json!(9)),
    ] {
        let mut e = event();
        *e.pointer_mut(pointer).unwrap() = value;
        assert!(decide(&e, SOURCE, |_| panic!("invalid PR should not query GitHub")).is_err());
    }
}

#[test]
fn edited_pr_recovers_only_for_a_new_link_to_the_current_source_run_or_attempt() {
    let base = "https://github.com/contributor/paper/actions/runs";
    let mut e = event();
    e["action"] = json!("edited");
    let check = |e: &Value| lookup_event(e, vec![run()], SOURCE, vec![job()]);
    for body in [
        format!("Logs: {base}/23"),
        format!("[precheck]({base}/23/attempts/3)"),
    ] {
        e["changes"] = json!({"body":{"from":"Original proof"}});
        e["pull_request"]["body"] = json!(body);
        let (accepted, reads) = check(&e);
        assert!(accepted.admitted && !accepted.noop);
        assert_eq!(reads, 4);
        e["changes"]["body"]["from"] = json!(format!("Unrelated edit {body}"));
        let (same, reads) = check(&e);
        assert!(same.noop && !same.admitted);
        assert_eq!(reads, 0);
    }
    e["changes"] = json!({"body":{"from":null}});
    for (body, reads) in [
        (format!("{base}/23/attempts/2"), 1),
        (format!("{base}/24"), 1),
        (format!("{base}/23garbage"), 0),
        ("https://github.com/other/fork/actions/runs/23".into(), 0),
    ] {
        e["pull_request"]["body"] = json!(body);
        let (ignored, seen) = check(&e);
        assert!(ignored.noop && !ignored.admitted);
        assert_eq!(seen, reads);
    }
    e["changes"] = json!({"title":{"from":"previous title"}});
    e["pull_request"]["body"] = json!(format!("{base}/23"));
    assert!(check(&e).0.noop);
}
