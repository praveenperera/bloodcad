import Strength.Sums

/-!
What an energy bound gives, and what it does not

A part is a list of cells, each with `w` (its volume times its stiffness). A strain field is a function on them, and a stress field
is given as the strain that it would cause. `inner` is twice the energy that two fields share. `e` is the true field, `v` comes from
a trial movement that keeps the holds, and `t` from a stress that balances the loads exactly. Virtual work makes `t - e` square to
every strain that a movement with resting holds can have. That is all that is used of mechanics, and it is a condition here
-/

open Lean.Grind

namespace Strength

variable {α : Type} [Field α] {ι : Type}

def inner (l : List ι) (w x y : ι → α) : α := sum l fun i => w i * (x i * y i)

theorem inner_sub (l : List ι) (w x y z : ι → α) : inner l w (fun i => x i - y i) z = inner l w x z - inner l w y z := by
  unfold inner; rw [← sum_sub]; exact sum_congr _ _ _ fun i _ => by grind
theorem inner_comm (l : List ι) (w x y : ι → α) : inner l w x y = inner l w y x := sum_congr _ _ _ fun i _ => by grind
theorem sub_inner (l : List ι) (w x y z : ι → α) : inner l w z (fun i => x i - y i) = inner l w z x - inner l w z y := by
  rw [inner_comm, inner_sub, inner_comm l w x, inner_comm l w y]

section Order
variable [LE α] [LT α] [Std.LawfulOrderLT α] [Std.IsLinearOrder α] [OrderedRing α]

theorem inner_self (l : List ι) (w x : ι → α) (hw : ∀ i ∈ l, 0 ≤ w i) : 0 ≤ inner l w x x :=
  sum_nonneg _ _ fun i hi => OrderedRing.mul_nonneg (hw i hi) (square_nonneg _)

/-- Cauchy and Schwarz for the energy -/
theorem inner_cauchy (l : List ι) (w x y : ι → α) (hw : ∀ i ∈ l, 0 ≤ w i) :
    inner l w x y * inner l w x y ≤ inner l w x x * inner l w y y := by
  refine discriminant _ _ _ (inner_self l w y hw) ?_ (inner_self l w x hw)
  intro t
  have e : inner l w x x * t * t + 2 * inner l w x y * t + inner l w y y = inner l w (fun i => t * x i + y i) (fun i => t * x i + y i) := by
    unfold inner
    have (i : ι) : w i * ((t * x i + y i) * (t * x i + y i))
        = t * t * (w i * (x i * x i)) + (2 * t * (w i * (x i * y i)) + w i * (y i * y i)) := by grind
    rw [sum_congr l _ _ fun i _ => this i, sum_add, sum_add, sum_times, sum_times]; grind
  rw [e]; exact inner_self l w _ hw

/-- A true field with a trial movement and a balanced stress beside it -/
structure Pair (l : List ι) (w e v t : ι → α) : Prop where
  /-- The stress differs from the true one by one that no load needs, and the trial strain from the true one by a movement with
  resting holds -/
  work : inner l w (fun i => t i - e i) (fun i => v i - e i) = 0

/-- Prager and Synge: what can be worked out, on the left, is the sum of both errors -/
theorem prager_synge (l : List ι) (w e v t : ι → α) (h : Pair l w e v t) :
    inner l w (fun i => t i - v i) (fun i => t i - v i)
      = inner l w (fun i => t i - e i) (fun i => t i - e i) + inner l w (fun i => v i - e i) (fun i => v i - e i) := by
  have := h.work
  simp only [inner_sub, sub_inner] at this ⊢
  have a := inner_comm l w t e; have b := inner_comm l w t v; have c := inner_comm l w e v
  grind

/-- **So the energy of the error is bounded**, for any trial movement, also one from a solve that was stopped early or that lost
digits, as long as the stress balances the loads -/
theorem energy_bound (l : List ι) (w e v t : ι → α) (hw : ∀ i ∈ l, 0 ≤ w i) (h : Pair l w e v t) :
    inner l w (fun i => v i - e i) (fun i => v i - e i) ≤ inner l w (fun i => t i - v i) (fun i => t i - v i) := by
  rw [prager_synge l w e v t h]
  have := inner_self l w (fun i => t i - e i) hw
  grind

/-- **And with a second problem, so is one output**, such as a movement of a place or the mean stress of a named patch. The output is
`inner d e`, where `d` is the true strain of the part under the load that belongs to the output, `dv` a trial strain and `dt` a
balanced stress for that load. `best` and the right side can both be worked out -/
theorem output_bound_energy (l : List ι) (w e v t d dv dt : ι → α) (hw : ∀ i ∈ l, 0 ≤ w i)
    (first : Pair l w e v t) (cross : inner l w (fun i => t i - e i) dv = 0) (dual : inner l w (fun i => dt i - d i) e = 0) :
    let best := inner l w dt (fun i => (t i + v i) * 2⁻¹) + inner l w dv (fun i => t i - v i) * 2⁻¹
    let off := inner l w d e - best
    4 * (off * off) ≤ inner l w (fun i => dt i - dv i) (fun i => dt i - dv i) * inner l w (fun i => t i - v i) (fun i => t i - v i) := by
  intro best off
  have two : (2 : α) * 2⁻¹ = 1 := Field.mul_inv_cancel (by grind)
  -- the true field lies on the sphere around the middle of `t` and `v`
  have sphere : inner l w (fun i => 2 * e i - (t i + v i)) (fun i => 2 * e i - (t i + v i))
      = inner l w (fun i => t i - v i) (fun i => t i - v i) := by
    have p := first.work
    have (i : ι) : w i * ((2 * e i - (t i + v i)) * (2 * e i - (t i + v i)))
        = 4 * (w i * ((t i - e i) * (v i - e i))) + w i * ((t i - v i) * (t i - v i)) := by grind
    unfold inner at p ⊢
    rw [sum_congr l _ _ fun i _ => this i, sum_add, sum_times, p]; grind
  have split : 2 * off = inner l w (fun i => dt i - dv i) (fun i => 2 * e i - (t i + v i)) := by
    have c := cross
    have a : inner l w d e = inner l w dt e := by rw [inner_sub] at dual; grind
    have : 2 * off = 2 * inner l w dt e - 2 * best := by simp only [off, a]; grind
    rw [this]
    have pointwise (i : ι) : w i * ((dt i - dv i) * (2 * e i - (t i + v i)))
        = 2 * (w i * (dt i * e i)) - (2 * (w i * (dt i * ((t i + v i) * 2⁻¹))) + (w i * (dv i * (t i - v i)) - 2 * (w i * ((t i - e i) * dv i)))) := by grind
    simp only [best]
    unfold inner at c ⊢
    rw [sum_congr l _ _ fun i _ => pointwise i, sum_sub, sum_add, sum_sub, sum_times, sum_times, sum_times, c]
    grind
  have cs := inner_cauchy l w (fun i => dt i - dv i) (fun i => 2 * e i - (t i + v i)) hw
  rw [sphere, ← split] at cs
  grind

/-- **The mean over a patch.** With an error of the energy of at most `E`, the sum of `w` times the error over the patch is at most
the square root of `E` times the weight of the patch. So the bound of a mean grows as the patch shrinks -/
theorem patch_bound (l : List ι) (w x : ι → α) (hw : ∀ i ∈ l, 0 ≤ w i) (E : α) (h : inner l w x x ≤ E) :
    sum l (fun i => w i * x i) * sum l (fun i => w i * x i) ≤ sum l w * E := by
  have cs := inner_cauchy l w (fun _ => 1) x hw
  have a : inner l w (fun _ => (1 : α)) x = sum l (fun i => w i * x i) := sum_congr _ _ _ fun i _ => by grind
  have b : inner l w (fun _ => (1 : α)) (fun _ => 1) = sum l w := sum_congr _ _ _ fun i _ => by grind
  rw [a, b] at cs
  have := OrderedRing.mul_nonneg (sum_nonneg l w hw) (show 0 ≤ E - inner l w x x by grind)
  grind

/-- **It is no bound of the largest strain.** However small the energy of the error is, the strain of one cell can be off by as much
as one likes: there is a cell so small that it hardly counts -/
theorem energy_misses_the_largest (E big : α) (hE : 0 < E) (hb : 0 < big) : ∃ w x : Unit → α,
    0 < w () ∧ inner [()] w x x = E ∧ x () = big := by
  have b2 := OrderedRing.mul_pos hb hb
  have inv : big * big * (big * big)⁻¹ = 1 := Field.mul_inv_cancel (by grind)
  have pos : 0 < (big * big)⁻¹ := (Field.IsOrdered.inv_pos_iff).mpr b2
  refine ⟨fun _ => E * (big * big)⁻¹, fun _ => big, OrderedRing.mul_pos hE pos, ?_, rfl⟩
  simp only [inner, sum_cons, sum_nil]; grind

/-! ### What a finer mesh promises -/

/-- When every movement of the coarse mesh is one of the fine mesh too, and both carry the same loads, the energy under the load only
grows, and never past the true one. So the movement of the loaded place comes from below: **on the unsafe side** -/
theorem finer_moves_more (l : List ι) (w coarse fine : ι → α) (hw : ∀ i ∈ l, 0 ≤ w i)
    (nested : inner l w (fun i => fine i - coarse i) coarse = 0) : inner l w coarse coarse ≤ inner l w fine fine := by
  have p := inner_self l w (fun i => fine i - coarse i) hw
  have c := inner_comm l w fine coarse
  rw [inner_sub] at nested
  rw [inner_sub, sub_inner, sub_inner] at p
  grind

/-- And a balanced stress has at least the true energy, so it gives the other side -/
theorem balanced_is_above (l : List ι) (w e t : ι → α) (hw : ∀ i ∈ l, 0 ≤ w i) (h : inner l w (fun i => t i - e i) e = 0) :
    inner l w e e ≤ inner l w t t := finer_moves_more l w e t hw h

/-- **Two meshes that agree prove nothing about the largest strain.** The part has four cells. A mesh of one piece and one of two give
the same mean strain of 1 everywhere, and in the part itself two cells have any factor more -/
theorem agreeing_meshes_can_both_be_wrong (factor : α) (h : 1 < factor) : ∃ (thin wide strain : α), 0 < thin ∧ 0 < wide
    ∧ thin + wide = 1 ∧ strain = factor
    -- the two halves, each with a wide cell without strain and a thin one with it, and the whole
    ∧ (wide * 0 + thin * strain) = 1 ∧ (thin * strain + wide * 0) = 1 ∧ (wide * 0 + thin * strain) + (thin * strain + wide * 0) = 2 * 1 := by
  have inv : factor * factor⁻¹ = 1 := Field.mul_inv_cancel (by grind)
  have pos : 0 < factor⁻¹ := (Field.IsOrdered.inv_pos_iff).mpr (by grind)
  have less : 0 < 1 - factor⁻¹ := by have := OrderedRing.mul_pos (show 0 < factor - 1 by grind) pos; grind
  exact ⟨factor⁻¹, 1 - factor⁻¹, factor, pos, less, by grind, rfl, by grind, by grind, by grind⟩

/-- **A finer mesh can also show less at a place.** The cell has the mean 1, its left half the mean 0 and its right half the mean 2 -/
theorem finer_can_show_less : ∃ left right : α, (left + right) * 2⁻¹ = 1 ∧ left < 1 ∧ 1 < right := by
  have two : (2 : α) * 2⁻¹ = 1 := Field.mul_inv_cancel (by grind)
  exact ⟨0, 2, by grind, by grind, by grind⟩

/-- The largest mean of the halves is at least the mean of the whole. So of nested meshes that average, the largest strain only grows -/
theorem halves_show_more (left right a b : α) (ha : 0 < a) (hb : 0 < b) (most : α) (l : left ≤ most) (r : right ≤ most) :
    a * left + b * right ≤ most * (a + b) := by
  have := OrderedRing.mul_nonneg (show 0 ≤ a by grind) (show 0 ≤ most - left by grind)
  have := OrderedRing.mul_nonneg (show 0 ≤ b by grind) (show 0 ≤ most - right by grind)
  grind

end Order
end Strength
