import Strength.Edge

/-!
The two nets on computed answers: balance over cuts, and movement of held faces

A lattice passes the cut net only when its high end reaches at least the floor from force/moment balance over checked cuts (and the
worst line tells at least the required share of the section balance). It passes the held-face net only when every spot on every held
face moves by at most a small share of the largest movement of the part. Either net can only take a `Holds` (or a `Fails`) away and
replace the range with `NotClear`; neither can ever produce `Holds` or `Fails`
-/

namespace Strength

/-- What the cut-balance net leaves of a range: `some r` only when `told` holds and the high end reaches `floor` -/
def cutNet (r : Range) (floor : Rat) (told : Bool) : Option Range :=
  if told && floor ≤ r.high then some r else none

/-- The verdict when a computed range passes through a net: `none` turns any decision with limits into `NotClear` -/
def decideChecked (checked : Option Range) (e : Ends) (s : Safety) : Verdict :=
  match checked with
  | some r => decideEnds r e s
  | none =>
    match e.careful, e.upper with
    | none, none => .notSupported
    | _, _ => .notClear

/-- **A net never manufactures `Holds` or `Fails`**: when it rejects a range, the verdict is `NotClear` or `NotSupported` -/
theorem net_reject_never_holds_or_fails (e : Ends) (s : Safety) :
    decideChecked none e s ≠ .holds ∧ decideChecked none e s ≠ .fails := by
  unfold decideChecked
  cases e.careful <;> cases e.upper <;> simp

/-- **The cut net only ever takes `Holds` away**: if the checked answer holds, the raw range held too -/
theorem cutNet_only_takes_holds (r : Range) (floor : Rat) (told : Bool) (e : Ends) (s : Safety) :
    (decideChecked (cutNet r floor told) e s = .holds → decideEnds r e s = .holds)
    ∧ (decideChecked (cutNet r floor told) e s = .fails → decideEnds r e s = .fails) := by
  unfold cutNet
  split
  · simp [decideChecked]
  · have h := net_reject_never_holds_or_fails e s
    exact ⟨fun eq => absurd eq h.1, fun eq => absurd eq h.2⟩

/-- **No `Holds` has a high end below the cut floor**, and the cut floor itself times safety stays strictly below the careful end -/
theorem cutNet_holds_above_floor (r : Range) (floor : Rat) (told : Bool) (e : Ends) (s : Safety)
    (h : decideChecked (cutNet r floor told) e s = .holds) :
    told = true ∧ floor ≤ r.high ∧ ∃ c, e.careful = some c ∧ floor * s.times < c := by
  unfold cutNet at h
  split at h
  · next cond =>
    simp only [decideChecked] at h
    obtain ⟨c, hc, lt⟩ := (decideEnds_holds r e s).mp h
    simp only [Bool.and_eq_true, decide_eq_true_eq] at cond
    have := times_mono cond.2 (Rat.le_of_lt s.pos)
    exact ⟨cond.1, cond.2, c, hc, by grind⟩
  · exact absurd h (net_reject_never_holds_or_fails e s).1

/-- **A glued groove whose high end falls below the cut floor never holds** -/
theorem cutNet_rejects_glued (r : Range) (floor : Rat) (told : Bool) (e : Ends) (s : Safety)
    (below : r.high < floor) : decideChecked (cutNet r floor told) e s ≠ .holds := by
  intro h
  have := (cutNet_holds_above_floor r floor told e s h).2.1
  grind

/-- What a buggy net that only checks differences within a held face would check: `max - min ≤ share * partMax` -/
def diffOnlyNet (heldMoves : List Rat) (partMax share : Rat) : Bool :=
  match heldMoves with
  | [] => true
  | first :: rest =>
    let hi := rest.foldl max first
    let lo := rest.foldl min first
    hi - lo ≤ share * partMax

/-- The held-face net: every spot on a held face moves by at most `share * partMax` -/
def heldNet (heldMoves : List Rat) (partMax share : Rat) : Bool :=
  heldMoves.all fun m => m ≤ share * partMax

/-- **Every spot of a held face is checked**: if `heldNet` passes, no spot exceeds the share -/
theorem heldNet_checks_every_spot (heldMoves : List Rat) (partMax share : Rat)
    (ok : heldNet heldMoves partMax share = true) :
    ∀ m ∈ heldMoves, m ≤ share * partMax := by
  intro m hm
  simp only [heldNet, List.all_eq_true, decide_eq_true_eq] at ok
  exact ok m hm

/-- **Any single loose spot fails the held-face net**, so holding only one part of a face does not pass -/
theorem heldNet_catches_any_loose_spot (heldMoves : List Rat) (partMax share m : Rat)
    (hm : m ∈ heldMoves) (loose : share * partMax < m) :
    heldNet heldMoves partMax share = false := by
  by_cases ok : heldNet heldMoves partMax share = true
  · have := heldNet_checks_every_spot heldMoves partMax share ok m hm
    grind
  · cases h : heldNet heldMoves partMax share
    · rfl
    · exact absurd h ok

/-- **Counterexample: a held face that shifts rigidly as a whole** fools a net that only checks differences within the face, while
`heldNet` catches it because it measures movement magnitude at every spot -/
theorem rigid_shift_fools_diff_only :
    let heldMoves : List Rat := [1, 1, 1]
    let partMax : Rat := 2
    let share : Rat := 3 / 1000
    diffOnlyNet heldMoves partMax share = true ∧ heldNet heldMoves partMax share = false := by
  decide +kernel

/-- **Counterexample: holding only one part of a face** (one spot at `0`, another moving by `1/10`) is caught by `heldNet` -/
theorem partial_hold_caught :
    let heldMoves : List Rat := [0, 1 / 10]
    let partMax : Rat := 2
    let share : Rat := 3 / 1000
    heldNet heldMoves partMax share = false := by
  decide +kernel

/-- **The held-face net only ever takes `Holds` away** -/
theorem heldNet_only_takes_holds (r : Range) (heldMoves : List Rat) (partMax share : Rat) (e : Ends) (s : Safety) :
    let checked := if heldNet heldMoves partMax share then some r else none
    (decideChecked checked e s = .holds → decideEnds r e s = .holds)
    ∧ (decideChecked checked e s = .fails → decideEnds r e s = .fails) := by
  dsimp only
  split
  · simp [decideChecked]
  · have h := net_reject_never_holds_or_fails e s
    exact ⟨fun eq => absurd eq h.1, fun eq => absurd eq h.2⟩

/-- **Wall-line pull and unknown stacking never produce `Fails`**: when no section balance applies (`r.low = 0`) and every upper end
is positive, `decideEnds` never returns `.fails` -/
theorem low_zero_never_fails (r : Range) (e : Ends) (s : Safety) (low0 : r.low = 0)
    (up_pos : ∀ u, e.upper = some u → 0 < u) : decideEnds r e s ≠ .fails := by
  unfold decideEnds
  rw [low0]
  have mul0 : (0 : Rat) * s.times = 0 := by grind
  rw [mul0]
  have not_fails : e.failsAt 0 = false := by
    unfold Ends.failsAt
    cases hu : e.upper with
    | none => rfl
    | some u =>
      have := up_pos u hu
      simp only [decide_eq_false_iff_not]
      grind
  rw [not_fails]
  grind

end Strength
