/-!
The core of the language: whole numbers, lists, options, results, blocks, branches, loops and functions

`infer` is what the checker says about an expression, and `eval` what the machine does with it. Both follow the Rust code branch by branch,
and `Main.lean` writes programs with what these two say, which the real checker and machine have to say as well
-/

namespace Semantics

inductive Ty
  | int | bool
  | list (t : Ty) | opt (t : Ty) | res (t : Ty)
deriving DecidableEq, Repr, Inhabited

/-- Whether a value of the type can hold a failure, as `Type::can_hold_failure` -/
def Ty.fails : Ty → Bool
  | .int | .bool => false
  | .list t | .opt t => t.fails
  | .res _ => true

inductive Val
  | int (n : Int) | bool (b : Bool)
  | list (l : List Val)
  | none | some (v : Val)
  | ok (v : Val) | err (k : Nat)
deriving Inhabited

/-- Variables are counted from the one that was named last -/
inductive Expr
  | int (n : Int) | bool (b : Bool) | var (i : Nat)
  | add (a b : Expr) | less (a b : Expr)
  | ite (c a b : Expr)
  /-- `let x = a`, and then the rest -/
  | bind (a b : Expr)
  /-- `dbg(a)`, and then the rest -/
  | say (a b : Expr)
  /-- A function of the SDK in miniature: it gives `a` if that is 3 or more, and else the failure `k` -/
  | least (a : Expr) (k : Nat)
  | ok (a : Expr)
  /-- `a?` -/
  | try_ (a : Expr)
  /-- `match a { Ok(x) => b, Err(_) => c }` -/
  | onRes (a b c : Expr)
  /-- `match a { Some(x) => b, None => c }` -/
  | onOpt (a b c : Expr)
  /-- `[a, b]` -/
  | pair (a b : Expr)
  | first (a : Expr) | count (a : Expr)
  /-- `for x in a { b }` -/
  | each (a b : Expr)
  /-- `for i in 0..a { b }` -/
  | upTo (a b : Expr)
  /-- `for x in a with s = start { b }`, where `s` is the one that was named last -/
  | fold (a start b : Expr)
  /-- A call of a function with two parameters, counted from the last one before -/
  | call (f : Nat) (a b : Expr)
deriving Repr, Inhabited

/-- Whether a variable is read somewhere -/
def Expr.reads (i : Nat) : Expr → Bool
  | .int _ | .bool _ => false
  | .var j => i == j
  | .add a b | .less a b | .pair a b | .call _ a b | .say a b => a.reads i || b.reads i
  | .ite c a b => c.reads i || a.reads i || b.reads i
  | .bind a b | .each a b | .upTo a b => a.reads i || b.reads (i + 1)
  | .least a _ | .ok a | .try_ a | .first a | .count a => a.reads i
  | .onRes a b c | .onOpt a b c => a.reads i || b.reads (i + 1) || c.reads i
  | .fold a s b => a.reads i || s.reads i || b.reads (i + 2)

/-- What a caller has to know of a function -/
structure Sig where
  first : Ty
  second : Ty
  back : Ty
deriving DecidableEq, Repr, Inhabited

/-- The rule about failures that nobody looks at -/
def heeds (t : Ty) (i : Nat) (body : Expr) : Bool := !t.fails || body.reads i

/-- The type of an expression, or nothing if the checker refuses it. `can` says whether the function around it may fail -/
def infer (sigs : List Sig) (can : Bool) : Expr → List Ty → Option Ty
  | .int _, _ => some .int
  | .bool _, _ => some .bool
  | .var i, g => g[i]?
  | .add a b, g =>
    match infer sigs can a g, infer sigs can b g with
    | some .int, some .int => some .int
    | _, _ => none
  | .less a b, g =>
    match infer sigs can a g, infer sigs can b g with
    | some .int, some .int => some .bool
    | _, _ => none
  | .ite c a b, g =>
    match infer sigs can c g, infer sigs can a g, infer sigs can b g with
    | some .bool, some t, some u => if t = u then some t else none
    | _, _, _ => none
  | .bind a b, g =>
    match infer sigs can a g with
    | some t => if heeds t 0 b then infer sigs can b (t :: g) else none
    | none => none
  | .say a b, g =>
    match infer sigs can a g with
    | some _ => infer sigs can b g
    | none => none
  | .least a _, g =>
    match infer sigs can a g with
    | some .int => some (.res .int)
    | _ => none
  | .ok a, g => (infer sigs can a g).map .res
  | .try_ a, g =>
    match infer sigs can a g with
    | some (.res t) => if can then some t else none
    | _ => none
  | .onRes a b c, g =>
    match infer sigs can a g with
    | some (.res t) =>
      if heeds t 0 b then
        match infer sigs can b (t :: g), infer sigs can c g with
        | some u, some w => if u = w then some u else none
        | _, _ => none
      else none
    | _ => none
  | .onOpt a b c, g =>
    match infer sigs can a g with
    | some (.opt t) =>
      if heeds t 0 b then
        match infer sigs can b (t :: g), infer sigs can c g with
        | some u, some w => if u = w then some u else none
        | _, _ => none
      else none
    | _ => none
  | .pair a b, g =>
    match infer sigs can a g, infer sigs can b g with
    | some t, some u => if t = u then some (.list t) else none
    | _, _ => none
  | .first a, g =>
    match infer sigs can a g with
    | some (.list t) => some (.opt t)
    | _ => none
  | .count a, g =>
    match infer sigs can a g with
    -- a count tells nothing of the failures in what it counts
    | some (.list t) => if t.fails then none else some .int
    | _ => none
  | .each a b, g =>
    match infer sigs can a g with
    | some (.list t) => if heeds t 0 b then (infer sigs can b (t :: g)).map .list else none
    | _ => none
  | .upTo a b, g =>
    match infer sigs can a g with
    | some .int => (infer sigs can b (.int :: g)).map .list
    | _ => none
  | .fold a s b, g =>
    match infer sigs can a g, infer sigs can s g with
    | some (.list t), some u =>
      if heeds t 1 b && heeds u 0 b then
        if infer sigs can b (u :: t :: g) = some u then some u else none
      else none
    | _, _ => none
  | .call f a b, g =>
    match sigs[f]?, infer sigs can a g, infer sigs can b g with
    | some s, some t, some u => if t = s.first ∧ u = s.second then some s.back else none
    | _, _, _ => none

/-- Why a step has no value, as `Stop` -/
inductive Stop
  /-- `?` met a failure, which ends the function -/
  | fail (k : Nat)
  /-- The run ends, and nothing catches that -/
  | steps
  | large
  /-- `misplaced` or another path that only a mistake of the checker can take -/
  | stuck
deriving DecidableEq, Repr, Inhabited

/-- What a run changes: the steps that are left, and what `dbg` said, the last line first -/
structure State where
  left : Nat
  log : List Val
  /-- The first limit that the run came to. The machine has no such field, and the proofs use it to find a limit that somebody caught -/
  over : Option Stop := none
  /-- All failures that were made, for the proofs as well -/
  made : List Nat := []
  /-- The failures that a `match` took by naming `Err`, for the proofs as well -/
  named : List Nat := []
deriving Inhabited

abbrev Flow (α : Type) := State → Except Stop α × State

def value (a : α) : Flow α := fun s => (.ok a, s)
def stop (why : Stop) : Flow α := fun s => (.error why, s)
/-- `?` of Rust between two steps of the machine -/
def andThen (a : Flow α) (f : α → Flow β) : Flow β := fun s =>
  match a s with
  | (.ok x, s) => f x s
  | (.error why, s) => (.error why, s)

/-- `Machine::step` -/
def pay : Flow Unit := fun s =>
  match s.left with
  | 0 => (.error .steps, { s with over := some .steps })
  | n + 1 => (.ok (), { s with left := n })

def note (v : Val) : Flow Unit := fun s => (.ok (), { s with log := v :: s.log })

/-- The largest whole number, `MOST_INT` -/
def most : Int := 9007199254740992
/-- `whole` of `machine.rs` -/
def whole (n : Int) : Flow Val := if n.natAbs ≤ most.natAbs then value (.int n)
  else fun s => (.error .large, { s with over := some .large })

/-- A failure as a value, as `Err(fault(..))` makes it -/
def fail (k : Nat) : Flow Val := fun s => (.ok (.err k), { s with made := k :: s.made })
/-- A `match` takes a failure by naming `Err` -/
def name (k : Nat) : Flow Unit := fun s => (.ok (), { s with named := k :: s.named })

def asInt : Val → Flow Int
  | .int n => value n
  | _ => stop .stuck
def asBool : Val → Flow Bool
  | .bool b => value b
  | _ => stop .stuck
def asList : Val → Flow (List Val)
  | .list l => value l
  | _ => stop .stuck

/-- The rounds of a loop, each of which is paid for -/
def rounds (body : Val → Flow Val) : List Val → Flow (List Val)
  | [] => value []
  | v :: l => andThen pay fun _ => andThen (body v) fun x => andThen (rounds body l) fun xs => value (x :: xs)

def handOn (body : Val → Val → Flow Val) : List Val → Val → Flow Val
  | [], s => value s
  | v :: l, s => andThen pay fun _ => andThen (body v s) fun s => handOn body l s

/-- The same for `0..n`, with so many rounds left and the number of this one -/
def roundsTo (body : Val → Flow Val) : Nat → Nat → Flow (List Val)
  | 0, _ => value []
  | n + 1, i => andThen pay fun _ => andThen (body (.int i)) fun x => andThen (roundsTo body n (i + 1)) fun xs => value (x :: xs)

/-- A function that can be called -/
abbrev Fn := Val → Val → Flow Val

def eval (fns : List Fn) : Expr → List Val → Flow Val
  | .int n, _ => value (.int n)
  | .bool b, _ => value (.bool b)
  | .var i, e =>
    match e[i]? with
    | some v => value v
    | none => stop .stuck
  | .add a b, e =>
    andThen (eval fns a e) fun x => andThen (eval fns b e) fun y =>
    andThen (asInt x) fun x => andThen (asInt y) fun y => whole (x + y)
  | .less a b, e =>
    andThen (eval fns a e) fun x => andThen (eval fns b e) fun y =>
    andThen (asInt x) fun x => andThen (asInt y) fun y => value (.bool (x < y))
  | .ite c a b, e =>
    andThen (eval fns c e) fun x => andThen (asBool x) fun x => if x then eval fns a e else eval fns b e
  | .bind a b, e => andThen (eval fns a e) fun x => eval fns b (x :: e)
  | .say a b, e => andThen (eval fns a e) fun x => andThen (note x) fun _ => eval fns b e
  -- it is a function of the model around it, so it takes a step before its value is there
  | .least a k, e =>
    andThen pay fun _ => andThen (eval fns a e) fun x => andThen (asInt x) fun x =>
    if 3 ≤ x then value (.ok (.int x)) else fail k
  | .ok a, e => andThen (eval fns a e) fun x => value (.ok x)
  | .try_ a, e =>
    andThen (eval fns a e) fun
      | .ok v => value v
      | .err k => stop (.fail k)
      | _ => stop .stuck
  | .onRes a b c, e =>
    andThen (eval fns a e) fun
      | .ok v => eval fns b (v :: e)
      | .err k => andThen (name k) fun _ => eval fns c e
      | _ => stop .stuck
  | .onOpt a b c, e =>
    andThen (eval fns a e) fun
      | .some v => eval fns b (v :: e)
      | .none => eval fns c e
      | _ => stop .stuck
  | .pair a b, e => andThen (eval fns a e) fun x => andThen (eval fns b e) fun y => value (.list [x, y])
  | .first a, e =>
    andThen (eval fns a e) fun x => andThen (asList x) fun
      | [] => value .none
      | v :: _ => value (.some v)
  | .count a, e => andThen (eval fns a e) fun x => andThen (asList x) fun l => value (.int l.length)
  | .each a b, e =>
    andThen (eval fns a e) fun x => andThen (asList x) fun l =>
    andThen (rounds (fun v => eval fns b (v :: e)) l) fun l => value (.list l)
  | .upTo a b, e =>
    andThen (eval fns a e) fun x => andThen (asInt x) fun n =>
    andThen (roundsTo (fun v => eval fns b (v :: e)) n.toNat 0) fun l => value (.list l)
  | .fold a s b, e =>
    andThen (eval fns a e) fun x => andThen (asList x) fun l => andThen (eval fns s e) fun s =>
    handOn (fun v s => eval fns b (s :: v :: e)) l s
  -- the call is paid for before its values are there
  | .call f a b, e =>
    andThen pay fun _ => andThen (eval fns a e) fun x => andThen (eval fns b e) fun y =>
    match fns[f]? with
    | some fn => fn x y
    | none => stop .stuck

/-- A function of the model. Its body gives what it says, or the value inside of the result that it says -/
structure Def where
  sig : Sig
  body : Expr
deriving Repr, Inhabited

/-- A function that says `Result<T>` may end in a `T` -/
inductive Ends | same | inside
deriving DecidableEq, Repr

def Def.ends (sigs : List Sig) (d : Def) : Option Ends :=
  let can := match d.sig.back with | .res _ => true | _ => false
  if heeds d.sig.first 1 d.body && heeds d.sig.second 0 d.body then
    match infer sigs can d.body [d.sig.second, d.sig.first] with
    | some t =>
      if t = d.sig.back then some .same
      else if .res t = d.sig.back then some .inside
      else none
    | none => none
  else none

/-- What a caller gets of a body, as `call_with` -/
def returned (can : Bool) (ends : Ends) (body : Flow Val) : Flow Val := fun s =>
  match body s with
  | (.ok v, s) => (.ok (if ends = .inside then .ok v else v), s)
  | (.error (.fail k), s) => (if can then .ok (.err k) else .error .stuck, s)
  | (.error why, s) => (.error why, s)

/-- All functions of a model, the last one first, or nothing if the checker refuses one of them -/
def link : List Def → Option (List Sig × List Fn)
  | [] => some ([], [])
  | d :: ds => do
    let (sigs, fns) ← link ds
    let ends ← d.ends sigs
    let can := match d.sig.back with | .res _ => true | _ => false
    return (d.sig :: sigs, (fun x y => returned can ends (eval fns d.body [y, x])) :: fns)

end Semantics
