import Strength.Decision

/-!
A condition of a test that may carry an answer may also count against it

How warm a test was, how damp the bars, how much of them was plastic: in each such kind a test can be harsher than what the part
gets. A result from harsher conditions may carry an answer, as the part takes at least as much. Then a worse result from there has to
count too, or somebody could take the bars that held and set aside those that broke beside them. This is about any kinds of conditions
in any number, with a level that is higher when it is harsher, or none when nobody says it
-/

namespace Strength

/-- One result of a test. `cap` is what it gives against a part, and `careful` what a part may rest on, if it is good enough for that -/
structure Result (Kind : Type) where
  level : Kind → Option Rat
  careful : Option Rat
  cap : Rat

/-- It has a careful end, and every kind of condition is known to be as harsh as for the part or harsher -/
def Result.Carries (r : Result Kind) (part : Kind → Rat) : Prop :=
  r.careful.isSome ∧ ∀ k, ∃ l, r.level k = some l ∧ part k ≤ l

/-- It is set aside only for a kind of condition that is known to be harsher than for the part and than for everything that carries -/
def Result.Counts (r : Result Kind) (e : List (Result Kind)) (part : Kind → Rat) : Prop :=
  ∀ k l, r.level k = some l → l ≤ part k ∨ ∃ c ∈ e, c.Carries part ∧ ∃ m, c.level k = some m ∧ l ≤ m

/-- The stresses that a list of results lets a part have -/
structure Lets (e : List (Result Kind)) (part : Kind → Rat) (stress : Rat) : Prop where
  carried : ∃ r ∈ e, r.Carries part
  careful : ∀ r ∈ e, r.Carries part → ∀ c, r.careful = some c → stress < c
  capped : ∀ r ∈ e, r.Counts e part → stress < r.cap

/-- **One more result never lets a part have more**, once something carries the answer, wherever it stands in the list -/
theorem more_results_never_raise (e more : List (Result Kind)) (part : Kind → Rat) (stress : Rat) (keeps : ∀ r ∈ e, r ∈ more)
    (carried : ∃ r ∈ e, r.Carries part) (h : Lets more part stress) : Lets e part stress := by
  refine ⟨carried, fun r hr => h.careful r (keeps r hr), fun r hr n => h.capped r (keeps r hr) ?_⟩
  intro k l hl
  rcases n k l hl with mild | ⟨c, hc, m⟩
  · exact .inl mild
  · exact .inr ⟨c, keeps c hc, m⟩

/-- **What may carry may also count against**: where every kind of condition of a result is one under which something carries the
answer, or is no harsher than for the part, or is not said, no stress is left that the result forbids. Each kind may have its own
result that carries under it -/
theorem same_conditions_count (e : List (Result Kind)) (part : Kind → Rat) (stress : Rat) (worse : Result Kind) (there : worse ∈ e)
    (same : ∀ k, worse.level k = none ∨ (∃ l, worse.level k = some l ∧ l ≤ part k)
      ∨ ∃ c ∈ e, c.Carries part ∧ c.level k = worse.level k) (h : Lets e part stress) : stress < worse.cap := by
  refine h.capped worse there ?_
  intro k l hl
  rcases same k with none | ⟨m, hm, le⟩ | ⟨c, hc, carries, eq⟩
  · rw [none] at hl; cases hl
  · rw [hm] at hl; cases hl; exact .inl le
  · exact .inr ⟨c, hc, carries, l, by rw [eq, hl], Rat.le_refl⟩

/-- **Nothing is set aside without a reason that would also keep it from being compared**: there is a kind of condition that is known to be
harsher than the part gets, and harsher than in anything that carries the answer -/
theorem set_aside_for_a_reason (e : List (Result Kind)) (part : Kind → Rat) (r : Result Kind) (n : ¬ r.Counts e part) :
    ∃ k l, r.level k = some l ∧ part k < l ∧ ∀ c ∈ e, c.Carries part → ∀ m, c.level k = some m → m < l := by
  apply Classical.byContradiction
  intro no
  apply n
  intro k l hl
  apply Classical.byContradiction
  intro far
  apply no
  refine ⟨k, l, hl, ?_, ?_⟩
  · apply Classical.byContradiction; intro h; exact far (.inl (by grind))
  · intro c hc carries m hm
    apply Classical.byContradiction; intro h; exact far (.inr ⟨c, hc, carries, m, hm, by grind⟩)

/-- The rule that sets aside whatever is harsher than for the part, also where bars from such conditions carry the answer -/
structure LetsWithout (e : List (Result Kind)) (part : Kind → Rat) (stress : Rat) : Prop where
  carried : ∃ r ∈ e, r.Carries part
  careful : ∀ r ∈ e, r.Carries part → ∀ c, r.careful = some c → stress < c
  capped : ∀ r ∈ e, (∀ k l, r.level k = some l → l ≤ part k) → stress < r.cap

/-- **That rule is wrong for every kind of condition**: one result carries 30 MPa under harsher conditions, another from the same
conditions shows 2 MPa without a spread, and 20 MPa are still allowed. The right rule does not allow them -/
theorem setting_harsher_aside_is_wrong : ∃ (e : List (Result Unit)) (part : Unit → Rat), LetsWithout e part 20 ∧ ¬ Lets e part 20
    ∧ ∃ worse ∈ e, worse.cap = 2 ∧ ∃ c ∈ e, c.Carries part ∧ c.level = worse.level := by
  let good : Result Unit := ⟨fun _ => some 40, some 30, 30⟩
  let bad : Result Unit := ⟨fun _ => some 40, none, 2⟩
  have carries : good.Carries fun _ => 23 := ⟨rfl, fun _ => ⟨40, rfl, show (23 : Rat) ≤ 40 by decide⟩⟩
  refine ⟨[good, bad], fun _ => 23, ⟨⟨good, by simp, carries⟩, ?_, ?_⟩, ?_, bad, by simp, rfl, good, by simp, carries, rfl⟩
  · intro r hr _ c hc
    simp only [List.mem_cons, List.not_mem_nil, or_false] at hr
    rcases hr with rfl | rfl
    · cases hc; decide
    · cases hc
  · intro r hr mild
    simp only [List.mem_cons, List.not_mem_nil, or_false] at hr
    rcases hr with rfl | rfl <;> exact absurd (mild () 40 rfl) (show ¬ (40 : Rat) ≤ 23 by decide)
  · intro h
    have := same_conditions_count _ _ 20 bad (by simp) (fun _ => .inr (.inr ⟨good, by simp, carries, rfl⟩)) h
    exact absurd this (by decide)

end Strength
