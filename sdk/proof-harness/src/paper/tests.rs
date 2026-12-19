use super::*;
use mathesis_verifier::{STANDARD_AXIOMS, solution_digest};
use serde_json::json;
use std::process::Command;

const HARNESS: &str = "cccccccccccccccccccccccccccccccccccccccc";
const REPOSITORY: &str = "fixture/paper";
const TOPIC: &str = "lean4human/L4H-20261212-012345-6789-Topic";
const REGISTRY_BYTES: &str = include_str!("../../tests/fixtures/paper/targets.json");
const SOURCE: &str = include_str!("../../tests/fixtures/paper/source.md");
const ADD_ZERO: &str = include_str!("../../tests/fixtures/paper/add-zero.lean");
const ZERO_EQUALS_ONE: &str = include_str!("../../tests/fixtures/paper/zero-equals-one.lean");
const PROOF: &str = include_str!("../../tests/fixtures/paper/proof.lean");
const DISPROOF: &str = include_str!("../../tests/fixtures/paper/disproof.lean");
pub(crate) const FIXTURE_KERNEL_REPORT: &str = "fixture kernel report";

// Supply the immutable GitHub result at the resolution boundary.
fn fixture_resolve(
    selector: &str,
    prechecked: Option<&str>,
    modules: &[String],
) -> Result<upstream::Selection> {
    assert_eq!(selector, "dev");
    let revision = prechecked.unwrap_or("542ba53d78db1c99f9c4a762387f84c94f533b72");
    Ok(upstream::Selection {
        revision: revision.into(),
        packages: Vec::new(),
        modules: modules.to_owned(),
        module_packages: modules
            .iter()
            .map(|m| (m.clone(), "trureturing".into()))
            .collect(),
        root_config_file: (!modules.is_empty()).then(|| "lakefile.toml".into()),
    })
}

fn plan(repo: &Path, event: &Value, harness: &str) -> Result<Plan> {
    plan_with_resolver(repo, event, harness, None, fixture_resolve)
}

#[test]
fn a_proof_selects_one_official_revision_for_its_solution_and_helpers() {
    let target = "import Mathlib\ndef wishpool_target_prop : Prop := True".to_owned();
    let mut request = Request {
        required_declaration: None,
        inspect_constants: vec![],
        modules: BTreeMap::new(),
        target_digest: digest(&target),
        toolchain: String::new(),
        target,
        solution: "import Target\ntheorem wishpool_solution : wishpool_target_prop := trivial"
            .into(),
    };
    assert_eq!(upstream_request(&request).unwrap(), None);
    request
        .solution
        .insert_str(0, "-- trureturing-ref: release/v2\n");
    assert_eq!(
        upstream_request(&request).unwrap(),
        Some(("release/v2", Vec::new()))
    );
    request.solution.push_str("\nimport Aux.Helpers");
    request.modules.insert(
        "Aux.Helpers".into(),
        "import Mathlib.Data.Nat.Basic\nimport D5.Later.Addition\nimport OmegaMath.Tools\nimport ThirdParty.Algebra".into(),
    );
    let (selector, modules) = upstream_request(&request).unwrap().unwrap();
    assert_eq!(selector, "release/v2");
    assert_eq!(
        modules,
        ["D5.Later.Addition", "OmegaMath.Tools", "ThirdParty.Algebra"]
    );
    let baseline = install::profile(install::Profile::Mathlib).unwrap();
    assert!(
        proof_foundation(
            &request,
            &baseline.environment,
            Some(UpstreamMode::Disabled),
            None
        )
        .is_err()
    );
    assert!(
        proof_foundation(
            &request,
            &baseline.environment,
            Some(UpstreamMode::Trureturing),
            None
        )
        .is_err()
    );
    request.solution.push_str("\n-- trureturing-ref: dev");
    assert!(upstream_request(&request).is_err());
    request.solution = PROOF.into();
    request
        .modules
        .insert("Helper".into(), "-- trureturing-ref: dev".into());
    assert!(upstream_request(&request).is_err());
}

#[test]
fn only_an_enabled_proof_resolves_upstream_and_binds_the_fork_revision() {
    fn never_resolve(_: &str, _: Option<&str>, _: &[String]) -> Result<upstream::Selection> {
        panic!("upstream lookup was not authorized by this proof")
    }
    let (root, base) = fixture();
    let repo = root.path();
    let solution = "lean/proofs/add-zero/Solution.lean";
    save(repo, solution, PROOF);
    let ordinary = event(&base, &commit(repo));
    let off =
        plan_with_resolver(repo, &ordinary, HARNESS, Some("disabled"), never_resolve).unwrap();
    let shard = &off.shards[0];
    assert_eq!(shard.upstream_mode, Some(UpstreamMode::Disabled));
    assert!(shard.upstream.is_none());
    assert!(shard.environment.libraries.is_empty());
    assert!(result(&off, Verdict::Proved).upstream_revision.is_none());
    for binding in ["", HARNESS] {
        assert!(
            plan_with_resolver(repo, &ordinary, HARNESS, Some(binding), never_resolve).is_err()
        );
    }

    save(repo, solution, &format!("-- trureturing-ref: dev\n{PROOF}"));
    let selected = event(&base, &commit(repo));
    for binding in ["disabled", ""] {
        assert!(
            plan_with_resolver(repo, &selected, HARNESS, Some(binding), never_resolve).is_err()
        );
    }
    let on = plan_with_resolver(repo, &selected, HARNESS, Some(HARNESS), fixture_resolve).unwrap();
    let shard = &on.shards[0];
    assert_eq!(shard.upstream_mode, Some(UpstreamMode::Trureturing));
    assert_eq!(shard.upstream.as_ref().unwrap().revision, HARNESS);
    let mut checked = result(&on, Verdict::Proved);
    assert_eq!(aggregate(&on, &checked).unwrap(), Outcome::Proved);
    checked.upstream_revision = None;
    assert!(aggregate(&on, &checked).is_err());
    let mut altered = on.clone();
    altered.shards[0].upstream = None;
    altered.shards[0].upstream_mode = Some(UpstreamMode::Disabled);
    altered.shards[0].input_digest = input_digest(&altered, &altered.shards[0]);
    assert!(proof_shard(&altered).is_err());
    assert!(historical_plan(repo, &selected, HARNESS).is_err());
    assert_eq!(
        replay_plan(repo, &selected, HARNESS, &on).unwrap().shards[0].input_digest,
        shard.input_digest
    );
}

#[test]
fn aggregation_binds_the_provenance_of_a_reexported_declaration() {
    fn selected(
        selector: &str,
        prechecked: Option<&str>,
        modules: &[String],
    ) -> Result<upstream::Selection> {
        let mut selected = fixture_resolve(selector, prechecked, modules)?;
        selected.packages = vec![upstream::Package {
            name: "dependency".into(),
            url: "https://example.org/dependency.git".into(),
            revision: "a".repeat(40),
            sub_dir: "".into(),
            config_file: "lakefile.toml".into(),
            manifest_file: "lake-manifest.json".into(),
        }];
        Ok(selected)
    }
    let (root, base) = fixture();
    let source = format!("-- trureturing-ref: dev\nimport Demo.Entry\n{PROOF}");
    save(root.path(), "lean/proofs/add-zero/Solution.lean", &source);
    let event = event(&base, &commit(root.path()));
    let plan = plan_with_resolver(root.path(), &event, HARNESS, None, selected).unwrap();
    let direct = &plan.shards[0].environment.libraries[0];
    let mut receipt = result(&plan, Verdict::Proved);
    receipt.receipt.library_use = Some(mathesis_verifier::LibraryUse {
        libraries: vec![
            mathesis_verifier::LibraryPin {
                name: "dependency".into(),
                revision: "a".repeat(40),
                url: Some("https://example.org/dependency".into()),
            },
            mathesis_verifier::LibraryPin {
                name: direct.name.clone(),
                revision: direct.revision.clone(),
                url: direct.url.clone(),
            },
        ],
        declarations: vec![mathesis_verifier::LibraryDeclaration {
            library: "dependency".into(),
            module: "Dependency.Lemma".into(),
            name: "fact".into(),
        }],
        total: 1,
        complete: true,
    });
    assert_eq!(aggregate(&plan, &receipt).unwrap(), Outcome::Proved);
    receipt.receipt.library_use.as_mut().unwrap().libraries[0].revision = "b".repeat(40);
    assert!(aggregate(&plan, &receipt).is_err());
    let usage = receipt.receipt.library_use.as_mut().unwrap();
    usage.libraries[0].revision = "a".repeat(40);
    usage.declarations.clear();
    assert!(aggregate(&plan, &receipt).is_err());
}

#[test]
fn route_word_repositories_remain_supported() {
    let cases: Value = serde_json::from_str(include_str!(
        "../../../../api/fixtures/paper-route-links.json"
    ))
    .unwrap();
    for pair in cases["repositories"].as_array().unwrap() {
        for name in pair.as_array().unwrap() {
            assert!(repository_name(name.as_str().unwrap()), "{name}");
        }
    }
}

#[tokio::test]
#[ignore = "requires the pinned Lean/Mathlib workspace"]
async fn real_lean_formulas_bind_exact_inputs_and_omit_unsupported_expressions() {
    let workspace = std::env::var_os("WISHPOOL_TEST_LEAN_WORKSPACE")
        .map(PathBuf::from)
        .expect("set WISHPOOL_TEST_LEAN_WORKSPACE to the matching paper workspace");
    let environment = Environment::read(&workspace).unwrap();
    let files = file_digests(&install::profile_for(&environment).unwrap().files);
    let inputs = tempfile::tempdir().unwrap();
    let directory = inputs.path();
    save(
        directory,
        "environment.json",
        &serde_json::to_string(&environment).unwrap(),
    );
    save(
        directory,
        "environment-files.json",
        &serde_json::to_string(&files).unwrap(),
    );
    let unsupported =
        "import Mathlib.Data.Nat.Basic\ndef wishpool_target_prop : Prop := ∃ n : Nat, n = n\n";
    let nonstandard_order = concat!(
        "import Mathlib.Data.Nat.Basic\n",
        "def wishpool_target_prop : Prop := ∀ n : Nat, @LE.le Nat ⟨fun _ _ => False⟩ n n\n",
    );
    let modulo_in_addition =
        "import Mathlib.Data.Nat.Basic\ndef wishpool_target_prop : Prop := 1 + (1 % 2) = 2\n";
    save(directory, "modulo-in-addition.lean", modulo_in_addition);
    let zero_modulus =
        "import Mathlib.Data.Nat.Basic\ndef wishpool_target_prop : Prop := 1 % 0 = 1\n";
    save(directory, "zero-modulus.lean", zero_modulus);
    save(directory, "add-zero.lean", ADD_ZERO);
    save(directory, "existential.lean", unsupported);
    save(directory, "nonstandard-order.lean", nonstandard_order);
    let nested_equalities = concat!(
        "import Mathlib.Data.Nat.Basic\n",
        "def wishpool_target_prop : Prop := ∀ n : Nat, (n = 1 ∨ 2 = n) ∨ (n = 3 ∨ n = 4)\n",
    );
    let different_subjects = concat!(
        "import Mathlib.Data.Nat.Basic\n",
        "def wishpool_target_prop : Prop := ∀ n : Nat, n = 1 ∨ n + 1 = 2\n",
    );
    let nonnumeral_value = concat!(
        "import Mathlib.Data.Nat.Basic\n",
        "def wishpool_target_prop : Prop := ∀ n : Nat, n = 1 ∨ n = 1 + 1\n",
    );
    save(directory, "nested-equalities.lean", nested_equalities);
    save(directory, "different-subjects.lean", different_subjects);
    save(directory, "nonnumeral-value.lean", nonnumeral_value);

    let structured = concat!(
        "import Mathlib.Data.Nat.Basic\n",
        "def wishpool_target_prop : Prop := ¬ (∀ n : Nat, 0 < n → ",
        "((∀ p : Nat, p < n → p ∣ n → 2 ≤ p) ↔ n ^ 2 % 5 = 1 ∨ n ^ 2 % 5 = 4))\n",
    );
    save(directory, "structured.lean", structured);
    let open_lower_bound = "import Mathlib.Data.Nat.Basic\ndef wishpool_target_prop : Prop := ∀ n : Nat, 1 < n → n = n\n";
    save(directory, "open-lower-bound.lean", open_lower_bound);

    let actual = formulas(directory, &workspace).await.unwrap();
    assert_eq!(
        actual,
        json!({
            "schema": "mathesis.target-formulas.v1",
            "environment": environment,
            "environment_files": files,
            "targets": {
                "structured": {
                    "target_sha256": digest(structured),
                    "latex": concat!(
                        r"\neg \left(\forall n\in\mathbb{N}_{>0},", "\n",
                        r"\left(\forall p\in\mathbb{N},\ p < n \land p \mid n \Rightarrow 2 \le p\right)", "\n",
                        r"\Leftrightarrow n^{2} \bmod 5 \in \{1, 4\}\right)"
                    ),
                },
                "open-lower-bound": {
                    "target_sha256": digest(open_lower_bound),
                    "latex": r"\forall n\in\mathbb{N},\ 1 < n \Rightarrow n = n",
                },
                "add-zero": {"target_sha256": digest(ADD_ZERO), "latex": r"\forall n\in\mathbb{N},\ n + 0 = n"},
                "different-subjects": {"target_sha256": digest(different_subjects), "latex": r"\forall n\in\mathbb{N},\ n = 1 \lor n + 1 = 2"},
                "existential": {"target_sha256": digest(unsupported), "latex": null},
                "nested-equalities": {"target_sha256": digest(nested_equalities), "latex": r"\forall n\in\mathbb{N},\ n \in \{1, 2, 3, 4\}"},
                "nonnumeral-value": {"target_sha256": digest(nonnumeral_value), "latex": r"\forall n\in\mathbb{N},\ n = 1 \lor n = 1 + 1"},
                "modulo-in-addition": {"target_sha256": digest(modulo_in_addition), "latex": r"1 + \left(1 \bmod 2\right) = 2"},
                "nonstandard-order": {"target_sha256": digest(nonstandard_order), "latex": null},
                "zero-modulus": {"target_sha256": digest(zero_modulus), "latex": null},
            },
        })
    );

    save(
        directory,
        "open-proposition.lean",
        "import Mathlib.Data.Nat.Basic\nvariable (n : Nat)\ndef wishpool_target_prop : Prop := n = n\n",
    );
    assert!(
        formulas(directory, &workspace)
            .await
            .unwrap_err()
            .contains("closed proposition")
    );
}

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

pub(crate) struct RecoveryFixture {
    pub(crate) root: tempfile::TempDir,
    pub(crate) admission: String,
    pub(crate) original: Plan,
    pub(crate) workflow_digest: String,
    pub(crate) merge: String,
}

pub(crate) fn recovery_fixture() -> RecoveryFixture {
    let (root, admission) = fixture();
    let repo = root.path();
    let workflow_source = fs::read_to_string(repo.join(PROOF_WORKFLOW)).unwrap();
    let reviewed = format!("{workflow_source}\n# Historical fixture revision\n");
    save(repo, PROOF_WORKFLOW, &reviewed);
    let base = commit(repo);
    let solution = "lean/proofs/add-zero/Solution.lean";
    save(repo, solution, PROOF);
    let head = commit(repo);
    let original_event = event(&base, &head);
    let workflow_digest = digest(&reviewed);
    let mut original = plan_inner(
        repo,
        &original_event,
        HARNESS,
        Planning::RegisteredRecovery {
            proof_workflow_digest: &workflow_digest,
        },
    )
    .unwrap();
    select_upstream(&mut original.shards[0], None, fixture_resolve).unwrap();
    original.shards[0].input_digest = input_digest(&original, &original.shards[0]);
    git(repo, &["checkout", "--detach", &base]);
    save(
        repo,
        "unrelated.md",
        "A change already on the destination branch.\n",
    );
    commit(repo);
    git(repo, &["cherry-pick", &head]);
    let merge = git(repo, &["rev-parse", "HEAD"]);
    RecoveryFixture {
        root,
        admission,
        original,
        workflow_digest,
        merge,
    }
}

#[test]
fn registered_recovery_replays_git_inputs_and_compares_the_landed_proof_project() {
    let RecoveryFixture {
        root,
        original,
        workflow_digest,
        merge,
        ..
    } = recovery_fixture();
    let repo = root.path();
    let original_event = event(&original.identity.base, &original.identity.head);
    assert!(plan(repo, &original_event, HARNESS).is_err());
    let replay = |merge: &str, workflow: &str| {
        replay_recovery_plan(repo, &original_event, HARNESS, workflow, merge, &original)
    };
    replay(&merge, &workflow_digest).unwrap();
    assert!(
        replay(&merge, &"a".repeat(64))
            .unwrap_err()
            .contains("registered digest")
    );

    save(
        repo,
        "lean/proofs/add-zero/Modules/New.lean",
        "-- unchecked helper\n",
    );
    assert!(
        replay(&commit(repo), &workflow_digest)
            .unwrap_err()
            .contains("landed proof project differs")
    );
    git(repo, &["checkout", "--detach", &merge]);
    save(repo, &target_path("add-zero"), &format!("{ADD_ZERO}\n"));
    assert!(
        replay(&commit(repo), &workflow_digest)
            .unwrap_err()
            .contains("landed protected inputs differ")
    );
}

fn source_packet(
    repo: &Path,
    id: &str,
    target: &mut Target,
    environment: &Environment,
    lean: &str,
) {
    let source = fs::read_to_string(repo.join(&target.source.path)).unwrap();
    let review = target.review.as_ref().unwrap();
    let fragment = if crate::NamedAnswer::from_target(lean).unwrap().is_some() {
        "wishpool_answer_spec"
    } else {
        "wishpool_target_prop"
    };
    let mut proposal = json!({"schema":"mathesis.paper-target-proposal.v1", "repository":REPOSITORY,
        "target_id":id,"source_digest":target.source.sha256,"source":target.source,"kind":target.kind,
        "producer_operation":review.preparer,"target":{"state":"preparing","lean":lean,"target_digest":target.target_digest},
        "environment":environment,"sources":{(target.source.path.clone()):{"sha256":digest(&source)}},
        "clauses":[{"id":"whole","source":target.source.path,"excerpt":source,"lean_fragment":fragment}],
        "review_scope":source_review::scope(review).unwrap()});
    for locale in ["en", "zh"] {
        for field in ["statement", "motivation", "credit", "contribution"] {
            proposal["reading"][locale][field] = json!(source);
        }
    }
    let proposal_bytes = crate::preparation::packed(&proposal).unwrap();
    let mut audit = json!({"schema":"mathesis.paper-target-audit.v1","repository":REPOSITORY,"target_id":id,
        "source_digest":target.source.sha256,"proposal_digest":digest(&proposal_bytes),
        "reviewer_operation":review.reviewer,"disposition":"supported","omitted_source_clauses":[],
        "source_completeness_argument":source.repeat(2),"clauses":[{"clause":"whole","verdict":"matches"}]});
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
        audit["clauses"][0][field] = json!(source);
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

pub(crate) fn result(plan: &Plan, verdict: Verdict) -> ContributionReceipt {
    let shard = &plan.shards[0];
    let target_digest = shard.target.target_digest.clone();
    let solution_digest =
        solution_digest(&shard.verification.solution, &shard.verification.modules);
    let toolchain = shard.environment.label();
    ContributionReceipt {
        upstream_revision: shard.upstream.as_ref().map(|u| u.revision.clone()),
        schema: SCHEMA.into(),
        identity: plan.identity.clone(),
        target: shard.id.clone(),
        kind: shard.target.kind.clone(),
        source: shard.target.source.clone(),
        input_digest: shard.input_digest.clone(),
        failure_log: None,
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
            report_digest: digest(FIXTURE_KERNEL_REPORT),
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
fn rejected_paper_proof_is_distinct_from_stale_or_incomplete_evidence() {
    let registry: Registry = json(REGISTRY_BYTES).unwrap();
    let target = registry.targets["add-zero"].clone();
    let profile = install::profile_for(&registry.environment).unwrap();
    let mut plan = Plan {
        schema: SCHEMA.into(),
        identity: crate::event_identity(&event(&"a".repeat(40), &"b".repeat(40)), HARNESS),
        branch: registry.branch,
        auto_merge: false,
        maintenance: false,
        repository_continuity: None,
        shards: vec![Shard {
            id: "add-zero".into(),
            title: target.reading["en"].title.clone(),
            verification: Request {
                target_digest: target.target_digest.clone(),
                target: ADD_ZERO.into(),
                solution: PROOF.into(),
                modules: BTreeMap::new(),
                toolchain: registry.environment.label(),
                required_declaration: None,
                inspect_constants: vec![],
            },
            target,
            environment: registry.environment,
            environment_files: file_digests(&profile.files),
            input_digest: String::new(),
            upstream_mode: Some(UpstreamMode::Disabled),
            upstream: None,
        }],
    };
    plan.shards[0].input_digest = input_digest(&plan, &plan.shards[0]);
    let mut receipt = result(&plan, Verdict::Rejected);
    receipt.comparison = None;
    assert_eq!(
        aggregate(&plan, &receipt).unwrap_err(),
        "paper proof verification rejected this submission"
    );
    let mismatch = "missing, stale or mismatched paper proof receipt";
    receipt.identity.head = "f".repeat(40);
    assert_eq!(aggregate(&plan, &receipt).unwrap_err(), mismatch);
    receipt.identity = plan.identity.clone();
    receipt.receipt.solution_digest = "f".repeat(64);
    assert_eq!(aggregate(&plan, &receipt).unwrap_err(), mismatch);
    let mut receipt = result(&plan, Verdict::Disproved);
    assert_eq!(aggregate(&plan, &receipt).unwrap_err(), mismatch);
    receipt.receipt.verdict = Verdict::Proved;
    assert_eq!(aggregate(&plan, &receipt).unwrap(), Outcome::Proved);
    receipt.comparison = None;
    assert_eq!(aggregate(&plan, &receipt).unwrap_err(), mismatch);
}

#[test]
fn replay_is_scoped_to_topic_owners_and_exact_templates() {
    for repository in [
        TOPIC,
        "the-omega-institute/lean4human-prover-template",
        "the-omega-institute/lean4human-prover-template-staging",
    ] {
        assert_eq!(replay_for(repository), Replay::Lean);
    }
    for repository in [
        "",
        "lean4human/other",
        "lean4human-extra/L4H-20261212-012345-6789-Topic",
        "other/lean4human-prover-template",
        "the-omega-institute/lean4human-prover-template-dev",
        "lean4human/L4H-fake/other",
    ] {
        assert_eq!(replay_for(repository), Replay::LeanAndNanoda);
    }
}

fn check_topic_receipts(planned: &Plan) {
    let mut lean_only = result(planned, Verdict::Proved);
    lean_only.comparison.as_mut().unwrap().nanoda = false;
    assert!(aggregate(planned, &lean_only).is_err());
    let shard = &planned.shards[0];
    let root = tempfile::tempdir().unwrap();
    for repository in [REPOSITORY, TOPIC] {
        let input = json!({
            "repository":repository, "upstream_mode":shard.upstream_mode,
            "verification":shard.verification, "environment":shard.environment,
            "environment_files":shard.environment_files,
        });
        let image = root.path().join(repository.split_once('/').unwrap().0);
        contribution_foundation(root.path(), HARNESS, &image, &input).unwrap();
        assert_eq!(image.join("Dockerfile").exists(), repository == TOPIC);
        assert!(base_image::select(&image).unwrap().is_some());
    }
    for owner in ["lean4human", "lean4human-staging"] {
        let mut topic = planned.clone();
        topic.identity.repository = format!("{owner}/L4H-20261212-012345-6789-Topic");
        lean_only.identity = topic.identity.clone();
        assert!(aggregate(planned, &lean_only).is_err());
        assert!(aggregate(&topic, &lean_only).is_err());
        topic.shards[0].input_digest = input_digest(&topic, &topic.shards[0]);
        lean_only.input_digest = topic.shards[0].input_digest.clone();
        assert_eq!(aggregate(&topic, &lean_only).unwrap(), Outcome::Proved);
        assert!(aggregate(&topic, &result(&topic, Verdict::Proved)).is_ok());
        let check = lean_only.comparison.as_mut().unwrap();
        check.report = FIXTURE_KERNEL_REPORT.into();
        crate::publisher::check_paper_fixture_archive(&topic, &lean_only, Outcome::Proved);
        for field in ["lean", "sandbox", "log", "target", "solution", "axioms"] {
            let mut bad = result(&topic, Verdict::Proved);
            let check = bad.comparison.as_mut().unwrap();
            check.nanoda = false;
            match field {
                "lean" => check.lean_kernel = false,
                "sandbox" => check.sandboxed = false,
                "log" => check.report_digest.clear(),
                "target" => check.target_digest.clear(),
                "solution" => check.solution_digest.clear(),
                "axioms" => check.permitted_axioms.clear(),
                _ => unreachable!(),
            }
            assert!(aggregate(&topic, &bad).is_err(), "{field}");
        }
    }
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
    check_topic_receipts(&planned);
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
        (REGISTRY, &REGISTRY_BYTES.replace(REPOSITORY, TOPIC)),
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
fn preserved_solution_updates_require_opt_in_and_the_current_base() {
    let (root, base) = fixture();
    let repo = root.path();
    let solution = "lean/proofs/add-zero/Solution.lean";
    let helper = "lean/proofs/add-zero/Modules/Helper.lean";
    save(repo, solution, PROOF);
    let preserved = commit(repo);

    let revised = format!("{PROOF}\n-- revised proof\n");
    save(repo, solution, &revised);
    let revision = commit(repo);
    assert_eq!(
        plan(repo, &event(&preserved, &revision), HARNESS).unwrap_err(),
        "this paper target already has a preserved solution"
    );

    git(repo, &["checkout", "--detach", &preserved]);
    let mut registry: Value = json(&fs::read_to_string(repo.join(REGISTRY)).unwrap()).unwrap();
    registry["allow_solution_updates"] = json!(true);
    save(
        repo,
        REGISTRY,
        &serde_json::to_string_pretty(&registry).unwrap(),
    );
    let enabled = commit(repo);
    assert_eq!(
        plan(repo, &event(&enabled, &revision), HARNESS).unwrap_err(),
        "update the proof branch to the current protected base before checking it"
    );
    assert_eq!(
        plan(repo, &event(&enabled, &preserved), HARNESS).unwrap_err(),
        "empty contribution"
    );
    assert!(
        plan(repo, &event(&preserved, &enabled), HARNESS)
            .unwrap()
            .maintenance
    );

    save(repo, solution, &revised);
    let head = commit(repo);
    let planned = plan(repo, &event(&enabled, &head), HARNESS).unwrap();
    let proof = &planned.shards[0].verification;
    assert_eq!(proof.target, ADD_ZERO);
    assert_eq!(proof.solution, revised);
    let receipt = result(&planned, Verdict::Proved);
    assert_eq!(aggregate(&planned, &receipt).unwrap(), Outcome::Proved);

    git(repo, &["checkout", "--detach", &enabled]);
    let helper_content = "import Target\n";
    save(repo, helper, helper_content);
    let helper_only = commit(repo);
    let planned = plan(repo, &event(&enabled, &helper_only), HARNESS).unwrap();
    let proof = &planned.shards[0].verification;
    assert_eq!(proof.solution, PROOF);
    assert_eq!(proof.modules["Helper"], helper_content);

    save(repo, "README.md", "out-of-scope change");
    let widened = commit(repo);
    assert!(plan(repo, &event(&enabled, &widened), HARNESS).is_err());

    git(repo, &["checkout", "--detach", &helper_only]);
    fs::remove_file(repo.join(solution)).unwrap();
    let deleted = commit(repo);
    assert!(plan(repo, &event(&enabled, &deleted), HARNESS).is_err());

    git(repo, &["checkout", "--detach", &base]);
    save(repo, solution, PROOF);
    assert!(plan(repo, &event(&base, &commit(repo)), HARNESS).is_ok());
}

#[test]
fn disproof_and_written_source_conflict_are_distinct() {
    let (root, base) = fixture();
    let repo = root.path();
    save(repo, "lean/proofs/zero-equals-one/Solution.lean", DISPROOF);
    let head = commit(repo);
    let mut plan = plan(repo, &event(&base, &head), HARNESS).unwrap();
    let mut receipt = result(&plan, Verdict::Disproved);
    assert_eq!(aggregate(&plan, &receipt).unwrap(), Outcome::Disproved);
    let replay = replay_plan(repo, &event(&base, &head), HARNESS, &plan).unwrap();
    assert_eq!(replay.shards[0].input_digest, plan.shards[0].input_digest);
    receipt.upstream_revision = Some(HARNESS.into());
    assert!(aggregate(&plan, &receipt).is_err());
    plan.shards[0].target.kind = Kind::WrittenResult;
    plan.shards[0].input_digest = input_digest(&plan, &plan.shards[0]);
    assert_eq!(
        aggregate(&plan, &result(&plan, Verdict::Disproved)).unwrap(),
        Outcome::SourceConflict
    );
}

const CRITERION_TARGET: &str = r#"import Mathlib.Data.Nat.Basic
-- mathesis-named-answer-v1: Fixture.originals
def Fixture.originals (n : Nat) : Prop := n = 0
inductive ZeroWitness : Nat → Prop where
  | zero : ZeroWitness 0
def wishpool_answer_type : Type := Nat → Prop
def wishpool_answer_spec : wishpool_answer_type → Prop :=
  fun criterion => ∀ n : Nat, criterion n ↔ Fixture.originals n
"#;
const CRITERION: &str = r#"import Target
def wishpool_answer : wishpool_answer_type := ZeroWitness
theorem wishpool_solution : wishpool_answer_spec wishpool_answer := by
  intro n
  change ZeroWitness n ↔ n = 0
  constructor
  · intro h
    cases h <;> rfl
  · intro h
    subst n
    exact ZeroWitness.zero
"#;
const SPAN_TARGET: &str = r#"import Mathlib.Data.Nat.Basic
-- mathesis-named-answer-v1: attainable
def attainable (n w : Nat) : Prop := w = n
def wishpool_answer_type : Type := Nat → Nat
def wishpool_answer_spec : wishpool_answer_type → Prop :=
  fun span => ∀ n : Nat, attainable n (span n) ∧ ∀ w : Nat, attainable n w → w ≤ span n
"#;
const SPAN: &str = r#"import Target
def wishpool_answer : wishpool_answer_type := id
theorem wishpool_solution : wishpool_answer_spec id := by
  intro n
  refine ⟨rfl, ?_⟩
  intro w hw
  change w = n at hw
  subst w
  exact Nat.le_refl n
"#;
const CIRCULAR_CRITERION: &str = r#"import Target
def wishpool_answer : wishpool_answer_type := Fixture.originals
theorem wishpool_solution : wishpool_answer_spec wishpool_answer := fun _ => Iff.rfl
"#;

fn named_fixture() -> (tempfile::TempDir, String) {
    let (root, base) = fixture();
    let repo = root.path();
    let mut registry = read_registry(&Tree::read(repo, &base).unwrap()).unwrap();
    let template = registry.targets["zero-equals-one"].clone();
    for (id, lean, description, zh) in [
        (
            "criterion",
            CRITERION_TARGET,
            "Give a criterion equivalent to being zero for all natural numbers.",
            "给出对所有自然数等价于等于零的判据。",
        ),
        (
            "span",
            SPAN_TARGET,
            "For each natural number n, find the greatest natural number equal to n and prove attainment and the upper bound.",
            "对每个自然数 n，求与 n 相等的最大自然数，并证明可达性和上界。",
        ),
    ] {
        save(repo, &format!("{id}.md"), description);
        let source_revision = commit(repo);
        let mut target = template.clone();
        target.source.revision = source_revision;
        target.source.path = format!("{id}.md");
        target.source.sha256 = digest(description);
        target.source.locator = "Synthetic named-answer question".into();
        target.target_digest = digest(lean);
        let review = target.review.as_mut().unwrap();
        review.source_sha256 = target.source.sha256.clone();
        review.target_digest = target.target_digest.clone();
        review.domains = "The inputs and ordered values range over the natural numbers.".into();
        review.boundary_cases = "The universal statement includes zero.".into();
        review.nonvacuity = "The specified predicate or set has a value at zero.".into();
        review.dependencies = "Mathlib.Data.Nat.Basic and the fixed definitions in Target.".into();
        review.correspondence.source_statement = description.into();
        review.correspondence.definitions =
            "The fixed specification uses natural-number equality.".into();
        review.correspondence.hypotheses =
            "The specification applies at every natural number.".into();
        review.correspondence.conclusion = description.into();
        review.correspondence.correspondence =
            "The fixed specification encodes the whole synthetic question.".into();
        review.correspondence.scope = "Synthetic named-answer protocol case.".into();
        for (locale, statement) in [("en", description), ("zh", zh)] {
            let reading = target.reading.get_mut(locale).unwrap();
            reading.title = statement.into();
            reading.statement = statement.into();
            reading.value = statement.into();
        }
        source_packet(repo, id, &mut target, &registry.environment, lean);
        save(repo, &target_path(id), lean);
        registry.targets.insert(id.into(), target);
    }
    save(
        repo,
        REGISTRY,
        &serde_json::to_string_pretty(&registry).unwrap(),
    );
    let base = commit(repo);
    (root, base)
}

fn fixture_submission(
    repo: &Path,
    base: &str,
    id: &str,
    solution: &str,
    helper: Option<(&str, &str)>,
) -> Value {
    git(repo, &["checkout", "--detach", base]);
    let prefix = format!("{PROOF_PREFIX}{id}");
    save(repo, &format!("{prefix}/Solution.lean"), solution);
    if let Some((path, source)) = helper {
        save(repo, &format!("{prefix}/Modules/{path}.lean"), source);
    }
    event(base, &commit(repo))
}

#[test]
fn named_answer_receipts_bind_the_mode_target_and_full_solution() {
    let (root, base) = named_fixture();
    let repo = root.path();
    let event = fixture_submission(repo, &base, "criterion", CRITERION, None);
    let planned = plan(repo, &event, HARNESS).unwrap();

    let mut receipt = result(&planned, Verdict::Proved);
    assert!(aggregate(&planned, &receipt).is_err());
    receipt.comparison.as_mut().unwrap().backend = "lean-lake-comparator.named-answer.v1".into();
    assert_eq!(aggregate(&planned, &receipt).unwrap(), Outcome::Proved);
    receipt.receipt.verdict = Verdict::Disproved;
    assert_eq!(
        aggregate(&planned, &receipt).unwrap_err(),
        "a named answer requires a proved correctness theorem"
    );
    let disproof = fixture_submission(
        repo,
        &base,
        "criterion",
        "import Target\ntheorem wishpool_disproof : ¬ False := fun h => h\n",
        None,
    );
    let disproof = plan(repo, &disproof, HARNESS).unwrap();
    let mut disproof_receipt = result(&disproof, Verdict::Disproved);
    disproof_receipt.comparison.as_mut().unwrap().backend =
        "lean-lake-comparator.named-answer.v1".into();
    assert_eq!(
        aggregate(&disproof, &disproof_receipt).unwrap_err(),
        "a named answer requires a proved correctness theorem"
    );

    let with_helper = fixture_submission(
        repo,
        &base,
        "criterion",
        CRITERION,
        Some(("Extra", "def extra : Nat := 0\n")),
    );
    let with_helper = plan(repo, &with_helper, HARNESS).unwrap();
    receipt.receipt.verdict = Verdict::Proved;
    receipt.identity = with_helper.identity.clone();
    receipt.input_digest = with_helper.shards[0].input_digest.clone();
    assert!(aggregate(&with_helper, &receipt).is_err());
}

#[tokio::test]
#[ignore = "requires the hosted Linux paper proof sandbox and pinned Mathlib"]
async fn offline_paper_fixture_matrix() {
    let workspace = std::env::var("WISHPOOL_TEST_PAPER_WORKSPACE")
        .expect("offline paper fixtures require WISHPOOL_TEST_PAPER_WORKSPACE");
    let checker = crate::ci_checker(Path::new(&workspace));
    mathesis_verifier::workspace_ready(&checker.workspace).unwrap();
    let (root, base) = named_fixture();
    let repo = root.path();
    for (id, solution, outcome, backend) in [
        (
            "criterion",
            CRITERION,
            Outcome::Proved,
            "lean-lake-comparator.named-answer.v1",
        ),
        (
            "span",
            SPAN,
            Outcome::Proved,
            "lean-lake-comparator.named-answer.v1",
        ),
        (
            "add-zero",
            PROOF,
            Outcome::Proved,
            "lean-lake-comparator.v1",
        ),
        (
            "zero-equals-one",
            DISPROOF,
            Outcome::Disproved,
            "lean-lake-comparator.v1",
        ),
    ] {
        let event = fixture_submission(repo, &base, id, solution, None);
        let planned = if id == "zero-equals-one" {
            // Exercise the v1 archive shape from before per-proof upstream selection.
            let original = historical_plan(repo, &event, HARNESS).unwrap();
            assert!(original.shards[0].upstream_mode.is_none());
            original
        } else {
            plan(repo, &event, HARNESS).unwrap()
        };
        let receipt = verify(&planned, &checker).await.unwrap();
        assert_eq!(
            receipt.comparison.as_ref().map(|c| c.backend.as_str()),
            Some(backend),
            "{id}: {}",
            receipt.receipt.reason
        );
        assert_eq!(
            aggregate(&planned, &receipt)
                .unwrap_or_else(|error| panic!("{id}: {error}: {}", receipt.receipt.reason)),
            outcome
        );
        let replayed = replay_plan(repo, &event, HARNESS, &planned).unwrap();
        crate::publisher::check_paper_fixture_archive(&replayed, &receipt, outcome);
        assert!(receipt.comparison.as_ref().unwrap().nanoda);
        if id == "add-zero" {
            let mut topic = replayed;
            topic.identity.repository = TOPIC.into();
            topic.shards[0].input_digest = input_digest(&topic, &topic.shards[0]);
            let receipt = verify(&topic, &checker).await.unwrap();
            let check = receipt.comparison.as_ref().expect(&receipt.receipt.reason);
            assert!(!check.nanoda);
            assert!(
                check
                    .report
                    .contains("Lean default kernel accepts the solution")
            );
            assert!(!check.report.contains("nanoda kernel"));
            assert_eq!(digest(&check.report), check.report_digest);
            crate::publisher::check_paper_fixture_archive(&topic, &receipt, outcome);
        }
    }

    let wrong = SPAN.replace("answer_type := id", "answer_type := fun n => n + 1");
    let existence = SPAN.replace(
        "def wishpool_answer : wishpool_answer_type := id\ntheorem wishpool_solution : wishpool_answer_spec id := by",
        "theorem wishpool_solution : ∃ span : wishpool_answer_type, wishpool_answer_spec span := by\n  refine ⟨id, ?_⟩",
    );
    let bound = r#"import Target
def wishpool_answer : wishpool_answer_type := id
theorem wishpool_solution : ∀ n w : Nat, attainable n w → w ≤ wishpool_answer n := by
  intro n w hw
  change w = n at hw
  subst w
  exact Nat.le_refl n
"#;
    let indirect = CIRCULAR_CRITERION
        .replace("import Target", "import Target\nimport Research.Bridge")
        .replace(":= Fixture.originals", ":= research_criterion");
    for (id, solution, helper, diagnostic) in [
        (
            "span",
            wrong.as_str(),
            None,
            "must prove the fixed specification of wishpool_answer",
        ),
        ("span", existence.as_str(), None, "wishpool_answer"),
        (
            "span",
            bound,
            None,
            "must prove the fixed specification of wishpool_answer",
        ),
        (
            "criterion",
            CIRCULAR_CRITERION,
            None,
            "forbidden answer dependency Fixture.originals",
        ),
        (
            "criterion",
            indirect.as_str(),
            Some((
                "Research/Bridge",
                "import Target\ndef research_criterion (n : Nat) : Prop := Fixture.originals n\n",
            )),
            "forbidden answer dependency Fixture.originals",
        ),
    ] {
        let event = fixture_submission(repo, &base, id, solution, helper);
        let planned = plan(repo, &event, HARNESS).unwrap();
        let receipt = verify(&planned, &checker).await.unwrap();
        assert_eq!(receipt.receipt.verdict, Verdict::Rejected, "{diagnostic}");
        assert!(receipt.comparison.is_none(), "{diagnostic}");
        assert!(
            receipt.receipt.reason.contains(diagnostic),
            "expected {diagnostic}: {}",
            receipt.receipt.reason
        );
        assert!(aggregate(&planned, &receipt).is_err(), "{diagnostic}");
    }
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
            && fresh.contains("prepare-environment.sh"),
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

const RENAMED: &str = "fixture/10.5281-zenodo.123-readable-paper";

fn provider_event(base: &str, head: &str, repository: &str, id: u64) -> Value {
    let mut event = event(base, head);
    event["repository"]["full_name"] = json!(repository);
    event["repository"]["id"] = json!(id);
    event["pull_request"]["base"]["repo"]["full_name"] = json!(repository);
    event["pull_request"]["base"]["repo"]["id"] = json!(id);
    event
}

fn enroll(repo: &Path, anchor: &str) -> (origin::PaperRepositoryContinuity, String) {
    let registry = fs::read_to_string(repo.join(REGISTRY)).unwrap();
    let record = origin::PaperRepositoryContinuity {
        schema: origin::PAPER_CONTINUITY_SCHEMA.into(),
        provider: "github.com".into(),
        repository_id: 123,
        origin_repository: REPOSITORY.into(),
        current_repository: RENAMED.into(),
        anchor_revision: anchor.into(),
        anchor_registry_sha256: digest(&registry),
        owner_pull_request: 7,
    };
    save(
        repo,
        origin::PAPER_CONTINUITY_PATH,
        &serde_json::to_string_pretty(&record).unwrap(),
    );
    let head = commit(repo);
    (record, head)
}

#[test]
fn exact_owner_enrollment_and_same_provider_rename_preserve_source_packets_and_old_plans() {
    let (root, base) = fixture();
    let repo = root.path();
    save(repo, "lean/proofs/add-zero/Solution.lean", PROOF);
    let historical_head = commit(repo);
    let historical = historical_plan(repo, &event(&base, &historical_head), HARNESS).unwrap();
    let historical_bytes = serde_json::to_vec(&historical).unwrap();
    let receipt = result(&historical, Verdict::Proved);
    let receipt_bytes = serde_json::to_vec(&receipt).unwrap();
    git(repo, &["checkout", "--detach", &base]);
    let original_registry = fs::read(repo.join(REGISTRY)).unwrap();
    let packets = source_review::paths("add-zero");
    let proposal = fs::read(repo.join(&packets.0)).unwrap();
    let audit = fs::read(repo.join(&packets.1)).unwrap();
    let (record, enrolled) = enroll(repo, &base);
    let admission = plan(
        repo,
        &provider_event(&base, &enrolled, REPOSITORY, 123),
        HARNESS,
    )
    .unwrap();
    assert!(admission.maintenance && admission.shards.is_empty());
    save(repo, "lean/proofs/add-zero/Solution.lean", PROOF);
    let head = commit(repo);
    let event = provider_event(&enrolled, &head, RENAMED, 123);
    let first = plan(repo, &event, HARNESS).unwrap();
    let repeated = plan(repo, &event, HARNESS).unwrap();
    assert_eq!(
        first.shards[0].input_digest,
        repeated.shards[0].input_digest
    );
    assert_eq!(first.repository_continuity, Some(record.clone()));
    assert_eq!(first.identity.repository, RENAMED);
    assert_eq!(first.shards[0].target, historical.shards[0].target);
    assert_eq!(first.shards[0].verification.target, ADD_ZERO);
    assert_eq!(
        aggregate(&first, &result(&first, Verdict::Proved)).unwrap(),
        Outcome::Proved
    );
    source_review(repo, &enrolled, "add-zero").unwrap();
    assert_eq!(fs::read(repo.join(REGISTRY)).unwrap(), original_registry);
    assert_eq!(fs::read(repo.join(&packets.0)).unwrap(), proposal);
    assert_eq!(fs::read(repo.join(&packets.1)).unwrap(), audit);
    assert_eq!(
        serde_json::to_vec(
            &historical_plan(repo, &self::event(&base, &historical_head), HARNESS).unwrap()
        )
        .unwrap(),
        historical_bytes
    );
    assert_eq!(serde_json::to_vec(&receipt).unwrap(), receipt_bytes);
    assert_eq!(aggregate(&historical, &receipt).unwrap(), Outcome::Proved);
    for (path, value) in [
        ("/repository/id", json!(124)),
        ("/pull_request/base/repo/id", json!(124)),
        ("/repository/full_name", json!("fixture/copied-paper")),
    ] {
        let mut invalid = event.clone();
        *invalid.pointer_mut(path).unwrap() = value;
        assert!(plan(repo, &invalid, HARNESS).is_err(), "{path}");
    }
    let mut changed_plan = first;
    changed_plan
        .repository_continuity
        .as_mut()
        .unwrap()
        .repository_id = 124;
    assert!(aggregate(&changed_plan, &result(&repeated, Verdict::Proved)).is_err());
}

#[test]
fn unregistered_names_copies_stale_anchors_and_proof_edits_cannot_enroll() {
    let (root, base) = fixture();
    let repo = root.path();
    let (record, enrolled) = enroll(repo, &base);
    assert!(
        plan(
            repo,
            &provider_event(&base, &enrolled, RENAMED, 123),
            HARNESS
        )
        .is_err()
    );
    assert!(
        plan(
            repo,
            &provider_event(&base, &enrolled, REPOSITORY, 124),
            HARNESS
        )
        .is_err()
    );
    for (field, value) in [
        ("provider", json!("gitlab.com")),
        ("anchor_revision", json!("e".repeat(40))),
        ("anchor_registry_sha256", json!("e".repeat(64))),
        ("owner_pull_request", json!(8)),
    ] {
        git(repo, &["checkout", "--detach", &enrolled]);
        let mut invalid = serde_json::to_value(&record).unwrap();
        invalid[field] = value;
        save(
            repo,
            origin::PAPER_CONTINUITY_PATH,
            &serde_json::to_string(&invalid).unwrap(),
        );
        let head = commit(repo);
        assert!(
            plan(
                repo,
                &provider_event(&base, &head, REPOSITORY, 123),
                HARNESS
            )
            .is_err(),
            "{field}"
        );
    }
    git(repo, &["checkout", "--detach", &enrolled]);
    save(repo, "lean/proofs/add-zero/Solution.lean", PROOF);
    save(repo, origin::PAPER_CONTINUITY_PATH, "{}");
    let mixed = commit(repo);
    assert!(
        plan(
            repo,
            &provider_event(&enrolled, &mixed, RENAMED, 123),
            HARNESS
        )
        .is_err()
    );
    git(repo, &["checkout", "--detach", &enrolled]);
    fs::remove_file(repo.join(origin::PAPER_CONTINUITY_PATH)).unwrap();
    let removed = commit(repo);
    assert!(
        plan(
            repo,
            &provider_event(&enrolled, &removed, RENAMED, 123),
            HARNESS
        )
        .is_err()
    );
}

#[test]
fn authenticated_reinstallation_preserves_origin_registry_and_original_preparation() {
    let (root, base) = fixture();
    let repo = root.path();
    let original_registry = fs::read_to_string(repo.join(REGISTRY)).unwrap();
    let (record, enrolled) = enroll(repo, &base);
    let raw = fs::read_to_string(repo.join(origin::PAPER_CONTINUITY_PATH)).unwrap();
    let mut packet: Value = serde_json::from_str(include_str!(
        "../../../../api/fixtures/paper-repository-continuity.json"
    ))
    .unwrap();
    packet["continuity"] = serde_json::to_value(&record).unwrap();
    packet["repository"]["full_name"] = json!(RENAMED);
    packet["owner_pr"]["number"] = json!(7);
    packet["owner_pr"]["base"]["repo"]["full_name"] = json!(RENAMED);
    packet["owner_pr"]["base"]["sha"] = json!(base);
    packet["owner_pr"]["head"]["sha"] = json!(enrolled);
    packet["owner_pr"]["merge_commit_sha"] = json!(enrolled);
    packet["comparison"]["merge_base_commit"]["sha"] = json!(enrolled);
    packet["comparison"]["base_commit"]["sha"] = json!(enrolled);
    packet["comparison"]["url"] = json!(format!(
        "https://api.github.com/repos/{RENAMED}/compare/{enrolled}...{enrolled}"
    ));
    packet["head_continuity"] = json!(raw);
    packet["merged_continuity"] = json!(raw);
    packet["anchor_registry"] = json!(original_registry);
    packet["head_registry"] = json!(original_registry);
    packet["checked_revision"] = json!(enrolled);
    let location: origin::PaperRepositoryLocation = serde_json::from_value(packet).unwrap();
    let (proposal, audit) = source_review::paths("add-zero");
    let before = [
        REGISTRY,
        proposal.as_str(),
        audit.as_str(),
        origin::PAPER_CONTINUITY_PATH,
    ]
    .map(|path| fs::read(repo.join(path)).unwrap());
    assert!(install::init(repo, RENAMED, "main", HARNESS, install::Profile::Mathlib).is_err());
    for _ in 0..2 {
        install::init_at_location(repo, &location, "main", HARNESS, install::Profile::Mathlib)
            .unwrap();
    }
    let after = [
        REGISTRY,
        proposal.as_str(),
        audit.as_str(),
        origin::PAPER_CONTINUITY_PATH,
    ]
    .map(|path| fs::read(repo.join(path)).unwrap());
    assert_eq!(before, after);
    let mut copied = location;
    copied.repository["id"] = json!(999);
    assert!(
        install::init_at_location(repo, &copied, "main", HARNESS, install::Profile::Mathlib)
            .is_err()
    );
}
