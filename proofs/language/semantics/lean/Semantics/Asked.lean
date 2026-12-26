/-!
From the fits and requirements of `design(..)` to the files

`Design::new`, `Design::report`, `Report::open`, `Design::verify` and the command, as far as they decide which answers there are and which of
them count. The model shows the answers before gathering, with fit answers grouped after the other checks. Layout and sided-fit answers can
be included in `others`. What an answer says is up to the checks, which have proofs of their own, so `meets` and `fits` are any functions here
-/

namespace Asked

structure Answer where
  id : String
  /-- True for Holds and Skipped, the two verdicts that do not need an exception -/
  closed : Bool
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
  answers.filter fun a => !a.closed && !exceptions.contains a.id

/-- What comes of a design, as `Judged` -/
inductive Judged | stopped | refused | misnamed | verified
deriving DecidableEq, Repr

/-- `Design::verify` with `Exceptions::Named`, and `Session::build`, `judge` and `main_build` around it. A command that writes files goes this way alone.
`Exceptions::IfThere` is for sizes at the ends of their ranges, which are looked at and never written. A budget that ends is found again by the run around the checks, which gives nothing of what they said -/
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

/-- When the checks finish, each fit has an answer, and both of its parts are in the design -/
theorem each_fit_is_answered {meets fit l unknown} {d : Design Part Fit Need} (h : known name ends about d) :
    ∀ f ∈ d.fits, (∃ p ∈ d.parts, name p = (ends f).1) ∧ (∃ q ∈ d.parts, name q = (ends f).2)
      ∧ fit f ∈ report name about meets fit (some l) unknown d := by
  intro f hf
  simp only [known, Bool.and_eq_true, List.all_eq_true, List.any_eq_true, beq_iff_eq] at h
  obtain ⟨⟨p, hp, hnp⟩, ⟨q, hq, hnq⟩⟩ := h.1 f hf
  refine ⟨⟨p, hp, hnp⟩, ⟨q, hq, hnq⟩, ?_⟩
  exact List.mem_append.mpr (.inl (List.mem_append.mpr (.inr (List.mem_map.mpr ⟨f, hf, rfl⟩))))

/-- When the checks finish, the fit answers sit in order behind the checks' own answers, one for each fit -/
theorem as_many_answers_as_fits {meets fit l unknown} {d : Design Part Fit Need} :
    ∃ after, report name about meets fit (some l) unknown d = l ++ d.fits.map fit ++ after
      ∧ (d.fits.map fit).length = d.fits.length :=
  ⟨_, rfl, by simp⟩

/-- Files are there only if each requirement and each fit of the design holds or was explicitly skipped, or the caller named its answer, and only if the checks came to
their end -/
theorem written_means_answered {meets fit others unknown over exceptions} {d : Design Part Fit Need} (h : known name ends about d)
    (hover : others = none → over = true)
    (hw : writes (judged over (report name about meets fit others unknown d) exceptions)) :
    over = false
    ∧ (∀ r ∈ d.needs, ∃ p ∈ d.parts, name p = about r ∧ ((meets p r).closed ∨ (meets p r).id ∈ exceptions))
    ∧ (∀ f ∈ d.fits, (fit f).closed ∨ (fit f).id ∈ exceptions)
    ∧ (∀ l, others = some l → ∀ a ∈ l, a.closed ∨ a.id ∈ exceptions)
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
    have good : ∀ a ∈ report name about meets fit others unknown d, a.closed ∨ a.id ∈ exceptions := by
      intro a ha
      simp only [List.isEmpty_iff, opened, List.filter_eq_nil_iff, Bool.and_eq_true, Bool.not_eq_true', List.contains_eq_mem,
        decide_eq_false_iff_not, not_and, Decidable.not_not] at hopen
      by_cases hh : a.closed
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
two requirements of a kind about one part in this example, before checking names or gathering -/
example : writes (judged false [⟨"volume:lid", true⟩, ⟨"volume:lid", false⟩] ["volume:lid"]) = true := by decide

/-- A design whose only exception is about nothing is not written, also if all of it holds -/
example : writes (judged false [⟨"volume:lid", true⟩] ["volume:box"]) = false := by decide

/-!
What the names have to be for `--except`: no two answers of one report share one. `Answers::gather` makes the names unique before `Report::open` looks at them, as modeled below
-/

/-- Whether each answer has a name of its own -/
def Unique (answers : List Answer) : Prop := (answers.map Answer.id).Nodup

theorem Unique.same {answers : List Answer} (h : Unique answers) : ∀ a ∈ answers, ∀ b ∈ answers, a.id = b.id → a = b := by
  induction answers with
  | nil => simp
  | cons c rest ih =>
    simp only [Unique, List.map_cons, List.nodup_cons, List.mem_map, not_exists, not_and] at h
    intro a ha b hb hid
    rcases List.mem_cons.mp ha with ha1 | ha1 <;> rcases List.mem_cons.mp hb with hb1 | hb1
    · exact ha1.trans hb1.symm
    · exact absurd (ha1 ▸ hid).symm (h.1 b hb1)
    · exact absurd (hb1 ▸ hid) (h.1 a ha1)
    · exact ih h.2 a ha1 b hb1 hid

/-- An exception that the command takes is about exactly one answer -/
theorem one_exception_one_answer {over answers exceptions} (h : Unique answers) (hw : writes (judged over answers exceptions)) :
    ∀ e ∈ exceptions, ∃ a ∈ answers, a.id = e ∧ ∀ b ∈ answers, b.id = e → b = a := by
  intro e he
  simp only [writes, judged] at hw
  split at hw
  · simp at hw
  split at hw
  · simp at hw
  rename_i hm
  simp only [List.any_eq_true, Bool.not_eq_true', List.contains_eq_mem, decide_eq_false_iff_not, not_exists, not_and,
    Decidable.not_not] at hm
  obtain ⟨a, ha, hid⟩ := List.mem_map.mp (hm e he)
  exact ⟨a, ha, hid, fun b hb hb2 => h.same b hb a ha (hb2.trans hid.symm)⟩

/-- One more exception lets one more answer through at most -/
theorem opens_one {answers : List Answer} (h : Unique answers) (exceptions : List String) (e : String) :
    (opened answers exceptions).length ≤ (opened answers (e :: exceptions)).length + 1 := by
  induction answers with
  | nil => simp [opened]
  | cons a rest ih =>
    simp only [Unique, List.map_cons, List.nodup_cons, List.mem_map, not_exists, not_and] at h
    by_cases ha : a.id = e
    · -- none of the others has this name, so the exception changes nothing for them
      have same : opened rest (e :: exceptions) = opened rest exceptions := by
        refine List.filter_congr fun b hb => ?_
        have : b.id ≠ e := fun hb2 => h.1 b hb (hb2.trans ha.symm)
        simp [this]
      simp only [opened, List.filter_cons] at same ⊢
      rw [same]
      split <;> split <;> (try simp only [List.length_cons]) <;> omega
    · have ih := ih h.2
      simp only [opened, List.filter_cons, List.contains_cons, beq_eq_false_iff_ne.mpr ha, Bool.false_or] at ih ⊢
      split <;> (try simp only [List.length_cons]) <;> omega

/-- Files are there only if somebody named as many exceptions as there are answers that are open -/
theorem written_means_each_is_named {over answers exceptions} (h : Unique answers) (hw : writes (judged over answers exceptions)) :
    (answers.filter fun a => !a.closed).length ≤ exceptions.length := by
  have all : ∀ exceptions, (answers.filter fun a => !a.closed).length ≤ (opened answers exceptions).length + exceptions.length := by
    intro exceptions
    induction exceptions with
    | nil => simp [opened]
    | cons e rest ih => have := opens_one h rest e; simp only [List.length_cons]; omega
  have := all exceptions
  simp only [writes, judged] at hw
  split at hw
  · simp at hw
  split at hw
  · simp at hw
  split at hw
  · rename_i hopen
    simp only [List.isEmpty_iff] at hopen
    simpa [hopen] using this
  · simp at hw

/-- With two answers of one name this is false: one exception, and two that do not hold -/
example : ((([⟨"volume:lid", false⟩, ⟨"volume:lid", false⟩] : List Answer).filter fun a => !a.closed).length ≤ ["volume:lid"].length) = False
    ∧ writes (judged false [⟨"volume:lid", false⟩, ⟨"volume:lid", false⟩] ["volume:lid"]) = true := by decide

/-!
How the checks can come to one name for each answer: all that several bodies or places say about one question goes into one answer, which
is closed only if all of them are. This models the IDs and verdicts of `Answers::gather`, without the order or text of its answers
-/

/-- Each name once -/
def names : List Answer → List String
  | [] => []
  | a :: rest => if a.id ∈ names rest then names rest else a.id :: names rest

/-- One answer for each name, with the worst of what is said under it -/
def gathered (answers : List Answer) : List Answer :=
  (names answers).map fun id => ⟨id, answers.all fun a => a.id != id || a.closed⟩

theorem mem_names {answers : List Answer} {id : String} : id ∈ names answers ↔ ∃ a ∈ answers, a.id = id := by
  induction answers with
  | nil => simp [names]
  | cons a rest ih =>
    simp only [names, List.mem_cons, exists_eq_or_imp]
    split
    · rename_i h
      exact ⟨fun hid => .inr (ih.mp hid), fun hid => hid.elim (fun e => e ▸ h) ih.mpr⟩
    · rw [List.mem_cons, ih, eq_comm]

theorem names_once (answers : List Answer) : (names answers).Nodup := by
  induction answers with
  | nil => simp [names]
  | cons a rest ih =>
    simp only [names]
    split
    · exact ih
    · rename_i h; exact List.nodup_cons.mpr ⟨h, ih⟩

theorem gathered_unique (answers : List Answer) : Unique (gathered answers) := by
  have : (gathered answers).map Answer.id = names answers := by simp [gathered, Function.comp_def]
  rw [Unique, this]; exact names_once answers

/-- To gather the answers opens no way to the files and closes none, with any exceptions -/
theorem gathered_judges_the_same (over : Bool) (answers : List Answer) (exceptions : List String) :
    judged over (gathered answers) exceptions = judged over answers exceptions := by
  have ids : ∀ e, ((gathered answers).map Answer.id).contains e = (answers.map Answer.id).contains e := by
    intro e
    rw [Bool.eq_iff_iff]
    simp only [List.contains_eq_mem, decide_eq_true_eq]
    have : (gathered answers).map Answer.id = names answers := by simp [gathered, Function.comp_def]
    rw [this, mem_names, List.mem_map]
  have open_ : (opened (gathered answers) exceptions).isEmpty = (opened answers exceptions).isEmpty := by
    rw [Bool.eq_iff_iff]
    simp only [List.isEmpty_iff, opened, List.filter_eq_nil_iff]
    constructor
    · intro h a ha
      have := h ⟨a.id, answers.all fun b => b.id != a.id || b.closed⟩ (List.mem_map.mpr ⟨a.id, mem_names.mpr ⟨a, ha, rfl⟩, rfl⟩)
      intro hb
      refine this ?_
      simp only [Bool.and_eq_true, Bool.not_eq_true'] at hb ⊢
      refine ⟨?_, hb.2⟩
      rw [List.all_eq_false]
      exact ⟨a, ha, by simp [hb.1]⟩
    · intro h b hb
      obtain ⟨id, _, rfl⟩ := List.mem_map.mp hb
      intro hc
      simp only [Bool.and_eq_true, Bool.not_eq_true', List.all_eq_false] at hc
      obtain ⟨⟨a, ha, hn⟩, hx⟩ := hc
      simp only [Bool.or_eq_true, bne_iff_ne, ne_eq, not_or, Decidable.not_not] at hn
      refine h a ha ?_
      simp only [Bool.and_eq_true, Bool.not_eq_true']
      exact ⟨by simpa using hn.2, by rw [hn.1]; exact hx⟩
  simp only [judged, ids, open_]

end Asked
