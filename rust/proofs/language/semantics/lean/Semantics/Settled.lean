import Semantics.Asked

/-!
The rule that nothing is lost between a call that makes a requirement and the files

A run keeps a list of all requirements that it makes. At its end, each one about a part of the design has to be in the design, or the model
gave it up under a name that begins with `_`. Fits follow the same rule with two parts. The code has no such rule yet, so this says what it
has to be and what follows from it. It is no claim about the code
-/

namespace Asked

/-- What a run leaves behind, beside its design -/
structure Run (Part Fit Need : Type) where
  design : Design Part Fit Need
  madeNeeds : List Need
  madeFits : List Fit
  /-- What the model gave up by name -/
  leftNeeds : List Need
  leftFits : List Fit

section
variable {Part Fit Need : Type} [DecidableEq Fit] [DecidableEq Need]
variable (name : Part → String) (ends : Fit → String × String) (about : Need → String)

def isPart (d : Design Part Fit Need) (n : String) : Bool := d.parts.any fun p => name p == n

/-- The rule at the end of a run -/
def settled (r : Run Part Fit Need) : Bool :=
  (r.madeNeeds.all fun own => !isPart name r.design (about own) || r.design.needs.contains own || r.leftNeeds.contains own)
  && r.madeFits.all fun own =>
    !(isPart name r.design (ends own).1 && isPart name r.design (ends own).2) || r.design.fits.contains own || r.leftFits.contains own

variable {name ends about}

/-- When files are written after a settled run, each requirement that the run made about a part of the design holds, or the caller named its
answer, or the model gave it up by name. The same is so for each fit between two parts of the design -/
theorem made_means_answered {meets fit others unknown over exceptions} {r : Run Part Fit Need} (hs : settled name ends about r)
    (h : known name ends about r.design) (hover : others = none → over = true)
    (hw : writes (judged over (report name about meets fit others unknown r.design) exceptions)) :
    (∀ own ∈ r.madeNeeds, isPart name r.design (about own) → own ∈ r.leftNeeds
      ∨ ∃ p ∈ r.design.parts, name p = about own ∧ ((meets p own).holds ∨ (meets p own).id ∈ exceptions))
    ∧ (∀ own ∈ r.madeFits, isPart name r.design (ends own).1 → isPart name r.design (ends own).2 → own ∈ r.leftFits
      ∨ ((fit own).holds ∨ (fit own).id ∈ exceptions)) := by
  obtain ⟨_, needs, fits, _⟩ := written_means_answered h hover hw
  simp only [settled, Bool.and_eq_true, List.all_eq_true, Bool.or_eq_true, Bool.not_eq_true', List.contains_eq_mem, decide_eq_true_eq] at hs
  constructor
  · intro own hown hp
    rcases hs.1 own hown with (hn | hin) | hleft
    · simp [hp] at hn
    · exact .inr (needs own hin)
    · exact .inl hleft
  · intro own hown h1 h2
    rcases hs.2 own hown with (hn | hin) | hleft
    · simp [h1, h2] at hn
    · exact .inr (fits own hin)
    · exact .inl hleft

end

/-- Without the rule files are written though a requirement of the run is nowhere. This is what the code does today -/
example : let r : Run String (String × String) (String × Nat) := ⟨⟨["lid"], [], []⟩, [("lid", 1)], [], [], []⟩
    settled id id (·.1) r = false
    ∧ writes (judged false (report id (·.1) (fun _ own => ⟨own.1, false⟩) (fun _ => ⟨"", true⟩) (some []) ⟨"", false⟩ r.design) []) = true := by
  decide

/-- Whole requirements have to be compared. By part and kind alone, a strict limit that got lost would pass for the loose one that is there -/
example : let r : Run String (String × String) (String × Nat) := ⟨⟨["lid"], [], [("lid", 900)]⟩, [("lid", 900), ("lid", 1)], [], [], []⟩
    settled id id (·.1) r = false := by
  decide

end Asked
