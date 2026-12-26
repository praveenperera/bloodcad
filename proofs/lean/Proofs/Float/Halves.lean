import Proofs.Float.Whole

/-!
The product in `kernel/exact.rs`, for whole numbers of up to 53 bits

`two_product` splits both numbers in two halves of 26 bits, so that the four products of halves fit into a float. Then it takes
them off the rounded product, the largest first
-/

namespace Proofs.Whole

/-- Finds the power of two that a positive number goes with -/
theorem measure (a : Int) (pos : 0 ≤ a) : ∀ k : Nat, a < 2 ^ 26 * 2 ^ k →
    ∃ g, g ≤ k ∧ a < 2 ^ 26 * 2 ^ g ∧ (g = 0 ∨ 2 ^ 25 * 2 ^ g ≤ a)
  | 0, h => ⟨0, by omega, h, Or.inl rfl⟩
  | k + 1, h => by
    have s := pow_succ k
    by_cases c : a < 2 ^ 26 * 2 ^ k
    · obtain ⟨g, l, rest⟩ := measure a pos k c
      exact ⟨g, by omega, rest⟩
    · exact ⟨k + 1, by omega, h, Or.inr (by omega)⟩

/-- What the two halves of a number are: `high` is a multiple of `2 ^ g` with 26 bits before that, and `low` is no more than half
of `2 ^ g` -/
structure Halves (a high low : Int) (g : Nat) : Prop where
  small : g ≤ 27
  whole : high + low = a
  coarse : (2 ^ g : Int) ∣ high
  high_l : -(2 ^ 26 * 2 ^ g) ≤ high
  high_u : high ≤ 2 ^ 26 * 2 ^ g
  low_l : -(2 ^ g) ≤ 2 * low
  low_u : 2 * low ≤ 2 ^ g
  size : g = 0 ∨ 2 ^ 25 * 2 ^ g ≤ (a.natAbs : Int)
  bound : (a.natAbs : Int) ≤ 2 ^ 26 * 2 ^ g

theorem Halves.neg {a h l : Int} {g : Nat} (s : Halves a h l g) : Halves (-a) (-h) (-l) g := by
  obtain ⟨s1, s2, s3, s4, s5, s6, s7, s8, s9⟩ := s
  exact ⟨s1, by omega, Int.dvd_neg.mpr s3, by omega, by omega, by omega, by omega, by omega, by omega⟩

/-- The constant `SPLIT` in `two_product`, which is `2 ^ 27 + 1` -/
def split : Int := 134217729

variable {r : Int → Int} {top : Int}

theorem Near.split_pos (n : Near r top) (room : 2 ^ 90 ≤ top) {a : Int} (pos : 0 ≤ a) (u : a < 2 ^ 53) :
    let c := r (split * a)
    let high := r (c - r (c - a))
    ∃ g, Halves a high (r (a - high)) g := by
  intro c high
  obtain ⟨g, g27, ag, size⟩ := measure a pos 27 (by omega)
  have p := pow_pos g
  have G27 : (2 : Int) ^ g ≤ 2 ^ 27 := pow_le g27
  have s := pow_succ g
  have hc : r (split * a) = c := rfl
  have hh : r (c - r (c - a)) = high := rfl
  simp only [split] at hc
  by_cases g0 : g = 0
  · subst g0
    have e1 : c = 134217729 * a := by rw [← hc]; exact n.exact (by omega) (by omega) (F.small (by omega) (by omega))
    have e2 : r (c - a) = 134217728 * a := by
      rw [e1, show 134217729 * a - a = 134217728 * a by omega]
      exact n.exact (by omega) (by omega) (F.small (by omega) (by omega))
    have e3 : high = a := by
      rw [← hh, e2, e1, show 134217729 * a - 134217728 * a = a by omega]
      exact n.exact (by omega) (by omega) (F.small (by omega) (by omega))
    have e4 : r (a - high) = 0 := by
      rw [e3, show a - a = 0 by omega]; exact n.exact (by omega) (by omega) F.zero
    rw [e3, show a - a = 0 by omega, show r 0 = 0 from n.exact (by omega) (by omega) F.zero]
    exact ⟨0, by omega, by omega, ⟨a, by omega⟩, by omega, by omega, by omega, by omega, Or.inl rfl, by omega⟩
  · have size : 2 ^ 25 * 2 ^ g ≤ a := by omega
    have edge : F (2 ^ 52 * 2 ^ g) := ⟨g, Int.dvd_mul_left _ _, by omega, by omega⟩
    -- what the two first roundings are off by
    have h1 := n.half (x := 134217729 * a) (by omega) (by omega) (e := g + 1) (by omega) (by omega)
    rw [hc] at h1; simp only [far] at h1
    have low : 2 ^ 52 * 2 ^ g ≤ c - a := by
      by_cases k : a = 2 ^ 25 * 2 ^ g
      · have : F (134217729 * a) :=
          ⟨g, by rw [k]; exact ⟨134217729 * 2 ^ 25, by omega⟩, by omega, by omega⟩
        have := n.exact (by omega) (by omega) this
        omega
      · omega
    have h2 := n.half (x := c - a) (by omega) (by omega) (e := g) (by omega) (by omega)
    simp only [far] at h2
    have dc : (2 ^ g : Int) ∣ c := by
      rw [← hc]
      exact (n.float _ (by omega) (by omega)).multiple (Or.inl (n.ge (by omega) (by omega) edge (by omega)))
    have dd : (2 ^ g : Int) ∣ r (c - a) :=
      (n.float _ (by omega) (by omega)).multiple (Or.inl (n.ge (by omega) (by omega) edge low))
    have d := Int.dvd_sub dc dd
    have e : high = c - r (c - a) := by
      rw [← hh]; exact n.exact (by omega) (by omega) ⟨g, d, by omega, by omega⟩
    rw [← e] at d
    have t : (2 ^ g : Int) ∣ 2 ^ 26 * 2 ^ g := Int.dvd_mul_left _ _
    have hu : high ≤ 2 ^ 26 * 2 ^ g := by
      apply Int.not_lt.mp; intro h; have := step t d h; omega
    have el : r (a - high) = a - high := n.exact (by omega) (by omega) (F.small (by omega) (by omega))
    rw [el]
    exact ⟨g, g27, by omega, d, by omega, hu, by omega, by omega, Or.inr (by omega), by omega⟩

/-- The two halves that `two_product` makes of a number -/
theorem Near.halves (n : Near r top) (room : 2 ^ 90 ≤ top) {a : Int} (l : -(2 ^ 53) < a) (u : a < 2 ^ 53) :
    let c := r (split * a)
    let high := r (c - r (c - a))
    ∃ g, Halves a high (r (a - high)) g := by
  intro c high
  by_cases pos : 0 ≤ a
  · exact n.split_pos room pos u
  · obtain ⟨g, h⟩ := n.flip.split_pos room (a := -a) (by omega) (by omega)
    refine ⟨g, ?_⟩
    have := h.neg
    simp only [Int.neg_neg, split] at this
    have e1 : -(134217729 * -a) = split * a := by simp only [split]; omega
    rw [e1] at this
    have e2 : -(-r (split * a) - -a) = c - a := by show _ = r (split * a) - a; omega
    rw [e2] at this
    have e3 : -(-r (split * a) - -r (c - a)) = c - r (c - a) := by show _ = r (split * a) - r (c - a); omega
    rw [e3] at this
    have e4 : -(-a - -r (c - r (c - a))) = a - high := by show _ = a - r (c - r (c - a)); omega
    rw [e4] at this
    exact this

end Proofs.Whole
