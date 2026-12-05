import Lean
import Target

open Lean Meta Elab Command

namespace Mathesis.Formula

private abbrev RenderM := OptionT MetaM

private abbrev Variables := Array (FVarId × String)

private def binderLabel (name : Name) (boundNames : Variables) : String :=
  let label := name.toString
  match label.toList with
  | [letter] =>
    if letter.toNat < 128 && letter.isAlpha && !boundNames.any (·.2 == label) then label
    else "x_{" ++ toString (boundNames.size + 1) ++ "}"
  | _ => "x_{" ++ toString (boundNames.size + 1) ++ "}"

private def grouped (outer binding : Nat) (text : String) : String :=
  if binding < outer then "\\left(" ++ text ++ "\\right)" else text

private def natType : Expr := mkConst `Nat

private def natOperation (name : Name) (left right : Expr) : Expr :=
  mkApp2 (mkConst name) left right

private def naturalNumeral (expr : Expr) : RenderM Nat := do
  let expr := expr.consumeMData
  if let .lit (.natVal value) := expr then
    return value
  let .const `OfNat.ofNat _ := expr.getAppFn | failure
  let #[type, .lit (.natVal value), _] := expr.getAppArgs | failure
  guard (type == natType)
  guard (← liftM (isDefEq expr (mkNatLit value)))
  return value

-- Match the same elaborated subject throughout a pure disjunction of natural-number equalities.
private def naturalMembership (fuel : Nat) (expr : Expr) : RenderM (Expr × Array Nat) :=
  collect fuel none #[] expr
where
  collect (fuel : Nat) (subject : Option Expr) (values : Array Nat)
      (expr : Expr) : RenderM (Expr × Array Nat) := do
    let fuel + 1 := fuel | failure
    let expr := expr.consumeMData
    match expr.getAppFn, expr.getAppArgs with
    | .const `Or _, #[left, right] =>
      let (subject, values) ← collect fuel subject values left
      collect fuel (some subject) values right
    | .const `Eq _, #[type, left, right] =>
      guard (type == natType)
      let left := left.consumeMData
      let right := right.consumeMData
      match subject with
      | none =>
        (do pure (left, values.push (← naturalNumeral right))) <|>
          (do pure (right, values.push (← naturalNumeral left)))
      | some subject =>
        if left == subject then
          pure (subject, values.push (← naturalNumeral right))
        else
          guard (right == subject)
          pure (subject, values.push (← naturalNumeral left))
    | _, _ => failure

private def arrow? (expr : Expr) : MetaM (Option (Expr × Expr)) := do
  let .forallE _ premise result _ := expr.consumeMData | return none
  if result.hasLooseBVars || !(← isProp premise) then return none
  return some (premise, result)

private def splitImplications (fuel : Nat) (result : Expr) (premises : Array Expr) :
    MetaM (Array Expr × Expr) := do
  let fuel + 1 := fuel | return (premises, result)
  let some (premise, rest) ← arrow? result | return (premises, result)
  splitImplications fuel rest (premises.push premise)

private def positiveBound? (body bound : Expr) : MetaM (Option Expr) := do
  let some (premise, result) ← arrow? body | return none
  let .const `LT.lt _ := premise.getAppFn | return none
  let #[type, _, lower, upper] := premise.getAppArgs | return none
  if type != natType || upper != bound then return none
  if !(← isDefEq lower (mkNatLit 0)) then return none
  if ← isDefEq premise (natOperation `Nat.lt lower bound) then return some result
  return none

-- Every renderer descent consumes fuel, including unfolding target-owned helpers.
-- Reject overloaded operations whose instances change the natural-number interpretation.
private def render (fuel outer : Nat) (boundNames : Variables) (expr : Expr)
    (layout := false) : RenderM String := do
  let fuel + 1 := fuel | failure
  let recur := fun binding => render fuel binding boundNames
  let binary := fun binding token left right => do
    let left ← recur (binding + 1) left
    let right ← recur (binding + 1) right
    let joiner := if layout && binding < 50 && left.length + right.length > 86 then
      "\n" ++ token.trimAscii.toString ++ " "
    else token
    pure (grouped outer binding (left ++ joiner ++ right))
  let expr := expr.consumeMData
  match expr with
  | .fvar id =>
    let some (_, label) := boundNames.find? (·.1 == id) | failure
    pure label
  | .lit (.natVal value) => pure (toString value)
  | .forallE name domain body binderInfo =>
    if let some (premise, result) ← liftM (arrow? expr) then
      let (premises, result) ← liftM (splitImplications fuel result #[premise])
      let binding := if premises.size == 1 then 21 else 41
      let premises ← premises.mapM (recur binding)
      let result ← render fuel 21 boundNames result layout
      let joiner := if result.contains '\n' then " \\Rightarrow\n" else " \\Rightarrow "
      pure (grouped outer 20 (String.intercalate " \\land " premises.toList ++ joiner ++ result))
    else
      guard (binderInfo.isExplicit && domain == natType)
      let label := binderLabel name boundNames
      withLocalDecl name binderInfo domain fun bound => do
        let body := body.instantiate1 bound
        let positive ← liftM (positiveBound? body bound)
        let set := if positive.isSome then "\\mathbb{N}_{>0}" else "\\mathbb{N}"
        let body ← render fuel 0 (boundNames.push (bound.fvarId!, label)) (positive.getD body) layout
        let joiner := if body.contains '\n' then ",\n" else ",\\ "
        pure (grouped outer 10 ("\\forall " ++ label ++ "\\in" ++ set ++ joiner ++ body))
  | _ =>
    let .const name _ := expr.getAppFn | failure
    match name, expr.getAppArgs with
    | `True, #[] => pure "\\top"
    | `False, #[] => pure "\\bot"
    | `Not, #[arg] =>
      let arg ← render fuel 70 boundNames arg layout
      pure (grouped outer 70 ("\\neg " ++ arg))
    | `Iff, #[left, right] => binary 15 " \\Leftrightarrow " left right
    | `And, #[left, right] => binary 40 " \\land " left right
    | `Or, #[left, right] =>
      if let some (subject, values) ← liftM (naturalMembership fuel expr).run then
        let subject ← recur 51 subject
        let elements := String.intercalate ", " (values.toList.map toString)
        pure (grouped outer 50 (subject ++ " \\in \\{" ++ elements ++ "\\}"))
      else
        binary 30 " \\lor " left right
    | `Eq, #[type, left, right] =>
      guard (type == natType)
      binary 50 " = " left right
    | `LT.lt, #[type, _, left, right] =>
      guard (type == natType)
      guard (← liftM (isDefEq expr (natOperation `Nat.lt left right)))
      binary 50 " < " left right
    | `LE.le, #[type, _, left, right] =>
      guard (type == natType)
      guard (← liftM (isDefEq expr (natOperation `Nat.le left right)))
      binary 50 " \\le " left right
    | `Dvd.dvd, #[type, _, left, right] =>
      guard (type == natType)
      guard (← liftM (isDefEq expr (mkApp4 (mkConst `Dvd.dvd [.zero]) natType
        (mkConst `Nat.instDvd) left right)))
      binary 50 " \\mid " left right
    | `HAdd.hAdd, #[leftType, rightType, resultType, _, left, right] =>
      guard (leftType == natType && rightType == natType && resultType == natType)
      guard (← liftM (isDefEq expr (natOperation `Nat.add left right)))
      binary 60 " + " left right
    | `HMod.hMod, #[leftType, rightType, resultType, _, left, right] =>
      guard (leftType == natType && rightType == natType && resultType == natType)
      guard ((← naturalNumeral right) > 0)
      guard (← liftM (isDefEq expr (natOperation `Nat.mod left right)))
      binary 60 " \\bmod " left right
    | `HPow.hPow, #[leftType, rightType, resultType, _, left, right] =>
      guard (leftType == natType && rightType == natType && resultType == natType)
      guard (← liftM (isDefEq expr (natOperation `Nat.pow left right)))
      let left ← recur 81 left
      let right ← recur 0 right
      pure (grouped outer 80 (left ++ "^{" ++ right ++ "}"))
    | `OfNat.ofNat, _ => pure (toString (← naturalNumeral expr))
    | `Nat.Prime, #[arg] =>
      let arg ← recur 0 arg
      pure ("\\operatorname{Prime}\\left(" ++ arg ++ "\\right)")
    | _, _ =>
      let env ← liftM (getEnv : MetaM Environment)
      let some targetModule := env.getModuleIdx? `Target | failure
      guard (env.getModuleIdxFor? name == some targetModule)
      let some unfolded ← liftM (unfoldDefinition? expr (ignoreTransparency := true)) | failure
      render fuel outer boundNames unfolded layout

run_cmd liftTermElabM do
  let info ← getConstInfo `wishpool_target_prop
  let some proposition := info.value? | throwError "missing target proposition"
  let latex ← (render 128 0 #[] proposition (layout := true)).run
  IO.FS.writeFile "formula.txt" (latex.getD "")

end Mathesis.Formula
