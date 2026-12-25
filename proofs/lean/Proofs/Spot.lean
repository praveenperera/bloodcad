import Proofs.Edges

/-!
The place of a triangle that is nearest to a point: `point_triangle_gap2` in `crates/kernel/src/gap.rs`, and `Triangle::nearest` in
`crates/check/src/mesh.rs`, over exact numbers. And why the distance from a triangle is largest at the corners of a piece, as
`crates/check/src/farthest.rs` takes it
-/

namespace Proofs.Spot
open Proofs Proofs.Movement Proofs.Gap Proofs.Edges

/-- **A place is the nearest one when no corner lies on the side of `p` from there.** So a few signs prove it -/
theorem nearest_if {a b c p x w : V3 Rat} (hw : In w) (ha : (p.minus x).dot (a.minus x) ≤ 0)
    (hb : (p.minus x).dot (b.minus x) ≤ 0) (hc : (p.minus x).dot (c.minus x) ≤ 0) : far2 p x ≤ far2 p (at3 a b c w) := by
  obtain ⟨x0, y0, z0, one⟩ := hw
  have h1 := Rat.mul_nonneg x0 (by grind : 0 ≤ -((p.minus x).dot (a.minus x)))
  have h2 := Rat.mul_nonneg y0 (by grind : 0 ≤ -((p.minus x).dot (b.minus x)))
  have h3 := Rat.mul_nonneg z0 (by grind : 0 ≤ -((p.minus x).dot (c.minus x)))
  have sum : (p.minus x).dot ((at3 a b c w).minus x)
      = w.x * (p.minus x).dot (a.minus x) + w.y * (p.minus x).dot (b.minus x) + w.z * (p.minus x).dot (c.minus x) := by
    have e : w.x = 1 - w.y - w.z := by grind
    simp only [V3.dot, V3.minus, at3, V3.plus, V3.times, e]; grind
  have rest := dot_self ((at3 a b c w).minus x)
  have whole : far2 p (at3 a b c w) = far2 p x - 2 * (p.minus x).dot ((at3 a b c w).minus x)
      + ((at3 a b c w).minus x).dot ((at3 a b c w).minus x) := by
    simp only [far2, V3.dot, V3.minus]; grind
  rw [whole, sum]; grind

/-- `Triangle::nearest`. Nothing when it goes on to `nearest_side`, which is for triangles without area -/
def nearest (a b c p : V3 Rat) : Option (V3 Rat) :=
  let ab := b.minus a
  let ac := c.minus a
  let ap := p.minus a
  let d1 := ab.dot ap
  let d2 := ac.dot ap
  if d1 ≤ 0 ∧ d2 ≤ 0 then some a else
  let bp := p.minus b
  let d3 := ab.dot bp
  let d4 := ac.dot bp
  if 0 ≤ d3 ∧ d4 ≤ d3 then some b else
  let vc := d1 * d4 - d3 * d2
  if vc ≤ 0 ∧ 0 ≤ d1 ∧ d3 ≤ 0 ∧ d3 < d1 then some (a.plus (ab.times (d1 / (d1 - d3)))) else
  let cp := p.minus c
  let d5 := ab.dot cp
  let d6 := ac.dot cp
  if 0 ≤ d6 ∧ d5 ≤ d6 then some c else
  let vb := d5 * d2 - d1 * d6
  if vb ≤ 0 ∧ 0 ≤ d2 ∧ d6 ≤ 0 ∧ d6 < d2 then some (a.plus (ac.times (d2 / (d2 - d6)))) else
  let va := d3 * d6 - d5 * d4
  if va ≤ 0 ∧ 0 ≤ d4 - d3 ∧ 0 ≤ d5 - d6 then some (b.plus ((ac.minus ab).times ((d4 - d3) / (d4 - d3 + d5 - d6)))) else
  if 0 ≤ va ∧ 0 ≤ vb ∧ 0 ≤ vc ∧ 0 < va + vb + vc then
    let s := 1 / (va + vb + vc)
    some ((a.plus (ab.times (vb * s))).plus (ac.times (vc * s)))
  else none

theorem at_a (a b c : V3 Rat) : at3 a b c ⟨1, 0, 0⟩ = a := by ext <;> simp only [at3, V3.plus, V3.times] <;> grind
theorem at_b (a b c : V3 Rat) : at3 a b c ⟨0, 1, 0⟩ = b := by ext <;> simp only [at3, V3.plus, V3.times] <;> grind
theorem at_c (a b c : V3 Rat) : at3 a b c ⟨0, 0, 1⟩ = c := by ext <;> simp only [at3, V3.plus, V3.times] <;> grind

/-- A part of a sum that is above zero is a share between 0 and 1 -/
theorem share {x y : Rat} (hx : 0 ≤ x) (hy : 0 ≤ y) (h : 0 < x + y) : 0 ≤ x / (x + y) ∧ x / (x + y) ≤ 1 ∧ x / (x + y) * (x + y) = x := by
  have e : x / (x + y) * (x + y) = x := Rat.div_mul_cancel (by grind)
  generalize x / (x + y) = q at e
  refine ⟨?_, ?_, e⟩
  · refine Rat.le_of_mul_le_mul_right (?_ : 0 * (x + y) ≤ q * (x + y)) h; grind
  · refine Rat.le_of_mul_le_mul_right (?_ : q * (x + y) ≤ 1 * (x + y)) h; grind

/-- What is zero or less times something above zero is zero or less -/
theorem sign_of_times {x k : Rat} (hk : 0 < k) (h : x * k ≤ 0) : x ≤ 0 :=
  Rat.le_of_mul_le_mul_right (by grind : x * k ≤ 0 * k) hk

/-- **`Triangle::nearest` finds the nearest place, and it is in the triangle** -/
theorem nearest_is_nearest {a b c p x : V3 Rat} (h : nearest a b c p = some x) :
    (∃ w, In w ∧ at3 a b c w = x) ∧ ∀ w, In w → far2 p x ≤ far2 p (at3 a b c w) := by
  have give {y : V3 Rat} {u : V3 Rat} (e : some y = some x) (hu : In u) (at_u : at3 a b c u = y)
      (ha : (p.minus y).dot (a.minus y) ≤ 0) (hb : (p.minus y).dot (b.minus y) ≤ 0) (hc : (p.minus y).dot (c.minus y) ≤ 0) :
      (∃ w, In w ∧ at3 a b c w = x) ∧ ∀ w, In w → far2 p x ≤ far2 p (at3 a b c w) := by
    cases e
    exact ⟨⟨u, hu, at_u⟩, fun w hw => nearest_if hw ha hb hc⟩
  simp only [nearest] at h
  -- how the products hang together
  have h4 : (c.minus a).dot (p.minus b) = (c.minus a).dot (p.minus a) - (b.minus a).dot (c.minus a) := by
    simp only [V3.dot, V3.minus]; grind
  have h3 : (b.minus a).dot (p.minus b) = (b.minus a).dot (p.minus a) - (b.minus a).dot (b.minus a) := by
    simp only [V3.dot, V3.minus]; grind
  have h5 : (b.minus a).dot (p.minus c) = (b.minus a).dot (p.minus a) - (b.minus a).dot (c.minus a) := by
    simp only [V3.dot, V3.minus]; grind
  have h6 : (c.minus a).dot (p.minus c) = (c.minus a).dot (p.minus a) - (c.minus a).dot (c.minus a) := by
    simp only [V3.dot, V3.minus]; grind
  -- the three signs for a place that lies `s` along the first side and `t` along the second one
  have signs (s t : Rat) : let y := (a.plus ((b.minus a).times s)).plus ((c.minus a).times t)
      let P := (b.minus a).dot (p.minus a) - s * (b.minus a).dot (b.minus a) - t * (b.minus a).dot (c.minus a)
      let Q := (c.minus a).dot (p.minus a) - s * (b.minus a).dot (c.minus a) - t * (c.minus a).dot (c.minus a)
      (p.minus y).dot (a.minus y) = -s * P - t * Q ∧ (p.minus y).dot (b.minus y) = (1 - s) * P - t * Q
        ∧ (p.minus y).dot (c.minus y) = -s * P + (1 - t) * Q := by
    simp only [V3.dot, V3.minus, V3.plus, V3.times]; refine ⟨?_, ?_, ?_⟩ <;> grind
  have place (s t : Rat) : at3 a b c ⟨1 - s - t, s, t⟩ = (a.plus ((b.minus a).times s)).plus ((c.minus a).times t) := by
    ext <;> simp only [at3, V3.plus, V3.times, V3.minus] <;> grind
  rw [h3, h4, h5, h6] at h
  generalize h1 : (b.minus a).dot (p.minus a) = d1 at h signs
  generalize h2 : (c.minus a).dot (p.minus a) = d2 at h signs
  generalize hB : (b.minus a).dot (b.minus a) = B at h signs
  generalize hC : (c.minus a).dot (c.minus a) = C at h signs
  generalize hD : (b.minus a).dot (c.minus a) = D at h signs
  have go {y : V3 Rat} (s t : Rat) (e : some y = some x) (ey : y = (a.plus ((b.minus a).times s)).plus ((c.minus a).times t))
      (s0 : 0 ≤ s) (t0 : 0 ≤ t) (st : s + t ≤ 1)
      (n1 : -s * (d1 - s * B - t * D) - t * (d2 - s * D - t * C) ≤ 0)
      (n2 : (1 - s) * (d1 - s * B - t * D) - t * (d2 - s * D - t * C) ≤ 0)
      (n3 : -s * (d1 - s * B - t * D) + (1 - t) * (d2 - s * D - t * C) ≤ 0) :
      (∃ w, In w ∧ at3 a b c w = x) ∧ ∀ w, In w → far2 p x ≤ far2 p (at3 a b c w) := by
    obtain ⟨e1, e2, e3⟩ := signs s t
    refine give e (u := ⟨1 - s - t, s, t⟩) (by simp only [In]; grind) (by rw [place, ey]) ?_ ?_ ?_
    · rw [ey, e1]; exact n1
    · rw [ey, e2]; exact n2
    · rw [ey, e3]; exact n3
  split at h
  · next k => exact go 0 0 h (by ext <;> simp only [V3.plus, V3.times] <;> grind) (by grind) (by grind) (by grind) (by grind) (by grind) (by grind)
  split at h
  · next k => exact go 1 0 h (by ext <;> simp only [V3.plus, V3.times, V3.minus] <;> grind) (by grind) (by grind) (by grind) (by grind) (by grind) (by grind)
  split at h
  · next k =>
    obtain ⟨u0, u1, eu⟩ := share (x := d1) (y := -(d1 - B)) (by grind) (by grind) (by grind)
    rw [show d1 + -(d1 - B) = d1 - (d1 - B) by grind] at *
    generalize d1 / (d1 - (d1 - B)) = s at *
    have P : d1 - s * B - 0 * D = 0 := by grind
    have Q : d2 - s * D - 0 * C ≤ 0 := sign_of_times (k := B) (by grind) (by grind)
    exact go s 0 h (by ext <;> simp only [V3.plus, V3.times, V3.minus] <;> grind) u0 (by grind) (by grind)
      (by rw [P]; grind) (by rw [P]; grind) (by rw [P]; grind)
  split at h
  · next k => exact go 0 1 h (by ext <;> simp only [V3.plus, V3.times, V3.minus] <;> grind) (by grind) (by grind) (by grind) (by grind) (by grind) (by grind)
  split at h
  · next k =>
    obtain ⟨u0, u1, eu⟩ := share (x := d2) (y := -(d2 - C)) (by grind) (by grind) (by grind)
    rw [show d2 + -(d2 - C) = d2 - (d2 - C) by grind] at *
    generalize d2 / (d2 - (d2 - C)) = t at *
    have Q : d2 - 0 * D - t * C = 0 := by grind
    have P : d1 - 0 * B - t * D ≤ 0 := sign_of_times (k := C) (by grind) (by grind)
    exact go 0 t h (by ext <;> simp only [V3.plus, V3.times, V3.minus] <;> grind) (by grind) u0 (by grind)
      (by rw [Q]; grind) (by rw [Q]; grind) (by rw [Q]; grind)
  split at h
  · next k =>
    have size : (c.minus b).dot (c.minus b) = B + C - 2 * D := by
      rw [← hB, ← hC, ← hD]; simp only [V3.dot, V3.minus]; grind
    by_cases none : B + C - 2 * D = 0
    · -- two corners in one place never come here
      have same : c = b := by
        have z := dot_self_zero (none ▸ size)
        have zx := congrArg V3.x z; have zy := congrArg V3.y z; have zz := congrArg V3.z z
        ext <;> simp only [V3.minus, V3.zero] at zx zy zz <;> grind
      subst same
      have e : d1 = d2 := by rw [← h1, ← h2]
      have f : B = D ∧ C = D := by rw [← hB, ← hC, ← hD]; exact ⟨rfl, rfl⟩
      obtain ⟨f, g⟩ := f
      subst e; rw [f, g] at *
      grind
    · obtain ⟨u0, u1, eu⟩ := share (x := d2 - D - (d1 - B)) (y := d1 - D - (d2 - C)) (by grind) (by grind) (by grind)
      rw [show d2 - D - (d1 - B) + (d1 - D - (d2 - C)) = d2 - D - (d1 - B) + (d1 - D) - (d2 - C) by grind] at u0 u1 eu
      generalize (d2 - D - (d1 - B)) / (d2 - D - (d1 - B) + (d1 - D) - (d2 - C)) = q at *
      have L : 0 < B + C - 2 * D := by grind
      have PQ : d2 - (1 - q) * D - q * C = d1 - (1 - q) * B - q * D := by grind
      have P : 0 ≤ d1 - (1 - q) * B - q * D := by
        have el : q * (B + C - 2 * D) = d2 - D - (d1 - B) := by grind
        have ep : -(d1 - (1 - q) * B - q * D) * (B + C - 2 * D)
            = -((d1 - B) * (B + C - 2 * D) + (B - D) * (q * (B + C - 2 * D))) := by grind
        have := sign_of_times (x := -(d1 - (1 - q) * B - q * D)) L (by rw [ep, el]; have := k.1; grind)
        grind
      refine go (1 - q) q h (by ext <;> simp only [V3.plus, V3.times, V3.minus] <;> grind) (by grind) u0 (by grind) ?_ ?_ ?_ <;>
        rw [PQ] <;> grind
  split at h
  · next k =>
    generalize hS : (d1 - B) * (d2 - C) - (d1 - D) * (d2 - D) + ((d1 - D) * d2 - d1 * (d2 - C)) + (d1 * (d2 - D) - (d1 - B) * d2) = S at *
    have pos : 0 < S := k.2.2.2
    have one : 1 / S * S = 1 := Rat.div_mul_cancel (by grind)
    have i0 : 0 ≤ 1 / S := by
      refine Rat.le_of_mul_le_mul_right (?_ : 0 * S ≤ 1 / S * S) pos; rw [one]; grind
    generalize 1 / S = i at *
    have P : d1 - ((d1 - D) * d2 - d1 * (d2 - C)) * i * B - (d1 * (d2 - D) - (d1 - B) * d2) * i * D = 0 := by
      have : d1 = d1 * (i * S) := by rw [one]; grind
      grind
    have Q : d2 - ((d1 - D) * d2 - d1 * (d2 - C)) * i * D - (d1 * (d2 - D) - (d1 - B) * d2) * i * C = 0 := by
      have : d2 = d2 * (i * S) := by rw [one]; grind
      grind
    refine go _ _ h rfl (Rat.mul_nonneg k.2.1 i0) (Rat.mul_nonneg k.2.2.1 i0) ?_ ?_ ?_ ?_
    · have va := Rat.mul_nonneg k.1 i0
      have : ((d1 - D) * d2 - d1 * (d2 - C)) * i + (d1 * (d2 - D) - (d1 - B) * d2) * i
          + ((d1 - B) * (d2 - C) - (d1 - D) * (d2 - D)) * i = i * S := by rw [← hS]; grind
      grind
    all_goals rw [P, Q, Rat.mul_zero, Rat.mul_zero]; decide +kernel
  · exact absurd h (by simp)

end Proofs.Spot
