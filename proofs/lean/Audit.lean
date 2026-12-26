import Proofs
import Lean

/-!
Looks at every statement and every formula of this folder and fails when one rests on anything but the three axioms that belong to Lean
itself. A gap would show `sorryAx`, and what trusts the compiler `Lean.ofReduceBool` or an axiom of its own. An `opaque` formula hides what
it is, so there may be none
-/

open Lean Elab Command

run_cmd do
  let env ← getEnv
  let known := [``propext, ``Classical.choice, ``Quot.sound]
  let mut count : Nat := 0
  let mut written : Nat := 0
  for (name, info) in env.constants.toList do
    let some at_ := env.getModuleIdxFor? name | continue
    if !(`Proofs).isPrefixOf env.header.moduleNames[at_.toNat]! then continue
    if let ConstantInfo.axiomInfo _ := info then throwError "{name} is an axiom"
    if let ConstantInfo.opaqueInfo _ := info then throwError "{name} is opaque"
    let more := (← collectAxioms name).filter (!known.contains ·)
    if !more.isEmpty then throwError "{name} rests on {more.toList}"
    if let ConstantInfo.thmInfo _ := info then
      count := count + 1
      -- what Lean makes by itself, such as the equations of a formula, has no place in a file
      if (← findDeclarationRanges? name).isSome && !env.isProjectionFn name then written := written + 1
  if written < 200 then throwError "only {written} written theorems were looked at"
  logInfo m!"{written} written theorems, and with those Lean makes of the formulas {count}, rest on nothing but {known}"
