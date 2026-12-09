import Lean
import Target

open Lean Elab Command in
run_cmd do
  let info ← getConstInfo (Name.mkSimple "wishpool_target_prop")
  unless info.type == mkSort Level.zero do
    throwError "wishpool_target_prop must be a closed proposition with type Prop; bind all statement variables inside the proposition"

theorem wishpool_solution : wishpool_target_prop := by sorry
