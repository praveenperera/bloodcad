/-! Sums over lists of parts, and the inequality of Cauchy and Schwarz without a square root. `α` is any ordered field -/

open Lean.Grind

namespace Strength

variable {α : Type} [Field α]

/-- The sum of `f` over a list -/
def sum (l : List ι) (f : ι → α) : α := match l with
  | [] => 0
  | i :: rest => f i + sum rest f

@[simp] theorem sum_nil (f : ι → α) : sum [] f = 0 := rfl
@[simp] theorem sum_cons (i : ι) (l : List ι) (f : ι → α) : sum (i :: l) f = f i + sum l f := rfl

theorem sum_add (l : List ι) (f g : ι → α) : sum l (fun i => f i + g i) = sum l f + sum l g := by
  induction l with
  | nil => simp only [sum_nil]; grind
  | cons i l ih => simp only [sum_cons, ih]; grind

theorem sum_sub (l : List ι) (f g : ι → α) : sum l (fun i => f i - g i) = sum l f - sum l g := by
  induction l with
  | nil => simp only [sum_nil]; grind
  | cons i l ih => simp only [sum_cons, ih]; grind

theorem sum_times (l : List ι) (k : α) (f : ι → α) : sum l (fun i => k * f i) = k * sum l f := by
  induction l with
  | nil => simp only [sum_nil]; grind
  | cons i l ih => simp only [sum_cons, ih]; grind

theorem sum_append (l m : List ι) (f : ι → α) : sum (l ++ m) f = sum l f + sum m f := by
  induction l with
  | nil => simp only [List.nil_append, sum_nil]; grind
  | cons i l ih => simp only [List.cons_append, sum_cons, ih]; grind

theorem sum_congr (l : List ι) (f g : ι → α) (h : ∀ i ∈ l, f i = g i) : sum l f = sum l g := by
  induction l with
  | nil => rfl
  | cons i l ih => simp only [sum_cons]; rw [h i (by simp), ih fun j hj => h j (by simp [hj])]

/-- A double sum in the other order -/
theorem sum_swap (l : List ι) (m : List κ) (f : ι → κ → α) : sum l (fun i => sum m (f i)) = sum m (fun j => sum l (f · j)) := by
  induction l with
  | nil => induction m with
    | nil => rfl
    | cons j m ih => simp only [sum_cons, sum_nil] at ih ⊢; grind
  | cons i l ih => simp only [sum_cons, ih, sum_add]

section Order
variable [LE α] [LT α] [Std.LawfulOrderLT α] [Std.IsLinearOrder α] [OrderedRing α]

theorem sum_le (l : List ι) (f g : ι → α) (h : ∀ i ∈ l, f i ≤ g i) : sum l f ≤ sum l g := by
  induction l with
  | nil => simp only [sum_nil]; grind
  | cons i l ih =>
    simp only [sum_cons]
    have a := h i (by simp); have b := ih fun j hj => h j (by simp [hj])
    grind

theorem sum_nonneg (l : List ι) (f : ι → α) (h : ∀ i ∈ l, 0 ≤ f i) : 0 ≤ sum l f := by
  induction l with
  | nil => simp only [sum_nil]; grind
  | cons i l ih =>
    simp only [sum_cons]
    have a := h i (by simp); have b := ih fun j hj => h j (by simp [hj])
    grind

theorem square_nonneg (x : α) : 0 ≤ x * x := by
  rcases (show 0 ≤ x ∨ 0 ≤ -x by grind) with h | h
  · exact OrderedRing.mul_nonneg h h
  · have := OrderedRing.mul_nonneg h h; grind

/-- What is left of an order after a division -/
theorem le_of_times {a c k : α} (hk : 0 < k) (h : a * k ≤ c * k) : a ≤ c := by
  apply Classical.byContradiction
  intro n
  have : 0 < (a - c) * k := OrderedRing.mul_pos (by grind) hk
  grind

theorem square_le_square {a b : α} (ha : 0 ≤ a) (h : a ≤ b) : a * a ≤ b * b := by
  have := OrderedRing.mul_nonneg ha (show 0 ≤ b - a by grind)
  have := OrderedRing.mul_nonneg (show 0 ≤ b by grind) (show 0 ≤ b - a by grind)
  grind

/-- If a square trinomial is nowhere below zero, its discriminant is not above zero. Works for a leading number of zero as well -/
theorem discriminant (a b c : α) (hc : 0 ≤ c) (h : ∀ t : α, 0 ≤ a * t * t + 2 * b * t + c) (ha : 0 ≤ a) : b * b ≤ a * c := by
  rcases (show a = 0 ∨ 0 < a by grind) with z | p
  · -- then the line may not fall below zero anywhere, so it is flat
    apply Classical.byContradiction
    intro n
    have bn : b ≠ 0 := by intro e; apply n; rw [z, e]; grind
    have inv : b * b⁻¹ = 1 := Field.mul_inv_cancel bn
    have := h (-(c + 1) * b⁻¹)
    rw [z] at this
    have e : 2 * b * (-(c + 1) * b⁻¹) = -(2 * (c + 1)) := by grind
    grind
  · have := h (-b * a⁻¹)
    have inv : a * a⁻¹ = 1 := Field.mul_inv_cancel (by grind)
    have e : a * (-b * a⁻¹) * (-b * a⁻¹) + 2 * b * (-b * a⁻¹) + c = c - b * b * a⁻¹ := by grind
    rw [e] at this
    have m := OrderedRing.mul_nonneg ha this
    have e : a * (c - b * b * a⁻¹) = a * c - b * b := by grind
    grind

/-- Cauchy and Schwarz: `(Σ f g)² ≤ Σ f² · Σ g²` -/
theorem cauchy (l : List ι) (f g : ι → α) :
    sum l (fun i => f i * g i) * sum l (fun i => f i * g i) ≤ sum l (fun i => f i * f i) * sum l (fun i => g i * g i) := by
  refine discriminant _ _ _ (sum_nonneg _ _ fun i _ => square_nonneg _) ?_ (sum_nonneg _ _ fun i _ => square_nonneg _)
  intro t
  have e : sum l (fun i => f i * f i) * t * t + 2 * sum l (fun i => f i * g i) * t + sum l (fun i => g i * g i)
      = sum l (fun i => (t * f i + g i) * (t * f i + g i)) := by
    have : ∀ i, (t * f i + g i) * (t * f i + g i) = t * t * (f i * f i) + (2 * t * (f i * g i) + g i * g i) := by intro i; grind
    rw [sum_congr l _ _ fun i _ => this i, sum_add, sum_add, sum_times, sum_times]; grind
  rw [e]
  exact sum_nonneg _ _ fun i _ => square_nonneg _

end Order
end Strength
