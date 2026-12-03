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

-- Every renderer descent consumes fuel, including unfolding target-owned helpers.
-- Reject overloaded operations whose instances change the natural-number interpretation.
private def render (fuel outer : Nat) (boundNames : Variables) (expr : Expr) : RenderM String := do
  let fuel + 1 := fuel | failure
  let recur := fun binding => render fuel binding boundNames
  let binary := fun binding token left right => do
    let left ← recur (binding + 1) left
    let right ← recur (binding + 1) right
    pure (grouped outer binding (left ++ token ++ right))
  let expr := expr.consumeMData
  match expr with
  | .fvar id =>
    let some (_, label) := boundNames.find? (·.1 == id) | failure
    pure label
  | .lit (.natVal value) => pure (toString value)
  | .forallE name domain body binderInfo =>
    if !body.hasLooseBVars && (← liftM (isProp domain)) then
      binary 20 " \\Rightarrow " domain body
    else
      guard (binderInfo.isExplicit && domain == natType)
      let label := binderLabel name boundNames
      let body ← withLocalDecl name binderInfo domain fun bound =>
        render fuel 0 (boundNames.push (bound.fvarId!, label)) (body.instantiate1 bound)
      pure (grouped outer 10 ("\\forall " ++ label ++ "\\in\\mathbb{N},\\ " ++ body))
  | _ =>
    let .const name _ := expr.getAppFn | failure
    match name, expr.getAppArgs with
    | `True, #[] => pure "\\top"
    | `False, #[] => pure "\\bot"
    | `Not, #[arg] =>
      let arg ← recur 70 arg
      pure (grouped outer 70 ("\\neg " ++ arg))
    | `Iff, #[left, right] => binary 15 " \\Leftrightarrow " left right
    | `And, #[left, right] => binary 40 " \\land " left right
    | `Or, #[left, right] => binary 30 " \\lor " left right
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
      recur outer unfolded

run_cmd liftTermElabM do
  let info ← getConstInfo `wishpool_target_prop
  let some proposition := info.value? | throwError "missing target proposition"
  let latex ← (render 128 0 #[] proposition).run
  IO.FS.writeFile "formula.txt" (latex.getD "")

end Mathesis.Formula
