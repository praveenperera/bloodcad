import Strength.Evidence

/-!
What stands behind a `±`

It can be how far the bars lie apart, or how sure their average is. The second is smaller by the square root of the number of bars, and
says nothing about the weakest one. Where a source does not say which it means, the worse reading counts
-/

namespace Strength

inductive Meaning where
  /-- A standard deviation of the bars, or the range that they lie in -/
  | ofBars
  /-- A standard error, or a confidence, of the average -/
  | ofMean
  | unsaid
deriving DecidableEq, Repr

/-- An average with a `±`, as a source gives it -/
structure Told where
  average : Rat
  plusMinus : Rat
  meaning : Meaning
  bars : Said Nat

/-- How many bars a standard asks for, where the source does not say it -/
def Told.count (t : Told) : Nat := match t.bars with
  | .said n => n
  | .unsaid => 5

/-- What counts of it. `root` stands for the square root of the number of bars, and may be rounded up -/
def Told.values (t : Told) (root : Rat) : Values :=
  if t.count < 3 then .average t.average else match t.meaning with
  | .ofBars => .spread t.average t.plusMinus
  | .ofMean => .average t.average
  | .unsaid => .spread t.average (t.plusMinus * root)

/-- **Fewer than three bars show no spread**, whatever stands behind the `±` -/
theorem few_bars_carry_nothing (t : Told) (root : Rat) (n : t.count < 3) : (t.values root).ends.careful = none := by
  simp [Told.values, n, Values.ends]

/-- **How sure an average is says nothing about the weakest bar** -/
theorem error_of_mean_carries_nothing (t : Told) (root : Rat) (m : t.meaning = .ofMean) : (t.values root).ends.careful = none := by
  unfold Told.values; rw [m]; split <;> rfl

theorem square_le {a b : Rat} (hb : 0 ≤ b) (h : a * a ≤ b * b) : a ≤ b := by
  apply Classical.byContradiction
  intro no
  have lt : b < a := by grind
  have : b * b ≤ b * a := Rat.mul_le_mul_of_nonneg_left (by grind) hb
  have : b * a < a * a := Rat.mul_lt_mul_of_pos_right lt (by grind)
  grind

/-- **What a source does not explain holds in both readings**: the careful end is three times the `±` below the average, and also three times
any spread of the bars that such an error of their average can stand for, which is one whose square is at most the number of bars
times that of the `±` -/
theorem unsaid_holds_in_both (t : Told) (root c : Rat) (m : t.meaning = .unsaid) (positive : 0 ≤ t.plusMinus)
    (enough : (t.count : Rat) ≤ root * root) (h : (t.values root).ends.careful = some c) :
    c ≤ t.average / (3 / 2) ∧ c ≤ t.average - 3 * t.plusMinus
      ∧ ∀ spread, spread * spread ≤ t.count * (t.plusMinus * t.plusMinus) → c ≤ t.average - 3 * spread := by
  unfold Told.values at h
  split at h
  · cases h
  · next three =>
    rw [m] at h
    obtain ⟨d, _, two, low⟩ := spread_careful _ _ c h
    have both : ∀ spread, spread * spread ≤ t.count * (t.plusMinus * t.plusMinus) → spread ≤ t.plusMinus * root := by
      intro s hs
      refine square_le d ?_
      have := Rat.mul_le_mul_of_nonneg_right enough (Rat.mul_nonneg positive positive)
      grind
    refine ⟨two, ?_, fun s hs => by have := both s hs; grind⟩
    have one : (1 : Rat) ≤ t.count := by
      have : 1 ≤ t.count := by omega
      exact_mod_cast this
    have := both t.plusMinus (by have := Rat.mul_le_mul_of_nonneg_right one (Rat.mul_nonneg positive positive); grind)
    grind

/-- **To leave the meaning open never helps**: the careful end is not above that of the same `±` when it is called a spread of the bars, nor
above that of the `±` times the root of the number of bars. Both of these exist where it does -/
theorem unsaid_is_never_above (t : Told) (root c : Rat) (m : t.meaning = .unsaid) (positive : 0 ≤ t.plusMinus)
    (enough : (t.count : Rat) ≤ root * root) (h : (t.values root).ends.careful = some c) :
    (∃ d, (({ t with meaning := .ofBars } : Told).values root).ends.careful = some d ∧ c ≤ d)
      ∧ ∃ d, (({ t with meaning := .ofBars, plusMinus := t.plusMinus * root } : Told).values root).ends.careful = some d ∧ c ≤ d := by
  obtain ⟨two, one, _⟩ := unsaid_holds_in_both t root c m positive enough h
  unfold Told.values at h ⊢
  have same : ∀ p, ({ t with meaning := .ofBars, plusMinus := p } : Told).count = t.count := fun _ => rfl
  split at h
  · cases h
  · next three =>
    rw [m] at h
    have pos := (spread_careful _ _ c h).2.1
    refine ⟨?_, c, ?_, Rat.le_refl⟩
    · refine ⟨min (t.average / (3 / 2)) (t.average - 3 * t.plusMinus), ?_, by grind⟩
      have : ¬ ({ t with meaning := .ofBars } : Told).count < 3 := three
      simp only [this, ite_false, Values.ends, positive, ite_true, Values.cap, Strength.positive]
      grind
    · have : ¬ ({ t with meaning := .ofBars, plusMinus := t.plusMinus * root } : Told).count < 3 := three
      simp only [this, ite_false]; exact h

/-- 45 ± 4 MPa. As a spread of the bars that leaves 30, and as an error of the average of five less than 18.2 -/
theorem readings_differ :
    let told (m : Meaning) (n : Said Nat) : Told := ⟨45, 4, m, n⟩
    let root : Rat := 2237 / 1000
    ((told .ofBars .unsaid).values root).ends.careful = some 30 ∧ ((told .unsaid .unsaid).values root).ends.careful = some (4539 / 250)
      ∧ ((told .unsaid (.said 2)).values root).ends.careful = none ∧ ((told .ofMean .unsaid).values root).ends.careful = none := by
  decide +kernel

end Strength
