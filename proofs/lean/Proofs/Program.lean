import Proofs.Quick
import Proofs.Float.Even

/-!
The numbers written in `kernel/exact.rs`, and what follows for its answers
-/

namespace Proofs.Program
open Proofs.Float Proofs.Nudge Proofs.Ties Proofs.Quick

/-- `ASIDE`, the closest floats to 0.5376912, 0.2618473 and 0.8014639 -/
def ASIDE : V3 Rat := ⟨2421545887960395 / 2 ^ 52, 2358510805415941 / 2 ^ 53, 7218945042781809 / 2 ^ 53⟩
/-- The `9e-16` in `volume_near` -/
def planeSlack : Rat := 2281771080410813 / 2 ^ 101
/-- The `4e-16` in `side_of_line` -/
def lineSlack : Rat := 2028240960365167 / 2 ^ 102
/-- The `1e-14` in `clear_side` -/
def clearSlack : Rat := 6338253001141147 / 2 ^ 99

/-- They are what a compiler makes of the decimals -/
theorem written : even (5376912 / 10 ^ 7) = some ASIDE.x ∧ even (2618473 / 10 ^ 7) = some ASIDE.y ∧ even (8014639 / 10 ^ 7) = some ASIDE.z
    ∧ even (9 / 10 ^ 16) = some planeSlack ∧ even (4 / 10 ^ 16) = some lineSlack
    ∧ even (1 / 10 ^ 14) = some clearSlack := by decide +kernel

/-- What the program is given for a corner -/
structure Corner where
  at_ : V3 Rat
  push : V3 Rat
  moves : Bool

/-- `Nudged::new`, which every corner goes through, and `Nudged::aside` -/
def Corner.nudged (p : Corner) : Nudged := ⟨settled p.at_, settled p.push, if p.moves then ASIDE else ⟨0, 0, 0⟩⟩

def RawPoint (p : V3 Rat) : Prop := Raw p.x ∧ Raw p.y ∧ Raw p.z

/-- **All that is asked of a corner**: floats up to `2 ^ 20`, which `Nudged::new` sees to. A coordinate is at most `REACH`, which is
1,000,000, and a corner that a Boolean moves goes 4 hairs of 0.00002 mm farther at most, see `reach_and_hairs` -/
def Corner.Given (p : Corner) : Prop := RawPoint p.at_ ∧ RawPoint p.push

/-- There is room for 48,575 mm more. So the rounding of the sum does not matter -/
theorem reach_and_hairs {p move : Rat} (hp : p.abs ≤ 1000000) (hm : move.abs ≤ 4 * (2 / 100000)) : (p + move).abs + 48575 ≤ two 20 := by
  have a := abs_add p move
  have b : (1000000 : Rat) + 4 * (2 / 100000) + 48575 ≤ two 20 := by decide +kernel
  grind

theorem fl_of {x : Rat} (m : Int) (k : Nat) (h : m.natAbs ≤ 2 ^ 53) (hk : k ≤ 1074) (e : x = m * two (-k)) : Fl x :=
  ⟨m, -k, by omega, by omega, by omega, e⟩

theorem settled_clear {p : V3 Rat} (h : RawPoint p) : Clear (settled p).x ∧ Clear (settled p).y ∧ Clear (settled p).z :=
  ⟨settle_clear h.1, settle_clear h.2.1, settle_clear h.2.2⟩

theorem Corner.Given.sharp {p : Corner} (g : p.Given) : Sharp p.nudged := by
  refine ⟨settled_clear g.1, settled_clear g.2, ?_⟩
  simp only [Corner.nudged]
  split
  · refine ⟨clear_of_size (fl_of 2421545887960395 52 (by decide) (by decide) (by decide +kernel)) (Or.inr ?_) ?_,
      clear_of_size (fl_of 2358510805415941 53 (by decide) (by decide) (by decide +kernel)) (Or.inr ?_) ?_,
      clear_of_size (fl_of 7218945042781809 53 (by decide) (by decide) (by decide +kernel)) (Or.inr ?_) ?_⟩ <;> decide +kernel
  · exact ⟨Clear.zero, Clear.zero, Clear.zero⟩

theorem Corner.along (p : Corner) : Along ASIDE p.nudged := by
  simp only [Along, Corner.nudged]
  cases p.moves
  · exact ⟨0, by simp [V3.times]⟩
  · exact ⟨1, by simp [V3.times]⟩

/-- A question as the program asks it -/
inductive Call where
  | plane (a b c d : Corner)
  | line (a b p : Corner)
  | before (a b : Corner)

def Call.corners : Call → List Corner
  | .plane a b c d => [a, b, c, d]
  | .line a b p => [a, b, p]
  | .before a b => [a, b]

/-- What the program answers: -1, 0 or 1, and for `is_before` 1 for yes and 0 for no -/
def Call.answer (R : Rat → Option Rat) : Call → Option Int
  | .plane a b c d => sideOfPlane R planeSlack a.nudged b.nudged c.nudged d.nudged
  | .line a b p => sideOfLine R lineSlack a.nudged b.nudged p.nudged
  | .before a b => some (if isBefore a.nudged b.nudged then 1 else 0)

/-- Where a corner is when what is smaller than `2 ^ -305` counts as zero, and the solid that moves has gone `e` along every push and
`d` along `ASIDE` -/
def Corner.moved (p : Corner) (e d : Rat) : V3 Rat := p.nudged.moved e d

/-- The truth about corners in those places: which side it is, and for `is_before` whether the first one is the smaller one -/
def Call.truth (e d : Rat) : Call → Int
  | .plane a b c p => signOf (volume (a.moved e d) (b.moved e d) (c.moved e d) (p.moved e d))
  | .line a b p => signOf (cross2 ((b.moved e d).minus (a.moved e d)) ((p.moved e d).minus (a.moved e d)))
  | .before a b => if (a.moved e d).x < (b.moved e d).x then 1 else 0

/-- **What a Boolean and a hull rely on.** Take any number of questions about corners up to `2 ^ 20` mm. There is one move of the solid
that moves, as tiny as one likes, for which every single answer of the program is the truth -/
theorem all_answers_fit {R : Rat → Option Rat} (h : Rounding R) (calls : List Call) (w : ∀ q ∈ calls, ∀ p ∈ q.corners, p.Given) :
    ∃ s, 0 < s ∧ ∀ e, 0 < e → e ≤ s → ∃ t, 0 < t ∧ ∀ d, 0 < d → d ≤ t → ∀ q ∈ calls, q.answer R = some (q.truth e d) := by
  let ask : Call → Ask
    | .plane a b c d => .plane a.nudged b.nudged c.nudged d.nudged
    | .line a b p => .line a.nudged b.nudged p.nudged
    | .before a b => .before a.nudged b.nudged
  have corner (q : Call) (p : Nudged) (hp : p ∈ (ask q).corners) : ∃ c ∈ q.corners, p = c.nudged := by
    cases q <;> simp only [ask, Ask.corners, Call.corners, List.mem_cons, List.not_mem_nil, or_false] at * <;> grind
  obtain ⟨s, s0, k⟩ := one_solid h (cp := planeSlack) (cl := lineSlack)
    (by decide +kernel) (by decide +kernel) (fl_of 2028240960365167 102 (by decide) (by decide) (by decide +kernel)) (by decide +kernel)
    (by decide +kernel) ASIDE (calls.map ask)
    (by intro q hq p hp; obtain ⟨c, hc, rfl⟩ := List.mem_map.mp hq; obtain ⟨x, hx, rfl⟩ := corner c p hp; exact (w c hc x hx).sharp)
    (by intro q hq p hp; obtain ⟨c, hc, rfl⟩ := List.mem_map.mp hq; obtain ⟨x, _, rfl⟩ := corner c p hp; exact x.along)
  refine ⟨s, s0, fun e e0 e1 => ?_⟩
  obtain ⟨t, t0, k⟩ := k e e0 e1
  refine ⟨t, t0, fun d d0 d1 q hq => ?_⟩
  have k := k d d0 d1 (ask q) (List.mem_map_of_mem hq)
  cases q with
  | plane a b c p => exact k
  | line a b p => exact k
  | before a b =>
    have k : signOf ((b.nudged.moved e d).x - (a.nudged.moved e d).x) = (Ties.before a.nudged b.nudged).answer := (Option.some.inj k).symm
    simp only [Call.answer, is_before, ← k, Call.truth, Corner.moved, signOf, decide_eq_true_eq]
    grind

/-- **The quick look at which side of an edge a corner is on never contradicts the exact answer.** When `clear_side` names a side for three
corners, `side_of_line` names the same one, whatever the pushes are. Otherwise a Boolean would leave its surface open there -/
theorem clear_side_agrees {R : Rat → Option Rat} (h : Rounding R) {a b p : Corner} (ha : a.Given) (hb : b.Given) (hp : p.Given) :
    ∃ side, clearSide R clearSlack a.nudged.at_ b.nudged.at_ p.nudged.at_ = some side
      ∧ (side ≠ 0 → (Call.line a b p).answer R = some side) := by
  obtain ⟨side, run, same⟩ := clear_side h (c := clearSlack) (fl_of 6338253001141147 99 (by decide) (by decide) (by decide +kernel))
    (by decide +kernel) (by decide +kernel) ha.sharp.at_ hb.sharp.at_ hp.sharp.at_
  refine ⟨side, run, fun n => ?_⟩
  have same := same n
  simp only [Call.answer, side_of_line h (c := lineSlack) (fl_of 2028240960365167 102 (by decide) (by decide) (by decide +kernel))
    (by decide +kernel) (by decide +kernel) ha.sharp hb.sharp hp.sharp]
  have t : (line a.nudged b.nudged p.nudged).plain = cross2 (b.nudged.at_.minus a.nudged.at_) (p.nudged.at_.minus a.nudged.at_)
      :: ((line a.nudged b.nudged p.nudged).plain).tail := rfl
  rw [Question.answer, t, List.cons_append, first_sure (by rw [← same]; exact n), ← same]

/-- **Corners of two solids never come at one place along x**, wherever they settle, so one of them is always before the other -/
theorem never_level {a b : Corner} (h : a.moves ≠ b.moves) : isBefore a.nudged b.nudged ∨ isBefore b.nudged a.nudged := by
  have n : ASIDE.x ≠ 0 := by decide +kernel
  rcases ha : isBefore a.nudged b.nudged with _ | _
  · rcases hb : isBefore b.nudged a.nudged with _ | _
    · have same := (no_order ha hb).2.2
      cases ka : a.moves <;> cases kb : b.moves <;> simp_all [Corner.nudged]
    · exact Or.inr rfl
  · exact Or.inl rfl

/-- **Two corners that settle onto each other are one corner in every answer.** Neither is before the other, no third one is beside a line
through both, and none is beside a plane through both -/
theorem one_corner {R : Rat → Option Rat} (h : Rounding R) {a b p q : Corner} (same : a.nudged = b.nudged) (ha : a.Given) (hb : b.Given)
    (hp : p.Given) (hq : q.Given) : (Call.before a b).answer R = some 0 ∧ (Call.line a b p).answer R = some 0
      ∧ (Call.plane a b p q).answer R = some 0 := by
  obtain ⟨s, s0, k⟩ := all_answers_fit h [.before a b, .line a b p, .plane a b p q] (by
    intro c hc x hx
    simp only [List.mem_cons, List.not_mem_nil, or_false] at hc
    rcases hc with rfl | rfl | rfl <;> simp only [Call.corners, List.mem_cons, List.not_mem_nil, or_false] at hx <;> grind)
  obtain ⟨t, t0, k⟩ := k s s0 Rat.le_refl
  have k := k t t0 Rat.le_refl
  have one : a.moved s t = b.moved s t := by simp only [Corner.moved, same]
  refine ⟨?_, ?_, ?_⟩
  · rw [k _ (by simp)]; simp only [Call.truth, one]; grind
  · rw [k _ (by simp)]; simp only [Call.truth, one, cross2, V3.minus, signOf]; grind
  · rw [k _ (by simp)]
    have : volume (b.moved s t) (b.moved s t) (p.moved s t) (q.moved s t) = 0 := by
      simp only [volume, triple_dot, V3.dot, V3.cross, V3.minus]; grind
    simp only [Call.truth, one, this, signOf]; grind

end Proofs.Program
