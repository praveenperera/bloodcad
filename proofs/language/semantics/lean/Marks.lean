import Semantics
import Dice

/-!
Writes programs whose failures get lost in many ways, with what `Marked` says that their end has to tell, for the real machine to agree with

The checker refuses a name for a failure that no line reads. So each such name is read behind `if 1 > 2`, where no run gets to
-/

open Marked

/-- What a step gives: a number, a number or a failure, a failure by itself, or a list of so many numbers or failures -/
inductive Sort_ | num | res | fault | list (n : Nat)
deriving DecidableEq

/-- The type of it in the text -/
def Sort_.text : Sort_ → String
  | .num => "Int"
  | .res => "Result<Int>"
  | .fault => "Fault"
  | .list _ => "List<Result<Int>>"

/-- What was written so far besides the expression -/
structure Written where
  dice : UInt64
  /-- How many places can fail -/
  places : Nat := 0
  /-- Unique names for `dbg` temporaries -/
  temps : Nat := 0
  functions : List String := []

abbrev Writer := StateM Written

def roll (d : Dice α) : Writer α := modifyGet fun s => let (v, dice) := d.run s.dice; (v, { s with dice })
def oneOf (n : Nat) : Writer Nat := roll (below n)
def newPlace : Writer Nat := modifyGet fun s => (s.places, { s with places := s.places + 1 })
def newTemp : Writer Nat := modifyGet fun s => (s.temps, { s with temps := s.temps + 1 })
def newFunction (takes : Sort_) (body : String) : Writer Nat :=
  modifyGet fun s =>
    let n := s.functions.length
    (n, { s with functions := s!"fn f{n}(v0: {takes.text}) -> Result<Int> \{\n    {body}\n}\n" :: s.functions })

/-- Reads a value where no run gets to -/
def readNowhere (t : Sort_) (name : String) : String :=
  match t with
  | .num => s!"if 1 > 2 \{ dbg({name}) }; "
  | .res => s!"if 1 > 2 \{ dbg({name}?) }; "
  | .fault => s!"if 1 > 2 \{ dbg({name}) }; "
  | .list _ => s!"if 1 > 2 \{ dbg({name}[0]?) }; "

local instance : Inhabited Expr := ⟨.num 0⟩

/-- An expression with its text. `g` has what the variables hold, and the one that was named first is `v0` -/
partial def some_ (size : Nat) (g : List Sort_) (t : Sort_) : Writer (Expr × String) := do
  let known := (List.range g.length).filter fun i => g[i]? == some t
  if !known.isEmpty && ((← oneOf 3) = 0 || size = 0) then
    let i := known.getD (← oneOf known.length) 0
    return (.var i, s!"v{g.length - 1 - i}")
  let part := some_ (size - 1)
  let any : Writer Sort_ := do
    match ← oneOf 6 with
    | 0 => return .num
    | 1 => return .list (1 + (← oneOf 3))
    | 2 => return .fault
    | _ => return .res
  let name := s!"v{g.length}"
  match ← oneOf (if size = 0 then 1 else 9) with
  | 4 => do
    let u ← any
    let (a, ta) ← part g u
    let (b, tb) ← part (u :: g) t
    return (.bind a b, s!"\{ let {name} = {ta}; {readNowhere u name}{tb} }")
  | 5 => do
    let (a, ta) ← part g (← any)
    let (b, tb) ← part g t
    return (.giveUp a b, s!"\{ let _left = {ta}; {tb} }")
  | 6 => do
    let (a, ta) ← part g .res
    let (b, tb) ← part g t
    let shown := s!"shown{← newTemp}"
    return (.say a b, s!"\{ let {shown} = dbg({ta}); {readNowhere .res shown}{tb} }")
  | 7 => do
    let (c, tc) ← part g .num
    let (a, ta) ← part g t
    let (b, tb) ← part g t
    return (.ite c a b, s!"(if {tc} != 0 \{ {ta} } else \{ {tb} })")
  | 8 => do
    let (a, ta) ← part g .res
    let (b, tb) ← part (.num :: g) t
    let (c, tc) ← part (.fault :: g) t
    return (.onRes a b c,
      s!"(match {ta} \{ Ok({name}) => \{ {readNowhere .num name}{tb} }, Err({name}) => \{ {readNowhere .fault name}{tc} } })")
  | _ =>
    match t with
    | .num =>
      if size > 0 && (← oneOf 2) = 0 then
        let (a, ta) ← part g .res
        return (.try_ a, s!"({ta})?")
      if size > 0 && (← oneOf 40) = 0 then return (.over, "over(1)")
      let n ← oneOf 3
      return (.num n, toString n)
    | .fault =>
      let p ← newPlace
      return (.fault p, s!"fault(\"p{p}\")")
    | .res =>
      if size > 0 then
        match ← oneOf 7 with
        | 0 => do
          let (a, ta) ← part g .num
          return (a, s!"Ok({ta})")
        | 1 | 2 => do
          let n := 1 + (← oneOf 3)
          let i ← oneOf n
          let (a, ta) ← part g (.list n)
          return (.at_ a i, s!"({ta})[{i}]")
        | 3 | 4 => do
          let u ← any
          let (a, ta) ← part g u
          let (body, text) ← part [u] (if (← oneOf 2) = 0 then .num else .res)
          return (.call body a, s!"f{← newFunction u (readNowhere u "v0" ++ text)}({ta})")
        | 5 => do
          let (a, ta) ← part g .fault
          return (.again a, s!"\{ let made: Result<Int> = Err({ta}); made }")
        | _ => pure ()
      let p ← newPlace
      -- the place of a failure is the step that has it, so each stands in the text by itself
      return (.bad p, s!"(for i in 0..0 \{ i }).first().ok_or(\"p{p}\")")
    | .list n =>
      if n = 2 && (← oneOf 2) = 0 then
        let (a, ta) ← part g .res
        let (b, tb) ← part g .res
        return (.pair a b, s!"[{ta}, {tb}]")
      let (b, tb) ← part g .res
      return (.upTo n b, s!"(for _i in 0..{n} \{ {tb} })")

/-- What the end of a run says -/
def said (r : Except Why Val × St) : List String :=
  let (r, s) := r
  let left := ((lines s).mergeSort fun a b => a.1 ≤ b.1).map fun (p, n) =>
    let first := ((leftOver s).filter fun m => m.place == p).mergeSort (fun a b => a.how.since.getD 0 ≤ b.how.since.getD 0) |>.head?
    s!"left p{p} {n}" ++ if first.any (·.printed) then " printed" else ""
  let stop := match r with
    | .ok _ => "design"
    | .error (.fail k) => s!"error refused p{(s.marks[k]?.map Mark.place).getD 0}"
    | .error .limit => "error whole_too_large"
    -- the real one has to disagree
    | .error .stuck => "error impossible"
  left ++ [stop]

def program (name : String) : Writer (Option String) := do
  modify fun s => { s with places := 0, temps := 0, functions := [] }
  let (x, text) ← some_ (2 + (← oneOf 5)) [] .num
  let functions := (← get).functions
  -- more places than that are not told one by one, and long texts say no more than short ones
  if (← get).places > 20 || text.length > 1500 then return none
  let head := s!"//# case {name}\n" ++ String.join ((said (run now x)).map fun l => s!"//# marks {l}\n")
  let over := "fn over(n: Int) -> Int { 9007199254740992 + n }\n"
  let part := "part(\"lid\", box(width: 20mm, depth: 20mm, height: 10mm, center: (0mm, 0mm, 5mm))?)?"
  let build := s!"fn build() -> Result<Design> \{\n    dbg({text})\n    design(parts: [{part}])\n}\n"
  return some (head ++ "//! A program\n\n" ++ "\n".intercalate ([over] ++ functions.reverse ++ [build]))

def main (args : List String) : IO UInt32 := do
  let some [seed, count] := args.mapM (·.toNat?) | do IO.eprintln "usage: marks SEED COUNT"; return 2
  let mut state : Written := { dice := seed.toUInt64 * 1000003 }
  for i in List.range count do
    let (text, after) := (program s!"m{seed}-{i}").run state
    state := after
    if let some text := text then IO.print text
  return 0
