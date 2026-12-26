import Strength.Sums

/-!
Why an average is on the wrong side, and both known failures of the solver before this one

It measured the strain as an average over the material of a cube, and it held a face only on average. Both lose the largest strain,
and by how much has no bound that follows from the average
-/

open Lean.Grind

namespace Strength

variable {α : Type} [Field α] [LE α] [LT α] [Std.LawfulOrderLT α] [Std.IsLinearOrder α] [OrderedRing α]

/-- A cell of material: how much of it there is, and its strain -/
structure Cell (α : Type) where
  volume : α
  strain : α
deriving DecidableEq

/-- An average of strains is at most the largest of them: `Σ V e ≤ largest Σ V`. So it never errs on the careful side -/
theorem average_below_largest (cells : List (Cell α)) (largest : α) (volumes : ∀ c ∈ cells, 0 ≤ c.volume)
    (all : ∀ c ∈ cells, c.strain ≤ largest) :
    sum cells (fun c => c.volume * c.strain) ≤ largest * sum cells (·.volume) := by
  rw [← sum_times]
  apply sum_le
  intro c hc
  have := OrderedRing.mul_nonneg (volumes c hc) (show 0 ≤ largest - c.strain by have := all c hc; grind)
  grind

/-- **The first failure, a deep narrow groove.** For any factor there is a cube whose average strain is 1 and in which a
place has that factor more: a small share of the material carries it, as beside the bottom of a groove -/
theorem average_hides_any_factor (factor : α) (h : 1 < factor) : ∃ rest tip : Cell α,
    0 < rest.volume ∧ 0 < tip.volume ∧ rest.volume + tip.volume = 1 ∧ 0 ≤ rest.strain
    ∧ rest.volume * rest.strain + tip.volume * tip.strain = 1 ∧ tip.strain = factor := by
  have inv : factor * factor⁻¹ = 1 := Field.mul_inv_cancel (by grind)
  have pos : 0 < factor⁻¹ := (Field.IsOrdered.inv_pos_iff).mpr (by grind)
  have less : 0 < 1 - factor⁻¹ := by
    have := OrderedRing.mul_pos (show 0 < factor - 1 by grind) pos
    grind
  exact ⟨⟨1 - factor⁻¹, 0⟩, ⟨factor⁻¹, factor⟩, less, pos, by grind, by grind, by grind, rfl⟩

/-! ### A face that is held

Two columns of stiffness `k` stand on a held face, at the spots 0 and 1. Their tops move by `v`, their feet by `g`, and `c` ties the
tops together. The load `F` pushes the top of column 0 -/

/-- The forces balance at both tops -/
structure Columns (k c F v0 v1 g0 g1 : α) : Prop where
  first : F = k * (v0 - g0) + c * (v0 - v1)
  second : 0 = k * (v1 - g1) + c * (v1 - v0)

/-- Every spot of the face is held -/
structure HeldEverywhere (k c F v0 v1 g0 g1 : α) : Prop extends Columns k c F v0 v1 g0 g1 where
  spot0 : g0 = 0
  spot1 : g1 = 0

/-- Only the average of the spots is held. One force then spreads evenly over the face, as nothing tells the spots apart -/
structure HeldOnAverage (k c F v0 v1 g0 g1 : α) : Prop extends Columns k c F v0 v1 g0 g1 where
  average : g0 + g1 = 0
  even : k * (v0 - g0) = k * (v1 - g1)

/-- Held everywhere, column 0 carries `F (k + c) / (k + 2 c)` -/
theorem held_everywhere (k c F v0 v1 g0 g1 : α) (h : HeldEverywhere k c F v0 v1 g0 g1) :
    k * (v0 - g0) * (k + 2 * c) = F * (k + c) := by
  obtain ⟨⟨a, b⟩, rfl, rfl⟩ := h
  have : k * v0 * (k + 2 * c) - F * (k + c) = 0 := by rw [a]; have := congrArg (c * ·) b; grind
  grind

/-- Held on average, it carries just half of `F`, however the part looks -/
theorem held_on_average (k c F v0 v1 g0 g1 : α) (h : HeldOnAverage k c F v0 v1 g0 g1) : 2 * (k * (v0 - g0)) = F := by
  obtain ⟨⟨a, b⟩, _, e⟩ := h; grind

/-- **The second failure.** A face that is held on average always has less strain beside it than one that is held, down to half -/
theorem average_hold_is_unsafe (k c F v0 v1 g0 g1 w0 w1 h0 h1 : α) (hk : 0 < k) (hc : 0 ≤ c) (hF : 0 < F)
    (held : HeldEverywhere k c F v0 v1 g0 g1) (soft : HeldOnAverage k c F w0 w1 h0 h1) :
    k * (w0 - h0) < k * (v0 - g0) ∧ k * (v0 - g0) ≤ 2 * (k * (w0 - h0)) := by
  have a := held_everywhere k c F v0 v1 g0 g1 held
  have b := held_on_average k c F w0 w1 h0 h1 soft
  generalize k * (v0 - g0) = x at *
  generalize k * (w0 - h0) = y at *
  have p : 0 < k + 2 * c := by grind
  constructor
  · apply Classical.byContradiction; intro n
    have := OrderedRing.mul_nonneg (show 0 ≤ y - x by grind) (show 0 ≤ k + 2 * c by grind)
    have := OrderedRing.mul_pos hF hk
    have e : 2 * ((y - x) * (k + 2 * c)) = -(F * k) := by have := congrArg (· * (k + 2 * c)) b; grind
    grind
  · apply le_of_times p
    have := OrderedRing.mul_nonneg (show 0 ≤ F by grind) hc
    rw [a, b]; grind

/-- With tops that hardly hold together it comes as close to half as one likes, so no margin below 2 makes up for it. Both solutions exist -/
theorem half_is_reached (margin : α) (hm : margin < 2) : ∃ k c v0 v1 w0 w1 h0 h1 : α, 0 < k ∧ 0 < c
    ∧ HeldEverywhere k c 1 v0 v1 0 0 ∧ HeldOnAverage k c 1 w0 w1 h0 h1 ∧ margin * (k * (w0 - h0)) < k * (v0 - 0) := by
  have two : (2 : α) * 2⁻¹ = 1 := Field.mul_inv_cancel (by grind)
  have half : 0 < (2 : α)⁻¹ := (Field.IsOrdered.inv_pos_iff).mpr (by grind)
  -- a tie of this size is weak enough
  have ⟨c, hc, small⟩ : ∃ c : α, 0 < c ∧ margin * (1 + 2 * c) < 2 * (1 + c) := by
    rcases (show margin ≤ 1 ∨ 1 < margin by grind) with a | a
    · refine ⟨1, by grind, by grind⟩
    · refine ⟨(2 - margin) * 2⁻¹, OrderedRing.mul_pos (by grind) half, ?_⟩
      have := OrderedRing.mul_pos (show 0 < 2 - margin by grind) (show 0 < 2 - margin by grind)
      grind
  have p : 0 < 1 + 2 * c := by grind
  have inv : (1 + 2 * c) * (1 + 2 * c)⁻¹ = 1 := Field.mul_inv_cancel (by grind)
  have ci : c * c⁻¹ = 1 := Field.mul_inv_cancel (by grind)
  have pos : 0 < (1 + 2 * c)⁻¹ := (Field.IsOrdered.inv_pos_iff).mpr p
  let v0 := (1 + c) * (1 + 2 * c)⁻¹
  let v1 := c * (1 + 2 * c)⁻¹
  let w0 := 2⁻¹ + 2⁻¹ * 2⁻¹ * c⁻¹
  let w1 := 2⁻¹ - 2⁻¹ * 2⁻¹ * c⁻¹
  refine ⟨1, c, v0, v1, w0, w1, w0 - 2⁻¹, w1 - 2⁻¹, by grind, hc, ⟨⟨?_, ?_⟩, rfl, rfl⟩, ⟨⟨?_, ?_⟩, ?_, ?_⟩, ?_⟩ <;>
    simp only [v0, v1, w0, w1] <;> try grind
  apply Classical.byContradiction; intro n
  have := OrderedRing.mul_nonneg (show 0 ≤ margin * (1 * (2⁻¹ + 2⁻¹ * 2⁻¹ * c⁻¹ - (2⁻¹ + 2⁻¹ * 2⁻¹ * c⁻¹ - 2⁻¹)))
    - 1 * ((1 + c) * (1 + 2 * c)⁻¹ - 0) by grind) (show 0 ≤ 1 + 2 * c by grind)
  have e : (margin * 2⁻¹ - (1 + c) * (1 + 2 * c)⁻¹) * (1 + 2 * c) = margin * 2⁻¹ * (1 + 2 * c) - (1 + c) := by grind
  have := OrderedRing.mul_pos half (show 0 < 2 * (1 + c) - margin * (1 + 2 * c) by grind)
  grind

end Strength
