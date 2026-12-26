import Strength.Sums

/-!
What the residual of a linear solve says about its error

`K x = f` is the system, `u` what the program found, `r = f - K u` its residual and `e = x - u` its error. Vectors are functions on a
list of places, and `K` any function on vectors that is linear and symmetric. All of this is about exact numbers: that the program
works out bounds of `r` that rounding cannot push below the true ones is a condition, not a result
-/

open Lean.Grind

namespace Strength

variable {α : Type} [Field α]
variable {ι : Type}

/-- The product of two vectors -/
def dot (l : List ι) (x y : ι → α) : α := sum l fun i => x i * y i

theorem dot_comm (l : List ι) (x y : ι → α) : dot l x y = dot l y x := sum_congr _ _ _ fun i _ => by grind
theorem dot_sub (l : List ι) (x y z : ι → α) : dot l x (fun i => y i - z i) = dot l x y - dot l x z := by
  unfold dot; rw [← sum_sub]; exact sum_congr _ _ _ fun i _ => by grind
theorem sub_dot (l : List ι) (x y z : ι → α) : dot l (fun i => y i - z i) x = dot l y x - dot l z x := by
  rw [dot_comm, dot_sub, dot_comm l x y, dot_comm l x z]
section Order
variable [LE α] [LT α] [Std.LawfulOrderLT α] [Std.IsLinearOrder α] [OrderedRing α]

theorem dot_self (l : List ι) (x : ι → α) : 0 ≤ dot l x x := sum_nonneg _ _ fun _ _ => square_nonneg _

/-- A stiffness matrix, given by what it does -/
structure Stiff (l : List ι) (K : (ι → α) → ι → α) : Prop where
  sub : ∀ x y i, K (fun j => x j - y j) i = K x i - K y i
  symmetric : ∀ x y, dot l x (K y) = dot l (K x) y

/-- `μ` is below every eigenvalue -/
def Floor (l : List ι) (K : (ι → α) → ι → α) (μ : α) : Prop := ∀ x, μ * dot l x x ≤ dot l x (K x)

omit [LE α] [LT α] [Std.LawfulOrderLT α] [Std.IsLinearOrder α] [OrderedRing α] in
/-- The residual is `K` times the error -/
theorem residual_is (l : List ι) (K : (ι → α) → ι → α) (k : Stiff l K) (x u f : ι → α) (h : ∀ i, K x i = f i) (i : ι) :
    K (fun j => x j - u j) i = f i - K u i := by rw [k.sub, h]

/-- **The error is at most the residual over the least eigenvalue**: `μ² |e|² ≤ |r|²` -/
theorem error_bound (l : List ι) (K : (ι → α) → ι → α) (k : Stiff l K) (μ : α) (hμ : 0 < μ) (floor : Floor l K μ)
    (x u f : ι → α) (h : ∀ i, K x i = f i) :
    μ * μ * dot l (fun i => x i - u i) (fun i => x i - u i) ≤ dot l (fun i => f i - K u i) (fun i => f i - K u i) := by
  have e : (fun i => f i - K u i) = K (fun j => x j - u j) := by funext i; exact (residual_is l K k x u f h i).symm
  rw [e]
  generalize (fun i => x i - u i) = d
  have low := floor d
  have cs : dot l d (K d) * dot l d (K d) ≤ dot l d d * dot l (K d) (K d) := cauchy l d (K d)
  have dd := dot_self l d
  rcases (show dot l d d = 0 ∨ 0 < dot l d d by grind) with z | p
  · rw [z]; have := dot_self l (K d); grind
  · apply le_of_times p
    have := square_le_square (OrderedRing.mul_nonneg (show 0 ≤ μ by grind) dd) low
    grind

/-- **The error of one output**, such as a movement or a stress at a place, that is `q` times the solution. With any second solution
`z`, however bad, it is `z · r` up to `|q - K z| |r| / μ`. A good `z` makes the second part very small, so this is much sharper than
the bound on the whole error -/
theorem output_bound (l : List ι) (K : (ι → α) → ι → α) (k : Stiff l K) (μ : α) (hμ : 0 < μ) (floor : Floor l K μ)
    (x u f q z : ι → α) (h : ∀ i, K x i = f i) :
    let r := fun i => f i - K u i
    let s := fun i => q i - K z i
    let off := dot l q x - dot l q u - dot l z r
    μ * μ * (off * off) ≤ dot l s s * dot l r r := by
  intro r s off
  have re : r = K (fun j => x j - u j) := by funext i; exact (residual_is l K k x u f h i).symm
  have split : off = dot l s (fun i => x i - u i) := by
    have hz : dot l z r = dot l (K z) (fun i => x i - u i) := by rw [re, k.symmetric]
    show dot l q x - dot l q u - dot l z r = _
    rw [sub_dot l (fun i => x i - u i) q (K z), dot_sub l q, hz]
  have cs : off * off ≤ dot l s s * dot l (fun i => x i - u i) (fun i => x i - u i) := by rw [split]; exact cauchy l s _
  have eb := error_bound l K k μ hμ floor x u f h
  have a := OrderedRing.mul_nonneg (show 0 ≤ μ * μ from square_nonneg μ) (show 0 ≤ dot l s s * dot l (fun i => x i - u i) (fun i => x i - u i) - off * off by grind)
  have b := OrderedRing.mul_nonneg (dot_self l s) (show 0 ≤ dot l r r - μ * μ * dot l (fun i => x i - u i) (fun i => x i - u i) by
    have : dot l r r = dot l (fun i => f i - K u i) (fun i => f i - K u i) := rfl
    grind)
  grind

/-- **Where a floor comes from.** If `K` is a sum of squares, up to a remainder of at least `-η`, plus `s` times the identity, then
`s - η` is a floor. An elimination of `K - s` that runs through gives such a sum, with what it lost to rounding as the remainder -/
theorem floor_of_shifted (l : List ι) (K : (ι → α) → ι → α) (L : κ → ι → α) (m : List κ) (rest : (ι → α) → α) (s η : α)
    (split : ∀ x, dot l x (K x) = s * dot l x x + sum m (fun j => dot l (L j) x * dot l (L j) x) + rest x)
    (small : ∀ x, -(η * dot l x x) ≤ rest x) : Floor l K (s - η) := by
  intro x
  rw [split x]
  have := sum_nonneg m (fun j => dot l (L j) x * dot l (L j) x) fun _ _ => square_nonneg _
  have := small x
  grind

/-- **A small residual alone proves nothing.** For every bound on the residual and every size there is a stiff system, positive on the
diagonal, whose residual is within the bound and whose error is that size -/
theorem small_residual_is_not_enough (tiny huge : α) (ht : 0 < tiny) (hh : 0 < huge) : ∃ k x u f : α, 0 < k ∧ k * x = f ∧
    f - k * u = tiny ∧ x - u = huge := by
  have inv : huge * huge⁻¹ = 1 := Field.mul_inv_cancel (by grind)
  have pos : 0 < huge⁻¹ := (Field.IsOrdered.inv_pos_iff).mpr hh
  exact ⟨tiny * huge⁻¹, huge, 0, tiny, OrderedRing.mul_pos ht pos, by grind, by grind, by grind⟩

end Order
end Strength
