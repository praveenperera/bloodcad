import Strength.Sums

/-!
What balance alone says about a cut through a part

Where a cut parts all loads from all holds, the pull `N` and the bending `M` through it follow from the loads, without any solver. The
stress on the cut, whatever it looks like, has to add up to them. So its largest value cannot be small, and a solver that reports less
is wrong. The cut is a list of strips, each with an area, a place and the mean stress on it
-/

open Lean.Grind

namespace Strength

variable {α : Type} [Field α] [LE α] [LT α] [Std.LawfulOrderLT α] [Std.IsLinearOrder α] [OrderedRing α]

/-- One strip of a cut -/
structure Strip (α : Type) where
  area : α
  place : α
  stress : α

/-- The size of a number without its sign, as a relation, so that it needs no case split in a sum -/
structure Size (x size : α) : Prop where
  above : x ≤ size
  below : -x ≤ size

theorem Size.nonneg {x s : α} (h : Size x s) : 0 ≤ s := by have := h.above; have := h.below; grind

/-- **No stress that carries the load is everywhere below `(a N + b M) / Σ area |a + b y|`**, for any `a` and `b`. With `b = 0` that is
the pull over the area, and with `a = 0` the bending around the middle -/
theorem balance (cut : List (Strip α)) (most a b : α) (weight : Strip α → α) (areas : ∀ s ∈ cut, 0 ≤ s.area)
    (sizes : ∀ s ∈ cut, Size s.stress most) (weights : ∀ s ∈ cut, Size (a + b * s.place) (weight s)) :
    a * sum cut (fun s => s.area * s.stress) + b * sum cut (fun s => s.area * s.stress * s.place)
      ≤ most * sum cut (fun s => s.area * weight s) := by
  rw [← sum_times, ← sum_times, ← sum_times, ← sum_add]
  apply sum_le
  intro s hs
  have ha := areas s hs
  have hm := sizes s hs
  have hw := weights s hs
  -- the product of two numbers is at most the product of their sizes
  have p : s.stress * (a + b * s.place) ≤ most * weight s := by
    have := OrderedRing.mul_nonneg (show 0 ≤ most - s.stress by have := hm.above; grind) (show 0 ≤ weight s + (a + b * s.place) by have := hw.below; grind)
    have := OrderedRing.mul_nonneg (show 0 ≤ most + s.stress by have := hm.below; grind) (show 0 ≤ weight s - (a + b * s.place) by have := hw.above; grind)
    grind
  have := OrderedRing.mul_nonneg ha (show 0 ≤ most * weight s - s.stress * (a + b * s.place) by grind)
  grind

/-- A plain pull: the largest stress is at least the pull over the area -/
theorem pull_floor (cut : List (Strip α)) (most : α) (areas : ∀ s ∈ cut, 0 ≤ s.area) (sizes : ∀ s ∈ cut, Size s.stress most) :
    sum cut (fun s => s.area * s.stress) ≤ most * sum cut (fun s => s.area) := by
  have h := balance cut most 1 0 (fun _ => 1) areas sizes fun s _ => ⟨by grind, by grind⟩
  have e : sum cut (fun s => s.area * (1 : α)) = sum cut (fun s => s.area) := sum_congr _ _ _ fun s _ => by grind
  rw [e] at h; grind

attribute [local instance] Semiring.natCast

/-- The half of a rectangle above its middle in `n` strips of height `thick`, the nearest to the middle last -/
def half (wide thick : α) (stress : Nat → α) : Nat → List (Strip α)
  | 0 => []
  | n + 1 => ⟨wide * thick, ((n : α) + 1 / 2) * thick, stress n⟩ :: half wide thick stress n

omit [LE α] [LT α] [Std.LawfulOrderLT α] [Std.IsLinearOrder α] [OrderedRing α] in
/-- The first moment of that half is `wide height² / 8` with `height = 2 n thick`, whatever the number of strips -/
theorem half_moment (wide thick : α) (two : (2 : α) ≠ 0) (stress : Nat → α) (n : Nat) :
    sum (half wide thick stress n) (fun s => s.area * s.place) = wide * (n * thick) * (n * thick) / 2 := by
  have i : (2 : α) * 2⁻¹ = 1 := Field.mul_inv_cancel two
  induction n with
  | zero => simp only [half, sum_nil, Field.div_eq_mul_inv]; grind
  | succ n ih =>
    simp only [half, sum_cons, ih, Field.div_eq_mul_inv]
    have c : ((n + 1 : Nat) : α) = n + 1 := Semiring.natCast_succ n
    rw [c]; grind

/-- **A bent rectangle.** Whatever the stress looks like, elastic or not, its largest value is at least `4 M / (w h²)`: two thirds of
`6 M / (w h²)`, which `Beam` gives for a stress that grows evenly from the middle. So a high end below two thirds of that formula, taken with the
material that a groove leaves, is wrong without any other proof -/
theorem bend_floor (moment wide height first most : α) (hf : first = wide * height * height / 4) (enough : moment ≤ most * first) :
    4 * moment ≤ most * (wide * height * height) := by
  have i : (4 : α) * 4⁻¹ = 1 := Field.mul_inv_cancel (by grind)
  have e : 4 * (most * first) = most * (wide * height * height) := by rw [hf, Field.div_eq_mul_inv]; grind
  grind

omit [LE α] [LT α] [Std.LawfulOrderLT α] [Std.IsLinearOrder α] [OrderedRing α] in
/-- `bend_floor` over the formula is two thirds -/
theorem floor_over_formula (moment wide height : α) (three : (3 : α) ≠ 0) :
    4 * moment / (wide * height * height) = 2 / 3 * (6 * moment / (wide * height * height)) := by
  have i : (3 : α) * 3⁻¹ = 1 := Field.mul_inv_cancel three
  simp only [Field.div_eq_mul_inv]; grind

/-! ### What lines through a web carry -/

/-- One line through a web from one side to the other, with the width that it stands for. Its stress is taken apart into an even pull and
an even bending, each as the stress that it makes at the surface -/
structure Line (α : Type u) where
  width : α
  pull : α
  bending : α

/-- **The lines through a web have to add up to its moment**, so the stress of one of them is at least `6 M / (w h²)`, however sharp a
groove above it is and however the stress is spread over the width. A solver that takes the stress of a place this way, and ends below that
formula, has lost some of the moment -/
theorem web_floor (lines : List (Line α)) (moment height sixth most : α) (six : 6 * sixth = height * height) (hs : 0 ≤ sixth)
    (widths : ∀ l ∈ lines, 0 ≤ l.width) (balance : moment = sum lines fun l => l.width * l.bending * sixth)
    (sizes : ∀ l ∈ lines, ∃ p b, Size l.pull p ∧ Size l.bending b ∧ p + b ≤ most) :
    6 * moment ≤ most * (sum lines fun l => l.width) * (height * height) := by
  have each : sum lines (fun l => l.width * l.bending * sixth) ≤ sum lines (fun l => (most * sixth) * l.width) := by
    apply sum_le
    intro l hl
    obtain ⟨p, b, hp, hb, le⟩ := sizes l hl
    have p0 := hp.nonneg
    have below : l.bending ≤ most := by have := hb.above; grind
    have := OrderedRing.mul_le_mul_of_nonneg_left below (OrderedRing.mul_nonneg (widths l hl) hs)
    grind
  rw [sum_times] at each
  rw [balance, ← six]
  have : 6 * sum lines (fun l => l.width * l.bending * sixth) ≤ 6 * (most * sixth * sum lines fun l => l.width) :=
    OrderedRing.mul_le_mul_of_nonneg_left each (by grind)
  grind


/-- **Pull and bending add up**: with both in the cut, the stress of one line is at least `N / (w h) + 6 M / (w h²)`. Each line has the two
together at one of its ends, and an average of sums is the sum of the averages. The signs of `N` and `M` do not matter, as the lines can be
read from the other side -/
theorem web_floor_with_pull (lines : List (Line α)) (pull moment height sixth most : α) (six : 6 * sixth = height * height) (hh : 0 ≤ height)
    (widths : ∀ l ∈ lines, 0 ≤ l.width) (forces : pull = sum lines fun l => l.width * l.pull * height)
    (balance : moment = sum lines fun l => l.width * l.bending * sixth)
    (sizes : ∀ l ∈ lines, ∃ p b, Size l.pull p ∧ Size l.bending b ∧ p + b ≤ most) :
    pull * height + 6 * moment ≤ most * (sum lines fun l => l.width) * (height * height) := by
  have h2 := OrderedRing.mul_nonneg hh hh
  have each : sum lines (fun l => height * (l.width * l.pull * height) + 6 * (l.width * l.bending * sixth))
      ≤ sum lines (fun l => (most * (height * height)) * l.width) := by
    apply sum_le
    intro l hl
    obtain ⟨p, b, hp, hb, le⟩ := sizes l hl
    have below : l.pull + l.bending ≤ most := by have := hp.above; have := hb.above; grind
    have a := OrderedRing.mul_le_mul_of_nonneg_left below (OrderedRing.mul_nonneg (widths l hl) h2)
    have e : 6 * (l.width * l.bending * sixth) = l.width * l.bending * (height * height) := by rw [← six]; grind
    rw [e]; grind
  rw [sum_add, sum_times, sum_times, sum_times, ← forces, ← balance] at each
  grind

/-! ### One-sided tensile bound under axial compression -/

/-- **One-sided tensile equilibrium bound (`section.rs::share_that_counts`)**: when compression is
unrestricted and only tension is bounded above by `most`, every stress field on a centered cut whose
strips satisfy `w_min ≤ s.place` with `w_min ≤ 0` obeys
`moment + (-w_min) * pull_force ≤ most * ((-w_min) * area)`. Dividing by `area * (-w_min) > 0` gives
`pull + moment / (area * (-w_min)) ≤ most`. Production samples 26 directions (`slope`, `turns`, and
24 uniform angles), so every sampled direction is a valid lower bound on the true maximum tension -/
theorem one_sided_tensile_floor (cut : List (Strip α)) (most w_min : α)
    (areas : ∀ s ∈ cut, 0 ≤ s.area)
    (centered : sum cut (fun s => s.area * s.place) = 0)
    (below_min : ∀ s ∈ cut, w_min ≤ s.place)
    (tensile : ∀ s ∈ cut, s.stress ≤ most) :
    sum cut (fun s => s.area * s.stress * s.place) + (-w_min) * sum cut (fun s => s.area * s.stress)
      ≤ most * ((-w_min) * sum cut (fun s => s.area)) := by
  have each : sum cut (fun s => s.area * s.stress * s.place + (-w_min) * (s.area * s.stress))
      ≤ sum cut (fun s => most * (s.area * s.place) + (most * (-w_min)) * s.area) := by
    apply sum_le
    intro s hs
    have ha := areas s hs
    have hw : 0 ≤ s.place - w_min := by have := below_min s hs; grind
    have ht : 0 ≤ most - s.stress := by have := tensile s hs; grind
    have prod := OrderedRing.mul_nonneg ha (OrderedRing.mul_nonneg ht hw)
    grind
  rw [sum_add, sum_add, sum_times, sum_times, sum_times, centered] at each
  grind

/-- **Resultant inside the section admits a purely compressive field**: on a two-strip section with
strips at `y₁ < y₂` and positive areas `a₁, a₂`, any compressive force `N ≤ 0` and moment `M` whose
resultant lies between `y₁` and `y₂` (`y₂ * N ≤ M ≤ y₁ * N`) is balanced by stresses `σ₁ ≤ 0` and
`σ₂ ≤ 0` with zero tension everywhere. Thus elastic Navier tension on a compressed asymmetric section
is not proven by equilibrium alone -/
theorem pure_compression_balances_inside_hull (a1 a2 y1 y2 N M : α)
    (ha1 : 0 < a1) (ha2 : 0 < a2) (hy : y1 < y2)
    (h1 : y2 * N ≤ M) (h2 : M ≤ y1 * N) :
    ∃ s1 s2 : α, s1 ≤ 0 ∧ s2 ≤ 0 ∧ a1 * s1 + a2 * s2 = N ∧ a1 * s1 * y1 + a2 * s2 * y2 = M := by
  have d_pos : 0 < y2 - y1 := by grind
  have id : (y2 - y1) * (y2 - y1)⁻¹ = 1 := Field.mul_inv_cancel (by grind)
  have ia1 : a1 * a1⁻¹ = 1 := Field.mul_inv_cancel (by grind)
  have ia2 : a2 * a2⁻¹ = 1 := Field.mul_inv_cancel (by grind)
  have inv_nonneg : ∀ x : α, 0 < x → 0 ≤ x⁻¹ := fun x hx => by
    apply Classical.byContradiction; intro h
    have := OrderedRing.mul_pos hx (show 0 < -x⁻¹ by grind)
    have ix : x * x⁻¹ = 1 := Field.mul_inv_cancel (by grind)
    grind
  have hd : 0 ≤ (y2 - y1)⁻¹ := inv_nonneg (y2 - y1) d_pos
  have ha1i : 0 ≤ a1⁻¹ := inv_nonneg a1 ha1
  have ha2i : 0 ≤ a2⁻¹ := inv_nonneg a2 ha2
  let s1 := (y2 * N - M) * (y2 - y1)⁻¹ * a1⁻¹
  let s2 := (M - y1 * N) * (y2 - y1)⁻¹ * a2⁻¹
  refine ⟨s1, s2, ?_, ?_, ?_, ?_⟩
  · have p1 := OrderedRing.mul_nonneg (show 0 ≤ -(y2 * N - M) by grind) hd
    have p2 := OrderedRing.mul_nonneg p1 ha1i
    simp only [s1]; grind
  · have p1 := OrderedRing.mul_nonneg (show 0 ≤ -(M - y1 * N) by grind) hd
    have p2 := OrderedRing.mul_nonneg p1 ha2i
    simp only [s2]; grind
  · simp only [s1, s2]; grind
  · simp only [s1, s2]; grind

end Strength
