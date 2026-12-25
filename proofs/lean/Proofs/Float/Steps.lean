import Proofs.Float.Round
import Proofs.Float.Product

/-!
`two_sum` and `two_product` of `kernel/exact.rs`, step by step as they stand there, and what is true about them

`R` rounds each step. It gives nothing when the step overflows, and then the whole gives nothing
-/

namespace Proofs.Float
open Proofs.Whole

/-- `two_sum` -/
def twoSum (R : Rat → Option Rat) (a b : Rat) : Option (Rat × Rat) := do
  let x ← R (a + b)
  let v ← R (x - a)
  let s ← R (x - v)
  let left ← R (a - s)
  let right ← R (b - v)
  let y ← R (left + right)
  return (x, y)

/-- `Double::of`, the fast two-sum of `crates/check/src/double.rs` -/
def fastTwoSum (R : Rat → Option Rat) (a b : Rat) : Option (Rat × Rat) := do
  let x ← R (a + b)
  let v ← R (x - a)
  let y ← R (b - v)
  return (x, y)

/-- One half of a number, as `two_product` splits it: the upper bits and the lower ones -/
def halves (R : Rat → Option Rat) (a : Rat) : Option (Rat × Rat) := do
  let c ← R (134217729 * a)
  let d ← R (c - a)
  let high ← R (c - d)
  let low ← R (a - high)
  return (high, low)

/-- `two_product` -/
def twoProduct (R : Rat → Option Rat) (a b : Rat) : Option (Rat × Rat) := do
  let x ← R (a * b)
  let (ah, al) ← halves R a
  let (bh, bl) ← halves R b
  let ll ← R (al * bl)
  let hh ← R (ah * bh)
  let one ← R (x - hh)
  let lh ← R (al * bh)
  let two ← R (one - lh)
  let hl ← R (ah * bl)
  let three ← R (two - hl)
  let y ← R (ll - three)
  return (x, y)

theorem Mul.to_int {e : Int} {m : Int} {k : Nat} (h : Mul (e + k) (m * two e)) : (2 ^ k : Int) ∣ m := by
  obtain ⟨q, hq⟩ := h
  have p := two_pos e
  refine ⟨q, ?_⟩
  have : (m : Rat) = ((2 ^ k * q : Int) : Rat) := by
    rw [two_add, two_nat] at hq
    have : (m : Rat) * two e = ((2 ^ k * q : Int) : Rat) * two e := by rw [hq, Rat.intCast_mul]; grind
    exact Rat.le_antisymm (Rat.le_of_mul_le_mul_right (by rw [this]; exact Rat.le_refl) p)
      (Rat.le_of_mul_le_mul_right (by rw [this]; exact Rat.le_refl) p)
  exact Rat.intCast_inj.mp this

theorem abs_int (m e : Int) : ((m : Rat) * two e).abs = ((m.natAbs : Int) : Rat) * two e := by
  have := abs_far m 0 e
  simp only [far, Int.sub_zero] at this
  rw [← this]; congr 1; grind

theorem abs_int_le {m n e : Int} : ((m : Rat) * two e).abs ≤ ((n : Rat) * two e).abs ↔ m.natAbs ≤ n.natAbs := by
  rw [abs_int, abs_int]
  constructor
  · intro h
    have := Rat.intCast_le_intCast.mp (Rat.le_of_mul_le_mul_right h (two_pos e))
    omega
  · intro h
    exact Rat.mul_le_mul_of_nonneg_right (Rat.intCast_le_intCast.mpr (by omega)) (Rat.le_of_lt (two_pos e))

/-- Rounding at most doubles a number, as it could go to zero -/
theorem _root_.Proofs.Whole.Near.double {r : Int → Int} {top : Int} (n : Near r top) {x : Int} (l : -top ≤ x) (u : x ≤ top) :
    (r x).natAbs ≤ 2 * x.natAbs := by
  have := n.nearest x l u 0 F.zero
  simp only [far] at this; omega

theorem _root_.Proofs.Whole.Near.double_in {r : Int → Int} {top : Int} (n : Near r top) {x c d : Int} (l : -c ≤ x) (u : x ≤ c)
    (h : c ≤ top) (_ : 0 ≤ c) (hd : 2 * c ≤ d) : -d ≤ r x ∧ r x ≤ d := by
  have := n.double (x := x) (by omega) (by omega)
  omega

theorem in_int {T : Nat} {e m : Int} (h : T = (1023 - e).toNat) (u : e ≤ 1023) (l : (m.natAbs : Int) ≤ 2 ^ T) :
    In (two 1023) (m * two e) := by
  rw [two_shift u, ← h]; exact int_in.mpr (by omega)

theorem int_of_in {k : Nat} {e m : Int} (h : In (two (e + k)) (m * two e)) : (m.natAbs : Int) ≤ 2 ^ k := by
  rw [Int.add_comm, two_add, two_nat] at h
  have := int_in.mp h
  omega

/-- What the rounding of one sum is -/
structure Sum (a b x y : Rat) : Prop where
  exact : x + y = a + b
  high : Fl x
  low : Fl y
  left : y.abs ≤ a.abs
  right : y.abs ≤ b.abs
  tiny : ((2 ^ 53 : Int) : Rat) * y.abs ≤ x.abs
  apart : ∃ t, least ≤ t ∧ Mul t x ∧ y.abs < two t
  keeps : ∀ s, Mul s a → Mul s b → Mul s x ∧ Mul s y

/-- What the model does in units of `2 ^ e` -/
def Turns (R : Rat → Option Rat) (e : Int) (r : Int → Int) (top : Int) : Prop :=
  ∀ m : Int, -top ≤ m → m ≤ top → R (m * two e) = some (r m * two e)

theorem Rounding.turns {R : Rat → Option Rat} (h : Rounding R) {e : Int} (l : least ≤ e) (u : e ≤ 1023) :
    ∃ r, Near r (2 ^ (1023 - e).toNat) ∧ Turns R e r (2 ^ (1023 - e).toNat) := by
  obtain ⟨r, n, c⟩ := h.unit l u
  exact ⟨r, n, fun m a b => c m (in_int rfl u (by omega))⟩

theorem cast_add (p q e : Int) : (p : Rat) * two e + q * two e = ((p + q : Int) : Rat) * two e := by
  rw [Rat.intCast_add]; grind
theorem cast_sub (p q e : Int) : (p : Rat) * two e - q * two e = ((p - q : Int) : Rat) * two e := by
  rw [Rat.intCast_sub]; grind
theorem cast_mul (p q d e : Int) : (p : Rat) * two d * (q * two e) = ((p * q : Int) : Rat) * two (d + e) := by
  rw [Rat.intCast_mul, two_add]; grind

section
variable {r : Int → Int} {top : Int} (n : Near r top)
include n

/-- No step of `two_sum` gets large -/
theorem _root_.Proofs.Whole.Near.sum_range {a b c : Int} (la : (a.natAbs : Int) ≤ c) (lb : (b.natAbs : Int) ≤ c) (room : 100 * c ≤ top) :
    let x := r (a + b); let v := r (x - a); let s := r (x - v); let t := r (a - s); let w := r (b - v)
    (-top ≤ a + b ∧ a + b ≤ top) ∧ (-top ≤ x - a ∧ x - a ≤ top) ∧ (-top ≤ x - v ∧ x - v ≤ top) ∧ (-top ≤ a - s ∧ a - s ≤ top)
      ∧ (-top ≤ b - v ∧ b - v ≤ top) ∧ (-top ≤ t + w ∧ t + w ≤ top) := by
  intro x v s t w
  have la : -c ≤ a ∧ a ≤ c := by omega
  have lb : -c ≤ b ∧ b ≤ c := by omega
  have c0 : 0 ≤ c := by omega
  have x1 : -(4 * c) ≤ x ∧ x ≤ 4 * c := n.double_in (c := 2 * c) (by omega) (by omega) (by omega) (by omega) (by omega)
  clear_value x
  have x2 : -(10 * c) ≤ v ∧ v ≤ 10 * c := n.double_in (c := 5 * c) (by omega) (by omega) (by omega) (by omega) (by omega)
  clear_value v
  have x3 : -(28 * c) ≤ s ∧ s ≤ 28 * c := n.double_in (c := 14 * c) (by omega) (by omega) (by omega) (by omega) (by omega)
  clear_value s
  have x4 : -(58 * c) ≤ t ∧ t ≤ 58 * c := n.double_in (c := 29 * c) (by omega) (by omega) (by omega) (by omega) (by omega)
  have x5 : -(22 * c) ≤ w ∧ w ≤ 22 * c := n.double_in (c := 11 * c) (by omega) (by omega) (by omega) (by omega) (by omega)
  clear_value t w
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩ <;> omega

theorem run_sum {R : Rat → Option Rat} {e : Int} (go : Turns R e r top) {a b c : Int} (fa : F a) (fb : F b)
    (la : (a.natAbs : Int) ≤ c) (lb : (b.natAbs : Int) ≤ c) (room : 100 * c ≤ top) :
    twoSum R (a * two e) (b * two e) = some (r (a + b) * two e, (a + b - r (a + b) : Int) * two e) := by
  have whole := n.two_sum fa fb (by omega)
  have range := n.sum_range la lb room
  simp only at whole range
  obtain ⟨r1, r2, r3, r4, r5, r6⟩ := range
  simp only [twoSum, Option.bind_eq_bind, cast_add]
  rw [go _ (by omega) (by omega)]
  simp only [Option.bind_some, cast_sub]
  rw [go _ (by omega) (by omega)]
  simp only [Option.bind_some, cast_sub]
  rw [go _ (by omega) (by omega)]
  simp only [Option.bind_some, cast_sub]
  rw [go _ (by omega) (by omega), go _ (by omega) (by omega)]
  simp only [Option.bind_some, cast_add]
  rw [go _ (by omega) (by omega), whole]
  rfl

theorem run_fast_sum {R : Rat → Option Rat} {e : Int} (go : Turns R e r top) {a b c : Int} (fa : F a) (fb : F b)
    (ord : b.natAbs ≤ a.natAbs) (la : (a.natAbs : Int) ≤ c) (lb : (b.natAbs : Int) ≤ c) (room : 100 * c ≤ top) :
    fastTwoSum R (a * two e) (b * two e) = some (r (a + b) * two e, (a + b - r (a + b) : Int) * two e) := by
  have whole := n.fast_two_sum fa fb ord (by omega)
  have range := n.sum_range la lb room
  simp only at whole range
  obtain ⟨r1, r2, _, _, r5, _⟩ := range
  simp only [fastTwoSum, Option.bind_eq_bind, cast_add]
  rw [go _ (by omega) (by omega)]
  simp only [Option.bind_some, cast_sub]
  rw [go _ (by omega) (by omega)]
  simp only [Option.bind_some, cast_sub]
  rw [go _ (by omega) (by omega), whole]
  rfl

theorem sum_is {a b : Int} (fa : F a) (fb : F b) (l : -top ≤ a + b) (u : a + b ≤ top) :
    Sum (a * two least) (b * two least) (r (a + b) * two least) ((a + b - r (a + b) : Int) * two least) := by
  obtain ⟨t, t1, t2, t3, t4⟩ := n.below l u
  have o1 := n.off_left l u fb
  have o2 := n.off_right l u fa
  simp only [far] at t2 t3 t4 o1 o2
  refine ⟨?_, fl_whole.mpr ⟨_, n.float _ l u, rfl⟩,
    fl_whole.mpr ⟨_, n.rest l u fa fb, rfl⟩, abs_int_le.mpr (by omega), abs_int_le.mpr (by omega), ?_, ?_, ?_⟩
  · rw [cast_add, cast_add]; congr 2; omega
  · rw [abs_int, abs_int, ← Rat.mul_assoc, ← Rat.intCast_mul]
    exact Rat.mul_le_mul_of_nonneg_right (Rat.intCast_le_intCast.mpr (by omega)) (Rat.le_of_lt (two_pos _))
  · refine ⟨least + t, by omega, Mul.of_int t1, ?_⟩
    rw [abs_int, Int.add_comm least, two_add, two_nat]
    exact Rat.mul_lt_mul_of_pos_right (Rat.intCast_lt_intCast.mpr (show ((a + b - r (a + b)).natAbs : Int) < 2 ^ t by omega)) (two_pos _)
  · intro s ma mb
    by_cases c : least ≤ s
    · obtain ⟨k, rfl⟩ : ∃ k : Nat, s = least + k := ⟨(s - least).toNat, by omega⟩
      have d := Int.dvd_add ma.to_int mb.to_int
      have d2 := n.keeps l u d
      exact ⟨Mul.of_int d2, Mul.of_int (Int.dvd_sub d d2)⟩
    · exact ⟨Mul.mono (by omega) ⟨_, rfl⟩, Mul.mono (by omega) ⟨_, rfl⟩⟩
end

/-- **`two_sum` loses nothing**, for any two floats up to `2 ^ 1000`, also the smallest ones, and nothing overflows on the way.
What is left over is a float below the last bit of the sum -/
theorem two_sum {R : Rat → Option Rat} (h : Rounding R) {a b : Rat} (ha : Fl a) (hb : Fl b)
    (la : In (two 1000) a) (lb : In (two 1000) b) :
    ∃ x y, twoSum R a b = some (x, y) ∧ R (a + b) = some x ∧ Sum a b x y := by
  obtain ⟨A, fa, rfl⟩ := fl_whole.mp ha
  obtain ⟨B, fb, rfl⟩ := fl_whole.mp hb
  obtain ⟨r, n, go⟩ := h.turns (e := least) (Int.le_refl _) (by decide)
  obtain ⟨K, hK⟩ : ∃ K : Nat, K = (1000 - least).toNat := ⟨_, rfl⟩
  have TK : (1023 - least).toNat = K + 23 := by simp only [least] at *; omega
  have room : 100 * (2 : Int) ^ K ≤ 2 ^ (1023 - least).toNat := by
    rw [TK, Int.pow_add]; have := pow_pos K; omega
  generalize (2 : Int) ^ (1023 - least).toNat = top at *
  have e1000 : (1000 : Int) = least + K := by simp only [least] at *; omega
  rw [e1000] at la lb
  have la := int_of_in la
  have lb := int_of_in lb
  refine ⟨_, _, run_sum n go fa fb la lb room, ?_, sum_is n fa fb (by omega) (by omega)⟩
  rw [cast_add]; exact go _ (by omega) (by omega)

/-- **`Double::of` loses nothing when `|b| ≤ |a|`**, for any two floats up to `2 ^ 1000`, also the smallest ones -/
theorem fast_two_sum {R : Rat → Option Rat} (h : Rounding R) {a b : Rat} (ha : Fl a) (hb : Fl b)
    (ord : b.abs ≤ a.abs) (la : In (two 1000) a) (lb : In (two 1000) b) :
    ∃ x y, fastTwoSum R a b = some (x, y) ∧ R (a + b) = some x ∧ Sum a b x y := by
  obtain ⟨A, fa, rfl⟩ := fl_whole.mp ha
  obtain ⟨B, fb, rfl⟩ := fl_whole.mp hb
  obtain ⟨r, n, go⟩ := h.turns (e := least) (Int.le_refl _) (by decide)
  obtain ⟨K, hK⟩ : ∃ K : Nat, K = (1000 - least).toNat := ⟨_, rfl⟩
  have TK : (1023 - least).toNat = K + 23 := by simp only [least] at *; omega
  have room : 100 * (2 : Int) ^ K ≤ 2 ^ (1023 - least).toNat := by
    rw [TK, Int.pow_add]; have := pow_pos K; omega
  generalize (2 : Int) ^ (1023 - least).toNat = top at *
  have e1000 : (1000 : Int) = least + K := by simp only [least] at *; omega
  rw [e1000] at la lb
  have la := int_of_in la
  have lb := int_of_in lb
  have ord' : B.natAbs ≤ A.natAbs := abs_int_le.mp ord
  refine ⟨_, _, run_fast_sum n go fa fb ord' la lb room, ?_, sum_is n fa fb (by omega) (by omega)⟩
  rw [cast_add]; exact go _ (by omega) (by omega)

end Proofs.Float
