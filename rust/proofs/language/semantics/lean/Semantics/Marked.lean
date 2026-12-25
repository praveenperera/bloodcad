/-!
The rule for failures that nobody looked at: the machine marks each failure that it makes, and at the end it tells of those that have no
answer, one line for each place in the text. A call that ends by a failure forgets the others that were made in it

This is `machine/raised.rs`: a mark is a `Failure`, and `How` is its `Holder`, where `left` is `Value`, `thrown` is `Stop` and `named` is
`Model`. `St.hear` is `into_value`, `St.forget` is `keep_first`, and `caught` is the end of a call. Each failure has a number of its own
here, and its copies share the mark, as in the `Rc` there. The list of the machine is not in here: it has the failures that wait under the
number that their marks hold, and may drop all others. The language is small and without types: a step that makes no sense is `stuck`
-/

namespace Marked

inductive How
  /-- Nobody looked at it since the run gave out this number -/
  | left (since : Nat)
  /-- `?` took it out of its value, and it is on its way out of the functions. The number stays if it had one -/
  | thrown (since : Option Nat)
  /-- A `match` reached it, or a name with `_` gave it up, or it is a `Fault` that is in no `Result`, or it was forgotten -/
  | named
deriving DecidableEq, Repr

namespace How
/-- The number since which it waits for an answer -/
def since : How → Option Nat
  | .left i => some i
  | .thrown i => i
  | .named => none
def isLeft : How → Bool
  | .left _ => true
  | _ => false
def throw (h : How) : How := .thrown h.since
/-- It becomes a value, when the run would give out the number `next` -/
def hear (next : Nat) (h : How) : How := .left (h.since.getD next)
def waitsFrom (n : Nat) (h : How) : Bool := h.since.any (n ≤ ·)
end How

structure Mark where
  /-- The place in the text that made it -/
  place : Nat
  how : How
  /-- Whether `dbg` printed it, which is no answer -/
  printed : Bool := false
  /-- Whether it was ever in a `Result`. The machine does not keep this one and the next two, only the proofs do -/
  heard : Bool := true
  /-- Whether a `match` or a name with `_` ever took it -/
  seen : Bool := false
  /-- The failure that came out of a call which had this one inside -/
  instead : Option Nat := none
deriving DecidableEq, Repr

inductive Val
  | num (n : Nat)
  | err (k : Nat)
  /-- A `Fault`, which a `match` took out of its `Result` -/
  | fault (k : Nat)
  | list (l : List Val)

inductive Why | fail (k : Nat) | limit | stuck
deriving DecidableEq, Repr

inductive Expr
  | num (n : Nat)
  | var (i : Nat)
  /-- A step of the SDK that fails, at a place in the text -/
  | bad (place : Nat)
  /-- `fault("..")`, at a place in the text -/
  | fault (place : Nat)
  /-- `Err(a)` of a `Fault` -/
  | again (a : Expr)
  | bind (a b : Expr)
  | try_ (a : Expr)
  /-- `match a { Ok(x) => b, Err(x) => c }` -/
  | onRes (a b c : Expr)
  /-- `let _a = a`, and then `b` -/
  | giveUp (a b : Expr)
  /-- `dbg(a)`, and then `b` -/
  | say (a b : Expr)
  /-- `if` on whether a number is not zero -/
  | ite (c a b : Expr)
  | pair (a b : Expr)
  /-- `a[i]`, which reads one place of a list -/
  | at_ (a : Expr) (i : Nat)
  /-- `for _ in 0..n { b }` as a list -/
  | upTo (n : Nat) (b : Expr)
  /-- A call of a function with this body, which gives a `Result`, and with one argument -/
  | call (body a : Expr)
  /-- A limit that is used up -/
  | over

/-- Whether an expression contains a `match` on `Result` or a `_name` binding -/
def Expr.hasAnswer : Expr → Bool
  | .onRes _ _ _ | .giveUp _ _ => true
  | .num _ | .var _ | .bad _ | .fault _ | .over => false
  | .bind a b | .say a b | .pair a b | .call a b => a.hasAnswer || b.hasAnswer
  | .try_ a | .at_ a _ | .upTo _ a | .again a => a.hasAnswer
  | .ite c a b => c.hasAnswer || a.hasAnswer || b.hasAnswer

/-- The places of a program that can make a failure -/
def Expr.places : Expr → List Nat
  | .num _ | .var _ | .over => []
  | .bad p | .fault p => [p]
  | .bind a b | .giveUp a b | .say a b | .pair a b | .call a b => a.places ++ b.places
  | .try_ a | .at_ a _ | .upTo _ a | .again a => a.places
  | .onRes a b c | .ite a b c => a.places ++ b.places ++ c.places

/-- What the machine knows of failures -/
structure St where
  /-- The marks of all of them, by their number -/
  marks : List Mark := []
  /-- The next number that the run gives out to one that waits -/
  count : Nat := 0

/-- The parts of the rule. Without any of them a failure gets lost, or one is told that nobody can look at any more -/
structure Rule where
  /-- A failure that comes out of a call as a value is one that nobody looked at yet -/
  again : Bool := true
  /-- A call that ends by a failure forgets the others from inside of it -/
  forget : Bool := true
  /-- It keeps those that waited before it began -/
  spares : Bool := true

def now : Rule := {}

abbrev Flow (α : Type) := St → Except Why α × St

def andThen (m : Flow α) (f : α → Flow β) : Flow β := fun s =>
  match m s with
  | (.ok v, s) => f v s
  | (.error w, s) => (.error w, s)

def value (v : α) : Flow α := fun s => (.ok v, s)
def stop (w : Why) : Flow α := fun s => (.error w, s)
def St.change (s : St) (k : Nat) (f : Mark → Mark) : St := { s with marks := s.marks.modify k f }
/-- A `match` or a name with `_` takes it -/
def answer (k : Nat) : Flow Unit := fun s => (.ok (), s.change k fun m => { m with how := .named, seen := true })
/-- `?` takes it -/
def throw (k : Nat) : Flow Unit := fun s => (.ok (), s.change k fun m => { m with how := m.how.throw })
def print (k : Nat) : Flow Unit := fun s => (.ok (), s.change k fun m => { m with printed := true })

/-- A failure becomes the value of a `Result`. The machine takes a new number only when it needs one, which nobody can see -/
def St.hear (k : Nat) (s : St) : St where
  marks := s.marks.modify k fun m => { m with how := m.how.hear s.count, heard := true, instead := none }
  count := s.count + 1

/-- Forgets all that wait since the number `n` or later, but for the one that comes out -/
def St.forget (n k : Nat) (s : St) : St where
  marks := s.marks.mapIdx fun i m => if i ≠ k ∧ m.how.waitsFrom n = true then { m with how := .named, instead := some k } else m
  count := s.count

/-- The failure `k` comes out of a call that began when the next number was `n` -/
def St.handOut (r : Rule) (n k : Nat) (s : St) : St :=
  let s := if r.forget then s.forget (if r.spares then n else 0) k else s
  if r.again then s.hear k else s

mutual
/-- The failures of a value that somebody has to look at -/
def Val.errs : Val → List Nat
  | .num _ | .fault _ => []
  | .err k => [k]
  | .list l => errsOf l
def errsOf : List Val → List Nat
  | [] => []
  | v :: l => v.errs ++ errsOf l
end

def forAll (f : Nat → Flow Unit) : List Nat → Flow Unit
  | [] => value ()
  | k :: rest => andThen (f k) fun _ => forAll f rest

def rounds (body : Flow Val) : Nat → Flow (List Val)
  | 0 => value []
  | n + 1 => andThen body fun v => andThen (rounds body n) fun l => value (v :: l)

/-- What a call makes of its end. It ends by a failure through a `?`, or because its last value is one -/
def caught (r : Rule) (m : Flow Val) : Flow Val := fun s =>
  match m s with
  | (.error (.fail k), s1) => (.ok (.err k), s1.handOut r s.count k)
  | (.ok (.err k), s1) => (.ok (.err k), s1.handOut r s.count k)
  | other => other

def hearing (k : Nat) : Flow Val := fun s => (.ok (.err k), s.hear k)

def eval (r : Rule) : Expr → List Val → Flow Val
  | .num n, _ => value (.num n)
  | .var i, e => match e[i]? with
    | some v => value v
    | none => stop .stuck
  | .bad p, _ => fun s => (.ok (.err s.marks.length), { marks := s.marks ++ [{ place := p, how := .left s.count }], count := s.count + 1 })
  | .fault p, _ => fun s =>
    (.ok (.fault s.marks.length), { marks := s.marks ++ [{ place := p, how := .named, heard := false }], count := s.count })
  | .again a, e => andThen (eval r a e) fun
    | .fault k => hearing k
    | _ => stop .stuck
  | .bind a b, e => andThen (eval r a e) fun v => eval r b (v :: e)
  | .try_ a, e => andThen (eval r a e) fun
    | .err k => andThen (throw k) fun _ => stop (.fail k)
    | v => value v
  | .onRes a b c, e => andThen (eval r a e) fun
    | .err k => andThen (answer k) fun _ => eval r c (.fault k :: e)
    | v => eval r b (v :: e)
  | .giveUp a b, e => andThen (eval r a e) fun v => andThen (forAll answer v.errs) fun _ => eval r b e
  | .say a b, e => andThen (eval r a e) fun v => andThen (forAll print v.errs) fun _ => eval r b e
  | .ite c a b, e => andThen (eval r c e) fun
    | .num 0 => eval r b e
    | .num _ => eval r a e
    | _ => stop .stuck
  | .pair a b, e => andThen (eval r a e) fun x => andThen (eval r b e) fun y => value (.list [x, y])
  | .at_ a i, e => andThen (eval r a e) fun
    | .list l => match l[i]? with
      | some v => value v
      | none => stop .stuck
    | _ => stop .stuck
  | .upTo n b, e => andThen (rounds (eval r b e) n) fun l => value (.list l)
  | .call body a, e => andThen (eval r a e) fun v => caught r (eval r body [v])
  | .over, _ => stop .limit

/-- A whole run. `build` forgets nothing when it fails, so that whoever repairs a model sees all at once. The caller of the program hears of
the failure that it ends by -/
def run (r : Rule) (x : Expr) : Except Why Val × St :=
  match eval r x [] {} with
  | (.ok (.err k), s) => (.error (.fail k), (answer k s).2)
  | other => other

/-! ## What the end tells -/

/-- Each place once -/
def once : List Nat → List Nat
  | [] => []
  | p :: rest => if p ∈ once rest then once rest else p :: once rest

/-- The failures without an answer -/
def leftOver (s : St) : List Mark := s.marks.filter (·.how.isLeft)

/-- A line for each place, with how many failures of it have no answer -/
def lines (s : St) : List (Nat × Nat) :=
  (once ((leftOver s).map Mark.place)).map fun p => (p, (leftOver s).countP fun m => m.place == p)

/-- What is printed: the first lines, and how many places more there are -/
def printed (most : Nat) (s : St) : List (Nat × Nat) × Nat := ((lines s).take most, (lines s).length - most)

theorem mem_once {l : List Nat} {p : Nat} : p ∈ once l ↔ p ∈ l := by
  induction l with
  | nil => simp [once]
  | cons q rest ih =>
    simp only [once, List.mem_cons]
    split
    · rename_i h
      exact ⟨fun hp => .inr (ih.mp hp), fun hp => hp.elim (fun e => e ▸ h) ih.mpr⟩
    · rw [List.mem_cons, ih]

theorem once_nodup (l : List Nat) : (once l).Nodup := by
  induction l with
  | nil => simp [once]
  | cons q rest ih =>
    simp only [once]
    split
    · exact ih
    · rename_i h; exact List.nodup_cons.mpr ⟨h, ih⟩

theorem no_longer {l : List Nat} (h : l.Nodup) : ∀ {m : List Nat}, (∀ p ∈ l, p ∈ m) → l.length ≤ m.length := by
  induction l with
  | nil => simp
  | cons p rest ih =>
    intro m hm
    rw [List.nodup_cons] at h
    have hp : p ∈ m := hm p (by simp)
    have := ih h.2 (m := m.erase p) fun q hq => (List.mem_erase_of_ne (fun (e : q = p) => h.1 (e ▸ hq))).mpr (hm q (by simp [hq]))
    rw [List.length_erase_of_mem hp] at this
    have := List.length_pos_of_mem hp
    simp only [List.length_cons]; omega

/-- A failure without an answer has a line of its place, which counts it -/
theorem left_has_a_line {s : St} {k : Nat} {m : Mark} (hk : s.marks[k]? = some m) (hl : m.how.isLeft = true) :
    ∃ n, (m.place, n) ∈ lines s ∧ 0 < n := by
  have hm : m ∈ leftOver s := List.mem_filter.mpr ⟨List.mem_of_getElem? hk, hl⟩
  refine ⟨_, List.mem_map.mpr ⟨m.place, mem_once.mpr (List.mem_map.mpr ⟨m, hm, rfl⟩), rfl⟩, ?_⟩
  exact List.countP_pos_iff.mpr ⟨m, hm, by simp⟩

/-- No place goes missing where the lines are cut: those that are not there are counted -/
theorem cut_is_counted (most : Nat) (s : St) :
    (printed most s).1.length + (printed most s).2 = (lines s).length ∧ (printed most s).1.length ≤ most := by
  simp only [printed, List.length_take]; omega

/-! ## Which failures are on their way -/

def How.isThrown : How → Bool
  | .thrown _ => true
  | _ => false

def thrown (s : St) (k : Nat) : Prop := ∃ m, s.marks[k]? = some m ∧ m.how.isThrown = true

/-- Each mark of the second is one of the first at the same number, from the same place, and on its way only if that was -/
def Quiet (s t : St) : Prop :=
  ∀ (k : Nat) (x : Mark), t.marks[k]? = some x → ∃ m, s.marks[k]? = some m ∧ x.place = m.place ∧ (x.how.isThrown = true → m.how.isThrown = true)

theorem Quiet.trans {s t u : St} (h : Quiet s t) (g : Quiet t u) : Quiet s u := by
  intro k x hx
  obtain ⟨y, hy, h1, h2⟩ := g k x hx
  obtain ⟨m, hm, h3, h4⟩ := h k y hy
  exact ⟨m, hm, h1.trans h3, h4 ∘ h2⟩

theorem at_modify {l : List Mark} {n k : Nat} {f : Mark → Mark} {x : Mark} (h : (l.modify n f)[k]? = some x) :
    ∃ m, l[k]? = some m ∧ x = if n = k then f m else m := by
  simp only [List.getElem?_modify, Option.map_eq_map] at h
  obtain ⟨m, hm, he⟩ := Option.map_eq_some_iff.mp h
  exact ⟨m, hm, he.symm⟩

theorem Quiet.change {s : St} {n c : Nat} {f : Mark → Mark}
    (hf : ∀ m, (f m).place = m.place ∧ ((f m).how.isThrown = true → m.how.isThrown = true)) :
    Quiet s { marks := s.marks.modify n f, count := c } := by
  intro k x hx
  obtain ⟨m, hm, rfl⟩ := at_modify hx
  refine ⟨m, hm, ?_⟩
  split
  · exact hf m
  · exact ⟨rfl, id⟩

theorem Quiet.hear {s : St} {k : Nat} : Quiet s (s.hear k) := .change fun _ => ⟨rfl, by simp [How.hear, How.isThrown]⟩

theorem at_forget {s : St} {n k i : Nat} {x : Mark} (h : (s.forget n k).marks[i]? = some x) :
    ∃ m, s.marks[i]? = some m ∧ x = if i ≠ k ∧ m.how.waitsFrom n = true then { m with how := .named, instead := some k } else m := by
  simp only [St.forget, List.getElem?_mapIdx] at h
  obtain ⟨m, hm, he⟩ := Option.map_eq_some_iff.mp h
  exact ⟨m, hm, he.symm⟩

theorem Quiet.forget {s : St} {n k : Nat} : Quiet s (s.forget n k) := by
  intro i x hx
  obtain ⟨m, hm, rfl⟩ := at_forget hx
  refine ⟨m, hm, ?_⟩
  split
  · exact ⟨rfl, by simp [How.isThrown]⟩
  · exact ⟨rfl, id⟩

theorem handOut_now {s : St} {n k : Nat} : s.handOut now n k = (s.forget n k).hear k := rfl

theorem Quiet.handOut {s : St} {n k : Nat} : Quiet s (s.handOut now n k) := handOut_now ▸ Quiet.forget.trans Quiet.hear

/-- The one that comes out is not on its way any more -/
theorem handOut_left {s : St} {n k : Nat} : ¬ thrown (s.handOut now n k) k := by
  rintro ⟨x, hx, ht⟩
  rw [handOut_now] at hx
  obtain ⟨m, _, rfl⟩ := at_modify hx
  simp [How.hear, How.isThrown] at ht

/-- Only the failure that ends a step is on its way when the step is over, and each new mark has a place out of `ps` -/
def Clean (ps : List Nat) (m : Flow α) : Prop := ∀ s,
  (∀ k, thrown (m s).2 k → thrown s k ∨ ∃ v, (m s).1 = .error v ∧ v = .fail k)
  ∧ ∀ x ∈ (m s).2.marks, x.place ∈ ps ∨ x.place ∈ s.marks.map Mark.place

theorem Clean.more {ps qs} {m : Flow α} (h : Clean ps m) (hs : ∀ p ∈ ps, p ∈ qs) : Clean qs m :=
  fun s => ⟨(h s).1, fun x hx => ((h s).2 x hx).imp (hs _) id⟩

theorem Quiet.places {s t : St} (h : Quiet s t) {x : Mark} (hx : x ∈ t.marks) : x.place ∈ s.marks.map Mark.place := by
  obtain ⟨k, hk⟩ := List.mem_iff_getElem?.mp hx
  obtain ⟨m, hm, he, _⟩ := h k x hk
  exact List.mem_map.mpr ⟨m, List.mem_of_getElem? hm, he.symm⟩

theorem Quiet.thrown {s t : St} (h : Quiet s t) {k : Nat} (ht : thrown t k) : thrown s k := by
  obtain ⟨x, hx, ht⟩ := ht
  obtain ⟨m, hm, _, h3⟩ := h k x hx
  exact ⟨m, hm, h3 ht⟩

theorem Clean.quiet {ps} {m : Flow α} (h : ∀ s, Quiet s (m s).2) : Clean ps m :=
  fun s => ⟨fun _ ht => .inl ((h s).thrown ht), fun _ hx => .inr ((h s).places hx)⟩

theorem Quiet.same {s : St} : Quiet s s := by intro k x hx; exact ⟨x, hx, rfl, id⟩

theorem Clean.value {ps} {v : α} : Clean ps (value v) := .quiet fun _ => .same
theorem Clean.stop {ps w} : Clean ps (stop w : Flow α) := .quiet fun _ => .same
theorem Quiet.answer {s : St} {n : Nat} : Quiet s (answer n s).2 := .change fun _ => ⟨rfl, by simp [How.isThrown]⟩
theorem Clean.answer {ps n} : Clean ps (answer n) := .quiet fun _ => .answer
theorem Clean.print {ps n} : Clean ps (print n) := .quiet fun _ => .change fun _ => ⟨rfl, id⟩
theorem Clean.hearing {ps n} : Clean ps (hearing n) := .quiet fun _ => .hear

theorem Clean.andThen {ps} {m : Flow α} {f : α → Flow β} (hm : Clean ps m) (hf : ∀ v, Clean ps (f v)) : Clean ps (andThen m f) := by
  intro s
  obtain ⟨h1, h2⟩ := hm s
  unfold Marked.andThen
  rcases hs : m s with ⟨r, s1⟩
  rw [hs] at h1 h2
  cases r with
  | error w =>
    refine ⟨fun k h => ?_, h2⟩
    rcases h1 k h with h3 | ⟨v, h3, h4⟩
    · exact .inl h3
    · exact .inr ⟨v, by simpa using h3, h4⟩
  | ok v =>
    refine ⟨fun k h => ?_, fun x hx => ?_⟩
    · rcases (hf v s1).1 k h with h3 | h3
      · rcases h1 k h3 with h4 | ⟨w, h4, _⟩
        · exact .inl h4
        · simp at h4
      · exact .inr h3
    · rcases (hf v s1).2 x hx with h3 | h3
      · exact .inl h3
      · obtain ⟨y, hy, he⟩ := List.mem_map.mp h3
        exact he ▸ h2 y hy

theorem Clean.forAll {ps} {f : Nat → Flow Unit} (h : ∀ k, Clean ps (f k)) : ∀ l, Clean ps (forAll f l)
  | [] => .value
  | k :: rest => .andThen (h k) fun _ => Clean.forAll h rest

theorem Clean.rounds {ps} {body : Flow Val} (h : Clean ps body) : ∀ n, Clean ps (rounds body n)
  | 0 => .value
  | n + 1 => .andThen h fun _ => .andThen (Clean.rounds h n) fun _ => .value

theorem Clean.throw {ps n} : Clean ps (Marked.andThen (Marked.throw n) fun _ => Marked.stop (.fail n) : Flow Val) := by
  intro s
  constructor
  · rintro k ⟨x, hx, ht⟩
    obtain ⟨m, hm, rfl⟩ := at_modify (l := s.marks) hx
    by_cases he : n = k
    · exact .inr ⟨_, rfl, by rw [he]⟩
    · exact .inl ⟨m, hm, by simpa [he] using ht⟩
  · intro x hx
    obtain ⟨k, hk⟩ := List.mem_iff_getElem?.mp hx
    obtain ⟨m, hm, rfl⟩ := at_modify (l := s.marks) hk
    refine .inr (List.mem_map.mpr ⟨m, List.mem_of_getElem? hm, ?_⟩)
    split <;> rfl

theorem Clean.caught {ps} {m : Flow Val} (h : Clean ps m) : Clean ps (caught now m) := by
  intro s
  obtain ⟨h1, h2⟩ := h s
  unfold Marked.caught
  rcases hs : m s with ⟨r, s1⟩
  rw [hs] at h1 h2
  have places : ∀ n, ∀ x ∈ (s1.handOut now s.count n).marks, x.place ∈ ps ∨ x.place ∈ s.marks.map Mark.place := by
    intro n x hx
    obtain ⟨y, hy, he⟩ := List.mem_map.mp (Quiet.handOut.places hx)
    exact he ▸ h2 y hy
  rcases r with (n | _ | _) | (_ | n | _ | _)
  case error.fail =>
    refine ⟨fun k hk => ?_, places n⟩
    rcases h1 k (Quiet.handOut.thrown hk) with h4 | ⟨w, h4, h5⟩
    · exact .inl h4
    · -- the failure that comes out has its mark taken back
      simp only [Except.error.injEq] at h4
      subst h4; cases h5
      exact absurd hk handOut_left
  case ok.err =>
    refine ⟨fun k hk => ?_, places n⟩
    rcases h1 k (Quiet.handOut.thrown hk) with h4 | ⟨w, h4, _⟩
    · exact .inl h4
    · simp at h4
  all_goals exact ⟨h1, h2⟩

theorem Clean.made {x : Mark} {c : St → Nat} {v : St → Val} (hx : x.how.isThrown = false) :
    Clean [x.place] (fun s => (.ok (v s), { marks := s.marks ++ [x], count := c s })) := by
  refine fun s => ⟨fun k h => ?_, fun y hy => ?_⟩
  · obtain ⟨m, hm, ht⟩ := h
    simp only [List.getElem?_append] at hm
    split at hm
    · exact .inl ⟨m, hm, ht⟩
    · rw [List.getElem?_singleton] at hm
      split at hm <;> simp at hm
      subst hm; simp [hx] at ht
  · simp only [List.mem_append, List.mem_singleton] at hy
    rcases hy with hy | hy
    · exact .inr (List.mem_map_of_mem hy)
    · subst hy; exact .inl (by simp)

theorem Clean.makes {p : Nat} {x : St → Mark} {c : St → Nat} {v : St → Val} (hp : ∀ s, (x s).place = p)
    (hx : ∀ s, (x s).how.isThrown = false) : Clean [p] (fun s => (.ok (v s), { marks := s.marks ++ [x s], count := c s })) := by
  intro s
  have h := Clean.made (x := x s) (c := fun _ => c s) (v := fun _ => v s) (hx s) s
  refine ⟨h.1, fun y hy => ?_⟩
  have h := h.2 y hy
  rw [hp s] at h
  exact h

theorem clean : ∀ x e, Clean x.places (eval now x e) := by
  intro x
  induction x with
  | num => exact fun _ => .value
  | var i => intro e; simp only [eval]; split <;> first | exact .value | exact .stop
  | bad p => exact fun _ => .makes (fun _ => rfl) (fun _ => rfl)
  | fault p => exact fun _ => .makes (fun _ => rfl) (fun _ => rfl)
  | again a iha => exact fun e => .andThen (iha e) fun v => by cases v <;> first | exact .hearing | exact .stop
  | bind a b iha ihb =>
    exact fun e => .andThen ((iha e).more (by simp +contextual [Expr.places])) fun v => (ihb _).more (by simp +contextual [Expr.places])
  | try_ a iha => exact fun e => .andThen (iha e) fun v => by cases v <;> first | exact .throw | exact .value
  | onRes a b c iha ihb ihc =>
    exact fun e => .andThen ((iha e).more (by simp +contextual [Expr.places])) fun v => by
      cases v <;> first
        | exact .andThen .answer fun _ => (ihc _).more (by simp +contextual [Expr.places])
        | exact (ihb _).more (by simp +contextual [Expr.places])
  | giveUp a b iha ihb =>
    exact fun e => .andThen ((iha e).more (by simp +contextual [Expr.places])) fun v =>
      .andThen (.forAll (fun _ => .answer) _) fun _ => (ihb e).more (by simp +contextual [Expr.places])
  | say a b iha ihb =>
    exact fun e => .andThen ((iha e).more (by simp +contextual [Expr.places])) fun v =>
      .andThen (.forAll (fun _ => .print) _) fun _ => (ihb e).more (by simp +contextual [Expr.places])
  | ite c a b ihc iha ihb =>
    exact fun e => .andThen ((ihc e).more (by simp +contextual [Expr.places])) fun v => by
      split <;> first
        | exact (ihb e).more (by simp +contextual [Expr.places])
        | exact (iha e).more (by simp +contextual [Expr.places])
        | exact .stop
  | pair a b iha ihb =>
    exact fun e => .andThen ((iha e).more (by simp +contextual [Expr.places])) fun _ =>
      .andThen ((ihb e).more (by simp +contextual [Expr.places])) fun _ => .value
  | at_ a i iha =>
    exact fun e => .andThen (iha e) fun v => by
      cases v <;> first
        | exact .stop
        | (dsimp only; split <;> first | exact .value | exact .stop)
  | upTo n b ihb => exact fun e => .andThen (.rounds (ihb e) n) fun _ => .value
  | call body a ih iha =>
    exact fun e => .andThen ((iha e).more (by simp +contextual [Expr.places])) fun v =>
      (Clean.caught (ih [v])).more (by simp +contextual [Expr.places])
  | over => exact fun _ => .stop

/-! ## Nothing that is forgotten can be reached -/

mutual
/-- The failures of a value, and whether each is in a `Result`. A `Fault` that a `match` took out is not -/
def Val.items : Val → List (Nat × Bool)
  | .num _ => []
  | .fault k => [(k, false)]
  | .err k => [(k, true)]
  | .list l => itemsOf l
def itemsOf : List Val → List (Nat × Bool)
  | [] => []
  | v :: l => v.items ++ itemsOf l
end

/-- The failure has a mark. One in a `Result` waits since before the number `n`, or a `match` or a name with `_` took it once -/
def Good (n : Nat) (s : St) (x : Nat × Bool) : Prop :=
  ∃ m, s.marks[x.1]? = some m ∧ (x.2 = true → m.seen = true ∨ ∃ i, i < n ∧ m.how.since = some i)

/-- All numbers were given out -/
def Within (s : St) : Prop := ∀ (k : Nat) (m : Mark), s.marks[k]? = some m → ∀ i, m.how.since = some i → i < s.count

/-- Whatever was good stays good, and what comes out of a step is good, if that holds for what goes in -/
structure Goes (has : α → List (Nat × Bool)) (s : St) (r : Except Why α × St) : Prop where
  within : Within r.2
  grows : s.count ≤ r.2.count
  stays : ∀ n, n ≤ s.count → ∀ x, Good n s x → Good n r.2 x
  gives : ∀ v, r.1 = .ok v → ∀ x ∈ has v, Good r.2.count r.2 x
  fails : ∀ k, r.1 = .error (.fail k) → Good r.2.count r.2 (k, false)

def Reach (has : α → List (Nat × Bool)) (known : List (Nat × Bool)) (m : Flow α) : Prop :=
  ∀ s, Within s → (∀ x ∈ known, Good s.count s x) → Goes has s (m s)

theorem Good.more {n n' s x} (h : Good n s x) (hn : n ≤ n') : Good n' s x := by
  obtain ⟨m, hm, h⟩ := h
  exact ⟨m, hm, fun hx => (h hx).imp id fun ⟨i, hi, he⟩ => ⟨i, Nat.lt_of_lt_of_le hi hn, he⟩⟩

theorem Reach.fewer {has : α → List (Nat × Bool)} {l known} {m : Flow α} (h : Reach has l m) (hl : ∀ k ∈ l, k ∈ known) : Reach has known m :=
  fun s hw hs => h s hw fun k hk => hs k (hl k hk)

theorem Reach.andThen {has : α → List (Nat × Bool)} {out : β → List (Nat × Bool)} {known} {m : Flow α} {f : α → Flow β}
    (hm : Reach has known m) (hf : ∀ v, Reach out (has v ++ known) (f v)) : Reach out known (andThen m f) := by
  intro s hw hs
  have h := hm s hw hs
  unfold Marked.andThen
  rcases he : m s with ⟨r, s1⟩
  rw [he] at h
  cases r with
  | error w => exact ⟨h.within, h.grows, h.stays, fun v hv => by simp at hv, fun k hk => h.fails k (by simpa using hk)⟩
  | ok v =>
    have g := hf v s1 h.within fun x hx => (List.mem_append.mp hx).elim (h.gives v rfl x) fun hx =>
      (h.stays _ (Nat.le_refl _) x (hs x hx)).more h.grows
    exact ⟨g.within, Nat.le_trans h.grows g.grows,
      fun n hn x hx => g.stays n (Nat.le_trans hn h.grows) x (h.stays n hn x hx), g.gives, g.fails⟩

theorem Reach.value {has : α → List (Nat × Bool)} {known} {v : α} (h : ∀ k ∈ has v, k ∈ known) : Reach has known (value v) := by
  refine fun s hw hs => ⟨hw, Nat.le_refl _, fun _ _ _ hx => hx, fun w hw k hk => ?_, fun k hk => by simp [Marked.value] at hk⟩
  simp only [Marked.value, Except.ok.injEq] at hw
  exact hs k (h k (hw ▸ hk))

/-- The end by a limit, or by a failure that is known -/
theorem Reach.stop {has : α → List (Nat × Bool)} {known w} (h : ∀ k, w = .fail k → ∃ b, (k, b) ∈ known) : Reach has known (stop w) := by
  refine fun s hw hs => ⟨hw, Nat.le_refl _, fun _ _ _ hx => hx, fun v hv => by simp [Marked.stop] at hv, fun k hk => ?_⟩
  simp only [Marked.stop, Except.error.injEq] at hk
  obtain ⟨b, hb⟩ := h k hk
  obtain ⟨m, hm, _⟩ := hs _ hb
  exact ⟨m, hm, by simp⟩

theorem at_change {l : List Mark} {n k : Nat} {f : Mark → Mark} {m : Mark} (h : l[k]? = some m) :
    (l.modify n f)[k]? = some (if n = k then f m else m) := by
  simp [List.getElem?_modify, h]

abbrev nothing : Unit → List (Nat × Bool) := fun _ => []

/-- A change of one mark that keeps its number, or notes that it was taken -/
theorem Reach.change {known} {k : Nat} {f : Mark → Mark} (h1 : ∀ m i, (f m).how.since = some i → m.how.since = some i)
    (h2 : ∀ m, m.seen = true → (f m).seen = true) (h3 : ∀ m, (f m).seen = true ∨ (f m).how.since = m.how.since) :
    Reach nothing known (fun s => (.ok (), s.change k f)) := by
  refine fun s hw _ => ⟨?_, Nat.le_refl _, ?_, fun _ _ _ hk => by simp at hk, fun k hk => by simp at hk⟩
  · intro j x hx i hi
    obtain ⟨m, hm, rfl⟩ := at_modify (l := s.marks) hx
    split at hi
    · exact hw j m hm i (h1 m i hi)
    · exact hw j m hm i hi
  · rintro n _ ⟨j, b⟩ ⟨m, hm, h⟩
    refine ⟨_, at_change (l := s.marks) hm, fun hb => ?_⟩
    split
    · rcases h hb with h | ⟨i, hi, he⟩
      · exact .inl (h2 m h)
      · exact (h3 m).imp id fun h => ⟨i, hi, h.trans he⟩
    · exact h hb

theorem Reach.answer {known k} : Reach nothing known (answer k) :=
  .change (by simp [How.since]) (by simp) (by simp)
theorem Reach.print {known k} : Reach nothing known (print k) :=
  .change (fun _ _ h => h) (fun _ h => h) (fun _ => .inr rfl)
theorem Reach.throw {known k} : Reach nothing known (throw k) :=
  .change (fun _ _ h => h) (fun _ h => h) (fun _ => .inr rfl)

theorem Reach.forAll {known} {f : Nat → Flow Unit} (h : ∀ k, Reach nothing known (f k)) : ∀ l, Reach nothing known (forAll f l)
  | [] => .value (by simp)
  | k :: rest => .andThen (h k) fun _ => (Reach.forAll h rest).fewer (by simp)

theorem Reach.rounds {known} {body : Flow Val} (h : Reach Val.items known body) : ∀ n, Reach itemsOf known (rounds body n)
  | 0 => .value (by simp [itemsOf])
  | n + 1 => .andThen h fun v => .andThen ((Reach.rounds h n).fewer fun _ hx => List.mem_append.mpr (.inr hx)) fun l =>
      .value (by simp only [itemsOf, List.mem_append]; intro k hk; exact hk.elim (.inr ∘ .inl) .inl)

theorem since_hear {h : How} {n : Nat} : (h.hear n).since = some (h.since.getD n) := rfl

theorem goes_hear {s : St} {k : Nat} (hw : Within s) (hk : ∃ m, s.marks[k]? = some m) :
    Goes Val.items s (.ok (.err k), s.hear k) := by
  obtain ⟨own, hown⟩ := hk
  refine ⟨?_, Nat.le_succ _, ?_, ?_, fun k hk => by simp at hk⟩
  · intro j x hx i hi
    obtain ⟨m, hm, rfl⟩ := at_modify (l := s.marks) hx
    show i < s.count + 1
    split at hi
    · simp only [since_hear, Option.some.injEq] at hi
      cases hs : m.how.since with
      | none => rw [hs, Option.getD_none] at hi; omega
      | some i' => rw [hs, Option.getD_some] at hi; have := hw j m hm i' hs; omega
    · exact Nat.lt_succ_of_lt (hw j m hm i hi)
  · rintro n _ ⟨j, b⟩ ⟨m, hm, h⟩
    refine ⟨_, at_change (l := s.marks) hm, fun hb => ?_⟩
    split
    · rcases h hb with h | ⟨i, hi, he⟩
      · exact .inl h
      · exact .inr ⟨i, hi, by simp [since_hear, he]⟩
    · exact h hb
  · intro v hv x hx
    simp only [Except.ok.injEq] at hv
    subst hv
    simp only [Val.items, List.mem_singleton] at hx
    subst hx
    refine ⟨_, at_change (l := s.marks) hown, fun _ => .inr ⟨own.how.since.getD s.count, ?_, by simp [since_hear]⟩⟩
    show _ < s.count + 1
    cases hs : own.how.since with
    | none => exact Nat.lt_succ_self _
    | some i => exact Nat.lt_succ_of_lt (hw k own hown i hs)

theorem forget_at {s : St} {n k i : Nat} {m : Mark} (h : s.marks[i]? = some m) :
    (s.forget n k).marks[i]? = some (if i ≠ k ∧ m.how.waitsFrom n = true then { m with how := .named, instead := some k } else m) := by
  simp only [St.forget, List.getElem?_mapIdx, h, Option.map_some]

/-- What waited before a call began stays as it was, so the caller loses nothing that it had -/
theorem forget_stays {s : St} {n n' k : Nat} (hn : n' ≤ n) {x : Nat × Bool} (h : Good n' s x) : Good n' (s.forget n k) x := by
  obtain ⟨m, hm, h⟩ := h
  refine ⟨_, forget_at hm, fun hb => ?_⟩
  split
  · rename_i hk
    rcases h hb with h | ⟨i, hi, he⟩
    · exact .inl h
    · simp [How.waitsFrom, he] at hk; omega
  · exact h hb

theorem forget_within {s : St} {n k : Nat} (h : Within s) : Within (s.forget n k) := by
  intro j x hx i hi
  obtain ⟨m, hm, rfl⟩ := at_forget hx
  split at hi
  · simp [How.since] at hi
  · exact h j m hm i hi

theorem Reach.caught {known} {m : Flow Val} (h : Reach Val.items known m) : Reach Val.items known (caught now m) := by
  intro s hw hs
  have h := h s hw hs
  unfold Marked.caught
  rcases he : m s with ⟨r, s1⟩
  rw [he] at h
  have out : ∀ k, (∃ m, s1.marks[k]? = some m) → Goes Val.items s (.ok (.err k), s1.handOut now s.count k) := by
    intro k ⟨m, hm⟩
    obtain ⟨m', hm', _⟩ := forget_stays (n := s.count) (k := k) (Nat.zero_le _) (x := (k, false)) ⟨m, hm, by simp⟩
    have g := goes_hear (forget_within (n := s.count) (k := k) h.within) ⟨m', hm'⟩
    exact ⟨g.within, Nat.le_trans h.grows g.grows,
      fun n hn x hx => g.stays n (Nat.le_trans hn h.grows) x (forget_stays hn (h.stays n hn x hx)), g.gives, g.fails⟩
  rcases r with (n | _ | _) | (_ | n | _ | _)
  case error.fail => obtain ⟨m, hm, _⟩ := h.fails n rfl; exact out n ⟨m, hm⟩
  case ok.err => obtain ⟨m, hm, _⟩ := h.gives _ rfl (n, true) (by simp [Val.items]); exact out n ⟨m, hm⟩
  all_goals exact h

theorem Reach.makes {known} {x : St → Mark} {v : St → Val} {c : St → Nat} (hc : ∀ s, s.count ≤ c s)
    (hx : ∀ s i, (x s).how.since = some i → i < c s) (hv : ∀ s, ∀ y ∈ (v s).items, y.1 = s.marks.length ∧ (y.2 = true → (x s).how.since ≠ none)) :
    Reach Val.items known (fun s => (.ok (v s), { marks := s.marks ++ [x s], count := c s })) := by
  intro s hw _
  dsimp only
  refine ⟨?_, hc s, ?_, ?_, fun k hk => by simp at hk⟩
  · intro j y hy i hi
    simp only [List.getElem?_append] at hy
    split at hy
    · exact Nat.lt_of_lt_of_le (hw j y hy i hi) (hc s)
    · rw [List.getElem?_singleton] at hy
      split at hy <;> simp at hy
      subst hy
      exact hx s i hi
  · rintro n _ ⟨j, b⟩ ⟨m, hm, h⟩
    have hj : j < s.marks.length := (List.getElem?_eq_some_iff.mp hm).1
    exact ⟨m, by simpa [List.getElem?_append, hj] using hm, h⟩
  · intro w hw' y hy
    simp only [Except.ok.injEq] at hw'
    subst hw'
    obtain ⟨h1, h2⟩ := hv s y hy
    refine ⟨x s, by simp [h1], fun hb => .inr ?_⟩
    cases hs : (x s).how.since with
    | none => exact absurd hs (h2 hb)
    | some i => exact ⟨i, hx s i hs, rfl⟩

theorem mem_itemsOf {l : List Val} {v : Val} (hv : v ∈ l) {k : Nat × Bool} (hk : k ∈ v.items) : k ∈ itemsOf l := by
  induction l with
  | nil => simp at hv
  | cons w rest ih =>
    simp only [itemsOf, List.mem_append]
    rcases List.mem_cons.mp hv with h | h
    · exact .inl (h ▸ hk)
    · exact .inr (ih h)

/-- Each failure in a `Result` that a program can still get to waits for its answer, or a `match` or a name with `_` took it, whatever calls
failed before and whatever they forgot. It holds for each step of a program, as each is an expression by itself -/
theorem reached_is_good : ∀ x e, Reach Val.items (itemsOf e) (eval now x e) := by
  intro x
  induction x with
  | num => exact fun _ => .value (by simp [Val.items])
  | var i =>
    intro e; simp only [eval]
    split
    · rename_i v h; exact .value fun k hk => mem_itemsOf (List.mem_of_getElem? h) hk
    · exact .stop (by simp)
  | bad p =>
    exact fun _ => .makes (fun _ => Nat.le_succ _) (fun s i h => by simp only [How.since, Option.some.injEq] at h; omega)
      (by simp [Val.items, How.since])
  | fault p =>
    exact fun _ => .makes (fun _ => Nat.le_refl _) (by simp [How.since]) (by simp [Val.items])
  | again a iha =>
    exact fun e => .andThen (iha e) fun v => by
      cases v
      case fault k =>
        intro s hw hs
        obtain ⟨m, hm, _⟩ := hs (k, false) (by simp [Val.items])
        exact goes_hear hw ⟨m, hm⟩
      all_goals exact .stop (by simp)
  | bind a b iha ihb => exact fun e => .andThen (iha e) fun v => (ihb (v :: e)).fewer (by simp [itemsOf])
  | try_ a iha =>
    exact fun e => .andThen (iha e) fun v => by
      cases v
      case err k => exact .andThen .throw fun _ => .stop fun j hj => ⟨true, by cases hj; simp [Val.items]⟩
      all_goals exact .value fun k hk => List.mem_append.mpr (.inl hk)
  | onRes a b c iha ihb ihc =>
    exact fun e => .andThen (iha e) fun v => by
      cases v
      case err k =>
        -- the `Fault` has the mark of the `Result` that it was in
        intro s hw hs
        refine Reach.andThen (known := (k, false) :: itemsOf e) .answer (fun _ => (ihc _).fewer (by simp [itemsOf, Val.items])) s hw ?_
        intro x hx
        rcases List.mem_cons.mp hx with rfl | hx
        · obtain ⟨m, hm, _⟩ := hs (k, true) (by simp [Val.items])
          exact ⟨m, hm, by simp⟩
        · exact hs x (List.mem_append.mpr (.inr hx))
      all_goals exact (ihb _).fewer (by simp [itemsOf])
  | giveUp a b iha ihb =>
    exact fun e => .andThen (iha e) fun v => .andThen (.forAll (fun _ => .answer) _) fun _ => (ihb e).fewer (by simp +contextual)
  | say a b iha ihb =>
    exact fun e => .andThen (iha e) fun v => .andThen (.forAll (fun _ => .print) _) fun _ => (ihb e).fewer (by simp +contextual)
  | ite c a b ihc iha ihb =>
    exact fun e => .andThen (ihc e) fun v => by
      split <;> first
        | exact (ihb e).fewer (by simp +contextual)
        | exact (iha e).fewer (by simp +contextual)
        | exact .stop (by simp)
  | pair a b iha ihb =>
    exact fun e => .andThen (iha e) fun x => .andThen ((ihb e).fewer fun _ hx => List.mem_append.mpr (.inr hx)) fun y =>
      .value (by
        simp only [Val.items, itemsOf, List.mem_append, List.append_nil]
        intro k hk; exact hk.elim (.inr ∘ .inl) .inl)
  | at_ a i iha =>
    exact fun e => .andThen (iha e) fun v => by
      cases v <;> first
        | exact .stop (by simp)
        | (dsimp only
           split
           · rename_i h
             exact .value fun k hk => List.mem_append.mpr (.inl (by simpa only [Val.items] using mem_itemsOf (List.mem_of_getElem? h) hk))
           · exact .stop (by simp))
  | upTo n b ihb =>
    exact fun e => .andThen (.rounds (ihb e) n) fun l => .value fun k hk => List.mem_append.mpr (.inl (by simpa only [Val.items] using hk))
  | call body a ih iha => exact fun e => .andThen (iha e) fun v => .caught ((ih [v]).fewer fun _ hx => List.mem_append.mpr (.inl (by simpa [itemsOf] using hx)))
  | over => exact fun _ => .stop (by simp)

/-! ## Each failure has an answer -/

/-- A failure that does not wait was taken, or another one came out of its call, or it is a `Fault` that was never in a `Result` -/
def Mark.isToldBy (m : Mark) : Prop := m.how = .named → m.seen = true ∨ m.instead ≠ none ∨ m.heard = false

def Told (s : St) : Prop := ∀ (k : Nat) (m : Mark), s.marks[k]? = some m → m.isToldBy

def Keeps (m : Flow α) : Prop := ∀ s, Told s → Told (m s).2

theorem Keeps.value {v : α} : Keeps (value v) := fun _ h => h
theorem Keeps.stop {w} : Keeps (stop w : Flow α) := fun _ h => h

theorem Keeps.andThen {m : Flow α} {f : α → Flow β} (hm : Keeps m) (hf : ∀ v, Keeps (f v)) : Keeps (andThen m f) := by
  intro s hs
  have h1 := hm s hs
  unfold Marked.andThen
  rcases he : m s with ⟨r, s1⟩
  rw [he] at h1
  cases r with
  | error w => exact h1
  | ok v => exact hf v s1 h1

theorem Told.change {s : St} {n c : Nat} {f : Mark → Mark} (h : Told s) (hf : ∀ m, m.isToldBy → (f m).isToldBy) :
    Told { marks := s.marks.modify n f, count := c } := by
  intro k x hx
  obtain ⟨m, hm, rfl⟩ := at_modify hx
  split
  · exact hf m (h k m hm)
  · exact h k m hm

theorem Keeps.answer {k} : Keeps (answer k) := fun _ h => h.change fun _ _ _ => .inl rfl
theorem Keeps.throw {k} : Keeps (throw k) := fun _ h => h.change fun _ _ h => by simp [How.throw] at h
theorem Keeps.print {k} : Keeps (print k) := fun _ h => h.change fun _ h => h

theorem Keeps.forAll {f : Nat → Flow Unit} (h : ∀ k, Keeps (f k)) : ∀ l, Keeps (forAll f l)
  | [] => .value
  | k :: rest => .andThen (h k) fun _ => Keeps.forAll h rest

theorem Keeps.rounds {body : Flow Val} (h : Keeps body) : ∀ n, Keeps (rounds body n)
  | 0 => .value
  | n + 1 => .andThen h fun _ => .andThen (Keeps.rounds h n) fun _ => .value

theorem Told.hear {s : St} {k : Nat} (h : Told s) : Told (s.hear k) := h.change fun _ _ h => by simp [How.hear] at h

theorem Told.forget {s : St} {n k : Nat} (h : Told s) : Told (s.forget n k) := by
  intro i x hx
  obtain ⟨m, hm, rfl⟩ := at_forget hx
  split
  · exact fun _ => .inr (.inl (by simp))
  · exact h i m hm

theorem Keeps.caught {m : Flow Val} (h : Keeps m) : Keeps (caught now m) := by
  intro s hs
  have h1 := h s hs
  unfold Marked.caught
  rcases he : m s with ⟨r, s1⟩
  rw [he] at h1
  rcases r with (n | _ | _) | (_ | n | _ | _)
  case error.fail => exact h1.forget.hear
  case ok.err => exact h1.forget.hear
  all_goals exact h1

theorem Told.made {s : St} {x : Mark} {c : Nat} (h : Told s) (hx : x.isToldBy) : Told { marks := s.marks ++ [x], count := c } := by
  intro k m hm
  simp only [List.getElem?_append] at hm
  split at hm
  · exact h k m hm
  · rw [List.getElem?_singleton] at hm
    split at hm <;> simp at hm
    exact hm ▸ hx

theorem keeps : ∀ x e, Keeps (eval now x e) := by
  intro x
  induction x with
  | num => exact fun _ => .value
  | var i => intro e; simp only [eval]; split <;> first | exact .value | exact .stop
  | bad p => exact fun _ _ h => h.made (by simp [Mark.isToldBy])
  | fault p => exact fun _ _ h => h.made (by simp [Mark.isToldBy])
  | again a iha =>
    exact fun e => .andThen (iha e) fun v => by cases v <;> first | exact fun _ h => h.hear | exact .stop
  | bind a b iha ihb => exact fun e => .andThen (iha e) fun v => ihb _
  | try_ a iha =>
    exact fun e => .andThen (iha e) fun v => by cases v <;> first | exact .andThen .throw fun _ => .stop | exact .value
  | onRes a b c iha ihb ihc =>
    exact fun e => .andThen (iha e) fun v => by cases v <;> first | exact .andThen .answer fun _ => ihc _ | exact ihb _
  | giveUp a b iha ihb => exact fun e => .andThen (iha e) fun v => .andThen (.forAll (fun _ => .answer) _) fun _ => ihb e
  | say a b iha ihb => exact fun e => .andThen (iha e) fun v => .andThen (.forAll (fun _ => .print) _) fun _ => ihb e
  | ite c a b ihc iha ihb =>
    exact fun e => .andThen (ihc e) fun v => by split <;> first | exact ihb e | exact iha e | exact .stop
  | pair a b iha ihb => exact fun e => .andThen (iha e) fun _ => .andThen (ihb e) fun _ => .value
  | at_ a i iha =>
    exact fun e => .andThen (iha e) fun v => by
      cases v <;> first
        | exact .stop
        | (dsimp only; split <;> first | exact .value | exact .stop)
  | upTo n b ihb => exact fun e => .andThen (.rounds (ihb e) n) fun _ => .value
  | call body a ih iha => exact fun e => .andThen (iha e) fun v => .caught (ih [v])
  | over => exact fun _ => .stop

/-- What there is to say of a failure at the end of a run -/
def Answered (s : St) (k : Nat) : Prop := ∃ m, s.marks[k]? = some m
  ∧ ((∃ n, (m.place, n) ∈ lines s ∧ 0 < n) ∨ m.seen = true ∨ m.instead ≠ none ∨ m.heard = false)

theorem answered {s : St} {k : Nat} (h : k < s.marks.length) (ht : Told s) : thrown s k ∨ Answered s k := by
  obtain ⟨m, hm⟩ : ∃ m, s.marks[k]? = some m := ⟨_, List.getElem?_eq_getElem h⟩
  cases hh : m.how with
  | thrown => exact .inl ⟨m, hm, by simp [hh, How.isThrown]⟩
  | named => exact .inr ⟨m, hm, .inr (ht k m hm hh)⟩
  | left => exact .inr ⟨m, hm, .inl (left_has_a_line hm (by simp [hh, How.isLeft]))⟩

/-- Each failure that a run made ended the run, or the end has a line for its place, or a `match` or a name with `_` took it, or another
failure came out of the call that had it inside, or it is a `Fault` that was never in a `Result`. This holds for every program, also for
one that a limit or a failure ends. By `reached_is_good` nothing that is left of the run can get to one that was forgotten -/
theorem none_without_a_word (x : Expr) (k : Nat) (h : k < (run now x).2.marks.length) :
    (run now x).1 = .error (.fail k) ∨ Answered (run now x).2 k := by
  have hc := (clean x [] {}).1
  have ht := keeps x [] {} (by intro k m hm; simp at hm)
  revert h
  unfold run
  rcases hs : eval now x [] {} with ⟨r, s⟩
  rw [hs] at hc ht
  have start : ∀ k, ¬ thrown {} k := fun k ⟨m, hm, _⟩ => by simp at hm
  rcases r with w | (_ | n | _ | _)
  case ok.err =>
    intro h
    refine .inr ((answered h (Keeps.answer s ht)).resolve_left fun hk => ?_)
    dsimp only at hk
    have hk := Quiet.answer.thrown hk
    rcases hc k hk with hk | ⟨_, hk, _⟩
    · exact start k hk
    · simp at hk
  all_goals
    intro h
    refine (answered h ht).imp (fun hk => ?_) id
    rcases hc k hk with hk | ⟨w, hk, rfl⟩
    · exact absurd hk (start k)
    · exact hk

/-- No mark has been taken by `match` or `_name` -/
def Unseen (s : St) : Prop := ∀ (k : Nat) (m : Mark), s.marks[k]? = some m → m.seen = false

def KeepsUnseen (m : Flow α) : Prop := ∀ s, Unseen s → Unseen (m s).2

theorem KeepsUnseen.value {v : α} : KeepsUnseen (value v) := fun _ h => h
theorem KeepsUnseen.stop {w} : KeepsUnseen (stop w : Flow α) := fun _ h => h

theorem KeepsUnseen.andThen {m : Flow α} {f : α → Flow β} (hm : KeepsUnseen m) (hf : ∀ v, KeepsUnseen (f v)) :
    KeepsUnseen (andThen m f) := by
  intro s hs
  have h1 := hm s hs
  unfold Marked.andThen
  rcases he : m s with ⟨r, s1⟩
  rw [he] at h1
  cases r with
  | error _ => exact h1
  | ok v => exact hf v s1 h1

theorem Unseen.change {s : St} {n c : Nat} {f : Mark → Mark} (h : Unseen s) (hf : ∀ m, m.seen = false → (f m).seen = false) :
    Unseen { marks := s.marks.modify n f, count := c } := by
  intro k x hx
  obtain ⟨m, hm, rfl⟩ := at_modify hx
  split
  · exact hf m (h k m hm)
  · exact h k m hm

theorem KeepsUnseen.throw {k} : KeepsUnseen (throw k) := fun _ h => h.change fun _ h => h
theorem KeepsUnseen.print {k} : KeepsUnseen (print k) := fun _ h => h.change fun _ h => h

theorem KeepsUnseen.forAll {f : Nat → Flow Unit} (h : ∀ k, KeepsUnseen (f k)) : ∀ l, KeepsUnseen (forAll f l)
  | [] => .value
  | k :: rest => .andThen (h k) fun _ => KeepsUnseen.forAll h rest

theorem KeepsUnseen.rounds {body : Flow Val} (h : KeepsUnseen body) : ∀ n, KeepsUnseen (rounds body n)
  | 0 => .value
  | n + 1 => .andThen h fun _ => .andThen (KeepsUnseen.rounds h n) fun _ => .value

theorem Unseen.hear {s : St} {k : Nat} (h : Unseen s) : Unseen (s.hear k) := h.change fun _ h => h

theorem Unseen.forget {s : St} {n k : Nat} (h : Unseen s) : Unseen (s.forget n k) := by
  intro i x hx
  obtain ⟨m, hm, rfl⟩ := at_forget hx
  split
  · exact h i m hm
  · exact h i m hm

theorem KeepsUnseen.caught {m : Flow Val} (h : KeepsUnseen m) : KeepsUnseen (caught now m) := by
  intro s hs
  have h1 := h s hs
  unfold Marked.caught
  rcases he : m s with ⟨r, s1⟩
  rw [he] at h1
  rcases r with (n | _ | _) | (_ | n | _ | _)
  case error.fail => exact h1.forget.hear
  case ok.err => exact h1.forget.hear
  all_goals exact h1

theorem Unseen.made {s : St} {x : Mark} {c : Nat} (h : Unseen s) (hx : x.seen = false) :
    Unseen { marks := s.marks ++ [x], count := c } := by
  intro k m hm
  simp only [List.getElem?_append] at hm
  split at hm
  · exact h k m hm
  · rw [List.getElem?_singleton] at hm
    split at hm <;> simp at hm
    exact hm ▸ hx

/-- Without `match` or `_name`, no expression ever marks a failure as seen (in particular `dbg` never answers one) -/
theorem no_seen_without_answer : ∀ x e, x.hasAnswer = false → KeepsUnseen (eval now x e) := by
  intro x
  induction x with
  | num => exact fun _ _ => .value
  | var i => intro e _; simp only [eval]; split <;> first | exact .value | exact .stop
  | bad p => exact fun _ _ _ h => h.made rfl
  | fault p => exact fun _ _ _ h => h.made rfl
  | again a iha =>
    intro e hx
    exact .andThen (iha e hx) fun v => by cases v <;> first | exact fun _ h => h.hear | exact .stop
  | bind a b iha ihb =>
    intro e hx; simp [Expr.hasAnswer] at hx
    exact .andThen (iha e hx.1) fun _ => ihb _ hx.2
  | try_ a iha =>
    intro e hx
    exact .andThen (iha e hx) fun v => by cases v <;> first | exact .andThen .throw fun _ => .stop | exact .value
  | onRes _ _ _ => intro _ hx; simp [Expr.hasAnswer] at hx
  | giveUp _ _ => intro _ hx; simp [Expr.hasAnswer] at hx
  | say a b iha ihb =>
    intro e hx; simp [Expr.hasAnswer] at hx
    exact .andThen (iha e hx.1) fun _ => .andThen (.forAll (fun _ => .print) _) fun _ => ihb e hx.2
  | ite c a b ihc iha ihb =>
    intro e hx; simp [Expr.hasAnswer] at hx
    exact .andThen (ihc e hx.1.1) fun v => by split <;> first | exact ihb e hx.2 | exact iha e hx.1.2 | exact .stop
  | pair a b iha ihb =>
    intro e hx; simp [Expr.hasAnswer] at hx
    exact .andThen (iha e hx.1) fun _ => .andThen (ihb e hx.2) fun _ => .value
  | at_ a i iha =>
    intro e hx
    exact .andThen (iha e hx) fun v => by
      cases v <;> first
        | exact .stop
        | (dsimp only; split <;> first | exact .value | exact .stop)
  | upTo n b ihb => intro e hx; exact .andThen (.rounds (ihb e hx) n) fun _ => .value
  | call body a ih iha =>
    intro e hx; simp [Expr.hasAnswer] at hx
    exact .andThen (iha e hx.2) fun v => .caught (ih [v] hx.1)
  | over => exact fun _ _ => .stop

/-- In a program without `match` or `_name`, no failure is ever hidden as seen: unless it ended the run, it is told in `lines`, forgotten by
a failing call, or a `Fault` that was never in a `Result` -/
theorem unanswered_without_answer (x : Expr) (hx : x.hasAnswer = false) (k : Nat) (h : k < (run now x).2.marks.length) :
    (run now x).1 = .error (.fail k)
    ∨ ∃ m, (run now x).2.marks[k]? = some m
        ∧ ((∃ n, (m.place, n) ∈ lines (run now x).2 ∧ 0 < n) ∨ m.instead ≠ none ∨ m.heard = false) := by
  have hmain := none_without_a_word x k h
  rcases hmain with heq | ⟨m, hm, hrest⟩
  · exact .inl heq
  · have hu := no_seen_without_answer x [] hx {} (by intro j m' hm'; simp at hm')
    revert hm hrest
    unfold run
    rcases hs : eval now x [] {} with ⟨r, s⟩
    rw [hs] at hu
    rcases r with w | (_ | n | _ | _)
    case ok.err =>
      intro hm hrest
      by_cases hnk : n = k
      · exact .inl (by simp [hnk])
      · refine .inr ⟨m, hm, ?_⟩
        obtain ⟨m0, hm0, heq⟩ := at_modify (l := s.marks) hm
        simp [hnk] at heq
        have hseen : m.seen = false := heq ▸ hu k m0 hm0
        rcases hrest with h1 | h2 | h3 | h4
        · exact .inl h1
        · simp [hseen] at h2
        · exact .inr (.inl h3)
        · exact .inr (.inr h4)
    all_goals
      intro hm hrest
      refine .inr ⟨m, hm, ?_⟩
      have hseen : m.seen = false := hu k m hm
      rcases hrest with h1 | h2 | h3 | h4
      · exact .inl h1
      · simp [hseen] at h2
      · exact .inr (.inl h3)
      · exact .inr (.inr h4)

/-- `dbg` leaves every mark's place and status unchanged -/
theorem print_keeps_shape (k : Nat) (s : St) :
    (print k s).2.marks.map (fun m => (m.place, m.how)) = s.marks.map (fun m => (m.place, m.how)) := by
  simp only [print, St.change]
  refine List.ext_getElem? fun i => ?_
  simp only [List.getElem?_map, List.getElem?_modify]
  cases s.marks[i]? with
  | none => rfl
  | some m => simp; split <;> exact ⟨rfl, rfl⟩

theorem forAll_print_keeps_shape (l : List Nat) (s : St) :
    (forAll print l s).2.marks.map (fun m => (m.place, m.how)) = s.marks.map (fun m => (m.place, m.how)) := by
  induction l generalizing s with
  | nil => rfl
  | cons k rest ih =>
    simp only [forAll, andThen]
    have h1 := print_keeps_shape k s
    rcases hp : print k s with ⟨r, s1⟩
    rw [hp] at h1
    cases r with
    | error _ => exact h1
    | ok _ => exact (ih s1).trans h1

theorem leftOver_places_eq {l1 l2 : List Mark} (h : l1.map (fun m => (m.place, m.how)) = l2.map (fun m => (m.place, m.how))) :
    (l1.filter (·.how.isLeft)).map Mark.place = (l2.filter (·.how.isLeft)).map Mark.place := by
  induction l1 generalizing l2 with
  | nil =>
    cases l2 with
    | nil => rfl
    | cons _ _ => simp at h
  | cons a t1 ih =>
    cases l2 with
    | nil => simp at h
    | cons b t2 =>
      simp only [List.map_cons, List.cons.injEq, Prod.mk.injEq] at h
      obtain ⟨⟨hp, hh⟩, ht⟩ := h
      simp only [List.filter_cons, hh]
      split
      · simp only [List.map_cons, hp, ih ht]
      · exact ih ht

theorem lines_eq_of_shape {s1 s2 : St}
    (h : s1.marks.map (fun m => (m.place, m.how)) = s2.marks.map (fun m => (m.place, m.how))) :
    lines s1 = lines s2 := by
  have hp : (leftOver s1).map Mark.place = (leftOver s2).map Mark.place := leftOver_places_eq h
  have hc : ∀ p, (leftOver s1).countP (fun m => m.place == p) = (leftOver s2).countP (fun m => m.place == p) := by
    intro p
    change (leftOver s1).countP ((· == p) ∘ Mark.place) = (leftOver s2).countP ((· == p) ∘ Mark.place)
    rw [← List.countP_map, ← List.countP_map, hp]
  simp only [lines, hp]
  refine List.map_congr_left fun p _ => by rw [hc p]

/-- `dbg` answers no failure: printing a value leaves every mark's status and the lines at the end unchanged -/
theorem say_keeps_lines (a : Expr) (e : List Val) (s : St) (v : Val) (s1 : St) (h : eval now a e s = (.ok v, s1)) :
    (eval now (.say a (.num 0)) e s).2.marks.map Mark.how = s1.marks.map Mark.how
    ∧ lines (eval now (.say a (.num 0)) e s).2 = lines s1 := by
  have hshape : (eval now (.say a (.num 0)) e s).2.marks.map (fun m => (m.place, m.how)) =
      s1.marks.map (fun m => (m.place, m.how)) := by
    simp only [eval, andThen, h]
    have hp := forAll_print_keeps_shape v.errs s1
    rcases hf : forAll print v.errs s1 with ⟨r, s2⟩
    rw [hf] at hp
    cases r with
    | error _ => exact hp
    | ok _ => exact hp
  refine ⟨?_, lines_eq_of_shape hshape⟩
  have := congrArg (List.map Prod.snd) hshape
  simpa [List.map_map, Function.comp_def] using this

/-- There are no more lines than places in the program, however many failures a loop makes -/
theorem no_more_lines_than_places (x : Expr) : (lines (run now x).2).length ≤ x.places.length := by
  simp only [lines, List.length_map]
  refine no_longer (once_nodup _) fun p hp => ?_
  obtain ⟨m, hm, rfl⟩ := List.mem_map.mp (mem_once.mp hp)
  have hk := (List.mem_filter.mp hm).1
  have hc := (clean x [] {}).2
  revert hk
  unfold run
  rcases hs : eval now x [] {} with ⟨r, s⟩
  rw [hs] at hc
  have old : ∀ x' ∈ s.marks, x'.place ∈ x.places := fun x' hx => by simpa using hc x' hx
  rcases r with w | (_ | n | _ | _)
  case ok.err =>
    intro hk
    dsimp only at hk
    obtain ⟨y, hy, he⟩ := List.mem_map.mp (Quiet.answer.places hk)
    exact he ▸ old y hy
  all_goals exact old m

/-! ## Each part of the rule is needed -/

/-- A failure that is gone without a word: it is on its way and did not end the run -/
def lost (r : Rule) (x : Expr) : Bool :=
  let (e, s) := run r x
  (List.range s.marks.length).any fun k => ((s.marks[k]?.map (·.how.isThrown)).getD false) && match e with
    | .error (.fail n) => n != k
    | _ => true

/-- `fn f() -> Result<..> { bad()? }`, and then `let r = f(); if false { r? } else { 1 }` -/
def onceInside : Expr := .bind (.call (.try_ (.bad 0)) (.num 0)) (.ite (.num 0) (.try_ (.var 0)) (.num 1))
/-- `[f(), g()][1]` in a `match`, where `f` and `g` fail -/
def oneOfTwo : Expr := .onRes (.at_ (.pair (.call (.try_ (.bad 0)) (.num 0)) (.call (.try_ (.bad 1)) (.num 0))) 1) (.num 1) (.num 2)

/-- When the mark of `?` stays, the one place that looked at the failure is inside of `f`, and nobody hears of it -/
example : lost { again := false } onceInside = true ∧ lost { again := false } oneOfTwo = true := by decide
/-- When the call takes the mark back, both are told -/
example : lines (run now onceInside).2 = [(0, 1)] ∧ lines (run now oneOfTwo).2 = [(0, 1)] := by decide

/-- `fn f() { let checks = [bad(), bad()]; checks[0]?; 1 }` in a `match` of the caller, which goes on without it -/
def firstTry : Expr :=
  .onRes (.call (.bind (.pair (.bad 0) (.bad 1)) (.try_ (.at_ (.var 0) 0))) (.num 0)) (.num 1) (.num 2)

/-- Without the forgetting, a second failure is told that nobody could have looked at any more -/
example : lines (run { forget := false } firstTry).2 = [(1, 1)] ∧ lines (run now firstTry).2 = [] := by decide
/-- The caller had a failure before the try. It is told, and would be lost if a call forgot more than what was made in it -/
example : lines (run now (.bind (.bad 5) firstTry)).2 = [(5, 1)] ∧ lines (run { spares := false } (.bind (.bad 5) firstTry)).2 = [] := by decide

/-- `fn f(why: Fault) -> Result<Int> { let first = Err(why); bad()?; first }` -/
def usesIt : Expr := .bind (.again (.var 0)) (.bind (.try_ (.bad 1)) (.var 1))
/-- `let why = fault(".."); match f(why) { Ok(_) => 1, Err(_) => 2 }; let again = Err(why); 3`. One that was forgotten is told when it is
made again from the `Fault` of the caller -/
example : lines (run now (.bind (.fault 0) (.bind (.onRes (.call usesIt (.var 0)) (.num 1) (.num 2)) (.bind (.again (.var 1)) (.num 3))))).2
    = [(0, 1)] := by decide

/-- `build` tells the others when it fails. A call that ends by its last value forgets like one that ends by a `?` -/
example : lines (run now (.bind (.bad 0) (.try_ (.bad 1)))).2 = [(0, 1)]
    ∧ lines (run now (.bind (.call (.bind (.bad 0) (.bad 1)) (.num 0)) (.num 1))).2 = [(1, 1)] := by decide

/-- A place in a loop has one line, however often it failed -/
example : lines (run now (.bind (.upTo 3 (.bad 4)) (.num 1))).2 = [(4, 3)] := by decide
/-- A failure that `dbg` printed is told as well, and it is known that it was printed -/
example : (leftOver (run now (.say (.bad 7) (.num 1))).2).map (fun m => (m.place, m.printed)) = [(7, true)] := by decide
/-- A limit does not hide the ones from before it, and forgets nothing -/
example : lines (run now (.bind (.bad 3) .over)).2 = [(3, 1)] := by decide

end Marked
