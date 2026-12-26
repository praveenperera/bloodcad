import Strength.Evidence

/-!
Why evidence for a part and evidence against it are read in opposite ways

A condition is harsher than another when it is at least as warm, takes at least as long and pulls in a direction that is at least as
weak. The one assumption about plastic is that harsher conditions never make it stronger. Then a bar that held under harsher
conditions speaks for the part, and one that broke under milder ones speaks against it. Whether plastic does so everywhere is for
tests: a cold part can be more brittle, so far below the temperature of the tests it does not hold
-/

namespace Strength

structure Condition where
  celsius : Rat
  hours : Rat
  weakness : Nat

/-- `b` is at least as harsh as `a` -/
def Condition.le (a b : Condition) : Prop := a.celsius ≤ b.celsius ∧ a.hours ≤ b.hours ∧ a.weakness ≤ b.weakness

/-- The stress that plastic takes under a condition, for plastic that harsher conditions never make stronger -/
def Falls (takes : Condition → Rat) : Prop := ∀ a b, Condition.le a b → takes b ≤ takes a

/-- A bar that carried `stress` under conditions at least as harsh: the part takes that much -/
theorem held_when_harsher (takes : Condition → Rat) (f : Falls takes) (part test : Condition) (stress : Rat)
    (h : part.le test) (held : stress ≤ takes test) : stress ≤ takes part := by have := f _ _ h; grind

/-- One that broke under `stress` in conditions no harsher: the part takes no more than that -/
theorem broke_when_milder (takes : Condition → Rat) (f : Falls takes) (part test : Condition) (stress : Rat)
    (h : test.le part) (broke : takes test ≤ stress) : takes part ≤ stress := by have := f _ _ h; grind

/-- **So evidence against a part may not be set aside because it is not good enough to carry it.** The bar broke colder and sooner than
the part is asked to last. As evidence for the part it has two gaps, and it proves that the part breaks -/
theorem setting_aside_is_wrong : ∃ (part test : Condition) (stress demand : Rat), ¬ part.le test ∧ stress < demand
    ∧ ∀ takes, Falls takes → takes test ≤ stress → takes part < demand := by
  refine ⟨⟨40, 100, 2⟩, ⟨23, 10, 2⟩, 3, 6, ?_, by decide, ?_⟩
  · intro h; exact absurd h.1 (by decide)
  · intro takes f broke
    have := broke_when_milder takes f ⟨40, 100, 2⟩ ⟨23, 10, 2⟩ 3 ⟨by decide, by decide, by decide⟩ broke
    grind

/-- Two tests can contradict every such plastic: one held more under harsher conditions than broke the other. Then the lower one
counts, as no plastic of this kind explains both -/
theorem contradiction (takes : Condition → Rat) (f : Falls takes) (mild harsh : Condition) (broke held : Rat) (h : mild.le harsh)
    (a : takes mild ≤ broke) (b : held ≤ takes harsh) : held ≤ broke := by have := f _ _ h; grind

end Strength
