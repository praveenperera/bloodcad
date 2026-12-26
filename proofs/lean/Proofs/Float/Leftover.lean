import Proofs.Float.Whole

/-! The last steps of `two_product` in `kernel/exact.rs`: what is left when the products of halves go off the rounded product -/

namespace Proofs.Whole

variable {r : Int → Int} {top : Int}

/-- The largest product of halves goes first, and then nothing that is left rounds. `P`, `Q`, `R` and `S` are the products of
halves, and `T` is the exact product -/
theorem Near.leftover (n : Near r top) (room : 2 ^ 120 ≤ top) {g h : Nat} {P Q R S T : Int} (g27 : g ≤ 27) (h27 : h ≤ 27)
    (sum : T = P + Q + R + S)
    (P1 : -(2 ^ 52 * 2 ^ (g + h)) ≤ P ∧ P ≤ 2 ^ 52 * 2 ^ (g + h)) (Q1 : -(2 ^ 25 * 2 ^ (g + h)) ≤ Q ∧ Q ≤ 2 ^ 25 * 2 ^ (g + h))
    (R1 : -(2 ^ 25 * 2 ^ (g + h)) ≤ R ∧ R ≤ 2 ^ 25 * 2 ^ (g + h)) (S1 : -(2 ^ (g + h)) ≤ 4 * S ∧ 4 * S ≤ 2 ^ (g + h))
    (T1 : -(2 ^ 52 * 2 ^ (g + h)) ≤ T ∧ T ≤ 2 ^ 52 * 2 ^ (g + h))
    (P2 : (2 ^ (g + h) : Int) ∣ P) (Q2 : (2 ^ h : Int) ∣ Q) (R2 : (2 ^ g : Int) ∣ R)
    (low_ : g ≠ 0 → h ≠ 0 → 2 ^ 50 * 2 ^ (g + h) ≤ T ∨ T ≤ -(2 ^ 50 * 2 ^ (g + h)))
    (Q0 : g = 0 → Q = 0 ∧ S = 0) (R0 : h = 0 → R = 0 ∧ S = 0)
    (k1 : (2 : Int) ^ (g + h) ≤ 2 ^ 27 * 2 ^ h) (k2 : (2 : Int) ^ (g + h) ≤ 2 ^ 27 * 2 ^ g) :
    r (r S - r (r (r (r T - r P) - r Q) - r R)) = T - r T := by
  have pg := pow_pos g
  have ph := pow_pos h
  have pk := pow_pos (g + h)
  generalize hx : r T = x
  have K54 : (2 : Int) ^ (g + h) ≤ 2 ^ 54 := pow_le (by omega)
  -- how far off the rounded product is
  have off : -(2 ^ (g + h)) ≤ 4 * (x - T) ∧ 4 * (x - T) ≤ 2 ^ (g + h) := by
    by_cases z : g + h = 0
    · have := n.half (x := T) (by omega) (by omega) (e := 0) (by rw [z] at T1; omega) (by rw [z] at T1; omega)
      rw [hx] at this; simp only [far] at *; omega
    · obtain ⟨k, hk⟩ : ∃ k, g + h = k + 1 := ⟨g + h - 1, by omega⟩
      have := n.half (x := T) (by omega) (by omega) (e := k) (by rw [hk, pow_succ] at T1; omega) (by rw [hk, pow_succ] at T1; omega)
      rw [hx] at this; rw [hk, pow_succ]; simp only [far] at *; omega
  have e1 : r P = P := n.exact (by omega) (by omega) ⟨g + h, P2, by omega, by omega⟩
  have e2 : r Q = Q := n.exact (by omega) (by omega) ⟨h, Q2, by omega, by omega⟩
  have e3 : r R = R := n.exact (by omega) (by omega) ⟨g, R2, by omega, by omega⟩
  have e4 : r S = S := n.exact (by omega) (by omega) (F.small (by omega) (by omega))
  have f1 : F (x - P) ∧ F (x - P - Q) := by
    by_cases z : g = 0 ∨ h = 0
    · have : (-(2 ^ 53) ≤ x - P ∧ x - P ≤ 2 ^ 53) ∧ (-(2 ^ 53) ≤ x - P - Q ∧ x - P - Q ≤ 2 ^ 53) := by
        have b27 : (2 : Int) ^ h ≤ 2 ^ 27 := pow_le h27
        have a27 : (2 : Int) ^ g ≤ 2 ^ 27 := pow_le g27
        rcases z with z | z
        · have q := Q0 z
          rw [show g + h = h by omega] at P1 Q1 R1 S1 T1 off
          omega
        · have q := R0 z
          rw [show g + h = g by omega] at P1 Q1 R1 S1 T1 off
          omega
      exact ⟨F.small this.1.1 this.1.2, F.small this.2.1 this.2.2⟩
    · obtain ⟨i, hi⟩ : ∃ i, g + h = i + 2 := ⟨g + h - 2, by omega⟩
      have pi := pow_pos i
      have si : (2 : Int) ^ (i + 2) = 4 * 2 ^ i := by rw [pow_succ, pow_succ]; omega
      have low_ := low_ (by omega) (by omega)
      have edge : F (2 ^ 52 * 2 ^ i) := ⟨i, Int.dvd_mul_left _ _, by omega, by omega⟩
      have kk : (2 : Int) ^ (g + h) = 4 * 2 ^ i := by rw [hi, si]
      rw [kk] at low_
      have dx : (2 : Int) ^ i ∣ x := by
        rw [← hx]
        by_cases c : 0 ≤ T
        · exact (n.float _ (by omega) (by omega)).multiple (Or.inl (n.ge (by omega) (by omega) edge (by omega)))
        · exact (n.float _ (by omega) (by omega)).multiple (Or.inr (n.le (by omega) (by omega) edge.neg (by omega)))
      have dP := Int.dvd_trans (pow_dvd (show i ≤ g + h by omega)) P2
      have d1 := Int.dvd_sub dx dP
      refine ⟨⟨i, d1, by omega, by omega⟩, ?_⟩
      by_cases c : h ≤ i
      · exact ⟨h, Int.dvd_sub (Int.dvd_trans (pow_dvd c) d1) Q2, by omega, by omega⟩
      · obtain rfl : h = i + 1 := by omega
        have := pow_succ i
        exact ⟨i, Int.dvd_sub d1 (Int.dvd_trans (pow_dvd (by omega)) Q2), by omega, by omega⟩
  rw [e1, e2, e3, e4, n.exact (by omega) (by omega) f1.1, n.exact (by omega) (by omega) f1.2,
    n.exact (x := x - P - Q - R) (by omega) (by omega) (F.small (by omega) (by omega)),
    show S - (x - P - Q - R) = T - x by omega]
  exact n.exact (by omega) (by omega) (F.small (by omega) (by omega))

end Proofs.Whole
