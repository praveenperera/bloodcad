import Proofs.Float.Steps

/-! `two_product` of `kernel/exact.rs` for floats -/

namespace Proofs.Float
open Proofs.Whole

theorem two_lt {d e : Int} (h : two d ≤ two e) : d ≤ e := by
  apply Int.not_lt.mp
  intro k
  have a := two_le (show e + 1 ≤ d by omega)
  have b := two_pos e
  have : two 1 = 2 := by simp [two]
  rw [two_add, this] at a
  grind

/-- A float in units that go with it: up to 53 bits, and a unit that is no smaller than one that the float is a multiple of -/
theorem Fl.unit {a : Rat} (h : Fl a) {i : Int} (hi : least ≤ i) (i0 : i ≤ 300) (d : Mul i a) (l : In (two 300) a) :
    ∃ A e : Int, i ≤ e ∧ e ≤ 301 ∧ -(2 ^ 53) < A ∧ A < 2 ^ 53 ∧ a = A * two e := by
  obtain ⟨M, f, rfl⟩ := fl_whole.mp h
  by_cases z : M = 0
  · subst z; exact ⟨0, i, by omega, by omega, by omega, by omega, by grind⟩
  obtain ⟨k, rfl⟩ : ∃ k : Nat, i = least + k := ⟨(i - least).toNat, by omega⟩
  obtain ⟨m, hm, ⟨q, rfl⟩, l1, u1⟩ := f.coarse d.to_int
  have p := pow_pos m
  rw [Int.mul_comm (2 ^ m), ← Int.neg_mul] at l1
  rw [Int.mul_comm (2 ^ m)] at u1
  have l2 := Int.le_of_mul_le_mul_right l1 p
  have u2 := Int.le_of_mul_le_mul_right u1 p
  have e : ((2 ^ m * q : Int) : Rat) * two least = q * two (least + m) := by rw [two_add, two_nat, Rat.intCast_mul]; grind
  have q0 : (q : Rat) * two (least + m) ≠ 0 := by
    rw [← e]; intro h
    rcases Rat.mul_eq_zero.mp h with h | h
    · exact z (Rat.intCast_eq_zero_iff.mp h)
    · exact absurd h (Rat.ne_of_gt (two_pos _))
  have big : least + m ≤ 300 := by
    apply two_lt
    rw [e] at l
    exact Rat.le_trans (Mul.big ⟨q, rfl⟩ q0) (abs_le.mpr l)
  rw [e]
  by_cases c : -(2 ^ 53) < q ∧ q < 2 ^ 53
  · exact ⟨q, least + m, by omega, by omega, c.1, c.2, rfl⟩
  · have t1 : two 1 = 2 := by simp [two]
    rcases (show q = 2 ^ 53 ∨ q = -(2 ^ 53) by omega) with rfl | rfl
    · refine ⟨2 ^ 52, least + m + 1, by omega, by omega, by omega, by omega, ?_⟩
      rw [two_add _ 1, t1]; grind
    · refine ⟨-(2 ^ 52), least + m + 1, by omega, by omega, by omega, by omega, ?_⟩
      rw [two_add _ 1, t1]; grind

/-- What the rounding of one product is -/
structure Prod (a b x y : Rat) : Prop where
  exact : x + y = a * b
  high : Fl x
  low : Fl y
  low_in : y.abs ≤ (a * b).abs
  high_in : x.abs ≤ 2 * (a * b).abs

theorem F.fl {m : Int} (h : F m) {e : Int} (l : least ≤ e) : Fl (m * two e) := by
  refine fl_whole.mpr ⟨m * 2 ^ (e - least).toNat, h.times _, ?_⟩
  rw [two_shift l, Rat.intCast_mul]; grind

theorem run_halves {R : Rat → Option Rat} {e : Int} {r : Int → Int} {top : Int} (n : Near r top) (go : Turns R e r top)
    (room : 2 ^ 100 ≤ top) {a : Int} (l : -(2 ^ 53) < a) (u : a < 2 ^ 53) :
    ∃ h : Int, ∃ g : Nat, halves R (a * two e) = some (h * two e, r (a - h) * two e) ∧ h = r (r (split * a) - r (r (split * a) - a))
      ∧ Halves a h (r (a - h)) g := by
  obtain ⟨g, hg⟩ := n.halves (by omega) l u
  refine ⟨_, g, ?_, rfl, hg⟩
  have e1 : (134217729 : Rat) * (a * two e) = ((split * a : Int) : Rat) * two e := by
    rw [Rat.intCast_mul, ← Rat.mul_assoc]; rfl
  have b1 : -(2 ^ 81) ≤ split * a ∧ split * a ≤ 2 ^ 81 := by simp only [split]; omega
  simp only [halves, Option.bind_eq_bind, e1]
  rw [go _ (by omega) (by omega)]
  have c1 := n.double_in (x := split * a) (c := 2 ^ 81) (d := 2 ^ 82) b1.1 b1.2 (by omega) (by omega) (by omega)
  generalize r (split * a) = c at *
  simp only [Option.bind_some, cast_sub]
  rw [go _ (by omega) (by omega)]
  have c2 := n.double_in (x := c - a) (c := 2 ^ 83) (d := 2 ^ 84) (by omega) (by omega) (by omega) (by omega) (by omega)
  generalize r (c - a) = d at *
  simp only [Option.bind_some, cast_sub]
  rw [go _ (by omega) (by omega)]
  have c3 := n.double_in (x := c - d) (c := 2 ^ 85) (d := 2 ^ 86) (by omega) (by omega) (by omega) (by omega) (by omega)
  generalize r (c - d) = h at *
  simp only [Option.bind_some, cast_sub]
  rw [go _ (by omega) (by omega)]
  rfl

/-- The halves of a number have no more bits than it -/
theorem _root_.Proofs.Whole.Halves.sizes {a h l : Int} {g : Nat} (s : Halves a h l g) :
    (h.natAbs : Int) ≤ 2 ^ 53 ∧ (l.natAbs : Int) ≤ 2 ^ 53 := by
  have := pow_le s.small
  have := s.high_l; have := s.high_u; have := s.low_l; have := s.low_u
  omega

theorem run_product {R : Rat → Option Rat} {ea eb : Int} {ra rb r : Int → Int} {ta tb top : Int}
    (na : Near ra ta) (nb : Near rb tb) (n : Near r top)
    (goa : Turns R ea ra ta) (gob : Turns R eb rb tb) (go : Turns R (ea + eb) r top)
    (rooma : 2 ^ 100 ≤ ta) (roomb : 2 ^ 100 ≤ tb) (room : 2 ^ 120 ≤ top)
    {a b : Int} (la : -(2 ^ 53) < a) (ua : a < 2 ^ 53) (lb : -(2 ^ 53) < b) (ub : b < 2 ^ 53) :
    twoProduct R (a * two ea) (b * two eb)
      = some (r (a * b) * two (ea + eb), (a * b - r (a * b) : Int) * two (ea + eb)) ∧ F (a * b - r (a * b)) := by
  have whole := na.two_product nb n (by omega) (by omega) room la ua lb ub
  obtain ⟨ah, g, ha, ea', sa⟩ := run_halves na goa rooma la ua
  obtain ⟨bh, g', hb, eb', sb⟩ := run_halves nb gob roomb lb ub
  simp only at whole
  rw [← ea', ← eb'] at whole
  have za := sa.sizes
  have zb := sb.sizes
  clear sa sb ea' eb'
  generalize ra (a - ah) = al at *
  generalize rb (b - bh) = bl at *
  have big {p q : Int} (hp : (p.natAbs : Int) ≤ 2 ^ 53) (hq : (q.natAbs : Int) ≤ 2 ^ 53) :
      -(2 ^ 106) ≤ p * q ∧ p * q ≤ 2 ^ 106 := by
    have := mul_bound hp hq; omega
  have twice {p : Int} (c d : Int) (h : -c ≤ p ∧ p ≤ c) (hc : c ≤ top) (c0 : 0 ≤ c) (hd : 2 * c ≤ d) : -d ≤ r p ∧ r p ≤ d :=
    n.double_in h.1 h.2 hc c0 hd
  have bx := big (p := a) (q := b) (by omega) (by omega)
  have bp := big za.1 zb.1
  have bq := big za.2 zb.1
  have br := big za.1 zb.2
  have bs := big za.2 zb.2
  have r1 := twice (2 ^ 106) (2 ^ 107) bx (by omega) (by omega) (by omega)
  have r2 := twice (2 ^ 106) (2 ^ 107) bp (by omega) (by omega) (by omega)
  have r3 := twice (2 ^ 106) (2 ^ 107) bq (by omega) (by omega) (by omega)
  have r4 := twice (2 ^ 106) (2 ^ 107) br (by omega) (by omega) (by omega)
  have r5 := twice (2 ^ 106) (2 ^ 107) bs (by omega) (by omega) (by omega)
  simp only [twoProduct, ha, hb, Option.bind_eq_bind, Option.bind_some, cast_mul]
  generalize a * b = T at *
  generalize ah * bh = P at *
  generalize al * bh = Q at *
  generalize ah * bl = S1 at *
  generalize al * bl = S2 at *
  rw [go T (by omega) (by omega), go S2 (by omega) (by omega), go P (by omega) (by omega)]
  simp only [Option.bind_some, cast_sub]
  have t1 := twice (p := r T - r P) (2 ^ 108) (2 ^ 109) (by omega) (by omega) (by omega) (by omega)
  rw [go (r T - r P) (by omega) (by omega), go Q (by omega) (by omega)]
  generalize r (r T - r P) = u1 at *
  simp only [Option.bind_some, cast_sub]
  have t2 := twice (p := u1 - r Q) (2 ^ 110) (2 ^ 111) (by omega) (by omega) (by omega) (by omega)
  rw [go (u1 - r Q) (by omega) (by omega), go S1 (by omega) (by omega)]
  generalize r (u1 - r Q) = u2 at *
  simp only [Option.bind_some, cast_sub]
  have t3 := twice (p := u2 - r S1) (2 ^ 112) (2 ^ 113) (by omega) (by omega) (by omega) (by omega)
  rw [go (u2 - r S1) (by omega) (by omega)]
  generalize r (u2 - r S1) = u3 at *
  simp only [Option.bind_some, cast_sub]
  rw [go (r S2 - u3) (by omega) (by omega)]
  have fl := n.float (r S2 - u3) (by omega) (by omega)
  rw [whole] at fl ⊢
  exact ⟨rfl, fl⟩

/-- **`two_product` loses nothing**, for any two floats up to `2 ^ 300` that are multiples of `2 ^ i` and `2 ^ j`, as long as
`i + j` is -1074 or more. So the last bits of the two must not multiply to less than the smallest float. Nothing overflows, and
both results are multiples of `2 ^ (i + j)` -/
theorem two_product {R : Rat → Option Rat} (h : Rounding R) {a b : Rat} (ha : Fl a) (hb : Fl b)
    (la : In (two 300) a) (lb : In (two 300) b) {i j : Int} (hi : least ≤ i) (hj : least ≤ j) (i0 : i ≤ 300) (j0 : j ≤ 300)
    (hij : least ≤ i + j) (da : Mul i a) (db : Mul j b) :
    ∃ x y, twoProduct R a b = some (x, y) ∧ R (a * b) = some x ∧ Prod a b x y ∧ Mul (i + j) x ∧ Mul (i + j) y := by
  obtain ⟨A, ea, ia, ua, la', ua', rfl⟩ := ha.unit hi i0 da la
  obtain ⟨B, eb, ib, ub, lb', ub', rfl⟩ := hb.unit hj j0 db lb
  obtain ⟨ra, na, goa⟩ := h.turns (e := ea) (by omega) (by omega)
  obtain ⟨rb, nb, gob⟩ := h.turns (e := eb) (by omega) (by omega)
  obtain ⟨r, n, go⟩ := h.turns (e := ea + eb) (by omega) (by omega)
  have ta : (2 : Int) ^ 100 ≤ 2 ^ (1023 - ea).toNat := pow_le (by omega)
  have tb : (2 : Int) ^ 100 ≤ 2 ^ (1023 - eb).toNat := pow_le (by omega)
  have t : (2 : Int) ^ 120 ≤ 2 ^ (1023 - (ea + eb)).toNat := pow_le (by omega)
  obtain ⟨run, fl⟩ := run_product na nb n goa gob go ta tb t la' ua' lb' ub'
  have size : ((A * B).natAbs : Int) ≤ 2 ^ 53 * 2 ^ 53 := mul_bound (by omega) (by omega)
  refine ⟨_, _, run, ?_, ⟨?_, F.fl (n.float _ (by omega) (by omega)) (by omega), F.fl fl (by omega), ?_, ?_⟩,
    Mul.mono (by omega) ⟨_, rfl⟩, Mul.mono (by omega) ⟨_, rfl⟩⟩
  · rw [cast_mul]; exact go _ (by omega) (by omega)
  · rw [cast_mul, cast_add]; congr 2; omega
  · rw [cast_mul, abs_int_le]
    have := n.nearest (A * B) (by omega) (by omega) 0 F.zero
    simp only [far] at this; omega
  · rw [cast_mul, abs_int, abs_int]
    have := n.double (x := A * B) (by omega) (by omega)
    have := Rat.mul_le_mul_of_nonneg_right (Rat.intCast_le_intCast.mpr
      (show ((r (A * B)).natAbs : Int) ≤ 2 * ((A * B).natAbs : Int) by omega)) (Rat.le_of_lt (two_pos (ea + eb)))
    rw [Rat.intCast_mul] at this
    rw [← Rat.mul_assoc]; exact this

end Proofs.Float
