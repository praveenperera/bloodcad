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

/-- The loop `while digits.last() == Some(&b'0')`: zeros in front, which stand last here, say nothing -/
def trim : List Nat → List Nat
  | [] => []
  | d :: rest => if trim rest = [] then (if d = 0 then [] else [d]) else d :: trim rest

theorem value_trim (digits : List Nat) : value (trim digits) = value digits := by
  induction digits with
  | nil => rfl
  | cons d rest ih =>
    unfold trim
    split
    · rename_i h
      rw [h] at ih
      split <;> simp_all [value] <;> omega
    · simp [value, ih]

theorem trim_digits (digits : List Nat) : ∀ d ∈ trim digits, d ∈ digits := by
  induction digits with
  | nil => simp [trim]
  | cons d rest ih =>
    intro e he
    unfold trim at he
    split at he
    · split at he <;> simp_all
    · rcases List.mem_cons.mp he with rfl | he
      · simp
      · exact List.mem_cons_of_mem _ (ih e he)

/-- The first digit that is left is not 0 -/
theorem trim_counts (digits : List Nat) (some : trim digits ≠ []) :
    10 ^ ((trim digits).length - 1) ≤ value (trim digits) := by
  induction digits with
  | nil => simp [trim] at some
  | cons d rest ih =>
    unfold trim at some ⊢
    split
    · rename_i h
      simp only [h, ite_true] at some
      split <;> simp_all [value] <;> omega
    · rename_i h
      have ih := ih h
      have : (trim rest).length ≠ 0 := by simpa using h
      obtain ⟨n, hn⟩ : ∃ n, (trim rest).length = n + 1 := ⟨(trim rest).length - 1, by omega⟩
      simp only [List.length_cons, value, hn, Nat.add_sub_cancel, Nat.pow_succ] at ih ⊢
      omega

theorem value_is_below (digits : List Nat) (all : ∀ d ∈ digits, d < 10) : value digits < 10 ^ digits.length := by
  induction digits with
  | nil => simp [value]
  | cons d rest ih =>
    have hd := all d (by simp)
    have ih := ih fun e he => all e (by simp [he])
    simp only [value, List.length_cons, Nat.pow_succ]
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

/-- What the standard library reads: digits with the point behind the first one, and the power behind the `e` -/
structure Text where
  digits : List Nat
  power : Int

def Text.says (t : Text) : Rat := value t.digits * (10 : Rat) ^ (t.power - (t.digits.length - 1))

/-- The text before its power is cut -/
def Written.text (w : Written) (s : Size) : Text :=
  let digits := trim (product s.digits w.digits 0)
  ⟨digits, w.exponent - w.behind - s.places + (digits.length - 1)⟩

/-- `power.clamp(-FAR, FAR)` -/
def Text.cut (t : Text) (far : Nat) : Text := ⟨t.digits, max (-(far : Int)) (min t.power far)⟩

/-- **The text says exactly the count times the size of the unit** -/
theorem text_is_exact (w : Written) (s : Size) : (w.text s).says = w.count * s.stored := by
  have ten : (10 : Rat) ≠ 0 := by decide
  have power (x n : Int) : x + n - n = x := by omega
  simp only [Text.says, Written.text, power, value_trim, value_product, Written.count, Size.stored, Nat.add_zero,
    Int.sub_eq_add_neg, Rat.zpow_add ten, Rat.natCast_mul]
  grind

theorem ten_grows {a b : Int} (h : a ≤ b) : (10 : Rat) ^ a ≤ (10 : Rat) ^ b := by
  obtain ⟨k, rfl⟩ : ∃ k : Nat, b = a + k := ⟨(b - a).toNat, by omega⟩
  have one : (1 : Rat) ≤ (10 : Rat) ^ k := by
    have : (1 : Nat) ≤ 10 ^ k := Nat.one_le_pow _ _ (by decide)
    have := Rat.natCast_le_natCast.mpr this
    simpa [Rat.natCast_pow] using this
  have := Rat.mul_le_mul_of_nonneg_right one (Rat.zpow_nonneg (a := 10) (n := a) (by decide))
  rw [Rat.zpow_add (by decide), Rat.zpow_natCast]
  grind

/-- A text with a first digit that counts is at least its power of ten, and less than the next one -/
theorem says_between (t : Text) (counts : 10 ^ (t.digits.length - 1) ≤ value t.digits)
    (below : value t.digits < 10 ^ t.digits.length) (some : t.digits ≠ []) :
    (10 : Rat) ^ t.power ≤ t.says ∧ t.says < (10 : Rat) ^ (t.power + 1) := by
  have : t.digits.length ≠ 0 := by simpa using some
  obtain ⟨n, hn⟩ : ∃ n, t.digits.length = n + 1 := ⟨t.digits.length - 1, by omega⟩
  have ten : (10 : Rat) ≠ 0 := by decide
  have size : t.power - ((t.digits.length : Int) - 1) = t.power - n := by omega
  rw [hn, Nat.add_sub_cancel] at counts
  rw [hn] at below
  have counts := Rat.natCast_le_natCast.mpr counts
  have below := Rat.natCast_lt_natCast.mpr below
  rw [Rat.natCast_pow, ← Rat.zpow_natCast] at counts below
  have scale : (0 : Rat) < (10 : Rat) ^ (t.power - n) := Rat.zpow_pos (by decide)
  have low := Rat.mul_le_mul_of_nonneg_right counts (Rat.le_of_lt scale)
  have high := Rat.mul_lt_mul_of_pos_right below scale
  have ten' : ((10 : Nat) : Rat) = 10 := rfl
  rw [ten', ← Rat.zpow_add ten] at low high
  rw [show (n : Int) + (t.power - n) = t.power by omega] at low
  rw [show ((n + 1 : Nat) : Int) + (t.power - n) = t.power + 1 by omega] at high
  exact ⟨by rw [Text.says, size]; exact low, by rw [Text.says, size]; exact high⟩

/-- **A literal is rounded once: it has no step of error, for every unit with a decimal size.** `nearest` is the rounding, which takes all
numbers from `10^far` up for one, and all below `10^(1 - far)` for one. `parse` is the standard library, which only has to read powers up to
`far` -/
theorem literal_is_nearest {Number : Type} (far : Nat) (nearest : Rat → Number) (parse : Text → Number)
    (large : ∀ a b, (10 : Rat) ^ (far : Int) ≤ a → (10 : Rat) ^ (far : Int) ≤ b → nearest a = nearest b)
    (small : ∀ a b, 0 ≤ a → 0 ≤ b → a < (10 : Rat) ^ (1 - far : Int) → b < (10 : Rat) ^ (1 - far : Int) → nearest a = nearest b)
    (once : ∀ t : Text, -(far : Int) ≤ t.power → t.power ≤ far → parse t = nearest t.says)
    (w : Written) (s : Size) :
    parse ((w.text s).cut far) = nearest (w.count * s.stored) := by
  rw [once _ (by simp only [Text.cut]; omega) (by simp only [Text.cut]; omega), ← text_is_exact]
  by_cases none : (w.text s).digits = []
  · simp [Text.says, Text.cut, none, value]
  have counts := trim_counts _ none
  have below := value_is_below (w.text s).digits fun d hd =>
    product_digits s.digits w.digits 0 d (trim_digits _ d hd)
  have whole := says_between (w.text s) counts below none
  have cut := says_between ((w.text s).cut far) counts below none
  by_cases high : (far : Int) < (w.text s).power
  · have : ((w.text s).cut far).power = far := by simp only [Text.cut]; omega
    rw [this] at cut
    exact large _ _ cut.1 (Rat.le_trans (ten_grows (by omega)) whole.1)
  by_cases low : (w.text s).power < -(far : Int)
  · have same : ((w.text s).cut far).power = -(far : Int) := by simp only [Text.cut]; omega
    rw [same] at cut
    have pos (n : Int) : (0 : Rat) ≤ (10 : Rat) ^ n := Rat.zpow_nonneg (by decide)
    refine small _ _ (Rat.le_trans (pos _) cut.1) (Rat.le_trans (pos _) whole.1) ?_ ?_
    · have := cut.2
      rwa [show -(far : Int) + 1 = 1 - far by omega] at this
    · have := ten_grows (a := (w.text s).power + 1) (b := 1 - far) (by omega)
      grind
  · have : (w.text s).cut far = w.text s := by
      simp only [Text.cut]
      rw [show max (-(far : Int)) (min (w.text s).power far) = (w.text s).power by omega]
    rw [this]

/-- **The same size in two units is the same number**, as `3in` and `76.2mm`: both are the nearest one to the same size -/
theorem same_size_same_number (w v : Written) (s t : Size) (same : w.count * s.stored = v.count * t.stored) :
    (w.text s).says = (v.text t).says := by
  rw [text_is_exact, text_is_exact, same]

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
