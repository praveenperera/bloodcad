import Proofs.Float.Halves
import Proofs.Float.Leftover

/-! `two_product` in `kernel/exact.rs` as a whole, for whole numbers of up to 53 bits -/

namespace Proofs.Whole

variable {r : Int → Int} {top : Int}

theorem mul_bound {x y A B : Int} (hx : (x.natAbs : Int) ≤ A) (hy : (y.natAbs : Int) ≤ B) : ((x * y).natAbs : Int) ≤ A * B := by
  rw [Int.natAbs_mul, Int.natCast_mul]
  exact Int.mul_le_mul hx hy (by omega) (by omega)

/-- `two_product` gives the rounded product and just what rounding left over -/
theorem Near.two_product {ra rb : Int → Int} {ta tb : Int} (na : Near ra ta) (nb : Near rb tb) (n : Near r top)
    (roomA : 2 ^ 90 ≤ ta) (roomB : 2 ^ 90 ≤ tb) (room : 2 ^ 120 ≤ top)
    {a b : Int} (la : -(2 ^ 53) < a) (ua : a < 2 ^ 53) (lb : -(2 ^ 53) < b) (ub : b < 2 ^ 53) :
    let x := r (a * b)
    let ca := ra (split * a)
    let cb := rb (split * b)
    let ah := ra (ca - ra (ca - a))
    let bh := rb (cb - rb (cb - b))
    let al := ra (a - ah)
    let bl := rb (b - bh)
    r (r (al * bl) - r (r (r (x - r (ah * bh)) - r (al * bh)) - r (ah * bl))) = a * b - x := by
  intro x ca cb ah bh al bl
  obtain ⟨g, A⟩ : ∃ g, Halves a ah al g := na.halves roomA la ua
  obtain ⟨h, B⟩ : ∃ h, Halves b bh bl h := nb.halves roomB lb ub
  show r (r (al * bl) - r (r (r (r (a * b) - r (ah * bh)) - r (al * bh)) - r (ah * bl))) = a * b - r (a * b)
  clear_value x ah bh al bl
  obtain ⟨g27, wa, da, hla, hua, lla, lua, sa, ba⟩ := A
  obtain ⟨h27, wb, db, hlb, hub, llb, lub, sb, bb⟩ := B
  have pg := pow_pos g
  have ph := pow_pos h
  have pk := pow_pos (g + h)
  have Gg := pow_le g27
  have Gh := pow_le h27
  have hk : (2 : Int) ^ (g + h) = 2 ^ g * 2 ^ h := Int.pow_add ..
  -- each product of halves, with its size and what it is a multiple of
  have P1 : ((ah * bh).natAbs : Int) ≤ 2 ^ 26 * 2 ^ g * (2 ^ 26 * 2 ^ h) := mul_bound (by omega) (by omega)
  have Q1 : ((2 * al * bh).natAbs : Int) ≤ 2 ^ g * (2 ^ 26 * 2 ^ h) := mul_bound (by omega) (by omega)
  have R1 : ((ah * (2 * bl)).natAbs : Int) ≤ 2 ^ 26 * 2 ^ g * 2 ^ h := mul_bound (by omega) (by omega)
  have S1 : ((2 * al * (2 * bl)).natAbs : Int) ≤ 2 ^ g * 2 ^ h := mul_bound (by omega) (by omega)
  have T1 : ((a * b).natAbs : Int) ≤ 2 ^ 26 * 2 ^ g * (2 ^ 26 * 2 ^ h) := mul_bound ba bb
  have P2 : (2 ^ (g + h) : Int) ∣ ah * bh := hk ▸ Int.mul_dvd_mul da db
  have Q2 : (2 ^ h : Int) ∣ al * bh := Int.dvd_trans db (Int.dvd_mul_left _ _)
  have R2 : (2 ^ g : Int) ∣ ah * bl := Int.dvd_trans da (Int.dvd_mul_right _ _)
  have sum : a * b = ah * bh + al * bh + ah * bl + al * bl := by rw [← wa, ← wb]; grind
  have low_ : g ≠ 0 → h ≠ 0 → 2 ^ 25 * 2 ^ g * (2 ^ 25 * 2 ^ h) ≤ ((a * b).natAbs : Int) := by
    intro g0 h0
    rw [Int.natAbs_mul, Int.natCast_mul]
    exact Int.mul_le_mul (by omega) (by omega) (by omega) (by omega)
  have a0 : g = 0 → al = 0 := by intro e; subst e; omega
  have b0 : h = 0 → bl = 0 := by intro e; subst e; omega
  have Q0 : g = 0 → al * bh = 0 ∧ al * bl = 0 := by intro e; rw [a0 e]; simp
  have R0 : h = 0 → ah * bl = 0 ∧ al * bl = 0 := by intro e; rw [b0 e]; simp
  have k1 : (2 : Int) ^ (g + h) ≤ 2 ^ 27 * 2 ^ h := by rw [hk]; exact Int.mul_le_mul_of_nonneg_right Gg (by omega)
  have k2 : (2 : Int) ^ (g + h) ≤ 2 ^ 27 * 2 ^ g := by
    rw [hk, Int.mul_comm (2 ^ 27)]; exact Int.mul_le_mul_of_nonneg_left Gh (by omega)
  rw [show (2 : Int) ^ 26 * 2 ^ g * (2 ^ 26 * 2 ^ h) = 2 ^ 52 * 2 ^ (g + h) by rw [hk]; grind] at P1 T1
  rw [show (2 : Int) ^ g * (2 ^ 26 * 2 ^ h) = 2 ^ 26 * 2 ^ (g + h) by rw [hk]; grind, Int.mul_assoc] at Q1
  rw [show (2 : Int) ^ 26 * 2 ^ g * 2 ^ h = 2 ^ 26 * 2 ^ (g + h) by rw [hk]; grind,
    show ah * (2 * bl) = 2 * (ah * bl) by grind] at R1
  rw [← hk, show 2 * al * (2 * bl) = 4 * (al * bl) by grind] at S1
  rw [show (2 : Int) ^ 25 * 2 ^ g * (2 ^ 25 * 2 ^ h) = 2 ^ 50 * 2 ^ (g + h) by rw [hk]; grind] at low_
  exact n.leftover room g27 h27 sum (by omega) (by omega) (by omega) (by omega) (by omega) P2 Q2 R2
    (fun x y => by have := low_ x y; omega) Q0 R0 k1 k2

end Proofs.Whole
