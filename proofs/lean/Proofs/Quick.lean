import Proofs.Float.Close
import Proofs.Sides

/-!
The quick answers of `side_of_line` and `side_of_plane` in `kernel/exact.rs`

Both work out the number with rounding, and a bound on its error. When the number is larger than the bound, its sign is the true
one. Otherwise they ask the exact way. So the answer is always that of the exact terms
-/

namespace Proofs.Quick
open Proofs.Float Proofs.Nudge Proofs.Ties Proofs.Sides

/-- What is asked of the coordinates here: up to 2^20 mm, and a multiple of `2 ^ -358`, so that the product of three of them
loses no bit below the smallest float. The bound on the error may still round to zero there, and that does no harm, see `bound_reaches` -/
def Clear (x : Rat) : Prop := Fl x ∧ Mul (-358) x ∧ x.abs ≤ two 20

/-- A float is a multiple of what its last bit can be at least -/
theorem mul_of_size {x : Rat} {t : Int} (f : Fl x) (s : x = 0 ∨ two (t + 53) ≤ x.abs) : Mul t x := by
  rcases s with rfl | s
  · exact Mul.zero _
  · obtain ⟨m, e, _, l, u, rfl⟩ := f
    refine Mul.mono (e := e) (Int.not_lt.mp fun c => ?_) ⟨m, rfl⟩
    rw [abs_int] at s
    have : ((m.natAbs : Int) : Rat) ≤ ((2 ^ 53 : Int) : Rat) := Rat.intCast_le_intCast.mpr (by omega)
    have := Rat.mul_le_mul_of_nonneg_right this (Rat.le_of_lt (two_pos e))
    rw [← two_nat, ← two_add] at this
    have := two_le (show ((53 : Nat) : Int) + e ≤ t + 52 by omega)
    have := two_pos (t + 52)
    have : two (t + 53) = 2 * two (t + 52) := by rw [show t + 53 = 1 + (t + 52) by omega, two_add, show two 1 = 2 by decide +kernel]
    grind

/-- Any float that is zero or at least `2 ^ -305`, which is about 1.5e-92, is clear at the lower end -/
theorem clear_of_size {x : Rat} (f : Fl x) (s : x = 0 ∨ two (-305) ≤ x.abs) (b : x.abs ≤ two 20) : Clear x := ⟨f, mul_of_size f s, b⟩

theorem Clear.good {x : Rat} (c : Clear x) : Good x := ⟨c.1, c.2.1.mono (by decide), c.2.2⟩

theorem Clear.zero : Clear 0 := ⟨⟨0, 0, by decide, by decide, by decide, by decide +kernel⟩, Mul.zero _, by decide +kernel⟩

/-- Any float in reach, also one too small for products -/
def Raw (x : Rat) : Prop := Fl x ∧ x.abs ≤ two 20

/-- `settle` -/
def settle (x : Rat) : Rat := if x.abs < two (-305) then 0 else x

theorem settle_clear {x : Rat} (h : Raw x) : Clear (settle x) := by
  unfold settle
  split
  · exact Clear.zero
  · exact clear_of_size h.1 (Or.inr (by grind)) h.2

/-- What settling changes, which no box of a search tree notices -/
theorem settle_near (x : Rat) : (settle x - x).abs ≤ two (-305) := by
  unfold settle
  have := two_pos (-305)
  split
  · rw [show (0 : Rat) - x = -x by grind, Rat.abs_neg]; grind
  · rw [Rat.sub_self, Rat.abs_zero]; grind

/-- A number that was settled stays as it is, so it does not matter how often it happens -/
theorem settle_again (x : Rat) : settle (settle x) = settle x := by
  have := two_pos (-305)
  simp only [settle]; split
  · rw [Rat.abs_zero]; split <;> rfl
  · rfl

def settled (p : V3 Rat) : V3 Rat := ⟨settle p.x, settle p.y, settle p.z⟩

/-- `a - b` for points -/
def way (R : Rat → Option Rat) (a b : V3 Rat) : Option (V3 Rat) := do
  let x ← R (a.x - b.x)
  let y ← R (a.y - b.y)
  let z ← R (a.z - b.z)
  return ⟨x, y, z⟩

/-- `u * (a * b - c * d)`, and `u.abs() * ((a * b).abs() + (c * d).abs())` -/
def pieces (R : Rat → Option Rat) (u a b c d : Rat) : Option (Rat × Rat) := do
  let p ← R (a * b)
  let q ← R (c * d)
  let x ← R (u * (← R (p - q)))
  let y ← R (u.abs * (← R (p.abs + q.abs)))
  return (x, y)

/-- `x + y + z` -/
def three (R : Rat → Option Rat) (x y z : Rat) : Option Rat := do R ((← R (x + y)) + z)

/-- `volume_near`: the volume and the bound on its error. `c` is the `9e-16`. The products that it writes twice are the same both times -/
def volumeNear (R : Rat → Option Rat) (c : Rat) (a b p d : V3 Rat) : Option (Rat × Rat) := do
  let u ← way R a d
  let v ← way R b d
  let w ← way R p d
  let (x, sx) ← pieces R u.x v.y w.z v.z w.y
  let (y, sy) ← pieces R u.y v.z w.x v.x w.z
  let (z, sz) ← pieces R u.z v.x w.y v.y w.x
  let det ← three R x y z
  let slack ← R (c * (← three R sx sy sz))
  return (det, slack)

/-- `side_of_plane` -/
def sideOfPlane (R : Rat → Option Rat) (c : Rat) (a b p d : Nudged) : Option Int := do
  let (det, slack) ← volumeNear R c a.at_ b.at_ p.at_ d.at_
  if det.abs > slack then some (signOf det) else exactPlane R a b p d

/-- `side_of_line`. `c` is the `4e-16` -/
def sideOfLine (R : Rat → Option Rat) (c : Rat) (a b p : Nudged) : Option Int := do
  let l ← R ((← R (b.at_.x - a.at_.x)) * (← R (p.at_.y - a.at_.y)))
  let r ← R ((← R (b.at_.y - a.at_.y)) * (← R (p.at_.x - a.at_.x)))
  let off ← R (l - r)
  let slack ← R (c * (← R (l.abs + r.abs)))
  if off.abs > slack then some (signOf off) else exactLine R a b p

/-- `is_before`, which only compares -/
def isBefore (a b : Nudged) : Bool :=
  if a.at_.x ≠ b.at_.x then a.at_.x < b.at_.x else if a.push.x ≠ b.push.x then a.push.x < b.push.x else a.aside.x < b.aside.x

/-- **`is_before` is right** -/
theorem is_before (a b : Nudged) : isBefore a b = decide ((before a b).answer = 1) := by
  simp only [isBefore, Question.answer, before, List.cons_append, List.nil_append, first, signOf]; grind

/-- `is_before` is **one strict order**: nothing comes before itself, and it goes on from one to the next -/
theorem one_order (a b c : Nudged) : isBefore a a = false ∧ (isBefore a b → isBefore b c → isBefore a c) := by
  simp only [isBefore]; grind

/-- And two that come in no order are alike in all that counts, so to be without an order goes on from one to the next as well -/
theorem no_order {a b : Nudged} (h : isBefore a b = false) (k : isBefore b a = false) :
    a.at_.x = b.at_.x ∧ a.push.x = b.push.x ∧ a.aside.x = b.aside.x := by
  simp only [isBefore] at *; grind

/-- `clear_side` in `kernel/boolean/cross.rs`. `c` is the `1e-14` -/
def clearSide (R : Rat → Option Rat) (c : Rat) (a b p : V3 Rat) : Option Int := do
  let l ← R ((← R (b.x - a.x)) * (← R (p.y - a.y)))
  let r ← R ((← R (b.y - a.y)) * (← R (p.x - a.x)))
  let doubt ← R (c * (← R (l.abs + r.abs)))
  let off ← R (l - r)
  let back ← R (r - l)
  return if off > doubt then 1 else if back > doubt then -1 else 0

/-- A number that is farther from zero than it is from the true one has the sign of that -/
theorem sign_near {x y e : Rat} (h : (x - y).abs ≤ e) (far : e < x.abs) : signOf x = signOf y ∧ signOf y ≠ 0 := by
  rcases abs_cases x with ⟨a, b⟩ | ⟨a, b⟩ <;> rcases abs_cases (x - y) with ⟨c, d⟩ | ⟨c, d⟩ <;> simp only [signOf] <;> grind

/-- The last step of `side_of_line` does not change the sign, and the 3 steps before it move the number by less than `4e-16` of the size -/
theorem near_line {c m z v size slack off : Rat} (c0 : 34 / 10 ^ 17 ≤ c) (m0 : 0 ≤ m) (o1 : (z - v).abs ≤ (big (1 + 1 + 1) - 1) * m)
    (o2 : (size - m).abs ≤ (big (1 + 1 + 1 + 1) - 1) * m) (low : (1 - 1 / 2 ^ 53) * (c * size) ≤ slack)
    (o3 : (off - z).abs ≤ 1 / 2 ^ 53 * z.abs) (far : slack < off.abs) : signOf off = signOf v ∧ signOf v ≠ 0 := by
  have s1 : (2 - big (1 + 1 + 1 + 1)) * m ≤ size := by have := (abs_le.mp o2).1; grind
  have k0 : (0 : Rat) ≤ (1 - 1 / 2 ^ 53) * (2 - big (1 + 1 + 1 + 1)) := by decide +kernel
  have k1 : (1 + 1 / 2 ^ 53) * (big (1 + 1 + 1) - 1) ≤ 34 / 10 ^ 17 * ((1 - 1 / 2 ^ 53) * (2 - big (1 + 1 + 1 + 1))) := by decide +kernel
  have a := Rat.mul_le_mul_of_nonneg_right c0 k0
  have b := Rat.mul_le_mul_of_nonneg_right (Rat.le_trans k1 a) m0
  have e := Rat.mul_le_mul_of_nonneg_left s1 (show 0 ≤ (1 - 1 / 2 ^ 53) * c by
    have : (0 : Rat) ≤ 34 / 10 ^ 17 := by decide +kernel
    exact Rat.mul_nonneg (by decide +kernel) (by grind))
  have t := abs_add (off - z) z
  rw [show off - z + z = off by grind] at t
  have w : (big (1 + 1 + 1) - 1) * m < z.abs := by
    refine Rat.lt_of_mul_lt_mul_left (c := 1 + 1 / 2 ^ 53) ?_ (by decide +kernel)
    grind
  obtain ⟨p, q⟩ := sign_near o1 w
  refine ⟨?_, q⟩
  rw [← p]
  have z0 := abs0 z
  rcases abs_cases z with ⟨c, d⟩ | ⟨c, d⟩ <;> rw [d] at o3 <;> have := abs_le.mp o3 <;> simp only [signOf] at * <;> grind

section
variable {R : Rat → Option Rat} (h : Rounding R)
include h

theorem diff {a b : Rat} (ha : Clear a) (hb : Clear b) : ∃ y, R (a - b) = some y ∧ Err (-358) 1 21 (a - b).abs y (a - b) := by
  refine Err.round h (Err.start (ha.2.1.sub hb.2.1) ?_)
  have := abs_add a (-b); have := ha.2.2; have := hb.2.2
  rw [Rat.abs_neg, ← Rat.sub_eq_add_neg] at *
  rw [show two 21 = 2 * two 20 by decide +kernel]; grind

/-- The bound on the error, which rounding can make a little smaller -/
theorem slack_of {c : Rat} (fc : Fl c) (c0 : two (-52) ≤ c) (c1 : c ≤ 1) {s : Rat} (ms : Mul (-969) s) (s0 : 0 ≤ s) (s1 : s ≤ two 1000) :
    ∃ y, R (c * s) = some y ∧ (1 - 1 / 2 ^ 53) * (c * s) ≤ y := by
  have cp : 0 ≤ c := by have := two_pos (-52); grind
  have mc : Mul (-105) c := mul_of_size fc (Or.inr (by rw [Rat.abs_of_nonneg cp]; exact c0))
  have p := Rat.mul_nonneg cp s0
  have b : (c * s).abs ≤ s := by
    rw [Rat.abs_of_nonneg p]
    have := Rat.mul_le_mul_of_nonneg_right c1 s0; grind
  obtain ⟨y, run, _, off⟩ := h.rel (i := -105 + -969) (by decide) (by decide) (mc.mul ms)
    (Rat.le_trans b (Rat.le_trans s1 (two_le (by decide))))
  refine ⟨y, run, ?_⟩
  rw [Rat.abs_of_nonneg p] at off
  have := (abs_le.mp off).1; grind

theorem way_holds {a b : V3 Rat} (ha : Clear a.x ∧ Clear a.y ∧ Clear a.z) (hb : Clear b.x ∧ Clear b.y ∧ Clear b.z) :
    ∃ u, way R a b = some u ∧ Err (-358) 1 21 (a.x - b.x).abs u.x (a.x - b.x) ∧ Err (-358) 1 21 (a.y - b.y).abs u.y (a.y - b.y)
      ∧ Err (-358) 1 21 (a.z - b.z).abs u.z (a.z - b.z) := by
  obtain ⟨x, r1, hx⟩ := diff h ha.1 hb.1
  obtain ⟨y, r2, hy⟩ := diff h ha.2.1 hb.2.1
  obtain ⟨z, r3, hz⟩ := diff h ha.2.2 hb.2.2
  exact ⟨⟨x, y, z⟩, by simp [way, r1, r2, r3], hx, hy, hz⟩

/-- One of the three products of three, and what it adds to the size -/
theorem pieces_hold {u' u a' a b' b c' c d' d : Rat} (hu : Err (-358) 1 21 u.abs u' u) (ha : Err (-358) 1 21 a.abs a' a)
    (hb : Err (-358) 1 21 b.abs b' b) (hc : Err (-358) 1 21 c.abs c' c) (hd : Err (-358) 1 21 d.abs d' d) :
    ∃ x y, pieces R u' a' b' c' d' = some (x, y)
      ∧ Err (-1074) 6 64 (u.abs * ((a * b).abs + (c * d).abs)) x (u * (a * b - c * d))
      ∧ Err (-1074) 6 64 (u.abs * ((a * b).abs + (c * d).abs)) y (u.abs * ((a * b).abs + (c * d).abs)) := by
  obtain ⟨p, r1, p'⟩ := (ha.times hb).round h
  obtain ⟨q, r2, q'⟩ := (hc.times hd).round h
  obtain ⟨o, r3, o'⟩ := (p'.sub q').round h
  obtain ⟨x, r4, x'⟩ := (hu.times o').round h
  obtain ⟨s, r5, s'⟩ := (p'.abs.add q'.abs).round h
  obtain ⟨y, r6, y'⟩ := (hu.abs.times s').round h
  rw [← abs_mul a b, ← abs_mul c d] at x' y'
  exact ⟨x, y, by simp [pieces, r1, r2, r3, r4, r5, r6], x', y'⟩

/-- Three of them -/
theorem three_hold {m n o x' x y' y z' z : Rat} (hx : Err (-1074) 6 64 m x' x) (hy : Err (-1074) 6 64 n y' y) (hz : Err (-1074) 6 64 o z' z) :
    ∃ t, three R x' y' z' = some t ∧ Err (-1074) 8 66 (m + n + o) t (x + y + z) ∧ Fl t := by
  obtain ⟨s, r1, s'⟩ := (hx.add hy).round h
  have last := (s'.add ((hz.mono (show 6 ≤ 7 by decide)).wide (by decide)))
  obtain ⟨t, r2, t'⟩ := last.round h
  refine ⟨t, by simp [three, r1, r2], t', ?_⟩
  have top := Rat.le_trans (last.in_reach (by decide) (by decide)) (two_le (show (1000 : Int) ≤ 1023 by decide))
  obtain ⟨y, run, fl, _⟩ := h _ (abs_le.mp top)
  rw [r2] at run
  exact Option.some.inj run ▸ fl

omit h in
/-- 8 steps move the number by less than `9e-16` of the size as the program has it -/
theorem enough {c m det v size : Rat} (c0 : 89 / 10 ^ 17 ≤ c) (m0 : 0 ≤ m) (o1 : (det - v).abs ≤ (big 8 - 1) * m)
    (o2 : (size - m).abs ≤ (big 8 - 1) * m) : (det - v).abs ≤ c * size := by
  have s := (abs_le.mp o2).1
  have s1 : (2 - big 8) * m ≤ size := by grind
  have k0 : (0 : Rat) ≤ 2 - big 8 := by decide +kernel
  have k1 : big 8 - 1 ≤ 89 / 10 ^ 17 * (2 - big 8) := by decide +kernel
  have a := Rat.mul_le_mul_of_nonneg_right c0 k0
  have b := Rat.mul_le_mul_of_nonneg_right (Rat.le_trans k1 a) m0
  have e := Rat.mul_le_mul_of_nonneg_left s1 (show 0 ≤ c by
    have : (0 : Rat) ≤ 89 / 10 ^ 17 := by decide +kernel
    grind)
  generalize big 8 = g at *
  grind

/-- **A bound that rounding makes smaller still reaches every float that it reached before**, as nothing is rounded past a float. So it does
not matter that the bound on the smallest numbers loses bits, or is zero -/
theorem bound_reaches {c s : Rat} (c0 : 0 ≤ c) (c1 : c ≤ 1) (s0 : 0 ≤ s) (s1 : s ≤ two 1000) :
    ∃ y, R (c * s) = some y ∧ ∀ f, Fl f → f.abs ≤ c * s → f.abs ≤ y := by
  have x0 := Rat.mul_nonneg c0 s0
  have x1 : c * s ≤ s := by have := Rat.mul_le_mul_of_nonneg_right c1 s0; grind
  have top := two_le (show (1000 : Int) ≤ 1023 by decide)
  have pos := two_pos 1023
  obtain ⟨y, run, _, near⟩ := h (c * s) ⟨by grind, by grind⟩
  refine ⟨y, run, fun f hf k => Rat.not_lt.mp fun less => ?_⟩
  -- `f` would be a float between `y` and the number that it is the nearest one to
  have own : Fl f.abs := by
    rcases abs_cases f with ⟨_, a⟩ | ⟨_, a⟩ <;> rw [a]
    · exact hf
    · exact hf.neg
  have n := near f.abs own
  rw [Rat.abs_of_nonpos (by grind : y - c * s ≤ 0), Rat.abs_of_nonpos (by grind : f.abs - c * s ≤ 0)] at n
  grind

/-- What `volume_near` gives: the volume within 8 steps of the exact one, and a bound that is below it only when its sign is right -/
theorem volume_near {c : Rat} (c0 : 89 / 10 ^ 17 ≤ c) (c1 : c ≤ 1) {a b p d : V3 Rat} (ha : Clear a.x ∧ Clear a.y ∧ Clear a.z)
    (hb : Clear b.x ∧ Clear b.y ∧ Clear b.z) (hp : Clear p.x ∧ Clear p.y ∧ Clear p.z) (hd : Clear d.x ∧ Clear d.y ∧ Clear d.z) :
    ∃ det slack, volumeNear R c a b p d = some (det, slack)
      ∧ (slack < det.abs → signOf det = signOf (volume a b p d) ∧ signOf (volume a b p d) ≠ 0) := by
  obtain ⟨u, r1, ux, uy, uz⟩ := way_holds h ha hd
  obtain ⟨v, r2, vx, vy, vz⟩ := way_holds h hb hd
  obtain ⟨w, r3, wx, wy, wz⟩ := way_holds h hp hd
  obtain ⟨x, sx, r4, x', sx'⟩ := pieces_hold h ux vy wz vz wy
  obtain ⟨y, sy, r5, y', sy'⟩ := pieces_hold h uy vz wx vx wz
  obtain ⟨z, sz, r6, z', sz'⟩ := pieces_hold h uz vx wy vy wx
  obtain ⟨det, r7, det', float⟩ := three_hold h x' y' z'
  obtain ⟨size, r8, size', _⟩ := three_hold h sx' sy' sz'
  have m0 := size'.m0
  obtain ⟨s0, s1⟩ := size'.fits (by decide) (by decide)
  have cp : 0 ≤ c := Rat.le_trans (by decide +kernel) c0
  obtain ⟨slack, f1, reaches⟩ := bound_reaches h cp c1 s0 s1
  refine ⟨det, slack, ?_, fun far => ?_⟩
  · simp [volumeNear, r1, r2, r3, r4, r5, r6, r7, r8, f1]
  · have v : volume a b p d = (a.x - d.x) * ((b.y - d.y) * (p.z - d.z) - (b.z - d.z) * (p.y - d.y))
        + (a.y - d.y) * ((b.z - d.z) * (p.x - d.x) - (b.x - d.x) * (p.z - d.z))
        + (a.z - d.z) * ((b.x - d.x) * (p.y - d.y) - (b.y - d.y) * (p.x - d.x)) := by
      simp only [volume, triple, V3.minus]; grind
    rw [v]
    refine sign_near (enough c0 m0 det'.off size'.off) (Rat.not_le.mp fun k => ?_)
    have := reaches det (float) k
    grind


/-- All numbers of a corner are clear -/
structure Sharp (p : Nudged) : Prop where
  at_ : Clear p.at_.x ∧ Clear p.at_.y ∧ Clear p.at_.z
  push : Clear p.push.x ∧ Clear p.push.y ∧ Clear p.push.z
  aside : Clear p.aside.x ∧ Clear p.aside.y ∧ Clear p.aside.z

omit h in
theorem Sharp.fine {p : Nudged} (s : Sharp p) : Fine p :=
  ⟨⟨s.at_.1.good, s.at_.2.1.good, s.at_.2.2.good⟩, ⟨s.push.1.good, s.push.2.1.good, s.push.2.2.good⟩,
    ⟨s.aside.1.good, s.aside.2.1.good, s.aside.2.2.good⟩⟩

omit h in
theorem first_sure {x : Rat} {l : List Rat} (h : signOf x ≠ 0) : first (x :: l) = signOf x := by simp only [first]; rw [ite_eq_left h]

/-- **`side_of_plane` is right**, whether the quick way answers or the exact one -/
theorem side_of_plane {c : Rat} (c0 : 89 / 10 ^ 17 ≤ c) (c1 : c ≤ 1) {a b p d : Nudged} (ha : Sharp a) (hb : Sharp b)
    (hp : Sharp p) (hd : Sharp d) : sideOfPlane R c a b p d = some (plane a b p d).answer := by
  obtain ⟨det, slack, run, sure⟩ := volume_near h c0 c1 ha.at_ hb.at_ hp.at_ hd.at_
  simp only [sideOfPlane, run, Option.bind_eq_bind, Option.bind_some]
  split
  · rename_i k
    obtain ⟨s, n⟩ := sure k
    have t : (plane a b p d).plain = volume a.at_ b.at_ p.at_ d.at_ :: ((plane a b p d).plain).tail := by
      simp only [plane, List.tail_cons]; congr 1
      simp only [volumeTerm, show picks 0 = [(3, 0)] by decide, List.map_cons, List.map_nil, sum, Rat.add_zero]; rfl
    rw [Question.answer, t, List.cons_append, first_sure n, s]
  · exact exact_plane h ha.fine hb.fine hp.fine hd.fine

/-- **`side_of_line` is right** in the same way -/
theorem side_of_line {c : Rat} (fc : Fl c) (c0 : 34 / 10 ^ 17 ≤ c) (c1 : c ≤ 1) {a b p : Nudged} (ha : Sharp a) (hb : Sharp b)
    (hp : Sharp p) : sideOfLine R c a b p = some (line a b p).answer := by
  obtain ⟨x, r1, x'⟩ := diff h hb.at_.1 ha.at_.1
  obtain ⟨y, r2, y'⟩ := diff h hp.at_.2.1 ha.at_.2.1
  obtain ⟨z, r3, z'⟩ := diff h hb.at_.2.1 ha.at_.2.1
  obtain ⟨w, r4, w'⟩ := diff h hp.at_.1 ha.at_.1
  obtain ⟨l, r5, l'⟩ := (x'.times y').round h
  obtain ⟨r, r6, r'⟩ := (z'.times w').round h
  obtain ⟨size, r7, size'⟩ := (l'.abs.add r'.abs).round h
  have far := l'.sub r'
  rw [← abs_mul, ← abs_mul] at size' far
  have m0 := size'.m0
  obtain ⟨s0, s1⟩ := size'.fits (by decide) (by decide)
  obtain ⟨slack, r8, low⟩ := slack_of h fc (Rat.le_trans (show two (-52) ≤ 34 / 10 ^ 17 by decide +kernel) c0) c1
    (size'.mul.mono (by decide)) s0 s1
  have room := Rat.le_trans (far.in_reach (by decide) (by decide)) (two_le (show (1000 : Int) ≤ 1023 by decide))
  obtain ⟨off, r9, _, near⟩ := h.rel (by decide) (by decide) far.mul room
  simp only [sideOfLine, r1, r2, r3, r4, r5, r6, r7, r8, r9, Option.bind_eq_bind, Option.bind_some]
  split
  · rename_i k
    have k := near_line c0 m0 far.off size'.off low near k
    have v : cross2 (Arm.between b a).at_ (Arm.between p a).at_
        = (b.at_.x - a.at_.x) * (p.at_.y - a.at_.y) - (b.at_.y - a.at_.y) * (p.at_.x - a.at_.x) := by
      simp only [cross2, Arm.between, V3.minus]
    obtain ⟨s, n⟩ := k
    rw [← v] at s n
    rw [Question.answer, line, List.cons_append, first_sure n, s]
  · exact exact_line h ha.fine hb.fine hp.fine

/-- **When `clear_side` names a side, it is the true one.** So it never contradicts `side_of_line` -/
theorem clear_side {c : Rat} (fc : Fl c) (c0 : 34 / 10 ^ 17 ≤ c) (c1 : c ≤ 1) {a b p : V3 Rat} (ha : Clear a.x ∧ Clear a.y ∧ Clear a.z)
    (hb : Clear b.x ∧ Clear b.y ∧ Clear b.z) (hp : Clear p.x ∧ Clear p.y ∧ Clear p.z) :
    ∃ side, clearSide R c a b p = some side ∧ (side ≠ 0 → side = signOf (cross2 (b.minus a) (p.minus a))) := by
  obtain ⟨x, r1, x'⟩ := diff h hb.1 ha.1
  obtain ⟨y, r2, y'⟩ := diff h hp.2.1 ha.2.1
  obtain ⟨z, r3, z'⟩ := diff h hb.2.1 ha.2.1
  obtain ⟨w, r4, w'⟩ := diff h hp.1 ha.1
  obtain ⟨l, r5, l'⟩ := (x'.times y').round h
  obtain ⟨r, r6, r'⟩ := (z'.times w').round h
  obtain ⟨size, r7, size'⟩ := (l'.abs.add r'.abs).round h
  have far := l'.sub r'
  rw [← abs_mul, ← abs_mul] at size' far
  have m0 := size'.m0
  obtain ⟨s0, s1⟩ := size'.fits (by decide) (by decide)
  obtain ⟨slack, r8, low⟩ := slack_of h fc (Rat.le_trans (show two (-52) ≤ 34 / 10 ^ 17 by decide +kernel) c0) c1
    (size'.mul.mono (by decide)) s0 s1
  have room := Rat.le_trans (far.in_reach (by decide) (by decide)) (two_le (show (1000 : Int) ≤ 1023 by decide))
  obtain ⟨off, r9, _, near⟩ := h.rel (by decide) (by decide) far.mul room
  have turned : r - l = -(l - r) := by grind
  have parts := far.mul.neg
  rw [← turned] at parts
  obtain ⟨back, r10, _, near'⟩ := h.rel (by decide) (by decide) parts
    (by rw [turned, Rat.abs_neg]; exact room)
  have near' : (-back - (l - r)).abs ≤ 1 / 2 ^ 53 * (l - r).abs := by
    rw [turned, Rat.abs_neg] at near'
    rwa [show -back - (l - r) = -(back - -(l - r)) by grind, Rat.abs_neg]
  have one := near_line c0 m0 far.off size'.off low near
  have other := near_line c0 m0 far.off size'.off low near'
  rw [Rat.abs_neg] at other
  have pos : 0 ≤ slack := by
    refine Rat.le_trans (Rat.mul_nonneg (by decide +kernel) (Rat.mul_nonneg ?_ s0)) low
    exact Rat.le_trans (by decide +kernel) c0
  refine ⟨_, by simp only [clearSide, r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, Option.bind_eq_bind, Option.bind_some, Option.pure_def]; rfl, ?_⟩
  simp only [cross2, V3.minus]
  split
  · rename_i k
    intro _
    rcases abs_cases off with ⟨i, j⟩ | ⟨i, j⟩ <;> rw [j] at one <;> simp only [signOf] at * <;> grind
  · split
    · rename_i k
      intro _
      rcases abs_cases back with ⟨i, j⟩ | ⟨i, j⟩ <;> rw [j] at other <;> simp only [signOf] at * <;> grind
    · grind

end

/-- **What a Boolean and a hull rely on.** For all questions together there is one tiny move of the solid, as small as one likes, for
which every answer of the program is the true side of the moved corners, and none is left at zero by rounding -/
theorem one_solid {R : Rat → Option Rat} (h : Rounding R) {cp cl : Rat} (p0 : 89 / 10 ^ 17 ≤ cp) (p1 : cp ≤ 1) (fl : Fl cl)
    (l0 : 34 / 10 ^ 17 ≤ cl) (l1 : cl ≤ 1) (way : V3 Rat) (asks : List Ask) (sharp : ∀ q ∈ asks, ∀ p ∈ q.corners, Sharp p)
    (all : ∀ q ∈ asks, ∀ p ∈ q.corners, Along way p) :
    ∃ s, 0 < s ∧ ∀ e, 0 < e → e ≤ s → ∃ t, 0 < t ∧ ∀ d, 0 < d → d ≤ t → ∀ q ∈ asks,
      (match q with
        | .plane a b c d => sideOfPlane R cp a b c d
        | .line a b p => sideOfLine R cl a b p
        | .before a b => some (before a b).answer) = some (signOf (q.after e d)) := by
  obtain ⟨s, s0, k⟩ := Ties.one_solid way asks all
  refine ⟨s, s0, fun e e0 e1 => ?_⟩
  obtain ⟨t, t0, k⟩ := k e e0 e1
  refine ⟨t, t0, fun d d0 d1 q hq => ?_⟩
  rw [k d d0 d1 q hq]
  have z := sharp q hq
  cases q with
  | plane a b c d =>
    exact side_of_plane h p0 p1 (z a (by simp [Ask.corners])) (z b (by simp [Ask.corners])) (z c (by simp [Ask.corners]))
      (z d (by simp [Ask.corners]))
  | line a b p => exact side_of_line h fl l0 l1 (z a (by simp [Ask.corners])) (z b (by simp [Ask.corners])) (z p (by simp [Ask.corners]))
  | before a b => rfl

end Proofs.Quick
