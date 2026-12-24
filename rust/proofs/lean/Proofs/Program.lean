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

/-- They are what a compiler makes of the decimals -/
theorem written : even (5376912 / 10 ^ 7) = some ASIDE.x ∧ even (2618473 / 10 ^ 7) = some ASIDE.y ∧ even (8014639 / 10 ^ 7) = some ASIDE.z
    ∧ even (9 / 10 ^ 16) = some planeSlack ∧ even (4 / 10 ^ 16) = some lineSlack := by decide +kernel

/-- What the program is given for a corner -/
structure Corner where
  at_ : V3 Rat
  push : V3 Rat
  moves : Bool

/-- `Nudged::aside` -/
def Corner.nudged (p : Corner) : Nudged := ⟨p.at_, p.push, if p.moves then ASIDE else ⟨0, 0, 0⟩⟩

/-- Coordinates and pushes that the proofs cover -/
def Corner.Within (p : Corner) : Prop :=
  (Clear p.at_.x ∧ Clear p.at_.y ∧ Clear p.at_.z) ∧ (Clear p.push.x ∧ Clear p.push.y ∧ Clear p.push.z)

/-- The same without multiples: a float that is zero or at least `2 ^ -305`, and at most `2 ^ 20`. A coordinate is at most `REACH`, which is
1,000,000, and a corner that a Boolean moves goes 4 hairs of 0.00002 mm farther at most, see `reach_and_hairs` -/
def InReach (x : Rat) : Prop := Fl x ∧ (x = 0 ∨ two (-305) ≤ x.abs) ∧ x.abs ≤ two 20

theorem InReach.clear {x : Rat} (h : InReach x) : Clear x :=
  clear_of_size h.1 h.2.1 h.2.2

/-- There is room for 48,575 mm more. So the rounding of the sum does not matter -/
theorem reach_and_hairs {p move : Rat} (hp : p.abs ≤ 1000000) (hm : move.abs ≤ 4 * (2 / 100000)) : (p + move).abs + 48575 ≤ two 20 := by
  have a := abs_add p move
  have b : (1000000 : Rat) + 4 * (2 / 100000) + 48575 ≤ two 20 := by decide +kernel
  grind

theorem Corner.within {p : Corner} (a : InReach p.at_.x ∧ InReach p.at_.y ∧ InReach p.at_.z)
    (b : InReach p.push.x ∧ InReach p.push.y ∧ InReach p.push.z) : p.Within :=
  ⟨⟨a.1.clear, a.2.1.clear, a.2.2.clear⟩, ⟨b.1.clear, b.2.1.clear, b.2.2.clear⟩⟩

theorem fl_of {x : Rat} (m : Int) (k : Nat) (h : m.natAbs ≤ 2 ^ 53) (hk : k ≤ 1074) (e : x = m * two (-k)) : Fl x :=
  ⟨m, -k, by omega, by omega, by omega, e⟩

theorem Clear.zero : Clear 0 := ⟨⟨0, 0, by decide, by decide, by decide, by decide +kernel⟩, Mul.zero _, by decide +kernel⟩

theorem Corner.Within.sharp {p : Corner} (w : p.Within) : Sharp p.nudged := by
  refine ⟨w.1, w.2, ?_⟩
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

/-- What the program answers: -1, 0 or 1, and for `is_before` 1 or something else -/
def Call.answer (R : Rat → Option Rat) : Call → Option Int
  | .plane a b c d => sideOfPlane R planeSlack a.nudged b.nudged c.nudged d.nudged
  | .line a b p => sideOfLine R lineSlack a.nudged b.nudged p.nudged
  | .before a b => some (Ties.before a.nudged b.nudged).answer

/-- Which side it is when the solid that moves has gone `e` along every push, and `d` along `ASIDE` -/
def Call.truth (e d : Rat) : Call → Int
  | .plane a b c p => signOf (volume (a.nudged.moved e d) (b.nudged.moved e d) (c.nudged.moved e d) (p.nudged.moved e d))
  | .line a b p => signOf (cross2 ((b.nudged.moved e d).minus (a.nudged.moved e d)) ((p.nudged.moved e d).minus (a.nudged.moved e d)))
  | .before a b => signOf ((b.nudged.moved e d).x - (a.nudged.moved e d).x)

/-- **What a Boolean and a hull rely on.** Take any number of questions about corners within the limits. There is one move of the solid
that moves, as tiny as one likes, for which every single answer of the program is the truth -/
theorem all_answers_fit {R : Rat → Option Rat} (h : Rounding R) (calls : List Call) (w : ∀ q ∈ calls, ∀ p ∈ q.corners, p.Within) :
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
  have := k d d0 d1 (ask q) (List.mem_map_of_mem hq)
  cases q <;> exact this

end Proofs.Program
