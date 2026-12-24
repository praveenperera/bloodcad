import Proofs.Judge

/-!
How far flat facets lie from the round surface that they stand for, and what is left of a gap between two parts after facets and after the
32-bit numbers of a file

`Tolerance::facets` in `crates/kernel/src/tolerance.rs` picks the steps of a circle, and `revolve_with` in `crates/kernel/src/sweep/revolve.rs`
makes the triangles. Both use a sine, a cosine and an arc cosine, which are no fractions, so a direction here is any two numbers whose squares
are 1 together. That `facets` picks steps whose chord is short enough is not proven, and a test tries it
-/

namespace Proofs.Facets
open Proofs Proofs.Movement Proofs.Gap Proofs.Triangles Proofs.Judge

/-- Where a place between corners of one distance `r` from the middle lies: closer by what the sides are long -/
theorem in_ball {a b c w : V3 Rat} {rr : Rat} (hw : In w) (ha : a.dot a = rr) (hb : b.dot b = rr) (hc : c.dot c = rr) :
    (at3 a b c w).dot (at3 a b c w) = rr - (w.x * w.y * far2 a b + w.y * w.z * far2 b c + w.z * w.x * far2 c a) := by
  have e : w.x = 1 - w.y - w.z := by have := hw.2.2.2; grind
  have ab : a.dot b = rr - far2 a b / 2 := by simp only [far2, V3.dot, V3.minus] at *; grind
  have bc : b.dot c = rr - far2 b c / 2 := by simp only [far2, V3.dot, V3.minus] at *; grind
  have ca : c.dot a = rr - far2 c a / 2 := by simp only [far2, V3.dot, V3.minus] at *; grind
  have whole : (at3 a b c w).dot (at3 a b c w) = w.x * w.x * a.dot a + w.y * w.y * b.dot b + w.z * w.z * c.dot c
      + 2 * w.x * w.y * a.dot b + 2 * w.y * w.z * b.dot c + 2 * w.z * w.x * c.dot a := by
    simp only [at3, V3.plus, V3.times, V3.dot]; grind
  rw [whole, ha, hb, hc, ab, bc, ca, e]; grind

/-- **A facet whose corners lie on a ball is all inside of it**, and no deeper than its longest side `long` says: a third of its square is what the
square of the distance from the middle may lose -/
theorem facet_of_ball {a b c w : V3 Rat} {rr long : Rat} (hw : In w) (ha : a.dot a = rr) (hb : b.dot b = rr) (hc : c.dot c = rr)
    (h1 : far2 a b ≤ long) (h2 : far2 b c ≤ long) (h3 : far2 c a ≤ long) :
    (at3 a b c w).dot (at3 a b c w) ≤ rr ∧ rr - long / 3 ≤ (at3 a b c w).dot (at3 a b c w) := by
  rw [in_ball hw ha hb hc]
  obtain ⟨x0, y0, z0, one⟩ := hw
  have xy := Rat.mul_nonneg x0 y0; have yz := Rat.mul_nonneg y0 z0; have zx := Rat.mul_nonneg z0 x0
  have pos (u v : V3 Rat) : 0 ≤ far2 u v := dot_self _
  have a1 := Rat.mul_nonneg xy (pos a b); have a2 := Rat.mul_nonneg yz (pos b c); have a3 := Rat.mul_nonneg zx (pos c a)
  have b1 := Rat.mul_le_mul_of_nonneg_left h1 xy; have b2 := Rat.mul_le_mul_of_nonneg_left h2 yz
  have b3 := Rat.mul_le_mul_of_nonneg_left h3 zx
  -- three weights that are 1 together have products of at most a third together
  have third : w.x * w.y + w.y * w.z + w.z * w.x ≤ 1 / 3 := by
    have := square (w.x - w.y); have := square (w.y - w.z); have := square (w.z - w.x)
    have : (w.x + w.y + w.z) * (w.x + w.y + w.z) = 1 := by rw [one]; decide +kernel
    grind
  have := Rat.mul_le_mul_of_nonneg_right third (Rat.le_trans (pos a b) h1)
  grind

/-- **A step of a circle**: every place between two corners at the distance `r` lies inside, and no deeper than the middle between them -/
theorem chord {a b : V3 Rat} {rr t : Rat} (h0 : 0 ≤ t) (h1 : t ≤ 1) (ha : a.dot a = rr) (hb : b.dot b = rr) :
    (on a b t).dot (on a b t) ≤ rr ∧ (on a b (1/2)).dot (on a b (1/2)) ≤ (on a b t).dot (on a b t) := by
  have all (t : Rat) : (on a b t).dot (on a b t) = rr - t * (1 - t) * far2 a b := by
    simp only [on, far2, V3.dot, V3.minus, V3.plus, V3.times] at *; grind
  have pos : 0 ≤ far2 a b := dot_self _
  have m := Rat.mul_nonneg (Rat.mul_nonneg h0 (by grind : 0 ≤ 1 - t)) pos
  have half := Rat.mul_nonneg (square (t - 1/2)) pos
  rw [all, all]; grind

/-- The three corners of half a facet of a turned profile: two places of the profile, with their radius and height, in two directions -/
def turnedPlace (radius height x y : Rat) : V3 Rat := ⟨radius * x, radius * y, height⟩

/-- **The facets of a turned profile.** `w` is a place in the triangle of a profile side from `(r, h)` to `(s, k)`, which is turned from the direction
`(x, y)` to `(u, v)`. It has the height of a place on that side, and is closer to the axis than that, but by no more than the step of a circle
of that radius. The two errors are apart: the side leaves its curve in one direction, and the step in the other one. So a ball or a ring is off
by twice the tolerance at most (`round_twice`), and a cylinder or a cone by once -/
theorem turned_facet {r h s k x y u v : Rat} {w : V3 Rat} (hw : In w) (hr : 0 ≤ r) (hs : 0 ≤ s) (e1 : x * x + y * y = 1) (e2 : u * u + v * v = 1) :
    let p := at3 (turnedPlace r h x y) (turnedPlace r h u v) (turnedPlace s k u v) w
    let radius := r + (s - r) * w.z
    let half := ((x + u) * (x + u) + (y + v) * (y + v)) / 4
    p.z = h + (k - h) * w.z ∧ p.x * p.x + p.y * p.y ≤ radius * radius ∧ half * (radius * radius) ≤ p.x * p.x + p.y * p.y := by
  intro p radius half
  obtain ⟨x0, y0, z0, one⟩ := hw
  have e : w.y = 1 - w.x - w.z := by grind
  -- how much of each direction is in it
  let a := r * w.x
  let b := r * w.y + s * w.z
  have ha : 0 ≤ a := Rat.mul_nonneg hr x0
  have hb : 0 ≤ b := by have := Rat.mul_nonneg hr y0; have := Rat.mul_nonneg hs z0; simp only [b]; grind
  have sum : radius = a + b := by simp only [radius, a, b, e]; grind
  have px : p.x = a * x + b * u := by simp only [p, a, b, at3, turnedPlace, V3.plus, V3.times]; grind
  have py : p.y = a * y + b * v := by simp only [p, a, b, at3, turnedPlace, V3.plus, V3.times]; grind
  -- how far both directions point the same way
  generalize hq : x * u + y * v = q
  have q1 : 0 ≤ 1 - q := by have := square (x - u); have := square (y - v); grind
  have len : (a * x + b * u) * (a * x + b * u) + (a * y + b * v) * (a * y + b * v)
      = a * a * (x * x + y * y) + b * b * (u * u + v * v) + 2 * (a * b) * (x * u + y * v) := by grind
  have eh : half = (1 + q) / 2 := by simp only [half]; grind
  have m := Rat.mul_nonneg (Rat.mul_nonneg ha hb) q1
  have n := Rat.mul_nonneg (square (a - b)) q1
  refine ⟨by simp only [p, at3, turnedPlace, V3.plus, V3.times, e]; grind, ?_, ?_⟩
  · rw [px, py, sum, len, e1, e2, hq]; grind
  · rw [px, py, sum, len, e1, e2, hq, eh]; grind

/-- What `facets` asks for: the middle of a step is no less than `radius - chord` from the axis -/
theorem step_is_close {half radius chord p : Rat} (hc : chord ≤ radius) (h : (radius - chord) * (radius - chord) ≤ half * (radius * radius))
    (hp : 0 ≤ p) (low : half * (radius * radius) ≤ p * p) : radius - chord ≤ p := by
  refine Classical.byContradiction fun no => ?_
  have a := Rat.mul_le_mul_of_nonneg_right (by grind : p ≤ radius - chord) hp
  have b := Rat.mul_lt_mul_of_pos_left (by grind : p < radius - chord) (by grind : 0 < radius - chord)
  grind

/-- **A round body with a curved profile is off by twice the tolerance at most.** A place of a facet has the height `z` and is `near_` from the axis,
which `turned_facet` and `step_is_close` bring within `one` of `far`, the distance of a place on a side of the profile. That side lies within `two` of its
curve, here at the place with the distance `radius` and the height `up`. Then the surface that the curve makes when it is turned is that near -/
theorem round_twice {x y z near_ far radius up one two : Rat} (h0 : 0 ≤ near_) (len : near_ * near_ = x * x + y * y)
    (step : far - near_ ≤ one) (inside : near_ ≤ far) (t0 : 0 ≤ two)
    (side : (far - radius) * (far - radius) + (z - up) * (z - up) ≤ two * two) :
    ∃ u v, u * u + v * v = 1 ∧ Near ⟨x, y, z⟩ (turnedPlace radius up u v) (one + two) := by
  obtain ⟨u, v, dir, ex, ey⟩ : ∃ u v : Rat, u * u + v * v = 1 ∧ x = near_ * u ∧ y = near_ * v := by
    rcases (by grind : near_ = 0 ∨ 0 < near_) with e | pos
    · have a := square x; have b := square y
      have zero {w : Rat} (h : w * w = 0) : w = 0 := by rcases Rat.mul_eq_zero.mp h with h | h <;> exact h
      exact ⟨1, 0, by decide +kernel, by have := zero (w := x) (by grind); grind, by have := zero (w := y) (by grind); grind⟩
    · have one : 1 / near_ * near_ = 1 := Rat.div_mul_cancel (by grind)
      exact ⟨x * (1 / near_), y * (1 / near_), by grind, by grind, by grind⟩
  refine ⟨u, v, dir, ?_⟩
  have first : Near ⟨x, y, z⟩ (turnedPlace far z u v) one := by
    refine ⟨by grind, ?_⟩
    have e : (V3.minus ⟨x, y, z⟩ (turnedPlace far z u v)).dot (V3.minus ⟨x, y, z⟩ (turnedPlace far z u v))
        = (far - near_) * (far - near_) * (u * u + v * v) := by
      simp only [turnedPlace, V3.dot, V3.minus, ex, ey]; grind
    rw [e, dir, Rat.mul_one]
    exact square_le (by grind) step
  have second : Near (turnedPlace far z u v) (turnedPlace radius up u v) two := by
    refine ⟨t0, ?_⟩
    have e : ((turnedPlace far z u v).minus (turnedPlace radius up u v)).dot ((turnedPlace far z u v).minus (turnedPlace radius up u v))
        = (far - radius) * (far - radius) * (u * u + v * v) + (z - up) * (z - up) := by
      simp only [turnedPlace, V3.dot, V3.minus]; grind
    rw [e, dir, Rat.mul_one]
    exact side
  exact first.next second

/-- **What facets leave of a gap.** Each place of a part of facets is near a place of the exact part. When the exact parts are `gap` apart, those of
facets are so but for both errors -/
theorem gap_of_facets {A B A' B' : V3 Rat → Prop} {gap one two : Rat} (apart : ∀ a b, A a → B b → ¬ Near a b gap)
    (ha : ∀ x, A' x → ∃ a, A a ∧ Near a x one) (hb : ∀ y, B' y → ∃ b, B b ∧ Near b y two) :
    ∀ x y, A' x → B' y → ¬ Near x y (gap - one - two) := by
  intro x y hx hy h
  obtain ⟨a, ia, na⟩ := ha x hx
  obtain ⟨b, ib, nb⟩ := hb y hy
  exact apart a b ia ib (((na.next h).next nb.back).wide (by grind))

/-- **A round pin in a round hole** keeps its gap but for the error of the hole alone, since the facets of the pin lie inside of it. `m` is the middle
of both -/
theorem pin_in_hole {m x y : V3 Rat} {pin hole chord gap : Rat} (h : pin + gap ≤ hole) (hx : Near x m pin)
    (hy : ∀ d, d < hole - chord → ¬ Near y m d) : ∀ d, d < gap - chord → ¬ Near y x d := by
  intro d less n
  exact hy (d + pin) (by grind) (n.next hx)

/-- A place of a triangle moves no farther than its corners do -/
theorem moved_with_corners {a b c a' b' c' w : V3 Rat} {r : Rat} (hw : In w) (h1 : Near a a' r) (h2 : Near b b' r) (h3 : Near c c' r) :
    Near (at3 a b c w) (at3 a' b' c' w) r := by
  have go := dot_le h1.1 h1.1 h1.2 h2.2
  have go2 := dot_le h1.1 h1.1 h1.2 h3.2
  have go3 := dot_le h1.1 h1.1 h2.2 h3.2
  refine ⟨h1.1, ?_⟩
  have way : (at3 a b c w).minus (at3 a' b' c' w) = at3 (a.minus a') (b.minus b') (c.minus c') w := by
    ext <;> simp only [at3, V3.plus, V3.times, V3.minus] <;> grind
  rw [way]
  have hr := h1.1
  have h1 := h1.2; have h2 := h2.2; have h3 := h3.2
  generalize a.minus a' = x at *
  generalize b.minus b' = y at *
  generalize c.minus c' = z at *
  obtain ⟨t1, t2, t3, sum⟩ := hw
  have whole : (at3 x y z w).dot (at3 x y z w) = w.x * w.x * x.dot x + w.y * w.y * y.dot y + w.z * w.z * z.dot z
      + 2 * (w.x * w.y) * x.dot y + 2 * (w.x * w.z) * x.dot z + 2 * (w.y * w.z) * y.dot z := by
    simp only [at3, V3.plus, V3.times, V3.dot]; grind
  have a1 := Rat.mul_le_mul_of_nonneg_left h1 (Rat.mul_nonneg t1 t1)
  have a2 := Rat.mul_le_mul_of_nonneg_left h2 (Rat.mul_nonneg t2 t2)
  have a3 := Rat.mul_le_mul_of_nonneg_left h3 (Rat.mul_nonneg t3 t3)
  have a4 := Rat.mul_le_mul_of_nonneg_left go (Rat.mul_nonneg t1 t2)
  have a5 := Rat.mul_le_mul_of_nonneg_left go2 (Rat.mul_nonneg t1 t3)
  have a6 := Rat.mul_le_mul_of_nonneg_left go3 (Rat.mul_nonneg t2 t3)
  have all : w.x * w.x * (r * r) + w.y * w.y * (r * r) + w.z * w.z * (r * r) + 2 * (w.x * w.y * (r * r)) + 2 * (w.x * w.z * (r * r))
      + 2 * (w.y * w.z * (r * r)) = (w.x + w.y + w.z) * (w.x + w.y + w.z) * (r * r) := by grind
  rw [sum] at all
  rw [whole]; grind

/-- `y` is what a file holds for `x`: no multiple of `step` is closer, as all of those are 32-bit numbers up to `2 ^ 24` steps -/
def InFile (step x y : Rat) : Prop := ∀ m : Int, (y - x).abs ≤ ((m : Rat) * step - x).abs

theorem in_file_close {step x y : Rat} (hs : 0 < step) (h : InFile step x y) : (y - x).abs ≤ step / 2 := by
  have k := h (x / step + 1/2).floor
  have e : x / step * step = x := Rat.div_mul_cancel (by grind)
  generalize x / step = q at *
  have a := Rat.floor_le (q + 1/2)
  have b : q + 1/2 < ((q + 1/2).floor : Rat) + 1 := by
    have := Rat.lt_floor_add_one (q + 1/2)
    rwa [Rat.intCast_add] at this
  generalize ((q + 1/2).floor : Rat) = m at *
  have a := Rat.mul_le_mul_of_nonneg_right a (Rat.le_of_lt hs)
  have b := Rat.mul_lt_mul_of_pos_right b hs
  refine Rat.le_trans k ?_
  simp only [Rat.abs]; grind

/-- A corner moves by the square root of three halves of a step at most. `off` is anything not below that -/
theorem corner_in_file {step off : Rat} {p q : V3 Rat} (hs : 0 < step) (ho : 0 ≤ off) (big : 3 * (step / 2 * (step / 2)) ≤ off * off)
    (hx : InFile step p.x q.x) (hy : InFile step p.y q.y) (hz : InFile step p.z q.z) : Near q p off := by
  have one {x y : Rat} (h : InFile step x y) : (y - x) * (y - x) ≤ step / 2 * (step / 2) := by
    have c := in_file_close hs h
    have := square_le Rat.abs_nonneg c
    have same : (y - x).abs * (y - x).abs = (y - x) * (y - x) := by simp only [Rat.abs]; grind
    rwa [same] at this
  have a := one hx; have b := one hy; have c := one hz
  exact ⟨ho, by simp only [V3.dot, V3.minus]; grind⟩

/-- **What is left of a clearance in the files.** Parts that lie within 256 mm have numbers with steps of `2 ^ -16` mm at most, so a corner moves by
less than 0.0000133 mm. Of a gap between the exact parts everything is left but for the facets of both and 0.0000266 mm -/
theorem clearance_in_files {A B A' B' A'' B'' : V3 Rat → Prop} {gap one two : Rat} (apart : ∀ a b, A a → B b → ¬ Near a b gap)
    (ha : ∀ x, A' x → ∃ a, A a ∧ Near a x one) (hb : ∀ y, B' y → ∃ b, B b ∧ Near b y two)
    (fa : ∀ x, A'' x → ∃ a, A' a ∧ Near a x (133/10000000)) (fb : ∀ y, B'' y → ∃ b, B' b ∧ Near b y (133/10000000)) :
    ∀ x y, A'' x → B'' y → ¬ Near x y (gap - (one + two + 266/10000000)) := by
  have := gap_of_facets (gap_of_facets apart ha hb) fa fb
  intro x y hx hy h
  exact this x y hx hy (h.wide (by grind))

/-- The number in it is right -/
example : (3 : Rat) * (1/65536/2 * (1/65536/2)) ≤ 133/10000000 * (133/10000000) := by decide +kernel

/-- And these numbers can be met: a facet of a ball and one of a turned profile, a chord that is as deep as it may be, and a number in a file -/
example : (at3 ⟨3, 0, 4⟩ ⟨0, 3, 4⟩ ⟨0, 0, 5⟩ ⟨1/3, 1/3, 1/3⟩ : V3 Rat).dot (at3 ⟨3, 0, 4⟩ ⟨0, 3, 4⟩ ⟨0, 0, 5⟩ ⟨1/3, 1/3, 1/3⟩) = 187/9
    ∧ (at3 (turnedPlace 5 0 1 0) (turnedPlace 5 0 (3/5) (4/5)) (turnedPlace 2 1 (3/5) (4/5)) ⟨1/2, 1/2, 0⟩ : V3 Rat) = ⟨4, 2, 0⟩ := by
  decide +kernel

example : InFile (1/4) (1/3) (1/4) := by
  intro m
  have : m ≤ 1 ∨ 2 ≤ m := by omega
  rcases this with h | h
  · have : (m : Rat) ≤ 1 := by exact_mod_cast h
    simp only [Rat.abs]; grind
  · have : (2 : Rat) ≤ m := by exact_mod_cast h
    simp only [Rat.abs]; grind

end Proofs.Facets
