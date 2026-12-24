/-!
The rule for failures that nobody looked at: the machine marks each failure that it makes, and tells of those that have no answer at the end

This is about the rule and not about code, which does not have it yet. Each failure has a number of its own here, also when one place in the
text makes many, as they are different ones. The language is small and without types: a step that makes no sense is `stuck`
-/

namespace Marked

inductive Mark
  /-- Nobody looked at it -/
  | left
  /-- `?` took it out of its value, and it is on its way out of the functions -/
  | thrown
  /-- A `match` reached it, or a name with `_` gave it up -/
  | named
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
  /-- A step of the SDK that fails -/
  | bad
  | bind (a b : Expr)
  | try_ (a : Expr)
  /-- `match a { Ok(x) => b, Err(_) => c }` -/
  | onRes (a b c : Expr)
  /-- `let _a = a`, and then `b` -/
  | giveUp (a b : Expr)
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

/-- The marks of all failures, by their number -/
abbrev Marks := List Mark
abbrev Flow (α : Type) := Marks → Except Why α × Marks

def andThen (m : Flow α) (f : α → Flow β) : Flow β := fun s =>
  match m s with
  | (.ok v, s) => f v s
  | (.error w, s) => (.error w, s)

def value (v : α) : Flow α := fun s => (.ok v, s)
def mark (k : Nat) (m : Mark) : Flow Unit := fun s => (.ok (), s.set k m)

mutual
def Val.faults : Val → List Nat
  | .num _ => []
  | .err k => [k]
  | .list l => faultsOf l
def faultsOf : List Val → List Nat
  | [] => []
  | v :: l => v.faults ++ faultsOf l
end

def nameAll : List Nat → Flow Unit
  | [] => value ()
  | k :: rest => andThen (mark k .named) fun _ => nameAll rest

def rounds (body : Flow Val) : Nat → Flow (List Val)
  | 0 => value []
  | n + 1 => andThen body fun v => andThen (rounds body n) fun l => value (v :: l)

/-- What a call makes of its end. `again` says whether a failure that comes out as a value is one that nobody looked at yet -/
def caught (again : Bool) (m : Flow Val) : Flow Val := fun s =>
  match m s with
  | (.error (.fail k), s) => (.ok (.err k), if again then s.set k .left else s)
  | other => other

def eval (again : Bool) : Expr → List Val → Flow Val
  | .num n, _ => value (.num n)
  | .var i, e => match e[i]? with
    | some v => value v
    | none => fun s => (.error .stuck, s)
  | .bad, _ => fun s => (.ok (.err s.length), s ++ [.left])
  | .bind a b, e => andThen (eval again a e) fun v => eval again b (v :: e)
  | .try_ a, e => andThen (eval again a e) fun
    | .err k => andThen (mark k .thrown) fun _ s => (.error (.fail k), s)
    | v => value v
  | .onRes a b c, e => andThen (eval again a e) fun
    | .err k => andThen (mark k .named) fun _ => eval again c e
    | v => eval again b (v :: e)
  | .giveUp a b, e => andThen (eval again a e) fun v => andThen (nameAll v.faults) fun _ => eval again b e
  | .ite c a b, e => andThen (eval again c e) fun
    | .num 0 => eval again b e
    | .num _ => eval again a e
    | _ => fun s => (.error .stuck, s)
  | .pair a b, e => andThen (eval again a e) fun x => andThen (eval again b e) fun y => value (.list [x, y])
  | .count a, e => andThen (eval again a e) fun
    | .list l => value (.num l.length)
    | _ => fun s => (.error .stuck, s)
  | .upTo n b, e => andThen (rounds (eval again b e) n) fun l => value (.list l)
  | .call body, _ => caught again (eval again body [])
  | .over, _ => fun s => (.error .limit, s)

/-- What the end of the run tells of -/
def told (s : Marks) (k : Nat) : Prop := s[k]? = some .left

/-- Only the failure that ends a step is on its way when the step is over -/
def Clean (m : Flow α) : Prop := ∀ s, ∀ k, (m s).2[k]? = some .thrown → s[k]? = some .thrown ∨ ∃ v, (m s).1 = .error v ∧ v = .fail k

theorem Clean.value {v : α} : Clean (value v) := fun _ _ h => .inl h

theorem Clean.andThen {m : Flow α} {f : α → Flow β} (hm : Clean m) (hf : ∀ v, Clean (f v)) : Clean (andThen m f) := by
  intro s k h
  have h1 := hm s k
  unfold Marked.andThen at h ⊢
  rcases hs : m s with ⟨r, s1⟩
  rw [hs] at h h1
  cases r with
  | error w =>
    rcases h1 h with h3 | ⟨v, h3, h4⟩
    · exact .inl h3
    · exact .inr ⟨v, by simpa using h3, h4⟩
  | ok v =>
    rcases hf v s1 k h with h2 | h2
    · rcases h1 h2 with h3 | ⟨w, h3, _⟩
      · exact .inl h3
      · simp at h3
    · exact .inr h2

theorem Clean.stuck {w : Why} : Clean (fun s => (.error w, s) : Flow α) := fun _ _ h => .inl h

theorem set_thrown {s : Marks} {k n : Nat} {m : Mark} (h : (s.set n m)[k]? = some .thrown) : s[k]? = some .thrown ∨ (k = n ∧ m = .thrown) := by
  rw [List.getElem?_set] at h
  split at h
  · rename_i heq
    split at h
    · exact .inr ⟨heq.symm, by simpa using h⟩
    · simp at h
  · exact .inl h

theorem Clean.named {n : Nat} : Clean (mark n .named) := by
  intro s k h
  rcases set_thrown h with h | ⟨_, h⟩
  · exact .inl h
  · simp at h

theorem Clean.nameAll : ∀ l, Clean (nameAll l)
  | [] => .value
  | _ :: rest => .andThen .named fun _ => Clean.nameAll rest

theorem Clean.rounds {body : Flow Val} (h : Clean body) : ∀ n, Clean (rounds body n)
  | 0 => .value
  | n + 1 => .andThen h fun _ => .andThen (Clean.rounds h n) fun _ => .value

theorem Clean.throw {n : Nat} : Clean (Marked.andThen (mark n .thrown) fun _ s => (.error (.fail n), s) : Flow Val) := by
  intro s k h
  simp only [Marked.andThen, mark] at h ⊢
  rcases set_thrown h with h | ⟨h, _⟩
  · exact .inl h
  · exact .inr ⟨_, rfl, by rw [h]⟩

theorem Clean.caught {m : Flow Val} (h : Clean m) : Clean (caught true m) := by
  intro s k hk
  have h1 := h s k
  unfold Marked.caught at hk ⊢
  rcases hs : m s with ⟨r, s1⟩
  rw [hs] at hk h1
  rcases r with (n | _ | _) | v
  · simp only [ite_true] at hk
    rcases set_thrown hk with h2 | ⟨_, h2⟩
    · rcases h1 h2 with h3 | ⟨w, h3, h4⟩
      · exact .inl h3
      · -- the failure that comes out has its mark taken back
        simp only [Except.error.injEq] at h3
        subst h3; cases h4
        rw [List.getElem?_set] at hk
        split at hk
        · split at hk <;> simp at hk
        · rename_i hne; exact absurd rfl hne
    · simp at h2
  all_goals exact h1 hk

theorem clean : ∀ x e, Clean (eval true x e) := by
  intro x
  induction x with
  | num => exact fun _ => .value
  | var i => intro e; simp only [eval]; split <;> first | exact .value | exact .stuck
  | bad =>
    intro e s k h
    simp only [eval, List.getElem?_append] at h
    split at h
    · exact .inl h
    · rw [List.getElem?_singleton] at h; split at h <;> simp at h
  | bind a b iha ihb => exact fun e => .andThen (iha e) fun v => ihb _
  | try_ a iha => exact fun e => .andThen (iha e) fun v => by cases v <;> first | exact .throw | exact .value
  | onRes a b c iha ihb ihc =>
    exact fun e => .andThen (iha e) fun v => by cases v <;> first | exact .andThen .named fun _ => ihc e | exact ihb _
  | giveUp a b iha ihb => exact fun e => .andThen (iha e) fun v => .andThen (.nameAll _) fun _ => ihb e
  | ite c a b ihc iha ihb => exact fun e => .andThen (ihc e) fun v => by split <;> first | exact ihb e | exact iha e | exact .stuck
  | pair a b iha ihb => exact fun e => .andThen (iha e) fun _ => .andThen (ihb e) fun _ => .value
  | count a iha => exact fun e => .andThen (iha e) fun v => by cases v <;> first | exact .value | exact .stuck
  | upTo n b ihb => exact fun e => .andThen (.rounds (ihb e) n) fun _ => .value
  | call body ih => exact fun _ => .caught (ih [])
  | over => exact fun _ => .stuck

/-- Each failure that a run made ended the run, or a `match` or a name with `_` took it, or the end tells of it. This holds for every
program, also for one that a limit ends -/
theorem none_without_a_word (x : Expr) (k : Nat) (h : k < (eval true x [] []).2.length) :
    (eval true x [] []).1 = .error (.fail k) ∨ (eval true x [] []).2[k]? = some .named ∨ told (eval true x [] []).2 k := by
  have hc := clean x [] [] k
  obtain ⟨m, hm⟩ : ∃ m, (eval true x [] []).2[k]? = some m := ⟨_, List.getElem?_eq_getElem h⟩
  cases m with
  | left => exact .inr (.inr hm)
  | named => exact .inr (.inl hm)
  | thrown =>
    rcases hc hm with h | ⟨w, h, rfl⟩
    · simp at h
    · exact .inl h

/-- A failure that is gone without a word: no end, no `match`, no name and nothing told -/
def lost (again : Bool) (x : Expr) : Bool :=
  let (r, s) := eval again x [] []
  (List.range s.length).any fun k => s[k]? == some .thrown && match r with
    | .error (.fail n) => n != k
    | _ => true

/-- `fn f() -> Result<..> { bad()? }`, and then `let r = f(); if false { r? } else { 1 }`. When the mark of `?` stays, the one place that looked
at the failure is inside of `f`, and nobody hears of it -/
example : lost false (.bind (.call (.try_ .bad)) (.ite (.num 0) (.try_ (.var 0)) (.num 1))) = true := by decide
/-- The same with `[f(), f()].len()` -/
example : lost false (.count (.pair (.call (.try_ .bad)) (.call (.try_ .bad)))) = true := by decide
/-- When the call takes the mark back, both are told -/
example : lost true (.bind (.call (.try_ .bad)) (.ite (.num 0) (.try_ (.var 0)) (.num 1))) = false
    ∧ lost true (.count (.pair (.call (.try_ .bad)) (.call (.try_ .bad)))) = false := by decide

end Marked
