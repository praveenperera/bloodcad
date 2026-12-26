import Semantics.Core

/-!
What the checker accepts never meets a value of another type or a variable without a value, a limit ends the whole run, and only a function
that may fail gives a failure
-/

namespace Semantics

/-- Whether a value belongs to a type -/
def Has : Ty → Val → Prop
  | .int, .int _ => True
  | .bool, .bool _ => True
  | .list t, .list l => ∀ v ∈ l, Has t v
  | .opt _, .none => True
  | .opt t, .some v => Has t v
  | .res t, .ok v => Has t v
  | .res _, .err _ => True
  | _, _ => False

/-- Whether there is a value for each variable, of its type -/
def Fits (g : List Ty) (e : List Val) : Prop := ∀ (i : Nat) (t : Ty), g[i]? = some t → ∃ v, e[i]? = some v ∧ Has t v

theorem Fits.cons {g e t v} (h : Fits g e) (hv : Has t v) : Fits (t :: g) (v :: e) := by
  intro i u hi
  cases i with
  | zero => simp at hi; subst hi; exact ⟨v, by simp, hv⟩
  | succ i => simpa using h i u (by simpa using hi)

/-- What a step keeps: its value is as it has to be, no step is stuck, `?` needs a function that may fail, no step comes back, and a limit
is the end of all of it -/
def Safe (can : Bool) (P : α → Prop) (m : Flow α) : Prop :=
  ∀ s, s.over = none → match m s with
    | (.ok v, s') => P v ∧ s'.over = none ∧ s'.left ≤ s.left
    | (.error (.fail _), s') => can = true ∧ s'.over = none ∧ s'.left ≤ s.left
    | (.error .stuck, _) => False
    | (.error why, s') => s'.over = some why ∧ s'.left ≤ s.left

theorem Safe.value {P : α → Prop} {can v} (h : P v) : Safe can P (value v) := by
  intro s hs; simp [Semantics.value, h, hs]

theorem Safe.andThen {P : α → Prop} {Q : β → Prop} {can a f} (ha : Safe can P a) (hf : ∀ v, P v → Safe can Q (f v)) :
    Safe can Q (andThen a f) := by
  intro s hs
  have h := ha s hs
  unfold Semantics.andThen
  rcases hm : a s with ⟨r, s'⟩
  rw [hm] at h
  cases r with
  | ok v =>
    obtain ⟨hv, ho, hl⟩ := h
    have h2 := hf v hv s' ho
    simp only
    rcases hn : f v s' with ⟨r2, s2⟩
    rw [hn] at h2
    cases r2 with
    | ok w => exact ⟨h2.1, h2.2.1, by omega⟩
    | error why => cases why with
      | fail k => exact ⟨h2.1, h2.2.1, by omega⟩
      | stuck => exact h2
      | steps => exact ⟨h2.1, by have := h2.2; omega⟩
      | large => exact ⟨h2.1, by have := h2.2; omega⟩
  | error why => cases why <;> exact h

theorem Safe.weaken {P Q : α → Prop} {can m} (h : Safe can P m) (hq : ∀ v, P v → Q v) : Safe can Q m := by
  intro s hs
  have h := h s hs
  rcases hm : m s with ⟨r, s'⟩
  rw [hm] at h
  cases r with
  | ok v => exact ⟨hq v h.1, h.2⟩
  | error why => cases why <;> exact h

theorem Safe.pay {can} : Safe can (fun _ => True) pay := by
  intro s hs
  rcases s with ⟨left, log, over⟩
  cases left with
  | zero => simp [Semantics.pay]
  | succ n => simp [Semantics.pay]; exact hs

theorem Safe.note {can v} : Safe can (fun _ => True) (note v) := by
  intro s hs; simp [Semantics.note, hs]

theorem Safe.name {can k} : Safe can (fun _ => True) (name k) := by
  intro s hs; simp [Semantics.name, hs]

theorem Safe.whole {can n} : Safe can (Has .int) (whole n) := by
  intro s hs
  unfold Semantics.whole
  by_cases h : n.natAbs ≤ most.natAbs
  · simp [h, Semantics.value, Has, hs]
  · simp [h]

theorem Safe.asInt {can v} (h : Has .int v) : Safe can (fun _ => True) (asInt v) := by
  cases v <;> simp [Has] at h
  exact Safe.value trivial

theorem Safe.asBool {can v} (h : Has .bool v) : Safe can (fun _ => True) (asBool v) := by
  cases v <;> simp [Has] at h
  exact Safe.value trivial

theorem Safe.asList {can v t} (h : Has (.list t) v) : Safe can (fun l => ∀ v ∈ l, Has t v) (asList v) := by
  cases v <;> simp only [Has] at h
  exact Safe.value h

theorem Safe.rounds {can t u body l} (hl : ∀ v ∈ l, Has t v) (hb : ∀ v, Has t v → Safe can (Has u) (body v)) :
    Safe can (fun l => ∀ v ∈ l, Has u v) (rounds body l) := by
  induction l with
  | nil => exact Safe.value (by simp)
  | cons v l ih =>
    refine .andThen .pay fun _ _ => .andThen (hb v (hl v (by simp))) fun x hx => .andThen (ih fun w hw => hl w (by simp [hw])) fun xs hxs => .value ?_
    intro w hw
    rcases List.mem_cons.mp hw with rfl | hw
    · exact hx
    · exact hxs w hw

theorem Safe.handOn {can t u body l} (hl : ∀ v ∈ l, Has t v) (hb : ∀ v s, Has t v → Has u s → Safe can (Has u) (body v s)) :
    ∀ s, Has u s → Safe can (Has u) (handOn body l s) := by
  induction l with
  | nil => exact fun s hs => .value hs
  | cons v l ih =>
    exact fun s hs => .andThen .pay fun _ _ => .andThen (hb v s (hl v (by simp)) hs) fun s hs => ih (fun w hw => hl w (by simp [hw])) s hs

theorem Safe.roundsTo {can u body} (hb : ∀ v, Has .int v → Safe can (Has u) (body v)) :
    ∀ n i, Safe can (fun l => ∀ v ∈ l, Has u v) (roundsTo body n i) := by
  intro n
  induction n with
  | zero => exact fun _ => .value (by simp)
  | succ n ih =>
    refine fun i => .andThen .pay fun _ _ => .andThen (hb _ trivial) fun x hx => .andThen (ih _) fun xs hxs => .value ?_
    intro w hw
    rcases List.mem_cons.mp hw with rfl | hw
    · exact hx
    · exact hxs w hw

/-- Whether each function that can be called gives what its head says -/
def Fns (sigs : List Sig) (fns : List Fn) : Prop :=
  ∀ (f : Nat) (s : Sig), sigs[f]? = some s → ∃ fn : Fn, fns[f]? = some fn ∧
    ∀ can x y, Has s.first x → Has s.second y → Safe can (Has s.back) (fn x y)

/-- Progress and preservation: what the checker gives a type has a value of that type, or one of the ends that the language allows -/
theorem sound {sigs fns} (hf : Fns sigs fns) (can : Bool) : ∀ (x : Expr) (g : List Ty) (e : List Val) (t : Ty),
    infer sigs can x g = some t → Fits g e → Safe can (Has t) (eval fns x e) := by
  intro x
  induction x with
  | int n => intro g e t h _; simp only [infer, Option.some.injEq] at h; subst h; exact .value trivial
  | bool n => intro g e t h _; simp only [infer, Option.some.injEq] at h; subst h; exact .value trivial
  | var i =>
    intro g e t h he
    obtain ⟨v, hv, ht⟩ := he i t (by simpa [infer] using h)
    simp only [eval, hv]
    exact .value ht
  | add a b iha ihb =>
    intro g e t h he
    simp only [infer] at h
    split at h <;> simp only [Option.some.injEq, reduceCtorEq] at h
    rename_i h1 h2; subst h
    exact .andThen (iha g e _ h1 he) fun x hx => .andThen (ihb g e _ h2 he) fun y hy =>
      .andThen (.asInt hx) fun _ _ => .andThen (.asInt hy) fun _ _ => .whole
  | less a b iha ihb =>
    intro g e t h he
    simp only [infer] at h
    split at h <;> simp only [Option.some.injEq, reduceCtorEq] at h
    rename_i h1 h2; subst h
    exact .andThen (iha g e _ h1 he) fun x hx => .andThen (ihb g e _ h2 he) fun y hy =>
      .andThen (.asInt hx) fun _ _ => .andThen (.asInt hy) fun _ _ => .value trivial
  | ite c a b ihc iha ihb =>
    intro g e t h he
    simp only [infer] at h
    split at h
    · rename_i t1 t2 h1 h2 h3
      split at h <;> simp only [Option.some.injEq, reduceCtorEq] at h
      rename_i heq; subst heq; subst h
      refine .andThen (ihc g e _ h1 he) fun x hx => .andThen (.asBool hx) fun x _ => ?_
      cases x
      · exact ihb g e _ h3 he
      · exact iha g e _ h2 he
    · simp at h
  | bind a b iha ihb =>
    intro g e t h he
    simp only [infer] at h
    split at h
    · rename_i t1 h1
      split at h
      · exact .andThen (iha g e _ h1 he) fun x hx => ihb _ _ _ h (he.cons hx)
      · simp at h
    · simp at h
  | say a b iha ihb =>
    intro g e t h he
    simp only [infer] at h
    split at h
    · rename_i h1
      exact .andThen (iha g e _ h1 he) fun x _ => .andThen .note fun _ _ => ihb g e _ h he
    · simp at h
  | least a k iha =>
    intro g e t h he
    simp only [infer] at h
    split at h <;> simp only [Option.some.injEq, reduceCtorEq] at h
    rename_i h1; subst h
    refine .andThen .pay fun _ _ => .andThen (iha g e _ h1 he) fun x hx => .andThen (.asInt hx) fun n _ => ?_
    split
    · exact .value trivial
    · intro s hs; simp [fail, Has, hs]
  | ok a iha =>
    intro g e t h he
    simp only [infer, Option.map_eq_some_iff] at h
    obtain ⟨u, h1, rfl⟩ := h
    exact .andThen (iha g e _ h1 he) fun x hx => .value hx
  | try_ a iha =>
    intro g e t h he
    simp only [infer] at h
    split at h
    · rename_i u h1
      split at h <;> simp only [Option.some.injEq, reduceCtorEq] at h
      rename_i hc; subst h; subst hc
      refine .andThen (iha g e _ h1 he) fun x hx => ?_
      cases x <;> simp only [Has] at hx
      · exact .value hx
      · intro s hs; simp [stop, hs]
    · simp at h
  | onRes a b c iha ihb ihc =>
    intro g e t h he
    simp only [infer] at h
    split at h
    · rename_i u h1
      split at h
      · split at h
        · rename_i u1 u2 h2 h3
          split at h <;> simp only [Option.some.injEq, reduceCtorEq] at h
          rename_i heq; subst heq; subst h
          refine .andThen (iha g e _ h1 he) fun x hx => ?_
          cases x <;> simp only [Has] at hx
          · exact ihb _ _ _ h2 (he.cons hx)
          · exact .andThen .name fun _ _ => ihc _ _ _ h3 he
        · simp at h
      · simp at h
    · simp at h
  | onOpt a b c iha ihb ihc =>
    intro g e t h he
    simp only [infer] at h
    split at h
    · rename_i u h1
      split at h
      · split at h
        · rename_i u1 u2 h2 h3
          split at h <;> simp only [Option.some.injEq, reduceCtorEq] at h
          rename_i heq; subst heq; subst h
          refine .andThen (iha g e _ h1 he) fun x hx => ?_
          cases x <;> simp only [Has] at hx
          · exact ihc _ _ _ h3 he
          · exact ihb _ _ _ h2 (he.cons hx)
        · simp at h
      · simp at h
    · simp at h
  | pair a b iha ihb =>
    intro g e t h he
    simp only [infer] at h
    split at h
    · rename_i t1 t2 h1 h2
      split at h <;> simp only [Option.some.injEq, reduceCtorEq] at h
      rename_i heq; subst heq; subst h
      refine .andThen (iha g e _ h1 he) fun x hx => .andThen (ihb g e _ h2 he) fun y hy => .value ?_
      intro v hv
      simp only [List.mem_cons, List.not_mem_nil, or_false] at hv
      rcases hv with rfl | rfl <;> assumption
    · simp at h
  | first a iha =>
    intro g e t h he
    simp only [infer] at h
    split at h <;> simp only [Option.some.injEq, reduceCtorEq] at h
    rename_i u h1; subst h
    refine .andThen (iha g e _ h1 he) fun x hx => .andThen (.asList hx) fun l hl => ?_
    cases l with
    | nil => exact .value trivial
    | cons v l => exact .value (hl v (by simp))
  | count a iha =>
    intro g e t h he
    simp only [infer] at h
    split at h
    · rename_i u h1
      split at h <;> simp only [Option.some.injEq, reduceCtorEq] at h
      subst h
      exact .andThen (iha g e _ h1 he) fun x hx => .andThen (.asList hx) fun l _ => .value trivial
    · simp at h
  | each a b iha ihb =>
    intro g e t h he
    simp only [infer] at h
    split at h
    · rename_i u h1
      split at h
      · simp only [Option.map_eq_some_iff] at h
        obtain ⟨w, h2, rfl⟩ := h
        exact .andThen (iha g e _ h1 he) fun x hx => .andThen (.asList hx) fun l hl =>
          .andThen (.rounds hl fun v hv => ihb _ _ _ h2 (he.cons hv)) fun l hl => .value hl
      · simp at h
    · simp at h
  | upTo a b iha ihb =>
    intro g e t h he
    simp only [infer] at h
    split at h
    · rename_i h1
      simp only [Option.map_eq_some_iff] at h
      obtain ⟨w, h2, rfl⟩ := h
      exact .andThen (iha g e _ h1 he) fun x hx => .andThen (.asInt hx) fun n _ =>
        .andThen (.roundsTo (fun v hv => ihb _ _ _ h2 (he.cons hv)) _ _) fun l hl => .value hl
    · simp at h
  | fold a s b iha ihs ihb =>
    intro g e t h he
    simp only [infer] at h
    split at h
    · rename_i t1 u h1 h2
      split at h
      · split at h <;> simp only [Option.some.injEq, reduceCtorEq] at h
        rename_i h3; subst h
        exact .andThen (iha g e _ h1 he) fun x hx => .andThen (.asList hx) fun l hl => .andThen (ihs g e _ h2 he) fun s hs =>
          .handOn hl (fun v s hv hs => ihb _ _ _ h3 ((he.cons hv).cons hs)) s hs
      · simp at h
    · simp at h
  | call f a b iha ihb =>
    intro g e t h he
    simp only [infer] at h
    split at h
    · rename_i s t1 t2 h0 h1 h2
      split at h <;> simp only [Option.some.injEq, reduceCtorEq] at h
      rename_i heq; obtain ⟨rfl, rfl⟩ := heq; subst h
      obtain ⟨fn, hfn, hs⟩ := hf f s h0
      refine .andThen .pay fun _ _ => .andThen (iha g e _ h1 he) fun x hx => .andThen (ihb g e _ h2 he) fun y hy => ?_
      simp only [hfn]
      exact hs can x y hx hy
    · simp at h

theorem returned_safe {t back : Ty} {can can' ends body} (hb : Safe can (Has t) body)
    (hc : can = match back with | .res _ => true | _ => false)
    (he : (ends = .same ∧ t = back) ∨ (ends = .inside ∧ Ty.res t = back)) : Safe can' (Has back) (returned can ends body) := by
  intro s hs
  have h := hb s hs
  unfold returned
  rcases hm : body s with ⟨r, s'⟩
  rw [hm] at h
  cases r with
  | ok v =>
    rcases he with ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩
    · exact ⟨by simpa using h.1, h.2⟩
    · exact ⟨by simpa [Has] using h.1, h.2⟩
  | error why => cases why with
    | fail k =>
      obtain ⟨hcan, h⟩ := h
      subst hcan
      cases back <;> simp at hc
      exact ⟨trivial, h⟩
    | stuck => exact h
    | steps => exact h
    | large => exact h

/-- Every function that the checker accepts does what its head says, also when it calls the ones before -/
theorem linked : ∀ (ds : List Def) sigs fns, link ds = some (sigs, fns) → Fns sigs fns := by
  intro ds
  induction ds with
  | nil =>
    intro sigs fns h
    simp only [link, Option.some.injEq, Prod.mk.injEq] at h
    obtain ⟨rfl, rfl⟩ := h
    intro f s hf; simp at hf
  | cons d ds ih =>
    intro sigs fns h
    simp only [link, Option.bind_eq_bind, Option.bind_eq_some_iff] at h
    obtain ⟨⟨sigs', fns'⟩, h1, ends, h2, h3⟩ := h
    simp only [Option.pure_def, Option.some.injEq, Prod.mk.injEq] at h3
    obtain ⟨rfl, rfl⟩ := h3
    have hbefore := ih _ _ h1
    intro f s hf
    cases f with
    | succ f => simpa using hbefore f s (by simpa using hf)
    | zero =>
      simp only [List.getElem?_cons_zero, Option.some.injEq] at hf
      subst hf
      refine ⟨_, List.getElem?_cons_zero, fun can x y hx hy => ?_⟩
      unfold Def.ends at h2
      simp only at h2
      split at h2
      · split at h2
        · rename_i t ht
          have hb : Safe _ (Has t) (eval fns' d.body [y, x]) :=
            sound hbefore _ d.body _ _ _ ht (.cons (.cons (by intro i t h; simp at h) hx) hy)
          refine returned_safe hb rfl ?_
          split at h2
          · rename_i heq; simp only [Option.some.injEq] at h2; exact .inl ⟨h2.symm, heq⟩
          · split at h2
            · rename_i heq; simp only [Option.some.injEq] at h2; exact .inr ⟨h2.symm, heq⟩
            · simp at h2
        · simp at h2
      · simp at h2

/-- What the whole program says that calls the last function with two numbers -/
def run (steps : Nat) (ds : List Def) (x y : Int) : Option (Except Stop Val × State) :=
  match link ds with
  | some (_, fn :: _) => some (fn (.int x) (.int y) { left := steps, log := [] })
  | _ => none

/-- An accepted model never takes a path that only a mistake of the checker can take, and what it says is of the type that it promises -/
theorem never_stuck {steps d ds x y r s} (hd : d.sig.first = .int ∧ d.sig.second = .int)
    (h : run steps (d :: ds) x y = some (r, s)) :
    r ≠ .error .stuck ∧ ∀ v, r = .ok v → Has d.sig.back v := by
  unfold run at h
  split at h
  · rename_i sigs fn fns hl
    have hsig : sigs[0]? = some d.sig := by
      simp only [link, Option.bind_eq_bind, Option.bind_eq_some_iff] at hl
      obtain ⟨_, _, _, _, h3⟩ := hl
      simp only [Option.pure_def, Option.some.injEq, Prod.mk.injEq] at h3
      simp [← h3.1]
    obtain ⟨fn', hfn, hs⟩ := linked _ _ _ hl 0 _ hsig
    simp only [List.getElem?_cons_zero, Option.some.injEq] at hfn
    subst hfn
    have := hs false (.int x) (.int y) (by rw [hd.1]; trivial) (by rw [hd.2]; trivial) { left := steps, log := [] } rfl
    simp only [Option.some.injEq] at h
    rw [h] at this
    constructor
    · rintro rfl; exact this
    · rintro v rfl; exact this.1
  · simp at h

/-- Once a limit is met, that limit is what comes of the whole run, whatever the model does with failures -/
theorem limit_ends {steps d ds x y r s why} (hd : d.sig.first = .int ∧ d.sig.second = .int)
    (h : run steps (d :: ds) x y = some (r, s)) (ho : s.over = some why) : r = .error why := by
  unfold run at h
  split at h
  · rename_i sigs fn fns hl
    have hsig : sigs[0]? = some d.sig := by
      simp only [link, Option.bind_eq_bind, Option.bind_eq_some_iff] at hl
      obtain ⟨_, _, _, _, h3⟩ := hl
      simp only [Option.pure_def, Option.some.injEq, Prod.mk.injEq] at h3
      simp [← h3.1]
    obtain ⟨fn', hfn, hs⟩ := linked _ _ _ hl 0 _ hsig
    simp only [List.getElem?_cons_zero, Option.some.injEq] at hfn
    subst hfn
    have := hs false (.int x) (.int y) (by rw [hd.1]; trivial) (by rw [hd.2]; trivial) { left := steps, log := [] } rfl
    simp only [Option.some.injEq] at h
    rw [h] at this
    cases r with
    | ok v => simp [this.2.1] at ho
    | error w => cases w <;> simp_all
  · simp at h

end Semantics
