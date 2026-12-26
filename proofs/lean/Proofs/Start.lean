import Proofs.Look
import Proofs.Ties

/-!
Where a search for a shared ball can start

Two bodies without dents are each what lies behind some planes. Suppose that they share a place well inside both, and that neither lies in the
other. Then there is a place in both where a plane of one crosses a plane of the other. So a search that starts at all of those, and on the
surface of a body that lies in the other, has a start for every shared ball

The proof looks from the shared place along the way from a point that only the first body has to one that only the second one has. How far each
body reaches in that direction is one over the largest of some straight lines. At the start the first body reaches farther, and at the end the second
one. In between is the first place where they reach equally far
-/

namespace Proofs.Start
open Proofs Proofs.Movement Proofs.Triangles Proofs.Look

/-- A straight line over time -/
def val (l : Rat × Rat) (t : Rat) : Rat := l.1 + l.2 * t

/-- When a line is above all of some others: never, or from one time to another. The first time is that of the start, or one where it meets
a line that is less steep -/
theorem window (a : Rat × Rat) : ∀ bs : List (Rat × Rat), (∀ t, 0 ≤ t → t ≤ 1 → ∃ b ∈ bs, val a t < val b t) ∨ ∃ lo hi, 0 ≤ lo ∧ lo ≤ hi ∧ hi ≤ 1
    ∧ (∀ t, 0 ≤ t → t ≤ 1 → ((∀ b ∈ bs, val b t ≤ val a t) ↔ lo ≤ t ∧ t ≤ hi)) ∧ (lo = 0 ∨ ∃ b ∈ bs, val b lo = val a lo ∧ b.2 < a.2)
  | [] => Or.inr ⟨0, 1, by decide, by decide, by decide, fun t h0 h1 => by simp [h0, h1], Or.inl rfl⟩
  | c :: bs => by
    rcases window a bs with none_ | ⟨lo, hi, l0, lh, h1, range, first⟩
    · exact Or.inl fun t t0 t1 => by obtain ⟨b, hb, k⟩ := none_ t t0 t1; exact ⟨b, List.mem_cons_of_mem _ hb, k⟩
    -- never, when no time of the others is one of `c`
    have never (k : ∀ t, lo ≤ t → t ≤ hi → val a t < val c t) : ∀ t, 0 ≤ t → t ≤ 1 → ∃ b ∈ c :: bs, val a t < val b t := by
      intro t t0 t1
      by_cases i : lo ≤ t ∧ t ≤ hi
      · exact ⟨c, by simp, k t i.1 i.2⟩
      · have := fun h => i ((range t t0 t1).mp h)
        have ⟨b, k⟩ := Classical.not_forall.mp this
        have ⟨hb, k⟩ := Classical.not_imp.mp k
        exact ⟨b, List.mem_cons_of_mem _ hb, Rat.not_le.mp k⟩
    have both {lo' hi' : Rat} (k : ∀ t, 0 ≤ t → t ≤ 1 → (val c t ≤ val a t ∧ (lo ≤ t ∧ t ≤ hi) ↔ lo' ≤ t ∧ t ≤ hi')) :
        ∀ t, 0 ≤ t → t ≤ 1 → ((∀ b ∈ c :: bs, val b t ≤ val a t) ↔ lo' ≤ t ∧ t ≤ hi') := by
      intro t t0 t1
      rw [List.forall_mem_cons, range t t0 t1]; exact k t t0 t1
    have keep : lo = 0 ∨ ∃ b ∈ c :: bs, val b lo = val a lo ∧ b.2 < a.2 :=
      first.imp id fun ⟨b, hb, k⟩ => ⟨b, List.mem_cons_of_mem _ hb, k⟩
    have meets (q : a.2 ≠ c.2) : (a.2 - c.2) * ((c.1 - a.1) / (a.2 - c.2)) = c.1 - a.1 := by
      rw [Rat.mul_comm]; exact Rat.div_mul_cancel (by grind)
    rcases (by grind : a.2 = c.2 ∨ c.2 < a.2 ∨ a.2 < c.2) with q | q | q
    · by_cases p : c.1 ≤ a.1
      · exact Or.inr ⟨lo, hi, l0, lh, h1, both fun t _ _ => by simp only [val, q]; grind, keep⟩
      · exact Or.inl (never fun t _ _ => by simp only [val, q]; grind)
    · have e := meets (by grind)
      generalize (c.1 - a.1) / (a.2 - c.2) = s at e
      have at_ (t : Rat) : val a t - val c t = (a.2 - c.2) * (t - s) := by simp only [val]; grind
      have side (t : Rat) : val c t ≤ val a t ↔ s ≤ t := by
        have d : 0 < a.2 - c.2 := by grind
        constructor
        · intro k; exact Rat.not_lt.mp fun less => by have := Rat.mul_pos d (by grind : 0 < s - t); have := at_ t; grind
        · intro k; have := Rat.mul_nonneg (Rat.le_of_lt d) (by grind : 0 ≤ t - s); have := at_ t; grind
      by_cases i : hi < s
      · exact Or.inl (never fun t _ k => Rat.not_le.mp fun l => by have := (side t).mp l; grind)
      · by_cases j : s ≤ lo
        · exact Or.inr ⟨lo, hi, l0, lh, h1, both fun t _ _ => by rw [side]; grind, keep⟩
        · exact Or.inr ⟨s, hi, by grind, by grind, h1, both fun t _ _ => by rw [side]; grind,
            Or.inr ⟨c, by simp, by have := at_ s; grind, q⟩⟩
    · have e := meets (by grind)
      generalize (c.1 - a.1) / (a.2 - c.2) = s at e
      have at_ (t : Rat) : val c t - val a t = (c.2 - a.2) * (t - s) := by simp only [val]; grind
      have side (t : Rat) : val c t ≤ val a t ↔ t ≤ s := by
        have d : 0 < c.2 - a.2 := by grind
        constructor
        · intro k; exact Rat.not_lt.mp fun less => by have := Rat.mul_pos d (by grind : 0 < t - s); have := at_ t; grind
        · intro k; have := Rat.mul_nonneg (Rat.le_of_lt d) (by grind : 0 ≤ s - t); have := at_ t; grind
      by_cases i : s < lo
      · exact Or.inl (never fun t k _ => Rat.not_le.mp fun l => by have := (side t).mp l; grind)
      · by_cases j : hi ≤ s
        · exact Or.inr ⟨lo, hi, l0, lh, h1, both fun t _ _ => by rw [side]; grind, keep⟩
        · exact Or.inr ⟨lo, s, l0, by grind, by grind, both fun t _ _ => by rw [side]; grind, keep⟩

/-- When none of some lines is above all others at the start, none ever is, or there is a first time when one of them meets the highest other
one, coming from below -/
theorem first_time (bs : List (Rat × Rat)) : ∀ as : List (Rat × Rat), (∀ a ∈ as, ∃ b ∈ bs, val a 0 < val b 0) →
    (∀ t, 0 ≤ t → t ≤ 1 → ∀ a ∈ as, ∃ b ∈ bs, val a t < val b t) ∨ ∃ t, 0 ≤ t ∧ t ≤ 1 ∧ (∃ a ∈ as, ∃ b ∈ bs, val b t = val a t ∧ b.2 < a.2
      ∧ ∀ c ∈ bs, val c t ≤ val a t) ∧ ∀ s, 0 ≤ s → s < t → ∀ a ∈ as, ∃ b ∈ bs, val a s < val b s
  | [], _ => Or.inl fun _ _ _ _ h => by simp at h
  | c :: as, start => by
    have start' := fun a ha => start a (List.mem_cons_of_mem _ ha)
    have mine : (∀ t, 0 ≤ t → t ≤ 1 → ∃ b ∈ bs, val c t < val b t) ∨ ∃ t, 0 ≤ t ∧ t ≤ 1 ∧ (∃ b ∈ bs, val b t = val c t ∧ b.2 < c.2)
        ∧ (∀ b ∈ bs, val b t ≤ val c t) ∧ ∀ s, 0 ≤ s → s < t → ∃ b ∈ bs, val c s < val b s := by
      rcases window c bs with k | ⟨lo, hi, l0, lh, h1, range, first⟩
      · exact Or.inl k
      · refine Or.inr ⟨lo, l0, by grind, ?_, (range lo l0 (by grind)).mpr ⟨Rat.le_refl, lh⟩, fun s s0 s1 => ?_⟩
        · rcases first with rfl | k
          · obtain ⟨b, hb, less⟩ := start c (by simp)
            have := (range 0 Rat.le_refl (by decide)).mpr ⟨Rat.le_refl, lh⟩ b hb
            exact absurd this (Rat.not_le.mpr less)
          · exact k
        · have := fun h => (by grind : ¬ (lo ≤ s ∧ s ≤ hi)) ((range s s0 (by grind)).mp h)
          have ⟨b, k⟩ := Classical.not_forall.mp this
          have ⟨hb, k⟩ := Classical.not_imp.mp k
          exact ⟨b, hb, Rat.not_le.mp k⟩
    rcases mine with no | ⟨t, t0, t1, ⟨b, hb, e, less⟩, most, before⟩ <;> rcases first_time bs as start' with no' | ⟨u, u0, u1, ⟨a, ha, k⟩, before'⟩
    · exact Or.inl fun t t0 t1 a ha => by
        rcases List.mem_cons.mp ha with rfl | ha
        · exact no t t0 t1
        · exact no' t t0 t1 a ha
    · exact Or.inr ⟨u, u0, u1, ⟨a, List.mem_cons_of_mem _ ha, k⟩, fun s s0 s1 a ha => by
        rcases List.mem_cons.mp ha with rfl | ha
        · exact no s s0 (by grind)
        · exact before' s s0 s1 a ha⟩
    · exact Or.inr ⟨t, t0, t1, ⟨c, by simp, b, hb, e, less, most⟩, fun s s0 s1 a ha => by
        rcases List.mem_cons.mp ha with rfl | ha
        · exact before s s0 s1
        · exact no' s s0 (by grind) a ha⟩
    · by_cases i : t ≤ u
      · exact Or.inr ⟨t, t0, t1, ⟨c, by simp, b, hb, e, less, most⟩, fun s s0 s1 a ha => by
          rcases List.mem_cons.mp ha with rfl | ha
          · exact before s s0 s1
          · exact before' s s0 (by grind) a ha⟩
      · exact Or.inr ⟨u, u0, u1, ⟨a, List.mem_cons_of_mem _ ha, k⟩, fun s s0 s1 a ha => by
          rcases List.mem_cons.mp ha with rfl | ha
          · exact before s s0 (by grind)
          · exact before' s s0 s1 a ha⟩

/-- At that time the line that meets the others is above all of its own kind as well, or one of those would have come first -/
theorem first_is_highest {bs as : List (Rat × Rat)} {t : Rat} {a : Rat × Rat} (start : ∀ a ∈ as, ∃ b ∈ bs, val a 0 < val b 0) (t0 : 0 ≤ t) (t1 : t ≤ 1)
    (most : ∀ c ∈ bs, val c t ≤ val a t) (before : ∀ s, 0 ≤ s → s < t → ∀ a ∈ as, ∃ b ∈ bs, val a s < val b s) : ∀ c ∈ as, val c t ≤ val a t := by
  intro c hc
  refine Rat.not_lt.mp fun more => ?_
  rcases window c bs with k | ⟨lo, hi, l0, lh, h1, range, first⟩
  · obtain ⟨b, hb, k⟩ := k t t0 t1; have := most b hb; grind
  · have inside := (range t t0 t1).mp fun b hb => by have := most b hb; grind
    have at_lo := (range lo l0 (by grind)).mpr ⟨Rat.le_refl, lh⟩
    rcases first with rfl | ⟨b, hb, e, _⟩
    · obtain ⟨b, hb, less⟩ := start c hc
      have := at_lo b hb; grind
    · rcases (by grind : lo < t ∨ lo = t) with less | rfl
      · obtain ⟨b, hb, k⟩ := before lo l0 less c hc
        have := at_lo b hb; grind
      · have := most b hb; grind

/-- One over how far it is from `z` through the point between `x` and `y` to a plane, in lengths of that way -/
def reach (x y z : V3 Rat) (s : V3 Rat × Rat) : Rat × Rat :=
  (s.1.dot (x.minus z) / (s.2 - s.1.dot z), s.1.dot (y.minus x) / (s.2 - s.1.dot z))

theorem reach_is {x y z : V3 Rat} {s : V3 Rat × Rat} (inside : s.1.dot z < s.2) (t : Rat) :
    val (reach x y z s) t * (s.2 - s.1.dot z) = s.1.dot ((on x y t).minus z) := by
  have a : s.1.dot (x.minus z) / (s.2 - s.1.dot z) * (s.2 - s.1.dot z) = s.1.dot (x.minus z) := Rat.div_mul_cancel (by grind)
  have b : s.1.dot (y.minus x) / (s.2 - s.1.dot z) * (s.2 - s.1.dot z) = s.1.dot (y.minus x) := Rat.div_mul_cancel (by grind)
  have e : s.1.dot ((on x y t).minus z) = s.1.dot (x.minus z) + t * s.1.dot (y.minus x) := by
    simp only [on, V3.dot, V3.minus, V3.plus, V3.times]; grind
  rw [e]
  generalize s.1.dot (x.minus z) / (s.2 - s.1.dot z) = u at *
  generalize s.1.dot (y.minus x) / (s.2 - s.1.dot z) = v at *
  simp only [val, reach]; grind

/-- The bodies cross at a place that both have, when the shared place is beside the way from one point to the other -/
theorem cross_beside {as bs : List (V3 Rat × Rat)} {x y z : V3 Rat} (za : ∀ s ∈ as, s.1.dot z < s.2) (zb : ∀ s ∈ bs, s.1.dot z < s.2)
    (xa : Behind as x) (xb : ¬ Behind bs x) (yb : Behind bs y) (ya : ¬ Behind as y) (ends : ∀ d : V3 Rat, d ≠ ⟨0, 0, 0⟩ → ∃ s ∈ as, 0 < s.1.dot d)
    (beside : ∀ t, on x y t ≠ z) : ∃ p, Behind as p ∧ Behind bs p ∧ ∃ m ∈ as, ∃ n ∈ bs, m.1.dot p = m.2 ∧ n.1.dot p = n.2 ∧ ∀ k, m.1 ≠ n.1.times k := by
  have out {l : List (V3 Rat × Rat)} {q : V3 Rat} (h : ¬ Behind l q) : ∃ s ∈ l, s.2 < s.1.dot q := by
    obtain ⟨s, k⟩ := Classical.not_forall.mp h
    obtain ⟨hs, k⟩ := Classical.not_imp.mp k
    exact ⟨s, hs, Rat.not_le.mp k⟩
  have low {s : V3 Rat × Rat} {t : Rat} (i : s.1.dot z < s.2) (k : s.1.dot (on x y t) ≤ s.2) : val (reach x y z s) t ≤ 1 := by
    refine Rat.not_lt.mp fun more => ?_
    have := Rat.mul_pos (by grind : 0 < val (reach x y z s) t - 1) (by grind : 0 < s.2 - s.1.dot z)
    have := reach_is (x := x) (y := y) i t
    have e : s.1.dot ((on x y t).minus z) = s.1.dot (on x y t) - s.1.dot z := by simp only [V3.dot, V3.minus]; grind
    grind
  have high {s : V3 Rat × Rat} {t : Rat} (i : s.1.dot z < s.2) (k : s.2 < s.1.dot (on x y t)) : 1 < val (reach x y z s) t := by
    refine Rat.not_le.mp fun less => ?_
    have := Rat.mul_nonneg (by grind : 0 ≤ 1 - val (reach x y z s) t) (by grind : 0 ≤ s.2 - s.1.dot z)
    have := reach_is (x := x) (y := y) i t
    have e : s.1.dot ((on x y t).minus z) = s.1.dot (on x y t) - s.1.dot z := by simp only [V3.dot, V3.minus]; grind
    grind
  have at0 : on x y 0 = x := by simp only [on, V3.plus, V3.minus, V3.times]; ext <;> grind
  have at1 : on x y 1 = y := by simp only [on, V3.plus, V3.minus, V3.times]; ext <;> grind
  have start : ∀ a ∈ as.map (reach x y z), ∃ b ∈ bs.map (reach x y z), val a 0 < val b 0 := by
    intro a ha
    obtain ⟨s, hs, rfl⟩ := List.mem_map.mp ha
    obtain ⟨u, hu, k⟩ := out xb
    refine ⟨_, List.mem_map_of_mem hu, ?_⟩
    have := low (t := 0) (za s hs) (by rw [at0]; exact xa s hs)
    have := high (t := 0) (zb u hu) (by rw [at0]; exact k)
    grind
  rcases first_time _ _ start with never | ⟨t, t0, t1, ⟨a, ha, b, hb, e, less, most⟩, before⟩
  · obtain ⟨s, hs, k⟩ := out ya
    obtain ⟨b, hb, l⟩ := never 1 (by decide) Rat.le_refl _ (List.mem_map_of_mem hs)
    obtain ⟨u, hu, rfl⟩ := List.mem_map.mp hb
    have := high (t := 1) (za s hs) (by rw [at1]; exact k)
    have := low (t := 1) (zb u hu) (by rw [at1]; exact yb u hu)
    grind
  · have own := first_is_highest start t0 t1 most before
    obtain ⟨m, hm, rfl⟩ := List.mem_map.mp ha
    obtain ⟨n, hn, rfl⟩ := List.mem_map.mp hb
    have pos : 0 < val (reach x y z m) t := by
      obtain ⟨s, hs, k⟩ := ends ((on x y t).minus z) fun h => beside t (by
        simp only [V3.minus, V3.mk.injEq] at h; ext <;> grind)
      have top := own _ (List.mem_map_of_mem hs)
      rw [← reach_is (za s hs) t] at k
      have : 0 < val (reach x y z s) t := Rat.not_le.mp fun l => by
        have := Rat.mul_nonneg (by grind : 0 ≤ -val (reach x y z s) t) (by have := za s hs; grind : 0 ≤ s.2 - s.1.dot z); grind
      grind
    generalize f0 : val (reach x y z m) t = f at *
    let p := z.plus (((on x y t).minus z).times (1 / f))
    have one : 1 / f * f = 1 := Rat.div_mul_cancel (by grind)
    have pos' : 0 < 1 / f := Rat.not_le.mp fun l => by have := Rat.mul_nonneg (by grind : 0 ≤ -(1 / f)) (Rat.le_of_lt pos); grind
    have level {s : V3 Rat × Rat} (i : s.1.dot z < s.2) : s.1.dot p = s.1.dot z + 1 / f * val (reach x y z s) t * (s.2 - s.1.dot z) := by
      have : s.1.dot p = s.1.dot z + 1 / f * s.1.dot ((on x y t).minus z) := by simp only [p, V3.dot, V3.minus, V3.plus, V3.times]; grind
      rw [this, ← reach_is i t, Rat.mul_assoc]
    have under {s : V3 Rat × Rat} (i : s.1.dot z < s.2) (k : val (reach x y z s) t ≤ f) : s.1.dot p ≤ s.2 := by
      have a := Rat.mul_le_mul_of_nonneg_left k (Rat.le_of_lt pos')
      rw [one] at a
      have b := Rat.mul_le_mul_of_nonneg_right a (by grind : 0 ≤ s.2 - s.1.dot z)
      rw [level i]
      generalize 1 / f * val (reach x y z s) t * (s.2 - s.1.dot z) = w at *
      grind
    have pm : m.1.dot p = m.2 := by rw [level (za m hm), f0, one]; grind
    have pn : n.1.dot p = n.2 := by rw [level (zb n hn), e, one]; grind
    refine ⟨p, fun s hs => under (za s hs) (own _ (List.mem_map_of_mem hs)), fun s hs => under (zb s hs) (most _ (List.mem_map_of_mem hs)),
      m, hm, n, hn, pm, pn, fun k same => ?_⟩
    -- planes with one direction through one place are the same plane, and would not cross at `t`
    have scaled (q : V3 Rat) : m.1.dot q = k * n.1.dot q := by rw [same]; simp only [V3.dot, V3.times]; grind
    have i := za m hm
    have j := zb n hn
    have wide : m.2 - m.1.dot z = k * (n.2 - n.1.dot z) := by rw [← pm, ← pn, scaled, scaled]; grind
    have k0 : k ≠ 0 := by rintro rfl; grind
    have c1 : m.1.dot (y.minus x) / (m.2 - m.1.dot z) * (m.2 - m.1.dot z) = m.1.dot (y.minus x) := Rat.div_mul_cancel (by grind)
    have c2 : n.1.dot (y.minus x) / (n.2 - n.1.dot z) * (n.2 - n.1.dot z) = n.1.dot (y.minus x) := Rat.div_mul_cancel (by grind)
    simp only [reach] at less
    generalize m.1.dot (y.minus x) / (m.2 - m.1.dot z) = u at *
    generalize n.1.dot (y.minus x) / (n.2 - n.1.dot z) = v at *
    have both := scaled (y.minus x)
    rw [← c1, ← c2, wide] at both
    have zero : (u - v) * (k * (n.2 - n.1.dot z)) = 0 := by grind
    rcases Rat.mul_eq_zero.mp zero with h | h <;> grind

/-- There is room to go a little way in any direction from a place inside -/
theorem room (e z : V3 Rat) : ∀ sides : List (V3 Rat × Rat), (∀ s ∈ sides, s.1.dot z < s.2) → ∃ d, 0 < d ∧ ∀ c, 0 ≤ c → c ≤ d → ∀ s ∈ sides,
    s.1.dot (z.plus (e.times c)) < s.2
  | [], _ => ⟨1, by decide, fun _ _ _ _ h => by simp at h⟩
  | s :: rest, h => by
    obtain ⟨d, d0, k⟩ := room e z rest fun s hs => h s (List.mem_cons_of_mem _ hs)
    have i := h s (by simp)
    obtain ⟨g, g0, _, l⟩ := Ties.small (c := s.2 - s.1.dot z) (m := (s.1.dot e).abs + 1) (by grind) (by have := Float.abs0 (s.1.dot e); grind)
    refine ⟨if d ≤ g then d else g, by split <;> grind, fun c c0 c1 u hu => ?_⟩
    rcases List.mem_cons.mp hu with rfl | hu
    · have is : u.1.dot (z.plus (e.times c)) = u.1.dot z + c * u.1.dot e := by simp only [V3.dot, V3.plus, V3.times]; grind
      rcases (by grind : c = 0 ∨ 0 < c) with rfl | c0
      · rw [is]; grind
      · have := l c c0 (by split at c1 <;> grind)
        have := Rat.mul_le_mul_of_nonneg_left (show u.1.dot e ≤ (u.1.dot e).abs by rcases Float.abs_cases (u.1.dot e) with ⟨_, b⟩ | ⟨_, b⟩ <;> grind)
          (Rat.le_of_lt c0)
        rw [is]; grind
    · exact k c c0 (by split at c1 <;> grind) u hu

/-- **A search always has a place to start.** Two bodies without dents share a place inside both, for example the middle of a ball. The first one
is not endless. Then one lies in the other, or there is a place in both where a plane of one crosses a plane of the other -/
theorem always_a_start {as bs : List (V3 Rat × Rat)} {z : V3 Rat} (za : ∀ s ∈ as, s.1.dot z < s.2) (zb : ∀ s ∈ bs, s.1.dot z < s.2)
    (ends : ∀ d : V3 Rat, d ≠ ⟨0, 0, 0⟩ → ∃ s ∈ as, 0 < s.1.dot d) : (∀ x, Behind as x → Behind bs x) ∨ (∀ x, Behind bs x → Behind as x)
      ∨ ∃ p, Behind as p ∧ Behind bs p ∧ ∃ m ∈ as, ∃ n ∈ bs, m.1.dot p = m.2 ∧ n.1.dot p = n.2 ∧ ∀ k, m.1 ≠ n.1.times k := by
  by_cases one : ∀ x, Behind as x → Behind bs x
  · exact Or.inl one
  by_cases two : ∀ x, Behind bs x → Behind as x
  · exact Or.inr (Or.inl two)
  obtain ⟨x, one⟩ := Classical.not_forall.mp one
  obtain ⟨xa, xb⟩ := Classical.not_imp.mp one
  obtain ⟨y, two⟩ := Classical.not_forall.mp two
  obtain ⟨yb, ya⟩ := Classical.not_imp.mp two
  refine Or.inr (Or.inr ?_)
  by_cases off : ∀ t, on x y t ≠ z
  · exact cross_beside za zb xa xb yb ya ends off
  -- otherwise from a place a little beside
  obtain ⟨t, k⟩ := Classical.not_forall.mp off
  have k : on x y t = z := Classical.not_not.mp k
  have apart : y.minus x ≠ ⟨0, 0, 0⟩ := fun h => ya (by
    have : y = x := by simp only [V3.minus, V3.mk.injEq] at h; ext <;> grind
    rw [this]; exact xa)
  obtain ⟨e, he⟩ : ∃ e : V3 Rat, ∀ c, 0 < c → ∀ u, e.times c ≠ (y.minus x).times u := by
    by_cases h : (y.minus x).y = 0 ∧ (y.minus x).z = 0
    · refine ⟨⟨0, 1, 0⟩, fun c c0 u same => ?_⟩
      simp only [V3.times, V3.mk.injEq, h.1] at same; grind
    · refine ⟨⟨1, 0, 0⟩, fun c c0 u same => ?_⟩
      simp only [V3.times, V3.mk.injEq] at same
      have : u ≠ 0 := by rintro rfl; grind
      have a := Rat.mul_eq_zero.mp (by grind : (y.minus x).y * u = 0)
      have b := Rat.mul_eq_zero.mp (by grind : (y.minus x).z * u = 0)
      grind
  obtain ⟨d, d0, i⟩ := room e z as za
  obtain ⟨g, g0, j⟩ := room e z bs zb
  let c := if d ≤ g then d else g
  have c0 : 0 < c := by simp only [c]; split <;> grind
  refine cross_beside (z := z.plus (e.times c)) (i c (Rat.le_of_lt c0) (by simp only [c]; split <;> grind))
    (j c (Rat.le_of_lt c0) (by simp only [c]; split <;> grind)) xa xb yb ya ends fun u same => he c c0 (u - t) ?_
  rw [← k] at same
  simp only [on, V3.plus, V3.minus, V3.times, V3.mk.injEq] at same ⊢
  grind

end Proofs.Start
