import Proofs.Float.Exact

/-!
Rounding to the nearest float, and to the even one when two are as near

This is what a processor does, and it runs, so examples can be worked out with it. It also shows that `Rounding`, on which all proofs
about floats rest, does not ask for the impossible
-/

namespace Proofs.Float

/-- The nearest whole number, or the even one of two -/
def whole (q : Rat) : Int :=
  let f := q.floor
  if q - f < 1 / 2 then f else if 1 / 2 < q - f then f + 1 else if f % 2 = 0 then f else f + 1

/-- The first `e` from here on for which 53 bits are enough -/
def reach (a : Rat) (e : Int) : Nat → Int
  | 0 => e
  | n + 1 => if a ≤ 2 ^ 53 * two e then e else reach a (e + 1) n

/-- Where to start looking. Any place that is not too high would do, and a good guess saves time -/
def start (a : Rat) : Int :=
  let guess := (a.num.natAbs.log2 : Int) - a.den.log2 - 54
  if least ≤ guess ∧ 2 ^ 52 * two guess ≤ a then guess else least

def even (x : Rat) : Option Rat :=
  if x.abs ≤ two 1023 then
    let e := reach x.abs (start x.abs) 2100
    some (whole (x * two (-e)) * two e)
  else none

theorem whole_near (q : Rat) (m : Int) : ((whole q : Rat) - q).abs ≤ ((m : Rat) - q).abs := by
  have a := Rat.floor_le q
  have b := Rat.lt_floor_add_one q
  have c : (m : Rat) ≤ q.floor ∨ (q.floor : Rat) + 1 ≤ m := by
    rcases (show m ≤ q.floor ∨ q.floor + 1 ≤ m by omega) with h | h
    · exact Or.inl (Rat.intCast_le_intCast.mpr h)
    · have := Rat.intCast_le_intCast.mpr h; rw [Rat.intCast_add] at this; exact Or.inr this
  have d : ((q.floor + 1 : Int) : Rat) = q.floor + 1 := by rw [Rat.intCast_add]; rfl
  have e : ((whole q : Rat) = q.floor ∧ q - q.floor ≤ 1 / 2) ∨ ((whole q : Rat) = q.floor + 1 ∧ 1 / 2 ≤ q - q.floor) := by
    simp only [whole]
    split
    · exact Or.inl ⟨rfl, by grind⟩
    · split
      · exact Or.inr ⟨d, by grind⟩
      · split
        · exact Or.inl ⟨rfl, by grind⟩
        · exact Or.inr ⟨d, by grind⟩
  generalize (whole q : Rat) = w at *
  rcases abs_cases (w - q) with ⟨_, f⟩ | ⟨_, f⟩ <;> rcases abs_cases (m - q) with ⟨_, g⟩ | ⟨_, g⟩ <;> rw [f, g] <;> grind

theorem two_succ (e : Int) : two (e + 1) = 2 * two e := by rw [Int.add_comm, two_add, show two 1 = 2 by decide +kernel]

theorem reach_is (a : Rat) : ∀ (n : Nat) (e : Int), a ≤ 2 ^ 53 * two (e + n) →
    e ≤ reach a e n ∧ a ≤ 2 ^ 53 * two (reach a e n) ∧ (reach a e n = e ∨ 2 ^ 52 * two (reach a e n) ≤ a)
  | 0, e, h => ⟨Int.le_refl _, by simpa [reach] using h, Or.inl rfl⟩
  | n + 1, e, h => by
    simp only [reach]
    split
    · rename_i c; exact ⟨Int.le_refl _, c, Or.inl rfl⟩
    · rename_i c
      obtain ⟨p, q, r⟩ := reach_is a n (e + 1) (by rw [show e + 1 + (n : Int) = e + ((n + 1 : Nat) : Int) by omega]; exact h)
      refine ⟨by omega, q, Or.inr ?_⟩
      rcases r with r | r
      · rw [r, two_succ]; grind
      · exact r

theorem start_is (a : Rat) : least ≤ start a ∧ (start a = least ∨ 2 ^ 52 * two (start a) ≤ a) := by
  simp only [start]; split
  · rename_i h; exact ⟨h.1, Or.inr h.2⟩
  · exact ⟨Int.le_refl _, Or.inl rfl⟩

/-- **There is a rounding as the proofs assume it**, and the one of processors is one -/
theorem even_rounds : Rounding even := by
  intro x hx
  have hx := abs_le.mpr hx
  obtain ⟨s0, s1⟩ := start_is x.abs
  have far : x.abs ≤ 2 ^ 53 * two (start x.abs + (2100 : Nat)) := by
    have := two_le (show 1023 ≤ start x.abs + (2100 : Nat) by simp only [least] at s0; omega)
    have := two_pos (start x.abs + (2100 : Nat)); grind
  obtain ⟨e0, e1, e2⟩ := reach_is x.abs 2100 (start x.abs) far
  have ev : even x = some (whole (x * two (-reach x.abs (start x.abs) 2100)) * two (reach x.abs (start x.abs) 2100)) := by
    simp only [even]; rw [ite_eq_left hx]
  generalize reach x.abs (start x.abs) 2100 = e at *
  have e2 : e = least ∨ 2 ^ 52 * two e ≤ x.abs := by
    rcases e2 with rfl | e2
    · exact s1
    · exact Or.inr e2
  have t := two_pos e
  have inv : two (-e) * two e = 1 := by rw [← two_add, Int.add_left_neg]; decide +kernel
  have back : x * two (-e) * two e = x := by rw [Rat.mul_assoc, inv, Rat.mul_one]
  generalize hq : x * two (-e) = q at *
  have scale (m : Int) : ((m : Rat) * two e - x).abs = ((m : Rat) - q).abs * two e := by
    rw [← back, show (m : Rat) * two e - q * two e = (m - q) * two e by grind, abs_mul, Rat.abs_of_nonneg (Rat.le_of_lt t)]
  have near (m : Int) : ((whole q : Rat) * two e - x).abs ≤ ((m : Rat) * two e - x).abs := by
    rw [scale, scale]; exact Rat.mul_le_mul_of_nonneg_right (whole_near q m) (Rat.le_of_lt t)
  have p53 : ((2 ^ 53 : Int) : Rat) = 2 ^ 53 := by decide +kernel
  have p52 : ((2 ^ 52 : Int) : Rat) = 2 ^ 52 := by decide +kernel
  have m52 : ((-(2 ^ 52) : Int) : Rat) = -2 ^ 52 := by decide +kernel
  have size : -(2 ^ 53) ≤ whole q ∧ whole q ≤ 2 ^ 53 := by
    have lim : -(2 ^ 53 : Rat) ≤ q ∧ q ≤ 2 ^ 53 := by
      have := abs_le.mp e1
      rw [← back] at this
      exact ⟨Rat.le_of_mul_le_mul_right (by grind) t, Rat.le_of_mul_le_mul_right this.2 t⟩
    have n53 : ((-(2 ^ 53) : Int) : Rat) = -2 ^ 53 := by decide +kernel
    have a := abs_le.mp (whole_near q (2 ^ 53))
    have b := abs_le.mp (whole_near q (-(2 ^ 53)))
    rw [Rat.abs_of_nonneg (by grind)] at a
    rw [Rat.abs_of_nonpos (by grind)] at b
    exact ⟨Rat.intCast_le_intCast.mp (by grind), Rat.intCast_le_intCast.mp (by grind)⟩
  refine ⟨_, ev, ⟨whole q, e, by simp only [least] at s0; omega, size.1, size.2, rfl⟩, fun f hf => ?_⟩
  by_cases c : Mul e f
  · obtain ⟨m, rfl⟩ := c; exact near m
  · -- a finer float is smaller than all that need this step, so one of these is nearer
    have fine : f.abs ≤ 2 ^ 52 * two e := by
      obtain ⟨m, d, d0, l, u, rfl⟩ := hf
      have de : d < e := Int.not_le.mp fun h => c (Mul.mono h ⟨m, rfl⟩)
      rw [abs_int]
      have := Rat.mul_le_mul_of_nonneg_right (Rat.intCast_le_intCast.mpr (show (m.natAbs : Int) ≤ 2 ^ 53 by omega)) (Rat.le_of_lt (two_pos d))
      rw [p53] at this
      have := two_le (show d + 1 ≤ e by omega)
      rw [two_succ] at this; grind
    have big : 2 ^ 52 * two e ≤ x.abs := by
      rcases e2 with rfl | e2
      · exact absurd (by obtain ⟨m, _, h⟩ := fl_whole.mp hf; exact ⟨m, h⟩) c
      · exact e2
    rcases abs_cases x with ⟨a, b⟩ | ⟨a, b⟩
    · have := near (2 ^ 52); rw [p52] at this
      have := abs_le.mp fine
      rw [Rat.abs_of_nonpos (x := 2 ^ 52 * two e - x) (by grind)] at *
      rw [Rat.abs_of_nonpos (x := f - x) (by grind)]; grind
    · have := near (-(2 ^ 52)); rw [m52] at this
      have := abs_le.mp fine
      rw [Rat.abs_of_nonneg (x := -2 ^ 52 * two e - x) (by grind)] at *
      rw [Rat.abs_of_nonneg (x := f - x) (by grind)]; grind

end Proofs.Float
