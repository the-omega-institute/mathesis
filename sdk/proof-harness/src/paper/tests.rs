use super::*;
use mathesis_verifier::{STANDARD_AXIOMS, solution_digest};
use serde_json::json;
use std::process::Command;

const HARNESS: &str = "cccccccccccccccccccccccccccccccccccccccc";
const REPOSITORY: &str = "fixture/paper";
const REGISTRY_BYTES: &str = include_str!("../../tests/fixtures/paper/targets.json");
const SOURCE: &str = include_str!("../../tests/fixtures/paper/source.md");
const ADD_ZERO: &str = include_str!("../../tests/fixtures/paper/add-zero.lean");
const ZERO_EQUALS_ONE: &str = include_str!("../../tests/fixtures/paper/zero-equals-one.lean");
const PROOF: &str = include_str!("../../tests/fixtures/paper/proof.lean");
const DISPROOF: &str = include_str!("../../tests/fixtures/paper/disproof.lean");

fn save(dir: &Path, name: &str, bytes: &str) {
    let target = dir.join(name);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(target, bytes).unwrap();
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().into()
}

fn commit(repo: &Path) -> String {
    git(repo, &["add", "."]);
    git(repo, &["commit", "-qm", "synthetic protocol fixture"]);
    git(repo, &["rev-parse", "HEAD"])
}

fn event(base: &str, head: &str) -> Value {
    json!({
        "number": 7,
        "repository": {"full_name": REPOSITORY, "default_branch": "main"},
        "pull_request": {"number": 7,
            "base": {"ref": "main", "sha": base, "repo": {"full_name": REPOSITORY}},
            "head": {"sha": head},
            "user": {"id": 42, "login": "fixture-contributor"}
        }
    })
}

fn fixture() -> (tempfile::TempDir, String) {
    let root = tempfile::tempdir().unwrap();
    let repo = root.path();
    git(repo, &["init", "-q"]);
    save(repo, "source.md", SOURCE);
    let source = commit(repo);
    install::init(repo, REPOSITORY, "main", HARNESS, install::Profile::Mathlib).unwrap();
    let mut registry: Registry = json(REGISTRY_BYTES).unwrap();
    for (id, target) in &mut registry.targets {
        target.source.revision = source.clone();
        let lean = if id == "add-zero" {
            ADD_ZERO
        } else {
            ZERO_EQUALS_ONE
        };
        source_packet(repo, id, target, &registry.environment, lean);
    }
    save(
        repo,
        REGISTRY,
        &serde_json::to_string_pretty(&registry).unwrap(),
    );
    save(repo, &target_path("add-zero"), ADD_ZERO);
    save(repo, &target_path("zero-equals-one"), ZERO_EQUALS_ONE);
    let base = commit(repo);
    (root, base)
}

fn source_packet(
    repo: &Path,
    id: &str,
    target: &mut Target,
    environment: &Environment,
    lean: &str,
) {
    let review = target.review.as_ref().unwrap();
    let mut proposal = json!({"schema":"mathesis.paper-target-proposal.v1", "repository":REPOSITORY,
        "target_id":id,"source_digest":target.source.sha256,"source":target.source,"kind":target.kind,
        "producer_operation":review.preparer,"target":{"state":"preparing","lean":lean,"target_digest":target.target_digest},
        "environment":environment,"sources":{"source.md":{"sha256":digest(SOURCE)}},
        "clauses":[{"id":"whole","source":"source.md","excerpt":SOURCE,"lean_fragment":"wishpool_target_prop"}],
        "review_scope":source_review::scope(review).unwrap()});
    for locale in ["en", "zh"] {
        for field in ["statement", "motivation", "credit", "contribution"] {
            proposal["reading"][locale][field] = json!(SOURCE);
        }
    }
    let proposal_bytes = crate::preparation::packed(&proposal).unwrap();
    let mut audit = json!({"schema":"mathesis.paper-target-audit.v1","repository":REPOSITORY,"target_id":id,
        "source_digest":target.source.sha256,"proposal_digest":digest(&proposal_bytes),
        "reviewer_operation":review.reviewer,"disposition":"supported","omitted_source_clauses":[],
        "source_completeness_argument":SOURCE.repeat(2),"clauses":[{"clause":"whole","verdict":"matches"}]});
    for field in [
        "quantifiers",
        "definitions",
        "hypotheses",
        "conclusion",
        "boundary_cases",
        "nonvacuity",
        "dependencies",
        "scope_and_credit",
    ] {
        audit["clauses"][0][field] = json!(SOURCE);
    }
    let audit_bytes = crate::preparation::packed(&audit).unwrap();
    let (proposal_path, audit_path) = source_review::paths(id);
    save(repo, &proposal_path, &proposal_bytes);
    save(repo, &audit_path, &audit_bytes);
    target.review.as_mut().unwrap().evidence = Some(source_review::Evidence {
        proposal_sha256: digest(&proposal_bytes),
        audit_sha256: digest(&audit_bytes),
        owner_pull_request: 3,
    });
}

#[test]
fn new_proofs_need_original_source_audit_while_historical_reconstruction_grants_no_admission() {
    let (root, base) = fixture();
    let repo = root.path();
    let mut registry: Registry = json(&fs::read_to_string(repo.join(REGISTRY)).unwrap()).unwrap();
    registry
        .targets
        .get_mut("add-zero")
        .unwrap()
        .review
        .as_mut()
        .unwrap()
        .evidence = None;
    save(
        repo,
        REGISTRY,
        &serde_json::to_string_pretty(&registry).unwrap(),
    );
    let legacy = commit(repo);
    save(repo, "lean/proofs/add-zero/Solution.lean", PROOF);
    let head = commit(repo);
    assert!(
        plan(repo, &event(&legacy, &head), HARNESS)
            .unwrap_err()
            .contains("original preparation/audit")
    );
    let original = historical_plan(repo, &event(&legacy, &head), HARNESS).unwrap();
    assert_eq!(
        aggregate(&original, &result(&original, Verdict::Proved)).unwrap(),
        Outcome::Proved
    );
    // A packet with genuine distinct operation IDs but an independently
    // recorded gap remains refused even if its artifact hash is updated.
    git(repo, &["checkout", "--detach", &base]);
    let mut registry: Registry = json(&fs::read_to_string(repo.join(REGISTRY)).unwrap()).unwrap();
    let (_, path) = source_review::paths("add-zero");
    let mut audit: Value = json(&fs::read_to_string(repo.join(&path)).unwrap()).unwrap();
    audit["disposition"] = json!("revise");
    audit["clauses"][0]["verdict"] = json!("gap");
    let bytes = crate::preparation::packed(&audit).unwrap();
    save(repo, &path, &bytes);
    registry
        .targets
        .get_mut("add-zero")
        .unwrap()
        .review
        .as_mut()
        .unwrap()
        .evidence
        .as_mut()
        .unwrap()
        .audit_sha256 = digest(&bytes);
    save(
        repo,
        REGISTRY,
        &serde_json::to_string_pretty(&registry).unwrap(),
    );
    let refused = commit(repo);
    assert!(source_review(repo, &refused, "add-zero").is_err());
}

#[test]
fn a_preserved_solution_allows_reading_maintenance_but_keeps_its_exact_statement() {
    let (root, base) = fixture();
    let repo = root.path();
    save(repo, "lean/proofs/add-zero/Solution.lean", PROOF);
    let checked = commit(repo);
    let original = plan(repo, &event(&base, &checked), HARNESS).unwrap();
    let receipt = result(&original, Verdict::Proved);
    let mut registry: Registry = json(&fs::read_to_string(repo.join(REGISTRY)).unwrap()).unwrap();
    registry
        .targets
        .get_mut("add-zero")
        .unwrap()
        .reading
        .get_mut("zh")
        .unwrap()
        .title
        .push_str("（修订）");
    save(
        repo,
        REGISTRY,
        &serde_json::to_string_pretty(&registry).unwrap(),
    );
    let maintenance = commit(repo);
    assert!(
        plan(repo, &event(&checked, &maintenance), HARNESS)
            .unwrap()
            .maintenance
    );
    assert_eq!(aggregate(&original, &receipt).unwrap(), Outcome::Proved);
    registry
        .targets
        .get_mut("add-zero")
        .unwrap()
        .source
        .locator
        .push('!');
    save(
        repo,
        REGISTRY,
        &serde_json::to_string_pretty(&registry).unwrap(),
    );
    let changed = commit(repo);
    assert!(plan(repo, &event(&maintenance, &changed), HARNESS).is_err());
}

fn result(plan: &Plan, verdict: Verdict) -> ContributionReceipt {
    let shard = &plan.shards[0];
    let target_digest = shard.target.target_digest.clone();
    let solution_digest =
        solution_digest(&shard.verification.solution, &shard.verification.modules);
    let toolchain = shard.environment.label();
    ContributionReceipt {
        schema: SCHEMA.into(),
        identity: plan.identity.clone(),
        target: shard.id.clone(),
        kind: shard.target.kind.clone(),
        source: shard.target.source.clone(),
        input_digest: shard.input_digest.clone(),
        receipt: Receipt {
            verdict,
            reason: "Synthetic transport fixture".into(),
            target_digest: target_digest.clone(),
            solution_digest: solution_digest.clone(),
            toolchain: toolchain.clone(),
            axioms: vec![],
            checked_at: chrono::Utc::now(),
            duration: 1,
            used_constants: vec![],
            library_use: None,
        },
        comparison: Some(KernelCheck {
            backend: "lean-lake-comparator.v1".into(),
            sandboxed: true,
            lean_kernel: true,
            nanoda: true,
            target_digest,
            solution_digest,
            toolchain,
            permitted_axioms: STANDARD_AXIOMS.map(str::to_owned).to_vec(),
            report_digest: digest("fixture kernel report"),
            report: String::new(),
        }),
    }
}

#[test]
fn registry_has_optional_primary_and_immutable_source_digests() {
    let mut registry: Registry = json(REGISTRY_BYTES).unwrap();
    registry.validate().unwrap();
    assert_eq!(
        serde_json::to_value(&registry).unwrap(),
        super::json::<Value>(REGISTRY_BYTES).unwrap()
    );
    assert_eq!(registry.primary.take().as_deref(), Some("add-zero"));
    registry.validate().unwrap();
    assert_eq!(registry.targets["add-zero"].source.sha256, digest(SOURCE));
    registry.targets["add-zero"].check_lean(ADD_ZERO).unwrap();
    registry.targets["zero-equals-one"]
        .check_lean(ZERO_EQUALS_ONE)
        .unwrap();
    registry.primary = Some("missing".into());
    assert!(registry.validate().is_err());
}

#[test]
fn alias_binds_the_original_target_and_has_truthful_audit_operation_ids() {
    let mut registry: Registry = json(REGISTRY_BYTES).unwrap();
    let target = registry.targets.get_mut("add-zero").unwrap();
    let review = target.review.as_mut().unwrap();
    review.preparer = "local-preparation-operation".into();
    review.reviewer = "agent:/root/independent_source_audit".into();
    review.correspondence.reviewer.clone_from(&review.reviewer);
    target.request_alias = Some(RequestAlias {
        request: 563,
        request_source_digest: "a".repeat(64),
        target_digest: target.target_digest.clone(),
    });
    registry.validate().unwrap();
    let mut invalid = registry.clone();
    invalid
        .targets
        .get_mut("add-zero")
        .unwrap()
        .request_alias
        .as_mut()
        .unwrap()
        .target_digest = "f".repeat(64);
    assert!(invalid.validate().is_err());
    let mut invalid = registry.clone();
    invalid
        .targets
        .get_mut("add-zero")
        .unwrap()
        .request_alias
        .as_mut()
        .unwrap()
        .request = 0;
    assert!(invalid.validate().is_err());
    let mut invalid = registry.clone();
    let other = invalid.targets.get_mut("zero-equals-one").unwrap();
    other.request_alias = Some(RequestAlias {
        request: 563,
        request_source_digest: "a".repeat(64),
        target_digest: other.target_digest.clone(),
    });
    assert!(invalid.validate().is_err());
}

#[test]
fn plan_preserves_exact_proof_and_rejects_tampering() {
    let (root, base) = fixture();
    let repo = root.path();
    let solution = "lean/proofs/add-zero/Solution.lean";
    save(repo, solution, PROOF);
    let head = commit(repo);
    let planned = plan(repo, &event(&base, &head), HARNESS).unwrap();
    assert_eq!(planned.shards[0].verification.target, ADD_ZERO);
    assert_eq!(planned.shards[0].verification.solution, PROOF);
    let mut receipt = result(&planned, Verdict::Proved);
    assert_eq!(aggregate(&planned, &receipt).unwrap(), Outcome::Proved);
    receipt.source.locator.push('!');
    assert!(aggregate(&planned, &receipt).is_err());
    assert!(
        serde_json::to_value(&planned).unwrap()["shards"][0]
            .get("request")
            .is_none()
    );

    for (path, content) in [
        ("lean/proofs/zero-equals-one/Solution.lean", DISPROOF),
        (
            "lean/targets/add-zero/Target.lean",
            "import Mathlib\ndef wishpool_target_prop : Prop := True\n",
        ),
        (PROOF_WORKFLOW, "# untrusted workflow"),
        ("lean/environment/lean-toolchain", "untrusted toolchain"),
        ("source.md", "untrusted source"),
    ] {
        git(repo, &["checkout", "--detach", &head]);
        save(repo, path, content);
        let tampered = commit(repo);
        assert!(
            plan(repo, &event(&base, &tampered), HARNESS).is_err(),
            "admitted {path}"
        );
    }

    git(repo, &["checkout", "--detach", &base]);
    save(repo, "maintenance.md", "ordinary maintenance");
    let maintenance = commit(repo);
    let maintenance = plan(repo, &event(&base, &maintenance), HARNESS).unwrap();
    assert!(maintenance.maintenance && maintenance.shards.is_empty());
    assert!(aggregate(&maintenance, &receipt).is_err());
}

#[test]
fn disproof_and_written_source_conflict_are_distinct() {
    let (root, base) = fixture();
    let repo = root.path();
    save(repo, "lean/proofs/zero-equals-one/Solution.lean", DISPROOF);
    let head = commit(repo);
    let mut plan = plan(repo, &event(&base, &head), HARNESS).unwrap();
    let receipt = result(&plan, Verdict::Disproved);
    assert_eq!(aggregate(&plan, &receipt).unwrap(), Outcome::Disproved);
    plan.shards[0].target.kind = Kind::WrittenResult;
    plan.shards[0].input_digest = input_digest(&plan, &plan.shards[0]);
    assert_eq!(
        aggregate(&plan, &result(&plan, Verdict::Disproved)).unwrap(),
        Outcome::SourceConflict
    );
}

#[test]
fn optional_profile_binds_proof_helpers_and_excludes_library_targets() {
    let profile = install::profile(install::Profile::Trureturing).unwrap();
    let library_fixture: Value = json(include_str!(
        "../../../../infra/verifier/library-proof.json"
    ))
    .unwrap();
    let proof = library_fixture["solution"].as_str().unwrap();
    assert!(mathesis_verifier::preflight_project(proof, &BTreeMap::new()).is_err());
    assert_eq!(
        mathesis_verifier::preflight_prepared_project(
            proof,
            &BTreeMap::new(),
            &profile.environment.libraries
        )
        .unwrap(),
        Verdict::Proved,
    );
    let target = format!(
        "import {}\ndef wishpool_target_prop : Prop := True\n",
        library_fixture["module"].as_str().unwrap()
    );
    assert!(mathesis_verifier::validate_target(&target).is_err());
}

#[test]
fn prepare_and_reinstall_preserve_authored_bytes() {
    let (root, _) = fixture();
    let repo = root.path();
    let workflow = fs::read_to_string(repo.join(PROOF_WORKFLOW)).unwrap();
    let restore = workflow
        .split("\n      - ")
        .find(|step| step.contains("uses: actions/cache/restore@"))
        .unwrap();
    assert!(
        restore.lines().any(|line| line.trim()
            == "if: github.event_name == 'push' || github.event_name == 'workflow_dispatch'"),
        "installed paper workflows must skip cache restore on pull-request events"
    );
    let fresh = workflow
        .split("\n      - ")
        .find(|step| step.starts_with("name: Prepare the pinned offline environment\n"))
        .unwrap();
    assert!(
        fresh.contains("if: steps.cache.outputs.cache-hit != 'true'")
            && fresh.contains("docker build"),
        "a skipped restore must retain the fresh pinned foundation build"
    );
    let workspace = prepare(repo, "add-zero").unwrap();
    for (name, content) in install::guides() {
        assert_eq!(
            fs::read_to_string(repo.join("lean").join(name)).unwrap(),
            content
        );
        assert_eq!(fs::read_to_string(workspace.join(name)).unwrap(), content);
    }
    let local_notes = workspace.join("PROOF_SUBMISSION.md");
    fs::write(&local_notes, "Contributor's own proof plan\n").unwrap();
    let solution = "lean/proofs/add-zero/Solution.lean";
    save(repo, solution, PROOF);
    install::init(repo, REPOSITORY, "main", HARNESS, install::Profile::Mathlib).unwrap();
    prepare(repo, "add-zero").unwrap();
    assert_eq!(
        fs::read_to_string(workspace.join("Solution.lean")).unwrap(),
        PROOF
    );
    assert_eq!(fs::read_to_string(repo.join(solution)).unwrap(), PROOF);
    assert_eq!(
        fs::read_to_string(&local_notes).unwrap(),
        "Contributor's own proof plan\n"
    );
    // A local guide must never redirect a preparation write outside the workspace.
    fs::remove_file(&local_notes).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(repo.join(solution), &local_notes).unwrap();
        assert!(prepare(repo, "add-zero").is_err());
        assert_eq!(fs::read_to_string(repo.join(solution)).unwrap(), PROOF);
    }
}
