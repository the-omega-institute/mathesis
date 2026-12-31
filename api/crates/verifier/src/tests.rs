use super::*;

#[test]
fn environment_reads_resolved_dependencies_and_rejects_unpinned_or_unsafe_labels() {
    let workspace = tempfile::tempdir().unwrap();
    let root = workspace.path();
    let pin = "56a005855ea17e0b0958f73ec801ae140b0a1679";
    std::fs::write(root.join("lean-toolchain"), "leanprover/lean4:v4.35.0\n").unwrap();
    std::fs::write(
        root.join("lake-manifest.json"),
        serde_json::json!({"packages":[{"name":"mathlib","rev":pin}]}).to_string(),
    )
    .unwrap();
    let environment = Environment::read(root).unwrap();
    assert_eq!(
        environment.label(),
        format!("leanprover/lean4:v4.35.0, Mathlib {pin}")
    );
    for label in [
        "latest",
        "leanprover/lean4:v4.35.0, Mathlib master",
        &format!("leanprover/lean4:v../../bin, Mathlib {pin}"),
    ] {
        assert!(Environment::parse(label).is_err(), "{label}");
    }
    std::fs::write(root.join("lake-manifest.json"), r#"{"packages":[]}"#).unwrap();
    assert!(Environment::read(root).is_err());
}

#[test]
fn rejects_all_escape_hatches_and_wrong_module_formats() {
    let good = "import Target\ntheorem wishpool_solution : wishpool_target_prop := by trivial\n";
    assert_eq!(validate_solution(good), Ok(Verdict::Proved));
    assert_eq!(
        validate_solution(
            "import Mathlib\nimport Target\nlemma helper : True := by trivial\ntheorem wishpool_disproof : ¬ wishpool_target_prop := by simp [wishpool_target_prop]\n"
        ),
        Ok(Verdict::Disproved)
    );
    for construct in [
        "axiom magic : False",
        "constant magic : False",
        "opaque magic : False := by sorry",
        "sorry",
        "admit",
        "unsafe def",
        "@[implemented_by evil]",
        "@[extern evil]",
        "macro x",
        "notation x",
        "syntax x",
        "elab x",
        "initialize x",
        "@[init boot] def value := 1",
        "@[builtin_init boot] def value := 1",
        "run_meta x",
        "by_elab do pure (Lean.mkConst ``True.intro)",
        "eval_expr x",
        "eval% x",
        "_root_.sorryAx",
        "set_option debug.skipKernelTC true",
        "run_cmd x",
        "#eval x",
        "run_tac x",
        "import Evil",
        "import Mathlib Target",
        "namespace Fake",
    ] {
        assert!(
            validate_solution(&format!("{construct}\n{good}")).is_err(),
            "{construct}"
        );
    }
    assert!(validate_solution(&good.replace("import Target", "import Mathlib")).is_err());
    assert!(
        validate_solution(&format!(
            "{good}\ntheorem wishpool_disproof : False := by contradiction"
        ))
        .is_err()
    );
    assert!(validate_solution(&good.repeat(2)).is_err());
}
#[test]
fn target_conversion_is_exact_and_binders_require_regeneration() {
    let legacy = "import Mathlib\ndef bound (n : Nat) := n\ntheorem wishpool_target : ∀ n : Nat, bound n = n := by sorry\n";
    let converted = convert_target(legacy).unwrap();
    assert_eq!(
        converted,
        "import Mathlib\ndef bound (n : Nat) := n\ndef wishpool_target_prop : Prop := ∀ n : Nat, bound n = n\n"
    );
    assert_eq!(convert_target(&converted), Ok(converted.clone()));
    assert!(validate_target(&converted).is_ok());
    for bad in [
        "theorem wishpool_target (n : Nat) : n = n := by sorry",
        "axiom bad : False\ntheorem wishpool_target : True := by sorry",
        "theorem wishpool_target : True := by sorry\n#eval 1",
    ] {
        assert!(convert_target(bad).is_err());
    }
}

#[test]
fn selective_mathlib_targets_keep_exact_type_checks_without_loading_the_entire_library() {
    let body = "def wishpool_target_prop : Prop := ∀ n : Nat, n + 0 = n\n";
    assert!(validate_target(&format!("import Mathlib.Data.Nat.Basic\n{body}")).is_ok());
    for first in [
        "import Target",
        "import MathlibFake.Data",
        "import Mathlib.Data.Nat.Basic Target",
        "import Mathlib...",
        "import Mathlib.Data.Nat.Basic -- hidden",
    ] {
        assert!(
            validate_target(&format!("{first}\n{body}")).is_err(),
            "{first}"
        );
    }
}
#[tokio::test]
async fn validates_digest_before_any_workspace_or_process_access() {
    let checker = Checker {
        workspace: "/nonexistent".into(),
        scratch: std::env::temp_dir(),
        timeout: Duration::from_secs(1),
    };
    let request = Request {
        required_declaration: None,
        inspect_constants: vec![],
        modules: Default::default(),
        target: "import Mathlib\ndef wishpool_target_prop : Prop := True\n".into(),
        target_digest: "wrong".into(),
        toolchain: "test".into(),
        solution: "import Target\ntheorem wishpool_solution : wishpool_target_prop := by trivial"
            .into(),
    };
    let receipt = checker.verify(&request).await;
    assert_eq!(receipt.verdict, Verdict::Rejected);
    assert_eq!(receipt.reason, "target digest mismatch");
    assert_eq!(receipt.solution_digest, digest(&request.solution));
}

const SPAN_TARGET: &str = r#"import Mathlib.Data.Nat.Basic
-- mathesis-named-answer-v1: attainable
def attainable (n w : Nat) : Prop := w = n
def wishpool_answer_type : Type := Nat → Nat
def wishpool_answer_spec : wishpool_answer_type → Prop :=
  fun span => ∀ n : Nat, attainable n (span n) ∧ ∀ w : Nat, attainable n w → w ≤ span n
"#;

#[test]
fn named_answers_use_the_same_source_restrictions() {
    assert!(validate_target(SPAN_TARGET).is_err());
    assert!(NamedAnswer::from_target(SPAN_TARGET).unwrap().is_some());
    let ordinary = "import Mathlib\ndef wishpool_target_prop : Prop := True\n";
    assert!(NamedAnswer::from_target(ordinary).unwrap().is_none());
    for invalid in [
        SPAN_TARGET.replace("v1: attainable", "v1: attainable, attainable"),
        SPAN_TARGET.replace("v1: attainable", "v1: attainable, A..b"),
        SPAN_TARGET.replace("import Mathlib.Data.Nat.Basic", "import Target"),
        format!("{SPAN_TARGET}\naxiom forged : False"),
        format!("{SPAN_TARGET}\n{ordinary}"),
    ] {
        assert!(NamedAnswer::from_target(&invalid).is_err(), "{invalid}");
    }
}

#[tokio::test]
#[ignore = "requires WISHPOOL_TEST_LEAN_WORKSPACE with pinned Lean and built Mathlib"]
async fn real_lean_named_answer_checks_the_submitted_value_and_dependencies() {
    let workspace = std::env::var("WISHPOOL_TEST_LEAN_WORKSPACE")
        .expect("real Lean tests require WISHPOOL_TEST_LEAN_WORKSPACE");
    let scratch = tempfile::tempdir().unwrap();
    let limit = Duration::from_secs(600);
    let checker = Checker {
        workspace: workspace.into(),
        scratch: scratch.path().into(),
        timeout: limit,
    };
    let toolchain = Environment::read(&checker.workspace).unwrap().label();
    let request = |target: &str, solution: &str| Request {
        required_declaration: None,
        inspect_constants: vec![],
        target_digest: digest(target),
        target: target.into(),
        modules: BTreeMap::new(),
        toolchain: toolchain.clone(),
        solution: solution.into(),
    };
    let span = r#"import Target
def wishpool_answer : wishpool_answer_type := id
theorem wishpool_solution : wishpool_answer_spec id := by
  intro n
  refine ⟨rfl, ?_⟩
  intro w hw
  change w = n at hw
  subst w
  exact Nat.le_refl n
"#;
    let bound = r#"import Target
def wishpool_answer : wishpool_answer_type := id
theorem wishpool_solution : ∀ n w : Nat, attainable n w → w ≤ wishpool_answer n := by
  intro n w hw
  change w = n at hw
  subst w
  exact Nat.le_refl n
"#;
    let existence = span.replace(
        "def wishpool_answer : wishpool_answer_type := id\ntheorem wishpool_solution : wishpool_answer_spec id := by",
        "theorem wishpool_solution : ∃ span : wishpool_answer_type, wishpool_answer_spec span := by\n  refine ⟨id, ?_⟩",
    );
    let wrong = span.replace("answer_type := id", "answer_type := fun n => n + 1");
    let classification = r#"import Mathlib.Data.Nat.Basic
-- mathesis-named-answer-v1: represented
def represented (n : Nat) : Prop := n = 0
def wishpool_answer_type : Type := Nat → Prop
def wishpool_answer_spec : wishpool_answer_type → Prop :=
  fun criterion => ∀ n : Nat, criterion n ↔ represented n
"#;
    let criterion = r#"import Target
def wishpool_answer : wishpool_answer_type := fun n => n = 0
theorem wishpool_solution : wishpool_answer_spec wishpool_answer := fun _ => Iff.rfl
"#;
    let direct = criterion.replace("fun n => n = 0", "represented");
    let indirect = criterion
        .replace("import Target", "import Target\nimport Research.Bridge")
        .replace("fun n => n = 0", "research_criterion");
    let mut indirect = request(classification, &indirect);
    indirect.modules.insert(
        "Research.Bridge".into(),
        "import Target\ndef research_criterion (n : Nat) : Prop := represented n\n".into(),
    );

    for good in [
        request(SPAN_TARGET, span),
        request(classification, criterion),
    ] {
        let checked = checker.verify_paper_with_limit(&good, limit).await;
        assert_eq!(checked.verdict, Verdict::Proved, "{}", checked.reason);
        assert_eq!(checked.target_digest, good.target_digest);
        assert_eq!(
            checked.solution_digest,
            solution_digest(&good.solution, &good.modules)
        );
    }
    for (bad, diagnostic) in [
        (request(SPAN_TARGET, &existence), "wishpool_answer"),
        (
            request(SPAN_TARGET, &wrong),
            "must prove the fixed specification of wishpool_answer",
        ),
        (
            request(SPAN_TARGET, bound),
            "must prove the fixed specification of wishpool_answer",
        ),
        (
            request(classification, &direct),
            "forbidden answer dependency represented",
        ),
        (indirect, "forbidden answer dependency represented"),
    ] {
        let checked = checker.verify_paper_with_limit(&bad, limit).await;
        assert_eq!(checked.verdict, Verdict::Rejected);
        assert!(checked.reason.contains(diagnostic), "{}", checked.reason);
    }
}

#[tokio::test]
#[ignore = "requires WISHPOOL_TEST_LEAN_WORKSPACE with pinned Lean and built Mathlib"]
async fn real_lean_paper_requires_exact_statement_at_independent_universes() {
    let workspace = std::env::var("WISHPOOL_TEST_LEAN_WORKSPACE")
        .expect("real Lean tests require WISHPOOL_TEST_LEAN_WORKSPACE");
    let scratch = tempfile::tempdir().unwrap();
    let limit = Duration::from_secs(600);
    let checker = Checker {
        workspace: workspace.into(),
        scratch: scratch.path().into(),
        timeout: limit,
    };
    let toolchain = Environment::read(&checker.workspace).unwrap().label();
    let ordinary = "import Mathlib.Data.Nat.Basic\ndef wishpool_target_prop : Prop := True\n";
    let polymorphic = "import Mathlib.Data.Nat.Basic\nuniverse u v\n\
        def wishpool_target_prop : Prop := ∀ (α : Type u) (β : Type v), α = α ∧ β = β\n";
    let negation = "import Mathlib.Data.Nat.Basic\nuniverse u\n\
        def wishpool_target_prop : Prop := ∀ (α : Type u), α ≠ α\n";
    for (target, declaration, expected) in [
        (
            ordinary,
            "theorem wishpool_solution : wishpool_target_prop := True.intro",
            Verdict::Proved,
        ),
        (
            polymorphic,
            "theorem wishpool_solution.{y,x} : wishpool_target_prop.{x,y} := fun _ _ => ⟨rfl, rfl⟩",
            Verdict::Proved,
        ),
        (
            negation,
            "theorem wishpool_disproof.{x} : ¬ wishpool_target_prop.{x} := by intro h; exact h PUnit rfl",
            Verdict::Disproved,
        ),
        (
            polymorphic,
            "theorem wishpool_solution : wishpool_target_prop.{0,0} := fun _ _ => ⟨rfl, rfl⟩",
            Verdict::Rejected,
        ),
        (
            polymorphic,
            "theorem wishpool_solution.{x} : wishpool_target_prop.{x,x} := fun _ _ => ⟨rfl, rfl⟩",
            Verdict::Rejected,
        ),
        (
            polymorphic,
            "theorem wishpool_solution.{x,y} : wishpool_target_prop.{x+1,y} := fun _ _ => ⟨rfl, rfl⟩",
            Verdict::Rejected,
        ),
        (
            ordinary,
            "theorem wishpool_solution : True := True.intro",
            Verdict::Rejected,
        ),
    ] {
        let request = Request {
            required_declaration: None,
            inspect_constants: vec![],
            target_digest: digest(target),
            target: target.into(),
            modules: BTreeMap::new(),
            toolchain: toolchain.clone(),
            solution: format!("import Target\n{declaration}\n"),
        };
        let checked = checker.verify_paper_with_limit(&request, limit).await;
        assert_eq!(
            checked.verdict, expected,
            "{declaration}: {}",
            checked.reason
        );
        if expected == Verdict::Rejected {
            assert!(
                checked
                    .reason
                    .contains("the theorem must have the exact requested statement"),
                "{declaration}: {}",
                checked.reason
            );
        }
    }
}

#[cfg(unix)]
#[tokio::test]
async fn executable_fakes_enforce_exit_status_output_limit_and_axiom_receipts() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fake-lean");
    for (body, ok) in [
        (
            "echo \"'wishpool_solution' depends on axioms: [propext, Classical.choice, Quot.sound]\"",
            true,
        ),
        ("echo 'error: wrong target type'", false),
        ("exit 1", false),
        ("head -c 70000 /dev/zero", false),
    ] {
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        let out = capture(command(&path, dir.path())).await;
        assert_eq!(out.is_ok(), ok);
        if let Ok(text) = out {
            assert_eq!(axioms_of(&text, "wishpool_solution").unwrap().len(), 3);
        }
    }
    assert_eq!(
        axioms_of(
            "'wishpool_solution' does not depend on any axioms",
            "wishpool_solution"
        ),
        Some(vec![])
    );
    assert_eq!(
        axioms_of("'wrong' depends on axioms: [sorryAx]", "wishpool_solution"),
        None
    );
}
#[tokio::test]
#[ignore = "requires WISHPOOL_TEST_LEAN_WORKSPACE with pinned Lean and built Mathlib"]
async fn real_lean_target_proof_disproof_wrong_type_and_axiom() {
    let workspace = std::env::var("WISHPOOL_TEST_LEAN_WORKSPACE")
        .expect("real Lean tests require WISHPOOL_TEST_LEAN_WORKSPACE");
    let dir = tempfile::tempdir().unwrap();
    let checker = Checker {
        workspace: workspace.into(),
        scratch: dir.path().into(),
        timeout: Duration::from_secs(600),
    };
    let toolchain = std::fs::read_to_string(checker.workspace.join("lean-toolchain"))
        .unwrap()
        .trim()
        .to_owned();
    for (prop, solution, expected) in [
        (
            "True",
            "theorem wishpool_solution : wishpool_target_prop := by trivial",
            Verdict::Proved,
        ),
        (
            "False",
            "theorem wishpool_disproof : ¬ wishpool_target_prop := by simp [wishpool_target_prop]",
            Verdict::Disproved,
        ),
        (
            "False",
            "theorem wishpool_solution : True := by trivial",
            Verdict::Rejected,
        ),
        (
            "False",
            "axiom magic : False\ntheorem wishpool_solution : wishpool_target_prop := magic",
            Verdict::Rejected,
        ),
    ] {
        let target = format!("import Mathlib\ndef wishpool_target_prop : Prop := {prop}\n");
        let request = Request {
            required_declaration: None,
            inspect_constants: vec![],
            modules: Default::default(),
            target_digest: digest(&target),
            target,
            toolchain: toolchain.clone(),
            solution: format!("import Target\n{solution}\n"),
        };
        let receipt = checker.verify(&request).await;
        assert_eq!(receipt.verdict, expected, "{}", receipt.reason);
    }
}

#[cfg(unix)]
#[tokio::test]
async fn full_module_pipeline_with_executable_fake_checks_names_types_and_receipt() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let workspace = dir.path().join("workspace");
    std::fs::create_dir_all(workspace.join(".lake/packages")).unwrap();
    std::fs::write(workspace.join("lean-toolchain"), "fake").unwrap();
    std::fs::write(
        workspace.join("lake-manifest.json"),
        r#"{"packages":[{"name":"mathlib","rev":"0123456789"}]}"#,
    )
    .unwrap();
    let binary = dir.path().join("fake-lean");
    std::fs::write(
        &binary,
        r##"#!/usr/bin/python3
import os, sys, json
name = sys.argv[-1]
assert sys.argv[1:3] == ['-j','2']
assert os.path.realpath(os.environ['HOME']) == os.path.realpath(os.getcwd())
setup = json.load(open(sys.argv[sys.argv.index('--setup')+1]))
if name == 'Solution.lean':
    assert 'Target' in setup['importArts']
    assert len(setup['importArts']['Target'][0]) == 3
    assert len(setup['importArts']['Target'][1]) == 2
    assert not any('TOKEN' in key or 'SECRET' in key for key in os.environ)
if name == 'Check.lean':
    assert 'Solution' in setup['importArts']
    text = open(name).read()
    solution = open('Solution.lean').read()
    assert '#check (_root_.wishpool_' in text and '_root_.wishpool_target_prop)' in text
    if 'wrong_type' in solution:
        print('error: type mismatch'); sys.exit(1)
    theorem = 'wishpool_disproof' if 'wishpool_disproof' in solution else 'wishpool_solution'
    axioms = 'customAxiom' if 'extra_axiom' in solution else 'propext, Classical.choice, Quot.sound'
    print("'%s' depends on axioms: [%s]" % (theorem, axioms))
output = sys.argv[sys.argv.index('-o')+1]
for suffix in ['', '.server', '.private']:
    open(output + suffix, 'w').close()
for suffix in ['ir.sig', 'ir']:
    open(output.removesuffix('olean') + suffix, 'w').close()
"##,
    )
    .unwrap();
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
    let checker = Checker {
        workspace: workspace.clone(),
        scratch: dir.path().into(),
        timeout: Duration::from_secs(5),
    };
    for (declaration, expected) in [
        (
            "theorem wishpool_solution : wishpool_target_prop := by trivial",
            Some(Verdict::Proved),
        ),
        (
            "theorem wishpool_disproof : ¬ wishpool_target_prop := by simp [wishpool_target_prop]",
            Some(Verdict::Disproved),
        ),
        (
            "theorem wishpool_solution : True := by trivial -- wrong_type",
            None,
        ),
        (
            "theorem wishpool_solution : wishpool_target_prop := by trivial -- extra_axiom",
            None,
        ),
    ] {
        let target = "import Mathlib\ndef wishpool_target_prop : Prop := True\n".to_string();
        let request = Request {
            required_declaration: None,
            inspect_constants: vec![],
            modules: Default::default(),
            target_digest: digest(&target),
            target,
            toolchain: "fake".into(),
            solution: format!("import Target\n{declaration}\n"),
        };
        let result = checker.check_using(&request, Some(&binary), false).await;
        assert_eq!(result.as_ref().ok().map(|r| r.0), expected, "{result:?}");
    }
    assert!(!workspace.join("Target.lean").exists());
    assert!(!workspace.join("Solution.lean").exists());
}

#[test]
fn projects_validate_every_module_and_bind_the_entire_dependency_graph() {
    let solution =
        "import Target\nimport Result\ntheorem wishpool_solution : wishpool_target_prop := helper";
    let modules = BTreeMap::from([
        (
            "Base".into(),
            "import Mathlib\ntheorem base : True := True.intro".into(),
        ),
        (
            "Result".into(),
            "import Base\ntheorem helper : True := base".into(),
        ),
    ]);
    let (verdict, order) = validate_project(solution, &modules).unwrap();
    assert_eq!(verdict, Verdict::Proved);
    assert_eq!(order, vec!["Base", "Result"]);
    assert_eq!(
        solution_digest("single", &BTreeMap::new()),
        digest("single")
    );
    let hash = solution_digest(solution, &modules);
    let mut changed = modules.clone();
    changed.get_mut("Base").unwrap().push_str("\n-- change");
    assert_ne!(hash, solution_digest(solution, &changed));
    for (name, text) in [
        ("../Escape", "import Mathlib"),
        ("Target", "import Mathlib"),
        ("Mathlib", "import Mathlib"),
        ("Extra", "axiom bad : False"),
        ("Extra", "import IO"),
        ("Extra", "import Base Result"),
        ("Extra", "#eval 1"),
        ("Extra", "theorem wishpool_solution : True := True.intro"),
        ("Extra", "import Extra"),
        ("base", "import Mathlib"),
    ] {
        let mut bad = modules.clone();
        bad.insert(name.into(), text.into());
        assert!(validate_project(solution, &bad).is_err(), "{name}: {text}");
    }
    let mut cyclic = modules.clone();
    cyclic.insert("Base".into(), "import Result".into());
    assert!(
        validate_project(solution, &cyclic)
            .unwrap_err()
            .contains("cyclic")
    );
    let mut shadow = modules.clone();
    shadow.insert("BASE".into(), "import Mathlib".into());
    assert!(validate_project(solution, &shadow).is_err());
}

#[tokio::test]
#[ignore = "requires WISHPOOL_TEST_LEAN_WORKSPACE with pinned Lean and built Mathlib"]
async fn real_lean_multimodule_proof_checks_helpers_and_wrong_type() {
    let workspace = std::env::var("WISHPOOL_TEST_LEAN_WORKSPACE")
        .expect("real Lean tests require WISHPOOL_TEST_LEAN_WORKSPACE");
    let dir = tempfile::tempdir().unwrap();
    let checker = Checker {
        workspace: workspace.into(),
        scratch: dir.path().into(),
        timeout: Duration::from_secs(600),
    };
    let toolchain = std::fs::read_to_string(checker.workspace.join("lean-toolchain"))
        .unwrap()
        .trim()
        .to_owned();
    for (prop, expected) in [("True", Verdict::Proved), ("False", Verdict::Rejected)] {
        let target = format!("import Mathlib\ndef wishpool_target_prop : Prop := {prop}\n");
        let request = Request {
            required_declaration: None,
            inspect_constants: vec![],
            target_digest: digest(&target), target, toolchain: toolchain.clone(),
            solution: "import Target\nimport Research.Helpers\ntheorem wishpool_solution : wishpool_target_prop := Research.helper\n".into(),
            modules: BTreeMap::from([("Research.Helpers".into(), "import Mathlib.Data.Nat.Basic\n/- Source issue #15580. /- Nested #42. -/ -/\nnamespace Research\ntheorem helper : True := True.intro\nend Research\n".into())]),
        };
        let receipt = checker.verify(&request).await;
        assert_eq!(receipt.verdict, expected, "{}", receipt.reason);
        assert_eq!(
            receipt.solution_digest,
            solution_digest(&request.solution, &request.modules)
        );
    }
}

#[test]
fn nested_modules_support_namespaces_but_cannot_shadow_root_targets() {
    let source = "import Target\nimport Research.Helpers\ntheorem wishpool_solution : wishpool_target_prop := Research.helper";
    let mut modules = BTreeMap::from([("Research.Helpers".into(), "import Mathlib.Data.Nat.Basic\nnamespace Research\ntheorem helper : True := True.intro\nend Research".into())]);
    assert!(validate_project(source, &modules).is_ok());
    modules.insert(
        "Research.Unused".into(),
        "namespace Hidden\naxiom unsound : False\nend Hidden".into(),
    );
    assert!(validate_project(source, &modules).is_err());
    modules.remove("Research.Unused");
    modules.insert(
        "Target.Fake".into(),
        "theorem helper : True := True.intro".into(),
    );
    assert!(validate_project(source, &modules).is_err());
}

#[cfg(unix)]
#[test]
fn nested_outputs_cannot_follow_prepared_workspace_links() {
    let work = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let victim = outside.path().join("Proof.lean");
    std::fs::write(&victim, "original source").unwrap();
    std::os::unix::fs::symlink(outside.path(), work.path().join("Linked")).unwrap();
    assert!(prepare_module_outputs(work.path(), &["Linked.Proof"]).is_err());
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "original source");
    assert!(ensure_module_parent(&work.path().join("Linked"), "Proof").is_err());
    std::os::unix::fs::symlink(&victim, work.path().join("Research.Part.Proof.setup.json"))
        .unwrap();
    prepare_module_outputs(work.path(), &["Research.Part.Proof"]).unwrap();
    assert!(!work.path().join("Research.Part.Proof.setup.json").exists());
    assert!(work.path().join("Research/Part").is_dir());
    std::fs::write(work.path().join("Research/Part/Proof.lean"), "new source").unwrap();
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "original source");
}

#[test]
fn supporting_module_issue_comments_are_inert_but_hash_commands_remain_forbidden() {
    for source in [
        "def quote : Char := '\"'\ndef text := \"/-\"\n#check True",
        "def text := s!\"{\"/-\"}\"\n#check True",
    ] {
        assert!(forbidden_in(source, true).is_some());
    }
    let module = "/- Historical (#15580; Refuted). /- Nested #42. -/ -/\n-- Source #123\ntheorem lemma : True := True.intro\n";
    assert!(forbidden_in(module, true).is_none());
    assert!(
        forbidden(module).is_some(),
        "root Target/Solution profiles stay strict"
    );
    for suffix in [
        "#check True",
        "def text := \"/-\"\n#check True",
        "def text := \"--\"\n#check True",
        "/- outer /- inner -/ -/ #check True",
        "-- source comment\n#check True",
    ] {
        assert!(
            forbidden_in(&format!("{module}\n{suffix}"), true).is_some(),
            "{suffix}"
        );
    }
    assert!(forbidden_in("/- sorry -/", true).is_some());
}

#[tokio::test]
#[ignore = "requires WISHPOOL_TEST_LEAN_WORKSPACE with pinned Lean and built Mathlib"]
async fn real_lean_named_intermediate_survives_failed_final_and_proof_use_is_not_an_import() {
    let workspace = std::env::var("WISHPOOL_TEST_LEAN_WORKSPACE")
        .expect("real Lean tests require WISHPOOL_TEST_LEAN_WORKSPACE");
    let dir = tempfile::tempdir().unwrap();
    let checker = Checker {
        workspace: workspace.into(),
        scratch: dir.path().into(),
        timeout: Duration::from_secs(600),
    };
    let toolchain = std::fs::read_to_string(checker.workspace.join("lean-toolchain"))
        .unwrap()
        .trim()
        .to_owned();
    let modules = BTreeMap::from([("Saved.Work".into(), "import Mathlib\nnamespace Saved\ndef predicate : Prop := True ∧ True\ntheorem auxiliary : predicate := ⟨True.intro, True.intro⟩\ntheorem bridge : True := auxiliary.1\nend Saved\n".into())]);
    let target =
        "import Mathlib\nimport Saved.Work\ndef wishpool_target_prop : Prop := Saved.predicate\n"
            .to_owned();
    let mut request = Request {
        target_digest: digest(&target), target, toolchain, modules,
        required_declaration: Some("Saved.auxiliary".into()), inspect_constants: vec![],
        solution: "import Target\nimport Saved.Work\ntheorem wishpool_solution : wishpool_target_prop := Saved.auxiliary\n".into(),
    };
    let retained = checker.verify(&request).await;
    assert_eq!(retained.verdict, Verdict::Proved, "{}", retained.reason);
    let original_project_digest = retained.solution_digest.clone();
    request.target = "import Mathlib\ndef wishpool_target_prop : Prop := False\n".into();
    request.target_digest = digest(&request.target);
    request.required_declaration = None;
    assert_eq!(checker.verify(&request).await.verdict, Verdict::Rejected);
    // A later entrant supplies a different final adapter using the exact saved module.
    request.target = "import Mathlib\ndef wishpool_target_prop : Prop := True\n".into();
    request.target_digest = digest(&request.target);
    request.inspect_constants = vec!["Saved.auxiliary".into()];
    request.solution = "import Target\nimport Saved.Work\ntheorem wishpool_solution : wishpool_target_prop := Saved.bridge\n".into();
    let reused = checker.verify(&request).await;
    assert_eq!(reused.verdict, Verdict::Proved, "{}", reused.reason);
    assert_eq!(reused.used_constants, vec!["Saved.auxiliary"]);
    assert_ne!(reused.solution_digest, original_project_digest);
    // Output emitted while compiling the contributor's module is not trusted inspection output.
    request.solution = "import Target\nimport Saved.Work\ntheorem wishpool_solution : wishpool_target_prop := by\n  trace \"MATHESIS_PROOF_USE:Saved.auxiliary\"\n  exact True.intro\n".into();
    let unused = checker.verify(&request).await;
    assert_eq!(unused.verdict, Verdict::Proved, "{}", unused.reason);
    assert!(unused.used_constants.is_empty());
    request.modules.insert(
        "Saved.Work".into(),
        "import Mathlib\nnamespace Saved\ntheorem auxiliary : True ∧ True := by sorry\nend Saved\n"
            .into(),
    );
    assert_eq!(checker.verify(&request).await.verdict, Verdict::Rejected);
}

#[tokio::test]
#[ignore = "requires WISHPOOL_TEST_LEAN_WORKSPACE with pinned Lean and built Mathlib"]
async fn real_lean_named_intermediate_rejects_wrong_type_and_imported_attribution() {
    let workspace = std::env::var("WISHPOOL_TEST_LEAN_WORKSPACE")
        .expect("real Lean tests require WISHPOOL_TEST_LEAN_WORKSPACE");
    let dir = tempfile::tempdir().unwrap();
    let checker = Checker {
        workspace: workspace.into(),
        scratch: dir.path().into(),
        timeout: Duration::from_secs(600),
    };
    let toolchain = std::fs::read_to_string(checker.workspace.join("lean-toolchain"))
        .unwrap()
        .trim()
        .to_owned();
    let target = "import Mathlib\ndef wishpool_target_prop : Prop := False\n".to_owned();
    let mut request = Request {
        target_digest: digest(&target), target, toolchain,
        modules: BTreeMap::from([("Saved.Work".into(), "import Mathlib\ntheorem saved_helper : True := True.intro\n".into())]),
        required_declaration: Some("saved_helper".into()), inspect_constants: vec![],
        solution: "import Target\nimport Saved.Work\ntheorem wishpool_solution : wishpool_target_prop := saved_helper\n".into(),
    };
    assert_eq!(checker.verify(&request).await.verdict, Verdict::Rejected);
    // The selected declaration itself must have the claimed type, even if a
    // different final proof could establish that target.
    request.target = "import Mathlib\ndef wishpool_target_prop : Prop := ∀ n : Nat, n = n\n".into();
    request.target_digest = digest(&request.target);
    request.solution = "import Target\nimport Saved.Work\ntheorem wishpool_solution : wishpool_target_prop := by intro n; rfl\n".into();
    assert_eq!(checker.verify(&request).await.verdict, Verdict::Rejected);
    request.target =
        "import Mathlib\ndef wishpool_target_prop : Prop := ∀ (a b : Nat), a + b = b + a\n".into();
    request.target_digest = digest(&request.target);
    request.required_declaration = Some("Nat.add_comm".into());
    request.solution = "import Target\nimport Saved.Work\ntheorem wishpool_solution : wishpool_target_prop := Nat.add_comm\n".into();
    let imported = checker.verify(&request).await;
    assert_eq!(imported.verdict, Verdict::Rejected);
    assert!(
        imported.reason.contains("submitted module"),
        "{}",
        imported.reason
    );
}

#[test]
fn proof_inspection_inputs_cannot_inject_commands_into_the_trusted_checker() {
    for name in ["a\nrun_meta", "X); #eval 1", "X.\"bad", "", "X..y"] {
        assert!(!valid_declaration_name(name));
    }
    assert!(valid_declaration_name("Research.helper"));
    let source = check_source(
        "wishpool_solution",
        "_root_.wishpool_target_prop",
        &["Research.helper".into()],
        Some("Research.helper"),
        &BTreeMap::from([(
            "Research.Helpers".into(),
            "untrusted bytes are never interpolated here".into(),
        )]),
    );
    assert!(!source.contains("untrusted bytes"));
    assert!(source.contains("allowOpaque := true"));
    assert!(source.contains("named proposition must be declared in a submitted module"));
}

#[tokio::test]
async fn auxiliary_context_is_explicit_and_cannot_import_back_into_target() {
    let target =
        "import Mathlib\nimport Saved.Work\ndef wishpool_target_prop : Prop := Saved.predicate\n";
    assert!(
        validate_target(target).is_err(),
        "ordinary author targets retain their strict profile"
    );
    assert!(validate_target_imports(target, &["Mathlib", "Saved.Work"]).is_ok());
    let checker = Checker {
        workspace: "/nonexistent".into(),
        scratch: std::env::temp_dir(),
        timeout: Duration::from_secs(1),
    };
    let request = Request {
        target: target.into(), target_digest: digest(target), toolchain: "fixture".into(),
        solution: "import Target\nimport Saved.Work\ntheorem wishpool_solution : wishpool_target_prop := Saved.helper\n".into(),
        required_declaration: Some("Saved.helper".into()), inspect_constants: vec![],
        modules: BTreeMap::from([("Saved.Work".into(), "import Target\nnamespace Saved\ndef predicate : Prop := True\ntheorem helper : predicate := True.intro\nend Saved\n".into())]),
    };
    let receipt = checker.verify(&request).await;
    assert_eq!(receipt.verdict, Verdict::Rejected);
    assert!(
        receipt.reason.contains("import must resolve"),
        "{}",
        receipt.reason
    );
}

fn library_workspace(root: &Path, declaration: &str, packages: serde_json::Value) {
    std::fs::write(root.join("lean-toolchain"), "leanprover/lean4:v4.35.0\n").unwrap();
    std::fs::write(
        root.join("lake-manifest.json"),
        serde_json::json!({ "packages": packages }).to_string(),
    )
    .unwrap();
    std::fs::write(root.join(LIBRARIES_FILE), declaration).unwrap();
}

#[test]
fn libraries_bind_declared_roots_to_manifest_revisions_and_refuse_reserved_roots() {
    let workspace = tempfile::tempdir().unwrap();
    let root = workspace.path();
    let mathlib = "56a005855ea17e0b0958f73ec801ae140b0a1679";
    let demo = "0123456789abcdef0123456789abcdef01234567";
    let packages = serde_json::json!([
        {"name": "mathlib", "rev": mathlib},
        {"name": "demo", "rev": demo, "url": "https://example.org/demo.git"}
    ]);
    library_workspace(
        root,
        r#"{"libraries":[{"package":"demo","roots":["Demo","DemoExtra"]}]}"#,
        packages.clone(),
    );
    let environment = Environment::read(root).unwrap();
    assert_eq!(
        environment.libraries,
        vec![Library {
            name: "demo".into(),
            revision: demo.into(),
            roots: vec!["Demo".into(), "DemoExtra".into()],
            url: Some("https://example.org/demo".into()),
        }]
    );
    // Targets keep carrying the Lean/Mathlib pin alone.
    assert_eq!(
        environment.label(),
        format!("leanprover/lean4:v4.35.0, Mathlib {mathlib}")
    );
    assert!(
        serde_json::to_string(&environment)
            .unwrap()
            .contains(r#""libraries":[{"name":"demo""#)
    );
    // A workspace without the declaration reports the historical shape.
    std::fs::remove_file(root.join(LIBRARIES_FILE)).unwrap();
    let plain = Environment::read(root).unwrap();
    assert!(plain.libraries.is_empty());
    assert!(!serde_json::to_string(&plain).unwrap().contains("libraries"));
    for declaration in [
        r#"{"libraries":[{"package":"demo","roots":["Mathlib"]}]}"#,
        r#"{"libraries":[{"package":"demo","roots":["target"]}]}"#,
        r#"{"libraries":[{"package":"demo","roots":["Batteries"]}]}"#,
        r#"{"libraries":[{"package":"demo","roots":["Demo","demo"]}]}"#,
        r#"{"libraries":[{"package":"demo","roots":["Demo.Sub"]}]}"#,
        r#"{"libraries":[{"package":"demo","roots":[]}]}"#,
        r#"{"libraries":[{"package":"mathlib","roots":["Demo"]}]}"#,
        r#"{"libraries":[{"package":"absent","roots":["Demo"]}]}"#,
        r#"{"libraries":[{"package":"demo","roots":["Demo"],"trusted":true}]}"#,
        r#"{"libraries":[{"package":"demo","roots":["Demo"]},{"package":"demo","roots":["Other"]}]}"#,
        "not json",
    ] {
        library_workspace(root, declaration, packages.clone());
        assert!(Environment::read(root).is_err(), "{declaration}");
        assert!(libraries(root).is_err(), "{declaration}");
    }
    // A branch name or a short hash is not a pin.
    library_workspace(
        root,
        r#"{"libraries":[{"package":"demo","roots":["Demo"]}]}"#,
        serde_json::json!([{"name": "mathlib", "rev": mathlib}, {"name": "demo", "rev": "main"}]),
    );
    assert!(libraries(root).is_err());
}

#[test]
fn dependency_roots_bind_to_their_own_pinned_source_and_large_lock() {
    let rev = "0123456789abcdef0123456789abcdef01234567";
    let batteries = "https://github.com/leanprover-community/batteries.git";
    let mut packages = vec![serde_json::json!({"name":"batteries", "rev":rev, "url":batteries})];
    let mut declarations = vec![serde_json::json!({"package":"batteries", "roots":["Batteries"]})];
    for i in 0..8 {
        let name = format!("Dependency{i}");
        packages.push(
            serde_json::json!({"name":name, "rev":rev, "url":"https://example.org/dependency"}),
        );
        declarations.push(serde_json::json!({"package":name, "roots":[name]}));
    }
    let declarations = serde_json::to_vec(&serde_json::json!({"libraries":declarations})).unwrap();
    let mut manifest = serde_json::json!({"packages":packages});
    let checked = parse_libraries(&declarations, &manifest).unwrap();
    assert_eq!(checked.len(), 9);
    assert_eq!(checked[0].revision, rev);
    assert_eq!(
        checked[0].url.as_deref(),
        Some("https://github.com/leanprover-community/batteries")
    );
    assert!(allowed_import(
        "Batteries.Ελληνικά.Lemma'",
        &[],
        &["Batteries"]
    ));
    assert!(!allowed_import("Batteries...bad", &[], &["Batteries"]));
    manifest["packages"][0]["url"] = "https://example.org/batteries.git".into();
    assert!(parse_libraries(&declarations, &manifest).is_err());
}

#[test]
fn library_imports_follow_declared_roots_and_never_reach_targets_or_module_names() {
    let solution = "import Target\nimport Demo.Basic\ntheorem wishpool_solution : wishpool_target_prop := Demo.fact";
    let none = BTreeMap::new();
    assert!(validate_project_with(solution, &none, &["Demo"]).is_ok());
    // Without a declared library the historical rule and message stand.
    assert_eq!(
        validate_project_with(solution, &none, &[]).unwrap_err(),
        "import must resolve to Mathlib, Target or a submitted module"
    );
    // A root matches whole name components only.
    for import in ["DemoX.Basic", "Demo..Basic", "Demo.Bas-ic", "demo.Basic"] {
        let text = solution.replace("Demo.Basic", import);
        assert!(
            validate_project_with(&text, &none, &["Demo"]).is_err(),
            "{import}"
        );
    }
    // Supporting modules may import the library and can never be named below its roots.
    let helper = BTreeMap::from([(
        "Helper".to_string(),
        "import Demo.Basic\ntheorem helper : True := True.intro".to_string(),
    )]);
    let with_helper =
        "import Target\nimport Helper\ntheorem wishpool_solution : wishpool_target_prop := helper";
    assert!(validate_project_with(with_helper, &helper, &["Demo"]).is_ok());
    for name in ["Demo.Fake", "demo.Fake", "Demo"] {
        let masquerade = BTreeMap::from([(
            name.to_string(),
            "import Mathlib\ntheorem fake : True := True.intro".to_string(),
        )]);
        assert!(
            validate_project_with(solution, &masquerade, &["Demo"]).is_err(),
            "{name}"
        );
        // The same name is an ordinary module where no library owns the root.
        if name != "Demo" {
            let plain =
                "import Target\ntheorem wishpool_solution : wishpool_target_prop := by trivial";
            assert!(
                validate_project_with(plain, &masquerade, &[]).is_ok(),
                "{name}"
            );
        }
    }
    let target = "import Mathlib\nimport Demo.Basic\ndef wishpool_target_prop : Prop := True\n";
    assert!(validate_target(target).is_err());
    assert!(validate_target_imports(target, &["Mathlib"]).is_err());
}

#[test]
fn indirect_declarations_report_the_package_that_built_the_module() {
    let rev = "0123456789abcdef0123456789abcdef01234567";
    let names = ["direct", "transitive", "unbuilt", "mathlib"];
    let manifest = serde_json::json!({"packages": names.map(|name| serde_json::json!({"name":name, "rev":rev, "url":format!("https://example.org/{name}")}))});
    let dir = Path::new("/example/.lake/packages");
    let mut artifacts = serde_json::Map::new();
    for (module, owner) in [
        ("Demo.Main", "direct"),
        ("Shared.Lemma", "transitive"),
        ("Mathlib", "mathlib"),
    ] {
        artifacts.insert(
            module.into(),
            serde_json::json!([
                [dir.join(owner)
                    .join(".lake/build/lib/lean")
                    .join(format!("{module}.olean"))],
                []
            ]),
        );
    }
    let built = BuiltPackages::from_artifacts(&manifest, &artifacts, dir).unwrap();
    let imported = BTreeSet::from(["direct".into()]);
    let output =
        "MATHESIS_LIBRARY_USE_TOTAL:1:true\nMATHESIS_LIBRARY_USE:Shared.Lemma:Algebra.fact";
    let receipt = library_use(output, &built.libraries, &imported, Some(&built.modules)).unwrap();
    assert_eq!(receipt.declarations[0].library, "transitive");
    assert_eq!(
        receipt
            .libraries
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["direct", "transitive"]
    );
    assert_eq!(
        receipt.libraries[1].url.as_deref(),
        Some("https://example.org/transitive")
    );
    assert!(
        library_use(
            &output.replace("Shared.Lemma:", "Shared.Unknown:"),
            &built.libraries,
            &imported,
            Some(&built.modules)
        )
        .is_err()
    );
}

#[test]
fn library_use_reports_declared_libraries_with_explicit_totals() {
    let libraries = vec![
        Library {
            name: "demo".into(),
            revision: "0123456789abcdef0123456789abcdef01234567".into(),
            roots: vec!["Demo".into()],
            url: Some("https://example.org/demo".into()),
        },
        Library {
            name: "unused".into(),
            revision: "89abcdef0123456789abcdef0123456789abcdef".into(),
            roots: vec!["Unused".into()],
            url: None,
        },
    ];
    let imported = BTreeSet::from(["demo".to_string()]);
    let text = "Check.lean:9:0: info: MATHESIS_LIBRARY_USE_TOTAL:3:true\n\
                Check.lean:9:0: info: MATHESIS_LIBRARY_USE:Demo.Basic:Demo.fact\n\
                Check.lean:9:0: info: MATHESIS_LIBRARY_USE:Demo.Basic:Demo.fact\n\
                Check.lean:9:0: info: MATHESIS_LIBRARY_USE:Demo.Basic:Demo.«odd name»\n\
                Check.lean:9:0: info: MATHESIS_LIBRARY_USE:Demo.Algebra:Demo.φ_lemma\n";
    let report = library_use(text, &libraries, &imported, None).unwrap();
    assert_eq!(
        report.libraries,
        vec![LibraryPin {
            name: "demo".into(),
            revision: libraries[0].revision.clone(),
            url: Some("https://example.org/demo".into()),
        }]
    );
    assert_eq!(
        report
            .declarations
            .iter()
            .map(|d| (d.library.as_str(), d.module.as_str(), d.name.as_str()))
            .collect::<Vec<_>>(),
        vec![
            ("demo", "Demo.Algebra", "Demo.φ_lemma"),
            ("demo", "Demo.Basic", "Demo.fact"),
        ]
    );
    // The unprintable name stays counted.
    assert_eq!((report.total, report.complete), (3, true));
    let stopped = library_use(
        "info: MATHESIS_LIBRARY_USE_TOTAL:0:false\n",
        &libraries,
        &imported,
        None,
    )
    .unwrap();
    assert_eq!((stopped.total, stopped.complete), (0, false));
    assert!(stopped.declarations.is_empty());
    for bad in [
        "no report at all",
        "info: MATHESIS_LIBRARY_USE_TOTAL:many:true\n",
        "info: MATHESIS_LIBRARY_USE_TOTAL:1:true\ninfo: MATHESIS_LIBRARY_USE:Other.Basic:Other.fact\n",
        "info: MATHESIS_LIBRARY_USE_TOTAL:0:true\ninfo: MATHESIS_LIBRARY_USE:Demo.Basic:Demo.fact\n",
    ] {
        assert!(
            library_use(bad, &libraries, &imported, None).is_err(),
            "{bad}"
        );
    }
}

#[cfg(unix)]
#[tokio::test]
async fn fake_pipeline_admits_only_modules_built_by_the_declaring_library() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let workspace = dir.path().join("workspace");
    let built =
        |package: &str| workspace.join(format!(".lake/packages/{package}/.lake/build/lib/lean"));
    std::fs::create_dir_all(built("demo").join("Demo")).unwrap();
    std::fs::create_dir_all(built("other").join("Demo")).unwrap();
    std::fs::write(built("demo").join("Demo/Basic.olean"), "").unwrap();
    // Another package ships a module below the library's root.
    std::fs::write(built("other").join("Demo/Planted.olean"), "").unwrap();
    library_workspace(
        &workspace,
        r#"{"libraries":[{"package":"demo","roots":["Demo"]}]}"#,
        serde_json::json!([
            {"name": "mathlib", "rev": "0123456789"},
            {"name": "demo", "rev": "0123456789abcdef0123456789abcdef01234567"}
        ]),
    );
    std::fs::write(workspace.join("lean-toolchain"), "fake").unwrap();
    let binary = dir.path().join("fake-lean");
    std::fs::write(
        &binary,
        r##"#!/usr/bin/python3
import sys
name = sys.argv[-1]
if name == 'Check.lean':
    text = open(name).read()
    print("'wishpool_solution' depends on axioms: [propext]")
    if 'libraryRoots' in text:
        assert 'let libraryRoots : List Lean.Name := [`Demo]' in text
        assert 'let localModules : List Lean.Name := [`Solution, `Target, `Helper]' in text
        print('Check.lean:5:0: info: MATHESIS_LIBRARY_USE_TOTAL:1:true')
        print('Check.lean:5:0: info: MATHESIS_LIBRARY_USE:Demo.Basic:Demo.fact')
output = sys.argv[sys.argv.index('-o')+1]
open(output, 'w').close()
"##,
    )
    .unwrap();
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
    let checker = Checker {
        workspace: workspace.clone(),
        scratch: dir.path().into(),
        timeout: Duration::from_secs(5),
    };
    let target = "import Mathlib\ndef wishpool_target_prop : Prop := True\n".to_string();
    let request = |solution: &str, helper: &str| Request {
        required_declaration: None,
        inspect_constants: vec![],
        modules: BTreeMap::from([("Helper".to_string(), helper.to_string())]),
        target_digest: digest(&target),
        target: target.clone(),
        toolchain: "fake".into(),
        solution: solution.into(),
    };
    let plain_helper = "import Mathlib\ntheorem helper : True := True.intro";
    let bound = "import Target\nimport Helper\nimport Demo.Basic\ntheorem wishpool_solution : wishpool_target_prop := Demo.fact";
    let checked = checker
        .check_using(&request(bound, plain_helper), Some(&binary), false)
        .await
        .unwrap();
    let report = checked.4.expect("an imported library is reported");
    assert_eq!(report.libraries[0].name, "demo");
    assert_eq!(report.declarations[0].name, "Demo.fact");
    assert_eq!((report.total, report.complete), (1, true));
    // A library reached through a supporting module is reported as well.
    let through_helper =
        "import Target\nimport Helper\ntheorem wishpool_solution : wishpool_target_prop := helper";
    let checked = checker
        .check_using(
            &request(
                through_helper,
                "import Demo.Basic\ntheorem helper : True := True.intro",
            ),
            Some(&binary),
            false,
        )
        .await
        .unwrap();
    assert!(checked.4.is_some());
    // No library import: the receipt keeps its historical shape.
    let checked = checker
        .check_using(&request(through_helper, plain_helper), Some(&binary), false)
        .await
        .unwrap();
    assert_eq!(checked.4, None);
    for missing in ["Demo.Absent", "Demo.Planted"] {
        let solution = bound.replace("Demo.Basic", missing);
        let error = checker
            .check_using(&request(&solution, plain_helper), Some(&binary), false)
            .await
            .unwrap_err();
        assert_eq!(error, format!("missing prepared dependency: {missing}"));
    }
}

#[tokio::test]
#[ignore = "requires WISHPOOL_TEST_LEAN_WORKSPACE with pinned Lean and built Mathlib"]
async fn real_lean_library_binding_reports_the_library_declaration_and_ignores_mimicry() {
    let prepared = PathBuf::from(
        std::env::var("WISHPOOL_TEST_LEAN_WORKSPACE")
            .expect("real Lean tests require WISHPOOL_TEST_LEAN_WORKSPACE"),
    );
    let dir = tempfile::tempdir().unwrap();
    // A fresh workspace: the prepared packages by reference plus one small library
    // compiled here with the pinned Lean binary.
    let workspace = dir.path().join("workspace");
    std::fs::create_dir_all(workspace.join(".lake/packages")).unwrap();
    for entry in std::fs::read_dir(prepared.join(".lake/packages")).unwrap() {
        let entry = entry.unwrap();
        std::os::unix::fs::symlink(
            entry.path(),
            workspace.join(".lake/packages").join(entry.file_name()),
        )
        .unwrap();
    }
    let toolchain = std::fs::read_to_string(prepared.join("lean-toolchain")).unwrap();
    std::fs::write(workspace.join("lean-toolchain"), &toolchain).unwrap();
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(prepared.join("lake-manifest.json")).unwrap())
            .unwrap();
    let revision = "0123456789abcdef0123456789abcdef01234567";
    manifest["packages"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({"name": "demo", "rev": revision}));
    std::fs::write(workspace.join("lake-manifest.json"), manifest.to_string()).unwrap();
    std::fs::write(
        workspace.join(LIBRARIES_FILE),
        r#"{"libraries":[{"package":"demo","roots":["Demo"]}]}"#,
    )
    .unwrap();
    let built = workspace.join(".lake/packages/demo/.lake/build/lib/lean/Demo");
    std::fs::create_dir_all(&built).unwrap();
    let source = dir.path().join("Basic.lean");
    std::fs::write(
        &source,
        "theorem Demo.two_add_two : (2 : Nat) + 2 = 4 := rfl\n",
    )
    .unwrap();
    let lean = PathBuf::from(std::env::var_os("HOME").unwrap())
        .join(".elan/toolchains")
        .join(toolchain.trim().replace('/', "--").replace(':', "---"))
        .join("bin/lean");
    // Lean accepts an input file only below its working directory.
    let compiled = std::process::Command::new(&lean)
        .current_dir(dir.path())
        .arg("-o")
        .arg(built.join("Basic.olean"))
        .arg("Basic.lean")
        .output()
        .unwrap();
    assert!(compiled.status.success(), "{compiled:?}");
    assert!(workspace_ready(&workspace).is_ok());
    let checker = Checker {
        workspace,
        scratch: dir.path().join("scratch"),
        timeout: Duration::from_secs(900),
    };
    let target =
        "import Mathlib\ndef wishpool_target_prop : Prop := (2 : Nat) + 2 = 4\n".to_string();
    let request = |solution: &str, modules: BTreeMap<String, String>| Request {
        required_declaration: None,
        inspect_constants: vec![],
        modules,
        target_digest: digest(&target),
        target: target.clone(),
        toolchain: toolchain.trim().to_owned(),
        solution: solution.into(),
    };
    let bound = checker
        .verify(&request(
            "import Target\nimport Demo.Basic\ntheorem wishpool_solution : wishpool_target_prop := Demo.two_add_two\n",
            BTreeMap::new(),
        ))
        .await;
    assert_eq!(bound.verdict, Verdict::Proved, "{}", bound.reason);
    let report = bound.library_use.expect("the library binding is reported");
    assert_eq!(
        report.libraries,
        vec![LibraryPin {
            name: "demo".into(),
            revision: revision.into(),
            url: None,
        }]
    );
    assert_eq!(
        report.declarations,
        vec![LibraryDeclaration {
            library: "demo".into(),
            module: "Demo.Basic".into(),
            name: "Demo.two_add_two".into(),
        }]
    );
    assert_eq!((report.total, report.complete), (1, true));
    // A local declaration carrying a library-looking name proves the target
    // without the library; the receipt reports no library at all.
    let mimic = checker
        .verify(&request(
            "import Target\nimport Helper\ntheorem wishpool_solution : wishpool_target_prop := Demo.two_add_two\n",
            BTreeMap::from([(
                "Helper".to_string(),
                "import Mathlib\ntheorem Demo.two_add_two : (2 : Nat) + 2 = 4 := rfl\n".to_string(),
            )]),
        ))
        .await;
    assert_eq!(mimic.verdict, Verdict::Proved, "{}", mimic.reason);
    assert_eq!(mimic.library_use, None);
    // Importing the library while proving with a local copy lists nothing from it.
    let unused = checker
        .verify(&request(
            "import Target\nimport Demo.Basic\ntheorem wishpool_solution : wishpool_target_prop := rfl\n",
            BTreeMap::new(),
        ))
        .await;
    assert_eq!(unused.verdict, Verdict::Proved, "{}", unused.reason);
    let report = unused.library_use.expect("the import itself is reported");
    assert_eq!(report.libraries.len(), 1);
    assert!(report.declarations.is_empty());
    assert_eq!((report.total, report.complete), (0, true));
}
/// The prepared workspace's own library, as opposed to the small library the test
/// above compiles for itself. Whoever prepares a workspace with libraries supplies
/// one proof of a Mathlib-only target that needs a library declaration; a workspace
/// that declares a library without that input fails here.
#[tokio::test]
#[ignore = "requires WISHPOOL_TEST_LEAN_WORKSPACE with pinned Lean and built Mathlib"]
async fn real_lean_prepared_library_proves_a_mathlib_only_target() {
    let workspace = PathBuf::from(
        std::env::var("WISHPOOL_TEST_LEAN_WORKSPACE")
            .expect("real Lean tests require WISHPOOL_TEST_LEAN_WORKSPACE"),
    );
    let declared = libraries(&workspace).unwrap();
    let Some(path) = std::env::var_os("WISHPOOL_TEST_LIBRARY_PROOF") else {
        assert!(
            declared.is_empty(),
            "a workspace with prepared libraries requires WISHPOOL_TEST_LIBRARY_PROOF"
        );
        return;
    };
    let proof: serde_json::Value =
        serde_json::from_slice(&std::fs::read(path).expect("the library proof is readable"))
            .expect("the library proof is JSON");
    let text = |key: &str| {
        proof[key]
            .as_str()
            .unwrap_or_else(|| panic!("the library proof lacks {key}"))
            .to_owned()
    };
    let library = declared
        .iter()
        .find(|library| library.name == text("library"))
        .expect("the prepared workspace declares the library of the proof");
    workspace_ready(&workspace).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let toolchain = std::fs::read_to_string(workspace.join("lean-toolchain"))
        .unwrap()
        .trim()
        .to_owned();
    let checker = Checker {
        workspace,
        scratch: dir.path().into(),
        timeout: Duration::from_secs(900),
    };
    let target = text("target");
    let receipt = checker
        .verify(&Request {
            required_declaration: None,
            inspect_constants: vec![],
            modules: Default::default(),
            target_digest: digest(&target),
            target,
            toolchain,
            solution: text("solution"),
        })
        .await;
    assert_eq!(receipt.verdict, Verdict::Proved, "{}", receipt.reason);
    let report = receipt.library_use.expect("the library use is reported");
    assert_eq!(
        report.libraries,
        vec![LibraryPin {
            name: library.name.clone(),
            revision: library.revision.clone(),
            url: library.url.clone(),
        }]
    );
    let expected = LibraryDeclaration {
        library: library.name.clone(),
        module: text("module"),
        name: text("declaration"),
    };
    assert!(
        report.declarations.contains(&expected),
        "{:?}",
        report.declarations
    );
    assert!(report.complete);
}
