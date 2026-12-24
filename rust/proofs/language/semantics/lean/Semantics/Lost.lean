import Semantics.Sound

/-!
Where a failure can get lost

The checker asks that something reads each value that can hold a failure. That is not enough by itself: a read can stand on a way that does
not run, and `.len()` reads a list without handing on what is in it. `careful` says what is missing. In careful code each failure that was
made is inside of the value, or `dbg` said it, or a `match` took it by naming `Err`. The examples at the end are code that the checker
accepts and that is not careful, one for each way to lose a failure
-/

namespace Semantics

/-- The failures inside of a value -/
def Val.faults : Val → List Nat
  | .int _ | .bool _ | .none => []
  | .list l => l.attach.flatMap fun ⟨v, _⟩ => v.faults
  | .some v | .ok v => v.faults
  | .err k => [k]
termination_by v => sizeOf v

/-- Whether a failure is in one of these values -/
def among (l : List Val) (k : Nat) : Prop := ∃ v ∈ l, k ∈ v.faults

theorem among_list {l k} : k ∈ (Val.list l).faults ↔ among l k := by
  simp [Val.faults, among]

theorem no_faults : ∀ t v, Has t v → t.fails = false → v.faults = [] := by
  intro t
  induction t with
  | int => intro v h _; cases v <;> simp_all [Has, Val.faults]
  | bool => intro v h _; cases v <;> simp_all [Has, Val.faults]
  | list t ih =>
    intro v h hf
    cases v <;> simp only [Has] at h
    rename_i l
    refine List.eq_nil_iff_forall_not_mem.mpr fun k hk => ?_
    obtain ⟨w, hw, hk⟩ := among_list.mp hk
    simp [ih w (h w hw) hf] at hk
  | opt t ih =>
    intro v h hf
    cases v <;> simp only [Has] at h
    · simp [Val.faults]
    · simpa [Val.faults] using ih _ h hf
  | res t _ => intro v _ hf; simp [Ty.fails] at hf

/-- Whether every way through an expression reads a variable. A loop may have no round, so what its body reads does not count -/
def Expr.sure (i : Nat) : Expr → Bool
  | .int _ | .bool _ => false
  | .var j => i == j
  | .add a b | .less a b | .pair a b | .say a b => a.sure i || b.sure i
  | .ite c a b => c.sure i || (a.sure i && b.sure i)
  | .bind a b => a.sure i || b.sure (i + 1)
  | .least a _ | .ok a | .try_ a | .first a | .count a | .each a _ | .upTo a _ => a.sure i
  | .onRes a b c | .onOpt a b c => a.sure i || (b.sure (i + 1) && c.sure i)
  | .fold a s _ => a.sure i || s.sure i
  | .call .. => false

/-- The stricter rule: every way reads a value that can hold a failure, and only a list without them is counted or gives its first element.
Calls are left out, as a function that ends with one failure drops the others that it has -/
def careful (sigs : List Sig) (can : Bool) : Expr → List Ty → Bool
  | .int _, _ | .bool _, _ | .var _, _ => true
  | .add a b, g | .less a b, g | .pair a b, g | .say a b, g => careful sigs can a g && careful sigs can b g
  | .ite c a b, g => careful sigs can c g && careful sigs can a g && careful sigs can b g
  | .bind a b, g => careful sigs can a g && (infer sigs can a g).all fun t => (!t.fails || b.sure 0) && careful sigs can b (t :: g)
  | .least a _, g | .ok a, g | .try_ a, g => careful sigs can a g
  | .first a, g | .count a, g => careful sigs can a g && (infer sigs can a g).all fun t => !t.fails
  | .onRes a b c, g | .onOpt a b c, g =>
    careful sigs can a g && careful sigs can c g && match infer sigs can a g with
      | some (.res t) | some (.opt t) => (!t.fails || b.sure 0) && careful sigs can b (t :: g)
      | _ => true
  | .each a b, g =>
    careful sigs can a g && match infer sigs can a g with
      | some (.list t) => (!t.fails || b.sure 0) && careful sigs can b (t :: g)
      | _ => true
  | .upTo a b, g => careful sigs can a g && careful sigs can b (.int :: g)
  | .fold a s b, g =>
    careful sigs can a g && careful sigs can s g && match infer sigs can a g, infer sigs can s g with
      | some (.list t), some u => (!t.fails || b.sure 1) && (!u.fails || b.sure 0) && careful sigs can b (u :: t :: g)
      | _, _ => true
  | .call .., _ => false

/-- What somebody was told of: `dbg` said it, or a `match` names it -/
def Told (s : State) (k : Nat) : Prop := among s.log k ∨ k ∈ s.named

/-- What a step does with failures when it has a value. Nothing that was told is forgotten. What it made is in the value or told, and so is
each failure that it was handed. `F` says what is in the value -/
def Shows (F : α → Nat → Prop) (handed : Nat → Prop) (m : Flow α) : Prop :=
  ∀ s s' a, s.over = none → m s = (.ok a, s') →
    (∀ k, Told s k → Told s' k) ∧ (∀ k ∈ s'.made, k ∈ s.made ∨ F a k ∨ Told s' k) ∧ ∀ k, handed k → F a k ∨ Told s' k

abbrev inside (v : Val) (k : Nat) : Prop := k ∈ v.faults
abbrev nothing (_ : α) (_ : Nat) : Prop := False

theorem Shows.value {F : α → Nat → Prop} {handed a} (h : ∀ k, handed k → F a k) : Shows F handed (value a) := by
  intro s s' b _ hx
  simp only [Semantics.value, Prod.mk.injEq, Except.ok.injEq] at hx
  obtain ⟨rfl, rfl⟩ := hx
  exact ⟨fun _ h => h, fun _ h => .inl h, fun k hk => .inl (h k hk)⟩

theorem Shows.list {handed l} (h : ∀ k, handed k → among l k) : Shows inside handed (Semantics.value (.list l)) :=
  .value fun k hk => among_list.mpr (h k hk)

theorem Shows.stop {F : α → Nat → Prop} {handed why} : Shows F handed (stop why : Flow α) := by
  intro s s' a _ hx; simp [Semantics.stop] at hx

theorem Shows.fewer {F : α → Nat → Prop} {more handed} {m : Flow α} (h : Shows F more m) (hm : ∀ k, handed k → more k) : Shows F handed m := by
  intro s s' a ho hx
  obtain ⟨h1, h2, h3⟩ := h s s' a ho hx
  exact ⟨h1, h2, fun k hk => h3 k (hm k hk)⟩

theorem Shows.andThen {F : α → Nat → Prop} {G : β → Nat → Prop} {P : α → Prop} {can : Bool} {first later : Nat → Prop} {m : Flow α} {f : α → Flow β}
    (safe : Safe can P m) (hm : Shows F first m) (hf : ∀ x, P x → Shows G (fun k => F x k ∨ later k) (f x)) :
    Shows G (fun k => first k ∨ later k) (andThen m f) := by
  intro s s' b ho hx
  unfold Semantics.andThen at hx
  rcases hs : m s with ⟨r, s1⟩
  rw [hs] at hx
  cases r with
  | error w => simp at hx
  | ok x =>
    have hsafe := safe s ho
    rw [hs] at hsafe
    obtain ⟨a1, a2, a3⟩ := hm s s1 x ho hs
    obtain ⟨b1, b2, b3⟩ := hf x hsafe.1 s1 s' b hsafe.2.1 hx
    have on : ∀ k, F x k ∨ Told s1 k → G b k ∨ Told s' k := by
      rintro k (h | h)
      · exact b3 k (.inl h)
      · exact .inr (b1 k h)
    refine ⟨fun k h => b1 k (a1 k h), fun k h => ?_, ?_⟩
    · rcases b2 k h with h | h
      · rcases a2 k h with h | h
        · exact .inl h
        · exact .inr (on k h)
      · exact .inr h
    · rintro k (h | h)
      · exact on k (a3 k h)
      · exact b3 k (.inr h)

theorem Shows.pay : Shows (nothing (α := Unit)) (fun _ => False) pay := by
  intro s s' a _ hx
  unfold Semantics.pay at hx
  split at hx <;> simp only [Prod.mk.injEq, reduceCtorEq, false_and, true_and] at hx
  subst hx
  exact ⟨fun _ h => h, fun _ h => .inl h, fun _ h => h.elim⟩

theorem Shows.note {v} : Shows (nothing (α := Unit)) (inside v) (note v) := by
  intro s s' a _ hx
  simp only [Semantics.note, Prod.mk.injEq, true_and] at hx
  subst hx
  refine ⟨?_, fun _ h => .inl h, fun k h => .inr (.inl ⟨v, by simp, h⟩)⟩
  rintro k (⟨w, hw, hk⟩ | h)
  · exact .inl ⟨w, by simp [hw], hk⟩
  · exact .inr h

theorem Shows.name {k} : Shows (nothing (α := Unit)) (inside (.err k)) (name k) := by
  intro s s' a _ hx
  simp only [Semantics.name, Prod.mk.injEq, true_and] at hx
  subst hx
  refine ⟨?_, fun _ h => .inl h, fun n h => .inr (.inr ?_)⟩
  · rintro n (h | h)
    · exact .inl h
    · exact .inr (by simp [h])
  · simp only [inside, Val.faults, List.mem_singleton] at h
    simp [h]

theorem Shows.fail {k} : Shows inside (fun _ => False) (fail k) := by
  intro s s' a _ hx
  simp only [Semantics.fail, Prod.mk.injEq, Except.ok.injEq] at hx
  obtain ⟨rfl, rfl⟩ := hx
  refine ⟨fun _ h => h, fun n h => ?_, fun _ h => h.elim⟩
  rcases List.mem_cons.mp h with rfl | h
  · exact .inr (.inl (by simp [inside, Val.faults]))
  · exact .inl h

theorem Shows.whole {n} : Shows inside (fun _ => False) (whole n) := by
  unfold Semantics.whole
  split
  · exact .value fun _ h => h.elim
  · intro s s' a _ hx; simp at hx

theorem Shows.asInt {v} : Shows nothing (inside v) (asInt v) := by
  cases v <;> first | exact .stop | exact .value (by simp [inside, Val.faults])
theorem Shows.asBool {v} : Shows nothing (inside v) (asBool v) := by
  cases v <;> first | exact .stop | exact .value (by simp [inside, Val.faults])
theorem Shows.asList {v} : Shows among (inside v) (asList v) := by
  cases v <;> first | exact .stop | exact .value fun _ h => among_list.mp h

theorem Shows.rounds {can t u body l} (hl : ∀ v ∈ l, Has t v) (safe : ∀ v, Has t v → Safe can (Has u) (body v))
    (hb : ∀ v, Has t v → Shows inside (inside v) (body v)) : Shows among (among l) (rounds body l) := by
  induction l with
  | nil => exact .value fun _ h => h
  | cons v l ih =>
    have hl' : ∀ w ∈ l, Has t w := fun w hw => hl w (by simp [hw])
    have step := Shows.andThen (safe v (hl v (by simp))) (hb v (hl v (by simp))) (f := fun x => Semantics.andThen (Semantics.rounds body l) fun xs => Semantics.value (x :: xs))
      (later := among l) (G := among) fun x _ =>
        ((Shows.andThen (.rounds hl' safe) (ih hl') (later := inside x) fun xs _ => .value fun k h => by
          rcases h with ⟨w, hw, hk⟩ | h
          · exact ⟨w, by simp [hw], hk⟩
          · exact ⟨x, by simp, h⟩).fewer fun k h => h.symm)
    refine (Shows.andThen (can := can) .pay .pay (later := among (v :: l)) fun _ _ => step.fewer ?_).fewer fun _ h => .inr h
    rintro k (h | ⟨w, hw, hk⟩)
    · exact h.elim
    · rcases List.mem_cons.mp hw with rfl | hw
      · exact .inl hk
      · exact .inr ⟨w, hw, hk⟩

theorem Shows.roundsTo {can u body} (safe : ∀ v, Has .int v → Safe can (Has u) (body v))
    (hb : ∀ v, Has .int v → Shows inside (fun _ => False) (body v)) : ∀ n i, Shows among (fun _ => False) (roundsTo body n i) := by
  intro n
  induction n with
  | zero => exact fun _ => .value fun _ h => h.elim
  | succ n ih =>
    intro i
    refine (Shows.andThen (can := can) .pay .pay (later := fun _ => False) fun _ _ => (Shows.andThen (safe (.int i) trivial) (hb (.int i) trivial) (later := fun _ => False) fun x _ =>
      (Shows.andThen (.roundsTo safe _ _) (ih _) (later := inside x) fun xs _ => .value ?_).fewer ?_).fewer ?_).fewer ?_
    · rintro k (⟨w, hw, hk⟩ | h)
      · exact ⟨w, by simp [hw], hk⟩
      · exact ⟨x, by simp, h⟩
    all_goals simp

theorem Shows.handOn {can t u body l} (hl : ∀ v ∈ l, Has t v) (safe : ∀ v s, Has t v → Has u s → Safe can (Has u) (body v s))
    (hb : ∀ v s, Has t v → Has u s → Shows inside (fun k => inside v k ∨ inside s k) (body v s)) :
    ∀ s, Has u s → Shows inside (fun k => among l k ∨ inside s k) (handOn body l s) := by
  induction l with
  | nil => exact fun s _ => .value fun k h => by simpa [among] using h
  | cons v l ih =>
    intro s hs
    have hl' : ∀ w ∈ l, Has t w := fun w hw => hl w (by simp [hw])
    have step := Shows.andThen (safe v s (hl v (by simp)) hs) (hb v s (hl v (by simp)) hs) (later := among l)
      (f := Semantics.handOn body l) fun s hs => (ih hl' s hs).fewer fun k h => h.symm
    refine (Shows.andThen (can := can) .pay .pay (later := fun k => among (v :: l) k ∨ inside s k) fun _ _ => step.fewer ?_).fewer fun _ h => .inr h
    rintro k (h | ⟨w, hw, hk⟩ | h)
    · exact h.elim
    · rcases List.mem_cons.mp hw with rfl | hw
      · exact .inl (.inl hk)
      · exact .inr ⟨w, hw, hk⟩
    · exact .inl (.inr h)

/-- The failures in the variables that every way reads -/
def read (x : Expr) (e : List Val) (k : Nat) : Prop := ∃ i w, x.sure i ∧ e[i]? = some w ∧ k ∈ w.faults

/-- A failure in a value that a name stands for is read by what is under the name, or there is none -/
theorem under {b : Expr} {t w e k} (h : !t.fails || b.sure 0) (hw : Has t w) : (inside w k ∨ ∃ i u, b.sure (i + 1) ∧ e[i]? = some u ∧ k ∈ u.faults) →
    read b (w :: e) k := by
  rintro (hk | ⟨i, u, hs, hu, hk⟩)
  · simp only [Bool.or_eq_true, Bool.not_eq_true'] at h
    rcases h with h | h
    · simp [inside, no_faults _ _ hw h] at hk
    · exact ⟨0, w, h, by simp, hk⟩
  · exact ⟨i + 1, u, hs, by simpa using hu, hk⟩

/-- In careful code that gives a value, each failure that was made on the way is inside of the value, or `dbg` said it, or a `match` took it
by naming `Err` -/
theorem nothing_lost {sigs fns} (hf : Fns sigs fns) (can : Bool) : ∀ (x : Expr) (g : List Ty) (e : List Val) (t : Ty),
    careful sigs can x g → infer sigs can x g = some t → Fits g e → Shows inside (read x e) (eval fns x e) := by
  have safe {x g e t} (h : infer sigs can x g = some t) (he : Fits g e) := sound hf can x g e t h he
  intro x
  induction x with
  | int n => intro g e t _ _ _; exact .value fun k ⟨i, w, hs, _⟩ => by simp [Expr.sure] at hs
  | bool n => intro g e t _ _ _; exact .value fun k ⟨i, w, hs, _⟩ => by simp [Expr.sure] at hs
  | var j =>
    intro g e t _ ht he
    obtain ⟨v, hv, _⟩ := he j t (by simpa [infer] using ht)
    simp only [eval, hv]
    refine .value ?_
    rintro k ⟨i, w, hs, hw, hk⟩
    simp only [Expr.sure, beq_iff_eq] at hs
    subst hs; rw [hv] at hw; cases hw; exact hk
  | add a b iha ihb =>
    intro g e t hc ht he
    simp only [careful, Bool.and_eq_true] at hc
    simp only [infer] at ht
    split at ht <;> try simp only [reduceCtorEq] at ht
    rename_i h1 h2
    refine (Shows.andThen (safe h1 he) (iha _ _ _ hc.1 h1 he) (later := read b e) fun x hx =>
      ((Shows.andThen (safe h2 he) (ihb _ _ _ hc.2 h2 he) (later := inside x) fun y hy =>
        ((Shows.andThen (can := can) (.asInt hx) .asInt (later := inside y) fun _ _ =>
          ((Shows.andThen (can := can) (.asInt hy) .asInt (later := fun _ => False) fun _ _ => .fewer .whole (by simp)).fewer (by simp))).fewer
            fun _ h => h.symm)).fewer fun _ h => h.symm)).fewer ?_
    rintro k ⟨i, w, hs, hw, hk⟩
    simp only [Expr.sure, Bool.or_eq_true] at hs
    exact hs.imp (⟨i, w, ·, hw, hk⟩) (⟨i, w, ·, hw, hk⟩)
  | less a b iha ihb =>
    intro g e t hc ht he
    simp only [careful, Bool.and_eq_true] at hc
    simp only [infer] at ht
    split at ht <;> try simp only [reduceCtorEq] at ht
    rename_i h1 h2
    refine (Shows.andThen (safe h1 he) (iha _ _ _ hc.1 h1 he) (later := read b e) fun x hx =>
      ((Shows.andThen (safe h2 he) (ihb _ _ _ hc.2 h2 he) (later := inside x) fun y hy =>
        ((Shows.andThen (can := can) (.asInt hx) .asInt (later := inside y) fun _ _ =>
          ((Shows.andThen (can := can) (.asInt hy) .asInt (later := fun _ => False) fun _ _ => .value (by simp)).fewer (by simp))).fewer
            fun _ h => h.symm)).fewer fun _ h => h.symm)).fewer ?_
    rintro k ⟨i, w, hs, hw, hk⟩
    simp only [Expr.sure, Bool.or_eq_true] at hs
    exact hs.imp (⟨i, w, ·, hw, hk⟩) (⟨i, w, ·, hw, hk⟩)
  | ite c a b ihc iha ihb =>
    intro g e t hc ht he
    simp only [careful, Bool.and_eq_true] at hc
    simp only [infer] at ht
    split at ht
    · rename_i h1 h2 h3
      split at ht <;> simp only [Option.some.injEq, reduceCtorEq] at ht
      rename_i heq; subst heq
      refine (Shows.andThen (safe h1 he) (ihc _ _ _ hc.1.1 h1 he) (later := fun k => read a e k ∧ read b e k) fun x hx =>
        ((Shows.andThen (can := can) (.asBool hx) .asBool (later := fun k => read a e k ∧ read b e k) fun x _ => ?_))).fewer ?_
      · cases x
        · exact (ihb _ _ _ hc.2 h3 he).fewer (fun _ h => h.elim False.elim (·.2))
        · exact (iha _ _ _ hc.1.2 h2 he).fewer (fun _ h => h.elim False.elim (·.1))
      · rintro k ⟨i, w, hs, hw, hk⟩
        simp only [Expr.sure, Bool.or_eq_true, Bool.and_eq_true] at hs
        exact hs.imp (⟨i, w, ·, hw, hk⟩) fun h => ⟨⟨i, w, h.1, hw, hk⟩, ⟨i, w, h.2, hw, hk⟩⟩
    · simp at ht
  | bind a b iha ihb =>
    intro g e t hc ht he
    simp only [infer] at ht
    split at ht
    · rename_i u h1
      split at ht
      · simp only [careful, h1, Option.all_some, Bool.and_eq_true] at hc
        refine (Shows.andThen (safe h1 he) (iha _ _ _ hc.1 h1 he) (later := fun k => ∃ i u, b.sure (i + 1) ∧ e[i]? = some u ∧ k ∈ u.faults)
          fun x hx => (ihb _ _ _ hc.2.2 ht (he.cons hx)).fewer fun _ => under hc.2.1 hx).fewer ?_
        rintro k ⟨i, w, hs, hw, hk⟩
        simp only [Expr.sure, Bool.or_eq_true] at hs
        exact hs.imp (⟨i, w, ·, hw, hk⟩) (⟨i, w, ·, hw, hk⟩)
      · simp at ht
    · simp at ht
  | say a b iha ihb =>
    intro g e t hc ht he
    simp only [careful, Bool.and_eq_true] at hc
    simp only [infer] at ht
    split at ht
    · rename_i u h1
      refine (Shows.andThen (safe h1 he) (iha _ _ _ hc.1 h1 he) (later := read b e) fun x hx =>
        Shows.andThen (can := can) .note .note (later := read b e) fun _ _ => (ihb _ _ _ hc.2 ht he).fewer (by simp)).fewer ?_
      rintro k ⟨i, w, hs, hw, hk⟩
      simp only [Expr.sure, Bool.or_eq_true] at hs
      exact hs.imp (⟨i, w, ·, hw, hk⟩) (⟨i, w, ·, hw, hk⟩)
    · simp at ht
  | least a n iha =>
    intro g e t hc ht he
    simp only [careful] at hc
    simp only [infer] at ht
    split at ht <;> try simp only [reduceCtorEq] at ht
    rename_i h1
    refine (Shows.andThen (can := can) .pay .pay (later := read a e) fun _ _ =>
      ((Shows.andThen (safe h1 he) (iha _ _ _ hc h1 he) (later := fun _ => False) fun x hx =>
        ((Shows.andThen (can := can) (.asInt hx) .asInt (later := fun _ => False) fun x _ => ?_).fewer (by simp))).fewer (by simp))).fewer ?_
    · split
      · exact .value (by simp)
      · exact .fewer .fail (by simp)
    · intro k h; exact .inr h
  | ok a iha =>
    intro g e t hc ht he
    simp only [careful] at hc
    simp only [infer, Option.map_eq_some_iff] at ht
    obtain ⟨u, h1, _⟩ := ht
    exact (Shows.andThen (safe h1 he) (iha _ _ _ hc h1 he) (later := fun _ => False) fun x _ => .value (by simp [inside, Val.faults])).fewer
      fun _ h => .inl h
  | try_ a iha =>
    intro g e t hc ht he
    simp only [careful] at hc
    simp only [infer] at ht
    split at ht
    · rename_i u h1
      refine (Shows.andThen (safe h1 he) (iha _ _ _ hc h1 he) (later := fun _ => False) fun x hx => ?_).fewer fun _ h => .inl h
      cases x <;> first | exact .stop | exact .value (by simp [inside, Val.faults])
    · simp at ht
  | onRes a b c iha ihb ihc =>
    intro g e t hc ht he
    simp only [infer] at ht
    split at ht
    · rename_i u h1
      split at ht
      · split at ht
        · rename_i h2 h3
          simp only [careful, h1, Bool.and_eq_true] at hc
          refine (Shows.andThen (safe h1 he) (iha _ _ _ hc.1.1 h1 he)
            (later := fun k => (∃ i u, b.sure (i + 1) ∧ e[i]? = some u ∧ k ∈ u.faults) ∧ read c e k) fun x hx => ?_).fewer ?_
          · cases x <;> simp only [Has] at hx
            · rename_i v
              refine (ihb _ _ _ hc.2.2 h2 (he.cons hx)).fewer fun k h => under hc.2.1 hx (h.imp (fun h => ?_) (·.1))
              simpa [inside, Val.faults] using h
            · exact Shows.andThen (can := can) .name .name (later := fun k => _ ∧ read c e k) fun _ _ =>
                (ihc _ _ _ hc.1.2 h3 he).fewer (fun _ h => h.elim False.elim (·.2))
          · rintro k ⟨i, w, hs, hw, hk⟩
            simp only [Expr.sure, Bool.or_eq_true, Bool.and_eq_true] at hs
            exact hs.imp (⟨i, w, ·, hw, hk⟩) fun h => ⟨⟨i, w, h.1, hw, hk⟩, ⟨i, w, h.2, hw, hk⟩⟩
        · simp at ht
      · simp at ht
    · simp at ht
  | onOpt a b c iha ihb ihc =>
    intro g e t hc ht he
    simp only [infer] at ht
    split at ht
    · rename_i u h1
      split at ht
      · split at ht
        · rename_i h2 h3
          simp only [careful, h1, Bool.and_eq_true] at hc
          refine (Shows.andThen (safe h1 he) (iha _ _ _ hc.1.1 h1 he)
            (later := fun k => (∃ i u, b.sure (i + 1) ∧ e[i]? = some u ∧ k ∈ u.faults) ∧ read c e k) fun x hx => ?_).fewer ?_
          · cases x <;> simp only [Has] at hx
            · exact (ihc _ _ _ hc.1.2 h3 he).fewer (fun _ h => h.elim (fun h => by simp [inside, Val.faults] at h) (·.2))
            · rename_i v
              refine (ihb _ _ _ hc.2.2 h2 (he.cons hx)).fewer fun k h => under hc.2.1 hx (h.imp (fun h => ?_) (·.1))
              simpa [inside, Val.faults] using h
          · rintro k ⟨i, w, hs, hw, hk⟩
            simp only [Expr.sure, Bool.or_eq_true, Bool.and_eq_true] at hs
            exact hs.imp (⟨i, w, ·, hw, hk⟩) fun h => ⟨⟨i, w, h.1, hw, hk⟩, ⟨i, w, h.2, hw, hk⟩⟩
        · simp at ht
      · simp at ht
    · simp at ht
  | pair a b iha ihb =>
    intro g e t hc ht he
    simp only [careful, Bool.and_eq_true] at hc
    simp only [infer] at ht
    split at ht
    · rename_i h1 h2
      refine (Shows.andThen (safe h1 he) (iha _ _ _ hc.1 h1 he) (later := read b e) fun x hx =>
        ((Shows.andThen (safe h2 he) (ihb _ _ _ hc.2 h2 he) (later := inside x) fun y hy =>
          .list fun k h => ?_).fewer fun _ h => h.symm)).fewer ?_
      · exact h.elim (fun h => ⟨y, by simp, h⟩) fun h => ⟨x, by simp, h⟩
      · rintro k ⟨i, w, hs, hw, hk⟩
        simp only [Expr.sure, Bool.or_eq_true] at hs
        exact hs.imp (⟨i, w, ·, hw, hk⟩) (⟨i, w, ·, hw, hk⟩)
    · simp at ht
  | first a iha =>
    intro g e t hc ht he
    simp only [infer] at ht
    split at ht
    · rename_i u h1
      simp only [careful, h1, Option.all_some, Bool.and_eq_true, Bool.not_eq_true'] at hc
      refine (Shows.andThen (safe h1 he) (iha _ _ _ hc.1 h1 he) (later := fun _ => False) fun x hx => ?_).fewer fun _ h => .inl h
      have none k (h : inside x k ∨ False) : False := by simp [inside, no_faults _ _ hx hc.2] at h
      refine (Shows.andThen (can := can) (.asList hx) .asList (later := fun _ => False) fun l hl => ?_).fewer fun k h => (none k h).elim
      have empty k (h : among l k ∨ False) : False := by
        rcases h with ⟨w, hw, hk⟩ | h
        · simp [no_faults _ _ (hl w hw) hc.2] at hk
        · exact h
      cases l <;> exact .value fun k h => (empty k h).elim
    · simp at ht
  | count a iha =>
    intro g e t hc ht he
    simp only [infer] at ht
    split at ht
    · rename_i u h1
      simp only [careful, h1, Option.all_some, Bool.and_eq_true, Bool.not_eq_true'] at hc
      refine (Shows.andThen (safe h1 he) (iha _ _ _ hc.1 h1 he) (later := fun _ => False) fun x hx => ?_).fewer fun _ h => .inl h
      refine (Shows.andThen (can := can) (.asList hx) .asList (later := fun _ => False) fun l hl => .value ?_).fewer fun _ h => h
      rintro k (⟨w, hw, hk⟩ | h)
      · simp [no_faults _ _ (hl w hw) hc.2] at hk
      · exact h.elim
    · simp at ht
  | each a b iha ihb =>
    intro g e t hc ht he
    simp only [infer] at ht
    split at ht
    · rename_i u h1
      split at ht
      · simp only [Option.map_eq_some_iff] at ht
        obtain ⟨w, h2, _⟩ := ht
        simp only [careful, h1, Bool.and_eq_true] at hc
        exact (Shows.andThen (safe h1 he) (iha _ _ _ hc.1 h1 he) (later := fun _ => False) fun x hx =>
          Shows.andThen (can := can) (.asList hx) .asList (later := fun _ => False) fun l hl =>
            ((Shows.andThen (.rounds hl fun v hv => safe h2 (he.cons hv)) (.rounds hl (fun v hv => safe h2 (he.cons hv)) fun v hv =>
              (ihb _ _ _ hc.2.2 h2 (he.cons hv)).fewer fun _ h => under hc.2.1 hv (.inl h)) (later := fun _ => False) fun xs _ =>
                .list fun k h => (by simpa using h)))).fewer fun _ h => .inl h
      · simp at ht
    · simp at ht
  | upTo a b iha ihb =>
    intro g e t hc ht he
    simp only [careful, Bool.and_eq_true] at hc
    simp only [infer] at ht
    split at ht
    · rename_i h1
      simp only [Option.map_eq_some_iff] at ht
      obtain ⟨w, h2, _⟩ := ht
      exact (Shows.andThen (safe h1 he) (iha _ _ _ hc.1 h1 he) (later := fun _ => False) fun x hx =>
        Shows.andThen (can := can) (.asInt hx) .asInt (later := fun _ => False) fun n _ =>
          ((Shows.andThen (.roundsTo (fun v hv => safe h2 (he.cons hv)) _ _) (.roundsTo (fun v hv => safe h2 (he.cons hv)) (fun v hv =>
            (ihb _ _ _ hc.2 h2 (he.cons hv)).fewer fun _ h => h.elim) _ _) (later := fun _ => False) fun xs _ =>
              .list fun k h => (by simpa using h)).fewer (by simp))).fewer fun _ h => .inl h
    · simp at ht
  | fold a s b iha ihs ihb =>
    intro g e t hc ht he
    simp only [infer] at ht
    split at ht
    · rename_i u w h1 h2
      split at ht
      · split at ht <;> simp only [Option.some.injEq, reduceCtorEq] at ht
        rename_i h3
        simp only [careful, h1, h2, Bool.and_eq_true] at hc
        refine (Shows.andThen (safe h1 he) (iha _ _ _ hc.1.1 h1 he) (later := read s e) fun x hx =>
          Shows.andThen (can := can) (.asList hx) .asList (later := read s e) fun l hl =>
            ((Shows.andThen (safe h2 he) (ihs _ _ _ hc.1.2 h2 he) (later := among l) fun z hz =>
              (Shows.handOn hl (fun v z hv hz => safe h3 ((he.cons hv).cons hz)) (fun v z hv hz =>
                (ihb _ _ _ hc.2.2 h3 ((he.cons hv).cons hz)).fewer ?_) z hz).fewer fun _ h => h.symm)).fewer fun _ h => h.symm).fewer ?_
        · rintro k (h | h)
          · have hr := hc.2.1.1
            simp only [Bool.or_eq_true, Bool.not_eq_true'] at hr
            rcases hr with hr | hr
            · simp [inside, no_faults _ _ hv hr] at h
            · exact ⟨1, v, hr, by simp, h⟩
          · exact under hc.2.1.2 hz (.inl h)
        · rintro k ⟨i, w, hs, hw, hk⟩
          simp only [Expr.sure, Bool.or_eq_true] at hs
          exact hs.imp (⟨i, w, ·, hw, hk⟩) (⟨i, w, ·, hw, hk⟩)
      · simp at ht
    · simp at ht
  | call f a b => intro g e t hc; simp [careful] at hc

/-- A failure that the checker accepts and that is gone at the end: it was made, the code gave a whole number, `dbg` did not say it, and no
`match` named it -/
def lost (x : Expr) : Bool :=
  (infer [] true x []).isSome && match eval [] x [] { left := 10, log := [] } with
    | (.ok (.int _), s) => s.log.isEmpty && s.named.isEmpty && !s.made.isEmpty
    | _ => false

/-- `let r = least(0, ..); if false { r? } else { 1 }`: the read stands on a way that does not run -/
example : lost (.bind (.least (.int 0) 1) (.ite (.bool false) (.try_ (.var 0)) (.int 1))) = true := by decide
/-- `let r = least(0, ..); match [1, 2].first() { Some(_) => 1, None => r? }` -/
example : lost (.bind (.least (.int 0) 1) (.onOpt (.first (.pair (.int 1) (.int 2))) (.int 1) (.try_ (.var 0)))) = true := by decide
/-- `let r = least(0, ..); let l = for i in 0..0 { r? }; l.len()`: it stands in a loop without a round -/
example : lost (.bind (.least (.int 0) 1) (.count (.upTo (.int 0) (.try_ (.var 1))))) = true := by decide
/-- `[least(0, ..), least(0, ..)].len()`: a count hands nothing on -/
example : lost (.count (.pair (.least (.int 0) 1) (.least (.int 0) 2))) = true := by decide
/-- `match [least(3, ..), least(0, ..)].first() { Some(r) => r?, None => 0 }`: one place hands the others not on -/
example : lost (.onOpt (.first (.pair (.least (.int 3) 1) (.least (.int 0) 2))) (.try_ (.var 0)) (.int 0)) = true := by decide
/-- None of them is careful -/
example : [(.bind (.least (.int 0) 1) (.ite (.bool false) (.try_ (.var 0)) (.int 1)) : Expr),
    .bind (.least (.int 0) 1) (.onOpt (.first (.pair (.int 1) (.int 2))) (.int 1) (.try_ (.var 0))),
    .bind (.least (.int 0) 1) (.count (.upTo (.int 0) (.try_ (.var 1)))),
    .count (.pair (.least (.int 0) 1) (.least (.int 0) 2)),
    .onOpt (.first (.pair (.least (.int 3) 1) (.least (.int 0) 2))) (.try_ (.var 0)) (.int 0)].all
      (fun x => !careful [] true x []) = true := by decide
/-- `match least(0, ..) { Ok(x) => x, Err(_) => 0 }` is careful, as it names what it leaves out -/
example : careful [] true (.onRes (.least (.int 0) 1) (.var 0) (.int 0)) [] = true := by decide

end Semantics
