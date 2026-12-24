import Semantics

/-!
Writes programs with what the core says about them, for the real checker and the real machine to agree with

Most of them are of the right types. In the others an expression of another type, a failure that nobody reads, or a `?` in a function that
cannot fail stands somewhere, and the core refuses them
-/

open Semantics

/-- Random numbers that are the same every time -/
abbrev Dice := StateM UInt64

def next : Dice Nat := do
  let s := (← get) + 0x9e3779b97f4a7c15
  set s
  let x := (s ^^^ (s >>> 30)) * 0xbf58476d1ce4e5b9
  let x := (x ^^^ (x >>> 27)) * 0x94d049bb133111eb
  return (x ^^^ (x >>> 31)).toNat
def below (n : Nat) : Dice Nat := return (← next) % n
def onceIn (n : Nat) : Dice Bool := return (← below n) = 0
def pick [Inhabited α] (l : List α) : Dice α := return l.getD (← below l.length) default

/-- `Result<Result<..>>` is left out. The checker takes the first `Ok` in the place of such a value for the outer one, and refuses more than the core -/
def inResult : Ty → Ty
  | .res t => .res t
  | t => .res t

def someTy : Nat → Dice Ty
  | 0 => do if (← onceIn 3) then return .bool else return .int
  | n + 1 => do
    match ← below 6 with
    | 0 => return .list (← someTy n)
    | 1 => return .opt (← someTy n)
    | 2 => return inResult (← someTy n)
    | _ => someTy 0

/-- A type that no value of this one stands for. A `T` can stand for an `Option<T>` and ends a function that gives a `Result<T>`, which the
core leaves out, so those two are no wrong types -/
def flipped : Ty → Ty
  | .int => .bool | .bool => .int
  | .list t => .list (flipped t) | .opt t => .opt (flipped t) | .res t => .res (flipped t)
def wrong (t : Ty) : Dice Ty := do if (← onceIn 3) then return .list t else return flipped t

/-- The smallest value of a type -/
def least : Ty → Dice Expr
  | .int => return .int ((← below 8) - 1)
  | .bool => return .bool (← onceIn 2)
  | .list t => return .pair (← least t) (← least t)
  | .opt t => return .first (.pair (← least t) (← least t))
  | .res .int => return .least (.int (← below 6)) (← below 10)
  | .res t => return .ok (← least t)

def indices (p : α → Bool) (l : List α) : List Nat := (List.range l.length).filter fun i => (l[i]?).any p

/-- What reads the last variable if the body does not, most of the time -/
def heeding (t : Ty) (i : Nat) (body : Expr) : Dice Expr := do
  if t.fails && !body.reads i && !(← onceIn 25) then return .say (.var i) body else return body

/-- An expression of a type, most of the time -/
def some_ (sigs : List Sig) (can : Bool) : Nat → List Ty → Ty → Dice Expr
  | 0, g, t => do
    let known := indices (· = t) g
    if !known.isEmpty && !(← onceIn 3) then return .var (← pick known) else least t
  | n + 1, g, want => do
    -- the wrong turn
    let t ← if (← onceIn 150) then wrong want else pure want
    let known := indices (· = t) g
    if !known.isEmpty && (← onceIn 4) then return .var (← pick known)
    let part := some_ sigs can n
    let own : Dice Expr := do
      match t with
      | .int =>
        match ← below 6 with
        | 0 => least t
        | 1 => return .count (← part g (.list (← someTy 1)))
        | 2 => if (← onceIn 8) then return .add (.int (most - (← below 3))) (← part g .int) else return .add (← part g .int) (← part g .int)
        | _ => return .add (← part g .int) (← part g .int)
      | .bool => return .less (← part g .int) (← part g .int)
      | .list u =>
        match ← below 3 with
        | 0 => return .pair (← part g u) (← part g u)
        | 1 => return .upTo (← part g .int) (← part (.int :: g) u)
        | _ => do
          let v ← someTy 1
          return .each (← part g (.list v)) (← heeding v 0 (← part (v :: g) u))
      | .opt u => return .first (← part g (.list u))
      | .res .int => if (← onceIn 3) then return .ok (← part g .int) else return .least (← part g .int) (← below 10)
      | .res u => return .ok (← part g u)
    match ← below 12 with
    | 0 => return .ite (← part g .bool) (← part g t) (← part g t)
    | 1 => do
      let v ← someTy 2
      return .bind (← part g v) (← heeding v 0 (← part (v :: g) t))
    | 2 => return .say (← part g (← someTy 2)) (← part g t)
    | 3 => if (can || (← onceIn 40)) && inResult t != t then return .try_ (← part g (.res t)) else own
    | 4 => do
      let v ← someTy 0
      return .onRes (← part g (.res v)) (← heeding v 0 (← part (v :: g) t)) (← part g t)
    | 5 => do
      let v ← someTy 1
      return .onOpt (← part g (.opt v)) (← heeding v 0 (← part (v :: g) t)) (← part g t)
    | 6 => do
      let v ← someTy 1
      let body ← part (t :: v :: g) t
      return .fold (← part g (.list v)) (← part g t) (← heeding v 1 (← heeding t 0 body))
    | 7 | 8 =>
      let there := indices (fun s => s.back = t || (can && s.back = .res t)) sigs
      if there.isEmpty then own else do
        let f ← pick there
        let s := sigs.getD f default
        let call := Expr.call f (← part g s.first) (← part g s.second)
        return if s.back = t then call else .try_ call
    | _ => own

def someDef (sigs : List Sig) (last : Bool) : Dice Def := do
  let back ← someTy 2
  let (first, second) := (← someTy 1, ← someTy 1)
  let sig : Sig := if last then ⟨.int, .int, back⟩ else ⟨first, second, back⟩
  let (can, inner) := match back with | .res t => (true, t) | t => (false, t)
  let t ← if can && (← onceIn 2) then pure back else pure inner
  let body ← some_ sigs can (1 + (← below 5)) [sig.second, sig.first] t
  return ⟨sig, ← heeding sig.first 1 (← heeding sig.second 0 body)⟩

def someModel : Dice (List Def) := do
  let mut ds := []
  let count := 1 + (← below 3)
  for i in List.range count do
    ds := (← someDef (ds.map (·.sig)) (i + 1 = count)) :: ds
  return ds

def Semantics.Ty.text : Ty → String
  | .int => "Int" | .bool => "Bool"
  | .list t => s!"List<{t.text}>" | .opt t => s!"Option<{t.text}>" | .res t => s!"Result<{t.text}>"

partial def Semantics.Val.text : Val → String
  | .int n => toString n | .bool b => toString b
  | .list l => s!"[{", ".intercalate (l.map Val.text)}]"
  | .none => "None" | .some v => s!"Some({v.text})" | .ok v => s!"Ok({v.text})" | .err k => s!"Err(e{k})"

partial def Semantics.Val.isLong : Val → Bool
  | .list l => l.length > 12 || l.any Val.isLong
  | .some v | .ok v => v.isLong
  | _ => false

/-- The text of an expression under so many variables. The variable that was named first is `v0` -/
def Semantics.Expr.text (calls : Nat) : Expr → Nat → String
  | .int n, _ => if n < 0 then s!"({n})" else toString n
  | .bool b, _ => toString b
  | .var i, d => s!"v{d - 1 - i}"
  | .add a b, d => s!"({a.text calls d} + {b.text calls d})"
  | .less a b, d => s!"({a.text calls d} < {b.text calls d})"
  | .ite c a b, d => s!"(if {c.text calls d} \{ {a.text calls d} } else \{ {b.text calls d} })"
  | .bind a b, d => s!"\{ let v{d} = {a.text calls d}; {b.text calls (d + 1)} }"
  | .say a b, d => s!"\{ let _said = dbg({a.text calls d}); {b.text calls d} }"
  | .least a k, d => s!"least({a.text calls d}, \"e{k}\")"
  | .ok a, d => s!"Ok({a.text calls d})"
  | .try_ a, d => s!"({a.text calls d})?"
  | .onRes a b c, d => s!"(match {a.text calls d} \{ Ok(v{d}) => {b.text calls (d + 1)}, Err(_) => {c.text calls d} })"
  | .onOpt a b c, d => s!"(match {a.text calls d} \{ Some(v{d}) => {b.text calls (d + 1)}, None => {c.text calls d} })"
  | .pair a b, d => s!"[{a.text calls d}, {b.text calls d}]"
  | .first a, d => s!"({a.text calls d}).first()"
  | .count a, d => s!"({a.text calls d}).len()"
  | .each a b, d => s!"(for v{d} in {a.text calls d} \{ {b.text calls (d + 1)} })"
  | .upTo a b, d => s!"(for v{d} in 0..{a.text calls d} \{ {b.text calls (d + 1)} })"
  | .fold a s b, d => s!"(for v{d} in {a.text calls d} with v{d + 1} = {s.text calls d} \{ {b.text calls (d + 2)} })"
  | .call f a b, d => s!"f{calls - 1 - f}(v0: {a.text calls d}, v1: {b.text calls d})"

def Semantics.Def.text (d : Def) (at_ : Nat) : String :=
  s!"fn f{at_}(v0: {d.sig.first.text}, v1: {d.sig.second.text}) -> {d.sig.back.text} \{\n    {d.body.text at_ 2}\n}\n"

def said (r : Except Stop Val × State) : List String :=
  let (r, s) := r
  s.log.reverse.map (fun v => s!"dbg {v.text}") ++ match r with
    | .ok v => [s!"dbg {v.text}", "error refused"]
    | .error .steps => ["error too_many_steps"]
    | .error .large => ["error whole_too_large"]
    -- both are impossible, so the real one has to disagree
    | .error _ => ["error impossible"]

def program (name : String) (most : Option Nat) : Dice (Option String) := do
  let ds ← someModel
  let (x, y) := (← below 6, ← below 6)
  let steps ← pick [2, 5, 12, 30, 100, 1000]
  let steps := most.getD steps
  let r := run steps ds x y
  let isLong := r.any fun (r, s) => s.log.any Val.isLong || match r with | .ok v => v.isLong | _ => false
  let lines := match r with
    | none => ["refused"]
    | some r => said r
  -- `dbg` cuts long lines, and lists of more than 12 elements
  if lines.any (·.length > 1000) || isLong then return none
  let count := ds.length
  let functions := (ds.reverse.zip (List.range count)).map fun (d, i) => d.text i
  -- the call in `build` takes a step of its own
  let head := s!"//# case {name} steps={steps + 1}\n" ++ String.join (lines.map fun l => s!"//# says {l}\n")
  let build := s!"fn build() -> Result<Design> \{\n    let _all = dbg(f{count - 1}(v0: {x}, v1: {y}))\n    Err(fault(\"end\"))\n}\n"
  let least := "fn least(n: Int, k: Text) -> Result<Int> {\n    ensure(n >= 3, k)?\n    n\n}\n"
  return some (head ++ "//! A program\n\n" ++ "\n".intercalate ([least] ++ functions ++ [build]))

def main (args : List String) : IO UInt32 := do
  let some (seed :: count :: most) := args.mapM (·.toNat?) | do IO.eprintln "usage: programs SEED COUNT [STEPS]"; return 2
  let mut dice : UInt64 := seed.toUInt64 * 1000003
  for i in List.range count do
    let (text, after) := (program s!"p{seed}-{i}" most.head?).run dice
    dice := after
    if let some text := text then IO.print text
  return 0
