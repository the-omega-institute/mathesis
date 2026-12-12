//! The paper harness's opt-in fixed answer specification.
use crate::{valid_declaration_name, validate_target, validate_target_source};
use std::collections::BTreeSet;

const DIRECTIVE: &str = "-- mathesis-named-answer-v1:";
pub const CHECKED_THEOREM: &str = "wishpool_checked_answer";
pub const CHECKED_TYPE: &str =
    "∃ answer : _root_.wishpool_answer_type, _root_.wishpool_answer_spec answer";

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
                    .fold("Name.anonymous".to_owned(), |parent, part| {
                        format!("(Name.str {parent} \"{part}\")")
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
             Exists.intro _root_.wishpool_answer _root_.wishpool_solution\n"
        )
    }
}

const TARGET_GUARD: &str = r#"
open Lean Meta Elab Command in
run_cmd liftTermElabM do
  let env ← getEnv
  let target := env.getModuleIdx? `Target
  let answerType ← getConstInfo `wishpool_answer_type
  let spec ← getConstInfo `wishpool_answer_spec
  for info in [answerType, spec] do
    let .defnInfo _ := info | throwError "answer type and specification must be definitions"
    unless target.isSome && env.getModuleIdxFor? info.name == target && info.levelParams.isEmpty do
      throwError "answer type and specification must be monomorphic definitions in Target"
  let .sort (.succ _) := answerType.type
    | throwError "wishpool_answer_type must be a closed Type"
  let .forallE _ domain result .default := spec.type
    | throwError "wishpool_answer_spec must have type wishpool_answer_type → Prop"
  unless result == mkSort Level.zero && (← isDefEq domain (mkConst answerType.name)) do
    throwError "wishpool_answer_spec must have type wishpool_answer_type → Prop"
  for name in ([FORBIDDEN_NAMES] : List Name) do
    unless (env.find? name).isSome do
      throwError "unknown forbidden answer dependency {name}"
"#;

const SOLUTION_GUARD: &str = r#"
open Lean Meta Elab Command in
run_cmd liftTermElabM do
  let env ← getEnv
  let solution := env.getModuleIdx? `Solution
  let answer ← getConstInfo `wishpool_answer
  let proof ← getConstInfo `wishpool_solution
  for info in [answer, proof] do
    unless solution.isSome && env.getModuleIdxFor? info.name == solution && info.levelParams.isEmpty do
      throwError "answer and correctness theorem must be monomorphic declarations in Solution"
  let .defnInfo _ := answer | throwError "wishpool_answer must be a definition"
  unless proof.isTheorem do
    throwError "wishpool_solution must be a theorem"
  unless (← withTransparency .all <| isDefEq answer.type (mkConst `wishpool_answer_type)) do
    throwError "wishpool_answer has the wrong type"
  let expected := mkApp (mkConst `wishpool_answer_spec) (mkConst answer.name)
  unless (← withTransparency .all <| isDefEq proof.type expected) do
    throwError "wishpool_solution must prove the fixed specification of wishpool_answer"
  let forbidden : List Name := [FORBIDDEN_NAMES]
  unless forbidden.isEmpty do
    let mut pending := [answer.name]
    let mut seen : Std.HashSet Name := {}
    let mut fuel : Nat := 50000
    while !pending.isEmpty do
      if fuel == 0 then throwError "answer dependency inspection limit exceeded"
      fuel := fuel - 1
      let name := pending.head!
      pending := pending.tail!
      if seen.contains name then continue
      if forbidden.contains name then
        throwError "forbidden answer dependency {name}"
      seen := seen.insert name
      let info ← getConstInfo name
      pending := info.type.getUsedConstants.toList ++ pending
      if let some value := info.value? (allowOpaque := true) then
        pending := value.getUsedConstants.toList ++ pending
"#;
