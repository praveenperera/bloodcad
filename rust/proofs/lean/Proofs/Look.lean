import Proofs.Facets

/-!
Which balls one look at two parts finds, as `corner_spots` in `crates/check/src/overlap.rs` and `Moved::bites` in
`crates/check/src/facts/meet.rs` try them

A look tries places along each line in which two faces cross, and below faces. All of this is about exact numbers and about a shared body
without dents. `third_face_hides` shows that this is not enough: a look can miss a ball of any size
-/

namespace Proofs.Look
open Proofs Proofs.Movement Proofs.Gap Proofs.Triangles

/-- A body without dents: what lies between two of its places belongs to it -/
def Dentless (C : V3 Rat → Prop) : Prop := ∀ a b t, C a → C b → 0 ≤ t → t ≤ 1 → C (on a b t)

/-- Whether a ball fits into a body -/
def Holds (C : V3 Rat → Prop) (p : V3 Rat) (r : Rat) : Prop := ∀ x, Near x p r → C x

/-- **From a ball toward any place of the body there are smaller ones**, each as much smaller as it is closer to that place -/
theorem toward {C : V3 Rat → Prop} {q p : V3 Rat} {r s : Rat} (h : Dentless C) (hq : C q) (hp : Holds C p r) (s0 : 0 ≤ s) (s1 : s ≤ 1) :
    Holds C (on q p s) (s * r) := by
  intro x near
  rcases (by grind : s = 0 ∨ 0 < s) with rfl | pos
  · have : x = q := by
      have k := near.2
      simp only [on, V3.dot, V3.minus, V3.plus, V3.times] at k
      have := square (x.x - q.x); have := square (x.y - q.y); have := square (x.z - q.z)
      have zero {u : Rat} (h : u * u ≤ 0) : u = 0 := by
        have := square u
        have e : u * u = 0 := by grind
        rcases Rat.mul_eq_zero.mp e with h | h <;> exact h
      have := zero (u := x.x - q.x) (by grind)
      have := zero (u := x.y - q.y) (by grind)
      have := zero (u := x.z - q.z) (by grind)
      ext <;> grind
    rwa [this]
  · -- the place of the large ball that lies on the way through `x`
    let y : V3 Rat := q.plus ((x.minus q).times (1/s))
    have one : 1/s * s = 1 := Rat.div_mul_cancel (by grind)
    have back : on q y s = x := by
      ext <;> simp only [y, on, V3.plus, V3.times, V3.minus] <;> grind
    have r0 : 0 ≤ r := by
      refine Classical.byContradiction fun no => ?_
      have := Rat.mul_lt_mul_of_pos_left (by grind : r < 0) pos
      have := near.1; grind
    have in_ball : Near y p r := by
      refine ⟨r0, ?_⟩
      have k := Rat.mul_le_mul_of_nonneg_left near.2 (square (1/s))
      have e : 1/s * (1/s) * ((x.minus (on q p s)).dot (x.minus (on q p s))) = (y.minus p).dot (y.minus p) := by
        simp only [y, on, V3.dot, V3.minus, V3.plus, V3.times]; grind
      have f : 1/s * (1/s) * (s * r * (s * r)) = r * r := by grind
      rwa [e, f] at k
    have := h q y s hq (hp y in_ball) s0 s1
    rwa [back] at this

/-- The middle of the ball with a radius that touches both faces, across from a place of their line. `way` goes from one end of the line to the
other, and `back` from both planes into the body, so far that it is 1 behind each -/
def spot (from_ way back : V3 Rat) (share radius : Rat) : V3 Rat := (from_.plus (way.times share)).plus (back.times radius)

theorem back_from_planes {m n : V3 Rat} (hm : m.dot m = 1) (hn : n.dot n = 1) (open_ : 0 < 1 + m.dot n) :
    let back := (m.plus n).times (-1 / (1 + m.dot n))
    m.dot back = -1 ∧ n.dot back = -1 := by
  intro back
  have one : -1 / (1 + m.dot n) * (1 + m.dot n) = -1 := Rat.div_mul_cancel (by grind)
  constructor
  · have : m.dot back = -1 / (1 + m.dot n) * (m.dot m + m.dot n) := by simp only [back, V3.dot, V3.plus, V3.times]; grind
    rw [this, hm, one]
  · have : n.dot back = -1 / (1 + m.dot n) * (n.dot n + m.dot n) := by simp only [back, V3.dot, V3.plus, V3.times]; grind
    rw [this, hn, one]

/-- A stop has room for the part `keep` of a ball when some place of the line is behind it, as seen from the ball -/
theorem at_stop {C : V3 Rat → Prop} {f way back : V3 Rat} {stop share keep radius : Rat} (h : Dentless C)
    (line : ∀ t, 0 ≤ t → t ≤ 1 → C (f.plus (way.times t))) (ball : Holds C (spot f way back share radius) radius)
    (k0 : 0 ≤ keep) (k1 : keep < 1) (low : keep * share ≤ stop) (high : stop - keep * share ≤ 1 - keep) :
    Holds C (spot f way back stop (keep * radius)) (keep * radius) := by
  let t := (stop - keep * share) / (1 - keep)
  have e : t * (1 - keep) = stop - keep * share := Rat.div_mul_cancel (by grind)
  have t0 : 0 ≤ t := by
    refine Classical.byContradiction fun no => ?_
    have := Rat.mul_lt_mul_of_pos_right (by grind : t < 0) (by grind : 0 < 1 - keep)
    grind
  have t1 : t ≤ 1 := by
    refine Classical.byContradiction fun no => ?_
    have := Rat.mul_lt_mul_of_pos_right (by grind : 1 < t) (by grind : 0 < 1 - keep)
    grind
  have := toward h (line t t0 t1) ball k0 (by grind)
  have same : on (f.plus (way.times t)) (spot f way back share radius) keep = spot f way back stop (keep * radius) := by
    ext <;> simp only [on, spot, V3.plus, V3.times, V3.minus] <;> grind
  rwa [same] at this

/-- **At one of the two stops beside a ball there is room for `1 - gap` of it.** The ball touches both faces and lies across from the line between its
two ends. `gap` is the most between two stops, as a part of the line -/
theorem beside_a_stop {C : V3 Rat → Prop} {f way back : V3 Rat} {one two share gap radius : Rat} (h : Dentless C)
    (line : ∀ t, 0 ≤ t → t ≤ 1 → C (f.plus (way.times t))) (ball : Holds C (spot f way back share radius) radius)
    (s0 : 0 ≤ share) (s1 : share ≤ 1) (h1 : one ≤ share) (h2 : share ≤ two)
    (g0 : 0 < gap) (g1 : gap ≤ 1) (hg : two - one ≤ gap) :
    Holds C (spot f way back one ((1 - gap) * radius)) ((1 - gap) * radius)
      ∨ Holds C (spot f way back two ((1 - gap) * radius)) ((1 - gap) * radius) := by
  rcases (by grind : (1 - gap) * share ≤ one ∨ one ≤ (1 - gap) * share) with k | k
  · refine Or.inl (at_stop h line ball (by grind) (by grind) k ?_)
    have := Rat.mul_le_mul_of_nonneg_left s1 (by grind : 0 ≤ gap)
    grind
  · refine Or.inr (at_stop h line ball (by grind) (by grind) ?_ (by grind))
    have := Rat.mul_nonneg (by grind : 0 ≤ gap) s0
    grind

/-- The seven places below a face, as `SPOTS` has them -/
def spots : List (V3 Rat) :=
  [⟨34/100, 33/100, 33/100⟩, ⟨98/100, 1/100, 1/100⟩, ⟨1/100, 98/100, 1/100⟩, ⟨1/100, 1/100, 98/100⟩,
    ⟨495/1000, 495/1000, 1/100⟩, ⟨1/100, 495/1000, 495/1000⟩, ⟨495/1000, 1/100, 495/1000⟩]

/-- **Below a face that both bodies have there is room for 0.35 of a ball at one of the seven spots.** The ball touches the face at `v`, and `down`
leads from the face into the body -/
theorem below_a_face {C : V3 Rat → Prop} {a b c v down : V3 Rat} {radius : Rat} (h : Dentless C) (face : ∀ w, In w → C (at3 a b c w))
    (hv : In v) (ball : Holds C ((at3 a b c v).plus (down.times radius)) radius) :
    ∃ w, w ∈ spots ∧ Holds C ((at3 a b c w).plus (down.times (7/20 * radius))) (7/20 * radius) := by
  -- the spot is between the ball and another place of the face when no weight of the ball is too large for it
  have enough {w : V3 Rat} (one : w.x + w.y + w.z = 1) (x : 7/20 * v.x ≤ w.x) (y : 7/20 * v.y ≤ w.y) (z : 7/20 * v.z ≤ w.z) :
      Holds C ((at3 a b c w).plus (down.times (7/20 * radius))) (7/20 * radius) := by
    let u : V3 Rat := (w.minus (v.times (7/20))).times (20/13)
    have hu : In u := by
      have := hv.2.2.2
      simp only [In, u, V3.minus, V3.times]; grind
    have := toward h (face u hu) ball (by decide +kernel) (by decide +kernel : (7/20 : Rat) ≤ 1)
    have same : on (at3 a b c u) ((at3 a b c v).plus (down.times radius)) (7/20) = (at3 a b c w).plus (down.times (7/20 * radius)) := by
      ext <;> simp only [on, at3, u, V3.plus, V3.times, V3.minus] <;> grind
    rwa [same] at this
  obtain ⟨x0, y0, z0, one⟩ := hv
  rcases (by grind : v.z ≤ 1/35 ∨ v.x ≤ 1/35 ∨ v.y ≤ 1/35 ∨ (1/35 < v.x ∧ 1/35 < v.y ∧ 1/35 < v.z)) with k | k | k | ⟨k, l, m⟩
  · exact ⟨⟨495/1000, 495/1000, 1/100⟩, by simp [spots], enough (by decide +kernel) (by grind) (by grind) (by grind)⟩
  · exact ⟨⟨1/100, 495/1000, 495/1000⟩, by simp [spots], enough (by decide +kernel) (by grind) (by grind) (by grind)⟩
  · exact ⟨⟨495/1000, 1/100, 495/1000⟩, by simp [spots], enough (by decide +kernel) (by grind) (by grind) (by grind)⟩
  · exact ⟨⟨34/100, 33/100, 33/100⟩, by simp [spots], enough (by decide +kernel) (by grind) (by grind) (by grind)⟩

/-- No more than that can be said of these spots: from this place each of them loses that much along the face -/
example : ∀ w ∈ spots, w.x ≤ 7/20 * (1/35) ∨ w.y ≤ 7/20 * (33/35) ∨ w.z ≤ 7/20 * (1/35) := by decide +kernel

/-- What lies behind planes. Each has its normal, which points away from the body, and its level along that -/
def Behind (sides : List (V3 Rat × Rat)) (p : V3 Rat) : Prop := ∀ s ∈ sides, s.1.dot p ≤ s.2

/-- What lies behind planes has no dent -/
theorem behind_is_dentless (sides : List (V3 Rat × Rat)) : Dentless (Behind sides) := by
  intro a b t ha hb t0 t1 s hs
  have x := Rat.mul_le_mul_of_nonneg_left (ha s hs) (by grind : 0 ≤ 1 - t)
  have y := Rat.mul_le_mul_of_nonneg_left (hb s hs) t0
  have e : s.1.dot (on a b t) = (1 - t) * s.1.dot a + t * s.1.dot b := by
    simp only [on, V3.dot, V3.minus, V3.plus, V3.times]; grind
  rw [e]; grind

/-- A ball fits behind planes when its middle is that far behind each -/
theorem fits_behind {sides : List (V3 Rat × Rat)} {p : V3 Rat} {r : Rat} (unit : ∀ s ∈ sides, s.1.dot s.1 = 1)
    (room : ∀ s ∈ sides, s.1.dot p + r ≤ s.2) : Holds (Behind sides) p r := by
  intro x near s hs
  have := dot_le (by decide +kernel : (0 : Rat) ≤ 1) near.1 (by rw [unit s hs]; decide +kernel) near.2
  have e : s.1.dot (x.minus p) = s.1.dot x - s.1.dot p := by simp only [V3.dot, V3.minus]; grind
  have := room s hs
  grind

/-- And only then -/
theorem room_behind {n p : V3 Rat} {level r : Rat} {C : V3 Rat → Prop} (unit : n.dot n = 1) (keeps : ∀ x, C x → n.dot x ≤ level)
    (r0 : 0 ≤ r) (h : Holds C p r) : n.dot p + r ≤ level := by
  have := keeps _ (h (p.plus (n.times r)) ⟨r0, by
    have : ((p.plus (n.times r)).minus p).dot ((p.plus (n.times r)).minus p) = r * r * n.dot n := by
      simp only [V3.dot, V3.minus, V3.plus, V3.times]; grind
    rw [this, unit, Rat.mul_one]; exact Rat.le_refl⟩)
  have e : n.dot (p.plus (n.times r)) = n.dot p + r * n.dot n := by simp only [V3.dot, V3.plus, V3.times]; grind
  rw [e, unit] at this; grind

/-- What a gem with a sharp edge along the y axis at `x = 5, z = 0` shares with a plate below the height `high`: planes for the top of the plate, both
faces of the gem at the edge, and three far away -/
def sunk (high : Rat) : List (V3 Rat × Rat) :=
  [(⟨0, 0, 1⟩, high), (⟨3/5, 0, 4/5⟩, 3), (⟨3/5, 0, -4/5⟩, 3), (⟨-1, 0, 0⟩, 5), (⟨0, 1, 0⟩, 10), (⟨0, -1, 0⟩, 10)]

/-- **A third face can hide a ball of any size from all stops.** The body holds a ball with a radius of 1 mm. But beside the line in which the top of
the plate crosses the upper face of the gem, not even the middle of a ball of radius `r` lies in the body, wherever along the line, when the edge is
closer below the top than 3/8 of `r`. So the ball of `beside_a_stop` may not be taken for granted: it has to touch both faces -/
theorem third_face_hides {high r y : Rat} (h0 : 0 ≤ high) (close : high < 3/8 * r) :
    let m : V3 Rat := ⟨3/5, 0, 4/5⟩
    let n : V3 Rat := ⟨0, 0, 1⟩
    let back := (m.plus n).times (-1 / (1 + m.dot n))
    let on_line : V3 Rat := ⟨5 - 4/3 * high, y, high⟩
    Holds (Behind (sunk high)) ⟨0, 0, -3/2⟩ 1 ∧ m.dot on_line = 3 ∧ n.dot on_line = high
      ∧ ¬ Behind (sunk high) (on_line.plus (back.times r)) := by
  intro m n back on_line
  refine ⟨fits_behind ?_ ?_, ?_, ?_, ?_⟩
  · intro s hs
    simp only [sunk, List.mem_cons, List.not_mem_nil, or_false] at hs
    rcases hs with rfl | rfl | rfl | rfl | rfl | rfl <;> simp only [V3.dot] <;> decide +kernel
  · intro s hs
    simp only [sunk, List.mem_cons, List.not_mem_nil, or_false] at hs
    rcases hs with rfl | rfl | rfl | rfl | rfl | rfl <;> simp only [V3.dot] <;> grind
  · simp only [m, on_line, V3.dot]; grind
  · simp only [n, on_line, V3.dot]; grind
  · intro all
    have third := all (⟨3/5, 0, -4/5⟩, 3) (by simp [sunk])
    have e : back = ⟨-1/3, 0, -1⟩ := by decide +kernel
    rw [e] at third
    simp only [on_line, V3.dot, V3.plus, V3.times] at third
    grind

/-- **When a search for a ball may give up.** `sides` are planes of faces around a body, and all of the body lies behind each. When no ball of the radius
`r` fits behind those, none fits into the body, whatever its other faces are -/
theorem may_give_up {C : V3 Rat → Prop} {sides : List (V3 Rat × Rat)} {r : Rat} (r0 : 0 ≤ r) (unit : ∀ s ∈ sides, s.1.dot s.1 = 1)
    (keeps : ∀ s ∈ sides, ∀ x, C x → s.1.dot x ≤ s.2) (none_ : ∀ p, ∃ s ∈ sides, s.2 < s.1.dot p + r) : ∀ p, ¬ Holds C p r := by
  intro p h
  obtain ⟨s, hs, less⟩ := none_ p
  have := room_behind (unit s hs) (keeps s hs) r0 h
  grind

/-- **Four planes that hold a ball have no room for a larger one.** Their pushes, each a part of 1, add up to nothing -/
theorem four_hold {a b c d p : V3 Rat} {i j k l u v w x r : Rat} (hu : 0 ≤ u) (hv : 0 ≤ v) (hw : 0 ≤ w) (hx : 0 ≤ x) (one : u + v + w + x = 1)
    (still : ((a.times u).plus (b.times v)).plus ((c.times w).plus (d.times x)) = ⟨0, 0, 0⟩)
    (ha : a.dot p + r ≤ i) (hb : b.dot p + r ≤ j) (hc : c.dot p + r ≤ k) (hd : d.dot p + r ≤ l) : r ≤ u * i + v * j + w * k + x * l := by
  have a1 := Rat.mul_le_mul_of_nonneg_left ha hu
  have a2 := Rat.mul_le_mul_of_nonneg_left hb hv
  have a3 := Rat.mul_le_mul_of_nonneg_left hc hw
  have a4 := Rat.mul_le_mul_of_nonneg_left hd hx
  have push : u * a.dot p + v * b.dot p + w * c.dot p + x * d.dot p = 0 := by
    have : u * a.dot p + v * b.dot p + w * c.dot p + x * d.dot p
        = (((a.times u).plus (b.times v)).plus ((c.times w).plus (d.times x))).dot p := by simp only [V3.dot, V3.plus, V3.times]; grind
    rw [this, still]; simp only [V3.dot]; grind
  have all : u * r + v * r + w * r + x * r = r := by
    have : u * r + v * r + w * r + x * r = (u + v + w + x) * r := by grind
    rw [this, one]; grind
  grind

/-- With the numbers of the program: a ball of 0.01 mm is looked for, and the stops leave a quarter of the line between them. One a little
wider than 0.0133 mm has room for it at a stop. The hundredth that a look forgives does not help, as the place is then too deep for the ball -/
example : (1 - 1/4 : Rat) * (4/300) = 1/100 := by decide +kernel

end Proofs.Look
