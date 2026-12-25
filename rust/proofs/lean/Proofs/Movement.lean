import Proofs.Space
import Proofs.Float.Expand

/-!
Why two looks at a movement tell what happens between them, as `free` in `crates/check/src/facts/ride.rs` takes it

All of this is about exact numbers and about a model of the movement. It proves nothing about `f64`, and nothing about how well one look
finds a ball. That is an assumption of its own here, `seen`
-/

namespace Proofs.Movement
open Proofs

/-- Whether two places are at most `r` apart, without a square root -/
def Near (a b : V3 Rat) (r : Rat) : Prop := 0 ≤ r ∧ (a.minus b).dot (a.minus b) ≤ r * r

theorem square_le {x y : Rat} (hx : 0 ≤ x) (h : x ≤ y) : x * x ≤ y * y :=
  Rat.le_trans (Rat.mul_le_mul_of_nonneg_left h hx) (Rat.mul_le_mul_of_nonneg_right h (Rat.le_trans hx h))

/-- No product of two ways is larger than that of their lengths -/
theorem dot_le {u v : V3 Rat} {r s : Rat} (hr : 0 ≤ r) (hs : 0 ≤ s) (hu : u.dot u ≤ r * r) (hv : v.dot v ≤ s * s) :
    u.dot v ≤ r * s := by
  have whole : u.dot v * u.dot v + (u.cross v).dot (u.cross v) = u.dot u * v.dot v := by
    simp only [V3.dot, V3.cross]; grind
  have square (x : Rat) : 0 ≤ x * x := by
    rcases (by grind : 0 ≤ x ∨ 0 ≤ -x) with h | h
    · exact Rat.mul_nonneg h h
    · have := Rat.mul_nonneg h h; grind
  have pos (w : V3 Rat) : 0 ≤ w.dot w := by
    have := square w.x; have := square w.y; have := square w.z
    simp only [V3.dot]; grind
  have most : u.dot u * v.dot v ≤ (r * r) * (s * s) :=
    Rat.le_trans (Rat.mul_le_mul_of_nonneg_left hv (pos u)) (Rat.mul_le_mul_of_nonneg_right hu (by grind))
  have rest := pos (u.cross v)
  have both : 0 ≤ r * s := Rat.mul_nonneg hr hs
  refine Classical.byContradiction fun no => ?_
  have more : r * s < u.dot v := by grind
  have a := Rat.mul_le_mul_of_nonneg_left (Rat.le_of_lt more) both
  have b := Rat.mul_lt_mul_of_pos_right more (by grind : 0 < u.dot v)
  grind

/-- One way after another is no longer than both together -/
theorem Near.next {a b c : V3 Rat} {r s : Rat} (h : Near a b r) (k : Near b c s) : Near a c (r + s) := by
  refine ⟨by have := h.1; have := k.1; grind, ?_⟩
  have most := dot_le h.1 k.1 h.2 k.2
  have : (a.minus c).dot (a.minus c) = (a.minus b).dot (a.minus b) + 2 * (a.minus b).dot (b.minus c)
      + (b.minus c).dot (b.minus c) := by simp only [V3.dot, V3.minus]; grind
  have := h.2; have := k.2
  grind

theorem Near.back {a b : V3 Rat} {r : Rat} (h : Near a b r) : Near b a r := by
  refine ⟨h.1, ?_⟩
  have := h.2
  simp only [V3.dot, V3.minus] at *; grind

theorem Near.wide {a b : V3 Rat} {r s : Rat} (h : Near a b r) (k : r ≤ s) : Near a b s :=
  ⟨Rat.le_trans h.1 k, Rat.le_trans h.2 (square_le h.1 k)⟩

/-- A movement of a stiff body from one moment to another one, and the way back -/
structure Shift where
  go : V3 Rat → V3 Rat
  back : V3 Rat → V3 Rat
  back_go : ∀ p, back (go p) = p
  go_back : ∀ p, go (back p) = p
  stiff : ∀ a b r, Near a b r → Near (back a) (back b) r

/-- Whether a ball fits into two bodies. A body is the set of its places -/
def Fits (A B : V3 Rat → Prop) (p : V3 Rat) (r : Rat) : Prop := ∀ x, Near x p r → A x ∧ B x

def middle (a b : V3 Rat) : V3 Rat := (a.plus b).times (1/2)

theorem near_middle {a b : V3 Rat} {m : Rat} (h : Near a b m) : Near (middle a b) b (m / 2) := by
  have := h.1; have := h.2
  refine ⟨by grind, ?_⟩
  simp only [middle, V3.dot, V3.minus, V3.plus, V3.times] at *; grind

/-- **A ball that fits into both bodies loses at most half of the movement from its radius.** `s` moves the first body, and moves the
middle of the ball by at most `m` -/
theorem ball_shrinks {A B : V3 Rat → Prop} {p : V3 Rat} {r m : Rat} (s : Shift) (h : Fits A B p r)
    (moved : Near (s.go p) p m) : Fits (fun x => A (s.back x)) B (middle (s.go p) p) (r - m / 2) := by
  intro x near
  have to_old : Near (middle (s.go p) p) p (m / 2) := near_middle moved
  have to_new : Near (middle (s.go p) p) (s.go p) (m / 2) := by
    have := near_middle moved.back
    have e : middle p (s.go p) = middle (s.go p) p := by simp only [middle, V3.plus, V3.times, V3.mk.injEq]; grind
    rwa [e] at this
  constructor
  · have a := (near.next to_new).wide (by grind : r - m / 2 + m / 2 ≤ r)
    have b := s.stiff _ _ _ a
    rw [s.back_go] at b
    exact (h _ b).1
  · exact (h _ ((near.next to_old).wide (by grind : r - m / 2 + m / 2 ≤ r))).2

/-- **What two looks prove about the time between them.** `A` and `B` are the bodies at a moment between two looks, `one` and `two` lead
to the looks. A look finds that no ball with the radius `seen` fits. When the whole movement from look to look is at most `stride`, no
ball fits between them that is larger by a quarter of the stride -/
theorem between_looks {A B : V3 Rat → Prop} {one two : Shift} {before after stride seen : Rat}
    (first : ∀ p, Near (one.go p) p before) (second : ∀ p, Near (two.go p) p after) (way : before + after ≤ stride)
    (not_one : ∀ p, ¬ Fits (fun x => A (one.back x)) B p seen) (not_two : ∀ p, ¬ Fits (fun x => A (two.back x)) B p seen) :
    ∀ p, ¬ Fits A B p (seen + stride / 4) := by
  intro p h
  have less {C : V3 Rat → Prop} {q : V3 Rat} {r s : Rat} (k : Fits C B q r) (l : s ≤ r) : Fits C B q s :=
    fun x n => k x (n.wide l)
  rcases (by grind : before ≤ stride / 2 ∨ after ≤ stride / 2) with k | k
  · exact not_one _ (less (ball_shrinks one h (first p)) (by grind))
  · exact not_two _ (less (ball_shrinks two h (second p)) (by grind))

/-- With the numbers of the program: were every ball of 0.01 mm seen, none of 0.02 mm would fit at any time. The radius is half of it -/
theorem free_if_all_is_seen {A B : V3 Rat → Prop} {one two : Shift} {before after : Rat}
    (first : ∀ p, Near (one.go p) p before) (second : ∀ p, Near (two.go p) p after) (way : before + after ≤ 2/100)
    (not_one : ∀ p, ¬ Fits (fun x => A (one.back x)) B p (1/200)) (not_two : ∀ p, ¬ Fits (fun x => A (two.back x)) B p (1/200)) :
    ∀ p, ¬ Fits A B p (2/200) := by
  have := between_looks first second way not_one not_two
  rwa [show (1/200 + 2/100/4 : Rat) = 2/200 by decide +kernel] at this

/-- A smallest gap that two looks find is kept but for half of the movement, which is 0.01 mm of 0.02 mm -/
theorem gap_between_looks {A B : V3 Rat → Prop} {one two : Shift} {before after stride gap : Rat}
    (first : ∀ p, Near (one.go p) p before) (second : ∀ p, Near (two.go p) p after) (way : before + after ≤ stride)
    (keeps_one : ∀ a b, A a → B b → ¬ Near (one.go a) b gap) (keeps_two : ∀ a b, A a → B b → ¬ Near (two.go a) b gap) :
    ∀ a b, A a → B b → ¬ Near a b (gap - stride / 2) := by
  intro a b ha hb h
  rcases (by grind : before ≤ stride / 2 ∨ after ≤ stride / 2) with k | k
  · exact keeps_one a b ha hb (((first a).next h).wide (by grind))
  · exact keeps_two a b ha hb (((second a).next h).wide (by grind))

/-- **The bound is as small as it can be.** Two slabs share a layer that is 0.02 mm thick, and 0.01 mm of movement up or down leaves 0.01 mm.
So nobody can prove less from two looks that are 0.02 mm apart -/
theorem no_less : (1/50 : Rat) - (0 + 1/100) = 1/100 ∧ (1/50 - 1/100 : Rat) - 0 = 1/100 := by decide +kernel

/-- A level that opens at `speed` and loses at most `bend` of it with time -/
def opens (gap speed bend t : Rat) : Rat := gap + speed * t - bend * t * t / 2

theorem opens_until {gap speed bend T t : Rat} (hg : 0 ≤ gap) (hb : 0 ≤ bend) (h0 : 0 ≤ t) (ht : t ≤ T)
    (last : 0 ≤ opens gap speed bend T) : 0 ≤ opens gap speed bend t := by
  rcases (by grind : T = 0 ∨ 0 < T) with e | pos
  · have : t = T := by grind
    rwa [this]
  · have a : 0 ≤ (T - t) * gap := Rat.mul_nonneg (by grind) hg
    have b : 0 ≤ t * opens gap speed bend T := Rat.mul_nonneg h0 last
    have c : 0 ≤ bend * t * (T * (T - t)) :=
      Rat.mul_nonneg (Rat.mul_nonneg hb h0) (Rat.mul_nonneg (by grind) (by grind))
    have e : opens gap speed bend t * T = (T - t) * gap + t * opens gap speed bend T + bend * t * (T * (T - t)) / 2 := by
      simp only [opens]; grind
    have : 0 * T ≤ opens gap speed bend t * T := by rw [e]; grind
    exact Rat.le_of_mul_le_mul_right this pos

/-- `used_up` for a bend that counts, with its square root as `root` -/
def usedUp (gap speed bend root : Rat) : Rat :=
  if gap < 0 then 0 else if 0 ≤ speed then (speed + root) / bend else 2 * gap / (root - speed)

/-- **`used_up` never tells a time too late.** A gap that opens at `speed`, which falls by no more than `bend`, is there until then -/
theorem used_up {gap speed bend root t : Rat} (hg : 0 ≤ gap) (hb : 0 < bend) (hr : 0 ≤ root)
    (is_root : root * root = speed * speed + 2 * bend * gap) (h0 : 0 ≤ t) (ht : t ≤ usedUp gap speed bend root) :
    0 ≤ opens gap speed bend t := by
  refine opens_until hg (Rat.le_of_lt hb) h0 ht ?_
  simp only [usedUp, opens]
  rcases (by grind : 0 ≤ speed ∨ speed < 0) with h | h
  · rw [ite_eq_right (by grind), ite_eq_left h]
    generalize e : (speed + root) / bend = T
    have : T * bend = speed + root := by rw [← e]; exact Rat.div_mul_cancel (by grind)
    have e : bend * (gap + speed * T - bend * T * T / 2) = 0 := by grind
    rcases Rat.mul_eq_zero.mp e with e | e <;> grind
  · rw [ite_eq_right (by grind), ite_eq_right (by grind)]
    generalize e : 2 * gap / (root - speed) = T
    have : T * (root - speed) = 2 * gap := by rw [← e]; exact Rat.div_mul_cancel (by grind)
    have e : (root - speed) * (root + speed - bend * T) = 0 := by grind
    have e : root + speed - bend * T = 0 := by rcases Rat.mul_eq_zero.mp e with e | e <;> grind
    have : T * (root + speed - bend * T) = 0 := by rw [e]; grind
    grind

/-- Where the bend is at most 1e-12 the program leaves it out, which is off by half of that over the whole way -/
theorem used_up_straight {gap speed bend t : Rat} (hb : bend ≤ 1/1000000000000) (h0 : 0 ≤ t) (h1 : t ≤ 1)
    (h : 0 ≤ gap + speed * t) : -1/2000000000000 ≤ opens gap speed bend t := by
  have a := square_le h0 h1
  have b := Rat.mul_le_mul_of_nonneg_right hb (Rat.mul_nonneg h0 h0)
  simp only [opens]; grind

/-- **`time_of` never tells a time in which something moves by more than `way`** -/
theorem time_of {way speed bend root t : Rat} (hs : 0 ≤ speed) (hb : 0 ≤ bend) 
    (is_root : root * root = speed * speed + 2 * bend * way) (pos : 0 < speed + root) (h0 : 0 ≤ t)
    (ht : t ≤ 2 * way / (speed + root)) : speed * t + bend * t * t / 2 ≤ way := by
  generalize e : 2 * way / (speed + root) = T at ht
  have k : T * (speed + root) = 2 * way := by rw [← e]; exact Rat.div_mul_cancel (by grind)
  have last : speed * T + bend * T * T / 2 = way := by grind
  have a := Rat.mul_le_mul_of_nonneg_left ht hs
  have b := Rat.mul_le_mul_of_nonneg_left (square_le h0 ht) hb
  grind

/-- **A plane keeps two triangles apart.** All corners of one lie `gap` beyond the plane, and those of the other one do not reach it. `long`
is the length of its normal, which is 1 but for rounding. `u v w` say where in the triangle a place is -/
theorem plane_keeps {n a b c x y : V3 Rat} {level gap long u v w dist : Rat} (hl : 0 < long) (hn : n.dot n ≤ long * long)
    (ha : level + gap ≤ n.dot a) (hb : level + gap ≤ n.dot b) (hc : level + gap ≤ n.dot c)
    (hu : 0 ≤ u) (hv : 0 ≤ v) (hw : 0 ≤ w) (whole : u + v + w = 1)
    (hx : x = ((a.times u).plus (b.times v)).plus (c.times w)) (hy : n.dot y ≤ level) (h : Near x y dist) :
    gap ≤ long * dist := by
  have most := dot_le (Rat.le_of_lt hl) h.1 hn h.2
  have ea := Rat.mul_le_mul_of_nonneg_left ha hu
  have eb := Rat.mul_le_mul_of_nonneg_left hb hv
  have ec := Rat.mul_le_mul_of_nonneg_left hc hw
  have e : n.dot x = u * n.dot a + v * n.dot b + w * n.dot c := by
    subst hx; simp only [V3.dot, V3.plus, V3.times]; grind
  have split : n.dot (x.minus y) = n.dot x - n.dot y := by simp only [V3.dot, V3.minus]; grind
  have sum : u * (level + gap) + v * (level + gap) + w * (level + gap) = level + gap := by
    have : u * (level + gap) + v * (level + gap) + w * (level + gap) = (u + v + w) * (level + gap) := by grind
    rw [this, whole]; grind
  grind

/-- What `clear_of` adds to the speed of the middle of a box is enough for every place in it -/
theorem spin_in_box {p q u v h k : Rat} (hu : u.abs ≤ h) (hv : v.abs ≤ k) :
    (p * v - q * u).abs ≤ p.abs * k + q.abs * h := by
  have one (a b m : Rat) (hb : b.abs ≤ m) : (a * b).abs ≤ a.abs * m := by
    rw [Float.abs_mul]; exact Rat.mul_le_mul_of_nonneg_left hb Rat.abs_nonneg
  have a := one p v k hv
  have b := one q u h hu
  grind [Rat.abs]

/-- How fast a place of a body moves that slides and turns around an axis -/
def speed (slide spin through p : V3 Rat) : V3 Rat := slide.plus (spin.cross (p.minus through))

/-- **`Drift` tells how fast a place of the first body moves as seen from the second one.** It adds up what does not depend on the place -/
theorem drift_is (slide spin through slide2 spin2 through2 p : V3 Rat) :
    (((slide.minus slide2).minus (spin.cross through)).plus (spin2.cross through2)).plus ((spin.minus spin2).cross p)
      = (speed slide spin through p).minus (speed slide2 spin2 through2 p) := by
  ext <;> simp only [speed, V3.plus, V3.minus, V3.cross] <;> grind

/-- With `UNSEEN = 0.01 / 0.9 = 1/90` mm (radius `1/180`), `PROMISED = 0.02` mm (radius `1/100`) and
`STRIDE = 2 * (PROMISED - UNSEEN) = 4/225` mm as in `crates/check/src/facts/steps.rs`: when no ball of `UNSEEN` fits at either
look, none of `PROMISED` fits anywhere between them -/
theorem free_with_unseen {A B : V3 Rat → Prop} {one two : Shift} {before after : Rat}
    (first : ∀ p, Near (one.go p) p before) (second : ∀ p, Near (two.go p) p after) (way : before + after ≤ 4/225)
    (not_one : ∀ p, ¬ Fits (fun x => A (one.back x)) B p (1/180)) (not_two : ∀ p, ¬ Fits (fun x => A (two.back x)) B p (1/180)) :
    ∀ p, ¬ Fits A B p (1/100) := by
  have := between_looks first second way not_one not_two
  rwa [show (1/180 + (4/225) / 4 : Rat) = 1/100 by decide +kernel] at this

/-- With `STRIDE = 4/225` mm, a smallest gap is kept to within `STRIDE / 2 = 2/225 < 0.01` mm -/
theorem gap_with_stride {A B : V3 Rat → Prop} {one two : Shift} {before after gap : Rat}
    (first : ∀ p, Near (one.go p) p before) (second : ∀ p, Near (two.go p) p after) (way : before + after ≤ 4/225)
    (keeps_one : ∀ a b, A a → B b → ¬ Near (one.go a) b gap) (keeps_two : ∀ a b, A a → B b → ¬ Near (two.go a) b gap) :
    ∀ a b, A a → B b → ¬ Near a b (gap - 1/100) := by
  intro a b ha hb h
  exact gap_between_looks first second way keeps_one keeps_two a b ha hb (h.wide (by grind))

/-- What is known about one look today is less than `free_if_all_is_seen` asks for: a ball of 0.01 mm may go unseen, and in the tests none that
is wider by a third did. This is what follows from that: none of 0.0234 mm fits between two looks -/
theorem free_as_measured {A B : V3 Rat → Prop} {one two : Shift} {before after : Rat}
    (first : ∀ p, Near (one.go p) p before) (second : ∀ p, Near (two.go p) p after) (way : before + after ≤ 2/100)
    (not_one : ∀ p, ¬ Fits (fun x => A (one.back x)) B p (67/10000)) (not_two : ∀ p, ¬ Fits (fun x => A (two.back x)) B p (67/10000)) :
    ∀ p, ¬ Fits A B p (117/10000) := by
  have := between_looks first second way not_one not_two
  rwa [show (67/10000 + 2/100/4 : Rat) = 117/10000 by decide +kernel] at this

/-- The conditions can be met: a movement by 0.02 mm along an axis, looked at from its middle -/
example : ∃ one two : Shift, (∀ p, Near (one.go p) p (1/100)) ∧ (∀ p, Near (two.go p) p (1/100)) ∧ one.go ⟨0, 0, 0⟩ ≠ two.go ⟨0, 0, 0⟩ := by
  have way (d : Rat) (hd : d * d ≤ 1/10000) : ∃ s : Shift, (∀ p, Near (s.go p) p (1/100)) ∧ s.go ⟨0, 0, 0⟩ = ⟨d, 0, 0⟩ := by
    refine ⟨⟨fun p => p.plus ⟨d, 0, 0⟩, fun p => p.minus ⟨d, 0, 0⟩, ?_, ?_, ?_⟩, ?_, ?_⟩
    · intro p; ext <;> simp only [V3.plus, V3.minus] <;> grind
    · intro p; ext <;> simp only [V3.plus, V3.minus] <;> grind
    · intro a b r h
      refine ⟨h.1, ?_⟩
      have := h.2
      simp only [V3.dot, V3.minus] at *; grind
    · intro p
      refine ⟨by decide +kernel, ?_⟩
      simp only [V3.dot, V3.minus, V3.plus]; grind
    · simp only [V3.plus, V3.mk.injEq]; grind
  obtain ⟨s, hs, es⟩ := way (1/100) (by decide +kernel)
  obtain ⟨t, ht, et⟩ := way (-1/100) (by decide +kernel)
  refine ⟨s, t, hs, ht, ?_⟩
  rw [es, et]; decide +kernel

/-- And `used_up` on plain numbers: a gap of 4 that closes at 1 and faster and faster is gone after exactly 2, and one of 3 that
opens at 2 but slows down by 2 after 3 -/
example : usedUp 4 (-1) 1 3 = 2 ∧ opens 4 (-1) 1 2 = 0 ∧ usedUp 3 2 2 4 = 3 ∧ opens 3 2 2 3 = 0 := by decide +kernel

end Proofs.Movement
