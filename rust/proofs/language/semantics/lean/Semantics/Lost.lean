import Semantics.Sound

/-!
Where a failure can get lost

The checker asks that something reads each value that can hold a failure. In code without branches, loops and calls that is enough: when the
code gives a value, every failure that was made on the way is inside of that value, or `dbg` said it. With any of the constructs that
`straight` leaves out it is not enough, and an example for each of them shows how
-/

namespace Semantics

/-- The failures inside of a value -/
def Val.faults : Val → List Nat
  | .int _ | .bool _ | .none => []
  | .list l => l.attach.flatMap fun ⟨v, _⟩ => v.faults
  | .some v | .ok v => v.faults
  | .err k => [k]
termination_by v => sizeOf v

/-- The failures that somebody can see after a step: those in a value and those that `dbg` said -/
def seen (l : List Val) (k : Nat) : Prop := ∃ v ∈ l, k ∈ v.faults

theorem seen_list {l k} : k ∈ (Val.list l).faults ↔ seen l k := by
  simp [Val.faults, seen]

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
    obtain ⟨w, hw, hk⟩ := seen_list.mp hk
    simp [ih w (h w hw) hf] at hk
  | opt t ih =>
    intro v h hf
    cases v <;> simp only [Has] at h
    · simp [Val.faults]
    · simpa [Val.faults] using ih _ h hf
  | res t _ => intro v _ hf; simp [Ty.fails] at hf

/-- Code that runs each of its steps once -/
def Expr.straight : Expr → Bool
  | .int _ | .bool _ | .var _ => true
  | .add a b | .less a b | .pair a b | .bind a b | .say a b => a.straight && b.straight
  | .least a _ | .ok a | .try_ a => a.straight
  | _ => false

/-- What straight code does with failures when it gives a value: it forgets nothing that was said, and shows what it made and what is in the
variables that it reads -/
def Keeps (x : Expr) (e : List Val) (s s' : State) (v : Val) : Prop :=
  (∀ k, seen s.log k → seen s'.log k)
  ∧ (∀ k ∈ s'.made, k ∈ s.made ∨ k ∈ v.faults ∨ seen s'.log k)
  ∧ ∀ (i : Nat) (w : Val), x.reads i → e[i]? = some w → ∀ k ∈ w.faults, k ∈ v.faults ∨ seen s'.log k

theorem andThen_ok {a : Flow α} {f : α → Flow β} {s s' : State} {v : β} (h : andThen a f s = (.ok v, s')) :
    ∃ x m, a s = (.ok x, m) ∧ f x m = (.ok v, s') := by
  unfold andThen at h
  rcases hm : a s with ⟨r, m⟩
  rw [hm] at h
  cases r with
  | ok x => exact ⟨x, m, rfl, h⟩
  | error w => simp at h

theorem asInt_ok {v n s s'} (h : asInt v s = (.ok n, s')) : v = .int n ∧ s' = s := by
  cases v <;> simp_all [asInt, value, stop]

theorem has_of {sigs fns can x g e t s v s'} (hf : Fns sigs fns) (h : infer sigs can x g = some t) (he : Fits g e) (ho : s.over = none)
    (hx : eval fns x e s = (.ok v, s')) : Has t v ∧ s'.over = none := by
  have := sound hf can x g e t h he s ho
  rw [hx] at this
  exact ⟨this.1, this.2.1⟩

theorem nothing_lost {sigs fns} (hf : Fns sigs fns) (can : Bool) : ∀ (x : Expr) (g : List Ty) (e : List Val) (t : Ty) (s s' : State) (v : Val),
    x.straight → infer sigs can x g = some t → Fits g e → s.over = none → eval fns x e s = (.ok v, s') → Keeps x e s s' v := by
  intro x
  induction x with
  | int n =>
    intro g e t s s' v _ _ _ _ hx
    simp only [eval, value, Prod.mk.injEq, Except.ok.injEq] at hx
    obtain ⟨_, rfl⟩ := hx
    exact ⟨fun _ h => h, fun k h => .inl h, fun _ _ h => by simp [Expr.reads] at h⟩
  | bool n =>
    intro g e t s s' v _ _ _ _ hx
    simp only [eval, value, Prod.mk.injEq, Except.ok.injEq] at hx
    obtain ⟨_, rfl⟩ := hx
    exact ⟨fun _ h => h, fun k h => .inl h, fun _ _ h => by simp [Expr.reads] at h⟩
  | var i =>
    intro g e t s s' v _ _ _ _ hx
    cases hw : e[i]? with
    | none => simp [eval, hw, stop] at hx
    | some w =>
      simp only [eval, hw, value, Prod.mk.injEq, Except.ok.injEq] at hx
      obtain ⟨rfl, rfl⟩ := hx
      refine ⟨fun _ h => h, fun k h => .inl h, fun j u hr hu k hk => ?_⟩
      simp only [Expr.reads, beq_iff_eq] at hr
      subst hr
      rw [hw] at hu
      cases hu
      exact .inl hk
  | add a b iha ihb =>
    intro g e t s s' v hs ht he ho hx
    simp only [Expr.straight, Bool.and_eq_true] at hs
    simp only [infer] at ht
    split at ht <;> try simp only [reduceCtorEq] at ht
    rename_i h1 h2
    obtain ⟨x, s1, hx1, hx⟩ := andThen_ok hx
    obtain ⟨y, s2, hx2, hx⟩ := andThen_ok hx
    obtain ⟨n, s3, hx3, hx⟩ := andThen_ok hx
    obtain ⟨m, s4, hx4, hy⟩ := andThen_ok hx
    obtain ⟨rfl, rfl⟩ := asInt_ok hx3
    obtain ⟨rfl, rfl⟩ := asInt_ok hx4
    have hs' : s' = s4 := by
      unfold whole at hy; split at hy <;> simp_all [value]
    subst hs'
    obtain ⟨_, ho1⟩ := has_of hf h1 he ho hx1
    obtain ⟨a1, a2, a3⟩ := iha _ _ _ _ _ _ hs.1 h1 he ho hx1
    obtain ⟨b1, b2, b3⟩ := ihb _ _ _ _ _ _ hs.2 h2 he ho1 hx2
    simp only [Val.faults, List.not_mem_nil, false_or] at a2 a3 b2 b3
    refine ⟨fun k h => b1 k (a1 k h), fun k h => ?_, fun i w hr hw k hk => ?_⟩
    · rcases b2 k h with h | h
      · rcases a2 k h with h | h
        · exact .inl h
        · exact .inr (.inr (b1 k h))
      · exact .inr (.inr h)
    · simp only [Expr.reads, Bool.or_eq_true] at hr
      rcases hr with hr | hr
      · exact .inr (b1 k (a3 i w hr hw k hk))
      · exact .inr (b3 i w hr hw k hk)
  | less a b iha ihb =>
    intro g e t s s' v hs ht he ho hx
    simp only [Expr.straight, Bool.and_eq_true] at hs
    simp only [infer] at ht
    split at ht <;> try simp only [reduceCtorEq] at ht
    rename_i h1 h2
    obtain ⟨x, s1, hx1, hx⟩ := andThen_ok hx
    obtain ⟨y, s2, hx2, hx⟩ := andThen_ok hx
    obtain ⟨n, s3, hx3, hx⟩ := andThen_ok hx
    obtain ⟨m, s4, hx4, hy⟩ := andThen_ok hx
    obtain ⟨rfl, rfl⟩ := asInt_ok hx3
    obtain ⟨rfl, rfl⟩ := asInt_ok hx4
    have hs' : s' = s4 := by simp_all [value]
    subst hs'
    obtain ⟨_, ho1⟩ := has_of hf h1 he ho hx1
    obtain ⟨a1, a2, a3⟩ := iha _ _ _ _ _ _ hs.1 h1 he ho hx1
    obtain ⟨b1, b2, b3⟩ := ihb _ _ _ _ _ _ hs.2 h2 he ho1 hx2
    simp only [Val.faults, List.not_mem_nil, false_or] at a2 a3 b2 b3
    refine ⟨fun k h => b1 k (a1 k h), fun k h => ?_, fun i w hr hw k hk => ?_⟩
    · rcases b2 k h with h | h
      · rcases a2 k h with h | h
        · exact .inl h
        · exact .inr (.inr (b1 k h))
      · exact .inr (.inr h)
    · simp only [Expr.reads, Bool.or_eq_true] at hr
      rcases hr with hr | hr
      · exact .inr (b1 k (a3 i w hr hw k hk))
      · exact .inr (b3 i w hr hw k hk)
  | bind a b iha ihb =>
    intro g e t s s' v hs ht he ho hx
    simp only [Expr.straight, Bool.and_eq_true] at hs
    simp only [infer] at ht
    split at ht
    · rename_i u h1
      split at ht
      · rename_i hh
        obtain ⟨x, s1, hx1, hx⟩ := andThen_ok hx
        obtain ⟨hu, ho1⟩ := has_of hf h1 he ho hx1
        obtain ⟨a1, a2, a3⟩ := iha _ _ _ _ _ _ hs.1 h1 he ho hx1
        obtain ⟨b1, b2, b3⟩ := ihb _ _ _ _ _ _ hs.2 ht (he.cons hu) ho1 hx
        -- this is what the rule of the checker is for
        have through : ∀ k ∈ x.faults, k ∈ v.faults ∨ seen s'.log k := by
          intro k hk
          simp only [heeds, Bool.or_eq_true, Bool.not_eq_true'] at hh
          rcases hh with hh | hh
          · simp [no_faults _ _ hu hh] at hk
          · exact b3 0 x hh (by simp) k hk
        refine ⟨fun k h => b1 k (a1 k h), fun k h => ?_, fun i w hr hw k hk => ?_⟩
        · rcases b2 k h with h | h
          · rcases a2 k h with h | h | h
            · exact .inl h
            · exact .inr (through k h)
            · exact .inr (.inr (b1 k h))
          · exact .inr h
        · simp only [Expr.reads, Bool.or_eq_true] at hr
          rcases hr with hr | hr
          · rcases a3 i w hr hw k hk with h | h
            · exact through k h
            · exact .inr (b1 k h)
          · exact b3 (i + 1) w hr (by simpa using hw) k hk
      · simp at ht
    · simp at ht
  | say a b iha ihb =>
    intro g e t s s' v hs ht he ho hx
    simp only [Expr.straight, Bool.and_eq_true] at hs
    simp only [infer] at ht
    split at ht
    · rename_i u h1
      obtain ⟨x, s1, hx1, hx⟩ := andThen_ok hx
      obtain ⟨_, s2, hx2, hx⟩ := andThen_ok hx
      simp only [note, Prod.mk.injEq, true_and] at hx2
      subst hx2
      obtain ⟨_, ho1⟩ := has_of hf h1 he ho hx1
      obtain ⟨a1, a2, a3⟩ := iha _ _ _ _ _ _ hs.1 h1 he ho hx1
      obtain ⟨b1, b2, b3⟩ := ihb _ _ _ _ _ _ hs.2 ht he (by simpa using ho1) hx
      have later : ∀ k, seen s1.log k → seen s'.log k := by
        rintro k ⟨w, hw, hk⟩
        exact b1 k ⟨w, by simp [hw], hk⟩
      have said : ∀ k ∈ x.faults, seen s'.log k := fun k hk => b1 k ⟨x, by simp, hk⟩
      refine ⟨fun k h => later k (a1 k h), fun k h => ?_, fun i w hr hw k hk => ?_⟩
      · rcases b2 k h with h | h
        · rcases a2 k h with h | h | h
          · exact .inl h
          · exact .inr (.inr (said k h))
          · exact .inr (.inr (later k h))
        · exact .inr h
      · simp only [Expr.reads, Bool.or_eq_true] at hr
        rcases hr with hr | hr
        · rcases a3 i w hr hw k hk with h | h
          · exact .inr (said k h)
          · exact .inr (later k h)
        · exact b3 i w hr hw k hk
    · simp at ht
  | least a n iha =>
    intro g e t s s' v hs ht he ho hx
    simp only [Expr.straight] at hs
    simp only [infer] at ht
    split at ht <;> try simp only [reduceCtorEq] at ht
    rename_i h1
    obtain ⟨_, s0, hx0, hx⟩ := andThen_ok hx
    obtain ⟨x, s1, hx1, hx⟩ := andThen_ok hx
    obtain ⟨m, s2, hx2, hy⟩ := andThen_ok hx
    obtain ⟨rfl, rfl⟩ := asInt_ok hx2
    have h0 : s0.log = s.log ∧ s0.made = s.made ∧ s0.over = none := by
      unfold pay at hx0
      split at hx0 <;> simp only [Prod.mk.injEq, reduceCtorEq, false_and, true_and] at hx0
      subst hx0
      exact ⟨rfl, rfl, ho⟩
    obtain ⟨a1, a2, a3⟩ := iha _ _ _ _ _ _ hs h1 he h0.2.2 hx1
    rw [h0.1] at a1
    rw [h0.2.1] at a2
    simp only [Val.faults, List.not_mem_nil, false_or] at a2 a3
    split at hy
    · simp only [value, Prod.mk.injEq, Except.ok.injEq] at hy
      obtain ⟨rfl, rfl⟩ := hy
      refine ⟨a1, fun k h => ?_, fun i w hr hw k hk => .inr (a3 i w hr hw k hk)⟩
      rcases a2 k h with h | h
      · exact .inl h
      · exact .inr (.inr h)
    · simp only [fail, Prod.mk.injEq, Except.ok.injEq] at hy
      obtain ⟨rfl, rfl⟩ := hy
      refine ⟨a1, fun k h => ?_, fun i w hr hw k hk => .inr (a3 i w hr hw k hk)⟩
      rcases List.mem_cons.mp h with rfl | h
      · exact .inr (.inl (by simp [Val.faults]))
      · rcases a2 k h with h | h
        · exact .inl h
        · exact .inr (.inr h)
  | ok a iha =>
    intro g e t s s' v hs ht he ho hx
    simp only [Expr.straight] at hs
    simp only [infer, Option.map_eq_some_iff] at ht
    obtain ⟨u, h1, _⟩ := ht
    obtain ⟨x, s1, hx1, hx⟩ := andThen_ok hx
    simp only [value, Prod.mk.injEq, Except.ok.injEq] at hx
    obtain ⟨rfl, rfl⟩ := hx
    simpa [Keeps, Val.faults, Expr.reads] using iha _ _ _ _ _ _ hs h1 he ho hx1
  | try_ a iha =>
    intro g e t s s' v hs ht he ho hx
    simp only [Expr.straight] at hs
    simp only [infer] at ht
    split at ht
    · rename_i u h1
      obtain ⟨x, s1, hx1, hx⟩ := andThen_ok hx
      cases x <;> simp only [stop, value, Prod.mk.injEq, Except.ok.injEq, reduceCtorEq, false_and] at hx
      obtain ⟨rfl, rfl⟩ := hx
      simpa [Keeps, Val.faults, Expr.reads] using iha _ _ _ _ _ _ hs h1 he ho hx1
    · simp at ht
  | pair a b iha ihb =>
    intro g e t s s' v hs ht he ho hx
    simp only [Expr.straight, Bool.and_eq_true] at hs
    simp only [infer] at ht
    split at ht
    · rename_i h1 h2
      obtain ⟨x, s1, hx1, hx⟩ := andThen_ok hx
      obtain ⟨y, s2, hx2, hx⟩ := andThen_ok hx
      simp only [value, Prod.mk.injEq, Except.ok.injEq] at hx
      obtain ⟨rfl, rfl⟩ := hx
      obtain ⟨_, ho1⟩ := has_of hf h1 he ho hx1
      obtain ⟨a1, a2, a3⟩ := iha _ _ _ _ _ _ hs.1 h1 he ho hx1
      obtain ⟨b1, b2, b3⟩ := ihb _ _ _ _ _ _ hs.2 h2 he ho1 hx2
      have both : ∀ k, k ∈ (Val.list [x, y]).faults ↔ k ∈ x.faults ∨ k ∈ y.faults := by
        intro k; rw [seen_list]; simp [seen]
      refine ⟨fun k h => b1 k (a1 k h), fun k h => ?_, fun i w hr hw k hk => ?_⟩
      · rw [both]
        rcases b2 k h with h | h | h
        · rcases a2 k h with h | h | h
          · exact .inl h
          · exact .inr (.inl (.inl h))
          · exact .inr (.inr (b1 k h))
        · exact .inr (.inl (.inr h))
        · exact .inr (.inr h)
      · rw [both]
        simp only [Expr.reads, Bool.or_eq_true] at hr
        rcases hr with hr | hr
        · rcases a3 i w hr hw k hk with h | h
          · exact .inl (.inl h)
          · exact .inr (b1 k h)
        · rcases b3 i w hr hw k hk with h | h
          · exact .inl (.inr h)
          · exact .inr h
    · simp at ht
  | _ => intro g e t s s' v hs; simp [Expr.straight] at hs

/-- A failure that the checker accepts and that is gone at the end: it was made, the code gave a whole number, and nothing was said -/
def lost (x : Expr) : Bool :=
  (infer [] true x []).isSome && match eval [] x [] { left := 10, log := [] } with
    | (.ok (.int _), s) => s.log.isEmpty && !s.made.isEmpty
    | _ => false

/-- `let r = least(0, ..); if false { r? } else { 1 }` -/
example : lost (.bind (.least (.int 0) 1) (.ite (.bool false) (.try_ (.var 0)) (.int 1))) = true := by decide
/-- `let r = least(0, ..); let l = for i in 0..0 { r? }; l.len()` -/
example : lost (.bind (.least (.int 0) 1) (.count (.upTo (.int 0) (.try_ (.var 1))))) = true := by decide
/-- `[least(0, ..), least(0, ..)].len()` -/
example : lost (.count (.pair (.least (.int 0) 1) (.least (.int 0) 2))) = true := by decide
/-- `match [least(3, ..), least(0, ..)].first() { Some(r) => r?, None => 0 }` -/
example : lost (.onOpt (.first (.pair (.least (.int 3) 1) (.least (.int 0) 2))) (.try_ (.var 0)) (.int 0)) = true := by decide
/-- `match least(0, ..) { Ok(x) => x, Err(_) => 0 }`, which is the way that the language has for it -/
example : lost (.onRes (.least (.int 0) 1) (.var 0) (.int 0)) = true := by decide
/-- Without a branch it is not lost -/
example : lost (.bind (.least (.int 0) 1) (.try_ (.var 0))) = false := by decide

end Semantics
