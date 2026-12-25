import Proofs.Gap

/-!
The least distance of two segments, as `segment_gap2` in `crates/kernel/src/gap.rs` and `edges_apart` in `crates/check/src/mesh.rs`
work it out, over exact numbers
-/

namespace Proofs.Edges
open Proofs Proofs.Movement Proofs.Gap

/-- `f64::clamp(0.0, 1.0)` -/
def clamp (x : Rat) : Rat := if x < 0 then 0 else if 1 < x then 1 else x

/-- The products that both functions begin with: of `b - a`, `d - c` and `a - c` -/
structure Dots where
  uu : Rat
  vv : Rat
  uv : Rat
  uw : Rat
  vw : Rat
  ww : Rat

def dots (u v w : V3 Rat) : Dots := ⟨u.dot u, v.dot v, u.dot v, u.dot w, v.dot w, w.dot w⟩

/-- The squared distance of the place at `s` on the first segment from that at `t` on the second one -/
def Dots.far (m : Dots) (s t : Rat) : Rat :=
  m.ww + 2 * s * m.uw - 2 * t * m.vw + s * s * m.uu - 2 * s * t * m.uv + t * t * m.vv

def Dots.wide (m : Dots) : Rat := m.uu * m.vv - m.uv * m.uv

/-- Where the first segment is looked at first. Nearly parallel ones begin at their start. `thin` is 1e-14 in the kernel and 1e-12 in the check -/
def Dots.first (m : Dots) (thin : Rat) : Rat :=
  if thin * m.uu * m.vv < m.wide then clamp ((m.uv * m.vw - m.vv * m.uw) / m.wide) else 0

/-- What is nearest to a place of the first segment on the line of the second one -/
def Dots.beside (m : Dots) (s : Rat) : Rat := (m.uv * s + m.vw) / m.vv

/-- What is nearest to a place of the second segment on the first one -/
def Dots.across (m : Dots) (t : Rat) : Rat := if 0 < m.uu then clamp ((m.uv * t - m.uw) / m.uu) else 0

/-- `segment_gap2` -/
def Dots.segmentGap (m : Dots) (thin : Rat) : Rat :=
  let t := if 0 < m.vv then clamp (m.beside (m.first thin)) else 0
  m.far (m.across t) t

/-- `edges_apart`, for edges that are longer than nothing -/
def Dots.edgesApart (m : Dots) (thin : Rat) : Rat × Rat :=
  let p := m.first thin
  let q := m.beside p
  if q < 0 then (clamp (-m.uw / m.uu), 0) else if 1 < q then (clamp ((m.uv - m.uw) / m.uu), 1) else (p, q)

theorem clamp_in (x : Rat) : 0 ≤ clamp x ∧ clamp x ≤ 1 := by simp only [clamp]; grind

/-- `far` is the squared distance -/
theorem far_is (u v w : V3 Rat) (s t : Rat) :
    (dots u v w).far s t = ((w.plus (u.times s)).minus (v.times t)).dot ((w.plus (u.times s)).minus (v.times t)) := by
  simp only [dots, Dots.far, V3.dot, V3.plus, V3.minus, V3.times]; grind

/-- What is known of the products, whatever the segments are -/
structure Dots.Real (m : Dots) : Prop where
  uu : 0 ≤ m.uu
  vv : 0 ≤ m.vv
  any : ∀ s t, 0 ≤ s * s * m.uu - 2 * s * t * m.uv + t * t * m.vv
  no_u : m.uu = 0 → m.uv = 0 ∧ m.uw = 0
  no_v : m.vv = 0 → m.uv = 0 ∧ m.vw = 0

theorem dots_real (u v w : V3 Rat) : (dots u v w).Real where
  uu := dot_self u
  vv := dot_self v
  any s t := by
    have := dot_self ((u.times s).minus (v.times t))
    simp only [dots, V3.dot, V3.minus, V3.times] at *; grind
  no_u h := by have := dot_self_zero h; subst this; simp only [dots, V3.dot, V3.zero]; grind
  no_v h := by have := dot_self_zero h; subst this; simp only [dots, V3.dot, V3.zero]; grind

/-- The least of a parabola that opens upwards, between 0 and 1 -/
theorem lowest {A B s : Rat} (hA : 0 < A) (h0 : 0 ≤ s) (h1 : s ≤ 1) :
    let x := clamp (B / A)
    A * (x * x) - 2 * B * x ≤ A * (s * s) - 2 * B * s := by
  intro x
  have e : B / A * A = B := Rat.div_mul_cancel (by grind)
  have both : 0 ≤ (A * x - B) * (s - x) := by
    simp only [x, clamp]
    generalize B / A = q at e
    split
    · next h => have := Rat.mul_nonneg (Rat.le_of_lt hA) (by grind : 0 ≤ -q); exact Rat.mul_nonneg (by grind) (by grind)
    · split
      · next h => have := Rat.mul_nonneg (Rat.le_of_lt hA) (by grind : 0 ≤ q - 1)
                  have := Rat.mul_nonneg (by grind : 0 ≤ B - A) (by grind : 0 ≤ 1 - s); grind
      · have : A * q - B = 0 := by grind
        rw [this]; grind
  have more := Rat.mul_nonneg (Rat.le_of_lt hA) (square (s - x))
  grind

variable {m : Dots} (real : m.Real)
include real

omit real in
theorem across_in (t : Rat) : 0 ≤ m.across t ∧ m.across t ≤ 1 := by
  simp only [Dots.across]; split
  · exact clamp_in _
  · exact ⟨by decide +kernel, by decide +kernel⟩

/-- No place of the first segment is nearer to the one at `t` than `across` -/
theorem across_least {s : Rat} (t : Rat) (h0 : 0 ≤ s) (h1 : s ≤ 1) : m.far (m.across t) t ≤ m.far s t := by
  simp only [Dots.across]
  by_cases h : 0 < m.uu
  · rw [ite_eq_left h]
    have := lowest (B := m.uv * t - m.uw) h h0 h1
    simp only [Dots.far] at *; grind
  · rw [ite_eq_right h]
    have z : m.uu = 0 := by have := real.uu; grind
    obtain ⟨a, b⟩ := real.no_u z
    simp only [Dots.far, z, a, b]; grind

omit real in
/-- On the line of the second segment nothing is nearer than `beside` -/
theorem beside_least (pos : 0 < m.vv) (s t : Rat) : m.far s (m.beside s) + m.vv * ((t - m.beside s) * (t - m.beside s)) = m.far s t := by
  have e : m.beside s * m.vv = m.uv * s + m.vw := Rat.div_mul_cancel (by grind)
  generalize m.beside s = q at *
  simp only [Dots.far]; grind

/-- When the segments are not nearly parallel, `first` is the nearest place to the whole line of the second one -/
theorem first_least {thin s : Rat} (ht : 0 ≤ thin) (h : thin * m.uu * m.vv < m.wide) (h0 : 0 ≤ s) (h1 : s ≤ 1) (t : Rat) :
    0 < m.vv ∧ m.far (m.first thin) (m.beside (m.first thin)) ≤ m.far s t := by
  have w : 0 < m.wide := by
    have := Rat.mul_nonneg (Rat.mul_nonneg ht real.uu) real.vv
    grind
  have pos : 0 < m.vv := by
    refine Classical.byContradiction fun no => ?_
    have z : m.vv = 0 := by have := real.vv; grind
    have := square m.uv
    simp only [Dots.wide, z] at w; grind
  refine ⟨pos, ?_⟩
  have low := lowest (B := m.uv * m.vw - m.vv * m.uw) w h0 h1
  simp only [Dots.first, ite_eq_left h]
  simp only at low
  generalize clamp ((m.uv * m.vw - m.vv * m.uw) / m.wide) = x at *
  have a := beside_least pos s t
  have b := Rat.mul_nonneg (Rat.le_of_lt pos) (square (t - m.beside s))
  -- both lie on a parabola that is as wide as the segments are
  have on (s : Rat) : m.vv * m.far s (m.beside s) = m.ww * m.vv - m.vw * m.vw + (m.wide * (s * s) - 2 * (m.uv * m.vw - m.vv * m.uw) * s) := by
    have e : m.beside s * m.vv = m.uv * s + m.vw := Rat.div_mul_cancel (by grind)
    generalize m.beside s = q at *
    simp only [Dots.far, Dots.wide]; grind
  have : m.far x (m.beside x) ≤ m.far s (m.beside s) := by
    refine Rat.le_of_mul_le_mul_left ?_ pos
    rw [on, on]; grind
  grind

/-- Between two pairs of places the distance is never larger than at the farther one -/
theorem no_dent {s t p q k : Rat} (h0 : 0 ≤ k) (h1 : k ≤ 1) (less : m.far p q ≤ m.far s t) :
    m.far (p + k * (s - p)) (q + k * (t - q)) ≤ m.far s t := by
  have a := Rat.mul_nonneg (Rat.mul_nonneg h0 (by grind : 0 ≤ 1 - k)) (real.any (s - p) (t - q))
  have b := Rat.mul_nonneg (by grind : 0 ≤ 1 - k) (by grind : 0 ≤ m.far s t - m.far p q)
  simp only [Dots.far] at *; grind

omit real in
/-- A way from one time to another one passes everything between them -/
theorem between {x y z : Rat} (h : x < z ∧ z ≤ y ∨ y ≤ z ∧ z < x) : ∃ k, 0 ≤ k ∧ k ≤ 1 ∧ x + k * (y - x) = z := by
  have ne : y - x ≠ 0 := by grind
  have e : (z - x) / (y - x) * (y - x) = z - x := Rat.div_mul_cancel ne
  generalize (z - x) / (y - x) = k at e
  refine ⟨k, ?_, ?_, by grind⟩
  · refine Classical.byContradiction fun no => ?_
    rcases h with h | h
    · have := Rat.mul_lt_mul_of_pos_right (by grind : k < 0) (by grind : 0 < y - x); grind
    · have := Rat.mul_lt_mul_of_pos_right (by grind : k < 0) (by grind : 0 < x - y); grind
  · refine Classical.byContradiction fun no => ?_
    rcases h with h | h
    · have := Rat.mul_lt_mul_of_pos_right (by grind : 1 < k) (by grind : 0 < y - x); grind
    · have := Rat.mul_lt_mul_of_pos_right (by grind : 1 < k) (by grind : 0 < x - y); grind

/-- **Segments that are not nearly parallel: no two places are closer than what comes out.** `s t` are any two places, `x y` those that come out.
All that is asked of these is what both functions do -/
theorem least_when_wide {thin s t x y : Rat} (ht : 0 ≤ thin) (h : thin * m.uu * m.vv < m.wide)
    (s0 : 0 ≤ s) (s1 : s ≤ 1) (t0 : 0 ≤ t) (t1 : t ≤ 1)
    (below : m.beside (m.first thin) < 0 → ∀ r, 0 ≤ r → r ≤ 1 → m.far x y ≤ m.far r 0)
    (above : 1 < m.beside (m.first thin) → ∀ r, 0 ≤ r → r ≤ 1 → m.far x y ≤ m.far r 1)
    (inside : 0 ≤ m.beside (m.first thin) → m.beside (m.first thin) ≤ 1 → m.far x y ≤ m.far (m.first thin) (m.beside (m.first thin))) :
    m.far x y ≤ m.far s t := by
  obtain ⟨pos, best⟩ := first_least real ht h s0 s1 t
  have fin : 0 ≤ m.first thin ∧ m.first thin ≤ 1 := by simp only [Dots.first, ite_eq_left h]; exact clamp_in _
  generalize m.first thin = p at *
  generalize m.beside p = q at *
  have on {z : Rat} (hz : q < z ∧ z ≤ t ∨ t ≤ z ∧ z < q) : ∃ r, 0 ≤ r ∧ r ≤ 1 ∧ m.far r z ≤ m.far s t := by
    obtain ⟨k, k0, k1, e⟩ := between hz
    refine ⟨p + k * (s - p), ?_, ?_, ?_⟩
    · have := Rat.mul_nonneg k0 s0; have := Rat.mul_nonneg (by grind : 0 ≤ 1 - k) fin.1; grind
    · have := Rat.mul_nonneg k0 (by grind : 0 ≤ 1 - s); have := Rat.mul_nonneg (by grind : 0 ≤ 1 - k) (by grind : 0 ≤ 1 - p); grind
    · have := no_dent real k0 k1 best
      rwa [e] at this
  rcases (by grind : q < 0 ∨ 1 < q ∨ 0 ≤ q ∧ q ≤ 1) with c | c | c
  · obtain ⟨r, r0, r1, l⟩ := on (Or.inl ⟨c, t0⟩)
    exact Rat.le_trans (below c r r0 r1) l
  · obtain ⟨r, r0, r1, l⟩ := on (Or.inr ⟨t1, c⟩)
    exact Rat.le_trans (above c r r0 r1) l
  · exact Rat.le_trans (inside c.1 c.2) best

/-- **Nearly parallel segments: it is off by no more than the angle that counts as none.** For any two places `s t` there are two that are no closer
than what comes out, and that lie almost as far apart as `s t`: the way between them differs by `off`, whose square is at most `thin` of that of the
first segment. Parallel ones have no difference at all -/
theorem least_when_thin {thin s t x y : Rat} (h : ¬ thin * m.uu * m.vv < m.wide) (pos : 0 < m.vv)
    (s0 : 0 ≤ s) (s1 : s ≤ 1) (t0 : 0 ≤ t) (t1 : t ≤ 1)
    (below : m.beside 0 < 0 → ∀ r, 0 ≤ r → r ≤ 1 → m.far x y ≤ m.far r 0)
    (above : 1 < m.beside 0 → ∀ r, 0 ≤ r → r ≤ 1 → m.far x y ≤ m.far r 1)
    (inside : 0 ≤ m.beside 0 → m.beside 0 ≤ 1 → m.far x y ≤ m.far 0 (m.beside 0)) :
    ∃ p q, m.far x y ≤ m.far p q
      ∧ (p - s) * (p - s) * m.uu - 2 * (p - s) * (q - t) * m.uv + (q - t) * (q - t) * m.vv ≤ thin * m.uu
      ∧ (m.wide = 0 → (p - s) * (p - s) * m.uu - 2 * (p - s) * (q - t) * m.uv + (q - t) * (q - t) * m.vv = 0) := by
  have e : m.uv / m.vv * m.vv = m.uv := Rat.div_mul_cancel (by grind)
  generalize m.uv / m.vv = g at e
  -- both places go back along the second segment as far as the first one goes
  have moved {k : Rat} (k0 : 0 ≤ k) (k1 : k ≤ 1) :
      m.vv * (k * k * m.uu - 2 * k * (k * g) * m.uv + (k * g) * (k * g) * m.vv) = k * k * m.wide
      ∧ m.vv * (k * k * m.uu - 2 * k * (k * g) * m.uv + (k * g) * (k * g) * m.vv) ≤ m.vv * (thin * m.uu) := by
    have a : m.vv * (k * k * m.uu - 2 * k * (k * g) * m.uv + (k * g) * (k * g) * m.vv) = k * k * m.wide := by
      simp only [Dots.wide]; rw [← e]; grind
    refine ⟨a, ?_⟩
    rw [a]
    have small := square_le k0 k1
    have w : 0 ≤ m.wide := by
      have := real.any m.vv m.uv
      refine Rat.le_of_mul_le_mul_left (?_ : m.vv * 0 ≤ m.vv * m.wide) pos
      simp only [Dots.wide]; grind
    have := Rat.mul_le_mul_of_nonneg_right small w
    grind
  have give {k p q : Rat} (k0 : 0 ≤ k) (k1 : k ≤ 1) (ep : p = s - k) (eq : q = t - k * g) (l : m.far x y ≤ m.far p q) :
      ∃ p q, m.far x y ≤ m.far p q
        ∧ (p - s) * (p - s) * m.uu - 2 * (p - s) * (q - t) * m.uv + (q - t) * (q - t) * m.vv ≤ thin * m.uu
        ∧ (m.wide = 0 → (p - s) * (p - s) * m.uu - 2 * (p - s) * (q - t) * m.uv + (q - t) * (q - t) * m.vv = 0) := by
    obtain ⟨a, b⟩ := moved k0 k1
    have same : (p - s) * (p - s) * m.uu - 2 * (p - s) * (q - t) * m.uv + (q - t) * (q - t) * m.vv
        = k * k * m.uu - 2 * k * (k * g) * m.uv + (k * g) * (k * g) * m.vv := by subst ep eq; grind
    refine ⟨p, q, l, ?_, ?_⟩
    · rw [same]; exact Rat.le_of_mul_le_mul_left b pos
    · intro z
      rw [same]
      rw [z] at a
      rcases Rat.mul_eq_zero.mp (by grind : m.vv * (k * k * m.uu - 2 * k * (k * g) * m.uv + (k * g) * (k * g) * m.vv) = 0) with h | h
      · grind
      · exact h
  have line (q : Rat) := beside_least pos 0 q
  generalize m.beside 0 = b at *
  -- where the second place leaves its segment, both stop
  have stop {z : Rat} (hz : t - s * g < z ∧ z ≤ t ∨ t ≤ z ∧ z < t - s * g) (l : ∀ r, 0 ≤ r → r ≤ 1 → m.far x y ≤ m.far r z) :
      ∃ p q, m.far x y ≤ m.far p q
        ∧ (p - s) * (p - s) * m.uu - 2 * (p - s) * (q - t) * m.uv + (q - t) * (q - t) * m.vv ≤ thin * m.uu
        ∧ (m.wide = 0 → (p - s) * (p - s) * m.uu - 2 * (p - s) * (q - t) * m.uv + (q - t) * (q - t) * m.vv = 0) := by
    obtain ⟨k, k0, k1, ek⟩ := between hz
    have a := Rat.mul_nonneg k0 s0
    have b := Rat.mul_nonneg (by grind : 0 ≤ 1 - k) s0
    exact give (k := (1 - k) * s) b (by grind) rfl (q := z) (by grind) (l _ (by grind) (by grind))
  have nearer {z : Rat} (hz : b ≤ z ∧ z ≤ t - s * g ∨ t - s * g ≤ z ∧ z ≤ b) : m.far 0 z ≤ m.far 0 (t - s * g) := by
    have a := line z; have c := line (t - s * g)
    have : (z - b) * (z - b) ≤ (t - s * g - b) * (t - s * g - b) := by
      rcases hz with hz | hz
      · exact square_le (by grind) (by grind)
      · have := square_le (by grind : 0 ≤ b - z) (by grind : b - z ≤ b - (t - s * g)); grind
    have := Rat.mul_le_mul_of_nonneg_left this (Rat.le_of_lt pos)
    grind
  rcases (by grind : b < 0 ∨ 1 < b ∨ 0 ≤ b ∧ b ≤ 1) with c | c | c
  · by_cases low : t - s * g < 0
    · exact stop (Or.inl ⟨low, t0⟩) (below c)
    · exact give s0 s1 (by grind) rfl (Rat.le_trans (below c 0 (by grind) (by grind)) (nearer (Or.inl ⟨by grind, by grind⟩)))
  · by_cases high : 1 < t - s * g
    · exact stop (Or.inr ⟨t1, high⟩) (above c)
    · exact give s0 s1 (by grind) rfl (Rat.le_trans (above c 0 (by grind) (by grind)) (nearer (Or.inr ⟨by grind, by grind⟩)))
  · refine give s0 s1 (p := 0) (by grind) rfl (Rat.le_trans (inside c.1 c.2) ?_)
    have := line (t - s * g)
    have := Rat.mul_nonneg (Rat.le_of_lt pos) (square (t - s * g - b))
    grind

omit real in
/-- The two places differ from two others by a way that is no longer than `off` -/
theorem near_by {u v w : V3 Rat} {s t p q r off : Rat} (hr : 0 ≤ r) (ho : 0 ≤ off) (h : (dots u v w).far s t ≤ r * r)
    (k : (p - s) * (p - s) * u.dot u - 2 * (p - s) * (q - t) * u.dot v + (q - t) * (q - t) * v.dot v ≤ off * off) :
    (dots u v w).far p q ≤ (r + off) * (r + off) := by
  rw [far_is] at h
  have e : ((u.times (p - s)).minus (v.times (q - t))).dot ((u.times (p - s)).minus (v.times (q - t)))
      = (p - s) * (p - s) * u.dot u - 2 * (p - s) * (q - t) * u.dot v + (q - t) * (q - t) * v.dot v := by
    simp only [V3.dot, V3.minus, V3.times]; grind
  rw [← e] at k
  have both := dot_le hr ho h k
  have sum : (dots u v w).far p q = ((w.plus (u.times s)).minus (v.times t)).dot ((w.plus (u.times s)).minus (v.times t))
      + 2 * ((w.plus (u.times s)).minus (v.times t)).dot ((u.times (p - s)).minus (v.times (q - t)))
      + ((u.times (p - s)).minus (v.times (q - t))).dot ((u.times (p - s)).minus (v.times (q - t))) := by
    rw [far_is]; simp only [V3.dot, V3.minus, V3.plus, V3.times]; grind
  rw [sum]; grind

omit real in
/-- What both functions have in common proves both. `x y` are the places that come out -/
theorem least {u v w : V3 Rat} {thin s t x y r off : Rat} (ht : 0 ≤ thin)
    (s0 : 0 ≤ s) (s1 : s ≤ 1) (t0 : 0 ≤ t) (t1 : t ≤ 1) (hr : 0 ≤ r) (h : (dots u v w).far s t ≤ r * r)
    (ho : 0 ≤ off) (wide : thin * u.dot u ≤ off * off ∨ thin * u.dot u * v.dot v < (dots u v w).wide ∨ (dots u v w).wide = 0)
    (pos : 0 < v.dot v)
    (below : (dots u v w).beside ((dots u v w).first thin) < 0 → ∀ r, 0 ≤ r → r ≤ 1 → (dots u v w).far x y ≤ (dots u v w).far r 0)
    (above : 1 < (dots u v w).beside ((dots u v w).first thin) → ∀ r, 0 ≤ r → r ≤ 1 → (dots u v w).far x y ≤ (dots u v w).far r 1)
    (inside : 0 ≤ (dots u v w).beside ((dots u v w).first thin) → (dots u v w).beside ((dots u v w).first thin) ≤ 1 →
      (dots u v w).far x y ≤ (dots u v w).far ((dots u v w).first thin) ((dots u v w).beside ((dots u v w).first thin))) :
    (dots u v w).far x y ≤ (r + off) * (r + off) := by
  have real := dots_real u v w
  by_cases c : thin * (dots u v w).uu * (dots u v w).vv < (dots u v w).wide
  · have a := least_when_wide real ht c s0 s1 t0 t1 below above inside
    have := square_le hr (by grind : r ≤ r + off)
    grind
  · have z : (dots u v w).first thin = 0 := by simp only [Dots.first, ite_eq_right c]
    rw [z] at below above inside
    obtain ⟨p, q, l, small, none⟩ := least_when_thin real c pos s0 s1 t0 t1 below above inside
    rcases wide with k | k | k
    · exact Rat.le_trans l (near_by hr ho h (Rat.le_trans small k))
    · exact absurd k c
    · have := near_by (off := 0) hr (by decide +kernel) h (by have := none k; simp only [dots] at this; rw [this]; decide +kernel)
      have := square_le hr (by grind : r ≤ r + off)
      grind

omit real in
/-- **`segment_gap2` tells the distance of two places that are on the segments** -/
theorem segment_gap_is_there (u v w : V3 Rat) (thin : Rat) :
    ∃ s t, 0 ≤ s ∧ s ≤ 1 ∧ 0 ≤ t ∧ t ≤ 1 ∧ (dots u v w).segmentGap thin = (dots u v w).far s t := by
  refine ⟨_, _, (across_in _).1, (across_in _).2, ?_, ?_, rfl⟩ <;> split <;>
    first | exact (clamp_in _).1 | exact (clamp_in _).2 | decide +kernel

omit real in
/-- **And no two places of the segments are closer**, but for `off` where they are nearly parallel: with `thin` as 1e-14 that is a ten-millionth of the
length of the first segment. It is nothing for all others, for parallel ones, and for those that are only a point -/
theorem segment_gap_least {u v w : V3 Rat} {thin s t r off : Rat} (ht : 0 ≤ thin)
    (s0 : 0 ≤ s) (s1 : s ≤ 1) (t0 : 0 ≤ t) (t1 : t ≤ 1) (hr : 0 ≤ r) (h : (dots u v w).far s t ≤ r * r)
    (ho : 0 ≤ off) (wide : thin * u.dot u ≤ off * off ∨ thin * u.dot u * v.dot v < (dots u v w).wide ∨ (dots u v w).wide = 0) :
    (dots u v w).segmentGap thin ≤ (r + off) * (r + off) := by
  have real := dots_real u v w
  simp only [Dots.segmentGap]
  by_cases pos : 0 < (dots u v w).vv
  · rw [ite_eq_left pos]
    refine least ht s0 s1 t0 t1 hr h ho wide pos ?_ ?_ ?_
    · intro c r r0 r1
      rw [show clamp ((dots u v w).beside ((dots u v w).first thin)) = 0 by simp only [clamp, ite_eq_left c]]
      exact across_least real 0 r0 r1
    · intro c r r0 r1
      rw [show clamp ((dots u v w).beside ((dots u v w).first thin)) = 1 by simp only [clamp]; grind]
      exact across_least real 1 r0 r1
    · intro c d
      rw [show clamp ((dots u v w).beside ((dots u v w).first thin)) = (dots u v w).beside ((dots u v w).first thin) by simp only [clamp]; grind]
      refine across_least real _ ?_ ?_ <;> simp only [Dots.first] <;> split <;>
        first | exact (clamp_in _).1 | exact (clamp_in _).2 | decide +kernel
  · rw [ite_eq_right pos]
    have z : (dots u v w).vv = 0 := by have := real.vv; grind
    obtain ⟨a, b⟩ := real.no_v z
    have same : (dots u v w).far s 0 = (dots u v w).far s t := by simp only [Dots.far, z, a, b]; grind
    have := across_least real 0 s0 s1
    have := square_le hr (by grind : r ≤ r + off)
    grind

omit real in
/-- **`edges_apart` tells two places that are on the edges, and no others are closer**, but for a millionth of the first edge where they are nearly
parallel, as `thin` is 1e-12 there -/
theorem edges_apart_least {u v w : V3 Rat} {thin s t r off : Rat} (ht : 0 ≤ thin) (long : 0 < u.dot u) (pos : 0 < v.dot v)
    (s0 : 0 ≤ s) (s1 : s ≤ 1) (t0 : 0 ≤ t) (t1 : t ≤ 1) (hr : 0 ≤ r) (h : (dots u v w).far s t ≤ r * r)
    (ho : 0 ≤ off) (wide : thin * u.dot u ≤ off * off ∨ thin * u.dot u * v.dot v < (dots u v w).wide ∨ (dots u v w).wide = 0) :
    let x := (dots u v w).edgesApart thin
    (dots u v w).far x.1 x.2 ≤ (r + off) * (r + off) ∧ 0 ≤ x.1 ∧ x.1 ≤ 1 ∧ 0 ≤ x.2 ∧ x.2 ≤ 1 := by
  intro x
  have real := dots_real u v w
  have fin : 0 ≤ (dots u v w).first thin ∧ (dots u v w).first thin ≤ 1 := by
    simp only [Dots.first]; split
    · exact clamp_in _
    · decide +kernel
  have low : (dots u v w).beside ((dots u v w).first thin) < 0 → x = ((dots u v w).across 0, 0) := by
    intro c
    have e : (dots u v w).uv * 0 - (dots u v w).uw = -(dots u v w).uw := by grind
    simp only [x, Dots.edgesApart, ite_eq_left c, Dots.across, ite_eq_left (show 0 < (dots u v w).uu from long), e]
  have high : 1 < (dots u v w).beside ((dots u v w).first thin) → x = ((dots u v w).across 1, 1) := by
    intro c
    have e : (dots u v w).uv * 1 - (dots u v w).uw = (dots u v w).uv - (dots u v w).uw := by grind
    simp only [x, Dots.edgesApart, ite_eq_right (by grind : ¬ (dots u v w).beside ((dots u v w).first thin) < 0), ite_eq_left c, Dots.across,
      ite_eq_left (show 0 < (dots u v w).uu from long), e]
  have mid : 0 ≤ (dots u v w).beside ((dots u v w).first thin) → (dots u v w).beside ((dots u v w).first thin) ≤ 1 →
      x = ((dots u v w).first thin, (dots u v w).beside ((dots u v w).first thin)) := by
    intro c d
    simp only [x, Dots.edgesApart, ite_eq_right (by grind : ¬ (dots u v w).beside ((dots u v w).first thin) < 0),
      ite_eq_right (by grind : ¬ 1 < (dots u v w).beside ((dots u v w).first thin))]
  refine ⟨least ht s0 s1 t0 t1 hr h ho wide pos ?_ ?_ ?_, ?_⟩
  · intro c r r0 r1; rw [low c]; exact across_least real 0 r0 r1
  · intro c r r0 r1; rw [high c]; exact across_least real 1 r0 r1
  · intro c d; rw [mid c d]; grind
  · rcases (by grind : (dots u v w).beside ((dots u v w).first thin) < 0 ∨ 1 < (dots u v w).beside ((dots u v w).first thin)
      ∨ 0 ≤ (dots u v w).beside ((dots u v w).first thin) ∧ (dots u v w).beside ((dots u v w).first thin) ≤ 1) with c | c | c
    · rw [low c]; exact ⟨(across_in _).1, (across_in _).2, (by decide +kernel : (0 : Rat) ≤ 0), (by decide +kernel : (0 : Rat) ≤ 1)⟩
    · rw [high c]; exact ⟨(across_in _).1, (across_in _).2, (by decide +kernel : (0 : Rat) ≤ 1), (by decide +kernel : (1 : Rat) ≤ 1)⟩
    · rw [mid c.1 c.2]; exact ⟨fin.1, fin.2, c.1, c.2⟩

/-- The allowance is needed: two segments of a length of 1 that cross in their middle at a very small angle. What comes out is above zero -/
example : (dots ⟨1, 0, 0⟩ ⟨1, 1/100000000, 0⟩ ⟨0, 1/200000000, 0⟩).segmentGap (1/100000000000000) > 0
    ∧ (dots ⟨1, 0, 0⟩ ⟨1, 1/100000000, 0⟩ ⟨0, 1/200000000, 0⟩).far (1/2) (1/2) = 0 := by decide +kernel

end Proofs.Edges
