import Proofs.Triangles

/-!
Two bounds of the check program, over exact numbers: `Triangle::closest` in `crates/check/src/facts/meet.rs`, and the largest distance of a
flat piece in `crates/check/src/farthest.rs`
-/

namespace Proofs.Judge
open Proofs Proofs.Movement Proofs.Gap Proofs.Edges Proofs.Triangles

/-- The squared distance of the two places that `edges_apart` finds -/
def edges (thin : Rat) (a b c d : V3 Rat) : Rat :=
  let x := (dots (b.minus a) (d.minus c) (a.minus c)).edgesApart thin
  far2 (on a b x.1) (on c d x.2)

/-- `best` is no more than anything `closest` looks at: the distance of each corner from the place that `nearest` finds, and of each two sides -/
structure Looked (thin best : Rat) (a b c d e f : V3 Rat) : Prop where
  first : ∀ p, p = a ∨ p = b ∨ p = c → ∃ x, Spot.nearest d e f p = some x ∧ best ≤ far2 p x
  second : ∀ p, p = d ∨ p = e ∨ p = f → ∃ x, Spot.nearest a b c p = some x ∧ best ≤ far2 p x
  sides : ∀ p q, (p, q) = (a, b) ∨ (p, q) = (b, c) ∨ (p, q) = (c, a) → ∀ x y, (x, y) = (d, e) ∨ (x, y) = (e, f) ∨ (x, y) = (f, d) →
    best ≤ edges thin p q x y

/-- **No two places of two triangles are closer than `closest` says, unless a side of one goes through the other**, which `apart` asks before. With `thin`
as 1e-12 it is off by at most a millionth of a side, and only for nearly parallel ones. The sides are longer than nothing -/
theorem closest_least {thin best r off : Rat} {a b c d e f w v : V3 Rat} (k : Looked thin best a b c d e f) (ht : 0 ≤ thin)
    (long : ∀ p q, (p, q) = (a, b) ∨ (p, q) = (b, c) ∨ (p, q) = (c, a) ∨ (p, q) = (d, e) ∨ (p, q) = (e, f) ∨ (p, q) = (f, d) →
      0 < (q.minus p).dot (q.minus p))
    (hw : In w) (hv : In v) (hr : 0 ≤ r) (h : far2 (at3 a b c w) (at3 d e f v) ≤ r * r) (ho : 0 ≤ off)
    (h1 : thin * (b.minus a).dot (b.minus a) ≤ off * off) (h2 : thin * (c.minus b).dot (c.minus b) ≤ off * off)
    (h3 : thin * (a.minus c).dot (a.minus c) ≤ off * off) :
    best ≤ (r + off) * (r + off) ∨ ∃ w v, In w ∧ In v ∧ at3 a b c w = at3 d e f v := by
  have more := square_le hr (by grind : r ≤ r + off)
  obtain ⟨w', v', iw, iv, less, cand⟩ := least_is_a_candidate a b c d e f hw hv
  have near := Rat.le_trans less h
  have side {p q x y : V3 Rat} {s t : Rat} (s0 : 0 ≤ s) (s1 : s ≤ 1) (t0 : 0 ≤ t) (t1 : t ≤ 1) (hp : 0 < (q.minus p).dot (q.minus p))
      (hx : 0 < (y.minus x).dot (y.minus x)) (thin_enough : thin * (q.minus p).dot (q.minus p) ≤ off * off)
      (n : far2 (on p q s) (on x y t) ≤ r * r) (l : best ≤ edges thin p q x y) : best ≤ (r + off) * (r + off) := by
    have := (edges_apart_least ht hp hx s0 s1 t0 t1 hr (by rw [far_on]; exact n) ho (Or.inl thin_enough)).1
    rw [far_on] at this
    exact Rat.le_trans l this
  simp only [Candidate] at cand
  rcases cand with c | c | ⟨k', l⟩ | ⟨meet, -⟩
  · left
    obtain ⟨x, ex, lx⟩ := k.first _ (at_corner iw c)
    have := (Spot.nearest_is_nearest ex).2 v' iv
    grind
  · left
    obtain ⟨x, ex, lx⟩ := k.second _ (at_corner iv c)
    have := (Spot.nearest_is_nearest ex).2 w' iw
    rw [far_swapped] at near; grind
  · left
    rcases on_some (a := a) (b := b) (c := c) iw k' with ⟨s, s0, s1, ew⟩ | ⟨s, s0, s1, ew⟩ | ⟨s, s0, s1, ew⟩ <;>
      rcases on_some (a := d) (b := e) (c := f) iv l with ⟨t, t0, t1, ev⟩ | ⟨t, t0, t1, ev⟩ | ⟨t, t0, t1, ev⟩ <;>
      rw [ew, ev] at near <;>
      exact side s0 s1 t0 t1 (long _ _ (by simp)) (long _ _ (by simp)) (by assumption) near (k.sides _ _ (by simp) _ _ (by simp))
  · exact Or.inr ⟨w', v', iw, iv, meet⟩

/-- Weights of weights are weights -/
theorem mixed {u v w s : V3 Rat} (hu : In u) (hv : In v) (hw : In w) (hs : In s) : In (at3 u v w s) := by
  obtain ⟨s1, s2, s3, s4⟩ := hs
  obtain ⟨u1, u2, u3, u4⟩ := hu
  obtain ⟨v1, v2, v3, v4⟩ := hv
  obtain ⟨w1, w2, w3, w4⟩ := hw
  simp only [In, at3, V3.plus, V3.times]
  refine ⟨?_, ?_, ?_, ?_⟩
  · have := Rat.mul_nonneg u1 s1; have := Rat.mul_nonneg v1 s2; have := Rat.mul_nonneg w1 s3; grind
  · have := Rat.mul_nonneg u2 s1; have := Rat.mul_nonneg v2 s2; have := Rat.mul_nonneg w2 s3; grind
  · have := Rat.mul_nonneg u3 s1; have := Rat.mul_nonneg v3 s2; have := Rat.mul_nonneg w3 s3; grind
  · have : u.x * s.x + v.x * s.y + w.x * s.z + (u.y * s.x + v.y * s.y + w.y * s.z) + (u.z * s.x + v.z * s.y + w.z * s.z)
        = (u.x + u.y + u.z) * s.x + (v.x + v.y + v.z) * s.y + (w.x + w.y + w.z) * s.z := by grind
    rw [this, u4, v4, w4]; grind

/-- **A flat piece is nowhere farther from a triangle than its corners are.** `p q s` are the corners of the piece, and `u v w` say where on the
triangle they are near -/
theorem farthest_at_corners {a b c p q s u v w t : V3 Rat} {r : Rat} (hu : In u) (hv : In v) (hw : In w) (ht : In t)
    (h1 : Near p (at3 a b c u) r) (h2 : Near q (at3 a b c v) r) (h3 : Near s (at3 a b c w) r) :
    ∃ x, In x ∧ Near (at3 p q s t) (at3 a b c x) r := by
  refine ⟨at3 u v w t, mixed hu hv hw ht, h1.1, ?_⟩
  obtain ⟨t1, t2, t3, one⟩ := ht
  have hr := h1.1
  have h1 := h1.2; have h2 := h2.2; have h3 := h3.2
  have way : (at3 p q s t).minus (at3 a b c (at3 u v w t))
      = at3 (p.minus (at3 a b c u)) (q.minus (at3 a b c v)) (s.minus (at3 a b c w)) t := by
    ext <;> simp only [at3, V3.plus, V3.times, V3.minus] <;> grind
  rw [way]
  generalize p.minus (at3 a b c u) = x at *
  generalize q.minus (at3 a b c v) = y at *
  generalize s.minus (at3 a b c w) = z at *
  have xy := dot_le hr hr h1 h2; have xz := dot_le hr hr h1 h3; have yz := dot_le hr hr h2 h3
  have whole : (at3 x y z t).dot (at3 x y z t) = t.x * t.x * x.dot x + t.y * t.y * y.dot y + t.z * t.z * z.dot z
      + 2 * (t.x * t.y) * x.dot y + 2 * (t.x * t.z) * x.dot z + 2 * (t.y * t.z) * y.dot z := by
    simp only [at3, V3.plus, V3.times, V3.dot]; grind
  have a1 := Rat.mul_le_mul_of_nonneg_left h1 (Rat.mul_nonneg t1 t1)
  have a2 := Rat.mul_le_mul_of_nonneg_left h2 (Rat.mul_nonneg t2 t2)
  have a3 := Rat.mul_le_mul_of_nonneg_left h3 (Rat.mul_nonneg t3 t3)
  have a4 := Rat.mul_le_mul_of_nonneg_left xy (Rat.mul_nonneg t1 t2)
  have a5 := Rat.mul_le_mul_of_nonneg_left xz (Rat.mul_nonneg t1 t3)
  have a6 := Rat.mul_le_mul_of_nonneg_left yz (Rat.mul_nonneg t2 t3)
  have sum : t.x * t.x * (r * r) + t.y * t.y * (r * r) + t.z * t.z * (r * r) + 2 * (t.x * t.y * (r * r)) + 2 * (t.x * t.z * (r * r))
      + 2 * (t.y * t.z * (r * r)) = (t.x + t.y + t.z) * (t.x + t.y + t.z) * (r * r) := by grind
  rw [one] at sum
  rw [whole]; grind

/-- Or than its middle is, and on to the farthest corner -/
theorem farthest_from_middle {a b c p q s u t m : V3 Rat} {r far : Rat} (ht : In t) (hm : Near m (at3 a b c u) far)
    (h1 : Near p m r) (h2 : Near q m r) (h3 : Near s m r) : Near (at3 p q s t) (at3 a b c u) (far + r) := by
  have own {x : V3 Rat} : at3 m m m x = m.times (x.x + x.y + x.z) := by ext <;> simp only [at3, V3.plus, V3.times] <;> grind
  have one : In ⟨1, 0, 0⟩ := by simp only [In]; decide +kernel
  have e : at3 m m m ⟨1, 0, 0⟩ = m := Spot.at_a ..
  obtain ⟨x, ix, n⟩ := farthest_at_corners (p := p) (q := q) (s := s) (a := m) (b := m) (c := m) one one one ht (by rwa [e]) (by rwa [e]) (by rwa [e])
  have : at3 m m m x = m := by rw [own, ix.2.2.2]; ext <;> simp only [V3.times] <;> grind
  rw [this] at n
  exact (n.next hm).wide (by rw [Rat.add_comm]; exact Rat.le_refl)

/-- A piece that is cut in two halves at a side is all in them -/
theorem halves_cover {a b c w : V3 Rat} (hw : In w) :
    (∃ v, In v ∧ at3 a ((a.plus b).times (1/2)) c v = at3 a b c w) ∨ ∃ v, In v ∧ at3 ((a.plus b).times (1/2)) b c v = at3 a b c w := by
  obtain ⟨x0, y0, z0, one⟩ := hw
  rcases (by grind : w.y ≤ w.x ∨ w.x ≤ w.y) with h | h
  · refine Or.inl ⟨⟨w.x - w.y, 2 * w.y, w.z⟩, by simp only [In]; grind, ?_⟩
    ext <;> simp only [at3, V3.plus, V3.times] <;> grind
  · refine Or.inr ⟨⟨2 * w.x, w.y - w.x, w.z⟩, by simp only [In]; grind, ?_⟩
    ext <;> simp only [at3, V3.plus, V3.times] <;> grind

theorem found {best : Rat} {a b c p : V3 Rat} (h : (Spot.nearest a b c p).any (fun x => decide (best ≤ far2 p x)) = true) :
    ∃ x, Spot.nearest a b c p = some x ∧ best ≤ far2 p x := by
  cases k : Spot.nearest a b c p with
  | none => simp [k] at h
  | some x => exact ⟨x, rfl, by simpa [k] using h⟩

/-- The conditions of `closest_least` can be met -/
example : Looked (1/1000000000000) 4 ⟨0, 0, 0⟩ ⟨4, 0, 0⟩ ⟨0, 4, 0⟩ ⟨1, 1, 2⟩ ⟨2, 1, 5⟩ ⟨1, 1, 5⟩ where
  first p h := by rcases h with rfl | rfl | rfl <;> exact found (by decide +kernel)
  second p h := by rcases h with rfl | rfl | rfl <;> exact found (by decide +kernel)
  sides p q h x y k := by
    simp only [Prod.mk.injEq] at h k
    rcases h with ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;> rcases k with ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;> decide +kernel

end Proofs.Judge
