import Strength.Spread

/-!
What a rounding counts with, beside a sharp edge at its place

At the surface of a rounding the stress rises without end as the radius shrinks, and at a sharp edge it has none. So a sharp edge counts
with the stress a quarter of a millimeter away, and across the layers with ten times that, as nobody has measured how layers bear one.
A rounding counts with the stress at its surface, but never with more than a sharp edge at its place would. This is about the rule,
with any stress at the surface that never falls as the radius shrinks. Whether the distance and the ten are right is for physical tests.

Model-vs-production notes (`bend/rise.rs::Rises::times`, `Bend::times`, `Bend::parts`, `Shares::times`, `excess`, `profile`):
- `countedAt` models the abstract monotone rule (a rounding capped by a sharp edge at its place).
- Production `bend/rise.rs` implements a unified scale-dependent inward-turning integral `f(x) = exp(∫ λ(Θ(C s)) ds / s)`
  using Williams exponents `POWERS`, scale factor `SCALE_C = 2.75`, dyadic scales `SCALES = 12` anchored on
  `bend/stress.rs::LONGEST = 4.0`, and margin `SLACK = 1.1` (`SLACK_LN` in the precomputed `LONGEST` fast path `Shares::times`).
- Each inward inter-facet crease splits its dihedral turn into what the two neighboring flanks explain as a smooth curve
  (`Flank::new`, `Flank::explains`, `excess`, bounded by `ROUND_TURN = 10°` and chord sagitta `≤ ROUND_CHORD = 0.025 mm`)
  and the remaining tangent kink `own` (`Bend::is_kink` classifies an edge as a kink when `own > 0.5 * whole`).
  `profile` and `build_bend` spread the smooth share over `Wide` (`width`), integrate smooth turning down to the surface
  via `grown_from`, stop the kink component at `evens` (`0.25 mm` within layers, `0.0025 mm` across layers), and cap every
  bend by the sharp edge of the same total turning (`edge / own` when `is_through`, `edge * far` otherwise).
- Across two distinct 3D meshes, a rounded groove can still read slightly above its sharp twin in layers (for example ~14%
  higher for a `0.1 mm` semicircular groove over a `2 mm` ligament, or ~4% over a `6 mm` ligament) because curved facets
  cast oblique rays and `is_through = false` divides `edge * far` by the smoother profile's smaller `line` fit; this errs
  only conservatively (higher `high`, never an unsafe `Holds`).
- For sharp edges with Williams exponent `power < 0.5`, across-layer scaling grows as `(EVENS / EVENS_ACROSS)^power = 100^power`
  (up to `10` at `power = 0.5`, e.g. `~8.15` at a 90° corner), whereas `sharp true` models the upper envelope `10`
-/

namespace Strength

/-- `surface` tells the stress at a rounding of a radius, and `beside` is that beside a sharp edge at its place -/
def countedAt (surface : Rat → Rat) (beside radius : Rat) : Rat := if 0 < radius then min (surface radius) beside else beside

/-- What a sharp edge counts with, from the stress a quarter of a millimeter beside it -/
def sharp (across : Bool) (beside : Rat) : Rat := if across then 10 * beside else beside

/-- The stress at the surface never falls as the radius shrinks -/
def Rises (surface : Rat → Rat) : Prop := ∀ a b, 0 < a → a ≤ b → surface b ≤ surface a

/-- **A smaller radius never counts with less**, down to the sharp edge itself -/
theorem smaller_is_never_milder (surface : Rat → Rat) (beside a b : Rat) (rises : Rises surface) (le : a ≤ b) :
    countedAt surface beside b ≤ countedAt surface beside a := by
  unfold countedAt
  split <;> split
  · next _ ha => have := rises a b ha le; grind
  · grind
  · next hb ha => grind
  · grind

/-- **It is the smaller of the two and no less**, so nothing is left out where the surface itself counts, and a sharp edge counts in full -/
theorem never_below_the_smaller (surface : Rat → Rat) (beside radius : Rat) :
    (surface radius ≤ countedAt surface beside radius ∨ beside ≤ countedAt surface beside radius) ∧ countedAt surface beside 0 = beside := by
  unfold countedAt; constructor
  · split <;> grind
  · simp

/-- **No jump where one takes over from the other**: between two radii it moves by no more than the stress at the surface does -/
theorem no_jump (surface : Rat → Rat) (beside a b : Rat) (rises : Rises surface) (pos : 0 < a) (le : a ≤ b) :
    countedAt surface beside a - countedAt surface beside b ≤ surface a - surface b := by
  have := rises a b pos le
  have hb : 0 < b := by grind
  simp only [countedAt, pos, hb, ite_true]; grind

/-- **Rounder is never worse than sharper, in each direction of the pull**, and a sharp edge is the worst -/
theorem rounder_is_never_worse (across : Bool) (surface : Rat → Rat) (beside a b : Rat) (rises : Rises surface) (pos : 0 ≤ a) (le : a ≤ b) :
    countedAt surface (sharp across beside) b ≤ countedAt surface (sharp across beside) a
      ∧ countedAt surface (sharp across beside) a ≤ countedAt surface (sharp across beside) 0 :=
  ⟨smaller_is_never_milder _ _ _ _ rises le, smaller_is_never_milder _ _ _ _ rises pos⟩

/-- **Across the layers no edge and no rounding is milder** than the same one inside them -/
theorem across_is_never_milder (surface : Rat → Rat) (beside radius : Rat) (pos : 0 ≤ beside) :
    countedAt surface (sharp false beside) radius ≤ countedAt surface (sharp true beside) radius := by
  have : beside ≤ 10 * beside := by grind
  simp only [countedAt, sharp]; grind

/-- **Ten times is the stress a hundred times closer to the edge**, for any peak that falls at most with the root of the distance. So a
part that holds by this rule holds also where the plastic evens out a peak over no more than 0.0025 mm -/
theorem ten_times_is_a_hundredth (beside near far closer : Rat) (pos : 0 ≤ beside) (d : 0 < near) (hundred : far = 100 * near)
    (falls : closer * closer * near ≤ beside * beside * far) : closer ≤ sharp true beside := by
  have ten : (0 : Rat) ≤ 10 * beside := by grind
  show closer ≤ 10 * beside
  refine square_le ten ?_
  apply Classical.byContradiction
  intro no
  have : 10 * beside * (10 * beside) * near < closer * closer * near := Rat.mul_lt_mul_of_pos_right (by grind) d
  subst hundred
  grind

/-- The range of a stress with such places in it. Only its high end knows of them -/
def Range.raised (r : Range) (counted : List Rat) : Range where
  low := r.low
  high := counted.foldl max r.high
  low_nonneg := r.low_nonneg
  ordered := by
    have : ∀ (l : List Rat) (s : Rat), s ≤ l.foldl max s := by
      intro l; induction l with
      | nil => intro s; exact Rat.le_refl
      | cons a l ih => intro s; have := ih (max s a); simp only [List.foldl_cons]; grind
    have := this counted r.high
    have := r.ordered
    grind

/-- Every place lies below the high end -/
theorem raised_covers (r : Range) (counted : List Rat) : r.high ≤ (r.raised counted).high ∧ ∀ c ∈ counted, c ≤ (r.raised counted).high := by
  have : ∀ (l : List Rat) (s : Rat), s ≤ l.foldl max s ∧ ∀ c ∈ l, c ≤ l.foldl max s := by
    intro l; induction l with
    | nil => intro s; exact ⟨Rat.le_refl, by simp⟩
    | cons a l ih =>
      intro s
      have := ih (max s a)
      simp only [List.foldl_cons, List.mem_cons]
      refine ⟨by grind, ?_⟩
      rintro c (rfl | hc)
      · grind
      · exact this.2 c hc
  exact this counted r.high

/-- **A rise only takes a `Holds` away.** For any ordered limit (`careful ≤ upper`), raising the
high end makes no `Fails` and no `Holds`, whatever the places count with -/
theorem raised_only_takes_holds (r : Range) (counted : List Rat) (e : Ends) (s : Safety)
    (ord : ∀ c u, e.careful = some c → e.upper = some u → c ≤ u) :
    (decideEnds (r.raised counted) e s = .holds → decideEnds r e s = .holds)
    ∧ (decideEnds (r.raised counted) e s = .fails → decideEnds r e s = .fails)
    ∧ (decideEnds r e s = .notClear → decideEnds (r.raised counted) e s = .notClear) := by
  have up := times_mono (raised_covers r counted).1 (Rat.le_of_lt s.pos)
  have less : e.holdsAt ((r.raised counted).high * s.times) = true → e.holdsAt (r.high * s.times) = true := by
    rw [Ends.holdsAt_iff, Ends.holdsAt_iff]
    rintro ⟨c, hc, lt⟩; exact ⟨c, hc, by grind⟩
  have low : (r.raised counted).low = r.low := rfl
  unfold decideEnds
  rw [low]
  refine ⟨by grind, ?_, by grind⟩
  intro hf
  have fails_true : e.failsAt (r.low * s.times) = true := by
    by_cases hh : e.holdsAt ((r.raised counted).high * s.times) = true <;> simp_all
  have not_holds : e.holdsAt (r.high * s.times) = false := by
    cases hholds : e.holdsAt (r.high * s.times) with
    | false => rfl
    | true =>
      exfalso
      obtain ⟨c, hc, lt⟩ := (Ends.holdsAt_iff _ _).mp hholds
      unfold Ends.failsAt at fails_true
      cases hu : e.upper with
      | none => rw [hu] at fails_true; cases fails_true
      | some u =>
        rw [hu] at fails_true
        have cu := ord c u hc hu
        have rl := times_mono r.ordered (Rat.le_of_lt s.pos)
        simp only [decide_eq_true_eq] at fails_true
        grind
  rw [not_holds, fails_true]
  rfl

/-- **What does not hold at one place does not hold at all** -/
theorem raised_holds_everywhere (r : Range) (counted : List Rat) (e : Ends) (s : Safety) (h : decideEnds (r.raised counted) e s = .holds) :
    ∃ c, e.careful = some c ∧ ∀ stress ∈ counted, stress * s.times < c := by
  obtain ⟨c, hc, lt⟩ := (decideEnds_holds _ e s).mp h
  refine ⟨c, hc, fun stress hs => ?_⟩
  have := times_mono ((raised_covers r counted).2 stress hs) (Rat.le_of_lt s.pos)
  grind

/-- To count a sharp edge with the stress beside it and a rounding with all of its surface gives the wrong order: here a surface of
`3 / radius` makes the smallest rounding count with 30 and the sharp edge with 6 -/
theorem surface_alone_is_wrong : let surface := fun radius : Rat => 3 / radius
    countedAt surface 6 (1 / 10) = 6 ∧ countedAt surface 6 0 = 6 ∧ surface (1 / 10) = 30 ∧ countedAt surface 6 1 = 3 := by
  decide +kernel

/-- The answer where some places may be without a number, as their cells are too coarse to give one -/
def judged (r : Range) (places : List (Option Rat)) (e : Ends) (s : Safety) : Verdict :=
  let known := decideEnds (r.raised (places.filterMap id)) e s
  if known = .holds ∧ none ∈ places then .notClear else known

/-- **A place without a number never hides behind the others**: nothing holds then, and nothing fails by it -/
theorem place_without_a_number (r : Range) (places : List (Option Rat)) (e : Ends) (s : Safety) (there : none ∈ places) :
    judged r places e s ≠ .holds ∧ (judged r places e s = .fails → decideEnds (r.raised (places.filterMap id)) e s = .fails) := by
  unfold judged; simp only [there]; constructor <;> grind

/-- What holds has a number at every place, and all of them are below the careful end -/
theorem judged_holds (r : Range) (places : List (Option Rat)) (e : Ends) (s : Safety) (h : judged r places e s = .holds) :
    ∃ c, e.careful = some c ∧ ∀ p ∈ places, ∃ stress, p = some stress ∧ stress * s.times < c := by
  have all : none ∉ places := fun n => (place_without_a_number r places e s n).1 h
  have own : decideEnds (r.raised (places.filterMap id)) e s = .holds := by unfold judged at h; simp only at h; grind
  obtain ⟨c, hc, below⟩ := raised_holds_everywhere r _ e s own
  refine ⟨c, hc, fun p hp => ?_⟩
  cases p with
  | none => exact absurd hp all
  | some stress => exact ⟨stress, rfl, below stress (by rw [List.mem_filterMap]; exact ⟨_, hp, rfl⟩)⟩

/-- **The cap of a rounding has no cutoff radius**: for every radius above zero, the rounding never exceeds its sharp twin -/
theorem cap_holds_at_every_radius (across : Bool) (surface : Rat → Rat) (beside radius : Rat) (pos : 0 < radius) :
    countedAt surface (sharp across beside) radius ≤ sharp across beside := by
  simp only [countedAt, pos, ite_true]
  grind

/-- **A held-face rim only tightens**: counting the rim of a held face with the stress 0.25 mm away raises only the high end, so it
can turn `Holds` into `NotClear` and never causes `Holds` or `Fails` for any ordered limit -/
theorem held_rim_only_takes_holds (r : Range) (rim : Rat) (e : Ends) (s : Safety)
    (ord : ∀ c u, e.careful = some c → e.upper = some u → c ≤ u) :
    (decideEnds (r.raised [rim]) e s = .holds → decideEnds r e s = .holds)
    ∧ (decideEnds (r.raised [rim]) e s = .fails → decideEnds r e s = .fails) := by
  have h := raised_only_takes_holds r [rim] e s ord
  exact ⟨h.1, h.2.1⟩

end Strength
