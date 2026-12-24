import Proofs.Float.Exact

/-!
How far rounded sums and products are from the exact ones

`Err k m x' x` says that `x'`, which the program has, is as close to `x` as `k` rounded steps leave it: within `(1 + 2 ^ -53) ^ k - 1` of
`m`, which is the sum of all sizes that went into it
-/

namespace Proofs.Float
open Proofs.Whole

/-- Rounding moves a number by no more than its share of `2 ^ -53`, for sums and for all products that are multiples of the smallest float -/
theorem Rounding.rel {R : Rat → Option Rat} (h : Rounding R) {i : Int} (l : least ≤ i) (u : i ≤ 1023) {x : Rat} (m : Mul i x)
    (b : x.abs ≤ two 1023) : ∃ y, R x = some y ∧ Mul i y ∧ (y - x).abs ≤ 1 / 2 ^ 53 * x.abs := by
  obtain ⟨r, n, c⟩ := h.turns l u
  obtain ⟨q, rfl⟩ := m
  have room : (q.natAbs : Int) ≤ 2 ^ (1023 - i).toNat := by
    refine int_of_in (e := i) ?_
    rw [show i + ((1023 - i).toNat : Int) = 1023 by omega]; exact abs_le.mp b
  refine ⟨_, c q (by omega) (by omega), ⟨_, rfl⟩, ?_⟩
  have k : 2 ^ 53 * far (r q) q ≤ (q.natAbs : Int) := by
    rcases fits_all q with e | ⟨g, h1, h2⟩
    · have := n.exact (x := q) (by omega) (by omega) (F.small (by omega) (by omega))
      simp only [far]; omega
    · have := n.half (x := q) (e := g + 1) (by omega) (by omega) (by omega) (by omega)
      have := pow_succ g; omega
  rw [abs_far, abs_int]
  have k := Rat.mul_le_mul_of_nonneg_right (Rat.intCast_le_intCast.mpr k) (Rat.le_of_lt (two_pos i))
  rw [Rat.intCast_mul] at k
  have e : ((2 ^ 53 : Int) : Rat) = 2 ^ 53 := by decide +kernel
  rw [e] at k; grind

/-- How much `k` rounded steps can enlarge a number -/
def big (k : Nat) : Rat := (1 + 1 / 2 ^ 53) ^ k

theorem big_one (k : Nat) : 1 ≤ big k := by
  induction k with
  | zero => simp only [big, Rat.pow_zero]; exact Rat.le_refl
  | succ k ih =>
    simp only [big, Rat.pow_succ] at *
    have := Rat.mul_le_mul_of_nonneg_left (show (1 : Rat) ≤ 1 + 1 / 2 ^ 53 by decide +kernel) (show 0 ≤ (1 + 1 / 2 ^ 53 : Rat) ^ k by grind)
    grind
theorem big_add (j k : Nat) : big (j + k) = big j * big k := by
  induction k with
  | zero => simp only [big, Nat.add_zero, Rat.pow_zero]; grind
  | succ k ih => simp only [big, ← Nat.add_assoc, Rat.pow_succ] at *; rw [ih]; grind
theorem big_mono {j k : Nat} (h : j ≤ k) : big j ≤ big k := by
  obtain ⟨d, rfl⟩ := Nat.exists_eq_add_of_le h
  rw [big_add]
  have := Rat.mul_le_mul_of_nonneg_left (big_one d) (show 0 ≤ big j by have := big_one j; grind)
  grind

structure Err (i : Int) (k : Nat) (p : Int) (m x' x : Rat) : Prop where
  mul : Mul i x'
  off : (x' - x).abs ≤ (big k - 1) * m
  size : x.abs ≤ m
  room : m ≤ two p

theorem Err.start {i p : Int} {x : Rat} (m : Mul i x) (b : x.abs ≤ two p) : Err i 0 p x.abs x x :=
  ⟨m, by simp only [big, Rat.pow_zero, Rat.sub_self, Rat.abs_zero, Rat.zero_mul]; exact Rat.le_refl, Rat.le_refl, b⟩

theorem Err.m0 {i p : Int} {k : Nat} {m x' x : Rat} (e : Err i k p m x' x) : 0 ≤ m := by have := abs0 x; have := e.size; grind

theorem Err.mono {i p : Int} {j k : Nat} {m x' x : Rat} (e : Err i j p m x' x) (h : j ≤ k) : Err i k p m x' x :=
  ⟨e.mul, by have := Rat.mul_le_mul_of_nonneg_right (big_mono h) e.m0; have := e.off; grind, e.size, e.room⟩

theorem Err.wide {i p q : Int} {k : Nat} {m x' x : Rat} (e : Err i k p m x' x) (h : p ≤ q) : Err i k q m x' x :=
  ⟨e.mul, e.off, e.size, Rat.le_trans e.room (two_le h)⟩

/-- No number of the program is more than `big k` times that size -/
theorem Err.most {i p : Int} {k : Nat} {m x' x : Rat} (e : Err i k p m x' x) : x'.abs ≤ big k * m := by
  have := abs_add x (x' - x); have := e.off; have := e.size
  rw [show x + (x' - x) = x' by grind] at *; grind

theorem Err.add {i p : Int} {k : Nat} {m n x' x y' y : Rat} (a : Err i k p m x' x) (b : Err i k p n y' y) :
    Err i k (p + 1) (m + n) (x' + y') (x + y) := by
  refine ⟨a.mul.add b.mul, ?_, ?_, ?_⟩
  · have := abs_add (x' - x) (y' - y); have := a.off; have := b.off
    rw [show x' + y' - (x + y) = x' - x + (y' - y) by grind]; grind
  · have := abs_add x y; have := a.size; have := b.size; grind
  · have := a.room; have := b.room; rw [two_add, show two 1 = 2 by decide +kernel]; grind

theorem Err.neg {i p : Int} {k : Nat} {m x' x : Rat} (a : Err i k p m x' x) : Err i k p m (-x') (-x) :=
  ⟨a.mul.neg, by rw [show -x' - -x = -(x' - x) by grind, Rat.abs_neg]; exact a.off, by rw [Rat.abs_neg]; exact a.size, a.room⟩

theorem Err.sub {i p : Int} {k : Nat} {m n x' x y' y : Rat} (a : Err i k p m x' x) (b : Err i k p n y' y) :
    Err i k (p + 1) (m + n) (x' - y') (x - y) := by
  have := a.add b.neg
  rwa [← Rat.sub_eq_add_neg, ← Rat.sub_eq_add_neg] at this

theorem Err.times {i j p q : Int} {k l : Nat} {m n x' x y' y : Rat} (a : Err i k p m x' x) (b : Err j l q n y' y) :
    Err (i + j) (k + l) (p + q) (m * n) (x' * y') (x * y) := by
  have m0 := a.m0
  have n0 := b.m0
  refine ⟨a.mul.mul b.mul, ?_, ?_, ?_⟩
  · have t := abs_add ((x' - x) * y') (x * (y' - y))
    rw [show (x' - x) * y' + x * (y' - y) = x' * y' - x * y by grind, abs_mul, abs_mul] at t
    have s1 := Rat.mul_le_mul_of_nonneg_right a.off (abs0 y')
    have s2 := Rat.mul_le_mul_of_nonneg_left b.most (show 0 ≤ (big k - 1) * m from Rat.mul_nonneg (by have := big_one k; grind) m0)
    have s3 := Rat.mul_le_mul_of_nonneg_right a.size (abs0 (y' - y))
    have s4 := Rat.mul_le_mul_of_nonneg_left b.off m0
    rw [big_add]; grind
  · rw [abs_mul]
    have s1 := Rat.mul_le_mul_of_nonneg_right a.size (abs0 y)
    have s2 := Rat.mul_le_mul_of_nonneg_left b.size m0
    exact Rat.le_trans s1 s2
  · rw [two_add]
    have s1 := Rat.mul_le_mul_of_nonneg_right a.room n0
    have s2 := Rat.mul_le_mul_of_nonneg_left b.room (Rat.le_of_lt (two_pos p))
    exact Rat.le_trans s1 s2

theorem Mul.abs {i : Int} {x : Rat} (m : Mul i x) : Mul i x.abs := by
  rcases abs_cases x with ⟨_, b⟩ | ⟨_, b⟩ <;> rw [b]
  · exact m
  · exact m.neg

theorem abs_off (x y : Rat) : (x.abs - y.abs).abs ≤ (x - y).abs := by
  rcases abs_cases x with ⟨a, b⟩ | ⟨a, b⟩ <;> rcases abs_cases y with ⟨c, d⟩ | ⟨c, d⟩ <;>
    rcases abs_cases (x - y) with ⟨e, f⟩ | ⟨e, f⟩ <;> rw [abs_le] <;> grind

theorem Err.abs {i p : Int} {k : Nat} {m x' x : Rat} (a : Err i k p m x' x) : Err i k p m x'.abs x.abs :=
  ⟨a.mul.abs, Rat.le_trans (abs_off _ _) a.off, by rw [Rat.abs_of_nonneg (abs0 x)]; exact a.size, a.room⟩

theorem Err.in_reach {i p : Int} {k : Nat} {m x' x : Rat} (a : Err i k p m x' x) (hk : k ≤ 100) (hp : p ≤ 999) : x'.abs ≤ two 1000 := by
  have := Rat.mul_le_mul_of_nonneg_right (Rat.le_trans (big_mono hk) (show big 100 ≤ 2 by decide +kernel)) a.m0
  have := a.most; have := a.room
  have := two_le (show 1 + p ≤ 1000 by omega)
  rw [two_add, show two 1 = 2 by decide +kernel] at this; grind

/-- A size as the program has it is no less than zero -/
theorem Err.fits {i p : Int} {k : Nat} {m s : Rat} (a : Err i k p m s m) (hk : k ≤ 100) (hp : p ≤ 999) : 0 ≤ s ∧ s ≤ two 1000 := by
  have := Rat.mul_le_mul_of_nonneg_right (Rat.le_trans (big_mono hk) (show big 100 ≤ 2 by decide +kernel)) a.m0
  exact ⟨by have := (abs_le.mp a.off).1; grind, (abs_le.mp (a.in_reach hk hp)).2⟩

/-- One rounded step -/
theorem Err.round {R : Rat → Option Rat} (h : Rounding R) {i p : Int} {k : Nat} {m x' x : Rat} (a : Err i k p m x' x)
    (l : least ≤ i := by decide) (u : i ≤ 1023 := by decide) (hp : p ≤ 1000 := by decide) (hk : k ≤ 100 := by decide) :
    ∃ y, R x' = some y ∧ Err i (k + 1) p m y x := by
  have k2 : big k ≤ 2 := Rat.le_trans (big_mono hk) (by decide +kernel)
  have m0 := a.m0
  have top : x'.abs ≤ two 1023 := by
    have := Rat.mul_le_mul_of_nonneg_right k2 m0
    have := a.most; have := a.room
    have := two_le (show 1 + p ≤ 1023 by omega)
    rw [two_add, show two 1 = 2 by decide +kernel] at this; grind
  obtain ⟨y, run, my, off⟩ := h.rel l u a.mul top
  refine ⟨y, run, my, ?_, a.size, a.room⟩
  have t := abs_add (y - x') (x' - x)
  rw [show y - x' + (x' - x) = y - x by grind] at t
  have := a.off
  have := Rat.mul_le_mul_of_nonneg_left a.most (show (0 : Rat) ≤ 1 / 2 ^ 53 by decide +kernel)
  rw [big_add, show big 1 = 1 + 1 / 2 ^ 53 by simp only [big, Rat.pow_succ, Rat.pow_zero, Rat.one_mul]]
  grind

end Proofs.Float
