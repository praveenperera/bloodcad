import Lean
import Strength

/-! Prints what every statement of the page rests on. The three that may be there belong to Lean itself -/

open Lean Elab Command

/-- The axioms that belong to Lean itself -/
def own : List Name := [``propext, ``Classical.choice, ``Quot.sound]

/-- Fails for any theorem of this folder that rests on more, so that none is left out by hand -/
elab "#judge" : command => do
  let env ← getEnv
  let mut count : Nat := 0
  for (name, info) in env.constants.toList do
    let .thmInfo _ := info | continue
    let some i := env.getModuleIdxFor? name | continue
    unless (env.header.moduleNames[i.toNat]!).getRoot == `Strength do continue
    let used ← liftCoreM (collectAxioms name)
    for a in used do
      unless own.contains a do throwError "{name} rests on {a}"
    count := count + 1
  logInfo m!"{count} theorems, with those that Lean makes by itself, rest on propext, Classical.choice and Quot.sound at most"

#judge
