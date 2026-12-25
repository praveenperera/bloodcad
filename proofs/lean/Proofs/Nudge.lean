import Proofs.Float.Exact
import Proofs.Space

/-!
The imagined move that settles ties in `kernel/exact.rs`

A corner of the solid that moves goes a tiny step `e` along its `push`, and `d` along one direction for all, where `d` is far
tinier still. The volume that a question is about is then a polynomial in both. Here: `volume_term` has all of its terms,
in the right order of size, and one pair of steps gives the answer to any number of questions
-/

namespace Proofs.Nudge
open Proofs.Float

/-- `Nudged`: a corner, how it moves with the step, and how with the tinier one -/
structure Nudged where
  at_ : V3 Rat
  push : V3 Rat
  aside : V3 Rat

/-- Where the corner is after both steps -/
def Nudged.moved (p : Nudged) (e d : Rat) : V3 Rat := (p.at_.plus (p.push.times e)).plus (p.aside.times d)

/-- `Arm`, without rounding -/
structure Arm where
  at_ : V3 Rat
  push : V3 Rat
  aside : V3 Rat

/-- `Arm::between` -/
def Arm.between (a b : Nudged) : Arm := ⟨a.at_.minus b.at_, a.push.minus b.push, a.aside.minus b.aside⟩

/-- `Arm::part` -/
def Arm.part (a : Arm) (aside step : Bool) : V3 Rat := if aside then a.aside else if step then a.push else a.at_

/-- Whether bit `k` of a number is set, as `is_step` asks -/
def bit (n k : Nat) : Bool := n >>> k &&& 1 == 1

/-- How many of the lowest three bits are set -/
def ones (n : Nat) : Nat := (List.range 3).countP (bit n)

/-- What the two loops of `volume_term` go through: `aside`, and `steps` -/
def picks (term : Nat) : List (Nat × Nat) :=
  (List.range 4).flatMap fun aside =>
    if (aside < 3 : Bool) != (term > 3 : Bool) then []
    else (List.range 8).filterMap fun steps =>
      if (aside < 3 : Bool) && bit steps aside || ones steps != term % 4 then none else some (aside, steps)

/-- `Expansion3::triple`, without rounding -/
def triple (a b c : V3 Rat) : Rat :=
  (b.y * c.z - b.z * c.y) * a.x + (b.z * c.x - b.x * c.z) * a.y + (b.x * c.y - b.y * c.x) * a.z

/-- The three arms as one pick takes them -/
def pick (u v w : Arm) (p : Nat × Nat) : Rat :=
  let part (a : Arm) (i : Nat) := a.part (p.1 == i) (bit p.2 i)
  triple (part u 0) (part v 1) (part w 2)

/-- `volume_term`, without rounding -/
def volumeTerm (u v w : Arm) (term : Nat) : Rat := sum ((picks term).map (pick u v w))

/-- The volume that a question of `side_of_plane` is about, for corners anywhere -/
def volume (a b c d : V3 Rat) : Rat := triple (a.minus d) (b.minus d) (c.minus d)

/-- The number is the usual triple product -/
theorem triple_dot (a b c : V3 Rat) : triple a b c = a.dot (b.cross c) := by
  simp only [triple]; spell; grind

/-- The same for the arms -/
theorem volume_arms (u v w : Arm) (way : V3 Rat) (ku kv kw : Rat) (hu : u.aside = way.times ku) (hv : v.aside = way.times kv)
    (hw : w.aside = way.times kw) (e t : Rat) :
    let go (a : Arm) : V3 Rat := (a.at_.plus (a.push.times e)).plus (a.aside.times t)
    triple (go u) (go v) (go w)
      = (volumeTerm u v w 0 + e * (volumeTerm u v w 1 + e * (volumeTerm u v w 2 + e * volumeTerm u v w 3)))
        + t * (volumeTerm u v w 4 + e * (volumeTerm u v w 5 + e * volumeTerm u v w 6)) := by
  have p0 : picks 0 = [(3, 0)] := by decide
  have p1 : picks 1 = [(3, 1), (3, 2), (3, 4)] := by decide
  have p2 : picks 2 = [(3, 3), (3, 5), (3, 6)] := by decide
  have p3 : picks 3 = [(3, 7)] := by decide
  have p4 : picks 4 = [(0, 0), (1, 0), (2, 0)] := by decide
  have p5 : picks 5 = [(0, 2), (0, 4), (1, 1), (1, 4), (2, 1), (2, 2)] := by decide
  have p6 : picks 6 = [(0, 6), (1, 5), (2, 3)] := by decide
  have b (n k : Nat) : bit n k = (n >>> k &&& 1 == 1) := rfl
  obtain ⟨⟨a1, a2, a3⟩, ⟨a4, a5, a6⟩, _⟩ := u
  obtain ⟨⟨b1, b2, b3⟩, ⟨b4, b5, b6⟩, _⟩ := v
  obtain ⟨⟨c1, c2, c3⟩, ⟨c4, c5, c6⟩, _⟩ := w
  obtain ⟨w1, w2, w3⟩ := way
  simp only at hu hv hw
  subst hu hv hw
  simp [volumeTerm, p0, p1, p2, p3, p4, p5, p6, sum, pick, b, Arm.part, triple, V3.plus, V3.times]
  grind

/-- **No term is missing.** The volume of the moved corners is the sum of all seven terms, each times the steps that go with it.
The corners that move by the tinier step all move the same way, `k` times `way`, so no term with its square is left -/
theorem volume_is (a b c d : Nudged) (way : V3 Rat) (ka kb kc kd : Rat) (ha : a.aside = way.times ka) (hb : b.aside = way.times kb)
    (hc : c.aside = way.times kc) (hd : d.aside = way.times kd) (e t : Rat) :
    let term := volumeTerm (.between a d) (.between b d) (.between c d)
    volume (a.moved e t) (b.moved e t) (c.moved e t) (d.moved e t)
      = (term 0 + e * (term 1 + e * (term 2 + e * term 3))) + t * (term 4 + e * (term 5 + e * term 6)) := by
  intro term
  have := volume_arms (.between a d) (.between b d) (.between c d) way (ka - kd) (kb - kd) (kc - kd)
    (by simp only [Arm.between, ha, hd]; ext <;> spell <;> grind) (by simp only [Arm.between, hb, hd]; ext <;> spell <;> grind)
    (by simp only [Arm.between, hc, hd]; ext <;> spell <;> grind) e t
  rw [← this]
  simp only [volume]
  congr 1 <;> simp only [Nudged.moved, Arm.between] <;> ext <;> spell <;> grind

end Proofs.Nudge
