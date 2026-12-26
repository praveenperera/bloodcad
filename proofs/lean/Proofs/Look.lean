import Proofs.Facets

/-!
Which balls one look at two parts finds, as `crates/check/src/shared.rs` and `Moved::bites` in `crates/check/src/facts/meet.rs`
try them

A look tries stops along each line in which two faces cross, spots below faces, and searches from shared places with `widest_near`.
All of this is about exact numbers and about a shared body without dents. `third_face_hides` shows that stops along crossing lines
alone are not enough: a third face can hide every stop from a ball of any size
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

/-- **What cuts a ball off belongs between.** Where the straight way from a place goes out of a body through a face, the place lies behind
the plane of that face, and the end of the way beyond it. So a ball around the end is cut off, and the place where the search began is not -/
theorem way_out {n p q : V3 Rat} {level t : Rat} (t0 : 0 ≤ t) (t1 : t < 1) (at_ : n.dot (on p q t) = level) (out : 0 < n.dot (q.minus p)) :
    n.dot p ≤ level ∧ level < n.dot q := by
  have a := Rat.mul_nonneg t0 (Rat.le_of_lt out)
  have b := Rat.mul_pos (by grind : 0 < 1 - t) out
  simp only [on, V3.dot, V3.plus, V3.times, V3.minus] at *
  constructor <;> grind

/-- **Leaving a dentless body hits one of its faces first.** When `p` lies behind all planes and `q` does not, there is a first place on the
segment from `p` to `q` where it meets one of the planes on its way out, while still lying behind all of them -/
theorem exit_exists {p q : V3 Rat} : ∀ sides : List (V3 Rat × Rat), Behind sides p → ¬ Behind sides q →
    ∃ t, 0 ≤ t ∧ t < 1 ∧ Behind sides (on p q t) ∧ ∃ m ∈ sides, m.1.dot (on p q t) = m.2 ∧ 0 < m.1.dot (q.minus p)
  | [], _, hq => absurd (fun _ h => by simp at h) hq
  | s :: rest, hp, hq => by
    have hpr : Behind rest p := fun u hu => hp u (List.mem_cons_of_mem _ hu)
    have hps : s.1.dot p ≤ s.2 := hp s (by simp)
    have on_dot (u : V3 Rat × Rat) (t : Rat) : u.1.dot (on p q t) = u.1.dot p + t * u.1.dot (q.minus p) := by
      simp only [on, V3.dot, V3.plus, V3.times, V3.minus]; grind
    by_cases hqr : Behind rest q
    · -- only `s` is crossed
      have out : s.2 < s.1.dot q := by
        refine Rat.not_le.mp fun le => hq fun u hu => ?_
        rcases List.mem_cons.mp hu with rfl | hu
        · exact le
        · exact hqr u hu
      have s_diff : s.1.dot (q.minus p) = s.1.dot q - s.1.dot p := by simp only [V3.dot, V3.minus]; grind
      have pos : 0 < s.1.dot (q.minus p) := by grind
      let t := (s.2 - s.1.dot p) / s.1.dot (q.minus p)
      have mul_t : t * s.1.dot (q.minus p) = s.2 - s.1.dot p := Rat.div_mul_cancel (by grind)
      have t0 : 0 ≤ t := Rat.not_lt.mp fun lt => by have := Rat.mul_lt_mul_of_pos_right lt pos; grind
      have t1 : t < 1 := Rat.not_le.mp fun ge => by
        have := Rat.mul_le_mul_of_nonneg_right ge (Rat.le_of_lt pos)
        grind
      refine ⟨t, t0, t1, fun u hu => ?_, s, by simp, by rw [on_dot, mul_t]; grind, pos⟩
      rcases List.mem_cons.mp hu with rfl | hu
      · rw [on_dot, mul_t]; grind
      · exact behind_is_dentless rest p q t hpr hqr t0 (Rat.le_of_lt t1) u hu
    · obtain ⟨t, t0, t1, beh, m, hm, hit, out⟩ := exit_exists rest hpr hqr
      by_cases hs : s.1.dot (on p q t) ≤ s.2
      · refine ⟨t, t0, t1, fun u hu => ?_, m, List.mem_cons_of_mem _ hm, hit, out⟩
        rcases List.mem_cons.mp hu with rfl | hu
        · exact hs
        · exact beh u hu
      · -- `s` is hit even earlier than `t`
        have s_more : s.2 < s.1.dot (on p q t) := Rat.not_le.mp hs
        have pos : 0 < s.1.dot (q.minus p) := by
          rw [on_dot] at s_more
          refine Rat.not_le.mp fun le => ?_
          have := Rat.mul_nonneg t0 (by grind : 0 ≤ -s.1.dot (q.minus p)); grind
        let u := (s.2 - s.1.dot p) / s.1.dot (q.minus p)
        have mul_u : u * s.1.dot (q.minus p) = s.2 - s.1.dot p := Rat.div_mul_cancel (by grind)
        have u0 : 0 ≤ u := Rat.not_lt.mp fun lt => by have := Rat.mul_lt_mul_of_pos_right lt pos; grind
        have ut : u < t := Rat.not_le.mp fun ge => by
          have := Rat.mul_le_mul_of_nonneg_right ge (Rat.le_of_lt pos)
          rw [on_dot] at s_more; grind
        refine ⟨u, u0, by grind, fun w hw => ?_, s, by simp, by rw [on_dot, mul_u]; grind, pos⟩
        rcases List.mem_cons.mp hw with rfl | hw
        · rw [on_dot, mul_u]; grind
        · -- `on p q u` lies on the segment from `p` to `on p q t`, both behind `rest`
          have htpos : 0 < t := by grind
          let k := u / t
          have mul_k : k * t = u := Rat.div_mul_cancel (by grind)
          have k0 : 0 ≤ k := Rat.not_lt.mp fun lt => by have := Rat.mul_lt_mul_of_pos_right lt htpos; grind
          have k1 : k ≤ 1 := Rat.not_lt.mp fun gt => by have := Rat.mul_lt_mul_of_pos_right gt htpos; grind
          have same : on p (on p q t) k = on p q u := by
            ext <;> simp only [on, V3.plus, V3.minus, V3.times] <;> grind
          rw [← same]
          exact behind_is_dentless rest p (on p q t) k hpr beh k0 k1 w hw

/-- **A face that reaches into a ball cuts it off.** If a place `x` on a plane lies strictly closer than `r` to `middle`,
then the ball around `middle` of radius `r` sticks past the plane -/
theorem near_face_cuts {n middle x : V3 Rat} {level r : Rat} (unit : n.dot n = 1) (on_plane : n.dot x = level)
    (r0 : 0 ≤ r) (close : (middle.minus x).dot (middle.minus x) < r * r) : level < n.dot middle + r := by
  refine Rat.not_le.mp fun le => ?_
  have diff : n.dot (x.minus middle) = level - n.dot middle := by
    rw [← on_plane]; simp only [V3.dot, V3.minus]; grind
  have sq : (x.minus middle).dot (x.minus middle) = (middle.minus x).dot (middle.minus x) := by
    simp only [V3.dot, V3.minus]; grind
  have whole : n.dot (x.minus middle) * n.dot (x.minus middle) + (n.cross (x.minus middle)).dot (n.cross (x.minus middle))
      = n.dot n * (x.minus middle).dot (x.minus middle) := by
    simp only [V3.dot, V3.cross]; grind
  have cr0 : 0 ≤ (n.cross (x.minus middle)).dot (n.cross (x.minus middle)) := by
    have := square (n.cross (x.minus middle)).x
    have := square (n.cross (x.minus middle)).y
    have := square (n.cross (x.minus middle)).z
    simp only [V3.dot]; grind
  have ge_r : r ≤ n.dot (x.minus middle) := by grind
  have ge_sq := square_le r0 ge_r
  rw [unit, sq] at whole
  grind

/-- **Shifting planes to local coordinates around `p` changes no half-space**, as `Search::widest_near` and `Pocket::is_closed` do -/
theorem local_behind (n p q : V3 Rat) (level r : Rat) :
    n.dot q + r ≤ level ↔ n.dot (q.minus p) + r ≤ level - n.dot p := by
  have : n.dot (q.minus p) = n.dot q - n.dot p := by simp only [V3.dot, V3.minus]; grind
  grind

/-- **The plane through the nearest place of a triangle keeps the whole triangle on its far side**, as the dent fallback in
`Search::widest_near` relies on -/
theorem nearest_separates {a b c p x w : V3 Rat} {wx : V3 Rat} (hwx : In wx) (hx : x = at3 a b c wx) (hw : In w)
    (least : ∀ u, In u → (x.minus p).dot (x.minus p) ≤ ((at3 a b c u).minus p).dot ((at3 a b c u).minus p)) :
    (x.minus p).dot (x.minus p) ≤ (x.minus p).dot ((at3 a b c w).minus p) := by
  let y := at3 a b c w
  let d := y.minus x
  let v := x.minus p
  have step : ∀ s, 0 ≤ s → s ≤ 1 → 0 ≤ 2 * s * v.dot d + s * s * d.dot d := by
    intro s s0 s1
    let u : V3 Rat := ⟨(1 - s) * wx.x + s * w.x, (1 - s) * wx.y + s * w.y, (1 - s) * wx.z + s * w.z⟩
    have hu : In u := by
      obtain ⟨ax, ay, az, a1⟩ := hwx
      obtain ⟨bx, by_, bz, b1⟩ := hw
      refine ⟨?_, ?_, ?_, ?_⟩
      · have := Rat.mul_nonneg (by grind : 0 ≤ 1 - s) ax; have := Rat.mul_nonneg s0 bx; grind
      · have := Rat.mul_nonneg (by grind : 0 ≤ 1 - s) ay; have := Rat.mul_nonneg s0 by_; grind
      · have := Rat.mul_nonneg (by grind : 0 ≤ 1 - s) az; have := Rat.mul_nonneg s0 bz; grind
      · simp only [u]; grind
    have at_u : at3 a b c u = x.plus (d.times s) := by
      subst hx; ext <;> simp only [at3, u, y, d, V3.plus, V3.minus, V3.times] <;> grind
    have hle := least u hu
    rw [at_u] at hle
    have expand : ((x.plus (d.times s)).minus p).dot ((x.plus (d.times s)).minus p)
        = v.dot v + 2 * s * v.dot d + s * s * d.dot d := by
      simp only [v, d, V3.dot, V3.plus, V3.minus, V3.times]; grind
    grind
  have nonneg : 0 ≤ v.dot d := by
    refine Rat.not_lt.mp fun neg => ?_
    have dsq : 0 ≤ d.dot d := by
      have := square d.x; have := square d.y; have := square d.z; simp only [V3.dot]; grind
    let s := if (-v.dot d) ≤ d.dot d + 1 then (-v.dot d) / (d.dot d + 1) else 1
    have den0 : 0 < d.dot d + 1 := by grind
    have s0 : 0 < s := by
      simp only [s]; split
      · refine Rat.not_le.mp fun le => ?_
        have := Rat.mul_le_mul_of_nonneg_right le (Rat.le_of_lt den0)
        rw [Rat.div_mul_cancel (by grind)] at this; grind
      · decide
    have s1 : s ≤ 1 := by
      simp only [s]; split
      · refine Rat.not_lt.mp fun gt => ?_
        have := Rat.mul_lt_mul_of_pos_right gt den0
        rw [Rat.div_mul_cancel (by grind)] at this; grind
      · exact Rat.le_refl
    have s_bound : s * (d.dot d + 1) ≤ -v.dot d := by
      simp only [s]; split
      · rw [Rat.div_mul_cancel (by grind)]; exact Rat.le_refl
      · grind
    have hstep := step s (Rat.le_of_lt s0) s1
    have hmul := Rat.mul_le_mul_of_nonneg_left s_bound (Rat.le_of_lt s0)
    have hs2 : 0 < s * s := Rat.mul_pos s0 s0
    have hsv : 0 < s * (-v.dot d) := Rat.mul_pos s0 (by grind)
    grind
  have split_dot : v.dot (y.minus p) = v.dot v + v.dot d := by
    simp only [v, y, d, V3.dot, V3.minus]; grind
  grind

/-- The eleven stops along a line, sorted with both ends, as `STOPS` in `crates/check/src/shared.rs` has them -/
def stops11 : List Rat :=
  [0, 2/100, 116/1000, 212/1000, 308/1000, 404/1000, 5/10, 596/1000, 692/1000, 788/1000, 884/1000, 98/100, 1]

/-- Every adjacent pair in `stops11` is at most `APART = 0.1` apart -/
theorem stops11_apart : ∀ i < stops11.length - 1, stops11[i + 1]! - stops11[i]! ≤ 1/10 := by
  decide +kernel

/-- With the numbers of `shared.rs` and `facts/meet.rs`: `BITE = 0.01 mm` and `APART = 0.1`, so `UNSEEN = BITE / (1 - APART) = 1/90 mm`.
At a stop beside a line, nine tenths of an `UNSEEN` ball is `BITE` -/
example : (1 - 1/10 : Rat) * (1/90) = 1/100 := by decide +kernel

end Proofs.Look
