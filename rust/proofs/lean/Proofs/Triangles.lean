import Proofs.Spot

/-!
`triangle_gap2` in `crates/kernel/src/gap.rs` as a whole, over exact numbers
-/

namespace Proofs.Triangles
open Proofs Proofs.Movement Proofs.Gap Proofs.Edges

/-- `segment_gap2`, from the corners -/
def segmentGap (thin : Rat) (a b c d : V3 Rat) : Rat := (dots (b.minus a) (d.minus c) (a.minus c)).segmentGap thin

/-- `is_above` -/
def isAbove (p a b c n : V3 Rat) : Prop :=
  0 ≤ n.dot ((b.minus a).cross (p.minus a)) ∧ 0 ≤ n.dot ((c.minus b).cross (p.minus b)) ∧ 0 ≤ n.dot ((a.minus c).cross (p.minus c))

instance (p a b c n : V3 Rat) : Decidable (isAbove p a b c n) := by unfold isAbove; infer_instance

/-- `point_triangle_gap2` -/
def pointGap (thin : Rat) (p a b c : V3 Rat) : Rat :=
  let n := (b.minus a).cross (c.minus a)
  if 0 < n.dot n ∧ isAbove p a b c n then (p.minus a).dot n * (p.minus a).dot n / n.dot n
  else min (min (segmentGap thin p p a b) (segmentGap thin p p b c)) (segmentGap thin p p c a)

/-- One side of `pierce_point`, which is from `p` to `q` -/
def pierces (p q a b c : V3 Rat) : Prop :=
  let n := (b.minus a).cross (c.minus a)
  let h := (p.minus a).dot n
  let k := (q.minus a).dot n
  let x := p.plus ((q.minus p).times (h / (h - k)))
  decide (0 < h) ≠ decide (0 < k)
    ∧ 0 ≤ n.dot ((b.minus a).cross (x.minus a)) ∧ 0 ≤ n.dot ((c.minus b).cross (x.minus b)) ∧ 0 ≤ n.dot ((a.minus c).cross (x.minus c))

instance (p q a b c : V3 Rat) : Decidable (pierces p q a b c) := by unfold pierces; infer_instance

/-- `triangle_gap2` -/
def triangleGap (thin : Rat) (a b c d e f : V3 Rat) : Rat :=
  if (pierces a b d e f ∨ pierces b c d e f ∨ pierces c a d e f) ∨ (pierces d e a b c ∨ pierces e f a b c ∨ pierces f d a b c) then 0
  else [pointGap thin a d e f, pointGap thin d a b c, pointGap thin b d e f, pointGap thin e a b c, pointGap thin c d e f, pointGap thin f a b c,
    segmentGap thin b c d e, segmentGap thin b c e f, segmentGap thin b c f d,
    segmentGap thin c a d e, segmentGap thin c a e f, segmentGap thin c a f d,
    segmentGap thin a b e f, segmentGap thin a b f d].foldl min (segmentGap thin a b d e)

/-- The least of a list is one of its numbers, and no other one is less -/
theorem fold_min (l : List Rat) (x : Rat) : (∀ y ∈ x :: l, l.foldl min x ≤ y) ∧ l.foldl min x ∈ x :: l := by
  induction l generalizing x with
  | nil => simp
  | cons z l ih =>
    obtain ⟨a, b⟩ := ih (min x z)
    simp only [List.foldl_cons]
    refine ⟨?_, ?_⟩
    · intro y hy
      have least := a (min x z) (by simp)
      simp only [List.mem_cons] at hy
      rcases hy with rfl | rfl | hy
      · exact Rat.le_trans least (by grind)
      · exact Rat.le_trans least (by grind)
      · exact a y (by simp [hy])
    · rcases List.mem_cons.mp b with h | h
      · rw [h]
        rcases (by grind : min x z = x ∨ min x z = z) with k | k <;> simp [k]
      · simp [h]

/-- The place at `t` from one corner to another one -/
def on (a b : V3 Rat) (t : Rat) : V3 Rat := a.plus ((b.minus a).times t)

theorem far_on (a b c d : V3 Rat) (s t : Rat) :
    (dots (b.minus a) (d.minus c) (a.minus c)).far s t = far2 (on a b s) (on c d t) := by
  rw [far_is]; simp only [far2, on, V3.dot, V3.minus, V3.plus, V3.times]; grind

theorem segment_least {thin s t r off : Rat} {a b c d : V3 Rat} (ht : 0 ≤ thin) (s0 : 0 ≤ s) (s1 : s ≤ 1) (t0 : 0 ≤ t) (t1 : t ≤ 1)
    (hr : 0 ≤ r) (h : far2 (on a b s) (on c d t) ≤ r * r) (ho : 0 ≤ off) (wide : thin * (b.minus a).dot (b.minus a) ≤ off * off) :
    segmentGap thin a b c d ≤ (r + off) * (r + off) :=
  segment_gap_least ht s0 s1 t0 t1 hr (by rw [far_on]; exact h) ho (Or.inl wide)

theorem on_self (p : V3 Rat) (s : Rat) : on p p s = p := by ext <;> simp only [on, V3.plus, V3.minus, V3.times] <;> grind

/-- To a point nothing is off -/
theorem to_segment {thin t r : Rat} {p c d : V3 Rat} (ht : 0 ≤ thin) (t0 : 0 ≤ t) (t1 : t ≤ 1) (hr : 0 ≤ r)
    (h : far2 p (on c d t) ≤ r * r) : segmentGap thin p p c d ≤ r * r := by
  have := segment_least (a := p) (b := p) (off := 0) (s := 0) ht (by decide +kernel) (by decide +kernel) t0 t1 hr (by rwa [on_self])
    (by decide +kernel) (by simp only [V3.dot, V3.minus]; grind)
  grind

theorem on_first {a b c w : V3 Rat} (hw : In w) (h : w.z = 0) : at3 a b c w = on a b w.y ∧ 0 ≤ w.y ∧ w.y ≤ 1 := by
  obtain ⟨x0, y0, z0, one⟩ := hw
  have e : w.x = 1 - w.y := by grind
  refine ⟨?_, by grind, by grind⟩
  ext <;> simp only [at3, on, V3.plus, V3.minus, V3.times, e, h] <;> grind

theorem on_next {a b c w : V3 Rat} (hw : In w) (h : w.x = 0) : at3 a b c w = on b c w.z ∧ 0 ≤ w.z ∧ w.z ≤ 1 := by
  rw [← at_roll]; exact on_first (in_roll.mpr hw) h

theorem on_last {a b c w : V3 Rat} (hw : In w) (h : w.y = 0) : at3 a b c w = on c a w.x ∧ 0 ≤ w.x ∧ w.x ≤ 1 := by
  rw [← at_roll]; exact on_next (in_roll.mpr hw) h

theorem on_some {a b c w : V3 Rat} (hw : In w) (h : Side w) : (∃ t, 0 ≤ t ∧ t ≤ 1 ∧ at3 a b c w = on a b t)
    ∨ (∃ t, 0 ≤ t ∧ t ≤ 1 ∧ at3 a b c w = on b c t) ∨ ∃ t, 0 ≤ t ∧ t ≤ 1 ∧ at3 a b c w = on c a t := by
  rcases h with h | h | h
  · obtain ⟨e, t0, t1⟩ := on_next (a := a) (b := b) (c := c) hw h; exact Or.inr (Or.inl ⟨_, t0, t1, e⟩)
  · obtain ⟨e, t0, t1⟩ := on_last (a := a) (b := b) (c := c) hw h; exact Or.inr (Or.inr ⟨_, t0, t1, e⟩)
  · obtain ⟨e, t0, t1⟩ := on_first (a := a) (b := b) (c := c) hw h; exact Or.inl ⟨_, t0, t1, e⟩

/-- A place on a triangle whose plane has the point beside it gets to a side and closer to the point -/
theorem to_side {p a b c v : V3 Rat} (hv : In v)
    (beside : ¬ (0 < ((b.minus a).cross (c.minus a)).dot ((b.minus a).cross (c.minus a)) ∧ isAbove p a b c ((b.minus a).cross (c.minus a)))) :
    ∃ w, In w ∧ Side w ∧ far2 p (at3 a b c w) ≤ far2 p (at3 a b c v) := by
  by_cases flat : (b.minus a).cross (c.minus a) = V3.zero
  · obtain ⟨q, r, n, z⟩ := along flat
    obtain ⟨x0, y0, z0, one⟩ := hv
    obtain ⟨t, t0, all, last⟩ := first_to_end [(v.x, -(q + r)), (v.y, q), (v.z, r)] (by simp only [List.mem_cons]; grind)
      (by simp only [List.mem_cons, List.not_mem_nil, or_false, exists_eq_or_imp, exists_eq_left]; grind)
    simp only [List.mem_cons, List.not_mem_nil, or_false, exists_eq_or_imp, exists_eq_left, forall_eq_or_imp, forall_eq] at all last
    refine ⟨v.plus ((turnTo q r).times t), ?_, ?_, ?_⟩
    · simp only [In, V3.plus, V3.times, turnTo]; grind
    · simp only [Side, V3.plus, V3.times, turnTo]; grind
    · rw [at_later, z]
      have : (at3 a b c v).plus (V3.zero.times t) = at3 a b c v := by ext <;> simp only [V3.plus, V3.times, V3.zero] <;> grind
      rw [this]; exact Rat.le_refl
  · generalize hn : (b.minus a).cross (c.minus a) = n at *
    have size : 0 < n.dot n := by
      have := dot_self n
      have : n.dot n ≠ 0 := fun k => flat (dot_self_zero k)
      grind
    -- the place in the plane below the point, which has a weight below zero
    generalize hx : n.dot ((c.minus b).cross (p.minus b)) / n.dot n = x
    generalize hy : n.dot ((a.minus c).cross (p.minus c)) / n.dot n = y
    generalize hz : n.dot ((b.minus a).cross (p.minus a)) / n.dot n = z
    have ex : x * n.dot n = n.dot ((c.minus b).cross (p.minus b)) := by rw [← hx]; exact Rat.div_mul_cancel (by grind)
    have ey : y * n.dot n = n.dot ((a.minus c).cross (p.minus c)) := by rw [← hy]; exact Rat.div_mul_cancel (by grind)
    have ez : z * n.dot n = n.dot ((b.minus a).cross (p.minus a)) := by rw [← hz]; exact Rat.div_mul_cancel (by grind)
    have cancel {u v : Rat} (h : u * n.dot n = v * n.dot n) : u = v := by
      have : (u - v) * n.dot n = 0 := by grind
      rcases Rat.mul_eq_zero.mp this with h | h <;> grind
    have one : x + y + z = 1 := by
      refine cancel ?_
      have : (x + y + z) * n.dot n = x * n.dot n + y * n.dot n + z * n.dot n := by grind
      rw [this, ex, ey, ez, ← hn]; simp only [V3.dot, V3.cross, V3.minus]; grind
    have some : x < 0 ∨ y < 0 ∨ z < 0 := by
      refine Classical.byContradiction fun no => beside ⟨size, ?_, ?_, ?_⟩
      · rw [← ez]; exact Rat.mul_nonneg (by grind) (Rat.le_of_lt size)
      · rw [← ex]; exact Rat.mul_nonneg (by grind) (Rat.le_of_lt size)
      · rw [← ey]; exact Rat.mul_nonneg (by grind) (Rat.le_of_lt size)
    -- the way from the point down to there stands on the plane
    have foot : (at3 a b c ⟨x, y, z⟩).times (n.dot n) = (p.times (n.dot n)).minus (n.times ((p.minus a).dot n)) := by
      have ring : (at3 a b c ⟨x, y, z⟩).times (n.dot n) = at3 a b c ⟨x * n.dot n, y * n.dot n, z * n.dot n⟩ := by
        ext <;> simp only [at3, V3.plus, V3.times] <;> grind
      rw [ring, ex, ey, ez, ← hn]
      ext <;> simp only [at3, V3.plus, V3.times, V3.minus, V3.dot, V3.cross] <;> grind
    obtain ⟨x0, y0, z0, sum⟩ := hv
    obtain ⟨t, t0, all, last⟩ := first_to_end [(v.x, x - v.x), (v.y, y - v.y), (v.z, z - v.z)] (by simp only [List.mem_cons]; grind)
      (by simp only [List.mem_cons, List.not_mem_nil, or_false, exists_eq_or_imp, exists_eq_left]; grind)
    simp only [List.mem_cons, List.not_mem_nil, or_false, exists_eq_or_imp, exists_eq_left, forall_eq_or_imp, forall_eq] at all last
    have t1 : t ≤ 1 := by
      refine Classical.byContradiction fun no => ?_
      have low {u v : Rat} (hu : u < 0) (hv : 0 ≤ v) (h : 0 ≤ v + t * (u - v)) : False := by
        have := Rat.mul_nonneg (by grind : 0 ≤ t - 1) hv
        have := Rat.mul_lt_mul_of_pos_left hu (by grind : 0 < t)
        grind
      rcases some with s | s | s
      · exact low s x0 all.1
      · exact low s y0 all.2.1
      · exact low s z0 all.2.2
    have line : at3 a b c ⟨v.x + t * (x - v.x), v.y + t * (y - v.y), v.z + t * (z - v.z)⟩
        = (at3 a b c v).plus (((at3 a b c ⟨x, y, z⟩).minus (at3 a b c v)).times t) := by
      ext <;> simp only [at3, V3.plus, V3.times, V3.minus] <;> grind
    refine ⟨⟨v.x + t * (x - v.x), v.y + t * (y - v.y), v.z + t * (z - v.z)⟩, ?_, ?_, ?_⟩
    · exact ⟨all.1, all.2.1, all.2.2, by grind⟩
    · exact last
    · rw [line]
      have flat_way : (p.minus (at3 a b c ⟨x, y, z⟩)).dot ((at3 a b c ⟨x, y, z⟩).minus (at3 a b c v)) = 0 := by
        have up : (p.minus (at3 a b c ⟨x, y, z⟩)).times (n.dot n) = n.times ((p.minus a).dot n) := by
          have h1 := congrArg V3.x foot; have h2 := congrArg V3.y foot; have h3 := congrArg V3.z foot
          generalize at3 a b c ⟨x, y, z⟩ = g at *
          generalize (p.minus a).dot n = q at *
          generalize n.dot n = m at *
          ext <;> simp only [V3.minus, V3.times] at * <;> grind
        have in_it : n.dot ((at3 a b c ⟨x, y, z⟩).minus (at3 a b c v)) = 0 := by
          have ea : x = 1 - y - z := by grind
          have eb : v.x = 1 - v.y - v.z := by grind
          rw [← hn]
          simp only [at3, V3.plus, V3.times, V3.minus, V3.dot, V3.cross, ea, eb]; grind
        refine cancel ?_
        have : (p.minus (at3 a b c ⟨x, y, z⟩)).dot ((at3 a b c ⟨x, y, z⟩).minus (at3 a b c v)) * n.dot n
            = ((p.minus (at3 a b c ⟨x, y, z⟩)).times (n.dot n)).dot ((at3 a b c ⟨x, y, z⟩).minus (at3 a b c v)) := by
          simp only [V3.dot, V3.times]; grind
        rw [this, up]
        have : (n.times ((p.minus a).dot n)).dot ((at3 a b c ⟨x, y, z⟩).minus (at3 a b c v))
            = (p.minus a).dot n * n.dot ((at3 a b c ⟨x, y, z⟩).minus (at3 a b c v)) := by simp only [V3.dot, V3.times]; grind
        rw [this, in_it]; grind
      generalize at3 a b c ⟨x, y, z⟩ = g at *
      generalize at3 a b c v = q at *
      have less := square_le (by grind : 0 ≤ 1 - t) (by grind : 1 - t ≤ 1)
      have more := Rat.mul_le_mul_of_nonneg_right less (dot_self (g.minus q))
      have e1 : far2 p (q.plus ((g.minus q).times t)) = far2 p g + 2 * (1 - t) * (p.minus g).dot (g.minus q)
          + (1 - t) * (1 - t) * (g.minus q).dot (g.minus q) := by
        simp only [far2, V3.dot, V3.minus, V3.plus, V3.times]; grind
      have e2 : far2 p q = far2 p g + 2 * (p.minus g).dot (g.minus q) + (g.minus q).dot (g.minus q) := by
        simp only [far2, V3.dot, V3.minus]; grind
      rw [e1, e2, flat_way]; grind

/-- **No place of the triangle is closer to the point than `point_triangle_gap2` says** -/
theorem point_gap_least {thin r : Rat} {p a b c w : V3 Rat} (ht : 0 ≤ thin) (hw : In w) (hr : 0 ≤ r)
    (h : far2 p (at3 a b c w) ≤ r * r) : pointGap thin p a b c ≤ r * r := by
  simp only [pointGap]
  split
  · next k =>
    obtain ⟨size, -⟩ := k
    have e : (p.minus a).dot ((b.minus a).cross (c.minus a)) = (p.minus (at3 a b c w)).dot ((b.minus a).cross (c.minus a)) := by
      have e : w.x = 1 - w.y - w.z := by have := hw.2.2.2; grind
      simp only [at3, V3.plus, V3.times, V3.minus, V3.dot, V3.cross, e]; grind
    generalize (b.minus a).cross (c.minus a) = n at *
    rw [e]
    have whole : (p.minus (at3 a b c w)).dot n * (p.minus (at3 a b c w)).dot n
        + ((p.minus (at3 a b c w)).cross n).dot ((p.minus (at3 a b c w)).cross n)
        = far2 p (at3 a b c w) * n.dot n := by simp only [far2, V3.dot, V3.cross]; grind
    have rest := dot_self ((p.minus (at3 a b c w)).cross n)
    have most := Rat.mul_le_mul_of_nonneg_right h (Rat.le_of_lt size)
    refine Rat.le_of_mul_le_mul_right ?_ size
    rw [Rat.div_mul_cancel (by grind)]; grind
  · next k =>
    obtain ⟨v, iv, side, less⟩ := to_side hw k
    have h := Rat.le_trans less h
    rcases side with s | s | s
    · obtain ⟨e, t0, t1⟩ := on_next (a := a) (b := b) (c := c) iv s
      have := to_segment ht t0 t1 hr (e ▸ h); grind
    · obtain ⟨e, t0, t1⟩ := on_last (a := a) (b := b) (c := c) iv s
      have := to_segment ht t0 t1 hr (e ▸ h); grind
    · obtain ⟨e, t0, t1⟩ := on_first (a := a) (b := b) (c := c) iv s
      have := to_segment ht t0 t1 hr (e ▸ h); grind

theorem in_on {a b c : V3 Rat} {t : Rat} (h0 : 0 ≤ t) (h1 : t ≤ 1) : ∃ w, In w ∧ at3 a b c w = on a b t :=
  ⟨⟨1 - t, t, 0⟩, by simp only [In]; grind, by ext <;> simp only [at3, on, V3.plus, V3.minus, V3.times] <;> grind⟩

theorem in_roll_at {a b c x : V3 Rat} (h : ∃ w, In w ∧ at3 b c a w = x) : ∃ w, In w ∧ at3 a b c w = x := by
  obtain ⟨w, iw, e⟩ := h
  obtain ⟨u, rfl⟩ := roll_back w
  exact ⟨u, in_roll.mp iw, by rw [← e, at_roll]⟩

/-- A place that lies above no side from outside and in the plane is one of the triangle -/
theorem in_if_above {a b c x : V3 Rat} (size : 0 < ((b.minus a).cross (c.minus a)).dot ((b.minus a).cross (c.minus a)))
    (flat : (x.minus a).dot ((b.minus a).cross (c.minus a)) = 0) (h : isAbove x a b c ((b.minus a).cross (c.minus a))) :
    ∃ w, In w ∧ at3 a b c w = x := by
  obtain ⟨h1, h2, h3⟩ := h
  have part {q : Rat} (hq : 0 ≤ q) (n : V3 Rat) (size : 0 < n.dot n) : 0 ≤ q / n.dot n ∧ q / n.dot n * n.dot n = q := by
    have e : q / n.dot n * n.dot n = q := Rat.div_mul_cancel (by grind)
    exact ⟨Rat.le_of_mul_le_mul_right (by rw [e]; grind : 0 * n.dot n ≤ q / n.dot n * n.dot n) size, e⟩
  obtain ⟨z0, ez⟩ := part h1 _ size
  obtain ⟨x0, ex⟩ := part h2 _ size
  obtain ⟨y0, ey⟩ := part h3 _ size
  generalize hn : (b.minus a).cross (c.minus a) = n at *
  generalize n.dot ((b.minus a).cross (x.minus a)) / n.dot n = z at z0 ez
  generalize n.dot ((c.minus b).cross (x.minus b)) / n.dot n = u at x0 ex
  generalize n.dot ((a.minus c).cross (x.minus c)) / n.dot n = y at y0 ey
  have cancel {p q : Rat} (h : p * n.dot n = q * n.dot n) : p = q := by
    have : (p - q) * n.dot n = 0 := by grind
    rcases Rat.mul_eq_zero.mp this with h | h <;> grind
  refine ⟨⟨u, y, z⟩, ⟨x0, y0, z0, ?_⟩, ?_⟩
  · refine cancel ?_
    have : (u + y + z) * n.dot n = u * n.dot n + y * n.dot n + z * n.dot n := by grind
    simp only at this ⊢
    rw [this, ex, ey, ez, ← hn]; simp only [V3.dot, V3.cross, V3.minus]; grind
  · have ring : (at3 a b c ⟨u, y, z⟩).times (n.dot n) = at3 a b c ⟨u * n.dot n, y * n.dot n, z * n.dot n⟩ := by
      ext <;> simp only [at3, V3.plus, V3.times] <;> grind
    have foot : (at3 a b c ⟨u, y, z⟩).times (n.dot n) = (x.times (n.dot n)).minus (n.times ((x.minus a).dot n)) := by
      rw [ring, ex, ey, ez, ← hn]
      ext <;> simp only [at3, V3.plus, V3.times, V3.minus, V3.dot, V3.cross] <;> grind
    rw [flat] at foot
    have h1 := congrArg V3.x foot; have h2 := congrArg V3.y foot; have h3 := congrArg V3.z foot
    ext <;> refine cancel ?_
    · rw [show (at3 a b c ⟨u, y, z⟩).x * n.dot n = ((at3 a b c ⟨u, y, z⟩).times (n.dot n)).x from rfl, h1]; simp only [V3.minus, V3.times]; grind
    · rw [show (at3 a b c ⟨u, y, z⟩).y * n.dot n = ((at3 a b c ⟨u, y, z⟩).times (n.dot n)).y from rfl, h2]; simp only [V3.minus, V3.times]; grind
    · rw [show (at3 a b c ⟨u, y, z⟩).z * n.dot n = ((at3 a b c ⟨u, y, z⟩).times (n.dot n)).z from rfl, h3]; simp only [V3.minus, V3.times]; grind

theorem segment_there (thin : Rat) (a b c d : V3 Rat) :
    ∃ s t, 0 ≤ s ∧ s ≤ 1 ∧ 0 ≤ t ∧ t ≤ 1 ∧ segmentGap thin a b c d = far2 (on a b s) (on c d t) := by
  obtain ⟨s, t, s0, s1, t0, t1, e⟩ := segment_gap_is_there (b.minus a) (d.minus c) (a.minus c) thin
  exact ⟨s, t, s0, s1, t0, t1, by rw [← far_on]; exact e⟩

/-- **`point_triangle_gap2` is the distance of a place of the triangle** -/
theorem point_gap_is_there (thin : Rat) (p a b c : V3 Rat) : ∃ w, In w ∧ pointGap thin p a b c = far2 p (at3 a b c w) := by
  simp only [pointGap]
  split
  · next k =>
    obtain ⟨size, above⟩ := k
    generalize hq : (p.minus a).dot ((b.minus a).cross (c.minus a)) / ((b.minus a).cross (c.minus a)).dot ((b.minus a).cross (c.minus a)) = q
    have eq : q * ((b.minus a).cross (c.minus a)).dot ((b.minus a).cross (c.minus a)) = (p.minus a).dot ((b.minus a).cross (c.minus a)) := by
      rw [← hq]; exact Rat.div_mul_cancel (by grind)
    -- the foot of the point in the plane
    have := in_if_above (x := p.minus (((b.minus a).cross (c.minus a)).times q)) size
      (by have := eq; generalize (b.minus a).cross (c.minus a) = n at *; simp only [V3.dot, V3.minus, V3.times] at *; grind)
      (by
        obtain ⟨h1, h2, h3⟩ := above
        refine ⟨?_, ?_, ?_⟩
        · have : ((b.minus a).cross (c.minus a)).dot ((b.minus a).cross ((p.minus (((b.minus a).cross (c.minus a)).times q)).minus a))
              = ((b.minus a).cross (c.minus a)).dot ((b.minus a).cross (p.minus a)) := by
            simp only [V3.dot, V3.cross, V3.minus, V3.times]; grind
          rwa [this]
        · have : ((b.minus a).cross (c.minus a)).dot ((c.minus b).cross ((p.minus (((b.minus a).cross (c.minus a)).times q)).minus b))
              = ((b.minus a).cross (c.minus a)).dot ((c.minus b).cross (p.minus b)) := by
            simp only [V3.dot, V3.cross, V3.minus, V3.times]; grind
          rwa [this]
        · have : ((b.minus a).cross (c.minus a)).dot ((a.minus c).cross ((p.minus (((b.minus a).cross (c.minus a)).times q)).minus c))
              = ((b.minus a).cross (c.minus a)).dot ((a.minus c).cross (p.minus c)) := by
            simp only [V3.dot, V3.cross, V3.minus, V3.times]; grind
          rwa [this])
    obtain ⟨w, iw, ew⟩ := this
    refine ⟨w, iw, ?_⟩
    rw [ew]
    generalize (b.minus a).cross (c.minus a) = n at *
    have e : (p.minus a).dot n * (p.minus a).dot n / n.dot n = q * q * n.dot n := by
      rw [← eq]
      have : q * n.dot n * (q * n.dot n) = q * q * n.dot n * n.dot n := by grind
      rw [this]; exact Rat.mul_div_cancel (by grind)
    rw [e]; simp only [far2, V3.dot, V3.minus, V3.times]; grind
  · have side (x y : V3 Rat) (h : ∀ t, 0 ≤ t → t ≤ 1 → ∃ w, In w ∧ at3 a b c w = on x y t) :
        ∃ w, In w ∧ segmentGap thin p p x y = far2 p (at3 a b c w) := by
      obtain ⟨s, t, -, -, t0, t1, e⟩ := segment_there thin p p x y
      obtain ⟨w, iw, ew⟩ := h t t0 t1
      exact ⟨w, iw, by rw [e, on_self, ew]⟩
    have s1 := side a b fun t t0 t1 => in_on t0 t1
    have s2 := side b c fun t t0 t1 => in_roll_at (in_on t0 t1)
    have s3 := side c a fun t t0 t1 => in_roll_at (in_roll_at (in_on t0 t1))
    generalize segmentGap thin p p a b = x at *
    generalize segmentGap thin p p b c = y at *
    generalize segmentGap thin p p c a = z at *
    rcases (by grind : min (min x y) z = x ∨ min (min x y) z = y ∨ min (min x y) z = z) with e | e | e <;> rw [e] <;> assumption

/-- A side that `pierce_point` finds has a place in common with the triangle -/
theorem pierce_is_there {p q a b c : V3 Rat} (h : pierces p q a b c) :
    ∃ t w, 0 ≤ t ∧ t ≤ 1 ∧ In w ∧ on p q t = at3 a b c w := by
  obtain ⟨apart, i1, i2, i3⟩ := h
  have size : 0 < ((b.minus a).cross (c.minus a)).dot ((b.minus a).cross (c.minus a)) := by
    have := dot_self ((b.minus a).cross (c.minus a))
    have ne : ((b.minus a).cross (c.minus a)).dot ((b.minus a).cross (c.minus a)) ≠ 0 := by
      intro z
      rw [dot_self_zero z] at apart
      have k (v : V3 Rat) : v.dot V3.zero = 0 := by simp only [V3.dot, V3.zero]; grind
      rw [k, k] at apart; exact apart rfl
    grind
  have hd : (p.minus a).dot ((b.minus a).cross (c.minus a)) - (q.minus a).dot ((b.minus a).cross (c.minus a)) ≠ 0 := by
    intro z; apply apart; congr 2; grind
  have he := Rat.div_mul_cancel (a := (p.minus a).dot ((b.minus a).cross (c.minus a))) hd
  have t0 : 0 ≤ (p.minus a).dot ((b.minus a).cross (c.minus a)) / ((p.minus a).dot ((b.minus a).cross (c.minus a)) - (q.minus a).dot ((b.minus a).cross (c.minus a)))
      ∧ (p.minus a).dot ((b.minus a).cross (c.minus a)) / ((p.minus a).dot ((b.minus a).cross (c.minus a)) - (q.minus a).dot ((b.minus a).cross (c.minus a))) ≤ 1 := by
    generalize (p.minus a).dot ((b.minus a).cross (c.minus a)) = h at *
    generalize (q.minus a).dot ((b.minus a).cross (c.minus a)) = k at *
    generalize h / (h - k) = t at *
    rcases (by grind : 0 < h ∧ k ≤ 0 ∨ h ≤ 0 ∧ 0 < k) with ⟨x, y⟩ | ⟨x, y⟩
    · constructor
      · exact Rat.le_of_mul_le_mul_right (by rw [he]; grind : 0 * (h - k) ≤ t * (h - k)) (by grind)
      · exact Rat.le_of_mul_le_mul_right (by rw [he]; grind : t * (h - k) ≤ 1 * (h - k)) (by grind)
    · have e2 : t * (k - h) = -h := by grind
      constructor
      · exact Rat.le_of_mul_le_mul_right (by rw [e2]; grind : 0 * (k - h) ≤ t * (k - h)) (by grind)
      · exact Rat.le_of_mul_le_mul_right (by rw [e2]; grind : t * (k - h) ≤ 1 * (k - h)) (by grind)
  have flat : ((on p q ((p.minus a).dot ((b.minus a).cross (c.minus a)) / ((p.minus a).dot ((b.minus a).cross (c.minus a)) - (q.minus a).dot ((b.minus a).cross (c.minus a))))).minus a).dot
      ((b.minus a).cross (c.minus a)) = 0 := by
    generalize (b.minus a).cross (c.minus a) = n at *
    generalize hh : (p.minus a).dot n = h at *
    generalize hk : (q.minus a).dot n = k at *
    generalize h / (h - k) = t at *
    have : ((on p q t).minus a).dot n = h - t * (h - k) := by
      rw [← hh, ← hk]; simp only [on, V3.dot, V3.minus, V3.plus, V3.times]; grind
    rw [this, he]; grind
  obtain ⟨w, iw, ew⟩ := in_if_above size flat ⟨i1, i2, i3⟩
  exact ⟨_, w, t0.1, t0.2, iw, ew.symm⟩

/-- Where a side goes through the plane inside of the triangle, `pierce_point` finds it, or an end of the side lies there -/
theorem pierced_is_found {a b c d e f w v : V3 Rat} (hw : In w) (hv : In v) (meet : at3 a b c w = at3 d e f v)
    (h : Through a b ((e.minus d).cross (f.minus d)) w) : pierces a b d e f ∨ Corner w := by
  obtain ⟨z, cross⟩ := h
  obtain ⟨ew, t0, t1⟩ := on_first (a := a) (b := b) (c := c) hw z
  have flat : ((on a b w.y).minus d).dot ((e.minus d).cross (f.minus d)) = 0 := by
    rw [← ew, meet]
    have : v.x = 1 - v.y - v.z := by have := hv.2.2.2; grind
    simp only [at3, V3.dot, V3.minus, V3.plus, V3.times, V3.cross, this]; grind
  have inside : isAbove (on a b w.y) d e f ((e.minus d).cross (f.minus d)) := by
    rw [← ew, meet]
    obtain ⟨x0, y0, z0, one⟩ := hv
    have ex : v.x = 1 - v.y - v.z := by grind
    have s := dot_self ((e.minus d).cross (f.minus d))
    have h1 := Rat.mul_nonneg x0 s; have h2 := Rat.mul_nonneg y0 s; have h3 := Rat.mul_nonneg z0 s
    refine ⟨?_, ?_, ?_⟩
    · have : ((e.minus d).cross (f.minus d)).dot ((e.minus d).cross ((at3 d e f v).minus d)) = v.z * ((e.minus d).cross (f.minus d)).dot ((e.minus d).cross (f.minus d)) := by
        simp only [at3, V3.dot, V3.minus, V3.plus, V3.times, V3.cross, ex]; grind
      rwa [this]
    · have : ((e.minus d).cross (f.minus d)).dot ((f.minus e).cross ((at3 d e f v).minus e)) = v.x * ((e.minus d).cross (f.minus d)).dot ((e.minus d).cross (f.minus d)) := by
        simp only [at3, V3.dot, V3.minus, V3.plus, V3.times, V3.cross, ex]; grind
      rwa [this]
    · have : ((e.minus d).cross (f.minus d)).dot ((d.minus f).cross ((at3 d e f v).minus f)) = v.y * ((e.minus d).cross (f.minus d)).dot ((e.minus d).cross (f.minus d)) := by
        simp only [at3, V3.dot, V3.minus, V3.plus, V3.times, V3.cross, ex]; grind
      rwa [this]
  have hn : (b.minus a).dot ((e.minus d).cross (f.minus d))
      = (b.minus d).dot ((e.minus d).cross (f.minus d)) - (a.minus d).dot ((e.minus d).cross (f.minus d)) := by
    simp only [V3.dot, V3.minus]; grind
  have level : (a.minus d).dot ((e.minus d).cross (f.minus d)) = w.y * ((a.minus d).dot ((e.minus d).cross (f.minus d)) - (b.minus d).dot ((e.minus d).cross (f.minus d))) := by
    generalize (e.minus d).cross (f.minus d) = n at *
    simp only [on, V3.dot, V3.minus, V3.plus, V3.times] at *; grind
  have same : (a.minus d).dot ((e.minus d).cross (f.minus d)) / ((a.minus d).dot ((e.minus d).cross (f.minus d)) - (b.minus d).dot ((e.minus d).cross (f.minus d))) = w.y := by
    generalize (a.minus d).dot ((e.minus d).cross (f.minus d)) = h at *
    generalize (b.minus d).dot ((e.minus d).cross (f.minus d)) = k at *
    rw [level]
    have ne : h - k ≠ 0 := by grind
    have : w.y * (h - k) - k ≠ 0 := by rw [← level]; exact ne
    rw [show w.y * (h - k) - k = h - k by rw [← level]]
    exact Rat.mul_div_cancel ne
  by_cases ends : w.y = 0 ∨ w.y = 1
  · right; simp only [Corner]
    have := hw.2.2.2; grind
  · left
    refine ⟨?_, ?_⟩
    · rw [hn] at cross
      generalize (a.minus d).dot ((e.minus d).cross (f.minus d)) = h at *
      generalize (b.minus d).dot ((e.minus d).cross (f.minus d)) = k at *
      generalize w.y = t at *
      have other : k = (t - 1) * (h - k) := by grind
      rcases (by grind : 0 < h - k ∨ 0 < k - h) with s | s
      · have := Rat.mul_pos (by grind : 0 < t) s
        have := Rat.mul_pos (by grind : 0 < 1 - t) s
        simp only [ne_eq, decide_eq_decide]; grind
      · have := Rat.mul_pos (by grind : 0 < t) s
        have := Rat.mul_pos (by grind : 0 < 1 - t) s
        simp only [ne_eq, decide_eq_decide]; grind
    · rw [same]; exact inside

/-- What is left when no side goes through the other triangle -/
def sidesAndCorners (thin : Rat) (a b c d e f : V3 Rat) : List Rat :=
  [segmentGap thin a b d e, pointGap thin a d e f, pointGap thin d a b c, pointGap thin b d e f, pointGap thin e a b c, pointGap thin c d e f,
    pointGap thin f a b c, segmentGap thin b c d e, segmentGap thin b c e f, segmentGap thin b c f d,
    segmentGap thin c a d e, segmentGap thin c a e f, segmentGap thin c a f d,
    segmentGap thin a b e f, segmentGap thin a b f d]

theorem gap_is (thin : Rat) (a b c d e f : V3 Rat) :
    let through := (pierces a b d e f ∨ pierces b c d e f ∨ pierces c a d e f) ∨ (pierces d e a b c ∨ pierces e f a b c ∨ pierces f d a b c)
    (through → triangleGap thin a b c d e f = 0)
      ∧ (¬ through → (∀ y ∈ sidesAndCorners thin a b c d e f, triangleGap thin a b c d e f ≤ y)
        ∧ triangleGap thin a b c d e f ∈ sidesAndCorners thin a b c d e f) := by
  intro through
  refine ⟨fun h => ?_, fun h => ?_⟩
  · simp only [triangleGap]; exact ite_eq_left h
  · simp only [triangleGap]; rw [ite_eq_right h]; exact fold_min _ _

/-- A corner is one of the three -/
theorem at_corner {a b c w : V3 Rat} (hw : In w) (h : Corner w) : at3 a b c w = a ∨ at3 a b c w = b ∨ at3 a b c w = c := by
  obtain ⟨-, -, -, one⟩ := hw
  rcases h with h | h | h
  · left; have : w = ⟨1, 0, 0⟩ := by ext <;> simp only <;> grind
    rw [this, Spot.at_a]
  · right; left; have : w = ⟨0, 1, 0⟩ := by ext <;> simp only <;> grind
    rw [this, Spot.at_b]
  · right; right; have : w = ⟨0, 0, 1⟩ := by ext <;> simp only <;> grind
    rw [this, Spot.at_c]

/-- **No two places of the triangles are closer than `triangle_gap2` says**, but for `off` where two sides are nearly parallel: that is at most the
square root of `thin` times the longest side of the first triangle, a ten-millionth of it with 1e-14 -/
theorem triangle_gap_least {thin r off : Rat} {a b c d e f w v : V3 Rat} (ht : 0 ≤ thin) (hw : In w) (hv : In v)
    (hr : 0 ≤ r) (h : far2 (at3 a b c w) (at3 d e f v) ≤ r * r) (ho : 0 ≤ off) (h1 : thin * (b.minus a).dot (b.minus a) ≤ off * off)
    (h2 : thin * (c.minus b).dot (c.minus b) ≤ off * off) (h3 : thin * (a.minus c).dot (a.minus c) ≤ off * off) :
    triangleGap thin a b c d e f ≤ (r + off) * (r + off) := by
  have more := square_le hr (by grind : r ≤ r + off)
  have none : (0 : Rat) ≤ (r + off) * (r + off) := square _
  obtain ⟨through, sides⟩ := gap_is thin a b c d e f
  by_cases hit : (pierces a b d e f ∨ pierces b c d e f ∨ pierces c a d e f) ∨ (pierces d e a b c ∨ pierces e f a b c ∨ pierces f d a b c)
  · rw [through hit]; exact none
  · obtain ⟨least, -⟩ := sides hit
    simp only [sidesAndCorners, List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq] at least
    obtain ⟨l1, l2, l3, l4, l5, l6, l7, l8, l9, l10, l11, l12, l13, l14, l15⟩ := least
    obtain ⟨w', v', iw, iv, less, cand⟩ := least_is_a_candidate a b c d e f hw hv
    have near := Rat.le_trans less h
    have first (k : Corner w') : triangleGap thin a b c d e f ≤ (r + off) * (r + off) := by
      rcases at_corner (a := a) (b := b) (c := c) iw k with k | k | k <;> rw [k] at near <;>
        have := point_gap_least ht iv hr near <;> grind
    have second (k : Corner v') : triangleGap thin a b c d e f ≤ (r + off) * (r + off) := by
      rw [far_swapped] at near
      rcases at_corner (a := d) (b := e) (c := f) iv k with k | k | k <;> rw [k] at near <;>
        have := point_gap_least ht iw hr near <;> grind
    simp only [Candidate] at cand
    rcases cand with k | k | ⟨k, l⟩ | ⟨meet, k | k⟩
    · exact first k
    · exact second k
    · rcases on_some (a := a) (b := b) (c := c) iw k with ⟨s, s0, s1, ew⟩ | ⟨s, s0, s1, ew⟩ | ⟨s, s0, s1, ew⟩ <;>
        rcases on_some (a := d) (b := e) (c := f) iv l with ⟨t, t0, t1, ev⟩ | ⟨t, t0, t1, ev⟩ | ⟨t, t0, t1, ev⟩ <;>
        rw [ew, ev] at near <;> have := segment_least ht s0 s1 t0 t1 hr near ho (by assumption) <;> grind
    · rcases k with k | k | k
      · rcases pierced_is_found iw iv meet k with m | m
        · exact absurd (Or.inl (Or.inl m)) hit
        · exact first m
      · rcases pierced_is_found (in_roll.mpr iw) iv (by rw [at_roll]; exact meet) k with m | m
        · exact absurd (Or.inl (Or.inr (Or.inl m))) hit
        · exact first (corner_roll.mp m)
      · rcases pierced_is_found (in_roll.mpr (in_roll.mpr iw)) iv (by rw [at_roll, at_roll]; exact meet) k with m | m
        · exact absurd (Or.inl (Or.inr (Or.inr m))) hit
        · exact first (corner_roll.mp (corner_roll.mp m))
    · rcases k with k | k | k
      · rcases pierced_is_found iv iw meet.symm k with m | m
        · exact absurd (Or.inr (Or.inl m)) hit
        · exact second m
      · rcases pierced_is_found (in_roll.mpr iv) iw (by rw [at_roll]; exact meet.symm) k with m | m
        · exact absurd (Or.inr (Or.inr (Or.inl m))) hit
        · exact second (corner_roll.mp m)
      · rcases pierced_is_found (in_roll.mpr (in_roll.mpr iv)) iw (by rw [at_roll, at_roll]; exact meet.symm) k with m | m
        · exact absurd (Or.inr (Or.inr (Or.inr m))) hit
        · exact second (corner_roll.mp (corner_roll.mp m))

/-- **What `triangle_gap2` says is the distance of two places of the triangles**, so it is never too small -/
theorem triangle_gap_is_there (thin : Rat) (a b c d e f : V3 Rat) :
    ∃ w v, In w ∧ In v ∧ triangleGap thin a b c d e f = far2 (at3 a b c w) (at3 d e f v) := by
  have own (a b c : V3 Rat) (t : Rat) (h0 : 0 ≤ t) (h1 : t ≤ 1) :
      (∃ w, In w ∧ at3 a b c w = on a b t) ∧ (∃ w, In w ∧ at3 a b c w = on b c t) ∧ ∃ w, In w ∧ at3 a b c w = on c a t :=
    ⟨in_on h0 h1, in_roll_at (in_on h0 h1), in_roll_at (in_roll_at (in_on h0 h1))⟩
  have zero (x : V3 Rat) : 0 = far2 x x := by simp only [far2, V3.dot, V3.minus]; grind
  obtain ⟨through, sides⟩ := gap_is thin a b c d e f
  by_cases hit : (pierces a b d e f ∨ pierces b c d e f ∨ pierces c a d e f) ∨ (pierces d e a b c ∨ pierces e f a b c ∨ pierces f d a b c)
  · rw [through hit]
    rcases hit with (h | h | h) | (h | h | h) <;> obtain ⟨t, u, t0, t1, iu, eu⟩ := pierce_is_there h
    · obtain ⟨w, iw, ew⟩ := (own a b c t t0 t1).1; exact ⟨w, u, iw, iu, by rw [ew, eu]; exact zero _⟩
    · obtain ⟨w, iw, ew⟩ := (own a b c t t0 t1).2.1; exact ⟨w, u, iw, iu, by rw [ew, eu]; exact zero _⟩
    · obtain ⟨w, iw, ew⟩ := (own a b c t t0 t1).2.2; exact ⟨w, u, iw, iu, by rw [ew, eu]; exact zero _⟩
    · obtain ⟨w, iw, ew⟩ := (own d e f t t0 t1).1; exact ⟨u, w, iu, iw, by rw [ew, eu]; exact zero _⟩
    · obtain ⟨w, iw, ew⟩ := (own d e f t t0 t1).2.1; exact ⟨u, w, iu, iw, by rw [ew, eu]; exact zero _⟩
    · obtain ⟨w, iw, ew⟩ := (own d e f t t0 t1).2.2; exact ⟨u, w, iu, iw, by rw [ew, eu]; exact zero _⟩
  · obtain ⟨-, is⟩ := sides hit
    have edges (x y z u : V3 Rat) (hx : ∀ t, 0 ≤ t → t ≤ 1 → ∃ w, In w ∧ at3 a b c w = on x y t)
        (hz : ∀ t, 0 ≤ t → t ≤ 1 → ∃ w, In w ∧ at3 d e f w = on z u t) (h : triangleGap thin a b c d e f = segmentGap thin x y z u) :
        ∃ w v, In w ∧ In v ∧ triangleGap thin a b c d e f = far2 (at3 a b c w) (at3 d e f v) := by
      obtain ⟨s, t, s0, s1, t0, t1, eq⟩ := segment_there thin x y z u
      obtain ⟨w, iw, ew⟩ := hx s s0 s1
      obtain ⟨v, iv, ev⟩ := hz t t0 t1
      exact ⟨w, v, iw, iv, by rw [h, eq, ew, ev]⟩
    have first (x w : V3 Rat) (iw : In w) (ew : at3 a b c w = x) (h : triangleGap thin a b c d e f = pointGap thin x d e f) :
        ∃ w v, In w ∧ In v ∧ triangleGap thin a b c d e f = far2 (at3 a b c w) (at3 d e f v) := by
      obtain ⟨v, iv, eq⟩ := point_gap_is_there thin x d e f
      exact ⟨w, v, iw, iv, by rw [h, eq, ew]⟩
    have second (x v : V3 Rat) (iv : In v) (ev : at3 d e f v = x) (h : triangleGap thin a b c d e f = pointGap thin x a b c) :
        ∃ w v, In w ∧ In v ∧ triangleGap thin a b c d e f = far2 (at3 a b c w) (at3 d e f v) := by
      obtain ⟨w, iw, eq⟩ := point_gap_is_there thin x a b c
      exact ⟨w, v, iw, iv, by rw [h, eq, ev, far_swapped]⟩
    have p1 : In ⟨1, 0, 0⟩ := by simp only [In]; decide +kernel
    have p2 : In ⟨0, 1, 0⟩ := by simp only [In]; decide +kernel
    have p3 : In ⟨0, 0, 1⟩ := by simp only [In]; decide +kernel
    have a1 := fun t h0 h1 => (own a b c t h0 h1).1
    have a2 := fun t h0 h1 => (own a b c t h0 h1).2.1
    have a3 := fun t h0 h1 => (own a b c t h0 h1).2.2
    have d1 := fun t h0 h1 => (own d e f t h0 h1).1
    have d2 := fun t h0 h1 => (own d e f t h0 h1).2.1
    have d3 := fun t h0 h1 => (own d e f t h0 h1).2.2
    simp only [sidesAndCorners, List.mem_cons, List.not_mem_nil, or_false] at is
    rcases is with h | h | h | h | h | h | h | h | h | h | h | h | h | h | h
    · exact edges _ _ _ _ a1 d1 h
    · exact first _ _ p1 (Spot.at_a ..) h
    · exact second _ _ p1 (Spot.at_a ..) h
    · exact first _ _ p2 (Spot.at_b ..) h
    · exact second _ _ p2 (Spot.at_b ..) h
    · exact first _ _ p3 (Spot.at_c ..) h
    · exact second _ _ p3 (Spot.at_c ..) h
    · exact edges _ _ _ _ a2 d1 h
    · exact edges _ _ _ _ a2 d2 h
    · exact edges _ _ _ _ a2 d3 h
    · exact edges _ _ _ _ a3 d1 h
    · exact edges _ _ _ _ a3 d2 h
    · exact edges _ _ _ _ a3 d3 h
    · exact edges _ _ _ _ a1 d2 h
    · exact edges _ _ _ _ a1 d3 h

/-- Plain examples: a corner over a face, two sides that cross over each other, a side through a face, and two that lie in one plane -/
example : triangleGap (1/100000000000000) ⟨0, 0, 0⟩ ⟨4, 0, 0⟩ ⟨0, 4, 0⟩ ⟨1, 1, 2⟩ ⟨1, 1, 5⟩ ⟨2, 1, 5⟩ = 4
    ∧ triangleGap (1/100000000000000) ⟨0, 0, 0⟩ ⟨4, 0, 0⟩ ⟨2, 0, -3⟩ ⟨2, -2, 1⟩ ⟨2, 2, 1⟩ ⟨2, 0, 4⟩ = 1
    ∧ triangleGap (1/100000000000000) ⟨0, 0, 0⟩ ⟨4, 0, 0⟩ ⟨0, 4, 0⟩ ⟨1, 1, -1⟩ ⟨1, 1, 5⟩ ⟨2, 1, 5⟩ = 0
    ∧ triangleGap (1/100000000000000) ⟨0, 0, 0⟩ ⟨4, 0, 0⟩ ⟨0, 4, 0⟩ ⟨5, 0, 0⟩ ⟨9, 0, 0⟩ ⟨5, 4, 0⟩ = 1 := by decide +kernel

end Proofs.Triangles
