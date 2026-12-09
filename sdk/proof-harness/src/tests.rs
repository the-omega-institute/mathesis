use super::*;
use serde_json::json;

struct Fixture {
    root: tempfile::TempDir,
    base: String,
}
impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let repo = root.path();
        git(repo, &["init", "-q"], 1024).unwrap();
        git(
            repo,
            &["config", "user.email", "fixture@example.invalid"],
            1024,
        )
        .unwrap();
        git(repo, &["config", "user.name", "Fixture"], 1024).unwrap();
        let source = "import Mathlib.Data.Nat.Basic\ndef wishpool_target_prop : Prop := ∀ n : Nat, n + 0 = n\n";
        let registry = json!({
            "schema":"mathesis.proof-targets.v1",
            "environment":{"lean_toolchain":"leanprover/lean4:v4.35.0",
                "mathlib_revision":"56a005855ea17e0b0958f73ec801ae140b0a1679"},
            "targets":{"request-1":{
                "request":1,"title":"Test fixture, never a public mathematical contribution",
                "source_url":"https://example.invalid/fixture","state":"ready",
                "target_digest":digest(source),"lean":source,"review":{
                    "reviewer":"fixture","source_statement":"For every natural n, n+0=n.",
                    "definitions":"Nat is the natural numbers, + is natural addition.",
                    "hypotheses":"No additional hypotheses.","conclusion":"n+0=n.",
                    "correspondence":"Universal quantification, domain and equality match.",
                    "scope":"Harness fixture only. No request or credit is created."
                }
            }}
        });
        std::fs::create_dir_all(repo.join("targets/request-1")).unwrap();
        std::fs::write(repo.join("targets/request-1/Target.lean"), source).unwrap();
        std::fs::write(repo.join("targets.json"), registry.to_string()).unwrap();
        std::fs::create_dir_all(repo.join("environment")).unwrap();
        for name in ENVIRONMENT_FILES {
            std::fs::write(repo.join("environment").join(name), "fixture\n").unwrap();
        }
        let mut value = Self {
            root,
            base: String::new(),
        };
        value.base = value.commit();
        value
    }
    fn file(&self, path: &str, source: &str) {
        let path = self.root.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
    }
    fn proof(&self) {
        self.file("proofs/request-1/Solution.lean", "import Target\ntheorem wishpool_solution : wishpool_target_prop := by\n  intro n\n  exact Nat.add_zero n\n");
    }
    fn commit(&self) -> String {
        git(self.root.path(), &["add", "--all"], 1024).unwrap();
        git(self.root.path(), &["commit", "-qm", "fixture"], 1024).unwrap();
        String::from_utf8(git(self.root.path(), &["rev-parse", "HEAD"], 1024).unwrap())
            .unwrap()
            .trim()
            .into()
    }
    fn plan(&self, head: String) -> Result<Plan> {
        plan(
            self.root.path(),
            Identity {
                repository: "mathesis-papers/contribute".into(),
                pull_request: 1,
                contributor: "external-researcher".into(),
                contributor_id: 42,
                base: self.base.clone(),
                head,
                harness_revision: "a".repeat(40),
            },
        )
    }
    fn ready(&self) -> Plan {
        self.proof();
        self.plan(self.commit()).unwrap()
    }
}

fn receipt(plan: &Plan) -> ContributionReceipt {
    let shard = &plan.shards[0];
    ContributionReceipt {
        schema: SCHEMA.into(),
        identity: plan.identity.clone(),
        target: shard.id.clone(),
        request: shard.request,
        input_digest: shard.input_digest.clone(),
        failure_log: None,
        receipt: Receipt {
            verdict: Verdict::Proved,
            reason: "fixture only".into(),
            target_digest: shard.verification.target_digest.clone(),
            solution_digest: solution_digest(
                &shard.verification.solution,
                &shard.verification.modules,
            ),
            toolchain: shard.environment.label(),
            axioms: vec![],
            duration: 1,
            checked_at: "2026-11-29T00:00:00Z".parse().unwrap(),
            used_constants: vec![],
            library_use: None,
        },
        comparison: Some(kernel::KernelCheck {
            backend: "lean-lake-comparator.v1".into(),
            sandboxed: true,
            lean_kernel: true,
            nanoda: true,
            target_digest: shard.verification.target_digest.clone(),
            solution_digest: solution_digest(
                &shard.verification.solution,
                &shard.verification.modules,
            ),
            toolchain: shard.environment.label(),
            permitted_axioms: mathesis_verifier::STANDARD_AXIOMS
                .map(str::to_owned)
                .to_vec(),
            report_digest: "b".repeat(64),
            report: String::new(),
        }),
    }
}

struct MaintenanceGithub {
    repository: serde_json::Value,
    main: serde_json::Value,
    pr: serde_json::Value,
}

impl MaintenanceGithub {
    fn new(base: &str, head: &str) -> Self {
        // GitHub repository and PR 18 provider identities observed after transfer.
        let repository = json!({"id":1475848738,"full_name":"the-omega-institute/mathesis-contribute","default_branch":"main"});
        Self {
            main: json!({"ref":"refs/heads/main","object":{"type":"commit","sha":base}}),
            pr: json!({"number":18,"state":"open","draft":false,"user":{"login":"AlyciaBHZ","id":50111876},
                "base":{"ref":"main","sha":base,"repo":repository},
                "head":{"ref":"docs/simple-lean-contribution-entry","sha":head,"repo":repository}}),
            repository,
        }
    }
}

impl publisher::Github for MaintenanceGithub {
    fn call(&mut self, args: &[String]) -> Result<Option<Vec<u8>>> {
        assert_eq!(args[0], "api");
        let result = match args[1].as_str() {
            "repos/the-omega-institute/mathesis-contribute" => &self.repository,
            "repos/the-omega-institute/mathesis-contribute/git/ref/heads/main" => &self.main,
            "repos/the-omega-institute/mathesis-contribute/pulls/18" => &self.pr,
            _ => panic!("unexpected maintenance provider read"),
        };
        Ok(Some(serde_json::to_vec(result).unwrap()))
    }
}

fn maintenance_selection<'a>(base: &'a str, head: &'a str) -> maintenance::Selection<'a> {
    maintenance::Selection {
        pull_request: "18",
        base,
        head,
        branch: "docs/simple-lean-contribution-entry",
        workflow: head,
        harness: "0123456789abcdef0123456789abcdef01234567",
    }
}

#[test]
fn transfer_maintenance_dispatch_checks_the_live_owned_pull_request_twice() {
    let fixture = Fixture::new();
    fixture.file(
        ".github/workflows/proof.yml",
        "name: Fixed-target contribution\n",
    );
    fixture.file("README.md", "Contribution instructions\n");
    let head = fixture.commit();
    let selection = maintenance_selection(&fixture.base, &head);
    let mut github = MaintenanceGithub::new(&fixture.base, &head);
    let event = json!({"repository":github.repository,"ref":selection.branch,"inputs":{
        "maintenance_pr":selection.pull_request,"expected_base":selection.base,"expected_head":selection.head}});
    let runtime = BTreeMap::from([
        ("GITHUB_EVENT_NAME", "workflow_dispatch".into()),
        (
            "GITHUB_REPOSITORY",
            "the-omega-institute/mathesis-contribute".into(),
        ),
        ("GITHUB_REPOSITORY_ID", "1475848738".into()),
        ("GITHUB_SHA", head.clone()),
        ("GITHUB_WORKFLOW_SHA", head.clone()),
        (
            "GITHUB_WORKFLOW_REF",
            format!(
                "the-omega-institute/mathesis-contribute/.github/workflows/proof.yml@refs/heads/{}",
                selection.branch
            ),
        ),
    ]);
    maintenance::validate_dispatch(&selection, &event, |name| runtime.get(name).cloned()).unwrap();
    let mut other_event = event.clone();
    other_event["inputs"]["expected_head"] = json!(fixture.base);
    assert!(
        maintenance::validate_dispatch(&selection, &other_event, |name| runtime.get(name).cloned())
            .is_err()
    );
    assert!(
        maintenance::validate_dispatch(&selection, &event, |name| {
            if name == "GITHUB_SHA" {
                Some(fixture.base.clone())
            } else {
                runtime.get(name).cloned()
            }
        })
        .is_err()
    );
    let repo = fixture.root.path();
    let plan = maintenance::plan(repo, &selection, &mut github).unwrap();
    assert!(plan.maintenance && plan.shards.is_empty());
    assert_eq!(plan.identity.repository, github.repository["full_name"]);
    maintenance::confirm(repo, &selection, &plan, &mut github).unwrap();
    for path in [
        "/base/sha",
        "/head/sha",
        "/head/ref",
        "/state",
        "/base/repo/id",
        "/head/repo/id",
        "/draft",
    ] {
        let original = github.pr.clone();
        *github.pr.pointer_mut(path).unwrap() = json!(true);
        assert!(
            maintenance::confirm(repo, &selection, &plan, &mut github).is_err(),
            "{path}"
        );
        github.pr = original;
    }
    github.main["object"]["sha"] = json!(head);
    assert!(maintenance::confirm(repo, &selection, &plan, &mut github).is_err());
    github.main["object"]["sha"] = json!(fixture.base);
    github.repository["id"] = json!(1);
    assert!(maintenance::confirm(repo, &selection, &plan, &mut github).is_err());
    github.repository["id"] = json!(1475848738);
    let old_workflow = maintenance::Selection {
        workflow: &fixture.base,
        ..selection
    };
    assert!(maintenance::confirm(repo, &old_workflow, &plan, &mut github).is_err());
}

#[test]
fn transfer_maintenance_refuses_widened_paths_before_a_contribution_plan() {
    for path in [
        "proofs/request-1/Solution.lean",
        "targets/request-1/Target.lean",
        "targets.json",
        "environment/lake-manifest.json",
        "source-bindings.json",
        "preparation/request-1/audit.json",
        ".github/CODEOWNERS",
    ] {
        let fixture = Fixture::new();
        fixture.file(
            ".github/workflows/proof.yml",
            "name: Fixed-target contribution\n",
        );
        fixture.file(path, "not allowed in bootstrap\n");
        let head = fixture.commit();
        let mut github = MaintenanceGithub::new(&fixture.base, &head);
        let result = maintenance::plan(
            fixture.root.path(),
            &maintenance_selection(&fixture.base, &head),
            &mut github,
        );
        assert!(
            result.unwrap_err().contains("only accepts regular edits"),
            "{path}"
        );
    }
}

#[test]
fn plans_exact_target_from_base_and_complete_helpers_from_head() {
    let f = Fixture::new();
    f.proof();
    f.file(
        "proofs/request-1/Modules/Helpers/Addition.lean",
        "import Mathlib\nlemma extra (n : Nat) : n + 0 = n := Nat.add_zero n\n",
    );
    let p = f.plan(f.commit()).unwrap();
    assert!(!p.maintenance);
    assert_eq!(p.shards.len(), 1);
    assert!(
        p.shards[0]
            .verification
            .modules
            .contains_key("Helpers.Addition")
    );
    assert!(p.shards[0].verification.target.contains("∀ n : Nat"));
    assert_eq!(p.identity.contributor, "external-researcher");
}

#[test]
fn unrelated_base_updates_are_not_candidate_changes_but_current_targets_are_binding() {
    let mut f = Fixture::new();
    let original = f.base.clone();
    f.proof();
    let head = f.commit();
    git(f.root.path(), &["checkout", "--detach", &original], 1024).unwrap();
    f.file("README.md", "New unrelated base documentation.");
    f.base = f.commit();
    let p = f.plan(head.clone()).unwrap();
    assert!(!p.maintenance);
    assert_eq!(p.identity.base, f.base);

    let registry_path = f.root.path().join("targets.json");
    let mut registry: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&registry_path).unwrap()).unwrap();
    registry["targets"]["request-1"]["state"] = json!("integrated");
    std::fs::write(registry_path, registry.to_string()).unwrap();
    f.base = f.commit();
    assert!(f.plan(head).is_err());
}

#[test]
fn rejects_mixed_policy_target_environment_and_cross_target_changes() {
    for path in [
        "targets/request-1/Target.lean",
        ".github/workflows/check.yml",
        "lakefile.lean",
        "targets.json",
        "proofs/request-2/Solution.lean",
        "proofs/request-1/notes.txt",
        "proofs/request-1/Modules/../bad.lean",
    ] {
        let f = Fixture::new();
        f.proof();
        f.file(path, "untrusted change");
        assert!(f.plan(f.commit()).is_err(), "{path}");
    }
}

#[cfg(unix)]
#[test]
fn git_objects_reject_symlinks_and_executable_sources_without_following_them() {
    use std::os::unix::{fs::PermissionsExt, fs::symlink};
    let f = Fixture::new();
    f.proof();
    f.file("proofs/request-1/Modules/Regular.lean", "import Mathlib\n");
    symlink(
        "/etc/passwd",
        f.root.path().join("proofs/request-1/Modules/Evil.lean"),
    )
    .unwrap();
    assert!(f.plan(f.commit()).is_err());
    std::fs::remove_file(f.root.path().join("proofs/request-1/Modules/Evil.lean")).unwrap();
    std::fs::set_permissions(
        f.root.path().join("proofs/request-1/Solution.lean"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    assert!(f.plan(f.commit()).is_err());
}

#[test]
fn maintenance_is_never_a_successful_proof_and_review_is_bound_to_target_bytes() {
    let f = Fixture::new();
    f.file("README.md", "Maintenance.");
    let p = f.plan(f.commit()).unwrap();
    assert!(p.maintenance);
    assert!(aggregate(&p, &[]).is_err());
    f.file(
        "targets/request-1/Target.lean",
        "import Mathlib\ndef wishpool_target_prop : Prop := True\n",
    );
    assert!(f.plan(f.commit()).is_err());
}

#[test]
fn ready_targets_cannot_publish_placeholder_reviews_or_reuse_a_review_after_a_change() {
    for field in [
        "source_statement",
        "definitions",
        "hypotheses",
        "conclusion",
        "correspondence",
        "scope",
    ] {
        let f = Fixture::new();
        let path = f.root.path().join("targets.json");
        let mut registry: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        registry["targets"]["request-1"]["review"][field] = json!("TODO");
        std::fs::write(&path, registry.to_string()).unwrap();
        assert!(
            f.plan(f.commit())
                .unwrap_err()
                .contains("correspondence review")
        );
    }
    let f = Fixture::new();
    let source =
        "import Mathlib.Data.Nat.Basic\ndef wishpool_target_prop : Prop := ∀ n : Nat, 0 + n = n\n";
    f.file("targets/request-1/Target.lean", source);
    let path = f.root.path().join("targets.json");
    let mut registry: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    registry["targets"]["request-1"]["lean"] = json!(source);
    registry["targets"]["request-1"]["target_digest"] = json!(digest(source));
    std::fs::write(&path, registry.to_string()).unwrap();
    assert!(
        f.plan(f.commit())
            .unwrap_err()
            .contains("fresh mathematical correspondence review")
    );
    registry["targets"]["request-1"]["review"]["scope"] = json!("Clarified unrelated scope text.");
    std::fs::write(&path, registry.to_string()).unwrap();
    assert!(f.plan(f.commit()).is_err());
    registry["targets"]["request-1"]["review"]["source_statement"] =
        json!("For every natural n, 0+n=n.");
    registry["targets"]["request-1"]["review"]["correspondence"] = json!(
        "Rechecked the changed statement: zero is now the left summand; the domain is still Nat."
    );
    std::fs::write(&path, registry.to_string()).unwrap();
    assert!(f.plan(f.commit()).unwrap_err().contains("preparation/"));
}

#[test]
fn refuses_removed_solution_and_unregistered_targets() {
    let mut f = Fixture::new();
    let p = f.ready();
    f.base = p.identity.head;
    std::fs::remove_file(f.root.path().join("proofs/request-1/Solution.lean")).unwrap();
    assert!(f.plan(f.commit()).is_err());
    let f = Fixture::new();
    f.file("proofs/unknown/Solution.lean", "import Target\n");
    assert!(f.plan(f.commit()).is_err());
}

#[test]
fn an_accepted_proof_cannot_be_overwritten_by_another_contribution() {
    let mut f = Fixture::new();
    f.base = f.ready().identity.head;
    f.file(
        "proofs/request-1/Solution.lean",
        "import Target\ntheorem wishpool_solution : wishpool_target_prop := by intro n; simp\n",
    );
    let error = f.plan(f.commit()).unwrap_err();
    assert!(error.contains("already has an accepted proof"));
}

#[test]
fn maintenance_cannot_change_the_statement_of_an_accepted_proof() {
    let mut f = Fixture::new();
    f.base = f.ready().identity.head;
    let path = f.root.path().join("targets.json");
    let mut registry: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let source = "import Mathlib.Data.Nat.Basic\ndef wishpool_target_prop : Prop := False\n";
    registry["targets"]["request-1"]["lean"] = json!(source);
    registry["targets"]["request-1"]["target_digest"] = json!(digest(source));
    std::fs::write(path, registry.to_string()).unwrap();
    f.file("targets/request-1/Target.lean", source);
    assert!(f.plan(f.commit()).unwrap_err().contains("original target"));
}

#[test]
fn aggregate_requires_all_real_receipts_and_exact_identity_source_environment_and_axioms() {
    let f = Fixture::new();
    let p = f.ready();
    aggregate(&p, &[receipt(&p)]).unwrap();
    assert!(aggregate(&p, &[]).is_err());
    assert!(aggregate(&p, &[receipt(&p), receipt(&p)]).is_err());
    for field in [
        "head",
        "contributor",
        "input",
        "target",
        "source",
        "toolchain",
        "verdict",
        "axiom",
        "kernel",
        "sandbox",
        "nanoda",
    ] {
        let mut r = receipt(&p);
        match field {
            "head" => r.identity.head = "b".repeat(40),
            "contributor" => r.identity.contributor = "porting-bot".into(),
            "input" => r.input_digest = "old-input".into(),
            "target" => r.receipt.target_digest = "weakened-target".into(),
            "source" => r.receipt.solution_digest = "different-helper".into(),
            "toolchain" => r.receipt.toolchain = "other-environment".into(),
            "verdict" => r.receipt.verdict = Verdict::Rejected,
            "axiom" => r.receipt.axioms.push("sorryAx".into()),
            "kernel" => r.comparison = None,
            "sandbox" => r.comparison.as_mut().unwrap().sandboxed = false,
            "nanoda" => r.comparison.as_mut().unwrap().nanoda = false,
            _ => unreachable!(),
        }
        assert!(aggregate(&p, &[r]).is_err(), "{field}");
    }
}

#[test]
fn identity_comes_from_the_github_pr_not_candidate_metadata() {
    let event = json!({"number":4,"repository":{"full_name":"mathesis-papers/contribute","id":1475848738},"pull_request":{"base":{"sha":"a".repeat(40),"ref":"main",
        "repo":{"full_name":"mathesis-papers/contribute","id":1475848738}},"head":{"sha":"b".repeat(40)},
        "user":{"login":"researcher","id":42}}});
    assert_eq!(
        identity(&event, &"c".repeat(40)).unwrap().contributor,
        "researcher"
    );
    assert!(identity(&event, "main").is_err());
    let mut transferred = event.clone();
    transferred["repository"]["full_name"] = json!("the-omega-institute/mathesis-contribute");
    transferred["pull_request"]["base"]["repo"]["full_name"] =
        json!("the-omega-institute/mathesis-contribute");
    assert_eq!(
        identity(&transferred, &"c".repeat(40)).unwrap().repository,
        "the-omega-institute/mathesis-contribute"
    );
    transferred["pull_request"]["base"]["repo"]["id"] = json!(1);
    assert!(identity(&transferred, &"c".repeat(40)).is_err());
    let mut agent = event.clone();
    agent["pull_request"]["user"]["login"] = json!("external-proof-agent[bot]");
    assert!(identity(&agent, &"c".repeat(40)).is_ok());
    let mut bad = event;
    bad["pull_request"]["base"]["repo"]["full_name"] = json!("other/repo");
    assert!(identity(&bad, &"c".repeat(40)).is_err());
}

#[test]
fn proof_backlink_must_name_its_actual_request_without_numeric_prefix_confusion() {
    let f = Fixture::new();
    let p = f.ready();
    request_backlink(
        &p,
        &format!("Shared request: https://github.com/{QUEUE}/issues/1"),
    )
    .unwrap();
    assert!(request_backlink(&p, &format!("https://github.com/{QUEUE}/issues/10")).is_err());
    assert!(request_backlink(&p, "Closes #1").is_err());
}

#[tokio::test]
#[ignore = "requires WISHPOOL_TEST_LEAN_WORKSPACE; never accepts a public contribution"]
async fn real_lean_proof_and_wrong_type_use_the_existing_independent_checker() {
    let workspace = std::env::var("WISHPOOL_TEST_LEAN_WORKSPACE").expect("prepared Lean workspace");
    let f = Fixture::new();
    let mut p = f.ready();
    let env = Environment::read(Path::new(&workspace)).unwrap();
    p.shards[0].environment = env.clone();
    p.shards[0].environment_files = ENVIRONMENT_FILES
        .iter()
        .map(|name| {
            (
                (*name).into(),
                digest(&std::fs::read_to_string(Path::new(&workspace).join(name)).unwrap()),
            )
        })
        .collect();
    p.shards[0].verification.toolchain = env.label();
    let scratch = tempfile::tempdir().unwrap();
    let checker = Checker {
        workspace: workspace.into(),
        scratch: scratch.path().into(),
        timeout: std::time::Duration::from_secs(1200),
    };
    let r = checker.verify(&p.shards[0].verification).await;
    assert_eq!(r.verdict, Verdict::Proved, "{}", r.reason);
    p.shards[0].verification.solution =
        "import Target\ntheorem wishpool_solution : True := by trivial\n".into();
    let r = checker.verify(&p.shards[0].verification).await;
    assert_eq!(r.verdict, Verdict::Rejected);
    assert_eq!(std::fs::read_dir(scratch.path()).unwrap().count(), 0);
}

#[test]
fn whole_measured_queue_registry_can_exceed_one_mib_without_unbounded_reads() {
    let f = Fixture::new();
    let path = f.root.path().join("targets.json");
    let mut registry: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let target = registry["targets"]["request-1"].clone();
    for number in 2..=742 {
        let id = format!("request-{number}");
        let mut row = target.clone();
        row["request"] = json!(number);
        row["review"]["correspondence"] =
            json!("Synthetic transport stress fixture, not semantic admission. ".repeat(40));
        registry["targets"][&id] = row;
        f.file(
            &format!("targets/{id}/Target.lean"),
            target["lean"].as_str().unwrap(),
        );
    }
    let bytes = registry.to_string();
    assert!(bytes.len() > 1_048_576);
    f.file("targets.json", &bytes);
    let head = f.commit();
    assert_eq!(
        Tree::read(f.root.path(), &head)
            .unwrap()
            .registry()
            .unwrap()
            .targets
            .len(),
        742
    );
}

#[test]
fn new_ready_target_requires_separate_source_audit_in_protected_maintenance() {
    let f = Fixture::new();
    let path = f.root.path().join("targets.json");
    let mut registry: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let mut row = registry["targets"]["request-1"].clone();
    row["request"] = json!(2);
    registry["targets"]["request-2"] = row.clone();
    f.file(
        "targets/request-2/Target.lean",
        row["lean"].as_str().unwrap(),
    );
    f.file("targets.json", &registry.to_string());
    assert!(
        f.plan(f.commit())
            .unwrap_err()
            .contains("preparation/request-2/proposal.json")
    );
}
