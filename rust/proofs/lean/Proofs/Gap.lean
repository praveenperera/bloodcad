import Proofs.Movement

/-!
The least distance of two triangles, as `triangle_gap2` in `crates/kernel/src/gap.rs` and `Triangle::closest` in
`crates/check/src/mesh.rs` look for it: at the corners, between the sides, and where a side goes through the other triangle

All of this is about exact numbers. A place of a triangle is told by three weights that are not below zero and are 1 together
-/

namespace Proofs.Gap
open Proofs Proofs.Movement

/-- The square of the distance -/
def far2 (x y : V3 Rat) : Rat := (x.minus y).dot (x.minus y)

/-- The place in a triangle that has these weights -/
def at3 (a b c w : V3 Rat) : V3 Rat := ((a.times w.x).plus (b.times w.y)).plus (c.times w.z)

/-- Whether weights are those of a place in the triangle -/
def In (w : V3 Rat) : Prop := 0 ≤ w.x ∧ 0 ≤ w.y ∧ 0 ≤ w.z ∧ w.x + w.y + w.z = 1

/-- On a side at least one weight is zero -/
def Side (w : V3 Rat) : Prop := w.x = 0 ∨ w.y = 0 ∨ w.z = 0

/-- At a corner two of them are -/
def Corner (w : V3 Rat) : Prop := w.y = 0 ∧ w.z = 0 ∨ w.z = 0 ∧ w.x = 0 ∨ w.x = 0 ∧ w.y = 0

theorem square (x : Rat) : 0 ≤ x * x := by
  rcases (by grind : 0 ≤ x ∨ 0 ≤ -x) with h | h
  · exact Rat.mul_nonneg h h
  · have := Rat.mul_nonneg h h; grind

theorem dot_self (v : V3 Rat) : 0 ≤ v.dot v := by
  have := square v.x; have := square v.y; have := square v.z
  simp only [V3.dot]; grind

theorem zero_of_square {x : Rat} (h : x * x = 0) : x = 0 := by
  rcases Rat.mul_eq_zero.mp h with h | h <;> exact h

theorem dot_self_zero {v : V3 Rat} (h : v.dot v = 0) : v = V3.zero := by
  have a := square v.x; have b := square v.y; have c := square v.z
  simp only [V3.dot] at h
  have x := zero_of_square (by grind : v.x * v.x = 0)
  have y := zero_of_square (by grind : v.y * v.y = 0)
  have z := zero_of_square (by grind : v.z * v.z = 0)
  ext <;> simpa [V3.zero]

/-- What gets less at an even rate and is not below zero reaches zero, and the first of several to do so leaves the others there -/
theorem first_to_end (l : List (Rat × Rat)) (h : ∀ x ∈ l, 0 ≤ x.1) (falls : ∃ x ∈ l, x.2 < 0) :
    ∃ t, 0 ≤ t ∧ (∀ x ∈ l, 0 ≤ x.1 + t * x.2) ∧ ∃ x ∈ l, x.1 + t * x.2 = 0 := by
  induction l with
  | nil => simp at falls
  | cons p l ih =>
    have hp := h p (by simp)
    have rest : ∀ x ∈ l, 0 ≤ x.1 := fun x hx => h x (by simp [hx])
    have own (n : p.2 < 0) : 0 ≤ p.1 / -p.2 ∧ p.1 + p.1 / -p.2 * p.2 = 0 := by
      have e : p.1 / -p.2 * -p.2 = p.1 := Rat.div_mul_cancel (by grind)
      refine ⟨?_, by grind⟩
      refine Rat.le_of_mul_le_mul_right (?_ : 0 * -p.2 ≤ p.1 / -p.2 * -p.2) (by grind)
      rw [e]; grind
    by_cases some : ∃ x ∈ l, x.2 < 0
    · obtain ⟨t, t0, all, y, hy, ey⟩ := ih rest some
      by_cases good : 0 ≤ p.1 + t * p.2
      · exact ⟨t, t0, by simp only [List.mem_cons]; rintro x (rfl | hx); exact good; exact all x hx, y, by simp [hy], ey⟩
      · have n : p.2 < 0 := by
          refine Classical.byContradiction fun no => good ?_
          have := Rat.mul_nonneg t0 (by grind : 0 ≤ p.2)
          grind
        obtain ⟨s0, es⟩ := own n
        generalize p.1 / -p.2 = s at s0 es
        have st : s ≤ t := by
          refine Classical.byContradiction fun no => good ?_
          have := Rat.mul_le_mul_of_nonneg_right (by grind : t ≤ s) (by grind : 0 ≤ -p.2)
          grind
        refine ⟨s, s0, ?_, p, by simp, es⟩
        simp only [List.mem_cons]
        rintro x (rfl | hx)
        · grind
        · have a := all x hx
          have b := rest x hx
          rcases (by grind : 0 ≤ x.2 ∨ 0 ≤ -x.2) with k | k
          · have := Rat.mul_nonneg s0 k; grind
          · have := Rat.mul_le_mul_of_nonneg_right st k; grind
    · have n : p.2 < 0 := by
        obtain ⟨x, hx, nx⟩ := falls
        rcases List.mem_cons.mp hx with rfl | hx
        · exact nx
        · exact absurd ⟨x, hx, nx⟩ some
      obtain ⟨s0, es⟩ := own n
      refine ⟨_, s0, ?_, p, by simp, es⟩
      simp only [List.mem_cons]
      rintro x (rfl | hx)
      · grind
      · have := rest x hx
        have k : 0 ≤ x.2 := by
          refine Classical.byContradiction fun no => some ⟨x, hx, by grind⟩
        have := Rat.mul_nonneg s0 k; grind

/-- A way in the plane of a triangle is made of its sides -/
theorem in_plane {c d v : V3 Rat} (h : v.dot (c.cross d) = 0) :
    v.times ((c.cross d).dot (c.cross d))
      = (c.times ((v.cross d).dot (c.cross d))).plus (d.times ((c.cross v).dot (c.cross d))) := by
  simp only [V3.dot, V3.cross] at h
  ext <;> simp only [V3.times, V3.plus, V3.dot, V3.cross] <;> grind

/-- Sides of a triangle without area lie along each other -/
theorem along {c d : V3 Rat} (h : c.cross d = V3.zero) :
    ∃ p q : Rat, (p ≠ 0 ∨ q ≠ 0) ∧ (c.times p).plus (d.times q) = V3.zero := by
  by_cases k : c.dot c = 0
  · refine ⟨1, 0, by simp, ?_⟩
    rw [dot_self_zero k]; ext <;> simp only [V3.times, V3.plus, V3.zero] <;> grind
  · refine ⟨-(c.dot d), c.dot c, Or.inr k, ?_⟩
    have hx := congrArg V3.x h; have hy := congrArg V3.y h; have hz := congrArg V3.z h
    ext <;> simp only [V3.times, V3.plus, V3.zero, V3.dot, V3.cross] at * <;> grind

/-- Two planes always have a direction in common, so both places can go along it side by side -/
theorem common_way (a b c d : V3 Rat) :
    ∃ p q r s : Rat, (p ≠ 0 ∨ q ≠ 0 ∨ r ≠ 0 ∨ s ≠ 0)
      ∧ (a.times p).plus (b.times q) = (c.times r).plus (d.times s) := by
  by_cases flat : c.cross d = V3.zero
  · obtain ⟨r, s, n, e⟩ := along flat
    refine ⟨0, 0, r, s, by grind, ?_⟩
    rw [e]; ext <;> simp only [V3.times, V3.plus, V3.zero] <;> grind
  · by_cases h : a.dot (c.cross d) = 0
    · refine ⟨(c.cross d).dot (c.cross d), 0, (a.cross d).dot (c.cross d), (c.cross a).dot (c.cross d),
        Or.inl fun k => flat (dot_self_zero k), ?_⟩
      rw [← in_plane h]; ext <;> simp only [V3.times, V3.plus] <;> grind
    · refine ⟨-(b.dot (c.cross d)), a.dot (c.cross d), (a.cross b).dot d, -((a.cross b).dot c), by simp [h], ?_⟩
      ext <;> simp only [V3.times, V3.plus, V3.dot, V3.cross] <;> grind

/-- How weights change on a way along `p` first sides and `q` second ones -/
def turnTo (p q : Rat) : V3 Rat := ⟨-(p + q), p, q⟩

theorem at_later (a b c w : V3 Rat) (p q t : Rat) : at3 a b c (w.plus ((turnTo p q).times t))
    = (at3 a b c w).plus ((((b.minus a).times p).plus ((c.minus a).times q)).times t) := by
  ext <;> simp only [at3, turnTo, V3.plus, V3.minus, V3.times] <;> grind

theorem some_falls {p q : Rat} (h : p ≠ 0 ∨ q ≠ 0) : -(p + q) < 0 ∨ p < 0 ∨ q < 0 := by grind

/-- **Both places go on until one comes to a side.** They go side by side when `k` is 0, and towards each other when it is 1. `flat` says
that the first one stays on the side on which it already is -/
theorem go_on {a b c d e f w v : V3 Rat} {p q r s k : Rat} (hw : In w) (hv : In v) (hk : k = 0 ∨ k = 1)
    (falls : k = 1 ∨ p ≠ 0 ∨ q ≠ 0 ∨ r ≠ 0 ∨ s ≠ 0) (flat : Prop) (still : flat → q = 0 ∧ w.z = 0)
    (way : (((b.minus a).times p).plus ((c.minus a).times q)).minus (((e.minus d).times r).plus ((f.minus d).times s))
      = ((at3 d e f v).minus (at3 a b c w)).times k) :
    ∃ w' v', In w' ∧ In v' ∧ far2 (at3 a b c w') (at3 d e f v') ≤ far2 (at3 a b c w) (at3 d e f v) ∧ (flat → w'.z = 0)
      ∧ (Side v' ∨ w'.x = 0 ∨ w'.y = 0 ∨ ¬ flat ∧ w'.z = 0 ∨ k = 1 ∧ at3 a b c w' = at3 d e f v') := by
  obtain ⟨x0, y0, z0, one⟩ := hw
  obtain ⟨u0, v0, t0, two⟩ := hv
  let l : List (Rat × Rat) := [(1, -k), (w.x, -(p + q)), (w.y, p), (v.x, -(r + s)), (v.y, r), (v.z, s)]
  have base : ∀ x ∈ l, 0 ≤ x.1 := by simp only [l, List.mem_cons]; grind
  -- the third weight of the first place counts only when it may change
  have both : ∃ t, 0 ≤ t ∧ (∀ x ∈ l, 0 ≤ x.1 + t * x.2) ∧ 0 ≤ w.z + t * q
      ∧ ((∃ x ∈ l, x.1 + t * x.2 = 0) ∨ ¬ flat ∧ w.z + t * q = 0) := by
    by_cases fl : flat
    · obtain ⟨q0, wz⟩ := still fl
      have : ∃ x ∈ l, x.2 < 0 := by simp only [l, List.mem_cons, List.not_mem_nil, or_false, exists_eq_or_imp, exists_eq_left]; grind
      obtain ⟨t, h0, all, last⟩ := first_to_end l base this
      exact ⟨t, h0, all, by grind, Or.inl last⟩
    · have : ∃ x ∈ (w.z, q) :: l, x.2 < 0 := by
        simp only [l, List.mem_cons, List.not_mem_nil, or_false, exists_eq_or_imp, exists_eq_left]; grind
      obtain ⟨t, h0, all, last⟩ := first_to_end ((w.z, q) :: l) (by simp only [List.mem_cons]; grind) this
      refine ⟨t, h0, fun x hx => all x (by simp [hx]), all (w.z, q) (by simp), ?_⟩
      obtain ⟨x, hx, ex⟩ := last
      rcases List.mem_cons.mp hx with rfl | hx
      · exact Or.inr ⟨fl, ex⟩
      · exact Or.inl ⟨x, hx, ex⟩
  obtain ⟨t, h0, all, zz, last⟩ := both
  simp only [l, List.mem_cons, List.not_mem_nil, or_false, exists_eq_or_imp, exists_eq_left, forall_eq_or_imp, forall_eq] at all last
  obtain ⟨tk, ax, ay, bx, by', bz⟩ := all
  have apart : (at3 a b c (w.plus ((turnTo p q).times t))).minus (at3 d e f (v.plus ((turnTo r s).times t)))
      = ((at3 a b c w).minus (at3 d e f v)).times (1 - k * t) := by
    rw [at_later, at_later]
    generalize ((b.minus a).times p).plus ((c.minus a).times q) = m at way
    generalize ((e.minus d).times r).plus ((f.minus d).times s) = n at way
    generalize at3 a b c w = x at way ⊢
    generalize at3 d e f v = y at way ⊢
    have hx := congrArg V3.x way; have hy := congrArg V3.y way; have hz := congrArg V3.z way
    ext <;> simp only [V3.plus, V3.minus, V3.times] at * <;> grind
  refine ⟨w.plus ((turnTo p q).times t), v.plus ((turnTo r s).times t), ?_, ?_, ?_, ?_, ?_⟩
  · refine ⟨?_, ?_, ?_, ?_⟩ <;> simp only [V3.plus, V3.times, turnTo] <;> grind
  · refine ⟨?_, ?_, ?_, ?_⟩ <;> simp only [V3.plus, V3.times, turnTo] <;> grind
  · simp only [far2]; rw [apart]
    have same : (((at3 a b c w).minus (at3 d e f v)).times (1 - k * t)).dot (((at3 a b c w).minus (at3 d e f v)).times (1 - k * t))
        = ((1 - k * t) * (1 - k * t)) * ((at3 a b c w).minus (at3 d e f v)).dot ((at3 a b c w).minus (at3 d e f v)) := by
      simp only [V3.dot, V3.times]; grind
    rw [same]
    have less : (1 - k * t) * (1 - k * t) ≤ 1 := by
      rcases hk with rfl | rfl
      · grind
      · have := square_le (by grind : 0 ≤ 1 - 1 * t) (by grind : 1 - 1 * t ≤ 1); grind
    have := Rat.mul_le_mul_of_nonneg_right less (dot_self ((at3 a b c w).minus (at3 d e f v)))
    grind
  · intro fl
    have := still fl
    simp only [V3.plus, V3.times, turnTo]; grind
  · simp only [Side, V3.plus, V3.times, turnTo]
    rcases last with (h | h | h | h | h | h) | ⟨n, h⟩
    · refine Or.inr (Or.inr (Or.inr (Or.inr ?_)))
      have z : 1 - k * t = 0 := by grind
      refine ⟨by grind, ?_⟩
      rw [z] at apart
      simp only [V3.plus, V3.times, turnTo] at apart
      have hx := congrArg V3.x apart; have hy := congrArg V3.y apart; have hz := congrArg V3.z apart
      ext
      · simp only [V3.minus] at hx; grind
      · simp only [V3.minus] at hy; grind
      · simp only [V3.minus] at hz; grind
    · exact Or.inr (Or.inl (by grind))
    · exact Or.inr (Or.inr (Or.inl (by grind)))
    · exact Or.inl (Or.inl (by grind))
    · exact Or.inl (Or.inr (Or.inl (by grind)))
    · exact Or.inl (Or.inr (Or.inr (by grind)))
    · exact Or.inr (Or.inr (Or.inr (Or.inl ⟨n, by grind⟩)))

/-- Where a side goes through the plane of the other triangle and the place lies on it -/
def Through (a b n w : V3 Rat) : Prop := w.z = 0 ∧ (b.minus a).dot n ≠ 0

/-- A place on the first side gets to a corner, or the other one gets to a side, or they meet where the side goes through -/
theorem from_first_side {a b c d e f w v : V3 Rat} (hw : In w) (hv : In v) (hz : w.z = 0) :
    ∃ w' v', In w' ∧ In v' ∧ far2 (at3 a b c w') (at3 d e f v') ≤ far2 (at3 a b c w) (at3 d e f v) ∧ w'.z = 0
      ∧ (Corner w' ∨ Side v' ∨ at3 a b c w' = at3 d e f v' ∧ Through a b ((e.minus d).cross (f.minus d)) w') := by
  have done {p r s k : Rat} (hk : k = 0 ∨ k = 1 ∧ (b.minus a).dot ((e.minus d).cross (f.minus d)) ≠ 0) (falls : k = 1 ∨ p ≠ 0 ∨ r ≠ 0 ∨ s ≠ 0)
      (way : (((b.minus a).times p).plus ((c.minus a).times 0)).minus (((e.minus d).times r).plus ((f.minus d).times s))
        = ((at3 d e f v).minus (at3 a b c w)).times k) :
      ∃ w' v', In w' ∧ In v' ∧ far2 (at3 a b c w') (at3 d e f v') ≤ far2 (at3 a b c w) (at3 d e f v) ∧ w'.z = 0
        ∧ (Corner w' ∨ Side v' ∨ at3 a b c w' = at3 d e f v' ∧ Through a b ((e.minus d).cross (f.minus d)) w') := by
    obtain ⟨w', v', iw, iv, less, z, last⟩ := go_on hw hv (by grind) (by grind) True (fun _ => ⟨rfl, hz⟩) way
    refine ⟨w', v', iw, iv, less, z trivial, ?_⟩
    have := z trivial
    simp only [Corner]
    rcases last with h | h | h | h | h
    · exact Or.inr (Or.inl h)
    · exact Or.inl (Or.inr (Or.inl ⟨this, h⟩))
    · exact Or.inl (Or.inl ⟨h, this⟩)
    · exact absurd trivial h.1
    · exact Or.inr (Or.inr ⟨h.2, this, by have := h.1; grind⟩)
  by_cases flat : (e.minus d).cross (f.minus d) = V3.zero
  · obtain ⟨r, s, n, z⟩ := along flat
    refine done (p := 0) (r := r) (s := s) (Or.inl rfl) (by grind) ?_
    rw [z]; ext <;> simp only [V3.times, V3.plus, V3.minus, V3.zero] <;> grind
  · have size : ((e.minus d).cross (f.minus d)).dot ((e.minus d).cross (f.minus d)) ≠ 0 := fun k => flat (dot_self_zero k)
    by_cases h : (b.minus a).dot ((e.minus d).cross (f.minus d)) = 0
    · refine done (Or.inl rfl) (Or.inr (Or.inl size)) (r := ((b.minus a).cross (f.minus d)).dot ((e.minus d).cross (f.minus d)))
        (s := ((e.minus d).cross (b.minus a)).dot ((e.minus d).cross (f.minus d))) ?_
      rw [← in_plane h]; ext <;> simp only [V3.times, V3.plus, V3.minus] <;> grind
    · have cross := h
      -- where the line of the side goes through the plane of the other triangle, both places can come together
      generalize hn : (e.minus d).cross (f.minus d) = n at size h
      generalize hp : (((at3 d e f v).minus (at3 a b c w)).dot n) / (b.minus a).dot n = p
      have ep : p * (b.minus a).dot n = ((at3 d e f v).minus (at3 a b c w)).dot n := by
        rw [← hp]; exact Rat.div_mul_cancel h
      generalize hg : ((b.minus a).times p).minus ((at3 d e f v).minus (at3 a b c w)) = g
      have flat_g : g.dot n = 0 := by
        rw [← hg]; simp only [V3.dot, V3.minus, V3.times] at ep ⊢; grind
      have made := in_plane (c := e.minus d) (d := f.minus d) (v := g) (by rw [hn]; exact flat_g)
      rw [hn] at made
      rw [← hn]
      refine done (p := p) (r := (g.cross (f.minus d)).dot n / n.dot n) (s := ((e.minus d).cross g).dot n / n.dot n)
        (Or.inr ⟨rfl, cross⟩) (Or.inl rfl) ?_
      have er : (g.cross (f.minus d)).dot n / n.dot n * n.dot n = (g.cross (f.minus d)).dot n := Rat.div_mul_cancel size
      have es : ((e.minus d).cross g).dot n / n.dot n * n.dot n = ((e.minus d).cross g).dot n := Rat.div_mul_cancel size
      generalize (g.cross (f.minus d)).dot n / n.dot n = r at er ⊢
      generalize ((e.minus d).cross g).dot n / n.dot n = s at es ⊢
      rw [← er, ← es] at made
      have cancel {x y : Rat} (h : (x - y) * n.dot n = 0) : x = y := by
        rcases Rat.mul_eq_zero.mp h with h | h
        · grind
        · exact absurd h size
      have hx := congrArg V3.x made; have hy := congrArg V3.y made; have hz := congrArg V3.z made
      have made : g = ((e.minus d).times r).plus ((f.minus d).times s) := by
        generalize n.dot n = m at *
        ext <;> refine cancel ?_ <;> simp only [V3.times, V3.plus] at * <;> grind
      rw [← made, ← hg]
      ext <;> simp only [V3.times, V3.plus, V3.minus] <;> grind

/-- The corners in another order, and the same places -/
def roll (w : V3 Rat) : V3 Rat := ⟨w.y, w.z, w.x⟩
theorem at_roll (a b c w : V3 Rat) : at3 b c a (roll w) = at3 a b c w := by
  ext <;> simp only [at3, roll, V3.plus, V3.times] <;> grind
theorem in_roll {w : V3 Rat} : In (roll w) ↔ In w := by simp only [In, roll]; grind
theorem corner_roll {w : V3 Rat} : Corner (roll w) ↔ Corner w := by simp only [Corner, roll]; grind
theorem side_roll {w : V3 Rat} : Side (roll w) ↔ Side w := by simp only [Side, roll]; grind
theorem roll_back (w : V3 Rat) : ∃ u, roll u = w := ⟨⟨w.z, w.x, w.y⟩, rfl⟩

/-- Where one of the three sides goes through the plane of the other triangle, whose normal is `n` -/
def Pierced (a b c n w : V3 Rat) : Prop := Through a b n w ∨ Through b c n (roll w) ∨ Through c a n (roll (roll w))

/-- What the search among corners and sides finds: a pair of places that is one of its candidates -/
def Candidate (a b c d e f w v : V3 Rat) : Prop :=
  Corner w ∨ Corner v ∨ Side w ∧ Side v
    ∨ at3 a b c w = at3 d e f v
      ∧ (Pierced a b c ((e.minus d).cross (f.minus d)) w ∨ Pierced d e f ((b.minus a).cross (c.minus a)) v)

theorem from_side {a b c d e f w v : V3 Rat} (hw : In w) (hv : In v) (hs : Side w) :
    ∃ w' v', In w' ∧ In v' ∧ far2 (at3 a b c w') (at3 d e f v') ≤ far2 (at3 a b c w) (at3 d e f v) ∧ Side w'
      ∧ (Corner w' ∨ Side v' ∨ at3 a b c w' = at3 d e f v' ∧ Pierced a b c ((e.minus d).cross (f.minus d)) w') := by
  rcases hs with h | h | h
  · obtain ⟨w', v', iw, iv, less, z, last⟩ := from_first_side (a := b) (b := c) (c := a) (d := d) (e := e) (f := f) (in_roll.mpr hw) hv h
    obtain ⟨u, rfl⟩ := roll_back w'
    rw [at_roll] at less last; rw [at_roll] at less
    exact ⟨u, v', in_roll.mp iw, iv, less, side_roll.mp (Or.inr (Or.inr z)), by rw [corner_roll] at last; simp only [Pierced]; grind⟩
  · obtain ⟨w', v', iw, iv, less, z, last⟩ := from_first_side (a := c) (b := a) (c := b) (d := d) (e := e) (f := f)
      (in_roll.mpr (in_roll.mpr hw)) hv h
    obtain ⟨u, rfl⟩ := roll_back w'
    obtain ⟨u, rfl⟩ := roll_back u
    rw [at_roll, at_roll] at less last; rw [at_roll, at_roll] at less
    exact ⟨u, v', in_roll.mp (in_roll.mp iw), iv, less, side_roll.mp (side_roll.mp (Or.inr (Or.inr z))),
      by rw [corner_roll, corner_roll] at last; simp only [Pierced]; grind⟩
  · obtain ⟨w', v', iw, iv, less, z, last⟩ := from_first_side (a := a) (b := b) (c := c) (d := d) (e := e) (f := f) hw hv h
    exact ⟨w', v', iw, iv, less, Or.inr (Or.inr z), by simp only [Pierced]; grind⟩

theorem far_swapped (x y : V3 Rat) : far2 x y = far2 y x := by simp only [far2, V3.dot, V3.minus]; grind

/-- **No two places of two triangles are closer than the candidates of the search.** For any two places there is a pair that is no farther
apart, in which one is a corner, or both lie on sides, or a side goes through the other triangle. The search looks at all of those -/
theorem least_is_a_candidate (a b c d e f : V3 Rat) {w v : V3 Rat} (hw : In w) (hv : In v) :
    ∃ w' v', In w' ∧ In v' ∧ far2 (at3 a b c w') (at3 d e f v') ≤ far2 (at3 a b c w) (at3 d e f v)
      ∧ Candidate a b c d e f w' v' := by
  -- first both go side by side until one is on a side
  obtain ⟨p, q, r, s, n, way⟩ := common_way (b.minus a) (c.minus a) (e.minus d) (f.minus d)
  obtain ⟨w₁, v₁, iw, iv, less, -, last⟩ := go_on (a := a) (b := b) (c := c) (d := d) (e := e) (f := f) hw hv (Or.inl rfl)
    (Or.inr n) False (fun h => h.elim) (by rw [way]; ext <;> simp only [V3.minus, V3.times] <;> grind)
  have own (h : Side w₁) : ∃ w' v', In w' ∧ In v' ∧ far2 (at3 a b c w') (at3 d e f v') ≤ far2 (at3 a b c w) (at3 d e f v)
      ∧ Candidate a b c d e f w' v' := by
    obtain ⟨w₂, v₂, iw, iv, less', side, last⟩ := from_side (a := a) (b := b) (c := c) (d := d) (e := e) (f := f) iw iv h
    refine ⟨w₂, v₂, iw, iv, Rat.le_trans less' less, ?_⟩
    simp only [Candidate]; grind
  have other (h : Side v₁) : ∃ w' v', In w' ∧ In v' ∧ far2 (at3 a b c w') (at3 d e f v') ≤ far2 (at3 a b c w) (at3 d e f v)
      ∧ Candidate a b c d e f w' v' := by
    obtain ⟨v₂, w₂, iv, iw, less', side, last⟩ := from_side (a := d) (b := e) (c := f) (d := a) (e := b) (f := c) iv iw h
    refine ⟨w₂, v₂, iw, iv, ?_, ?_⟩
    · rw [far_swapped, far_swapped (at3 a b c w)]; rw [far_swapped (at3 a b c w₁), far_swapped (at3 a b c w)] at less
      exact Rat.le_trans less' less
    · simp only [Candidate]; grind
  -- when they have met in the middle of both, any way inside leads on to a side
  rcases last with h | h | h | h | h
  · exact other h
  · exact own (Or.inl h)
  · exact own (Or.inr (Or.inl h))
  · exact own (Or.inr (Or.inr h.2))
  · exact absurd h.1 (by decide +kernel)

end Proofs.Gap
