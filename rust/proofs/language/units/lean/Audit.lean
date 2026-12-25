import Proofs
import Lean

/-! Looks at every theorem of this folder and fails when one rests on anything but the three axioms that belong to Lean itself -/

open Lean Elab Command

run_cmd do
  let env ← getEnv
  let known := [``propext, ``Classical.choice, ``Quot.sound]
  let mut count : Nat := 0
  for (name, info) in env.constants.toList do
    let some at_ := env.getModuleIdxFor? name | continue
    if !(`Proofs).isPrefixOf env.header.moduleNames[at_.toNat]! then continue
    if let ConstantInfo.axiomInfo _ := info then throwError "{name} is an axiom"
    if let ConstantInfo.opaqueInfo _ := info then throwError "{name} is opaque"
    let more := (← collectAxioms name).filter (!known.contains ·)
    if !more.isEmpty then throwError "{name} rests on {more.toList}"
    if let ConstantInfo.thmInfo _ := info then
      if name.components.length ≤ 3 && !name.isInternal then count := count + 1
  if count < 30 then throwError "only {count} theorems were looked at"
  logInfo m!"{count} theorems rest on nothing but {known}"
