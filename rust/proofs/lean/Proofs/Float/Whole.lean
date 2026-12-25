/-!
Rounding of whole numbers to 53 bits

A float is a whole number of up to 53 bits times a power of two. In units that are small enough, all floats of one
calculation are whole numbers, and so are their exact sums. This file proves what the sum and the product in `kernel/exact.rs`
need, for whole numbers. `Proofs/Float/Round.lean` takes it to the fractions that floats are

`Near r top` says all that is assumed about rounding: up to `top` it gives a float, and none is closer. A tie may go to
either side
-/

namespace Proofs.Whole

/-- `m` is a multiple of `2 ^ e` with up to 53 bits before that -/
def Grid (e : Nat) (m : Int) : Prop := (2 ^ e : Int) ∣ m ∧ -(2 ^ 53 * 2 ^ e : Int) ≤ m ∧ m ≤ 2 ^ 53 * 2 ^ e

/-- A whole number that 53 bits can hold -/
def F (m : Int) : Prop := ∃ e, Grid e m

/-- How far two numbers are apart -/
def far (a b : Int) : Int := (a - b).natAbs

theorem far_le {a b c : Int} : far a b ≤ c ↔ a - b ≤ c ∧ b - a ≤ c := by unfold far; omega

/-- Rounds every number up to `top` to a float that is nearest to it -/
structure Near (r : Int → Int) (top : Int) : Prop where
  float : ∀ x, -top ≤ x → x ≤ top → F (r x)
  nearest : ∀ x, -top ≤ x → x ≤ top → ∀ f, F f → far (r x) x ≤ far f x

theorem pow_pos (e : Nat) : (0 : Int) < 2 ^ e := Int.pow_pos (by decide)
theorem pow_succ (e : Nat) : (2 : Int) ^ (e + 1) = 2 * 2 ^ e := by rw [Int.pow_succ]; omega
theorem pow_dvd {d e : Nat} (h : d ≤ e) : (2 ^ d : Int) ∣ 2 ^ e := by
  obtain ⟨k, rfl⟩ := Nat.exists_eq_add_of_le h
  exact ⟨2 ^ k, by rw [Int.pow_add]⟩
theorem pow_le {d e : Nat} (h : d ≤ e) : (2 ^ d : Int) ≤ 2 ^ e := Int.le_of_dvd (pow_pos e) (pow_dvd h)

theorem F.neg {m : Int} (h : F m) : F (-m) := by
  obtain ⟨e, d, l, u⟩ := h
  exact ⟨e, (Int.dvd_neg).mpr d, by omega, by omega⟩
theorem F.zero : F 0 := ⟨0, by simp [Grid]⟩
theorem F.pow (e : Nat) : F (2 ^ e) := ⟨e, Int.dvd_refl _, by have := pow_pos e; omega, by have := pow_pos e; omega⟩
theorem F.small {m : Int} (l : -(2 ^ 53) ≤ m) (u : m ≤ 2 ^ 53) : F m := ⟨0, by simp, by omega, by omega⟩

/-- Rounding the other way around is as good -/
theorem Near.flip {r : Int → Int} {top : Int} (n : Near r top) : Near (fun x => -r (-x)) top where
  float x l u := (n.float (-x) (by omega) (by omega)).neg
  nearest x l u f hf := by
    have := n.nearest (-x) (by omega) (by omega) (-f) hf.neg
    simp only [far] at *; omega

section
variable {r : Int → Int} {top : Int} (n : Near r top)
include n

/-- A float stays as it is -/
theorem Near.exact {x : Int} (l : -top ≤ x) (u : x ≤ top) (h : F x) : r x = x := by
  have := n.nearest x l u x h
  simp only [far] at *; omega

/-- Rounding does not jump over a float -/
theorem Near.le {x f : Int} (l : -top ≤ x) (u : x ≤ top) (hf : F f) (h : x ≤ f) : r x ≤ f := by
  have := n.nearest x l u f hf
  simp only [far] at *; omega
theorem Near.ge {x f : Int} (l : -top ≤ x) (u : x ≤ top) (hf : F f) (h : f ≤ x) : f ≤ r x := by
  have := n.nearest x l u f hf
  simp only [far] at *; omega
end

/-- Every whole number has a multiple of `2 ^ e` within half of it -/
theorem close (e : Nat) (x : Int) : ∃ k, (2 ^ e : Int) ∣ k ∧ 2 * far k x ≤ 2 ^ e := by
  have p := pow_pos e
  have m := Int.emod_nonneg x (show (2 ^ e : Int) ≠ 0 by omega)
  have l := Int.emod_lt_of_pos x p
  have d := Int.mul_ediv_add_emod x (2 ^ e)
  generalize hq : x / (2 ^ e) = q at d
  generalize hs : x % (2 ^ e) = s at *
  by_cases h : 2 * s ≤ 2 ^ e
  · exact ⟨2 ^ e * q, Int.dvd_mul_right _ _, by simp only [far]; omega⟩
  · refine ⟨2 ^ e * q + 2 ^ e, Int.dvd_add (Int.dvd_mul_right _ _) (Int.dvd_refl _), by simp only [far]; omega⟩

/-- Multiples of `g` that are less than `g` apart are one -/
theorem step {g a b : Int} (ha : g ∣ a) (hb : g ∣ b) (h : a < b) : a + g ≤ b := by
  have := Int.le_of_dvd (show 0 < b - a by omega) (Int.dvd_sub hb ha)
  omega

/-- A float as large as `2 ^ 52` times `2 ^ e` is a multiple of `2 ^ e` -/
theorem F.multiple {f : Int} (h : F f) {e : Nat} (big : 2 ^ 52 * 2 ^ e ≤ f ∨ f ≤ -(2 ^ 52 * 2 ^ e)) : (2 ^ e : Int) ∣ f := by
  obtain ⟨d, dv, l, u⟩ := h
  by_cases c : e ≤ d
  · exact Int.dvd_trans (pow_dvd c) dv
  · obtain ⟨k, rfl⟩ : ∃ k, e = d + 1 + k := ⟨e - d - 1, by omega⟩
    have a := pow_succ d
    have b : (2 : Int) ^ (d + 1) ≤ 2 ^ (d + 1 + k) := pow_le (by omega)
    have t : (2 : Int) ^ (d + 1 + k) ∣ 2 ^ 52 * 2 ^ (d + 1 + k) := Int.dvd_mul_left _ _
    rcases big with g | g
    · rw [show f = 2 ^ 52 * 2 ^ (d + 1 + k) by omega]; exact t
    · rw [show f = -(2 ^ 52 * 2 ^ (d + 1 + k)) by omega]; exact Int.dvd_neg.mpr t

/-- A float that is a multiple of `2 ^ i` lies on a grid that is no finer -/
theorem F.coarse {f : Int} (h : F f) {i : Nat} (d : (2 ^ i : Int) ∣ f) : ∃ k, i ≤ k ∧ Grid k f := by
  obtain ⟨e, dv, l, u⟩ := h
  by_cases c : i ≤ e
  · exact ⟨e, c, dv, l, u⟩
  · have := pow_le (show e ≤ i by omega)
    exact ⟨i, Nat.le_refl _, d, by omega, by omega⟩

section
variable {r : Int → Int} {top : Int} (n : Near r top)
include n

/-- Rounding is off by at most half a step of the grid that the number lies in -/
theorem Near.half {x : Int} (l : -top ≤ x) (u : x ≤ top) {e : Nat} (a : -(2 ^ 53 * 2 ^ e) ≤ x) (b : x ≤ 2 ^ 53 * 2 ^ e) :
    2 * far (r x) x ≤ 2 ^ e := by
  obtain ⟨k, d, c⟩ := close e x
  have p := pow_pos e
  -- the multiple does not leave the grid, as its border is one too
  have t : (2 : Int) ^ e ∣ 2 ^ 53 * 2 ^ e := Int.dvd_mul_left _ _
  have k1 : k ≤ 2 ^ 53 * 2 ^ e := by
    apply Int.not_lt.mp; intro h; have := step t d h; simp only [far] at c; omega
  have k2 : -(2 ^ 53 * 2 ^ e) ≤ k := by
    apply Int.not_lt.mp; intro h; have := step d (Int.dvd_neg.mpr t) h; simp only [far] at c; omega
  have := n.nearest x l u k ⟨e, d, k2, k1⟩
  omega

/-- What all of a sum is a multiple of, the rounded sum is too -/
theorem Near.keeps {x : Int} (l : -top ≤ x) (u : x ≤ top) {e : Nat} (d : (2 ^ e : Int) ∣ x) : (2 ^ e : Int) ∣ r x := by
  have p := pow_pos e
  have t : (2 : Int) ^ e ∣ 2 ^ 53 * 2 ^ e := Int.dvd_mul_left _ _
  have g : F (2 ^ 53 * 2 ^ e) := ⟨e, t, by omega, by omega⟩
  by_cases a : 2 ^ 53 * 2 ^ e ≤ x
  · exact (n.float x l u).multiple (Or.inl (by have := n.ge l u g a; omega))
  · by_cases b : x ≤ -(2 ^ 53 * 2 ^ e)
    · exact (n.float x l u).multiple (Or.inr (by have := n.le l u g.neg b; omega))
    · rw [n.exact l u ⟨e, d, by omega, by omega⟩]; exact d

/-- A sum of two floats is off by no more than either of them -/
theorem Near.off_left {a b : Int} (l : -top ≤ a + b) (u : a + b ≤ top) (hb : F b) : far (r (a + b)) (a + b) ≤ a.natAbs := by
  have := n.nearest _ l u b hb
  simp only [far] at *; omega
theorem Near.off_right {a b : Int} (l : -top ≤ a + b) (u : a + b ≤ top) (ha : F a) : far (r (a + b)) (a + b) ≤ b.natAbs := by
  have := n.nearest _ l u a ha
  simp only [far] at *; omega

/-- What rounding a sum leaves over is a float -/
theorem Near.rest {a b : Int} (l : -top ≤ a + b) (u : a + b ≤ top) (ha : F a) (hb : F b) : F (a + b - r (a + b)) := by
  obtain ⟨i, da, la, ua⟩ := ha
  obtain ⟨j, db, lb, ub⟩ := hb
  have oa := n.off_left l u ⟨j, db, lb, ub⟩
  have ob := n.off_right l u ⟨i, da, la, ua⟩
  simp only [far] at oa ob
  rcases Nat.le_total i j with h | h
  · have d := Int.dvd_add da (Int.dvd_trans (pow_dvd h) db)
    exact ⟨i, Int.dvd_sub d (n.keeps l u d), by omega, by omega⟩
  · have d := Int.dvd_add (Int.dvd_trans (pow_dvd h) da) db
    exact ⟨j, Int.dvd_sub d (n.keeps l u d), by omega, by omega⟩

end

/-- Every float has a grid that it does not touch the border of -/
theorem F.strict {f : Int} (h : F f) : ∃ e, Grid e f ∧ -(2 ^ 53 * 2 ^ e) < f ∧ f < 2 ^ 53 * 2 ^ e := by
  obtain ⟨e, d, l, u⟩ := h
  have p := pow_pos e
  have s := pow_succ e
  by_cases c : -(2 ^ 53 * 2 ^ e) < f ∧ f < 2 ^ 53 * 2 ^ e
  · exact ⟨e, ⟨d, l, u⟩, c⟩
  · refine ⟨e + 1, ⟨?_, by omega, by omega⟩, by omega, by omega⟩
    have t : (2 : Int) ^ (e + 1) ∣ 2 ^ 53 * 2 ^ e := ⟨2 ^ 52, by omega⟩
    by_cases k : f = 2 ^ 53 * 2 ^ e
    · rw [k]; exact t
    · rw [show f = -(2 ^ 53 * 2 ^ e) by omega]; exact Int.dvd_neg.mpr t

section
variable {r : Int → Int} {top : Int} (n : Near r top)
include n

/-- The rounded sum less its coarser part is a float -/
theorem Near.less {a b : Int} (l : -top ≤ a + b) (u : a + b ≤ top) {i j : Nat} (ha : Grid i a) (hb : Grid j b) (h : j ≤ i)
    (sb : -(2 ^ 53 * 2 ^ j) < b ∧ b < 2 ^ 53 * 2 ^ j) : F (r (a + b) - a) := by
  have fa : F a := ⟨i, ha⟩
  have fb : F b := ⟨j, hb⟩
  have dja := Int.dvd_trans (pow_dvd h) ha.1
  have ob := n.off_right l u fa
  have p := pow_pos j
  have s := pow_succ j
  simp only [far] at ob
  have ds := Int.dvd_add dja hb.1
  by_cases c : -(2 ^ 53 * 2 ^ j) ≤ a + b ∧ a + b ≤ 2 ^ 53 * 2 ^ j
  · rw [n.exact l u ⟨j, ds, c.1, c.2⟩, show a + b - a = b by omega]; exact fb
  · have t : (2 : Int) ^ j ∣ 2 ^ 53 * 2 ^ j := Int.dvd_mul_left _ _
    have g : F (2 ^ 53 * 2 ^ j) := ⟨j, t, by omega, by omega⟩
    -- the sum is larger than the grid of `b`, so its float lies on a coarser one
    have dx : (2 : Int) ^ (j + 1) ∣ r (a + b) := by
      by_cases k : 2 ^ 53 * 2 ^ j ≤ a + b
      · exact (n.float _ l u).multiple (Or.inl (by have := n.ge l u g k; omega))
      · exact (n.float _ l u).multiple (Or.inr (by have := n.le l u g.neg (by omega); omega))
    rcases Nat.lt_or_eq_of_le h with k | k
    · exact ⟨j + 1, Int.dvd_sub dx (Int.dvd_trans (pow_dvd k) ha.1), by omega, by omega⟩
    · subst k
      have half := n.half l u (e := j + 1) (by have := ha.2; omega) (by have := ha.2; omega)
      simp only [far] at half
      have b1 := step hb.1 t sb.2
      have b2 := step (Int.dvd_neg.mpr t) hb.1 sb.1
      exact ⟨j, Int.dvd_sub (Int.dvd_trans (pow_dvd (by omega)) dx) dja, by omega, by omega⟩

/-- `two_sum` gives the rounded sum and just what rounding left over: no step of the algorithm rounds the leftover -/
theorem Near.two_sum {a b : Int} (ha : F a) (hb : F b) (room : 8 * ((a.natAbs : Int) + b.natAbs) ≤ top) :
    let x := r (a + b)
    let v := r (x - a)
    r (r (a - r (x - v)) + r (b - v)) = a + b - x := by
  intro x v
  have l : -top ≤ a + b := by omega
  have u : a + b ≤ top := by omega
  have rest := n.rest l u ha hb
  have oa := n.off_left l u hb
  have ob := n.off_right l u ha
  simp only [far] at oa ob
  have hx : r (a + b) = x := rfl
  have hv : r (x - a) = v := rfl
  rw [hx] at rest oa ob
  have fx : F x := n.float _ l u
  -- it is enough that these three are floats
  have enough (f1 : F (x - v)) (f2 : F (a - (x - v))) (f3 : F (b - v)) (o : (x - a - v).natAbs ≤ (b.natAbs : Int)) :
      r (r (a - r (x - v)) + r (b - v)) = a + b - x := by
    have e : a - (x - v) + (b - v) = a + b - x := by omega
    rw [n.exact (by omega) (by omega) f1, n.exact (by omega) (by omega) f2, n.exact (by omega) (by omega) f3, e]
    exact n.exact (by omega) (by omega) rest
  obtain ⟨i, ga, sa⟩ := ha.strict
  obtain ⟨j, gb, sb⟩ := hb.strict
  have pi := pow_pos i
  -- where `b` lies on a grid that is no coarser, nothing after the first sum rounds
  have fine {j : Nat} (gb : Grid j b) (sb : -(2 ^ 53 * 2 ^ j) < b ∧ b < 2 ^ 53 * 2 ^ j) (h : j ≤ i) :
      r (r (a - r (x - v)) + r (b - v)) = a + b - x := by
    have f := n.less l u ga gb h sb
    rw [hx] at f
    have e : v = x - a := by rw [← hv]; exact n.exact (by omega) (by omega) f
    apply enough <;> rw [e]
    · rw [show x - (x - a) = a by omega]; exact ha
    · rw [show a - (x - (x - a)) = 0 by omega]; exact F.zero
    · rw [show b - (x - a) = a + b - x by omega]; exact rest
    · omega
  by_cases h : j ≤ i
  · exact fine gb sb h
  have dib := Int.dvd_trans (pow_dvd (show i ≤ j by omega)) gb.1
  by_cases k : -(2 ^ 53 * 2 ^ i) < b ∧ b < 2 ^ 53 * 2 ^ i
  · exact fine ⟨dib, by omega, by omega⟩ k (Nat.le_refl i)
  -- now `b` is larger than the whole grid of `a`
  have dx : (2 : Int) ^ i ∣ x := n.keeps l u (Int.dvd_add ga.1 dib)
  obtain ⟨m, him, gm⟩ := fx.coarse dx
  have lv : -top ≤ x - a := by omega
  have uv : x - a ≤ top := by omega
  have f1 : F (v - x) := by
    have := n.less (a := x) (b := -a) (by omega) (by omega) gm ⟨Int.dvd_neg.mpr ga.1, by omega, by omega⟩ him (by omega)
    rw [show x + -a = x - a by omega, hv] at this; exact this
  have f2 : F (x - a - v) := by
    have := n.rest (a := x) (b := -a) (by omega) (by omega) fx ha.neg
    rw [show x + -a = x - a by omega, hv] at this; exact this
  have off : ((x - a - v).natAbs : Int) ≤ (a + b - x).natAbs := by
    have := n.nearest _ lv uv b hb
    rw [hv] at this; simp only [far] at this; omega
  have f3 : F (b - v) := by
    by_cases c : -(2 ^ 53 * 2 ^ i) ≤ x - a ∧ x - a ≤ 2 ^ 53 * 2 ^ i
    · have e : v = x - a := by
        rw [← hv]; exact n.exact lv uv ⟨i, Int.dvd_sub dx ga.1, c.1, c.2⟩
      rw [e, show b - (x - a) = a + b - x by omega]; exact rest
    · have p := pow_succ i
      have g : F (2 ^ 53 * 2 ^ i) := ⟨i, Int.dvd_mul_left _ _, by omega, by omega⟩
      have dv : (2 : Int) ^ (i + 1) ∣ v := by
        by_cases k : 2 ^ 53 * 2 ^ i ≤ x - a
        · exact (n.float _ lv uv).multiple (Or.inl (by have := n.ge lv uv g k; omega))
        · exact (n.float _ lv uv).multiple (Or.inr (by have := n.le lv uv g.neg (by omega); omega))
      exact ⟨i + 1, Int.dvd_sub (Int.dvd_trans (pow_dvd (by omega)) gb.1) dv, by omega, by omega⟩
  refine enough ?_ ?_ f3 (by omega)
  · rw [show x - v = -(v - x) by omega]; exact f1.neg
  · rw [show a - (x - v) = -(x - a - v) by omega]; exact f2.neg

/-- `Double::of` (Dekker's fast two-sum) gives the rounded sum and just what rounding left over when `|b| ≤ |a|` -/
theorem Near.fast_two_sum {a b : Int} (ha : F a) (hb : F b) (ord : b.natAbs ≤ a.natAbs)
    (room : 8 * ((a.natAbs : Int) + b.natAbs) ≤ top) :
    let x := r (a + b)
    r (b - r (x - a)) = a + b - x := by
  intro x
  have l : -top ≤ a + b := by omega
  have u : a + b ≤ top := by omega
  have rest := n.rest l u ha hb
  have ob := n.off_right l u ha
  simp only [far] at ob
  obtain ⟨i, ga, sa⟩ := ha.strict
  obtain ⟨j, gb, sb⟩ := hb.strict
  have f : F (x - a) := by
    by_cases h : j ≤ i
    · exact n.less l u ga gb h sb
    · have dib := Int.dvd_trans (pow_dvd (show i ≤ j by omega)) gb.1
      exact n.less l u ga ⟨dib, by omega, by omega⟩ (Nat.le_refl i) (by omega)
  have e : r (x - a) = x - a := n.exact (by omega) (by omega) f
  rw [e, show b - (x - a) = a + b - x by omega]
  exact n.exact (by omega) (by omega) rest

end
/-- Finds the grid that a number just fits into -/
theorem fits (x : Int) (pos : 0 ≤ x) : ∀ k : Nat, x ≤ 2 ^ 53 * 2 ^ k →
    x ≤ 2 ^ 53 ∨ ∃ g, 2 ^ 53 * 2 ^ g < x ∧ x ≤ 2 ^ 53 * 2 ^ (g + 1)
  | 0, h => Or.inl (by simpa using h)
  | k + 1, h => by
    by_cases c : x ≤ 2 ^ 53 * 2 ^ k
    · exact fits x pos k c
    · exact Or.inr ⟨k, by omega, h⟩

theorem fits_all (x : Int) : (x.natAbs : Int) ≤ 2 ^ 53 ∨
    ∃ g, 2 ^ 53 * 2 ^ g < (x.natAbs : Int) ∧ (x.natAbs : Int) ≤ 2 ^ 53 * 2 ^ (g + 1) := by
  apply fits _ (by omega) x.natAbs
  have : x.natAbs < 2 ^ x.natAbs := Nat.lt_two_pow_self
  have : (x.natAbs : Int) < 2 ^ x.natAbs := by exact_mod_cast this
  omega

section
variable {r : Int → Int} {top : Int} (n : Near r top)
include n

/-- What rounding leaves over lies below the last bit of what it gives, and is at most `2 ^ -53` of it -/
theorem Near.below {x : Int} (l : -top ≤ x) (u : x ≤ top) :
    ∃ t : Nat, (2 ^ t : Int) ∣ r x ∧ 2 * far (r x) x ≤ 2 ^ t ∧ 2 ^ 53 * far (r x) x ≤ ((r x).natAbs : Int)
      ∧ far (r x) x < 2 ^ t := by
  rcases fits_all x with h | ⟨g, h1, h2⟩
  · have e := n.exact l u (F.small (by omega) (by omega))
    refine ⟨0, ⟨r x, by omega⟩, ?_, ?_, ?_⟩ <;> rw [e] <;> simp only [far] <;> omega
  · have p := pow_pos g
    have s := pow_succ g
    have half := n.half l u (e := g + 1) (by omega) (by omega)
    have edge : F (2 ^ 53 * 2 ^ g) := ⟨g, Int.dvd_mul_left _ _, by omega, by omega⟩
    have big : 2 ^ 52 * 2 ^ (g + 1) ≤ r x ∨ r x ≤ -(2 ^ 52 * 2 ^ (g + 1)) := by
      by_cases c : 0 ≤ x
      · left; have := n.ge l u edge (by omega); omega
      · right; have := n.le l u edge.neg (by omega); omega
    refine ⟨g + 1, (n.float x l u).multiple big, half, ?_, ?_⟩ <;> simp only [far] at * <;> omega
end

theorem F.times {f : Int} (h : F f) (k : Nat) : F (f * 2 ^ k) := by
  obtain ⟨e, d, l, u⟩ := h
  have p := pow_pos k
  refine ⟨e + k, by rw [Int.pow_add]; exact Int.mul_dvd_mul d (Int.dvd_refl _), ?_, ?_⟩
  · rw [Int.pow_add, ← Int.mul_assoc, ← Int.neg_mul]; exact Int.mul_le_mul_of_nonneg_right l (by omega)
  · rw [Int.pow_add, ← Int.mul_assoc]; exact Int.mul_le_mul_of_nonneg_right u (by omega)

theorem F.part {f : Int} {k : Nat} (h : F (f * 2 ^ k)) : F f := by
  have p := pow_pos k
  obtain ⟨m, hm, d, l, u⟩ := h.coarse (Int.dvd_mul_left _ _)
  obtain ⟨j, rfl⟩ := Nat.exists_eq_add_of_le' hm
  rw [Int.pow_add] at *
  refine ⟨j, Int.dvd_of_mul_dvd_mul_right (by omega) d, ?_, ?_⟩
  · rw [← Int.mul_assoc, ← Int.neg_mul] at l; exact Int.le_of_mul_le_mul_right l p
  · rw [← Int.mul_assoc] at u; exact Int.le_of_mul_le_mul_right u p

/-- Rounding in a larger unit is rounding too -/
theorem Near.scaled {r : Int → Int} {top : Int} (n : Near r top) (k : Nat) {t : Int} (ht : t * 2 ^ k ≤ top) :
    Near (fun x => r (x * 2 ^ k) / 2 ^ k) t ∧ ∀ x, -t ≤ x → x ≤ t → r (x * 2 ^ k) = r (x * 2 ^ k) / 2 ^ k * 2 ^ k := by
  have p := pow_pos k
  have range {x : Int} (l : -t ≤ x) (u : x ≤ t) : -top ≤ x * 2 ^ k ∧ x * 2 ^ k ≤ top := by
    have a := Int.mul_le_mul_of_nonneg_right l (show (0 : Int) ≤ 2 ^ k by omega)
    have b := Int.mul_le_mul_of_nonneg_right u (show (0 : Int) ≤ 2 ^ k by omega)
    rw [Int.neg_mul] at a
    omega
  have whole (x : Int) (l : -t ≤ x) (u : x ≤ t) : r (x * 2 ^ k) = r (x * 2 ^ k) / 2 ^ k * 2 ^ k :=
    (Int.ediv_mul_cancel (n.keeps (range l u).1 (range l u).2 (Int.dvd_mul_left _ _))).symm
  refine ⟨⟨fun x l u => ?_, fun x l u f hf => ?_⟩, whole⟩
  · apply F.part (k := k); rw [← whole x l u]; exact n.float _ (range l u).1 (range l u).2
  · have := n.nearest _ (range l u).1 (range l u).2 _ (hf.times k)
    rw [whole x l u] at this
    simp only [far, ← Int.sub_mul, Int.natAbs_mul, Int.natCast_mul] at *
    exact Int.le_of_mul_le_mul_right this (by omega)

end Proofs.Whole
