import Semantics.Asked

/-!
The rule that nothing is lost between a call that makes a requirement and the files

A run keeps a list of all fits and requirements that it makes, each with the parts that it is about. At its end, each one whose parts are
all in the design has to be in the design, or the model gave it up under a name that begins with `_`. This is `Asks::lost`

There a part is its name and its solids, as a search for a size makes many parts of one name. For one that was made before its part got
another solid, the design needs only one of the same call, with other numbers or not: `volume_at_most` is another call than `volume_at_least`,
and the part names are ordered for `rests_on`, `slide_clearance`, `turn_clearance`, assembly orders and tolerance stacks. The call keys for these include the roles of
the parts. The key for a tolerance stack also includes its name. One about a part whose name the design does not have may stay behind. The examples at the end say what else the rule lets through
-/

namespace Asked

/-- A fit or a requirement that a run made, as `Made` -/
structure Made (Ask Key : Type) where
  ask : Ask
  /-- The parts that it was made with -/
  parts : List Key
  /-- Whether a name with `_` took it -/
  left : Bool

/-- What a run leaves behind, beside its design -/
structure Run (Part Fit Need Key : Type) where
  design : Design Part Fit Need
  needs : List (Made Need Key)
  fits : List (Made Fit Key)

/-- Whether one did not get lost, for a design that asks for `asked`. One about the very parts of the design has to be in there itself -/
def reached {Ask Key : Type} [DecidableEq Ask] (asked : List Ask) (call : Ask → String) (isSame isNamed : Bool) (own : Made Ask Key) : Bool :=
  own.left || asked.contains own.ask || (!isSame && (!isNamed || asked.any fun a => call a == call own.ask))

/-- What did not get lost is given up, or the design asks for one of the same call, which is the very same one for the very same parts -/
theorem reached_means {Ask Key : Type} [DecidableEq Ask] {asked : List Ask} {call : Ask → String} {isSame isNamed : Bool} {own : Made Ask Key}
    (h : reached asked call isSame isNamed own) (hn : isNamed = true) :
    own.left = true ∨ ∃ a ∈ asked, call a = call own.ask ∧ (isSame = true → a = own.ask) := by
  subst hn
  simp only [reached, Bool.or_eq_true, Bool.and_eq_true, Bool.not_eq_true', Bool.not_true, Bool.false_eq_true, false_or,
    List.contains_eq_mem, decide_eq_true_eq, List.any_eq_true, beq_iff_eq] at h
  rcases h with (hl | hin) | ⟨hs, a, ha, he⟩
  · exact .inl hl
  · exact .inr ⟨_, hin, rfl, fun _ => rfl⟩
  · exact .inr ⟨a, ha, he, fun ht => by simp [hs] at ht⟩

section
variable {Part Fit Need Key : Type} [DecidableEq Fit] [DecidableEq Need] [DecidableEq Key]
variable (key : Part → Key) (called : Key → String) (needCall : Need → String) (fitCall : Fit → String)

/-- Whether the design has all of these parts -/
def hasAll (d : Design Part Fit Need) (parts : List Key) : Bool := parts.all fun k => d.parts.any fun p => key p == k

/-- Whether it has parts with all of these names -/
def hasNames (d : Design Part Fit Need) (parts : List Key) : Bool := parts.all fun k => d.parts.any fun p => called (key p) == called k

/-- The rule at the end of a run -/
def settled (r : Run Part Fit Need Key) : Bool :=
  (r.needs.all fun own => reached r.design.needs needCall (hasAll key r.design own.parts) (hasNames key called r.design own.parts) own)
  && r.fits.all fun own => reached r.design.fits fitCall (hasAll key r.design own.parts) (hasNames key called r.design own.parts) own

omit [DecidableEq Fit] [DecidableEq Need] in
/-- A design that has a part has one with its name, so the second half of the rule asks for no less than the first -/
theorem hasNames_of_hasAll {d : Design Part Fit Need} {parts : List Key} (h : hasAll key d parts) : hasNames key called d parts := by
  simp only [hasAll, hasNames, List.all_eq_true, List.any_eq_true, beq_iff_eq] at h ⊢
  intro k hk
  obtain ⟨p, hp, he⟩ := h k hk
  exact ⟨p, hp, by rw [he]⟩

variable {key called needCall fitCall} {name : Part → String} {ends : Fit → String × String} {about : Need → String}

/-- When files are written after a settled run, then for each requirement that the run made about parts whose names the design has, the model
gave it up by name, or one of the same call holds, or the caller named its answer. It is the very same one if the design has the very same
parts. The same is so for each fit -/
theorem made_means_answered {meets fit others unknown over exceptions} {r : Run Part Fit Need Key} (hs : settled key called needCall fitCall r)
    (h : known name ends about r.design) (hover : others = none → over = true)
    (hw : writes (judged over (report name about meets fit others unknown r.design) exceptions)) :
    (∀ own ∈ r.needs, hasNames key called r.design own.parts → own.left = true
      ∨ ∃ a ∈ r.design.needs, needCall a = needCall own.ask ∧ (hasAll key r.design own.parts = true → a = own.ask)
        ∧ ∃ p ∈ r.design.parts, name p = about a ∧ ((meets p a).closed ∨ (meets p a).id ∈ exceptions))
    ∧ (∀ own ∈ r.fits, hasNames key called r.design own.parts → own.left = true
      ∨ ∃ a ∈ r.design.fits, fitCall a = fitCall own.ask ∧ (hasAll key r.design own.parts = true → a = own.ask)
        ∧ ((fit a).closed ∨ (fit a).id ∈ exceptions)) := by
  obtain ⟨_, needs, fits, _⟩ := written_means_answered h hover hw
  simp only [settled, Bool.and_eq_true, List.all_eq_true] at hs
  constructor
  · intro own hown hp
    rcases reached_means (hs.1 own hown) hp with hl | ⟨a, ha, hid, hsame⟩
    · exact .inl hl
    · exact .inr ⟨a, ha, hid, hsame, needs a ha⟩
  · intro own hown hp
    rcases reached_means (hs.2 own hown) hp with hl | ⟨a, ha, hid, hsame⟩
    · exact .inl hl
    · exact .inr ⟨a, ha, hid, hsame, fits a ha⟩

end

/-! ## Who gives a requirement up -/

/-- How a place of the text passes over a value -/
inductive Pass
  /-- `_` by itself, as in `for (own, _) in all` -/
  | bare
  /-- A name such as `_limit` -/
  | named

/-- What a run does with requirements, in its order -/
inductive Step (Ask Key : Type)
  | make (ask : Ask) (parts : List Key)
  /-- A place of the text passes over the one with this number -/
  | pass (number : Nat) (how : Pass)
  /-- A call that began when `since` entries existed failed and forgot what it made (`Asks::keep_first`) -/
  | forget (since : Nat)

/-- Whether this place gives up what it passes over. With `old`, a bare `_` does so too -/
def Pass.givesUp (old : Bool) : Pass → Bool
  | .bare => old
  | .named => true

/-- What the run knows of each one after these steps -/
def after (old : Bool) : List (Step Ask Key) → List (Made Ask Key) → List (Made Ask Key)
  | [], known => known
  | .make ask parts :: rest, known => after old rest (known ++ [⟨ask, parts, false⟩])
  | .pass number how :: rest, known => after old rest (known.modify number fun own => { own with left := own.left || how.givesUp old })
  | .forget since :: rest, known => after old rest (known.take since)

/-- A failing call forgets what it made and keeps every entry from before it began -/
theorem forget_keeps_before {old : Bool} {known : List (Made Ask Key)} {since k : Nat} :
    (after old [.forget since] known)[k]? = if k < since then known[k]? else none := by
  simp [after, List.getElem?_take]

/-- With the new rule only a written name gives one up -/
theorem left_means_named {steps : List (Step Ask Key)} : ∀ {known : List (Made Ask Key)} {k : Nat} {own : Made Ask Key},
    (after false steps known)[k]? = some own → own.left = true →
      (∃ was, known[k]? = some was ∧ was.left = true) ∨ .pass k .named ∈ steps := by
  induction steps with
  | nil => exact fun h hl => .inl ⟨_, h, hl⟩
  | cons step rest ih =>
    intro known k own h hl
    cases step with
    | make ask parts =>
      rcases ih h hl with ⟨was, hw, hwl⟩ | hin
      · rw [List.getElem?_append] at hw
        split at hw
        · exact .inl ⟨was, hw, hwl⟩
        · rw [List.getElem?_singleton] at hw
          split at hw <;> simp at hw
          subst hw; simp at hwl
      · exact .inr (List.mem_cons_of_mem _ hin)
    | pass number how =>
      rcases ih h hl with ⟨was, hw, hwl⟩ | hin
      · rw [List.getElem?_modify] at hw
        cases hs : known[k]? with
        | none => simp [hs] at hw
        | some old =>
          rw [hs] at hw
          simp only [Option.map_eq_map, Option.map_some, Option.some.injEq] at hw
          subst hw
          split at hwl
          · rename_i he
            cases how with
            | bare => exact .inl ⟨old, rfl, by simpa [Pass.givesUp] using hwl⟩
            | named => exact .inr (by simp [he])
          · exact .inl ⟨old, rfl, hwl⟩
      · exact .inr (List.mem_cons_of_mem _ hin)
    | forget since =>
      rcases ih h hl with ⟨was, hw, hwl⟩ | hin
      · rw [List.getElem?_take] at hw
        split at hw
        · exact .inl ⟨was, hw, hwl⟩
        · simp at hw
      · exact .inr (List.mem_cons_of_mem _ hin)

/-- With the new rule, when files are written after a settled run, then for each requirement that the run made about parts whose names the
design has, one of the same call holds, or the caller named its answer, or the text has a name for it that begins with `_` -/
theorem made_means_answered_or_named [DecidableEq Fit] [DecidableEq Need] [DecidableEq Key] {key : Part → Key} {called : Key → String}
    {needCall : Need → String} {fitCall : Fit → String} {name : Part → String}
    {ends : Fit → String × String} {about : Need → String} {meets fit others unknown over exceptions}
    {design : Design Part Fit Need} {steps : List (Step Need Key)} {fits : List (Made Fit Key)}
    (hs : settled key called needCall fitCall ⟨design, after false steps [], fits⟩)
    (h : known name ends about design) (hover : others = none → over = true)
    (hw : writes (judged over (report name about meets fit others unknown design) exceptions)) :
    ∀ k own, (after false steps [])[k]? = some own → hasNames key called design own.parts → .pass k .named ∈ steps
      ∨ ∃ a ∈ design.needs, needCall a = needCall own.ask ∧ (hasAll key design own.parts = true → a = own.ask)
        ∧ ∃ p ∈ design.parts, name p = about a ∧ ((meets p a).closed ∨ (meets p a).id ∈ exceptions) := by
  intro k own hk hp
  rcases (made_means_answered hs h hover hw).1 own (List.mem_of_getElem? hk) hp with hl | hin
  · rcases left_means_named hk hl with ⟨was, hw, _⟩ | hin
    · simp at hw
    · exact .inl hin
  · exact .inr hin

/-- A part as its name and its solid, and a limit for one as its name and a volume -/
abbrev Example := Run (String × Nat) (String × String) (String × Nat) (String × Nat)

/-- Whether files are written for it. All that the design asks for holds -/
def Example.writes (r : Example) : Bool :=
  Asked.writes (judged false (report (·.1) (·.1) (fun _ own => ⟨own.1, true⟩) (fun _ => ⟨"", true⟩) (some []) ⟨"", false⟩ r.design) [])

/-- The rule for such a run, whose requirements are all of one kind -/
def Example.settled (r : Example) : Bool := Asked.settled id (·.1) (·.1) (·.1) r

/-- A requirement that is nowhere ends the run -/
example : Example.settled (⟨⟨[("lid", 1)], [], []⟩, [⟨("lid", 100), [("lid", 1)], false⟩], []⟩ : Example) = false := by decide

/-- Whole requirements are compared. By part and kind alone, a strict limit that got lost would pass for the loose one that is there -/
example : Example.settled (⟨⟨[("lid", 1)], [], [("lid", 900)]⟩,
    [⟨("lid", 900), [("lid", 1)], false⟩, ⟨("lid", 100), [("lid", 1)], false⟩], []⟩ : Example) = false := by decide

/-- One that was made before the part got another solid ends the run too -/
example : Example.settled (⟨⟨[("lid", 2)], [], []⟩, [⟨("lid", 100), [("lid", 1)], false⟩], []⟩ : Example) = false := by decide

/-- A search asks the same of each size that it tries, and the design has it for one of them. Then a limit with another number passes, also
a strict one for a loose one, as another number is no other call -/
example : let r : Example := ⟨⟨[("lid", 2)], [], [("lid", 900)]⟩, [⟨("lid", 100), [("lid", 1)], false⟩, ⟨("lid", 900), [("lid", 2)], false⟩], []⟩
    Example.settled r = true ∧ r.writes = true := by decide

/-- One about a part that the design has under no name stays behind, and files are written -/
example : let r : Example := ⟨⟨[("lid", 1)], [], []⟩, [⟨("tray", 100), [("tray", 1)], false⟩], []⟩
    Example.settled r = true ∧ r.writes = true := by decide

/-- `for (own, _) in all { own }` hands on the parts of two lids, and the design gets the requirement of the second one only -/
def twoLids (old : Bool) : Example :=
  ⟨⟨[("lid-1", 1), ("lid-2", 2)], [], [("lid-2", 600)]⟩,
    after old [.make ("lid-1", 300) [("lid-1", 1)], .make ("lid-2", 600) [("lid-2", 2)], .pass 0 .bare, .pass 1 .bare] [], []⟩

/-- **A counterexample of the old rule**: files are written, and nobody hears that the requirement of the first lid is gone -/
example : Example.settled (twoLids true) = true ∧ (twoLids true).writes = true := by decide
/-- The new rule ends that run -/
example : Example.settled (twoLids false) = false := by decide
/-- With the new rule, all parts may still be read in one loop and all requirements in another -/
example : let r := twoLids false
    Example.settled { r with design := { r.design with needs := [("lid-1", 300), ("lid-2", 600)] } } = true := by decide
/-- With a name such as `_limit`, one may stay behind. That is what the name says -/
example : let r : Example := ⟨⟨[("lid", 1)], [], []⟩, after false [.make ("lid", 100) [("lid", 1)], .pass 0 .named] [], []⟩
    Example.settled r = true ∧ r.writes = true := by decide

/-- Without forgetting, a failed first try that asked something of a lid would end the run even though the second try asks for it -/
example : Example.settled (⟨⟨[("lid", 1)], [], [("lid", 600)]⟩,
    after false [.make ("lid", 450) [("lid", 1)], .make ("lid", 600) [("lid", 1)]] [], []⟩ : Example) = false := by decide
/-- When the failed try forgets what it made (`keep_first`), the second try's design is settled and files are written -/
example : let r : Example := ⟨⟨[("lid", 1)], [], [("lid", 600)]⟩,
    after false [.make ("lid", 450) [("lid", 1)], .forget 0, .make ("lid", 600) [("lid", 1)]] [], []⟩
    Example.settled r = true ∧ r.writes = true := by decide
/-- A failing call still cannot forget a requirement made by its caller before the call began -/
example : Example.settled (⟨⟨[("lid", 1)], [], [("lid", 600)]⟩,
    after false [.make ("lid", 450) [("lid", 1)], .make ("lid", 500) [("lid", 1)], .forget 1, .make ("lid", 600) [("lid", 1)]] [], []⟩ : Example)
    = false := by decide

end Asked
