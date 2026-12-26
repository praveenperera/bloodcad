import Proofs.Float.Whole

/-!
A model of `f64` and its rounding

A float is a fraction `m * 2 ^ e` where `m` has up to 53 bits and `e` is -1074 or more. `Rounding R` says what a sum, difference or
product of the program does with the exact result `x`: up to `2 ^ 1023` it gives a float, and no float is closer. Which way a tie
goes stays open. Beyond that nothing is known, and `none` stands for infinite and for not a number

A theorem that says `= some ..` therefore also says that nothing overflows
-/

namespace Proofs.Float
open Proofs.Whole

/-- `2 ^ e` as a fraction -/
def two (e : Int) : Rat := (2 : Rat) ^ e

/-- The numbers that a finite `f64` can be, but for the largest ones -/
def Fl (x : Rat) : Prop := ∃ m e : Int, -1074 ≤ e ∧ -(2 ^ 53) ≤ m ∧ m ≤ 2 ^ 53 ∧ x = m * two e

/-- No farther from zero than `c` -/
def In (c x : Rat) : Prop := -c ≤ x ∧ x ≤ c

/-- Everything that is assumed about the arithmetic of the program -/
def Rounding (R : Rat → Option Rat) : Prop :=
  ∀ x, In (two 1023) x → ∃ y, R x = some y ∧ Fl y ∧ ∀ f, Fl f → (y - x).abs ≤ (f - x).abs

/-- A multiple of `2 ^ e` -/
def Mul (e : Int) (x : Rat) : Prop := ∃ m : Int, x = m * two e

theorem two_pos (e : Int) : 0 < two e := Rat.zpow_pos (by decide)
theorem two_add (d e : Int) : two (d + e) = two d * two e := Rat.zpow_add (by decide) d e
theorem two_nat (k : Nat) : two k = ((2 ^ k : Int) : Rat) := by
  rw [two, Rat.zpow_natCast, Rat.intCast_pow]; rfl
theorem two_shift {d e : Int} (h : d ≤ e) : two e = ((2 ^ (e - d).toNat : Int) : Rat) * two d := by
  rw [← two_nat, ← two_add]; congr 1; omega
theorem two_le {d e : Int} (h : d ≤ e) : two d ≤ two e := by
  rw [two_shift h]
  have a := two_pos d
  have b : (1 : Rat) ≤ ((2 ^ (e - d).toNat : Int) : Rat) := by
    have := pow_pos (e - d).toNat
    exact Rat.intCast_le_intCast.mpr (show (1 : Int) ≤ 2 ^ (e - d).toNat by omega)
  have := Rat.mul_le_mul_of_nonneg_right b (Rat.le_of_lt a)
  grind

theorem abs_le {x c : Rat} : x.abs ≤ c ↔ -c ≤ x ∧ x ≤ c := by
  simp only [Rat.abs]; split <;> grind

theorem Mul.of_int {e : Int} {m : Int} {k : Nat} (h : (2 ^ k : Int) ∣ m) : Mul (e + k) (m * two e) := by
  obtain ⟨q, rfl⟩ := h
  exact ⟨q, by rw [two_add, two_nat, Rat.intCast_mul]; grind⟩

theorem Mul.mono {d e : Int} (h : d ≤ e) {x : Rat} (m : Mul e x) : Mul d x := by
  obtain ⟨q, rfl⟩ := m
  exact ⟨q * 2 ^ (e - d).toNat, by rw [two_shift h, Rat.intCast_mul]; grind⟩

theorem Mul.add {e : Int} {x y : Rat} (a : Mul e x) (b : Mul e y) : Mul e (x + y) := by
  obtain ⟨p, rfl⟩ := a; obtain ⟨q, rfl⟩ := b; exact ⟨p + q, by rw [Rat.intCast_add]; grind⟩
theorem Mul.neg {e : Int} {x : Rat} (a : Mul e x) : Mul e (-x) := by
  obtain ⟨p, rfl⟩ := a; exact ⟨-p, by rw [Rat.intCast_neg]; grind⟩
theorem Mul.sub {e : Int} {x y : Rat} (a : Mul e x) (b : Mul e y) : Mul e (x - y) := by
  have := a.add b.neg; rwa [← Rat.sub_eq_add_neg] at this
theorem Mul.mul {d e : Int} {x y : Rat} (a : Mul d x) (b : Mul e y) : Mul (d + e) (x * y) := by
  obtain ⟨p, rfl⟩ := a; obtain ⟨q, rfl⟩ := b; exact ⟨p * q, by rw [two_add, Rat.intCast_mul]; grind⟩
theorem Mul.zero (e : Int) : Mul e 0 := ⟨0, by grind⟩

/-- A multiple that is not zero is no smaller than the step -/
theorem Mul.big {e : Int} {x : Rat} (a : Mul e x) (h : x ≠ 0) : two e ≤ x.abs := by
  obtain ⟨p, rfl⟩ := a
  have t := two_pos e
  have p0 : p ≠ 0 := by rintro rfl; exact h (by grind)
  simp only [Rat.abs]
  rcases (show 1 ≤ p ∨ p ≤ -1 by omega) with k | k
  · have : ((1 : Int) : Rat) ≤ p := Rat.intCast_le_intCast.mpr k
    have := Rat.mul_le_mul_of_nonneg_right this (Rat.le_of_lt t)
    split <;> grind
  · have : (p : Rat) ≤ ((-1 : Int) : Rat) := Rat.intCast_le_intCast.mpr k
    have := Rat.mul_le_mul_of_nonneg_right this (Rat.le_of_lt t)
    split <;> grind

/-- The smallest step between floats, of which every float is a multiple -/
def least : Int := -1074

/-- Floats are the whole numbers of 53 bits, in units of the least step -/
theorem fl_whole {x : Rat} : Fl x ↔ ∃ m : Int, F m ∧ x = m * two least := by
  constructor
  · rintro ⟨m, e, h, l, u, rfl⟩
    refine ⟨m * 2 ^ (e - least).toNat, (F.small l u).times _, ?_⟩
    rw [two_shift (show least ≤ e from h), Rat.intCast_mul]; grind
  · rintro ⟨m, ⟨e, ⟨q, rfl⟩, l, u⟩, rfl⟩
    have p := pow_pos e
    refine ⟨q, least + e, by simp only [least]; omega, ?_, ?_, ?_⟩
    · rw [Int.mul_comm (2 ^ e), ← Int.neg_mul] at l; exact Int.le_of_mul_le_mul_right l p
    · rw [Int.mul_comm (2 ^ e)] at u; exact Int.le_of_mul_le_mul_right u p
    · rw [two_add, two_nat, Rat.intCast_mul]; grind

theorem abs_far (a b : Int) (e : Int) : ((a : Rat) * two e - b * two e).abs = (far a b : Rat) * two e := by
  have c := Rat.le_of_lt (two_pos e)
  have s : (a : Rat) * two e - b * two e = ((a - b : Int) : Rat) * two e := by rw [Rat.intCast_sub]; grind
  rw [s]
  simp only [far]
  rcases Int.le_total 0 (a - b) with h | h
  · rw [show ((a - b).natAbs : Int) = a - b by omega]
    exact Rat.abs_of_nonneg (Rat.mul_nonneg (Rat.intCast_nonneg.mpr h) c)
  · rw [show ((a - b).natAbs : Int) = -(a - b) by omega, Rat.abs_of_nonpos, Rat.intCast_neg]
    · grind
    · have := Rat.mul_le_mul_of_nonneg_right (Rat.intCast_nonpos.mpr h) c
      grind

theorem int_in {m t e : Int} : In (t * two e) (m * two e) ↔ -t ≤ m ∧ m ≤ t := by
  have p := two_pos e
  constructor
  · rintro ⟨l, u⟩
    rw [show -((t : Rat) * two e) = ((-t : Int) : Rat) * two e by rw [Rat.intCast_neg]; grind] at l
    exact ⟨Rat.intCast_le_intCast.mp (Rat.le_of_mul_le_mul_right l p),
      Rat.intCast_le_intCast.mp (Rat.le_of_mul_le_mul_right u p)⟩
  · rintro ⟨l, u⟩
    have a := Rat.mul_le_mul_of_nonneg_right (Rat.intCast_le_intCast.mpr l) (Rat.le_of_lt p)
    have b := Rat.mul_le_mul_of_nonneg_right (Rat.intCast_le_intCast.mpr u) (Rat.le_of_lt p)
    rw [Rat.intCast_neg] at a
    exact ⟨by grind, b⟩

/-- In units of `2 ^ e`, the rounding of the program is a rounding of whole numbers -/
theorem Rounding.unit {R : Rat → Option Rat} (h : Rounding R) {e : Int} (l : least ≤ e) (u : e ≤ 1023) :
    ∃ r : Int → Int, Near r (2 ^ (1023 - e).toNat) ∧
      ∀ m : Int, In (two 1023) (m * two e) → R (m * two e) = some (r m * two e) := by
  -- first in the smallest unit
  let r (m : Int) : Int := match R (m * two least) with
    | some y => (y / two least).floor
    | none => 0
  have p := two_pos least
  obtain ⟨n0, hn0⟩ : ∃ n0 : Nat, n0 = (1023 - least).toNat := ⟨_, rfl⟩
  have top : two 1023 = ((2 ^ n0 : Int) : Rat) * two least := by rw [hn0]; exact two_shift (by simp only [least]; omega)
  have real (m : Int) (i : In (two 1023) (m * two least)) :
      R (m * two least) = some (r m * two least) ∧ F (r m) ∧ ∀ f, F f → far (r m) m ≤ far f m := by
    obtain ⟨y, e, fl, near⟩ := h _ i
    obtain ⟨k, fk, rfl⟩ := fl_whole.mp fl
    have q : r m = k := by
      simp only [r, e]
      rw [Rat.div_def, Rat.mul_assoc, Rat.mul_inv_cancel _ (by grind), Rat.mul_one, Rat.floor_intCast]
    refine ⟨by rw [q]; exact e, q ▸ fk, fun f hf => ?_⟩
    have := near _ (fl_whole.mpr ⟨f, hf, rfl⟩)
    rw [abs_far, abs_far] at this
    rw [q]
    exact Rat.intCast_le_intCast.mp (Rat.le_of_mul_le_mul_right this p)
  have base : Near r (2 ^ n0) :=
    ⟨fun x l u => (real x (by rw [top]; exact int_in.mpr ⟨l, u⟩)).2.1,
      fun x l u => (real x (by rw [top]; exact int_in.mpr ⟨l, u⟩)).2.2⟩
  have shift := two_shift l
  generalize hk : (e - least).toNat = k at shift
  have room : (2 : Int) ^ (1023 - e).toNat * 2 ^ k ≤ 2 ^ n0 := by
    rw [← Int.pow_add]; exact pow_le (by simp only [least] at *; omega)
  obtain ⟨n, whole⟩ := base.scaled k room
  refine ⟨_, n, fun m i => ?_⟩
  have i' := i
  rw [two_shift u] at i'
  have w := whole m (int_in.mp i').1 (int_in.mp i').2
  have c (x : Int) : (x : Rat) * two e = ((x * 2 ^ k : Int) : Rat) * two least := by rw [shift, Rat.intCast_mul]; grind
  rw [c] at i
  rw [c, (real _ i).1, c, ← w]

end Proofs.Float
