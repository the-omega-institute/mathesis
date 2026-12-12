//! The paper harness's opt-in fixed answer specification.
use crate::{valid_declaration_name, validate_target, validate_target_source};
use std::collections::BTreeSet;

const DIRECTIVE: &str = "-- mathesis-named-answer-v1:";
pub const CHECKED_THEOREM: &str = "wishpool_checked_answer";
pub const CHECKED_TYPE: &str = "_root_.Exists (fun answer : _root_.wishpool_answer_type => _root_.wishpool_answer_spec answer)";

pub struct NamedAnswer<'a> {
    forbidden: BTreeSet<&'a str>,
}

impl<'a> NamedAnswer<'a> {
    /// The mode and its policy are part of the protected Target.lean bytes.
    /// Ordinary proposition sources use their existing preflight.
    pub fn from_target(text: &'a str) -> Result<Option<Self>, String> {
        let Some(names) = text.lines().nth(1).and_then(|l| l.strip_prefix(DIRECTIVE)) else {
            validate_target(text)?;
            return Ok(None);
        };
        validate_target_source(text, &["Mathlib"])?;
        for declaration in ["wishpool_answer_type", "wishpool_answer_spec"] {
            if text.matches(&format!("def {declaration} :")).count() != 1 {
                return Err(format!("declare exactly one def {declaration}"));
            }
        }
        if text.contains("wishpool_target_prop") {
            return Err("a named-answer target must use the fixed answer specification".into());
        }
        let mut forbidden = BTreeSet::new();
        if !names.trim().is_empty() {
            for name in names.split(',').map(str::trim) {
                if !valid_declaration_name(name) || !forbidden.insert(name) || forbidden.len() > 32
                {
                    return Err("list at most 32 distinct qualified Lean declaration names".into());
                }
            }
        }
        Ok(Some(Self { forbidden }))
    }

    fn forbidden_names(&self) -> String {
        self.forbidden
            .iter()
            .map(|name| {
                name.split('.')
                    .fold("_root_.Lean.Name.anonymous".to_owned(), |parent, part| {
                        format!("(_root_.Lean.Name.str {parent} \"{part}\")")
                    })
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Used when elaborating the protected target and building the challenge.
    pub fn target_guard(&self) -> String {
        TARGET_GUARD.replace("FORBIDDEN_NAMES", &self.forbidden_names())
    }

    /// A fresh trusted module sees the real answer and proof as imports.
    /// The witness sent to Comparator is constructed here, never supplied as
    /// an existential by the contributor.
    pub fn solution_check(&self) -> String {
        let guard = SOLUTION_GUARD.replace("FORBIDDEN_NAMES", &self.forbidden_names());
        format!(
            "import Lean\nimport Solution\n{guard}\ntheorem {CHECKED_THEOREM} : {CHECKED_TYPE} :=\n  \
             _root_.Exists.intro _root_.wishpool_answer _root_.wishpool_solution\n"
        )
    }
}

const TARGET_GUARD: &str = r#"
run_cmd _root_.Lean.Elab.Command.liftTermElabM do
  let env ← _root_.Lean.MonadEnv.getEnv
  let _root_.Option.some target := _root_.Lean.Environment.getModuleIdx? env `Target
    | _root_.Lean.throwError "missing imported Target module"
  let answerType ← _root_.Lean.getConstInfo `wishpool_answer_type
  let spec ← _root_.Lean.getConstInfo `wishpool_answer_spec
  for info in [answerType, spec] do
    let _root_.Lean.ConstantInfo.defnInfo _ := info
      | _root_.Lean.throwError "answer type and specification must be definitions"
    let owner := _root_.Lean.Environment.getModuleIdxFor? env (_root_.Lean.ConstantInfo.name info)
    let inTarget := _root_.Option.any
      (fun idx => _root_.Nat.beq (_root_.Lean.ModuleIdx.toNat idx) (_root_.Lean.ModuleIdx.toNat target))
      owner
    unless inTarget && _root_.List.isEmpty (_root_.Lean.ConstantInfo.levelParams info) do
      _root_.Lean.throwError "answer type and specification must be monomorphic definitions in Target"
  let _root_.Lean.Expr.sort (_root_.Lean.Level.succ _) := _root_.Lean.ConstantInfo.type answerType
    | _root_.Lean.throwError "wishpool_answer_type must be a closed Type"
  let _root_.Lean.Expr.forallE _ domain result _root_.Lean.BinderInfo.default :=
      _root_.Lean.ConstantInfo.type spec
    | _root_.Lean.throwError "wishpool_answer_spec must have type wishpool_answer_type → Prop"
  let _root_.Lean.Expr.sort _root_.Lean.Level.zero := result
    | _root_.Lean.throwError "wishpool_answer_spec must have type wishpool_answer_type → Prop"
  unless (← _root_.Lean.Meta.isDefEq domain (_root_.Lean.mkConst `wishpool_answer_type)) do
    _root_.Lean.throwError "wishpool_answer_spec must have type wishpool_answer_type → Prop"
  for name in ([FORBIDDEN_NAMES] : _root_.List _root_.Lean.Name) do
    unless _root_.Option.isSome (_root_.Lean.Environment.find? env name) do
      _root_.Lean.throwError m!"unknown forbidden answer dependency {name}"
"#;

const SOLUTION_GUARD: &str = r#"
run_cmd _root_.Lean.Elab.Command.liftTermElabM do
  let env ← _root_.Lean.MonadEnv.getEnv
  let _root_.Option.some solution := _root_.Lean.Environment.getModuleIdx? env `Solution
    | _root_.Lean.throwError "missing imported Solution module"
  let answer ← _root_.Lean.getConstInfo `wishpool_answer
  let proof ← _root_.Lean.getConstInfo `wishpool_solution
  for info in [answer, proof] do
    let owner := _root_.Lean.Environment.getModuleIdxFor? env (_root_.Lean.ConstantInfo.name info)
    let inSolution := _root_.Option.any
      (fun idx => _root_.Nat.beq (_root_.Lean.ModuleIdx.toNat idx) (_root_.Lean.ModuleIdx.toNat solution))
      owner
    unless inSolution && _root_.List.isEmpty (_root_.Lean.ConstantInfo.levelParams info) do
      _root_.Lean.throwError "answer and correctness theorem must be monomorphic declarations in Solution"
  let _root_.Lean.ConstantInfo.defnInfo _ := answer
    | _root_.Lean.throwError "wishpool_answer must be a definition"
  unless _root_.Lean.ConstantInfo.isTheorem proof do
    _root_.Lean.throwError "wishpool_solution must be a theorem"
  unless (← _root_.Lean.Meta.withTransparency _root_.Lean.Meta.TransparencyMode.all <|
      _root_.Lean.Meta.isDefEq (_root_.Lean.ConstantInfo.type answer) (_root_.Lean.mkConst `wishpool_answer_type)) do
    _root_.Lean.throwError "wishpool_answer has the wrong type"
  let expected := _root_.Lean.mkApp (_root_.Lean.mkConst `wishpool_answer_spec) (_root_.Lean.mkConst `wishpool_answer)
  unless (← _root_.Lean.Meta.withTransparency _root_.Lean.Meta.TransparencyMode.all <|
      _root_.Lean.Meta.isDefEq (_root_.Lean.ConstantInfo.type proof) expected) do
    _root_.Lean.throwError "wishpool_solution must prove the fixed specification of wishpool_answer"
  let names : _root_.List _root_.Lean.Name := [FORBIDDEN_NAMES]
  unless _root_.List.isEmpty names do
    let forbidden := _root_.Lean.NameSet.ofList names
    let mut pending := [`wishpool_answer]
    let mut seen := _root_.Lean.NameSet.empty
    let mut fuel : _root_.Nat := 50000
    while _root_.Bool.true do
      let _root_.List.cons name rest := pending | break
      if _root_.Nat.beq fuel 0 then _root_.Lean.throwError "answer dependency inspection limit exceeded"
      fuel := _root_.Nat.pred fuel
      pending := rest
      if _root_.Lean.NameSet.contains seen name then continue
      if _root_.Lean.NameSet.contains forbidden name then
        _root_.Lean.throwError m!"forbidden answer dependency {name}"
      seen := _root_.Lean.NameSet.insert seen name
      let info ← _root_.Lean.getConstInfo name
      -- The core helper visits inductive constructor names and recursor families.
      for dependency in _root_.Lean.ConstantInfo.getUsedConstantsAsSet info do
        pending := dependency :: pending
      -- Also follow the constructor's owner and the recursor's actual reductions.
      match info with
      | _root_.Lean.ConstantInfo.ctorInfo ctor =>
        pending := _root_.Lean.ConstructorVal.induct ctor :: pending
      | _root_.Lean.ConstantInfo.recInfo recursor =>
        for rule in _root_.Lean.RecursorVal.rules recursor do
          let rhs := _root_.Lean.RecursorRule.rhs rule
          pending := _root_.Lean.RecursorRule.ctor rule ::
            (_root_.Array.toList (_root_.Lean.Expr.getUsedConstants rhs) ++ pending)
      | _ => pure ()
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_guards_bind_checker_names_to_the_root() {
        let target = concat!(
            "import Mathlib\n",
            "-- mathesis-named-answer-v1: Fixture.original\n",
            "def wishpool_answer_type : Type := Nat\n",
            "def wishpool_answer_spec : wishpool_answer_type → Prop := fun n => n = 0\n",
        );
        let named = NamedAnswer::from_target(target).unwrap().unwrap();
        let target_guard = named.target_guard();
        let solution_check = named.solution_check();
        for source in [&target_guard, &solution_check] {
            assert!(source.contains(concat!(
                "(_root_.Lean.Name.str (_root_.Lean.Name.str ",
                "_root_.Lean.Name.anonymous \"Fixture\") \"original\")",
            )));
            assert!(source.contains("run_cmd _root_.Lean.Elab.Command.liftTermElabM"));
            assert!(source.contains("let env ← _root_.Lean.MonadEnv.getEnv\n"));
            assert!(source.contains("_root_.Lean.Environment.getModuleIdxFor?"));
            assert!(source.contains("_root_.Lean.getConstInfo"));
            assert!(source.contains("_root_.Lean.Meta.isDefEq"));
            assert!(!source.contains("open Lean"));
        }
        assert!(solution_check.starts_with("import Lean\nimport Solution\n"));
        assert!(solution_check.contains("_root_.Lean.ConstantInfo.getUsedConstantsAsSet info"));
        assert!(solution_check.contains("_root_.Lean.ConstructorVal.induct ctor"));
        assert!(solution_check.contains("_root_.Lean.RecursorRule.rhs rule"));
        assert!(solution_check.contains("_root_.Lean.RecursorRule.ctor rule"));
        assert!(solution_check.contains("let mut fuel : _root_.Nat := 50000"));
        assert!(solution_check.contains("_root_.Exists (fun answer"));
        assert!(
            solution_check
                .contains("_root_.Exists.intro _root_.wishpool_answer _root_.wishpool_solution")
        );
    }
}
