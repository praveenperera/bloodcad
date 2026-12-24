/-!
How a literal becomes a number: `Decimal::nearest` in `crates/units/src/text.rs` and `scaled` in `crates/units/src/unit.rs`

Digits and whole numbers are those of any size, and fractions are exact. The rounding itself is `nearest` below, any function of the
exact value. That the standard library rounds a text to the nearest `f64` is an assumption, and that `rounded` does so for a whole
number is proven by Kani on the code (`crates/units/src/unit/proofs.rs`)
-/

namespace Literal

/-- What digits say, with the last one first -/
def value : List Nat → Nat
  | [] => 0
  | d :: rest => d + 10 * value rest

/-- The loop `while carried > 0` -/
def left (carried : Nat) : List Nat :=
  if _h : carried = 0 then [] else carried % 10 :: left (carried / 10)
termination_by carried
decreasing_by omega

/-- The loop over the digits from the last one on, with what it carries -/
def product (times : Nat) : List Nat → Nat → List Nat
  | [], carried => left carried
  | d :: rest, carried => (carried + d * times) % 10 :: product times rest ((carried + d * times) / 10)

theorem value_left (carried : Nat) : value (left carried) = carried := by
  induction carried using Nat.strongRecOn with
  | ind n ih =>
    unfold left
    split
    · simp_all [value]
    · simp only [value]
      rw [ih (n / 10) (by omega)]
      omega

/-- **The digits that the loop writes are those of the exact product** -/
theorem value_product (times : Nat) (digits : List Nat) (carried : Nat) :
    value (product times digits carried) = value digits * times + carried := by
  induction digits generalizing carried with
  | nil => simp [product, value, value_left]
  | cons d rest ih =>
    simp only [product, value, ih, Nat.add_mul, Nat.mul_assoc]
    omega

theorem left_digits (carried : Nat) : ∀ d ∈ left carried, d < 10 := by
  induction carried using Nat.strongRecOn with
  | ind n ih =>
    unfold left
    split
    · simp
    · intro d hd
      rcases List.mem_cons.mp hd with rfl | hd
      · omega
      · exact ih (n / 10) (by omega) d hd

/-- Each of them is one digit, so the text is a number -/
theorem product_digits (times : Nat) (digits : List Nat) (carried : Nat) :
    ∀ d ∈ product times digits carried, d < 10 := by
  induction digits generalizing carried with
  | nil => exact left_digits carried
  | cons d rest ih =>
    intro e he
    rcases List.mem_cons.mp he with rfl | he
    · omega
    · exact ih _ e he

/-- What is carried never passes the size, which has 32 bits, so 64 bits hold every step -/
theorem carried_is_small (times d carried : Nat) (hd : d < 10) (hc : carried ≤ times) :
    carried + d * times ≤ 10 * times ∧ (carried + d * times) / 10 ≤ times := by
  have h : d * times ≤ 9 * times := Nat.mul_le_mul_right times (by omega)
  omega

/-- A decimal number as it is written. `behind` of its digits stand behind the point -/
structure Written where
  digits : List Nat
  behind : Nat
  exponent : Int

/-- The number that it says -/
def Written.count (w : Written) : Rat := value w.digits * (10 : Rat) ^ (w.exponent - w.behind)

/-- `Size::Decimal`: a whole number with its point moved to the left -/
structure Size where
  digits : Nat
  places : Nat

/-- How many stored units one of the unit is -/
def Size.stored (s : Size) : Rat := s.digits * (10 : Rat) ^ (-(s.places : Int))

/-- The text that the standard library reads: digits, and the exponent behind the `e` -/
def Written.text (w : Written) (s : Size) : List Nat × Int :=
  (product s.digits w.digits 0, w.exponent - w.behind - s.places)

def meaning (text : List Nat × Int) : Rat := value text.1 * (10 : Rat) ^ text.2

/-- **The text says exactly the count times the size of the unit** -/
theorem text_is_exact (w : Written) (s : Size) : meaning (w.text s) = w.count * s.stored := by
  have ten : (10 : Rat) ≠ 0 := by decide
  simp only [meaning, Written.text, value_product, Written.count, Size.stored, Nat.add_zero, Int.sub_eq_add_neg,
    Rat.zpow_add ten, Rat.natCast_mul]
  grind

/-- **A literal is rounded once: it has no step of error, for every unit with a decimal size** -/
theorem literal_is_nearest {Number : Type} (nearest : Rat → Number) (parse : List Nat × Int → Number)
    (once : ∀ text, parse text = nearest (meaning text)) (w : Written) (s : Size) :
    parse (w.text s) = nearest (w.count * s.stored) := by
  rw [once, text_is_exact]

/-- **The same size in two units is the same number**, as `3in` and `76.2mm` -/
theorem same_size_same_number {Number : Type} (nearest : Rat → Number) (parse : List Nat × Int → Number)
    (once : ∀ text, parse text = nearest (meaning text)) (w v : Written) (s t : Size)
    (same : w.count * s.stored = v.count * t.stored) : parse (w.text s) = parse (v.text t) := by
  rw [literal_is_nearest nearest parse once, literal_is_nearest nearest parse once, same]

example : (Written.mk [3] 0 0).count * (Size.mk 254 1).stored = (Written.mk [2, 6, 7] 1 0).count * (Size.mk 1 0).stored := by
  decide +kernel

/-! ## `scaled`, for a count that is an `f64` -/

/-- `product / down | u128::from(product % down != 0)` -/
def withRest (above down : Nat) : Nat := above / down ||| (if above % down = 0 then 0 else 1)

theorem withRest_eq (above down : Nat) :
    withRest above down = if above % down = 0 ∨ above / down % 2 = 1 then above / down else above / down + 1 := by
  have or_one (n : Nat) : n ||| 1 = if n % 2 = 1 then n else n + 1 := by
    apply Nat.eq_of_testBit_eq
    intro i
    cases i with
    | zero => split <;> simp [Nat.testBit_zero] <;> omega
    | succ i =>
      have : (if n % 2 = 1 then n else n + 1) / 2 = n / 2 := by split <;> omega
      simp [Nat.testBit_succ, this, Nat.or_div_two]
  unfold withRest
  by_cases h : above % down = 0 <;> simp [h, or_one]

/-- **One bit stands for all of the rest.** Cut to a multiple of `4 * quarter` below, the quotient with its bit is on the same side of
a half as the exact fraction `above / down`, and on the half just when that is. `quarter` is a power of two in the code, from 2^9 on -/
theorem rest_decides (above down quarter : Nat) (hd : 0 < down) (hq : 0 < quarter) :
    let whole := withRest above down
    let step := down * (4 * quarter)
    whole / (4 * quarter) = above / step ∧
    (2 * quarter < whole % (4 * quarter) ↔ step < 2 * (above % step)) ∧
    (whole % (4 * quarter) = 2 * quarter ↔ 2 * (above % step) = step) := by
  intro whole step
  have hstep : 0 < 4 * quarter := by omega
  have cut : above / step = above / down / (4 * quarter) := (Nat.div_div_eq_div_mul ..).symm
  have rest : above % step = above % down + down * (above / down % (4 * quarter)) := Nat.mod_mul
  have small : above % down < down := Nat.mod_lt _ hd
  have hw : whole = if above % down = 0 ∨ above / down % 2 = 1 then above / down else above / down + 1 := withRest_eq ..
  generalize above / down = q at *
  generalize above % down = r at *
  have hq4 := Nat.div_add_mod q (4 * quarter)
  have ht : q % (4 * quarter) < 4 * quarter := Nat.mod_lt _ hstep
  have parity : q % (4 * quarter) % 2 = q % 2 := Nat.mod_mod_of_dvd q ⟨2 * quarter, by omega⟩
  -- the bit never carries, as it is only set behind an even number
  have hdiv : whole / (4 * quarter) = q / (4 * quarter) ∧
      whole % (4 * quarter) = if r = 0 ∨ q % 2 = 1 then q % (4 * quarter) else q % (4 * quarter) + 1 := by
    rw [hw]
    split
    · exact ⟨rfl, rfl⟩
    · have fits : q % (4 * quarter) + 1 < 4 * quarter := by omega
      have split' : q + 1 = (q % (4 * quarter) + 1) + 4 * quarter * (q / (4 * quarter)) := by omega
      constructor
      · rw [split', Nat.add_mul_div_left _ _ hstep, Nat.div_eq_of_lt fits, Nat.zero_add]
      · rw [split', Nat.add_mul_mod_self_left, Nat.mod_eq_of_lt fits]
  rw [hdiv.1, hdiv.2, cut, rest]
  generalize q % (4 * quarter) = t at *
  have hs : step = 2 * (down * (2 * quarter)) := by simp only [step]; grind
  rw [hs]
  refine ⟨rfl, ?_⟩
  rcases Nat.lt_trichotomy t (2 * quarter) with h | h | h
  · have : down * (t + 1) ≤ down * (2 * quarter) := Nat.mul_le_mul_left down h
    rw [Nat.mul_add] at this
    split <;> omega
  · subst h
    split <;> omega
  · have : down * (2 * quarter + 1) ≤ down * t := Nat.mul_le_mul_left down h
    rw [Nat.mul_add] at this
    split <;> omega

end Literal
