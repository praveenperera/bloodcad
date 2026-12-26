import Strength.Rounding
import Strength.Solve
import Strength.Section

/-!
Bounds that a program works out itself, with every step pushed outward

`up` stands for one rounded step and then `next_up`: it never comes out below the true number. Sums that are built with it are above
the true sums, whatever the number of terms and whatever cancels. So a check that compares such sums is right without any estimate of
the rounding, and a wrong elimination, a stopped iteration or lost digits can only make it say no
-/

namespace Strength

/-- A step that never ends below the true number, such as a rounded one and then `next_up` -/
def Up (up : Rat → Rat) : Prop := ∀ q, q ≤ up q

/-- One that never ends above it -/
def Down (down : Rat → Rat) : Prop := ∀ q, down q ≤ q

/-- `next_up` after a rounded step is such a step on a machine -/
theorem Machine.pushed_up (m : Machine) (up : Rat → Rat) (more : ∀ q, m.has q → q < up q) (q p : Rat) (h : m.round q = .at p)
    (near : ∀ c, m.has c → q ≤ c ∨ c ≤ p) (higher : m.has (up p)) : q ≤ up p := by
  have hp := m.gives q p h
  rcases near _ higher with a | a
  · exact a
  · have := more p hp; grind

/-- A sum in which every step is pushed up -/
def sumUp (up : Rat → Rat) (start : Rat) : List Rat → Rat
  | [] => start
  | x :: rest => sumUp up (up (start + x)) rest

/-- **It is never below the true sum**, for any number of terms -/
theorem sumUp_above (up : Rat → Rat) (h : Up up) (l : List Rat) (start : Rat) : start + sum l (fun x => x) ≤ sumUp up start l := by
  induction l generalizing start with
  | nil => simp only [sum_nil, sumUp]; grind
  | cons x l ih =>
    simp only [sum_cons, sumUp]
    have a := ih (up (start + x)); have b := h (start + x)
    grind

/-- And of terms that are each pushed up themselves, such as products -/
theorem sumUp_terms (up : Rat → Rat) (h : Up up) (l : List ι) (f : ι → Rat) (start : Rat) :
    start + sum l f ≤ sumUp up start (l.map fun i => up (f i)) := by
  induction l generalizing start with
  | nil => simp only [sum_nil, List.map_nil, sumUp]; grind
  | cons i l ih =>
    simp only [sum_cons, List.map_cons, sumUp]
    have a := ih (up (start + up (f i))); have b := h (start + up (f i)); have c := h (f i)
    grind

/-- **The certificate of a solve.** The program has a bound `R` for the square of the residual, `S` for the square of what the second
solution misses, and a number `μ` below every eigenvalue. If `S R` is at most `(μ far)²`, the output is within `far` of
`q · u + z · r`. How `u` and `z` came about does not matter -/
theorem certificate (l : List ι) (K : (ι → Rat) → ι → Rat) (k : Stiff l K) (μ : Rat) (hμ : 0 < μ) (floor : Floor l K μ)
    (x u f q z : ι → Rat) (h : ∀ i, K x i = f i) (R S far : Rat) (hfar : 0 ≤ far)
    (hR : dot l (fun i => f i - K u i) (fun i => f i - K u i) ≤ R) (hS : dot l (fun i => q i - K z i) (fun i => q i - K z i) ≤ S)
    (check : S * R ≤ (μ * far) * (μ * far)) :
    let near := dot l q u + dot l z (fun i => f i - K u i)
    near - far ≤ dot l q x ∧ dot l q x ≤ near + far := by
  intro near
  have b := output_bound l K k μ hμ floor x u f q z h
  simp only at b
  have rr := dot_self l (fun i => f i - K u i)
  have ss := dot_self l (fun i => q i - K z i)
  have p1 := Rat.mul_nonneg ss (show 0 ≤ R - dot l (fun i => f i - K u i) (fun i => f i - K u i) by grind)
  have p2 := Rat.mul_nonneg (show 0 ≤ R by grind) (show 0 ≤ S - dot l (fun i => q i - K z i) (fun i => q i - K z i) by grind)
  -- a number whose square is at most that of `far` lies within it
  have within (y : Rat) (hy : μ * μ * (y * y) ≤ (μ * far) * (μ * far)) : -far ≤ y ∧ y ≤ far := by
    have m2 : 0 < μ * μ := Rat.mul_pos hμ hμ
    have sq : y * y ≤ far * far := le_of_times m2 (by grind)
    constructor <;> apply Classical.byContradiction <;> intro n
    · have := Rat.mul_pos (show 0 < -y - far by grind) (show 0 < -y - far + 2 * far + 1 by grind)
      have := Rat.mul_nonneg hfar (show 0 ≤ -y - far by grind)
      have := Rat.mul_pos (show 0 < -y - far by grind) (show 0 < -y - far by grind)
      grind
    · have := Rat.mul_nonneg hfar (show 0 ≤ y - far by grind)
      have := Rat.mul_pos (show 0 < y - far by grind) (show 0 < y - far by grind)
      grind
  have w := within (dot l q x - dot l q u - dot l z (fun i => f i - K u i)) (by grind)
  grind

/-- **The check of a cut.** `need` is at most what balance asks for, and `carries` at least what a stress of `most` can carry there. If
`carries < need`, then somewhere on the cut the stress is above `most`, so a solver that reports `most` as its high end is wrong -/
theorem cut_check (cut : List (Strip Rat)) (most a b need carries : Rat) (weight : Strip Rat → Rat) (areas : ∀ s ∈ cut, 0 ≤ s.area)
    (weights : ∀ s ∈ cut, Size (a + b * s.place) (weight s))
    (asks : need ≤ a * sum cut (fun s => s.area * s.stress) + b * sum cut (fun s => s.area * s.stress * s.place))
    (gives : most * sum cut (fun s => s.area * weight s) ≤ carries) (caught : carries < need) :
    ∃ s ∈ cut, ¬ Size s.stress most := by
  apply Classical.byContradiction
  intro n
  have all : ∀ s ∈ cut, Size s.stress most := by
    intro s hs; apply Classical.byContradiction; intro no; exact n ⟨s, hs, no⟩
  have := balance cut most a b weight areas all weights
  grind

end Strength
