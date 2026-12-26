import Proofs.Ties
import Proofs.Mesh

/-!
Which pieces a Boolean keeps, as `kernel/boolean.rs` and `kernel/boolean/cross.rs` choose them

The corners are those of the moved solid from `Proofs/Ties.lean`, where no two things touch
-/

namespace Proofs.Pieces
open Proofs.Float Proofs.Ties Proofs.Nudge

/-! ### Counting -/

inductive Operation where
  | union
  | cut
  | intersect

/-- `Counting::of`: how often a point outside of the other solid counts, for both solids, and what each time that the other surrounds it adds -/
def counting : Operation → Int × Int × Int
  | .union => (1, 1, -1)
  | .cut => (1, 0, -1)
  | .intersect => (0, 0, 1)

/-- How often the result should surround a place that the two solids surround `p` and `q` times -/
def wanted : Operation → Int → Int → Int
  | .union, p, q => p + q - p * q
  | .cut, p, q => p - p * q
  | .intersect, p, q => p * q

/-- For solids that surround a place once or not at all, that is what the names say -/
theorem wanted_is (p q : Bool) :
    wanted .union p.toInt q.toInt = (p || q).toInt ∧ wanted .cut p.toInt q.toInt = (p && !q).toInt
      ∧ wanted .intersect p.toInt q.toInt = (p && q).toInt := by
  cases p <;> cases q <;> decide

/-- A step along a way through space, through the surface of the first solid or of the second. The number that surrounds changes by `by_` -/
inductive Step where
  | first (by_ : Int)
  | second (by_ : Int)

/-- What is around at the end of a way that starts at a place with these numbers -/
def walk : Int × Int → List Step → Int × Int
  | at_, [] => at_
  | (p, q), .first d :: rest => walk (p + d, q) rest
  | (p, q), .second d :: rest => walk (p, q + d) rest

/-- How often the way goes through the surface of the result, where each piece is there as often as `times` in `combine_moved` says -/
def through (op : Operation) : Int × Int → List Step → Int
  | _, [] => 0
  | (p, q), .first d :: rest => d * ((counting op).1 + (counting op).2.2 * q) + through op (p + d, q) rest
  | (p, q), .second d :: rest => d * ((counting op).2.1 + (counting op).2.2 * p) + through op (p, q + d) rest

/-- **The pieces that are kept go around the result.** From outside of both solids, along any way, the kept pieces surround a place just
as often as the operation wants. So for solids that surround nothing twice, that is union, cut and overlap -/
theorem kept_pieces (op : Operation) (steps : List Step) :
    through op (0, 0) steps = wanted op (walk (0, 0) steps).1 (walk (0, 0) steps).2 := by
  have all : ∀ (steps : List Step) (p q : Int),
      wanted op p q + through op (p, q) steps = wanted op (walk (p, q) steps).1 (walk (p, q) steps).2 := by
    intro steps
    induction steps with
    | nil => intro p q; simp only [through, walk]; omega
    | cons s rest ih =>
      intro p q
      cases s with
      | first d => simp only [through, walk]; rw [← ih]; cases op <;> simp only [wanted, counting] <;> grind
      | second d => simp only [through, walk]; rw [← ih]; cases op <;> simp only [wanted, counting] <;> grind
  have := all steps 0 0
  have z : wanted op 0 0 = 0 := by cases op <;> decide
  omega

/-! ### Crossings along an edge -/

/-- How often a mesh of `n` triangles changes the number along an edge: what `pierce` finds for each triangle, added up. `from_` and `to` are what
`above` says for both ends, and `crossed` is about the sides, whichever way an answer goes -/
def changes (n : Nat) (from_ to : Nat → Int) (leads : Nat → Bool) (crossed : Nat → Int) : Int :=
  let one (h : Nat) := if leads h then crossed h else -crossed h
  total n fun t => from_ t - to t - (one (3 * t) + one (3 * t + 1) + one (3 * t + 2))

/-- **The crossings of an edge say just how the number changes between its ends.** Whatever the questions about sides answer, what they add
cancels out, as each side has a partner that asks the same and counts it the other way. So the number of every point can follow from
that of one, as in `winding` -/
theorem changes_are {n : Nat} {corner pair : Nat → Nat} (c : Closed (3 * n) corner pair) (from_ to : Nat → Int) (crossed : Nat → Int)
    (same : ∀ h, h < 3 * n → crossed (pair h) = crossed h) (apart : ∀ h, h < 3 * n → corner h ≠ corner (after h)) :
    changes n from_ to (fun h => corner h < corner (pair h)) crossed = total n from_ - total n to := by
  have none : total (3 * n) (fun h => if (decide (corner h < corner (pair h))) = true then crossed h else -crossed h) = 0 := by
    have there := total_pair c.inside c.back (fun h => if (decide (corner h < corner (pair h))) = true then crossed h else -crossed h)
    have turned : total (3 * n) (fun h => if (decide (corner (pair h) < corner (pair (pair h)))) = true then crossed (pair h) else -crossed (pair h))
        = total (3 * n) (fun h => (-1) * (if (decide (corner h < corner (pair h))) = true then crossed h else -crossed h)) := by
      apply total_congr
      intro h hh
      have := apart h hh
      have := c.starts h hh
      rw [c.back h hh, same h hh]
      simp only [decide_eq_true_eq]
      split <;> split <;> omega
    rw [total_times] at turned
    omega
  rw [total_three] at none
  simp only [changes]
  rw [total_minus, total_minus, none]; omega

/-! ### Triangles above a point -/

/-- `side_of_line` -/
def side (a b p : V3 Rat) : Int := signOf (cross2 (b.minus a) (p.minus a))

/-- `over`, for a point of the first solid (`up`) or of the second one -/
def over (up : Bool) (v a b : V3 Rat) : Int :=
  let s : Int := if up then (if v.x < b.x then 1 else 0) - (if v.x < a.x then 1 else 0)
    else (if a.x < v.x then 1 else 0) - (if b.x < v.x then 1 else 0)
  if s = 0 then 0 else if (if up then side a b v * s < 0 else side a b v * s > 0) then s else 0

theorem sign_back (x : Rat) : signOf (-x) = -signOf x := by simp only [signOf]; grind

/-- An edge counts the other way when it is seen from its other end, so the order in `ends` does not matter -/
theorem over_back (up : Bool) (v a b : V3 Rat) : over up v b a = -over up v a b := by
  have t : side b a v = -side a b v := by
    have : cross2 (a.minus b) (v.minus b) = -cross2 (b.minus a) (v.minus a) := by simp only [cross2, V3.minus]; grind
    rw [side, this, sign_back]; rfl
  simp only [over, t]
  cases up <;> simp only [Bool.false_eq_true, ↓reduceIte] <;> grind

/-- The sum over the three sides in `above` -/
def around (up : Bool) (v a b c : V3 Rat) : Int :=
  let s := over up v a b + over up v b c + over up v c a
  if up then -s else s

/-- `above` -/
def above (up : Bool) (v a b c : V3 Rat) : Int :=
  let s := around up v a b c
  if s = 0 then 0 else
    let side := signOf (volume a b c v) * s
    if (if up then side > 0 else side < 0) then s else 0

/-- Nothing lies straight above or below anything else, which holds after the imagined move -/
structure Free (v a b c : V3 Rat) : Prop where
  xa : v.x ≠ a.x
  xb : v.x ≠ b.x
  xc : v.x ≠ c.x
  ab : side a b v ≠ 0
  bc : side b c v ≠ 0
  ca : side c a v ≠ 0

/-- `over` from nothing but which end lies at larger x than the point, and whether the point lies on the left -/
def overBy (up a b left : Bool) : Int :=
  let s := if up then b.toInt - a.toInt else (!a).toInt - (!b).toInt
  let side : Int := if left then 1 else -1
  if s = 0 then 0 else if (if up then side * s < 0 else side * s > 0) then s else 0

theorem over_by (up : Bool) {v a b : V3 Rat} (ha : v.x ≠ a.x) (hb : v.x ≠ b.x) (hs : side a b v ≠ 0) :
    over up v a b = overBy up (decide (v.x < a.x)) (decide (v.x < b.x)) (decide (side a b v = 1)) := by
  have s : side a b v = 1 ∨ side a b v = -1 := by simp only [side, signOf] at *; grind
  have back (w : V3 Rat) (h : v.x ≠ w.x) : (w.x < v.x) ↔ ¬ (v.x < w.x) := by grind
  simp only [over, overBy, back a ha, back b hb]
  rcases s with s | s <;> rw [s] <;> by_cases x : v.x < a.x <;> by_cases y : v.x < b.x <;> cases up <;> simp [x, y]

/-- All 128 ways that a point can lie beside three sides, less those that no triangle allows -/
theorem ways_around : ∀ up a b c p q r : Bool, ¬((q == a) = (r == b) ∧ (r == b) = (p == c)) →
    (if up then -(overBy up a b p + overBy up b c q + overBy up c a r) else overBy up a b p + overBy up b c q + overBy up c a r)
      = if p = q ∧ q = r then (if p then 1 else -1) else 0 := by decide

theorem sign_one {x : Rat} : signOf x = 1 ↔ 0 < x := by simp only [signOf]; grind

/-- **The count of sides finds the triangles above and below.** It is 1 or -1 when the point lies within the triangle in plan, by the way
that the triangle turns, and 0 when it lies beside it -/
theorem around_is (up : Bool) {v a b c : V3 Rat} (f : Free v a b c) :
    around up v a b c = if side a b v = side b c v ∧ side b c v = side c a v then side a b v else 0 := by
  obtain ⟨fa, fb, fc, sab, sbc, sca⟩ := f
  -- the three areas around the point balance the ways to the corners
  have balance : cross2 (c.minus b) (v.minus b) * (a.x - v.x) + cross2 (a.minus c) (v.minus c) * (b.x - v.x)
      + cross2 (b.minus a) (v.minus a) * (c.x - v.x) = 0 := by simp only [cross2, V3.minus]; grind
  have product (q x : Rat) (hq : signOf q ≠ 0) (hx : v.x ≠ x) :
      (decide (signOf q = 1) == decide (v.x < x)) = decide (0 < q * (x - v.x)) ∧ q * (x - v.x) ≠ 0 := by
    have q0 : q ≠ 0 := by rw [Ne, ← sign_zero]; exact hq
    have m1 := @Rat.mul_pos q (x - v.x)
    have m2 := @Rat.mul_pos (-q) (x - v.x)
    have m3 := @Rat.mul_pos q (v.x - x)
    have m4 := @Rat.mul_pos (-q) (v.x - x)
    simp only [sign_one]
    rcases (show 0 < q ∨ q < 0 by grind) with h | h <;> rcases (show v.x < x ∨ x < v.x by grind) with k | k
    · have := m1 h (by grind); simp [h, k, this]; grind
    · have := m3 h (by grind)
      have a : ¬ v.x < x := by grind
      have b : ¬ 0 < q * (x - v.x) := by grind
      simp [h, a, b]; grind
    · have := m2 (by grind) (by grind)
      have a : ¬ 0 < q := by grind
      have b : ¬ 0 < q * (x - v.x) := by grind
      simp [a, k, b]; grind
    · have := m4 (by grind) (by grind)
      have a : ¬ v.x < x := by grind
      have b : ¬ 0 < q := by grind
      have c : 0 < q * (x - v.x) := by grind
      simp [a, b, c]; grind
  obtain ⟨p1, z1⟩ := product _ a.x sbc fa
  obtain ⟨p2, z2⟩ := product _ b.x sca fb
  obtain ⟨p3, z3⟩ := product _ c.x sab fc
  have can : ¬((decide (side b c v = 1) == decide (v.x < a.x)) = (decide (side c a v = 1) == decide (v.x < b.x)) ∧
      (decide (side c a v = 1) == decide (v.x < b.x)) = (decide (side a b v = 1) == decide (v.x < c.x))) := by
    have e1 : (decide (side b c v = 1) == decide (v.x < a.x)) = _ := p1
    have e2 : (decide (side c a v = 1) == decide (v.x < b.x)) = _ := p2
    have e3 : (decide (side a b v = 1) == decide (v.x < c.x)) = _ := p3
    rw [e1, e2, e3]; simp only [decide_eq_decide]; grind
  have t := ways_around up _ _ _ _ _ _ can
  simp only [around]
  rw [over_by up fa fb sab, over_by up fb fc sbc, over_by up fc fa sca, t]
  have one (x : Rat) (h : signOf x ≠ 0) : signOf x = 1 ∨ signOf x = -1 := by simp only [signOf] at *; grind
  rcases one _ sab with h | h <;> rcases one _ sbc with k | k <;> rcases one _ sca with l | l <;> simp only [side, h, k, l] <;> decide

/-- **`above` finds the triangles over a point of the first solid, and those under a point of the second.** It gives 1 for one that looks up
and -1 for one that looks down, and 0 when the point lies beside the triangle in plan or on the other side of its plane. The volume of
the corners and the point is larger than zero for a point under a triangle that looks up -/
theorem above_is (up : Bool) {v a b c : V3 Rat} (f : Free v a b c) :
    above up v a b c = if side a b v = side b c v ∧ side b c v = side c a v
      ∧ (if up then signOf (volume a b c v) = side a b v else signOf (volume a b c v) = -side a b v) then side a b v else 0 := by
  have one (x : Rat) (h : signOf x ≠ 0) : signOf x = 1 ∨ signOf x = -1 := by simp only [signOf] at *; grind
  have any (x : Rat) : signOf x = 1 ∨ signOf x = -1 ∨ signOf x = 0 := by simp only [signOf]; grind
  simp only [above, around_is up f]
  rcases one _ f.ab with h | h <;> rcases one _ f.bc with k | k <;> rcases one _ f.ca with l | l <;>
    rcases any (volume a b c v) with m | m | m <;> simp only [side, h, k, l, m] <;> cases up <;> decide

/-- Under a triangle that looks up, seen from above its corners turn to the left, and so on: the volume tells how far the plane lies over
the point. `n` is how far the triangle looks up -/
theorem volume_over (v a b c : V3 Rat) (n h : Rat) (hn : n = cross2 (b.minus a) (c.minus a))
    (on : volume a b c ⟨v.x, v.y, v.z + h⟩ = 0) : volume a b c v = n * h := by
  subst hn
  have : volume a b c v = volume a b c ⟨v.x, v.y, v.z + h⟩ + cross2 (b.minus a) (c.minus a) * h := by
    simp only [volume, triple, cross2, V3.minus]; grind
  rw [this, on]; grind

/-- A plain example: under a triangle that looks up there is one, and beside it none. So the conditions can be met -/
example : above true ⟨1/4, 1/5, 0⟩ ⟨0, 0, 1⟩ ⟨1, 0, 1⟩ ⟨0, 1, 1⟩ = 1 ∧ above true ⟨2, 1/5, 0⟩ ⟨0, 0, 1⟩ ⟨1, 0, 1⟩ ⟨0, 1, 1⟩ = 0
    ∧ above false ⟨1/4, 1/5, 0⟩ ⟨0, 0, 1⟩ ⟨1, 0, 1⟩ ⟨0, 1, 1⟩ = 0 ∧ above false ⟨1/4, 1/5, 2⟩ ⟨0, 0, 1⟩ ⟨0, 1, 1⟩ ⟨1, 0, 1⟩ = -1 := by
  decide +kernel

end Proofs.Pieces
