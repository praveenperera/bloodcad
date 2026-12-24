/-!
From the fits and requirements of `design(..)` to the files

`Design::new`, `Design::report`, `Report::open`, `Design::verify` and the command, as far as they decide which answers there are and which of
them count. What an answer says is up to the checks, which have proofs of their own, so `meets` and `fits` are any functions here
-/

namespace Asked

structure Answer where
  id : String
  holds : Bool
deriving DecidableEq, Repr

/-- What the design asks for, with a way to look at each of it -/
structure Design (Part Fit Need : Type) where
  parts : List Part
  fits : List Fit
  needs : List Need

section
variable {Part Fit Need : Type} (name : Part → String) (ends : Fit → String × String) (about : Need → String)

/-- What `Design::new` refuses: a fit or a requirement about a part that is not there -/
def known (d : Design Part Fit Need) : Bool :=
  let there (n : String) := d.parts.any fun p => name p == n
  d.fits.all (fun f => there (ends f).1 && there (ends f).2) && d.needs.all fun r => there (about r)

/-- `Design::report`. The checks find `others` by themselves, and `none` stands for a budget that ended before they were done -/
def report (meets : Part → Need → Answer) (fit : Fit → Answer) (others : Option (List Answer)) (unknown : Answer) (d : Design Part Fit Need) :
    List Answer :=
  (match others with
    | some others => others ++ d.fits.map fit
    | none => [unknown])
  ++ d.needs.flatMap fun r => ((d.parts.find? fun p => name p == about r).map fun p => meets p r).toList

/-- `Report::open` -/
def opened (answers : List Answer) (exceptions : List String) : List Answer :=
  answers.filter fun a => !a.holds && !exceptions.contains a.id

/-- What comes of a design, as `Judged` -/
inductive Judged | stopped | refused | misnamed | verified
deriving DecidableEq, Repr

/-- `Session::main_build`. A budget that ends is found again by the run around the checks, which gives nothing of what they said -/
def judged (over : Bool) (answers : List Answer) (exceptions : List String) : Judged :=
  if over then .stopped
  else if exceptions.any fun e => !(answers.map Answer.id).contains e then .misnamed
  else if (opened answers exceptions).isEmpty then .verified else .refused

/-- Whether the command writes files, which it does for `Judged::Verified` alone -/
def writes (j : Judged) : Bool := j == .verified

variable {name ends about}

/-- Each requirement has an answer, which is about its own part and its own limit -/
theorem each_need_is_answered {meets fit others unknown} {d : Design Part Fit Need} (h : known name ends about d) :
    ∀ r ∈ d.needs, ∃ p ∈ d.parts, name p = about r ∧ meets p r ∈ report name about meets fit others unknown d := by
  intro r hr
  simp only [known, Bool.and_eq_true, List.all_eq_true, List.any_eq_true, beq_iff_eq] at h
  obtain ⟨p0, hp0, hn0⟩ := h.2 r hr
  have hs : (d.parts.find? fun p => name p == about r).isSome := by
    rw [List.find?_isSome]; exact ⟨p0, hp0, by simp [hn0]⟩
  obtain ⟨p, hp⟩ := Option.isSome_iff_exists.mp hs
  refine ⟨p, List.mem_of_find?_eq_some hp, by simpa using List.find?_some hp, ?_⟩
  refine List.mem_append.mpr (.inr (List.mem_flatMap.mpr ⟨r, hr, ?_⟩))
  simp [hp]

/-- The answers behind all others are one for each requirement, in their order, so none is there twice or in the place of another -/
theorem as_many_answers_as_needs {meets fit others unknown} {d : Design Part Fit Need} (h : known name ends about d) :
    ∃ rest, report name about meets fit others unknown d = rest ++ d.needs.flatMap (fun r =>
      ((d.parts.find? fun p => name p == about r).map fun p => meets p r).toList) ∧
    (d.needs.flatMap (fun r => ((d.parts.find? fun p => name p == about r).map fun p => meets p r).toList)).length = d.needs.length := by
  refine ⟨_, rfl, ?_⟩
  simp only [known, Bool.and_eq_true, List.all_eq_true, List.any_eq_true, beq_iff_eq] at h
  have h := h.2
  generalize d.needs = needs at h ⊢
  induction needs with
  | nil => rfl
  | cons r needs ih =>
    obtain ⟨p0, hp0, hn0⟩ := h r (by simp)
    have hs : (d.parts.find? fun p => name p == about r).isSome := by
      rw [List.find?_isSome]; exact ⟨p0, hp0, by simp [hn0]⟩
    obtain ⟨p, hp⟩ := Option.isSome_iff_exists.mp hs
    simp only [List.flatMap_cons, hp, Option.map_some, Option.toList_some, List.length_append, List.length_cons, List.length_nil]
    rw [ih fun r hr => h r (by simp [hr])]
    omega

/-- Files are there only if each requirement and each fit of the design holds, or the caller named its answer, and only if the checks came to
their end -/
theorem written_means_answered {meets fit others unknown over exceptions} {d : Design Part Fit Need} (h : known name ends about d)
    (hover : others = none → over = true)
    (hw : writes (judged over (report name about meets fit others unknown d) exceptions)) :
    over = false
    ∧ (∀ r ∈ d.needs, ∃ p ∈ d.parts, name p = about r ∧ ((meets p r).holds ∨ (meets p r).id ∈ exceptions))
    ∧ (∀ f ∈ d.fits, (fit f).holds ∨ (fit f).id ∈ exceptions)
    ∧ (∀ l, others = some l → ∀ a ∈ l, a.holds ∨ a.id ∈ exceptions)
    ∧ ∀ e ∈ exceptions, ∃ a ∈ report name about meets fit others unknown d, a.id = e := by
  simp only [writes, judged] at hw
  split at hw
  · simp at hw
  rename_i ho
  split at hw
  · simp at hw
  rename_i hm
  split at hw
  · rename_i hopen
    have good : ∀ a ∈ report name about meets fit others unknown d, a.holds ∨ a.id ∈ exceptions := by
      intro a ha
      simp only [List.isEmpty_iff, opened, List.filter_eq_nil_iff, Bool.and_eq_true, Bool.not_eq_true', List.contains_eq_mem,
        decide_eq_false_iff_not, not_and, Decidable.not_not] at hopen
      by_cases hh : a.holds
      · exact .inl hh
      · exact .inr (hopen a ha (by simpa using hh))
    have hdone : over = false := by simpa using ho
    refine ⟨hdone, ?_, ?_, ?_, ?_⟩
    · intro r hr
      obtain ⟨p, hp, hn, hin⟩ := each_need_is_answered (meets := meets) (fit := fit) (others := others) (unknown := unknown) h r hr
      exact ⟨p, hp, hn, good _ hin⟩
    · intro f hf
      cases others with
      | none => simp [hover rfl] at hdone
      | some l => exact good _ (List.mem_append.mpr (.inl (List.mem_append.mpr (.inr (List.mem_map.mpr ⟨f, hf, rfl⟩)))))
    · rintro l rfl a ha
      exact good _ (List.mem_append.mpr (.inl (List.mem_append.mpr (.inl ha))))
    · intro e he
      simp only [List.any_eq_true, Bool.not_eq_true', List.contains_eq_mem, decide_eq_false_iff_not, not_exists, not_and,
        Decidable.not_not] at hm
      obtain ⟨a, ha, hid⟩ := List.mem_map.mp (hm e he)
      exact ⟨a, ha, hid⟩
  · simp at hw

end

/-- Two answers of one name go together: an exception for one of them lets a design through whose other one fails. The checks give one name to
two requirements of a kind about one part, so this happens -/
example : writes (judged false [⟨"volume:lid", true⟩, ⟨"volume:lid", false⟩] ["volume:lid"]) = true := by decide

/-- A design whose only exception is about nothing is not written, also if all of it holds -/
example : writes (judged false [⟨"volume:lid", true⟩] ["volume:box"]) = false := by decide

end Asked
