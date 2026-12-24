/-!
The rule for failures that nobody looked at: the machine marks each failure that it makes, and at the end it tells of those that have no
answer, one line for each place in the text

This is about the rule and not about code, which does not have it yet. Each failure has a number of its own here, also when one place in the
text makes many, as they are different ones. The language is small and without types: a step that makes no sense is `stuck`
-/

namespace Marked

inductive How
  /-- Nobody looked at it -/
  | left
  /-- `?` took it out of its value, and it is on its way out of the functions -/
  | thrown
  /-- A `match` reached it, or a name with `_` gave it up -/
  | named
deriving DecidableEq, Repr

structure Mark where
  /-- The place in the text that made it -/
  place : Nat
  how : How := .left
  /-- Whether `dbg` printed it, which is no answer -/
  printed : Bool := false
deriving DecidableEq, Repr

inductive Val
  | num (n : Nat)
  | err (k : Nat)
  | list (l : List Val)

inductive Why | fail (k : Nat) | limit | stuck
deriving DecidableEq, Repr

inductive Expr
  | num (n : Nat)
  | var (i : Nat)
  /-- A step of the SDK that fails, at a place in the text -/
  | bad (place : Nat)
  | bind (a b : Expr)
  | try_ (a : Expr)
  /-- `match a { Ok(x) => b, Err(_) => c }` -/
  | onRes (a b c : Expr)
  /-- `let _a = a`, and then `b` -/
  | giveUp (a b : Expr)
  /-- `dbg(a)`, and then `b` -/
  | say (a b : Expr)
  /-- `if` on whether a number is not zero -/
  | ite (c a b : Expr)
  | pair (a b : Expr)
  | count (a : Expr)
  /-- `for _ in 0..n { b }` as a list -/
  | upTo (n : Nat) (b : Expr)
  /-- A call of a function with this body, which gives a `Result` -/
  | call (body : Expr)
  /-- A limit that is used up -/
  | over

/-- The places of a program that can make a failure -/
def Expr.places : Expr → List Nat
  | .num _ | .var _ | .over => []
  | .bad p => [p]
  | .bind a b | .giveUp a b | .say a b | .pair a b => a.places ++ b.places
  | .try_ a | .count a | .upTo _ a | .call a => a.places
  | .onRes a b c | .ite a b c => a.places ++ b.places ++ c.places

/-- The marks of all failures, by their number -/
abbrev Marks := List Mark
abbrev Flow (α : Type) := Marks → Except Why α × Marks

def andThen (m : Flow α) (f : α → Flow β) : Flow β := fun s =>
  match m s with
  | (.ok v, s) => f v s
  | (.error w, s) => (.error w, s)

def value (v : α) : Flow α := fun s => (.ok v, s)
def stop (w : Why) : Flow α := fun s => (.error w, s)
def mark (k : Nat) (how : How) : Flow Unit := fun s => (.ok (), s.modify k fun m => { m with how })
def print (k : Nat) : Flow Unit := fun s => (.ok (), s.modify k fun m => { m with printed := true })

mutual
def Val.faults : Val → List Nat
  | .num _ => []
  | .err k => [k]
  | .list l => faultsOf l
def faultsOf : List Val → List Nat
  | [] => []
  | v :: l => v.faults ++ faultsOf l
end

def forAll (f : Nat → Flow Unit) : List Nat → Flow Unit
  | [] => value ()
  | k :: rest => andThen (f k) fun _ => forAll f rest

def rounds (body : Flow Val) : Nat → Flow (List Val)
  | 0 => value []
  | n + 1 => andThen body fun v => andThen (rounds body n) fun l => value (v :: l)

/-- What a call makes of its end. `again` says whether a failure that comes out as a value is one that nobody looked at yet -/
def caught (again : Bool) (m : Flow Val) : Flow Val := fun s =>
  match m s with
  | (.error (.fail k), s) => (.ok (.err k), if again then s.modify k fun m => { m with how := .left } else s)
  | other => other

def eval (again : Bool) : Expr → List Val → Flow Val
  | .num n, _ => value (.num n)
  | .var i, e => match e[i]? with
    | some v => value v
    | none => stop .stuck
  | .bad p, _ => fun s => (.ok (.err s.length), s ++ [{ place := p }])
  | .bind a b, e => andThen (eval again a e) fun v => eval again b (v :: e)
  | .try_ a, e => andThen (eval again a e) fun
    | .err k => andThen (mark k .thrown) fun _ => stop (.fail k)
    | v => value v
  | .onRes a b c, e => andThen (eval again a e) fun
    | .err k => andThen (mark k .named) fun _ => eval again c e
    | v => eval again b (v :: e)
  | .giveUp a b, e => andThen (eval again a e) fun v => andThen (forAll (mark · .named) v.faults) fun _ => eval again b e
  | .say a b, e => andThen (eval again a e) fun v => andThen (forAll print v.faults) fun _ => eval again b e
  | .ite c a b, e => andThen (eval again c e) fun
    | .num 0 => eval again b e
    | .num _ => eval again a e
    | _ => stop .stuck
  | .pair a b, e => andThen (eval again a e) fun x => andThen (eval again b e) fun y => value (.list [x, y])
  | .count a, e => andThen (eval again a e) fun
    | .list l => value (.num l.length)
    | _ => stop .stuck
  | .upTo n b, e => andThen (rounds (eval again b e) n) fun l => value (.list l)
  | .call body, _ => caught again (eval again body [])
  | .over, _ => stop .limit

/-! ## What the end tells -/

/-- Each place once -/
def once : List Nat → List Nat
  | [] => []
  | p :: rest => if p ∈ once rest then once rest else p :: once rest

/-- The failures without an answer -/
def leftOver (s : Marks) : List Mark := s.filter fun m => m.how == .left

/-- A line for each place, with how many failures of it have no answer -/
def lines (s : Marks) : List (Nat × Nat) :=
  (once ((leftOver s).map Mark.place)).map fun p => (p, (leftOver s).countP fun m => m.place == p)

/-- What is printed: the first lines, and how many places more there are -/
def printed (most : Nat) (s : Marks) : List (Nat × Nat) × Nat := ((lines s).take most, (lines s).length - most)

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
theorem left_has_a_line {s : Marks} {k : Nat} {m : Mark} (hk : s[k]? = some m) (hl : m.how = .left) :
    ∃ n, (m.place, n) ∈ lines s ∧ 0 < n := by
  have hm : m ∈ leftOver s := List.mem_filter.mpr ⟨List.mem_of_getElem? hk, by simp [hl]⟩
  refine ⟨_, List.mem_map.mpr ⟨m.place, mem_once.mpr (List.mem_map.mpr ⟨m, hm, rfl⟩), rfl⟩, ?_⟩
  exact List.countP_pos_iff.mpr ⟨m, hm, by simp⟩

/-- No place goes missing where the lines are cut: those that are not there are counted -/
theorem cut_is_counted (most : Nat) (s : Marks) :
    (printed most s).1.length + (printed most s).2 = (lines s).length ∧ (printed most s).1.length ≤ most := by
  simp only [printed, List.length_take]; omega

/-! ## Which failures are on their way -/

def thrown (s : Marks) (k : Nat) : Prop := ∃ m, s[k]? = some m ∧ m.how = .thrown

/-- Only the failure that ends a step is on its way when the step is over, and each new mark has a place out of `ps` -/
def Clean (ps : List Nat) (m : Flow α) : Prop := ∀ s,
  (∀ k, thrown (m s).2 k → thrown s k ∨ ∃ v, (m s).1 = .error v ∧ v = .fail k)
  ∧ ∀ x ∈ (m s).2, x.place ∈ ps ∨ x.place ∈ s.map Mark.place

theorem Clean.more {ps qs} {m : Flow α} (h : Clean ps m) (hs : ∀ p ∈ ps, p ∈ qs) : Clean qs m :=
  fun s => ⟨(h s).1, fun x hx => ((h s).2 x hx).imp (hs _) id⟩

theorem Clean.value {ps} {v : α} : Clean ps (value v) := fun _ => ⟨fun _ h => .inl h, fun _ hx => .inr (List.mem_map_of_mem hx)⟩
theorem Clean.stop {ps w} : Clean ps (stop w : Flow α) := fun _ => ⟨fun _ h => .inl h, fun _ hx => .inr (List.mem_map_of_mem hx)⟩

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

theorem mem_modify {s : Marks} {k : Nat} {f : Mark → Mark} {x : Mark} (hx : x ∈ s.modify k f)
    (hf : ∀ m, (f m).place = m.place) :
    x.place ∈ s.map Mark.place := by
  obtain ⟨i, hi⟩ := List.mem_iff_getElem?.mp hx
  rw [List.getElem?_modify] at hi
  cases hs : s[i]? with
  | none => simp [hs] at hi
  | some m =>
    rw [hs] at hi
    simp only [Option.map_eq_map, Option.map_some, Option.some.injEq] at hi
    refine List.mem_map.mpr ⟨m, List.mem_of_getElem? hs, ?_⟩
    subst hi; split <;> simp [hf]

theorem thrown_modify {s : Marks} {k n : Nat} {f : Mark → Mark} (h : thrown (s.modify n f) k) :
    thrown s k ∨ (n = k ∧ ∃ m, (f m).how = .thrown) := by
  obtain ⟨x, hx, ht⟩ := h
  rw [List.getElem?_modify] at hx
  cases hs : s[k]? with
  | none => simp [hs] at hx
  | some m =>
    rw [hs] at hx
    simp only [Option.map_eq_map, Option.map_some, Option.some.injEq] at hx
    subst hx
    split at ht
    · rename_i he; exact .inr ⟨he, m, ht⟩
    · exact .inl ⟨m, hs, ht⟩

theorem Clean.named {ps n} : Clean ps (mark n .named) := by
  intro s
  constructor
  · intro k h
    have h : thrown (s.modify n fun m => { m with how := .named }) k := h
    rcases thrown_modify h with h | ⟨_, _, h⟩
    · exact .inl h
    · simp at h
  · intro x hx
    have hx : x ∈ s.modify n fun m => { m with how := .named } := hx
    exact .inr (mem_modify hx (fun _ => rfl))

theorem Clean.print {ps n} : Clean ps (print n) := by
  intro s
  constructor
  case right =>
    intro x hx
    have hx : x ∈ s.modify n fun m => { m with printed := true } := hx
    exact .inr (mem_modify hx (fun _ => rfl))
  intro k h
  obtain ⟨x, hx, ht⟩ := h
  simp only [Marked.print, List.getElem?_modify] at hx
  cases hs : s[k]? with
  | none => simp [hs] at hx
  | some m =>
    rw [hs] at hx
    simp only [Option.map_eq_map, Option.map_some, Option.some.injEq] at hx
    subst hx
    exact .inl ⟨m, hs, by split at ht <;> exact ht⟩

theorem Clean.forAll {ps} {f : Nat → Flow Unit} (h : ∀ k, Clean ps (f k)) : ∀ l, Clean ps (forAll f l)
  | [] => .value
  | k :: rest => .andThen (h k) fun _ => Clean.forAll h rest

theorem Clean.rounds {ps} {body : Flow Val} (h : Clean ps body) : ∀ n, Clean ps (rounds body n)
  | 0 => .value
  | n + 1 => .andThen h fun _ => .andThen (Clean.rounds h n) fun _ => .value

theorem Clean.throw {ps n} : Clean ps (Marked.andThen (mark n .thrown) fun _ => Marked.stop (.fail n) : Flow Val) := by
  intro s
  constructor
  case right =>
    intro x hx
    have hx : x ∈ s.modify n fun m => { m with how := .thrown } := hx
    exact .inr (mem_modify hx (fun _ => rfl))
  intro k h
  have h : thrown (s.modify n fun m => { m with how := .thrown }) k := h
  rcases thrown_modify h with h | ⟨h, _⟩
  · exact .inl h
  · exact .inr ⟨_, rfl, by rw [h]⟩

theorem Clean.caught {ps} {m : Flow Val} (h : Clean ps m) : Clean ps (caught true m) := by
  intro s
  obtain ⟨h1, h2⟩ := h s
  unfold Marked.caught
  rcases hs : m s with ⟨r, s1⟩
  rw [hs] at h1 h2
  rcases r with (n | _ | _) | v
  · simp only [ite_true]
    refine ⟨fun k hk => ?_, fun x hx => ?_⟩
    · rcases thrown_modify hk with h3 | ⟨_, _, h3⟩
      · rcases h1 k h3 with h4 | ⟨w, h4, h5⟩
        · exact .inl h4
        · -- the failure that comes out has its mark taken back
          simp only [Except.error.injEq] at h4
          subst h4; cases h5
          obtain ⟨x, hx, ht⟩ := hk
          rw [List.getElem?_modify] at hx
          cases hs1 : s1[n]? with
          | none => simp [hs1] at hx
          | some y => rw [hs1] at hx; simp at hx; subst hx; simp at ht
      · simp at h3
    · obtain ⟨y, hy, he⟩ := List.mem_map.mp (mem_modify hx (fun _ => rfl))
      exact he ▸ h2 y hy
  all_goals exact ⟨h1, h2⟩

theorem clean : ∀ x e, Clean x.places (eval true x e) := by
  intro x
  induction x with
  | num => exact fun _ => .value
  | var i => intro e; simp only [eval]; split <;> first | exact .value | exact .stop
  | bad p =>
    refine fun e s => ⟨fun k h => ?_, fun x hx => ?_⟩
    · obtain ⟨m, hm, ht⟩ := h
      simp only [eval, List.getElem?_append] at hm
      split at hm
      · exact .inl ⟨m, hm, ht⟩
      · rw [List.getElem?_singleton] at hm
        split at hm <;> simp at hm
        subst hm; simp at ht
    · simp only [eval, List.mem_append, List.mem_singleton] at hx
      rcases hx with hx | hx
      · exact .inr (List.mem_map_of_mem hx)
      · subst hx; exact .inl (by simp [Expr.places])
  | bind a b iha ihb =>
    exact fun e => .andThen ((iha e).more (by simp +contextual [Expr.places])) fun v => (ihb _).more (by simp +contextual [Expr.places])
  | try_ a iha => exact fun e => .andThen (iha e) fun v => by cases v <;> first | exact .throw | exact .value
  | onRes a b c iha ihb ihc =>
    exact fun e => .andThen ((iha e).more (by simp +contextual [Expr.places])) fun v => by
      cases v <;> first
        | exact .andThen .named fun _ => (ihc e).more (by simp +contextual [Expr.places])
        | exact (ihb _).more (by simp +contextual [Expr.places])
  | giveUp a b iha ihb =>
    exact fun e => .andThen ((iha e).more (by simp +contextual [Expr.places])) fun v =>
      .andThen (.forAll (fun _ => .named) _) fun _ => (ihb e).more (by simp +contextual [Expr.places])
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
  | count a iha => exact fun e => .andThen (iha e) fun v => by cases v <;> first | exact .value | exact .stop
  | upTo n b ihb => exact fun e => .andThen (.rounds (ihb e) n) fun _ => .value
  | call body ih => exact fun _ => .caught (ih [])
  | over => exact fun _ => .stop

/-- Each failure that a run made ended the run, or a `match` or a name with `_` took it, or the end has a line for its place. This holds for
every program, also for one that a limit or another failure ends -/
theorem none_without_a_word (x : Expr) (k : Nat) (h : k < (eval true x [] []).2.length) :
    (eval true x [] []).1 = .error (.fail k)
    ∨ ∃ m, (eval true x [] []).2[k]? = some m ∧ (m.how = .named ∨ ∃ n, (m.place, n) ∈ lines (eval true x [] []).2 ∧ 0 < n) := by
  obtain ⟨m, hm⟩ : ∃ m, (eval true x [] []).2[k]? = some m := ⟨_, List.getElem?_eq_getElem h⟩
  cases hh : m.how with
  | left => exact .inr ⟨m, hm, .inr (left_has_a_line hm hh)⟩
  | named => exact .inr ⟨m, hm, .inl hh⟩
  | thrown =>
    rcases (clean x [] []).1 k ⟨m, hm, hh⟩ with ⟨_, h, _⟩ | ⟨w, h, rfl⟩
    · simp at h
    · exact .inl h

/-- There are no more lines than places in the program, however many failures a loop makes -/
theorem no_more_lines_than_places (x : Expr) : (lines (eval true x [] []).2).length ≤ x.places.length := by
  simp only [lines, List.length_map]
  refine no_longer (once_nodup _) fun p hp => ?_
  obtain ⟨m, hm, rfl⟩ := List.mem_map.mp (mem_once.mp hp)
  exact ((clean x [] []).2 m (List.mem_filter.mp hm).1).elim id fun h => by simp at h

/-- A failure that is gone without a word: no end, no `match`, no name and nothing told -/
def lost (again : Bool) (x : Expr) : Bool :=
  let (r, s) := eval again x [] []
  (List.range s.length).any fun k => (s[k]?.map Mark.how) == some .thrown && match r with
    | .error (.fail n) => n != k
    | _ => true

/-- `fn f() -> Result<..> { bad()? }`, and then `let r = f(); if false { r? } else { 1 }`. When the mark of `?` stays, the one place that looked
at the failure is inside of `f`, and nobody hears of it -/
example : lost false (.bind (.call (.try_ (.bad 0))) (.ite (.num 0) (.try_ (.var 0)) (.num 1))) = true := by decide
/-- The same with `[f(), f()].len()` -/
example : lost false (.count (.pair (.call (.try_ (.bad 0))) (.call (.try_ (.bad 0))))) = true := by decide
/-- When the call takes the mark back, both are told, and the second program has one line that counts two -/
example : lines (eval true (.bind (.call (.try_ (.bad 0))) (.ite (.num 0) (.try_ (.var 0)) (.num 1))) [] []).2 = [(0, 1)]
    ∧ lines (eval true (.count (.pair (.call (.try_ (.bad 0))) (.call (.try_ (.bad 0))))) [] []).2 = [(0, 2)] := by decide
/-- A failure that `dbg` printed is told as well, and it is known that it was printed -/
example : (leftOver (eval true (.say (.bad 7) (.num 1)) [] []).2) = [⟨7, .left, true⟩] := by decide
/-- A limit does not hide the ones from before it -/
example : lines (eval true (.bind (.bad 3) .over) [] []).2 = [(3, 1)] := by decide

end Marked
